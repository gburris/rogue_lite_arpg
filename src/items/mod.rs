use bevy::prelude::*;

mod equipment;
mod inventory;
mod lootable;
mod melee;
mod offhand;
mod staff;

pub mod prelude {
    pub use super::equipment::{
        Equip, EquipmentSlot, Equippable, Equipped, Mainhand, Offhand, Unequip,
    };
    pub use super::inventory::{
        CarriedItems, Consumable, Consume, ItemCapacity, ItemOf, Items, health_potion,
    };
    pub use super::lootable::DropItem;
    pub use super::melee::{axe, freeze_axe, sword};
    pub use super::offhand::{Shield, knight_shield, magic_shield, tome_of_healing};
    pub use super::staff::{
        STAFF_REACH, fire_staff, ice_staff, mage_fire_staff_fan, mage_fire_staff_single_bolt,
    };
    pub use super::{Item, ItemKind};
}

pub(super) fn plugin(app: &mut App) {
    app.add_plugins((
        equipment::plugin,
        lootable::plugin,
        melee::plugin,
        offhand::plugin,
    ));

    app.add_observer(inventory::on_item_added_to_inventory)
        .add_observer(inventory::on_consume);
}

/// This is the base component for all items in the game. If you have a new concept that will be
/// shared by all items, add it as a field here.
///
/// Ex.  All items can be dropped, so drop-related info can go here.
#[derive(Component, Clone)]
#[require(Visibility::Hidden)]
pub struct Item {
    pub value: u32,
    pub kind: ItemKind,
    pub drop_rate: f32,
}

impl Item {
    pub fn new(value: u32, kind: ItemKind) -> Self {
        Self {
            value,
            kind,
            drop_rate: 1.2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    Melee,
    Staff,
    Potion,
    Tome,
    Shield,
}

impl ItemKind {
    /// One-word label for debug displays.
    #[cfg(feature = "dev")]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Melee => "Melee",
            Self::Staff => "Staff",
            Self::Potion => "Potion",
            Self::Tome => "Tome",
            Self::Shield => "Shield",
        }
    }
}
