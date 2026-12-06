use std::ops::DerefMut;

use bevy::app::PropagateOver;
use bevy::feathers::constants::{fonts, size};
use bevy::feathers::containers::{flex_spacer, pane_header};
use bevy::feathers::controls::{FeathersButton, FeathersCheckbox};
use bevy::feathers::display::{caption, label_dim};
use bevy::feathers::rounded_corners::RoundedCorners;
use bevy::feathers::theme::ThemeTextColor;
use bevy::feathers::{palette, tokens};
use bevy::input_focus::InputFocus;
use bevy::prelude::*;
use bevy::text::FontSourceTemplate;
use bevy::ui_widgets::MenuButton;

/// Corner radius of every workbench frame, matching the feathers controls inside them.
pub(super) const CORNER_RADIUS: f32 = 4.0;

const KEY_HINT_GAP: Val = Val::Px(6.0);

const METER_HEIGHT: Val = Val::Px(5.0);

const METER_TRACK_COLOR: Color = Color::srgba(1.0, 1.0, 1.0, 0.08);

const DOT_SIZE: Val = Val::Px(8.0);

/// The workbench's panel text that follows the game, refreshed on real time so it keeps up while
/// game time is paused.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct PanelRefreshSystems;

/// How strongly a piece of panel text stands out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TextTone {
    Dim,
    Main,
    Bright,
}

impl TextTone {
    pub(super) fn color(self) -> Color {
        match self {
            Self::Dim => palette::LIGHT_GRAY_2,
            Self::Main => palette::LIGHT_GRAY_1,
            Self::Bright => palette::WHITE,
        }
    }
}

/// A named value shown with the name dimmed and the value bright. Writing `value` updates the
/// text; see [`readout`].
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub(super) struct Readout {
    pub(super) value: String,
}

/// The text of a [`Readout`] that shows its value.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct ReadoutValue;

/// A bar filled to `fraction` in `color`. Writing it updates the fill; see [`meter`].
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Meter {
    pub(super) fraction: f32,
    pub(super) color: Color,
}

/// The filled part of a [`Meter`].
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct MeterFill;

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

/// A button with only its name.
pub(super) fn text_button(name: &'static str, corners: RoundedCorners) -> impl Scene {
    bsn! {
        @FeathersButton {
            @caption: bsn! { @caption(name) },
            @corners: corners,
        }
        on(on_workbench_control_clicked)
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

/// A checkbox that spans its row, with only its name. Clicking anywhere on the row toggles it.
pub(super) fn text_checkbox(name: &'static str) -> impl Scene {
    bsn! {
        @FeathersCheckbox {
            @caption: bsn! { @caption(name) },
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
        @dim_label(key, size::SMALL_FONT)
        Node {
            margin: UiRect::left(KEY_HINT_GAP),
        }
    }
}

/// A [`Readout`] named `name`, whose value is in a monospace font. The name keeps at least
/// `name_width`, so the values of stacked readouts line up.
pub(super) fn readout(name: impl Into<String>, font_size: FontSize, name_width: Val) -> impl Scene {
    bsn! {
        Readout
        Node {
            align_items: AlignItems::Baseline,
            column_gap: px(4),
        }
        Children [
            @row_name(name, font_size, name_width)
            --
            ReadoutValue
            @mono_text(font_size)
            PropagateOver<TextFont>
            ThemeTextColor(tokens::TEXT_MAIN)
        ]
    }
}

/// A rounded [`Meter`] track, empty until its fraction is written.
pub(super) fn meter(color: Color) -> impl Scene {
    bsn! {
        Meter {
            color: color,
        }
        Node {
            height: METER_HEIGHT,
            border_radius: BorderRadius::MAX,
            overflow: Overflow::clip(),
        }
        BackgroundColor(METER_TRACK_COLOR)
        Pickable::IGNORE
        Children [
            MeterFill
            Node {
                width: percent(0),
                height: percent(100),
            }
            BackgroundColor(color)
            Pickable::IGNORE
        ]
    }
}

/// A small round dot, colored by the caller.
pub(super) fn dot() -> impl Scene {
    bsn! {
        Node {
            width: DOT_SIZE,
            height: DOT_SIZE,
            border_radius: BorderRadius::MAX,
        }
        Pickable::IGNORE
    }
}

/// The workbench's monospace font at `font_size`, for values that should line up.
pub(super) fn mono_font(font_size: FontSize) -> impl Scene {
    bsn! {
        TextFont {
            font: FontSourceTemplate::Handle(fonts::MONO),
            font_size: font_size,
        }
    }
}

/// Empty monospace text in the [`TextTone::Main`] color, filled in by a system.
pub(super) fn mono_text(font_size: FontSize) -> impl Scene {
    bsn! {
        Text("")
        @mono_font(font_size)
        TextColor({TextTone::Main.color()})
        Pickable::IGNORE
    }
}

/// Empty monospace text in the [`TextTone::Dim`] color, filled in by a system.
pub(super) fn dim_mono_text(font_size: FontSize) -> impl Scene {
    bsn! {
        @mono_text(font_size)
        TextColor({TextTone::Dim.color()})
    }
}

/// Fixed text in feathers' dimmed label style at `font_size`.
pub(super) fn dim_label(text: impl Into<String>, font_size: FontSize) -> impl Scene {
    bsn! {
        @label_dim(text)
        TextFont {
            font_size: font_size,
        }
    }
}

/// A row's dimmed name, at least `width` wide so the values after it line up.
pub(super) fn row_name(name: impl Into<String>, font_size: FontSize, width: Val) -> impl Scene {
    bsn! {
        @dim_label(name, font_size)
        Node {
            min_width: width,
        }
    }
}

/// Empty text in the regular font and the [`TextTone::Main`] color, filled in by a system.
pub(super) fn plain_text(font_size: FontSize) -> impl Scene {
    bsn! {
        Text("")
        TextFont {
            font: FontSourceTemplate::Handle(fonts::REGULAR),
            font_size: font_size,
        }
        TextColor({TextTone::Main.color()})
        Pickable::IGNORE
    }
}

/// Sets a [`Text`] or [`TextSpan`] to `value`, marking it changed only when it differs.
pub(super) fn set_text_if_changed<T: DerefMut<Target = String>>(text: &mut Mut<T>, value: &str) {
    if text.as_str() != value {
        value.clone_into(text);
    }
}

/// Shows or hides a [`Node`], marking it changed only when that differs.
pub(super) fn set_shown_if_changed(node: &mut Mut<Node>, is_shown: bool) {
    let display = if is_shown {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != display {
        node.display = display;
    }
}

/// Inserts `wanted_marker` on `entity`, or removes its `M` when it is `None`. `has_marker` says
/// whether `entity` has an `M` now, so nothing is queued when it already matches.
pub(super) fn set_marker_if_changed<M: Component>(
    commands: &mut Commands,
    entity: Entity,
    has_marker: bool,
    wanted_marker: Option<M>,
) {
    match wanted_marker {
        Some(marker) if !has_marker => {
            commands.entity(entity).try_insert(marker);
        }
        None if has_marker => {
            commands.entity(entity).try_remove::<M>();
        }
        Some(_) | None => {}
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

/// Clears the focus a menu button gets back when its menu closes, so Space reaches the game
/// instead of opening the menu again. An open menu keeps the focus on its items.
pub(super) fn clear_focus_from_menu_buttons(
    mut input_focus: ResMut<InputFocus>,
    menu_buttons: Query<(), With<MenuButton>>,
) {
    if input_focus
        .get()
        .is_some_and(|focused| menu_buttons.contains(focused))
    {
        input_focus.clear();
    }
}

pub(super) fn refresh_readout_texts(
    readouts: Query<(&Readout, &Children), Changed<Readout>>,
    mut value_texts: Query<&mut Text, With<ReadoutValue>>,
) {
    for (readout, children) in &readouts {
        for child in children {
            if let Ok(mut value_text) = value_texts.get_mut(*child) {
                set_text_if_changed(&mut value_text, &readout.value);
            }
        }
    }
}

pub(super) fn refresh_meter_fills(
    meters: Query<(&Meter, &Children), Changed<Meter>>,
    mut fills: Query<(&mut Node, &mut BackgroundColor), With<MeterFill>>,
) {
    for (meter, children) in &meters {
        for child in children {
            if let Ok((mut node, mut background)) = fills.get_mut(*child) {
                let width = percent(meter.fraction.clamp(0.0, 1.0) * 100.0);
                if node.width != width {
                    node.width = width;
                }
                background.set_if_neq(BackgroundColor(meter.color));
            }
        }
    }
}
