//! `OceanRuinPieces`: templates rotted by a random of each position, set on the floor of the
//! sea, up to five of their sand or gravel blocks hiding loot, their chests placed by the
//! data markers. The drowned which other markers ask for are not made yet.

use blazerod_data::{Block, BlockState};

use super::{BoundingBox, Facing, Piece, PieceKind, Placing, shipwreck::PLACER};
use crate::{
    feature::{self, Heightmap, Level},
    random::{RandomSource, WorldgenRandom},
    region::{Loot, Region},
    structure::template::{Archaeology, Mirror, Processor, Rotation, Settings, by_name},
};

const WARM: [&str; 8] = [
    "minecraft:underwater_ruin/warm_1",
    "minecraft:underwater_ruin/warm_2",
    "minecraft:underwater_ruin/warm_3",
    "minecraft:underwater_ruin/warm_4",
    "minecraft:underwater_ruin/warm_5",
    "minecraft:underwater_ruin/warm_6",
    "minecraft:underwater_ruin/warm_7",
    "minecraft:underwater_ruin/warm_8",
];
const BIG_WARM: [&str; 4] = [
    "minecraft:underwater_ruin/big_warm_4",
    "minecraft:underwater_ruin/big_warm_5",
    "minecraft:underwater_ruin/big_warm_6",
    "minecraft:underwater_ruin/big_warm_7",
];
const BRICK: [&str; 8] = [
    "minecraft:underwater_ruin/brick_1",
    "minecraft:underwater_ruin/brick_2",
    "minecraft:underwater_ruin/brick_3",
    "minecraft:underwater_ruin/brick_4",
    "minecraft:underwater_ruin/brick_5",
    "minecraft:underwater_ruin/brick_6",
    "minecraft:underwater_ruin/brick_7",
    "minecraft:underwater_ruin/brick_8",
];
const CRACKED: [&str; 8] = [
    "minecraft:underwater_ruin/cracked_1",
    "minecraft:underwater_ruin/cracked_2",
    "minecraft:underwater_ruin/cracked_3",
    "minecraft:underwater_ruin/cracked_4",
    "minecraft:underwater_ruin/cracked_5",
    "minecraft:underwater_ruin/cracked_6",
    "minecraft:underwater_ruin/cracked_7",
    "minecraft:underwater_ruin/cracked_8",
];
const MOSSY: [&str; 8] = [
    "minecraft:underwater_ruin/mossy_1",
    "minecraft:underwater_ruin/mossy_2",
    "minecraft:underwater_ruin/mossy_3",
    "minecraft:underwater_ruin/mossy_4",
    "minecraft:underwater_ruin/mossy_5",
    "minecraft:underwater_ruin/mossy_6",
    "minecraft:underwater_ruin/mossy_7",
    "minecraft:underwater_ruin/mossy_8",
];
const BIG_BRICK: [&str; 4] = [
    "minecraft:underwater_ruin/big_brick_1",
    "minecraft:underwater_ruin/big_brick_2",
    "minecraft:underwater_ruin/big_brick_3",
    "minecraft:underwater_ruin/big_brick_8",
];
const BIG_CRACKED: [&str; 4] = [
    "minecraft:underwater_ruin/big_cracked_1",
    "minecraft:underwater_ruin/big_cracked_2",
    "minecraft:underwater_ruin/big_cracked_3",
    "minecraft:underwater_ruin/big_cracked_8",
];
const BIG_MOSSY: [&str; 4] = [
    "minecraft:underwater_ruin/big_mossy_1",
    "minecraft:underwater_ruin/big_mossy_2",
    "minecraft:underwater_ruin/big_mossy_3",
    "minecraft:underwater_ruin/big_mossy_8",
];

/// How many ruins a start can have: three of a large cold one, then up to eight small
/// cold ones around it.
pub(crate) const MOST: usize = 3 + 8 * 3;

/// What the structure of a ruin asks for (`OceanRuinStructure`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    pub warm: bool,
    pub large_probability: f32,
    pub cluster_probability: f32,
}

/// What one piece of a ruin is (`OceanRuinPiece`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ruin {
    pub template: &'static str,
    /// The corner of the unturned template: its height is found again by each chunk.
    pub position: [i32; 3],
    pub rotation: Rotation,
    /// The part of the blocks which stays.
    pub integrity: f32,
    pub warm: bool,
    pub large: bool,
}

/// An integrity is always a number: one read from a file is checked to be in 0..=1.
impl Eq for Ruin {}

impl Ruin {
    /// The name among the templates a ruin can be.
    pub(crate) fn name_of(name: &str) -> Option<&'static str> {
        [
            &WARM[..],
            &BIG_WARM,
            &BRICK,
            &CRACKED,
            &MOSSY,
            &BIG_BRICK,
            &BIG_CRACKED,
            &BIG_MOSSY,
        ]
        .into_iter()
        .flatten()
        .find(|&&known| known == name)
        .copied()
    }

    /// The one processor whose rot differs from ruin to ruin.
    fn rot(&self) -> [Processor; 1] {
        [Processor::Rot {
            integrity: self.integrity,
            rottable: None,
        }]
    }

    fn settings<'a>(&self, seed: i64, processors: &'a [Processor]) -> Settings<'a> {
        let (from, to, table) = if self.warm {
            let table = "minecraft:archaeology/ocean_ruin_warm";
            (Block::SAND, Block::SUSPICIOUS_SAND, table)
        } else {
            let table = "minecraft:archaeology/ocean_ruin_cold";
            (Block::GRAVEL, Block::SUSPICIOUS_GRAVEL, table)
        };
        Settings {
            mirror: Mirror::None,
            rotation: self.rotation,
            pivot: [0; 3],
            position: self.position,
            ignored: &[Block::AIR, Block::STRUCTURE_BLOCK],
            processors,
            own_random: false,
            waterlogging: true,
            archaeology: Some(Archaeology {
                from,
                to,
                table,
                limit: 5,
                seed,
            }),
        }
    }

    /// The piece of this ruin, its box that of its template.
    pub(crate) fn piece(self) -> Option<Piece> {
        let template = by_name(self.template)?;
        Some(Piece {
            bounds: self.settings(0, &[]).bounds(template),
            kind: PieceKind::OceanRuin(self),
            facing: Some(Facing::North),
            gen_depth: 0,
            height_position: -1,
        })
    }

    /// The pieces of the ruin which starts in `chunk` (`addPieces`).
    pub fn start(chunk: [i32; 2], config: Config, random: &mut WorldgenRandom) -> Vec<Piece> {
        let rotation = Rotation::random(random);
        let [x, z] = chunk.map(|c| c.wrapping_mul(16));
        let large = random.next_float() <= config.large_probability;
        let mut pieces = Vec::new();
        let integrity = if large { 0.9 } else { 0.8 };
        let first = Ruin {
            template: "",
            position: [x, 90, z],
            rotation,
            integrity,
            warm: config.warm,
            large,
        };
        add(&mut pieces, first, random);
        if large && random.next_float() <= config.cluster_probability {
            cluster(&mut pieces, first, random);
        }
        pieces
    }
}

/// The template of a ruin is drawn: a warm one is one piece, a cold one the same shape of
/// bricks, of cracked and of mossy bricks, each rotted more than the one before.
fn add(pieces: &mut Vec<Piece>, ruin: Ruin, random: &mut WorldgenRandom) {
    let draw = |names: &[&'static str], random: &mut WorldgenRandom| {
        random.next_int_bounded(names.len() as i32) as usize
    };
    if ruin.warm {
        let names: &[&str] = if ruin.large { &BIG_WARM } else { &WARM };
        let template = names[draw(names, random)];
        pieces.extend(Ruin { template, ..ruin }.piece());
        return;
    }
    let [bricks, cracked, mossy]: [&[&str]; 3] = if ruin.large {
        [&BIG_BRICK, &BIG_CRACKED, &BIG_MOSSY]
    } else {
        [&BRICK, &CRACKED, &MOSSY]
    };
    let drawn = draw(bricks, random);
    for (names, integrity) in [(bricks, ruin.integrity), (cracked, 0.7), (mossy, 0.5)] {
        let template = names[drawn];
        let ruin = Ruin {
            template,
            integrity,
            ..ruin
        };
        pieces.extend(ruin.piece());
    }
}

/// The box from a corner to where its opposite is turned to.
fn turned(corner: [i32; 3], size: [i32; 3], rotation: Rotation) -> BoundingBox {
    let settings = Settings {
        mirror: Mirror::None,
        rotation,
        pivot: [0; 3],
        position: corner,
        ignored: &[],
        processors: &[],
        own_random: false,
        archaeology: None,
        waterlogging: true,
    };
    let other = settings.world_pos(size);
    BoundingBox {
        min: [0, 1, 2].map(|i| corner[i].min(other[i])),
        max: [0, 1, 2].map(|i| corner[i].max(other[i])),
    }
}

/// Four to eight small ruins around a large one (`addClusterRuins`), those which would
/// touch it left out.
fn cluster(pieces: &mut Vec<Piece>, parent: Ruin, random: &mut WorldgenRandom) {
    let parent_box = turned(parent.position, [15, 0, 15], parent.rotation);
    let [x, z] = [parent_box.min[0], parent_box.min[2]];
    // Where each may be, from the low corner of the large one: the offset along `x`,
    // then the least and the most drawn, and the same along `z`.
    const PLACES: [[i32; 6]; 8] = [
        [-16, 1, 8, 16, 1, 7],
        [-16, 1, 8, 0, 1, 7],
        [-16, 1, 8, -16, 4, 8],
        [0, 1, 7, 16, 1, 7],
        [0, 1, 7, -16, 4, 6],
        [16, 1, 7, 16, 3, 8],
        [16, 1, 7, 0, 1, 7],
        [16, 1, 7, -16, 4, 8],
    ];
    let mut between = |least: i32, most: i32| least + random.next_int_bounded(most - least + 1);
    let mut places: Vec<[i32; 3]> = PLACES
        .iter()
        .map(|&[dx, x_least, x_most, dz, z_least, z_most]| {
            let along_x = dx + between(x_least, x_most);
            let along_z = dz + between(z_least, z_most);
            [x.wrapping_add(along_x), 90, z.wrapping_add(along_z)]
        })
        .collect();
    let ruins = between(4, 8);
    for _ in 0..ruins {
        if places.is_empty() {
            break;
        }
        let position = places.remove(random.next_int_bounded(places.len() as i32) as usize);
        let rotation = Rotation::random(random);
        if !turned(position, [5, 0, 6], rotation).intersects(&parent_box) {
            let ruin = Ruin {
                position,
                rotation,
                integrity: 0.8,
                large: false,
                ..parent
            };
            add(pieces, ruin, random);
        }
    }
}

/// `FluidTags.WATER`.
fn is_water(state: BlockState) -> bool {
    let water = feature::tag("minecraft:fluid", "minecraft:water").unwrap_or_default();
    water.contains(&state.fluid().id())
}

/// `getHeight`: the floor under the corner the ruin starts at, or one above the lowest
/// floor under it, if enough of its columns drop well below that corner.
fn height(region: &Region, [x, y, z]: [i32; 3], corner: [i32; 3]) -> i32 {
    // The tags of vanilla cannot lack.
    let ice = feature::tag("minecraft:block", "minecraft:ice").unwrap_or_default();
    let water = feature::tag("minecraft:fluid", "minecraft:water").unwrap_or_default();
    let open = |pos| {
        let state = region.block(pos);
        state.air() || water.contains(&state.fluid().id()) || ice.contains(&state.block().id())
    };
    let (mut lowest, mut deep) = (512, 0);
    for z in z.min(corner[2])..=z.max(corner[2]) {
        for x in x.min(corner[0])..=x.max(corner[0]) {
            let mut floor = y - 1;
            while open([x, floor, z]) && floor > region.min_y() + 1 {
                floor -= 1;
            }
            lowest = lowest.min(floor);
            deep += i32::from(floor < y - 3);
        }
    }
    let width = (x - corner[0]).abs();
    if y - 1 - lowest > 2 && deep > width - 2 {
        lowest + 1
    } else {
        y
    }
}

/// `postProcess`: the height from the world as this chunk finds it, then what of the
/// template is in the chunk, then what its markers ask for.
pub(super) fn place(piece: &mut Piece, ruin: &mut Ruin, placing: &mut Placing) {
    let Some(template) = by_name(ruin.template) else {
        return;
    };
    let region = &mut *placing.region;
    let [x, _, z] = ruin.position;
    ruin.position[1] = region.height(Heightmap::OceanFloorWg, x, z);
    let rot = ruin.rot();
    let settings = ruin.settings(placing.seed, &rot);
    let [along_x, _, along_z] = template.size.map(|size| i32::from(size) - 1);
    let corner = settings.world_pos([along_x, 0, along_z]);
    ruin.position[1] = height(region, ruin.position, corner);
    let settings = ruin.settings(placing.seed, &rot);
    piece.bounds = settings.bounds(template);
    PLACER.place(
        region,
        template,
        &settings,
        Some(placing.chunk_box),
        placing.random,
        placing.connect,
    );
    let sea_level = placing.terrain.sea_level();
    for (pos, metadata) in settings.markers(template, placing.chunk_box) {
        match metadata {
            "chest" => chest(region, pos, ruin.large, placing.random),
            // The drowned is left out: only the block it leaves is written.
            "drowned" => {
                let block = if pos[1] > sea_level {
                    Block::AIR
                } else {
                    Block::WATER
                };
                region.set_block(pos, block.default_state(), 2);
            }
            _ => {}
        }
    }
}

/// The chest of a marker, under water if the marker is, and its loot.
fn chest(region: &mut Region, pos: [i32; 3], large: bool, random: &mut WorldgenRandom) {
    let wet = is_water(region.block(pos));
    let chest = Block::CHEST.default_state();
    let waterlogged = chest.with_property("waterlogged", if wet { "true" } else { "false" });
    if region.set_block(pos, waterlogged.unwrap_or(chest), 2) {
        let table = if large {
            "minecraft:chests/underwater_ruin_big"
        } else {
            "minecraft:chests/underwater_ruin_small"
        };
        let seed = random.next_long();
        region.set_loot(pos, Loot { table, seed });
    }
}
