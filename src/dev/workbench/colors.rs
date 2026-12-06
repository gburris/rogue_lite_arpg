use bevy::prelude::*;

use super::widgets::dot;
use crate::prelude::*;

pub(super) const AMBER: WorkbenchColor = WorkbenchColor::from_hue(0.13, 80.0);
pub(super) const ORANGE: WorkbenchColor = WorkbenchColor::from_hue(0.13, 65.0);
pub(super) const RED: WorkbenchColor = WorkbenchColor::from_hue(0.17, 25.0);
pub(super) const GREEN: WorkbenchColor = WorkbenchColor::from_hue(0.16, 150.0);
pub(super) const BLUE: WorkbenchColor = WorkbenchColor::from_hue(0.13, 255.0);
pub(super) const SLATE: WorkbenchColor = WorkbenchColor::from_hue(0.06, 230.0);
pub(super) const PINK: WorkbenchColor = WorkbenchColor::from_hue(0.16, 350.0);
pub(super) const GRAY: WorkbenchColor = WorkbenchColor::from_hue(0.02, 260.0);

/// One workbench color in the three strengths its gizmos and panels use: `dim` for context such
/// as outlines, `base` for ordinary marks, and `bright` for what carries the information.
#[derive(Clone, Copy, Debug)]
pub(super) struct WorkbenchColor {
    pub(super) dim: Color,
    pub(super) base: Color,
    pub(super) bright: Color,
}

impl WorkbenchColor {
    const fn from_hue(chroma: f32, hue: f32) -> Self {
        Self {
            dim: Color::oklcha(0.68, chroma, hue, 0.4),
            base: Color::oklcha(0.72, chroma, hue, 0.8),
            bright: Color::oklcha(0.78, chroma, hue, 1.0),
        }
    }
}

/// The color of an activity ring while its character runs `motion`. The hues keep clear of the
/// ones that already mean something under a character: red hints, amber awareness, green sight
/// and the blue selection.
pub(super) fn motion_color(motion: MotionKey) -> WorkbenchColor {
    match motion {
        MotionKey::Idle => GRAY,
        MotionKey::Wander => WorkbenchColor::from_hue(0.12, 195.0),
        MotionKey::ReturnToHome => WorkbenchColor::from_hue(0.12, 175.0),
        MotionKey::Chase => WorkbenchColor::from_hue(0.16, 0.0),
        MotionKey::StepIn => WorkbenchColor::from_hue(0.16, 340.0),
        MotionKey::Swoop => WorkbenchColor::from_hue(0.16, 320.0),
        MotionKey::Orbit => WorkbenchColor::from_hue(0.14, 300.0),
        MotionKey::KeepDistance => WorkbenchColor::from_hue(0.14, 125.0),
        MotionKey::Kite => WorkbenchColor::from_hue(0.14, 100.0),
        MotionKey::Flee => WorkbenchColor::from_hue(0.14, 215.0),
        MotionKey::Slide => WorkbenchColor::from_hue(0.12, 280.0),
        MotionKey::Sidestep => WorkbenchColor::from_hue(0.12, 235.0),
    }
}

/// How much a character knows of its targets, which colors its vision cone and its tag: unaware
/// while it holds no location hint, noticed while all its hints are untracked, and engaged while
/// it tracks one by sight or a recent hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Awareness {
    Unaware,
    Noticed,
    Engaged,
}

impl Awareness {
    pub(super) fn color(self) -> WorkbenchColor {
        match self {
            Self::Unaware => GRAY,
            Self::Noticed => AMBER,
            Self::Engaged => RED,
        }
    }
}

/// Links a dot in a panel or tag to the character whose [`Awareness`] it shows.
#[derive(Component, Clone, Copy, Debug)]
#[relationship(relationship_target = AwarenessDots)]
pub(super) struct AwarenessDotOf {
    character: Entity,
}

/// The dots showing this character's [`Awareness`].
#[derive(Component, Debug)]
#[relationship_target(relationship = AwarenessDotOf)]
pub(super) struct AwarenessDots(Vec<Entity>);

/// A dot in the color of `character`'s [`Awareness`].
pub(super) fn awareness_dot(character: Entity) -> impl Scene {
    bsn! {
        @dot()
        ~{AwarenessDotOf { character }}
        BackgroundColor({Awareness::Unaware.color().bright})
    }
}

/// Colors each awareness dot with its character's [`Awareness`].
pub(super) fn refresh_awareness_dots(
    mut dots: Query<(&AwarenessDotOf, &mut BackgroundColor)>,
    known_targets: KnownTargets,
) {
    for (dot_of, mut background) in &mut dots {
        let color = read_awareness(dot_of.character, &known_targets)
            .color()
            .bright;
        background.set_if_neq(BackgroundColor(color));
    }
}

/// The [`Awareness`] of `character` from its location hints.
pub(super) fn read_awareness(character: Entity, known_targets: &KnownTargets) -> Awareness {
    let mut awareness = Awareness::Unaware;
    for hint in known_targets.hints(character) {
        if hint.is_tracked() {
            return Awareness::Engaged;
        }
        awareness = Awareness::Noticed;
    }
    awareness
}

/// `color` with its alpha scaled by `emphasis`; see [`Selection::emphasis`].
///
/// [`Selection::emphasis`]: super::selection::Selection::emphasis
pub(super) fn fade(color: Color, emphasis: f32) -> Color {
    color.with_alpha(color.alpha() * emphasis)
}
