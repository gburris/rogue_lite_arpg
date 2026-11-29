use std::f32::consts::FRAC_PI_4;

use avian2d::prelude::{Position, SpatialQuery, SpatialQueryFilter};
use bevy::prelude::*;

use super::{TargetInfo, TargetLock, TargetedBy, Targeting};
use crate::prelude::*;

const TARGET_LOCK_SECONDS: f32 = 6.0;

/// How wide an entity's vision cone is.
#[derive(Component)]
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

    fn contains_direction(&self, aim_direction: Vec2, direction: Vec2) -> bool {
        direction.dot(aim_direction) > self.half_angle.cos()
    }
}

/// The ray a character sees its target along, cast toward the target's feet each frame.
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
}

/// The entity this one watches for, to target once sighted.
#[derive(Component, FromTemplate, Clone)]
#[relationship(relationship_target = WatchedBy)]
pub(in crate::character) struct Watching(pub Entity);

/// Inverse of [`Watching`].
#[derive(Component)]
#[relationship_target(relationship = Watching)]
pub(in crate::character) struct WatchedBy(Vec<Entity>);

/// Aims vision at the target while targeting, otherwise along the facing direction, as far out as
/// the tracked target.
pub(super) fn update_aim_position(
    mut character_query: Query<
        (&mut Vision, &TargetInfo, Has<Targeting>, &FacingDirection),
        Without<Player>,
    >,
) {
    character_query.par_iter_mut().for_each(
        |(mut vision, target_info, has_target, facing_direction)| {
            vision.aim_direction = if has_target {
                target_info.direction
            } else {
                facing_direction.to_vec2()
            };
            vision.aim_distance = target_info.distance;
        },
    );
}

/// Updates line of sight (the [`SightRay`] hit the target or one of its children) and
/// whether the target is inside the vision cone.
///
/// The ray runs between the physics positions the collision pipeline holds, so aim and colliders
/// agree and a small hurtbox is hit at any frame rate.
pub(super) fn update_target_sight(
    spatial_query: SpatialQuery,
    mut npc_query: Query<(
        &mut TargetInfo,
        &SightRay,
        &Position,
        &Vision,
        &VisionCone,
        &Watching,
        Option<&Targeting>,
    )>,
    target_query: Query<(&Position, Option<&Children>), Or<(With<WatchedBy>, With<TargetedBy>)>>,
) {
    npc_query.par_iter_mut().for_each(
        |(mut target_info, sight_ray, position, vision, vision_cone, watching, targeting)| {
            target_info.in_vision_cone =
                vision_cone.contains_direction(vision.aim_direction, target_info.direction);

            let target_entity = targeting.map_or(watching.0, |t| t.0);
            let Ok((target_position, target_children)) = target_query.get(target_entity) else {
                target_info.line_of_sight = false;
                return;
            };
            let ray_origin = position.0 + sight_ray.origin;
            // Aimed at the feet, which a wall never covers, unlike the head of a character
            // standing under one.
            let target_feet = target_position.0 + Vec2::Y * CHARACTER_FEET_POS_OFFSET;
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
            target_info.line_of_sight = hit.is_some_and(|hit| {
                hit.entity == target_entity
                    || target_children.is_some_and(|children| children.contains(&hit.entity))
            });
        },
    );
}

/// Targets the attacker on any hit, ignoring sight, or the watched entity for
/// attacker-less damage.
pub(super) fn on_damage_aggro(
    damage_dealt: On<DamageDealt>,
    mut commands: Commands,
    target_query: Query<&Watching>,
) {
    let damaged_entity = damage_dealt.entity;

    let attacker_or_watched = damage_dealt.attacker.or_else(|| {
        target_query
            .get(damaged_entity)
            .ok()
            .map(|watching| watching.0)
    });

    if let Some(target) = attacker_or_watched {
        debug!("I've been hit: {damaged_entity}, attacking: {target}");
        lock_onto_target(&mut commands, damaged_entity, target);
    }
}

/// Makes `entity` target `target` and keep it without sight for [`TARGET_LOCK_SECONDS`].
pub fn lock_onto_target(commands: &mut Commands, entity: Entity, target: Entity) {
    commands
        .entity(entity)
        .insert((TargetLock, Targeting(target)));

    schedule_component_removal::<TargetLock>(commands, entity, TARGET_LOCK_SECONDS);
}

/// Starts targeting the watched entity once it is noticed; see [`TargetInfo::is_noticed`].
pub(super) fn target_noticed_watched_entity(
    mut commands: Commands,
    npc_query: Query<(&TargetInfo, &Watching, Entity), Without<Targeting>>,
) {
    for (target_info, watching, entity) in &npc_query {
        if target_info.is_noticed() {
            commands.entity(entity).insert(Targeting(watching.0));
        }
    }
}
