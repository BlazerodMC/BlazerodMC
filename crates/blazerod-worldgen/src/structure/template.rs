//! Placing one of vanilla's structure templates (`StructureTemplate.placeInWorld`), with
//! the processors the pieces written so far use: blocks ignored, blocks rotted and a
//! few replaced by ones with loot. A template's
//! entities are not placed: none of those extracted has one.

use blazerod_data::{Block, BlockState, Fluid, TEMPLATES, Template};

use super::{decay::Decay, piece::BoundingBox, pool};
use crate::{
    density::LoadError,
    feature::{Level, Shapes, Voxels},
    random::{LegacyRandom, RandomSource, WorldgenRandom, position_seed},
    region::{Loot, Region},
};

/// The flags of a block written by a structure (`UPDATE_CLIENTS`), of the barrier which
/// clears the place of a block entity, and of what a neighbour changes.
const CLIENTS: u32 = 2;
const CLEARING: u32 = 820;
const KNOWN_SHAPE: u32 = 16;

/// Up, north, east, south and west: where a drowned block looks for a source to take.
const SOURCES: [usize; 5] = [1, 2, 5, 3, 4];
/// West, east, north, south, down and up (`UPDATE_SHAPE_ORDER`).
const NEIGHBOURS: [usize; 6] = [4, 5, 2, 3, 0, 1];
const STEPS: [[i32; 3]; 6] = [
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
    [-1, 0, 0],
    [1, 0, 0],
];

/// What a block becomes when the neighbour towards a direction, numbered as vanilla does,
/// is the second state: the connections of fences, stairs, chests and doors, whose rules
/// are those of a running world. The ticks asked of the block are already scheduled.
pub type Connect = dyn Fn(&Region<'_>, [i32; 3], BlockState, usize, BlockState) -> BlockState;

/// In vanilla's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mirror {
    None,
    LeftRight,
    FrontBack,
}

/// Clockwise, in vanilla's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rotation {
    None,
    Quarter,
    Half,
    ThreeQuarters,
}

impl Rotation {
    /// `Rotation.getRandom`.
    pub(crate) fn random(random: &mut WorldgenRandom) -> Self {
        let all = [Self::None, Self::Quarter, Self::Half, Self::ThreeQuarters];
        all[random.next_int_bounded(4) as usize]
    }
}

/// The rule which gives blocks to brush: up to `limit` blocks `from` of the whole template
/// become `to`, with loot whose seed is that of their position. With a limit, which are
/// taken is drawn from the seed of the world and the position of the template
/// (`CappedProcessor`); without one, every one is (a lone `rule`).
#[derive(Clone, Copy, Debug)]
pub struct Archaeology {
    pub from: Block,
    pub to: Block,
    pub table: &'static str,
    pub limit: usize,
    pub seed: i64,
}

/// What changes a block of a template before anything of it is written, or leaves it
/// out (`StructureProcessor`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Processor {
    /// `block_rot`: a block of these, or any without them, stays with this chance.
    Rot {
        integrity: f32,
        rottable: Option<&'static [u16]>,
    },
    /// `rule`, of one `block_match` to the default state of another block.
    Replace { from: Block, to: BlockState },
    /// `protected_blocks`: nothing replaces a block of these.
    Protected(&'static [u16]),
    /// The chain of a ruined portal, after its ignored blocks.
    Portal(Decay),
}

/// How a template is turned and where (`StructurePlaceSettings`).
#[derive(Clone, Copy, Debug)]
pub struct Settings<'a> {
    pub mirror: Mirror,
    pub rotation: Rotation,
    /// What it turns around, within it.
    pub pivot: [i32; 3],
    /// Where its corner would be, unturned.
    pub position: [i32; 3],
    /// The blocks of the template which are not placed.
    pub ignored: &'static [Block],
    /// Whether the palette is drawn from the random given to the placement, as for the
    /// feature which gives vanilla its own, and not from the position.
    pub own_random: bool,
    /// Asked in this order of each block, before the rule of the archaeology.
    pub processors: &'a [Processor],
    pub archaeology: Option<Archaeology>,
    /// Whether water already there fills what is placed in it (`LiquidSettings`).
    pub waterlogging: bool,
}

impl Settings<'_> {
    /// Where a position within the template is in the world.
    #[must_use]
    pub fn world_pos(&self, [mut x, y, mut z]: [i32; 3]) -> [i32; 3] {
        match self.mirror {
            Mirror::None => {}
            Mirror::LeftRight => z = -z,
            Mirror::FrontBack => x = -x,
        }
        let [px, _, pz] = self.pivot;
        let [x, z] = match self.rotation {
            Rotation::None => [x, z],
            Rotation::Quarter => [px + pz - z, pz - px + x],
            Rotation::Half => [px + px - x, pz + pz - z],
            Rotation::ThreeQuarters => [px - pz + z, px + pz - x],
        };
        let [to_x, to_y, to_z] = self.position;
        [x + to_x, y + to_y, z + to_z]
    }

    /// What the whole template covers.
    #[must_use]
    pub fn bounds(&self, template: &Template) -> BoundingBox {
        let [x, y, z] = template.size.map(|size| i32::from(size) - 1);
        let (a, b) = (self.world_pos([0; 3]), self.world_pos([x, y, z]));
        BoundingBox {
            min: [0, 1, 2].map(|i| a[i].min(b[i])),
            max: [0, 1, 2].map(|i| a[i].max(b[i])),
        }
    }

    /// The states of the palette drawn: even a lone one is.
    fn palette(&self, template: &Template, own: &mut impl RandomSource) -> &'static [[u16; 12]] {
        let [x, y, z] = self.position;
        let count = i32::try_from(template.palettes.len()).unwrap_or(1);
        let index = if self.own_random {
            own.next_int_bounded(count)
        } else {
            LegacyRandom::new(position_seed(x, y, z)).next_int_bounded(count)
        };
        template.palettes[index as usize]
    }

    /// What the processors make of the block `state` at `pos`: none to leave it out.
    fn apply(
        &self,
        region: &Region<'_>,
        pos: [i32; 3],
        mut state: BlockState,
        random: &mut impl RandomSource,
    ) -> Option<BlockState> {
        for &processor in self.processors {
            match processor {
                Processor::Rot {
                    integrity,
                    rottable,
                } => {
                    let rots = rottable.is_none_or(|tag| tag.contains(&state.block().id()));
                    if !rots {
                        continue;
                    }
                    // Its own random, or that of the position (`getRandom`).
                    let [x, y, z] = pos;
                    let drawn = if self.own_random {
                        random.next_float()
                    } else {
                        LegacyRandom::new(position_seed(x, y, z)).next_float()
                    };
                    if drawn > integrity {
                        return None;
                    }
                }
                Processor::Replace { from, to } => {
                    if state.block() == from {
                        state = to;
                    }
                }
                Processor::Portal(decay) => {
                    let turn = (self.mirror, self.rotation);
                    state = decay.apply(region, pos, state, turn)?;
                }
                Processor::Protected(tag) => {
                    if tag.contains(&region.block(pos).block().id()) {
                        return None;
                    }
                }
            }
        }
        Some(state)
    }
    /// The blocks of the whole template as the processors leave them (`processBlockInfos`),
    /// in its order.
    ///
    /// All are processed before one is written: the draws of the processors come first.
    /// Without a rule over the whole template, only those within `bounds` are.
    fn processed(
        &self,
        region: &Region<'_>,
        template: &'static Template,
        palette: &[[u16; 12]],
        turn: usize,
        bounds: Option<BoundingBox>,
        random: &mut impl RandomSource,
    ) -> Vec<Processed> {
        let within = bounds.filter(|_| self.archaeology.is_none());
        let kept = template.blocks.iter().filter_map(|&(at, state, held)| {
            let state = BlockState::from_id(palette[usize::from(state)][turn])?;
            let pos = self.world_pos(at.map(i32::from));
            let outside = within.is_some_and(|bounds| !bounds.contains(pos));
            if outside || self.ignored.contains(&state.block()) {
                return None;
            }
            Some(Processed {
                pos,
                state: self.apply(region, pos, state, random)?,
                held: usize::from(held)
                    .checked_sub(1)
                    .and_then(|held| template.held.get(held))
                    .copied(),
                loot: None,
                data: template.data.iter().find(|d| d.0 == at).map(|d| d.1),
            })
        });
        let mut blocks: Vec<Processed> = kept.collect();
        if let Some(archaeology) = self.archaeology {
            let [x, y, z] = self.position;
            let fork = LegacyRandom::new(archaeology.seed).next_long();
            let mut random = LegacyRandom::new(position_seed(x, y, z) ^ fork);
            // `Util.toShuffledList`.
            let mut order: Vec<usize> = (0..blocks.len()).collect();
            for size in (2..=order.len()).rev() {
                let with = random.next_int_bounded(i32::try_from(size).unwrap_or(i32::MAX));
                order.swap(size - 1, with as usize);
            }
            let found = order
                .into_iter()
                .filter(|&i| blocks[i].state.block() == archaeology.from)
                .take(archaeology.limit)
                .collect::<Vec<_>>();
            for i in found {
                let [x, y, z] = blocks[i].pos;
                let seed = LegacyRandom::new(position_seed(x, y, z)).next_long();
                let table = archaeology.table;
                blocks[i].state = archaeology.to.default_state();
                blocks[i].loot = Some(Loot { table, seed });
            }
        }
        blocks
    }

    /// What the jigsaws of the template within `bounds` become, turned with it.
    pub fn jigsaws(
        &self,
        template: &Template,
        bounds: BoundingBox,
    ) -> impl Iterator<Item = ([i32; 3], BlockState)> {
        let turn = self.mirror as usize * 4 + self.rotation as usize;
        let becomes = template.jigsaws.iter().filter_map(move |jigsaw| {
            let state = BlockState::from_id(jigsaw.becomes?[turn])?;
            Some((self.world_pos(jigsaw.at.map(i32::from)), state))
        });
        becomes.filter(move |&(pos, _)| bounds.contains(pos))
    }

    /// The data markers within `bounds`, with their metadata, in the order of the template.
    pub fn markers(
        &self,
        template: &Template,
        bounds: BoundingBox,
    ) -> impl Iterator<Item = ([i32; 3], &'static str)> {
        let marked = template.blocks.iter().filter_map(|&(at, _, held)| {
            let metadata = template.held.get(usize::from(held).checked_sub(1)?)?;
            let metadata = Some(*metadata).filter(|metadata| !metadata.is_empty())?;
            Some((self.world_pos(at.map(i32::from)), metadata))
        });
        marked.filter(move |&(pos, _)| bounds.contains(pos))
    }
}

/// A block of a template, processed.
struct Processed {
    pos: [i32; 3],
    state: BlockState,
    /// What its block entity holds, if it has one.
    held: Option<&'static str>,
    loot: Option<Loot>,
    /// What its block entity holds, as NBT.
    data: Option<&'static [u8]>,
}

/// The template of a name, such as `minecraft:shipwreck/with_mast`.
#[must_use]
pub fn by_name(name: &str) -> Option<&'static Template> {
    let found = TEMPLATES.binary_search_by_key(&name, |entry| entry.0);
    found.ok().map(|i| &TEMPLATES[i].1)
}

/// What places templates.
#[derive(Debug)]
pub struct Placer {
    shapes: Shapes,
}

impl Placer {
    /// # Errors
    ///
    /// If a tag the shapes need is missing from the data.
    pub fn load() -> Result<Self, LoadError> {
        Ok(Self {
            shapes: Shapes::load()?,
        })
    }

    /// Writes what of the template is within `bounds`, everything without them, in the nine
    /// chunks of the region. A chest or other container draws the seed of its loot.
    pub fn place(
        &self,
        region: &mut Region<'_>,
        template: &'static Template,
        settings: &Settings,
        bounds: Option<BoundingBox>,
        random: &mut impl RandomSource,
        connect: &Connect,
    ) {
        let palette = settings.palette(template, random);
        let turn = settings.mirror as usize * 4 + settings.rotation as usize;
        let blocks = settings.processed(region, template, palette, turn, bounds, random);
        let waterlogging = settings.waterlogging;
        let placed = write(region, blocks, bounds, waterlogging, random, CLIENTS);
        self.update_shapes(region, &placed, connect);
    }

    /// Writes what of a template piece of a jigsaw structure is within `bounds`, its
    /// blocks already processed. Its shapes are known: no neighbour changes them.
    pub(super) fn place_processed(
        &self,
        region: &mut Region<'_>,
        template: &'static Template,
        blocks: Vec<pool::Placed>,
        bounds: BoundingBox,
        waterlogging: bool,
        random: &mut impl RandomSource,
    ) {
        let blocks = blocks.into_iter().map(|block| Processed {
            pos: block.pos,
            state: block.state,
            held: block.held,
            loot: block.loot,
            data: block.held.and_then(|_| {
                let data = template.data.iter().find(|data| data.0 == block.at);
                data.map(|data| data.1)
            }),
        });
        let blocks = blocks.collect();
        let flags = CLIENTS | KNOWN_SHAPE;
        write(region, blocks, Some(bounds), waterlogging, random, flags);
    }

    /// The faces of what was placed, then each of its blocks against its neighbours.
    fn update_shapes(&self, region: &mut Region<'_>, placed: &[[i32; 3]], connect: &Connect) {
        let Some(mut voxels) = Voxels::around(placed.iter().copied()) else {
            return;
        };
        for &pos in placed {
            voxels.fill(pos);
        }
        self.shapes.at_edge(region, &voxels, connect);
        for &pos in placed {
            let state = region.block(pos);
            let new = NEIGHBOURS.into_iter().fold(state, |state, towards| {
                let neighbour = region.block(step(pos, towards));
                self.shapes
                    .updated(region, pos, state, towards, neighbour, connect)
            });
            if new != state {
                region.set_block(pos, new, CLIENTS | KNOWN_SHAPE);
            }
        }
    }
}

/// The loop of `placeInWorld` over processed blocks, then the water; answers where one
/// was written.
fn write(
    region: &mut Region<'_>,
    blocks: Vec<Processed>,
    bounds: Option<BoundingBox>,
    waterlogging: bool,
    random: &mut impl RandomSource,
    flags: u32,
) -> Vec<[i32; 3]> {
    let mut placed = Vec::new();
    // Positions with their own source, and those which may take that of a neighbour.
    let (mut sources, mut dry) = (Vec::new(), Vec::new());
    for Processed {
        pos,
        state: written,
        held,
        loot,
        data,
    } in blocks
    {
        if bounds.is_some_and(|bounds| !bounds.contains(pos)) {
            continue;
        }
        let before = region.block(pos);
        if held.is_some() || loot.is_some() {
            region.set_block(pos, Block::BARRIER.default_state(), CLEARING);
        }
        if !region.set_block(pos, written, flags) {
            continue;
        }
        placed.push(pos);
        if let Some(held) = held.filter(|_| written.loot_container()) {
            let seed = random.next_long();
            // The loot table of a container of a template, if it has one.
            if !held.is_empty() {
                region.set_loot(pos, Loot { table: held, seed });
            }
        }
        if let Some(loot) = loot {
            region.set_loot(pos, loot);
        }
        if let Some(data) = data {
            region.set_block_data(pos, data);
        }
        if !waterlogging {
            continue;
        }
        if is_source(written) {
            sources.push(pos);
        } else if holds_water(written) {
            fill(region, pos, before);
            if !is_source(before) {
                dry.push(pos);
            }
        }
    }
    flow(region, &sources, dry);
    placed
}

fn step(pos: [i32; 3], towards: usize) -> [i32; 3] {
    [0, 1, 2].map(|i| pos[i] + STEPS[towards][i])
}

fn is_source(state: BlockState) -> bool {
    state.fluid_amount() == 8 && !state.fluid_falling()
}

/// Whether water can be put in it (`LiquidBlockContainer` of a waterlogged block).
fn holds_water(state: BlockState) -> bool {
    state.with_property("waterlogged", "true").is_some()
        && !state.properties().any(|p| p == ("type", "double"))
}

/// `placeLiquid`: a source of water waterlogs what holds it, and puts out what of it
/// burns: a campfire or a candle.
fn fill(region: &mut Region<'_>, pos: [i32; 3], from: BlockState) {
    let water = is_source(from) && from.fluid() == Fluid::WATER;
    let state = region.block(pos);
    if let Some(filled) = state.with_property("waterlogged", "true").filter(|_| water)
        && filled != state
    {
        let filled = filled.with_property("lit", "false").unwrap_or(filled);
        region.set_block(pos, filled, 3);
        region.schedule_fluid_tick(pos, Fluid::WATER);
    }
}

/// The blocks which were placed where there was no source take one from a neighbour which
/// has one the template did not bring, until none takes one any more.
fn flow(region: &mut Region<'_>, locked: &[[i32; 3]], mut dry: Vec<[i32; 3]>) {
    let mut filled = true;
    while filled && !dry.is_empty() {
        filled = false;
        dry.retain(|&pos| {
            let mut from = region.block(pos);
            for towards in SOURCES {
                if is_source(from) {
                    break;
                }
                let next = step(pos, towards);
                let neighbour = region.block(next);
                if is_source(neighbour) && !locked.contains(&next) {
                    from = neighbour;
                }
            }
            let takes = is_source(from) && holds_water(region.block(pos));
            if takes {
                fill(region, pos, from);
                filled = true;
            }
            !takes
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use blazerod_world::{ChunkPos, chunk::Chunk, section::Section};

    use super::*;
    use crate::region::ProtoChunk;
    use crate::structure::piece::shipwreck::PLACER;

    /// Those of a chest of any kind, whose list is vanilla's.
    #[test]
    fn a_container_draws_the_seed_of_its_loot() {
        let loot = |name| {
            let block = Block::from_name(name).unwrap();
            block.default_state().loot_container()
        };
        for name in [
            "minecraft:chest",
            "minecraft:trapped_chest",
            "minecraft:copper_chest",
            "minecraft:waxed_oxidized_copper_chest",
            "minecraft:barrel",
            "minecraft:shulker_box",
            "minecraft:decorated_pot",
            "minecraft:crafter",
        ] {
            assert!(loot(name), "{name}");
        }
        for name in [
            "minecraft:ender_chest",
            "minecraft:furnace",
            "minecraft:stone",
        ] {
            assert!(!loot(name), "{name}");
        }
    }

    /// Any table of a container of a template is kept, with a seed drawn for each; a
    /// container with none draws its seed all the same.
    #[test]
    fn a_container_of_a_template_keeps_its_loot_table() {
        let (_, template) = TEMPLATES.iter().next().unwrap();
        let tables = [
            (Block::CHEST, "minecraft:chests/a"),
            (Block::DISPENSER, "minecraft:dispensers/a"),
            (Block::DECORATED_POT, "minecraft:pots/a"),
            (Block::BARREL, ""),
        ];
        let blocks = tables
            .iter()
            .enumerate()
            .map(|(x, &(block, held))| pool::Placed {
                at: [0; 3],
                pos: [x as i32, 10, 1],
                state: block.default_state(),
                held: Some(held),
                loot: None,
            });
        let bounds = BoundingBox {
            min: [0, 0, 0],
            max: [15, 63, 15],
        };
        let mut chunks = std::array::from_fn(air_chunk);
        let mut region = Region::new(&mut chunks);
        let mut random = LegacyRandom::new(5);
        let blocks = blocks.collect();
        PLACER.place_processed(&mut region, template, blocks, bounds, false, &mut random);
        let mut drawn = LegacyRandom::new(5);
        for (x, (_, held)) in tables.iter().enumerate() {
            let seed = drawn.next_long();
            let found = chunks[4].loot.get(&[x as i32, 10, 1]);
            let expected = (!held.is_empty()).then_some((*held, seed));
            assert_eq!(
                found.map(|loot| (loot.table, loot.seed)),
                expected,
                "{held}"
            );
        }
        assert_eq!(random.next_long(), drawn.next_long());
    }

    fn air_chunk(i: usize) -> ProtoChunk {
        let air = Block::AIR.default_state().id();
        let sections = (0..4).map(|_| Arc::new(Section::new(air, 1)));
        let pos = ChunkPos {
            x: i as i32 % 3 - 1,
            z: i as i32 / 3 - 1,
        };
        ProtoChunk::new(Chunk::new(pos, 0, sections.collect()))
    }

    /// Water goes from block to block, however far from its source they are listed, but
    /// not out of a source the template brought, and into no double slab.
    #[test]
    fn water_flows_from_block_to_block_but_not_from_what_was_placed() {
        let fence = Block::OAK_FENCE.default_state();
        let slab = Block::OAK_SLAB.default_state();
        let double = slab.with_property("type", "double").unwrap();
        let mut chunks = std::array::from_fn(air_chunk);
        let mut region = Region::new(&mut chunks);
        let row: Vec<[i32; 3]> = (1..6).map(|x| [x, 10, 1]).collect();
        for &pos in &row {
            region.set_block(pos, fence, 2);
        }
        region.set_block(row[4], double, 2);
        let source = [0, 10, 1];
        region.set_block(source, Block::WATER.default_state(), 2);
        let wet = |region: &Region<'_>, pos| {
            let state = region.block(pos);
            state.properties().any(|p| p == ("waterlogged", "true"))
        };
        let backwards: Vec<_> = row.iter().rev().copied().collect();
        flow(&mut region, &[source], backwards.clone());
        assert!(row.iter().all(|&pos| !wet(&region, pos)));
        // Falling water is no source: nothing takes it, nor is waterlogged by it.
        let falling = Block::WATER.default_state();
        let falling = falling.with_property("level", "8").unwrap();
        let [beside, under] = [[1, 10, 3], [1, 10, 5]];
        region.set_block([0, 10, 3], falling, 2);
        for pos in [beside, under] {
            region.set_block(pos, fence, 2);
        }
        flow(&mut region, &[], vec![beside]);
        fill(&mut region, under, falling);
        assert!(!wet(&region, beside) && !wet(&region, under));
        flow(&mut region, &[], backwards);
        let got: Vec<bool> = row.iter().map(|&pos| wet(&region, pos)).collect();
        assert_eq!(got, [true, true, true, true, false]);
    }

    /// What lies outside the box draws nothing from the random of the rot, unless a rule
    /// is over the whole template (`processBlockInfos`).
    #[test]
    fn only_the_blocks_within_the_box_draw_their_rot() {
        let template = by_name("minecraft:fossil/skull_4").unwrap();
        let mut chunks = std::array::from_fn(air_chunk);
        let mut region = Region::new(&mut chunks);
        let settings = Settings {
            mirror: Mirror::None,
            rotation: Rotation::None,
            pivot: [0; 3],
            position: [0, 10, 0],
            ignored: &[],
            own_random: true,
            waterlogging: true,
            archaeology: None,
            processors: &[Processor::Rot {
                integrity: 1.0,
                rottable: None,
            }],
        };
        let mut low = settings.bounds(template);
        low.max[1] = 10;
        let mut random = LegacyRandom::new(1);
        Placer::load().unwrap().place(
            &mut region,
            template,
            &settings,
            Some(low),
            &mut random,
            &|_, _, state, _, _| state,
        );
        // One draw for the palette, one for each block of the lowest layer.
        let layer = template
            .blocks
            .iter()
            .filter(|block| block.0[1] == 0)
            .count();
        assert!(layer > 0 && layer < template.blocks.len());
        let mut counted = LegacyRandom::new(1);
        counted.next_int_bounded(1);
        for _ in 0..layer {
            counted.next_float();
        }
        assert_eq!(random.next_long(), counted.next_long());
    }

    #[test]
    fn a_jigsaw_is_placed_turned_and_only_within_the_bounds() {
        let template = by_name("minecraft:village/desert/houses/desert_farm_2").unwrap();
        let settings = Settings {
            mirror: Mirror::FrontBack,
            rotation: Rotation::Half,
            pivot: [0; 3],
            position: [100, 60, 200],
            ignored: &[],
            own_random: false,
            processors: &[],
            archaeology: None,
            waterlogging: true,
        };
        let within = |min, max| {
            let found = settings.jigsaws(template, BoundingBox { min, max });
            found.collect::<Vec<_>>()
        };
        // At 0, 1, 3 in the template, facing east: west once mirrored, east once turned half round.
        let found = within([100, 61, 197], [100, 61, 197]);
        let [(pos, becomes)] = found[..] else {
            panic!("{found:?}");
        };
        assert_eq!(pos, [100, 61, 197]);
        assert_eq!(becomes.block(), Block::SMOOTH_SANDSTONE_STAIRS);
        assert!(becomes.properties().any(|one| one == ("facing", "east")));
        assert_eq!(within([101, 61, 197], [120, 70, 220]), []);
    }
}
