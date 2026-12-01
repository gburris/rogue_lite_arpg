use bevy::diagnostic::{Diagnostic, DiagnosticPath, DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::feathers::constants::size;
use bevy::feathers::containers::pane_header_divider;
use bevy::feathers::controls::{ButtonVariant, FeathersButton};
use bevy::feathers::display::caption;
use bevy::feathers::rounded_corners::RoundedCorners;
use bevy::prelude::*;
use bevy::ui::InteractionDisabled;
use bevy::ui_widgets::Activate;

use super::widgets::{
    Readout, key_hint, key_hint_button, on_workbench_control_clicked, readout, segmented_buttons,
    set_text_if_changed, text_button, toolbar,
};
use crate::dev::ControlTime;
use crate::prelude::*;

/// Path prefix of the diagnostics the top bar lists after the frame rate: the brain counts.
const AI_DIAGNOSTICS_PREFIX: &str = "game/ai/";

/// Room for "Resume" in the pause button's caption, so the bar keeps its width when time pauses.
const PAUSE_CAPTION_MIN_WIDTH: Val = Val::Px(50.0);

/// Room for the wider speed button's caption, so both speed buttons share one width.
const SPEED_BUTTON_MIN_WIDTH: Val = Val::Px(40.0);

/// The button that pauses or resumes game time.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct PauseButton;

/// The name on the [`PauseButton`], which says what pressing it does.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct PauseCaption;

/// The button that runs one fixed step while time is paused.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct StepButton;

/// The top bar's readout of the game speed.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct SpeedReadout;

/// A top bar readout of one diagnostic.
#[derive(Component, Clone, Debug)]
pub(super) struct DiagnosticReadout {
    path: DiagnosticPath,
}

pub(super) fn refresh_top_bar_readouts(
    virtual_time: Res<Time<Virtual>>,
    diagnostics_store: Res<DiagnosticsStore>,
    mut speed_readouts: Query<&mut Readout, (With<SpeedReadout>, Without<DiagnosticReadout>)>,
    mut diagnostic_readouts: Query<(&DiagnosticReadout, &mut Readout), Without<SpeedReadout>>,
) {
    for mut speed_readout in &mut speed_readouts {
        speed_readout.set_if_neq(Readout {
            value: format!("{}x", virtual_time.relative_speed()),
        });
    }
    for (diagnostic_readout, mut readout) in &mut diagnostic_readouts {
        let path = &diagnostic_readout.path;
        let diagnostic = diagnostics_store.get(path);
        let value = if *path == FrameTimeDiagnosticsPlugin::FPS {
            diagnostic.and_then(Diagnostic::smoothed)
        } else {
            diagnostic.and_then(Diagnostic::value)
        };
        readout.set_if_neq(Readout {
            value: value.map_or_else(|| "-".to_owned(), |value| format!("{value:.0}")),
        });
    }
}

/// Shows on the time buttons whether dev tools pause the game, counting a running step as paused:
/// Pause turns into a highlighted Resume, and Step is enabled only while paused.
pub(super) fn refresh_pause_buttons(
    mut commands: Commands,
    dev_pause_state: Res<DevPauseState>,
    mut pause_buttons: Query<&mut ButtonVariant, With<PauseButton>>,
    mut pause_captions: Query<&mut Text, With<PauseCaption>>,
    step_buttons: Query<(Entity, Has<InteractionDisabled>), With<StepButton>>,
) {
    let is_paused = *dev_pause_state != DevPauseState::Running;
    for mut variant in &mut pause_buttons {
        variant.set_if_neq(ButtonVariant::selected(is_paused));
    }
    let pause_caption = if is_paused { "Resume" } else { "Pause" };
    for mut caption_text in &mut pause_captions {
        set_text_if_changed(&mut caption_text, pause_caption);
    }
    for (step_button, is_disabled) in &step_buttons {
        if is_disabled == is_paused {
            if is_paused {
                commands.entity(step_button).remove::<InteractionDisabled>();
            } else {
                commands.entity(step_button).insert(InteractionDisabled);
            }
        }
    }
}

/// The frame rate, then the brain counts in path order.
pub(super) fn collect_top_bar_diagnostic_paths(
    diagnostics_store: &DiagnosticsStore,
) -> Vec<DiagnosticPath> {
    let mut ai_paths: Vec<DiagnosticPath> = diagnostics_store
        .iter()
        .map(|diagnostic| diagnostic.path().clone())
        .filter(|path| path.as_str().starts_with(AI_DIAGNOSTICS_PREFIX))
        .collect();
    ai_paths.sort_by(|path, other_path| path.as_str().cmp(other_path.as_str()));
    let mut paths = Vec::new();
    if diagnostics_store
        .get(&FrameTimeDiagnosticsPlugin::FPS)
        .is_some()
    {
        paths.push(FrameTimeDiagnosticsPlugin::FPS);
    }
    paths.extend(ai_paths);
    paths
}

pub(super) fn top_bar(diagnostic_paths: Vec<DiagnosticPath>) -> impl Scene {
    let diagnostic_readouts: Vec<_> = diagnostic_paths
        .into_iter()
        .map(diagnostic_readout)
        .collect();
    bsn! {
        @toolbar()
        Node {
            align_self: AlignSelf::Center,
        }
        Children [
            @segmented_buttons()
            Children [
                @FeathersButton {
                    @caption: bsn_list! {
                        @caption("Pause")
                        PauseCaption
                        Node {
                            min_width: PAUSE_CAPTION_MIN_WIDTH,
                        }
                        --
                        @key_hint("F5")
                    },
                    @corners: RoundedCorners::Left,
                }
                PauseButton
                on(on_pause_pressed)
                on(on_workbench_control_clicked)
                --
                @key_hint_button("Step", "F7", RoundedCorners::Right)
                StepButton
                on(on_step_pressed)
            ]
            --
            @pane_header_divider()
            --
            @segmented_buttons()
            Children [
                @text_button("0.5x", RoundedCorners::Left)
                Node {
                    min_width: SPEED_BUTTON_MIN_WIDTH,
                }
                on(on_slower_pressed)
                --
                @text_button("2x", RoundedCorners::Right)
                Node {
                    min_width: SPEED_BUTTON_MIN_WIDTH,
                }
                on(on_faster_pressed)
            ]
            --
            @top_bar_readout("speed")
            SpeedReadout
            --
            @pane_header_divider()
            --
            {diagnostic_readouts}
        ]
    }
}

fn diagnostic_readout(path: DiagnosticPath) -> impl Scene {
    let name = path
        .as_str()
        .strip_prefix(AI_DIAGNOSTICS_PREFIX)
        .unwrap_or(path.as_str())
        .to_owned();
    let diagnostic_readout = DiagnosticReadout { path };
    bsn! {
        @top_bar_readout(name)
        template(move |_| Ok(diagnostic_readout.clone()))
    }
}

fn top_bar_readout(name: impl Into<String>) -> impl Scene {
    readout(name, size::MEDIUM_FONT, Val::Auto)
}

fn on_pause_pressed(
    _: On<Activate>,
    dev_pause_state: Res<DevPauseState>,
    mut time_requests: MessageWriter<ControlTime>,
) {
    time_requests.write(ControlTime::pause_or_resume(*dev_pause_state));
}

fn on_step_pressed(_: On<Activate>, mut time_requests: MessageWriter<ControlTime>) {
    time_requests.write(ControlTime::Step);
}

fn on_slower_pressed(
    _: On<Activate>,
    virtual_time: Res<Time<Virtual>>,
    mut time_requests: MessageWriter<ControlTime>,
) {
    time_requests.write(ControlTime::scale_speed(&virtual_time, 0.5));
}

fn on_faster_pressed(
    _: On<Activate>,
    virtual_time: Res<Time<Virtual>>,
    mut time_requests: MessageWriter<ControlTime>,
) {
    time_requests.write(ControlTime::scale_speed(&virtual_time, 2.0));
}
