use bevy::prelude::*;

use crate::prelude::*;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        despawn_expired_entities.in_set(InGameSystems::DespawnEntities),
    );
}

/// Represents an entity that will be despawned after time elapsed.
#[derive(Component, Deref, DerefMut, Clone)]
pub struct Lifespan(pub Timer);

impl Lifespan {
    pub fn new(duration_secs: f32) -> Self {
        Self(Timer::from_seconds(duration_secs, TimerMode::Once))
    }
}

impl Default for Lifespan {
    fn default() -> Self {
        Self::new(2.0)
    }
}

fn despawn_expired_entities(
    mut commands: Commands,
    mut duration_query: Query<(Entity, &mut Lifespan)>,
    time: Res<Time>,
) {
    for (entity, mut duration) in &mut duration_query {
        duration.tick(time.delta());

        if duration.is_finished() {
            commands.entity(entity).try_despawn();
        }
    }
}

/// Despawn all entities with the specific component.
pub fn despawn_all<T: Event, C: Component>(
    _: On<T>,
    mut commands: Commands,
    query: Query<Entity, With<C>>,
) {
    for entity in &query {
        commands.entity(entity).despawn();
    }
}
