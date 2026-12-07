use bevy::ecs::system::SystemParam;
use bevy::feathers::constants::size;
use bevy::prelude::*;

use super::collapsible::{
    CollapsibleBody, Expansion, collapsible_chevron, collapsible_header, collapsible_section,
};
use super::colors::{BLUE, ORANGE};
use super::consideration_row::consideration_row;
use super::inspector::Inspector;
use super::timeline::TimelineScrub;
use super::timeline_record::{RecordedDecision, TimelineRecord};
use super::widgets::{
    Meter, TextTone, dim_label, dim_mono_text, meter, mono_text, plain_text, set_shown_if_changed,
    set_text_if_changed,
};
use crate::prelude::*;

const SCORE_BAR_WIDTH: Val = Val::Px(64.0);

/// Room for a score such as "0.42" or a skip reason's short label, so the bars line up.
const SCORE_VALUE_WIDTH: Val = Val::Px(44.0);

/// Indent of a behavior row's note and considerations, past its chevron.
const ROW_DETAIL_INDENT: Val = Val::Px(18.0);

/// Alpha of the highlight behind a running behavior's row.
const RUNNING_ROW_ALPHA: f32 = 0.18;

/// Alpha of the score bar of a behavior that sat out the decision.
const SKIPPED_BAR_ALPHA: f32 = 0.35;

/// The rows of the inspector's behavior list, sorted by score.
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
    /// A losing behavior's weakest consideration, or why a behavior sat out.
    Note,
    /// Why a behavior sat out, in its expanded body.
    SkipReason,
    /// The bonus a running behavior's score gets, in its expanded body.
    Momentum,
    /// How long a running behavior has run.
    RunningDuration,
    /// The interrupt tier of a running committed behavior.
    CommitBadge,
}

impl BehaviorRowText {
    fn hides_when_empty(self) -> bool {
        match self {
            Self::Name | Self::Score => false,
            Self::Note
            | Self::SkipReason
            | Self::Momentum
            | Self::RunningDuration
            | Self::CommitBadge => true,
        }
    }
}

/// The behavior section's status: how long ago the inspected character last decided.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct DecisionAge;

/// The inspected character's decisions, live and recorded by its timeline. Systems that read it
/// skip while no character is inspected.
#[derive(SystemParam)]
pub(super) struct InspectorDecisions<'w, 's> {
    inspected_character:
        Single<'w, 's, (&'static Brain, Option<&'static ScoreTrace>), With<Inspector>>,
    scrubbed_timelines: Query<'w, 's, (&'static TimelineRecord, &'static TimelineScrub)>,
    virtual_time: Res<'w, Time<Virtual>>,
}

impl InspectorDecisions<'_, '_> {
    /// The decision the inspector shows: the one the timeline is scrubbed to, or else the
    /// inspected character's last.
    pub(super) fn shown(&self) -> ShownDecision<'_> {
        let (brain, live_score_trace) = *self.inspected_character;
        ShownDecision {
            brain,
            live_score_trace,
            scrubbed_decision: self
                .scrubbed_timelines
                .iter()
                .find_map(|(timeline_record, scrub)| timeline_record.find_decision_at(scrub.time)),
            now: self.virtual_time.elapsed_secs(),
        }
    }
}

/// The decision the inspector shows; see [`InspectorDecisions::shown`].
#[derive(Clone, Copy, Debug)]
pub(super) struct ShownDecision<'a> {
    brain: &'a Brain,
    live_score_trace: Option<&'a ScoreTrace>,
    scrubbed_decision: Option<&'a RecordedDecision>,
    now: f32,
}

impl<'a> ShownDecision<'a> {
    pub(super) fn brain(self) -> &'a Brain {
        self.brain
    }

    pub(super) fn is_scrubbed(self) -> bool {
        self.scrubbed_decision.is_some()
    }

    pub(super) fn score_trace(self) -> Option<&'a ScoreTrace> {
        self.scrubbed_decision
            .map(|decision| &decision.score_trace)
            .or(self.live_score_trace)
    }

    /// Seconds of game time since the decision; `None` before the brain first decides.
    pub(super) fn age(self) -> Option<f32> {
        self.score_trace()
            .filter(|score_trace| !score_trace.behavior_explanations.is_empty())
            .map(|score_trace| self.now - score_trace.decided_at)
    }

    /// How behavior `index` scored in the decision.
    pub(super) fn explanation(self, index: usize) -> Option<&'a BehaviorScoreExplanation> {
        self.score_trace()
            .and_then(|score_trace| score_trace.behavior_explanations.get(index))
    }

    /// How long behavior `index` had been running when the decision was shown; `None` unless it
    /// was running.
    pub(super) fn running_duration(self, index: usize) -> Option<f32> {
        let name = self.brain.definition().behaviors[index].name;
        match self.scrubbed_decision {
            Some(decision) => decision
                .running_behaviors
                .iter()
                .find(|running| running.name == name)
                .map(|running| decision.score_trace.decided_at - running.started_at),
            None => self
                .brain
                .list_running_behaviors()
                .find(|running| running.name == name)
                .map(|running| self.now - running.started_at),
        }
    }
}

/// What a behavior row shows of its behavior.
#[derive(Clone, Copy, Debug)]
struct BehaviorRowSummary<'a> {
    name: &'static str,
    explanation: Option<&'a BehaviorScoreExplanation>,
    running_duration: Option<f32>,
    committed_tier: Option<u8>,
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

/// Refreshes the behavior list from the shown decision (see [`InspectorDecisions::shown`]), sorting
/// the rows by score with the unscored ones last. A behavior that sat out is sorted by its score
/// too, so the rows don't reorder each time a committed behavior starts or ends. The decision's
/// highest score fills a whole score bar.
pub(super) fn refresh_behavior_list(
    mut commands: Commands,
    inspector_decisions: InspectorDecisions,
    behavior_list: Single<(Entity, &Children), With<BehaviorList>>,
    children: Query<&Children>,
    mut decision_age_texts: Query<&mut Text, (With<DecisionAge>, Without<BehaviorRowText>)>,
    mut behavior_rows: Query<(&BehaviorRow, &Expansion, &mut BackgroundColor)>,
    mut score_meters: Query<&mut Meter>,
    mut momentum_bonuses: Query<&mut Node, (With<MomentumBonus>, Without<BehaviorRowText>)>,
    mut row_texts: Query<(&BehaviorRowText, &mut Text, &mut TextColor, &mut Node)>,
) {
    let (behavior_list, rows) = *behavior_list;
    let shown_decision = inspector_decisions.shown();
    let behaviors = shown_decision.brain().definition().behaviors;
    let score_trace = shown_decision.score_trace();
    let decision_age = match shown_decision.age() {
        Some(age) if shown_decision.is_scrubbed() => format!("scrubbed · {age:.1} s ago"),
        Some(age) => format!("{age:.1} s ago"),
        None => "waiting".to_owned(),
    };
    for mut decision_age_text in &mut decision_age_texts {
        set_text_if_changed(&mut decision_age_text, &decision_age);
    }
    let full_bar_score = find_full_bar_score(score_trace);
    let mut ranked_rows: Vec<(Entity, f32)> = rows
        .iter()
        .filter_map(|row| {
            let (behavior_row, ..) = behavior_rows.get(row).ok()?;
            let rank = shown_decision
                .explanation(behavior_row.index)
                .map_or(-2.0, |explanation| explanation.score.unwrap_or(-1.0));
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
        let behavior = behaviors[index];
        let summary = BehaviorRowSummary {
            name: behavior.name,
            explanation: shown_decision.explanation(index),
            running_duration: shown_decision.running_duration(index),
            committed_tier: behavior
                .commit
                .is_committed()
                .then(|| behavior.commit.interrupt_tier()),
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
                let color = if summary.is_running() {
                    BLUE.bright
                } else if summary.is_skipped() {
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

fn find_full_bar_score(score_trace: Option<&ScoreTrace>) -> f32 {
    let highest_score = score_trace
        .into_iter()
        .flat_map(|score_trace| &score_trace.behavior_explanations)
        .filter_map(|explanation| explanation.score)
        .fold(0.0, f32::max);
    if highest_score > 0.0 {
        highest_score
    } else {
        1.0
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

/// The inspector's behavior section: one collapsed row per behavior of `definition`.
pub(super) fn behavior_section(definition: &'static BrainDefinition) -> impl Scene {
    let behavior_rows: Vec<_> = definition
        .behaviors
        .iter()
        .enumerate()
        .map(|(index, behavior)| behavior_row(index, behavior.considerations().len()))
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

/// A behavior row, collapsed at first, whose body lists its considerations.
fn behavior_row(index: usize, consideration_count: usize) -> impl Scene {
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
            Node {
                align_items: AlignItems::Center,
                column_gap: px(4),
                margin: UiRect::left(ROW_DETAIL_INDENT),
            }
            Children [
                @dim_mono_text(size::EXTRA_SMALL_FONT)
                ~{BehaviorRowText::RunningDuration}
                Node {
                    display: Display::None,
                }
                --
                @mono_text(size::EXTRA_SMALL_FONT)
                ~{BehaviorRowText::CommitBadge}
                Node {
                    display: Display::None,
                    padding: UiRect::horizontal(px(4)),
                    border: px(1),
                    border_radius: BorderRadius::all(px(3)),
                }
                BorderColor::all({ORANGE.dim})
            ]
            --
            @plain_text(size::EXTRA_SMALL_FONT)
            ~{BehaviorRowText::Note}
            Node {
                display: Display::None,
                margin: UiRect::left(ROW_DETAIL_INDENT),
            }
            --
            @behavior_row_body(index, consideration_count)
        ]
    }
}

/// The collapsible body of a behavior row: why it sat out, its considerations and its momentum.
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
            @dim_mono_text(size::EXTRA_SMALL_FONT)
            ~{BehaviorRowText::SkipReason}
            Node {
                display: Display::None,
            }
            --
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(4),
            }
            Children [ {consideration_rows} ]
            --
            {constant_score_note}
            --
            @dim_mono_text(size::EXTRA_SMALL_FONT)
            ~{BehaviorRowText::Momentum}
            Node {
                display: Display::None,
            }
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
        BehaviorRowText::Name => {
            let tone = if summary.is_running() {
                TextTone::Bright
            } else if summary.is_skipped() {
                TextTone::Dim
            } else {
                TextTone::Main
            };
            (summary.name.to_owned(), tone.color())
        }
        BehaviorRowText::Score => match summary.explanation {
            Some(BehaviorScoreExplanation {
                skipped: Some(reason),
                ..
            }) => (reason.short_label().to_owned(), ORANGE.bright),
            Some(_) => (format_trace_value(summary.score()), TextTone::Main.color()),
            None => ("-".to_owned(), TextTone::Main.color()),
        },
        BehaviorRowText::Note if summary.is_expanded => (String::new(), TextTone::Dim.color()),
        BehaviorRowText::Note => (
            summary
                .explanation
                .map(describe_weakest_consideration)
                .unwrap_or_default(),
            TextTone::Dim.color(),
        ),
        BehaviorRowText::SkipReason => (
            summary
                .explanation
                .and_then(|explanation| explanation.skipped)
                .map(|reason| format!("sat out: {}", reason.label()))
                .unwrap_or_default(),
            TextTone::Dim.color(),
        ),
        BehaviorRowText::Momentum => (
            summary
                .explanation
                .filter(|explanation| explanation.momentum > 1.0)
                .map(|explanation| format!("momentum x{:.2}", explanation.momentum))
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
        BehaviorRowText::CommitBadge => (
            summary
                .running_duration
                .and(summary.committed_tier)
                .map(|tier| format!("committed · tier {tier}"))
                .unwrap_or_default(),
            ORANGE.bright,
        ),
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

/// A score or input as the inspector shows it: `none` when missing, and `far` when out of reach,
/// which a reach fraction reports as `f32::MAX`.
pub(super) fn format_trace_value(value: Option<f32>) -> String {
    match value {
        None => "none".to_owned(),
        Some(value) if value >= f32::MAX => "far".to_owned(),
        Some(value) => format!("{value:.2}"),
    }
}
