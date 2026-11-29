use avian2d::prelude::LinearVelocity;
use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::Watching;
use crate::prelude::*;

/// Seconds a character keeps a target it can no longer see.
const TARGET_MEMORY_SECONDS: f32 = 3.0;

/// Distance within which a character notices the watched entity even outside its vision cone.
const NOTICE_DISTANCE: f32 = 3.0 * TILE_SIZE as f32;

/// What a character perceives of the entity it watches for, while it targets nothing; see
/// [`update_watched_entity_info`].
#[derive(Component, Default, Clone)]
pub struct TargetInfo {
    /// Distance to the observed entity.
    pub distance: f32,
    /// Direction vector pointing to the observed entity.
    pub(super) direction: Vec2,
    /// Whether the observed entity is within an unobstructed line of sight (based on `SightRay`).
    pub line_of_sight: bool,
    /// Whether the observed entity is within the entity’s vision cone angle.
    pub(super) in_vision_cone: bool,
}

impl TargetInfo {
    /// Records where the observed entity is relative to `observer_position`.
    fn record_observation(&mut self, observer_position: Vec2, watched_position: Vec2) {
        let offset = watched_position - observer_position;
        self.direction = offset.normalize_or_zero();
        self.distance = offset.length();
    }

    /// Whether the observed entity is at most `reach` away.
    fn is_within(&self, reach: f32) -> bool {
        self.distance <= reach
    }

    /// Whether the observed entity is inside the vision cone, ignoring walls.
    #[cfg(feature = "dev_native")]
    pub fn in_vision_cone(&self) -> bool {
        self.in_vision_cone
    }

    /// Whether the observed entity is in line of sight and either inside the vision cone or
    /// within [`NOTICE_DISTANCE`].
    pub(super) fn is_noticed(&self) -> bool {
        self.line_of_sight && (self.in_vision_cone || self.is_within(NOTICE_DISTANCE))
    }
}

/// The entity this one fights, added on sight or when damaged.
#[derive(Component)]
#[relationship(relationship_target = TargetedBy)]
pub struct Targeting(pub Entity);

/// Inverse of [`Targeting`].
#[derive(Component)]
#[relationship_target(relationship = Targeting)]
pub struct TargetedBy(Vec<Entity>);

/// Where a character believes its target is, as an entity its motions steer by. A targeting
/// character with a `VisionCone` has one for as long as it targets; see [`forget_untracked_hints`].
#[derive(Component, Clone, Copy, Debug)]
#[relationship(relationship_target = TargetLocationHint)]
pub(in crate::character) struct LocationHint {
    pub character: Entity,
}

/// The [`LocationHint`] for this character's target.
#[derive(Component, Debug)]
#[relationship_target(relationship = LocationHint, linked_spawn)]
pub(in crate::character) struct TargetLocationHint(Entity);

impl TargetLocationHint {
    pub(super) fn get(&self) -> Entity {
        self.0
    }
}

/// When a character noticed the target of its [`LocationHint`], in virtual seconds.
#[derive(Component, Clone, Copy, Debug, Deref)]
struct NoticedAt(f32);

/// Whether a character sees the target of its [`LocationHint`], updated every frame by the sight
/// check.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LocationHintSight {
    pub in_sight: bool,
}

/// Tracks the target's position without line of sight until removed. Damage aggro schedules its
/// removal.
#[derive(Component)]
pub struct TargetLock;

/// The components of a [`LocationHint`] that [`KnownTargets`] reads.
#[derive(QueryData)]
struct LocationHintData {
    transform: &'static Transform,
    noticed_at: &'static NoticedAt,
    sight: &'static LocationHintSight,
    is_untracked: Has<Lifespan>,
}

/// What each character knows about the target it fights, read from its [`LocationHint`]. Each
/// read is `None` (or `false`) while the character targets nothing.
#[derive(SystemParam)]
pub struct KnownTargets<'w, 's> {
    characters: Query<
        'w,
        's,
        (
            &'static Transform,
            &'static Targeting,
            &'static TargetLocationHint,
        ),
    >,
    location_hints: Query<'w, 's, LocationHintData, With<LocationHint>>,
    velocities: Query<'w, 's, &'static LinearVelocity>,
}

impl<'s> KnownTargets<'_, 's> {
    /// Whether `character` targets something.
    pub fn has_target(&self, character: Entity) -> bool {
        self.characters.contains(character)
    }

    /// The location hint `character`'s motions steer by toward its target.
    pub fn location_hint(&self, character: Entity) -> Option<Entity> {
        let (_, _, location_hint) = self.characters.get(character).ok()?;
        Some(location_hint.get())
    }

    /// Whether `character` sees its target.
    pub fn is_in_sight(&self, character: Entity) -> Option<bool> {
        let (_, _, location_hint) = self.target_of(character)?;
        Some(location_hint.sight.in_sight)
    }

    /// How far `character` is from where it believes its target is.
    pub fn distance(&self, character: Entity) -> Option<f32> {
        let (transform, _, location_hint) = self.target_of(character)?;
        let believed_position = location_hint.transform.translation.xy();
        Some(transform.translation.xy().distance(believed_position))
    }

    /// The speed of `character`'s target while its hint is tracked, zero otherwise.
    pub fn speed(&self, character: Entity) -> Option<f32> {
        let (_, targeting, location_hint) = self.target_of(character)?;
        if location_hint.is_untracked {
            return Some(0.0);
        }
        let velocity = self.velocities.get(targeting.0);
        Some(velocity.map_or(0.0, |velocity| velocity.length()))
    }

    /// When `character` noticed its target, in virtual seconds.
    pub fn noticed_at(&self, character: Entity) -> Option<f32> {
        let (_, _, location_hint) = self.target_of(character)?;
        Some(**location_hint.noticed_at)
    }

    fn target_of(
        &self,
        character: Entity,
    ) -> Option<(&Transform, &Targeting, LocationHintDataItem<'_, 's>)> {
        let (transform, targeting, location_hint) = self.characters.get(character).ok()?;
        let location_hint = self.location_hints.get(location_hint.get()).ok()?;
        Some((transform, targeting, location_hint))
    }
}

fn location_hint(character: Entity, position: Vec2, now: f32) -> impl Bundle {
    (
        Name::new("Location hint"),
        LocationHint { character },
        NoticedAt(now),
        Transform::from_translation(position.extend(0.0)),
    )
}

/// Tracks the direction and distance of the watched entity while the character targets nothing.
pub(super) fn update_watched_entity_info(
    mut characters: Query<
        (&mut TargetInfo, &Transform, &Watching),
        (Without<Player>, Without<Targeting>),
    >,
    watched_entities: Query<&Transform>,
) {
    characters
        .par_iter_mut()
        .for_each(|(mut target_info, transform, watching)| {
            if let Ok(watched_transform) = watched_entities.get(watching.0) {
                target_info.record_observation(
                    transform.translation.xy(),
                    watched_transform.translation.xy(),
                );
            }
        });
}

/// Moves each tracked [`LocationHint`] onto its character's target. An untracked one, which has a
/// [`Lifespan`], stays where the target was last tracked.
pub(super) fn move_hints_to_subjects(
    mut location_hints: Query<(&LocationHint, &mut Transform), Without<Lifespan>>,
    characters: Query<&Targeting>,
    subjects: Query<&Transform, Without<LocationHint>>,
) {
    for (location_hint, mut transform) in &mut location_hints {
        let Ok(targeting) = characters.get(location_hint.character) else {
            continue;
        };
        let Ok(subject_transform) = subjects.get(targeting.0) else {
            continue;
        };
        let position = subject_transform
            .translation
            .xy()
            .extend(transform.translation.z);
        if transform.translation != position {
            transform.translation = position;
        }
    }
}

/// Gives a hint whose target is neither in sight nor held by a [`TargetLock`] a [`Lifespan`] of
/// [`TARGET_MEMORY_SECONDS`], and takes it away once the target is tracked again. When it ends,
/// the hint despawns and the character stops targeting; see
/// [`on_location_hint_removed_stop_targeting`].
pub(super) fn forget_untracked_hints(
    mut commands: Commands,
    location_hints: Query<(Entity, &LocationHint, &LocationHintSight, Has<Lifespan>)>,
    target_locks: Query<(), With<TargetLock>>,
) {
    for (entity, location_hint, sight, has_lifespan) in &location_hints {
        let is_tracked = sight.in_sight || target_locks.contains(location_hint.character);
        if is_tracked && has_lifespan {
            commands.entity(entity).remove::<Lifespan>();
        } else if !is_tracked && !has_lifespan {
            commands
                .entity(entity)
                .insert(Lifespan::new(TARGET_MEMORY_SECONDS));
        }
    }
}

/// Spawns a [`LocationHint`] on the new target. It starts out seen when the character sees the
/// watched entity, which is the target unless an attack chose another; the next sight check
/// corrects it. Only on add, so re-inserts from repeated hits and target switches keep the hint
/// and its [`NoticedAt`].
pub(super) fn on_targeting_added_spawn_location_hint(
    added: On<Add<Targeting>>,
    mut commands: Commands,
    time: Res<Time<Virtual>>,
    characters: Query<(&Targeting, &TargetInfo)>,
    transforms: Query<&Transform>,
) {
    let Ok((targeting, target_info)) = characters.get(added.entity) else {
        return;
    };
    let Ok(target_transform) = transforms.get(targeting.0) else {
        return;
    };

    commands.spawn((
        location_hint(
            added.entity,
            target_transform.translation.xy(),
            time.elapsed_secs(),
        ),
        LocationHintSight {
            in_sight: target_info.line_of_sight,
        },
    ));
}

/// Despawns the [`LocationHint`] of a character that stops targeting, such as when its target
/// despawns.
pub(super) fn on_targeting_removed_despawn_location_hint(
    removed: On<Remove<Targeting>>,
    mut commands: Commands,
    characters: Query<&TargetLocationHint>,
) {
    if let Ok(location_hint) = characters.get(removed.entity) {
        commands.entity(location_hint.get()).try_despawn();
    }
}

/// Stops targeting once the character's [`LocationHint`] is gone.
pub(super) fn on_location_hint_removed_stop_targeting(
    removed: On<Remove<TargetLocationHint>>,
    mut commands: Commands,
) {
    commands.entity(removed.entity).try_remove::<Targeting>();
}
