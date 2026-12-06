use bevy::prelude::*;

use super::colors::{fade, motion_color};
use super::gizmos::CIRCLE_RESOLUTION;
use super::selection::Selection;
use crate::prelude::*;

/// The gizmo group of the Home layer.
#[derive(GizmoConfigGroup, Default, Reflect)]
pub(super) struct HomeGizmos;

/// Draws each character's home area and, inside it, the radius that counts as arrived, in the
/// return home motion's color, with a line home while that motion runs.
pub(super) fn draw_home_areas(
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
