use bevy::prelude::*;

use super::colors::{GRAY, fade, motion_color};
use super::gizmos::CIRCLE_RESOLUTION;
use super::selection::Selection;
use crate::prelude::*;

/// The gizmo group of the Reach layer.
#[derive(GizmoConfigGroup, Default, Reflect)]
pub(super) struct ReachGizmos;

/// Draws, around each character with a brain, a ring at the reach of each of its action and
/// motion sources. Action rings are gray and motion rings take their motion's color.
pub(super) fn draw_reach_rings(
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
