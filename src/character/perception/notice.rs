use std::f32::consts::FRAC_PI_4;

use avian2d::prelude::{Position, SpatialQuery, SpatialQueryFilter};
use bevy::prelude::*;

use super::{
    KnownTargets, LocationHintOf, LocationHintSight, LocationHints, RecentHit, SubjectHintOf,
    TargetInfo, location_hint,
};
use crate::prelude::*;

/// How wide an entity's vision cone is. Its presence turns noticing on.
#[derive(Component, Clone, Copy, Debug)]
#[component(immutable)]
#[require(Vision, TargetInfo)]
pub struct VisionCone {
    /// In radians; `PI / 4.0` is a 90° cone.
    half_angle: f32,
}

impl Default for VisionCone {
    fn default() -> Self {
        Self {
            half_angle: FRAC_PI_4,
        }
    }
}

impl VisionCone {
    /// A zero-width cone, which never contains a direction.
    #[cfg(feature = "dev_tools")]
    pub fn blind() -> Self {
        Self { half_angle: 0.0 }
    }

    #[cfg(feature = "dev")]
    pub fn half_angle(self) -> f32 {
        self.half_angle
    }

    fn contains_direction(self, aim_direction: Vec2, direction: Vec2) -> bool {
        direction.dot(aim_direction) > self.half_angle.cos()
    }
}

/// The ray a character sees along, cast each frame toward the feet of each entity it looks for.
#[derive(Component, Clone, Debug, Default)]
pub struct SightRay {
    origin: Vec2,
    range: f32,
    filter: SpatialQueryFilter,
}

impl SightRay {
    /// Sees out to `range`, from `origin_height` above the character, through everything `filter`
    /// leaves out. Cast it from the height of the body collider, which walls keep clear of: a ray
    /// from the sprite's center starts inside the wall the character stands under.
    pub(in crate::character) fn new(
        range: f32,
        origin_height: f32,
        filter: SpatialQueryFilter,
    ) -> Self {
        Self {
            origin: Vec2::new(0.0, origin_height),
            range,
            filter,
        }
    }

    #[cfg(feature = "dev_tools")]
    pub fn range(&self) -> f32 {
        self.range
    }

    /// Where the ray starts, relative to the character.
    #[cfg(feature = "dev")]
    pub fn origin(&self) -> Vec2 {
        self.origin
    }
}

/// The entity this one watches for, to notice once sighted.
#[derive(Component, FromTemplate, Clone)]
#[relationship(relationship_target = WatchedBy)]
pub(in crate::character) struct Watching(pub Entity);

/// Inverse of [`Watching`].
#[derive(Component)]
#[relationship_target(relationship = Watching)]
pub(in crate::character) struct WatchedBy(Vec<Entity>);

/// A location hint about `attacker`, which hit `character` from `position` at `now`; see
/// [`RecentHit`].
pub fn attacker_hint(character: Entity, attacker: Entity, position: Vec2, now: f32) -> impl Bundle {
    (
        location_hint(
            character,
            attacker,
            position,
            now,
            LocationHintSight { in_sight: false },
        ),
        RecentHit::default(),
    )
}

/// Aims vision at where the character believes its target is, otherwise along the facing
/// direction as far out as the watched entity.
pub(super) fn update_aim_position(
    mut characters: Query<
        (
            Entity,
            &mut Vision,
            &Transform,
            &TargetInfo,
            &FacingDirection,
        ),
        Without<Player>,
    >,
    known_targets: KnownTargets,
) {
    characters.par_iter_mut().for_each(
        |(character, mut vision, transform, target_info, facing_direction)| {
            let target_offset = known_targets
                .target(character)
                .map(|target| target.believed_position() - transform.translation.xy());
            if let Some(offset) = target_offset {
                vision.aim_direction = offset.normalize_or_zero();
                vision.aim_distance = offset.length();
            } else {
                vision.aim_direction = facing_direction.to_vec2();
                vision.aim_distance = target_info.distance;
            }
        },
    );
}

/// Updates whether a character that knows nothing sees the watched entity and has it inside its
/// vision cone.
pub(super) fn update_watched_entity_sight(
    spatial_query: SpatialQuery,
    mut characters: Query<
        (
            &mut TargetInfo,
            &SightRay,
            &Position,
            &Vision,
            &VisionCone,
            &Watching,
        ),
        Without<LocationHints>,
    >,
    watched_entities: Query<(&Position, Option<&Children>)>,
) {
    characters.par_iter_mut().for_each(
        |(mut target_info, sight_ray, position, vision, vision_cone, watching)| {
            target_info.in_vision_cone =
                vision_cone.contains_direction(vision.aim_direction, target_info.direction);
            target_info.line_of_sight = watched_entities.get(watching.0).is_ok_and(
                |(watched_position, watched_children)| {
                    sight_ray_reaches_target(
                        &spatial_query,
                        sight_ray,
                        position.0,
                        watching.0,
                        watched_position.0,
                        watched_children,
                    )
                },
            );
        },
    );
}

/// Updates whether each character sees the subject of each of its location hints. Ignores the
/// vision cone: the subject counts as seen wherever the sight ray reaches it.
pub(super) fn update_hint_sight(
    spatial_query: SpatialQuery,
    mut location_hints: Query<(&LocationHintOf, &SubjectHintOf, &mut LocationHintSight)>,
    characters: Query<(&SightRay, &Position)>,
    subjects: Query<(&Position, Option<&Children>)>,
) {
    location_hints
        .par_iter_mut()
        .for_each(|(location_hint_of, subject_hint_of, mut sight)| {
            let subject = subject_hint_of.subject;
            let in_sight =
                characters
                    .get(location_hint_of.character)
                    .is_ok_and(|(sight_ray, position)| {
                        subjects
                            .get(subject)
                            .is_ok_and(|(subject_position, subject_children)| {
                                sight_ray_reaches_target(
                                    &spatial_query,
                                    sight_ray,
                                    position.0,
                                    subject,
                                    subject_position.0,
                                    subject_children,
                                )
                            })
                    });
            sight.set_if_neq(LocationHintSight { in_sight });
        });
}

/// The ray runs between the physics positions the collision pipeline holds, so aim and colliders
/// agree and a small hurtbox is hit at any frame rate.
fn sight_ray_reaches_target(
    spatial_query: &SpatialQuery,
    sight_ray: &SightRay,
    position: Vec2,
    target: Entity,
    target_position: Vec2,
    target_children: Option<&Children>,
) -> bool {
    let ray_origin = position + sight_ray.origin;
    // Aimed at the feet, which a wall never covers, unlike the head of a character standing under
    // one.
    let target_feet = target_position + Vec2::Y * CHARACTER_FEET_POS_OFFSET;
    let hit = Dir2::new(target_feet - ray_origin)
        .ok()
        .and_then(|direction| {
            spatial_query.cast_ray(
                ray_origin,
                direction,
                sight_ray.range,
                true,
                &sight_ray.filter,
            )
        });
    hit.is_some_and(|hit| {
        hit.entity == target
            || target_children.is_some_and(|children| children.contains(&hit.entity))
    })
}

/// Restarts the [`RecentHit`] on the location hint about a hit's attacker, first spawning the hint
/// if the character doesn't know the attacker. The hint is tracked from the hit on, so it loses
/// any [`Lifespan`] at once. Damage without an attacker, such as a burn tick, notices no one, and
/// neither does a dead character or one without a [`VisionCone`], such as the player. A dead
/// attacker isn't noticed.
pub(super) fn on_damage_notice_attacker(
    damage_dealt: On<DamageDealt>,
    mut commands: Commands,
    time: Res<Time<Virtual>>,
    characters: Query<(&Health, Option<&LocationHints>), With<VisionCone>>,
    subject_hints: Query<&SubjectHintOf>,
    attackers: Query<(&Health, &Transform)>,
) {
    let Some(attacker) = damage_dealt.attacker else {
        return;
    };
    let Ok((health, location_hints)) = characters.get(damage_dealt.entity) else {
        return;
    };
    let Ok((attacker_health, attacker_transform)) = attackers.get(attacker) else {
        return;
    };
    if health.is_dead() || attacker_health.is_dead() {
        return;
    }

    let known_hint = location_hints
        .and_then(|location_hints| location_hints.hint_about(attacker, &subject_hints));
    if let Some(location_hint) = known_hint {
        commands
            .entity(location_hint)
            .insert(RecentHit::default())
            .remove::<Lifespan>();
    } else {
        commands.spawn(attacker_hint(
            damage_dealt.entity,
            attacker,
            attacker_transform.translation.xy(),
            time.elapsed_secs(),
        ));
    }
}

/// Spawns a location hint about the watched entity once a character that knows nothing notices
/// it; see [`TargetInfo::is_noticed`].
pub(super) fn notice_watched_entity(
    mut commands: Commands,
    time: Res<Time<Virtual>>,
    characters: Query<(Entity, &TargetInfo, &Watching), (With<VisionCone>, Without<LocationHints>)>,
    watched_entities: Query<&Transform>,
) {
    for (character, target_info, watching) in &characters {
        if !target_info.is_noticed() {
            continue;
        }
        let Ok(watched_transform) = watched_entities.get(watching.0) else {
            continue;
        };
        commands.spawn(location_hint(
            character,
            watching.0,
            watched_transform.translation.xy(),
            time.elapsed_secs(),
            LocationHintSight { in_sight: true },
        ));
    }
}
