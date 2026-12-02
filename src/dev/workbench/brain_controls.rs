use bevy::feathers::constants::size;
use bevy::feathers::containers::{flex_spacer, pane_header};
use bevy::feathers::controls::ButtonVariant;
use bevy::feathers::rounded_corners::RoundedCorners;
use bevy::prelude::*;
use bevy::ui::InteractionDisabled;
use bevy::ui_widgets::Activate;

use super::inspector::Inspector;
use super::widgets::{Readout, readout, segmented_buttons, set_marker_if_changed, text_button};
use crate::dev::sandbox::{halt_brain, set_brain_frozen, step_brain};
use crate::prelude::*;

/// The inspector button that freezes the inspected character's brain, or lets it decide again.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct BrainFreezeButton;

/// The inspector button that makes the inspected character's frozen brain decide once.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct BrainStepButton;

/// The inspector's readout of whether the inspected character's brain decides or is frozen.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct BrainStateReadout;

/// Shows on the brain controls whether the inspected brain is frozen: Freeze is highlighted, Step
/// is enabled, and the readout says "frozen".
pub(super) fn refresh_brain_controls(
    mut commands: Commands,
    inspected_character: Single<Has<BrainFrozen>, With<Inspector>>,
    mut freeze_buttons: Query<&mut ButtonVariant, With<BrainFreezeButton>>,
    step_buttons: Query<(Entity, Has<InteractionDisabled>), With<BrainStepButton>>,
    mut state_readouts: Query<&mut Readout, With<BrainStateReadout>>,
) {
    let is_frozen = *inspected_character;
    for mut variant in &mut freeze_buttons {
        variant.set_if_neq(ButtonVariant::selected(is_frozen));
    }
    for (step_button, is_disabled) in &step_buttons {
        set_marker_if_changed(
            &mut commands,
            step_button,
            InteractionDisabled,
            is_disabled,
            !is_frozen,
        );
    }
    let state = if is_frozen { "frozen" } else { "deciding" };
    for mut state_readout in &mut state_readouts {
        state_readout.set_if_neq(Readout {
            value: state.to_owned(),
        });
    }
}

/// The inspector's second header row: Freeze, Step and Halt for the inspected character's brain,
/// and its state.
pub(super) fn brain_controls() -> impl Scene {
    bsn! {
        @pane_header()
        Node {
            border_radius: BorderRadius::ZERO,
        }
        Children [
            @segmented_buttons()
            Children [
                @text_button("Freeze", RoundedCorners::Left)
                BrainFreezeButton
                on(on_brain_freeze_pressed)
                --
                @text_button("Step", RoundedCorners::None)
                BrainStepButton
                InteractionDisabled
                on(on_brain_step_pressed)
                --
                @text_button("Halt", RoundedCorners::Right)
                on(on_brain_halt_pressed)
            ]
            --
            @flex_spacer()
            --
            @readout("brain", size::SMALL_FONT, Val::Auto)
            BrainStateReadout
        ]
    }
}

fn on_brain_freeze_pressed(
    _: On<Activate>,
    mut commands: Commands,
    inspected_characters: Query<(Entity, Has<BrainFrozen>), With<Inspector>>,
) {
    for (character, is_frozen) in &inspected_characters {
        set_brain_frozen(&mut commands, character, !is_frozen);
    }
}

fn on_brain_step_pressed(
    _: On<Activate>,
    mut commands: Commands,
    inspected_characters: Query<Entity, With<Inspector>>,
) {
    for character in &inspected_characters {
        step_brain(&mut commands, character);
    }
}

fn on_brain_halt_pressed(
    _: On<Activate>,
    mut commands: Commands,
    inspected_characters: Query<Entity, With<Inspector>>,
) {
    for character in &inspected_characters {
        halt_brain(&mut commands, character);
    }
}
