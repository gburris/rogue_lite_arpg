use std::fmt::Write as _;

use bevy::feathers::constants::{fonts, size};
use bevy::feathers::palette;
use bevy::feathers::rounded_corners::RoundedCorners;
use bevy::prelude::*;
use bevy::text::FontSourceTemplate;

use super::colors::{BLUE, awareness_dot};
use super::selection::Selection;
use super::widgets::{CORNER_RADIUS, TextTone, mono_font, mono_text, set_text_if_changed};
use crate::prelude::*;

/// Height of a tag's bottom edge above its enemy's center, in world units.
const TAG_OFFSET_ABOVE_ENEMY: f32 = 30.0;

const TAG_BACKGROUND_ALPHA: f32 = 0.95;

/// Below the workbench's panels, so tags pass under them.
const TAG_Z_INDEX: i32 = i32::MAX - 100;

/// Above the other tags, so the selected enemy's tag is never covered.
const SELECTED_TAG_Z_INDEX: i32 = TAG_Z_INDEX + 1;

/// The least room a tag keeps from the window's edges, in logical pixels.
const TAG_WINDOW_MARGIN: f32 = 4.0;

/// Pads the action line, since layout drops trailing ordinary spaces.
const NO_BREAK_SPACE: char = '\u{a0}';

/// Links a tag to the enemy it floats above.
#[derive(Component, Clone, Copy, Debug)]
#[relationship(relationship_target = EnemyTag)]
pub(super) struct EnemyTagOf {
    enemy: Entity,
}

/// The screen-space tag that floats above an enemy while the Tags layer is shown: a one-line
/// summary of what it is doing.
#[derive(Component, Debug)]
#[relationship_target(relationship = EnemyTagOf, linked_spawn)]
pub(super) struct EnemyTag(Entity);

/// The part of a tag's summary line that a text span shows.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SummarySpan {
    Motion,
    Action,
    Distance,
    DistanceUnit,
}

/// What an enemy's action slot holds, as its tag shows it.
#[derive(Clone, Copy, Debug)]
enum SlotAction {
    Empty,
    Idle,
    Use { action_key: ActionKey },
}

/// What a tag's summary line says about its enemy.
#[derive(Clone, Copy, Debug)]
struct TagSummary {
    motion_name: &'static str,
    slot_action: SlotAction,
    is_using_action: bool,
    action_name_width: usize,
    target_distance: Option<f32>,
}

/// Spawns a tag for each enemy that has none.
pub(super) fn spawn_enemy_tags(
    mut commands: Commands,
    enemies: Query<Entity, (With<Enemy>, Without<EnemyTag>)>,
) {
    for enemy in &enemies {
        commands.spawn_scene(enemy_tag(enemy));
    }
}

/// Refreshes each tag's summary, and outlines the selected enemy's tag.
pub(super) fn refresh_enemy_tags(
    mut tags: Query<(Entity, &EnemyTagOf, &mut BorderColor, &mut ZIndex)>,
    enemies: Query<(&Brain, Option<&RunningMotion>)>,
    wander_progress: Query<&WanderProgress>,
    known_targets: KnownTargets,
    actions: ActionStatus,
    selection: Selection,
    children: Query<&Children>,
    mut summary_spans: Query<(&SummarySpan, &mut TextSpan, &mut TextColor)>,
    mut text_buffer: Local<String>,
    mut action_name_buffer: Local<String>,
) {
    let selected_character = selection.selected_character();
    for (tag, tag_of, mut border_color, mut z_index) in &mut tags {
        let enemy = tag_of.enemy;
        let Ok((brain, running_motion)) = enemies.get(enemy) else {
            continue;
        };
        let is_selected = selected_character == Some(enemy);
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
        let slot_action = match brain.action() {
            None => SlotAction::Empty,
            Some(action) => action
                .key()
                .map_or(SlotAction::Idle, |action_key| SlotAction::Use {
                    action_key,
                }),
        };
        let summary = TagSummary {
            motion_name: describe_motion(brain, wander),
            slot_action,
            is_using_action: match slot_action {
                SlotAction::Use { action_key } => actions.is_using(enemy, action_key),
                SlotAction::Empty | SlotAction::Idle => false,
            },
            action_name_width: measure_longest_action_name(brain, &mut action_name_buffer),
            target_distance: known_targets.target(enemy).map(|target| target.distance()),
        };
        for tag_part in children.iter_descendants(tag) {
            if let Ok((&summary_span, mut text_span, mut text_color)) =
                summary_spans.get_mut(tag_part)
            {
                text_buffer.clear();
                let tone = write_summary_span(&mut text_buffer, summary_span, summary);
                set_text_if_changed(&mut text_span, &text_buffer);
                text_color.set_if_neq(TextColor(tone.color()));
            }
        }
    }
}

/// Moves each tag to just above its enemy on screen, after the camera has moved this frame, and
/// keeps it inside the window.
pub(super) fn place_tags_above_enemies(
    camera: Single<(&Camera, &GlobalTransform), With<Camera2d>>,
    enemies: Query<&GlobalTransform, With<Enemy>>,
    mut tags: Query<(
        &EnemyTagOf,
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
        let anchor = enemies.get(tag_of.enemy).ok().and_then(|enemy_transform| {
            let head = enemy_transform.translation() + Vec3::Y * TAG_OFFSET_ABOVE_ENEMY;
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

/// Removes the tags once the Tags layer is hidden.
pub(super) fn despawn_enemy_tags(mut commands: Commands, tags: Query<Entity, With<EnemyTagOf>>) {
    for tag in &tags {
        commands.entity(tag).despawn();
    }
}

fn enemy_tag(enemy: Entity) -> impl Scene {
    let tag_of = EnemyTagOf { enemy };
    bsn! {
        ~{tag_of}
        DespawnOnExit::<AppState>(AppState::Playing)
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            top: px(0),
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
                @awareness_dot(enemy)
                --
                Node {
                    flex_direction: FlexDirection::Column,
                }
                Pickable::IGNORE
                Children [
                    @mono_text(size::SMALL_FONT)
                    Children [ @summary_span(SummarySpan::Motion) ]
                    --
                    @mono_text(size::SMALL_FONT)
                    Children [ @summary_span(SummarySpan::Action) ]
                ]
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

/// Writes the text of `summary_span` into `text`, and returns its tone.
fn write_summary_span(
    text: &mut String,
    summary_span: SummarySpan,
    summary: TagSummary,
) -> TextTone {
    match summary_span {
        SummarySpan::Motion => {
            text.push_str(summary.motion_name);
            TextTone::Bright
        }
        SummarySpan::Action => {
            let tone = match summary.slot_action {
                SlotAction::Empty | SlotAction::Idle => {
                    text.push('-');
                    TextTone::Dim
                }
                SlotAction::Use { action_key } => {
                    let _ = write!(text, "{action_key}");
                    if summary.is_using_action {
                        TextTone::Bright
                    } else {
                        TextTone::Main
                    }
                }
            };
            let padding = summary
                .action_name_width
                .saturating_sub(text.chars().count());
            text.extend(std::iter::repeat_n(NO_BREAK_SPACE, padding));
            tone
        }
        SummarySpan::Distance => {
            if let Some(distance) = summary.target_distance {
                let _ = write!(text, "{distance:.0}");
            }
            TextTone::Bright
        }
        SummarySpan::DistanceUnit => {
            if summary.target_distance.is_some() {
                text.push_str("px");
            }
            TextTone::Dim
        }
    }
}

/// The length of the longest action name among `brain`'s behaviors, measured by writing each
/// into `name_buffer`.
fn measure_longest_action_name(brain: &Brain, name_buffer: &mut String) -> usize {
    let mut longest = 0;
    for behavior in brain.definition().behaviors {
        if let Some(action) = behavior.action
            && let Some(action_key) = action.key()
        {
            name_buffer.clear();
            let _ = write!(name_buffer, "{action_key}");
            longest = longest.max(name_buffer.chars().count());
        }
    }
    longest
}

/// One word for what the enemy is doing: its motion, with a wanderer's walk or rest.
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
