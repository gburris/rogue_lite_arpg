use std::fmt::Write as _;
use std::time::Duration;

use bevy::diagnostic::{
    Diagnostic, DiagnosticsStore, EntityCountDiagnosticsPlugin, FrameTimeDiagnosticsPlugin,
    SystemInformationDiagnosticsPlugin,
};
use bevy::prelude::*;
use bevy::time::common_conditions::on_timer;

use crate::prelude::*;

const REFRESH_INTERVAL: Duration = Duration::from_millis(100);

/// Most recent measurements drawn in each sparkline.
const SPARKLINE_SAMPLES: usize = 24;

/// Sparkline glyphs from lowest to highest. ASCII, since Bevy's default font has no block glyphs.
const SPARKLINE_LEVELS: &[u8] = b".:-=+*#@";

/// The panel F3 toggles, listing every diagnostic in the store grouped by path prefix with a
/// sparkline of its recent history. It reads only [`DiagnosticsStore`], so a new `game/…` metric
/// appears with no change here.
#[derive(Component)]
struct DiagnosticsPanel;

/// The text inside [`DiagnosticsPanel`].
#[derive(Component)]
struct DiagnosticsPanelText;

pub(super) fn plugin(app: &mut App) {
    app.add_plugins((
        FrameTimeDiagnosticsPlugin::default(),
        EntityCountDiagnosticsPlugin::default(),
        SystemInformationDiagnosticsPlugin,
    ));
    app.add_systems(
        Update,
        (
            toggle_diagnostics_panel,
            // The HUD overlay phase only writes the text of its own entities.
            refresh_diagnostics_panel
                .run_if(on_timer(REFRESH_INTERVAL))
                .ambiguous_with(InGameSystems::HudOverlay),
        ),
    );
}

fn toggle_diagnostics_panel(
    mut commands: Commands,
    keyboard_input: Res<ButtonInput<KeyCode>>,
    diagnostics_panels: Query<Entity, With<DiagnosticsPanel>>,
) {
    if !keyboard_input.just_pressed(KeyCode::F3) {
        return;
    }
    if diagnostics_panels.is_empty() {
        commands.spawn((
            DiagnosticsPanel,
            Node {
                position_type: PositionType::Absolute,
                right: px(8.0),
                top: px(8.0),
                padding: UiRect::all(px(8.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.7)),
            ZIndex(i32::MAX - 40),
            Children::spawn_one((
                DiagnosticsPanelText,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
            )),
        ));
    } else {
        for diagnostics_panel in &diagnostics_panels {
            commands.entity(diagnostics_panel).despawn();
        }
    }
}

fn refresh_diagnostics_panel(
    diagnostics_store: Res<DiagnosticsStore>,
    mut panel_text: Single<&mut Text, With<DiagnosticsPanelText>>,
) {
    let mut diagnostics: Vec<&Diagnostic> = diagnostics_store.iter().collect();
    // Paths without a group (`fps`) come first, then the groups in path order.
    diagnostics.sort_by_key(|diagnostic| {
        let path = diagnostic.path().as_str();
        (path.contains('/'), path.to_owned())
    });

    let mut text = String::new();
    let mut group = "";
    for diagnostic in diagnostics {
        let path = diagnostic.path().as_str();
        let (diagnostic_group, name) = path.split_once('/').unwrap_or(("general", path));
        if diagnostic_group != group {
            group = diagnostic_group;
            writeln!(text, "[{group}]").expect("writing to a String cannot fail");
        }
        let suffix = &diagnostic.suffix;
        writeln!(
            text,
            "{name:<36.36}{:>12.2}{suffix} avg{:>12.2} {}",
            diagnostic.value().unwrap_or(0.0),
            diagnostic.average().unwrap_or(0.0),
            sparkline(diagnostic),
        )
        .expect("writing to a String cannot fail");
    }
    panel_text.0 = text;
}

/// The last [`SPARKLINE_SAMPLES`] measurements scaled between their own minimum and maximum.
fn sparkline(diagnostic: &Diagnostic) -> String {
    let values: Vec<f64> = diagnostic.values().copied().collect();
    let recent = &values[values.len().saturating_sub(SPARKLINE_SAMPLES)..];
    let minimum = recent.iter().copied().fold(f64::INFINITY, f64::min);
    let maximum = recent.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let range = maximum - minimum;
    recent
        .iter()
        .map(|&value| {
            let fraction = if range > 0.0 {
                (value - minimum) / range
            } else {
                0.0
            };
            let level = (fraction * (SPARKLINE_LEVELS.len() - 1) as f64).round() as usize;
            char::from(SPARKLINE_LEVELS[level])
        })
        .collect()
}
