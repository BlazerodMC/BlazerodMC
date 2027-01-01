//! The chest of a boat (`ContainerEntity`): opened by hand or from the seat, and kept as
//! long as its boat is there and near.

use blazerod_data::Block;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::ContainerClose;
use blazerod_protocol::{BlockPos, VarInt};
use blazerod_text::Text;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::super::window::{CHEST_MENU, Open};
use super::super::{Game, Playing};
use crate::boat::{Boat, has_chest};
use crate::entities::{Entity, section};
use crate::inventory::Slot;

/// `isChestVehicleStillValid`: how much farther than a blow the chest stays open.
const BUFFER: f64 = 4.0;

impl Playing {
    fn near_cargo(&self, boat: &Boat) -> bool {
        !boat.removed && self.reaches_to_use(&boat.body.bounds(), BUFFER)
    }
}

impl Game {
    /// The chest of the vehicle, if it is there and its loot is drawn.
    pub(in crate::game) fn cargo(&self, vehicle: i32) -> Option<&[Slot]> {
        let boat = self.boats().get(vehicle).filter(|boat| !boat.removed)?;
        boat.cargo.as_deref()
    }

    /// Draws the loot of the chest, if it has not been: whatever looks into one makes it
    /// (`unpackChestVehicleLootTable`). False without a chest to look into.
    pub(in crate::game) fn draw_cargo(&mut self, vehicle: i32, player: Option<i32>) -> bool {
        let there = self.boats().get(vehicle).is_some_and(|boat| !boat.removed);
        there && self.unpack_cargo(vehicle, player)
    }

    /// The same, of one which is on its way out too.
    fn unpack_cargo(&mut self, vehicle: i32, player: Option<i32>) -> bool {
        let Some(boat) = self.boats().get(vehicle) else {
            return false;
        };
        if boat.cargo.is_some() {
            return true;
        }
        let Some(sealed) = boat.sealed().cloned() else {
            return false;
        };
        let [x, y, z] = boat.position.map(|c| c.floor() as i32);
        let at = BlockPos { x, y, z };
        let Some(entry) = self.unpacked(at, Block::CHEST, &sealed, player) else {
            return false;
        };
        let boat = self.entities.store.get_mut::<Boat>(vehicle);
        boat.is_some_and(|boat| {
            boat.unseal(entry);
            true
        })
    }

    /// `chestVehicleRemoved`: what a chest holds falls out when its boat is destroyed, by
    /// whatever way. One which is only unloaded keeps it.
    pub(in crate::game) fn spill_cargo(&mut self, vehicle: i32) {
        if !self.game_rules.values.entity_drops {
            return;
        }
        let Some(boat) = self.boats().get(vehicle) else {
            return;
        };
        let at = boat.position;
        self.unpack_cargo(vehicle, None);
        let boat = self.entities.store.get_mut::<Boat>(vehicle);
        let cargo = boat.and_then(|boat| boat.cargo.take());
        for slot in cargo.iter().flatten() {
            if let Slot::Stack(stack) = slot {
                self.scatter(at, stack);
            }
        }
    }

    /// `getEntityContainer`: a chest boat whose box is in the cell, drawn among them.
    pub(in crate::game) fn cargo_at(&mut self, pos: [i32; 3]) -> Option<i32> {
        // Every hopper asks at each tick: nothing to walk without a boat.
        if self.boats().is_empty() {
            return None;
        }
        let min = pos.map(f64::from);
        let max = min.map(|c| c + 1.0);
        let mut found = Vec::new();
        self.entities.store.find(
            section(min.map(|c| c - 2.0)),
            section(max.map(|c| c + 2.0)),
            None,
            |_, entity| {
                let Entity::Boat(boat) = entity else {
                    return false;
                };
                let bounds = boat.body.bounds();
                !boat.removed
                    && has_chest(boat.kind.name())
                    && (0..3).all(|a| bounds.min[a] < max[a] && bounds.max[a] > min[a])
            },
            &mut found,
        );
        if found.is_empty() {
            return None;
        }
        let drawn = self.entities.random.next_int_bounded(found.len() as i32);
        let at = *found.get(usize::try_from(drawn).ok()?)?;
        let Entity::Boat(boat) = &self.entities.store.entry_mut(at).entity else {
            return None;
        };
        let vehicle = boat.id;
        self.draw_cargo(vehicle, None).then_some(vehicle)
    }

    pub(in crate::game) fn set_cargo_slot(&mut self, vehicle: i32, slot: usize, stack: Slot) {
        let boat = self.entities.store.get_mut::<Boat>(vehicle);
        let held = boat.and_then(|boat| boat.cargo.as_mut()?.get_mut(slot));
        let Some(held) = held else {
            return;
        };
        *held = stack;
        self.show_cargo_viewers(vehicle, None);
    }

    /// Those who look into the chest, but `except`, see what it holds now.
    pub(in crate::game) fn show_cargo_viewers(&mut self, vehicle: i32, except: Option<i32>) {
        let others: Vec<i32> = self
            .players
            .iter()
            .filter(|&(&other, playing)| {
                Some(other) != except && playing.open_vehicle() == Some(vehicle)
            })
            .map(|(&other, _)| other)
            .collect();
        for other in others {
            self.show_cargo(other, vehicle);
            if let Some(playing) = self.players.get_mut(&other) {
                playing.body.equipment.touch();
            }
        }
    }

    /// `openMenu` of the chest of the boat `target`.
    pub(in crate::game) fn open_cargo(&mut self, id: i32, target: i32) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        // `createMenu`: a spectator does not draw the loot.
        let looter = (playing.player.game_mode != GameType::Spectator).then_some(id);
        if looter.is_some() && !self.draw_cargo(target, looter) {
            return;
        }
        let Some(boat) = self.boats().get(target).filter(|boat| !boat.removed) else {
            return;
        };
        let Some(cargo) = &boat.cargo else {
            return;
        };
        let mut held = cargo.to_vec();
        let named = boat.tag("CustomName").map(|name| Text::from_nbt(name).0);
        let title = named.flatten().unwrap_or_else(|| {
            let name = boat.kind.name().replace(':', ".");
            Text::translatable(format!("entity.{name}"))
        });
        self.open_menu(id, CHEST_MENU, &title, Open::Vehicle(target), &mut held);
        self.anger_piglins(id, true);
    }

    /// `openCustomInventoryScreen`: the inventory key, from the seat of a chest boat.
    pub(in crate::game) fn open_ridden_cargo(&mut self, id: i32) {
        if let Some(vehicle) = self.players.get(&id).and_then(Playing::riding) {
            self.open_cargo(id, vehicle);
        }
    }

    /// Those whose open chest is of a boat which is gone or too far.
    pub(in crate::game) fn lost_cargos(&self) -> Vec<i32> {
        let lost = |playing: &Playing| {
            playing.open_vehicle().is_some_and(|vehicle| {
                let boat = self.boats().get(vehicle);
                boat.is_none_or(|boat| !playing.near_cargo(boat))
            })
        };
        let players = self.players.iter();
        players
            .filter(|(_, playing)| lost(playing))
            .map(|(&id, _)| id)
            .collect()
    }

    /// Before a click: the window of `id` gets what the chest holds now, or closes.
    pub(in crate::game) fn show_cargo(&mut self, id: i32, vehicle: i32) {
        let held = self.cargo_for(id, vehicle);
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let Some(mut held) = held else {
            let container_id = VarInt(playing.window_id());
            playing.send(&Clientbound::ContainerClose(ContainerClose {
                container_id,
            }));
            playing.close_container();
            return;
        };
        playing.player.inventory_mut().show_container(&mut held);
    }

    fn cargo_for(&self, id: i32, vehicle: i32) -> Option<Vec<Slot>> {
        let boat = self.boats().get(vehicle)?;
        let near = self.players.get(&id)?.near_cargo(boat);
        Some(boat.cargo.as_ref().filter(|_| near)?.to_vec())
    }

    /// After a click: what the window holds goes back into the chest, and who else looks into
    /// it sees it.
    pub(in crate::game) fn keep_cargo(&mut self, id: i32, vehicle: i32) {
        if self.cargo_for(id, vehicle).is_none() {
            return;
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let held = playing.player.inventory_mut().container_slots().to_vec();
        let Some(boat) = self.entities.store.get_mut::<Boat>(vehicle) else {
            return;
        };
        boat.cargo = Some(held.into());
        self.show_cargo_viewers(vehicle, Some(id));
    }
}
