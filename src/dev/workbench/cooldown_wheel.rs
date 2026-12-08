use std::f32::consts::TAU;

use bevy::feathers::constants::size;
use bevy::prelude::*;

use super::colors::{GRAY, fade, motion_color};
use super::inspector::ACTION_LINGER_SECONDS;
use super::layers::{DebugLayer, LayerSettings};
use super::selection::Selection;
use super::tags::CharacterTagOf;
use super::widgets::{TextTone, mono_text, set_text_if_changed};
use crate::prelude::*;

/// Width and height of a cooldown wheel's disc.
const WHEEL_DISC_SIZE: Val = Val::Px(11.0);

/// How far a wheel's disc sits above the middle of its label, in logical pixels. It then centers
/// on the label's capitals rather than on its line, which leaves room below for descenders.
const WHEEL_DISC_RAISE: f32 = 1.5;

/// The color of the part of a wheel's disc for the wait still left.
const WHEEL_WAITING_COLOR: Color = Color::srgba(1.0, 1.0, 1.0, 0.12);

/// A small disc that fills clockwise from the top as its source's cooldown runs out, with the
/// source's name beside it. Its outline and name turn white while the source is in use.
///
/// A character's tag holds the wheel of its running motion, named in the motion's color, then one
/// per action source with a cooldown and one per other motion source still cooling down. The
/// running motion's wheel is solid while that motion has no cooldown, and empty and unoutlined
/// while no motion runs.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct CooldownWheel {
    source_key: WheelSourceKey,
}

/// The disc of a [`CooldownWheel`].
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct CooldownWheelDisc;

/// The name beside a [`CooldownWheel`]'s disc.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct CooldownWheelLabel;

/// Keeps an action source's wheel white for a moment after a use takes effect; see
/// [`ACTION_LINGER_SECONDS`].
#[derive(Component, Clone, Debug, Deref, DerefMut)]
pub(super) struct UseFlash(Timer);

/// The key of the source a [`CooldownWheel`] shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WheelSourceKey {
    RunningMotion,
    Action { action_key: ActionKey },
    Motion { motion_key: MotionKey },
}

/// What a [`CooldownWheel`] shows of its source.
#[derive(Clone, Copy, Debug)]
pub(super) struct CooldownWheelSummary {
    source_key: WheelSourceKey,
    source: Option<Entity>,
    fraction_remaining: f32,
    is_in_use: bool,
}

impl CooldownWheelSummary {
    fn outline_color(self) -> Color {
        if self.is_in_use {
            Color::WHITE
        } else {
            Color::NONE
        }
    }

    fn label_color(self, running_motion: RunningMotionLabel) -> Color {
        match self.source_key {
            WheelSourceKey::RunningMotion => running_motion.color,
            WheelSourceKey::Action { .. } | WheelSourceKey::Motion { .. } => {
                if self.is_in_use {
                    TextTone::Bright.color()
                } else if self.fraction_remaining > 0.0 {
                    TextTone::Dim.color()
                } else {
                    TextTone::Main.color()
                }
            }
        }
    }
}

/// The name and color of a character's running motion wheel.
#[derive(Clone, Copy, Debug)]
struct RunningMotionLabel {
    name: &'static str,
    color: Color,
}

/// Refreshes each tag's cooldown wheels, rebuilding them when its character's sources or running
/// motion change.
pub(super) fn refresh_cooldown_wheels(
    mut commands: Commands,
    virtual_time: Res<Time<Virtual>>,
    tags: Query<(Entity, &CharacterTagOf, Option<&Children>)>,
    characters: Query<(&Brain, Option<&MotionSources>, Option<&RunningMotion>)>,
    motion_sources: Query<(&MotionKey, Option<&Cooldown>)>,
    wander_progress: Query<&WanderProgress>,
    items: Query<&Item>,
    use_flashes: Query<(), With<UseFlash>>,
    actions: ActionStatus,
    selection: Selection,
    children: Query<&Children>,
    wheels: Query<&CooldownWheel>,
    mut discs: Query<(&mut BackgroundGradient, &mut BorderColor), With<CooldownWheelDisc>>,
    mut labels: Query<(&mut Text, &mut TextColor), With<CooldownWheelLabel>>,
    mut summaries: Local<Vec<CooldownWheelSummary>>,
) {
    let now = virtual_time.elapsed_secs();
    for (tag, tag_of, tag_children) in &tags {
        let character = tag_of.character();
        let Ok((brain, character_motion_sources, running_motion)) = characters.get(character)
        else {
            continue;
        };
        let emphasis = selection.emphasis(character);
        let running_motion_key = brain.motion();
        let wander = running_motion
            .and_then(|running_motion| wander_progress.get(running_motion.get()).ok());
        let running_motion_label = RunningMotionLabel {
            name: describe_motion(running_motion_key, wander),
            color: running_motion_key.map_or(GRAY, motion_color).bright,
        };
        let running_motion_wheel = summarize_running_motion_wheel(
            running_motion_key,
            character_motion_sources,
            &motion_sources,
            now,
        );
        let action_wheels = actions
            .list_sources(character)
            .filter(|source_info| source_info.cooldown.seconds() > 0.0)
            .map(|source_info| CooldownWheelSummary {
                source_key: WheelSourceKey::Action {
                    action_key: source_info.key,
                },
                source: Some(source_info.source),
                fraction_remaining: source_info.cooldown.fraction_remaining(now),
                is_in_use: source_info.is_in_use || use_flashes.contains(source_info.source),
            });
        let motion_wheels = character_motion_sources
            .into_iter()
            .flat_map(MotionSources::iter)
            .filter_map(|source| {
                let (&motion_key, cooldown) = motion_sources.get(source).ok()?;
                let fraction_remaining = cooldown?.fraction_remaining(now);
                (fraction_remaining > 0.0 && running_motion_key != Some(motion_key)).then_some(
                    CooldownWheelSummary {
                        source_key: WheelSourceKey::Motion { motion_key },
                        source: Some(source),
                        fraction_remaining,
                        is_in_use: false,
                    },
                )
            });
        summaries.clear();
        summaries.push(running_motion_wheel);
        summaries.extend(action_wheels.chain(motion_wheels));
        let tag_wheels = tag_children.map_or(&[][..], |tag_wheels| &tag_wheels[..]);
        let wheels_match_sources = tag_wheels.len() == summaries.len()
            && tag_wheels
                .iter()
                .zip(summaries.iter())
                .all(|(&wheel, summary)| {
                    wheels
                        .get(wheel)
                        .is_ok_and(|wheel| wheel.source_key == summary.source_key)
                });
        if !wheels_match_sources {
            commands.entity(tag).despawn_related::<Children>();
            for &summary in &*summaries {
                let name = name_wheel_source(summary, running_motion_label, &items);
                commands.spawn_scene(cooldown_wheel(
                    tag,
                    summary,
                    name,
                    running_motion_label,
                    emphasis,
                ));
            }
            continue;
        }
        for (&wheel, &summary) in tag_wheels.iter().zip(summaries.iter()) {
            for wheel_part in children.iter_descendants(wheel) {
                if let Ok((mut gradient, mut border)) = discs.get_mut(wheel_part) {
                    fill_wheel_disc(&mut gradient, summary.fraction_remaining, emphasis);
                    border.set_if_neq(BorderColor::all(fade(summary.outline_color(), emphasis)));
                } else if let Ok((mut label_text, mut label_color)) = labels.get_mut(wheel_part) {
                    if summary.source_key == WheelSourceKey::RunningMotion {
                        set_text_if_changed(&mut label_text, running_motion_label.name);
                    }
                    let color = fade(summary.label_color(running_motion_label), emphasis);
                    label_color.set_if_neq(TextColor(color));
                }
            }
        }
    }
}

fn summarize_running_motion_wheel(
    running_motion_key: Option<MotionKey>,
    character_motion_sources: Option<&MotionSources>,
    motion_sources: &Query<(&MotionKey, Option<&Cooldown>)>,
    now: f32,
) -> CooldownWheelSummary {
    let running_motion_source = running_motion_key.and_then(|running_motion_key| {
        character_motion_sources
            .into_iter()
            .flat_map(MotionSources::iter)
            .find(|&source| {
                motion_sources
                    .get(source)
                    .is_ok_and(|(&motion_key, _)| motion_key == running_motion_key)
            })
    });
    let running_cooldown = running_motion_source
        .and_then(|source| motion_sources.get(source).ok())
        .and_then(|(_, cooldown)| cooldown)
        .filter(|cooldown| cooldown.seconds() > 0.0);
    CooldownWheelSummary {
        source_key: WheelSourceKey::RunningMotion,
        source: running_motion_source,
        fraction_remaining: match (running_motion_key, running_cooldown) {
            (None, _) => 1.0,
            (Some(_), None) => 0.0,
            (Some(_), Some(cooldown)) => cooldown.fraction_remaining(now),
        },
        is_in_use: running_motion_key.is_some(),
    }
}

pub(super) fn plugin(app: &mut App) {
    app.add_observer(on_action_took_effect)
        .add_systems(Update, tick_use_flashes.in_set(InGameSystems::HudOverlay));
}

/// Starts a [`UseFlash`] on the action source of each use that takes effect for a character with a
/// brain, while the Activity layer is shown.
fn on_action_took_effect(
    took_effect: On<ActionTookEffect>,
    mut commands: Commands,
    layer_settings: Res<LayerSettings>,
    brains: Query<(), With<Brain>>,
) {
    if layer_settings.shows(DebugLayer::Activity) && brains.contains(took_effect.holder) {
        commands
            .entity(took_effect.source)
            .try_insert(UseFlash(Timer::from_seconds(
                ACTION_LINGER_SECONDS,
                TimerMode::Once,
            )));
    }
}

/// Removes each [`UseFlash`] once it has run out.
fn tick_use_flashes(
    mut commands: Commands,
    time: Res<Time>,
    mut use_flashes: Query<(Entity, &mut UseFlash)>,
) {
    for (source, mut use_flash) in &mut use_flashes {
        if use_flash.tick(time.delta()).is_finished() {
            commands.entity(source).try_remove::<UseFlash>();
        }
    }
}

fn cooldown_wheel(
    tag: Entity,
    summary: CooldownWheelSummary,
    name: String,
    running_motion_label: RunningMotionLabel,
    emphasis: f32,
) -> impl Scene {
    let source_key = summary.source_key;
    let gradient = BackgroundGradient::from(ConicGradient::new(
        UiPosition::CENTER,
        build_wheel_disc_stops(summary.fraction_remaining, emphasis).to_vec(),
    ));
    let outline = fade(summary.outline_color(), emphasis);
    let label_color = fade(summary.label_color(running_motion_label), emphasis);
    bsn! {
        ~{CooldownWheel { source_key }}
        ChildOf(tag)
        Node {
            align_items: AlignItems::Center,
            column_gap: px(3),
        }
        Pickable::IGNORE
        Children [
            CooldownWheelDisc
            Node {
                top: px({-WHEEL_DISC_RAISE}),
                width: WHEEL_DISC_SIZE,
                height: WHEEL_DISC_SIZE,
                border: px(1),
                border_radius: BorderRadius::MAX,
            }
            ~{gradient}
            BorderColor::all(outline)
            Pickable::IGNORE
            --
            @mono_text(size::EXTRA_SMALL_FONT)
            CooldownWheelLabel
            Text({name})
            TextColor(label_color)
        ]
    }
}

/// The name a wheel shows: the running motion, the equipped item's kind, the ability or the
/// motion.
fn name_wheel_source(
    summary: CooldownWheelSummary,
    running_motion_label: RunningMotionLabel,
    items: &Query<&Item>,
) -> String {
    match summary.source_key {
        WheelSourceKey::RunningMotion => running_motion_label.name.to_owned(),
        WheelSourceKey::Action {
            action_key: ActionKey::Equipped(equipment_slot),
        } => summary
            .source
            .and_then(|source| items.get(source).ok())
            .map_or_else(
                || equipment_slot.to_string(),
                |item| item.kind.name().to_owned(),
            ),
        WheelSourceKey::Action {
            action_key: action_key @ ActionKey::Ability(_),
        } => action_key.to_string(),
        WheelSourceKey::Motion { motion_key } => motion_key.name().to_owned(),
    }
}

/// One word for what the character is doing: its motion, with a wanderer's walk or rest.
fn describe_motion(motion: Option<MotionKey>, wander: Option<&WanderProgress>) -> &'static str {
    match motion {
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

/// The stops that fill a wheel disc clockwise from the top for the share of the wait that has
/// passed.
fn build_wheel_disc_stops(fraction_remaining: f32, emphasis: f32) -> [AngularColorStop; 4] {
    let passed_angle = TAU * (1.0 - fraction_remaining);
    let passed = fade(TextTone::Main.color(), emphasis);
    let waiting = fade(WHEEL_WAITING_COLOR, emphasis);
    [
        AngularColorStop::new(passed, 0.0),
        AngularColorStop::new(passed, passed_angle),
        AngularColorStop::new(waiting, passed_angle),
        AngularColorStop::new(waiting, TAU),
    ]
}

/// Fills a wheel disc for `fraction_remaining`, changing its gradient only when the fill does.
fn fill_wheel_disc(gradient: &mut Mut<BackgroundGradient>, fraction_remaining: f32, emphasis: f32) {
    let stops = build_wheel_disc_stops(fraction_remaining, emphasis);
    if let [Gradient::Conic(conic)] = &gradient.0[..]
        && conic.stops == stops
    {
        return;
    }
    if let [Gradient::Conic(conic)] = &mut gradient.0[..] {
        conic.stops.clear();
        conic.stops.extend(stops);
    } else {
        **gradient =
            BackgroundGradient::from(ConicGradient::new(UiPosition::CENTER, stops.to_vec()));
    }
}
