//! The `canSurvive` rules of the blocks which features place or ask `would_survive`
//! about, and of crops. Fire, which asks what burns around it, and the blocks no
//! feature places have none.

use blazerod_data::{Aabb, Block, BlockState, Fluid};

use super::{
    Level, offset_by,
    predicate::{in_block_tag, tag},
};
use crate::density::LoadError;

/// The faces in the order of `Direction`, and the step to the block on each side.
pub(super) const STEPS: [(&str, [i32; 3]); 6] = [
    ("down", [0, -1, 0]),
    ("up", [0, 1, 0]),
    ("north", [0, 0, -1]),
    ("south", [0, 0, 1]),
    ("west", [-1, 0, 0]),
    ("east", [1, 0, 0]),
];
const DOWN: usize = 0;
const UP: usize = 1;
/// `SupportType`.
pub(super) const FULL: usize = 0;
const CENTER: usize = 1;

/// What a plant stands on (`mayPlaceOn`).
#[derive(Debug)]
pub(super) enum Soil {
    Tag(&'static [u16]),
    CactusFlower(&'static [u16]),
    LilyPad {
        blocks: &'static [u16],
        fluids: &'static [u16],
    },
    Seagrass(&'static [u16]),
    SeaPickle,
    SmallDripleaf {
        any: &'static [u16],
        under_water: &'static [u16],
    },
}

#[derive(Debug)]
pub(super) enum Survival {
    Always,
    /// `VegetationBlock`.
    Plant(Soil),
    /// `DoublePlantBlock`: the upper half stands on the lower one.
    DoublePlant(Soil),
    /// `TallSeagrassBlock`: its lower half in a full block of water.
    TallSeagrass(Soil, &'static [u16]),
    /// A sturdy face of the block below (`MushroomBlock`, coral plants, litter).
    Sturdy(usize),
    /// A sturdy face of the block it is turned away from (crystals, wall fans).
    Facing,
    Carpet,
    MossyCarpet,
    /// `CropBlock`: farmland under it and a light of 8, which nothing has while chunks
    /// are made.
    Crop(&'static [u16]),
    Snow {
        never: &'static [u16],
        always: &'static [u16],
    },
    SoulFire(&'static [u16]),
    /// `FireBlock`: a floor, or a block beside it which burns.
    Fire,
    SporeBlossom {
        unstable: &'static [u16],
        water: &'static [u16],
    },
    HangingRoots,
    SugarCane {
        soil: &'static [u16],
        wet_blocks: &'static [u16],
        wet_fluids: &'static [u16],
    },
    Cactus {
        soil: &'static [u16],
        lava: &'static [u16],
    },
    /// The soil of a standing propagule, and what a hanging one hangs from.
    Propagule {
        soil: &'static [u16],
        support: &'static [u16],
    },
}

/// Whether the face of the shape towards `face` can hold, as `isFaceSturdy` asks.
pub(crate) fn sturdy(state: BlockState, face: usize, support: usize) -> bool {
    state.sturdy_faces() & (1 << (face * 3 + support)) != 0
}

/// The state of a property.
pub(super) fn property(state: BlockState, name: &str) -> &'static str {
    let found = state.properties().find(|p| p.0 == name);
    found.map_or("", |p| p.1)
}

/// A source: a full fluid which does not fall.
fn source(state: BlockState, fluids: &[u16]) -> bool {
    fluids.contains(&state.fluid().id()) && state.fluid_amount() == 8 && !state.fluid_falling()
}

/// The parts of the collision shape of `state` which reach a face, seen from there.
fn face_parts(shape: &'static [Aabb], face: usize) -> impl Iterator<Item = [f64; 4]> {
    // The axis of the face, then the two others.
    let [a, u, v] = [[1, 0, 2], [2, 0, 1], [0, 1, 2]][face / 2];
    let at = if face % 2 == 0 {
        0.000_000_1
    } else {
        0.999_999_9
    };
    let parts = shape.iter();
    let reaching = parts.filter(move |b| b[a] <= at && at < b[a + 3]);
    reaching.map(move |b| [b[u], b[v], b[u + 3], b[v + 3]])
}

/// `MultifaceBlock.canAttachTo`: the face of the support shape or that of the collision
/// shape is full. Leaves have only the second.
pub fn can_attach_to(state: BlockState, face: usize) -> bool {
    sturdy(state, face, FULL) || face_is_full(state.collision_shape(), face)
}

/// `isFaceFull(shape, face)`: the parts cover the whole square.
pub(crate) fn face_is_full(shape: &'static [Aabb], face: usize) -> bool {
    let parts: Vec<_> = face_parts(shape, face).collect();
    let cuts = |low: usize, high: usize| {
        let mut cuts: Vec<f64> = parts.iter().flat_map(|p| [p[low], p[high]]).collect();
        cuts.extend([0.0, 1.0]);
        cuts.retain(|c| (0.0..=1.0).contains(c));
        cuts.sort_by(f64::total_cmp);
        cuts.dedup();
        cuts
    };
    let [xs, zs] = [cuts(0, 2), cuts(1, 3)];
    xs.windows(2).all(|x| {
        zs.windows(2).all(|z| {
            let covers =
                |p: &[f64; 4]| p[0] <= x[0] && x[1] <= p[2] && p[1] <= z[0] && z[1] <= p[3];
            parts.iter().any(covers)
        })
    })
}

fn block_tag(name: &str) -> Result<&'static [u16], LoadError> {
    tag("minecraft:block", name)
}

fn fluid_tag(name: &str) -> Result<&'static [u16], LoadError> {
    tag("minecraft:fluid", name)
}

impl Soil {
    fn of(block: Block) -> Result<Option<Self>, LoadError> {
        let named = |name| Ok::<_, LoadError>(Some(Self::Tag(block_tag(name)?)));
        Ok(match block.soil() {
            "VegetationBlock" => named("minecraft:supports_vegetation")?,
            "NetherFungusBlock" | "NetherRootsBlock" => match block.soil_tag() {
                Some(name) => named(name)?,
                None => None,
            },
            "NetherSproutsBlock" => named("minecraft:supports_nether_sprouts")?,
            "AzaleaBlock" => named("minecraft:supports_azalea")?,
            "DryVegetationBlock" => named("minecraft:supports_dry_vegetation")?,
            "CactusFlowerBlock" => {
                let tag = block_tag("minecraft:support_override_cactus_flower")?;
                Some(Self::CactusFlower(tag))
            }
            "LilyPadBlock" => Some(Self::LilyPad {
                blocks: block_tag("minecraft:supports_lily_pad")?,
                fluids: fluid_tag("minecraft:supports_lily_pad")?,
            }),
            "SeagrassBlock" | "TallSeagrassBlock" => Some(Self::Seagrass(block_tag(
                "minecraft:cannot_support_seagrass",
            )?)),
            "SeaPickleBlock" => Some(Self::SeaPickle),
            "SmallDripleafBlock" => Some(Self::SmallDripleaf {
                any: block_tag("minecraft:supports_small_dripleaf")?,
                under_water: block_tag("minecraft:supports_vegetation")?,
            }),
            _ => None,
        })
    }

    /// Whether the plant may be at `pos`.
    fn holds(&self, level: &impl Level, pos: [i32; 3]) -> bool {
        let below = level.block(offset_by(pos, [0, -1, 0]));
        match *self {
            Self::Tag(tag) => in_block_tag(tag, below),
            Self::CactusFlower(tag) => in_block_tag(tag, below) || sturdy(below, UP, CENTER),
            Self::LilyPad { blocks, fluids } => {
                (source(below, fluids) || in_block_tag(blocks, below))
                    && level.block(pos).fluid() == Fluid::EMPTY
            }
            Self::Seagrass(never) => sturdy(below, UP, FULL) && !in_block_tag(never, below),
            Self::SeaPickle => {
                face_parts(below.collision_shape(), UP).next().is_some() || sturdy(below, UP, FULL)
            }
            Self::SmallDripleaf { any, under_water } => {
                let water = [Fluid::WATER.id()];
                in_block_tag(any, below)
                    || source(level.block(pos), &water) && in_block_tag(under_water, below)
            }
        }
    }
}

impl Survival {
    /// The rule of a block, `None` for one whose rule is not written.
    pub(super) fn of(block: Block) -> Result<Option<Self>, LoadError> {
        let soil = |kind: fn(Soil) -> Self| Ok::<_, LoadError>(Soil::of(block)?.map(kind));
        Ok(Some(match block.survival() {
            "BlockBehaviour" => Self::Always,
            "VegetationBlock" => return soil(Self::Plant),
            "DoublePlantBlock" | "SmallDripleafBlock" => return soil(Self::DoublePlant),
            "TallSeagrassBlock" => match Soil::of(block)? {
                Some(soil) => Self::TallSeagrass(soil, fluid_tag("minecraft:water")?),
                None => return Ok(None),
            },
            "MushroomBlock" => Self::Sturdy(CENTER),
            "LeafLitterBlock" | "BaseCoralPlantTypeBlock" => Self::Sturdy(FULL),
            "AbstractCrystalClusterBlock" | "BaseCoralWallFanBlock" => Self::Facing,
            "SeaPickleBlock" => return soil(Self::Plant),
            "CarpetBlock" => Self::Carpet,
            "CropBlock" => Self::Crop(block_tag("minecraft:supports_crops")?),
            "MossyCarpetBlock" => Self::MossyCarpet,
            "SnowLayerBlock" => Self::Snow {
                never: block_tag("minecraft:cannot_support_snow_layer")?,
                always: block_tag("minecraft:support_override_snow_layer")?,
            },
            "SoulFireBlock" => Self::SoulFire(block_tag("minecraft:soul_fire_base_blocks")?),
            "FireBlock" => Self::Fire,
            "SporeBlossomBlock" => Self::SporeBlossom {
                unstable: block_tag("minecraft:unstable_bottom_center")?,
                water: fluid_tag("minecraft:water")?,
            },
            "HangingRootsBlock" => Self::HangingRoots,
            "SugarCaneBlock" => Self::SugarCane {
                soil: block_tag("minecraft:supports_sugar_cane")?,
                wet_blocks: block_tag("minecraft:supports_sugar_cane_adjacently")?,
                wet_fluids: fluid_tag("minecraft:supports_sugar_cane_adjacently")?,
            },
            "CactusBlock" => Self::Cactus {
                soil: block_tag("minecraft:supports_cactus")?,
                lava: fluid_tag("minecraft:lava")?,
            },
            "MangrovePropaguleBlock" => Self::Propagule {
                soil: block_tag("minecraft:supports_mangrove_propagule")?,
                support: block_tag("minecraft:supports_hanging_mangrove_propagule")?,
            },
            _ => return Ok(None),
        }))
    }

    /// Whether `state`, of the block of this rule, can be at `pos`.
    pub(super) fn survives(&self, level: &impl Level, state: BlockState, pos: [i32; 3]) -> bool {
        let at = |offset| level.block(offset_by(pos, offset));
        let below = at([0, -1, 0]);
        let sides = [[0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
        let block = state.block();
        let on_lower_half = || below.block() == block && property(below, "half") == "lower";
        let upper = || property(state, "half") == "upper";
        match *self {
            Self::Fire => {
                sturdy(below, UP, FULL)
                    || STEPS.iter().any(|&(_, step)| {
                        let beside = at(step);
                        // `getIgniteOdds`: nothing under water burns.
                        beside.block().flammability().0 > 0
                            && !beside
                                .properties()
                                .any(|property| property == ("waterlogged", "true"))
                    })
            }
            Self::Always => true,
            Self::Plant(ref soil) => soil.holds(level, pos),
            Self::DoublePlant(ref soil) => {
                if upper() {
                    on_lower_half()
                } else {
                    soil.holds(level, pos)
                }
            }
            Self::TallSeagrass(ref soil, water) => {
                if upper() {
                    return on_lower_half();
                }
                let here = level.block(pos);
                soil.holds(level, pos)
                    && water.contains(&here.fluid().id())
                    && here.fluid_amount() == 8
            }
            Self::Sturdy(support) => sturdy(below, UP, support),
            Self::Facing => {
                let facing = property(state, "facing");
                let Some(face) = STEPS.iter().position(|step| step.0 == facing) else {
                    return false;
                };
                // The other faces come in pairs, one after its opposite.
                let against = at(STEPS[face ^ 1].1);
                sturdy(against, face, FULL)
            }
            Self::Carpet => !below.air(),
            Self::Crop(soil) => level.raw_brightness(pos) >= 8 && in_block_tag(soil, below),
            Self::MossyCarpet => {
                if property(state, "bottom") == "true" {
                    !below.air()
                } else {
                    below.block() == block && property(below, "bottom") == "true"
                }
            }
            Self::Snow { never, always } => {
                !in_block_tag(never, below)
                    && (in_block_tag(always, below)
                        || face_is_full(below.collision_shape(), UP)
                        || below.block() == block && property(below, "layers") == "8")
            }
            Self::SoulFire(base) => in_block_tag(base, below),
            Self::SporeBlossom { unstable, water } => {
                let above = at([0, 1, 0]);
                !in_block_tag(unstable, above)
                    && sturdy(above, DOWN, CENTER)
                    && !water.contains(&level.block(pos).fluid().id())
            }
            Self::HangingRoots => sturdy(at([0, 1, 0]), DOWN, FULL),
            Self::SugarCane {
                soil,
                wet_blocks,
                wet_fluids,
            } => {
                below.block() == block
                    || in_block_tag(soil, below)
                        && sides.iter().any(|&[x, _, z]| {
                            let side = at([x, -1, z]);
                            wet_fluids.contains(&side.fluid().id())
                                || in_block_tag(wet_blocks, side)
                        })
            }
            Self::Cactus { soil, lava } => {
                let crowded = sides.iter().any(|&side| {
                    let side = at(side);
                    side.legacy_solid() || lava.contains(&side.fluid().id())
                });
                !crowded
                    && (below.block() == block || in_block_tag(soil, below))
                    && !at([0, 1, 0]).legacy_liquid()
            }
            Self::Propagule { soil, support } => {
                if property(state, "hanging") == "true" {
                    in_block_tag(support, at([0, 1, 0]))
                } else {
                    in_block_tag(soil, below)
                }
            }
        }
    }
}
