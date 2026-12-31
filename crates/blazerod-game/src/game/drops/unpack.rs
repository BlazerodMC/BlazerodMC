//! `RandomizableContainer.unpackLootTable`: the loot of a container is drawn from its table
//! by whoever reads its items first.

use blazerod_data::Block;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;

use super::{Game, TABLES};
use crate::collision::BlockView;
use crate::container;
use crate::inventory::Slot;
use crate::loot::Context;
use crate::player::index_of;
use crate::player::{identifier, number};

impl Game {
    /// The entry of the container `block` at `pos` with the loot of its table in its `Items`
    /// and the table gone, drawn with the luck of `player`. `None` if there is nothing to
    /// draw, or the table is not handled: the entry is then to be left as it is.
    pub(super) fn unpacked(
        &mut self,
        pos: BlockPos,
        block: Block,
        entity: &Compound,
        player: Option<i32>,
    ) -> Option<Compound> {
        // A chest or a barrel. Other blocks keep their table: they are not opened yet.
        if container::kind(block).is_none() || !container::awaits_loot(block, entity) {
            return None;
        }
        let table = identifier(entity.get("LootTable")?)?;
        let seed = match entity.get("LootTableSeed") {
            Some(Tag::Long(seed)) => *seed,
            seed => seed.and_then(number).map_or(0, |seed| seed as i64),
        };
        let luck = player
            .and_then(|id| self.players.get(&id))
            .map_or(0.0, |playing| {
                playing.player.value(const { index_of("minecraft:luck") }) as f32
            });
        let BlockPos { x, y, z } = pos;
        let context = Context {
            block_state: None,
            tool: None,
            through_projectile: false,
            explosion_radius: None,
            luck,
            this_entity: player.is_some(),
            on_fire: false,
            wool: None,
            chicken: None,
            killed_by_player: false,
            by_skeleton: false,
            baby: false,
            unfound_map: !self.found_target(pos),
            above: self.chunks.block_state(x, y + 1, z),
            below: self.chunks.block_state(x, y - 1, z),
            open_water: false,
            biome: None,
        };
        let size = container::size(block);
        let drawn = TABLES.chest_loot(
            table.as_str(),
            seed,
            &context,
            (0..size).collect(),
            &mut self.loot.sequences,
            self.loot.world_seed,
            &mut self.loot.level,
        );
        let drawn = match drawn {
            Ok(drawn) => drawn,
            Err(refusal) => {
                log::debug!("The loot table of {pos:?} is not drawn: {refusal:?}");
                return None;
            }
        };
        let mut slots = vec![Slot::Empty; size];
        for (slot, drop) in drawn {
            let mut components = drop.components();
            if let Some(map) = drop.chart.and_then(|chart| self.new_chart(pos, chart)) {
                let components = components.get_or_insert_default();
                for (key, value) in map.iter() {
                    components.insert(key.clone(), value.clone());
                }
            }
            let components = components.map(Tag::Compound);
            let stack = crate::crafting::stack(drop.item, drop.count, components.as_ref());
            slots[slot] = Slot::Stack(stack);
        }
        let mut unpacked = Compound::new();
        for (key, value) in entity.iter() {
            let name = key.to_string_lossy();
            if name != "LootTable" && name != "LootTableSeed" {
                unpacked.insert(key.clone(), value.clone());
            }
        }
        container::write(&mut unpacked, &slots);
        self.hunted(pos);
        Some(unpacked)
    }

    /// [`Self::unpacked`], in what the chunk keeps of the block at `pos`.
    pub(in crate::game) fn unpack_loot(&mut self, pos: BlockPos, player: Option<i32>) {
        let at = [pos.x, pos.y, pos.z];
        let state = self.chunks.block_state(pos.x, pos.y, pos.z);
        let (Some(state), Some(entity)) = (state, self.chunks.block_entity(at)) else {
            return;
        };
        if !container::awaits_loot(state.block(), entity) {
            return;
        }
        let entity = entity.clone();
        if let Some(entity) = self.unpacked(pos, state.block(), &entity, player) {
            self.chunks.replace_container(at, entity);
        }
    }
}
