//! Starts the game in the stress arena when it is run with `--stress`.
//!
//! `--stress 1000` swaps the hub for the `StressSwarm` recipe: a small floor with that many
//! enemies, split evenly across kinds and packed around an invincible player (see [`DevMode`]).
//! The start screen is skipped and vsync is off, so frame time shows real cost.
//!
//! - `--engagement` picks how enemies find the player (see [`Engagement`]).
//! - `--player` picks how the player moves (see [`PlayerScript`]).
//! - `--seconds 60` quits after a warm-up plus that many seconds, and appends one summary line to
//!   `runs/stress_summary.txt` and the log.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::Write as _;

use bevy::diagnostic::DiagnosticsStore;
use bevy::prelude::*;
use bevy::window::{PresentMode, PrimaryWindow};
use clap::{Args, ValueEnum};

use super::build_info::BuildInfo;
use super::game_args::GameArgs;
use super::sandbox::set_invincible;
use crate::prelude::*;

/// Recipe the stress arena replaces the hub with.
const RECIPE_NAME: &str = "StressSwarm";

/// Seconds in the arena before measuring starts, which skips the spawn spike and first decisions.
const WARMUP_SECONDS: f32 = 5.0;

/// File the summary line is appended to, since a profiling build has no console.
const SUMMARY_PATH: &str = "runs/stress_summary.txt";

/// Fraction of max speed the scripted player walks at.
const SCRIPTED_SPEED: f32 = 0.5;

/// Seconds for one lap of [`PlayerScript::Circle`].
const CIRCLE_LAP_SECONDS: f32 = 8.0;

/// Seconds for each leg of [`PlayerScript::Strafe`].
const STRAFE_LEG_SECONDS: f32 = 2.0;

/// The arena's enemy count, [`Engagement`] and [`PlayerScript`]. Present only when the game runs
/// with `--stress`.
#[derive(Resource, Clone, Copy, Debug)]
pub struct StressArena {
    enemies_per_kind: u32,
    engagement: Engagement,
    player_script: PlayerScript,
}

/// How enemies find the player, from `--engagement`. Each variant's doc is its `--help` text.
#[derive(Clone, Copy, Debug, Default, ValueEnum)]
enum Engagement {
    /// Every enemy targets the player from spawn and keeps tracking it, as if the player hit it
    /// every frame. Every run has the same fight, for repeatable A/B runs.
    #[default]
    All,
    /// Enemies engage on sight, as in normal play. Runs get a heavy or a calm fight by chance.
    Sight,
    /// Enemies are blind and only wander, to measure the crowd without combat.
    None,
}

/// How the player moves, from `--player`. Each variant's doc is its `--help` text.
#[derive(Clone, Copy, Debug, Default, ValueEnum)]
enum PlayerScript {
    /// Stands in place.
    #[default]
    Still,
    /// Walks a slow circle, so the camera follows and enemies keep turning.
    Circle,
    /// Walks left and right.
    Strafe,
}

/// The stress arena flags, such as `--stress 1000 --seconds 30 --engagement sight`.
#[derive(Args, Clone, Copy, Debug)]
pub(super) struct StressArgs {
    #[arg(
        long = "stress",
        value_name = "ENEMIES",
        help = "Start in the stress arena with this many enemies"
    )]
    enemies: Option<u32>,

    #[arg(
        long,
        requires = "enemies",
        help = "Quit after the 5 s warm-up plus this many seconds, writing a summary line"
    )]
    seconds: Option<f32>,

    #[arg(
        long,
        value_enum,
        default_value_t,
        requires = "enemies",
        help = "How enemies find the player"
    )]
    engagement: Engagement,

    #[arg(
        long,
        value_enum,
        default_value_t,
        requires = "enemies",
        help = "How the player moves"
    )]
    player: PlayerScript,
}

/// Frame times and `game/…` diagnostics collected while `--seconds` is set.
#[derive(Resource)]
struct StressRun {
    total_enemies: u32,
    measure_seconds: f32,
    started_at: Option<f32>,
    frame_ms: Vec<f32>,
    diagnostic_values: BTreeMap<String, Vec<f32>>,
}

/// Order statistics of one set of frame times.
#[derive(Clone, Copy, Debug)]
struct FrameStats {
    frames: usize,
    median_ms: Option<f32>,
    p99_ms: Option<f32>,
    max_ms: Option<f32>,
}

pub(super) fn plugin(app: &mut App) {
    let stress_args = app
        .world()
        .get_resource::<GameArgs>()
        .expect("main inserts GameArgs before adding plugins")
        .stress;
    let Some(requested_enemies) = stress_args.enemies else {
        return;
    };
    let stress_arena = StressArena::new(
        requested_enemies,
        stress_args.engagement,
        stress_args.player,
    );
    info!(
        "Stress arena: {} enemies of each of {} kinds, engagement {}, player {}",
        stress_arena.enemies_per_kind,
        enemy_kind_count(),
        flag_value_name(stress_arena.engagement),
        flag_value_name(stress_arena.player_script)
    );

    app.insert_resource(stress_arena);
    app.add_observer(on_player_added);
    app.add_observer(on_enemy_added);
    app.add_systems(OnEnter(AppState::StartScreen), skip_start_screen);
    app.add_systems(Startup, disable_vsync);
    app.add_systems(
        Update,
        (move_scripted_player, keep_enemies_engaged).in_set(InGameSystems::PlayerInput),
    );

    let Some(measure_seconds) = stress_args.seconds else {
        return;
    };
    app.insert_resource(StressRun::new(
        stress_arena.total_enemies(),
        measure_seconds,
    ));
    app.add_systems(
        Last,
        sample_stress_run
            .run_if(resource_exists::<StressRun>.and_then(in_state(AppState::Playing))),
    );
}

/// The name `value` takes on the command line, also written to the summary line.
fn flag_value_name(value: impl ValueEnum) -> String {
    value
        .to_possible_value()
        .expect("no stress flag value is skipped")
        .get_name()
        .to_owned()
}

fn enemy_kind_count() -> u32 {
    u32::try_from(EnemyKind::ALL.len()).expect("enemy kind count fits in u32")
}

impl StressArena {
    /// Splits the requested enemies evenly across kinds, dropping the remainder.
    fn new(requested_enemies: u32, engagement: Engagement, player_script: PlayerScript) -> Self {
        Self {
            enemies_per_kind: requested_enemies / enemy_kind_count(),
            engagement,
            player_script,
        }
    }

    fn total_enemies(self) -> u32 {
        self.enemies_per_kind * enemy_kind_count()
    }

    /// Sends the game's first map request, the hub, to the stress recipe.
    pub fn redirect_hub(request: MapRequest) -> MapRequest {
        match request {
            MapRequest::Hub => MapRequest::Named {
                recipe: RECIPE_NAME.to_owned(),
                seed: None,
            },
            MapRequest::Weighted | MapRequest::Named { .. } => request,
        }
    }

    /// Returns the stress recipe with its enemy counts replaced, or `None` for any other recipe.
    pub fn override_counts(self, recipe: &MapRecipe) -> Option<MapRecipe> {
        if recipe.name() != RECIPE_NAME {
            return None;
        }
        Some(
            recipe
                .clone()
                .with_enemy_counts(|_kind| self.enemies_per_kind),
        )
    }
}

impl PlayerScript {
    /// The way the player walks after `seconds` of game time, or `None` to stand still.
    fn direction(self, seconds: f32) -> Option<Vec2> {
        match self {
            Self::Still => None,
            Self::Circle => Some(Rot2::turn_fraction(seconds / CIRCLE_LAP_SECONDS) * Vec2::X),
            Self::Strafe => {
                let leg = (seconds / STRAFE_LEG_SECONDS) as u32;
                Some(if leg % 2 == 0 { Vec2::X } else { Vec2::NEG_X })
            }
        }
    }
}

/// Starts the game as if the start button was pressed, so a sweep needs no input.
fn skip_start_screen(mut next_app_state: ResMut<NextState<AppState>>) {
    next_app_state.set(AppState::AssetLoading);
}

/// Uncaps the frame rate, so frame time reflects cost instead of the display refresh rate.
fn disable_vsync(mut window: Single<&mut Window, With<PrimaryWindow>>) {
    window.present_mode = PresentMode::AutoNoVsync;
}

fn on_player_added(player_added: On<Add<Player>>, mut commands: Commands) {
    set_invincible(&mut commands, player_added.entity, true);
}

fn move_scripted_player(
    stress_arena: Res<StressArena>,
    time: Res<Time>,
    mut player_kinematics: Single<&mut Kinematics, With<Player>>,
) {
    if let Some(direction) = stress_arena.player_script.direction(time.elapsed_secs()) {
        player_kinematics.move_in_direction(direction, SCRIPTED_SPEED);
    }
}

/// Restarts every enemy's [`RecentHit`] on the player under [`Engagement::All`], so no enemy
/// forgets the player.
fn keep_enemies_engaged(stress_arena: Res<StressArena>, mut recent_hits: Query<&mut RecentHit>) {
    match stress_arena.engagement {
        Engagement::All => {}
        Engagement::Sight | Engagement::None => return,
    }
    for mut recent_hit in &mut recent_hits {
        recent_hit.reset();
    }
}

/// Applies the run's [`Engagement`] to each enemy as it spawns.
fn on_enemy_added(
    enemy_added: On<Add<Enemy>>,
    mut commands: Commands,
    stress_arena: Res<StressArena>,
    time: Res<Time<Virtual>>,
    player: Single<(Entity, &Transform), With<Player>>,
) {
    match stress_arena.engagement {
        Engagement::All => {
            let (player, player_transform) = *player;
            commands.spawn(attacker_hint(
                enemy_added.entity,
                player,
                player_transform.translation.xy(),
                time.elapsed_secs(),
            ));
        }
        Engagement::Sight => {}
        // Blind enemies still run their sight rays.
        Engagement::None => {
            commands
                .entity(enemy_added.entity)
                .insert(VisionCone::blind());
        }
    }
}

/// Records each frame once the warm-up is over, then reports the run and quits.
fn sample_stress_run(
    mut commands: Commands,
    mut stress_run: ResMut<StressRun>,
    stress_arena: Res<StressArena>,
    real_time: Res<Time<Real>>,
    diagnostics: Res<DiagnosticsStore>,
    mut app_exit: MessageWriter<AppExit>,
) {
    let now = real_time.elapsed_secs();
    let elapsed = now - *stress_run.started_at.get_or_insert(now);
    if elapsed < WARMUP_SECONDS {
        return;
    }

    stress_run.frame_ms.push(real_time.delta_secs() * 1000.0);
    stress_run.record_diagnostics(&diagnostics);
    if elapsed < WARMUP_SECONDS + stress_run.measure_seconds {
        return;
    }

    stress_run.report(*stress_arena);
    commands.remove_resource::<StressRun>();
    app_exit.write(AppExit::Success);
}

impl StressRun {
    fn new(total_enemies: u32, measure_seconds: f32) -> Self {
        Self {
            total_enemies,
            measure_seconds,
            started_at: None,
            frame_ms: Vec::new(),
            diagnostic_values: BTreeMap::new(),
        }
    }

    /// Stores this frame's value of every `game/…` diagnostic, with 0 for a missing value.
    fn record_diagnostics(&mut self, diagnostics: &DiagnosticsStore) {
        for diagnostic in diagnostics.iter() {
            let path = diagnostic.path();
            if !path.as_str().starts_with("game/") {
                continue;
            }
            self.diagnostic_values
                .entry(path.to_string())
                .or_default()
                .push(diagnostic.value().unwrap_or(0.0) as f32);
        }
    }

    /// Logs the summary and appends it to [`SUMMARY_PATH`].
    fn report(&self, stress_arena: StressArena) {
        let summary = self.summary(stress_arena);
        info!("{summary}");
        log_summary_to_file(&summary);
    }

    /// One line: the run's settings, build, frame stats, then the mean of each `game/…` diagnostic.
    fn summary(&self, stress_arena: StressArena) -> String {
        let mut summary = format!(
            "stress summary: arena={} engagement={} player={} seconds={} startup_seconds={:.2}",
            self.total_enemies,
            flag_value_name(stress_arena.engagement),
            flag_value_name(stress_arena.player_script),
            self.measure_seconds,
            self.started_at.unwrap_or(0.0),
        );

        BuildInfo::read().write_fields(&mut summary);
        FrameStats::from_frame_times(&self.frame_ms).write_fields(&mut summary);
        for (path, values) in &self.diagnostic_values {
            write!(summary, " mean_{path}={:.3}", mean(values))
                .expect("writing to a String cannot fail");
        }
        summary
    }
}

impl FrameStats {
    fn from_frame_times(frame_ms: &[f32]) -> Self {
        let mut sorted_frame_ms = frame_ms.to_vec();
        sorted_frame_ms.sort_by(f32::total_cmp);
        Self {
            frames: sorted_frame_ms.len(),
            median_ms: percentile(&sorted_frame_ms, 50),
            p99_ms: percentile(&sorted_frame_ms, 99),
            max_ms: sorted_frame_ms.last().copied(),
        }
    }

    /// Appends the frame count, median, p99 and slowest frame.
    fn write_fields(&self, summary: &mut String) {
        write!(
            summary,
            " frames={} median_frame_ms={} p99_frame_ms={} max_frame_ms={}",
            self.frames,
            format_ms(self.median_ms),
            format_ms(self.p99_ms),
            format_ms(self.max_ms),
        )
        .expect("writing to a String cannot fail");
    }
}

/// The given percentile of sorted values, or `None` when there are none.
fn percentile(sorted_values: &[f32], percent: usize) -> Option<f32> {
    let count = sorted_values.len();
    if count == 0 {
        return None;
    }
    let index = (count * percent).div_ceil(100).max(1) - 1;
    Some(sorted_values[index])
}

/// Milliseconds with two decimals, or `-` when there was no value.
fn format_ms(milliseconds: Option<f32>) -> String {
    milliseconds.map_or_else(
        || "-".to_owned(),
        |milliseconds| format!("{milliseconds:.2}"),
    )
}

fn mean(values: &[f32]) -> f32 {
    values.iter().sum::<f32>() / values.len() as f32
}

fn log_summary_to_file(summary: &str) {
    let result = fs::create_dir_all("runs").and_then(|()| {
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(SUMMARY_PATH)?;
        writeln!(file, "{summary}")
    });
    if let Err(error) = result {
        error!("Could not write {SUMMARY_PATH}: {error}");
    }
}
