use bevy::prelude::*;

use crate::prelude::*;

/// Moves a character to a world position, keeping its z layer. Does nothing if the character is
/// gone by the time the command runs.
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
pub(super) fn despawn_character(commands: &mut Commands, character: Entity) {
    commands.entity(character).try_despawn();
}

/// Sets a character's health, lowered to its maximum, after replacing the maximum with `max_hp`
/// when given. Health of 0 or less defeats the character as [`defeat_character`] does, since a
/// character set to 0 health without defeat could never die.
pub(super) fn set_health(commands: &mut Commands, character: Entity, hp: f32, max_hp: Option<f32>) {
    commands
        .entity(character)
        .queue_silenced(move |mut character: EntityWorldMut| {
            let defeated = character.id();
            let Some(mut health) = character.get_mut::<Health>() else {
                return;
            };
            if let Some(max_hp) = max_hp {
                health.max_hp = max_hp;
            }
            let hp = hp.min(health.max_hp);
            if hp > 0.0 {
                health.hp = hp;
                return;
            }
            let defeat = defeat_damage(defeated, health.hp);
            character.world_scope(|world| world.trigger(defeat));
        });
}

/// Sets a character's mana, clamped between 0 and its maximum, after replacing the maximum with
/// `max_mana` when given.
pub(super) fn set_mana(
    commands: &mut Commands,
    character: Entity,
    mana: f32,
    max_mana: Option<f32>,
) {
    commands
        .entity(character)
        .queue_silenced(move |mut character: EntityWorldMut| {
            let Some(mut character_mana) = character.get_mut::<Mana>() else {
                return;
            };
            if let Some(max_mana) = max_mana {
                character_mana.max = max_mana;
            }
            character_mana.current = mana.min(character_mana.max).max(0.0);
        });
}

/// Defeats a character the way a fight does, with damage equal to its health that ignores
/// invulnerability.
pub(super) fn defeat_character(commands: &mut Commands, character: Entity, health: &Health) {
    commands.trigger(defeat_damage(character, health.hp));
}

fn defeat_damage(character: Entity, hp: f32) -> AttemptDamage {
    AttemptDamage {
        entity: character,
        ignore_invulnerable: true,
        damage: Damage::Single(hp),
        ..default()
    }
}

/// Stops a character's brain from deciding, or lets it decide again; see [`FreezeBrain`].
pub(super) fn set_brain_frozen(commands: &mut Commands, character: Entity, frozen: bool) {
    if frozen {
        commands.entity(character).try_insert(FreezeBrain);
    } else {
        commands.entity(character).try_remove::<FreezeBrain>();
    }
}

/// Marks the character with a brain that the workbench inspects while it is open; see
/// [`select_character`].
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct SelectedCharacter;

/// Selects `character` in place of any other, or clears the selection when it is `None`. A
/// character gone by the time the command runs leaves nothing selected.
pub(super) fn select_character(commands: &mut Commands, character: Option<Entity>) {
    commands.queue(move |world: &mut World| {
        let mut selected_characters = world.query_filtered::<Entity, With<SelectedCharacter>>();
        let previously_selected_characters: Vec<Entity> = selected_characters.iter(world).collect();
        for &previously_selected_character in &previously_selected_characters {
            if Some(previously_selected_character) != character {
                world
                    .entity_mut(previously_selected_character)
                    .remove::<SelectedCharacter>();
            }
        }
        if let Some(character) = character
            && !previously_selected_characters.contains(&character)
            && let Ok(mut character) = world.get_entity_mut(character)
        {
            character.insert(SelectedCharacter);
        }
    });
}

/// Makes a frozen character's brain decide once; see [`StepBrain`].
pub(super) fn step_brain(commands: &mut Commands, character: Entity) {
    commands.entity(character).try_insert(StepBrain);
}

/// Ends every action a frozen character is using and empties its brain's slots; see
/// [`ClearBrain`]. Does nothing unless the brain is frozen when the command runs.
pub(super) fn clear_brain(commands: &mut Commands, character: Entity) {
    commands
        .entity(character)
        .queue_silenced(|mut character: EntityWorldMut| {
            if !character.contains::<FreezeBrain>() {
                return;
            }
            character.insert(ClearBrain);
            despawn_action_uses(&mut character);
        });
}

/// Makes a character immune to all damage, or vulnerable again; see [`DevMode`].
pub(super) fn set_invincible(commands: &mut Commands, character: Entity, invincible: bool) {
    commands
        .entity(character)
        .entry::<DevMode>()
        .or_default()
        .and_modify(move |mut dev_mode| dev_mode.invincible = invincible);
}
