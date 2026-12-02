use bevy::prelude::*;
use bevy::ui::Checked;
use bevy::ui_widgets::ValueChange;

use super::collapsible::collapsible_panel;
use super::widgets::text_checkbox;
use crate::dev::sandbox::set_invincible;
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
