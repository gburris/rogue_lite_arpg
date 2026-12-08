use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::system::SystemParam;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use rand::RngExt;

use super::considerations::{Behavior, BehaviorScoreExplanation};
#[cfg(feature = "dev_tools")]
use super::diagnostics::DecisionStats;
use super::engine::{
    StartRollOutcome, assign_behaviors_to_slots, explain_behavior, has_absent_input,
};
use super::inputs::{ConsiderationInput, DecisionInputComponents, DecisionInputs, DecisionQueries};
use super::{Action, Brain, KnownTargets, MotionCommands, MotionFailed, MotionFinished, MotionKey};
use crate::prelude::*;

/// Longest a committed behavior may run, in case its finish event never arrives.
const COMMIT_TIMEOUT: f32 = 3.0;

/// A behavior that won its slots, with its motion and action copied from the definition. It holds
/// both while it runs.
#[derive(Clone, Copy, Debug)]
pub(super) struct RunningBehavior {
    pub(super) behavior: usize,
    pub(super) motion: Option<MotionKey>,
    pub(super) action: Option<Action>,
    pub(super) committed: bool,
    pub(super) started_at: f32,
}

impl RunningBehavior {
    /// Whether a committed behavior lost an input it was chosen on or timed out. The game ends
    /// interrupted uses and finite motions itself.
    pub(super) fn should_drop_committed_behavior(
        &self,
        behavior: &Behavior,
        read: &impl Fn(ConsiderationInput) -> Option<f32>,
        inputs: &DecisionInputs,
    ) -> bool {
        self.committed
            && (has_absent_input(behavior, read) || inputs.now - self.started_at > COMMIT_TIMEOUT)
    }
}

/// A running behavior, as dev tools read it.
#[cfg(feature = "dev")]
#[derive(Clone, Copy, Debug)]
pub struct RunningBehaviorInfo {
    pub name: &'static str,
    pub started_at: f32,
    pub is_committed: bool,
}

type DecidingBrains<'world, 'state, Filter = ()> = Query<
    'world,
    'state,
    (
        &'static mut Brain,
        DecisionInputComponents,
        Option<&'static mut ScoreTrace>,
    ),
    Filter,
>;

/// The brains that make paced decisions: in dev builds, those without [`FreezeBrain`].
#[cfg(feature = "dev")]
type PacedBrainFilter = Without<FreezeBrain>;
#[cfg(not(feature = "dev"))]
type PacedBrainFilter = ();

/// Dev only: keeps a character's brain from deciding unless a [`StepBrain`] asks it to, so the
/// behaviors in its slots keep running. A committed behavior still ends when what it ran finishes,
/// leaving its slots empty.
#[cfg(feature = "dev")]
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct FreezeBrain;

/// Dev only: asks a [`FreezeBrain`] brain for one decision on the next decision phase, after which
/// the marker is removed. A brain that isn't frozen only loses the marker.
#[cfg(feature = "dev")]
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct StepBrain;

/// Dev only: empties a [`FreezeBrain`] brain's slots on the next decision phase and is then
/// removed. [`issue_running_motion`] then stops the character's motion, and
/// [`issue_running_action`] its sustained uses. A brain that isn't frozen only loses the marker.
#[cfg(feature = "dev")]
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct ClearBrain;

/// Debug readout of a brain's last decision: one explanation per behavior, in
/// definition order. Only brains carrying it pay for the explanations.
#[derive(Component, Clone, Debug, Default)]
pub struct ScoreTrace {
    pub behavior_explanations: Vec<BehaviorScoreExplanation>,
    pub decided_at: f32,
}

/// Staggers a new brain's first decision; see [`Brain::randomize_decision_phase`].
pub(super) fn schedule_first_decision(mut world: DeferredWorld, context: HookContext) {
    let now = world
        .get_resource::<Time<Virtual>>()
        .map_or(0.0, Time::elapsed_secs);
    if let Some(mut brain) = world.get_mut::<Brain>(context.entity) {
        brain.randomize_decision_phase(now);
    }
}

/// Applies a [`MotionFinished`]; see [`DecisionCommands::finish_and_redecide`]. It runs in the
/// flush that despawns the finished motion, so the behavior that held it is gone before the next
/// [`issue_running_motion`] would start it again.
pub(super) fn on_motion_finished(finished: On<MotionFinished>, mut decisions: DecisionCommands) {
    let motion = finished.key;
    #[cfg(feature = "tracy")]
    let _span = info_span!("decide::after_motion").entered();
    decisions.finish_and_redecide(finished.character, |running| running.motion == Some(motion));
}

/// Applies a [`MotionFailed`], so a committed motion the game refused ends at once instead of at
/// its timeout; see [`DecisionCommands::finish_and_redecide`]. A continuously scored motion is
/// retried instead.
pub(super) fn on_motion_failed(failed: On<MotionFailed>, mut decisions: DecisionCommands) {
    let motion = failed.key;
    #[cfg(feature = "tracy")]
    let _span = info_span!("decide::after_motion_failed").entered();
    decisions.finish_and_redecide(failed.character, |running| running.motion == Some(motion));
}

/// Applies an [`ActionFinished`]; see [`DecisionCommands::finish_and_redecide`]. A finished use of
/// an [`Attack`] source is first noted, so the decision it may trigger already reads it.
pub(super) fn on_action_finished(
    finished: On<ActionFinished>,
    mut decisions: DecisionCommands,
    attack_sources: Query<(), With<Attack>>,
) {
    let action = Action::Use(finished.key);
    #[cfg(feature = "tracy")]
    let _span = info_span!("decide::after_action").entered();
    if attack_sources.contains(finished.source) {
        decisions.record_attack_finished(finished.holder);
    }
    decisions.finish_and_redecide(finished.holder, |running| running.action == Some(action));
}

/// Applies an [`ActionFailed`], so a committed use the game refused ends at once instead of at its
/// timeout; see [`DecisionCommands::finish_and_redecide`]. A continuously scored use is retried
/// instead.
pub(super) fn on_action_failed(failed: On<ActionFailed>, mut decisions: DecisionCommands) {
    let action = Action::Use(failed.key);
    #[cfg(feature = "tracy")]
    let _span = info_span!("decide::after_action_failed").entered();
    decisions.finish_and_redecide(failed.holder, |running| running.action == Some(action));
}

/// Applies the game's reports of finished and refused motions and uses to brains.
#[derive(SystemParam)]
pub(super) struct DecisionCommands<'w, 's> {
    time: Res<'w, Time<Virtual>>,
    queries: DecisionQueries<'w, 's>,
    brains: DecidingBrains<'w, 's>,
    #[cfg(feature = "dev")]
    frozen_brains: Query<'w, 's, (), With<FreezeBrain>>,
    #[cfg(feature = "dev_tools")]
    decision_stats: ResMut<'w, DecisionStats>,
}

impl DecisionCommands<'_, '_> {
    /// Ends `character`'s committed behavior that ran what finished (see
    /// [`Brain::finish_committed_behavior`]) and, if one ended, decides again at once unless the
    /// brain is frozen.
    pub(super) fn finish_and_redecide(
        &mut self,
        character: Entity,
        ran_what_finished: impl Fn(RunningBehavior) -> bool,
    ) {
        let Ok((mut brain, components, mut score_trace)) = self.brains.get_mut(character) else {
            return;
        };
        if !brain.finish_committed_behavior(ran_what_finished) {
            return;
        }
        #[cfg(feature = "dev")]
        if self.frozen_brains.contains(character) {
            return;
        }
        let inputs = DecisionInputs {
            components: &components,
            queries: &self.queries,
            now: self.time.elapsed_secs(),
        };
        redecide_now(&mut brain, &inputs, score_trace.as_deref_mut());
        #[cfg(feature = "dev_tools")]
        self.decision_stats.record_redecision();
    }

    /// Notes for `character`'s next decision that one of its attacks finished.
    pub(super) fn record_attack_finished(&mut self, character: Entity) {
        if let Ok((mut brain, _, _)) = self.brains.get_mut(character) {
            brain.record_attack_finished();
        }
    }
}

/// Decides for every brain whose scheduled decision is due; see
/// [`Brain::advance_decision_clock`].
pub(super) fn decide_behavior(
    time: Res<Time<Virtual>>,
    queries: DecisionQueries,
    mut brains: DecidingBrains<PacedBrainFilter>,
    #[cfg(feature = "dev_tools")] mut decision_stats: ResMut<DecisionStats>,
) {
    let now = time.elapsed_secs();
    for (mut brain, components, mut score_trace) in &mut brains {
        if !brain.advance_decision_clock(now) {
            continue;
        }
        #[cfg(feature = "tracy")]
        let _span = info_span!("decide::paced").entered();
        redecide_now(
            &mut brain,
            &DecisionInputs {
                components: &components,
                queries: &queries,
                now,
            },
            score_trace.as_deref_mut(),
        );
        #[cfg(feature = "dev_tools")]
        decision_stats.record_paced_decision();
    }
}

/// Applies every [`StepBrain`].
#[cfg(feature = "dev")]
pub(super) fn step_frozen_brains(
    mut commands: Commands,
    time: Res<Time<Virtual>>,
    queries: DecisionQueries,
    mut frozen_brains: DecidingBrains<With<FreezeBrain>>,
    steps: Query<Entity, With<StepBrain>>,
) {
    for character in &steps {
        commands.entity(character).try_remove::<StepBrain>();
        let Ok((mut brain, components, mut score_trace)) = frozen_brains.get_mut(character) else {
            continue;
        };
        redecide_now(
            &mut brain,
            &DecisionInputs {
                components: &components,
                queries: &queries,
                now: time.elapsed_secs(),
            },
            score_trace.as_deref_mut(),
        );
    }
}

/// Applies every [`ClearBrain`].
#[cfg(feature = "dev")]
pub(super) fn clear_frozen_brains(
    mut commands: Commands,
    mut brains: Query<(Entity, &mut Brain, Has<FreezeBrain>), With<ClearBrain>>,
) {
    for (character, mut brain, is_frozen) in &mut brains {
        commands.entity(character).try_remove::<ClearBrain>();
        if is_frozen {
            brain.clear_running_behaviors();
        }
    }
}

/// Checks in debug builds that each new brain's character can run every behavior the brain lists:
/// it has a source for each motion, and each behavior suits its commit policy (see
/// [`Behavior::suits_commit_policy`]). The policy goes unchecked while a behavior's action source
/// is missing, since items come and go.
pub(super) fn check_new_brains(
    time: Res<Time<Virtual>>,
    queries: DecisionQueries,
    brains: Query<(Entity, &Brain, DecisionInputComponents), Added<Brain>>,
) {
    for (character, brain, components) in &brains {
        let inputs = DecisionInputs {
            components: &components,
            queries: &queries,
            now: time.elapsed_secs(),
        };
        for (index, behavior) in brain.definition().behaviors.iter().enumerate() {
            if let Some(key) = behavior.motion {
                debug_assert!(
                    inputs.has_motion_source(key),
                    "brain behavior {index} of {character:?} would never run: the character has \
                     no {key:?} motion source"
                );
            }
            let has_action_source = behavior
                .action
                .is_none_or(|action| action == Action::Idle || inputs.has_action_source(action));
            debug_assert!(
                !has_action_source || behavior.suits_commit_policy(&inputs),
                "brain behavior {index} of {character:?} would never run: {:?} doesn't suit its \
                 motion {:?} (ends on its own: {}) and action {:?} (ends on its own: {})",
                behavior.commit,
                behavior.motion,
                behavior
                    .motion
                    .is_some_and(|key| inputs.motion_ends_on_its_own(key)),
                behavior.action,
                behavior
                    .action
                    .is_some_and(|action| inputs.action_ends_on_its_own(action)),
            );
        }
    }
}

/// A winner's roll against its start chance in one decision; see [`Behavior::with_start_chance`].
#[derive(Clone, Copy, Debug)]
pub(super) struct StartRoll {
    pub(super) behavior: usize,
    pub(super) outcome: StartRollOutcome,
}

/// Drops stale committed behaviors, then fills the slots. A winner with a start chance must pass
/// its roll; see [`Behavior::with_start_chance`].
fn redecide_now(
    brain: &mut Brain,
    inputs: &DecisionInputs,
    mut score_trace: Option<&mut ScoreTrace>,
) {
    brain.drop_stale_committed_behaviors(inputs);
    let definition = brain.definition();
    let running_behavior_ids = brain.running_behavior_ids();
    let read = |input: ConsiderationInput| inputs.read_consideration_input(input, brain);
    let availability = |index: usize| brain.availability(index, inputs);
    if let Some(score_trace) = score_trace.as_deref_mut() {
        #[cfg(feature = "tracy")]
        let _span = info_span!("decide::explain").entered();
        score_trace.decided_at = inputs.now;
        score_trace.behavior_explanations.clear();
        score_trace
            .behavior_explanations
            .extend((0..definition.behaviors.len()).map(|index| {
                explain_behavior(
                    definition,
                    index,
                    &read,
                    &availability,
                    &running_behavior_ids,
                )
            }));
    }
    let mut start_rolls = Vec::new();
    let winning_behavior_ids = {
        #[cfg(feature = "tracy")]
        let _span = info_span!("decide::assign").entered();
        assign_behaviors_to_slots(
            definition,
            &read,
            &availability,
            &running_behavior_ids,
            |index| passes_start_roll(definition.behaviors[index], index, &mut start_rolls),
        )
    };
    if let Some(score_trace) = score_trace {
        for roll in &start_rolls {
            score_trace.behavior_explanations[roll.behavior].start_roll = Some(roll.outcome);
        }
    }
    #[cfg(feature = "tracy")]
    let _span = info_span!("decide::commit").entered();
    brain.commit_decision(&winning_behavior_ids, &start_rolls, inputs);
}

/// Rolls a winner's start chance, noting the roll in `start_rolls`. A certain start isn't rolled.
fn passes_start_roll(behavior: Behavior, index: usize, start_rolls: &mut Vec<StartRoll>) -> bool {
    let Some(start_chance) = behavior.start_chance else {
        return true;
    };
    if start_chance.chance >= 1.0 {
        return true;
    }
    let outcome = if rand::rng().random::<f32>() < start_chance.chance {
        StartRollOutcome::Passed
    } else {
        StartRollOutcome::Missed
    };
    start_rolls.push(StartRoll {
        behavior: index,
        outcome,
    });
    outcome == StartRollOutcome::Passed
}

/// Keeps each character's running motion on the motion its brain holds, steering by its target's
/// location hint, and stops it when the motion slot is empty; see [`MotionCommands::start`]. A
/// finished motion is not started again, and a refused committed one ends; see
/// [`on_motion_finished`] and [`on_motion_failed`].
pub(super) fn issue_running_motion(
    mut motions: MotionCommands,
    known_targets: KnownTargets,
    brains: Query<(Entity, &Brain)>,
) {
    for (entity, brain) in &brains {
        let Some(key) = brain.motion() else {
            motions.stop(entity);
            continue;
        };
        let target_hint = known_targets.target(entity).map(|target| target.entity());
        motions.start(entity, key, target_hint);
    }
}

/// Keeps each character's uses on the action its brain holds, and stops the others; see
/// [`ActionCommands::start`] and [`ActionCommands::stop_uses_except`]. Considerations already
/// judged the target, so the game decides only whether a use can start. A use of the held action
/// already running is adopted, so its finish ends a committed behavior, and a finished one is not
/// started again; see [`on_action_finished`].
pub(super) fn issue_running_action(mut actions: ActionCommands, brains: Query<(Entity, &Brain)>) {
    for (entity, brain) in &brains {
        let held_key = brain.action().and_then(Action::key);
        actions.stop_uses_except(entity, held_key);
        if let Some(key) = held_key {
            actions.start(entity, key);
        }
    }
}
