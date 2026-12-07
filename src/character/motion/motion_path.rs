use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::dash::DashProgress;
use super::home_area::ReturnToHomeProgress;
use super::orbit::OrbitProgress;
use super::swoop::SwoopProgress;
use super::{Home, Orbit, RunningMotion, SteeringMotionOf, Wander, WanderProgress};
use crate::prelude::*;

/// Points [`MotionPaths`] samples along a swoop's curve.
const SWOOP_PATH_POINTS: usize = 24;

/// Where a character's running motion is taking it, as dev tools draw it.
#[derive(Clone, Debug)]
pub enum MotionPath {
    /// Circling `center` at `radius`.
    Orbit { center: Vec2, radius: f32 },
    /// Dashing straight to `end_point`.
    Dash { end_point: Vec2 },
    /// Flying through `points`, past the target and back out.
    Swoop { points: Vec<Vec2> },
    /// Walking to `end_point`.
    Wander { end_point: Vec2 },
    /// Walking straight back to `end_point`, the center of the character's home.
    ReturnToHome { end_point: Vec2 },
}

/// The parts of a running motion that say where it is going.
#[derive(QueryData)]
struct RunningMotionPathData {
    steering_motion_of: Option<&'static SteeringMotionOf>,
    orbit: Option<(&'static Orbit, &'static OrbitProgress)>,
    dash_progress: Option<&'static DashProgress>,
    swoop_progress: Option<&'static SwoopProgress>,
    wander: Option<(&'static Wander, &'static WanderProgress)>,
    is_returning_home: Has<ReturnToHomeProgress>,
}

/// Reports where each character's running motion is taking it; see [`MotionPath`].
#[derive(SystemParam)]
pub struct MotionPaths<'w, 's> {
    virtual_time: Res<'w, Time<Virtual>>,
    characters: Query<'w, 's, (&'static Kinematics, &'static RunningMotion)>,
    running_motions: Query<'w, 's, RunningMotionPathData>,
    homes: Query<'w, 's, &'static Home>,
    transforms: Query<'w, 's, &'static Transform>,
}

impl MotionPaths<'_, '_> {
    /// Where `character`'s running motion is taking it; `None` without a running motion, or for a
    /// motion that only steers toward or away from its target.
    pub fn find_path(&self, character: Entity) -> Option<MotionPath> {
        let (kinematics, running_motion) = self.characters.get(character).ok()?;
        let running = self.running_motions.get(running_motion.get()).ok()?;
        let position = self.transforms.get(character).ok()?.translation.xy();
        if let Some((orbit, orbit_progress)) = running.orbit {
            let target = running.steering_motion_of?.target;
            return Some(MotionPath::Orbit {
                center: self.transforms.get(target).ok()?.translation.xy(),
                radius: orbit_progress.held_distance(orbit)?,
            });
        }
        if let Some(dash_progress) = running.dash_progress {
            return Some(MotionPath::Dash {
                end_point: dash_progress.find_end_point(position)?,
            });
        }
        if let Some(swoop_progress) = running.swoop_progress {
            return Some(MotionPath::Swoop {
                points: swoop_progress.sample_path(SWOOP_PATH_POINTS)?,
            });
        }
        if running.is_returning_home {
            let home = self.homes.get(character).ok()?;
            return Some(MotionPath::ReturnToHome {
                end_point: self.transforms.get(home.get()).ok()?.translation.xy(),
            });
        }
        let (wander, wander_progress) = running.wander?;
        let now = self.virtual_time.elapsed_secs();
        Some(MotionPath::Wander {
            end_point: wander_progress.find_walk_end_point(
                wander,
                position,
                kinematics.max_speed,
                now,
            )?,
        })
    }
}
