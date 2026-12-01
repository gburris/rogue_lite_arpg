use avian2d::prelude::{Physics, PhysicsTime};
use bevy::prelude::*;
use bevy::time::TimeSystems;
use bevy_asset_loader::loading_state::LoadingStateSystems;

pub(super) fn plugin(app: &mut App) {
    // initialize states
    app.init_state::<AppState>().add_sub_state::<PlayingState>();

    // Ensure InGame system only runs when not paused
    app.configure_sets(
        Update,
        (
            MainSystems::InGame
                .run_if(in_state(PauseState::Running).and_then(in_state(AppState::Playing))),
            MainSystems::Menu.run_if(in_state(PauseState::Paused)),
            MainSystems::Shared,
        )
            .chain()
            // appease the system ordering gods
            .after(LoadingStateSystems(AppState::AssetLoading)),
    );

    // Must order per-schedule, so same as above but for FixedUpdate systems
    app.configure_sets(
        FixedUpdate,
        MainSystems::InGame.run_if(
            in_state(PauseState::Running)
                .and_then(in_state(AppState::Playing))
                .and_then(dev_tools_let_world_run),
        ),
    );

    // The phases a dev pause stops; see [`DevPauseState`].
    app.configure_sets(
        Update,
        (
            InGameSystems::DespawnEntities,
            InGameSystems::Simulation,
            InGameSystems::Collision,
            InGameSystems::Vfx,
        )
            .run_if(dev_tools_let_world_run),
    );

    // Configuring the ordering of our gameplay loop using these main sets
    // Helps set command flush break-points and reduce system ambiguities
    app.configure_sets(
        Update,
        (
            InGameSystems::DespawnEntities,
            InGameSystems::PlayerInput,
            InGameSystems::Simulation,
            InGameSystems::Collision,
            InGameSystems::Vfx,
            InGameSystems::HudOverlay,
            InGameSystems::Measure,
        )
            .chain()
            .in_set(MainSystems::InGame),
    );

    app.configure_sets(
        Update,
        (
            SimulationSystems::Upkeep,
            SimulationSystems::Perceive,
            SimulationSystems::Act,
            SimulationSystems::Steer,
            SimulationSystems::Derive,
        )
            .chain()
            .in_set(InGameSystems::Simulation),
    );

    app.configure_sets(
        Update,
        (VfxSystems::Select, VfxSystems::Animate, VfxSystems::Tint)
            .chain()
            .in_set(InGameSystems::Vfx),
    );

    app.init_state::<PauseState>()
        .init_resource::<DevPauseState>()
        .add_systems(OnEnter(PauseState::Paused), pause_physics)
        .add_systems(OnEnter(PauseState::Running), resume_physics)
        .add_systems(
            First,
            (
                match_virtual_time_to_pauses.before(TimeSystems),
                advance_virtual_time_one_step.after(TimeSystems),
            ),
        );
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MainSystems {
    InGame,
    Menu,
    Shared,
}

/// Ordered phases of a gameplay frame. Every gameplay system belongs to exactly one, or to a
/// sub-phase nested inside one.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InGameSystems {
    /// Despawns only, before this frame's simulation sees the entities.
    DespawnEntities,
    PlayerInput,
    /// Game logic, split into [`SimulationSystems`].
    Simulation,
    /// Reacts to collisions Avian detected from the simulated velocities.
    Collision,
    /// Visual changes that never affect physics or collisions, split into [`VfxSystems`].
    Vfx,
    /// UI overlay drawn from the simulation results.
    HudOverlay,
    /// Diagnostics measured from the finished frame, such as entity and decision counts.
    Measure,
}

/// Ordered phases within [`InGameSystems::Simulation`].
///
/// Producers that may start or stop a use (directly, or through `ActionCommands`, whose queued use
/// spawns and `StopAction` triggers flush between systems) run before `Derive`. State derived from
/// uses in progress, such as attack animation state, belongs in `Derive` and is guaranteed to see
/// every same-frame use and cancellation.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SimulationSystems {
    /// Advances ongoing state: regeneration, status effects, uses in progress and mana drain.
    Upkeep,
    /// Updates who sees and aims at what.
    Perceive,
    /// Decides and acts on this frame's perception: AI decisions and the motions and uses they
    /// request.
    Act,
    /// Steers characters along their running motions.
    Steer,
    /// State derived from simulation results, such as attack flags and swing poses.
    Derive,
}

/// Ordered phases within [`InGameSystems::Vfx`].
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VfxSystems {
    /// Chooses which animation each sprite plays.
    Select,
    /// Advances animations and other motion-only effects.
    Animate,
    /// Overrides sprite colors, such as hit flashes, on top of the animated frame.
    Tint,
}

#[derive(States, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AppState {
    #[default]
    StartScreen,
    AssetLoading,
    SpawnMap,    // Used to 1. put a load screen on 2. Spawn everything in the map
    SpawnPlayer, // Also creates player overlay UI
    Playing,
    GameOver,
}

/// Whether or not the game is paused.
#[derive(States, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PauseState {
    #[default]
    Running,
    Paused,
}

#[derive(SubStates, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[source(AppState = AppState::Playing)]
pub enum PlayingState {
    #[default]
    Playing,
    Death,
}

#[derive(Event)]
pub struct Restart {
    pub player_level: u32,
}

/// Whether dev tools hold the world still, kept apart from [`PauseState`] so the pause menu and
/// dev tools never undo each other's pause. While paused, input, overlays and measurement still
/// run; `Stepping` runs the whole game for one frame of exactly one fixed timestep, then pauses
/// again. Only dev tools change it.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DevPauseState {
    #[default]
    Running,
    Paused,
    Stepping,
}

fn dev_tools_let_world_run(dev_pause_state: Res<DevPauseState>) -> bool {
    *dev_pause_state != DevPauseState::Paused
}

/// Stops game time while the pause menu or dev tools pause the game. AI cooldowns and timeouts
/// are points on the virtual clock, so it must not run on while the game is paused. Runs before
/// the clocks update, so a pause takes effect on the frame after it's asked for.
fn match_virtual_time_to_pauses(
    pause_state: Res<State<PauseState>>,
    dev_pause_state: Res<DevPauseState>,
    mut virtual_time: ResMut<Time<Virtual>>,
) {
    let should_pause =
        *pause_state.get() == PauseState::Paused || *dev_pause_state != DevPauseState::Running;
    if virtual_time.is_paused() != should_pause {
        if should_pause {
            virtual_time.pause();
        } else {
            virtual_time.unpause();
        }
    }
}

/// Moves paused game time on by one fixed timestep for a [`DevPauseState::Stepping`] frame, so
/// the frame runs exactly one fixed step whatever the frame rate.
fn advance_virtual_time_one_step(
    pause_state: Res<State<PauseState>>,
    dev_pause_state: Res<DevPauseState>,
    fixed_time: Res<Time<Fixed>>,
    mut virtual_time: ResMut<Time<Virtual>>,
    mut time: ResMut<Time>,
) {
    if *dev_pause_state == DevPauseState::Stepping && *pause_state.get() == PauseState::Running {
        virtual_time.advance_by(fixed_time.timestep());
        *time = virtual_time.as_generic();
    }
}

fn resume_physics(mut physics_time: ResMut<Time<Physics>>) {
    physics_time.unpause();
}

/// Stops physics on the frame the pause menu opens, since game time stops only on the next (see
/// [`match_virtual_time_to_pauses`]) and this frame's fixed steps would otherwise still move
/// bodies.
fn pause_physics(mut physics_time: ResMut<Time<Physics>>) {
    physics_time.pause();
}
