use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::dash::DashProgress;
use super::orbit::OrbitProgress;
use super::swoop::SwoopProgress;
use super::{Orbit, RunningMotion, SteeringMotionOf, Wander, WanderProgress};
use crate::prelude::*;

/// Points [`MotionPaths`] samples along a swoop's curve.
const SWOOP_PATH_POINTS: usize = 24;

/// Where a character's running motion is taking it, as dev tools draw it.
#[derive(Clone, Debug)]
pub enum MotionPath {
    /// Circling `center` at `radius`.
    Orbit { center: Vec2, radius: f32 },
    /// Running straight to `landing_point`.
    Dash { landing_point: Vec2 },
    /// Flying through `points`, past the target and back out.
    Swoop { points: Vec<Vec2> },
    /// Walking to `destination`.
    Wander { destination: Vec2 },
}

/// The parts of a running motion that say where it is going.
#[derive(QueryData)]
struct RunningMotionPathData {
    steering_motion_of: Option<&'static SteeringMotionOf>,
    orbit: Option<(&'static Orbit, &'static OrbitProgress)>,
    dash_progress: Option<&'static DashProgress>,
    swoop_progress: Option<&'static SwoopProgress>,
    wander: Option<(&'static Wander, &'static WanderProgress)>,
}

/// Reports where each character's running motion is taking it; see [`MotionPath`].
#[derive(SystemParam)]
pub struct MotionPaths<'w, 's> {
    virtual_time: Res<'w, Time<Virtual>>,
    characters: Query<
        'w,
        's,
        (
            &'static Transform,
            &'static Kinematics,
            &'static RunningMotion,
        ),
    >,
    running_motions: Query<'w, 's, RunningMotionPathData>,
    targets: Query<'w, 's, &'static Transform>,
}

impl MotionPaths<'_, '_> {
    /// Where `character`'s running motion is taking it; `None` without a running motion, or for a
    /// motion that only steers toward or away from its target.
    pub fn find_path(&self, character: Entity) -> Option<MotionPath> {
        let (transform, kinematics, running_motion) = self.characters.get(character).ok()?;
        let running = self.running_motions.get(running_motion.get()).ok()?;
        let position = transform.translation.xy();
        if let Some((orbit, orbit_progress)) = running.orbit {
            let target = running.steering_motion_of?.target;
            return Some(MotionPath::Orbit {
                center: self.targets.get(target).ok()?.translation.xy(),
                radius: orbit_progress.held_distance(orbit)?,
            });
        }
        if let Some(dash_progress) = running.dash_progress {
            return Some(MotionPath::Dash {
                landing_point: dash_progress.find_landing_point(position)?,
            });
        }
        if let Some(swoop_progress) = running.swoop_progress {
            return Some(MotionPath::Swoop {
                points: swoop_progress.sample_path(SWOOP_PATH_POINTS)?,
            });
        }
        let (wander, wander_progress) = running.wander?;
        let now = self.virtual_time.elapsed_secs();
        Some(MotionPath::Wander {
            destination: wander_progress.find_walk_destination(
                wander,
                position,
                kinematics.max_speed,
                now,
            )?,
        })
    }
}
