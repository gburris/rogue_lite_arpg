//! Fills the motion and action slots: skips what may not run, scores the rest, and
//! takes winners from the highest score down.

use super::behavior::{BrainDefinition, BrainVocabulary, MAX_BEHAVIORS};
use super::scoring::score_behavior;

/// Score multiplier a behavior keeps over challengers while it holds a slot, so
/// a near-tie does not flip the character back and forth between ticks.
const MOMENTUM: f32 = 1.25;

/// Why a behavior sits out a decision unscored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipReason {
    /// A slot it claims is held by a committed behavior it does not outrank.
    SlotCommitted,
    /// This is the committed behavior holding its slots, so it is not re-scored.
    RunningCommitted,
    /// It won a decision but missed its start roll, and waits out the retry delay; see
    /// [`Behavior::with_start_chance`](super::Behavior::with_start_chance).
    StartRollWaiting,
    /// It cannot start now: a missing capability, a cooldown, or the world state.
    Unavailable,
}

impl SkipReason {
    /// Short text for dev views.
    pub const fn label(self) -> &'static str {
        match self {
            Self::SlotCommitted => "slot committed",
            Self::RunningCommitted => "running committed",
            Self::StartRollWaiting => "missed start roll",
            Self::Unavailable => "unavailable",
        }
    }

    /// A word or two of [`Self::label`], for a narrow column in dev views.
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::SlotCommitted => "held",
            Self::RunningCommitted => "commit",
            Self::StartRollWaiting => "roll",
            Self::Unavailable => "n/a",
        }
    }
}

/// Whether a behavior may start now: the game says whether it can run, and the brain whether it
/// is waiting out a missed start roll. Anything but `Ready` skips it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    Ready,
    StartRollWaiting,
    Unavailable,
}

/// Scores every behavior not skipped (see [`SkipReason`]), then takes them
/// from the highest score down while their slots are free; ties go to the
/// earlier behavior. A `false` from `start` drops a winner for the next best.
/// `read` answers each consideration's input, and `availability` says whether the behavior at an
/// index may start now. Behavior ids, taken and returned, are indices into
/// `definition.behaviors`.
pub(in crate::character::brain) fn assign_behaviors_to_slots<V: BrainVocabulary>(
    definition: &BrainDefinition<V>,
    read: &impl Fn(V::Input) -> Option<f32>,
    availability: &impl Fn(usize) -> Availability,
    running_behavior_ids: &[usize],
    mut start: impl FnMut(usize) -> bool,
) -> Vec<usize> {
    let mut scores = [0.0_f32; MAX_BEHAVIORS];
    for (index, behavior) in definition.behaviors.iter().enumerate() {
        if find_skip_reason(definition, index, availability, running_behavior_ids).is_some() {
            continue;
        }
        let is_current = running_behavior_ids.contains(&index);
        let Some(score) = score_behavior(behavior, read, is_current) else {
            continue;
        };
        scores[index] = score * momentum_multiplier(is_current);
    }

    let mut winning_behavior_ids: Vec<usize> = Vec::with_capacity(2);
    loop {
        let mut best: Option<usize> = None;
        for (index, behavior) in definition.behaviors.iter().enumerate() {
            let taken = winning_behavior_ids.iter().any(|&winning_behavior_id| {
                definition.behaviors[winning_behavior_id].shares_a_slot_with(behavior)
            });
            if scores[index] <= 0.0 || taken {
                continue;
            }
            if best.is_none_or(|leader| scores[index] > scores[leader]) {
                best = Some(index);
            }
        }
        let Some(index) = best else {
            return winning_behavior_ids;
        };
        if !start(index) {
            scores[index] = 0.0;
            continue;
        }
        winning_behavior_ids.push(index);
    }
}

pub(super) fn find_skip_reason<V: BrainVocabulary>(
    definition: &BrainDefinition<V>,
    index: usize,
    availability: &impl Fn(usize) -> Availability,
    running_behavior_ids: &[usize],
) -> Option<SkipReason> {
    let behavior = &definition.behaviors[index];
    let tier = behavior.commit.interrupt_tier();
    if tier > 0 && running_behavior_ids.contains(&index) {
        return Some(SkipReason::RunningCommitted);
    }
    let slot_committed = running_behavior_ids.iter().any(|&running_behavior_id| {
        let running_behavior = &definition.behaviors[running_behavior_id];
        let running_tier = running_behavior.commit.interrupt_tier();
        running_tier > 0 && tier <= running_tier && running_behavior.shares_a_slot_with(behavior)
    });
    if slot_committed {
        return Some(SkipReason::SlotCommitted);
    }
    match availability(index) {
        Availability::Ready => None,
        Availability::StartRollWaiting => Some(SkipReason::StartRollWaiting),
        Availability::Unavailable => Some(SkipReason::Unavailable),
    }
}

pub(super) fn momentum_multiplier(is_current: bool) -> f32 {
    if is_current { MOMENTUM } else { 1.0 }
}
