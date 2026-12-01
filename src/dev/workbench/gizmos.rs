use std::f32::consts::TAU;

use avian2d::prelude::PhysicsGizmos;
use bevy::prelude::*;

use super::focus::CharacterFocus;
use super::layers::DebugLayer;
use super::widgets::dot;
use crate::prelude::*;

/// Width of every workbench gizmo line, in screen pixels.
const LINE_WIDTH: f32 = 2.0;

/// Triangles in each rounded joint, enough to hide the notches where segments meet.
const ROUND_JOINT_RESOLUTION: u32 = 4;

/// The dashes of [`RememberedGizmos`], in line widths.
const REMEMBERED_LINE_STYLE: GizmoLineStyle = GizmoLineStyle::Dashed {
    gap_scale: 2.0,
    line_scale: 3.0,
};

/// How far the dash pattern moves per period of dash and gap, in the units of
/// [`GizmoLineConfig::animation_offset`].
const ANIMATION_OFFSET_PER_DASH_PERIOD: f32 = 2.0;

/// Dash periods per second that a remembered link's dashes flow from the hint toward its subject.
const REMEMBERED_DASH_PERIODS_PER_SECOND: f32 = 1.0;

/// Segments in a vision cone's arc. Even, so the outline can start and end at the arc's middle.
const CONE_ARC_SEGMENTS: usize = 32;

const CIRCLE_RESOLUTION: u32 = 64;

/// Half the width and height of the ring at a hint, flattened to lie on the ground.
const HINT_RING_HALF_SIZE: Vec2 = Vec2::new(12.0, 5.0);

/// One workbench color in the three strengths its gizmos and panels use: `dim` for context such
/// as outlines, `base` for ordinary marks, and `bright` for what carries the information.
#[derive(Clone, Copy, Debug)]
pub(super) struct GizmoColor {
    pub(super) dim: Color,
    pub(super) base: Color,
    pub(super) bright: Color,
}

impl GizmoColor {
    const fn from_hue(chroma: f32, hue: f32) -> Self {
        Self {
            dim: Color::oklcha(0.68, chroma, hue, 0.4),
            base: Color::oklcha(0.72, chroma, hue, 0.8),
            bright: Color::oklcha(0.78, chroma, hue, 1.0),
        }
    }
}

/// The Sight layer, and the cone of a character that has noticed something.
pub(super) const SIGHT: GizmoColor = GizmoColor::from_hue(0.13, 80.0);
/// The Hints layer.
pub(super) const HINTS: GizmoColor = GizmoColor::from_hue(0.17, 20.0);
/// The Physics layer.
pub(super) const PHYSICS: GizmoColor = GizmoColor::from_hue(0.06, 230.0);
/// The selected character, in the workbench's selection hue.
pub(super) const FOCUS: GizmoColor = GizmoColor::from_hue(0.13, 255.0);
/// A sight ray to a subject in sight.
pub(super) const IN_SIGHT: GizmoColor = GizmoColor::from_hue(0.16, 150.0);
/// A sight ray blocked by a wall, and the cone of an engaged character.
pub(super) const BLOCKED: GizmoColor = GizmoColor::from_hue(0.16, 25.0);
/// The cone of a character that knows of nothing.
pub(super) const UNAWARE: GizmoColor = GizmoColor::from_hue(0.02, 260.0);
/// The inspector's health meter.
pub(super) const HEALTH: GizmoColor = GizmoColor::from_hue(0.17, 25.0);
/// A warning rather than an error, such as why a behavior sat out.
pub(super) const WARNING: GizmoColor = GizmoColor::from_hue(0.13, 65.0);

/// The gizmo group of the Sight layer.
#[derive(GizmoConfigGroup, Default, Reflect)]
pub(super) struct SightGizmos;

/// The solid gizmo group of the Hints layer: the hint markers.
#[derive(GizmoConfigGroup, Default, Reflect)]
pub(super) struct HintGizmos;

/// The dashed gizmo group of the Hints layer: lines to and from remembered hints. Dashed means
/// believed, solid means seen.
#[derive(GizmoConfigGroup, Default, Reflect)]
pub(super) struct RememberedGizmos;

/// The gizmo group of the rings under the selected character, drawn whatever the layers.
#[derive(GizmoConfigGroup, Default, Reflect)]
pub(super) struct FocusGizmos;

/// How much a character knows of its targets, which colors its vision cone and its tag: unaware
/// while it holds no location hint, noticed while it only remembers where its targets were, and
/// engaged while it tracks one by sight or a recent hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Awareness {
    Unaware,
    Noticed,
    Engaged,
}

impl Awareness {
    pub(super) fn color(self) -> GizmoColor {
        match self {
            Self::Unaware => UNAWARE,
            Self::Noticed => SIGHT,
            Self::Engaged => BLOCKED,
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
pub(super) fn show_awareness_on_dots(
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
fn read_awareness(character: Entity, known_targets: &KnownTargets) -> Awareness {
    let mut awareness = Awareness::Unaware;
    for hint in known_targets.hints(character) {
        if hint.lifespan().is_none() {
            return Awareness::Engaged;
        }
        awareness = Awareness::Noticed;
    }
    awareness
}

/// `color` with its alpha scaled by `emphasis`; see [`CharacterFocus::emphasis`].
pub(super) fn fade(color: Color, emphasis: f32) -> Color {
    color.with_alpha(color.alpha() * emphasis)
}

/// Gives every gizmo group the workbench shows the shared line style and the physics layer its
/// palette, and hides the layers' groups until the game shows them.
pub(super) fn style_gizmo_groups(mut config_store: ResMut<GizmoConfigStore>) {
    style_gizmo_group::<SightGizmos>(&mut config_store, GizmoLineStyle::Solid);
    style_gizmo_group::<HintGizmos>(&mut config_store, GizmoLineStyle::Solid);
    style_gizmo_group::<RememberedGizmos>(&mut config_store, REMEMBERED_LINE_STYLE);
    style_gizmo_group::<FocusGizmos>(&mut config_store, GizmoLineStyle::Solid);
    style_gizmo_group::<PhysicsGizmos>(&mut config_store, GizmoLineStyle::Solid);
    style_gizmo_group::<CameraGizmos>(&mut config_store, GizmoLineStyle::Solid);
    *config_store.config_mut::<PhysicsGizmos>().1 = calm_physics_gizmos();
    for layer in DebugLayer::ALL {
        layer.enable_gizmos(&mut config_store, false);
    }
}

fn style_gizmo_group<G: GizmoConfigGroup>(
    config_store: &mut GizmoConfigStore,
    style: GizmoLineStyle,
) {
    config_store.config_mut::<G>().0.line = GizmoLineConfig {
        width: LINE_WIDTH,
        style,
        joints: GizmoLineJoint::Round(ROUND_JOINT_RESOLUTION),
        ..default()
    };
}

/// Avian's debug drawing in the [`PHYSICS`] colors, keeping only collider outlines.
fn calm_physics_gizmos() -> PhysicsGizmos {
    PhysicsGizmos {
        axis_lengths: None,
        aabb_color: None,
        collider_color: Some(PHYSICS.base),
        fast_body_color: Some(PHYSICS.bright),
        time_of_impact_color: Some(BLOCKED.bright),
        joint_anchor_color: None,
        joint_separation_color: None,
        raycast_color: None,
        raycast_point_color: None,
        raycast_normal_color: None,
        shapecast_color: None,
        shapecast_shape_color: None,
        shapecast_point_color: None,
        shapecast_normal_color: None,
        ..default()
    }
}

/// Moves the dashes of remembered links along with game time, so they stop when time pauses.
pub(super) fn flow_remembered_dashes(time: Res<Time>, mut config_store: ResMut<GizmoConfigStore>) {
    config_store
        .config_mut::<RememberedGizmos>()
        .0
        .line
        .animation_offset =
        time.elapsed_secs() * REMEMBERED_DASH_PERIODS_PER_SECOND * ANIMATION_OFFSET_PER_DASH_PERIOD;
}

/// Draws each vision cone and notice distance faintly in the color of its character's
/// [`Awareness`], and a bright sight ray to the feet of each hint's subject: green while in sight
/// and red while blocked.
pub(super) fn draw_sight(
    mut gizmos: Gizmos<SightGizmos>,
    characters: Query<(Entity, &Transform, &Vision, &VisionCone, &SightRay)>,
    subjects: Query<&Transform>,
    known_targets: KnownTargets,
    focus: CharacterFocus,
) {
    for (character, transform, vision, vision_cone, sight_ray) in &characters {
        let emphasis = focus.emphasis(character);
        let origin = transform.translation.xy();
        let cone_color = read_awareness(character, &known_targets).color();
        gizmos.linestrip_2d(
            cone_outline(
                origin,
                vision.aim_direction.to_angle(),
                vision_cone.half_angle(),
                sight_ray.range(),
            ),
            fade(cone_color.dim, emphasis),
        );
        gizmos
            .circle_2d(
                origin,
                TargetInfo::notice_distance(),
                fade(cone_color.dim, emphasis),
            )
            .resolution(CIRCLE_RESOLUTION);
        for hint in known_targets.hints(character) {
            let Ok(subject_transform) = subjects.get(hint.subject()) else {
                continue;
            };
            let ray_color = if hint.is_in_sight() {
                IN_SIGHT
            } else {
                BLOCKED
            };
            gizmos.line_2d(
                origin + sight_ray.origin(),
                feet_position(subject_transform.translation.xy()),
                fade(ray_color.bright, emphasis),
            );
        }
    }
}

/// The outline of a vision cone as one closed line. It starts and ends at the middle of the arc,
/// so every corner gets a rounded joint.
fn cone_outline(
    origin: Vec2,
    aim_angle: f32,
    half_angle: f32,
    range: f32,
) -> impl Iterator<Item = Vec2> {
    let arc_point = move |segment: usize| {
        let angle =
            aim_angle - half_angle + 2.0 * half_angle * segment as f32 / CONE_ARC_SEGMENTS as f32;
        origin + Vec2::from_angle(angle) * range
    };
    let middle = CONE_ARC_SEGMENTS / 2;
    (middle..=CONE_ARC_SEGMENTS)
        .map(arc_point)
        .chain(std::iter::once(origin))
        .chain((0..=middle).map(arc_point))
}

/// Draws every location hint as a ring on the ground at its believed feet. A tracked hint is a
/// solid ring. A remembered one is a ring of slowly turning dashes that drop away as it runs down,
/// with dashed lines from its character's feet and to its subject's real feet. A hint kept tracked
/// by a recent hit gets a jagged outer ring.
pub(super) fn draw_hints(
    mut gizmos: Gizmos<HintGizmos>,
    mut remembered_gizmos: Gizmos<RememberedGizmos>,
    characters: Query<(Entity, &Transform), With<VisionCone>>,
    subjects: Query<&Transform>,
    known_targets: KnownTargets,
    focus: CharacterFocus,
    time: Res<Time>,
) {
    const HIT_RING_SPIKES: usize = 12;
    const HIT_RING_INNER_SCALE: f32 = 1.35;
    const HIT_RING_OUTER_SCALE: f32 = 1.7;
    for (character, transform) in &characters {
        let emphasis = focus.emphasis(character);
        let character_feet = feet_position(transform.translation.xy());
        for hint in known_targets.hints(character) {
            let hint_feet = feet_position(hint.believed_position());
            if let Some(lifespan) = hint.lifespan() {
                draw_remembered_hint_ring(
                    &mut gizmos,
                    hint_feet,
                    lifespan.fraction_remaining(),
                    time.elapsed_secs(),
                    fade(HINTS.bright, emphasis),
                );
                remembered_gizmos.line_2d(character_feet, hint_feet, fade(HINTS.dim, emphasis));
                if let Ok(subject_transform) = subjects.get(hint.subject()) {
                    remembered_gizmos.line_2d(
                        hint_feet,
                        feet_position(subject_transform.translation.xy()),
                        fade(HINTS.base, emphasis),
                    );
                }
            } else {
                gizmos
                    .ellipse_2d(hint_feet, HINT_RING_HALF_SIZE, fade(HINTS.bright, emphasis))
                    .resolution(CIRCLE_RESOLUTION);
            }
            if hint.is_recently_hit() {
                let spike_points = (0..=2 * HIT_RING_SPIKES).map(|point| {
                    let angle = TAU * point as f32 / (2 * HIT_RING_SPIKES) as f32;
                    let scale = if point % 2 == 0 {
                        HIT_RING_OUTER_SCALE
                    } else {
                        HIT_RING_INNER_SCALE
                    };
                    point_on_ellipse(hint_feet, HINT_RING_HALF_SIZE * scale, angle)
                });
                gizmos.linestrip_2d(spike_points, fade(HINTS.base, emphasis));
            }
        }
    }
}

/// A ring of dashes turning with `elapsed_seconds`, covering only `fraction_remaining` of the
/// ring, so its last dash shrinks and the ring empties as the hint runs down.
fn draw_remembered_hint_ring(
    gizmos: &mut Gizmos<HintGizmos>,
    center: Vec2,
    fraction_remaining: f32,
    elapsed_seconds: f32,
    color: Color,
) {
    const DASHES: usize = 8;
    const DASH_SHARE_OF_PERIOD: f32 = 0.6;
    const SEGMENTS_PER_DASH: usize = 6;
    const RADIANS_PER_SECOND: f32 = 0.8;
    let dash_period = TAU / DASHES as f32;
    let remaining_angle = TAU * fraction_remaining;
    let rotation = elapsed_seconds * RADIANS_PER_SECOND;
    for dash in 0..DASHES {
        let dash_start = dash as f32 * dash_period;
        let dash_angle = (remaining_angle - dash_start).min(dash_period * DASH_SHARE_OF_PERIOD);
        if dash_angle <= 0.0 {
            break;
        }
        let dash_points = (0..=SEGMENTS_PER_DASH).map(|segment| {
            let angle =
                rotation + dash_start + dash_angle * segment as f32 / SEGMENTS_PER_DASH as f32;
            point_on_ellipse(center, HINT_RING_HALF_SIZE, angle)
        });
        gizmos.linestrip_2d(dash_points, color);
    }
}

/// Where a character standing with its center at `center` touches the ground.
fn feet_position(center: Vec2) -> Vec2 {
    center + Vec2::Y * CHARACTER_FEET_POS_OFFSET
}

fn point_on_ellipse(center: Vec2, half_size: Vec2, angle: f32) -> Vec2 {
    center + Vec2::from_angle(angle) * half_size
}
