use avian2d::prelude::LinearVelocity;
use bevy::prelude::*;

use super::colors::{GRAY, fade, motion_color};
use super::gizmos::CIRCLE_RESOLUTION;
use super::layers::{DebugLayer, layer_is_shown};
use super::selection::Selection;
use crate::prelude::*;

/// Length of the arrow toward the velocity the running motion asks for, in world units. Longer
/// than [`VELOCITY_ARROW_LENGTH`], so the request shows past the real velocity drawn over it.
const REQUESTED_VELOCITY_ARROW_LENGTH: f32 = 96.0;

/// Length of the arrow toward the character's real velocity, in world units.
const VELOCITY_ARROW_LENGTH: f32 = 56.0;

const PATH_END_RADIUS: f32 = 4.0;

const SWOOP_PATH_SEGMENTS: usize = 24;

#[derive(GizmoConfigGroup, Default, Reflect)]
pub(super) struct MotionGizmos;

/// The Motion layer's dashed arrows, for a motion whose behavior its brain still re-scores each
/// decision. Dashed means continuously scored, solid means committed.
#[derive(GizmoConfigGroup, Default, Reflect)]
pub(super) struct UncommittedMotionGizmos;

#[derive(GizmoConfigGroup, Default, Reflect)]
pub(super) struct RangeGizmos;

pub(super) fn plugin(app: &mut App) {
    app.init_gizmo_group::<MotionGizmos>()
        .init_gizmo_group::<UncommittedMotionGizmos>()
        .init_gizmo_group::<RangeGizmos>()
        .add_systems(
            Update,
            (
                (draw_motion_paths, draw_motion_arrows)
                    .chain()
                    .run_if(layer_is_shown(DebugLayer::Motion)),
                (draw_reach_rings, draw_home_areas).run_if(layer_is_shown(DebugLayer::Ranges)),
            )
                .in_set(InGameSystems::HudOverlay),
        );
}

/// Draws each home area whose character's brain could steer back to it now; see
/// [`could_choose_reach_source`].
fn draw_home_areas(
    mut gizmos: Gizmos<RangeGizmos>,
    characters: Query<(Entity, &Home, &Brain, &ScoreTrace)>,
    home_areas: Query<(&Transform, &HomeArea)>,
    selection: Selection,
) {
    let color = motion_color(MotionKey::ReturnToHome).bright;
    for (character, home, brain, score_trace) in &characters {
        if !could_choose_reach_source(brain, score_trace, ReachSource::Home) {
            continue;
        }
        let Ok((home_transform, home_area)) = home_areas.get(home.get()) else {
            continue;
        };
        gizmos
            .circle_2d(
                home_transform.translation.xy(),
                home_area.radius(),
                fade(color, selection.emphasis(character)),
            )
            .resolution(CIRCLE_RESOLUTION);
    }
}

/// Draws the direction the running motion asks for as a long gray arrow, under a short white one
/// toward the real velocity. Neither shows speed.
fn draw_motion_arrows(
    mut gizmos: Gizmos<MotionGizmos>,
    mut uncommitted_motion_gizmos: Gizmos<UncommittedMotionGizmos>,
    characters: Query<(
        Entity,
        &Transform,
        &Brain,
        &LinearVelocity,
        Option<&RunningMotion>,
    )>,
    steerings: Query<&Steering>,
    selection: Selection,
) {
    for (character, transform, brain, linear_velocity, running_motion) in &characters {
        let emphasis = selection.emphasis(character);
        let origin = transform.translation.xy();
        let requested_direction = running_motion
            .and_then(|running_motion| steerings.get(running_motion.get()).ok())
            .and_then(Steering::requested_velocity)
            .and_then(Vec2::try_normalize);
        if let Some(requested_direction) = requested_direction {
            let end = origin + requested_direction * REQUESTED_VELOCITY_ARROW_LENGTH;
            let color = fade(GRAY.base, emphasis);
            if brain
                .motion_behavior()
                .is_some_and(|running| running.is_committed)
            {
                gizmos.arrow_2d(origin, end, color);
            } else {
                uncommitted_motion_gizmos.arrow_2d(origin, end, color);
            }
        }
        if let Some(direction) = linear_velocity.0.try_normalize() {
            let end = origin + direction * VELOCITY_ARROW_LENGTH;
            gizmos.arrow_2d(origin, end, fade(Color::WHITE, emphasis));
        }
    }
}

fn draw_motion_paths(
    mut gizmos: Gizmos<MotionGizmos>,
    characters: Query<(Entity, &Transform), With<Brain>>,
    motion_paths: MotionPaths,
    selection: Selection,
) {
    for (character, transform) in &characters {
        let Some(motion_path) = motion_paths.find_path(character) else {
            continue;
        };
        let color = fade(GRAY.base, selection.emphasis(character));
        let origin = transform.translation.xy();
        match motion_path {
            MotionPath::Orbit { center, radius } => {
                gizmos
                    .circle_2d(center, radius, color)
                    .resolution(CIRCLE_RESOLUTION);
            }
            MotionPath::Straight { end_point } => {
                gizmos.line_2d(origin, end_point, color);
                gizmos.circle_2d(end_point, PATH_END_RADIUS, color);
            }
            MotionPath::Swoop { curve } => {
                gizmos.linestrip_2d(curve.iter_positions(SWOOP_PATH_SEGMENTS), color);
            }
        }
    }
}

/// Draws the reach of each source the character's brain could choose now; see
/// [`could_choose_reach_source`].
fn draw_reach_rings(
    mut gizmos: Gizmos<RangeGizmos>,
    characters: Query<(
        Entity,
        &Transform,
        &Brain,
        &ScoreTrace,
        Option<&MotionSources>,
    )>,
    motion_sources: Query<(&MotionKey, &Reach)>,
    actions: ActionStatus,
    selection: Selection,
) {
    for (character, transform, brain, score_trace, character_motion_sources) in &characters {
        let center = transform.translation.xy();
        let color = fade(Color::WHITE, selection.emphasis(character));
        for source_info in actions.list_sources(character) {
            let Some(reach) = actions.reach(character, source_info.key) else {
                continue;
            };
            let source = ReachSource::Action(source_info.key);
            if could_choose_reach_source(brain, score_trace, source) {
                gizmos
                    .circle_2d(center, reach, color)
                    .resolution(CIRCLE_RESOLUTION);
            }
        }
        for source in character_motion_sources
            .into_iter()
            .flat_map(MotionSources::iter)
        {
            let Ok((&motion_key, &Reach(reach))) = motion_sources.get(source) else {
                continue;
            };
            let source = ReachSource::Motion(motion_key);
            if could_choose_reach_source(brain, score_trace, source) {
                gizmos
                    .circle_2d(center, reach, color)
                    .resolution(CIRCLE_RESOLUTION);
            }
        }
    }
}

/// What a Ranges layer ring belongs to: an action or motion source's reach, or the character's
/// home area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReachSource {
    Action(ActionKey),
    Motion(MotionKey),
    Home,
}

impl ReachSource {
    /// Whether a behavior with `motion` and `action` uses this source. The home is used by the
    /// motions that steer back to it.
    fn is_used_by(self, motion: Option<MotionKey>, action_key: Option<ActionKey>) -> bool {
        match self {
            Self::Action(key) => action_key == Some(key),
            Self::Motion(key) => motion == Some(key),
            Self::Home => matches!(motion, Some(MotionKey::Wander | MotionKey::ReturnToHome)),
        }
    }

    /// Whether `input` reads this source's own reach or readiness, which its ring shows past.
    fn is_read_by(self, input: ConsiderationInput) -> bool {
        match self {
            Self::Action(key) => matches!(
                input,
                ConsiderationInput::ActionReachFraction(read_key)
                | ConsiderationInput::AllyReachFraction(read_key)
                | ConsiderationInput::ActionUsable(read_key) if read_key == key
            ),
            Self::Motion(key) => matches!(
                input,
                ConsiderationInput::MotionReachFraction(read_key)
                | ConsiderationInput::MotionReady(read_key) if read_key == key
            ),
            Self::Home => input == ConsiderationInput::HomeAreaPull,
        }
    }
}

/// Whether `brain` could choose a behavior that uses `source`: one is running, or one had no
/// consideration at zero at the last decision besides those that read the source's own reach or
/// readiness. So the bat's bite ring shows only during a swoop, whose flag the bite needs, and a
/// home ring only while its character has no target.
fn could_choose_reach_source(brain: &Brain, score_trace: &ScoreTrace, source: ReachSource) -> bool {
    brain
        .definition()
        .behaviors
        .iter()
        .zip(&score_trace.behavior_explanations)
        .any(|(behavior, explanation)| {
            let action_key = behavior.action_key();
            let uses_source = source.is_used_by(behavior.motion, action_key);
            let is_open = explanation.considerations.iter().all(|consideration| {
                source.is_read_by(consideration.input)
                    || consideration.score.is_some_and(|score| score > 0.0)
            });
            uses_source && (explanation.is_current || is_open)
        })
}
