use bevy::prelude::*;

use crate::prelude::*;

/// Moves a character to a world position, keeping its z layer.
#[cfg(all(feature = "dev_native", not(target_arch = "wasm32")))]
pub(super) fn teleport_character(commands: &mut Commands, character: Entity, position: Vec2) {
    commands
        .entity(character)
        .entry::<Transform>()
        .and_modify(move |mut transform| {
            transform.translation = position.extend(transform.translation.z);
        });
}

/// Spawns enemies of one kind at world positions.
#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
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

/// Spaces `count` positions evenly on a ring around `center`.
#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
pub(super) fn arrange_on_ring(center: Vec2, count: usize) -> impl Iterator<Item = Vec2> {
    const RING_RADIUS: f32 = 48.0;

    (0..count).map(move |index| {
        let turn = Rot2::turn_fraction(index as f32 / count as f32);
        center + turn * Vec2::X * RING_RADIUS
    })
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
