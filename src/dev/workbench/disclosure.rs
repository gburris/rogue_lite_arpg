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
/// [`disclosure_header`] toggles it.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Disclosure {
    Expanded,
    Collapsed,
}

impl Disclosure {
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

/// The chevron in a [`disclosure_header`], pointing down while its parent is expanded.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct DisclosureChevron;

/// The part of a collapsible section, row or panel that hides while it is collapsed.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct CollapsibleBody;

/// The header of a [`collapsible_panel`], which closes its bottom edge while the panel is
/// collapsed.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct CollapsiblePaneHeader;

/// A titled panel, expanded at first, whose body stacks `rows` and collapses when its header is
/// clicked.
pub(super) fn collapsible_panel(title: &'static str, rows: impl SceneList) -> impl Scene {
    bsn! {
        @pane()
        ~{Disclosure::Expanded}
        Children [
            @disclosure_header()
            @pane_header()
            CollapsiblePaneHeader
            Node {
                justify_content: JustifyContent::FlexStart,
            }
            Children [
                @disclosure_chevron(Disclosure::Expanded)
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
pub(super) fn section(
    title: &'static str,
    disclosure: Disclosure,
    status: impl Scene,
    contents: impl SceneList,
) -> impl Scene {
    bsn! {
        ~{disclosure}
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(4),
        }
        Children [
            @disclosure_header()
            Children [
                @disclosure_chevron(disclosure)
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
                display: {disclosure.body_display()},
                flex_direction: FlexDirection::Column,
            }
            Children [ {contents} ]
        ]
    }
}

/// A clickable row that expands or collapses its parent, which holds a [`Disclosure`].
pub(super) fn disclosure_header() -> impl Scene {
    bsn! {
        Node {
            align_items: AlignItems::Center,
            column_gap: px(6),
            min_height: px(18),
        }
        EntityCursor::System(SystemCursorIcon::Pointer)
        on(on_disclosure_header_clicked)
    }
}

/// The chevron of a [`disclosure_header`], turned to match `disclosure`.
pub(super) fn disclosure_chevron(disclosure: Disclosure) -> impl Scene {
    bsn! {
        @icon(icons::CHEVRON_RIGHT)
        DisclosureChevron
        Node {
            width: CHEVRON_SIZE,
            height: CHEVRON_SIZE,
        }
        UiTransform {
            rotation: {disclosure.chevron_rotation()},
        }
        Pickable::IGNORE
    }
}

fn on_disclosure_header_clicked(
    mut click: On<PointerClick>,
    parents: Query<&ChildOf>,
    children: Query<&Children>,
    mut disclosures: Query<&mut Disclosure>,
    mut bodies: Query<&mut Node, (With<CollapsibleBody>, Without<CollapsiblePaneHeader>)>,
    mut pane_headers: Query<&mut Node, With<CollapsiblePaneHeader>>,
    mut chevrons: Query<&mut UiTransform, With<DisclosureChevron>>,
) {
    click.propagate(false);
    let header = click.entity;
    let Ok(container) = parents.get(header).map(ChildOf::parent) else {
        return;
    };
    let Ok(mut disclosure) = disclosures.get_mut(container) else {
        return;
    };
    *disclosure = disclosure.toggled();
    let disclosure = *disclosure;
    for &part in children.get(container).into_iter().flatten() {
        if let Ok(mut body) = bodies.get_mut(part) {
            body.display = disclosure.body_display();
        }
    }
    for &part in children.get(header).into_iter().flatten() {
        if let Ok(mut chevron) = chevrons.get_mut(part) {
            chevron.rotation = disclosure.chevron_rotation();
        }
    }
    if let Ok(mut header_node) = pane_headers.get_mut(header) {
        let (corners, bottom_border) = match disclosure {
            Disclosure::Expanded => (RoundedCorners::Top, px(0)),
            Disclosure::Collapsed => (RoundedCorners::All, px(1)),
        };
        header_node.border_radius = corners.to_border_radius(CORNER_RADIUS);
        header_node.border.bottom = bottom_border;
    }
}
