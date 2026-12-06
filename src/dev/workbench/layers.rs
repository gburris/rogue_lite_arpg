use avian2d::prelude::PhysicsGizmos;
use bevy::prelude::*;
use bevy::settings::{ReflectSettingsGroup, SaveSettingsDeferred, SettingsGroup};
use bevy::ui::Checked;
use bevy::ui_widgets::ValueChange;

use super::collapsible::collapsible_panel;
use super::flip_flop::DecisionGizmos;
use super::gizmos::{ActivityRingGizmos, HintGizmos, SightGizmos, UntrackedHintGizmos};
use super::motion_gizmos::{HomeGizmos, MotionGizmos};
use super::reach_gizmos::ReachGizmos;
use super::widgets::{key_hint_checkbox, key_name, set_marker_if_changed};
use crate::prelude::*;

/// A group of world drawing that the workbench shows or hides as one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub(super) enum DebugLayer {
    Sight,
    Hints,
    Motion,
    Reach,
    Home,
    Activity,
    Decision,
    Physics,
}

impl DebugLayer {
    pub(super) const ALL: [Self; 8] = [
        Self::Sight,
        Self::Hints,
        Self::Motion,
        Self::Reach,
        Self::Home,
        Self::Activity,
        Self::Decision,
        Self::Physics,
    ];

    /// The number key that shows or hides this layer while the workbench is open.
    fn key(self) -> KeyCode {
        match self {
            Self::Sight => KeyCode::Digit1,
            Self::Hints => KeyCode::Digit2,
            Self::Motion => KeyCode::Digit3,
            Self::Reach => KeyCode::Digit4,
            Self::Home => KeyCode::Digit5,
            Self::Activity => KeyCode::Digit6,
            Self::Decision => KeyCode::Digit7,
            Self::Physics => KeyCode::Digit8,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Sight => "Sight",
            Self::Hints => "Hints",
            Self::Motion => "Motion",
            Self::Reach => "Reach",
            Self::Home => "Home",
            Self::Activity => "Activity",
            Self::Decision => "Decision",
            Self::Physics => "Physics",
        }
    }

    /// Turns this layer's gizmo groups on or off. The Activity layer's tags are UI, so only its
    /// rings are gizmos.
    pub(super) fn set_gizmos_enabled(self, config_store: &mut GizmoConfigStore, enabled: bool) {
        match self {
            Self::Sight => config_store.config_mut::<SightGizmos>().0.enabled = enabled,
            Self::Hints => {
                config_store.config_mut::<HintGizmos>().0.enabled = enabled;
                config_store.config_mut::<UntrackedHintGizmos>().0.enabled = enabled;
            }
            Self::Motion => config_store.config_mut::<MotionGizmos>().0.enabled = enabled,
            Self::Reach => config_store.config_mut::<ReachGizmos>().0.enabled = enabled,
            Self::Home => config_store.config_mut::<HomeGizmos>().0.enabled = enabled,
            Self::Activity => config_store.config_mut::<ActivityRingGizmos>().0.enabled = enabled,
            Self::Decision => config_store.config_mut::<DecisionGizmos>().0.enabled = enabled,
            Self::Physics => {
                config_store.config_mut::<PhysicsGizmos>().0.enabled = enabled;
                config_store.config_mut::<CameraGizmos>().0.enabled = enabled;
            }
        }
    }
}

const _: () = match DebugLayer::Sight {
    DebugLayer::Sight
    | DebugLayer::Hints
    | DebugLayer::Motion
    | DebugLayer::Reach
    | DebugLayer::Home
    | DebugLayer::Activity
    | DebugLayer::Decision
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
