use bevy::ecs::system::SystemParam;
use bevy::picking::hover::HoverMap;
use bevy::picking::pointer::{PointerButton, PointerId, PointerInput, PointerLocation};
use bevy::prelude::*;

use super::Workbench;
use super::gizmos::{FOCUS, FocusGizmos};
use crate::prelude::*;

/// How close the mouse pointer must come to an enemy's center to hover it, in world units.
const HOVER_RADIUS: f32 = 24.0;

/// How strongly the workbench draws an enemy's gizmos while another enemy has the focus.
const UNFOCUSED_EMPHASIS: f32 = 0.2;

/// Half the width and height of the ring under a focused enemy's feet.
const FOCUS_RING_HALF_SIZE: Vec2 = Vec2::new(16.0, 7.0);

/// Gap between the inner and outer ring under the selected enemy.
const SELECTED_RING_SPACING: f32 = 3.0;

/// Marks the enemy under the cursor while the workbench is open.
#[derive(Component, Clone, Copy, Debug, Default)]
#[component(storage = "SparseSet")]
pub(super) struct HoveredEnemy;

/// Marks the enemy picked with a click, which keeps the focus until a click elsewhere.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct SelectedEnemy;

/// Which enemy the workbench focuses on: the selected one, or else the hovered one.
#[derive(SystemParam)]
pub(super) struct EnemyFocus<'w, 's> {
    selected_enemies: Query<'w, 's, Entity, With<SelectedEnemy>>,
    hovered_enemies: Query<'w, 's, Entity, With<HoveredEnemy>>,
}

impl EnemyFocus<'_, '_> {
    pub(super) fn focused_enemy(&self) -> Option<Entity> {
        self.selected_enemies
            .iter()
            .next()
            .or_else(|| self.hovered_enemies.iter().next())
    }

    /// How strongly to draw `character`'s gizmos: fully while it has the focus or no enemy does,
    /// and faded otherwise.
    pub(super) fn emphasis(&self, character: Entity) -> f32 {
        match self.focused_enemy() {
            Some(focused_enemy) if focused_enemy != character => UNFOCUSED_EMPHASIS,
            _ => 1.0,
        }
    }
}

/// Marks the enemy nearest the mouse pointer as hovered while the workbench is open and the
/// pointer is over the world rather than a panel.
pub(super) fn hover_enemy_under_pointer(
    mut commands: Commands,
    workbenches: Query<(), With<Workbench>>,
    pointers: Query<(&PointerId, &PointerLocation)>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera2d>>,
    hover_map: Res<HoverMap>,
    parents: Query<&ChildOf>,
    enemies: Query<(Entity, &Transform), With<Enemy>>,
    hovered_enemies: Query<Entity, With<HoveredEnemy>>,
) {
    let (camera, camera_transform) = *camera;
    let pointer_position = pointers
        .iter()
        .find(|(pointer_id, _)| **pointer_id == PointerId::Mouse)
        .and_then(|(_, pointer_location)| pointer_location.location())
        .filter(|_| {
            !workbenches.is_empty()
                && !is_pointer_over_workbench(&hover_map, &workbenches, &parents)
        })
        .and_then(|location| {
            camera
                .viewport_to_world_2d(camera_transform, location.position)
                .ok()
        });
    let hovered_enemy = pointer_position.and_then(|pointer_position| {
        enemies
            .iter()
            .map(|(enemy, transform)| {
                (enemy, transform.translation.xy().distance(pointer_position))
            })
            .filter(|&(_, distance)| distance <= HOVER_RADIUS)
            .min_by(|(_, distance), (_, other_distance)| distance.total_cmp(other_distance))
            .map(|(enemy, _)| enemy)
    });
    for previous_enemy in &hovered_enemies {
        if Some(previous_enemy) != hovered_enemy {
            commands.entity(previous_enemy).remove::<HoveredEnemy>();
        }
    }
    if let Some(enemy) = hovered_enemy
        && !hovered_enemies.contains(enemy)
    {
        commands.entity(enemy).insert(HoveredEnemy);
    }
}

/// On a click over the world, selects the hovered enemy, or clears the selection when the click
/// lands on the selected enemy or on no enemy.
pub(super) fn select_enemy_on_click(
    mut commands: Commands,
    mut pointer_inputs: MessageReader<PointerInput>,
    workbenches: Query<(), With<Workbench>>,
    hover_map: Res<HoverMap>,
    parents: Query<&ChildOf>,
    hovered_enemies: Query<Entity, With<HoveredEnemy>>,
    selected_enemies: Query<Entity, With<SelectedEnemy>>,
) {
    let is_clicked = pointer_inputs.read().any(|pointer_input| {
        pointer_input.pointer_id == PointerId::Mouse
            && pointer_input.button_just_pressed(PointerButton::Primary)
    });
    if !is_clicked || is_pointer_over_workbench(&hover_map, &workbenches, &parents) {
        return;
    }
    let clicked_enemy = hovered_enemies
        .iter()
        .next()
        .filter(|&enemy| !selected_enemies.contains(enemy));
    for selected_enemy in &selected_enemies {
        commands.entity(selected_enemy).remove::<SelectedEnemy>();
    }
    if let Some(enemy) = clicked_enemy {
        commands.entity(enemy).insert(SelectedEnemy);
    }
}

/// Draws a double ring under the selected enemy's feet and a single faint one under the hovered
/// enemy's.
pub(super) fn draw_focus_rings(
    mut gizmos: Gizmos<FocusGizmos>,
    selected_enemies: Query<&Transform, With<SelectedEnemy>>,
    hovered_enemies: Query<&Transform, (With<HoveredEnemy>, Without<SelectedEnemy>)>,
) {
    let feet =
        |transform: &Transform| transform.translation.xy() + Vec2::Y * CHARACTER_FEET_POS_OFFSET;
    for transform in &selected_enemies {
        gizmos.ellipse_2d(feet(transform), FOCUS_RING_HALF_SIZE, FOCUS.bright);
        gizmos.ellipse_2d(
            feet(transform),
            FOCUS_RING_HALF_SIZE + SELECTED_RING_SPACING,
            FOCUS.dim,
        );
    }
    for transform in &hovered_enemies {
        gizmos.ellipse_2d(feet(transform), FOCUS_RING_HALF_SIZE, FOCUS.base);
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
