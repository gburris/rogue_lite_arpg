use bevy::ecs::query::QueryData;
use bevy::feathers::constants::{icons, size};
use bevy::feathers::containers::{flex_spacer, pane, pane_body, pane_header};
use bevy::feathers::controls::{ButtonVariant, FeathersSlider, FeathersToolButton};
use bevy::feathers::display::{icon, label, label_dim};
use bevy::feathers::rounded_corners::RoundedCorners;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, SliderPrecision, SliderRange, SliderValue, ValueChange};

use super::behavior_list::behavior_section;
use super::brain_controls::brain_controls;
use super::colors::{ORANGE, awareness_dot};
use super::hint_list::hint_section;
use super::selection::SelectedCharacter;
use super::widgets::{
    Readout, dim_label, dim_mono_text, mono_font, mono_text, on_workbench_control_clicked, readout,
    set_text_if_changed, text_button,
};
use crate::dev::sandbox::{defeat_character, set_health, set_mana};
use crate::prelude::*;

const INSPECTOR_WIDTH: Val = Val::Px(300.0);

/// Width of the name column in the inspector's slider and status rows.
const ROW_NAME_WIDTH: Val = Val::Px(52.0);

/// Lowest health the health slider sets. Health set to 0 skips defeat and leaves a character that
/// can't die; the Defeat button defeats it instead.
const LOWEST_SLIDER_HEALTH: f32 = 1.0;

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

/// Marks a [`ScoreTrace`] the inspector added, so it removes only its own.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct TracedForInspector;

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

/// Marks the parts of a slot's status line in the inspector: its [`Readout`], and the text saying
/// how long the slot has held its behavior.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StatusLine {
    Motion,
    Action,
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

/// The badge in a slot's status line that shows the interrupt tier of the committed behavior
/// holding the slot, hidden while the slot is empty or its behavior continuously scored. It keeps
/// its space while hidden, so the status line doesn't shift as committed behaviors start and end.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct CommitBadge {
    status_line: StatusLine,
}

/// What a slot's status line shows of the behavior holding it.
#[derive(Clone, Debug)]
struct SlotSummary {
    name: String,
    age: String,
    committed_tier: Option<u8>,
}

/// Shows the inspector for the selected character, replacing the one of a character no longer
/// selected.
pub(super) fn match_inspector_to_selection(
    mut commands: Commands,
    docks: Query<Entity, With<InspectorDock>>,
    selected_characters: Query<
        (CharacterNameData, &Brain, Has<Mana>, Has<Inspector>),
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
    if let Some((character_name, brain, has_mana, false)) = selected_character {
        let behavior_count = brain.definition().behaviors.len();
        commands.spawn_scene(inspector_panel(
            dock,
            character_name.entity,
            character_name.display_name(),
            has_mana,
            behavior_count,
        ));
    }
}

/// Keeps a [`ScoreTrace`] on the inspected character only, since only the inspector shows one.
pub(super) fn match_score_trace_to_inspector(
    mut commands: Commands,
    traced_characters: Query<Entity, (With<TracedForInspector>, Without<Inspector>)>,
    untraced_characters: Query<Entity, (With<Inspector>, Without<ScoreTrace>)>,
) {
    for character in &traced_characters {
        commands
            .entity(character)
            .remove::<(ScoreTrace, TracedForInspector)>();
    }
    for character in &untraced_characters {
        commands
            .entity(character)
            .insert((ScoreTrace::default(), TracedForInspector));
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

/// Refreshes the inspector's status lines: what each slot holds and for how long, and the
/// interrupt tier of a committed slot.
pub(super) fn refresh_inspector_status(
    virtual_time: Res<Time<Virtual>>,
    inspected_character: Single<(Entity, &Brain), With<Inspector>>,
    actions: ActionStatus,
    mut readouts: Query<(&StatusLine, &mut Readout)>,
    mut age_texts: Query<(&StatusLine, &mut Text), Without<CommitBadge>>,
    mut commit_badges: Query<(&CommitBadge, &mut Text, &mut Visibility)>,
) {
    let (character, brain) = *inspected_character;
    let now = virtual_time.elapsed_secs();
    let mut motion_line = None;
    let mut action_line = None;
    for (behavior_name, started_at) in brain.running_behavior_starts() {
        let Some(behavior) = brain
            .definition()
            .behaviors
            .iter()
            .find(|behavior| behavior.name == behavior_name)
        else {
            continue;
        };
        let age = format!("{:.1} s", now - started_at);
        let committed_tier = behavior
            .commit
            .is_committed()
            .then(|| behavior.commit.interrupt_tier());
        if let Some(motion) = behavior.motion {
            motion_line = Some(SlotSummary {
                name: motion.name().to_owned(),
                age: age.clone(),
                committed_tier,
            });
        }
        if let Some(action) = behavior.action {
            let action_name = match action.key() {
                Some(action_key) if actions.is_using(character, action_key) => {
                    format!("{action_key} (in use)")
                }
                Some(action_key) => action_key.to_string(),
                None => "Idle".to_owned(),
            };
            action_line = Some(SlotSummary {
                name: action_name,
                age,
                committed_tier,
            });
        }
    }
    let slot_line = |status_line: StatusLine| match status_line {
        StatusLine::Motion => motion_line.as_ref(),
        StatusLine::Action => action_line.as_ref(),
    };
    for (&status_line, mut readout) in &mut readouts {
        let value = slot_line(status_line).map_or_else(|| "-".to_owned(), |slot| slot.name.clone());
        readout.set_if_neq(Readout { value });
    }
    for (&status_line, mut age_text) in &mut age_texts {
        let age = slot_line(status_line).map_or("", |slot| &slot.age);
        set_text_if_changed(&mut age_text, age);
    }
    for (badge, mut badge_text, mut badge_visibility) in &mut commit_badges {
        let committed_tier = slot_line(badge.status_line).and_then(|slot| slot.committed_tier);
        if let Some(committed_tier) = committed_tier {
            set_text_if_changed(
                &mut badge_text,
                &format!("committed · tier {committed_tier}"),
            );
        }
        badge_visibility.set_if_neq(if committed_tier.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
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

fn on_close_inspector_pressed(
    _: On<Activate>,
    mut commands: Commands,
    selected_characters: Query<Entity, With<SelectedCharacter>>,
) {
    for character in &selected_characters {
        commands.entity(character).remove::<SelectedCharacter>();
    }
}

fn inspector_panel(
    dock: Entity,
    character: Entity,
    title: String,
    has_mana: bool,
    behavior_count: usize,
) -> impl Scene {
    let inspector_of = InspectorOf { character };
    let mana_slider = has_mana.then(|| bsn_list! { @character_slider(CharacterSlider::Mana) });
    let entity_id = format!("#{character}");
    bsn! {
        @pane()
        ~{inspector_of}
        ChildOf(dock)
        Node {
            width: INSPECTOR_WIDTH,
        }
        Children [
            @pane_header()
            Children [
                @awareness_dot(character)
                --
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
            Node {
                row_gap: px(8),
                padding: px(8),
            }
            Children [
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(4),
                }
                Children [
                    @character_slider(CharacterSlider::Health)
                    Children [
                        @text_button("Defeat", RoundedCorners::All)
                        on(on_defeat_pressed)
                    ]
                    --
                    {mana_slider}
                ]
                --
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(2),
                }
                Children [
                    @slot_readout("motion", StatusLine::Motion)
                    --
                    @slot_readout("action", StatusLine::Action)
                ]
                --
                @behavior_section(behavior_count)
                --
                @hint_section()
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
            @dim_label(character_slider.name(), size::SMALL_FONT)
            Node {
                min_width: ROW_NAME_WIDTH,
            }
            --
            @FeathersSlider
            ~{character_slider}
            SliderPrecision(0)
            on(on_character_slider_changed)
            on(on_workbench_control_clicked)
        ]
    }
}

/// A slot's readout with its [`CommitBadge`], and on the right how long the slot has held its
/// behavior.
fn slot_readout(name: &'static str, status_line: StatusLine) -> impl Scene {
    bsn! {
        @readout(name, size::SMALL_FONT, ROW_NAME_WIDTH)
        ~{status_line}
        Children [
            @commit_badge(status_line)
            --
            @flex_spacer()
            --
            @dim_mono_text(size::EXTRA_SMALL_FONT)
            ~{status_line}
        ]
    }
}

fn commit_badge(status_line: StatusLine) -> impl Scene {
    bsn! {
        @mono_text(size::EXTRA_SMALL_FONT)
        ~{CommitBadge { status_line }}
        Visibility::Hidden
        Node {
            margin: UiRect::left(px(4)),
            padding: UiRect::horizontal(px(4)),
            border: px(1),
            border_radius: BorderRadius::all(px(3)),
        }
        BorderColor::all({ORANGE.dim})
        TextColor({ORANGE.bright})
    }
}
