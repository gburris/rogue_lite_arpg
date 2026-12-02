use std::time::Duration;

use bevy::feathers::controls::{ButtonVariant, FeathersButton};
use bevy::feathers::display::caption;
use bevy::picking::hover::HoverMap;
use bevy::prelude::*;
use bevy::ui_widgets::Activate;
use bevy::window::PrimaryWindow;

use super::Workbench;
use super::collapsible::collapsible_panel;
use super::toggle::is_pointer_over_workbench;
use super::widgets::on_workbench_control_clicked;
use crate::dev::sandbox::spawn_enemies;
use crate::prelude::*;

/// How often a held [`SpawnBrush`] places another enemy, in real time.
const BRUSH_REPEAT_INTERVAL: Duration = Duration::from_millis(300);

/// The enemy kind a left click on the world places, chosen in the Spawn panel. While the workbench
/// has one, clicks spawn enemies instead of selecting characters.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct SpawnBrush {
    kind: EnemyKind,
}

/// A press of the [`SpawnBrush`] that began over the world, held until the left button is
/// released. It counts down to the next enemy it places.
#[derive(Component, Clone, Debug, Deref, DerefMut)]
pub(super) struct SpawnBrushStroke(Timer);

impl Default for SpawnBrushStroke {
    fn default() -> Self {
        Self(Timer::new(BRUSH_REPEAT_INTERVAL, TimerMode::Repeating))
    }
}

/// A Spawn panel button that chooses `kind` for the [`SpawnBrush`], or clears the brush when
/// `kind` is already chosen.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct SpawnKindButton {
    kind: EnemyKind,
}

/// Places the brush's enemy kind at the cursor when a press over the world begins, then again
/// each [`BRUSH_REPEAT_INTERVAL`] while it is held and the cursor stays off the panels.
pub(super) fn spawn_enemies_with_brush(
    mut commands: Commands,
    mouse_input: Res<ButtonInput<MouseButton>>,
    real_time: Res<Time<Real>>,
    hover_map: Res<HoverMap>,
    workbench_nodes: Query<(), With<Workbench>>,
    parents: Query<&ChildOf>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera2d>>,
    mut brushes: Query<(Entity, &SpawnBrush, Option<&mut SpawnBrushStroke>), With<Workbench>>,
) {
    let is_over_workbench = is_pointer_over_workbench(&hover_map, &workbench_nodes, &parents);
    for (workbench, brush, stroke) in &mut brushes {
        let should_spawn = match stroke {
            Some(mut stroke) => stroke.tick(real_time.delta()).just_finished(),
            None if mouse_input.just_pressed(MouseButton::Left) && !is_over_workbench => {
                commands
                    .entity(workbench)
                    .insert(SpawnBrushStroke::default());
                true
            }
            None => false,
        };
        if mouse_input.just_released(MouseButton::Left) {
            commands.entity(workbench).remove::<SpawnBrushStroke>();
        }
        if !should_spawn || is_over_workbench {
            continue;
        }
        let Some(cursor_position) = window.cursor_position() else {
            continue;
        };
        let (camera, camera_transform) = *camera;
        let Ok(spawn_position) = camera.viewport_to_world_2d(camera_transform, cursor_position)
        else {
            continue;
        };
        spawn_enemies(&mut commands, brush.kind, [spawn_position]);
    }
}

/// Highlights the button of the kind the [`SpawnBrush`] places.
pub(super) fn match_spawn_kind_buttons_to_brush(
    brushes: Query<&SpawnBrush>,
    mut spawn_kind_buttons: Query<(&SpawnKindButton, &mut ButtonVariant)>,
) {
    let brush_kind = brushes.iter().next().map(|brush| brush.kind);
    for (spawn_kind_button, mut variant) in &mut spawn_kind_buttons {
        variant.set_if_neq(ButtonVariant::selected(
            brush_kind == Some(spawn_kind_button.kind),
        ));
    }
}

/// The Spawn panel, with one [`SpawnKindButton`] per enemy kind.
pub(super) fn spawn_palette() -> impl Scene {
    let spawn_kind_buttons: Vec<_> = EnemyKind::ALL
        .iter()
        .map(|&kind| spawn_kind_button(kind))
        .collect();
    bsn! {
        @collapsible_panel("Spawn", spawn_kind_buttons)
    }
}

fn spawn_kind_button(kind: EnemyKind) -> impl Scene {
    bsn! {
        @FeathersButton {
            @caption: bsn! { @caption(kind.to_string()) },
        }
        ~{SpawnKindButton { kind }}
        on(on_spawn_kind_pressed(kind))
        on(on_workbench_control_clicked)
    }
}

fn on_spawn_kind_pressed(
    kind: EnemyKind,
) -> impl Fn(On<Activate>, Commands, Query<(Entity, Option<&SpawnBrush>), With<Workbench>>) + Clone
{
    move |_, mut commands, workbenches| {
        for (workbench, brush) in &workbenches {
            if brush.is_some_and(|brush| brush.kind == kind) {
                commands
                    .entity(workbench)
                    .remove::<(SpawnBrush, SpawnBrushStroke)>();
            } else {
                commands.entity(workbench).insert(SpawnBrush { kind });
            }
        }
    }
}
