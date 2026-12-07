use std::collections::VecDeque;

use bevy::prelude::*;

use super::colors::{GRAY, GREEN, RED};
use super::inspector::Inspector;
use super::timeline::{LaneMark, LaneMarkLayout, TimelineLane};
use crate::prelude::*;

/// Seconds of game time the timeline shows, ending now.
pub(super) const TIMELINE_SPAN: f32 = 12.0;

/// Longest a motion behavior can hold the slot before the behavior it replaced wins it back, for
/// the two swaps to count as a flip-flop, in seconds of game time.
const FLIP_FLOP_WINDOW: f32 = 0.6;

/// Where `time` falls in the timeline's window ending at `now`: 0 at its start and 1 at `now`.
pub(super) fn fraction_of_window(time: f32, now: f32) -> f32 {
    (time - (now - TIMELINE_SPAN)) / TIMELINE_SPAN
}

/// The time `fraction` of the way through the timeline's window ending at `now`.
pub(super) fn time_at_fraction_of_window(fraction: f32, now: f32) -> f32 {
    now - TIMELINE_SPAN * (1.0 - fraction)
}

/// What happened to the inspected character over the last [`TIMELINE_SPAN`] seconds, recorded from
/// when its timeline panel opened.
#[derive(Component, Clone, Debug, Default)]
pub(super) struct TimelineRecord {
    motion_spans: VecDeque<MotionSpan>,
    motion_ends: VecDeque<RecordedMotionEnd>,
    recent_motion_behaviors: VecDeque<Option<HeldMotionBehavior>>,
    flip_flop_times: VecDeque<f32>,
    action_uses: VecDeque<RecordedActionUse>,
    perception_changes: VecDeque<RecordedPerceptionChange>,
    player_hint: PlayerHintState,
    decisions: VecDeque<RecordedDecision>,
}

/// A decision of the inspected character: its [`ScoreTrace`], and the behaviors it left running.
#[derive(Clone, Debug)]
pub(super) struct RecordedDecision {
    pub(super) score_trace: ScoreTrace,
    pub(super) running_behaviors: Vec<RecordedRunningBehavior>,
}

/// A behavior a [`RecordedDecision`] left running, with the game time it started.
#[derive(Clone, Copy, Debug)]
pub(super) struct RecordedRunningBehavior {
    pub(super) name: &'static str,
    pub(super) started_at: f32,
}

/// A stretch of game time over which the motion slot held one motion, or stayed empty. It lasts
/// until the next span starts.
#[derive(Clone, Copy, Debug)]
struct MotionSpan {
    motion: Option<MotionKey>,
    started_at: f32,
}

/// A finite motion that ended; see [`MotionFinished`].
#[derive(Clone, Copy, Debug)]
struct RecordedMotionEnd {
    motion: MotionKey,
    ended_at: f32,
}

/// A use of one of the character's action sources that took effect.
#[derive(Clone, Copy, Debug)]
struct RecordedActionUse {
    key: ActionKey,
    took_effect_at: f32,
}

#[derive(Clone, Copy, Debug)]
struct RecordedPerceptionChange {
    change: PerceptionChange,
    happened_at: f32,
}

/// The inspected character's location hint about the player when last recorded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum PlayerHintState {
    /// Nothing recorded yet, so the first reading marks no change.
    #[default]
    Unrecorded,
    Absent,
    Held {
        is_in_sight: bool,
        is_recently_hit: bool,
    },
}

/// A change in the inspected character's location hint about the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PerceptionChange {
    Noticed,
    RegainedSight,
    LostSight,
    Forgot,
    Hit,
}

impl PerceptionChange {
    pub(super) fn glyph(self) -> &'static str {
        match self {
            Self::Noticed | Self::RegainedSight => "▲",
            Self::LostSight => "□",
            Self::Forgot => "×",
            Self::Hit => "■",
        }
    }

    pub(super) fn color(self) -> Color {
        match self {
            Self::Noticed | Self::RegainedSight => GREEN.bright,
            Self::LostSight | Self::Hit => RED.bright,
            Self::Forgot => GRAY.bright,
        }
    }
}

impl TimelineRecord {
    /// Starts a new span when `motion` differs from the last one.
    fn record_motion(&mut self, motion: Option<MotionKey>, now: f32) {
        if self
            .motion_spans
            .back()
            .is_none_or(|span| span.motion != motion)
        {
            self.motion_spans.push_back(MotionSpan {
                motion,
                started_at: now,
            });
        }
    }

    fn record_motion_end(&mut self, motion: MotionKey, now: f32) {
        self.motion_ends.push_back(RecordedMotionEnd {
            motion,
            ended_at: now,
        });
    }

    /// Adds the brain's motion behavior, or `None` for an empty slot, when it differs from the
    /// last one, and notes a flip-flop when the brain swapped a behavior out and back in within
    /// [`FLIP_FLOP_WINDOW`]. An empty slot or a committed behavior among the three doesn't count,
    /// since those end when the game finishes a motion or use, not by a decision.
    fn record_motion_behavior(&mut self, behavior: Option<HeldMotionBehavior>, now: f32) {
        let name = behavior.map(|held| held.name);
        if self
            .recent_motion_behaviors
            .back()
            .is_some_and(|last| last.map(|held| held.name) == name)
        {
            return;
        }
        self.recent_motion_behaviors.push_back(behavior);
        if self.recent_motion_behaviors.len() > 3 {
            self.recent_motion_behaviors.pop_front();
        }
        let &mut [Some(first), Some(middle), Some(last)] =
            self.recent_motion_behaviors.make_contiguous()
        else {
            return;
        };
        let is_flip_flop = [first, middle, last].iter().all(|held| !held.is_committed)
            && first.name == last.name
            && last.started_at - middle.started_at <= FLIP_FLOP_WINDOW;
        if is_flip_flop {
            self.flip_flop_times.push_back(now);
        }
    }

    /// Copies `score_trace` when it holds a decision newer than the last one recorded. Recording
    /// runs once a frame, so of several decisions in one frame only the last is kept.
    fn record_decision(&mut self, score_trace: &ScoreTrace, brain: &Brain) {
        if score_trace.behavior_explanations.is_empty()
            || self
                .decisions
                .back()
                .is_some_and(|decision| score_trace.decided_at <= decision.score_trace.decided_at)
        {
            return;
        }
        self.decisions.push_back(RecordedDecision {
            score_trace: score_trace.clone(),
            running_behaviors: brain
                .running_behavior_starts()
                .map(|(name, started_at)| RecordedRunningBehavior { name, started_at })
                .collect(),
        });
    }

    /// The last decision made at or before `time`.
    pub(super) fn find_decision_at(&self, time: f32) -> Option<&RecordedDecision> {
        self.decisions
            .iter()
            .rev()
            .find(|decision| decision.score_trace.decided_at <= time)
    }

    fn record_action_use(&mut self, key: ActionKey, now: f32) {
        self.action_uses.push_back(RecordedActionUse {
            key,
            took_effect_at: now,
        });
    }

    /// Notes each change from the last recorded hint about the player to `player_hint`.
    fn record_player_hint(&mut self, player_hint: PlayerHintState, now: f32) {
        for change in list_perception_changes(self.player_hint, player_hint) {
            self.perception_changes.push_back(RecordedPerceptionChange {
                change,
                happened_at: now,
            });
        }
        self.player_hint = player_hint;
    }

    /// Drops what ended before the timeline's window.
    fn drop_records_before_window(&mut self, now: f32) {
        let window_start = now - TIMELINE_SPAN;
        drop_records_replaced_before(&mut self.motion_spans, window_start, |span| span.started_at);
        drop_records_replaced_before(&mut self.decisions, window_start, |decision| {
            decision.score_trace.decided_at
        });
        drop_records_before(&mut self.action_uses, window_start, |action_use| {
            action_use.took_effect_at
        });
        drop_records_before(&mut self.motion_ends, window_start, |motion_end| {
            motion_end.ended_at
        });
        drop_records_before(
            &mut self.flip_flop_times,
            window_start,
            |&flip_flopped_at| flip_flopped_at,
        );
        drop_records_before(&mut self.perception_changes, window_start, |change| {
            change.happened_at
        });
    }

    /// The marks `lane` shows, clipped to the timeline's window.
    pub(super) fn lay_out_lane(&self, lane: TimelineLane, now: f32) -> Vec<LaneMarkLayout> {
        let window_start = now - TIMELINE_SPAN;
        let lay_out = |mark, started_at: f32, ended_at: f32| {
            let shown_start = started_at.max(window_start);
            LaneMarkLayout {
                mark,
                left: fraction_of_window(shown_start, now),
                width: (ended_at - shown_start) / TIMELINE_SPAN,
            }
        };
        match lane {
            TimelineLane::Motion => {
                let bars = pair_with_next_start(&self.motion_spans, |span| span.started_at, now)
                    .filter_map(|(span, ended_at)| {
                        let mark = LaneMark::MotionBar {
                            motion: span.motion?,
                        };
                        Some(lay_out(mark, span.started_at, ended_at))
                    });
                let end_ticks = self.motion_ends.iter().map(|motion_end| {
                    let mark = LaneMark::MotionEnd {
                        motion: motion_end.motion,
                    };
                    lay_out(mark, motion_end.ended_at, motion_end.ended_at)
                });
                let flip_flop_ticks = self.flip_flop_times.iter().map(|&flip_flopped_at| {
                    lay_out(LaneMark::FlipFlop, flip_flopped_at, flip_flopped_at)
                });
                bars.chain(end_ticks).chain(flip_flop_ticks).collect()
            }
            TimelineLane::Action => pair_with_next_start(
                &self.action_uses,
                |action_use| action_use.took_effect_at,
                now,
            )
            .map(|(action_use, ended_at)| {
                let mark = LaneMark::ActionUse {
                    key: action_use.key,
                };
                lay_out(mark, action_use.took_effect_at, ended_at)
            })
            .collect(),
            TimelineLane::Perception => self
                .perception_changes
                .iter()
                .map(|change| {
                    let mark = LaneMark::Perception {
                        change: change.change,
                    };
                    lay_out(mark, change.happened_at, change.happened_at)
                })
                .collect(),
        }
    }
}

/// Pairs each of `records` with the time the next one starts, or `now` for the last.
fn pair_with_next_start<T>(
    records: &VecDeque<T>,
    start_of: impl Fn(&T) -> f32,
    now: f32,
) -> impl Iterator<Item = (&T, f32)> {
    let ends = records.iter().skip(1).map(start_of).chain([now]);
    records.iter().zip(ends)
}

/// Drops the records at the front of `records` that happened before `window_start`.
fn drop_records_before<T>(
    records: &mut VecDeque<T>,
    window_start: f32,
    happened_at: impl Fn(&T) -> f32,
) {
    while records
        .front()
        .is_some_and(|record| happened_at(record) < window_start)
    {
        records.pop_front();
    }
}

/// Drops the records at the front of `records` that a later one replaced by `window_start`,
/// keeping the one still in effect when the window starts.
fn drop_records_replaced_before<T>(
    records: &mut VecDeque<T>,
    window_start: f32,
    started_at: impl Fn(&T) -> f32,
) {
    while records
        .get(1)
        .is_some_and(|next_record| started_at(next_record) <= window_start)
    {
        records.pop_front();
    }
}

/// The changes from the `previous` hint about the player to the `current` one.
fn list_perception_changes(
    previous: PlayerHintState,
    current: PlayerHintState,
) -> Vec<PerceptionChange> {
    match (previous, current) {
        (PlayerHintState::Unrecorded, _)
        | (_, PlayerHintState::Unrecorded)
        | (PlayerHintState::Absent, PlayerHintState::Absent) => Vec::new(),
        (
            PlayerHintState::Absent,
            PlayerHintState::Held {
                is_recently_hit, ..
            },
        ) => {
            let mut changes = vec![PerceptionChange::Noticed];
            if is_recently_hit {
                changes.push(PerceptionChange::Hit);
            }
            changes
        }
        (PlayerHintState::Held { .. }, PlayerHintState::Absent) => vec![PerceptionChange::Forgot],
        (
            PlayerHintState::Held {
                is_in_sight: was_in_sight,
                is_recently_hit: was_recently_hit,
            },
            PlayerHintState::Held {
                is_in_sight,
                is_recently_hit,
            },
        ) => {
            let mut changes = Vec::new();
            if is_in_sight && !was_in_sight {
                changes.push(PerceptionChange::RegainedSight);
            }
            if was_in_sight && !is_in_sight {
                changes.push(PerceptionChange::LostSight);
            }
            if is_recently_hit && !was_recently_hit {
                changes.push(PerceptionChange::Hit);
            }
            changes
        }
    }
}

pub(super) fn plugin(app: &mut App) {
    app.add_observer(on_action_took_effect)
        .add_observer(on_motion_finished)
        .add_systems(Update, record_timeline.in_set(InGameSystems::Measure));
}

/// Records the inspected character's motion and motion behavior, its hint about the player and
/// its decisions in its [`TimelineRecord`].
fn record_timeline(
    virtual_time: Res<Time<Virtual>>,
    inspected_character: Single<(Entity, &Brain, Option<&ScoreTrace>), With<Inspector>>,
    players: Query<(), With<Player>>,
    known_targets: KnownTargets,
    mut timeline_record: Single<&mut TimelineRecord>,
) {
    let (character, brain, score_trace) = *inspected_character;
    let now = virtual_time.elapsed_secs();
    let player_hint = known_targets
        .hints(character)
        .find(|hint| players.contains(hint.subject()))
        .map_or(PlayerHintState::Absent, |hint| PlayerHintState::Held {
            is_in_sight: hint.is_in_sight(),
            is_recently_hit: hint.is_recently_hit(),
        });
    timeline_record.record_motion(brain.motion(), now);
    timeline_record.record_motion_behavior(brain.motion_behavior(), now);
    timeline_record.record_player_hint(player_hint, now);
    if let Some(score_trace) = score_trace {
        timeline_record.record_decision(score_trace, brain);
    }
    timeline_record.drop_records_before_window(now);
}

/// Records a finite motion of the inspected character that ended.
fn on_motion_finished(
    finished: On<MotionFinished>,
    virtual_time: Res<Time<Virtual>>,
    inspected_characters: Query<(), With<Inspector>>,
    mut timeline_record: Single<&mut TimelineRecord>,
) {
    if inspected_characters.contains(finished.character) {
        timeline_record.record_motion_end(finished.key, virtual_time.elapsed_secs());
    }
}

/// Records a use by the inspected character that took effect.
fn on_action_took_effect(
    took_effect: On<ActionTookEffect>,
    virtual_time: Res<Time<Virtual>>,
    inspected_characters: Query<(), With<Inspector>>,
    mut timeline_record: Single<&mut TimelineRecord>,
) {
    if inspected_characters.contains(took_effect.holder) {
        timeline_record.record_action_use(took_effect.key, virtual_time.elapsed_secs());
    }
}
