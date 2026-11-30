use avian2d::prelude::PhysicsGizmos;
use bevy::feathers::rounded_corners::RoundedCorners;
use bevy::prelude::*;
use bevy::settings::{ReflectSettingsGroup, SaveSettingsDeferred, SettingsGroup};
use bevy::ui::Checked;
use bevy::ui_widgets::{Activate, ValueChange};

use super::disclosure::collapsible_panel;
use super::gizmos::{HintGizmos, RememberedGizmos, SightGizmos};
use super::widgets::{key_hint_button, key_hint_checkbox, key_name};
use crate::prelude::*;

/// A group of world drawing that the workbench shows or hides as one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub(super) enum DebugLayer {
    Sight,
    Hints,
    Tags,
    Physics,
}

impl DebugLayer {
    pub(super) const ALL: [Self; 4] = [Self::Sight, Self::Hints, Self::Tags, Self::Physics];

    /// The number key that shows or hides this layer while the workbench is open.
    fn key(self) -> KeyCode {
        match self {
            Self::Sight => KeyCode::Digit1,
            Self::Hints => KeyCode::Digit2,
            Self::Tags => KeyCode::Digit6,
            Self::Physics => KeyCode::Digit8,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Sight => "Sight",
            Self::Hints => "Hints",
            Self::Tags => "Tags",
            Self::Physics => "Physics",
        }
    }

    /// Turns this layer's gizmo groups on or off. Tags are UI, not gizmos.
    pub(super) fn enable_gizmos(self, config_store: &mut GizmoConfigStore, enabled: bool) {
        match self {
            Self::Sight => config_store.config_mut::<SightGizmos>().0.enabled = enabled,
            Self::Hints => {
                config_store.config_mut::<HintGizmos>().0.enabled = enabled;
                config_store.config_mut::<RememberedGizmos>().0.enabled = enabled;
            }
            Self::Tags => {}
            Self::Physics => {
                config_store.config_mut::<PhysicsGizmos>().0.enabled = enabled;
                config_store.config_mut::<CameraGizmos>().0.enabled = enabled;
            }
        }
    }
}

const _: () = match DebugLayer::Sight {
    DebugLayer::Sight | DebugLayer::Hints | DebugLayer::Tags | DebugLayer::Physics => {}
};

/// The layers for one common question, picked with Shift and a number key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LayerPreset {
    Perception,
    Movement,
    Combat,
    Quiet,
}

impl LayerPreset {
    const ALL: [Self; 4] = [Self::Perception, Self::Movement, Self::Combat, Self::Quiet];

    fn key(self) -> KeyCode {
        match self {
            Self::Perception => KeyCode::Digit1,
            Self::Movement => KeyCode::Digit2,
            Self::Combat => KeyCode::Digit3,
            Self::Quiet => KeyCode::Digit4,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Perception => "Perception",
            Self::Movement => "Movement",
            Self::Combat => "Combat",
            Self::Quiet => "Quiet",
        }
    }

    fn layers(self) -> &'static [DebugLayer] {
        match self {
            Self::Perception => &[DebugLayer::Sight, DebugLayer::Hints],
            Self::Movement => &[DebugLayer::Hints],
            Self::Combat => &[DebugLayer::Hints, DebugLayer::Tags],
            Self::Quiet => &[],
        }
    }
}

const _: () = match LayerPreset::Perception {
    LayerPreset::Perception | LayerPreset::Movement | LayerPreset::Combat | LayerPreset::Quiet => {}
};

/// The layers shown, kept between runs in `dev.toml`. They stay drawn while the workbench is
/// closed.
#[derive(Resource, Clone, Debug, Default, Reflect, SettingsGroup)]
#[reflect(SettingsGroup, Default)]
#[settings_group(file = "dev")]
pub(super) struct LayerSettings {
    shown_layers: Vec<DebugLayer>,
}

impl LayerSettings {
    fn shows(&self, layer: DebugLayer) -> bool {
        self.shown_layers.contains(&layer)
    }

    fn toggle(&mut self, layer: DebugLayer) {
        if self.shows(layer) {
            self.shown_layers
                .retain(|&shown_layer| shown_layer != layer);
        } else {
            self.shown_layers.push(layer);
        }
    }

    fn switch_to(&mut self, preset: LayerPreset) {
        self.shown_layers = preset.layers().to_vec();
    }
}

/// A tray checkbox that shows or hides its layer.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct LayerCheckbox {
    layer: DebugLayer,
}

/// A run condition that holds while `layer` is shown.
pub(super) fn layer_is_shown(layer: DebugLayer) -> impl Fn(Res<LayerSettings>) -> bool + Clone {
    move |layer_settings| layer_settings.shows(layer)
}

pub(super) fn toggle_layers_by_key(
    mut commands: Commands,
    keyboard_input: Res<ButtonInput<KeyCode>>,
    mut layer_settings: ResMut<LayerSettings>,
) {
    let is_shift_held = keyboard_input.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    if is_shift_held {
        for preset in LayerPreset::ALL {
            if keyboard_input.just_pressed(preset.key()) {
                layer_settings.switch_to(preset);
                commands.queue(SaveSettingsDeferred::default());
            }
        }
    } else {
        for layer in DebugLayer::ALL {
            if keyboard_input.just_pressed(layer.key()) {
                layer_settings.toggle(layer);
                commands.queue(SaveSettingsDeferred::default());
            }
        }
    }
}

/// Runs after every change, including one made before the game reached this system.
pub(super) fn enable_shown_layer_gizmos(
    layer_settings: Res<LayerSettings>,
    mut config_store: ResMut<GizmoConfigStore>,
) {
    if !layer_settings.is_changed() {
        return;
    }
    for layer in DebugLayer::ALL {
        layer.enable_gizmos(&mut config_store, layer_settings.shows(layer));
    }
}

pub(super) fn check_shown_layer_boxes(
    mut commands: Commands,
    layer_settings: Res<LayerSettings>,
    layer_checkboxes: Query<(Entity, &LayerCheckbox, Has<Checked>)>,
) {
    for (checkbox, layer_checkbox, is_checked) in &layer_checkboxes {
        let is_shown = layer_settings.shows(layer_checkbox.layer);
        if is_checked != is_shown {
            if is_shown {
                commands.entity(checkbox).insert(Checked);
            } else {
                commands.entity(checkbox).remove::<Checked>();
            }
        }
    }
}

/// The Layers and Presets panels along the left side of the workbench.
pub(super) fn layer_tray() -> impl Scene {
    let layer_checkboxes: Vec<_> = DebugLayer::ALL.into_iter().map(layer_checkbox).collect();
    let preset_buttons: Vec<_> = LayerPreset::ALL.into_iter().map(preset_button).collect();
    bsn! {
        Node {
            width: px(180.0),
            flex_direction: FlexDirection::Column,
            row_gap: px(8.0),
        }
        Children [
            @collapsible_panel("Layers", layer_checkboxes)
            --
            @collapsible_panel("Presets", preset_buttons)
        ]
    }
}

fn layer_checkbox(layer: DebugLayer) -> impl Scene {
    bsn! {
        @key_hint_checkbox(layer.name(), key_name(layer.key()))
        ~{LayerCheckbox { layer }}
        on(set_layer_shown(layer))
    }
}

fn preset_button(preset: LayerPreset) -> impl Scene {
    let key = format!("Shift {}", key_name(preset.key()));
    bsn! {
        @key_hint_button(preset.name(), key, RoundedCorners::All)
        on(switch_to_preset(preset))
    }
}

fn set_layer_shown(
    layer: DebugLayer,
) -> impl Fn(On<ValueChange<bool>>, Commands, ResMut<LayerSettings>) + Clone {
    move |value_change, mut commands, mut layer_settings| {
        if layer_settings.shows(layer) != value_change.value {
            layer_settings.toggle(layer);
            commands.queue(SaveSettingsDeferred::default());
        }
    }
}

fn switch_to_preset(
    preset: LayerPreset,
) -> impl Fn(On<Activate>, Commands, ResMut<LayerSettings>) + Clone {
    move |_, mut commands, mut layer_settings| {
        layer_settings.switch_to(preset);
        commands.queue(SaveSettingsDeferred::default());
    }
}
