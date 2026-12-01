use bevy::camera::ScalingMode;
use bevy::color::palettes::tailwind::BLUE_300;
#[cfg(feature = "dev")]
use bevy::color::palettes::tailwind::{ROSE_400, SKY_400, SLATE_500};
use bevy::prelude::*;
use bevy::window::WindowResolution;
use bevy_firefly::prelude::{Falloff, FireflyConfig, LightCore, LightmapSize, PointLight2d};

use super::assets::Shadows;
use crate::prelude::*;

pub const CHARACTER_FEET_POS_OFFSET: f32 = -24.0;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Startup, camera.spawn());
    app.init_resource::<IntegerScale>();
    app.add_systems(Update, fit_integer_scale);

    // avian recommendeds ordering camera following logic in PostUpdate after transform prop
    app.add_systems(
        PostUpdate,
        follow_player_with_camera.before(TransformSystems::Propagate),
    );

    app.add_systems(FixedUpdate, ysort_transforms.in_set(MainSystems::InGame));

    #[cfg(feature = "dev")]
    app.insert_gizmo_config(
        CameraGizmos,
        GizmoConfig {
            enabled: false,
            ..default()
        },
    )
    .add_systems(
        Update,
        draw_camera_debug_gizmos.in_set(InGameSystems::HudOverlay),
    );
}

/// The gizmo group of the camera's debug drawing.
#[cfg(feature = "dev")]
#[derive(GizmoConfigGroup, Default, Reflect)]
pub struct CameraGizmos;

#[derive(Component, Clone)]
pub struct YSort {
    /// Z layer of sprite, only sprites on the same layer will be y-sorted correctly.
    z: f32,
    /// In some instances we don't want to `YSort` from Sprite anchor, but instead
    /// from the feet or some other position on the sprite.
    height_offset: f32,
}

impl Default for YSort {
    fn default() -> Self {
        Self::from_z(ZLayer::OnGround)
    }
}

impl YSort {
    pub fn from_z(z_layer: ZLayer) -> Self {
        Self {
            z: z_layer.z(),
            height_offset: 0.0,
        }
    }

    pub fn from_offset(height_offset: f32) -> Self {
        Self {
            height_offset,
            ..default()
        }
    }
}

/// Sprites at exactly the same height would tie on z, and Bevy doesn't guarantee the draw order
/// of sprites with equal z. Each entity's sort height is nudged by a fraction of a pixel based on
/// its index (`(index % TIEBREAK_BUCKETS) * TIEBREAK_STEP`, at most a quarter pixel), so their
/// order stays fixed without visibly changing it. The step is kept large enough to survive f32
/// precision once divided by the map height.
const TIEBREAK_BUCKETS: u32 = 16;
const TIEBREAK_STEP: f32 = 1.0 / 64.0;

fn ysort_transforms(
    mut transform_query: Query<(Entity, &mut Transform, &YSort)>,
    tile_to_world: Res<TileToWorld>,
) {
    for (entity, mut transform, ysort) in &mut transform_query {
        let tiebreak = (entity.index_u32() % TIEBREAK_BUCKETS) as f32 * TIEBREAK_STEP;
        let relative_height_on_map = (transform.translation.y + ysort.height_offset + tiebreak)
            / (tile_to_world.map_size.y as f32 * tile_to_world.tile_size.y);

        transform.translation.z = ysort.z - relative_height_on_map;
    }
}

#[derive(Clone, Copy, Debug)]
pub enum ZLayer {
    Ground,
    OnGround,
    InAir,

    SpriteBackground,
    BehindSprite,
    AboveSprite,
    SpriteForeground,
}

impl ZLayer {
    pub fn z(self) -> f32 {
        match self {
            Self::Ground => 0.0,
            Self::OnGround => 5.0,
            Self::InAir => 10.0,

            // Z layer is additive in parent/child hierarchies
            // Parent 1 + child entity weapon of 0.1 = 1.1
            // These are the relative z layers
            Self::SpriteBackground => -2.0,
            Self::BehindSprite => -0.001,
            Self::AboveSprite => 0.001,
            Self::SpriteForeground => 2.0,
        }
    }
}

pub(super) fn window_plugin() -> WindowPlugin {
    WindowPlugin {
        primary_window: Some(Window {
            title: String::from("Baba Yaga"),
            fit_canvas_to_parent: cfg!(target_arch = "wasm32"),
            resizable: false,
            resolution: if cfg!(target_arch = "wasm32") {
                WindowResolution::default() // No resolution for wasm32
            } else {
                WindowResolution::new(1280, 720) // Set resolution for non-WASM
            },
            ..default()
        }),
        ..default()
    }
}

fn camera() -> impl Scene {
    // Initial view; fit_integer_scale snaps it to exact integer
    // scaling on the first frame (and every resize after that).
    let projection = Projection::Orthographic(OrthographicProjection {
        scaling_mode: ScalingMode::Fixed {
            width: 1280.0,
            height: 720.0,
        },
        ..OrthographicProjection::default_2d()
    });

    bsn! {
        Camera2d
        projection
        FireflyConfig {
            ambient_color: Color::from(BLUE_300),
            ambient_brightness: 0.5,
            // Half-resolution lightmap with linear filtering: cheaper, and softens light edges
            // the way bevy_lit's blur did.
            lightmap_size: LightmapSize::Scaled(0.5),
            lightmap_filtering: true,
            // The game has no occluders, so shadow features are off.
            soft_shadows: false,
            z_sorting: false,
        }
    }
}

/// Target vertical view size in world units. The shown height snaps to the
/// nearest value that maps physical window pixels onto whole art texels.
/// 720 shows ~40x22 tiles at 1x on a 720p window; smaller values zoom in.
const VIEW_HEIGHT: f32 = 720.0;

/// Screen pixels per world unit; one art texel spans this many screen pixels.
#[derive(Resource, Clone, Copy)]
struct IntegerScale {
    steps: u32,
    seen_width: u32,
    seen_height: u32,
}

impl Default for IntegerScale {
    fn default() -> Self {
        Self {
            steps: 2,
            seen_width: 0,
            seen_height: 0,
        }
    }
}

/// Picks the integer scale nearest the target view whenever the window size
/// changes, so 1px tile lines sample evenly at any window size or OS scaling.
fn fit_integer_scale(
    window: Single<&Window>,
    mut projection: Single<&mut Projection, With<Camera>>,
    mut scale: ResMut<IntegerScale>,
) {
    let physical_width = window.resolution.physical_width();
    let physical_height = window.resolution.physical_height();
    if (physical_width, physical_height) == (scale.seen_width, scale.seen_height) {
        return;
    }
    scale.seen_width = physical_width;
    scale.seen_height = physical_height;
    scale.steps = ((physical_height as f32 / VIEW_HEIGHT).round().max(1.0)) as u32;
    let shown_height = physical_height as f32 / scale.steps as f32;
    let aspect = physical_width as f32 / physical_height as f32;
    if let Projection::Orthographic(ortho) = &mut **projection {
        ortho.scaling_mode = ScalingMode::Fixed {
            width: shown_height * aspect,
            height: shown_height,
        };
    }
}

const DECAY_RATE: f32 = 2.3; // f32::ln(10.0);
// 0.5 is middle of the two positions between the player and the aim position.
const TARGET_BIAS: f32 = 0.35;
// The camera will not go further than this distance from the player.
const CAMERA_DISTANCE_CONSTRAINT: f32 = 120.0;

fn follow_player_with_camera(
    player_transform: Single<&Transform, (With<Player>, Without<PlayerAim>, Without<Camera>)>,
    player_aim: Single<&Transform, With<PlayerAim>>,
    mut camera: Single<&mut Transform, (With<Camera>, Without<PlayerAim>, Without<Player>)>,
    time: Res<Time>,
    scale: Res<IntegerScale>,
) {
    let target = find_camera_target(
        player_transform.translation.xy(),
        player_aim.translation.xy(),
    )
    .extend(camera.translation.z);
    camera
        .translation
        .smooth_nudge(&target, DECAY_RATE, time.delta_secs());
    // Snap to whole screen pixels so the tilemap never sits at a fractional
    // offset, which shimmers 1px lines while moving.
    let step = 1.0 / scale.steps as f32;
    camera.translation.x = (camera.translation.x / step).round() * step;
    camera.translation.y = (camera.translation.y / step).round() * step;
}

/// Where the camera heads: [`TARGET_BIAS`] of the way from the player along `aim`, kept within
/// [`CAMERA_DISTANCE_CONSTRAINT`] of the player.
fn find_camera_target(player_position: Vec2, aim: Vec2) -> Vec2 {
    player_position + (aim * TARGET_BIAS).clamp_length_max(CAMERA_DISTANCE_CONSTRAINT)
}

/// Draws the camera target, its distance limit and the player's pull radius.
#[cfg(feature = "dev")]
fn draw_camera_debug_gizmos(
    player: Single<&Transform, (With<Player>, Without<PlayerAim>, Without<Camera>)>,
    player_aim: Single<&Transform, With<PlayerAim>>,
    mut gizmos: Gizmos<CameraGizmos>,
) {
    let player_position = player.translation.xy();
    let aim = player_aim.translation.xy();
    let unconstrained_target = player_position + aim * TARGET_BIAS;
    let target = find_camera_target(player_position, aim);

    gizmos
        .circle_2d(unconstrained_target, 5.0, ROSE_400.with_alpha(0.8))
        .resolution(64);
    gizmos
        .circle_2d(target, 10.0, SKY_400.with_alpha(0.8))
        .resolution(64);
    gizmos
        .circle_2d(
            player_position,
            CAMERA_DISTANCE_CONSTRAINT,
            SLATE_500.with_alpha(0.4),
        )
        .resolution(64);
}

/// A soft ellipse under a character's feet, `y_offset` below its center.
pub fn shadow(shadows: &Shadows, y_offset: f32) -> impl Scene {
    let mesh = shadows.character.handle.clone();
    let material = shadows.color.handle.clone();
    bsn! {
        Mesh2d(mesh)
        MeshMaterial2d<ColorMaterial>(material)
        Transform::from_xyz(0.0, y_offset, {ZLayer::SpriteBackground.z()})
    }
}

/// A point light with an inverse-square falloff and no bright core, the look every light in
/// the game shares.
pub fn point_light(color: Color, intensity: f32, radius: f32, falloff: f32) -> impl Scene {
    bsn! {
        PointLight2d {
            color,
            intensity,
            radius,
            falloff: Falloff::InverseSquare { intensity: falloff },
            core: LightCore::NONE,
        }
    }
}
