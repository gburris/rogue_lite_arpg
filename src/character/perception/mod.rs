mod location_hint;
mod notice;

use bevy::prelude::*;

pub use self::location_hint::{KnownTargets, RecentHit, TargetInfo};
use self::location_hint::{
    LocationHintOf, LocationHintSight, LocationHints, SubjectHintOf, location_hint,
};
pub(super) use self::notice::Watching;
#[cfg(feature = "dev_tools")]
pub use self::notice::attacker_hint;
pub use self::notice::{SightRay, VisionCone};
use crate::prelude::*;

/// Ordered perception phases: tracking the watched entity and each location hint, noticing and
/// forgetting, then aim.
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

    app.add_observer(notice::on_damage_notice_attacker)
        .add_observer(location_hint::on_defeated_forget_hints)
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
                    notice::notice_watched_entity,
                    location_hint::forget_untracked_hints,
                )
                    .in_set(PerceptionSystems::Notice),
                notice::update_aim_position.in_set(PerceptionSystems::Aim),
            ),
        );
}
