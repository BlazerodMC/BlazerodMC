//! End crystals in the game: placed on obsidian or bedrock (`EndCrystalItem`), blown up by any
//! blow (`EndCrystal.hurtServer`), and the fire they stand in where the dragon's fight is.
//!
//! What the fight will call: [`Game::summon_end_crystal`] for those of the spikes and of a
//! respawn, [`Game::aim_end_crystal`] for their beam, and it will be told of one destroyed in
//! [`Game::destroy_end_crystal`].

use std::sync::Arc;

use blazerod_data::{Block, Item};
use blazerod_nbt::Compound;
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_text::Text;
use blazerod_world::save::GameType;

use super::Game;
use super::damage::tagged;
use super::explosion::{Interaction, Source};
use super::place::Click;
use crate::collision::{BlockView, Bounds};
use crate::end_crystal::EndCrystal;
use crate::items::meet;

/// `EndCrystal.DATA_BEAM_TARGET` and `DATA_SHOW_BOTTOM`.
const BEAM_TARGET: u8 = 8;
const SHOW_BOTTOM: u8 = 9;
/// The power of the blast of one.
const POWER: f32 = 6.0;
/// The rank in `LEVELS` of the End, which alone has a dragon's fight.
const END: usize = 2;

/// What the clients are told of a crystal beside where it is.
pub(super) fn data(crystal: &EndCrystal) -> Vec<(u8, EntityValue<'static>)> {
    let target = crystal.beam_target.map(|[x, y, z]| BlockPos { x, y, z });
    vec![
        (BEAM_TARGET, EntityValue::OptionalBlockPos(target)),
        (SHOW_BOTTOM, EntityValue::Boolean(crystal.show_bottom)),
    ]
}

impl Game {
    /// A new crystal at `position`; `show_bottom` for the base which the spikes' ones have.
    pub(super) fn summon_end_crystal(&mut self, position: [f64; 3], show_bottom: bool) -> i32 {
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let mut crystal = EndCrystal::new(self.last_entity_id, uuid, position);
        crystal.show_bottom = show_bottom;
        let id = crystal.id;
        self.add_entity(crystal);
        id
    }

    /// Points the beam of the crystal `id` at `target`, or nowhere.
    // Called by the dragon's fight, which comes with it.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) fn aim_end_crystal(&mut self, id: i32, target: Option<[i32; 3]>) {
        if let Some(crystal) = self.entities.store.get_mut::<EndCrystal>(id) {
            crystal.beam_target = target;
            crystal.dirty = true;
        }
    }

    /// `EndCrystalItem.useOn` of the crystal in `slot`.
    pub(super) fn place_end_crystal(&mut self, id: i32, click: Click, slot: usize) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let on = self.chunks.block_state(x, y, z).map(|state| state.block());
        if !matches!(on, Some(Block::OBSIDIAN | Block::BEDROCK)) {
            return false;
        }
        // Air above, and nothing at all in the two blocks from there.
        if !self
            .chunks
            .block_state(x, y + 1, z)
            .is_some_and(|s| s.air())
        {
            return false;
        }
        let corner = [x, y + 1, z].map(f64::from);
        let area = Bounds {
            min: corner,
            max: [corner[0] + 1.0, corner[1] + 2.0, corner[2] + 1.0],
        };
        if self.anything_in(area) {
            return false;
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return false;
        };
        if !playing.player.abilities.instabuild {
            playing.player.inventory_mut().take_one(slot);
        }
        self.summon_end_crystal([corner[0] + 0.5, corner[1], corner[2] + 0.5], false);
        true
    }

    /// Whether an entity, a player among them, meets `area` (`getEntities`: no spectator).
    fn anything_in(&self, area: Bounds) -> bool {
        let players = self.players.values().any(|playing| {
            playing.player.game_mode != GameType::Spectator
                && !playing.death.buried
                && meet(playing.bounds(), area)
        });
        players || self.entities.store.any_within(area)
    }

    /// `EndCrystal.hurtServer` for a blow of the player `attacker`, if any, of the damage type
    /// `kind`: false if it holds.
    pub(super) fn hurt_end_crystal(&mut self, id: i32, kind: u16, attacker: Option<i32>) -> bool {
        let Some(crystal) = self.entities.store.get::<EndCrystal>(id) else {
            return false;
        };
        if crystal.removed {
            return false;
        }
        let creative = attacker
            .and_then(|by| self.players.get(&by))
            .is_some_and(|by| by.player.abilities.instabuild);
        let bypasses = tagged(kind, "minecraft:bypasses_invulnerability");
        if crystal.invulnerable() && !creative && !bypasses {
            return false;
        }
        let blast = tagged(kind, "minecraft:is_explosion");
        self.destroy_end_crystal(id, attacker, blast);
        true
    }

    /// The crystal `id` is gone; unless a blast took it (`by_blast`), it blows up, whose blame
    /// is `attacker`'s.
    pub(super) fn destroy_end_crystal(&mut self, id: i32, attacker: Option<i32>, by_blast: bool) {
        let Some(crystal) = self.entities.store.get_mut::<EndCrystal>(id) else {
            return;
        };
        if std::mem::replace(&mut crystal.removed, true) {
            return;
        }
        let at = crystal.position;
        self.remove_entities(&[id]);
        if by_blast {
            return;
        }
        let name = Text::translatable("entity.minecraft.end_crystal");
        let source = Source {
            direct: Some((id, name)),
            owner: attacker,
            ..Source::default()
        };
        self.explode_from(at, POWER, Interaction::Block, &source);
    }

    /// `EndCrystal.tick` where the dragon's fight is: fire in the air it stands in.
    pub(super) fn light_end_crystals(&mut self) {
        if self.dimension != END || self.entities.store.of::<EndCrystal>().is_empty() {
            return;
        }
        let cells: Vec<[i32; 3]> = self
            .entities
            .store
            .of::<EndCrystal>()
            .iter()
            .map(|crystal| crystal.position.map(|c| c.floor() as i32))
            .collect();
        for [x, y, z] in cells {
            if self.chunks.block_state(x, y, z).is_some_and(|s| s.air()) {
                self.set_fire([x, y, z]);
            }
        }
    }
}

#[cfg(test)]
mod tests;
