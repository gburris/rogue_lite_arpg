use avian2d::prelude::LinearVelocity;
use bevy::prelude::*;

use super::colors::{GRAY, fade, motion_color};
use super::gizmos::CIRCLE_RESOLUTION;
use super::layers::{DebugLayer, layer_is_shown};
use super::selection::Selection;
use crate::prelude::*;

/// Seconds of movement a motion arrow spans, so its length shows speed.
const ARROW_SECONDS: f32 = 0.4;

/// Radius of the circle that marks where a dash or walk ends, in world units.
const PATH_END_RADIUS: f32 = 4.0;

/// The gizmo group of the Motion layer.
#[derive(GizmoConfigGroup, Default, Reflect)]
pub(super) struct MotionGizmos;

/// The gizmo group of the Reach layer.
#[derive(GizmoConfigGroup, Default, Reflect)]
pub(super) struct ReachGizmos;

/// The gizmo group of the Home layer.
#[derive(GizmoConfigGroup, Default, Reflect)]
pub(super) struct HomeGizmos;

pub(super) fn plugin(app: &mut App) {
    app.init_gizmo_group::<MotionGizmos>()
        .init_gizmo_group::<ReachGizmos>()
        .init_gizmo_group::<HomeGizmos>()
        .add_systems(
            Update,
            (
                (draw_motion_paths, draw_motion_arrows)
                    .chain()
                    .run_if(layer_is_shown(DebugLayer::Motion)),
                draw_reach_rings.run_if(layer_is_shown(DebugLayer::Reach)),
                draw_home_areas.run_if(layer_is_shown(DebugLayer::Home)),
            )
                .in_set(InGameSystems::HudOverlay),
        );
}

/// Draws each character's home area and, inside it, the radius that counts as arrived, in the
/// return home motion's color, with a line home while that motion runs.
fn draw_home_areas(
    mut gizmos: Gizmos<HomeGizmos>,
    characters: Query<(Entity, &Transform, &Home, &Brain)>,
    home_areas: Query<(&Transform, &HomeArea)>,
    selection: Selection,
) {
    let color = motion_color(MotionKey::ReturnToHome);
    for (character, transform, home, brain) in &characters {
        let Ok((home_transform, home_area)) = home_areas.get(home.get()) else {
            continue;
        };
        let emphasis = selection.emphasis(character);
        let center = home_transform.translation.xy();
        gizmos
            .circle_2d(center, home_area.radius(), fade(color.dim, emphasis))
            .resolution(CIRCLE_RESOLUTION);
        gizmos
            .circle_2d(
                center,
                home_area.arrival_radius(),
                fade(color.base, emphasis),
            )
            .resolution(CIRCLE_RESOLUTION);
        if brain.motion() == Some(MotionKey::ReturnToHome) {
            gizmos.line_2d(
                transform.translation.xy(),
                center,
                fade(color.bright, emphasis),
            );
        }
    }
}

/// Draws, from each character with a brain, an arrow in its motion's color for the velocity its
/// running motion asks for, over a white arrow for the velocity it moves at, which shows where the
/// two differ.
fn draw_motion_arrows(
    mut gizmos: Gizmos<MotionGizmos>,
    characters: Query<(
        Entity,
        &Transform,
        &Brain,
        &Kinematics,
        &LinearVelocity,
        Option<&RunningMotion>,
    )>,
    steerings: Query<&Steering>,
    selection: Selection,
) {
    for (character, transform, brain, kinematics, linear_velocity, running_motion) in &characters {
        let emphasis = selection.emphasis(character);
        let origin = transform.translation.xy();
        let end = origin + linear_velocity.0 * ARROW_SECONDS;
        if end != origin {
            gizmos.arrow_2d(origin, end, fade(Color::WHITE, emphasis));
        }
        let requested_velocity = running_motion
            .and_then(|running_motion| steerings.get(running_motion.get()).ok())
            .and_then(Steering::requested_velocity);
        if let Some(requested_velocity) = requested_velocity {
            let color = brain.motion().map_or(GRAY, motion_color);
            let end = origin + requested_velocity * kinematics.max_speed * ARROW_SECONDS;
            gizmos.arrow_2d(origin, end, fade(color.bright, emphasis));
        }
    }
}

/// Draws where each character's running motion is taking it, in the motion's color: an orbit's
/// circle around its target at the distance it holds, a dash's or walk's line to where it ends,
/// and a swoop's curve.
fn draw_motion_paths(
    mut gizmos: Gizmos<MotionGizmos>,
    characters: Query<(Entity, &Transform, &Brain)>,
    motion_paths: MotionPaths,
    selection: Selection,
) {
    for (character, transform, brain) in &characters {
        let Some(motion_path) = motion_paths.find_path(character) else {
            continue;
        };
        let color = fade(
            brain.motion().map_or(GRAY, motion_color).base,
            selection.emphasis(character),
        );
        let origin = transform.translation.xy();
        match motion_path {
            MotionPath::Orbit { center, radius } => {
                gizmos
                    .circle_2d(center, radius, color)
                    .resolution(CIRCLE_RESOLUTION);
            }
            MotionPath::Dash { end_point } | MotionPath::Wander { end_point } => {
                gizmos.line_2d(origin, end_point, color);
                gizmos.circle_2d(end_point, PATH_END_RADIUS, color);
            }
            MotionPath::Swoop { points } => {
                gizmos.linestrip_2d(points, color);
            }
        }
    }
}

/// Draws, around each character with a brain, a ring at the reach of each of its action and
/// motion sources. Action rings are gray and motion rings take their motion's color.
fn draw_reach_rings(
    mut gizmos: Gizmos<ReachGizmos>,
    characters: Query<(Entity, &Transform, Option<&MotionSources>), With<Brain>>,
    motion_sources: Query<(&MotionKey, &Reach)>,
    actions: ActionStatus,
    selection: Selection,
) {
    for (character, transform, character_motion_sources) in &characters {
        let emphasis = selection.emphasis(character);
        let center = transform.translation.xy();
        for source_info in actions.list_sources(character) {
            if let Some(reach) = actions.reach(character, source_info.key) {
                gizmos
                    .circle_2d(center, reach, fade(GRAY.bright, emphasis))
                    .resolution(CIRCLE_RESOLUTION);
            }
        }
        for source in character_motion_sources
            .into_iter()
            .flat_map(MotionSources::iter)
        {
            let Ok((&motion_key, &Reach(reach))) = motion_sources.get(source) else {
                continue;
            };
            gizmos
                .circle_2d(center, reach, fade(motion_color(motion_key).base, emphasis))
                .resolution(CIRCLE_RESOLUTION);
        }
    }
}
