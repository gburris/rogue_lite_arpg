use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::Watching;
use crate::prelude::*;

/// Seconds a character keeps a target it can no longer see.
const TARGET_MEMORY_SECONDS: f32 = 3.0;

/// Distance within which a character notices the watched entity even outside its vision cone.
const NOTICE_DISTANCE: f32 = 3.0 * TILE_SIZE as f32;

/// Stores calculated perception data for a given potential or current target. A target out of
/// sight is tracked at its last known position; see [`update_target_info`].
#[derive(Component, Default, Clone)]
pub struct TargetInfo {
    /// Distance to the observed entity.
    pub distance: f32,
    /// Direction vector pointing to the observed entity.
    pub(super) direction: Vec2,
    /// World position of the observed entity.
    pub position: Vec2,
    /// Intended world velocity of the observed entity.
    velocity: Vec2,
    /// Whether the observed entity is within an unobstructed line of sight (based on `SightRay`).
    pub line_of_sight: bool,
    /// Whether the observed entity is within the entity’s vision cone angle.
    pub(super) in_vision_cone: bool,
    /// When the current `Targeting` was acquired, in virtual seconds.
    targeted_at: f32,
    /// When the target was last in sight or held by a `TargetLock`, in virtual seconds.
    last_seen_at: f32,
}

impl TargetInfo {
    /// Records where the observed entity is relative to `observer_position`, and how it moves.
    fn record_observation(
        &mut self,
        observer_position: Vec2,
        target_position: Vec2,
        target_velocity: Vec2,
    ) {
        let offset = target_position - observer_position;
        self.direction = offset.normalize_or_zero();
        self.distance = offset.length();
        self.position = target_position;
        self.velocity = target_velocity;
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
/// character has one from when targeting starts until it ends, kept where [`TargetInfo`] tracks
/// the target.
#[derive(Component, Clone, Copy, Debug)]
#[relationship(relationship_target = TargetLocationHint)]
pub(in crate::character) struct LocationHint {
    pub character: Entity,
}

/// The [`LocationHint`] for this character's target.
#[derive(Component, Debug)]
#[relationship_target(relationship = LocationHint, linked_spawn)]
pub(in crate::character) struct TargetLocationHint(Entity);

/// Tracks the target's position without line of sight until removed. Damage aggro schedules its
/// removal.
#[derive(Component)]
pub struct TargetLock;

/// What each character knows about the target it fights, for the brain to read. Each read is
/// `None` (or `false`) while the character targets nothing.
#[derive(SystemParam)]
pub(in crate::character) struct KnownTargets<'w, 's> {
    targets: Query<'w, 's, (&'static TargetInfo, &'static TargetLocationHint), With<Targeting>>,
}

impl KnownTargets<'_, '_> {
    /// Whether `character` targets something.
    pub(in crate::character) fn has_target(&self, character: Entity) -> bool {
        self.targets.contains(character)
    }

    /// The location hint `character`'s motions steer by toward its target.
    pub(in crate::character) fn location_hint(&self, character: Entity) -> Option<Entity> {
        let (_, location_hint) = self.targets.get(character).ok()?;
        Some(location_hint.0)
    }

    /// Whether `character` sees its target.
    pub(in crate::character) fn is_in_sight(&self, character: Entity) -> Option<bool> {
        Some(self.target_info(character)?.line_of_sight)
    }

    /// How far `character` is from where it tracks its target.
    pub(in crate::character) fn distance(&self, character: Entity) -> Option<f32> {
        Some(self.target_info(character)?.distance)
    }

    /// The intended speed of `character`'s target; zero while it stands at its last known position
    /// (see [`update_target_info`]).
    pub(in crate::character) fn speed(&self, character: Entity) -> Option<f32> {
        Some(self.target_info(character)?.velocity.length())
    }

    /// When `character` started targeting, in virtual seconds.
    pub(in crate::character) fn targeted_at(&self, character: Entity) -> Option<f32> {
        Some(self.target_info(character)?.targeted_at)
    }

    fn target_info(&self, character: Entity) -> Option<&TargetInfo> {
        let (target_info, _) = self.targets.get(character).ok()?;
        Some(target_info)
    }
}

/// Tracks the direction and distance of the target (or the watched entity without one). A target
/// that is neither in sight nor held by a [`TargetLock`] stays at its last known position, as if
/// standing still there.
pub(super) fn update_target_info(
    time: Res<Time<Virtual>>,
    mut npc_query: Query<
        (
            &mut TargetInfo,
            &Transform,
            &Watching,
            Option<&Targeting>,
            Has<TargetLock>,
        ),
        Without<Player>,
    >,
    target_query: Query<(&Transform, Option<(&Kinematics, &StatMultipliers)>)>,
) {
    let now = time.elapsed_secs();
    npc_query.par_iter_mut().for_each(
        |(mut target_info, transform, watching, targeting, has_lock)| {
            let target_entity = targeting.map_or(watching.0, |t| t.0);
            let Ok((target_transform, target_movement)) = target_query.get(target_entity) else {
                return;
            };
            let position = transform.translation.xy();
            let target_position = target_transform.translation.xy();

            let tracked_live = targeting.is_none() || target_info.line_of_sight || has_lock;
            if tracked_live {
                let target_velocity = target_movement
                    .map_or(Vec2::ZERO, |(kinematics, stat_multipliers)| {
                        kinematics.velocity(stat_multipliers.speed)
                    });
                target_info.last_seen_at = now;
                target_info.record_observation(position, target_position, target_velocity);
            } else {
                let last_known_position = target_info.position;
                target_info.record_observation(position, last_known_position, Vec2::ZERO);
            }
        },
    );
}

/// Moves each [`LocationHint`] to where its character tracks the target.
pub(super) fn move_location_hints(
    characters: Query<(&TargetInfo, &TargetLocationHint)>,
    mut location_hints: Query<&mut Transform, With<LocationHint>>,
) {
    for (target_info, location_hint) in &characters {
        if let Ok(mut transform) = location_hints.get_mut(location_hint.0) {
            transform.translation = target_info.position.extend(transform.translation.z);
        }
    }
}

/// Records when targeting begins. Only on add, so re-inserts from repeated
/// hits and target switches keep the clock.
pub(super) fn on_targeting_added_record_time(
    added: On<Add<Targeting>>,
    time: Res<Time<Virtual>>,
    mut target_infos: Query<&mut TargetInfo>,
) {
    if let Ok(mut target_info) = target_infos.get_mut(added.entity) {
        target_info.targeted_at = time.elapsed_secs();
        target_info.last_seen_at = time.elapsed_secs();
    }
}

pub(super) fn on_targeting_added_spawn_location_hint(
    added: On<Add<Targeting>>,
    mut commands: Commands,
    target_infos: Query<&TargetInfo>,
) {
    let position = target_infos
        .get(added.entity)
        .map_or(Vec2::ZERO, |target_info| target_info.position);

    commands.spawn((
        Name::new("Location hint"),
        LocationHint {
            character: added.entity,
        },
        Transform::from_translation(position.extend(0.0)),
    ));
}

pub(super) fn on_targeting_removed_despawn_location_hint(
    removed: On<Remove<Targeting>>,
    mut commands: Commands,
    location_hints: Query<&TargetLocationHint>,
) {
    if let Ok(location_hint) = location_hints.get(removed.entity) {
        commands.entity(location_hint.0).try_despawn();
    }
}

/// Stops targeting a target unseen for [`TARGET_MEMORY_SECONDS`].
pub(super) fn forget_unseen_targets(
    mut commands: Commands,
    time: Res<Time<Virtual>>,
    npc_query: Query<(&TargetInfo, Entity), With<Targeting>>,
) {
    let now = time.elapsed_secs();
    for (target_info, entity) in &npc_query {
        if now - target_info.last_seen_at > TARGET_MEMORY_SECONDS {
            commands.entity(entity).remove::<Targeting>();
        }
    }
}
