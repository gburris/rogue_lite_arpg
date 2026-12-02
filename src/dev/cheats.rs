//! Dev cheat keys, to set up a fight in any map without restarting:
//!
//! - F10 toggles [`Invincible`] on the player.
//! - F11 defeats every enemy.

use bevy::prelude::*;

use super::sandbox::set_invincible;
use crate::prelude::*;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (toggle_invincible, defeat_all_enemies).in_set(InGameSystems::PlayerInput),
    );
}

fn toggle_invincible(
    mut commands: Commands,
    keyboard_input: Res<ButtonInput<KeyCode>>,
    player: Single<(Entity, Has<Invincible>), With<Player>>,
) {
    if !keyboard_input.just_pressed(KeyCode::F10) {
        return;
    }
    let (player, invincible) = *player;
    set_invincible(&mut commands, player, !invincible);
    info!("player invincible: {}", !invincible);
}

fn defeat_all_enemies(
    mut commands: Commands,
    keyboard_input: Res<ButtonInput<KeyCode>>,
    enemies: Query<(Entity, &Health), With<Enemy>>,
) {
    if !keyboard_input.just_pressed(KeyCode::F11) {
        return;
    }
    // Damage rather than despawn, so defeat runs as it does in a fight.
    for (enemy, health) in &enemies {
        commands.trigger(AttemptDamage {
            entity: enemy,
            ignore_invulnerable: true,
            damage: Damage::Single(health.hp),
            ..default()
        });
    }
}
