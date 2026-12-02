use bevy::feathers::constants::size;
use bevy::feathers::controls::{FeathersSelect, OptionIndex, list_rows_from_strings};
use bevy::feathers::rounded_corners::RoundedCorners;
use bevy::prelude::*;
use bevy::ui::Checked;
use bevy::ui_widgets::{Activate, ValueChange};

use super::collapsible::collapsible_panel;
use super::widgets::{Readout, readout, segmented_buttons, text_button, text_checkbox};
use crate::dev::sandbox::{defeat_character, set_invincible};
use crate::prelude::*;

/// The Player panel's checkbox for the player's [`DevMode::invincible`].
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct InvincibleCheckbox;

/// Checks the [`InvincibleCheckbox`] while the player is invincible.
pub(super) fn match_invincible_checkbox_to_player(
    mut commands: Commands,
    player_dev_modes: Query<&DevMode, With<Player>>,
    invincible_checkboxes: Query<(Entity, Has<Checked>), With<InvincibleCheckbox>>,
) {
    let is_invincible = player_dev_modes.iter().any(|dev_mode| dev_mode.invincible);
    for (checkbox, is_checked) in &invincible_checkboxes {
        if is_checked != is_invincible {
            if is_invincible {
                commands.entity(checkbox).insert(Checked);
            } else {
                commands.entity(checkbox).remove::<Checked>();
            }
        }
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

fn on_invincible_checkbox_changed(
    value_change: On<ValueChange<bool>>,
    mut commands: Commands,
    players: Query<Entity, With<Player>>,
) {
    for player in &players {
        set_invincible(&mut commands, player, value_change.value);
    }
}

/// The World panel: the map's seed, a recipe select that loads the chosen recipe with a new seed,
/// Rebuild and Reroll for the current recipe, and Defeat all. Loading a map closes the workbench,
/// so the panel shows the map it opened on.
pub(super) fn world_panel(recipe_names: &[String], map: Option<&MapBlueprint>) -> impl Scene {
    let seed = map.map_or_else(|| "-".to_owned(), |map| map.seed.to_string());
    let current_recipe =
        map.and_then(|map| recipe_names.iter().position(|name| *name == map.recipe));
    let recipe_rows = list_rows_from_strings(recipe_names, current_recipe);
    bsn! {
        @collapsible_panel("World", bsn_list! {
            @readout("seed", size::SMALL_FONT, Val::Auto)
            Readout {
                value: {seed},
            }
            --
            @FeathersSelect {
                @options: {recipe_rows},
            }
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
            @text_button("Defeat all", RoundedCorners::All)
            on(on_defeat_all_pressed)
        })
    }
}

fn on_recipe_selected(
    value_change: On<ValueChange<Entity>>,
    option_indices: Query<&OptionIndex>,
    recipe_catalog: Res<RecipeCatalog>,
    mut next_map: NextMap,
) -> Result {
    let &OptionIndex(index) = option_indices.get(value_change.value)?;
    let recipe = recipe_catalog
        .recipe_names()
        .get(index)
        .ok_or_else(|| format!("no recipe at option {index}"))?;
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
    next_map.set(MapRequest::Named {
        recipe: map.recipe.clone(),
        seed: Some(map.seed),
    })
}

fn on_reroll_pressed(_: On<Activate>, map: Single<&MapBlueprint>, mut next_map: NextMap) -> Result {
    next_map.set(MapRequest::Named {
        recipe: map.recipe.clone(),
        seed: None,
    })
}

fn on_defeat_all_pressed(
    _: On<Activate>,
    mut commands: Commands,
    enemies: Query<(Entity, &Health), With<Enemy>>,
) {
    for (enemy, health) in &enemies {
        defeat_character(&mut commands, enemy, health);
    }
}
