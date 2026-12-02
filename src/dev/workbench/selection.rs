use bevy::ecs::system::SystemParam;
use bevy::math::FloatOrd;
use bevy::picking::hover::HoverMap;
use bevy::picking::pointer::{PointerButton, PointerId, PointerInput, PointerLocation};
use bevy::prelude::*;

use super::Workbench;
use super::colors::BLUE;
use super::gizmos::{ACTIVITY_RING_HALF_SIZE, SelectionGizmos, feet_position};
use super::toggle::is_pointer_over_workbench;
use crate::dev::sandbox::{despawn_character, teleport_character};
use crate::prelude::*;

/// How close a press must land to a character's center to select or drag it, in world units.
const SELECT_RADIUS: f32 = 24.0;

/// How strongly the workbench draws a character's gizmos while another character is selected.
const UNSELECTED_EMPHASIS: f32 = 0.2;

/// Gap between the activity ring and the inner selection ring.
const SELECTION_RING_MARGIN: Vec2 = Vec2::new(5.0, 3.0);

/// Half the width and height of the inner selection ring.
const SELECTION_RING_HALF_SIZE: Vec2 = Vec2::new(
    ACTIVITY_RING_HALF_SIZE.x + SELECTION_RING_MARGIN.x,
    ACTIVITY_RING_HALF_SIZE.y + SELECTION_RING_MARGIN.y,
);

/// Gap between the inner and outer ring under the selected character.
const SELECTION_RING_SPACING: f32 = 3.0;

/// Marks the character with a brain picked with a press, which stays selected until a press on no
/// character or on another character with a brain.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct SelectedCharacter;

/// A character the mouse is dragging until the left button is released. It moves by the
/// pointer's travel since the press rather than to the point under the pointer, so dragging the
/// player doesn't chase the camera that follows them.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct DraggedCharacter {
    pressed_position: Vec2,
    pressed_pointer_position: Vec2,
}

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

/// On a press over the world, starts dragging the living character nearest the press and selects
/// it if it has a brain. A press on no character clears the selection.
pub(super) fn select_and_drag_character_on_press(
    mut commands: Commands,
    mut pointer_inputs: MessageReader<PointerInput>,
    workbenches: Query<(), With<Workbench>>,
    hover_map: Res<HoverMap>,
    parents: Query<&ChildOf>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera2d>>,
    // Defeat removes `Brain`, so this leaves out corpses.
    characters: Query<(Entity, &Transform, Has<Brain>), Or<(With<Brain>, With<Player>)>>,
    selected_characters: Query<Entity, With<SelectedCharacter>>,
) {
    let Some(press_location) = pointer_inputs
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
    let Ok(press_position) = camera.viewport_to_world_2d(camera_transform, press_location) else {
        return;
    };
    // A character with a brain wins over the player standing nearer, so an enemy in melee with
    // the player can still be picked.
    let pressed_character = characters
        .iter()
        .map(|(character, transform, has_brain)| (character, transform.translation.xy(), has_brain))
        .filter(|&(_, position, _)| position.distance(press_position) <= SELECT_RADIUS)
        .min_by_key(|&(_, position, has_brain)| {
            (!has_brain, FloatOrd(position.distance(press_position)))
        });
    let Some((character, position, has_brain)) = pressed_character else {
        deselect_characters(&mut commands, &selected_characters);
        return;
    };
    commands.entity(character).try_insert(DraggedCharacter {
        pressed_position: position,
        pressed_pointer_position: press_location,
    });
    if has_brain && !selected_characters.contains(character) {
        deselect_characters(&mut commands, &selected_characters);
        commands.entity(character).try_insert(SelectedCharacter);
    }
}

fn deselect_characters(
    commands: &mut Commands,
    selected_characters: &Query<Entity, With<SelectedCharacter>>,
) {
    for selected_character in selected_characters {
        commands
            .entity(selected_character)
            .remove::<SelectedCharacter>();
    }
}

/// Despawns the selected character when Delete is pressed.
pub(super) fn despawn_selected_character_on_delete(
    mut commands: Commands,
    keyboard_input: Res<ButtonInput<KeyCode>>,
    selected_characters: Query<Entity, With<SelectedCharacter>>,
) {
    if !keyboard_input.just_pressed(KeyCode::Delete) {
        return;
    }
    for selected_character in &selected_characters {
        despawn_character(&mut commands, selected_character);
    }
}

/// Keeps each [`DraggedCharacter`] where the pointer's travel puts it, and drops it once the left
/// button is up.
pub(super) fn drag_characters_with_pointer(
    mut commands: Commands,
    mouse_input: Res<ButtonInput<MouseButton>>,
    pointers: Query<(&PointerId, &PointerLocation)>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera2d>>,
    dragged_characters: Query<(Entity, &DraggedCharacter, &Transform)>,
) {
    if !mouse_input.pressed(MouseButton::Left) {
        for (character, ..) in &dragged_characters {
            commands.entity(character).remove::<DraggedCharacter>();
        }
        return;
    }
    let Some(pointer_position) = pointers
        .iter()
        .find(|(pointer_id, _)| **pointer_id == PointerId::Mouse)
        .and_then(|(_, pointer_location)| pointer_location.location())
        .map(|location| location.position)
    else {
        return;
    };
    let (camera, camera_transform) = *camera;
    let Ok(pointer_world_position) =
        camera.viewport_to_world_2d(camera_transform, pointer_position)
    else {
        return;
    };
    for (character, dragged_character, transform) in &dragged_characters {
        let Ok(pressed_pointer_world_position) = camera
            .viewport_to_world_2d(camera_transform, dragged_character.pressed_pointer_position)
        else {
            continue;
        };
        let target_position = dragged_character.pressed_position + pointer_world_position
            - pressed_pointer_world_position;
        if transform.translation.xy() != target_position {
            teleport_character(&mut commands, character, target_position);
        }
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

/// Draws the double ring at `feet` that marks the selected character or the hint whose row the
/// pointer is over.
pub(super) fn draw_selection_ring(gizmos: &mut Gizmos<SelectionGizmos>, feet: Vec2) {
    gizmos.ellipse_2d(feet, SELECTION_RING_HALF_SIZE, BLUE.bright);
    gizmos.ellipse_2d(
        feet,
        SELECTION_RING_HALF_SIZE + SELECTION_RING_SPACING,
        BLUE.dim,
    );
}
