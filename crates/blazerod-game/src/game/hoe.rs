//! Tilling: what the block transformer of a hoe does (`Item.useOn`).

use blazerod_data::synced::TAGS;
use blazerod_data::{Block, Item};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::Direction as Face;

use super::Game;
use super::place::{BLOCKS_SOURCE, Click};
use crate::block::Direction;
use crate::collision::BlockView;
use crate::crafting;
use crate::world_change::UPDATE_ALL;

pub(super) fn is_hoe(item: Item) -> bool {
    let tags = TAGS.iter().find(|t| t.registry == "minecraft:item");
    let hoes = tags.and_then(|t| t.tags.iter().find(|t| t.0 == "minecraft:hoes"));
    hoes.is_some_and(|t| t.1.contains(&item.id()))
}

impl Game {
    /// Tills the clicked block with the hoe in `slot`. False if a hoe does nothing to it.
    pub(super) fn till(&mut self, id: i32, click: Click, slot: usize) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let (Some(clicked), Some(above)) = (
            self.chunks.block_state(x, y, z),
            self.chunks.block_state(x, y + 1, z),
        ) else {
            return false;
        };
        let face = match click.face {
            Face::Down => Direction::Down,
            Face::Up => Direction::Up,
            Face::North => Direction::North,
            Face::South => Direction::South,
            Face::West => Direction::West,
            Face::East => Direction::East,
        };
        let dirt = Block::DIRT;
        // Rooted dirt alone is tilled from any side (`disallowed_faces`).
        let open = above.air() && !matches!(face, Direction::Down);
        let (tilled, roots) = match clicked.block() {
            Block::ROOTED_DIRT => (dirt, true),
            Block::COARSE_DIRT if open => (dirt, false),
            Block::GRASS_BLOCK | Block::DIRT | Block::DIRT_PATH if open => (Block::FARMLAND, false),
            _ => return false,
        };
        if roots {
            let stack = crafting::stack(Item::HANGING_ROOTS, 1, None);
            self.pop_from_face(click.pos, face, stack);
        }
        self.chunks
            .change_block([x, y, z], tilled.default_state(), UPDATE_ALL);
        let at = [x, y, z].map(|c| f64::from(c) + 0.5);
        if let Some(sound) = super::eating::sound_id("minecraft:item.hoe.till") {
            self.play_sound(Some(id), at, sound, BLOCKS_SOURCE, 1.0, 1.0);
        }
        let creative = self
            .players
            .get(&id)
            .is_some_and(|playing| playing.player.abilities.instabuild);
        if !creative {
            self.damage_item(id, slot, 1);
        }
        true
    }
}
