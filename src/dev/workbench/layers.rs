use avian2d::prelude::PhysicsGizmos;
use bevy::prelude::*;
use bevy::settings::{ReflectSettingsGroup, SaveSettingsDeferred, SettingsGroup};
use bevy::ui::Checked;
use bevy::ui_widgets::ValueChange;

use super::collapsible::collapsible_panel;
use super::gizmos::{PerceptionGizmos, UntrackedHintGizmos};
use super::motion_gizmos::{MotionGizmos, RangeGizmos, UncommittedMotionGizmos};
use super::widgets::{key_hint_checkbox, key_name, set_marker_if_changed};
use crate::prelude::*;

/// A group of world drawing that the workbench shows or hides as one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub(super) enum DebugLayer {
    Perception,
    Motion,
    Ranges,
    Activity,
    Physics,
}

impl DebugLayer {
    pub(super) const ALL: [Self; 5] = [
        Self::Perception,
        Self::Motion,
        Self::Ranges,
        Self::Activity,
        Self::Physics,
    ];

    /// The number key that shows or hides this layer while the workbench is open.
    fn key(self) -> KeyCode {
        match self {
            Self::Perception => KeyCode::Digit1,
            Self::Motion => KeyCode::Digit2,
            Self::Ranges => KeyCode::Digit3,
            Self::Activity => KeyCode::Digit4,
            Self::Physics => KeyCode::Digit5,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Perception => "Perception",
            Self::Motion => "Motion",
            Self::Ranges => "Ranges",
            Self::Activity => "Activity",
            Self::Physics => "Physics",
        }
    }

    /// Turns this layer's gizmo groups on or off. The Activity layer's tags are UI, so it has
    /// none.
    pub(super) fn set_gizmos_enabled(self, config_store: &mut GizmoConfigStore, enabled: bool) {
        match self {
            Self::Perception => {
                config_store.config_mut::<PerceptionGizmos>().0.enabled = enabled;
                config_store.config_mut::<UntrackedHintGizmos>().0.enabled = enabled;
            }
            Self::Motion => {
                config_store.config_mut::<MotionGizmos>().0.enabled = enabled;
                config_store
                    .config_mut::<UncommittedMotionGizmos>()
                    .0
                    .enabled = enabled;
            }
            Self::Ranges => config_store.config_mut::<RangeGizmos>().0.enabled = enabled,
            Self::Activity => {}
            Self::Physics => {
                config_store.config_mut::<PhysicsGizmos>().0.enabled = enabled;
                config_store.config_mut::<CameraGizmos>().0.enabled = enabled;
            }
        }
    }
}

const _: () = match DebugLayer::Perception {
    DebugLayer::Perception
    | DebugLayer::Motion
    | DebugLayer::Ranges
    | DebugLayer::Activity
    | DebugLayer::Physics => {}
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
    pub(super) fn shows(&self, layer: DebugLayer) -> bool {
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
}

/// A Layers panel checkbox that shows or hides its layer.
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
    for layer in DebugLayer::ALL {
        if keyboard_input.just_pressed(layer.key()) {
            layer_settings.toggle(layer);
            commands.queue(SaveSettingsDeferred::default());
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
        layer.set_gizmos_enabled(&mut config_store, layer_settings.shows(layer));
    }
}

pub(super) fn match_layer_checkboxes_to_settings(
    mut commands: Commands,
    layer_settings: Res<LayerSettings>,
    layer_checkboxes: Query<(Entity, &LayerCheckbox, Has<Checked>)>,
) {
    for (checkbox, layer_checkbox, is_checked) in &layer_checkboxes {
        let is_shown = layer_settings.shows(layer_checkbox.layer);
        set_marker_if_changed(
            &mut commands,
            checkbox,
            is_checked,
            is_shown.then_some(Checked),
        );
    }
}

/// The Layers panel, with one [`LayerCheckbox`] per layer.
pub(super) fn layer_panel() -> impl Scene {
    let layer_checkboxes: Vec<_> = DebugLayer::ALL.into_iter().map(layer_checkbox).collect();
    bsn! {
        @collapsible_panel("Layers", layer_checkboxes)
    }
}

fn layer_checkbox(layer: DebugLayer) -> impl Scene {
    bsn! {
        @key_hint_checkbox(layer.name(), key_name(layer.key()))
        ~{LayerCheckbox { layer }}
        on(on_layer_checkbox_changed(layer))
    }
}

fn on_layer_checkbox_changed(
    layer: DebugLayer,
) -> impl Fn(On<ValueChange<bool>>, Commands, ResMut<LayerSettings>) + Clone {
    move |value_change, mut commands, mut layer_settings| {
        if layer_settings.shows(layer) != value_change.value {
            layer_settings.toggle(layer);
            commands.queue(SaveSettingsDeferred::default());
        }
    }
}
