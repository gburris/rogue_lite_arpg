use bevy::app::PropagateOver;
use bevy::feathers::constants::{fonts, size};
use bevy::feathers::containers::{flex_spacer, pane, pane_body, pane_header};
use bevy::feathers::controls::{FeathersButton, FeathersCheckbox};
use bevy::feathers::display::{caption, label_dim};
use bevy::feathers::rounded_corners::RoundedCorners;
use bevy::feathers::theme::ThemeTextColor;
use bevy::feathers::tokens;
use bevy::input_focus::InputFocus;
use bevy::prelude::*;
use bevy::text::FontSourceTemplate;

/// Corner radius of every workbench frame, matching the feathers controls inside them.
const CORNER_RADIUS: f32 = 4.0;

const KEY_HINT_GAP: Val = Val::Px(6.0);

/// Room for four monospace digits, so a readout keeps its width while its value changes.
const READOUT_VALUE_MIN_WIDTH: Val = Val::Px(36.0);

/// A named value shown with the name dimmed and the value bright. Writing `value` updates the
/// text; see [`readout`].
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub(super) struct Readout {
    pub(super) value: String,
}

/// The text of a [`Readout`] that shows its value.
#[derive(Component, Clone, Default)]
pub(super) struct ReadoutValue;

/// A framed horizontal bar of controls, split into groups by `pane_header_divider`.
pub(super) fn toolbar() -> impl Scene {
    bsn! {
        @pane_header()
        Node {
            border: px(1),
            border_radius: {RoundedCorners::All.to_border_radius(CORNER_RADIUS)},
        }
    }
}

/// A row of buttons drawn as one control. Its first button takes `RoundedCorners::Left`, its last
/// `RoundedCorners::Right`, and any between them `RoundedCorners::None`.
pub(super) fn segmented_buttons() -> impl Scene {
    bsn! {
        Node {
            align_items: AlignItems::Center,
            column_gap: px(1),
        }
    }
}

/// A titled panel whose body stacks `rows`.
pub(super) fn panel(title: &'static str, rows: impl SceneList) -> impl Scene {
    bsn! {
        @pane()
        Children [
            @pane_header()
            Children [ @caption(title) ]
            --
            @pane_body()
            Children [ {rows} ]
        ]
    }
}

/// A button with its name on the left and its key, dimmed, on the right.
pub(super) fn key_hint_button(
    name: &'static str,
    key: impl Into<String>,
    corners: RoundedCorners,
) -> impl Scene {
    let key = key.into();
    bsn! {
        @FeathersButton {
            @caption: bsn_list! { @caption(name) -- @flex_spacer() -- @key_hint(key) },
            @corners: corners,
        }
        on(on_workbench_control_clicked)
    }
}

/// A checkbox that spans its row, with its name on the left and its key, dimmed, on the right.
/// Clicking anywhere on the row toggles it.
pub(super) fn key_hint_checkbox(name: &'static str, key: impl Into<String>) -> impl Scene {
    let key = key.into();
    bsn! {
        @FeathersCheckbox {
            @caption: bsn_list! { @caption(name) -- @flex_spacer() -- @key_hint(key) },
        }
        on(on_workbench_control_clicked)
    }
}

/// The key that does what a control does, small and dimmed beside its name.
pub(super) fn key_hint(key: impl Into<String>) -> impl Scene {
    bsn! {
        @label_dim(key)
        TextFont {
            font_size: size::SMALL_FONT,
        }
        Node {
            margin: UiRect::left(KEY_HINT_GAP),
        }
    }
}

/// A [`Readout`] named `name`, whose value keeps a minimum width in a monospace font.
pub(super) fn readout(name: impl Into<String>) -> impl Scene {
    bsn! {
        Readout
        Node {
            align_items: AlignItems::Baseline,
            column_gap: px(4),
        }
        Children [
            @label_dim(name)
            --
            ReadoutValue
            Text("")
            TextFont {
                font: FontSourceTemplate::Handle(fonts::MONO),
                font_size: size::MEDIUM_FONT,
            }
            PropagateOver<TextFont>
            ThemeTextColor(tokens::TEXT_MAIN)
            Node {
                min_width: READOUT_VALUE_MIN_WIDTH,
            }
        ]
    }
}

/// The name of `key` as a key hint shows it: `1` for `Digit1`, `A` for `KeyA`.
pub(super) fn key_name(key: KeyCode) -> String {
    let debug_name = format!("{key:?}");
    let name = debug_name
        .strip_prefix("Digit")
        .or_else(|| debug_name.strip_prefix("Key"))
        .unwrap_or(&debug_name);
    name.to_owned()
}

/// Clears the focus a click gives a control, so Space and the number keys reach the game instead
/// of pressing the control again.
pub(super) fn on_workbench_control_clicked(
    _: On<PointerClick>,
    mut input_focus: ResMut<InputFocus>,
) {
    input_focus.clear();
}

pub(super) fn show_readout_values(
    readouts: Query<(&Readout, &Children), Changed<Readout>>,
    mut value_texts: Query<&mut Text, With<ReadoutValue>>,
) {
    for (readout, children) in &readouts {
        for child in children {
            if let Ok(mut value_text) = value_texts.get_mut(*child) {
                value_text.0.clone_from(&readout.value);
            }
        }
    }
}
