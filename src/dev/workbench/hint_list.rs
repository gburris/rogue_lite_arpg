use bevy::feathers::constants::size;
use bevy::feathers::containers::flex_spacer;
use bevy::feathers::display::label_dim;
use bevy::prelude::*;

use super::collapsible::{Expansion, collapsible_section};
use super::colors::RED;
use super::inspector::Inspector;
use super::widgets::{TextTone, dot, mono_text, plain_text, set_text_if_changed};
use crate::prelude::*;

/// The rows of the inspector's hint list.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct HintList;

/// One location hint in the inspector's hint list.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct HintRow;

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
    Status,
}

/// The hint section's status: how many hints the inspected character holds.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct HintCount;

/// What the inspector shows of one location hint.
#[derive(Clone, Debug)]
struct HintRowSummary {
    subject_and_distance: String,
    status: String,
    is_tracked: bool,
}

/// Refreshes the hint list, rebuilding its rows when the character gains or loses a hint.
pub(super) fn refresh_hint_list(
    mut commands: Commands,
    inspected_character: Single<Entity, With<Inspector>>,
    hint_list: Single<(Entity, Option<&Children>), With<HintList>>,
    known_targets: KnownTargets,
    subjects: Query<(Has<Player>, Option<&EnemyKind>)>,
    children: Query<&Children>,
    hint_rows: Query<(), With<HintRow>>,
    no_hints_rows: Query<(), With<NoHintsRow>>,
    mut hint_dots: Query<(&mut BackgroundColor, &mut BorderColor), With<HintDot>>,
    mut hint_count_texts: Query<&mut Text, (With<HintCount>, Without<HintRowText>)>,
    mut row_texts: Query<(&HintRowText, &mut Text)>,
) {
    let hint_summaries: Vec<HintRowSummary> = known_targets
        .hints(*inspected_character)
        .map(|hint| {
            let subject_name = match subjects.get(hint.subject()) {
                Ok((true, _)) => "Player".to_owned(),
                Ok((false, Some(kind))) => kind.to_string(),
                _ => format!("#{}", hint.subject()),
            };
            let status = match hint.lifespan() {
                None if hint.is_in_sight() => "in sight".to_owned(),
                None if hint.is_recently_hit() => "hit".to_owned(),
                None => "tracked".to_owned(),
                Some(lifespan) => format!("forget in {:.1} s", lifespan.remaining_secs()),
            };
            HintRowSummary {
                subject_and_distance: format!("{subject_name} · {:.0} px", hint.distance()),
                status,
                is_tracked: hint.is_tracked(),
            }
        })
        .collect();
    for mut hint_count_text in &mut hint_count_texts {
        set_text_if_changed(&mut hint_count_text, &hint_summaries.len().to_string());
    }
    let (hint_list, list_children) = *hint_list;
    let list_children = list_children.map_or(&[][..], |rows| &rows[..]);
    let rows: Vec<Entity> = list_children
        .iter()
        .copied()
        .filter(|&row| hint_rows.contains(row))
        .collect();
    let has_no_hints_row = list_children.iter().any(|&row| no_hints_rows.contains(row));
    let rows_match_hints =
        rows.len() == hint_summaries.len() && has_no_hints_row == hint_summaries.is_empty();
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
    for (&row, hint_summary) in rows.iter().zip(&hint_summaries) {
        for row_part in children.iter_descendants(row) {
            if let Ok((mut background, mut border)) = hint_dots.get_mut(row_part) {
                let (fill, outline) = hint_dot_colors(hint_summary.is_tracked);
                background.set_if_neq(BackgroundColor(fill));
                border.set_if_neq(BorderColor::all(outline));
            } else if let Ok((&row_text, mut text)) = row_texts.get_mut(row_part) {
                let value = match row_text {
                    HintRowText::SubjectAndDistance => &hint_summary.subject_and_distance,
                    HintRowText::Status => &hint_summary.status,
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

fn hint_row(list: Entity, hint_summary: HintRowSummary) -> impl Scene {
    let (fill, outline) = hint_dot_colors(hint_summary.is_tracked);
    bsn! {
        HintRow
        ChildOf(list)
        Node {
            align_items: AlignItems::Center,
            column_gap: px(6),
            padding: UiRect::horizontal(px(4)),
        }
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
            @mono_text(size::EXTRA_SMALL_FONT)
            ~{HintRowText::Status}
            Text({hint_summary.status})
            TextColor({TextTone::Dim.color()})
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
            @label_dim("Knows of nothing.")
            TextFont {
                font_size: size::SMALL_FONT,
            }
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
