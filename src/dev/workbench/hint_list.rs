use bevy::feathers::constants::size;
use bevy::feathers::containers::flex_spacer;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;

use super::collapsible::{Expansion, collapsible_section};
use super::colors::{BLUE, RED};
use super::gizmos::{SelectionGizmos, feet_position};
use super::inspector::{CharacterNameData, Inspector};
use super::selection::draw_selection_ring;
use super::widgets::{dim_label, dim_mono_text, dot, plain_text, set_text_if_changed};
use crate::prelude::*;

/// The faint background of the hint row under the pointer, gray so it isn't mistaken for the blue
/// of a running behavior's row.
const HOVERED_ROW_COLOR: Color = Color::srgba(1.0, 1.0, 1.0, 0.08);

/// The rows of the inspector's hint list.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct HintList;

/// One location hint in the inspector's hint list.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct HintRow;

/// Links a [`HintRow`] to the location hint it shows.
#[derive(Component, Clone, Copy, Debug)]
#[relationship(relationship_target = HintRows)]
pub(super) struct HintRowOf {
    hint: Entity,
}

/// The inspector's rows showing this location hint.
#[derive(Component, Debug)]
#[relationship_target(relationship = HintRowOf)]
pub(super) struct HintRows(Vec<Entity>);

/// The line the hint list shows while the character knows of nothing.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct NoHintsRow;

/// The dot that shows whether a hint is tracked.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct HintDot;

/// What a text of a [`HintRow`] shows.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HintRowText {
    SubjectAndDistance,
    Tracking,
}

/// The hint section's status: how many hints the inspected character holds.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct HintCount;

/// What the inspector shows of one location hint.
#[derive(Clone, Debug)]
struct HintRowSummary {
    hint: Entity,
    subject_and_distance: String,
    tracking: String,
    is_tracked: bool,
}

/// Refreshes the hint list, rebuilding its rows when the character's hints change.
pub(super) fn refresh_hint_list(
    mut commands: Commands,
    inspected_character: Single<Entity, With<Inspector>>,
    hint_list: Single<(Entity, Option<&Children>), With<HintList>>,
    known_targets: KnownTargets,
    subjects: Query<CharacterNameData>,
    children: Query<&Children>,
    hint_rows: Query<Option<&HintRowOf>, With<HintRow>>,
    no_hints_rows: Query<(), With<NoHintsRow>>,
    mut hint_dots: Query<(&mut BackgroundColor, &mut BorderColor), With<HintDot>>,
    mut hint_count_texts: Query<&mut Text, (With<HintCount>, Without<HintRowText>)>,
    mut row_texts: Query<(&HintRowText, &mut Text)>,
) {
    let hint_summaries: Vec<HintRowSummary> = known_targets
        .hints(*inspected_character)
        .map(|hint| {
            let subject_name = subjects.get(hint.subject()).map_or_else(
                |_| format!("#{}", hint.subject()),
                |subject| subject.display_name(),
            );
            let tracking = match hint.lifespan() {
                None if hint.is_in_sight() => "in sight".to_owned(),
                None if hint.is_recently_hit() => "recently hit".to_owned(),
                None => "tracked".to_owned(),
                Some(lifespan) => format!("forgets in {:.1} s", lifespan.remaining_secs()),
            };
            HintRowSummary {
                hint: hint.entity(),
                subject_and_distance: format!("{subject_name} · {:.0} px", hint.distance()),
                tracking,
                is_tracked: hint.is_tracked(),
            }
        })
        .collect();
    for mut hint_count_text in &mut hint_count_texts {
        set_text_if_changed(&mut hint_count_text, &hint_summaries.len().to_string());
    }
    let (hint_list, list_children) = *hint_list;
    let list_children = list_children.map_or(&[][..], |rows| &rows[..]);
    let rows: Vec<(Entity, Option<Entity>)> = list_children
        .iter()
        .filter_map(|&row| {
            let hint_row_of = hint_rows.get(row).ok()?;
            Some((row, hint_row_of.map(|hint_row_of| hint_row_of.hint)))
        })
        .collect();
    let has_no_hints_row = list_children.iter().any(|&row| no_hints_rows.contains(row));
    let rows_match_hints = rows.len() == hint_summaries.len()
        && has_no_hints_row == hint_summaries.is_empty()
        && rows
            .iter()
            .zip(&hint_summaries)
            .all(|(&(_, row_hint), hint_summary)| row_hint == Some(hint_summary.hint));
    if !rows_match_hints {
        commands.entity(hint_list).despawn_related::<Children>();
        if hint_summaries.is_empty() {
            commands.spawn_scene(no_hints_row(hint_list));
        }
        for hint_summary in &hint_summaries {
            commands.spawn_scene(hint_row(hint_list, hint_summary.clone()));
        }
        return;
    }
    for (&(row, _), hint_summary) in rows.iter().zip(&hint_summaries) {
        for row_part in children.iter_descendants(row) {
            if let Ok((mut background, mut border)) = hint_dots.get_mut(row_part) {
                let (fill, outline) = hint_dot_colors(hint_summary.is_tracked);
                background.set_if_neq(BackgroundColor(fill));
                border.set_if_neq(BorderColor::all(outline));
            } else if let Ok((&row_text, mut text)) = row_texts.get_mut(row_part) {
                let value = match row_text {
                    HintRowText::SubjectAndDistance => &hint_summary.subject_and_distance,
                    HintRowText::Tracking => &hint_summary.tracking,
                };
                set_text_if_changed(&mut text, value);
            }
        }
    }
}

/// The inspector's hint section: one row per location hint the character holds.
pub(super) fn hint_section() -> impl Scene {
    collapsible_section(
        "HINTS",
        Expansion::Expanded,
        bsn! { HintCount },
        bsn_list! {
            HintList
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(3),
            }
        },
    )
}

/// Highlights the hint whose row the pointer is over: its row, and in the world a ring at the
/// hint and a line to it from the inspected character.
pub(super) fn highlight_hovered_hint(
    mut gizmos: Gizmos<SelectionGizmos>,
    mut hint_rows: Query<(&Hovered, Option<&HintRowOf>, &mut BackgroundColor), With<HintRow>>,
    inspected_character: Single<(Entity, &Transform), With<Inspector>>,
    known_targets: KnownTargets,
) {
    let (character, transform) = *inspected_character;
    for (hovered, hint_row_of, mut background) in &mut hint_rows {
        let row_color = if hovered.get() {
            HOVERED_ROW_COLOR
        } else {
            Color::NONE
        };
        background.set_if_neq(BackgroundColor(row_color));
        if !hovered.get() {
            continue;
        }
        let Some(hint_row_of) = hint_row_of else {
            continue;
        };
        let Some(hint) = known_targets
            .hints(character)
            .find(|hint| hint.entity() == hint_row_of.hint)
        else {
            continue;
        };
        let hint_feet = feet_position(hint.believed_position());
        draw_selection_ring(&mut gizmos, hint_feet);
        gizmos.line_2d(
            feet_position(transform.translation.xy()),
            hint_feet,
            BLUE.base,
        );
    }
}

fn hint_row(list: Entity, hint_summary: HintRowSummary) -> impl Scene {
    let (fill, outline) = hint_dot_colors(hint_summary.is_tracked);
    let hint_row_of = HintRowOf {
        hint: hint_summary.hint,
    };
    bsn! {
        HintRow
        ~{hint_row_of}
        ChildOf(list)
        Hovered
        Node {
            align_items: AlignItems::Center,
            column_gap: px(6),
            padding: UiRect::horizontal(px(4)),
            border_radius: BorderRadius::all(px(3)),
        }
        BackgroundColor(Color::NONE)
        Children [
            @dot()
            HintDot
            Node {
                border: px(1.5),
            }
            BackgroundColor(fill)
            BorderColor::all(outline)
            --
            @plain_text(size::SMALL_FONT)
            ~{HintRowText::SubjectAndDistance}
            Text({hint_summary.subject_and_distance})
            --
            @flex_spacer()
            --
            @dim_mono_text(size::EXTRA_SMALL_FONT)
            ~{HintRowText::Tracking}
            Text({hint_summary.tracking})
        ]
    }
}

fn no_hints_row(list: Entity) -> impl Scene {
    bsn! {
        NoHintsRow
        ChildOf(list)
        Node {
            padding: UiRect::horizontal(px(4)),
        }
        Children [
            @dim_label("Knows of nothing.", size::SMALL_FONT)
        ]
    }
}

/// The fill and outline of a hint's dot: filled while tracked, hollow while untracked.
fn hint_dot_colors(is_tracked: bool) -> (Color, Color) {
    if is_tracked {
        (RED.bright, RED.bright)
    } else {
        (Color::NONE, RED.base)
    }
}
