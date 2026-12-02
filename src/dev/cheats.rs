//! Dev cheat keys, to set up a fight in any map without restarting:
//!
//! - F2 spawns a ring of enemies around the aim reticle, and Shift+F2 picks the next enemy kind.
//! - F10 toggles [`Invincible`] on the player.
//! - F11 defeats every enemy.

use bevy::prelude::*;

use super::sandbox::{arrange_on_ring, set_invincible, spawn_enemies};
use crate::prelude::*;

const ENEMIES_PER_SPAWN: usize = 10;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (
            spawn_enemies_at_reticle,
            toggle_invincible,
            defeat_all_enemies,
        )
            .in_set(InGameSystems::PlayerInput),
    );
}

fn spawn_enemies_at_reticle(
    mut commands: Commands,
    keyboard_input: Res<ButtonInput<KeyCode>>,
    aim: Single<&GlobalTransform, With<PlayerAim>>,
    mut kind_index: Local<usize>,
) {
    if !keyboard_input.just_pressed(KeyCode::F2) {
        return;
    }
    if keyboard_input.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) {
        *kind_index = (*kind_index + 1) % EnemyKind::ALL.len();
        info!("F2 spawns {}", EnemyKind::ALL[*kind_index]);
        return;
    }
    let center = aim.translation().truncate();
    let kind = EnemyKind::ALL[*kind_index];
    spawn_enemies(
        &mut commands,
        kind,
        arrange_on_ring(center, ENEMIES_PER_SPAWN),
    );
    info!("spawned {ENEMIES_PER_SPAWN} {kind} at {center}");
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
