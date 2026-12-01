use bevy::feathers::constants::{icons, size};
use bevy::feathers::containers::{flex_spacer, pane, pane_body, pane_header};
use bevy::feathers::display::{caption, icon, label_dim};
use bevy::feathers::rounded_corners::RoundedCorners;
use bevy::picking::cursor::EntityCursor;
use bevy::prelude::*;
use bevy::window::SystemCursorIcon;

use super::widgets::{CORNER_RADIUS, TextTone, mono_text};

const CHEVRON_SIZE: Val = Val::Px(12.0);

/// Whether a collapsible section, row or panel shows its body. Clicking its
/// [`collapsible_header`] toggles it.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Expansion {
    Expanded,
    Collapsed,
}

impl Expansion {
    fn toggled(self) -> Self {
        match self {
            Self::Expanded => Self::Collapsed,
            Self::Collapsed => Self::Expanded,
        }
    }

    fn body_display(self) -> Display {
        match self {
            Self::Expanded => Display::Flex,
            Self::Collapsed => Display::None,
        }
    }

    fn chevron_rotation(self) -> Rot2 {
        match self {
            Self::Expanded => Rot2::turn_fraction(0.25),
            Self::Collapsed => Rot2::IDENTITY,
        }
    }
}

/// The chevron in a [`collapsible_header`], pointing down while its parent is expanded.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct CollapsibleChevron;

/// The part of a collapsible section, row or panel that hides while it is collapsed.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct CollapsibleBody;

/// The header of a [`collapsible_panel`], which closes its bottom edge while the panel is
/// collapsed.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct CollapsiblePanelHeader;

/// A titled panel, expanded at first, whose body stacks `rows` and collapses when its header is
/// clicked.
pub(super) fn collapsible_panel(title: &'static str, rows: impl SceneList) -> impl Scene {
    bsn! {
        @pane()
        ~{Expansion::Expanded}
        Children [
            @collapsible_header()
            @pane_header()
            CollapsiblePanelHeader
            Node {
                justify_content: JustifyContent::FlexStart,
            }
            Children [
                @collapsible_chevron(Expansion::Expanded)
                --
                @caption(title)
            ]
            --
            @pane_body()
            CollapsibleBody
            Children [ {rows} ]
        ]
    }
}

/// A section inside a panel, titled `title` with `status` on the right of its header, whose body
/// holds `contents` and collapses when its header is clicked.
pub(super) fn collapsible_section(
    title: &'static str,
    expansion: Expansion,
    status: impl Scene,
    contents: impl SceneList,
) -> impl Scene {
    bsn! {
        ~{expansion}
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(4),
        }
        Children [
            @collapsible_header()
            Children [
                @collapsible_chevron(expansion)
                --
                @label_dim(title)
                TextFont {
                    font_size: size::EXTRA_SMALL_FONT,
                }
                --
                @flex_spacer()
                --
                @mono_text(size::EXTRA_SMALL_FONT)
                TextColor({TextTone::Dim.color()})
                @{status}
            ]
            --
            CollapsibleBody
            Node {
                display: {expansion.body_display()},
                flex_direction: FlexDirection::Column,
            }
            Children [ {contents} ]
        ]
    }
}

/// A clickable row that expands or collapses its parent, which holds a [`Expansion`].
pub(super) fn collapsible_header() -> impl Scene {
    bsn! {
        Node {
            align_items: AlignItems::Center,
            column_gap: px(6),
            min_height: px(18),
        }
        EntityCursor::System(SystemCursorIcon::Pointer)
        on(on_collapsible_header_clicked)
    }
}

/// The chevron of a [`collapsible_header`], turned to match `expansion`.
pub(super) fn collapsible_chevron(expansion: Expansion) -> impl Scene {
    bsn! {
        @icon(icons::CHEVRON_RIGHT)
        CollapsibleChevron
        Node {
            width: CHEVRON_SIZE,
            height: CHEVRON_SIZE,
        }
        UiTransform {
            rotation: {expansion.chevron_rotation()},
        }
        Pickable::IGNORE
    }
}

fn on_collapsible_header_clicked(
    mut click: On<PointerClick>,
    parents: Query<&ChildOf>,
    children: Query<&Children>,
    mut expansions: Query<&mut Expansion>,
    mut bodies: Query<&mut Node, (With<CollapsibleBody>, Without<CollapsiblePanelHeader>)>,
    mut pane_headers: Query<&mut Node, With<CollapsiblePanelHeader>>,
    mut chevrons: Query<&mut UiTransform, With<CollapsibleChevron>>,
) {
    click.propagate(false);
    let header = click.entity;
    let Ok(container) = parents.get(header).map(ChildOf::parent) else {
        return;
    };
    let Ok(mut expansion) = expansions.get_mut(container) else {
        return;
    };
    *expansion = expansion.toggled();
    let expansion = *expansion;
    for &part in children.get(container).into_iter().flatten() {
        if let Ok(mut body) = bodies.get_mut(part) {
            body.display = expansion.body_display();
        }
    }
    for &part in children.get(header).into_iter().flatten() {
        if let Ok(mut chevron) = chevrons.get_mut(part) {
            chevron.rotation = expansion.chevron_rotation();
        }
    }
    if let Ok(mut header_node) = pane_headers.get_mut(header) {
        let (corners, bottom_border) = match expansion {
            Expansion::Expanded => (RoundedCorners::Top, px(0)),
            Expansion::Collapsed => (RoundedCorners::All, px(1)),
        };
        header_node.border_radius = corners.to_border_radius(CORNER_RADIUS);
        header_node.border.bottom = bottom_border;
    }
}
