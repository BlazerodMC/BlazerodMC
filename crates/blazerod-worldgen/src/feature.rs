//! The features of biomes (`PlacedFeature`): what is placed, in which order, and where.
//!
//! A feature is a kind of thing to build (`Feature`, the "configured feature") and a
//! list of placement modifiers which choose the positions it is built at. A kind which
//! is not written yet is known by its name and builds nothing: [`Features::unwritten`]
//! lists those of a world. Its placement is run like any other.
//!
//! To write a kind: a variant of [`Kind`], read in [`Kind::from_json`]. A feature which
//! places others holds them as [`Nested`] ones.

mod bamboo;
mod blob;
mod coral;
mod crevasse;
mod decorate;
mod disk;
mod dungeon;
mod end;
pub use end::place_gateway;
mod fossil;
mod freeze;
mod geode;
mod ice;
mod lake;
mod large_speleothem;
mod magma;
mod multiface;
mod mushroom;
mod nether;
mod order;
mod ore;
mod patch;
mod pile;
mod placement;
mod plant;
mod predicate;
mod roots;
mod sculk;
mod select;
mod shape;
pub(crate) use predicate::tag;
pub(crate) use shape::{Shapes, Voxels};
mod speleothem;
mod spike;
mod spring;
mod stamp;
mod state;
mod survival;
mod tree;
mod vines;

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use blazerod_data::{Block, BlockState, WorldgenFeatureType};
use serde_json::Value;

use crate::{
    biome::BiomeSource,
    density::{LoadError, Registries},
    noise::SimplexNoise,
    provider::Anchors,
    random::{PositionalFactory, RandomSource},
    region::Region,
    terrain::{Biome, Terrain},
};
use placement::{Context, DOMAIN, Modifier};

/// Blocks a kind of feature may look at in one chunk, at every position it may reach.
const MAX_FEATURE_WORK: u64 = 1 << 30;

// Vanilla has none of these limits, and a datapack beyond them could hold a chunk
// worker for ever or fill its memory.
pub use decorate::TooMuchWork;
pub use survival::can_attach_to;
pub(crate) use survival::{face_is_full, sturdy};

/// Positions one placed feature may be built at in one chunk, counted as if every draw
/// were the largest: vanilla's own reach 74,112 (`crimson_forest_vegetation`).
const MAX_POSITIONS: u64 = 1 << 18;
/// Blocks tested and positions made by the modifiers of one placed feature in a chunk,
/// counted the same way: vanilla's own reach 3 million.
const MAX_WORK: u64 = 1 << 24;
/// Steps of the features of a biome, of which vanilla has 11.
const MAX_STEPS: usize = 64;
/// Features placed by one another. Vanilla has no limit; its own reach 4.
const MAX_DEPTH: u32 = 16;
/// Features of one biome, over all its steps.
const MAX_FEATURES_OF_A_BIOME: usize = 1024;

/// The heightmaps features read. Those of the terrain (`_WG`) are left as the terrain
/// step made them, the others follow the blocks features write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heightmap {
    WorldSurfaceWg,
    WorldSurface,
    OceanFloorWg,
    OceanFloor,
    MotionBlocking,
    MotionBlockingNoLeaves,
}

impl Heightmap {
    fn from_json(json: &Value) -> Result<Self, LoadError> {
        Ok(match json.as_str() {
            Some("WORLD_SURFACE_WG") => Self::WorldSurfaceWg,
            Some("WORLD_SURFACE") => Self::WorldSurface,
            Some("OCEAN_FLOOR_WG") => Self::OceanFloorWg,
            Some("OCEAN_FLOOR") => Self::OceanFloor,
            Some("MOTION_BLOCKING") => Self::MotionBlocking,
            Some("MOTION_BLOCKING_NO_LEAVES") => Self::MotionBlockingNoLeaves,
            _ => return invalid(format!("unknown heightmap {json}")),
        })
    }
}

/// A world a feature writes to: the region being generated, or the one of a running game,
/// where a fungus or a plant is grown. What is written is what is read back.
pub trait Writer: Level {
    /// `Level.setBlock` with vanilla's flags; false where nothing can be written.
    fn set_block(&mut self, pos: [i32; 3], state: BlockState, flags: u32) -> bool;
    /// `Level.destroyBlock`, before a block may be written over one: what is left is air,
    /// or the water which was in it. Nothing is dropped while land is made; a world which
    /// drops what it breaks does so here, and leaves the same.
    fn destroy(&mut self, pos: [i32; 3]) {
        let state = self.block(pos);
        let block = state.block();
        if block == Block::WATER || block == Block::LAVA {
            return;
        }
        let wet = state
            .properties()
            .any(|property| property == ("waterlogged", "true"));
        let left = if wet { Block::WATER } else { Block::AIR };
        if !state.air() {
            self.broke(pos, state);
        }
        self.set_block(pos, left.default_state(), 3);
    }
    /// Told of the block `state` which [`Writer::destroy`] takes away at `pos`.
    fn broke(&mut self, _pos: [i32; 3], _state: BlockState) {}
}

/// What features read of the world (`WorldGenLevel`). A position is `[x, y, z]`.
pub trait Level {
    /// Void air outside the heights of the dimension.
    fn block(&self, pos: [i32; 3]) -> BlockState;
    /// The height above the highest block of a column which counts for `map`, `min_y`
    /// if there is none.
    fn height(&self, map: Heightmap, x: i32, z: i32) -> i32;
    /// The biome of a block, as an index in the registry of the world; `y` is brought
    /// within the dimension.
    fn biome(&self, pos: [i32; 3]) -> u16;
    /// The lowest block of the dimension.
    fn min_y(&self) -> i32;
    /// The highest block of the dimension.
    fn max_y(&self) -> i32;
    /// `getRawBrightness` with no darkening: 0 where the chunks have no light yet.
    fn raw_brightness(&self, _pos: [i32; 3]) -> u8 {
        0
    }

    /// Whether `y` is within the dimension (`!isOutsideBuildHeight`).
    fn holds(&self, y: i32) -> bool {
        (self.min_y()..=self.max_y()).contains(&y)
    }
}

/// What a feature builds.
#[derive(Debug)]
pub enum Kind {
    /// `no_op`: nothing, successfully.
    NoOp,
    /// `ore`.
    Ore(ore::Ore),
    /// `scattered_ore`.
    ScatteredOre(ore::Ore),
    /// `simple_block`.
    SimpleBlock(Box<plant::SimpleBlock>),
    /// `block_column`.
    BlockColumn(plant::BlockColumn),
    /// `tree`.
    Tree(Box<tree::Tree>),
    /// `bamboo`.
    Bamboo(Box<bamboo::Bamboo>),
    /// `vines`.
    Vines,
    /// `lake`.
    Lake(Box<lake::Lake>),
    /// `spring_feature`.
    Spring(Box<spring::Spring>),
    /// `freeze_top_layer`.
    Freeze(Box<freeze::Freeze>),
    /// `disk`.
    Disk(Box<disk::Disk>),
    BlockBlob(Box<blob::Blob>),
    Spike(Box<spike::Spike>),
    /// `fallen_tree`.
    FallenTree(Box<tree::fallen::FallenTree>),
    /// One of the features which place other ones.
    RootSystem(Box<roots::RootSystem>),
    VegetationPatch(Box<patch::VegetationPatch>),
    /// With the blocks no feature replaces.
    MonsterRoom(&'static [u16]),
    Geode(Box<geode::Geode>),
    Coral(coral::Coral),
    Crevasse(Box<crevasse::Crevasse>),
    Mushroom(Box<mushroom::Mushroom>),
    /// `template`.
    Template(Box<stamp::Stamp>),
    Fossil(Box<fossil::Fossil>),
    Iceberg(ice::Iceberg),
    /// `blue_ice`, under this sea level.
    BlueIce(i32),
    Speleothem(Box<speleothem::Single>),
    SpeleothemCluster(Box<speleothem::Cluster>),
    LargeSpeleothem(Box<large_speleothem::LargeSpeleothem>),
    UnderwaterMagma(magma::Magma),
    Multiface(Box<multiface::Multiface>),
    SculkPatch(Box<sculk::SculkPatch>),
    Selector(select::Selector),
    BlockPile(Box<pile::BlockPile>),
    /// `netherrack_replace_blobs`.
    ReplaceBlobs(Box<nether::ReplaceBlobs>),
    Delta(Box<nether::Delta>),
    /// `random_neighbor_spread`.
    NeighborSpread(Box<nether::NeighborSpread>),
    HugeFungus(Box<nether::HugeFungus>),
    /// `stepped_column_cluster`.
    Columns(Box<nether::Columns>),
    /// `single_block_pillar`.
    Pillar(Box<nether::Pillar>),
    /// `projected_random_patchy_square`.
    PatchySquare(Box<nether::PatchySquare>),
    /// `end_island`.
    EndIsland,
    /// `end_platform`.
    EndPlatform,
    /// `end_gateway`.
    EndGateway(Box<end::Gateway>),
    /// `chorus_plant`, on these blocks.
    ChorusPlant(&'static [u16]),
    /// A kind of vanilla which is not written: nothing.
    Unwritten(&'static str),
}

impl Kind {
    /// Builds the feature at `origin`; false if it could not be.
    pub fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        match self {
            Self::NoOp => true,
            Self::Ore(ore) => ore.vein(region, random, origin),
            Self::ScatteredOre(ore) => ore.scatter(region, random, origin),
            Self::SimpleBlock(block) => block.place(region, random, origin),
            Self::BlockColumn(column) => column.place(region, random, origin),
            Self::Tree(tree) => tree.place(region, random, origin),
            Self::Bamboo(bamboo) => bamboo.place(region, random, origin),
            Self::Vines => vines::place(region, origin),
            Self::Lake(lake) => lake.place(region, random, origin),
            Self::Spring(spring) => spring.place(region, origin),
            Self::Freeze(freeze) => freeze.place(region, random, origin),
            Self::Disk(disk) => disk.place(region, random, origin),
            Self::BlockBlob(blob) => blob.place(region, random, origin),
            Self::Spike(spike) => spike.place(region, random, origin),
            Self::FallenTree(tree) => tree.place(region, random, origin),
            Self::RootSystem(roots) => roots.place(region, random, origin),
            Self::VegetationPatch(patch) => patch.place(region, random, origin),
            Self::MonsterRoom(kept) => dungeon::place(region, random, origin, kept),
            Self::Geode(geode) => geode.place(region, random, origin),
            Self::Coral(coral) => coral.place(region, random, origin),
            Self::Crevasse(crevasse) => crevasse.place(region, random, origin),
            Self::Mushroom(mushroom) => mushroom.place(region, random, origin),
            Self::Template(stamp) => stamp.place(region, random, origin),
            Self::Fossil(fossil) => fossil.place(region, random, origin),
            Self::Iceberg(iceberg) => iceberg.place(region, random, origin),
            Self::BlueIce(sea_level) => ice::blue_ice(region, random, origin, *sea_level),
            Self::Speleothem(column) => column.place(region, random, origin),
            Self::SpeleothemCluster(cluster) => cluster.place(region, random, origin),
            Self::LargeSpeleothem(cones) => cones.place(region, random, origin),
            Self::UnderwaterMagma(magma) => magma.place(region, random, origin),
            Self::Multiface(growth) => growth.place(region, random, origin),
            Self::SculkPatch(patch) => patch.place(region, random, origin),
            Self::Selector(selector) => selector.place(region, random, origin),
            Self::BlockPile(pile) => pile.place(region, random, origin),
            Self::ReplaceBlobs(blobs) => blobs.place(region, random, origin),
            Self::Delta(delta) => delta.place(region, random, origin),
            Self::NeighborSpread(spread) => spread.place(region, random, origin),
            Self::HugeFungus(fungus) => fungus.place(region, random, origin),
            Self::Columns(columns) => columns.place(region, random, origin),
            Self::Pillar(pillar) => pillar.place(region, random, origin),
            Self::PatchySquare(square) => square.place(region, random, origin),
            Self::EndIsland => end::island(region, random, origin),
            Self::EndPlatform => end::platform(region, origin),
            Self::EndGateway(gateway) => gateway.place(region, origin),
            Self::ChorusPlant(ground) => end::chorus(region, random, origin, ground),
            Self::Unwritten(_) => false,
        }
    }

    /// [`Self::place`] in any world, for the kinds which a running game grows and which
    /// can: `huge_fungus` and `random_neighbor_spread`. `None` for the others.
    pub fn grow(
        &self,
        world: &mut impl Writer,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> Option<bool> {
        match self {
            Self::NeighborSpread(spread) => Some(spread.place(world, random, origin)),
            Self::HugeFungus(fungus) => Some(fungus.place(world, random, origin)),
            _ => None,
        }
    }

    /// `TrunkPlacer.getBaseHeight`: the lowest trunk of a tree, `None` for another feature.
    pub fn base_height(&self) -> Option<i32> {
        match self {
            Self::Tree(tree) => Some(tree.base_height()),
            _ => None,
        }
    }

    /// The most one placement can cost, in blocks looked at.
    fn cost(&self) -> u64 {
        match self {
            Self::Ore(ore) | Self::ScatteredOre(ore) => ore.cost(),
            Self::SimpleBlock(block) => block.cost(),
            Self::BlockColumn(column) => column.cost(),
            Self::Tree(tree) => tree.cost(),
            Self::Bamboo(_) => bamboo::Bamboo::cost(),
            Self::Vines => 8,
            Self::EndIsland => end::ISLAND_COST,
            Self::EndPlatform => end::PLATFORM_COST,
            Self::EndGateway(_) => end::GATEWAY_COST,
            Self::ChorusPlant(_) => end::CHORUS_COST,
            Self::Lake(lake) => lake.cost(),
            Self::Spring(_) => spring::Spring::cost(),
            Self::Freeze(_) => freeze::Freeze::cost(),
            Self::Disk(disk) => disk.cost(),
            Self::BlockBlob(blob) => blob.cost(),
            Self::Spike(spike) => spike.cost(),
            Self::FallenTree(tree) => tree.cost(),
            Self::RootSystem(roots) => roots.cost(),
            Self::VegetationPatch(patch) => patch.cost(),
            Self::MonsterRoom(_) => dungeon::COST,
            Self::Geode(geode) => geode.cost(),
            Self::Coral(coral) => coral.cost(),
            Self::Crevasse(crevasse) => crevasse.cost(),
            Self::Mushroom(mushroom) => mushroom.cost(),
            Self::Template(stamp) => stamp.cost(),
            Self::Fossil(fossil) => fossil.cost(),
            Self::Iceberg(_) => ice::Iceberg::cost(),
            Self::BlueIce(_) => ice::blue_ice_cost(),
            // Its patch and its column of two.
            Self::Speleothem(_) => 16,
            Self::SpeleothemCluster(cluster) => cluster.cost(),
            Self::LargeSpeleothem(cones) => cones.cost(),
            Self::UnderwaterMagma(magma) => magma.cost(),
            Self::Multiface(_) => multiface::COST,
            Self::SculkPatch(patch) => patch.cost(),
            Self::Selector(selector) => selector.cost(),
            Self::BlockPile(pile) => pile.cost(),
            Self::ReplaceBlobs(blobs) => blobs.cost(),
            Self::Delta(delta) => delta.cost(),
            Self::NeighborSpread(spread) => spread.cost(),
            Self::HugeFungus(fungus) => fungus.cost(),
            Self::Columns(columns) => columns.cost(),
            Self::Pillar(pillar) => pillar.cost(),
            Self::PatchySquare(square) => square.cost(),
            Self::NoOp | Self::Unwritten(_) => 0,
        }
    }

    fn depth(&self) -> u32 {
        match self {
            Self::Tree(tree) => tree.depth(),
            Self::FallenTree(tree) => tree.depth(),
            Self::RootSystem(roots) => roots.depth(),
            Self::VegetationPatch(patch) => patch.depth(),
            Self::Coral(coral) => coral.depth(),
            Self::Selector(selector) => selector.depth(),
            Self::Pillar(pillar) => pillar.depth(),
            _ => 0,
        }
    }

    fn from_json(json: &Value, loader: &mut Loader) -> Result<Self, LoadError> {
        let name = json["type"].as_str().map(qualified);
        let kind = name.as_deref().and_then(WorldgenFeatureType::from_name);
        let Some(kind) = kind else {
            return invalid(format!("unknown feature type {}", json["type"]));
        };
        Ok(match kind.name() {
            "minecraft:no_op" => Self::NoOp,
            "minecraft:ore" => Self::Ore(ore::Ore::from_json(json)?),
            "minecraft:scattered_ore" => Self::ScatteredOre(ore::Ore::from_json(json)?),
            "minecraft:simple_block" => match plant::SimpleBlock::from_json(json, loader)? {
                Some(block) => Self::SimpleBlock(Box::new(block)),
                None => Self::Unwritten("minecraft:simple_block"),
            },
            "minecraft:block_column" => {
                Self::BlockColumn(plant::BlockColumn::from_json(json, loader)?)
            }
            "minecraft:tree" => match tree::Tree::from_json(json, loader)? {
                Some(tree) => Self::Tree(Box::new(tree)),
                None => Self::Unwritten("minecraft:tree"),
            },
            "minecraft:freeze_top_layer" => {
                Self::Freeze(Box::new(freeze::Freeze::from_loader(loader)?))
            }
            "minecraft:fossil" => match fossil::Fossil::from_json(json, loader.registries)? {
                Some(fossil) => Self::Fossil(Box::new(fossil)),
                None => Self::Unwritten("minecraft:fossil"),
            },
            "minecraft:template" => match stamp::Stamp::from_json(json)? {
                Some(stamp) => Self::Template(Box::new(stamp)),
                None => Self::Unwritten("minecraft:template"),
            },
            "minecraft:iceberg" => Self::Iceberg(ice::Iceberg::from_json(json, loader.sea_level)?),
            "minecraft:blue_ice" => Self::BlueIce(loader.sea_level),
            "minecraft:disk" => Self::Disk(Box::new(disk::Disk::from_json(json, loader)?)),
            "minecraft:block_blob" => {
                Self::BlockBlob(Box::new(blob::Blob::from_json(json, loader)?))
            }
            "minecraft:spike" => Self::Spike(Box::new(spike::Spike::from_json(json, loader)?)),
            "minecraft:fallen_tree" => match tree::fallen::FallenTree::from_json(json, loader)? {
                Some(tree) => Self::FallenTree(Box::new(tree)),
                None => Self::Unwritten("minecraft:fallen_tree"),
            },
            "minecraft:bamboo" => Self::Bamboo(Box::new(bamboo::Bamboo::from_json(json, loader)?)),
            "minecraft:vines" => Self::Vines,
            "minecraft:end_island" => Self::EndIsland,
            "minecraft:end_platform" => Self::EndPlatform,
            "minecraft:end_gateway" => Self::EndGateway(Box::new(end::Gateway::from_json(json)?)),
            "minecraft:chorus_plant" => {
                Self::ChorusPlant(tag("minecraft:block", "minecraft:supports_chorus_plant")?)
            }
            "minecraft:root_system" => match roots::RootSystem::from_json(json, loader)? {
                Some(roots) => Self::RootSystem(Box::new(roots)),
                None => Self::Unwritten("minecraft:root_system"),
            },
            name @ ("minecraft:vegetation_patch" | "minecraft:waterlogged_vegetation_patch") => {
                let pool = name == "minecraft:waterlogged_vegetation_patch";
                Self::VegetationPatch(Box::new(patch::VegetationPatch::from_json(
                    json, loader, pool,
                )?))
            }
            "minecraft:monster_room" => Self::MonsterRoom(predicate::tag(
                "minecraft:block",
                "minecraft:features_cannot_replace",
            )?),
            // Its noise is shaped by the seed of the world.
            "minecraft:geode" => match loader.seed {
                Some(seed) => Self::Geode(Box::new(geode::Geode::from_json(json, loader, seed)?)),
                None => Self::Unwritten("minecraft:geode"),
            },
            name @ ("minecraft:coral_claw" | "minecraft:coral_tree") => {
                let claw = name == "minecraft:coral_claw";
                Self::Coral(coral::Coral::from_json(json, loader, claw)?)
            }
            "minecraft:huge_brown_mushroom" | "minecraft:huge_red_mushroom" => {
                let red = name.as_deref() == Some("minecraft:huge_red_mushroom");
                Self::Mushroom(Box::new(mushroom::Mushroom::from_json(json, loader, red)?))
            }
            "minecraft:crevasse" => {
                Self::Crevasse(Box::new(crevasse::Crevasse::from_json(json, loader)?))
            }
            "minecraft:underwater_magma" => Self::UnderwaterMagma(magma::Magma::from_json(json)?),
            "minecraft:multiface_growth" => {
                Self::Multiface(Box::new(multiface::Multiface::from_json(json)?))
            }
            "minecraft:sculk_patch" => {
                Self::SculkPatch(Box::new(sculk::SculkPatch::from_json(json)?))
            }
            "minecraft:speleothem" => {
                Self::Speleothem(Box::new(speleothem::Single::from_json(json)?))
            }
            "minecraft:speleothem_cluster" => {
                Self::SpeleothemCluster(Box::new(speleothem::Cluster::from_json(json)?))
            }
            "minecraft:large_speleothem" => Self::LargeSpeleothem(Box::new(
                large_speleothem::LargeSpeleothem::from_json(json)?,
            )),
            "minecraft:lake" => Self::Lake(Box::new(lake::Lake::from_json(json, loader)?)),
            "minecraft:spring_feature" => {
                Self::Spring(Box::new(spring::Spring::from_json(json, loader)?))
            }
            name @ ("minecraft:random_selector"
            | "minecraft:simple_random_selector"
            | "minecraft:random_boolean_selector"
            | "minecraft:weighted_random_selector"
            | "minecraft:sequence"
            | "minecraft:overlay") => {
                Self::Selector(select::Selector::from_json(name, json, loader)?)
            }
            "minecraft:block_pile" => {
                Self::BlockPile(Box::new(pile::BlockPile::from_json(json, loader)?))
            }
            "minecraft:netherrack_replace_blobs" => {
                Self::ReplaceBlobs(Box::new(nether::ReplaceBlobs::from_json(json, loader)?))
            }
            "minecraft:delta_feature" => Self::Delta(Box::new(nether::Delta::from_json(json)?)),
            "minecraft:random_neighbor_spread" => {
                Self::NeighborSpread(Box::new(nether::NeighborSpread::from_json(json, loader)?))
            }
            "minecraft:huge_fungus" => {
                Self::HugeFungus(Box::new(nether::HugeFungus::from_json(json, loader)?))
            }
            "minecraft:stepped_column_cluster" => {
                Self::Columns(Box::new(nether::Columns::from_json(json, loader)?))
            }
            "minecraft:single_block_pillar" => {
                Self::Pillar(Box::new(nether::Pillar::from_json(json, loader)?))
            }
            "minecraft:projected_random_patchy_square" => {
                Self::PatchySquare(Box::new(nether::PatchySquare::from_json(json, loader)?))
            }
            name => Self::Unwritten(name),
        })
    }
}

/// The horizontal directions of `survival::STEPS`, in the order of
/// `Direction.Plane.HORIZONTAL`: north, east, south, west.
const HORIZONTAL: [usize; 4] = [2, 5, 3, 4];

/// The position next to `pos` towards the direction of this index in `survival::STEPS`.
fn step(pos: [i32; 3], direction: usize) -> [i32; 3] {
    offset_by(pos, survival::STEPS[direction].1)
}

/// `Util.shuffle`.
fn shuffle<T>(list: &mut [T], random: &mut impl RandomSource) {
    for i in (2..=list.len()).rev() {
        let other = random.next_int_bounded(i32::try_from(i).unwrap_or(i32::MAX)) as usize;
        list.swap(i - 1, other);
    }
}

/// A placed feature of a [`Features`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlacedId(usize);

/// A placed feature which another feature places: it has no biome filter, and draws
/// from the generator of the other.
#[derive(Debug)]
pub struct Nested {
    kind: Arc<Kind>,
    modifiers: Vec<Modifier>,
    noise: Arc<SimplexNoise>,
    work: u64,
    /// Kept, as walking a shared tree again for it would have no bound.
    depth: u32,
}

impl Nested {
    /// The most one placement can cost, in blocks looked at.
    fn work(&self) -> u64 {
        self.work
    }

    fn depth(&self) -> u32 {
        self.depth
    }

    /// `PlacedFeature.place`.
    fn place<R: RandomSource>(
        &self,
        region: &mut Region<'_>,
        random: &mut R,
        origin: [i32; 3],
    ) -> bool {
        let context = Context {
            noise: &self.noise,
            has_feature: None,
        };
        run(
            &self.modifiers,
            &context,
            region,
            random,
            origin,
            |region, random, pos| self.kind.place(region, random, pos),
        )
    }
}

/// Runs placement modifiers from `origin` (`FeaturePlacer`) and calls `build` at each
/// position they give, depth first: what a modifier draws for a position comes after all
/// that was built from the one before. Returns whether `build` did once.
fn run<L: Level, R: RandomSource>(
    modifiers: &[Modifier],
    context: &Context,
    level: &mut L,
    random: &mut R,
    origin: [i32; 3],
    mut build: impl FnMut(&mut L, &mut R, [i32; 3]) -> bool,
) -> bool {
    if modifiers.is_empty() {
        return build(level, random, origin);
    }
    let mut built = false;
    let mut waiting = vec![(origin, 0)];
    let mut outputs = Vec::new();
    while let Some((pos, index)) = waiting.pop() {
        outputs.clear();
        modifiers[index].modify(level, context, random, pos, &mut outputs);
        if index + 1 < modifiers.len() {
            waiting.extend(outputs.iter().rev().map(|&pos| (pos, index + 1)));
        } else {
            for &pos in &outputs {
                built |= build(level, random, pos);
            }
        }
    }
    built
}

#[derive(Debug)]
struct Placed {
    /// Empty for one written in the biome itself.
    name: String,
    kind: usize,
    modifiers: Vec<Modifier>,
    /// Shared by the placed features which are equal, as `hasFeature` compares them.
    content: usize,
    /// The most one chunk of it can cost, in blocks looked at.
    work: u64,
}

/// The features of the biomes of one world.
#[derive(Debug)]
pub struct Features {
    kinds: Vec<Arc<Kind>>,
    placed: Vec<Placed>,
    /// The features of each step, in the order of their indices.
    order: Vec<Vec<PlacedId>>,
    /// For each biome of the registry, the indices in `order` of its features by step.
    indices: Vec<Vec<Vec<usize>>>,
    /// For each biome of the registry, the [`Placed::content`] of its features.
    contents: Vec<HashSet<usize>>,
    noise: Arc<SimplexNoise>,
}

fn invalid<T>(what: impl std::fmt::Display) -> Result<T, LoadError> {
    Err(LoadError(what.to_string()))
}

fn qualified(name: &str) -> String {
    if name.contains(':') {
        name.to_owned()
    } else {
        format!("minecraft:{name}")
    }
}

/// The type of a dispatched codec, without its namespace.
fn kind(json: &Value) -> Result<&str, LoadError> {
    match json.get("type").and_then(Value::as_str) {
        Some(kind) => Ok(kind.strip_prefix("minecraft:").unwrap_or(kind)),
        None => invalid(format!("no type in {json}")),
    }
}

fn offset_by(pos: [i32; 3], offset: [i32; 3]) -> [i32; 3] {
    [0, 1, 2].map(|a| pos[a].wrapping_add(offset[a]))
}

// How far [`walk_down`] has gone on this thread.
#[cfg(test)]
thread_local!(static STEPS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) });

/// Goes down from `y` while `goes_on`, no further than `lowest`, and returns where it
/// stops. Data may put `y` anywhere, and nothing is there far above the world: the way
/// starts `above` blocks over it at most.
fn walk_down(
    level: &impl Level,
    y: i32,
    above: i32,
    lowest: i32,
    mut goes_on: impl FnMut(i32) -> bool,
) -> i32 {
    let mut y = y.min(level.max_y().saturating_add(above));
    while y > lowest && goes_on(y) {
        #[cfg(test)]
        STEPS.set(STEPS.get() + 1);
        y -= 1;
    }
    y
}

/// `markAboveForPostProcessing`: the two blocks over `pos`, up to the first of air.
fn mark_above(region: &mut Region<'_>, pos: [i32; 3]) {
    for up in 1..=2 {
        let above = offset_by(pos, [0, up, 0]);
        if region.block(above).air() {
            break;
        }
        region.mark_for_post_processing(above);
    }
}

/// What reading features needs.
struct Loader<'a> {
    registries: &'a Registries,
    biomes: &'a [Biome],
    anchors: Anchors,
    /// The height of the dimension.
    height: u32,
    region_random: PositionalFactory,
    /// The seed of the world, unknown for what grows by itself.
    seed: Option<i64>,
    sea_level: i32,
    noise: Arc<SimplexNoise>,
    /// How many features are being read one in another.
    depth: u32,
    kinds: Vec<Arc<Kind>>,
    placed: Vec<Placed>,
    named_kinds: HashMap<String, usize>,
    named_placed: HashMap<String, PlacedId>,
    named_nested: HashMap<String, Arc<Nested>>,
    contents: HashMap<String, usize>,
}

impl Loader<'_> {
    fn biome(&self, name: &str) -> Option<u16> {
        let index = self.biomes.iter().position(|biome| biome.name == name)?;
        u16::try_from(index).ok()
    }

    fn feature(&mut self, json: &Value) -> Result<usize, LoadError> {
        let name = json.as_str().map(qualified);
        if let Some(&kind) = name.as_ref().and_then(|name| self.named_kinds.get(name)) {
            return Ok(kind);
        }
        let entry = match &name {
            Some(name) => match self.registries.feature(name) {
                Some(entry) => entry,
                None => return invalid(format!("unknown feature {name}")),
            },
            None => json,
        };
        if self.depth > MAX_DEPTH {
            return invalid("features are placed by one another too deeply, or in a cycle");
        }
        self.depth += 1;
        let kind = Kind::from_json(entry, self);
        self.depth -= 1;
        let kind = kind?;
        if kind.depth() > MAX_DEPTH {
            return invalid("features are placed by one another too deeply");
        }
        self.kinds.push(Arc::new(kind));
        if let Some(name) = name {
            self.named_kinds.insert(name, self.kinds.len() - 1);
        }
        Ok(self.kinds.len() - 1)
    }

    /// A placed feature of a biome: a name, or written there.
    fn placed(&mut self, json: &Value) -> Result<PlacedId, LoadError> {
        let name = json.as_str().map(qualified).unwrap_or_default();
        if let Some(&id) = self.named_placed.get(&name) {
            return Ok(id);
        }
        let entry = if name.is_empty() {
            json
        } else {
            match self.registries.placed_feature(&name) {
                Some(entry) => entry,
                None => return invalid(format!("unknown placed feature {name}")),
            }
        };
        let (Some(feature), Some(list)) = (entry.get("feature"), entry["placement"].as_array())
        else {
            return invalid(format!("{name}: no feature or placement"));
        };
        // One written in a biome has no name: the biome is named by the caller.
        let context = |e: LoadError| match name.as_str() {
            "" => e,
            name => LoadError(format!("{name}: {e}")),
        };
        let kind = self.feature(feature).map_err(context)?;
        let modifiers = list
            .iter()
            .map(|json| Modifier::from_json(json, self))
            .collect::<Result<Vec<_>, _>>()
            .map_err(context)?;
        let cost = self.kinds[kind].cost();
        let work = self.check(&modifiers, cost).map_err(context)?;
        let next = self.contents.len();
        let content = *self.contents.entry(entry.to_string()).or_insert(next);
        let id = PlacedId(self.placed.len());
        self.placed.push(Placed {
            name: name.clone(),
            kind,
            modifiers,
            content,
            work,
        });
        if !name.is_empty() {
            self.named_placed.insert(name, id);
        }
        Ok(id)
    }

    /// A placed feature which a feature places: a name, or written there.
    fn nested(&mut self, json: &Value) -> Result<Arc<Nested>, LoadError> {
        let name = json.as_str().map(qualified);
        if let Some(nested) = name.as_ref().and_then(|n| self.named_nested.get(n)) {
            return Ok(Arc::clone(nested));
        }
        let entry = match &name {
            Some(name) => match self.registries.placed_feature(name) {
                Some(entry) => entry,
                None => return invalid(format!("unknown placed feature {name}")),
            },
            None => json,
        };
        let (Some(feature), Some(list)) = (entry.get("feature"), entry["placement"].as_array())
        else {
            return invalid(format!("no feature or placement in {entry}"));
        };
        let kind = self.feature(feature)?;
        let modifiers = list
            .iter()
            .map(|json| Modifier::from_json(json, self))
            .collect::<Result<Vec<_>, _>>()?;
        if modifiers.iter().any(Modifier::filters_biomes) {
            return invalid("a feature placed by another one may not filter on biomes");
        }
        let kind = Arc::clone(&self.kinds[kind]);
        let work = self.work(&modifiers, kind.cost())?;
        let depth = kind.depth();
        let noise = Arc::clone(&self.noise);
        let nested = Arc::new(Nested {
            kind,
            modifiers,
            noise,
            work,
            depth,
        });
        if let Some(name) = name {
            self.named_nested.insert(name, Arc::clone(&nested));
        }
        Ok(nested)
    }

    /// Vanilla's check of where a placement may reach, then our limits on its work.
    fn check(&self, modifiers: &[Modifier], cost: u64) -> Result<u64, LoadError> {
        let domain = modifiers.iter().fold([0, 0], |d, m| m.domain(d));
        if domain[0] < DOMAIN[0] || domain[1] > DOMAIN[1] {
            return invalid(format!(
                "placement covers {domain:?} in XZ, at most {DOMAIN:?}"
            ));
        }
        self.work(modifiers, cost)
    }

    /// The most running a placement can cost, every draw taken at its largest.
    fn work(&self, modifiers: &[Modifier], cost: u64) -> Result<u64, LoadError> {
        let mut positions = 1_u64;
        let mut work = 0_u64;
        for modifier in modifiers {
            let (most, cost) = modifier.bounds(self.height.into());
            work = work.saturating_add(positions.saturating_mul(cost));
            positions = positions.saturating_mul(most);
            if positions > MAX_POSITIONS || work > MAX_WORK {
                return invalid("placement may take too long");
            }
        }
        // A call takes time even where the feature looks at nothing: features which
        // place each other would otherwise multiply their calls for free.
        let placed = positions.saturating_mul(cost.saturating_add(1));
        if placed > MAX_FEATURE_WORK {
            return invalid("the feature may take too long");
        }
        Ok(work.saturating_add(placed))
    }

    /// The features of each step of a biome, as written.
    fn steps<'a>(&self, biome: &'a str, json: &'a Value) -> Result<Vec<Vec<&'a Value>>, LoadError> {
        let Some(steps) = json["features"].as_array() else {
            return invalid(format!("{biome}: no features"));
        };
        if steps.len() > MAX_STEPS {
            return invalid(format!("{biome}: more than {MAX_STEPS} steps"));
        }
        let steps: Vec<Vec<&Value>> = steps
            .iter()
            .map(|step| match step {
                Value::Array(list) => list.iter().collect(),
                one => vec![one],
            })
            .collect();
        if steps.iter().map(Vec::len).sum::<usize>() > MAX_FEATURES_OF_A_BIOME {
            return invalid(format!(
                "{biome}: more than {MAX_FEATURES_OF_A_BIOME} features"
            ));
        }
        let tag = |entry: &&Value| entry.as_str().is_some_and(|name| name.starts_with('#'));
        if steps.iter().flatten().any(tag) {
            return invalid(format!("{biome}: tags of features are not supported"));
        }
        Ok(steps)
    }
}

impl Terrain {
    /// The features of the biomes which `source` gives, in a world whose biomes are
    /// `biomes`, read from the biome, placed feature and feature registries.
    pub fn features(
        &self,
        registries: &Registries,
        biomes: &[Biome],
        source: &BiomeSource,
    ) -> Result<Features, LoadError> {
        self.features_with(registries, biomes, source, &[])
    }

    /// [`Self::features`] and the placed features `named`, which no biome need have: those
    /// of the pools of jigsaw structures.
    pub fn features_with(
        &self,
        registries: &Registries,
        biomes: &[Biome],
        source: &BiomeSource,
        named: &[&str],
    ) -> Result<Features, LoadError> {
        let mut loader = Loader {
            registries,
            biomes,
            anchors: self.anchors(),
            height: self.dimension_height(),
            sea_level: self.sea_level(),
            region_random: self.region_random(),
            seed: Some(self.seed()),
            noise: Arc::new(placement::biome_info_noise()),
            depth: 0,
            kinds: Vec::new(),
            placed: Vec::new(),
            named_kinds: HashMap::new(),
            named_placed: HashMap::new(),
            named_nested: HashMap::new(),
            contents: HashMap::new(),
        };
        let json = |biome: &Biome| match registries.biome(&biome.name) {
            Some(json) => Ok(json),
            None => invalid(format!("unknown biome {}", biome.name)),
        };
        let possible = source.possible_biomes();
        let mut lists: Vec<Vec<Vec<usize>>> = vec![Vec::new(); biomes.len()];
        for &index in &possible {
            let biome = &biomes[usize::from(index)];
            let entry = json(biome)?;
            for step in loader.steps(&biome.name, entry)? {
                let named = |e: LoadError| LoadError(format!("{}: {e}", biome.name));
                let step = step
                    .into_iter()
                    .map(|json| Ok(loader.placed(json).map_err(named)?.0));
                let step = step.collect::<Result<Vec<_>, LoadError>>()?;
                lists[usize::from(index)].push(step);
            }
        }
        let sources: Vec<&[Vec<usize>]> = possible
            .iter()
            .map(|&biome| lists[usize::from(biome)].as_slice())
            .collect();
        let Some(order) = order::sort(&sources) else {
            return invalid("feature order cycle found");
        };
        let mut positions = vec![HashMap::new(); order.len()];
        for (step, features) in order.iter().enumerate() {
            let ranked = features.iter().enumerate();
            positions[step].extend(ranked.map(|(index, &placed)| (placed, index)));
        }
        let indices = lists
            .iter()
            .map(|steps| {
                let ranked = steps.iter().enumerate();
                ranked
                    .map(|(step, list)| list.iter().map(|p| positions[step][p]).collect())
                    .collect()
            })
            .collect();
        for &name in named {
            loader.placed(&Value::from(name))?;
        }
        // A biome the source does not give may still be asked whether it has a feature.
        let contents = biomes
            .iter()
            .map(|biome| {
                let steps = loader.steps(&biome.name, json(biome)?)?;
                let ids = steps.into_iter().flatten().filter_map(|json| {
                    let name = json.as_str().map(qualified)?;
                    let id = loader.named_placed.get(&name)?;
                    Some(loader.placed[id.0].content)
                });
                Ok(ids.collect::<HashSet<_>>())
            })
            .collect::<Result<Vec<_>, LoadError>>();
        let mut contents = contents?;
        // Those written in a biome have no name to be found by.
        for &biome in &possible {
            let ids = lists[usize::from(biome)].iter().flatten();
            let ids = ids.map(|&id| loader.placed[id].content);
            contents[usize::from(biome)].extend(ids);
        }
        let order = order
            .into_iter()
            .map(|step| step.into_iter().map(PlacedId).collect())
            .collect();
        Ok(Features {
            kinds: loader.kinds,
            placed: loader.placed,
            order,
            indices,
            contents,
            noise: loader.noise,
        })
    }
}

/// The configured feature `name` by itself, for what grows in a running world, which may
/// have no noise terrain: `anchors` are the heights of its dimension.
pub fn configured(
    registries: &Registries,
    name: &str,
    anchors: Anchors,
) -> Result<Arc<Kind>, LoadError> {
    let mut loader = alone(registries, anchors);
    let kind = loader.feature(&Value::from(name))?;
    Ok(Arc::clone(&loader.kinds[kind]))
}

/// A reader of what is used by itself, out of any terrain.
fn alone(registries: &Registries, anchors: Anchors) -> Loader<'_> {
    Loader {
        registries,
        biomes: &[],
        anchors,
        height: anchors.height.unsigned_abs(),
        sea_level: anchors.sea_level,
        // Only `simple_block` draws from the generator of a region, which no tree places.
        region_random: PositionalFactory::Legacy { seed: 0 },
        seed: None,
        noise: Arc::new(placement::biome_info_noise()),
        depth: 0,
        kinds: Vec::new(),
        placed: Vec::new(),
        named_kinds: HashMap::new(),
        named_placed: HashMap::new(),
        named_nested: HashMap::new(),
        contents: HashMap::new(),
    }
}

/// A block state provider by itself, as a block transformer writes its own.
#[derive(Debug)]
pub struct BlockProvider(state::StateProvider);

impl BlockProvider {
    /// One which names no entry of a registry and reads no height of a dimension.
    pub fn read(json: &Value) -> Result<Self, LoadError> {
        let registries = Registries::default();
        let anchors = Anchors {
            min_y: 0,
            height: 0,
            sea_level: 0,
        };
        let loader = alone(&registries, anchors);
        state::StateProvider::from_json(json, &loader).map(Self)
    }

    /// `getOptionalState`: none where no rule holds.
    pub fn state(
        &self,
        level: &impl Level,
        random: &mut impl RandomSource,
        pos: [i32; 3],
    ) -> Option<BlockState> {
        self.0.optional(level, random, pos)
    }
}

impl Features {
    /// The features of each step, in the order of their indices.
    pub fn steps(&self) -> &[Vec<PlacedId>] {
        &self.order
    }

    /// The indices in [`Self::steps`] of the features of a biome at a step, in the order
    /// the biome lists them.
    pub fn of_biome(&self, biome: u16, step: usize) -> &[usize] {
        let steps = self.indices.get(usize::from(biome));
        steps.and_then(|s| s.get(step)).map_or(&[], Vec::as_slice)
    }

    /// The name of a placed feature, empty for one written in a biome.
    pub fn name(&self, placed: PlacedId) -> &str {
        &self.placed[placed.0].name
    }

    /// The most running a placed feature can cost in one chunk.
    fn work(&self, placed: PlacedId) -> u64 {
        self.placed[placed.0].work
    }

    /// What a placed feature builds.
    pub fn kind(&self, placed: PlacedId) -> &Kind {
        &self.kinds[self.placed[placed.0].kind]
    }

    /// The placed feature of this name, if a biome of the world has it.
    pub fn named(&self, name: &str) -> Option<PlacedId> {
        let name = qualified(name);
        let index = self.placed.iter().position(|placed| placed.name == name)?;
        Some(PlacedId(index))
    }

    /// The kinds of the features of this world which build nothing for want of being
    /// written, sorted.
    pub fn unwritten(&self) -> Vec<&'static str> {
        let mut names: Vec<_> = self
            .kinds
            .iter()
            .filter_map(|kind| match **kind {
                Kind::Unwritten(name) => Some(name),
                _ => None,
            })
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// Runs the placement of a feature of a biome from `origin`, the corner of the chunk
    /// decorated, and calls `build` at each position it gives (`FeaturePlacer`), depth
    /// first: what a modifier draws for a position comes after all that was built from
    /// the one before. Returns whether `build` did once.
    pub fn place<L: Level, R: RandomSource>(
        &self,
        placed: PlacedId,
        level: &mut L,
        random: &mut R,
        origin: [i32; 3],
        mut build: impl FnMut(&mut L, &mut R, &Kind, [i32; 3]) -> bool,
    ) -> bool {
        let feature = &self.placed[placed.0];
        let content = feature.content;
        let has_feature = |biome: u16| {
            let contents = self.contents.get(usize::from(biome));
            contents.is_some_and(|c| c.contains(&content))
        };
        let context = Context {
            noise: &self.noise,
            has_feature: Some(&has_feature),
        };
        let kind = &self.kinds[feature.kind];
        run(
            &feature.modifiers,
            &context,
            level,
            random,
            origin,
            |level, random, pos| build(level, random, kind, pos),
        )
    }
}
