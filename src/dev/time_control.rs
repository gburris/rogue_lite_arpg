//! Dev keys for game time: F5 pauses or resumes, and F7 steps while paused. They change
//! [`DevPauseState`] and the speed of [`Time<Virtual>`], so fixed steps and physics follow, while
//! the pause menu and real-time tools like hitch detection are unaffected.

#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

#[cfg(not(target_arch = "wasm32"))]
use bevy::platform::time::Instant;
use bevy::prelude::*;

#[cfg(not(target_arch = "wasm32"))]
use super::game_args::GameArgs;
use crate::prelude::*;

const SLOWEST_SPEED: f32 = 1.0 / 8.0;
const FASTEST_SPEED: f32 = 8.0;

pub(super) fn plugin(app: &mut App) {
    app.add_message::<ControlTime>();
    // In PostUpdate, after this frame's gameplay, so a step ends once its one frame has run.
    app.add_systems(
        PostUpdate,
        (send_time_key_requests, apply_time_requests).chain(),
    );

    #[cfg(not(target_arch = "wasm32"))]
    {
        let max_fps = app
            .world()
            .get_resource::<GameArgs>()
            .expect("main inserts GameArgs before adding plugins")
            .max_fps;
        if let Some(max_fps) = max_fps {
            let frame_duration = Duration::from_secs_f64(1.0 / f64::from(max_fps));
            // Frames end on a fixed schedule, so sleep overshoot doesn't add up; a frame that
            // runs late moves the schedule rather than rushing the frames after it.
            app.add_systems(Last, move |mut next_frame_end: Local<Option<Instant>>| {
                let now = Instant::now();
                let frame_end = next_frame_end.unwrap_or(now);
                std::thread::sleep(frame_end.saturating_duration_since(now));
                *next_frame_end = Some(frame_end.max(now) + frame_duration);
            });
        }
    }
}

/// A dev request to change game time.
#[derive(Message, Clone, Copy, Debug)]
pub(super) enum ControlTime {
    Pause,
    Resume,
    /// Runs one fixed timestep while dev tools pause the game and the pause menu is closed.
    Step,
    /// Sets the speed, kept between [`SLOWEST_SPEED`] and [`FASTEST_SPEED`].
    SetSpeed {
        speed: f32,
    },
}

impl ControlTime {
    /// The request that pauses running time or resumes paused time.
    pub(super) fn pause_or_resume(dev_pause_state: DevPauseState) -> Self {
        match dev_pause_state {
            DevPauseState::Running => Self::Pause,
            DevPauseState::Paused | DevPauseState::Stepping => Self::Resume,
        }
    }

    /// The request that multiplies the speed by `factor`.
    pub(super) fn scale_speed(virtual_time: &Time<Virtual>, factor: f32) -> Self {
        Self::SetSpeed {
            speed: virtual_time.relative_speed() * factor,
        }
    }

    /// The speed a [`ControlTime::SetSpeed`] request for `speed` sets.
    pub(super) fn clamp_speed(speed: f32) -> f32 {
        speed.clamp(SLOWEST_SPEED, FASTEST_SPEED)
    }
}

fn send_time_key_requests(
    keyboard_input: Res<ButtonInput<KeyCode>>,
    dev_pause_state: Res<DevPauseState>,
    mut time_requests: MessageWriter<ControlTime>,
) {
    if keyboard_input.just_pressed(KeyCode::F5) {
        time_requests.write(ControlTime::pause_or_resume(*dev_pause_state));
    }
    if keyboard_input.just_pressed(KeyCode::F7) {
        time_requests.write(ControlTime::Step);
    }
}

fn apply_time_requests(
    mut time_requests: MessageReader<ControlTime>,
    pause_state: Res<State<PauseState>>,
    mut dev_pause_state: ResMut<DevPauseState>,
    mut virtual_time: ResMut<Time<Virtual>>,
) {
    if *dev_pause_state == DevPauseState::Stepping {
        *dev_pause_state = DevPauseState::Paused;
    }
    for &time_request in time_requests.read() {
        match time_request {
            ControlTime::Pause => {
                dev_pause_state.set_if_neq(DevPauseState::Paused);
                info!("time paused");
            }
            ControlTime::Resume => {
                dev_pause_state.set_if_neq(DevPauseState::Running);
                info!("time resumed");
            }
            ControlTime::Step => {
                if *dev_pause_state == DevPauseState::Paused
                    && *pause_state.get() == PauseState::Running
                {
                    *dev_pause_state = DevPauseState::Stepping;
                }
            }
            ControlTime::SetSpeed { speed } => {
                let speed = ControlTime::clamp_speed(speed);
                virtual_time.set_relative_speed(speed);
                info!("time speed {speed}x");
            }
        }
    }
}
