//! `BrushItem`, and the loot of `BrushableBlockEntity`.

use blazerod_data::{Block, BlockState, Item, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::buckets::{CREATIVE_RANGE, RANGE, view};
use super::drops::TABLES;
use super::place::BLOCKS_SOURCE;
use crate::collision::BlockView;
use crate::entities::Entity;
use crate::inventory::{Slot, Stack, read_slot};
use crate::loaded_chunks::{Stroke, brushable, take_out};
use crate::loot::{Context, Tool};
use crate::player::{identifier, index_of, number};
use crate::raycast::{self, Hit};
use crate::world_change::UPDATE_ALL;
use blazerod_world::save::GameType;

/// `BrushItem.getUseDuration`.
const USE_TICKS: i32 = 200;
/// The level event of a block brushed clean, with its state.
const BRUSHED: i32 = 3008;

impl Game {
    /// `BrushItem.useOn`.
    pub(super) fn raise_brush(&mut self, id: i32, offhand: bool) -> bool {
        if self.brush_target(id).is_none() {
            return true;
        }
        if let Some(playing) = self.players.get_mut(&id)
            && let Some(stack) = playing.held(offhand)
        {
            playing.begin_use(offhand, &stack, USE_TICKS);
        }
        true
    }

    /// The block `id` looks at within reach, unless somebody or something stands before it.
    fn brush_target(&mut self, id: i32) -> Option<Hit> {
        let playing = self.players.get(&id)?;
        let creative = playing.player.game_mode == GameType::Creative;
        let range = RANGE + if creative { CREATIVE_RANGE } else { 0.0 };
        let [x, y, z] = playing.player.position;
        let eye = [x, y + f64::from(playing.size().eye), z];
        let towards = view(playing.player.yaw, playing.player.pitch);
        let to = std::array::from_fn(|i| eye[i] + towards[i] * range);
        let hit = raycast::clip(&self.chunks, eye, to, false)?;
        // Up to where the line enters the cell of the block.
        let (low, high) = (hit.pos, hit.pos.map(|c| c + 1));
        let (low, high) = (low.map(f64::from), high.map(f64::from));
        let reached = raycast::clip_box(low, high, eye, to).unwrap_or(1.0);
        let before = |bounds: crate::collision::Bounds| {
            let met = raycast::clip_box(bounds.min, bounds.max, eye, to);
            met.is_some_and(|met| met < reached)
        };
        let others = self.players.iter().any(|(&other, playing)| {
            other != id
                && playing.player.game_mode != GameType::Spectator
                && before(playing.size().bounds(playing.player.position))
        });
        let section = |by: i32| hit.pos.map(|c| c.saturating_add(by) >> 4);
        // `CAN_BE_PICKED`, of what is here.
        let stands = |_, entity: &Entity| {
            let picked = matches!(entity, Entity::Mob(_) | Entity::Falling(_) | Entity::Tnt(_));
            picked && !entity.removed()
        };
        let mut found = Vec::new();
        let store = &self.entities.store;
        store.find(section(-8), section(8), None, stands, &mut found);
        let entity = found
            .iter()
            .any(|&at| before(store.entry(at).entity.body().bounds()));
        (!others && !entity).then_some(hit)
    }

    /// `BrushItem.onUseTick`, `elapsed` ticks into the use: a stroke in ten ticks.
    pub(super) fn brush_tick(&mut self, id: i32, offhand: bool, elapsed: i32) {
        let Some(hit) = self.brush_target(id) else {
            if let Some(playing) = self.players.get_mut(&id) {
                playing.stop_using();
            }
            return;
        };
        if elapsed % 10 != 5 {
            return;
        }
        let pos @ [x, y, z] = hit.pos;
        let Some(state) = self.chunks.block_state(x, y, z) else {
            return;
        };
        let sound = match state.block() {
            Block::SUSPICIOUS_SAND => SoundEvent::ITEM_BRUSH_BRUSHING_SAND,
            Block::SUSPICIOUS_GRAVEL => SoundEvent::ITEM_BRUSH_BRUSHING_GRAVEL,
            _ => SoundEvent::ITEM_BRUSH_BRUSHING_GENERIC,
        };
        // The one who brushes plays it itself.
        let at = pos.map(|c| f64::from(c) + 0.5);
        self.play_sound(Some(id), at, sound.id().into(), BLOCKS_SOURCE, 1.0, 1.0);
        if !brushable(state.block()) {
            return;
        }
        let stroke = self.chunks.brush_stroke(pos, hit.face);
        if stroke == Stroke::TooSoon {
            return;
        }
        self.unpack_brushable(id, pos);
        if stroke == Stroke::Counted {
            return self.chunks.brush_dust(pos);
        }
        self.brushed_clean(pos, state);
        let slot = self
            .players
            .get(&id)
            .map(|playing| playing.hand_slot(offhand));
        if let Some(slot) = slot {
            self.damage_item(id, slot, 1);
        }
    }

    /// `unpackLootTable`: the first stroke which counts draws what is inside.
    fn unpack_brushable(&mut self, id: i32, pos @ [x, y, z]: [i32; 3]) {
        let Some(entity) = self.chunks.block_entity(pos) else {
            return;
        };
        let Some(table) = entity.get("LootTable").and_then(identifier) else {
            return;
        };
        let seed = match entity.get("LootTableSeed") {
            Some(Tag::Long(seed)) => *seed,
            seed => seed.and_then(number).map_or(0, |seed| seed as i64),
        };
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let luck = playing.player.value(const { index_of("minecraft:luck") }) as f32;
        let context = Context {
            block_state: None,
            tool: Some(Tool {
                item: Item::BRUSH,
                enchantments: &[],
            }),
            through_projectile: false,
            explosion_radius: None,
            luck,
            this_entity: true,
            on_fire: false,
            wool: None,
            chicken: None,
            killed_by_player: false,
            by_skeleton: false,
            baby: false,
            unfound_map: false,
            above: self.chunks.block_state(x, y + 1, z),
            below: self.chunks.block_state(x, y - 1, z),
        };
        let drawn = TABLES.draw(
            table.as_str(),
            seed,
            &context,
            &mut self.loot.sequences,
            self.loot.world_seed,
            &mut self.loot.level,
        );
        let drawn = match drawn {
            Ok(drawn) => drawn,
            Err(refusal) => return log::debug!("Nothing is drawn at {pos:?}: {refusal:?}"),
        };
        let item = drawn.into_iter().next().map(|drop| {
            let components = drop.components().map(Tag::Compound);
            crate::crafting::stack(drop.item, drop.count, components.as_ref())
        });
        self.chunks.write_brushable(pos, |entry| {
            take_out(entry, &["LootTable", "LootTableSeed"]);
            if let Some(item) = item {
                entry.insert("item", Tag::Compound(Stack::entry(&item)));
            }
        });
    }

    /// `brushingCompleted`: what was inside comes out by the face first brushed, and the
    /// block is sand or gravel.
    fn brushed_clean(&mut self, pos @ [x, y, z]: [i32; 3], state: BlockState) {
        let entry = self.chunks.block_entity(pos);
        let item = entry.and_then(|entry| entry.get("item")).map(read_slot);
        let face = entry.and_then(|entry| entry.get("hit_direction"));
        let face = face.and_then(number).map_or(1, |face| face as i32);
        if let Some(Slot::Stack(mut stack)) = item {
            // Some of it only, and what is over is gone.
            stack.count = stack.count.min(self.loot.level.next_int_bounded(21) + 10);
            let out = match face {
                0 => [0, -1, 0],
                2 => [0, 0, -1],
                3 => [0, 0, 1],
                4 => [-1, 0, 0],
                5 => [1, 0, 0],
                _ => [0, 1, 0],
            };
            let at = [x + out[0], y + out[1], z + out[2]].map(f64::from);
            let mut item = self.new_item([at[0] + 0.5, at[1] + 0.625, at[2] + 0.5], stack);
            item.velocity = [0.0; 3];
            self.add_item(item);
        }
        self.level_event(BRUSHED, pos, state.id().into());
        let left = match state.block() {
            Block::SUSPICIOUS_GRAVEL => Block::GRAVEL,
            _ => Block::SAND,
        };
        self.chunks
            .change_block(pos, left.default_state(), UPDATE_ALL);
    }
}

#[cfg(test)]
mod tests;
