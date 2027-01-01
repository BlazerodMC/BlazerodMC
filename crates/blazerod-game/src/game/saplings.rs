//! Saplings which grow, on random ticks and with bone meal (`SaplingBlock`,
//! `MangrovePropaguleBlock`, `AzaleaBlock`, `TreeGrower`). The trees are those of the
//! world generation: one is built over a copy of the chunks around its sapling, and the blocks
//! it wrote there are then written to the world, in the same order.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, LazyLock};

use blazerod_data::{Block, BlockState, properties};
use blazerod_protocol::BlockPos;
use blazerod_world::ChunkPos;
use blazerod_worldgen::density::Registries;
use blazerod_worldgen::feature::{self, Kind};
use blazerod_worldgen::provider::Anchors;
use blazerod_worldgen::random::RandomSource;
use blazerod_worldgen::region::{ProtoChunk, Region};

use super::Game;
use super::breaking::DESTROY_PARTICLES;
use crate::block::{Direction, has_tag, light_now};
use crate::collision::BlockView;
use crate::fluid::left_by;
use crate::generation::{registries, templates::connect};
use crate::world_change::{UPDATE_CLIENTS, UPDATE_KNOWN_SHAPE, UPDATE_SUPPRESS_DROPS};

/// `Block.UPDATE_NONE`, which the clients see all the same: they are told the state a position
/// is left with at the end of the tick.
const UNSEEN: u16 = 0;

static REGISTRIES: LazyLock<Option<Registries>> = LazyLock::new(|| match registries() {
    Ok(registries) => Some(registries),
    Err(error) => {
        log::error!("saplings will not grow: {error}");
        None
    }
});

/// Reads the data of the trees, which takes longer than a tick, before the first one.
pub(super) fn load_trees() {
    LazyLock::force(&REGISTRIES);
}

/// The trees read so far, `None` for one which cannot be built yet.
#[derive(Debug, Default)]
pub(super) struct Trees(HashMap<&'static str, Option<Arc<Kind>>>);

/// Names of trees, each with its weight.
type Choice = &'static [(&'static str, i32)];

/// What one kind of sapling grows into.
struct Grower {
    single: Choice,
    /// Instead of `single` when a flower is near, if any.
    flowered: Choice,
    /// From four saplings in a square.
    square: Choice,
}

fn grower(block: Block) -> Option<Grower> {
    let none: Choice = &[];
    let (single, flowered, square): (Choice, Choice, Choice) = match block {
        Block::OAK_SAPLING => (
            &[("oak", 9), ("fancy_oak", 1)],
            &[("oak_bees_005", 9), ("fancy_oak_bees_005", 1)],
            none,
        ),
        Block::SPRUCE_SAPLING => (
            &[("spruce", 1)],
            none,
            &[("mega_spruce", 1), ("mega_pine", 1)],
        ),
        Block::BIRCH_SAPLING => (&[("birch", 1)], &[("birch_bees_005", 1)], none),
        Block::JUNGLE_SAPLING => (
            &[("jungle_tree_no_vine", 1)],
            none,
            &[("mega_jungle_tree", 1)],
        ),
        Block::ACACIA_SAPLING => (&[("acacia", 1)], none, none),
        Block::CHERRY_SAPLING => (&[("cherry", 1)], &[("cherry_bees_005", 1)], none),
        Block::DARK_OAK_SAPLING => (none, none, &[("dark_oak", 1)]),
        Block::PALE_OAK_SAPLING => (none, none, &[("pale_oak_bonemeal", 1)]),
        Block::POPLAR_SAPLING => (
            &[
                ("red_poplar", 1),
                ("orange_poplar", 1),
                ("yellow_poplar", 1),
            ],
            none,
            none,
        ),
        Block::MANGROVE_PROPAGULE => (&[("mangrove", 15), ("tall_mangrove", 85)], none, none),
        Block::AZALEA | Block::FLOWERING_AZALEA => (&[("azalea_tree", 1)], none, none),
        _ => return None,
    };
    Some(Grower {
        single,
        flowered,
        square,
    })
}

/// `WeightedList.getRandom`: an empty list draws nothing.
fn draw(choice: Choice, random: &mut impl RandomSource) -> Option<&'static str> {
    let total: i32 = choice.iter().map(|&(_, weight)| weight).sum();
    if total == 0 {
        return None;
    }
    let mut at = random.next_int_bounded(total);
    let drawn = choice.iter().find(|&&(_, weight)| {
        at -= weight;
        at < 0
    });
    drawn.map(|&(name, _)| name)
}

impl Game {
    /// A random tick of a sapling: with light above, one in seven moves it on.
    pub(super) fn tick_sapling(&mut self, pos @ [x, y, z]: [i32; 3], state: BlockState) {
        if self.brightness_now([x, y + 1, z]) < 9 || self.loot.level.next_int_bounded(7) != 0 {
            return;
        }
        self.advance_sapling(pos, state);
    }

    /// A random tick of a propagule: one which hangs gets older, one which stands is a
    /// sapling which asks for no light.
    pub(super) fn tick_propagule(&mut self, pos: [i32; 3], state: BlockState) {
        if state.get(properties::HANGING) == Some(true) {
            let age = state.get(properties::AGE).filter(|&age| age < 4);
            if let Some(older) = age.and_then(|age| state.set(properties::AGE, age + 1)) {
                self.chunks.change_block(pos, older, UPDATE_CLIENTS);
            }
        } else if self.loot.level.next_int_bounded(7) == 0 {
            self.advance_sapling(pos, state);
        }
    }

    /// `SaplingBlock.advanceTree`: first the stage, then the tree. An azalea has no stage.
    pub(super) fn advance_sapling(&mut self, pos: [i32; 3], state: BlockState) {
        if state.get(properties::STAGE) == Some(0) {
            if let Some(ready) = state.set(properties::STAGE, 1) {
                self.chunks.change_block(pos, ready, UNSEEN);
            }
            return;
        }
        let Some(grower) = grower(state.block()) else {
            return;
        };
        // Drawn before the square is looked for, so also by a sapling which has none.
        if let Some(tree) = draw(grower.square, &mut self.loot.level)
            && let Some(corner) = self.square_of_saplings(pos, state.block())
        {
            let [x, y, z] = corner;
            let square = [[x, y, z], [x + 1, y, z], [x, y, z + 1], [x + 1, y, z + 1]];
            self.plant(tree, corner, &square);
            return;
        }
        let choice = self.choice(&grower, pos);
        if let Some(tree) = draw(choice, &mut self.loot.level) {
            self.plant(tree, pos, &[pos]);
        }
    }

    /// The trees a lone sapling at `pos` chooses from.
    fn choice(&self, grower: &Grower, pos: [i32; 3]) -> Choice {
        if !grower.flowered.is_empty() && self.flowers_near(pos) {
            grower.flowered
        } else {
            grower.single
        }
    }

    /// `isValidBonemealTarget` of a sapling or an azalea, `None` for another block. A sapling
    /// draws its trees to answer, whatever the answer.
    pub(super) fn tree_takes_bone_meal(
        &mut self,
        pos @ [x, y, z]: [i32; 3],
        state: BlockState,
    ) -> Option<bool> {
        let azalea = match state.block().bonemeal() {
            "SaplingBlock" => false,
            "AzaleaBlock" => true,
            // One which hangs only gets older; one which stands always takes it.
            "MangrovePropaguleBlock" if state.get(properties::HANGING) != Some(true) => {
                return Some(true);
            }
            _ => return None,
        };
        let grower = grower(state.block())?;
        if !azalea {
            let single = draw(self.choice(&grower, pos), &mut self.loot.level);
            let square = draw(grower.square, &mut self.loot.level);
            if single.is_none()
                && square.is_some()
                && self.square_of_saplings(pos, state.block()).is_none()
            {
                return Some(false);
            }
        }
        // The shortest tree of a kind is the first one of its list.
        let shortest = grower.single.first();
        let shortest = shortest.and_then(|&(name, _)| self.tree(name, pos)?.base_height());
        let mut top = y + shortest.unwrap_or(0);
        if azalea {
            let above = self.chunks.block_state(x, y + 1, z);
            if above.is_some_and(|above| above.fluid_amount() > 0) {
                return Some(false);
            }
            top += 2;
        }
        Some(self.chunks.heights(pos)?.contains(&top))
    }

    /// The north-west corner of a square of saplings of one kind which holds `pos`, the
    /// squares to its east and south tried first.
    fn square_of_saplings(&self, [x, y, z]: [i32; 3], sapling: Block) -> Option<[i32; 3]> {
        let is_sapling = |x, z| {
            let state = self.chunks.block_state(x, y, z);
            state.is_some_and(|state| state.block() == sapling)
        };
        let corners = [(x, z), (x, z - 1), (x - 1, z), (x - 1, z - 1)];
        let square = corners
            .into_iter()
            .find(|&(x, z)| (0..4).all(|i| is_sapling(x + i % 2, z + i / 2)));
        square.map(|(x, z)| [x, y, z])
    }

    /// Whether a flower is at most two blocks away to the sides, and one up or down.
    fn flowers_near(&self, [x, y, z]: [i32; 3]) -> bool {
        let flower = |[x, y, z]: [i32; 3]| {
            let state = self.chunks.block_state(x, y, z);
            state.is_some_and(|state| has_tag(state.block(), "minecraft:flowers"))
        };
        (-1..=1).any(|dy| (-2..=2).any(|dz| (-2..=2).any(|dx| flower([x + dx, y + dy, z + dz]))))
    }

    pub(super) fn tree(&mut self, name: &'static str, [x, _, z]: [i32; 3]) -> Option<Arc<Kind>> {
        let chunk = self.chunks.get(ChunkPos {
            x: x >> 4,
            z: z >> 4,
        })?;
        let anchors = Anchors {
            min_y: chunk.chunk.min_y(),
            height: chunk.chunk.sections().len() as i32 * 16,
            sea_level: self.sea_level(),
        };
        let read = || {
            let tree = feature::configured(REGISTRIES.as_ref()?, name, anchors);
            let tree = tree.inspect_err(|error| log::error!("tree {name}: {error}"));
            tree.ok()
                .filter(|tree| !matches!(**tree, Kind::Unwritten(_)))
        };
        self.trees.0.entry(name).or_insert_with(read).clone()
    }

    /// Takes the saplings away, grows `name` at `origin`, and puts them back if it does not
    /// fit there. They stay if the tree is not written.
    fn plant(&mut self, name: &'static str, origin: [i32; 3], saplings: &[[i32; 3]]) {
        let Some(tree) = self.tree(name, origin) else {
            return;
        };
        let mut before = Vec::with_capacity(saplings.len());
        for &pos in saplings {
            let [x, y, z] = pos;
            before.extend(self.chunks.block_state(x, y, z).map(|state| (pos, state)));
            let flags = UPDATE_CLIENTS | UPDATE_KNOWN_SHAPE | UPDATE_SUPPRESS_DROPS;
            // A propagule in water leaves its water.
            let left = self.chunks.block_state(x, y, z).map(left_by);
            self.chunks
                .change_block(pos, left.unwrap_or(Block::AIR.default_state()), flags);
        }
        if !self.build(&tree, origin) {
            for (pos, state) in before {
                self.chunks.change_block(pos, state, UNSEEN);
            }
        }
    }

    /// Places `tree` in the world, as far as it goes; false if it could not be.
    pub(super) fn build(&mut self, tree: &Kind, origin: [i32; 3]) -> bool {
        let [center_x, center_z] = [origin[0] >> 4, origin[2] >> 4];
        let around = (0..9).map(|i| {
            let at = ChunkPos {
                x: center_x + i % 3 - 1,
                z: center_z + i / 3 - 1,
            };
            let chunk = self.chunks.get(at)?;
            Some(ProtoChunk::new(chunk.chunk.clone()))
        });
        let around: Option<Vec<_>> = around.collect();
        let Some(Ok(mut around)) = around.map(<[ProtoChunk; 9]>::try_from) else {
            return false;
        };
        // What a tree asks of the light is what was there before it (`getRawBrightness`).
        let chunks = &self.chunks;
        let light = |pos| light_now(chunks, pos, 0);
        let mut region = Region::new(&mut around);
        region.light_with(&light);
        // A tree grown beside a fence joins it.
        region.join_with(connect);
        region.record_writes();
        let placed = tree.place(&mut region, &mut self.loot.level, origin);
        let writes = region.take_writes();
        let destroyed = region.take_destroyed();
        let edges = region.take_edges();
        let nests: BTreeMap<_, _> = around.iter().flat_map(|chunk| chunk.bees.clone()).collect();
        for (pos, state, flags) in writes {
            // The flags of the features are those of `Block`, all below its sixteenth bit.
            self.chunks.change_block(pos, state, flags as u16);
        }
        // `Level.destroyBlock`: its particles, then what it gives.
        for &([x, y, z], state) in &destroyed {
            let pos = BlockPos { x, y, z };
            self.event_around(DESTROY_PARTICLES, pos, state.id().into(), None);
        }
        eprintln!("DBG destroyed {destroyed:?}");
        self.drop_destroyed(&destroyed);
        for (pos, towards) in edges {
            self.chunks.ticks_at_edge(pos, Direction::ALL[towards % 6]);
        }
        for (pos, bees) in nests {
            self.chunks.keep_bee_nest(pos, bees);
        }
        placed
    }
}

#[cfg(test)]
mod tests;
