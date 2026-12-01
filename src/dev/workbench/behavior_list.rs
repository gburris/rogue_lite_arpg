use std::fmt::Write as _;

use bevy::feathers::constants::size;
use bevy::prelude::*;

use super::collapsible::{
    CollapsibleBody, Expansion, collapsible_chevron, collapsible_header, collapsible_section,
};
use super::colors::{AMBER, BLUE, ORANGE};
use super::inspector::Inspector;
use super::widgets::{
    Meter, TextTone, dim_mono_text, meter, mono_text, plain_text, set_text_if_changed,
};
use crate::prelude::*;

const SCORE_BAR_WIDTH: Val = Val::Px(64.0);

/// Room for a score such as "0.42", so the bars line up.
const SCORE_VALUE_WIDTH: Val = Val::Px(34.0);

/// Indent of a behavior row's note and considerations, past its chevron.
const ROW_DETAIL_INDENT: Val = Val::Px(18.0);

/// Alpha of the highlight behind a running behavior's row.
const RUNNING_ROW_ALPHA: f32 = 0.18;

/// Characters of a consideration's name before its score, so the scores line up.
const CONSIDERATION_NAME_COLUMNS: usize = 20;

/// The rows of the inspector's behavior list, sorted by score.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct BehaviorList;

/// One behavior of the inspected brain, by its index in the brain's definition.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct BehaviorRow {
    index: usize,
}

/// The gold end of a score bar: the part of the score that momentum added.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct MomentumBonus;

/// What a text of a [`BehaviorRow`] shows.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BehaviorRowText {
    Name,
    Score,
    /// A losing behavior's weakest consideration, or why a behavior sat out.
    Note,
    Considerations,
}

/// The behavior section's status: how long ago the inspected character last decided.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct DecisionAge;

/// What a behavior row shows of its behavior.
#[derive(Clone, Copy, Debug)]
struct BehaviorRowSummary<'a> {
    name: &'static str,
    explanation: Option<&'a BehaviorScoreExplanation>,
    is_running: bool,
    is_expanded: bool,
}

impl BehaviorRowSummary<'_> {
    /// The behavior's last score, or `None` while unscored or skipped.
    fn score(self) -> Option<f32> {
        self.explanation
            .filter(|explanation| explanation.skipped.is_none())
            .and_then(|explanation| explanation.score)
    }
}

/// Refreshes the behavior list from the inspected character's last decision, sorting the rows by
/// score with the skipped ones last. Each score bar is scaled to the decision's highest score.
pub(super) fn refresh_behavior_list(
    mut commands: Commands,
    virtual_time: Res<Time<Virtual>>,
    inspected_character: Single<(&Brain, Option<&ScoreTrace>), With<Inspector>>,
    behavior_list: Single<(Entity, &Children), With<BehaviorList>>,
    children: Query<&Children>,
    mut decision_age_texts: Query<&mut Text, (With<DecisionAge>, Without<BehaviorRowText>)>,
    mut behavior_rows: Query<(&BehaviorRow, &Expansion, &mut BackgroundColor)>,
    mut score_meters: Query<&mut Meter>,
    mut momentum_bonuses: Query<&mut Node, (With<MomentumBonus>, Without<BehaviorRowText>)>,
    mut row_texts: Query<(&BehaviorRowText, &mut Text, &mut TextColor, &mut Node)>,
) {
    let (brain, score_trace) = *inspected_character;
    let (behavior_list, rows) = *behavior_list;
    let behaviors = brain.definition().behaviors;
    let explanation_of = |index: usize| {
        score_trace.and_then(|score_trace| score_trace.behavior_explanations.get(index))
    };
    let is_running = |index: usize| {
        brain
            .running_behavior_starts()
            .any(|(name, _)| name == behaviors[index].name)
    };
    let decision_age = match score_trace {
        Some(score_trace) if !score_trace.behavior_explanations.is_empty() => {
            format!(
                "{:.1} s ago",
                virtual_time.elapsed_secs() - score_trace.decided_at
            )
        }
        Some(_) | None => "waiting".to_owned(),
    };
    for mut decision_age_text in &mut decision_age_texts {
        set_text_if_changed(&mut decision_age_text, &decision_age);
    }
    let bar_scale = read_bar_scale(score_trace);
    let mut ranked_rows: Vec<(Entity, f32)> = rows
        .iter()
        .filter_map(|row| {
            let (behavior_row, ..) = behavior_rows.get(row).ok()?;
            let rank = match explanation_of(behavior_row.index) {
                Some(explanation) if explanation.skipped.is_none() => {
                    explanation.score.unwrap_or(0.0)
                }
                Some(_) => -1.0,
                None => -2.0,
            };
            Some((row, rank))
        })
        .collect();
    ranked_rows.sort_by(|(_, rank), (_, other_rank)| other_rank.total_cmp(rank));
    let sorted_rows: Vec<Entity> = ranked_rows.into_iter().map(|(row, _)| row).collect();
    if sorted_rows[..] != rows[..] {
        commands
            .entity(behavior_list)
            .replace_children(&sorted_rows);
    }
    for &row in &sorted_rows {
        let Ok((behavior_row, &expansion, mut row_background)) = behavior_rows.get_mut(row) else {
            continue;
        };
        let index = behavior_row.index;
        let summary = BehaviorRowSummary {
            name: behaviors[index].name,
            explanation: explanation_of(index),
            is_running: is_running(index),
            is_expanded: expansion == Expansion::Expanded,
        };
        let row_color = if summary.is_running {
            BLUE.bright.with_alpha(RUNNING_ROW_ALPHA)
        } else {
            Color::NONE
        };
        row_background.set_if_neq(BackgroundColor(row_color));
        for row_part in children.iter_descendants(row) {
            if let Ok(mut score_meter) = score_meters.get_mut(row_part) {
                let color = if summary.is_running {
                    BLUE.bright
                } else {
                    TextTone::Dim.color()
                };
                score_meter.set_if_neq(Meter {
                    fraction: summary.score().unwrap_or(0.0) / bar_scale,
                    color,
                });
            } else if let Ok(mut bonus_node) = momentum_bonuses.get_mut(row_part) {
                place_momentum_bonus(&mut bonus_node, summary, bar_scale);
            } else if let Ok((&row_text, mut text, mut text_color, mut node)) =
                row_texts.get_mut(row_part)
            {
                let (value, color) = describe_row_text(row_text, summary);
                if row_text == BehaviorRowText::Note {
                    let display = if value.is_empty() {
                        Display::None
                    } else {
                        Display::Flex
                    };
                    if node.display != display {
                        node.display = display;
                    }
                }
                set_text_if_changed(&mut text, &value);
                text_color.set_if_neq(TextColor(color));
            }
        }
    }
}

fn read_bar_scale(score_trace: Option<&ScoreTrace>) -> f32 {
    let highest_score = score_trace
        .into_iter()
        .flat_map(|score_trace| &score_trace.behavior_explanations)
        .filter(|explanation| explanation.skipped.is_none())
        .filter_map(|explanation| explanation.score)
        .fold(0.0, f32::max);
    if highest_score > 0.0 {
        highest_score
    } else {
        1.0
    }
}

fn place_momentum_bonus(bonus_node: &mut Mut<Node>, summary: BehaviorRowSummary, bar_scale: f32) {
    let momentum = summary
        .explanation
        .map_or(1.0, |explanation| explanation.momentum);
    let bar_end = summary.score().unwrap_or(0.0) / bar_scale;
    let bonus_start = bar_end / momentum;
    let (display, left, width) = if momentum > 1.0 && bar_end > 0.0 {
        (
            Display::Flex,
            percent(bonus_start * 100.0),
            percent((bar_end - bonus_start) * 100.0),
        )
    } else {
        (Display::None, percent(0), percent(0))
    };
    if bonus_node.display != display || bonus_node.left != left || bonus_node.width != width {
        bonus_node.display = display;
        bonus_node.left = left;
        bonus_node.width = width;
    }
}

/// The inspector's behavior section: one collapsed row per behavior of the brain.
pub(super) fn behavior_section(behavior_count: usize) -> impl Scene {
    let behavior_rows: Vec<_> = (0..behavior_count).map(behavior_row).collect();
    collapsible_section(
        "BEHAVIORS",
        Expansion::Expanded,
        bsn! { DecisionAge },
        bsn_list! {
            BehaviorList
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(1),
            }
            Children [ {behavior_rows} ]
        },
    )
}

/// A behavior row, collapsed at first, whose body lists its considerations.
fn behavior_row(index: usize) -> impl Scene {
    bsn! {
        ~{BehaviorRow { index }}
        ~{Expansion::Collapsed}
        Node {
            flex_direction: FlexDirection::Column,
            padding: UiRect::axes(px(4), px(2)),
            border_radius: BorderRadius::all(px(3)),
        }
        BackgroundColor(Color::NONE)
        Children [
            @collapsible_header()
            Children [
                @collapsible_chevron(Expansion::Collapsed)
                --
                @plain_text(size::SMALL_FONT)
                ~{BehaviorRowText::Name}
                Node {
                    flex_grow: 1.0,
                }
                --
                @meter(TextTone::Dim.color())
                Node {
                    width: SCORE_BAR_WIDTH,
                }
                Children [ @momentum_bonus() ]
                --
                @mono_text(size::SMALL_FONT)
                ~{BehaviorRowText::Score}
                Node {
                    min_width: SCORE_VALUE_WIDTH,
                    justify_content: JustifyContent::FlexEnd,
                }
                TextLayout {
                    justify: Justify::Right,
                }
            ]
            --
            @plain_text(size::EXTRA_SMALL_FONT)
            ~{BehaviorRowText::Note}
            Node {
                display: Display::None,
                margin: UiRect::left(ROW_DETAIL_INDENT),
            }
            --
            CollapsibleBody
            Node {
                display: Display::None,
                margin: UiRect { left: ROW_DETAIL_INDENT, top: px(2), bottom: px(2) },
                padding: UiRect::left(px(6)),
                border: UiRect::left(px(2)),
            }
            BorderColor::all(BLUE.dim)
            Children [
                @dim_mono_text(size::EXTRA_SMALL_FONT)
                ~{BehaviorRowText::Considerations}
            ]
        ]
    }
}

fn momentum_bonus() -> impl Scene {
    bsn! {
        MomentumBonus
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            height: percent(100),
        }
        BackgroundColor({AMBER.bright})
        Pickable::IGNORE
    }
}

/// The text a part of a behavior row shows, and its color.
fn describe_row_text(row_text: BehaviorRowText, summary: BehaviorRowSummary) -> (String, Color) {
    let skipped = summary
        .explanation
        .and_then(|explanation| explanation.skipped);
    match row_text {
        BehaviorRowText::Name => {
            let tone = if summary.is_running {
                TextTone::Bright
            } else if skipped.is_some() {
                TextTone::Dim
            } else {
                TextTone::Main
            };
            (summary.name.to_owned(), tone.color())
        }
        BehaviorRowText::Score => {
            let value = match (summary.explanation, skipped) {
                (None, _) | (_, Some(_)) => "-".to_owned(),
                (Some(_), None) => format_trace_value(summary.score()),
            };
            (value, TextTone::Main.color())
        }
        BehaviorRowText::Note => match skipped {
            Some(reason) => (reason.label().to_owned(), ORANGE.bright),
            None if summary.is_running || summary.is_expanded => {
                (String::new(), TextTone::Dim.color())
            }
            None => (
                summary
                    .explanation
                    .map(describe_weakest_consideration)
                    .unwrap_or_default(),
                TextTone::Dim.color(),
            ),
        },
        BehaviorRowText::Considerations => (
            summary
                .explanation
                .map(describe_considerations)
                .unwrap_or_default(),
            TextTone::Dim.color(),
        ),
    }
}

/// The weakest consideration of a scored behavior, which caps its score.
fn describe_weakest_consideration(explanation: &BehaviorScoreExplanation) -> String {
    explanation
        .considerations
        .iter()
        .filter_map(|consideration| Some((consideration.name, consideration.score?)))
        .min_by(|(_, score), (_, other_score)| score.total_cmp(other_score))
        .map(|(name, score)| format!("low: {name} {score:.2}"))
        .unwrap_or_default()
}

/// One line per consideration: its name, its score and the raw input it scored.
fn describe_considerations(explanation: &BehaviorScoreExplanation) -> String {
    let mut text = String::new();
    if explanation.considerations.is_empty() {
        text.push_str("No considerations: a constant score.");
    }
    for (line, consideration) in explanation.considerations.iter().enumerate() {
        if line > 0 {
            text.push('\n');
        }
        let _ = write!(
            text,
            "{:<CONSIDERATION_NAME_COLUMNS$.CONSIDERATION_NAME_COLUMNS$}{:>5}  {}",
            consideration.name,
            format_trace_value(consideration.score),
            format_trace_value(consideration.raw),
        );
    }
    if explanation.momentum > 1.0 {
        let _ = write!(text, "\nmomentum x{:.2}", explanation.momentum);
    }
    text
}

/// A score or input as the inspector shows it: `none` when missing, and `far` when out of reach,
/// which a reach fraction reports as `f32::MAX`.
fn format_trace_value(value: Option<f32>) -> String {
    match value {
        None => "none".to_owned(),
        Some(value) if value >= f32::MAX => "far".to_owned(),
        Some(value) => format!("{value:.2}"),
    }
}
