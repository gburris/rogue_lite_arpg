use bevy::ecs::system::SystemParam;
use bevy::math::FloatOrd;
use bevy::picking::hover::HoverMap;
use bevy::picking::pointer::{PointerId, PointerLocation};
use bevy::prelude::*;

use super::Workbench;
use super::colors::BLUE;
use super::gizmos::{ACTIVITY_RING_HALF_SIZE, SelectionGizmos, feet_position};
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
    start_position: Vec2,
    press_viewport_position: Vec2,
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

/// Where the mouse is in the world, and whether it is over a workbench panel instead, where its
/// clicks belong to the panel.
#[derive(SystemParam)]
pub(super) struct WorldPointer<'w, 's> {
    hover_map: Res<'w, HoverMap>,
    workbench_nodes: Query<'w, 's, (), With<Workbench>>,
    parents: Query<'w, 's, &'static ChildOf>,
    pointers: Query<'w, 's, (&'static PointerId, &'static PointerLocation)>,
    camera: Single<'w, 's, (&'static Camera, &'static GlobalTransform), With<Camera2d>>,
}

impl WorldPointer<'_, '_> {
    /// Whether the mouse is over one of the workbench's panels.
    pub(super) fn is_over_workbench(&self) -> bool {
        self.hover_map.get(&PointerId::Mouse).is_some_and(|hits| {
            hits.keys().any(|&entity| {
                std::iter::once(entity)
                    .chain(self.parents.iter_ancestors(entity))
                    .any(|ancestor| self.workbench_nodes.contains(ancestor))
            })
        })
    }

    /// The mouse's position in the viewport, while it is in the window.
    pub(super) fn viewport_position(&self) -> Option<Vec2> {
        self.pointers
            .iter()
            .find(|(pointer_id, _)| **pointer_id == PointerId::Mouse)
            .and_then(|(_, pointer_location)| pointer_location.location())
            .map(|location| location.position)
    }

    /// The world position the camera shows at `viewport_position`.
    pub(super) fn viewport_to_world(&self, viewport_position: Vec2) -> Option<Vec2> {
        let (camera, camera_transform) = *self.camera;
        camera
            .viewport_to_world_2d(camera_transform, viewport_position)
            .ok()
    }

    /// The world position under the mouse.
    pub(super) fn world_position(&self) -> Option<Vec2> {
        self.viewport_to_world(self.viewport_position()?)
    }
}

/// On a left press over the world, starts dragging the character nearest the press and selects it
/// if it has a brain. A character with a brain wins over a nearer player, so an enemy in melee with
/// the player can still be picked. A press on no character clears the selection.
pub(super) fn select_and_drag_character_on_press(
    mut commands: Commands,
    mouse_input: Res<ButtonInput<MouseButton>>,
    world_pointer: WorldPointer,
    // Defeat removes `Brain`, so this leaves out corpses.
    characters: Query<(Entity, &Transform, Has<Brain>), Or<(With<Brain>, With<Player>)>>,
    selected_characters: Query<Entity, With<SelectedCharacter>>,
) {
    if !mouse_input.just_pressed(MouseButton::Left) || world_pointer.is_over_workbench() {
        return;
    }
    let Some(press_viewport_position) = world_pointer.viewport_position() else {
        return;
    };
    let Some(press_position) = world_pointer.viewport_to_world(press_viewport_position) else {
        return;
    };
    let pressed_character = characters
        .iter()
        .map(|(character, transform, has_brain)| {
            let position = transform.translation.xy();
            let distance = position.distance(press_position);
            (character, position, distance, has_brain)
        })
        .filter(|&(_, _, distance, _)| distance <= SELECT_RADIUS)
        .min_by_key(|&(_, _, distance, has_brain)| (!has_brain, FloatOrd(distance)));
    let Some((character, position, _, has_brain)) = pressed_character else {
        deselect_characters(&mut commands, &selected_characters);
        return;
    };
    commands.entity(character).try_insert(DraggedCharacter {
        start_position: position,
        press_viewport_position,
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

/// Keeps each [`DraggedCharacter`] where the pointer's travel puts it, and stops dragging it once
/// the left button is up.
pub(super) fn drag_characters_with_pointer(
    mut commands: Commands,
    mouse_input: Res<ButtonInput<MouseButton>>,
    world_pointer: WorldPointer,
    dragged_characters: Query<(Entity, &DraggedCharacter, &Transform)>,
) {
    if !mouse_input.pressed(MouseButton::Left) {
        for (character, ..) in &dragged_characters {
            commands.entity(character).remove::<DraggedCharacter>();
        }
        return;
    }
    let Some(pointer_position) = world_pointer.world_position() else {
        return;
    };
    for (character, dragged_character, transform) in &dragged_characters {
        let Some(press_position) =
            world_pointer.viewport_to_world(dragged_character.press_viewport_position)
        else {
            continue;
        };
        let target_position = dragged_character.start_position + pointer_position - press_position;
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
