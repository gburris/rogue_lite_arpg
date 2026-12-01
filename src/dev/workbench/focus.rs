use bevy::ecs::system::SystemParam;
use bevy::picking::hover::HoverMap;
use bevy::picking::pointer::{PointerButton, PointerId, PointerInput};
use bevy::prelude::*;

use super::Workbench;
use super::gizmos::{FOCUS, FocusGizmos};
use crate::prelude::*;

/// How close a click must land to a character's center to select it, in world units.
const SELECT_RADIUS: f32 = 24.0;

/// How strongly the workbench draws a character's gizmos while another character has the focus.
const UNFOCUSED_EMPHASIS: f32 = 0.2;

/// Half the width and height of the ring under the selected character's feet.
const FOCUS_RING_HALF_SIZE: Vec2 = Vec2::new(16.0, 7.0);

/// Gap between the inner and outer ring under the selected character.
const SELECTED_RING_SPACING: f32 = 3.0;

/// Marks the character picked with a click, which keeps the focus until a click elsewhere.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct SelectedCharacter;

/// Which character the workbench focuses on: the selected one.
#[derive(SystemParam)]
pub(super) struct CharacterFocus<'w, 's> {
    selected_characters: Query<'w, 's, Entity, With<SelectedCharacter>>,
}

impl CharacterFocus<'_, '_> {
    pub(super) fn focused_character(&self) -> Option<Entity> {
        self.selected_characters.iter().next()
    }

    /// How strongly to draw `character`'s gizmos: fully while it has the focus or no character
    /// does, and faded otherwise.
    pub(super) fn emphasis(&self, character: Entity) -> f32 {
        match self.focused_character() {
            Some(focused_character) if focused_character != character => UNFOCUSED_EMPHASIS,
            _ => 1.0,
        }
    }
}

/// On a click over the world, selects the character with a brain nearest the click, or clears
/// the selection when the click lands on the selected character or on no character.
pub(super) fn select_character_on_click(
    mut commands: Commands,
    mut pointer_inputs: MessageReader<PointerInput>,
    workbenches: Query<(), With<Workbench>>,
    hover_map: Res<HoverMap>,
    parents: Query<&ChildOf>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera2d>>,
    characters: Query<(Entity, &Transform), With<Brain>>,
    selected_characters: Query<Entity, With<SelectedCharacter>>,
) {
    let Some(click_location) = pointer_inputs
        .read()
        .filter(|pointer_input| {
            pointer_input.pointer_id == PointerId::Mouse
                && pointer_input.button_just_pressed(PointerButton::Primary)
        })
        .last()
        .map(|pointer_input| pointer_input.location.position)
    else {
        return;
    };
    if is_pointer_over_workbench(&hover_map, &workbenches, &parents) {
        return;
    }
    let (camera, camera_transform) = *camera;
    let Ok(click_position) = camera.viewport_to_world_2d(camera_transform, click_location) else {
        return;
    };
    let clicked_character = characters
        .iter()
        .map(|(character, transform)| {
            (
                character,
                transform.translation.xy().distance(click_position),
            )
        })
        .filter(|&(_, distance)| distance <= SELECT_RADIUS)
        .min_by(|(_, distance), (_, other_distance)| distance.total_cmp(other_distance))
        .map(|(character, _)| character)
        .filter(|&character| !selected_characters.contains(character));
    for selected_character in &selected_characters {
        commands
            .entity(selected_character)
            .remove::<SelectedCharacter>();
    }
    if let Some(character) = clicked_character {
        commands.entity(character).insert(SelectedCharacter);
    }
}

/// Draws a double ring under the selected character's feet.
pub(super) fn draw_focus_rings(
    mut gizmos: Gizmos<FocusGizmos>,
    selected_characters: Query<&Transform, With<SelectedCharacter>>,
) {
    for transform in &selected_characters {
        let feet = transform.translation.xy() + Vec2::Y * CHARACTER_FEET_POS_OFFSET;
        gizmos.ellipse_2d(feet, FOCUS_RING_HALF_SIZE, FOCUS.bright);
        gizmos.ellipse_2d(
            feet,
            FOCUS_RING_HALF_SIZE + SELECTED_RING_SPACING,
            FOCUS.dim,
        );
    }
}

/// Whether the mouse is over one of the workbench's panels, where clicks belong to the panel.
fn is_pointer_over_workbench(
    hover_map: &HoverMap,
    workbenches: &Query<(), With<Workbench>>,
    parents: &Query<&ChildOf>,
) -> bool {
    hover_map.get(&PointerId::Mouse).is_some_and(|hits| {
        hits.keys().any(|&entity| {
            std::iter::once(entity)
                .chain(parents.iter_ancestors(entity))
                .any(|ancestor| workbenches.contains(ancestor))
        })
    })
}
