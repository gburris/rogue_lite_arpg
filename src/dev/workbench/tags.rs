use std::fmt::Write as _;

use bevy::feathers::constants::{fonts, size};
use bevy::feathers::palette;
use bevy::feathers::rounded_corners::RoundedCorners;
use bevy::prelude::*;
use bevy::text::FontSourceTemplate;

use super::focus::EnemyFocus;
use super::gizmos::{FOCUS, read_awareness};
use super::widgets::CORNER_RADIUS;
use crate::prelude::*;

/// Height of a tag's bottom edge above its enemy's center, in world units.
const TAG_HEIGHT: f32 = 30.0;

const TAG_BACKGROUND_ALPHA: f32 = 0.95;

const AWARENESS_DOT_SIZE: f32 = 7.0;

/// Below the workbench's panels, so tags pass under them.
const TAG_Z_INDEX: i32 = i32::MAX - 100;

/// Above the other tags, so the focused enemy's score trace covers them.
const FOCUSED_TAG_Z_INDEX: i32 = TAG_Z_INDEX + 1;

/// The least room a tag keeps from the window's edges, in logical pixels.
const TAG_WINDOW_MARGIN: f32 = 4.0;

/// Pads the action line, since layout drops trailing ordinary spaces.
const NO_BREAK_SPACE: char = '\u{a0}';

/// Columns a consideration line is indented past its behavior line in the score trace.
const CONSIDERATION_INDENT: usize = 2;

/// Links a tag to the enemy it floats above.
#[derive(Component, Clone, Copy, Debug)]
#[relationship(relationship_target = EnemyTag)]
pub(super) struct EnemyTagOf {
    enemy: Entity,
}

/// The screen-space tag that floats above an enemy while the Tags layer is shown: a one-line
/// summary, and the score trace while the enemy has the focus.
#[derive(Component, Debug)]
#[relationship_target(relationship = EnemyTagOf, linked_spawn)]
pub(super) struct EnemyTag(Entity);

/// The dot on a tag in the color of its enemy's awareness.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct AwarenessDot;

/// The part of a tag's summary line that a text span shows.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SummarySpan {
    Motion,
    Action,
    Distance,
    DistanceUnit,
}

/// The text of a tag's score trace, shown only on the focused enemy's tag.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct ScoreTraceText;

/// One colored run of a tag's score trace.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct ScoreTraceSpan;

/// Marks a [`ScoreTrace`] the tags added to the focused enemy, so they remove only their own.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct TracedForTag;

/// How strongly a piece of tag text stands out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextTone {
    Dim,
    Main,
    Bright,
}

impl TextTone {
    fn color(self) -> Color {
        match self {
            Self::Dim => palette::LIGHT_GRAY_2,
            Self::Main => palette::LIGHT_GRAY_1,
            Self::Bright => palette::WHITE,
        }
    }
}

/// What an enemy's action slot holds, as its tag shows it.
#[derive(Clone, Copy, Debug)]
enum HeldAction {
    Empty,
    Idle,
    Use { action_key: ActionKey },
}

/// What a tag's summary line says about its enemy.
#[derive(Clone, Copy, Debug)]
struct TagSummary {
    activity: &'static str,
    held_action: HeldAction,
    is_using_action: bool,
    action_name_width: usize,
    target_distance: Option<f32>,
}

/// One run of score trace text in a single tone.
#[derive(Clone, Debug)]
struct TraceSegment {
    text: String,
    tone: TextTone,
}

/// Keeps a [`ScoreTrace`] on the focused enemy only, since only its tag shows one.
pub(super) fn trace_focused_enemy_scores(
    mut commands: Commands,
    focus: EnemyFocus,
    traced_enemies: Query<Entity, With<TracedForTag>>,
    untraced_enemies: Query<(), (With<Enemy>, Without<ScoreTrace>)>,
) {
    let focused_enemy = focus.focused_enemy();
    for enemy in &traced_enemies {
        if Some(enemy) != focused_enemy {
            commands
                .entity(enemy)
                .remove::<(ScoreTrace, TracedForTag)>();
        }
    }
    if let Some(enemy) = focused_enemy
        && untraced_enemies.contains(enemy)
    {
        commands
            .entity(enemy)
            .insert((ScoreTrace::default(), TracedForTag));
    }
}

/// Spawns a tag for each enemy that has none.
pub(super) fn spawn_enemy_tags(
    mut commands: Commands,
    enemies: Query<Entity, (With<Enemy>, Without<EnemyTag>)>,
) {
    for enemy in &enemies {
        commands.spawn_scene(enemy_tag(enemy));
    }
}

/// Refreshes each tag's awareness dot and summary, and gives the focused enemy's tag its score
/// trace, rebuilt when the enemy decides again.
pub(super) fn refresh_enemy_tags(
    mut commands: Commands,
    mut tags: Query<(Entity, &EnemyTagOf, &mut BorderColor, &mut GlobalZIndex)>,
    enemies: Query<(&Brain, Option<&RunningMotion>, Option<Ref<ScoreTrace>>)>,
    wander_progress: Query<&WanderProgress>,
    known_targets: KnownTargets,
    actions: ActionStatus,
    focus: EnemyFocus,
    tag_parts: Query<&Children>,
    mut awareness_dots: Query<&mut BackgroundColor, With<AwarenessDot>>,
    mut summary_spans: Query<(&SummarySpan, &mut TextSpan, &mut TextColor)>,
    trace_texts: Query<&TextFont, With<ScoreTraceText>>,
    mut trace_spans: Query<
        (&mut TextSpan, &mut TextColor),
        (With<ScoreTraceSpan>, Without<SummarySpan>),
    >,
    mut text_buffer: Local<String>,
    mut action_name_buffer: Local<String>,
) {
    let focused_enemy = focus.focused_enemy();
    for (tag, tag_of, mut border_color, mut z_index) in &mut tags {
        let enemy = tag_of.enemy;
        let Ok((brain, running_motion, score_trace)) = enemies.get(enemy) else {
            continue;
        };
        let is_focused = focused_enemy == Some(enemy);
        let border = if is_focused {
            FOCUS.base
        } else {
            palette::WARM_GRAY_1
        };
        border_color.set_if_neq(BorderColor::all(border));
        let tag_z_index = if is_focused {
            FOCUSED_TAG_Z_INDEX
        } else {
            TAG_Z_INDEX
        };
        z_index.set_if_neq(GlobalZIndex(tag_z_index));
        let wander = running_motion
            .and_then(|running_motion| wander_progress.get(running_motion.get()).ok());
        let held_action = match brain.action() {
            None => HeldAction::Empty,
            Some(action) => action
                .key()
                .map_or(HeldAction::Idle, |action_key| HeldAction::Use {
                    action_key,
                }),
        };
        let summary = TagSummary {
            activity: describe_activity(brain, wander),
            held_action,
            is_using_action: match held_action {
                HeldAction::Use { action_key } => actions.is_using(enemy, action_key),
                HeldAction::Empty | HeldAction::Idle => false,
            },
            action_name_width: measure_longest_action_name(brain, &mut action_name_buffer),
            target_distance: known_targets.target(enemy).map(|target| target.distance()),
        };
        let awareness_color = read_awareness(enemy, &known_targets).color().bright;
        let shown_trace = score_trace.as_ref().filter(|_| is_focused);
        let mut has_trace_text = false;
        for part in tag_parts.iter_descendants(tag) {
            if let Ok(mut awareness_dot) = awareness_dots.get_mut(part) {
                awareness_dot.set_if_neq(BackgroundColor(awareness_color));
            } else if let Ok((&summary_span, mut text_span, mut text_color)) =
                summary_spans.get_mut(part)
            {
                text_buffer.clear();
                let tone = write_summary_part(&mut text_buffer, summary_span, summary);
                show_span(&mut text_span, &mut text_color, &text_buffer, tone);
            } else if let Ok(trace_font) = trace_texts.get(part) {
                let Some(score_trace) = shown_trace else {
                    commands.entity(part).despawn();
                    continue;
                };
                has_trace_text = true;
                let trace_spans_of_part = tag_parts.get(part).ok();
                if score_trace.is_changed() || trace_spans_of_part.is_none() {
                    let segments = describe_score_trace(brain, score_trace);
                    show_score_trace(
                        &mut commands,
                        part,
                        trace_font,
                        trace_spans_of_part,
                        &mut trace_spans,
                        &segments,
                    );
                }
            }
        }
        if shown_trace.is_some() && !has_trace_text {
            commands.spawn_scene(score_trace_text(tag));
        }
    }
}

/// Moves each tag to just above its enemy on screen, after the camera has moved this frame, and
/// keeps it inside the window.
pub(super) fn place_tags_above_enemies(
    camera: Single<(&Camera, &GlobalTransform), With<Camera2d>>,
    enemies: Query<&GlobalTransform, With<Enemy>>,
    mut tags: Query<(
        &EnemyTagOf,
        &ComputedNode,
        &mut UiTransform,
        &mut Visibility,
    )>,
) {
    let (camera, camera_transform) = *camera;
    let Some(viewport_size) = camera.logical_viewport_size() else {
        return;
    };
    for (tag_of, computed_node, mut ui_transform, mut visibility) in &mut tags {
        let anchor = enemies.get(tag_of.enemy).ok().and_then(|enemy_transform| {
            let head = enemy_transform.translation() + Vec3::Y * TAG_HEIGHT;
            camera.world_to_viewport(camera_transform, head).ok()
        });
        let size = computed_node.size() * computed_node.inverse_scale_factor();
        let Some(anchor) = anchor.filter(|_| size.x > 0.0) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let highest_top_left = viewport_size - size - TAG_WINDOW_MARGIN;
        let top_left = (anchor - Vec2::new(size.x / 2.0, size.y))
            .min(highest_top_left)
            .max(Vec2::splat(TAG_WINDOW_MARGIN))
            .round();
        let translation = Val2::px(top_left.x, top_left.y);
        if ui_transform.translation != translation {
            ui_transform.translation = translation;
        }
        visibility.set_if_neq(Visibility::Inherited);
    }
}

/// Removes the tags, and the score traces they added, once the Tags layer is hidden.
pub(super) fn despawn_enemy_tags(
    mut commands: Commands,
    tags: Query<Entity, With<EnemyTagOf>>,
    traced_enemies: Query<Entity, With<TracedForTag>>,
) {
    for tag in &tags {
        commands.entity(tag).despawn();
    }
    for enemy in &traced_enemies {
        commands
            .entity(enemy)
            .remove::<(ScoreTrace, TracedForTag)>();
    }
}

fn enemy_tag(enemy: Entity) -> impl Scene {
    let tag_of = EnemyTagOf { enemy };
    bsn! {
        ~{tag_of}
        DespawnOnExit::<AppState>(AppState::Playing)
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            top: px(0),
            flex_direction: FlexDirection::Column,
            row_gap: px(3),
            padding: UiRect::axes(px(6), px(3)),
            border: px(1),
            border_radius: {RoundedCorners::All.to_border_radius(CORNER_RADIUS)},
        }
        BackgroundColor({palette::GRAY_0.with_alpha(TAG_BACKGROUND_ALPHA)})
        BorderColor::all(palette::WARM_GRAY_1)
        UiTransform
        Visibility::Hidden
        Pickable::IGNORE
        GlobalZIndex(TAG_Z_INDEX)
        Children [
            Node {
                align_items: AlignItems::Center,
                column_gap: px(5),
            }
            Pickable::IGNORE
            Children [
                AwarenessDot
                Node {
                    width: px(AWARENESS_DOT_SIZE),
                    height: px(AWARENESS_DOT_SIZE),
                    border_radius: BorderRadius::MAX,
                }
                BackgroundColor(palette::LIGHT_GRAY_2)
                Pickable::IGNORE
                --
                Node {
                    flex_direction: FlexDirection::Column,
                }
                Pickable::IGNORE
                Children [
                    @summary_text()
                    Children [ @summary_span(SummarySpan::Motion, fonts::MONO) ]
                    --
                    @summary_text()
                    Children [ @summary_span(SummarySpan::Action, fonts::MONO) ]
                ]
                --
                @summary_text()
                Node {
                    margin: UiRect::left(px(4)),
                }
                Children [
                    @summary_span(SummarySpan::Distance, fonts::MONO)
                    --
                    @summary_span(SummarySpan::DistanceUnit, fonts::REGULAR)
                ]
            ]
        ]
    }
}

fn score_trace_text(tag: Entity) -> impl Scene {
    bsn! {
        ScoreTraceText
        Text("")
        TextFont {
            font: FontSourceTemplate::Handle(fonts::MONO),
            font_size: size::EXTRA_SMALL_FONT,
        }
        Pickable::IGNORE
        ChildOf(tag)
    }
}

fn summary_text() -> impl Scene {
    bsn! {
        Text("")
        TextFont {
            font: FontSourceTemplate::Handle(fonts::MONO),
            font_size: size::SMALL_FONT,
        }
        Pickable::IGNORE
    }
}

fn summary_span(summary_span: SummarySpan, font: &'static str) -> impl Scene {
    bsn! {
        ~{summary_span}
        TextSpan("")
        TextFont {
            font: FontSourceTemplate::Handle(font),
            font_size: size::SMALL_FONT,
        }
        TextColor(palette::LIGHT_GRAY_1)
    }
}

/// Writes the text of `summary_span` into `text`, and returns its tone.
fn write_summary_part(
    text: &mut String,
    summary_span: SummarySpan,
    summary: TagSummary,
) -> TextTone {
    match summary_span {
        SummarySpan::Motion => {
            text.push_str(summary.activity);
            TextTone::Bright
        }
        SummarySpan::Action => {
            let tone = match summary.held_action {
                HeldAction::Empty | HeldAction::Idle => {
                    text.push('-');
                    TextTone::Dim
                }
                HeldAction::Use { action_key } => {
                    write_action_key_name(text, action_key);
                    if summary.is_using_action {
                        TextTone::Bright
                    } else {
                        TextTone::Main
                    }
                }
            };
            let padding = summary
                .action_name_width
                .saturating_sub(text.chars().count());
            text.extend(std::iter::repeat_n(NO_BREAK_SPACE, padding));
            tone
        }
        SummarySpan::Distance => {
            if let Some(distance) = summary.target_distance {
                let _ = write!(text, "{distance:.0}");
            }
            TextTone::Bright
        }
        SummarySpan::DistanceUnit => {
            if summary.target_distance.is_some() {
                text.push_str("px");
            }
            TextTone::Dim
        }
    }
}

/// The length of the longest action name among `brain`'s behaviors, measured by writing each
/// into `name_buffer`.
fn measure_longest_action_name(brain: &Brain, name_buffer: &mut String) -> usize {
    let mut longest = 0;
    for behavior in brain.definition().behaviors {
        if let Some(action) = behavior.action
            && let Some(action_key) = action.key()
        {
            name_buffer.clear();
            write_action_key_name(name_buffer, action_key);
            longest = longest.max(name_buffer.chars().count());
        }
    }
    longest
}

fn write_action_key_name(text: &mut String, action_key: ActionKey) {
    let _ = match action_key {
        ActionKey::Equipped(equipment_slot) => write!(text, "{equipment_slot:?}"),
        ActionKey::Ability(ability) => write!(text, "{ability:?}"),
    };
}

/// Sets a span's text and color, writing only what changed.
fn show_span(
    text_span: &mut Mut<TextSpan>,
    text_color: &mut Mut<TextColor>,
    text: &str,
    tone: TextTone,
) {
    if text_span.0 != text {
        text.clone_into(&mut text_span.0);
    }
    text_color.set_if_neq(TextColor(tone.color()));
}

/// One line per behavior from the last decision, the running ones marked and bright, with one
/// indented line per consideration of each scored behavior. Every score lines up in one column.
fn describe_score_trace(brain: &Brain, score_trace: &ScoreTrace) -> Vec<TraceSegment> {
    let behaviors = brain.definition().behaviors;
    let behavior_name_width = behaviors
        .iter()
        .map(|behavior| behavior.name.len())
        .max()
        .unwrap_or(0);
    let consideration_name_width = score_trace
        .behavior_explanations
        .iter()
        .flat_map(|explanation| &explanation.considerations)
        .map(|consideration| consideration.name.len() + CONSIDERATION_INDENT)
        .max()
        .unwrap_or(0);
    let name_width = behavior_name_width.max(consideration_name_width);
    let consideration_indent = " ".repeat(CONSIDERATION_INDENT);
    let mut segments = Vec::new();
    let mut push_segment = |text: String, tone: TextTone| {
        segments.push(TraceSegment { text, tone });
    };
    for (line, (behavior, explanation)) in behaviors
        .iter()
        .zip(&score_trace.behavior_explanations)
        .enumerate()
    {
        let line_break = if line == 0 {
            ""
        } else {
            "
"
        };
        let is_running = brain
            .running_behavior_starts()
            .any(|(name, _)| name == behavior.name);
        let marker = if is_running { ">" } else { " " };
        let name = format!("{line_break}{marker} {:<name_width$}", behavior.name);
        if let Some(reason) = explanation.skipped {
            push_segment(name, TextTone::Dim);
            push_segment(format!("  {}", reason.label()), TextTone::Dim);
            continue;
        }
        let tone = if is_running {
            TextTone::Bright
        } else {
            TextTone::Main
        };
        push_segment(name, tone);
        push_segment(
            format!(" {:>5}", format_trace_value(explanation.score)),
            tone,
        );
        if explanation.momentum > 1.0 {
            push_segment(format!(" x{:.2}", explanation.momentum), TextTone::Dim);
        }
        for consideration in &explanation.considerations {
            let indented_name = format!("{consideration_indent}{}", consideration.name);
            push_segment(
                format!(
                    "
  {indented_name:<name_width$} "
                ),
                TextTone::Dim,
            );
            push_segment(
                format!("{:>5}", format_trace_value(consideration.score)),
                TextTone::Main,
            );
            push_segment(
                format!(
                    "  {:?} {}",
                    consideration.input,
                    format_trace_value(consideration.raw)
                ),
                TextTone::Dim,
            );
        }
    }
    segments
}

/// A score or input as the trace shows it. A missing or reachless source reads as the largest
/// fraction.
fn format_trace_value(value: Option<f32>) -> String {
    match value {
        None => "none".to_owned(),
        Some(value) if value >= f32::MAX => "far".to_owned(),
        Some(value) => format!("{value:.2}"),
    }
}

/// Writes `segments` into the spans of `trace_text`, updating them in place while their count
/// matches and respawning them otherwise.
fn show_score_trace(
    commands: &mut Commands,
    trace_text: Entity,
    trace_font: &TextFont,
    trace_children: Option<&Children>,
    trace_spans: &mut Query<
        (&mut TextSpan, &mut TextColor),
        (With<ScoreTraceSpan>, Without<SummarySpan>),
    >,
    segments: &[TraceSegment],
) {
    let span_entities = trace_children.map_or(&[][..], |children| &children[..]);
    if span_entities.len() == segments.len() {
        for (&span_entity, segment) in span_entities.iter().zip(segments) {
            if let Ok((mut text_span, mut text_color)) = trace_spans.get_mut(span_entity) {
                show_span(&mut text_span, &mut text_color, &segment.text, segment.tone);
            }
        }
        return;
    }
    commands.entity(trace_text).despawn_related::<Children>();
    for segment in segments {
        commands.spawn((
            ScoreTraceSpan,
            TextSpan(segment.text.clone()),
            trace_font.clone(),
            TextColor(segment.tone.color()),
            ChildOf(trace_text),
        ));
    }
}

/// One word for what the enemy is doing: its motion, with a wanderer's walk or rest.
fn describe_activity(brain: &Brain, wander: Option<&WanderProgress>) -> &'static str {
    match brain.motion() {
        None => "Stopped",
        Some(MotionKey::Wander) => {
            if wander.is_some_and(WanderProgress::is_walking) {
                "Wander"
            } else {
                "Rest"
            }
        }
        Some(motion) => motion.name(),
    }
}
