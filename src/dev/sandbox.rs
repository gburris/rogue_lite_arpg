use bevy::prelude::*;

use crate::prelude::*;

/// Moves a character to a world position, keeping its z layer. Does nothing if the character is
/// gone by the time the command runs.
#[cfg(feature = "dev")]
pub(super) fn teleport_character(commands: &mut Commands, character: Entity, position: Vec2) {
    commands
        .entity(character)
        .queue_silenced(move |mut character: EntityWorldMut| {
            if let Some(mut transform) = character.get_mut::<Transform>() {
                transform.translation = position.extend(transform.translation.z);
            }
        });
}

/// Spawns enemies of one kind at world positions.
#[cfg(feature = "dev")]
pub(super) fn spawn_enemies(
    commands: &mut Commands,
    kind: EnemyKind,
    positions: impl IntoIterator<Item = Vec2>,
) {
    let spawns = positions
        .into_iter()
        .map(|position| EnemySpawn { position, kind })
        .collect();
    commands.trigger(SpawnEnemies(spawns));
}

/// Removes a character at once, skipping the defeat that damage runs.
#[cfg(all(feature = "dev_native", not(target_arch = "wasm32")))]
pub(super) fn despawn_character(commands: &mut Commands, character: Entity) {
    commands.entity(character).despawn();
}

/// Sets a character's health, clamped to its maximum, after replacing the maximum with `max_hp`
/// when given.
#[cfg(all(feature = "dev_native", not(target_arch = "wasm32")))]
pub(super) fn set_health(commands: &mut Commands, character: Entity, hp: f32, max_hp: Option<f32>) {
    commands
        .entity(character)
        .entry::<Health>()
        .and_modify(move |mut health| {
            if let Some(max_hp) = max_hp {
                health.max_hp = max_hp;
            }
            // Not `clamp`, which panics on a negative `max_hp` from `game/set_player_health`.
            health.hp = hp.min(health.max_hp).max(0.0);
        });
}

/// Makes a character immune to all damage, or vulnerable again; see [`Invincible`].
pub(super) fn set_invincible(commands: &mut Commands, character: Entity, invincible: bool) {
    if invincible {
        commands.entity(character).insert(Invincible);
    } else {
        commands.entity(character).remove::<Invincible>();
    }
}
