use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::feathers::constants::{icons, size};
use bevy::feathers::containers::{flex_spacer, pane, pane_body, pane_header};
use bevy::feathers::controls::{ButtonVariant, FeathersSlider, FeathersToolButton};
use bevy::feathers::display::{icon, label, label_dim};
use bevy::feathers::rounded_corners::RoundedCorners;
use bevy::prelude::*;
use bevy::ui_widgets::{
    Activate, ScrollArea, SliderPrecision, SliderRange, SliderValue, ValueChange,
};

use super::behavior_list::behavior_section;
use super::brain_controls::brain_controls;
use super::colors::RED;
use super::hint_list::hint_section;
use super::layers::{DebugLayer, LayerSettings};
use super::timeline::TimelineScrub;
use super::timeline_record::{RecordedDecision, TimelineRecord};
use super::widgets::{mono_font, on_workbench_control_clicked, row_name, text_button};
use crate::dev::sandbox::{
    SelectedCharacter, defeat_character, select_character, set_health, set_mana,
};
use crate::prelude::*;

const INSPECTOR_WIDTH: Val = Val::Px(300.0);

const ROW_NAME_WIDTH: Val = Val::Px(52.0);

/// Lowest health the health slider sets, so dragging it can't defeat the character by accident;
/// the Defeat button does that.
const LOWEST_SLIDER_HEALTH: f32 = 1.0;

/// The leading stops of a feathers slider's gradient, which draw its filled part.
const SLIDER_BAR_STOP_COUNT: usize = 2;

/// How long the workbench keeps showing an action after it ran, in seconds of game time, so that
/// a use as short as a bite doesn't flicker past: the inspector its last decision, and a tag the
/// action's wheel.
pub(super) const ACTION_LINGER_SECONDS: f32 = 0.3;

/// Where the workbench docks the inspector, along its right edge.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct InspectorDock;

/// Links the inspector panel to the character it shows.
#[derive(Component, Clone, Copy, Debug)]
#[relationship(relationship_target = Inspector)]
pub(super) struct InspectorOf {
    pub(super) character: Entity,
}

/// The inspector panel showing this character's brain, while it is selected and the workbench
/// open. Only the selected character has one, so at most one character is inspected at a time.
#[derive(Component, Debug)]
#[relationship_target(relationship = InspectorOf, linked_spawn)]
pub(super) struct Inspector(Entity);

/// Marks a [`ScoreTrace`] the workbench added, so it removes only its own.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct TracedForWorkbench;

/// What the workbench reads to name a character; see [`CharacterNameDataItem::display_name`].
#[derive(QueryData)]
pub(super) struct CharacterNameData {
    entity: Entity,
    is_player: Has<Player>,
    enemy_kind: Option<&'static EnemyKind>,
    name: Option<&'static Name>,
}

impl CharacterNameDataItem<'_, '_> {
    /// "Player", the enemy kind, the character's [`Name`], or failing those its entity id.
    pub(super) fn display_name(&self) -> String {
        if self.is_player {
            return "Player".to_owned();
        }
        match (self.enemy_kind, self.name) {
            (Some(enemy_kind), _) => enemy_kind.to_string(),
            (None, Some(name)) => name.to_string(),
            (None, None) => format!("#{}", self.entity),
        }
    }
}

/// The inspected character's live, recorded and scrubbed decisions. Systems that read it skip
/// while no character is inspected.
#[derive(SystemParam)]
pub(super) struct InspectorDecisions<'w, 's> {
    inspected_character:
        Single<'w, 's, (&'static Brain, Option<&'static ScoreTrace>), With<Inspector>>,
    timelines: Query<'w, 's, (&'static TimelineRecord, Option<&'static TimelineScrub>)>,
    virtual_time: Res<'w, Time<Virtual>>,
}

impl InspectorDecisions<'_, '_> {
    /// The decision the timeline is scrubbed to, else one in which an action ran within
    /// [`ACTION_LINGER_SECONDS`], else the last.
    pub(super) fn shown(&self) -> ShownDecision<'_> {
        let (brain, live_score_trace) = *self.inspected_character;
        let now = self.virtual_time.elapsed_secs();
        let scrubbed_decision = self
            .timelines
            .iter()
            .find_map(|(timeline_record, scrub)| timeline_record.find_decision_at(scrub?.time));
        let action_decision = self.timelines.iter().find_map(|(timeline_record, _)| {
            timeline_record
                .find_last_action_decision(brain.definition(), now - ACTION_LINGER_SECONDS)
        });
        ShownDecision {
            brain,
            live_score_trace,
            recorded_decision: scrubbed_decision.or(action_decision),
            is_scrubbed: scrubbed_decision.is_some(),
            now,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ShownDecision<'a> {
    brain: &'a Brain,
    live_score_trace: Option<&'a ScoreTrace>,
    recorded_decision: Option<&'a RecordedDecision>,
    is_scrubbed: bool,
    now: f32,
}

impl<'a> ShownDecision<'a> {
    pub(super) fn brain(self) -> &'a Brain {
        self.brain
    }

    pub(super) fn is_scrubbed(self) -> bool {
        self.is_scrubbed
    }

    pub(super) fn score_trace(self) -> Option<&'a ScoreTrace> {
        self.recorded_decision
            .map(|decision| &decision.score_trace)
            .or(self.live_score_trace)
    }

    /// `None` before the brain first decides.
    pub(super) fn age(self) -> Option<f32> {
        self.score_trace()
            .filter(|score_trace| !score_trace.behavior_explanations.is_empty())
            .map(|score_trace| self.now - score_trace.decided_at)
    }

    pub(super) fn explanation(self, index: usize) -> Option<&'a BehaviorScoreExplanation> {
        self.score_trace()
            .and_then(|score_trace| score_trace.behavior_explanations.get(index))
    }

    /// How long behavior `index` had run at the decision; `None` unless it was running.
    pub(super) fn running_duration(self, index: usize) -> Option<f32> {
        let name = self.brain.definition().behaviors.get(index)?.name;
        match self.recorded_decision {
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

/// An inspector slider that shows the inspected character's health or mana, and sets it when
/// dragged.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CharacterSlider {
    Health,
    Mana,
}

impl CharacterSlider {
    fn name(self) -> &'static str {
        match self {
            Self::Health => "health",
            Self::Mana => "mana",
        }
    }

    fn lowest_value(self) -> f32 {
        match self {
            Self::Health => LOWEST_SLIDER_HEALTH,
            Self::Mana => 0.0,
        }
    }
}

/// Shows the inspector for the selected character, replacing the one of a character no longer
/// selected.
pub(super) fn match_inspector_to_selection(
    mut commands: Commands,
    docks: Query<Entity, With<InspectorDock>>,
    selected_characters: Query<
        (
            CharacterNameData,
            &Brain,
            Has<Mana>,
            Has<Enemy>,
            Has<Inspector>,
        ),
        With<SelectedCharacter>,
    >,
    inspectors: Query<(Entity, &InspectorOf)>,
) {
    let Some(dock) = docks.iter().next() else {
        return;
    };
    let selected_character = selected_characters.iter().next();
    for (inspector, inspector_of) in &inspectors {
        if selected_character
            .as_ref()
            .is_none_or(|(character_name, ..)| character_name.entity != inspector_of.character)
        {
            commands.entity(inspector).despawn();
        }
    }
    if let Some((character_name, brain, has_mana, is_enemy, false)) = selected_character {
        commands.spawn_scene(inspector_panel(
            dock,
            character_name.entity,
            character_name.display_name(),
            has_mana,
            is_enemy,
            brain.definition(),
        ));
    }
}

/// Keeps a [`ScoreTrace`] on the characters whose last decision the workbench shows: the inspected
/// one, and every character while the Ranges layer is shown.
pub(super) fn match_score_traces_to_workbench(
    mut commands: Commands,
    layer_settings: Res<LayerSettings>,
    characters: Query<
        (
            Entity,
            Has<Inspector>,
            Has<ScoreTrace>,
            Has<TracedForWorkbench>,
        ),
        With<Brain>,
    >,
) {
    let shows_ranges = layer_settings.shows(DebugLayer::Ranges);
    for (character, is_inspected, has_score_trace, is_traced_for_workbench) in &characters {
        let needs_score_trace = is_inspected || shows_ranges;
        if needs_score_trace && !has_score_trace {
            commands
                .entity(character)
                .insert((ScoreTrace::default(), TracedForWorkbench));
        } else if !needs_score_trace && is_traced_for_workbench {
            commands
                .entity(character)
                .remove::<(ScoreTrace, TracedForWorkbench)>();
        }
    }
}

/// Paints the filled part of the health slider red, over the theme color feathers gives it again
/// whenever the slider is hovered, pressed or moved.
pub(super) fn color_health_slider_bars(
    mut character_sliders: Query<
        (&CharacterSlider, &mut BackgroundGradient),
        Changed<BackgroundGradient>,
    >,
) {
    let bar_color = RED.base;
    for (&character_slider, mut gradient) in &mut character_sliders {
        if character_slider != CharacterSlider::Health {
            continue;
        }
        let [Gradient::Linear(linear_gradient)] = &gradient.0[..] else {
            continue;
        };
        let bar_stops = &linear_gradient.stops[..SLIDER_BAR_STOP_COUNT];
        if bar_stops.iter().all(|stop| stop.color == bar_color) {
            continue;
        }
        if let [Gradient::Linear(linear_gradient)] = &mut gradient.0[..] {
            for stop in &mut linear_gradient.stops[..SLIDER_BAR_STOP_COUNT] {
                stop.color = bar_color;
            }
        }
    }
}

/// Sets the inspector's [`CharacterSlider`]s to the inspected character's health and mana.
pub(super) fn match_character_sliders_to_inspected_character(
    mut commands: Commands,
    inspected_character: Single<(&Health, Option<&Mana>), With<Inspector>>,
    character_sliders: Query<(Entity, &CharacterSlider, &SliderValue, &SliderRange)>,
) {
    let (health, mana) = *inspected_character;
    for (slider, &character_slider, value, range) in &character_sliders {
        let (current, max) = match character_slider {
            CharacterSlider::Health => (health.hp, health.max_hp),
            CharacterSlider::Mana => match mana {
                Some(mana) => (mana.current, mana.max),
                None => continue,
            },
        };
        let shown_range = SliderRange::new(character_slider.lowest_value(), max);
        if *range != shown_range {
            commands.entity(slider).try_insert(shown_range);
        }
        // Whole numbers, since the slider prints every decimal a value has.
        let shown_value = SliderValue(current.round());
        if *value != shown_value {
            commands.entity(slider).try_insert(shown_value);
        }
    }
}

fn on_character_slider_changed(
    value_change: On<ValueChange<f32>>,
    mut commands: Commands,
    character_sliders: Query<&CharacterSlider>,
    inspected_characters: Query<Entity, With<Inspector>>,
) {
    let Ok(&character_slider) = character_sliders.get(value_change.source) else {
        return;
    };
    commands
        .entity(value_change.source)
        .try_insert(SliderValue(value_change.value));
    for character in &inspected_characters {
        match character_slider {
            CharacterSlider::Health => {
                set_health(&mut commands, character, value_change.value, None);
            }
            CharacterSlider::Mana => set_mana(&mut commands, character, value_change.value, None),
        }
    }
}

fn on_defeat_pressed(
    _: On<Activate>,
    mut commands: Commands,
    inspected_characters: Query<(Entity, &Health), With<Inspector>>,
) {
    for (character, health) in &inspected_characters {
        defeat_character(&mut commands, character, health);
    }
}

fn on_close_inspector_pressed(_: On<Activate>, mut commands: Commands) {
    select_character(&mut commands, None);
}

fn inspector_panel(
    dock: Entity,
    character: Entity,
    title: String,
    has_mana: bool,
    is_enemy: bool,
    brain_definition: &'static BrainDefinition,
) -> impl Scene {
    let inspector_of = InspectorOf { character };
    let mana_slider = has_mana.then(|| bsn_list! { @character_slider(CharacterSlider::Mana) });
    // Only enemies end on defeat; a villager at 0 health would stay dying forever.
    let defeat_button = is_enemy.then(|| {
        bsn_list! {
            @text_button("Defeat", RoundedCorners::All)
            on(on_defeat_pressed)
        }
    });
    let entity_id = format!("#{character}");
    bsn! {
        @pane()
        ~{inspector_of}
        ChildOf(dock)
        Node {
            width: INSPECTOR_WIDTH,
            min_height: px(0),
        }
        Children [
            @pane_header()
            Children [
                @label(title)
                --
                @label_dim(entity_id)
                @mono_font(size::SMALL_FONT)
                --
                @flex_spacer()
                --
                @FeathersToolButton {
                    @caption: bsn_list! { @icon(icons::X) },
                    @variant: ButtonVariant::Plain,
                }
                on(on_close_inspector_pressed)
                on(on_workbench_control_clicked)
            ]
            --
            @brain_controls()
            --
            @pane_body()
            ScrollArea
            Node {
                padding: px(8),
                min_height: px(0),
                overflow: Overflow::scroll_y(),
            }
            Children [
                // Never shrinks, so a long inspector scrolls rather than squashing the rows that
                // clip their content.
                Node {
                    flex_direction: FlexDirection::Column,
                    flex_shrink: 0.0,
                    row_gap: px(8),
                }
                Children [
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: px(4),
                    }
                    Children [
                        @character_slider(CharacterSlider::Health)
                        Children [ {defeat_button} ]
                        --
                        {mana_slider}
                    ]
                    --
                    @behavior_section(brain_definition)
                    --
                    @hint_section()
                ]
            ]
        ]
    }
}

/// A [`CharacterSlider`] named on its left, whose value is rounded to whole numbers as it is
/// dragged.
fn character_slider(character_slider: CharacterSlider) -> impl Scene {
    bsn! {
        Node {
            align_items: AlignItems::Center,
            column_gap: px(4),
        }
        Children [
            @row_name(character_slider.name(), size::SMALL_FONT, ROW_NAME_WIDTH)
            --
            @FeathersSlider
            ~{character_slider}
            SliderPrecision(0)
            on(on_character_slider_changed)
            on(on_workbench_control_clicked)
        ]
    }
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
