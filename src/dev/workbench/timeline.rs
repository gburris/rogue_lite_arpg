use std::collections::VecDeque;

use bevy::feathers::constants::size;
use bevy::feathers::containers::flex_spacer;
use bevy::prelude::*;

use super::collapsible::collapsible_panel;
use super::colors::motion_color;
use super::inspector::{Inspector, InspectorOf};
use super::widgets::{dim_label, mono_text, row_name};
use crate::prelude::*;

/// Seconds of game time the timeline shows, ending now.
const TIMELINE_SPAN: f32 = 12.0;

const LANE_HEIGHT: Val = Val::Px(14.0);

/// Width of the column naming each lane.
const LANE_NAME_WIDTH: Val = Val::Px(52.0);

const LANE_TRACK_COLOR: Color = Color::srgba(1.0, 1.0, 1.0, 0.05);

/// Dark, so a motion's name reads on its bar's color.
const BAR_TEXT_COLOR: Color = Color::srgba(0.0, 0.0, 0.0, 0.85);

/// The line closing each bar's right end, so bars of similar colors stay apart.
const BAR_END_COLOR: Color = Color::srgba(0.0, 0.0, 0.0, 0.6);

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

/// What the inspected character's motion slot held over the last [`TIMELINE_SPAN`] seconds,
/// recorded from when its timeline panel opened.
#[derive(Component, Clone, Debug, Default)]
pub(super) struct TimelineRecord {
    motion_spans: VecDeque<MotionSpan>,
}

/// A stretch of game time over which the motion slot held one motion, or stayed empty. It lasts
/// until the next span starts.
#[derive(Clone, Copy, Debug)]
struct MotionSpan {
    motion: Option<MotionKey>,
    started_at: f32,
}

/// The timeline's lane of motion bars.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct MotionLane;

/// A bar in the [`MotionLane`] for one [`MotionSpan`].
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct MotionBar {
    motion: MotionKey,
}

/// Where a [`MotionBar`] sits in its lane, as fractions of the lane's width.
#[derive(Clone, Copy, Debug)]
struct MotionBarLayout {
    motion: MotionKey,
    left: f32,
    width: f32,
}

impl TimelineRecord {
    /// Starts a new span when `motion` differs from the last one, and drops spans that ended
    /// before the timeline's window.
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
        let window_start = now - TIMELINE_SPAN;
        while self
            .motion_spans
            .get(1)
            .is_some_and(|next_span| next_span.started_at <= window_start)
        {
            self.motion_spans.pop_front();
        }
    }

    /// A bar for each span that held a motion, clipped to the timeline's window.
    fn lay_out_motion_bars(&self, now: f32) -> Vec<MotionBarLayout> {
        let window_start = now - TIMELINE_SPAN;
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
                let shown_start = span.started_at.max(window_start);
                Some(MotionBarLayout {
                    motion,
                    left: (shown_start - window_start) / TIMELINE_SPAN,
                    width: (ended_at - shown_start) / TIMELINE_SPAN,
                })
            })
            .collect()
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

/// Records the inspected character's motion in its [`TimelineRecord`].
pub(super) fn record_timeline(
    virtual_time: Res<Time<Virtual>>,
    inspected_character: Single<&Brain, With<Inspector>>,
    mut timeline_records: Query<&mut TimelineRecord>,
) {
    let motion = inspected_character.motion();
    for mut timeline_record in &mut timeline_records {
        timeline_record.record_motion(motion, virtual_time.elapsed_secs());
    }
}

/// Lays out the motion lane from the [`TimelineRecord`], rebuilding its bars when the motions
/// they show change.
pub(super) fn refresh_timeline(
    mut commands: Commands,
    virtual_time: Res<Time<Virtual>>,
    timeline_record: Single<&TimelineRecord>,
    motion_lane: Single<(Entity, Option<&Children>), With<MotionLane>>,
    mut motion_bars: Query<(&MotionBar, &mut Node)>,
) {
    let layouts = timeline_record.lay_out_motion_bars(virtual_time.elapsed_secs());
    let (motion_lane, bars) = *motion_lane;
    let bars = bars.map_or(&[][..], |bars| &bars[..]);
    let bars_match_layouts = bars.len() == layouts.len()
        && bars.iter().zip(&layouts).all(|(&bar, layout)| {
            motion_bars
                .get(bar)
                .is_ok_and(|(motion_bar, _)| motion_bar.motion == layout.motion)
        });
    if !bars_match_layouts {
        commands.entity(motion_lane).despawn_related::<Children>();
        for &layout in &layouts {
            commands.spawn_scene(motion_bar(motion_lane, layout));
        }
        return;
    }
    for (&bar, layout) in bars.iter().zip(&layouts) {
        if let Ok((_, mut node)) = motion_bars.get_mut(bar) {
            let left = percent(layout.left * 100.0);
            let width = percent(layout.width * 100.0);
            if node.left != left || node.width != width {
                node.left = left;
                node.width = width;
            }
        }
    }
}

fn timeline_panel(dock: Entity, inspector: Entity) -> impl Scene {
    let timeline_of = TimelineOf { inspector };
    let window_start_label = format!("-{TIMELINE_SPAN:.0} s");
    bsn! {
        @collapsible_panel("Timeline", bsn_list! {
            @lane("motion")
            Children [
                MotionLane
                Node {
                    flex_grow: 1.0,
                    height: LANE_HEIGHT,
                }
                BackgroundColor(LANE_TRACK_COLOR)
            ]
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
        })
        ~{timeline_of}
        TimelineRecord
        ChildOf(dock)
        Node {
            width: percent(100),
        }
    }
}

/// A row of the timeline named `name` on its left; its lane goes in as a child.
fn lane(name: &'static str) -> impl Scene {
    bsn! {
        Node {
            align_items: AlignItems::Center,
        }
        Children [
            @row_name(name, size::SMALL_FONT, LANE_NAME_WIDTH)
        ]
    }
}

fn motion_bar(lane: Entity, layout: MotionBarLayout) -> impl Scene {
    let motion_bar = MotionBar {
        motion: layout.motion,
    };
    bsn! {
        ~{motion_bar}
        ChildOf(lane)
        Node {
            position_type: PositionType::Absolute,
            left: {percent(layout.left * 100.0)},
            width: {percent(layout.width * 100.0)},
            height: percent(100),
            align_items: AlignItems::Center,
            padding: UiRect::left(px(3)),
            border: UiRect::right(px(1)),
            overflow: Overflow::clip(),
        }
        BackgroundColor({motion_color(layout.motion).base})
        BorderColor::all(BAR_END_COLOR)
        Pickable::IGNORE
        Children [
            @mono_text(size::EXTRA_SMALL_FONT)
            Text({layout.motion.name()})
            TextColor(BAR_TEXT_COLOR)
            TextLayout {
                linebreak: LineBreak::NoWrap,
            }
        ]
    }
}
