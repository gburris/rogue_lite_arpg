use bevy::feathers::constants::size;
use bevy::feathers::containers::flex_spacer;
use bevy::prelude::*;

use super::collapsible::{
    CollapsibleBody, Expansion, collapsible_chevron, collapsible_header, collapsible_section,
};
use super::colors::{BLUE, GRAY, ORANGE};
use super::consideration_row::consideration_row;
use super::inspector::{Inspector, InspectorDecisions, format_trace_value};
use super::widgets::{
    Meter, TextTone, dim_label, dim_mono_text, meter, mono_text, plain_text, set_shown_if_changed,
    set_text_if_changed,
};
use crate::prelude::*;

const SCORE_BAR_WIDTH: Val = Val::Px(64.0);

/// Room for a score such as "0.42", so the bars line up.
const SCORE_VALUE_WIDTH: Val = Val::Px(44.0);

/// Indent of a behavior row's detail line and considerations, past its chevron.
const ROW_DETAIL_INDENT: Val = Val::Px(18.0);

/// Height of a behavior row's detail line, kept whatever it shows so rows never change height.
const DETAIL_LINE_HEIGHT: Val = Val::Px(16.0);

/// Alpha of the highlight behind a running behavior's row.
const RUNNING_ROW_ALPHA: f32 = 0.18;

/// Alpha of the score bar of a behavior that sat out the decision.
const SKIPPED_BAR_ALPHA: f32 = 0.35;

/// The rows of the inspector's behavior list, in the order of the brain's definition.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct BehaviorList;

/// One behavior of the inspected brain, by its index in the brain's definition.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct BehaviorRow {
    index: usize,
}

/// The white end of a score bar: the part of the score that momentum added.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct MomentumBonus;

/// What a text of a [`BehaviorRow`] shows.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BehaviorRowText {
    Name,
    Score,
    /// The weakest consideration, while the row is collapsed and its behavior isn't running.
    Note,
    RunningDuration,
    StartRoll,
}

impl BehaviorRowText {
    fn hides_when_empty(self) -> bool {
        match self {
            Self::Name | Self::Score => false,
            Self::Note | Self::RunningDuration | Self::StartRoll => true,
        }
    }
}

/// The behavior section's status: how long ago the shown decision was made, while the inspected
/// character's brain is frozen or the timeline scrubbed. A live brain decides too often for it to
/// say anything.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct DecisionAge;

/// What a behavior row shows of its behavior.
#[derive(Clone, Copy, Debug)]
struct BehaviorRowSummary<'a> {
    name: &'static str,
    explanation: Option<&'a BehaviorScoreExplanation>,
    running_duration: Option<f32>,
    start_chance: Option<f32>,
    is_expanded: bool,
}

impl BehaviorRowSummary<'_> {
    fn is_running(self) -> bool {
        self.running_duration.is_some()
    }

    /// The behavior's last score, or `None` while unscored.
    fn score(self) -> Option<f32> {
        self.explanation.and_then(|explanation| explanation.score)
    }

    fn is_skipped(self) -> bool {
        self.explanation
            .is_some_and(|explanation| explanation.skipped.is_some())
    }
}

/// Fills each behavior row from the shown decision. Score bars share one scale per brain, so a bar
/// moves only when its own score does.
pub(super) fn refresh_behavior_list(
    inspector_decisions: InspectorDecisions,
    frozen_inspected_characters: Query<(), (With<Inspector>, With<FreezeBrain>)>,
    rows: Single<&Children, With<BehaviorList>>,
    children: Query<&Children>,
    mut decision_age_texts: Query<&mut Text, (With<DecisionAge>, Without<BehaviorRowText>)>,
    mut behavior_rows: Query<(&BehaviorRow, &Expansion, &mut BackgroundColor)>,
    mut score_meters: Query<&mut Meter>,
    mut momentum_bonuses: Query<&mut Node, (With<MomentumBonus>, Without<BehaviorRowText>)>,
    mut row_texts: Query<(&BehaviorRowText, &mut Text, &mut TextColor, &mut Node)>,
) {
    let shown_decision = inspector_decisions.shown();
    let definition = shown_decision.brain().definition();
    let is_frozen = !frozen_inspected_characters.is_empty();
    let decision_age = match shown_decision.age() {
        Some(age) if shown_decision.is_scrubbed() => format!("scrubbed · {age:.1} s ago"),
        Some(age) if is_frozen => format!("{age:.1} s ago"),
        None if is_frozen => "waiting".to_owned(),
        Some(_) | None => String::new(),
    };
    for mut decision_age_text in &mut decision_age_texts {
        set_text_if_changed(&mut decision_age_text, &decision_age);
    }
    let full_bar_score = definition.highest_possible_score();
    for &row in *rows {
        let Ok((behavior_row, &expansion, mut row_background)) = behavior_rows.get_mut(row) else {
            continue;
        };
        let index = behavior_row.index;
        let Some(behavior) = definition.behaviors.get(index) else {
            continue;
        };
        let summary = BehaviorRowSummary {
            name: behavior.name,
            explanation: shown_decision.explanation(index),
            running_duration: shown_decision.running_duration(index),
            start_chance: behavior.start_chance(),
            is_expanded: expansion == Expansion::Expanded,
        };
        let row_color = if summary.is_running() {
            BLUE.bright.with_alpha(RUNNING_ROW_ALPHA)
        } else {
            Color::NONE
        };
        row_background.set_if_neq(BackgroundColor(row_color));
        for row_part in children.iter_descendants(row) {
            if let Ok(mut score_meter) = score_meters.get_mut(row_part) {
                let color = if summary.is_skipped() {
                    TextTone::Dim.color().with_alpha(SKIPPED_BAR_ALPHA)
                } else {
                    TextTone::Dim.color()
                };
                score_meter.set_if_neq(Meter {
                    fraction: summary.score().unwrap_or(0.0) / full_bar_score,
                    color,
                });
            } else if let Ok(mut bonus_node) = momentum_bonuses.get_mut(row_part) {
                place_momentum_bonus(&mut bonus_node, summary, full_bar_score);
            } else if let Ok((&row_text, mut text, mut text_color, mut node)) =
                row_texts.get_mut(row_part)
            {
                let (value, color) = describe_row_text(row_text, summary);
                if row_text.hides_when_empty() {
                    set_shown_if_changed(&mut node, !value.is_empty());
                }
                set_text_if_changed(&mut text, &value);
                text_color.set_if_neq(TextColor(color));
            }
        }
    }
}

fn place_momentum_bonus(
    bonus_node: &mut Mut<Node>,
    summary: BehaviorRowSummary,
    full_bar_score: f32,
) {
    let momentum = summary
        .explanation
        .map_or(1.0, |explanation| explanation.momentum);
    let bar_end = summary.score().unwrap_or(0.0) / full_bar_score;
    let is_shown = momentum > 1.0 && bar_end > 0.0;
    set_shown_if_changed(bonus_node, is_shown);
    if !is_shown {
        return;
    }
    let bonus_start = bar_end / momentum;
    let left = percent(bonus_start * 100.0);
    let width = percent((bar_end - bonus_start) * 100.0);
    if bonus_node.left != left || bonus_node.width != width {
        bonus_node.left = left;
        bonus_node.width = width;
    }
}

pub(super) fn behavior_section(definition: &'static BrainDefinition) -> impl Scene {
    let behavior_rows: Vec<_> = definition
        .behaviors
        .iter()
        .enumerate()
        .map(|(index, behavior)| {
            let committed_tier = behavior
                .commit
                .is_committed()
                .then(|| behavior.commit.interrupt_tier());
            behavior_row(index, behavior.considerations().len(), committed_tier)
        })
        .collect();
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

/// A behavior row, collapsed at first, whose body lists its considerations. A committed
/// behavior's interrupt tier follows its name.
fn behavior_row(
    index: usize,
    consideration_count: usize,
    committed_tier: Option<u8>,
) -> impl Scene {
    let committed_tier_label = committed_tier.map(|tier| {
        bsn_list! {
            @plain_text(size::SMALL_FONT)
            Text({format!("tier {tier}")})
            TextColor({ORANGE.bright})
        }
    });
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
                --
                {committed_tier_label}
                --
                @flex_spacer()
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
            Node {
                align_items: AlignItems::Center,
                column_gap: px(4),
                margin: UiRect::left(ROW_DETAIL_INDENT),
                height: DETAIL_LINE_HEIGHT,
                overflow: Overflow::clip(),
            }
            Children [
                @dim_mono_text(size::EXTRA_SMALL_FONT)
                ~{BehaviorRowText::RunningDuration}
                Node {
                    display: Display::None,
                }
                TextLayout {
                    linebreak: LineBreak::NoWrap,
                }
                --
                @mono_text(size::EXTRA_SMALL_FONT)
                ~{BehaviorRowText::StartRoll}
                Node {
                    display: Display::None,
                    padding: UiRect::horizontal(px(4)),
                    border: px(1),
                    border_radius: BorderRadius::all(px(3)),
                }
                BorderColor::all({GRAY.dim})
                TextLayout {
                    linebreak: LineBreak::NoWrap,
                }
                --
                @plain_text(size::EXTRA_SMALL_FONT)
                ~{BehaviorRowText::Note}
                Node {
                    display: Display::None,
                }
                TextLayout {
                    linebreak: LineBreak::NoWrap,
                }
            ]
            --
            @behavior_row_body(index, consideration_count)
        ]
    }
}

fn behavior_row_body(index: usize, consideration_count: usize) -> impl Scene {
    let consideration_rows: Vec<_> = (0..consideration_count)
        .map(|consideration_index| consideration_row(index, consideration_index))
        .collect();
    let constant_score_note = (consideration_count == 0).then(|| {
        bsn_list! { @dim_label("No considerations: a constant score.", size::EXTRA_SMALL_FONT) }
    });
    bsn! {
        CollapsibleBody
        Node {
            display: Display::None,
            flex_direction: FlexDirection::Column,
            row_gap: px(4),
            margin: UiRect { left: ROW_DETAIL_INDENT, top: px(2), bottom: px(2) },
            padding: UiRect::left(px(6)),
            border: UiRect::left(px(2)),
        }
        BorderColor::all(BLUE.dim)
        Children [
            {consideration_rows}
            --
            {constant_score_note}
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
        BackgroundColor(Color::WHITE)
        Pickable::IGNORE
    }
}

/// The text a part of a behavior row shows, and its color.
fn describe_row_text(row_text: BehaviorRowText, summary: BehaviorRowSummary) -> (String, Color) {
    match row_text {
        BehaviorRowText::Name => (summary.name.to_owned(), TextTone::Main.color()),
        BehaviorRowText::Score => match summary.explanation {
            // So the rows a committed behavior shuts out don't all change text with each commit.
            Some(BehaviorScoreExplanation {
                skipped: Some(SkipReason::SlotCommitted),
                ..
            }) => (format_trace_value(Some(0.0)), TextTone::Main.color()),
            Some(_) => {
                let tone = if summary.is_skipped() {
                    TextTone::Dim
                } else {
                    TextTone::Main
                };
                (format_trace_value(summary.score()), tone.color())
            }
            None => ("-".to_owned(), TextTone::Main.color()),
        },
        BehaviorRowText::Note if summary.is_expanded || summary.is_running() => {
            (String::new(), TextTone::Dim.color())
        }
        BehaviorRowText::Note => (
            summary
                .explanation
                .map(describe_weakest_consideration)
                .unwrap_or_default(),
            TextTone::Dim.color(),
        ),
        BehaviorRowText::RunningDuration => (
            summary
                .running_duration
                .map(|duration| format!("running {duration:.1} s"))
                .unwrap_or_default(),
            TextTone::Dim.color(),
        ),
        BehaviorRowText::StartRoll => (describe_start_roll(summary), TextTone::Main.color()),
    }
}

/// The behavior's last start roll: the one it made in the decision, or else the one its state
/// shows, passed while it runs and missed while it waits out the retry delay.
fn describe_start_roll(summary: BehaviorRowSummary) -> String {
    let Some(chance) = summary.start_chance else {
        return String::new();
    };
    let rolled_outcome = summary
        .explanation
        .and_then(|explanation| explanation.start_roll);
    let outcome = rolled_outcome.or_else(|| {
        if summary.is_running() {
            Some(StartRollOutcome::Passed)
        } else if summary
            .explanation
            .is_some_and(|explanation| explanation.skipped == Some(SkipReason::StartRollWaiting))
        {
            Some(StartRollOutcome::Missed)
        } else {
            None
        }
    });
    let percent = chance * 100.0;
    match outcome {
        Some(StartRollOutcome::Passed) => format!("{percent:.0}% roll passed"),
        Some(StartRollOutcome::Missed) => format!("{percent:.0}% roll missed"),
        None => String::new(),
    }
}

/// The weakest consideration of a behavior, which caps its score: one missing its input, or else
/// the lowest scoring.
fn describe_weakest_consideration(explanation: &BehaviorScoreExplanation) -> String {
    let considerations = &explanation.considerations;
    if let Some(missing) = considerations
        .iter()
        .find(|consideration| consideration.score.is_none())
    {
        return format!("missing: {}", missing.name);
    }
    considerations
        .iter()
        .filter_map(|consideration| Some((consideration.name, consideration.score?)))
        .min_by(|(_, score), (_, other_score)| score.total_cmp(other_score))
        .map(|(name, score)| format!("low: {name} {score:.2}"))
        .unwrap_or_default()
}
