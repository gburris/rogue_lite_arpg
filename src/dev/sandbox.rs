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
#[cfg(feature = "dev")]
pub(super) fn despawn_character(commands: &mut Commands, character: Entity) {
    commands.entity(character).despawn();
}

/// Sets a character's health, clamped to its maximum, after replacing the maximum with `max_hp`
/// when given.
#[cfg(feature = "dev")]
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

/// Sets a character's mana, clamped to its maximum, after replacing the maximum with `max_mana`
/// when given.
#[cfg(feature = "dev")]
pub(super) fn set_mana(
    commands: &mut Commands,
    character: Entity,
    mana: f32,
    max_mana: Option<f32>,
) {
    commands
        .entity(character)
        .entry::<Mana>()
        .and_modify(move |mut character_mana| {
            if let Some(max_mana) = max_mana {
                character_mana.max = max_mana;
            }
            character_mana.current = mana.min(character_mana.max).max(0.0);
        });
}

/// Defeats a character the way a fight does, with damage equal to its health that ignores
/// invulnerability.
#[cfg(feature = "dev")]
pub(super) fn defeat_character(commands: &mut Commands, character: Entity, health: &Health) {
    commands.trigger(AttemptDamage {
        entity: character,
        ignore_invulnerable: true,
        damage: Damage::Single(health.hp),
        ..default()
    });
}

/// Stops a character's brain from deciding, or lets it decide again; see [`BrainFrozen`].
#[cfg(all(feature = "dev_native", not(target_arch = "wasm32")))]
pub(super) fn set_brain_frozen(commands: &mut Commands, character: Entity, frozen: bool) {
    if frozen {
        commands.entity(character).try_insert(BrainFrozen);
    } else {
        commands.entity(character).try_remove::<BrainFrozen>();
    }
}

/// Makes a frozen character's brain decide once; see [`BrainStep`].
#[cfg(all(feature = "dev_native", not(target_arch = "wasm32")))]
pub(super) fn step_brain(commands: &mut Commands, character: Entity) {
    commands.entity(character).try_insert(BrainStep);
}

/// Freezes a character's brain and stops its motion; see [`BrainHalt`].
#[cfg(all(feature = "dev_native", not(target_arch = "wasm32")))]
pub(super) fn halt_brain(commands: &mut Commands, character: Entity) {
    commands.entity(character).try_insert(BrainHalt);
}

/// Makes a character immune to all damage, or vulnerable again; see [`DevMode`].
pub(super) fn set_invincible(commands: &mut Commands, character: Entity, invincible: bool) {
    commands
        .entity(character)
        .entry::<DevMode>()
        .or_default()
        .and_modify(move |mut dev_mode| dev_mode.invincible = invincible);
}
