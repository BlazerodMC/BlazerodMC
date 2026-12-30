//! `RuinedPortalStructure` and `RuinedPortalPiece`: one template of a broken portal,
//! turned, maybe mirrored, set on or under the ground and aged, with netherrack spread
//! around it and vines or leaves over it.

use blazerod_data::{Block, Template};
use serde_json::Value;

use super::{BoundingBox, Facing, Piece, PieceKind, Placing, shipwreck::PLACER};
use crate::{
    biome::BiomeSource,
    climate::Climate,
    density::LoadError,
    feature::{self, Heightmap, Level},
    random::{RandomSource, WorldgenRandom},
    region::Region,
    structure::{
        decay::{Decay, tagged},
        template::{Mirror, Processor, Rotation, Settings, by_name},
    },
    terrain::{Biome, Substance, Terrain},
};

const SMALL: [&str; 10] = [
    "minecraft:ruined_portal/portal_1",
    "minecraft:ruined_portal/portal_2",
    "minecraft:ruined_portal/portal_3",
    "minecraft:ruined_portal/portal_4",
    "minecraft:ruined_portal/portal_5",
    "minecraft:ruined_portal/portal_6",
    "minecraft:ruined_portal/portal_7",
    "minecraft:ruined_portal/portal_8",
    "minecraft:ruined_portal/portal_9",
    "minecraft:ruined_portal/portal_10",
];
const GIANT: [&str; 3] = [
    "minecraft:ruined_portal/giant_portal_1",
    "minecraft:ruined_portal/giant_portal_2",
    "minecraft:ruined_portal/giant_portal_3",
];

/// The chance of netherrack around the middle of a portal, by the distance along the
/// blocks.
const SPREAD: [f32; 14] = [
    1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.9, 0.9, 0.8, 0.7, 0.6, 0.4, 0.2,
];

/// Where a portal lies (`VerticalPlacement`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    OnLandSurface,
    PartlyBuried,
    OnOceanFloor,
    InMountain,
    Underground,
    InNether,
}

impl Site {
    /// Each with its name in the data and in the files.
    pub(crate) const ALL: [(Self, &str); 6] = [
        (Self::OnLandSurface, "on_land_surface"),
        (Self::PartlyBuried, "partly_buried"),
        (Self::OnOceanFloor, "on_ocean_floor"),
        (Self::InMountain, "in_mountain"),
        (Self::Underground, "underground"),
        (Self::InNether, "in_nether"),
    ];
}

/// One of the portals a structure may make.
#[derive(Clone, Copy, Debug)]
struct Setup {
    site: Site,
    air_pocket: f32,
    mossiness: f32,
    overgrown: bool,
    vines: bool,
    can_be_cold: bool,
    blackstone: bool,
    weight: f32,
}

impl Setup {
    fn from_json(json: &Value) -> Option<Self> {
        let flag = |key: &str| json[key].as_bool();
        let part = |key: &str| {
            let value = json[key].as_f64()? as f32;
            (0.0..=1.0).contains(&value).then_some(value)
        };
        let site = json["placement"].as_str()?;
        let weight = json["weight"].as_f64()? as f32;
        Some(Self {
            site: Site::ALL.iter().find(|known| known.1 == site)?.0,
            air_pocket: part("air_pocket_probability")?,
            mossiness: part("mossiness")?,
            overgrown: flag("overgrown")?,
            vines: flag("vines")?,
            can_be_cold: flag("can_be_cold")?,
            blackstone: flag("replace_with_blackstone")?,
            weight: (weight > 0.0 && weight.is_finite()).then_some(weight)?,
        })
    }
}

/// What the structure of a portal asks for.
#[derive(Clone, Debug)]
pub struct Config {
    setups: Vec<Setup>,
    /// The temperature of each biome of the world, and whether it is `frozen`.
    climates: Vec<(f32, bool)>,
}

impl Config {
    /// # Errors
    ///
    /// If there is no setup, or one lacks a field or has one out of range.
    pub(crate) fn from_json(json: &Value, biomes: &[Biome]) -> Result<Self, LoadError> {
        let listed = json.as_array().filter(|listed| !listed.is_empty());
        let setups = listed.and_then(|l| l.iter().map(Setup::from_json).collect());
        let setups = setups.ok_or_else(|| LoadError(format!("bad setups {json}")))?;
        let climates = biomes.iter().map(|b| (b.temperature, b.frozen));
        Ok(Self {
            setups,
            climates: climates.collect(),
        })
    }

    /// The setup drawn by weight, a lone one without a draw.
    fn choose(&self, random: &mut WorldgenRandom) -> Setup {
        let total: f32 = self.setups.iter().map(|setup| setup.weight).sum();
        let mut drawn = self.setups.first().copied();
        if self.setups.len() > 1 {
            let mut pick = random.next_float();
            drawn = self.setups.iter().copied().find(|setup| {
                pick -= setup.weight / total;
                pick < 0.0
            });
        }
        // Vanilla throws if rounding leaves none: the last is taken.
        drawn.unwrap_or(self.setups[self.setups.len() - 1])
    }
}

/// What the piece of a portal is (`RuinedPortalPiece`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Portal {
    pub template: &'static str,
    /// The corner of the unturned template.
    pub position: [i32; 3],
    pub rotation: Rotation,
    /// `FRONT_BACK`, the one mirror a portal has.
    pub mirrored: bool,
    pub site: Site,
    pub cold: bool,
    pub mossiness: f32,
    /// The air of the template is written too.
    pub air_pocket: bool,
    pub overgrown: bool,
    pub vines: bool,
    pub blackstone: bool,
}

/// A mossiness is always a number: one read from a file is checked to be in 0..=1.
impl Eq for Portal {}

/// `BoundingBox.getCenter`.
fn center(bounds: BoundingBox) -> [i32; 3] {
    [0, 1, 2].map(|i| bounds.min[i] + (bounds.max[i] - bounds.min[i] + 1) / 2)
}

/// `0` and `1` are no chance, and draw nothing.
fn sample(random: &mut WorldgenRandom, chance: f32) -> bool {
    chance == 1.0 || chance != 0.0 && random.next_float() < chance
}

fn between(random: &mut WorldgenRandom, least: i32, most: i32) -> i32 {
    least + random.next_int_bounded(most - least + 1)
}

impl Portal {
    /// The name among the templates a portal can be.
    pub(crate) fn name_of(name: &str) -> Option<&'static str> {
        let mut known = SMALL.iter().chain(&GIANT);
        known.find(|&&known| known == name).copied()
    }

    /// The processors after the ignored blocks.
    fn processors(&self) -> [Processor; 1] {
        [Processor::Portal(Decay {
            mossiness: self.mossiness,
            cold: self.cold,
            sunk: self.site == Site::OnOceanFloor,
            blackstone: self.blackstone,
        })]
    }

    fn settings<'a>(&self, template: &Template, processors: &'a [Processor]) -> Settings<'a> {
        let [x, _, z] = template.size.map(|size| i32::from(size) / 2);
        Settings {
            mirror: if self.mirrored {
                Mirror::FrontBack
            } else {
                Mirror::None
            },
            rotation: self.rotation,
            pivot: [x, 0, z],
            position: self.position,
            ignored: if self.air_pocket {
                &[Block::STRUCTURE_BLOCK]
            } else {
                &[Block::STRUCTURE_BLOCK, Block::AIR]
            },
            own_random: false,
            processors,
            archaeology: None,
            waterlogging: true,
        }
    }

    /// The piece of this portal, its box that of its template.
    pub(crate) fn piece(self) -> Option<Piece> {
        let template = by_name(self.template)?;
        Some(Piece {
            bounds: self.settings(template, &[]).bounds(template),
            kind: PieceKind::RuinedPortal(self),
            facing: Some(Facing::North),
            gen_depth: 0,
            height_position: -1,
        })
    }

    /// The portal which starts in `chunk` (`findGenerationPoint`), with the biome at its
    /// corner, which says whether it may.
    pub(crate) fn start(
        config: &Config,
        terrain: &Terrain,
        source: &BiomeSource,
        chunk: [i32; 2],
        random: &mut WorldgenRandom,
    ) -> Option<(Piece, u16)> {
        let setup = config.choose(random);
        let air_pocket = sample(random, setup.air_pocket);
        let template = if random.next_float() < 0.05 {
            GIANT[random.next_int_bounded(3) as usize]
        } else {
            SMALL[random.next_int_bounded(10) as usize]
        };
        let rotation = Rotation::random(random);
        let mirrored = random.next_float() >= 0.5;
        let [x, z] = chunk.map(|c| c.wrapping_mul(16));
        let mut portal = Self {
            template,
            position: [x, 0, z],
            rotation,
            mirrored,
            site: setup.site,
            cold: false,
            mossiness: setup.mossiness,
            air_pocket,
            overgrown: setup.overgrown,
            vines: setup.vines,
            blackstone: setup.blackstone,
        };
        let bounds = portal.piece()?.bounds;
        portal.position[1] = portal.height(terrain, bounds, random);
        let y = portal.position[1];
        let (min_y, _) = terrain.height_range();
        let column = terrain.biome_column(source, [x >> 2, z >> 2]);
        let top = column.len().checked_sub(1)?;
        let quart = (y >> 2).saturating_sub(min_y >> 2);
        let biome = column[usize::try_from(quart).unwrap_or(0).min(top)];
        if setup.can_be_cold {
            let found = config.climates.get(usize::from(biome));
            portal.cold = found.is_some_and(|&(temperature, frozen)| {
                let climate = Climate::new();
                climate.temperature(temperature, frozen, [x, y, z], terrain.sea_level()) < 0.15
            });
        }
        Some((portal.piece()?, biome))
    }

    /// `findSuitableY`: a height drawn for the site, brought down until three of the four
    /// corners rest on something.
    fn height(&self, terrain: &Terrain, bounds: BoundingBox, random: &mut WorldgenRandom) -> i32 {
        let [x, _, z] = center(bounds);
        let sunk = self.site == Site::OnOceanFloor;
        let surface = if sunk {
            terrain.ocean_floor_height(x, z)
        } else {
            terrain.base_height(x, z)
        } - 1;
        let tall = bounds.max[1] - bounds.min[1] + 1;
        let (min_y, _) = terrain.height_range();
        let lowest = min_y + 15;
        let within = |random: &mut WorldgenRandom, least: i32, most: i32| {
            if least < most {
                between(random, least, most)
            } else {
                most
            }
        };
        let drawn = match self.site {
            Site::InNether if self.air_pocket => between(random, 32, 100),
            Site::InNether if random.next_float() < 0.5 => between(random, 27, 29),
            Site::InNether => between(random, 29, 100),
            Site::InMountain => within(random, 70, surface - tall),
            Site::Underground => within(random, lowest, surface - tall),
            Site::PartlyBuried => surface - tall + between(random, 2, 8),
            Site::OnLandSurface | Site::OnOceanFloor => surface,
        };
        let BoundingBox { min, max } = bounds;
        let corners = [
            [min[0], min[2]],
            [max[0], min[2]],
            [min[0], max[2]],
            [max[0], max[2]],
        ];
        let columns = corners.map(|[x, z]| terrain.base_column(x, z));
        let holds = |column: &Vec<Substance>, y: i32| {
            let index = usize::try_from(y - min_y).ok();
            let block = index.and_then(|index| column.get(index));
            block.is_some_and(|&block| {
                if sunk {
                    block == Substance::Solid
                } else {
                    !terrain.is_air(block)
                }
            })
        };
        let mut y = drawn;
        while y > lowest && columns.iter().filter(|column| holds(column, y)).count() < 3 {
            y -= 1;
        }
        y
    }
}

/// `postProcess`: the chunk which has the middle of the portal writes all of it, then
/// what surrounds it.
pub(super) fn place(piece: &mut Piece, portal: &Portal, placing: &mut Placing) {
    let Some(template) = by_name(portal.template) else {
        return;
    };
    let bounds = piece.bounds;
    if !placing.chunk_box.contains(center(bounds)) {
        return;
    }
    let region = &mut *placing.region;
    let processors = portal.processors();
    let settings = portal.settings(template, &processors);
    let all = placing.chunk_box.union(&bounds);
    let random = &mut *placing.random;
    PLACER.place(
        region,
        template,
        &settings,
        Some(all),
        random,
        placing.connect,
    );
    // What the jigsaws of the template become.
    for (pos, held) in settings.markers(template, all) {
        if let Some(block) = Block::from_name(held) {
            region.set_block(pos, block.default_state(), 3);
        }
    }
    spread_netherrack(portal, bounds, region, random);
    let BoundingBox { min, max } = bounds;
    // The netherrack under the floor of the portal drips down.
    for x in min[0] + 1..max[0] {
        for z in min[2] + 1..max[2] {
            if region.block([x, min[1], z]).block() == Block::NETHERRACK {
                drip(portal, region, [x, min[1] - 1, z], random);
            }
        }
    }
    if portal.vines || portal.overgrown {
        for z in min[2]..=max[2] {
            for y in min[1]..=max[1] {
                for x in min[0]..=max[0] {
                    if portal.vines {
                        vine(region, [x, y, z], random);
                    }
                    if portal.overgrown {
                        leaves(region, [x, y, z], random);
                    }
                }
            }
        }
    }
}

/// `canBlockBeReplacedByNetherrackOrMagma`.
fn replaceable(portal: &Portal, region: &Region, pos: [i32; 3]) -> bool {
    let state = region.block(pos);
    let block = state.block();
    block != Block::AIR
        && block != Block::OBSIDIAN
        && !tagged(state, "minecraft:features_cannot_replace")
        && (portal.site == Site::InNether || block != Block::LAVA)
}

/// Netherrack, or magma now and then where it is not cold.
fn heat(portal: &Portal, region: &mut Region, pos: [i32; 3], random: &mut WorldgenRandom) {
    if !replaceable(portal, region, pos) {
        return;
    }
    let block = if !portal.cold && random.next_float() < 0.07 {
        Block::MAGMA_BLOCK
    } else {
        Block::NETHERRACK
    };
    region.set_block(pos, block.default_state(), 3);
}

/// A column of up to nine blocks, each but the first as likely as not.
fn drip(portal: &Portal, region: &mut Region, mut pos: [i32; 3], random: &mut WorldgenRandom) {
    heat(portal, region, pos, random);
    for _ in 0..8 {
        if random.next_float() >= 0.5 {
            break;
        }
        pos[1] -= 1;
        heat(portal, region, pos, random);
    }
}

/// `spreadNetherrack`: the ground around the middle, the nearer the surer, where it is
/// no more than three blocks from the floor of the portal.
fn spread_netherrack(
    portal: &Portal,
    bounds: BoundingBox,
    region: &mut Region,
    random: &mut WorldgenRandom,
) {
    let follows = matches!(portal.site, Site::OnLandSurface | Site::OnOceanFloor);
    let heightmap = if portal.site == Site::OnOceanFloor {
        Heightmap::OceanFloorWg
    } else {
        Heightmap::WorldSurfaceWg
    };
    let [center_x, _, center_z] = center(bounds);
    let floor = bounds.min[1];
    let farthest = SPREAD.len() as i32;
    let across = bounds.max[0] - bounds.min[0] + bounds.max[2] - bounds.min[2] + 2;
    let nearer = random.next_int_bounded((8 - across / 2 / 2).max(1));
    for x in center_x - farthest..=center_x + farthest {
        for z in center_z - farthest..=center_z + farthest {
            let distance = (x - center_x).abs() + (z - center_z).abs() + nearer;
            let Some(&chance) = SPREAD.get(distance.max(0) as usize) else {
                continue;
            };
            if random.next_double() >= f64::from(chance) {
                continue;
            }
            let surface = region.height(heightmap, x, z) - 1;
            let y = if follows { surface } else { floor.min(surface) };
            let pos = [x, y, z];
            if (y - floor).abs() <= 3 && replaceable(portal, region, pos) {
                heat(portal, region, pos, random);
                if portal.overgrown {
                    leaves(region, pos, random);
                }
                drip(portal, region, [x, y - 1, z], random);
            }
        }
    }
}

/// A vine on one side of a block, drawn, if that side holds it and is open.
fn vine(region: &mut Region, [x, y, z]: [i32; 3], random: &mut WorldgenRandom) {
    let state = region.block([x, y, z]);
    if state.air() || state.block() == Block::VINE {
        return;
    }
    // North, east, south and west: the step, the face and the side the vine hangs on.
    const SIDES: [([i32; 2], usize, &str); 4] = [
        ([0, -1], 2, "south"),
        ([1, 0], 5, "west"),
        ([0, 1], 3, "north"),
        ([-1, 0], 4, "east"),
    ];
    let ([dx, dz], face, side) = SIDES[random.next_int_bounded(4) as usize];
    let next = [x + dx, y, z + dz];
    if region.block(next).air() && feature::face_is_full(state.collision_shape(), face) {
        let vine = Block::VINE.default_state();
        let vine = vine.with_property(side, "true").unwrap_or(vine);
        region.set_block(next, vine, 3);
    }
}

/// Jungle leaves on half of the netherrack which has air above.
fn leaves(region: &mut Region, [x, y, z]: [i32; 3], random: &mut WorldgenRandom) {
    let above = [x, y + 1, z];
    if random.next_float() < 0.5
        && region.block([x, y, z]).block() == Block::NETHERRACK
        && region.block(above).air()
    {
        let leaves = Block::JUNGLE_LEAVES.default_state();
        let leaves = leaves.with_property("persistent", "true").unwrap_or(leaves);
        region.set_block(above, leaves, 3);
    }
}
