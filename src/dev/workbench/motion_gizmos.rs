use avian2d::prelude::LinearVelocity;
use bevy::prelude::*;

use super::colors::{GRAY, fade, motion_color};
use super::gizmos::CIRCLE_RESOLUTION;
use super::layers::{DebugLayer, layer_is_shown};
use super::selection::Selection;
use crate::prelude::*;

/// Seconds of movement a motion arrow spans, so its length shows speed.
const ARROW_SECONDS: f32 = 0.4;

const PATH_END_RADIUS: f32 = 4.0;

const SWOOP_PATH_SEGMENTS: usize = 24;

#[derive(GizmoConfigGroup, Default, Reflect)]
pub(super) struct MotionGizmos;

/// The Motion layer's dashed arrows, for a motion whose behavior its brain still re-scores each
/// decision. Dashed means continuously scored, solid means committed.
#[derive(GizmoConfigGroup, Default, Reflect)]
pub(super) struct UncommittedMotionGizmos;

#[derive(GizmoConfigGroup, Default, Reflect)]
pub(super) struct RangeGizmos;

pub(super) fn plugin(app: &mut App) {
    app.init_gizmo_group::<MotionGizmos>()
        .init_gizmo_group::<UncommittedMotionGizmos>()
        .init_gizmo_group::<RangeGizmos>()
        .add_systems(
            Update,
            (
                (draw_motion_paths, draw_motion_arrows)
                    .chain()
                    .run_if(layer_is_shown(DebugLayer::Motion)),
                (draw_reach_rings, draw_home_areas).run_if(layer_is_shown(DebugLayer::Ranges)),
            )
                .in_set(InGameSystems::HudOverlay),
        );
}

fn draw_home_areas(
    mut gizmos: Gizmos<RangeGizmos>,
    characters: Query<(Entity, &Home)>,
    home_areas: Query<(&Transform, &HomeArea)>,
    selection: Selection,
) {
    let color = motion_color(MotionKey::ReturnToHome);
    for (character, home) in &characters {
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
    }
}

/// Draws the velocity the running motion asks for, in its color, over the real one in white.
fn draw_motion_arrows(
    mut gizmos: Gizmos<MotionGizmos>,
    mut uncommitted_motion_gizmos: Gizmos<UncommittedMotionGizmos>,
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
            let color = fade(color.bright, emphasis);
            if brain
                .motion_behavior()
                .is_some_and(|running| running.is_committed)
            {
                gizmos.arrow_2d(origin, end, color);
            } else {
                uncommitted_motion_gizmos.arrow_2d(origin, end, color);
            }
        }
    }
}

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
            MotionPath::Straight { end_point } => {
                gizmos.line_2d(origin, end_point, color);
                gizmos.circle_2d(end_point, PATH_END_RADIUS, color);
            }
            MotionPath::Swoop { curve } => {
                gizmos.linestrip_2d(curve.iter_positions(SWOOP_PATH_SEGMENTS), color);
            }
        }
    }
}

fn draw_reach_rings(
    mut gizmos: Gizmos<RangeGizmos>,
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
