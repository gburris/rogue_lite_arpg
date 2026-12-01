use bevy::ecs::system::SystemParam;
use bevy::picking::hover::HoverMap;
use bevy::picking::pointer::{PointerButton, PointerId, PointerInput};
use bevy::prelude::*;

use super::Workbench;
use super::colors::BLUE;
use super::gizmos::{ACTIVITY_RING_HALF_SIZE, SelectionGizmos, feet_position};
use super::toggle::is_pointer_over_workbench;
use crate::prelude::*;

/// How close a click must land to a character's center to select it, in world units.
const SELECT_RADIUS: f32 = 24.0;

/// How strongly the workbench draws a character's gizmos while another character is selected.
const UNSELECTED_EMPHASIS: f32 = 0.2;

/// Half the width and height of the ring under the selected character's feet.
const SELECTION_RING_HALF_SIZE: Vec2 = Vec2::new(
    ACTIVITY_RING_HALF_SIZE.x + SELECTION_RING_MARGIN.x,
    ACTIVITY_RING_HALF_SIZE.y + SELECTION_RING_MARGIN.y,
);

/// Gap between the activity ring and the inner selection ring.
const SELECTION_RING_MARGIN: Vec2 = Vec2::new(5.0, 3.0);

/// Gap between the inner and outer ring under the selected character.
const SELECTION_RING_SPACING: f32 = 3.0;

/// Marks the character picked with a click, which stays selected until a click elsewhere.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct SelectedCharacter;

/// Which character the workbench has selected, if any.
#[derive(SystemParam)]
pub(super) struct Selection<'w, 's> {
    selected_characters: Query<'w, 's, Entity, With<SelectedCharacter>>,
}

impl Selection<'_, '_> {
    pub(super) fn selected_character(&self) -> Option<Entity> {
        self.selected_characters.iter().next()
    }

    /// How strongly to draw `character`'s gizmos: fully while it is selected or no character is,
    /// and faded otherwise.
    pub(super) fn emphasis(&self, character: Entity) -> f32 {
        match self.selected_character() {
            Some(selected_character) if selected_character != character => UNSELECTED_EMPHASIS,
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
pub(super) fn draw_selected_character_ring(
    mut gizmos: Gizmos<SelectionGizmos>,
    selected_characters: Query<&Transform, With<SelectedCharacter>>,
) {
    for transform in &selected_characters {
        draw_selection_ring(&mut gizmos, feet_position(transform.translation.xy()));
    }
}

/// Draws the double ring around `feet` that marks the selected character or the hint whose row
/// the pointer is over.
pub(super) fn draw_selection_ring(gizmos: &mut Gizmos<SelectionGizmos>, feet: Vec2) {
    gizmos.ellipse_2d(feet, SELECTION_RING_HALF_SIZE, BLUE.bright);
    gizmos.ellipse_2d(
        feet,
        SELECTION_RING_HALF_SIZE + SELECTION_RING_SPACING,
        BLUE.dim,
    );
}
