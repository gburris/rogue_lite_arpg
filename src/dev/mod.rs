//! Development tooling: debug rendering and inspection, the F3 overlay, `game/…` diagnostics,
//! the remote protocol server, Tracy plots, hitch marking and detection, time controls, cheat
//! keys, the stress arena and the schedule dump. Compiled only with the `dev_tools` feature, and
//! never needed to boot the game.

mod build_info;
#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
mod cheats;
mod diagnostics;
mod game_args;
#[cfg(not(target_arch = "wasm32"))]
mod hitch;
#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
mod hud;
#[cfg(all(feature = "dev_native", not(target_arch = "wasm32")))]
mod remote;
mod sandbox;
#[cfg(feature = "dev")]
mod schedule_dump;
mod stress;
#[cfg(feature = "dev")]
mod time_control;
#[cfg(feature = "tracy")]
mod tracy;
#[cfg(feature = "dev")]
mod workbench;

#[cfg(feature = "dev")]
use bevy::dev_tools::states::log_transitions;
#[cfg(feature = "dev")]
use bevy::ecs::schedule::{LogLevel, ScheduleBuildSettings};
use bevy::prelude::*;

pub(super) use self::game_args::GameArgs;
#[cfg(feature = "dev")]
pub(super) use self::schedule_dump::dump_schedules;
#[cfg(feature = "dev")]
use self::time_control::ControlTime;
#[cfg(feature = "dev")]
use crate::prelude::*;

pub mod prelude {
    pub use super::stress::StressArena;
}

pub(super) fn plugin(app: &mut App) {
    app.add_plugins(diagnostics::plugin);

    #[cfg(feature = "dev")]
    app.edit_schedule(Update, |schedule| {
        schedule.set_build_settings(ScheduleBuildSettings {
            ambiguity_detection: LogLevel::Warn,
            ..default()
        });
    })
    .add_systems(
        Update,
        (log_transitions::<AppState>, log_transitions::<Menu>),
    )
    .add_plugins((time_control::plugin, workbench::plugin));

    #[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
    app.add_plugins((cheats::plugin, hud::plugin));

    #[cfg(all(feature = "dev_native", not(target_arch = "wasm32")))]
    app.add_plugins(remote::plugin);

    #[cfg(not(target_arch = "wasm32"))]
    app.add_plugins(hitch::plugin);

    // `bevy/trace_tracy` makes the render plugin add this itself.
    #[cfg(all(feature = "dev", not(feature = "tracy")))]
    app.add_plugins(bevy::render::diagnostic::RenderDiagnosticsPlugin);

    app.add_plugins(stress::plugin);

    #[cfg(feature = "tracy")]
    app.add_plugins(tracy::plugin);
}
