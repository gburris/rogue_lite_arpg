use std::collections::VecDeque;

use bevy::feathers::constants::size;
use bevy::feathers::containers::flex_spacer;
use bevy::prelude::*;

use super::collapsible::collapsible_panel;
use super::colors::{BLUE, GRAY, GREEN, ORANGE, PINK, RED, motion_color};
use super::inspector::InspectorOf;
use super::timeline_record::{PerceptionChange, TIMELINE_SPAN, TimelineRecord};
use super::widgets::{dim_label, mono_text, row_name};
use crate::prelude::*;

/// Height of a lane, in logical pixels.
const LANE_HEIGHT: f32 = 14.0;

/// Width of the column naming each lane.
const LANE_NAME_WIDTH: Val = Val::Px(72.0);

const LANE_TRACK_COLOR: Color = Color::srgba(1.0, 1.0, 1.0, 0.05);

/// Dark, so a motion's name reads on its bar's color.
const BAR_TEXT_COLOR: Color = Color::srgba(0.0, 0.0, 0.0, 0.85);

/// The line closing each bar's right end, so bars of similar colors stay apart.
const BAR_END_COLOR: Color = Color::srgba(0.0, 0.0, 0.0, 0.6);

/// The outline on each side of a tick on the motion lane, so it stands out from bars of any color.
const TICK_OUTLINE: UiRect = UiRect::horizontal(Val::Px(1.0));

const USE_TICK_WIDTH: Val = Val::Px(2.0);

/// Width of a finite motion's end tick, with its dark outline, in logical pixels.
const MOTION_END_TICK_WIDTH: f32 = 4.0;

/// How far the ticks on the motion lane and the scrub cursor reach above and below their lane, in
/// logical pixels.
const LANE_OVERHANG: f32 = 3.0;

/// Width of the scrub cursor, in logical pixels.
const SCRUB_CURSOR_WIDTH: f32 = 2.0;

/// Width of a flip-flop tick, with its dark outline, in logical pixels.
const FLIP_FLOP_TICK_WIDTH: f32 = 5.0;

/// The legend's glyph for a tick.
const TICK_GLYPH: &str = "\u{2502}";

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
    /// A tick where a finite motion ended, drawn over the bars.
    MotionEnd { motion: MotionKey },
    /// A tick where the motion behavior flip-flopped; see
    /// [`TimelineRecord::record_motion_behavior`].
    FlipFlop,
    /// A tick where a use took effect, named until the next one.
    ActionUse { key: ActionKey },
    /// A glyph where the hint about the player changed.
    Perception { change: PerceptionChange },
    /// A line at the [`TimelineScrub`] time.
    ScrubCursor,
}

/// The moment of game time the timeline is scrubbed to, set by pressing a lane while the game is
/// paused. The inspector's behavior list shows the decision made then. It is removed when the game
/// resumes.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct TimelineScrub {
    pub(super) time: f32,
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

    /// Bars and use ticks span their stretch of the lane; the other marks keep a fixed width.
    fn node_width(self) -> Val {
        match self.fixed_width() {
            Some(fixed_width) => px(fixed_width),
            None => percent(self.width * 100.0),
        }
    }

    /// The width in logical pixels of a mark that keeps one, whatever its stretch of the lane.
    fn fixed_width(self) -> Option<f32> {
        match self.mark {
            LaneMark::MotionBar { .. } | LaneMark::ActionUse { .. } => None,
            LaneMark::MotionEnd { .. } => Some(MOTION_END_TICK_WIDTH),
            LaneMark::FlipFlop => Some(FLIP_FLOP_TICK_WIDTH),
            LaneMark::ScrubCursor => Some(SCRUB_CURSOR_WIDTH),
            LaneMark::Perception { .. } => Some(PERCEPTION_GLYPH_WIDTH),
        }
    }

    /// The left margin that centers a fixed-width mark on its moment.
    fn centering_margin(self) -> UiRect {
        UiRect::left(px(-self.fixed_width().unwrap_or(0.0) / 2.0))
    }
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

/// Where `time` falls in the timeline's window ending at `now`: 0 at its start and 1 at `now`.
fn fraction_of_window(time: f32, now: f32) -> f32 {
    (time - (now - TIMELINE_SPAN)) / TIMELINE_SPAN
}

/// The time `fraction` of the way through the timeline's window ending at `now`.
fn time_at_fraction_of_window(fraction: f32, now: f32) -> f32 {
    now - TIMELINE_SPAN * (1.0 - fraction)
}

/// The marks `lane` shows from `timeline_record`, clipped to the timeline's window.
fn lay_out_lane(
    timeline_record: &TimelineRecord,
    lane: TimelineLane,
    now: f32,
) -> Vec<LaneMarkLayout> {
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
            let motion_spans = timeline_record.motion_spans();
            let bars = pair_with_next_start(motion_spans, |span| span.started_at, now).filter_map(
                |(span, ended_at)| {
                    let mark = LaneMark::MotionBar {
                        motion: span.motion?,
                    };
                    Some(lay_out(mark, span.started_at, ended_at))
                },
            );
            let end_ticks = timeline_record.motion_ends().iter().map(|motion_end| {
                let mark = LaneMark::MotionEnd {
                    motion: motion_end.motion,
                };
                lay_out(mark, motion_end.ended_at, motion_end.ended_at)
            });
            let flip_flop_ticks =
                timeline_record
                    .flip_flop_times()
                    .iter()
                    .map(|&flip_flopped_at| {
                        lay_out(LaneMark::FlipFlop, flip_flopped_at, flip_flopped_at)
                    });
            bars.chain(end_ticks).chain(flip_flop_ticks).collect()
        }
        TimelineLane::Action => pair_with_next_start(
            timeline_record.action_uses(),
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
        TimelineLane::Perception => timeline_record
            .perception_changes()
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

/// Pairs each of `records` with the time the next one starts, or `now` for the last.
fn pair_with_next_start<T>(
    records: &VecDeque<T>,
    start_of: impl Fn(&T) -> f32,
    now: f32,
) -> impl Iterator<Item = (&T, f32)> {
    let ends = records.iter().skip(1).map(start_of).chain([now]);
    records.iter().zip(ends)
}

/// While the game is paused, scrubs the timeline to the moment under a press on a lane.
fn on_lane_pressed(
    mut press: On<PointerPress>,
    mut commands: Commands,
    dev_pause_state: Res<DevPauseState>,
    virtual_time: Res<Time<Virtual>>,
    lanes: Query<(&ComputedNode, &UiGlobalTransform), With<TimelineLane>>,
    timelines: Query<Entity, With<TimelineRecord>>,
) {
    press.propagate(false);
    if *dev_pause_state != DevPauseState::Paused {
        return;
    }
    let Ok((lane_node, lane_transform)) = lanes.get(press.entity) else {
        return;
    };
    let to_logical = lane_node.inverse_scale_factor();
    let lane_width = lane_node.size().x * to_logical;
    let lane_left = lane_transform.translation.x * to_logical - lane_width / 2.0;
    let fraction = ((press.pointer.position.x - lane_left) / lane_width).clamp(0.0, 1.0);
    let time = time_at_fraction_of_window(fraction, virtual_time.elapsed_secs());
    for timeline in &timelines {
        commands.entity(timeline).insert(TimelineScrub { time });
    }
}

/// Ends scrubbing once the game is no longer paused.
pub(super) fn clear_scrub_unless_paused(
    mut commands: Commands,
    dev_pause_state: Res<DevPauseState>,
    scrubbed_timelines: Query<Entity, With<TimelineScrub>>,
) {
    if *dev_pause_state == DevPauseState::Paused {
        return;
    }
    for timeline in &scrubbed_timelines {
        commands.entity(timeline).remove::<TimelineScrub>();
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

/// Lays out each lane from the [`TimelineRecord`], rebuilding a lane's marks when what they show
/// changes.
pub(super) fn refresh_timeline(
    mut commands: Commands,
    virtual_time: Res<Time<Virtual>>,
    timeline: Single<(&TimelineRecord, Option<&TimelineScrub>)>,
    lanes: Query<(Entity, &TimelineLane, Option<&Children>)>,
    mut lane_marks: Query<(&LaneMark, &mut Node)>,
) {
    let now = virtual_time.elapsed_secs();
    let (timeline_record, scrub) = *timeline;
    let scrub_cursor = scrub.map(|scrub| LaneMarkLayout {
        mark: LaneMark::ScrubCursor,
        left: fraction_of_window(scrub.time, now),
        width: 0.0,
    });
    for (lane, &timeline_lane, marks) in &lanes {
        let mut layouts = lay_out_lane(timeline_record, timeline_lane, now);
        layouts.extend(scrub_cursor);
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
        LaneMark::MotionEnd { .. } => {
            commands.spawn_scene(overhanging_tick(lane, layout, PINK.bright, TICK_OUTLINE))
        }
        LaneMark::FlipFlop => {
            commands.spawn_scene(overhanging_tick(lane, layout, ORANGE.bright, TICK_OUTLINE))
        }
        LaneMark::ActionUse { key } => commands.spawn_scene(action_use_tick(lane, layout, key)),
        LaneMark::Perception { change } => {
            commands.spawn_scene(perception_glyph(lane, layout, change))
        }
        LaneMark::ScrubCursor => {
            commands.spawn_scene(overhanging_tick(lane, layout, BLUE.bright, UiRect::ZERO))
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
                @legend_entry(TICK_GLYPH, PINK.bright, "finite motion ended")
                --
                @legend_entry(TICK_GLYPH, ORANGE.bright, "flip-flop")
                --
                @legend_entry(TICK_GLYPH, Color::WHITE, "action took effect")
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
                height: px(LANE_HEIGHT),
            }
            BackgroundColor(LANE_TRACK_COLOR)
            on(on_lane_pressed)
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

/// A tick reaching [`LANE_OVERHANG`] past its lane above and below, with a dark `outline`.
fn overhanging_tick(
    lane: Entity,
    layout: LaneMarkLayout,
    color: Color,
    outline: UiRect,
) -> impl Scene {
    bsn! {
        ~{layout.mark}
        ChildOf(lane)
        Node {
            position_type: PositionType::Absolute,
            left: {layout.node_left()},
            width: {layout.node_width()},
            top: px(-LANE_OVERHANG),
            height: px(LANE_HEIGHT + 2.0 * LANE_OVERHANG),
            margin: {layout.centering_margin()},
            border: {outline},
        }
        BackgroundColor(color)
        BorderColor::all(BAR_END_COLOR)
        Pickable::IGNORE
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
            margin: {layout.centering_margin()},
        }
        Pickable::IGNORE
    }
}
