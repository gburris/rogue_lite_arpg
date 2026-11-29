//! Dev keys for game time: F5 pauses or resumes, and F7 steps while paused. They change
//! [`Time<Virtual>`], so fixed steps and physics follow, while the pause menu and real-time tools
//! like hitch detection are unaffected.

use std::time::Duration;

#[cfg(not(target_arch = "wasm32"))]
use bevy::platform::time::Instant;
use bevy::prelude::*;

#[cfg(not(target_arch = "wasm32"))]
use super::game_args::GameArgs;

const SLOWEST_SPEED: f32 = 1.0 / 8.0;
const FASTEST_SPEED: f32 = 8.0;

pub(super) fn plugin(app: &mut App) {
    app.add_message::<ControlTime>().init_resource::<TimeStep>();
    // In PostUpdate, so writing `Time<Virtual>` doesn't race the Update systems that read it.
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
    /// Runs one fixed step while paused. Pausing or resuming meanwhile ends the step.
    Step,
    SetSpeed {
        speed: f32,
    },
}

impl ControlTime {
    /// The request that pauses running time or resumes paused time.
    pub(super) fn pause_or_resume(virtual_time: &Time<Virtual>) -> Self {
        if virtual_time.is_paused() {
            Self::Resume
        } else {
            Self::Pause
        }
    }

    /// The request that multiplies the speed by `factor`, kept between [`SLOWEST_SPEED`] and
    /// [`FASTEST_SPEED`].
    pub(super) fn scale_speed(virtual_time: &Time<Virtual>, factor: f32) -> Self {
        let speed = virtual_time.relative_speed() * factor;
        Self::SetSpeed {
            speed: speed.clamp(SLOWEST_SPEED, FASTEST_SPEED),
        }
    }
}

/// The fixed step that a [`ControlTime::Step`] request runs while time is otherwise paused.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub(super) struct TimeStep {
    started_at: Option<Duration>,
}

impl TimeStep {
    /// Whether a step is running, which unpauses time until the step ends.
    pub(super) fn is_running(self) -> bool {
        self.started_at.is_some()
    }
}

fn send_time_key_requests(
    keyboard_input: Res<ButtonInput<KeyCode>>,
    virtual_time: Res<Time<Virtual>>,
    mut time_requests: MessageWriter<ControlTime>,
) {
    if keyboard_input.just_pressed(KeyCode::F5) {
        time_requests.write(ControlTime::pause_or_resume(&virtual_time));
    }
    if keyboard_input.just_pressed(KeyCode::F7) {
        time_requests.write(ControlTime::Step);
    }
}

fn apply_time_requests(
    mut time_requests: MessageReader<ControlTime>,
    mut virtual_time: ResMut<Time<Virtual>>,
    fixed_time: Res<Time<Fixed>>,
    mut time_step: ResMut<TimeStep>,
) {
    if let Some(started_at) = time_step.started_at
        && (virtual_time.is_paused() || fixed_time.elapsed() > started_at)
    {
        virtual_time.pause();
        time_step.started_at = None;
    }
    for &time_request in time_requests.read() {
        match time_request {
            ControlTime::Pause => {
                virtual_time.pause();
                info!("time paused");
            }
            ControlTime::Resume => {
                virtual_time.unpause();
                time_step.started_at = None;
                info!("time resumed");
            }
            ControlTime::Step => {
                if virtual_time.is_paused() {
                    virtual_time.unpause();
                    time_step.started_at = Some(fixed_time.elapsed());
                }
            }
            ControlTime::SetSpeed { speed } => {
                virtual_time.set_relative_speed(speed);
                info!("time speed {speed}x");
            }
        }
    }
}
