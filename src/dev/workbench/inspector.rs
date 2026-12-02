use bevy::ecs::query::QueryData;
use bevy::feathers::constants::{icons, size};
use bevy::feathers::containers::{flex_spacer, pane, pane_body, pane_header};
use bevy::feathers::controls::{ButtonVariant, FeathersToolButton};
use bevy::feathers::display::{icon, label, label_dim};
use bevy::prelude::*;
use bevy::ui_widgets::Activate;

use super::behavior_list::behavior_section;
use super::colors::{ORANGE, RED, awareness_dot};
use super::hint_list::hint_section;
use super::selection::SelectedCharacter;
use super::widgets::{
    Meter, Readout, dim_mono_text, meter, mono_font, mono_text, on_workbench_control_clicked,
    readout, set_shown_if_changed, set_text_if_changed,
};
use crate::prelude::*;

const INSPECTOR_WIDTH: Val = Val::Px(300.0);

/// Width of the name column in the inspector's status lines.
const STATUS_NAME_WIDTH: Val = Val::Px(52.0);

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

/// Marks the parts of the inspector's status line that show this: its [`Readout`], and the
/// health [`Meter`] or the text saying how long a slot has held its behavior.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StatusLine {
    Health,
    Motion,
    Action,
}

/// The badge in a slot's status line that shows the interrupt tier of the committed behavior
/// holding the slot, hidden while the slot is empty or its behavior continuously scored.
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
        (CharacterNameData, &Brain, Has<Inspector>),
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
    if let Some((character_name, brain, false)) = selected_character {
        let behavior_count = brain.definition().behaviors.len();
        commands.spawn_scene(inspector_panel(
            dock,
            character_name.entity,
            character_name.display_name(),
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

/// Refreshes the inspector's status line: health, what each slot holds and for how long, and the
/// interrupt tier of a committed slot.
pub(super) fn refresh_inspector_status(
    virtual_time: Res<Time<Virtual>>,
    inspected_character: Single<(Entity, &Brain, &Health), With<Inspector>>,
    actions: ActionStatus,
    mut readouts: Query<(&StatusLine, &mut Readout)>,
    mut meters: Query<&mut Meter, With<StatusLine>>,
    mut age_texts: Query<(&StatusLine, &mut Text), Without<CommitBadge>>,
    mut commit_badges: Query<(&CommitBadge, &mut Text, &mut Node)>,
) {
    let (character, brain, health) = *inspected_character;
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
        StatusLine::Health => None,
        StatusLine::Motion => motion_line.as_ref(),
        StatusLine::Action => action_line.as_ref(),
    };
    for (&status_line, mut readout) in &mut readouts {
        let value = match status_line {
            StatusLine::Health => format!("{:.0} / {:.0}", health.hp, health.max_hp),
            StatusLine::Motion | StatusLine::Action => {
                slot_line(status_line).map_or_else(|| "-".to_owned(), |slot| slot.name.clone())
            }
        };
        readout.set_if_neq(Readout { value });
    }
    for mut meter in &mut meters {
        let fraction = health.hp / health.max_hp;
        meter.set_if_neq(Meter { fraction, ..*meter });
    }
    for (&status_line, mut age_text) in &mut age_texts {
        let age = slot_line(status_line).map_or("", |slot| &slot.age);
        set_text_if_changed(&mut age_text, age);
    }
    for (badge, mut badge_text, mut badge_node) in &mut commit_badges {
        let committed_tier = slot_line(badge.status_line).and_then(|slot| slot.committed_tier);
        if let Some(committed_tier) = committed_tier {
            set_text_if_changed(
                &mut badge_text,
                &format!("committed · tier {committed_tier}"),
            );
        }
        set_shown_if_changed(&mut badge_node, committed_tier.is_some());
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
    behavior_count: usize,
) -> impl Scene {
    let inspector_of = InspectorOf { character };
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
            @pane_body()
            Node {
                row_gap: px(8),
                padding: px(8),
            }
            Children [
                @status_readout("health", StatusLine::Health)
                Node {
                    column_gap: px(8),
                }
                Children [
                    @meter(RED.base)
                    ~{StatusLine::Health}
                    Node {
                        flex_grow: 1.0,
                        align_self: AlignSelf::Center,
                    }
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

fn status_readout(name: &'static str, status_line: StatusLine) -> impl Scene {
    bsn! {
        @readout(name, size::SMALL_FONT, STATUS_NAME_WIDTH)
        ~{status_line}
    }
}

/// A slot's readout with its [`CommitBadge`], and on the right how long the slot has held its
/// behavior.
fn slot_readout(name: &'static str, status_line: StatusLine) -> impl Scene {
    bsn! {
        @status_readout(name, status_line)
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
        Node {
            display: Display::None,
            margin: UiRect::left(px(4)),
            padding: UiRect::horizontal(px(4)),
            border: px(1),
            border_radius: BorderRadius::all(px(3)),
        }
        BorderColor::all({ORANGE.dim})
        TextColor({ORANGE.bright})
    }
}
