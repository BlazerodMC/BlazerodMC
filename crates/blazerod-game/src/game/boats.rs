//! Boats in the world: put down by hand (`BoatItem.use`), shaken by blows and broken
//! (`VehicleEntity.hurtServer`).

use blazerod_data::{EntityType, Fluid, Item};
use blazerod_nbt::Tag;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_world::save::GameType;

use super::buckets::{CREATIVE_RANGE, RANGE, view};
use super::movement::View;
use super::{Game, Playing};
use crate::block::Direction;
use crate::boat::{Boat, WIDTH, has_chest, is_boat};
use crate::collision::BlockView;
use crate::collision::{Bounds, Mover};
use crate::entities::Of;
use crate::inventory::{OFFHAND, Slot, Stack};
use crate::raycast;

/// The synced fields of a vehicle: the shake, its side and the damage.
const SHAKE: u8 = 8;
const SIDE: u8 = 9;
const DAMAGE: u8 = 10;
const PADDLES: [u8; 2] = [11, 12];

pub(super) mod cargo;

pub(super) fn data(boat: &Boat) -> Vec<(u8, EntityValue<'static>)> {
    vec![
        (SHAKE, EntityValue::Int(boat.shake)),
        (SIDE, EntityValue::Int(boat.side)),
        (DAMAGE, EntityValue::Float(boat.damage)),
        (PADDLES[0], EntityValue::Boolean(boat.paddles[0])),
        (PADDLES[1], EntityValue::Boolean(boat.paddles[1])),
    ]
}

impl Playing {
    /// The inventory slot of this hand, if it holds a boat.
    pub(super) fn boat_slot(&self, offhand: bool) -> Option<usize> {
        let slot = match offhand {
            true => OFFHAND,
            false => usize::from(self.player.selected_slot),
        };
        let held = &self.player.inventory().slots[slot];
        matches!(held, Slot::Stack(stack) if is_boat(stack.kind.item.name())).then_some(slot)
    }
}

impl Game {
    #[must_use]
    pub fn boats(&self) -> Of<'_, Boat> {
        self.entities.store.of()
    }

    /// The boat held is set where the player looks, on water or on a block, facing as they do.
    pub(super) fn place_boat(&mut self, id: i32, offhand: bool) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        // `ServerPlayerGameMode.useItem`: nothing for a spectator.
        if playing.player.game_mode == GameType::Spectator {
            return;
        }
        let Some(slot) = playing.boat_slot(offhand) else {
            return;
        };
        let Slot::Stack(stack) = &playing.player.inventory().slots[slot] else {
            return;
        };
        let name = stack.kind.item.name();
        let Some(kind) = EntityType::from_name(name) else {
            return;
        };
        let named = stack.component("custom_name").cloned();
        let creative = playing.player.game_mode == GameType::Creative;
        let range = RANGE + if creative { CREATIVE_RANGE } else { 0.0 };
        let [x, y, z] = playing.player.position;
        let eye = [x, y + f64::from(playing.size().eye), z];
        let yaw = playing.player.yaw;
        let towards = view(yaw, playing.player.pitch);
        let to = std::array::from_fn(|i| eye[i] + towards[i] * range);
        let Some(hit) = raycast::clip(&self.chunks, eye, to, true) else {
            return;
        };
        let at = std::array::from_fn(|i| eye[i] + (to[i] - eye[i]) * hit.along);
        // Not from within something which is aimed at, and not into another boat.
        if self.within_something(id, eye) {
            return;
        }
        let uuid = self.random_uuid();
        let mut boat = Boat::new(self.last_entity_id + 1, uuid, kind, at);
        boat.yaw = yaw;
        if let Some(named) = named {
            boat.set_name(named);
        }
        let bounds = boat.body.bounds();
        let mover = Mover::default();
        let blocked = self
            .collider
            .touches(&View::new(&self.chunks), mover, bounds);
        let into = self
            .boats()
            .iter()
            .filter(|other| !other.removed)
            .any(|other| {
                let other = other.body.bounds();
                (0..3).all(|a| other.min[a] < bounds.max[a] && other.max[a] > bounds.min[a])
            });
        if blocked || into {
            return;
        }
        self.last_entity_id += 1;
        self.add_entity(boat);
        self.use_up(id, slot);
    }

    /// `PlaceBoatDispenseBehavior`: a boat in front of the dispenser at `pos`, on water or in
    /// it. Whether one is there now.
    pub(super) fn launch_boat(&mut self, pos: [i32; 3], facing: Direction, stack: &Stack) -> bool {
        let name = stack.kind.item.name();
        let Some(kind) = EntityType::from_name(name).filter(|_| is_boat(name)) else {
            return false;
        };
        let front = facing.from(pos);
        let [x, y, z] = front;
        let Some(state) = self.chunks.block_state(x, y, z) else {
            return false;
        };
        let under = self.chunks.block_state(x, y - 1, z);
        let lift = if state.fluid() == Fluid::WATER {
            1.0
        } else if state.air() && under.is_some_and(|under| under.fluid() == Fluid::WATER) {
            0.0
        } else {
            return false;
        };
        let step = facing.from([0; 3]).map(f64::from);
        let out = 0.5625 + WIDTH / 2.0;
        let [x, y, z] = pos.map(|c| f64::from(c) + 0.5);
        let at = [
            x + step[0] * out,
            y + step[1] * f64::from(1.125_f32) + lift,
            z + step[2] * out,
        ];
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let mut boat = Boat::new(self.last_entity_id, uuid, kind, at);
        boat.yaw = match facing {
            Direction::South => 0.0,
            Direction::West => 90.0,
            Direction::North => 180.0,
            _ => 270.0,
        };
        if let Some(named) = stack.component("custom_name") {
            boat.set_name(named.clone());
        }
        self.add_entity(boat);
        true
    }

    /// Whether the point is inside a creature, a boat or another player.
    fn within_something(&self, id: i32, at: [f64; 3]) -> bool {
        let holds = |b: Bounds| (0..3).all(|a| at[a] >= b.min[a] && at[a] < b.max[a]);
        let mobs = self.mobs().iter().any(|mob| holds(mob.body.bounds()));
        let mut boats = self.boats().iter().filter(|boat| !boat.removed);
        let boats = boats.any(|boat| holds(boat.body.bounds()));
        let others = self
            .players
            .iter()
            .filter(|&(&other, them)| other != id && them.player.game_mode != GameType::Spectator);
        mobs || boats || others.map(|(_, p)| p.bounds()).any(holds)
    }

    /// Breaking a boat: it goes, and leaves its item unless `drops` says not.
    pub(super) fn break_boat(&mut self, target: i32, drops: bool) {
        // One which is broken stays in the list until the next tick.
        let there = self.boats().get(target).is_some_and(|boat| !boat.removed);
        if !there {
            return;
        }
        // Whoever breaks it, in creative too.
        self.spill_cargo(target);
        let Some(boat) = self.entities.store.get_mut::<Boat>(target) else {
            return;
        };
        boat.removed = true;
        let riders = boat.riders.clone();
        let (at, name) = (boat.position, boat.kind.name());
        let named = boat.tag("CustomName").cloned();
        if drops
            && self.game_rules.values.entity_drops
            && let Some(item) = Item::from_name(name)
        {
            let mut stack = Stack::plain(item, 1);
            if let Some(named) = named {
                stack = stack.with_component("custom_name", Some(named));
            }
            self.spawn_item(at, stack);
        }
        // Gone at once (`Entity.discard`), its riders set down first: the tick passes over
        // what is removed already.
        for rider in riders {
            self.dismount(rider, target);
        }
        self.remove_entities(&[target]);
    }

    /// A blow of a player on a boat, as hard as their attack: gone at once in creative.
    pub(super) fn hit_boat(&mut self, id: i32, target: i32, weapon: Option<&Stack>) {
        let Some(damage) = self.blow(id, target, weapon) else {
            return;
        };
        let creative = self.players.get(&id);
        let creative = creative.is_some_and(|p| p.player.game_mode == GameType::Creative);
        let boat = self.entities.store.get_mut::<Boat>(target);
        let Some(boat) = boat.filter(|boat| !boat.removed) else {
            return;
        };
        if boat.tag("Invulnerable").and_then(Tag::as_int) == Some(1) && !creative {
            return;
        }
        let broken = boat.knock(damage);
        // `causeFoodExhaustion`.
        if let Some(playing) = self.players.get_mut(&id)
            && !playing.player.abilities.invulnerable
        {
            playing.player.exhaust(0.1);
        }
        if creative || broken {
            // `chestVehicleDestroyed`: in creative it is discarded, not destroyed.
            let chest = self.boats().get(target);
            let chest = chest.is_some_and(|boat| has_chest(boat.kind.name()));
            if chest && !creative {
                self.anger_piglins(id, true);
            }
            self.break_boat(target, !creative);
        }
    }
}

#[cfg(test)]
mod tests;
