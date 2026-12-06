use bevy::feathers::constants::size;
use bevy::feathers::containers::flex_spacer;
use bevy::prelude::*;

use super::collapsible::collapsible_panel;
use super::colors::{PINK, motion_color};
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

const USE_TICK_WIDTH: Val = Val::Px(2.0);

/// Width of a finite motion's end tick, with its dark outline.
const MOTION_END_TICK_WIDTH: Val = Val::Px(4.0);

/// How far a finite motion's end tick reaches above and below its lane, in logical pixels, so it
/// stands out from bars of any color.
const MOTION_END_TICK_OVERHANG: f32 = 3.0;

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
    /// A tick where a use took effect, named until the next one.
    ActionUse { key: ActionKey },
    /// A glyph where the hint about the player changed.
    Perception { change: PerceptionChange },
}

/// Where a [`LaneMark`] sits in its lane, as fractions of the lane's width.
#[derive(Clone, Copy, Debug)]
pub(super) struct LaneMarkLayout {
    pub(super) mark: LaneMark,
    pub(super) left: f32,
    pub(super) width: f32,
}

impl LaneMarkLayout {
    fn node_left(self) -> Val {
        percent(self.left * 100.0)
    }

    /// A perception glyph keeps its own width; the other marks span their stretch of the lane.
    fn node_width(self) -> Val {
        match self.mark {
            LaneMark::MotionBar { .. } | LaneMark::ActionUse { .. } => percent(self.width * 100.0),
            LaneMark::MotionEnd { .. } => MOTION_END_TICK_WIDTH,
            LaneMark::Perception { .. } => px(PERCEPTION_GLYPH_WIDTH),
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
        LaneMark::MotionEnd { .. } => commands.spawn_scene(motion_end_tick(lane, layout)),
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
                @legend_entry("\u{2502}", PINK.bright, "finite motion ended")
                --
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
                height: px(LANE_HEIGHT),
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

fn motion_end_tick(lane: Entity, layout: LaneMarkLayout) -> impl Scene {
    bsn! {
        ~{layout.mark}
        ChildOf(lane)
        Node {
            position_type: PositionType::Absolute,
            left: {layout.node_left()},
            width: {layout.node_width()},
            top: px(-MOTION_END_TICK_OVERHANG),
            height: px(LANE_HEIGHT + 2.0 * MOTION_END_TICK_OVERHANG),
            margin: UiRect::left(px(-2)),
            border: UiRect::horizontal(px(1)),
        }
        BackgroundColor({PINK.bright})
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
            margin: UiRect::left(px(-PERCEPTION_GLYPH_WIDTH / 2.0)),
        }
    }
}
