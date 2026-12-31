//! The item entities of the world: their creation, what players are told of them and their part
//! of the tick. What all entities share is in `game::entities`.

use std::sync::Arc;

use blazerod_protocol::play::entity::EntityValue;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::equipment::for_others;
use super::hazards::ON_FIRE;
use crate::entities::Of;
use crate::inventory::{Stack, wire_stack};
use crate::item_entity::ItemEntity;

/// `ItemEntity.DATA_ITEM`, the first field after the eight of `Entity`.
pub(super) const DATA_ITEM: u8 = 8;
/// `Entity.DATA_NO_GRAVITY`, without which a client would draw the item falling.
const DATA_NO_GRAVITY: u8 = 5;

/// What players are told of `item`.
/// What an entity which only shows a stack says of it.
pub(super) fn held(stack: Option<&Stack>) -> Vec<(u8, EntityValue<'static>)> {
    let told = |stack| Arc::unwrap_or_clone(for_others(&Arc::new(wire_stack(stack))));
    let value = stack.map(|stack| (DATA_ITEM, EntityValue::ItemStack(told(stack))));
    value.into_iter().collect()
}

pub(super) fn data(item: &ItemEntity) -> Vec<(u8, EntityValue<'static>)> {
    let stack = for_others(&Arc::new(wire_stack(&item.stack)));
    let stack = Arc::unwrap_or_clone(stack);
    let mut data = vec![(DATA_ITEM, EntityValue::ItemStack(stack))];
    if item.no_gravity {
        data.insert(0, (DATA_NO_GRAVITY, EntityValue::Boolean(true)));
    }
    // The shared flags: once it has burned, the flames are also to be taken back.
    if item.fire != 0 {
        let flags = if item.fire > 0 { ON_FIRE } else { 0 };
        data.insert(0, (0, EntityValue::Byte(flags as i8)));
    }
    data
}

impl Game {
    /// The items on the ground, in ID order.
    #[must_use]
    pub fn items(&self) -> Of<'_, ItemEntity> {
        self.entities.store.of()
    }

    /// Creates an item at `position` with the small hop of `new ItemEntity(level, x, y, z, stack)`,
    /// and no pickup delay; returns its entity ID.
    pub fn spawn_item(&mut self, position: [f64; 3], stack: Stack) -> i32 {
        let item = self.new_item(position, stack);
        self.add_item(item)
    }

    /// An item for [`Self::add_item`], with the next entity ID.
    pub(super) fn new_item(&mut self, position: [f64; 3], stack: Stack) -> ItemEntity {
        let random = &mut self.entities.random;
        let yaw = random.next_float() * 360.0;
        let mut side = || random.next_double() * 0.2 - 0.1;
        let velocity = [side(), 0.2, side()];
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let id = self.last_entity_id;
        let mut item = ItemEntity::new(id, uuid, position, velocity, stack);
        item.yaw = yaw;
        item
    }

    /// `Mth.createInsecureUUID`.
    pub(super) fn random_uuid(&mut self) -> u128 {
        let random = &mut self.entities.random;
        let most = random.next_long() as u64 & !0xf000 | 0x4000;
        let least = random.next_long() as u64 & (u64::MAX >> 2) | (1 << 63);
        u128::from(most) << 64 | u128::from(least)
    }

    /// Puts `item`, the newest entity, into the world.
    pub(super) fn add_item(&mut self, item: ItemEntity) -> i32 {
        let id = item.id;
        self.add_entity(item);
        id
    }
}

#[cfg(test)]
mod tests;
