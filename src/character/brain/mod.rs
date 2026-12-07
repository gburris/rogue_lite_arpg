mod considerations;
mod decide;
#[cfg(feature = "dev_tools")]
mod diagnostics;
mod engine;
mod inputs;

use bevy::prelude::*;
use rand::RngExt;

#[cfg(feature = "dev")]
pub use self::considerations::BehaviorScoreExplanation;
pub(super) use self::considerations::{
    ACTION_BASELINE_IDLE, ATTACK_FINISHED, Behavior, CAST_DISTANCE_RANGE, CAST_HYSTERESIS,
    CAST_MAX_RANGE, CAST_MIN_RANGE, CHASE_CAST_RANGE, Consideration, HAS_TARGET, IN_MAINHAND_REACH,
    INSIDE_OUTER_CAST_EDGE, LINE_OF_SIGHT, MAINHAND, NO_TARGET, RETURN_TO_HOME, SEEK_LOST_TARGET,
    WANDER, consideration, distance_threshold, flag, flag_kept_while_current, mana_at_or_below,
    motion_held_for, reach_fraction_threshold, target_speed_at_most, target_within_distance,
    within_reach,
};
pub use self::considerations::{Action, BrainDefinition};
pub use self::decide::ScoreTrace;
#[cfg(feature = "dev")]
pub use self::decide::{ClearBrain, FreezeBrain, StepBrain};
use self::decide::{RunningBehavior, schedule_first_decision};
#[cfg(feature = "dev")]
pub use self::engine::ScoreMapping;
use self::engine::{Availability, validate_brain};
pub(super) use self::engine::{CommitPolicy, Curve};
pub(super) use self::inputs::ConsiderationInput;
use self::inputs::DecisionInputs;
use super::motion::{
    Home, HomeArea, MotionCommands, MotionFailed, MotionFinished, MotionKey, MotionStatus,
};
use super::perception::KnownTargets;
use crate::character::npc::VILLAGER;
use crate::prelude::*;

/// Seconds between a brain's scheduled decisions.
const DECISION_PERIOD: f32 = 0.1;

/// A character's utility brain: its static definition, the behaviors running in its motion and
/// action slots, and its start roll retry delays. Only [`decide`] changes which behaviors it holds,
/// every [`DECISION_PERIOD`] with a random per-brain offset unless frozen (see [`FreezeBrain`]).
/// Its requests start and stop the game's motions and actions, which report back with
/// [`MotionFinished`], [`MotionFailed`], [`ActionFinished`] or [`ActionFailed`].
#[derive(Component, Debug)]
#[component(on_add = schedule_first_decision)]
pub struct Brain {
    definition: &'static BrainDefinition,
    running_behaviors: Vec<RunningBehavior>,
    start_roll_ready_at: Vec<f32>,
    attack_finish_pending: bool,
    next_decision_at: f32,
}

/// A behavior running in one of a brain's slots, as dev tools read it.
#[cfg(feature = "dev")]
#[derive(Clone, Copy, Debug)]
pub struct RunningBehaviorInfo {
    pub name: &'static str,
    pub started_at: f32,
    pub is_committed: bool,
}

impl Brain {
    /// Starts `definition` with both slots empty.
    pub fn new(definition: &'static BrainDefinition) -> Self {
        Self {
            definition,
            running_behaviors: Vec::with_capacity(2),
            start_roll_ready_at: vec![0.0; definition.behaviors.len()],
            attack_finish_pending: false,
            next_decision_at: 0.0,
        }
    }

    pub fn definition(&self) -> &'static BrainDefinition {
        self.definition
    }

    /// The held motion; `None` while the slot is empty.
    pub fn motion(&self) -> Option<MotionKey> {
        self.current_motion_behavior().map(|(_, motion)| motion)
    }

    /// The held action, including a deliberate `Idle`; `None` while the slot is empty.
    pub fn action(&self) -> Option<Action> {
        self.running_behaviors
            .iter()
            .find_map(|running| running.action)
    }

    /// Each behavior running in the brain's slots.
    #[cfg(feature = "dev")]
    pub fn list_running_behaviors(&self) -> impl Iterator<Item = RunningBehaviorInfo> {
        self.running_behaviors
            .iter()
            .map(|&running| self.describe_running_behavior(running))
    }

    /// The behavior running in the motion slot; `None` while the slot is empty.
    #[cfg(feature = "dev")]
    pub fn motion_behavior(&self) -> Option<RunningBehaviorInfo> {
        self.current_motion_behavior()
            .map(|(running, _)| self.describe_running_behavior(running))
    }

    #[cfg(feature = "dev")]
    fn describe_running_behavior(&self, running: RunningBehavior) -> RunningBehaviorInfo {
        RunningBehaviorInfo {
            name: self.definition_of_running_behavior(running).name,
            started_at: running.started_at,
            is_committed: running.committed,
        }
    }

    /// Whether a committed behavior holds either slot.
    #[cfg(feature = "dev")]
    pub fn has_committed_behavior(&self) -> bool {
        self.running_behaviors
            .iter()
            .any(|running| running.committed)
    }

    fn definition_of_running_behavior(&self, running: RunningBehavior) -> Behavior {
        self.definition.behaviors[running.behavior]
    }

    fn current_motion_behavior(&self) -> Option<(RunningBehavior, MotionKey)> {
        self.running_behaviors
            .iter()
            .find_map(|&running| running.motion.map(|motion| (running, motion)))
    }

    /// Whether any behavior with `motion` is in a start roll retry delay.
    fn is_start_roll_waiting(&self, motion: MotionKey, now: f32) -> bool {
        self.definition
            .behaviors
            .iter()
            .zip(&self.start_roll_ready_at)
            .any(|(behavior, &ready_at)| now < ready_at && behavior.motion == Some(motion))
    }

    /// Whether behavior `index` may start now: its motion and action can run (see
    /// [`DecisionInputs::can_run_motion`] and [`DecisionInputs::can_run_action`]), it suits its
    /// commit policy (see [`Behavior::suits_commit_policy`]), and it is not in a start roll retry
    /// delay. When both fail, it reports `Unavailable`, since that outlasts the delay.
    fn availability(&self, index: usize, inputs: &DecisionInputs) -> Availability {
        let behavior = &self.definition.behaviors[index];
        let motion_can_run = behavior.motion.is_none_or(|key| inputs.can_run_motion(key));
        let can_run = motion_can_run
            && behavior
                .action
                .is_none_or(|action| inputs.can_run_action(action))
            && behavior.suits_commit_policy(inputs);
        if !can_run {
            Availability::Unavailable
        } else if inputs.now < self.start_roll_ready_at[index] {
            Availability::StartRollWaiting
        } else {
            Availability::Ready
        }
    }

    /// An attack finished since the last decision.
    fn attack_finish_pending(&self) -> bool {
        self.attack_finish_pending
    }

    /// Notes an attack finish for the next decision to read.
    fn record_attack_finished(&mut self) {
        self.attack_finish_pending = true;
    }

    /// Puts the first decision at a random point in the next period, so brains spawned
    /// together don't all decide on the same frame.
    fn randomize_decision_phase(&mut self, now: f32) {
        self.next_decision_at = now + rand::rng().random_range(0.0..DECISION_PERIOD);
    }

    /// Whether a scheduled decision is due at `now`. A due brain moves to its next period
    /// boundary after `now`, keeping its phase without a burst of catch-up decisions after a
    /// long frame.
    fn advance_decision_clock(&mut self, now: f32) -> bool {
        if now < self.next_decision_at {
            return false;
        }
        let periods_passed = ((now - self.next_decision_at) / DECISION_PERIOD).floor() + 1.0;
        self.next_decision_at += periods_passed * DECISION_PERIOD;
        // Rounding near an exact multiple can land the boundary on `now`.
        if self.next_decision_at <= now {
            self.next_decision_at += DECISION_PERIOD;
        }
        true
    }

    fn running_behavior_ids(&self) -> Vec<usize> {
        self.running_behaviors
            .iter()
            .map(|running| running.behavior)
            .collect()
    }

    /// Applies a decision. The only place an attack-finished edge is consumed.
    /// `missed_start_ids` are the behaviors that won but failed their start roll.
    fn commit_decision(
        &mut self,
        winning_behavior_ids: &[usize],
        missed_start_ids: &[usize],
        inputs: &DecisionInputs,
    ) {
        self.assign_slots(winning_behavior_ids, inputs);
        for &index in missed_start_ids {
            if let Some(start_chance) = self.definition.behaviors[index].start_chance {
                self.start_roll_ready_at[index] = inputs.now + start_chance.retry_seconds;
            }
        }
        self.attack_finish_pending = false;
    }

    /// Runs the winning behaviors, keeping the record of one already running. A committed
    /// behavior keeps running until a winner shares one of its slots, which ends
    /// it; anything else not won again stops. Winners never share a slot, so
    /// neither do running behaviors.
    fn assign_slots(&mut self, winning_behavior_ids: &[usize], inputs: &DecisionInputs) {
        let behaviors = self.definition.behaviors;
        for running in self.running_behaviors.clone() {
            let displaced = winning_behavior_ids.iter().any(|&winning_behavior_id| {
                winning_behavior_id != running.behavior
                    && behaviors[winning_behavior_id]
                        .shares_a_slot_with(&behaviors[running.behavior])
            });
            if running.committed && displaced {
                self.drop_committed_behavior(running);
            }
        }
        let previous = std::mem::take(&mut self.running_behaviors);
        self.running_behaviors
            .extend(previous.iter().copied().filter(|running| {
                running.committed && !winning_behavior_ids.contains(&running.behavior)
            }));
        for &winning_behavior_id in winning_behavior_ids {
            let running = match previous
                .iter()
                .find(|running| running.behavior == winning_behavior_id)
            {
                Some(&kept) => kept,
                None => self.start_running_behavior(winning_behavior_id, inputs.now),
            };
            self.running_behaviors.push(running);
        }
    }

    /// Creates a running behavior for behavior `index`.
    fn start_running_behavior(&self, index: usize, now: f32) -> RunningBehavior {
        let behavior = self.definition.behaviors[index];
        RunningBehavior {
            behavior: index,
            motion: behavior.motion,
            action: behavior.action,
            committed: behavior.commit.is_committed(),
            started_at: now,
        }
    }

    /// Drops each stale committed behavior; see
    /// [`RunningBehavior::should_drop_committed_behavior`].
    fn drop_stale_committed_behaviors(&mut self, inputs: &DecisionInputs) {
        for running in self.running_behaviors.clone() {
            let behavior = self.definition_of_running_behavior(running);
            let read = |input| inputs.read_consideration_input(input, self);
            if running.should_drop_committed_behavior(&behavior, &read, inputs) {
                self.drop_committed_behavior(running);
            }
        }
    }

    #[cfg(feature = "dev")]
    fn clear_running_behaviors(&mut self) {
        self.running_behaviors.clear();
    }

    fn drop_committed_behavior(&mut self, running: RunningBehavior) {
        self.running_behaviors
            .retain(|other| other.behavior != running.behavior);
    }

    /// Ends the committed behavior whose held motion or action finished. A stale finish
    /// matches no behavior, so it clears nothing and returns `false`.
    fn finish_committed_behavior(
        &mut self,
        ran_what_finished: impl Fn(RunningBehavior) -> bool,
    ) -> bool {
        let Some(position) = self
            .running_behaviors
            .iter()
            .position(|&running| running.committed && ran_what_finished(running))
        else {
            return false;
        };
        self.running_behaviors.remove(position);
        true
    }
}

/// Ordered brain phases: decisions, then execution of those decisions.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum BrainSystems {
    Decision,
    Execute,
}

pub(super) fn plugin(app: &mut App) {
    for &kind in EnemyKind::ALL {
        if let Err(error) = validate_brain(kind.brain()) {
            panic!("{kind:?} brain is invalid: {error}");
        }
    }
    if let Err(error) = validate_brain(&VILLAGER) {
        panic!("villager brain is invalid: {error}");
    }

    #[cfg(feature = "dev_tools")]
    app.add_plugins(diagnostics::plugin);

    app.configure_sets(
        Update,
        (BrainSystems::Decision, BrainSystems::Execute)
            .chain()
            .in_set(SimulationSystems::Act),
    );

    app.add_observer(decide::on_motion_finished)
        .add_observer(decide::on_motion_failed)
        .add_observer(decide::on_action_finished)
        .add_observer(decide::on_action_failed)
        .add_systems(
            Update,
            (
                (decide::check_new_brains, decide::decide_behavior)
                    .chain()
                    .in_set(BrainSystems::Decision),
                (decide::issue_running_motion, decide::issue_running_action)
                    .in_set(BrainSystems::Execute),
            ),
        );
    #[cfg(feature = "dev")]
    app.add_systems(
        Update,
        (decide::step_frozen_brains, decide::clear_frozen_brains)
            .chain()
            .after(decide::decide_behavior)
            .in_set(BrainSystems::Decision),
    );
}
