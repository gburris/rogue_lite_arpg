use std::time::Duration;

use bevy::feathers::constants::size;
use bevy::feathers::controls::{
    ButtonVariant, FeathersButton, FeathersSelect, OptionIndex, list_rows_from_strings,
};
use bevy::feathers::display::caption;
use bevy::feathers::rounded_corners::RoundedCorners;
use bevy::prelude::*;
use bevy::ui::{Checked, Selected};
use bevy::ui_widgets::{Activate, SetSelected, ValueChange};

use super::Workbench;
use super::collapsible::collapsible_panel;
use super::toggle::WorldPointer;
use super::widgets::{
    Readout, on_workbench_control_clicked, readout, segmented_buttons, set_marker_if_changed,
    text_button, text_checkbox,
};
use crate::dev::sandbox::{defeat_character, set_invincible, spawn_enemies};
use crate::prelude::*;

/// How often a held [`SpawnTool`] places another enemy, in real time.
const SPAWN_REPEAT_INTERVAL: Duration = Duration::from_millis(300);

/// The enemy kind a left click on the world places, chosen in the Spawn panel. While the workbench
/// has one, clicks spawn enemies instead of selecting or dragging characters.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct SpawnTool {
    kind: EnemyKind,
}

/// A press with the [`SpawnTool`] that began over the world, removed once the left button is up.
/// Its timer counts down to the next enemy it places.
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

/// The World panel's readout of the current map's seed.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct SeedReadout;

/// The World panel's recipe picker.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct RecipeSelect;

/// The Player panel's checkbox for the player's [`DevMode::invincible`].
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct InvincibleCheckbox;

/// Places the spawn tool's enemy kind under the mouse when a press over the world begins, then
/// again each [`SPAWN_REPEAT_INTERVAL`] while it is held and the mouse stays off the panels.
pub(super) fn spawn_enemies_with_tool(
    mut commands: Commands,
    mouse_input: Res<ButtonInput<MouseButton>>,
    real_time: Res<Time<Real>>,
    world_pointer: WorldPointer,
    mut spawn_tools: Query<(Entity, &SpawnTool, Option<&mut SpawnToolDrag>), With<Workbench>>,
) {
    let is_over_workbench = world_pointer.is_over_workbench();
    for (workbench, spawn_tool, drag) in &mut spawn_tools {
        let should_spawn = match drag {
            Some(mut drag) if mouse_input.pressed(MouseButton::Left) => {
                drag.tick(real_time.delta()).just_finished()
            }
            // Not `just_released`, which this system misses while the game is paused or loading.
            Some(_) => {
                commands.entity(workbench).remove::<SpawnToolDrag>();
                false
            }
            None if mouse_input.just_pressed(MouseButton::Left) && !is_over_workbench => {
                commands.entity(workbench).insert(SpawnToolDrag::default());
                true
            }
            None => false,
        };
        if !should_spawn || is_over_workbench {
            continue;
        }
        if let Some(spawn_position) = world_pointer.world_position() {
            spawn_enemies(&mut commands, spawn_tool.kind, [spawn_position]);
        }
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

/// Checks the [`InvincibleCheckbox`] while the player is invincible.
pub(super) fn match_invincible_checkbox_to_player(
    mut commands: Commands,
    player_dev_modes: Query<&DevMode, With<Player>>,
    invincible_checkboxes: Query<(Entity, Has<Checked>), With<InvincibleCheckbox>>,
) {
    let is_invincible = player_dev_modes.iter().any(|dev_mode| dev_mode.invincible);
    for (checkbox, is_checked) in &invincible_checkboxes {
        set_marker_if_changed(&mut commands, checkbox, Checked, is_checked, is_invincible);
    }
}

/// Selects the current map's recipe in the [`RecipeSelect`] when it shows another, as it does
/// after a portal changes the map.
pub(super) fn match_recipe_select_to_map(
    mut commands: Commands,
    recipe_catalog: Res<RecipeCatalog>,
    maps: Query<&MapBlueprint>,
    recipe_selects: Query<Entity, With<RecipeSelect>>,
    children: Query<&Children>,
    option_rows: Query<(&OptionIndex, Has<Selected>)>,
) {
    let Ok(map) = maps.single() else {
        return;
    };
    let Some(map_recipe_index) = recipe_catalog
        .recipe_names()
        .iter()
        .position(|name| *name == map.recipe)
    else {
        return;
    };
    for recipe_select in &recipe_selects {
        let map_recipe_row = children
            .iter_descendants(recipe_select)
            .find_map(|descendant| {
                let (&OptionIndex(index), is_selected) = option_rows.get(descendant).ok()?;
                (index == map_recipe_index).then_some((descendant, is_selected))
            });
        if let Some((row, false)) = map_recipe_row {
            commands.trigger(SetSelected {
                entity: recipe_select,
                row,
            });
        }
    }
}

/// Shows the current map's seed in the [`SeedReadout`].
pub(super) fn refresh_seed_readout(
    maps: Query<&MapBlueprint>,
    mut seed_readouts: Query<&mut Readout, With<SeedReadout>>,
) {
    let seed = maps
        .single()
        .map_or_else(|_| "-".to_owned(), |map| map.seed.to_string());
    for mut seed_readout in &mut seed_readouts {
        seed_readout.set_if_neq(Readout {
            value: seed.clone(),
        });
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

/// The Player panel, with one checkbox per [`DevMode`] flag.
pub(super) fn player_panel() -> impl Scene {
    bsn! {
        @collapsible_panel("Player", bsn_list! {
            @text_checkbox("Invincible")
            InvincibleCheckbox
            on(on_invincible_checkbox_changed)
        })
    }
}

/// The World panel: the map's seed, a recipe picker that loads the chosen recipe with a new seed,
/// Rebuild and Reroll for the current recipe, and Defeat enemies.
pub(super) fn world_panel(recipe_names: &[String], map: Option<&MapBlueprint>) -> impl Scene {
    let current_recipe =
        map.and_then(|map| recipe_names.iter().position(|name| *name == map.recipe));
    let recipe_rows = list_rows_from_strings(recipe_names, current_recipe);
    bsn! {
        @collapsible_panel("World", bsn_list! {
            // The seed goes under its name, since a full-length seed beside it overflows the
            // panel.
            @readout("seed", size::SMALL_FONT, Val::Auto)
            SeedReadout
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
            }
            --
            @FeathersSelect {
                @options: {recipe_rows},
            }
            RecipeSelect
            on(on_recipe_selected)
            --
            @segmented_buttons()
            Children [
                @text_button("Rebuild", RoundedCorners::Left)
                Node {
                    flex_grow: 1.0,
                }
                on(on_rebuild_pressed)
                --
                @text_button("Reroll", RoundedCorners::Right)
                Node {
                    flex_grow: 1.0,
                }
                on(on_reroll_pressed)
            ]
            --
            @text_button("Defeat enemies", RoundedCorners::All)
            on(on_defeat_enemies_pressed)
        })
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

fn on_invincible_checkbox_changed(
    value_change: On<ValueChange<bool>>,
    mut commands: Commands,
    players: Query<Entity, With<Player>>,
) {
    for player in &players {
        set_invincible(&mut commands, player, value_change.value);
    }
}

fn on_recipe_selected(
    value_change: On<ValueChange<Entity>>,
    option_indices: Query<&OptionIndex>,
    recipe_catalog: Res<RecipeCatalog>,
    maps: Query<&MapBlueprint>,
    mut next_map: NextMap,
) -> Result {
    let &OptionIndex(index) = option_indices.get(value_change.value)?;
    let recipe = recipe_catalog
        .recipe_names()
        .get(index)
        .ok_or_else(|| format!("no recipe at option {index}"))?;
    // Matching the picker to the map also reports a change, which must not load the map again.
    if maps.iter().any(|map| map.recipe == *recipe) {
        return Ok(());
    }
    next_map.set(MapRequest::Named {
        recipe: recipe.clone(),
        seed: None,
    })
}

fn on_rebuild_pressed(
    _: On<Activate>,
    map: Single<&MapBlueprint>,
    mut next_map: NextMap,
) -> Result {
    next_map.set(map.rebuild_request())
}

fn on_reroll_pressed(_: On<Activate>, map: Single<&MapBlueprint>, mut next_map: NextMap) -> Result {
    next_map.set(map.reroll_request())
}

fn on_defeat_enemies_pressed(
    _: On<Activate>,
    mut commands: Commands,
    enemies: Query<(Entity, &Health), With<Enemy>>,
) {
    for (enemy, health) in &enemies {
        defeat_character(&mut commands, enemy, health);
    }
}
