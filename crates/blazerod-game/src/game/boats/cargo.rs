//! The chest of a boat (`ContainerEntity`): opened by hand or from the seat, and kept as
//! long as its boat is there and near.

use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::ContainerClose;
use blazerod_text::Text;
use blazerod_world::save::GameType;

use super::super::window::{CHEST_MENU, Open};
use super::super::{Game, Playing};
use crate::boat::Boat;
use crate::inventory::Slot;

/// `isChestVehicleStillValid`: how much farther than a blow the chest stays open.
const BUFFER: f64 = 4.0;

impl Playing {
    fn near_cargo(&self, boat: &Boat) -> bool {
        !boat.removed && self.reaches_to_use(&boat.body.bounds(), BUFFER)
    }
}

impl Game {
    /// `openMenu` of the chest of the boat `target`.
    pub(in crate::game) fn open_cargo(&mut self, id: i32, target: i32) {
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
    }

    /// `openCustomInventoryScreen`: the inventory key, from the seat of a chest boat.
    pub(in crate::game) fn open_ridden_cargo(&mut self, id: i32) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        if playing.player.game_mode == GameType::Spectator {
            return;
        }
        if let Some(vehicle) = playing.riding() {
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
        let others: Vec<i32> = self
            .players
            .iter()
            .filter(|&(&other, playing)| other != id && playing.open_vehicle() == Some(vehicle))
            .map(|(&other, _)| other)
            .collect();
        for other in others {
            self.show_cargo(other, vehicle);
            if let Some(playing) = self.players.get_mut(&other) {
                playing.body.equipment.touch();
            }
        }
    }
}
