mod ability;
mod animation;
mod brain;
mod enemy;
mod kinematics;
mod motion;
mod npc;
mod perception;
mod player;

use avian2d::prelude::*;
use bevy::prelude::*;

pub(in crate::character) use self::ability::Allies;
use self::animation::{AnimationSheet, CharacterAnimationState};
pub(in crate::character) use self::kinematics::{BlockedState, physical_collider};
use crate::prelude::*;

pub mod prelude {
    pub use super::Character;
    pub use super::ability::{Abilities, Ability};
    #[cfg(feature = "dev")]
    pub use super::brain::{
        BehaviorScoreExplanation, BrainDefinition, ClearBrain, ConsiderationInput, FreezeBrain,
        RunningBehaviorInfo, ScoreMapping, SkipReason, StartRollOutcome, StepBrain, ThresholdSide,
    };
    pub use super::brain::{Brain, ScoreTrace};
    pub use super::enemy::{Enemy, EnemyKind, EnemySpawn, SpawnEnemies};
    pub use super::kinematics::{
        FacingDirection, InterruptionState, Kinematics, KnockedBack, Vision,
    };
    #[cfg(feature = "dev")]
    pub use super::motion::{
        Home, HomeArea, MotionFinished, MotionPath, MotionPaths, MotionSources, Steering,
    };
    pub use super::motion::{MotionKey, RunningMotion, Wander, WanderProgress};
    pub use super::npc::{Npc, NpcKind, NpcSpawn, SpawnNpcs};
    #[cfg(feature = "dev")]
    pub use super::perception::{KnownTargets, TargetInfo};
    #[cfg(feature = "dev_tools")]
    pub use super::perception::{RecentHit, SightRay, VisionCone, attacker_hint};
    #[cfg(feature = "dev")]
    pub use super::player::CombatControls;
    pub use super::player::{
        Attribute, GameProgress, InteractionZone, Player, PlayerAim, PlayerAttributes,
        PlayerInteraction, PlayerInteractionRadius,
    };
    #[cfg(feature = "dev_native")]
    pub use super::player::{PlayerMovement, UseMainhand, UseOffhand, place_player_aim};
}

pub(super) fn plugin(app: &mut App) {
    app.add_plugins((player::plugin, enemy::plugin, npc::plugin));

    app.add_plugins((
        animation::plugin,
        brain::plugin,
        motion::plugin,
        perception::plugin,
    ));

    app.add_observer(ability::on_ability_added);

    app.add_systems(
        FixedUpdate,
        kinematics::kinematics_to_velocity.in_set(MainSystems::InGame),
    );
}

#[derive(Component, Default)]
#[require(RigidBody,
    LockedAxes = LockedAxes::new().lock_rotation(),
    TransformInterpolation,
    // Set stable mass for characters so speed can be compared numerically
    Mass(50.0),
    NoAutoMass,
    CharacterAnimationState,
    Vision,
    ItemCapacity(10),
    AnimationTimer,
    AnimationSheet,
    YSort::from_offset(CHARACTER_FEET_POS_OFFSET))]
pub struct Character;
