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

/// How often a held [`SpawnTool`] places another enemy, in real time.
const SPAWN_REPEAT_INTERVAL: Duration = Duration::from_millis(300);

/// The enemy kind a left click on the world places, chosen in the Spawn panel. While the workbench
/// has one, clicks spawn enemies instead of selecting or dragging characters.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct SpawnTool {
    kind: EnemyKind,
}

/// A drag of the [`SpawnTool`] that began over the world, held until the left button is
/// released. It counts down to the next enemy it places.
#[derive(Component, Clone, Debug, Deref, DerefMut)]
pub(super) struct SpawnToolDrag(Timer);

impl Default for SpawnToolDrag {
    fn default() -> Self {
        Self(Timer::new(SPAWN_REPEAT_INTERVAL, TimerMode::Repeating))
    }
}

/// A Spawn panel button that chooses `kind` for the [`SpawnTool`], or clears the tool when `kind`
/// is already chosen.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct SpawnKindButton {
    kind: EnemyKind,
}

/// Places the spawn tool's enemy kind at the cursor when a press over the world begins, then
/// again each [`SPAWN_REPEAT_INTERVAL`] while it is held and the cursor stays off the panels.
pub(super) fn spawn_enemies_with_tool(
    mut commands: Commands,
    mouse_input: Res<ButtonInput<MouseButton>>,
    real_time: Res<Time<Real>>,
    hover_map: Res<HoverMap>,
    workbench_nodes: Query<(), With<Workbench>>,
    parents: Query<&ChildOf>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera2d>>,
    mut spawn_tools: Query<(Entity, &SpawnTool, Option<&mut SpawnToolDrag>), With<Workbench>>,
) {
    let is_over_workbench = is_pointer_over_workbench(&hover_map, &workbench_nodes, &parents);
    for (workbench, spawn_tool, drag) in &mut spawn_tools {
        let should_spawn = match drag {
            Some(mut drag) => drag.tick(real_time.delta()).just_finished(),
            None if mouse_input.just_pressed(MouseButton::Left) && !is_over_workbench => {
                commands.entity(workbench).insert(SpawnToolDrag::default());
                true
            }
            None => false,
        };
        if mouse_input.just_released(MouseButton::Left) {
            commands.entity(workbench).remove::<SpawnToolDrag>();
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
        spawn_enemies(&mut commands, spawn_tool.kind, [spawn_position]);
    }
}

/// Highlights the button of the kind the [`SpawnTool`] places.
pub(super) fn match_spawn_kind_buttons_to_tool(
    spawn_tools: Query<&SpawnTool>,
    mut spawn_kind_buttons: Query<(&SpawnKindButton, &mut ButtonVariant)>,
) {
    let tool_kind = spawn_tools.iter().next().map(|spawn_tool| spawn_tool.kind);
    for (spawn_kind_button, mut variant) in &mut spawn_kind_buttons {
        variant.set_if_neq(ButtonVariant::selected(
            tool_kind == Some(spawn_kind_button.kind),
        ));
    }
}

/// The Spawn panel, with one [`SpawnKindButton`] per enemy kind.
pub(super) fn spawn_panel() -> impl Scene {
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
) -> impl Fn(On<Activate>, Commands, Query<(Entity, Option<&SpawnTool>), With<Workbench>>) + Clone {
    move |_, mut commands, workbenches| {
        for (workbench, spawn_tool) in &workbenches {
            if spawn_tool.is_some_and(|spawn_tool| spawn_tool.kind == kind) {
                commands
                    .entity(workbench)
                    .remove::<(SpawnTool, SpawnToolDrag)>();
            } else {
                commands.entity(workbench).insert(SpawnTool { kind });
            }
        }
    }
}
