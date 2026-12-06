use std::collections::VecDeque;

use bevy::feathers::constants::size;
use bevy::feathers::containers::flex_spacer;
use bevy::prelude::*;

use super::collapsible::collapsible_panel;
use super::colors::{GRAY, GREEN, RED, motion_color};
use super::inspector::{Inspector, InspectorOf};
use super::widgets::{dim_label, mono_text, row_name};
use crate::prelude::*;

/// Seconds of game time the timeline shows, ending now.
const TIMELINE_SPAN: f32 = 12.0;

const LANE_HEIGHT: Val = Val::Px(14.0);

/// Width of the column naming each lane.
const LANE_NAME_WIDTH: Val = Val::Px(72.0);

const LANE_TRACK_COLOR: Color = Color::srgba(1.0, 1.0, 1.0, 0.05);

/// Dark, so a motion's name reads on its bar's color.
const BAR_TEXT_COLOR: Color = Color::srgba(0.0, 0.0, 0.0, 0.85);

/// The line closing each bar's right end, so bars of similar colors stay apart.
const BAR_END_COLOR: Color = Color::srgba(0.0, 0.0, 0.0, 0.6);

const USE_TICK_WIDTH: Val = Val::Px(2.0);

/// Width of the box a perception glyph is centered in, in logical pixels.
const PERCEPTION_GLYPH_WIDTH: f32 = 10.0;

/// Where the workbench docks the timeline: along its bottom edge, between the side panels and the
/// inspector, so neither pushes it off screen.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct TimelineDock;

/// Links the timeline panel to the inspector whose character it records, so it closes with the
/// inspector.
#[derive(Component, Clone, Copy, Debug)]
#[relationship(relationship_target = InspectorTimeline)]
pub(super) struct TimelineOf {
    inspector: Entity,
}

/// The timeline panel recording this inspector's character.
#[derive(Component, Debug)]
#[relationship_target(relationship = TimelineOf, linked_spawn)]
pub(super) struct InspectorTimeline(Entity);

/// What happened to the inspected character over the last [`TIMELINE_SPAN`] seconds, recorded from
/// when its timeline panel opened.
#[derive(Component, Clone, Debug, Default)]
pub(super) struct TimelineRecord {
    motion_spans: VecDeque<MotionSpan>,
    action_uses: VecDeque<RecordedActionUse>,
    perception_changes: VecDeque<RecordedPerceptionChange>,
    player_hint: PlayerHintState,
}

/// A stretch of game time over which the motion slot held one motion, or stayed empty. It lasts
/// until the next span starts.
#[derive(Clone, Copy, Debug)]
struct MotionSpan {
    motion: Option<MotionKey>,
    started_at: f32,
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
    fn glyph(self) -> &'static str {
        match self {
            Self::Noticed | Self::RegainedSight => "▲",
            Self::LostSight => "□",
            Self::Forgot => "×",
            Self::Hit => "■",
        }
    }

    fn color(self) -> Color {
        match self {
            Self::Noticed | Self::RegainedSight => GREEN.bright,
            Self::LostSight | Self::Hit => RED.bright,
            Self::Forgot => GRAY.bright,
        }
    }
}

/// A lane of the timeline.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TimelineLane {
    Motion,
    Action,
    Perception,
}

/// What a node in a [`TimelineLane`] shows.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LaneMark {
    /// A bar over the time a motion ran.
    MotionBar { motion: MotionKey },
    /// A tick where a use took effect, named until the next one.
    ActionUse { key: ActionKey },
    /// A glyph where the hint about the player changed.
    Perception { change: PerceptionChange },
}

/// Where a [`LaneMark`] sits in its lane, as fractions of the lane's width.
#[derive(Clone, Copy, Debug)]
struct LaneMarkLayout {
    mark: LaneMark,
    left: f32,
    width: f32,
}

impl LaneMarkLayout {
    fn node_left(self) -> Val {
        percent(self.left * 100.0)
    }

    /// A perception glyph keeps its own width; the other marks span their stretch of the lane.
    fn node_width(self) -> Val {
        match self.mark {
            LaneMark::MotionBar { .. } | LaneMark::ActionUse { .. } => percent(self.width * 100.0),
            LaneMark::Perception { .. } => px(PERCEPTION_GLYPH_WIDTH),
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
        while self
            .motion_spans
            .get(1)
            .is_some_and(|next_span| next_span.started_at <= window_start)
        {
            self.motion_spans.pop_front();
        }
        while self
            .action_uses
            .get(1)
            .is_some_and(|next_use| next_use.took_effect_at <= window_start)
        {
            self.action_uses.pop_front();
        }
        while self
            .perception_changes
            .front()
            .is_some_and(|change| change.happened_at < window_start)
        {
            self.perception_changes.pop_front();
        }
    }

    /// The marks `lane` shows, clipped to the timeline's window.
    fn lay_out_lane(&self, lane: TimelineLane, now: f32) -> Vec<LaneMarkLayout> {
        let window_start = now - TIMELINE_SPAN;
        let lay_out = |mark, started_at: f32, ended_at: f32| {
            let shown_start = started_at.max(window_start);
            LaneMarkLayout {
                mark,
                left: (shown_start - window_start) / TIMELINE_SPAN,
                width: (ended_at - shown_start) / TIMELINE_SPAN,
            }
        };
        match lane {
            TimelineLane::Motion => {
                let ends = self
                    .motion_spans
                    .iter()
                    .skip(1)
                    .map(|next_span| next_span.started_at)
                    .chain([now]);
                self.motion_spans
                    .iter()
                    .zip(ends)
                    .filter_map(|(span, ended_at)| {
                        let motion = span.motion?;
                        let mark = LaneMark::MotionBar { motion };
                        Some(lay_out(mark, span.started_at, ended_at))
                    })
                    .collect()
            }
            TimelineLane::Action => {
                let ends = self
                    .action_uses
                    .iter()
                    .skip(1)
                    .map(|next_use| next_use.took_effect_at)
                    .chain([now]);
                self.action_uses
                    .iter()
                    .zip(ends)
                    .filter(|(action_use, _)| action_use.took_effect_at >= window_start)
                    .map(|(action_use, ended_at)| {
                        let mark = LaneMark::ActionUse {
                            key: action_use.key,
                        };
                        lay_out(mark, action_use.took_effect_at, ended_at)
                    })
                    .collect()
            }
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

/// Opens a timeline panel for each inspector without one.
pub(super) fn match_timeline_to_inspector(
    mut commands: Commands,
    docks: Query<Entity, With<TimelineDock>>,
    inspectors_without_timeline: Query<Entity, (With<InspectorOf>, Without<InspectorTimeline>)>,
) {
    let Some(dock) = docks.iter().next() else {
        return;
    };
    for inspector in &inspectors_without_timeline {
        commands.spawn_scene(timeline_panel(dock, inspector));
    }
}

/// Records the inspected character's motion and its hint about the player in its
/// [`TimelineRecord`].
pub(super) fn record_timeline(
    virtual_time: Res<Time<Virtual>>,
    inspected_character: Single<(Entity, &Brain), With<Inspector>>,
    players: Query<(), With<Player>>,
    known_targets: KnownTargets,
    mut timeline_records: Query<&mut TimelineRecord>,
) {
    let (character, brain) = *inspected_character;
    let now = virtual_time.elapsed_secs();
    let player_hint = known_targets
        .hints(character)
        .find(|hint| players.contains(hint.subject()))
        .map_or(PlayerHintState::Absent, |hint| PlayerHintState::Held {
            is_in_sight: hint.is_in_sight(),
            is_recently_hit: hint.is_recently_hit(),
        });
    for mut timeline_record in &mut timeline_records {
        timeline_record.record_motion(brain.motion(), now);
        timeline_record.record_player_hint(player_hint, now);
        timeline_record.drop_records_before_window(now);
    }
}

/// Records a use by the inspected character that took effect.
pub(super) fn on_action_took_effect(
    took_effect: On<ActionTookEffect>,
    virtual_time: Res<Time<Virtual>>,
    inspected_characters: Query<(), With<Inspector>>,
    mut timeline_records: Query<&mut TimelineRecord>,
) {
    if !inspected_characters.contains(took_effect.holder) {
        return;
    }
    for mut timeline_record in &mut timeline_records {
        timeline_record.record_action_use(took_effect.key, virtual_time.elapsed_secs());
    }
}

/// Lays out each lane from the [`TimelineRecord`], rebuilding a lane's marks when what they show
/// changes.
pub(super) fn refresh_timeline(
    mut commands: Commands,
    virtual_time: Res<Time<Virtual>>,
    timeline_record: Single<&TimelineRecord>,
    lanes: Query<(Entity, &TimelineLane, Option<&Children>)>,
    mut lane_marks: Query<(&LaneMark, &mut Node)>,
) {
    let now = virtual_time.elapsed_secs();
    for (lane, &timeline_lane, marks) in &lanes {
        let layouts = timeline_record.lay_out_lane(timeline_lane, now);
        let marks = marks.map_or(&[][..], |marks| &marks[..]);
        let marks_match_layouts = marks.len() == layouts.len()
            && marks.iter().zip(&layouts).all(|(&mark, layout)| {
                lane_marks
                    .get(mark)
                    .is_ok_and(|(lane_mark, _)| *lane_mark == layout.mark)
            });
        if !marks_match_layouts {
            commands.entity(lane).despawn_related::<Children>();
            for &layout in &layouts {
                spawn_lane_mark(&mut commands, lane, layout);
            }
            continue;
        }
        for (&mark, layout) in marks.iter().zip(&layouts) {
            if let Ok((_, mut node)) = lane_marks.get_mut(mark) {
                let left = layout.node_left();
                let width = layout.node_width();
                if node.left != left || node.width != width {
                    node.left = left;
                    node.width = width;
                }
            }
        }
    }
}

fn spawn_lane_mark(commands: &mut Commands, lane: Entity, layout: LaneMarkLayout) {
    match layout.mark {
        LaneMark::MotionBar { motion } => commands.spawn_scene(motion_bar(lane, layout, motion)),
        LaneMark::ActionUse { key } => commands.spawn_scene(action_use_tick(lane, layout, key)),
        LaneMark::Perception { change } => {
            commands.spawn_scene(perception_glyph(lane, layout, change))
        }
    };
}

fn timeline_panel(dock: Entity, inspector: Entity) -> impl Scene {
    let timeline_of = TimelineOf { inspector };
    let window_start_label = format!("-{TIMELINE_SPAN:.0} s");
    bsn! {
        @collapsible_panel("Timeline", bsn_list! {
            @lane("motion", TimelineLane::Motion)
            --
            @lane("action", TimelineLane::Action)
            --
            @lane("perception", TimelineLane::Perception)
            --
            Node {
                padding: UiRect::left(LANE_NAME_WIDTH),
            }
            Children [
                @dim_label(window_start_label, size::EXTRA_SMALL_FONT)
                --
                @flex_spacer()
                --
                @dim_label("now", size::EXTRA_SMALL_FONT)
            ]
            --
            Node {
                padding: UiRect::left(LANE_NAME_WIDTH),
                column_gap: px(12),
                flex_wrap: FlexWrap::Wrap,
            }
            Children [
                @legend_entry("\u{2502}", Color::WHITE, "action took effect")
                --
                @legend_entry(
                    PerceptionChange::Noticed.glyph(),
                    PerceptionChange::Noticed.color(),
                    "noticed or regained sight",
                )
                --
                @legend_entry(
                    PerceptionChange::LostSight.glyph(),
                    PerceptionChange::LostSight.color(),
                    "lost sight",
                )
                --
                @legend_entry(PerceptionChange::Hit.glyph(), PerceptionChange::Hit.color(), "hit")
                --
                @legend_entry(
                    PerceptionChange::Forgot.glyph(),
                    PerceptionChange::Forgot.color(),
                    "forgot",
                )
            ]
        })
        ~{timeline_of}
        TimelineRecord
        ChildOf(dock)
        Node {
            width: percent(100),
        }
    }
}

/// A row of the timeline named `name` on its left, with the track of `timeline_lane`.
fn lane(name: &'static str, timeline_lane: TimelineLane) -> impl Scene {
    bsn! {
        Node {
            align_items: AlignItems::Center,
        }
        Children [
            @row_name(name, size::SMALL_FONT, LANE_NAME_WIDTH)
            --
            ~{timeline_lane}
            Node {
                flex_grow: 1.0,
                height: LANE_HEIGHT,
            }
            BackgroundColor(LANE_TRACK_COLOR)
        ]
    }
}

fn legend_entry(glyph: &'static str, color: Color, meaning: &'static str) -> impl Scene {
    bsn! {
        Node {
            align_items: AlignItems::Center,
            column_gap: px(4),
        }
        Children [
            @mono_text(size::EXTRA_SMALL_FONT)
            Text(glyph)
            TextColor(color)
            --
            @dim_label(meaning, size::EXTRA_SMALL_FONT)
        ]
    }
}

fn motion_bar(lane: Entity, layout: LaneMarkLayout, motion: MotionKey) -> impl Scene {
    bsn! {
        ~{layout.mark}
        ChildOf(lane)
        Node {
            position_type: PositionType::Absolute,
            left: {layout.node_left()},
            width: {layout.node_width()},
            height: percent(100),
            align_items: AlignItems::Center,
            padding: UiRect::left(px(3)),
            border: UiRect::right(px(1)),
            overflow: Overflow::clip(),
        }
        BackgroundColor({motion_color(motion).base})
        BorderColor::all(BAR_END_COLOR)
        Pickable::IGNORE
        Children [
            @mono_text(size::EXTRA_SMALL_FONT)
            Text({motion.name()})
            TextColor(BAR_TEXT_COLOR)
            TextLayout {
                linebreak: LineBreak::NoWrap,
            }
        ]
    }
}

fn action_use_tick(lane: Entity, layout: LaneMarkLayout, key: ActionKey) -> impl Scene {
    bsn! {
        ~{layout.mark}
        ChildOf(lane)
        Node {
            position_type: PositionType::Absolute,
            left: {layout.node_left()},
            width: {layout.node_width()},
            height: percent(100),
            align_items: AlignItems::Center,
            padding: UiRect::left(px(3)),
            border: UiRect::left(USE_TICK_WIDTH),
            overflow: Overflow::clip(),
        }
        BorderColor::all(Color::WHITE)
        Pickable::IGNORE
        Children [
            @mono_text(size::EXTRA_SMALL_FONT)
            Text({key.to_string()})
            TextLayout {
                linebreak: LineBreak::NoWrap,
            }
        ]
    }
}

/// The glyph of `change`, centered on its moment.
fn perception_glyph(lane: Entity, layout: LaneMarkLayout, change: PerceptionChange) -> impl Scene {
    bsn! {
        ~{layout.mark}
        ChildOf(lane)
        @mono_text(size::SMALL_FONT)
        Text({change.glyph()})
        TextColor({change.color()})
        TextLayout {
            justify: Justify::Center,
        }
        Node {
            position_type: PositionType::Absolute,
            left: {layout.node_left()},
            width: {layout.node_width()},
            margin: UiRect::left(px(-PERCEPTION_GLYPH_WIDTH / 2.0)),
        }
    }
}
