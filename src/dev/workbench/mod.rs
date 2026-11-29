mod layers;
mod tags;
mod top_bar;
mod widgets;

use std::time::Duration;

use avian2d::prelude::{PhysicsDebugPlugin, PhysicsGizmos};
use bevy::feathers::FeathersPlugins;
use bevy::feathers::dark_theme::create_dark_theme;
use bevy::feathers::theme::UiTheme;
use bevy::prelude::*;
use bevy::settings::SettingsPlugin;
use bevy::time::common_conditions::on_timer;

use self::layers::{DebugLayer, HintGizmos, LayerSettings, SightGizmos, layer_is_shown};
use crate::prelude::*;

/// Reverse-domain name of the folder that holds the settings files, built from the GitHub
/// repository path.
const SETTINGS_APP_NAME: &str = "io.github.gburris.rogue_lite_arpg";

const READOUT_REFRESH_INTERVAL: Duration = Duration::from_millis(100);

pub(super) fn plugin(app: &mut App) {
    // Before the settings load, so the file fills it in.
    app.init_resource::<LayerSettings>();
    app.add_plugins((
        FeathersPlugins,
        PhysicsDebugPlugin,
        SettingsPlugin::new(SETTINGS_APP_NAME),
    ))
    .insert_resource(UiTheme(create_dark_theme()))
    .init_gizmo_group::<SightGizmos>()
    .init_gizmo_group::<HintGizmos>()
    .insert_gizmo_config(
        PhysicsGizmos::default(),
        GizmoConfig {
            enabled: false,
            ..default()
        },
    )
    .add_systems(
        Update,
        (
            (
                top_bar::toggle_workbench,
                (
                    layers::toggle_layers_by_key.run_if(any_with_component::<Workbench>),
                    layers::enable_shown_layer_gizmos,
                )
                    .chain(),
            )
                .in_set(InGameSystems::PlayerInput),
            (
                top_bar::match_cursor_to_workbench,
                top_bar::match_combat_control_to_workbench,
                (
                    top_bar::refresh_top_bar_readouts.run_if(on_timer(READOUT_REFRESH_INTERVAL)),
                    top_bar::show_time_state_on_buttons,
                    widgets::show_readout_values,
                    layers::check_shown_layer_boxes,
                )
                    .chain(),
                layers::draw_sight.run_if(layer_is_shown(DebugLayer::Sight)),
                layers::draw_hints.run_if(layer_is_shown(DebugLayer::Hints)),
                (tags::spawn_enemy_ai_labels, tags::update_enemy_ai_labels)
                    .run_if(layer_is_shown(DebugLayer::Tags)),
                tags::cleanup_enemy_ai_labels.run_if(not(layer_is_shown(DebugLayer::Tags))),
            )
                .in_set(InGameSystems::HudOverlay),
        ),
    );
}

/// The root of the workbench's panels, whose presence means the workbench is open.
#[derive(Component, Clone, Default)]
struct Workbench;
