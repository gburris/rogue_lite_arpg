use bevy::diagnostic::{DiagnosticPath, DiagnosticsStore};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use bevy_enhanced_input::prelude::ContextActivity;

use super::Workbench;
use super::inspector::InspectorDock;
use super::layers::layer_panel;
use super::sandbox_panels::{player_panel, spawn_panel, world_panel};
use super::timeline::TimelineDock;
use super::top_bar::{collect_top_bar_diagnostic_paths, top_bar};
use crate::prelude::*;

pub(super) fn toggle_workbench(
    mut commands: Commands,
    keyboard_input: Res<ButtonInput<KeyCode>>,
    diagnostics_store: Res<DiagnosticsStore>,
    recipe_catalog: Res<RecipeCatalog>,
    workbenches: Query<Entity, With<Workbench>>,
) {
    if !keyboard_input.just_pressed(KeyCode::Backquote) {
        return;
    }
    if workbenches.is_empty() {
        commands.spawn_scene(workbench(
            collect_top_bar_diagnostic_paths(&diagnostics_store),
            world_panel(recipe_catalog.recipe_names()),
        ));
    } else {
        for workbench in &workbenches {
            commands.entity(workbench).despawn();
        }
    }
}

/// Frees the cursor while the workbench is open, and grabs it again on the frame it closes.
/// Otherwise leaves the cursor alone, since menus free it on the frame they open, before the
/// game pauses.
pub(super) fn match_cursor_to_workbench(
    workbenches: Query<(), With<Workbench>>,
    mut closed_workbenches: RemovedComponents<Workbench>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
) {
    let has_closed = closed_workbenches.read().count() > 0;
    if !workbenches.is_empty() {
        if cursor.grab_mode != CursorGrabMode::None {
            cursor.grab_mode = CursorGrabMode::None;
            cursor.visible = true;
        }
    } else if has_closed {
        cursor.grab_mode = CursorGrabMode::Locked;
        cursor.visible = false;
    }
}

/// Keeps the player's [`CombatControls`] off while the workbench is open, and otherwise as active
/// as the rest of the player's controls.
pub(super) fn match_combat_controls_to_workbench(
    mut commands: Commands,
    workbenches: Query<(), With<Workbench>>,
    players: Query<(
        Entity,
        &ContextActivity<Player>,
        &ContextActivity<CombatControls>,
    )>,
) {
    let is_open = !workbenches.is_empty();
    for (player, player_activity, combat_activity) in &players {
        let is_combat_active = **player_activity && !is_open;
        if **combat_activity != is_combat_active {
            commands
                .entity(player)
                .insert(ContextActivity::<CombatControls>::new(is_combat_active));
        }
    }
}

fn workbench(diagnostic_paths: Vec<DiagnosticPath>, world_panel: impl Scene) -> impl Scene {
    bsn! {
        Workbench
        // Loading a map leaves `Playing`, and the workbench stays open through it.
        DespawnOnEnter::<AppState>(AppState::GameOver)
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexStart,
            row_gap: px(8),
            padding: UiRect::all(px(8)),
        }
        Pickable::IGNORE
        // Above the game's HUD, whose roots share global z-index 0, and below the menus.
        ZIndex({i32::MAX - 50})
        Children [
            @top_bar(diagnostic_paths)
            --
            Node {
                width: percent(100),
                flex_grow: 1.0,
                min_height: px(0),
                align_items: AlignItems::FlexStart,
            }
            Pickable::IGNORE
            Children [
                Node {
                    width: px(180),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(8),
                }
                Children [
                    @layer_panel()
                    --
                    @spawn_panel()
                    --
                    @player_panel()
                    --
                    @{world_panel}
                ]
                --
                TimelineDock
                Node {
                    flex_grow: 1.0,
                    align_self: AlignSelf::Stretch,
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::FlexEnd,
                    margin: UiRect::horizontal(px(8)),
                }
                Pickable::IGNORE
                --
                InspectorDock
                // Stretched to the window's bottom, so a long inspector scrolls inside it.
                Node {
                    align_self: AlignSelf::Stretch,
                    flex_direction: FlexDirection::Column,
                }
                Pickable::IGNORE
            ]
        ]
    }
}
