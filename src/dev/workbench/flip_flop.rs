use std::collections::VecDeque;
use std::f32::consts::TAU;

use bevy::prelude::*;

use super::colors::{ORANGE, fade};
use super::gizmos::{ACTIVITY_RING_HALF_SIZE, draw_ellipse_arc, feet_position};
use super::selection::Selection;
use crate::prelude::*;

/// Longest a motion behavior can hold the slot before the behavior it replaced wins it back, for
/// the two swaps to count as a flip-flop, in seconds of game time.
const FLIP_FLOP_WINDOW: f32 = 0.6;

/// Seconds of game time a flip-flop halo takes to fade out.
const HALO_FADE_DURATION: f32 = 1.5;

/// How much larger a flip-flop halo is than the activity ring it surrounds.
const HALO_SCALE: f32 = 1.5;

/// The gizmo group of the Decision layer: flip-flop halos.
#[derive(GizmoConfigGroup, Default, Reflect)]
pub(super) struct DecisionGizmos;

/// A character's last few motion behaviors, oldest first, to spot its brain swapping one out and
/// straight back in; see [`detect_flip_flops`]. Every character with a [`Brain`] has one while
/// dev tools are built.
#[derive(Component, Clone, Debug, Default)]
pub(super) struct RecentMotionBehaviors {
    behaviors: VecDeque<RecentMotionBehavior>,
    last_flip_flop_at: Option<f32>,
}

/// A motion behavior that held the slot, or `None` for an empty slot, from `started_at`.
#[derive(Clone, Copy, Debug)]
struct RecentMotionBehavior {
    name: Option<&'static str>,
    started_at: f32,
    is_committed: bool,
}

impl RecentMotionBehavior {
    /// Whether the brain's decision both started this behavior and could end it.
    fn is_swappable(self) -> bool {
        self.name.is_some() && !self.is_committed
    }
}

/// A character's brain swapped its motion behavior out and back in within [`FLIP_FLOP_WINDOW`].
#[derive(EntityEvent, Clone, Copy, Debug)]
pub(super) struct FlipFlopped {
    #[event_target]
    pub(super) character: Entity,
}

impl RecentMotionBehaviors {
    /// Adds `behavior` when it differs from the last one, and says whether that completes a
    /// flip-flop.
    fn record_motion_behavior(&mut self, behavior: RecentMotionBehavior) -> bool {
        if self
            .behaviors
            .back()
            .is_some_and(|last| last.name == behavior.name)
        {
            return false;
        }
        self.behaviors.push_back(behavior);
        if self.behaviors.len() > 3 {
            self.behaviors.pop_front();
        }
        let [first, middle, last] = self.behaviors.make_contiguous() else {
            return false;
        };
        [*first, *middle, *last]
            .into_iter()
            .all(RecentMotionBehavior::is_swappable)
            && first.name == last.name
            && last.started_at - middle.started_at <= FLIP_FLOP_WINDOW
    }
}

pub(super) fn plugin(app: &mut App) {
    app.register_required_components::<Brain, RecentMotionBehaviors>()
        .add_systems(Update, detect_flip_flops.in_set(InGameSystems::Measure));
}

/// Records each character's motion behavior when its brain changes, and triggers [`FlipFlopped`]
/// when the brain swaps one out and back in. An empty slot or a committed behavior among them
/// doesn't count, since those end when the game finishes a motion or use, not by a decision.
fn detect_flip_flops(
    mut commands: Commands,
    virtual_time: Res<Time<Virtual>>,
    mut characters: Query<(Entity, &Brain, &mut RecentMotionBehaviors), Changed<Brain>>,
) {
    for (character, brain, mut recent_motion_behaviors) in &mut characters {
        let behavior = match brain.motion_behavior() {
            Some(held) => RecentMotionBehavior {
                name: Some(held.name),
                started_at: held.started_at,
                is_committed: held.is_committed,
            },
            None => RecentMotionBehavior {
                name: None,
                started_at: virtual_time.elapsed_secs(),
                is_committed: false,
            },
        };
        if recent_motion_behaviors.record_motion_behavior(behavior) {
            recent_motion_behaviors.last_flip_flop_at = Some(virtual_time.elapsed_secs());
            commands.trigger(FlipFlopped { character });
        }
    }
}

/// Draws an orange halo around the activity ring of each character that flip-flopped within
/// [`HALO_FADE_DURATION`], fading as that time runs out.
pub(super) fn draw_flip_flop_halos(
    mut gizmos: Gizmos<DecisionGizmos>,
    virtual_time: Res<Time<Virtual>>,
    characters: Query<(Entity, &Transform, &RecentMotionBehaviors)>,
    selection: Selection,
) {
    let now = virtual_time.elapsed_secs();
    for (character, transform, recent_motion_behaviors) in &characters {
        let Some(last_flip_flop_at) = recent_motion_behaviors.last_flip_flop_at else {
            continue;
        };
        let remaining_share = 1.0 - (now - last_flip_flop_at) / HALO_FADE_DURATION;
        if remaining_share <= 0.0 {
            continue;
        }
        let color = ORANGE.bright.with_alpha(remaining_share);
        draw_ellipse_arc(
            &mut gizmos,
            feet_position(transform.translation.xy()),
            ACTIVITY_RING_HALF_SIZE * HALO_SCALE,
            0.0,
            TAU,
            fade(color, selection.emphasis(character)),
        );
    }
}
