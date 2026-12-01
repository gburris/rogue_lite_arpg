use avian2d::prelude::LinearVelocity;
use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::{VisionCone, Watching};
use crate::prelude::*;

/// Seconds a character keeps a hint whose subject it no longer tracks.
const HINT_MEMORY_SECONDS: f32 = 3.0;

/// Seconds a hit keeps its attacker tracked without sight.
const RECENT_HIT_SECONDS: f32 = 6.0;

/// Distance within which a character notices the watched entity even outside its vision cone.
const NOTICE_DISTANCE: f32 = 3.0 * TILE_SIZE as f32;

/// What a character perceives of the entity it watches for, while it knows nothing; see
/// [`update_watched_entity_info`].
#[derive(Component, Clone, Copy, Debug, Default)]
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

    /// Distance within which a character notices outside its vision cone; see
    /// [`Self::is_noticed`].
    #[cfg(feature = "dev")]
    pub fn notice_distance() -> f32 {
        NOTICE_DISTANCE
    }

    /// Whether the observed entity is in line of sight and either inside the vision cone or
    /// within [`NOTICE_DISTANCE`].
    pub(super) fn is_noticed(&self) -> bool {
        self.line_of_sight && (self.in_vision_cone || self.is_within(NOTICE_DISTANCE))
    }
}

/// Links a location hint to the character that holds it. A location hint is one character's
/// belief about one entity it knows, its [`SubjectHintOf`], and its `Transform` is where the
/// character believes that entity is. Motions steer by it.
#[derive(Component, Clone, Copy, Debug)]
#[relationship(relationship_target = LocationHints)]
pub(super) struct LocationHintOf {
    pub character: Entity,
}

/// The location hints a character holds, one per entity it knows.
#[derive(Component, Debug)]
#[relationship_target(relationship = LocationHintOf, linked_spawn)]
pub(super) struct LocationHints(Vec<Entity>);

impl LocationHints {
    /// The location hint about `subject` among these, if the character knows it.
    pub(super) fn hint_about(
        &self,
        subject: Entity,
        subject_hints: &Query<&SubjectHintOf>,
    ) -> Option<Entity> {
        self.iter().find(|&location_hint| {
            subject_hints
                .get(location_hint)
                .is_ok_and(|subject_hint_of| subject_hint_of.subject == subject)
        })
    }
}

/// Links a location hint to the entity it is about.
#[derive(Component, Clone, Copy, Debug)]
#[relationship(relationship_target = SubjectHints)]
pub(super) struct SubjectHintOf {
    pub subject: Entity,
}

/// The location hints characters hold about this entity.
#[derive(Component, Debug)]
#[relationship_target(relationship = SubjectHintOf, linked_spawn)]
pub(super) struct SubjectHints(Vec<Entity>);

/// When a character noticed the subject of its location hint, in virtual seconds.
#[derive(Component, Clone, Copy, Debug, Deref)]
struct NoticedAt(f32);

/// Whether a character sees the subject of its location hint, updated every frame by the sight
/// check.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LocationHintSight {
    pub in_sight: bool,
}

/// Keeps a location hint tracked without sight for [`RECENT_HIT_SECONDS`] after its subject hit
/// the character. Each hit restarts it.
#[derive(Component, Clone, Debug, Deref, DerefMut)]
pub struct RecentHit(Timer);

impl Default for RecentHit {
    fn default() -> Self {
        Self(Timer::from_seconds(RECENT_HIT_SECONDS, TimerMode::Once))
    }
}

/// The components of a location hint that [`KnownTargets`] reads.
#[derive(QueryData)]
struct LocationHintData {
    entity: Entity,
    transform: &'static Transform,
    subject_hint_of: &'static SubjectHintOf,
    noticed_at: &'static NoticedAt,
    sight: &'static LocationHintSight,
    lifespan: Option<&'static Lifespan>,
    is_recently_hit: Has<RecentHit>,
}

/// What each character knows through its location hints.
#[derive(SystemParam)]
pub struct KnownTargets<'w, 's> {
    characters: Query<'w, 's, (&'static Transform, &'static LocationHints)>,
    location_hints: Query<'w, 's, LocationHintData>,
    velocities: Query<'w, 's, &'static LinearVelocity>,
    time: Res<'w, Time<Virtual>>,
}

impl<'s> KnownTargets<'_, 's> {
    /// Whether `character` knows anything to target.
    pub fn has_target(&self, character: Entity) -> bool {
        self.characters.contains(character)
    }

    /// The target of `character`, the nearest of its location hints.
    pub fn target(&self, character: Entity) -> Option<KnownHint<'_, 's>> {
        self.hints(character)
            .min_by(|first, second| first.distance().total_cmp(&second.distance()))
    }

    /// Every location hint `character` holds, in no particular order.
    pub fn hints(&self, character: Entity) -> impl Iterator<Item = KnownHint<'_, 's>> {
        self.characters
            .get(character)
            .into_iter()
            .flat_map(move |(transform, location_hints)| {
                let character_position = transform.translation.xy();
                self.location_hints
                    .iter_many(location_hints.iter())
                    .map(move |location_hint| KnownHint {
                        known_targets: self,
                        character_position,
                        location_hint: location_hint
                            .expect("location hint spawned without its facts"),
                    })
            })
    }
}

/// One location hint of a character, as [`KnownTargets`] reads it.
pub struct KnownHint<'a, 's> {
    known_targets: &'a KnownTargets<'a, 's>,
    character_position: Vec2,
    location_hint: LocationHintDataItem<'a, 's>,
}

impl KnownHint<'_, '_> {
    /// The location hint entity, which motions steer by.
    pub fn entity(&self) -> Entity {
        self.location_hint.entity
    }

    /// Where the character believes the hint's subject is.
    pub fn believed_position(&self) -> Vec2 {
        self.location_hint.transform.translation.xy()
    }

    /// How far the character is from where it believes the subject is.
    pub fn distance(&self) -> f32 {
        self.character_position.distance(self.believed_position())
    }

    /// Whether the character sees the subject.
    pub fn is_in_sight(&self) -> bool {
        self.location_hint.sight.in_sight
    }

    /// Whether the hint still follows its subject, which it does until it gets a [`Lifespan`].
    pub fn is_tracked(&self) -> bool {
        self.location_hint.lifespan.is_none()
    }

    /// The subject's speed while the hint is tracked, zero otherwise.
    pub fn speed(&self) -> f32 {
        if !self.is_tracked() {
            return 0.0;
        }
        let velocity = self
            .known_targets
            .velocities
            .get(self.location_hint.subject_hint_of.subject);
        velocity.map_or(0.0, |velocity| velocity.length())
    }

    /// Seconds since the character noticed the subject.
    pub fn seconds_since_noticed(&self) -> f32 {
        self.known_targets.time.elapsed_secs() - **self.location_hint.noticed_at
    }

    /// The entity the hint is about.
    #[cfg(feature = "dev")]
    pub fn subject(&self) -> Entity {
        self.location_hint.subject_hint_of.subject
    }

    /// The countdown to forgetting the subject, present while the hint is untracked.
    #[cfg(feature = "dev")]
    pub fn lifespan(&self) -> Option<&Lifespan> {
        self.location_hint.lifespan
    }

    /// Whether a [`RecentHit`] keeps the hint tracked.
    #[cfg(feature = "dev")]
    pub fn is_recently_hit(&self) -> bool {
        self.location_hint.is_recently_hit
    }
}

pub(super) fn location_hint(
    character: Entity,
    subject: Entity,
    position: Vec2,
    now: f32,
    sight: LocationHintSight,
) -> impl Bundle {
    (
        Name::new("Location hint"),
        LocationHintOf { character },
        SubjectHintOf { subject },
        NoticedAt(now),
        sight,
        Transform::from_translation(position.extend(0.0)),
    )
}

/// Tracks the direction and distance of the watched entity while the character knows nothing.
pub(super) fn update_watched_entity_info(
    mut characters: Query<
        (&mut TargetInfo, &Transform, &Watching),
        (Without<Player>, Without<LocationHints>),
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

/// Moves each tracked location hint onto its subject. An untracked one, which has a
/// [`Lifespan`], stays where its subject was last tracked.
pub(super) fn move_hints_to_subjects(
    mut location_hints: Query<(&SubjectHintOf, &mut Transform), Without<Lifespan>>,
    subjects: Query<&Transform, Without<SubjectHintOf>>,
) {
    for (subject_hint_of, mut transform) in &mut location_hints {
        let Ok(subject_transform) = subjects.get(subject_hint_of.subject) else {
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

/// Ends each [`RecentHit`] whose time is up. Then gives a location hint whose subject is neither
/// in sight nor recently hit the character a [`Lifespan`] of [`HINT_MEMORY_SECONDS`], and takes it
/// away once the subject is tracked again.
pub(super) fn forget_untracked_hints(
    mut commands: Commands,
    time: Res<Time<Virtual>>,
    mut location_hints: Query<(
        Entity,
        &LocationHintSight,
        Option<&mut RecentHit>,
        Has<Lifespan>,
    )>,
) {
    for (location_hint, sight, recent_hit, has_lifespan) in &mut location_hints {
        let mut is_recently_hit = false;
        if let Some(mut recent_hit) = recent_hit {
            is_recently_hit = !recent_hit.tick(time.delta()).is_finished();
            if !is_recently_hit {
                commands.entity(location_hint).remove::<RecentHit>();
            }
        }
        let is_tracked = sight.in_sight || is_recently_hit;
        if is_tracked && has_lifespan {
            commands.entity(location_hint).remove::<Lifespan>();
        } else if !is_tracked && !has_lifespan {
            commands
                .entity(location_hint)
                .insert(Lifespan::new(HINT_MEMORY_SECONDS));
        }
    }
}

/// Despawns the location hints about a defeated entity and the ones it holds, and removes its
/// [`VisionCone`] so it notices nothing more.
pub(super) fn on_defeated_forget_hints(defeated: On<Defeated>, mut commands: Commands) {
    commands
        .entity(defeated.entity)
        .despawn_related::<SubjectHints>()
        .despawn_related::<LocationHints>()
        .remove::<VisionCone>();
}
