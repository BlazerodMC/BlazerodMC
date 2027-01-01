//! The items which an ominous trial spawner drops on those who fight it: where the item spawner
//! appears, and what comes out of it.

use blazerod_data::SoundEvent;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::super::Game;
use super::super::arrows::NEUTRAL_SOURCE;
use super::super::drops::TABLES;
use super::super::place::BLOCKS_SOURCE;
use super::{Sight, packed, picked};
use crate::collision::BlockView;
use crate::inventory::Stack;
use crate::loot::Context;
use crate::ominous_item::OminousItem;
use crate::raycast::clip_collider;
use crate::trial_spawner::{self, Data};

/// Level event of an item let go.
const DROPPED: i32 = 3021;
/// The fewest ticks an item hangs, and how many more it may.
const HANGS: (i64, i32) = (60, 61);

/// `lowResolutionPosition`: what seeds the items of the spawners of one part of a world.
pub(super) fn coarse([x, y, z]: [i32; 3]) -> [i32; 3] {
    [x.div_euclid(30), y.div_euclid(20), z.div_euclid(30)]
}

impl Game {
    /// `spawnOminousOminousItemSpawner`, once its time has come.
    pub(super) fn hang_item(&mut self, pos: [i32; 3], range: i32, data: &mut Data) {
        if self.time < data.cooldown_ends_at {
            return;
        }
        let players = self.under_fire(pos, range, data);
        if players.is_empty() {
            return;
        }
        let Some(item) = self.item_to_drop(pos) else {
            return;
        };
        let Some(at) = self.place_above(pos, range, data, players) else {
            return;
        };
        let after = HANGS.0 + i64::from(self.entities.random.next_int_bounded(HANGS.1));
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let spawner = OminousItem::new(self.last_entity_id, uuid, at, Some(item), after);
        self.add_entity(spawner);
        let random = &mut self.entities.random;
        let pitch = (random.next_float() - random.next_float()) * 0.2 + 1.0;
        let heard = at.map(|c| c.floor() + 0.5);
        let sound = i32::from(SoundEvent::BLOCK_TRIAL_SPAWNER_SPAWN_ITEM_BEGIN.id());
        self.play_sound(None, heard, sound, BLOCKS_SOURCE, 1.0, pitch);
        // `ticksBetweenItemSpawners`.
        data.cooldown_ends_at = self.time + super::BETWEEN_ITEMS;
    }

    /// Where those of the fight stand who an item may be dropped on, and how high they are.
    pub(super) fn under_fire(
        &self,
        pos: [i32; 3],
        range: i32,
        data: &Data,
    ) -> Vec<([f64; 3], f32)> {
        let close = |at: [f64; 3]| {
            let away = (0..3).map(|a| (at[a] - f64::from(pos[a]) - 0.5).powi(2));
            away.sum::<f64>() <= f64::from(range).powi(2)
        };
        let fights = |playing: &&super::super::Playing| {
            let mode = playing.player.game_mode;
            let out = mode == GameType::Creative || mode == GameType::Spectator;
            data.players.contains(&playing.uuid)
                && !out
                && playing.player.health > 0.0
                && close(playing.player.position)
        };
        let players = self.players.values().filter(fights);
        players
            .map(|playing| {
                let at = playing.player.position;
                let bounds = playing.size().bounds(at);
                (at, (bounds.max[1] - bounds.min[1]) as f32)
            })
            .collect()
    }

    /// One item of the table of the spawner, rolled from the place so that it stays the same
    /// there, and drawn by how many of each it gave.
    pub(super) fn item_to_drop(&mut self, pos: [i32; 3]) -> Option<Stack> {
        let table = trial_spawner::item_drops(self.chunks.worker_entry(pos)?);
        let seed = self.loot.world_seed.wrapping_add(packed(coarse(pos)));
        let drops = TABLES
            .get(&table)
            .ok()?
            .roll(&Context::default(), &mut LegacyRandom::new(seed));
        let drops: Vec<(i32, Stack)> = drops
            .into_iter()
            .map(|drop| {
                let components = drop.components().map(blazerod_nbt::Tag::Compound);
                let stack = crate::crafting::stack(drop.item, 1, components.as_ref());
                (drop.count, stack)
            })
            .collect();
        picked(&mut self.entities.random, &drops)
    }

    /// `calculatePositionToSpawnSpawner`: above a creature of the fight or one of `players`,
    /// as high as nothing is in the way.
    pub(super) fn place_above(
        &mut self,
        pos: [i32; 3],
        range: i32,
        data: &Data,
        players: Vec<([f64; 3], f32)>,
    ) -> Option<[f64; 3]> {
        let among = if self.entities.random.next_bool() {
            let creatures = data.mobs.iter().filter_map(|&uuid| {
                let body = self.entities.store.by_uuid(uuid)?.body();
                let bounds = body.bounds();
                let away = (0..3).map(|a| (body.position[a] - f64::from(pos[a]) - 0.5).powi(2));
                (away.sum::<f64>() <= f64::from(range).powi(2))
                    .then_some((body.position, (bounds.max[1] - bounds.min[1]) as f32))
            });
            creatures.collect()
        } else {
            players
        };
        let ([x, y, z], height) = match among.len() {
            0 => return None,
            1 => among[0],
            many => {
                let many = i32::try_from(many).unwrap_or(i32::MAX);
                among[self.entities.random.next_int_bounded(many) as usize]
            }
        };
        let higher = self.entities.random.next_int_bounded(4);
        let top = [x, y + f64::from(height + 2.0 + higher as f32), z];
        let met = clip_collider(&Sight(&self.chunks), [x, y, z], top).map(|(met, _)| met);
        let [x, y, z] = met.unwrap_or_else(|| top.map(|c| c.floor() as i32));
        // Just under the block which the line ends in.
        let under = self.chunks.block_state(x, y - 1, z)?;
        under
            .collision_shape()
            .is_empty()
            .then(|| [x, y, z].map(|c| f64::from(c) + 0.5))
            .map(|[x, y, z]| [x, y - 1.0, z])
    }

    /// What the item spawner at `at` of the list does at this tick; whether it is one.
    pub(in crate::game) fn tick_item_spawner(&mut self, at: usize) -> bool {
        let Some(spawner) = self.entities.store.at_mut::<OminousItem>(at) else {
            return false;
        };
        let position = spawner.position;
        let block = position.map(|c| c.floor() as i32);
        let due = spawner.due();
        let item = due.then(|| spawner.item.take()).flatten();
        spawner.removed |= due;
        if !due {
            let heard = block.map(|c| f64::from(c) + 0.5);
            let sound = i32::from(SoundEvent::BLOCK_TRIAL_SPAWNER_ABOUT_TO_SPAWN_ITEM.id());
            self.play_sound(None, heard, sound, NEUTRAL_SOURCE, 1.0, 1.0);
        } else if let Some(stack) = item {
            self.let_go(position, stack);
            self.level_event(DROPPED, block, 1);
        }
        true
    }

    /// `spawnItem`: what flies is shot downwards, the rest falls. What flies and the server
    /// does not have is left out.
    pub(in crate::game) fn let_go(&mut self, at: [f64; 3], stack: Stack) {
        match stack.kind.item.defaults().dispense {
            Some("minecraft:fire_charge") => {
                let kind = stack.kind.item.name();
                log::warn!("ominous item spawner: {kind} is left out");
            }
            Some(
                "minecraft:default_projectile"
                | "minecraft:thrown_potion"
                | "minecraft:firework_rocket"
                | "minecraft:wind_charge",
            ) => {
                self.loose(at, [0.0, -1.0, 0.0], stack);
            }
            _ => {
                self.spawn_item(at, stack);
            }
        }
    }
}
