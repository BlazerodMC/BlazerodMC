//! The blocks which fall: from the cell they leave to the one they are set down in
//! (`FallingBlockEntity`).

use blazerod_data::{Block, BlockState, Item, properties};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::entity::EntityValue;

use super::Game;
use crate::body::cell;
use crate::collision::BlockView;
use crate::falling::{FallingBlock, is_free};
use crate::world_change::UPDATE_ALL;

/// `DATA_START_POS`, the first of the entity's own.
const DATA_START_POS: u8 = 8;
/// What a block which has nowhere to stay keeps of its speed as it lands.
const LANDING: [f64; 3] = [0.7, -0.5, 0.7];
/// `LevelEvent` of an anvil which is set down, and of one which breaks.
const ANVIL_LANDS: i32 = 1031;
const ANVIL_BREAKS: i32 = 1029;

/// What the clients are told of it besides its spawn packet.
pub(super) fn data(block: &FallingBlock) -> Vec<(u8, EntityValue<'static>)> {
    // The origin, where one which did not fall here has it, is what clients suppose.
    let [x, y, z] = block.start;
    let told = (block.start != [0; 3]).then(|| {
        let start = EntityValue::BlockPos(BlockPos { x, y, z });
        (DATA_START_POS, start)
    });
    told.into_iter().collect()
}

/// Whether a block falling into `current` takes its place (`canBeReplaced` with empty hands,
/// from above).
fn gives_way(current: BlockState) -> bool {
    match current.block() {
        // Only the thinnest snow.
        Block::SNOW => current.get(properties::LAYERS) == Some(1),
        _ => current.replaceable(),
    }
}

impl Game {
    /// The entity of `state`, which leaves the cell `pos` (`FallingBlockEntity.fall`).
    pub(super) fn spawn_falling(&mut self, pos: [i32; 3], state: BlockState) {
        let [x, y, z] = pos.map(f64::from);
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let at = [x + 0.5, y, z + 0.5];
        self.add_entity(FallingBlock::new(self.last_entity_id, uuid, at, state));
    }

    /// What becomes of the falling block at `at`, which stands on something or has been too
    /// long in the air.
    pub(super) fn settle_falling(&mut self, at: usize) {
        let Some(block) = self.entities.store.at_mut::<FallingBlock>(at) else {
            return;
        };
        let (state, position, on_ground) = (block.state, block.position, block.on_ground);
        let (drops, silent) = (block.drop_item, block.silent());
        let anvil = state.block().class() == "AnvilBlock" && !silent;
        if on_ground {
            block.velocity = [0, 1, 2].map(|a| block.velocity[a] * LANDING[a]);
        }
        let pos = cell(position);
        let [x, y, z] = pos;
        let current = self.chunks.block_state(x, y, z);
        if on_ground && current.is_some_and(|current| current.block() == Block::MOVING_PISTON) {
            // It waits for the block which moves to arrive.
            if let Some(block) = self.entities.store.at_mut::<FallingBlock>(at) {
                block.slow_down();
            }
            return;
        }
        let below = self.chunks.block_state(x, y - 1, z);
        let held = below.is_some_and(|below| !is_free(below));
        let stays = on_ground && held && current.is_some_and(gives_way);
        if let Some(block) = self.entities.store.at_mut::<FallingBlock>(at) {
            block.removed = true;
        }
        if stays && self.chunks.change_block(pos, state, UPDATE_ALL) {
            if anvil {
                self.level_event(ANVIL_LANDS, pos, 0);
            }
            return;
        }
        if drops && self.game_rules.values.entity_drops {
            // Not one which is given up in the air.
            if anvil && on_ground {
                self.level_event(ANVIL_BREAKS, pos, 0);
            }
            self.drop_block_item(position, state.block());
        }
    }

    /// `spawnAtLocation` of the item of `block`.
    fn drop_block_item(&mut self, position: [f64; 3], block: Block) {
        let Some(item) = Item::from_name(block.name()) else {
            return;
        };
        let mut item = self.new_item(position, crate::crafting::stack(item, 1, None));
        item.pickup_delay = 10;
        self.add_item(item);
    }
}

#[cfg(test)]
mod tests;
