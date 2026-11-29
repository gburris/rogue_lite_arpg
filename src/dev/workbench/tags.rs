use std::fmt::Write as _;

use bevy::prelude::*;
use bevy::sprite::Anchor;

use crate::prelude::*;

/// Marker on the floating [`Text2d`] above a debug-tracked enemy.
#[derive(Component, Default, Clone)]
pub(super) struct EnemyAiLabel;

/// Marker on enemies that already have a label child (and a [`ScoreTrace`]),
/// so spawn runs once.
#[derive(Component)]
pub(super) struct HasAiLabel;

/// Height of the floating label above the enemy's center, in world units.
const AI_LABEL_HEIGHT: f32 = 30.0;

/// Spawns one floating label per enemy while the Tags layer is shown,
/// and starts tracing its brain's scores.
pub(super) fn spawn_enemy_ai_labels(
    mut commands: Commands,
    enemies: Query<Entity, (With<Enemy>, Without<HasAiLabel>)>,
) {
    for enemy in &enemies {
        commands
            .entity(enemy)
            .insert((HasAiLabel, ScoreTrace::default()));
        commands.spawn_scene(bsn! {
            EnemyAiLabel
            Text2d("...")
            TextFont { font_size: FontSize::Px(12.0) }
            TextColor(Color::WHITE)
            // Grows upward, so a long score trace stays clear of the enemy.
            Anchor::BOTTOM_CENTER
            Transform::from_xyz(0.0, AI_LABEL_HEIGHT, {ZLayer::AboveSprite.z()})
            ChildOf(enemy)
        });
    }
}

/// Refreshes each label in plain words: the motion, the target distance
/// in world units, whether the enemy sees you and is attacking, and the score
/// trace of its last decision.
pub(super) fn update_enemy_ai_labels(
    enemies: Query<(&Brain, Option<&RunningMotion>, Option<&ScoreTrace>), With<Enemy>>,
    known_targets: KnownTargets,
    wander_progress: Query<&WanderProgress>,
    mut labels: Query<(&ChildOf, &mut Text2d), With<EnemyAiLabel>>,
    actions: ActionStatus,
) {
    for (parent, mut text) in &mut labels {
        let enemy = parent.parent();
        let Ok((brain, running_motion, score_trace)) = enemies.get(enemy) else {
            continue;
        };
        let wander = running_motion
            .and_then(|running_motion| wander_progress.get(running_motion.get()).ok());
        let attacking = actions.is_attacking(enemy);
        let mode = short_activity(brain, wander);
        if let Some(target) = known_targets.target(enemy) {
            let distance = target.distance();
            let sight = if target.is_in_sight() {
                "sees you"
            } else {
                "blocked"
            };
            text.0 = if attacking {
                format!("{mode}\ntarget {distance:.0}\n{sight}, attacking")
            } else {
                format!("{mode}\ntarget {distance:.0}\n{sight}")
            };
        } else if attacking {
            text.0 = format!("{mode}\nattacking");
        } else {
            text.0 = mode.to_string();
        }
        if let Some(score_trace) = score_trace {
            append_score_trace(&mut text.0, brain, score_trace);
        }
    }
}

/// Appends one line per behavior from the last decision's score trace.
fn append_score_trace(label: &mut String, brain: &Brain, score_trace: &ScoreTrace) {
    let format_value = |value: Option<f32>| {
        // A missing or reachless source reads as the largest fraction.
        value.map_or_else(
            || "none".to_string(),
            |value| {
                if value >= f32::MAX {
                    "far".to_string()
                } else {
                    format!("{value:.2}")
                }
            },
        )
    };
    for (behavior, explanation) in brain
        .definition()
        .behaviors
        .iter()
        .zip(&score_trace.behavior_explanations)
    {
        let _ = write!(
            label,
            "
{}",
            behavior.motion.map_or("-", |motion| motion.name())
        );
        if let Some(action) = behavior.action {
            let _ = write!(label, " + {action:?}");
        }
        if let Some(reason) = explanation.skipped {
            let _ = write!(label, ": {}", reason.label());
            continue;
        }
        let _ = write!(label, ": {}", format_value(explanation.score));
        if explanation.momentum > 1.0 {
            let _ = write!(label, " (x{:.2})", explanation.momentum);
        }
        for consideration in &explanation.considerations {
            let _ = write!(
                label,
                " | {} {} [{:?} = {}]",
                consideration.name,
                format_value(consideration.score),
                consideration.input,
                format_value(consideration.raw),
            );
        }
    }
}

/// Removes floating labels and score traces once the Tags layer is hidden.
pub(super) fn cleanup_enemy_ai_labels(
    mut commands: Commands,
    labels: Query<Entity, With<EnemyAiLabel>>,
    marked: Query<Entity, With<HasAiLabel>>,
) {
    for label in &labels {
        commands.entity(label).despawn();
    }
    for enemy in &marked {
        commands.entity(enemy).remove::<(HasAiLabel, ScoreTrace)>();
    }
}

/// One-word name for what the enemy is doing: its current motion, with an
/// enemy's wander or rest beat.
fn short_activity(brain: &Brain, wander: Option<&WanderProgress>) -> &'static str {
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
