use bevy::feathers::constants::{icons, size};
use bevy::feathers::containers::{flex_spacer, pane, pane_body, pane_header};
use bevy::feathers::controls::{ButtonVariant, FeathersToolButton};
use bevy::feathers::display::{icon, label, label_dim};
use bevy::prelude::*;
use bevy::ui_widgets::Activate;

use super::behavior_board::behavior_section;
use super::focus::SelectedEnemy;
use super::gizmos::{HEALTH, awareness_dot};
use super::hint_list::hint_section;
use super::widgets::{
    Meter, Readout, TextTone, meter, mono_font, mono_text, on_workbench_control_clicked, readout,
    set_text_if_changed,
};
use crate::prelude::*;

const INSPECTOR_WIDTH: Val = Val::Px(300.0);

/// Width of the name column in the inspector's status lines.
const STATUS_NAME_WIDTH: Val = Val::Px(52.0);

/// Where the workbench docks the inspector, along its right edge.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct InspectorDock;

/// Links the inspector panel to the enemy it shows.
#[derive(Component, Clone, Copy, Debug)]
#[relationship(relationship_target = Inspector)]
pub(super) struct InspectorOf {
    pub(super) enemy: Entity,
}

/// The inspector panel showing this enemy's brain, while it is selected and the workbench open.
/// Only the selected enemy has one, so at most one enemy is inspected at a time.
#[derive(Component, Debug)]
#[relationship_target(relationship = InspectorOf, linked_spawn)]
pub(super) struct Inspector(Entity);

/// Marks a [`ScoreTrace`] the inspector added, so it removes only its own.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct TracedForInspector;

/// Marks the parts of the inspector's status line that show this: its [`Readout`], and the
/// health [`Meter`] or the text saying how long a slot has held its behavior.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StatusLine {
    Health,
    Motion,
    Action,
}

/// Shows the inspector for the selected enemy, replacing the one of an enemy no longer selected.
pub(super) fn show_inspector_for_selected_enemy(
    mut commands: Commands,
    docks: Query<Entity, With<InspectorDock>>,
    selected_enemies: Query<(Entity, &EnemyKind, &Brain, Has<Inspector>), With<SelectedEnemy>>,
    inspectors: Query<(Entity, &InspectorOf)>,
) {
    let Some(dock) = docks.iter().next() else {
        return;
    };
    let selected_enemy = selected_enemies.iter().next();
    for (inspector, inspector_of) in &inspectors {
        if selected_enemy.is_none_or(|(enemy, ..)| enemy != inspector_of.enemy) {
            commands.entity(inspector).despawn();
        }
    }
    if let Some((enemy, &kind, brain, false)) = selected_enemy {
        let behavior_count = brain.definition().behaviors.len();
        commands.spawn_scene(inspector_panel(dock, enemy, kind, behavior_count));
    }
}

/// Keeps a [`ScoreTrace`] on the inspected enemy only, since only the inspector shows one.
pub(super) fn trace_inspected_enemy_scores(
    mut commands: Commands,
    traced_enemies: Query<Entity, (With<TracedForInspector>, Without<Inspector>)>,
    untraced_enemies: Query<Entity, (With<Inspector>, Without<ScoreTrace>)>,
) {
    for enemy in &traced_enemies {
        commands
            .entity(enemy)
            .remove::<(ScoreTrace, TracedForInspector)>();
    }
    for enemy in &untraced_enemies {
        commands
            .entity(enemy)
            .insert((ScoreTrace::default(), TracedForInspector));
    }
}

/// Refreshes the inspector's status line: health, and what each slot holds and for how long.
pub(super) fn show_inspected_enemy_status(
    virtual_time: Res<Time<Virtual>>,
    inspected_enemy: Single<(Entity, &Brain, &Health), With<Inspector>>,
    actions: ActionStatus,
    mut readouts: Query<(&StatusLine, &mut Readout)>,
    mut meters: Query<&mut Meter, With<StatusLine>>,
    mut age_texts: Query<(&StatusLine, &mut Text)>,
) {
    let (enemy, brain, health) = *inspected_enemy;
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
        if let Some(motion) = behavior.motion {
            motion_line = Some((motion.name().to_owned(), age.clone()));
        }
        if let Some(action) = behavior.action {
            let action_name = match action.key() {
                Some(action_key) if actions.is_using(enemy, action_key) => {
                    format!("{action_key} (in use)")
                }
                Some(action_key) => action_key.to_string(),
                None => "Idle".to_owned(),
            };
            action_line = Some((action_name, age));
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
                slot_line(status_line).map_or_else(|| "-".to_owned(), |(value, _)| value.clone())
            }
        };
        readout.set_if_neq(Readout { value });
    }
    for mut meter in &mut meters {
        let fraction = health.hp / health.max_hp;
        meter.set_if_neq(Meter { fraction, ..*meter });
    }
    for (&status_line, mut age_text) in &mut age_texts {
        let age = slot_line(status_line).map_or("", |(_, age)| age);
        set_text_if_changed(&mut age_text, age);
    }
}

fn on_close_inspector_pressed(
    _: On<Activate>,
    mut commands: Commands,
    selected_enemies: Query<Entity, With<SelectedEnemy>>,
) {
    for enemy in &selected_enemies {
        commands.entity(enemy).remove::<SelectedEnemy>();
    }
}

fn inspector_panel(
    dock: Entity,
    enemy: Entity,
    kind: EnemyKind,
    behavior_count: usize,
) -> impl Scene {
    let inspector_of = InspectorOf { enemy };
    let title = kind.to_string();
    let entity_name = format!("#{enemy}");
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
                @awareness_dot(enemy)
                --
                @label(title)
                --
                @label_dim(entity_name)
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
                    @meter(HEALTH.base)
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

/// A slot's readout, with how long the slot has held its behavior on the right.
fn slot_readout(name: &'static str, status_line: StatusLine) -> impl Scene {
    bsn! {
        @status_readout(name, status_line)
        Children [
            @flex_spacer()
            --
            @mono_text(size::EXTRA_SMALL_FONT)
            ~{status_line}
            TextColor({TextTone::Dim.color()})
        ]
    }
}
