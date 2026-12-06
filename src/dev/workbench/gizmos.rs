use std::f32::consts::TAU;

use avian2d::prelude::PhysicsGizmos;
use bevy::prelude::*;

use super::colors::{GRAY, GREEN, RED, SLATE, fade, motion_color, read_awareness};
use super::flip_flop::{self, DecisionGizmos};
use super::layers::{DebugLayer, layer_is_shown};
use super::motion_gizmos::{self, HomeGizmos, MotionGizmos};
use super::reach_gizmos::{self, ReachGizmos};
use super::selection::Selection;
use crate::prelude::*;

/// Width of every workbench gizmo line, in screen pixels.
const LINE_WIDTH: f32 = 2.0;

/// Triangles in each rounded joint, enough to hide the notches where segments meet.
const ROUND_JOINT_RESOLUTION: u32 = 4;

/// The dashes of [`UntrackedHintGizmos`], in line widths.
const UNTRACKED_HINT_LINE_STYLE: GizmoLineStyle = GizmoLineStyle::Dashed {
    gap_scale: 2.0,
    line_scale: 3.0,
};

/// How far the dash pattern moves per period of dash and gap, in the units of
/// [`GizmoLineConfig::animation_offset`].
const ANIMATION_OFFSET_PER_DASH_PERIOD: f32 = 2.0;

/// Dash periods per second that an untracked hint's dashed lines move from the hint toward its
/// subject.
const UNTRACKED_HINT_DASH_PERIODS_PER_SECOND: f32 = 1.0;

/// Segments in a vision cone's arc. Even, so the outline can start and end at the arc's middle.
const CONE_ARC_SEGMENTS: usize = 32;

pub(super) const CIRCLE_RESOLUTION: u32 = 64;

/// Half the width and height of the ring at a hint, flattened to lie on the ground.
const HINT_RING_HALF_SIZE: Vec2 = Vec2::new(12.0, 5.0);

/// Half the width and height of the activity ring under a character's feet.
pub(super) const ACTIVITY_RING_HALF_SIZE: Vec2 = Vec2::new(15.0, 6.0);

/// Width of the activity rings' lines, in screen pixels: wider than [`LINE_WIDTH`], since the
/// rings are read at a glance across a crowd.
const ACTIVITY_RING_LINE_WIDTH: f32 = 3.0;

/// The share of each dash period that a dashed ring's dash fills.
const DASH_SHARE_OF_PERIOD: f32 = 0.6;

/// How a ring splits into dashes: `dashes_per_turn` in a full turn, each filling `dash_share` of
/// its period, so a share of 1 draws a solid ring.
#[derive(Clone, Copy, Debug)]
struct DashPattern {
    dashes_per_turn: usize,
    dash_share: f32,
}

/// The gizmo group of the Sight layer.
#[derive(GizmoConfigGroup, Default, Reflect)]
pub(super) struct SightGizmos;

/// The solid gizmo group of the Hints layer: the hint markers.
#[derive(GizmoConfigGroup, Default, Reflect)]
pub(super) struct HintGizmos;

/// The dashed gizmo group of the Hints layer: lines to and from untracked hints. Dashed means
/// believed, solid means seen.
#[derive(GizmoConfigGroup, Default, Reflect)]
pub(super) struct UntrackedHintGizmos;

/// The gizmo group of the Activity layer's rings; see [`draw_activity_rings`].
#[derive(GizmoConfigGroup, Default, Reflect)]
pub(super) struct ActivityRingGizmos;

/// The gizmo group of the rings under the selected character and the hint whose row the pointer
/// is over, drawn whatever the layers.
#[derive(GizmoConfigGroup, Default, Reflect)]
pub(super) struct SelectionGizmos;

pub(super) fn plugin(app: &mut App) {
    app.init_gizmo_group::<SightGizmos>()
        .init_gizmo_group::<HintGizmos>()
        .init_gizmo_group::<UntrackedHintGizmos>()
        .init_gizmo_group::<ActivityRingGizmos>()
        .init_gizmo_group::<DecisionGizmos>()
        .init_gizmo_group::<MotionGizmos>()
        .init_gizmo_group::<HomeGizmos>()
        .init_gizmo_group::<ReachGizmos>()
        .init_gizmo_group::<SelectionGizmos>()
        .add_systems(Startup, style_gizmo_groups)
        .add_systems(
            Update,
            (
                draw_sight.run_if(layer_is_shown(DebugLayer::Sight)),
                draw_hints.run_if(layer_is_shown(DebugLayer::Hints)),
                (
                    motion_gizmos::draw_motion_paths,
                    motion_gizmos::draw_motion_arrows,
                )
                    .chain()
                    .run_if(layer_is_shown(DebugLayer::Motion)),
                reach_gizmos::draw_reach_rings.run_if(layer_is_shown(DebugLayer::Reach)),
                motion_gizmos::draw_home_areas.run_if(layer_is_shown(DebugLayer::Home)),
                draw_activity_rings.run_if(layer_is_shown(DebugLayer::Activity)),
                flip_flop::draw_flip_flop_halos.run_if(layer_is_shown(DebugLayer::Decision)),
            )
                .in_set(InGameSystems::HudOverlay),
        );
}

/// Gives every gizmo group the workbench shows the shared line style, the activity rings their
/// wider line and the physics layer its palette, and hides the layers' groups until the game shows
/// them.
fn style_gizmo_groups(mut config_store: ResMut<GizmoConfigStore>) {
    style_gizmo_group::<SightGizmos>(&mut config_store, GizmoLineStyle::Solid);
    style_gizmo_group::<HintGizmos>(&mut config_store, GizmoLineStyle::Solid);
    style_gizmo_group::<UntrackedHintGizmos>(&mut config_store, UNTRACKED_HINT_LINE_STYLE);
    style_gizmo_group::<ActivityRingGizmos>(&mut config_store, GizmoLineStyle::Solid);
    config_store.config_mut::<ActivityRingGizmos>().0.line.width = ACTIVITY_RING_LINE_WIDTH;
    style_gizmo_group::<DecisionGizmos>(&mut config_store, GizmoLineStyle::Solid);
    style_gizmo_group::<MotionGizmos>(&mut config_store, GizmoLineStyle::Solid);
    style_gizmo_group::<HomeGizmos>(&mut config_store, GizmoLineStyle::Solid);
    style_gizmo_group::<ReachGizmos>(&mut config_store, GizmoLineStyle::Solid);
    config_store.config_mut::<DecisionGizmos>().0.line.width = ACTIVITY_RING_LINE_WIDTH;
    style_gizmo_group::<SelectionGizmos>(&mut config_store, GizmoLineStyle::Solid);
    style_gizmo_group::<PhysicsGizmos>(&mut config_store, GizmoLineStyle::Solid);
    style_gizmo_group::<CameraGizmos>(&mut config_store, GizmoLineStyle::Solid);
    *config_store.config_mut::<PhysicsGizmos>().1 = collider_outline_gizmos();
    for layer in DebugLayer::ALL {
        layer.set_gizmos_enabled(&mut config_store, false);
    }
}

fn style_gizmo_group<G: GizmoConfigGroup>(
    config_store: &mut GizmoConfigStore,
    style: GizmoLineStyle,
) {
    config_store.config_mut::<G>().0.line = GizmoLineConfig {
        width: LINE_WIDTH,
        style,
        joints: GizmoLineJoint::Round(ROUND_JOINT_RESOLUTION),
        ..default()
    };
}

/// Avian's debug drawing in the [`SLATE`] colors, keeping only collider outlines.
fn collider_outline_gizmos() -> PhysicsGizmos {
    PhysicsGizmos {
        axis_lengths: None,
        aabb_color: None,
        collider_color: Some(SLATE.base),
        fast_body_color: Some(SLATE.bright),
        time_of_impact_color: Some(RED.bright),
        joint_anchor_color: None,
        joint_separation_color: None,
        raycast_color: None,
        raycast_point_color: None,
        raycast_normal_color: None,
        shapecast_color: None,
        shapecast_shape_color: None,
        shapecast_point_color: None,
        shapecast_normal_color: None,
        ..default()
    }
}

/// Moves the dashes of untracked hints' lines along with game time, so they stop when time pauses.
pub(super) fn animate_untracked_hint_dashes(
    time: Res<Time>,
    mut config_store: ResMut<GizmoConfigStore>,
) {
    config_store
        .config_mut::<UntrackedHintGizmos>()
        .0
        .line
        .animation_offset = time.elapsed_secs()
        * UNTRACKED_HINT_DASH_PERIODS_PER_SECOND
        * ANIMATION_OFFSET_PER_DASH_PERIOD;
}

/// Draws each vision cone and notice distance faintly in the color of its character's
/// [`Awareness`], and a bright sight ray to the feet of each hint's subject: green while in sight
/// and red while blocked.
///
/// [`Awareness`]: super::colors::Awareness
fn draw_sight(
    mut gizmos: Gizmos<SightGizmos>,
    characters: Query<(Entity, &Transform, &Vision, &VisionCone, &SightRay)>,
    subjects: Query<&Transform>,
    known_targets: KnownTargets,
    selection: Selection,
) {
    for (character, transform, vision, vision_cone, sight_ray) in &characters {
        let emphasis = selection.emphasis(character);
        let origin = transform.translation.xy();
        let cone_color = read_awareness(character, &known_targets).color();
        gizmos.linestrip_2d(
            cone_outline(
                origin,
                vision.aim_direction.to_angle(),
                vision_cone.half_angle(),
                sight_ray.range(),
            ),
            fade(cone_color.dim, emphasis),
        );
        gizmos
            .circle_2d(
                origin,
                TargetInfo::notice_distance(),
                fade(cone_color.dim, emphasis),
            )
            .resolution(CIRCLE_RESOLUTION);
        for hint in known_targets.hints(character) {
            let Ok(subject_transform) = subjects.get(hint.subject()) else {
                continue;
            };
            let ray_color = if hint.is_in_sight() { GREEN } else { RED };
            gizmos.line_2d(
                origin + sight_ray.origin(),
                feet_position(subject_transform.translation.xy()),
                fade(ray_color.bright, emphasis),
            );
        }
    }
}

/// The outline of a vision cone as one closed line. It starts and ends at the middle of the arc,
/// so every corner gets a rounded joint.
fn cone_outline(
    origin: Vec2,
    aim_angle: f32,
    half_angle: f32,
    range: f32,
) -> impl Iterator<Item = Vec2> {
    let arc_point = move |segment: usize| {
        let angle =
            aim_angle - half_angle + 2.0 * half_angle * segment as f32 / CONE_ARC_SEGMENTS as f32;
        origin + Vec2::from_angle(angle) * range
    };
    let middle = CONE_ARC_SEGMENTS / 2;
    (middle..=CONE_ARC_SEGMENTS)
        .map(arc_point)
        .chain(std::iter::once(origin))
        .chain((0..=middle).map(arc_point))
}

/// Draws every location hint as a ring on the ground at its believed feet. A tracked hint is a
/// solid ring. An untracked one is a ring of slowly turning dashes that drop away as it runs down,
/// with dashed lines from its character's feet and to its subject's real feet. A hint kept tracked
/// by a recent hit gets a jagged outer ring.
fn draw_hints(
    mut gizmos: Gizmos<HintGizmos>,
    mut untracked_hint_gizmos: Gizmos<UntrackedHintGizmos>,
    characters: Query<(Entity, &Transform), With<VisionCone>>,
    subjects: Query<&Transform>,
    known_targets: KnownTargets,
    selection: Selection,
    time: Res<Time>,
) {
    const HIT_RING_SPIKES: usize = 12;
    const HIT_RING_INNER_SCALE: f32 = 1.35;
    const HIT_RING_OUTER_SCALE: f32 = 1.7;
    for (character, transform) in &characters {
        let emphasis = selection.emphasis(character);
        let character_feet = feet_position(transform.translation.xy());
        for hint in known_targets.hints(character) {
            let hint_feet = feet_position(hint.believed_position());
            if let Some(lifespan) = hint.lifespan() {
                draw_untracked_hint_ring(
                    &mut gizmos,
                    hint_feet,
                    lifespan.fraction_remaining(),
                    time.elapsed_secs(),
                    fade(RED.bright, emphasis),
                );
                untracked_hint_gizmos.line_2d(character_feet, hint_feet, fade(RED.dim, emphasis));
                if let Ok(subject_transform) = subjects.get(hint.subject()) {
                    untracked_hint_gizmos.line_2d(
                        hint_feet,
                        feet_position(subject_transform.translation.xy()),
                        fade(RED.base, emphasis),
                    );
                }
            } else {
                gizmos
                    .ellipse_2d(hint_feet, HINT_RING_HALF_SIZE, fade(RED.bright, emphasis))
                    .resolution(CIRCLE_RESOLUTION);
            }
            if hint.is_recently_hit() {
                let spike_points = (0..=2 * HIT_RING_SPIKES).map(|point| {
                    let angle = TAU * point as f32 / (2 * HIT_RING_SPIKES) as f32;
                    let scale = if point % 2 == 0 {
                        HIT_RING_OUTER_SCALE
                    } else {
                        HIT_RING_INNER_SCALE
                    };
                    point_on_ellipse(hint_feet, HINT_RING_HALF_SIZE * scale, angle)
                });
                gizmos.linestrip_2d(spike_points, fade(RED.base, emphasis));
            }
        }
    }
}

/// A ring of dashes turning with `elapsed_seconds`, covering only `fraction_remaining` of the
/// ring, so its last dash shrinks and the ring empties as the hint runs down.
fn draw_untracked_hint_ring(
    gizmos: &mut Gizmos<HintGizmos>,
    center: Vec2,
    fraction_remaining: f32,
    elapsed_seconds: f32,
    color: Color,
) {
    const DASHES: DashPattern = DashPattern {
        dashes_per_turn: 8,
        dash_share: DASH_SHARE_OF_PERIOD,
    };
    const RADIANS_PER_SECOND: f32 = 0.8;
    draw_dashed_ellipse_arc(
        gizmos,
        center,
        HINT_RING_HALF_SIZE,
        elapsed_seconds * RADIANS_PER_SECOND,
        TAU * fraction_remaining,
        DASHES,
        color,
    );
}

/// Draws a ring under each character with a brain in its motion's color: dashed while its
/// behaviors are continuously scored, and solid while a committed behavior holds either slot.
fn draw_activity_rings(
    mut gizmos: Gizmos<ActivityRingGizmos>,
    characters: Query<(Entity, &Transform, &Brain)>,
    selection: Selection,
) {
    const DASHES_PER_TURN: usize = 12;
    for (character, transform, brain) in &characters {
        let emphasis = selection.emphasis(character);
        let feet = feet_position(transform.translation.xy());
        let color = brain.motion().map_or(GRAY, motion_color);
        let dashes = DashPattern {
            dashes_per_turn: DASHES_PER_TURN,
            dash_share: if brain.has_committed_behavior() {
                1.0
            } else {
                DASH_SHARE_OF_PERIOD
            },
        };
        draw_dashed_ellipse_arc(
            &mut gizmos,
            feet,
            ACTIVITY_RING_HALF_SIZE,
            0.0,
            TAU,
            dashes,
            fade(color.bright, emphasis),
        );
    }
}

pub(super) fn draw_ellipse_arc<G: GizmoConfigGroup>(
    gizmos: &mut Gizmos<G>,
    center: Vec2,
    half_size: Vec2,
    start_angle: f32,
    sweep: f32,
    color: Color,
) {
    if sweep <= 0.0 {
        return;
    }
    let segments = ((CIRCLE_RESOLUTION as f32 * sweep / TAU).ceil() as usize).max(1);
    let arc_points = (0..=segments).map(|segment| {
        let angle = start_angle + sweep * segment as f32 / segments as f32;
        point_on_ellipse(center, half_size, angle)
    });
    gizmos.linestrip_2d(arc_points, color);
}

fn draw_dashed_ellipse_arc<G: GizmoConfigGroup>(
    gizmos: &mut Gizmos<G>,
    center: Vec2,
    half_size: Vec2,
    start_angle: f32,
    sweep: f32,
    dashes: DashPattern,
    color: Color,
) {
    let dash_period = TAU / dashes.dashes_per_turn as f32;
    for dash in 0..dashes.dashes_per_turn {
        let dash_start = dash as f32 * dash_period;
        let dash_angle = (sweep - dash_start).min(dash_period * dashes.dash_share);
        if dash_angle <= 0.0 {
            break;
        }
        draw_ellipse_arc(
            gizmos,
            center,
            half_size,
            start_angle + dash_start,
            dash_angle,
            color,
        );
    }
}

/// Where a character standing with its center at `center` touches the ground.
pub(super) fn feet_position(center: Vec2) -> Vec2 {
    center + Vec2::Y * CHARACTER_FEET_POS_OFFSET
}

fn point_on_ellipse(center: Vec2, half_size: Vec2, angle: f32) -> Vec2 {
    center + Vec2::from_angle(angle) * half_size
}
