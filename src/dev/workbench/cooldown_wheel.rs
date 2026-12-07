use std::f32::consts::TAU;

use bevy::feathers::constants::size;
use bevy::prelude::*;

use super::colors::fade;
use super::layers::{DebugLayer, LayerSettings};
use super::selection::Selection;
use super::tags::CharacterTagOf;
use super::widgets::{TextTone, mono_text};
use crate::prelude::*;

/// Width and height of a cooldown wheel's disc.
const WHEEL_DISC_SIZE: Val = Val::Px(11.0);

/// How far a wheel's disc sits above the middle of its label, in logical pixels. It then centers
/// on the label's capitals rather than on its line, which leaves room below for descenders.
const WHEEL_DISC_RAISE: f32 = 1.5;

/// The color of the part of a wheel's disc for the wait still left.
const WHEEL_WAITING_COLOR: Color = Color::srgba(1.0, 1.0, 1.0, 0.12);

/// How long a wheel stays white after its use takes effect, so that an instant use, which ends
/// the moment it starts, still shows.
const USE_FLASH_SECONDS: f32 = 0.2;

/// The row of a character's tag that holds one [`CooldownWheel`] per motion or action source with a
/// cooldown.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct CooldownWheelRow;

/// A small disc that fills clockwise from the top as its source's cooldown runs out, with the
/// source's name beside it. Its outline and name turn white while the source is in use.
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
/// [`USE_FLASH_SECONDS`].
#[derive(Component, Clone, Debug, Deref, DerefMut)]
pub(super) struct UseFlash(Timer);

/// The key of the source a [`CooldownWheel`] shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WheelSourceKey {
    Action { action_key: ActionKey },
    Motion { motion_key: MotionKey },
}

/// What a [`CooldownWheel`] shows of its source.
#[derive(Clone, Copy, Debug)]
pub(super) struct CooldownWheelSummary {
    source_key: WheelSourceKey,
    source: Entity,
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

    fn label_tone(self) -> TextTone {
        if self.is_in_use {
            TextTone::Bright
        } else if self.fraction_remaining > 0.0 {
            TextTone::Dim
        } else {
            TextTone::Main
        }
    }
}

/// Refreshes each tag's cooldown wheels, rebuilding the row when its character's sources change.
pub(super) fn refresh_cooldown_wheels(
    mut commands: Commands,
    virtual_time: Res<Time<Virtual>>,
    tags: Query<(Entity, &CharacterTagOf)>,
    characters: Query<(Option<&MotionSources>, Option<&RunningMotion>)>,
    motion_sources: Query<(&MotionKey, &Cooldown)>,
    motion_keys: Query<&MotionKey>,
    items: Query<&Item>,
    use_flashes: Query<(), With<UseFlash>>,
    actions: ActionStatus,
    selection: Selection,
    children: Query<&Children>,
    wheel_rows: Query<Option<&Children>, With<CooldownWheelRow>>,
    wheels: Query<&CooldownWheel>,
    mut discs: Query<(&mut BackgroundGradient, &mut BorderColor), With<CooldownWheelDisc>>,
    mut labels: Query<&mut TextColor, With<CooldownWheelLabel>>,
    mut summaries: Local<Vec<CooldownWheelSummary>>,
) {
    let now = virtual_time.elapsed_secs();
    for (tag, tag_of) in &tags {
        let character = tag_of.character();
        let Ok((character_motion_sources, running_motion)) = characters.get(character) else {
            continue;
        };
        let Some((row, row_children)) = children
            .iter_descendants(tag)
            .find_map(|part| Some((part, wheel_rows.get(part).ok()?)))
        else {
            continue;
        };
        let running_motion_key = running_motion
            .and_then(|running_motion| motion_keys.get(running_motion.get()).ok())
            .copied();
        let action_wheels = actions
            .list_sources(character)
            .filter(|source_info| source_info.cooldown.seconds() > 0.0)
            .map(|source_info| CooldownWheelSummary {
                source_key: WheelSourceKey::Action {
                    action_key: source_info.key,
                },
                source: source_info.source,
                fraction_remaining: source_info.cooldown.fraction_remaining(now),
                is_in_use: source_info.is_in_use || use_flashes.contains(source_info.source),
            });
        let motion_wheels = character_motion_sources
            .into_iter()
            .flat_map(MotionSources::iter)
            .filter_map(|source| {
                let (&motion_key, cooldown) = motion_sources.get(source).ok()?;
                (cooldown.seconds() > 0.0).then(|| CooldownWheelSummary {
                    source_key: WheelSourceKey::Motion { motion_key },
                    source,
                    fraction_remaining: cooldown.fraction_remaining(now),
                    is_in_use: running_motion_key == Some(motion_key),
                })
            });
        summaries.clear();
        summaries.extend(action_wheels.chain(motion_wheels));
        let row_wheels = row_children.map_or(&[][..], |row_wheels| &row_wheels[..]);
        let wheels_match_sources = row_wheels.len() == summaries.len()
            && row_wheels
                .iter()
                .zip(summaries.iter())
                .all(|(&wheel, summary)| {
                    wheels
                        .get(wheel)
                        .is_ok_and(|wheel| wheel.source_key == summary.source_key)
                });
        if !wheels_match_sources {
            commands.entity(row).despawn_related::<Children>();
            for &summary in &*summaries {
                let name = name_wheel_source(summary, &items);
                commands.spawn_scene(cooldown_wheel(row, summary.source_key, name));
            }
            continue;
        }
        let emphasis = selection.emphasis(character);
        for (&wheel, &summary) in row_wheels.iter().zip(summaries.iter()) {
            for wheel_part in children.iter_descendants(wheel) {
                if let Ok((mut gradient, mut border)) = discs.get_mut(wheel_part) {
                    fill_wheel_disc(&mut gradient, summary.fraction_remaining, emphasis);
                    border.set_if_neq(BorderColor::all(fade(summary.outline_color(), emphasis)));
                } else if let Ok(mut label_color) = labels.get_mut(wheel_part) {
                    let color = fade(summary.label_tone().color(), emphasis);
                    label_color.set_if_neq(TextColor(color));
                }
            }
        }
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
                USE_FLASH_SECONDS,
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

fn cooldown_wheel(row: Entity, source_key: WheelSourceKey, name: String) -> impl Scene {
    bsn! {
        ~{CooldownWheel { source_key }}
        ChildOf(row)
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
            BackgroundGradient
            BorderColor::all(Color::NONE)
            Pickable::IGNORE
            --
            @mono_text(size::EXTRA_SMALL_FONT)
            CooldownWheelLabel
            Text({name})
        ]
    }
}

/// The name a wheel shows: the equipped item's kind, the ability or the motion.
fn name_wheel_source(summary: CooldownWheelSummary, items: &Query<&Item>) -> String {
    match summary.source_key {
        WheelSourceKey::Action {
            action_key: ActionKey::Equipped(equipment_slot),
        } => items.get(summary.source).map_or_else(
            |_| equipment_slot.to_string(),
            |item| item.kind.name().to_owned(),
        ),
        WheelSourceKey::Action {
            action_key: action_key @ ActionKey::Ability(_),
        } => action_key.to_string(),
        WheelSourceKey::Motion { motion_key } => motion_key.name().to_owned(),
    }
}

/// Fills a wheel disc clockwise from the top for the share of the wait that has passed, changing
/// its gradient only when the fill does.
fn fill_wheel_disc(gradient: &mut Mut<BackgroundGradient>, fraction_remaining: f32, emphasis: f32) {
    let passed_angle = TAU * (1.0 - fraction_remaining);
    let passed = fade(TextTone::Main.color(), emphasis);
    let waiting = fade(WHEEL_WAITING_COLOR, emphasis);
    let stops = [
        AngularColorStop::new(passed, 0.0),
        AngularColorStop::new(passed, passed_angle),
        AngularColorStop::new(waiting, passed_angle),
        AngularColorStop::new(waiting, TAU),
    ];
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
