//! Living coral (`CoralBlock`, `CoralPlantBlock` and the fans): out of water it dies, a few
//! seconds later.

use blazerod_data::{Block, BlockState, Fluid, properties};
use blazerod_world::ticks::NORMAL_PRIORITY;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::context::has_fluid_tag;
use super::{Direction, Ticked};
use crate::collision::BlockView;
use crate::loaded_chunks::LoadedChunks;

/// What the living coral `block` turns into, `None` for anything else.
fn dead(block: Block) -> Option<Block> {
    let living = matches!(
        block.class(),
        "CoralBlock" | "CoralPlantBlock" | "CoralFanBlock" | "CoralWallFanBlock"
    );
    let name = block.name().trim_start_matches("minecraft:");
    Block::from_name(&format!("minecraft:dead_{name}")).filter(|_| living)
}

/// `scanForWater`: in water itself, or with water on one of the six sides. A side which is not
/// loaded counts as water.
fn wet(view: &impl BlockView, pos: [i32; 3], state: BlockState) -> bool {
    let water = |fluid: Fluid| has_fluid_tag(fluid, "minecraft:water");
    state.get(properties::WATERLOGGED) == Some(true)
        || Direction::ALL.into_iter().any(|towards| {
            let [x, y, z] = towards.from(pos);
            view.block_state(x, y, z)
                .is_none_or(|next| water(next.fluid()))
        })
}

/// The tick of a coral which was found dry: what it leaves if it still is.
pub(super) fn tick(view: &impl BlockView, pos: [i32; 3], state: BlockState) -> Option<Ticked> {
    let dead = dead(state.block()).filter(|_| !wet(view, pos, state))?;
    let mut new = dead.default_state().with_properties_of(state);
    new = new.set(properties::WATERLOGGED, false).unwrap_or(new);
    // `setBlock` with 2.
    Some(Ticked::Seen(new))
}

impl LoadedChunks {
    /// `tryScheduleDieTick`: a living coral out of water dies 3 to 5 seconds later.
    pub(crate) fn coral_asks_tick(&mut self, pos: [i32; 3], state: BlockState) {
        if dead(state.block()).is_none() || wet(self, pos, state) {
            return;
        }
        let random = self
            .shape_random
            .get_or_insert_with(|| LegacyRandom::new(0));
        let delay = 60 + random.next_int_bounded(40);
        self.schedule_tick(pos, state.block(), delay, NORMAL_PRIORITY);
    }
}

#[cfg(test)]
mod tests;
