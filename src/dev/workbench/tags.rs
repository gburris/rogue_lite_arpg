use bevy::feathers::palette;
use bevy::feathers::rounded_corners::RoundedCorners;
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use bevy::ui::UiSystems;

use super::colors::BLUE;
use super::layers::{DebugLayer, layer_is_shown};
use super::selection::Selection;
use super::widgets::CORNER_RADIUS;
use crate::prelude::*;

/// Height of a tag's bottom edge above its character's center, in world units.
const TAG_OFFSET_ABOVE_CHARACTER: f32 = 30.0;

const TAG_BACKGROUND_ALPHA: f32 = 0.95;

/// Below the workbench's panels, so tags pass under them.
const TAG_Z_INDEX: i32 = i32::MAX - 100;

/// Above the other tags, so the selected character's tag is never covered.
const SELECTED_TAG_Z_INDEX: i32 = TAG_Z_INDEX + 1;

/// The least width of a tag, so it keeps its width as its running motion changes unless two wheels
/// with long names share a row. Its columns share whatever room their wheels leave.
const TAG_MIN_WIDTH: Val = Val::Px(160.0);

/// The least room a tag keeps from the window's edges, in logical pixels.
const TAG_WINDOW_MARGIN: f32 = 4.0;

/// Links a tag to the character it floats above.
#[derive(Component, Clone, Copy, Debug)]
#[relationship(relationship_target = CharacterTag)]
pub(super) struct CharacterTagOf {
    character: Entity,
}

impl CharacterTagOf {
    pub(super) fn character(self) -> Entity {
        self.character
    }
}

/// The screen-space tag that floats above a character while the Activity layer is shown: its
/// cooldown wheels, two to a row.
#[derive(Component, Debug)]
#[relationship_target(relationship = CharacterTagOf, linked_spawn)]
pub(super) struct CharacterTag(Entity);

/// Spawns a tag for each character that has none.
pub(super) fn spawn_character_tags(
    mut commands: Commands,
    characters: Query<Entity, (With<Brain>, Without<CharacterTag>)>,
) {
    for character in &characters {
        commands.spawn_scene(character_tag(character));
    }
}

/// Outlines the selected character's tag and raises it above the others.
pub(super) fn refresh_character_tags(
    mut tags: Query<(&CharacterTagOf, &mut BorderColor, &mut ZIndex)>,
    selection: Selection,
) {
    let selected_character = selection.selected_character();
    for (tag_of, mut border_color, mut z_index) in &mut tags {
        let is_selected = selected_character == Some(tag_of.character());
        let border = if is_selected {
            BLUE.base
        } else {
            palette::WARM_GRAY_1
        };
        border_color.set_if_neq(BorderColor::all(border));
        let tag_z_index = if is_selected {
            SELECTED_TAG_Z_INDEX
        } else {
            TAG_Z_INDEX
        };
        z_index.set_if_neq(ZIndex(tag_z_index));
    }
}

pub(super) fn plugin(app: &mut App) {
    // After the camera follows the player and before UI layout, so tags never trail the camera.
    app.add_systems(
        PostUpdate,
        place_tags_above_characters
            .after(TransformSystems::Propagate)
            .before(UiSystems::Layout)
            .run_if(layer_is_shown(DebugLayer::Activity)),
    );
}

/// Moves each tag to just above its character on screen, after the camera has moved this frame, and
/// keeps it inside the window.
fn place_tags_above_characters(
    camera: Single<(&Camera, &GlobalTransform), With<Camera2d>>,
    characters: Query<&GlobalTransform, With<Brain>>,
    mut tags: Query<(
        &CharacterTagOf,
        &ComputedNode,
        &mut UiTransform,
        &mut Visibility,
    )>,
) {
    let (camera, camera_transform) = *camera;
    let Some(viewport_size) = camera.logical_viewport_size() else {
        return;
    };
    for (tag_of, computed_node, mut ui_transform, mut visibility) in &mut tags {
        let anchor = characters
            .get(tag_of.character())
            .ok()
            .and_then(|character_transform| {
                let head = character_transform.translation() + Vec3::Y * TAG_OFFSET_ABOVE_CHARACTER;
                camera.world_to_viewport(camera_transform, head).ok()
            });
        let size = computed_node.size() * computed_node.inverse_scale_factor();
        let Some(anchor) = anchor.filter(|_| size.x > 0.0) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let max_top_left = viewport_size - size - TAG_WINDOW_MARGIN;
        let top_left = (anchor - Vec2::new(size.x / 2.0, size.y))
            .min(max_top_left)
            .max(Vec2::splat(TAG_WINDOW_MARGIN))
            .round();
        let translation = Val2::px(top_left.x, top_left.y);
        if ui_transform.translation != translation {
            ui_transform.translation = translation;
        }
        visibility.set_if_neq(Visibility::Inherited);
    }
}

/// Removes the tags once the Activity layer is hidden.
pub(super) fn despawn_character_tags(
    mut commands: Commands,
    tags: Query<Entity, With<CharacterTagOf>>,
) {
    for tag in &tags {
        commands.entity(tag).despawn();
    }
}

fn character_tag(character: Entity) -> impl Scene {
    let tag_of = CharacterTagOf { character };
    bsn! {
        ~{tag_of}
        DespawnOnExit::<AppState>(AppState::Playing)
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            top: px(0),
            min_width: TAG_MIN_WIDTH,
            display: Display::Grid,
            grid_template_columns: {vec![RepeatedGridTrack::auto(2)]},
            column_gap: px(6),
            row_gap: px(3),
            padding: UiRect::axes(px(6), px(3)),
            border: px(1),
            border_radius: {RoundedCorners::All.to_border_radius(CORNER_RADIUS)},
        }
        BackgroundColor({palette::GRAY_0.with_alpha(TAG_BACKGROUND_ALPHA)})
        BorderColor::all(palette::WARM_GRAY_1)
        UiTransform
        Visibility::Hidden
        Pickable::IGNORE
        ZIndex(TAG_Z_INDEX)
    }
}
