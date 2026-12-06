use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::prelude::*;

use super::colors::{GRAY, fade, motion_color};
use super::gizmos::{CIRCLE_RESOLUTION, draw_ellipse_arc};
use super::selection::Selection;
use crate::prelude::*;

/// How far outside a reach ring its cooldown arc runs, in world units, so the two stay apart.
const COOLDOWN_ARC_OFFSET: f32 = 4.0;

/// A ring around a character at a source's reach, and the share of its cooldown still left.
#[derive(Clone, Copy, Debug)]
struct ReachRing {
    center: Vec2,
    reach: f32,
    cooldown_fraction_remaining: f32,
}

/// The gizmo group of the Reach layer.
#[derive(GizmoConfigGroup, Default, Reflect)]
pub(super) struct ReachGizmos;

/// Draws, around each character with a brain, a ring at the reach of each of its action and
/// motion sources, with a white arc just outside it for the share of the source's cooldown still
/// left, shrinking toward the top as it runs out. Action rings are gray and motion rings take
/// their motion's color. An orbit source's distance range, where the character holds to cast, is
/// its cast band, drawn as a dim ring at each edge.
pub(super) fn draw_reach_rings(
    mut gizmos: Gizmos<ReachGizmos>,
    virtual_time: Res<Time<Virtual>>,
    characters: Query<(Entity, &Transform, Option<&MotionSources>), With<Brain>>,
    motion_sources: Query<(
        &MotionKey,
        Option<&Reach>,
        Option<&Cooldown>,
        Option<&Orbit>,
    )>,
    actions: ActionStatus,
    selection: Selection,
) {
    let now = virtual_time.elapsed_secs();
    for (character, transform, character_motion_sources) in &characters {
        let emphasis = selection.emphasis(character);
        let center = transform.translation.xy();
        for source_info in actions.list_sources(character) {
            if let Some(reach) = actions.reach(character, source_info.key) {
                let reach_ring = ReachRing {
                    center,
                    reach,
                    cooldown_fraction_remaining: source_info.cooldown.fraction_remaining(now),
                };
                draw_reach_ring(
                    &mut gizmos,
                    reach_ring,
                    fade(GRAY.bright, emphasis),
                    emphasis,
                );
            }
        }
        for source in character_motion_sources
            .into_iter()
            .flat_map(MotionSources::iter)
        {
            let Ok((&motion_key, reach, cooldown, orbit)) = motion_sources.get(source) else {
                continue;
            };
            let color = motion_color(motion_key);
            if let Some(&Reach(reach)) = reach {
                let reach_ring = ReachRing {
                    center,
                    reach,
                    cooldown_fraction_remaining: cooldown
                        .map_or(0.0, |cooldown| cooldown.fraction_remaining(now)),
                };
                draw_reach_ring(
                    &mut gizmos,
                    reach_ring,
                    fade(color.base, emphasis),
                    emphasis,
                );
            }
            if let Some(orbit) = orbit {
                let cast_band = orbit.distance_range();
                for edge in [cast_band.min(), cast_band.max()] {
                    gizmos
                        .circle_2d(center, edge, fade(color.dim, emphasis))
                        .resolution(CIRCLE_RESOLUTION);
                }
            }
        }
    }
}

fn draw_reach_ring(
    gizmos: &mut Gizmos<ReachGizmos>,
    reach_ring: ReachRing,
    color: Color,
    emphasis: f32,
) {
    gizmos
        .circle_2d(reach_ring.center, reach_ring.reach, color)
        .resolution(CIRCLE_RESOLUTION);
    let sweep = reach_ring.cooldown_fraction_remaining * TAU;
    draw_ellipse_arc(
        gizmos,
        reach_ring.center,
        Vec2::splat(reach_ring.reach + COOLDOWN_ARC_OFFSET),
        FRAC_PI_2 - sweep,
        sweep,
        fade(Color::WHITE, emphasis),
    );
}
