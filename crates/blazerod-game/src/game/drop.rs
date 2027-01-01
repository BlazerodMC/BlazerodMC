//! Items that players and blocks put in the world, and their pickup
//! (`LivingEntity.createItemStackToDrop`, `Block.popResource`, `ItemEntity.playerTouch`).

use blazerod_data::{CustomStat, StatType};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::Hand;
use blazerod_protocol::play::entity::TakeItemEntity;
use blazerod_protocol::{BlockPos, VarInt};
use blazerod_world::save::GameType;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::visibility::removal;
use super::{Game, Playing, encoded};
use crate::collision::Bounds;
use crate::inventory::{Inventory, Room, Stack};
use crate::item_entity::{HEIGHT, ItemEntity, LIFETIME, NEVER_PICKED_UP};
use blazerod_worldgen::mth::{cos, sin};

/// `createItemStackToDrop`.
const THROWN_DELAY: i32 = 40;
/// `ItemEntity.setDefaultPickUpDelay`.
pub(super) const POPPED_DELAY: i32 = 10;

/// A stack that has left a player and is not yet in the world.
#[derive(Debug)]
pub(super) struct Toss {
    stack: Stack,
    /// The item records who threw it (`thrownFromHand`).
    by_hand: bool,
}

/// Where a player throws from.
struct Thrower {
    uuid: u128,
    hand: [f64; 3],
    yaw: f32,
    pitch: f32,
}

/// Where the thrown item starts: 0.3 below the eyes.
fn hand([x, y, z]: [f64; 3], eye: f32) -> [f64; 3] {
    [x, y + f64::from(eye) - f64::from(0.3_f32), z]
}

impl Thrower {
    fn new(playing: &Playing) -> Self {
        let eye = playing.size().eye;
        Self {
            uuid: playing.uuid,
            hand: hand(playing.player.position, eye),
            yaw: playing.player.yaw,
            pitch: playing.player.pitch,
        }
    }
}

/// The velocity of a thrown item: along the look, with a little spread.
fn throw_velocity(yaw: f32, pitch: f32, random: &mut LegacyRandom) -> [f64; 3] {
    let radians = (std::f64::consts::PI / 180.0) as f32;
    let (sin_x, cos_x) = (sin(pitch * radians), cos(pitch * radians));
    let (sin_y, cos_y) = (sin(yaw * radians), cos(yaw * radians));
    let direction = random.next_float() * (std::f64::consts::PI * 2.0) as f32;
    let spread = f64::from(0.02 * random.next_float());
    let up = (random.next_float() - random.next_float()) * 0.1;
    let direction = f64::from(direction);
    [
        f64::from(-sin_y * cos_x * 0.3) + direction.cos() * spread,
        f64::from(-sin_x * 0.3 + 0.1 + up),
        f64::from(cos_y * cos_x * 0.3) + direction.sin() * spread,
    ]
}

impl Playing {
    /// `ServerPlayer.drop` of a stack already taken from the player: it is thrown once the input
    /// is over, and the arm swings.
    pub(super) fn drop_item(&mut self, stack: Stack, by_hand: bool) {
        if stack.count > 0 {
            if by_hand {
                self.count_entry(StatType::DROPPED, stack.kind.item.id(), stack.count);
                self.count(CustomStat::DROP, 1);
            }
            self.tosses.push(Toss { stack, by_hand });
            self.body.punch(Hand::Main);
        }
    }

    /// `ServerPlayer.drop(all)`, the drop key.
    pub(super) fn drop_held(&mut self, all: bool) {
        let selected = self.player.selected_slot.into();
        match self.player.inventory_mut().take_held(selected, all) {
            Some(stack) => {
                let left = &self.player.inventory_mut().slots[selected];
                self.body.equipment.predicted(selected, left);
                self.body.equipment.touch();
                self.drop_item(stack, true);
            }
            None => self.body.equipment.resend(selected),
        }
    }
}

impl Game {
    /// Throws what the last input of the player `id` dropped.
    pub(super) fn spawn_tosses(&mut self, id: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if playing.tosses.is_empty() {
            return;
        }
        let tosses = std::mem::take(&mut playing.tosses);
        let from = Thrower::new(playing);
        for toss in tosses {
            self.throw(&from, toss);
        }
    }

    /// `Player.dropEquipment`: what carries the curse of vanishing is destroyed, the rest of the
    /// inventory is scattered around (`Inventory.dropAll`).
    pub(super) fn drop_inventory(&mut self, id: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let from = Thrower::new(playing);
        let stacks = playing.player.inventory_mut().take_all();
        playing.body.equipment.touch();
        playing.body.equipment.refresh();
        for stack in stacks {
            // `createItemStackToDrop`, in a random direction.
            let random = &mut self.entities.random;
            let power = random.next_float() * 0.5;
            let angle = random.next_float() * (std::f64::consts::PI * 2.0) as f32;
            let velocity = [
                f64::from(-sin(angle) * power),
                f64::from(0.2_f32),
                f64::from(cos(angle) * power),
            ];
            let mut item = self.new_item(from.hand, stack);
            item.velocity = velocity;
            item.pickup_delay = THROWN_DELAY;
            self.add_item(item);
        }
    }

    /// A player who leaves drops what their cursor and their crafting grid hold
    /// (`InventoryMenu.removed`): neither is in their file.
    pub(super) fn drop_carried(&mut self, playing: &mut Playing) {
        let held = playing.player.changed_inventory();
        if held.is_none_or(|inventory| !inventory.window_open() && inventory.is_put_away()) {
            return;
        }
        let stacks = playing.player.inventory_mut().take_window();
        let from = Thrower::new(playing);
        for stack in stacks {
            let by_hand = false;
            self.throw(&from, Toss { stack, by_hand });
        }
    }

    /// What `/give` could not put in the inventory of the player `id`: theirs alone, to be
    /// picked up at once.
    pub(super) fn drop_given(&mut self, id: i32, stack: Stack) {
        if let Some(mut item) = self.thrown_by(id, stack) {
            item.pickup_delay = 0;
            item.target = self.players.get(&id).map(|playing| playing.uuid);
            self.add_item(item);
        }
    }

    /// `makeFakeItem`: the copy `/give` shows for one tick, which nobody picks up.
    pub(super) fn show_given(&mut self, id: i32, stack: Stack) {
        if let Some(mut item) = self.thrown_by(id, stack) {
            item.pickup_delay = NEVER_PICKED_UP;
            item.age = LIFETIME - 1;
            self.add_item(item);
        }
    }

    /// `createItemStackToDrop` in front of the player `id`.
    fn thrown_by(&mut self, id: i32, stack: Stack) -> Option<ItemEntity> {
        let from = Thrower::new(self.players.get(&id)?);
        let mut item = self.new_item(from.hand, stack);
        item.velocity = throw_velocity(from.yaw, from.pitch, &mut self.entities.random);
        Some(item)
    }

    fn throw(&mut self, from: &Thrower, toss: Toss) {
        let mut item = self.new_item(from.hand, toss.stack);
        item.velocity = throw_velocity(from.yaw, from.pitch, &mut self.entities.random);
        item.pickup_delay = THROWN_DELAY;
        item.thrower = toss.by_hand.then_some(from.uuid);
        self.add_item(item);
    }

    /// Drops `stack` where a block was (`Block.popResource`): somewhere inside it, with a small
    /// hop. Returns the entity ID, none for an empty stack.
    pub fn pop_resource(&mut self, block: BlockPos, stack: Stack) -> Option<i32> {
        if stack.count <= 0 {
            return None;
        }
        let random = &mut self.entities.random;
        let mut spread = || random.next_double() * 0.5 - 0.25;
        let middle = |at: i32| f64::from(at) + 0.5;
        let position = [
            middle(block.x) + spread(),
            middle(block.y) + spread() - HEIGHT / 2.0,
            middle(block.z) + spread(),
        ];
        let mut item = self.new_item(position, stack);
        item.pickup_delay = POPPED_DELAY;
        Some(self.add_item(item))
    }

    /// `Player.aiStep`: every living player touches the items around them, in the order they
    /// joined, after all that the level tick announces.
    pub(super) fn pick_up_items(&mut self) {
        if self.items().is_empty() {
            return;
        }
        let ids: Vec<i32> = self.players.keys().copied().collect();
        for id in ids {
            let Some(playing) = self.players.get(&id) else {
                continue;
            };
            let player = &playing.player;
            if player.health <= 0.0 || player.game_mode == GameType::Spectator {
                continue;
            }
            let [x, y, z] = player.position;
            let size = playing.size();
            let (half, height) = (f64::from(size.width / 2.0), f64::from(size.height));
            // The box, widened by 1 block on the sides and half a block up and down.
            let area = Bounds {
                min: [x - half - 1.0, y - 0.5, z - half - 1.0],
                max: [x + half + 1.0, y + height + 0.5, z + half + 1.0],
            };
            // What cannot find a place is left out at once: a pile costs little to full
            // players. An inventory not read yet is read by the first pickup.
            let inventory = player.changed_inventory();
            let inventory = inventory.filter(|_| !player.abilities.instabuild);
            let mut room = inventory.map(Inventory::room);
            let near = self.entities.store.items_within(area, |item| {
                let takes = |room: &Room| room.may_take(item.stack.kind.item);
                room.as_ref().is_none_or(takes)
            });
            for item in near {
                self.pick_up(id, item, &mut room);
                if self.items().get(item).is_some_and(|item| item.removed) {
                    self.remove_entities(&[item]);
                }
            }
        }
    }

    /// `ItemEntity.playerTouch`. `room` is that of the player, forgotten when it changes.
    fn pick_up(&mut self, id: i32, item_id: i32, room: &mut Option<Room>) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let Some(item) = self.entities.store.get_mut::<ItemEntity>(item_id) else {
            return;
        };
        let reserved = item.target.is_some_and(|target| target != playing.uuid);
        if item.removed || item.pickup_delay != 0 || reserved {
            return;
        }
        let infinite = playing.player.abilities.instabuild;
        let selected = playing.player.selected_slot.into();
        let inventory = playing.player.inventory_mut();
        // A pile that does not fit is not tried stack by stack.
        if !infinite
            && !room
                .get_or_insert_with(|| inventory.room())
                .may_take(item.stack.kind.item)
        {
            return;
        }
        let count = item.stack.count;
        let mut stack = item.stack.clone();
        inventory.adopt(&mut stack);
        let Some(changed) = inventory.add(&mut stack, selected, infinite) else {
            return;
        };
        *room = None;
        // What is left keeps the item's own kind. As vanilla, whose `add` then answers that it
        // failed, nothing flies to the player unless the whole stack is taken.
        item.stack.count = stack.count;
        item.removed = stack.count == 0;
        if item.removed {
            playing.count_entry(StatType::PICKED_UP, item.stack.kind.item.id(), count);
        }

        let take = item.removed.then(|| {
            encoded(&Clientbound::TakeItemEntity(TakeItemEntity {
                item_id: VarInt(item_id),
                player_id: VarInt(id),
                amount: VarInt(count),
            }))
        });
        let removal = item.removed.then(|| removal(item_id)).flatten();
        let Some(viewers) = self.taken_from(item_id) else {
            return;
        };
        if let Some(Ok(take)) = take {
            for viewer in &viewers {
                if let Some(viewer) = self.players.get_mut(viewer) {
                    viewer.out.push(take.clone());
                }
            }
        }
        if let Some(playing) = self.players.get_mut(&id) {
            let slots = &playing.player.inventory_mut().slots;
            for slot in changed {
                let out = &mut playing.out;
                playing.body.equipment.send_changed(slot, &slots[slot], out);
            }
        }
        if let Some(removal) = removal {
            for viewer in viewers {
                if let Some(viewer) = self.players.get_mut(&viewer) {
                    viewer.out.push(removal.clone());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
