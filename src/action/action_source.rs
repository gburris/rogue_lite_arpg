use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::action_use::{
    ActionInUseOf, ActionSourceInUse, ActionSourceInUseOf, ActionUse, ActionsInUse, StopAction,
};
use crate::prelude::*;

/// Something a character uses through [`ActionCommands`]: one of its abilities or an equipped item.
/// Optional components beside it, such as [`ActionWindup`] or [`ManaCost`], shape each use. Its own
/// [`ActionTookEffect`] observer carries out the effect.
#[derive(Component, Clone, Copy, Debug, Default)]
#[require(Cooldown, ActionUseStyle)]
pub struct ActionSource;

/// Names an [`ActionSource`] of a character: the item equipped in a slot, or one of its abilities
/// by kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActionKey {
    Equipped(EquipmentSlot),
    Ability(Ability),
}

impl ActionKey {
    /// The item equipped in the mainhand.
    pub const MAINHAND: Self = Self::Equipped(EquipmentSlot::Mainhand);
    /// The item equipped in the offhand.
    pub const OFFHAND: Self = Self::Equipped(EquipmentSlot::Offhand);
}

impl std::fmt::Display for ActionKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Equipped(equipment_slot) => write!(formatter, "{equipment_slot}"),
            Self::Ability(ability) => write!(formatter, "{ability:?}"),
        }
    }
}

/// Marks an action source whose use is an attack, like a swing, a cast or a bite.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Attack;

/// A kind of item the holder must carry to use this action source, such as a heal's potion.
#[derive(Component, Clone, Copy, Debug, Deref)]
pub struct RequiredItem(pub ItemKind);

/// How a use ends once it takes effect.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub enum ActionUseStyle {
    /// Ends the moment it takes effect, like a heal or a tome's spell.
    #[default]
    Instant,
    /// Plays out for `seconds` after it takes effect, then ends, like a sword swing or a staff
    /// cast.
    Timed { seconds: f32 },
    /// Lasts until it is stopped, like a shield block.
    Sustained,
}

impl ActionUseStyle {
    /// Whether a use in this style ends without being stopped.
    pub fn ends_on_its_own(self) -> bool {
        match self {
            Self::Instant | Self::Timed { .. } => true,
            Self::Sustained => false,
        }
    }
}

/// Why a character can't use an action source now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionFailure {
    /// The character has no item equipped under the key, or lacks the ability.
    NoSource,
    /// The character doesn't carry the action source's [`RequiredItem`].
    MissingRequiredItem,
    /// The character is interrupted; see [`InterruptionState`].
    HolderInterrupted,
    /// A use of the action source is already under way.
    InProgress,
    /// The action source's [`Cooldown`] hasn't run out.
    OnCooldown,
    /// The character can't pay the action source's [`ManaCost`].
    OutOfMana,
}

impl ActionFailure {
    /// Whether the action source becomes usable again by waiting, rather than needing something
    /// the character lacks.
    pub fn is_temporary(self) -> bool {
        match self {
            Self::HolderInterrupted | Self::InProgress | Self::OnCooldown | Self::OutOfMana => true,
            Self::NoSource | Self::MissingRequiredItem => false,
        }
    }
}

/// Fired at the holder when [`ActionCommands::start`] refuses a use; see there for which refusals
/// it reports.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct ActionFailed {
    #[event_target]
    pub holder: Entity,
    pub key: ActionKey,
    pub reason: ActionFailure,
}

/// One of a character's action sources, as dev views show it; see [`ActionStatus::list_sources`].
#[cfg(feature = "dev")]
#[derive(Clone, Copy, Debug)]
pub struct ActionSourceInfo {
    pub key: ActionKey,
    pub source: Entity,
    pub cooldown: Cooldown,
    pub is_in_use: bool,
}

/// What [`ActionStatus`] reads of a character holding action sources.
#[derive(QueryData)]
struct ActionHolderData {
    mainhand: Option<&'static Mainhand>,
    offhand: Option<&'static Offhand>,
    abilities: Option<&'static Abilities>,
    mana: Option<&'static Mana>,
    interruption: InterruptionState,
    actions_in_use: Option<&'static ActionsInUse>,
}

impl ActionHolderDataItem<'_, '_> {
    fn ability_sources(&self) -> impl Iterator<Item = Entity> {
        self.abilities.into_iter().flat_map(Abilities::iter)
    }
}

/// What [`ActionStatus`] reads of one action source.
#[derive(QueryData)]
struct ActionSourceData {
    entity: Entity,
    ability: Option<&'static Ability>,
    cooldown: &'static Cooldown,
    style: &'static ActionUseStyle,
    reach: Option<&'static Reach>,
    is_attack: Has<Attack>,
    mana_cost: Option<&'static ManaCost>,
    required_item: Option<&'static RequiredItem>,
    is_in_use: Has<ActionSourceInUse>,
}

/// Reads which action sources a character has and whether it can use each now.
#[derive(SystemParam)]
pub struct ActionStatus<'w, 's> {
    time: Res<'w, Time<Virtual>>,
    holders: Query<'w, 's, ActionHolderData, With<Character>>,
    sources: Query<'w, 's, ActionSourceData, With<ActionSource>>,
    action_uses: Query<'w, 's, (&'static ActionUse, &'static ActionSourceInUseOf)>,
    carried_items: CarriedItems<'w, 's>,
}

impl ActionStatus<'_, '_> {
    /// Whether `holder` has an action source named by `key`.
    pub fn has_source(&self, holder: Entity, key: ActionKey) -> bool {
        self.source_entity(holder, key).is_some()
    }

    fn source_entity(&self, holder: Entity, key: ActionKey) -> Option<Entity> {
        let holder = self.holders.get(holder).ok()?;
        match key {
            ActionKey::Equipped(equipment_slot) => {
                equipment_slot.equipped(holder.mainhand, holder.offhand)
            }
            ActionKey::Ability(ability) => holder.ability_sources().find(|&entity| {
                self.sources
                    .get(entity)
                    .is_ok_and(|source| source.ability == Some(&ability))
            }),
        }
    }

    /// How far `holder`'s action source named by `key` reaches; `None` without a [`Reach`]
    /// or an action source.
    pub fn reach(&self, holder: Entity, key: ActionKey) -> Option<f32> {
        self.source_data(holder, key)?
            .reach
            .map(|&Reach(reach)| reach)
    }

    /// Whether a use of `holder`'s action source named by `key` ends without being stopped; see
    /// [`ActionUseStyle::ends_on_its_own`].
    pub fn ends_on_its_own(&self, holder: Entity, key: ActionKey) -> bool {
        self.source_data(holder, key)
            .is_some_and(|source| source.style.ends_on_its_own())
    }

    /// Whether `holder` is using its action source named by `key` now.
    pub fn is_using(&self, holder: Entity, key: ActionKey) -> bool {
        self.source_data(holder, key)
            .is_some_and(|source| source.is_in_use)
    }

    /// Whether `holder` is using an item whose use plays out and ends itself, such as a swing; see
    /// [`ActionUseStyle::Timed`].
    pub fn is_using_timed_item(&self, holder: Entity) -> bool {
        self.is_using_any_matching(holder, |source| {
            source.ability.is_none() && matches!(source.style, ActionUseStyle::Timed { .. })
        })
    }

    /// Whether `holder` is using an action source marked [`Attack`] now.
    pub fn is_attacking(&self, holder: Entity) -> bool {
        self.is_using_any_matching(holder, |source| source.is_attack)
    }

    /// Whether `holder` is using any of its action sources now.
    pub fn is_using_any(&self, holder: Entity) -> bool {
        self.is_using_any_matching(holder, |_| true)
    }

    /// Each of `holder`'s action sources, its equipped items first.
    #[cfg(feature = "dev")]
    pub fn list_sources(&self, holder: Entity) -> impl Iterator<Item = ActionSourceInfo> + '_ {
        let holder = self.holders.get(holder).ok();
        let mainhand = holder.as_ref().and_then(|holder| holder.mainhand);
        let offhand = holder.as_ref().and_then(|holder| holder.offhand);
        let abilities = holder.as_ref().and_then(|holder| holder.abilities);
        let equipped_sources = [EquipmentSlot::Mainhand, EquipmentSlot::Offhand]
            .into_iter()
            .filter_map(move |equipment_slot| {
                let source = self
                    .sources
                    .get(equipment_slot.equipped(mainhand, offhand)?)
                    .ok()?;
                Some(describe_action_source(
                    ActionKey::Equipped(equipment_slot),
                    &source,
                ))
            });
        let ability_sources =
            abilities
                .into_iter()
                .flat_map(Abilities::iter)
                .filter_map(move |source| {
                    let source = self.sources.get(source).ok()?;
                    Some(describe_action_source(
                        ActionKey::Ability(*source.ability?),
                        &source,
                    ))
                });
        equipped_sources.chain(ability_sources)
    }

    /// The action source `holder` would use for `key` now, or why it can't.
    pub fn can_start(&self, holder: Entity, key: ActionKey) -> Result<Entity, ActionFailure> {
        let source = self
            .source_data(holder, key)
            .ok_or(ActionFailure::NoSource)?;
        if let Some(&RequiredItem(kind)) = source.required_item
            && self.carried_items.first_of_kind(holder, kind).is_none()
        {
            return Err(ActionFailure::MissingRequiredItem);
        }
        let holder = self
            .holders
            .get(holder)
            .map_err(|_| ActionFailure::NoSource)?;
        if holder.interruption.is_interrupted() {
            return Err(ActionFailure::HolderInterrupted);
        }
        if source.is_in_use {
            return Err(ActionFailure::InProgress);
        }
        if !source.cooldown.is_ready(self.time.elapsed_secs()) {
            return Err(ActionFailure::OnCooldown);
        }
        if let Some(&mana_cost) = source.mana_cost
            && !mana_cost.is_affordable_by(holder.mana)
        {
            return Err(ActionFailure::OutOfMana);
        }
        Ok(source.entity)
    }

    fn is_using_any_matching(
        &self,
        holder: Entity,
        predicate: impl Fn(&ActionSourceDataItem) -> bool,
    ) -> bool {
        let Ok(holder) = self.holders.get(holder) else {
            return false;
        };
        holder
            .actions_in_use
            .into_iter()
            .flat_map(ActionsInUse::iter)
            .filter_map(|action_use| self.action_uses.get(action_use).ok())
            .any(|(_, source_in_use_of)| {
                self.sources
                    .get(source_in_use_of.source)
                    .is_ok_and(|source| predicate(&source))
            })
    }

    fn source_data(&self, holder: Entity, key: ActionKey) -> Option<ActionSourceDataItem<'_, '_>> {
        let entity = self.source_entity(holder, key)?;
        self.sources.get(entity).ok()
    }
}

#[cfg(feature = "dev")]
fn describe_action_source(key: ActionKey, source: &ActionSourceDataItem) -> ActionSourceInfo {
    ActionSourceInfo {
        key,
        source: source.entity,
        cooldown: *source.cooldown,
        is_in_use: source.is_in_use,
    }
}

/// Starts uses and stops sustained ones.
#[derive(SystemParam)]
pub struct ActionCommands<'w, 's> {
    commands: Commands<'w, 's>,
    status: ActionStatus<'w, 's>,
}

impl ActionCommands<'_, '_> {
    /// Starts a use of `holder`'s action source named by `key`. While a use of it runs, this
    /// changes nothing, so calling it every frame starts one use. Otherwise the start needs
    /// [`ActionStatus::can_start`]. A refused use changes nothing; it fires [`ActionFailed`]
    /// unless it only waits on a use in progress or a cooldown, as a held action does between
    /// uses. Of two starts of one source queued before the first applies, only the first starts a
    /// use.
    pub fn start(&mut self, holder: Entity, key: ActionKey) {
        if self.status.is_using(holder, key) {
            return;
        }
        match self.status.can_start(holder, key) {
            Ok(source) => {
                self.commands.queue(move |world: &mut World| {
                    let source_is_free = world
                        .get_entity(source)
                        .is_ok_and(|source| !source.contains::<ActionSourceInUse>());
                    if source_is_free {
                        world.spawn((
                            Name::new("Action use"),
                            ActionUse::new(key),
                            ActionInUseOf { holder },
                            ActionSourceInUseOf { source },
                        ));
                    }
                });
            }
            Err(ActionFailure::InProgress | ActionFailure::OnCooldown) => {}
            Err(
                reason @ (ActionFailure::NoSource
                | ActionFailure::MissingRequiredItem
                | ActionFailure::HolderInterrupted
                | ActionFailure::OutOfMana),
            ) => {
                self.commands.trigger(ActionFailed {
                    holder,
                    key,
                    reason,
                });
            }
        }
    }

    /// Stops `holder`'s use of the action source named by `key` if it is a sustained use in
    /// progress; a use that ends on its own can't be stopped. See [`ActionUseStyle`].
    pub fn stop(&mut self, holder: Entity, key: ActionKey) {
        let Some(source) = self.status.source_data(holder, key) else {
            return;
        };
        if source.is_in_use && *source.style == ActionUseStyle::Sustained {
            self.commands.trigger(StopAction {
                source: source.entity,
            });
        }
    }

    /// Stops each of `holder`'s sustained uses in progress whose key isn't `kept_key`; see
    /// [`Self::stop`].
    pub fn stop_uses_except(&mut self, holder: Entity, kept_key: Option<ActionKey>) {
        let Ok(holder_data) = self.status.holders.get(holder) else {
            return;
        };
        let action_uses = holder_data
            .actions_in_use
            .into_iter()
            .flat_map(ActionsInUse::iter);
        for action_use in action_uses {
            let Ok((action_use, &ActionSourceInUseOf { source })) =
                self.status.action_uses.get(action_use)
            else {
                continue;
            };
            let is_sustained = self
                .status
                .sources
                .get(source)
                .is_ok_and(|source_data| *source_data.style == ActionUseStyle::Sustained);
            if is_sustained && Some(action_use.key()) != kept_key {
                self.commands.trigger(StopAction { source });
            }
        }
    }
}
