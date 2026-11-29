mod location_hint;
mod notice;

use bevy::prelude::*;

pub use self::location_hint::{KnownTargets, TargetInfo, TargetLock, Targeting};
use self::location_hint::{LocationHint, LocationHintSight, TargetLocationHint};
pub(super) use self::notice::Watching;
#[cfg(feature = "dev_native")]
pub use self::notice::lock_onto_target;
pub use self::notice::{SightRay, VisionCone};
use crate::prelude::*;

/// Ordered perception phases: tracking the watched entity and each target's location hint,
/// starting and stopping targeting, then aim.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum PerceptionSystems {
    Track,
    Notice,
    Aim,
}

pub(super) fn plugin(app: &mut App) {
    app.configure_sets(
        Update,
        (
            PerceptionSystems::Track,
            PerceptionSystems::Notice,
            PerceptionSystems::Aim,
        )
            .chain()
            .in_set(SimulationSystems::Perceive),
    );

    app.add_observer(notice::on_damage_aggro)
        .add_observer(location_hint::on_targeting_added_spawn_location_hint)
        .add_observer(location_hint::on_targeting_removed_despawn_location_hint)
        .add_observer(location_hint::on_location_hint_removed_stop_targeting)
        .add_systems(
            Update,
            (
                (
                    location_hint::move_hints_to_subjects,
                    location_hint::update_watched_entity_info,
                    notice::update_watched_entity_sight,
                    notice::update_hint_sight,
                )
                    .chain()
                    .in_set(PerceptionSystems::Track),
                (
                    notice::target_noticed_watched_entity,
                    location_hint::forget_untracked_hints,
                )
                    .in_set(PerceptionSystems::Notice),
                notice::update_aim_position.in_set(PerceptionSystems::Aim),
            ),
        );
}
