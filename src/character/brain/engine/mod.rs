//! The pure utility scoring engine: behaviors, static brain definitions, and
//! the math that fills the motion and action slots. No ECS and no content.

mod assignment;
mod behavior;
mod scoring;

#[cfg(feature = "dev")]
pub use self::assignment::SkipReason;
pub(super) use self::assignment::{Availability, assign_behaviors_to_slots};
pub(super) use self::behavior::validate_brain;
pub use self::behavior::{Behavior, BrainDefinition, BrainVocabulary, CommitPolicy};
#[cfg(feature = "dev")]
pub use self::scoring::ThresholdSide;
pub use self::scoring::{
    BehaviorScoreExplanation, Consideration, Curve, ScoreMapping, StartRollOutcome,
};
pub(super) use self::scoring::{explain_behavior, has_absent_input};
