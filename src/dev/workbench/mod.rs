mod behavior_list;
mod brain_controls;
mod collapsible;
mod colors;
mod consideration_row;
mod cooldown_wheel;
mod flip_flop;
mod gizmos;
mod hint_list;
mod inspector;
mod layers;
mod motion_gizmos;
mod reach_gizmos;
mod sandbox_panels;
mod selection;
mod tags;
mod timeline;
mod timeline_record;
mod toggle;
mod top_bar;
mod widgets;

use std::time::Duration;

use avian2d::prelude::PhysicsDebugPlugin;
use bevy::feathers::FeathersPlugins;
use bevy::feathers::dark_theme::create_dark_theme;
use bevy::feathers::theme::UiTheme;
use bevy::prelude::*;
use bevy::settings::SettingsPlugin;
use bevy::time::common_conditions::on_real_timer;
use bevy::transform::TransformSystems;
use bevy::ui::UiSystems;

use self::flip_flop::RecentMotionBehaviors;
use self::layers::{DebugLayer, LayerSettings, layer_is_shown};
use self::sandbox_panels::SpawnTool;
use self::selection::DraggedCharacter;
use self::widgets::PanelRefreshSystems;
use crate::prelude::*;

/// Reverse-domain name of the folder that holds the settings files, built from the GitHub
/// repository path.
const SETTINGS_APP_NAME: &str = "io.github.gburris.rogue_lite_arpg";

const PANEL_REFRESH_INTERVAL: Duration = Duration::from_millis(100);

pub(super) fn plugin(app: &mut App) {
    // Before the settings load, so the file fills it in.
    app.init_resource::<LayerSettings>();
    app.add_plugins((
        FeathersPlugins,
        PhysicsDebugPlugin,
        SettingsPlugin::new(SETTINGS_APP_NAME),
        gizmos::plugin,
    ))
    .insert_resource(UiTheme(create_dark_theme()))
    .register_required_components::<Brain, RecentMotionBehaviors>()
    .add_observer(cooldown_wheel::on_action_took_effect)
    .add_observer(timeline_record::on_action_took_effect)
    .add_observer(timeline_record::on_motion_finished)
    .add_observer(timeline_record::on_flip_flopped)
    .configure_sets(
        Update,
        PanelRefreshSystems
            .in_set(InGameSystems::HudOverlay)
            .run_if(on_real_timer(PANEL_REFRESH_INTERVAL))
            // The workbench writes only its own panels' nodes, never the game HUD's.
            .ambiguous_with(InGameSystems::HudOverlay),
    )
    .add_systems(
        Update,
        (
            (
                toggle::toggle_workbench,
                (
                    layers::toggle_layers_by_key.run_if(any_with_component::<Workbench>),
                    layers::enable_shown_layer_gizmos,
                    gizmos::animate_untracked_hint_dashes.run_if(layer_is_shown(DebugLayer::Hints)),
                )
                    .chain(),
                (
                    selection::select_and_drag_character_on_press
                        .run_if(any_with_component::<Workbench>)
                        .run_if(not(any_with_component::<SpawnTool>)),
                    selection::drag_characters_with_pointer
                        .run_if(any_with_component::<DraggedCharacter>),
                    selection::despawn_selected_character_on_delete
                        .run_if(any_with_component::<Workbench>),
                )
                    .chain(),
                sandbox_panels::spawn_enemies_with_tool.run_if(any_with_component::<SpawnTool>),
                widgets::clear_focus_from_menu_buttons,
            )
                .in_set(InGameSystems::PlayerInput),
            (
                toggle::match_cursor_to_workbench,
                toggle::match_combat_controls_to_workbench,
                gizmos::draw_sight.run_if(layer_is_shown(DebugLayer::Sight)),
                gizmos::draw_hints.run_if(layer_is_shown(DebugLayer::Hints)),
                (
                    motion_gizmos::draw_motion_paths,
                    motion_gizmos::draw_motion_arrows,
                )
                    .chain()
                    .run_if(layer_is_shown(DebugLayer::Motion)),
                reach_gizmos::draw_reach_rings.run_if(layer_is_shown(DebugLayer::Reach)),
                motion_gizmos::draw_home_areas.run_if(layer_is_shown(DebugLayer::Home)),
                gizmos::draw_activity_rings.run_if(layer_is_shown(DebugLayer::Activity)),
                flip_flop::draw_flip_flop_halos.run_if(layer_is_shown(DebugLayer::Decision)),
                selection::draw_selected_character_ring,
                hint_list::highlight_hovered_hint,
                cooldown_wheel::tick_use_flashes,
            )
                .in_set(InGameSystems::HudOverlay),
            (
                (
                    top_bar::refresh_pause_buttons,
                    layers::match_layer_checkboxes_to_settings,
                    sandbox_panels::match_invincible_checkbox_to_player,
                    sandbox_panels::match_spawn_kind_buttons_to_tool,
                    sandbox_panels::match_recipe_select_to_map,
                    inspector::match_inspector_to_selection,
                    inspector::match_score_trace_to_inspector,
                    timeline::match_timeline_to_inspector,
                    consideration_row::draw_curve_plots,
                    timeline::clear_scrub_unless_paused,
                    inspector::match_character_sliders_to_inspected_character,
                    (
                        tags::spawn_enemy_tags.run_if(layer_is_shown(DebugLayer::Activity)),
                        tags::despawn_enemy_tags.run_if(not(layer_is_shown(DebugLayer::Activity))),
                    ),
                )
                    .chain()
                    .in_set(InGameSystems::HudOverlay),
                (
                    top_bar::refresh_top_bar_readouts,
                    inspector::refresh_inspector_status,
                    brain_controls::refresh_brain_controls,
                    behavior_list::refresh_behavior_list,
                    consideration_row::refresh_consideration_rows,
                    hint_list::refresh_hint_list,
                    timeline::refresh_timeline,
                    sandbox_panels::refresh_seed_readout,
                    (
                        tags::refresh_enemy_tags,
                        cooldown_wheel::refresh_cooldown_wheels,
                    )
                        .run_if(layer_is_shown(DebugLayer::Activity)),
                    colors::refresh_awareness_dots,
                    widgets::refresh_readout_texts,
                    widgets::refresh_meter_fills,
                )
                    .chain()
                    .in_set(PanelRefreshSystems),
            )
                .chain(),
            (
                flip_flop::detect_flip_flops,
                timeline_record::record_timeline,
            )
                .in_set(InGameSystems::Measure),
        ),
    )
    // After the camera follows the player and before UI layout, so tags never trail the camera.
    .add_systems(
        PostUpdate,
        tags::place_tags_above_enemies
            .after(TransformSystems::Propagate)
            .before(UiSystems::Layout)
            .run_if(layer_is_shown(DebugLayer::Activity)),
    );
}

/// The root of the workbench's panels, whose presence means the workbench is open.
#[derive(Component, Clone, Copy, Debug, Default)]
struct Workbench;
