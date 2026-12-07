use std::fmt::Write as _;

use bevy::feathers::constants::{fonts, size};
use bevy::feathers::containers::flex_spacer;
use bevy::feathers::palette;
use bevy::feathers::rounded_corners::RoundedCorners;
use bevy::prelude::*;
use bevy::text::FontSourceTemplate;
use bevy::transform::TransformSystems;
use bevy::ui::UiSystems;

use super::colors::{BLUE, GRAY, awareness_dot, motion_color};
use super::cooldown_wheel::CooldownWheelRow;
use super::layers::{DebugLayer, layer_is_shown};
use super::selection::Selection;
use super::widgets::{CORNER_RADIUS, TextTone, mono_font, mono_text, set_text_if_changed};
use crate::prelude::*;

/// Height of a tag's bottom edge above its character's center, in world units.
const TAG_OFFSET_ABOVE_CHARACTER: f32 = 30.0;

const TAG_BACKGROUND_ALPHA: f32 = 0.95;

/// Below the workbench's panels, so tags pass under them.
const TAG_Z_INDEX: i32 = i32::MAX - 100;

/// Above the other tags, so the selected character's tag is never covered.
const SELECTED_TAG_Z_INDEX: i32 = TAG_Z_INDEX + 1;

/// Room for the longest motion name and a three-digit distance, so a tag keeps its width as its
/// motion changes.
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
/// motion, its distance to its target and its cooldown wheels.
#[derive(Component, Debug)]
#[relationship_target(relationship = CharacterTagOf, linked_spawn)]
pub(super) struct CharacterTag(Entity);

/// The part of a tag's summary line that a text span shows.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SummarySpan {
    Motion,
    Distance,
    DistanceUnit,
}

/// What a tag's summary line says about its character.
#[derive(Clone, Copy, Debug)]
struct TagSummary {
    motion_name: &'static str,
    motion_color: Color,
    target_distance: Option<f32>,
}

/// Spawns a tag for each character that has none.
pub(super) fn spawn_character_tags(
    mut commands: Commands,
    characters: Query<Entity, (With<Brain>, Without<CharacterTag>)>,
) {
    for character in &characters {
        commands.spawn_scene(character_tag(character));
    }
}

/// Refreshes each tag's summary, and outlines the selected character's tag.
pub(super) fn refresh_character_tags(
    mut tags: Query<(Entity, &CharacterTagOf, &mut BorderColor, &mut ZIndex)>,
    characters: Query<(&Brain, Option<&RunningMotion>)>,
    wander_progress: Query<&WanderProgress>,
    known_targets: KnownTargets,
    selection: Selection,
    children: Query<&Children>,
    mut summary_spans: Query<(&SummarySpan, &mut TextSpan, &mut TextColor)>,
    mut text_buffer: Local<String>,
) {
    let selected_character = selection.selected_character();
    for (tag, tag_of, mut border_color, mut z_index) in &mut tags {
        let character = tag_of.character();
        let Ok((brain, running_motion)) = characters.get(character) else {
            continue;
        };
        let is_selected = selected_character == Some(character);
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
        let wander = running_motion
            .and_then(|running_motion| wander_progress.get(running_motion.get()).ok());
        let summary = TagSummary {
            motion_name: describe_motion(brain, wander),
            motion_color: brain.motion().map_or(GRAY, motion_color).bright,
            target_distance: known_targets
                .target(character)
                .map(|target| target.distance()),
        };
        for tag_part in children.iter_descendants(tag) {
            if let Ok((&summary_span, mut text_span, mut text_color)) =
                summary_spans.get_mut(tag_part)
            {
                text_buffer.clear();
                let color = write_summary_span(&mut text_buffer, summary_span, summary);
                set_text_if_changed(&mut text_span, &text_buffer);
                text_color.set_if_neq(TextColor(color));
            }
        }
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
            flex_direction: FlexDirection::Column,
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
        Children [
            Node {
                align_items: AlignItems::Center,
                column_gap: px(5),
            }
            Pickable::IGNORE
            Children [
                @awareness_dot(character)
                --
                @mono_text(size::SMALL_FONT)
                Children [ @summary_span(SummarySpan::Motion) ]
                --
                @flex_spacer()
                --
                @mono_text(size::SMALL_FONT)
                Node {
                    margin: UiRect::left(px(4)),
                }
                Children [
                    @summary_span(SummarySpan::Distance)
                    --
                    @summary_span(SummarySpan::DistanceUnit)
                    TextFont {
                        font: FontSourceTemplate::Handle(fonts::REGULAR),
                    }
                ]
            ]
            --
            CooldownWheelRow
            Node {
                column_gap: px(6),
            }
            Pickable::IGNORE
        ]
    }
}

fn summary_span(summary_span: SummarySpan) -> impl Scene {
    bsn! {
        ~{summary_span}
        TextSpan("")
        @mono_font(size::SMALL_FONT)
        TextColor({TextTone::Main.color()})
    }
}

/// Writes the text of `summary_span` into `text`, and returns its color.
fn write_summary_span(text: &mut String, summary_span: SummarySpan, summary: TagSummary) -> Color {
    match summary_span {
        SummarySpan::Motion => {
            text.push_str(summary.motion_name);
            summary.motion_color
        }
        SummarySpan::Distance => {
            if let Some(distance) = summary.target_distance {
                let _ = write!(text, "{distance:.0}");
            }
            TextTone::Bright.color()
        }
        SummarySpan::DistanceUnit => {
            if summary.target_distance.is_some() {
                text.push_str("px");
            }
            TextTone::Dim.color()
        }
    }
}

/// One word for what the character is doing: its motion, with a wanderer's walk or rest.
fn describe_motion(brain: &Brain, wander: Option<&WanderProgress>) -> &'static str {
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
