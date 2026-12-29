//! `Aquifer`: local levels of water and lava below the ground, one centre in each cell
//! of 16×12×16 blocks, and stone walls where two levels would meet.

use std::collections::HashMap;

use super::{BlockName, NO_LEVEL, Substance};
use crate::{
    density::{Function, LoadError, Volume},
    random::{PositionalFactory, RandomSource},
};

/// The chunks, from that of a centre, whose ground its level depends on: its own first.
const COLUMNS_AROUND: [[i32; 2]; 13] = [
    [0, 0],
    [-2, -1],
    [-1, -1],
    [0, -1],
    [1, -1],
    [-3, 0],
    [-2, 0],
    [-1, 0],
    [1, 0],
    [-2, 1],
    [-1, 1],
    [0, 1],
    [1, 1],
];

/// Below this similarity of two centres, a fluid between them stays still.
const STILL_BELOW: f64 = similarity(100, 144);

/// A fluid up to a level.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Status {
    level: i32,
    fluid: Substance,
}

impl Status {
    pub fn at(self, y: i32) -> Substance {
        if y < self.level {
            self.fluid
        } else {
            Substance::Air
        }
    }
}

/// The fluids of the noise settings (`NoiseBasedChunkGenerator.createFluidPicker`).
#[derive(Debug)]
pub(super) struct Fluids {
    sea: i32,
    default: Substance,
    /// What the default fluid is, whatever its properties.
    water: bool,
    lava: bool,
    air: bool,
}

impl Fluids {
    pub fn new(default: &BlockName, sea: i32) -> Self {
        let lava = default.id == "minecraft:lava";
        let still = default
            .properties
            .iter()
            .all(|(key, value)| key == "level" && value == "0");
        Self {
            sea,
            default: match default.id.as_str() {
                "minecraft:air" => Substance::Air,
                _ if lava && still => Substance::Lava,
                _ => Substance::DefaultFluid,
            },
            water: default.id == "minecraft:water",
            lava,
            air: matches!(
                default.id.as_str(),
                "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
            ),
        }
    }

    /// The fluid of a world without aquifers: the sea, and lava deep down.
    pub fn global(&self, y: i32) -> Status {
        if y < self.sea.min(-54) {
            Status {
                level: -54,
                fluid: Substance::Lava,
            }
        } else {
            Status {
                level: self.sea,
                fluid: self.default,
            }
        }
    }

    pub fn is_air(&self, substance: Substance) -> bool {
        substance == Substance::Air || self.air && substance == Substance::DefaultFluid
    }

    fn is_water(&self, substance: Substance) -> bool {
        self.water && substance == Substance::DefaultFluid
    }

    fn is_lava(&self, substance: Substance) -> bool {
        substance == Substance::Lava || self.lava && substance == Substance::DefaultFluid
    }
}

/// The six functions of `aquifers` and the random of the centres.
#[derive(Debug)]
pub(super) struct Aquifer {
    barrier: Function,
    floodedness: Function,
    spread: Function,
    lava: Function,
    exclusion: Function,
    surface_level: Function,
    random: PositionalFactory,
}

impl Aquifer {
    pub fn new(
        function: impl Fn(&str) -> Result<Function, LoadError>,
        random: PositionalFactory,
    ) -> Result<Self, LoadError> {
        let surface_level = function("surface_level")?;
        // The levels of a chunk are computed 4 blocks apart: under an `upscale`, they
        // have not been compared with vanilla.
        if surface_level.upscales() {
            return Err(LoadError(
                "aquifers: surface_level with an upscale: not supported".into(),
            ));
        }
        Ok(Self {
            barrier: function("barrier")?,
            floodedness: function("fluid_level_floodedness")?,
            spread: function("fluid_level_spread")?,
            lava: function("lava")?,
            exclusion: function("exclusion")?,
            surface_level,
            random,
        })
    }

    /// What one chunk, `volume`, needs: the centres around it, computed when first used.
    pub fn chunk<'a>(&'a self, fluids: &'a Fluids, volume: Volume) -> ChunkAquifer<'a> {
        let [x, y, z] = volume.min;
        let last = |axis: usize| volume.min[axis] + volume.size[axis] as i32 - 1;
        let min = [(x - 5) >> 4, grid_y(y + 1) - 1, (z - 5) >> 4];
        let max = [
            ((last(0) - 5) >> 4) + 1,
            grid_y(last(1) + 1) + 1,
            ((last(2) - 5) >> 4) + 1,
        ];
        let size: [usize; 3] = std::array::from_fn(|a| (max[a] - min[a] + 1) as usize);
        let cells = size.iter().product();
        let mut chunk = ChunkAquifer {
            aquifer: self,
            fluids,
            min,
            size,
            centres: vec![None; cells],
            near: Near::default(),
            statuses: vec![None; cells],
            surface_levels: HashMap::new(),
            skip_above: 0,
        };
        let highest = chunk.highest_surface_level(
            [min[0] << 4, min[2] << 4],
            [(max[0] << 4) + 9, (max[2] << 4) + 9],
        );
        // Above this height, only the sea.
        let grid_above = grid_y(highest.wrapping_add(8).wrapping_add(12)) + 1;
        chunk.skip_above = grid_above.wrapping_mul(12).wrapping_add(11 - 1);
        chunk
    }
}

fn grid_y(y: i32) -> i32 {
    y.div_euclid(12)
}

/// 1 for two centres at the same distance, 0 or less when they are 25 apart or more.
const fn similarity(distance1: i32, distance2: i32) -> f64 {
    1.0 - (distance2 - distance1) as f64 / 25.0
}

/// The twelve centres around the blocks which share an anchor cell.
#[derive(Default)]
struct Near {
    anchor: Option<[i32; 3]>,
    centres: [[i32; 3]; 12],
    /// Their indices in [`ChunkAquifer::centres`].
    indices: [usize; 12],
}

pub(super) struct ChunkAquifer<'a> {
    aquifer: &'a Aquifer,
    fluids: &'a Fluids,
    min: [i32; 3],
    size: [usize; 3],
    centres: Vec<Option<[i32; 3]>>,
    near: Near,
    statuses: Vec<Option<Status>>,
    /// The preliminary surface, at the columns 4 blocks apart where it was read.
    surface_levels: HashMap<[i32; 2], i32>,
    skip_above: i32,
}

impl ChunkAquifer<'_> {
    fn highest_surface_level(&mut self, min: [i32; 2], max: [i32; 2]) -> i32 {
        let min = min.map(|v| v >> 2);
        let size = [0, 1].map(|a| ((max[a] >> 2) - min[a] + 1) as u32);
        let volume = Volume {
            min: [min[0] << 2, 0, min[1] << 2],
            size: [size[0], 1, size[1]],
        };
        let values = self.aquifer.surface_level.fill_apart(volume, 4);
        let mut highest = i32::MIN;
        let columns = (0..size[0] as i32).flat_map(|x| (0..size[1] as i32).map(move |z| [x, z]));
        for ([x, z], value) in columns.zip(values) {
            let level = value.floor() as i32;
            let column = [volume.min[0] + 4 * x, volume.min[2] + 4 * z];
            self.surface_levels.insert(column, level);
            highest = highest.max(level);
        }
        highest
    }

    fn surface_level(&mut self, x: i32, z: i32) -> i32 {
        let column = [x & !3, z & !3];
        *self.surface_levels.entry(column).or_insert_with(|| {
            let function = &self.aquifer.surface_level;
            function.sample(column[0], 0, column[1]).floor() as i32
        })
    }

    fn centre(&mut self, index: usize, cell: [i32; 3]) -> [i32; 3] {
        *self.centres[index].get_or_insert_with(|| {
            let mut random = self.aquifer.random.at(cell[0], cell[1], cell[2]);
            let x = (cell[0] << 4) + random.next_int_bounded(10);
            let y = cell[1] * 12 + random.next_int_bounded(9);
            let z = (cell[2] << 4) + random.next_int_bounded(10);
            [x, y, z]
        })
    }

    /// Fills [`Self::near`] with the cells of `anchor` and the next along each axis,
    /// one below included.
    fn surround(&mut self, anchor: [i32; 3]) {
        let mut k = 0;
        for dx in 0..=1 {
            for dy in -1..=1 {
                for dz in 0..=1 {
                    let cell = [anchor[0] + dx, anchor[1] + dy, anchor[2] + dz];
                    let [cx, cy, cz] = std::array::from_fn(|a| (cell[a] - self.min[a]) as usize);
                    let index = (cy * self.size[2] + cz) * self.size[0] + cx;
                    self.near.indices[k] = index;
                    self.near.centres[k] = self.centre(index, cell);
                    k += 1;
                }
            }
        }
        self.near.anchor = Some(anchor);
    }

    /// The level of the centre `index`, which `centre` has placed.
    fn status(&mut self, index: usize) -> Status {
        if let Some(status) = self.statuses[index] {
            return status;
        }
        let centre = self.centres[index].unwrap_or_default();
        let status = self.status_of(centre);
        self.statuses[index] = Some(status);
        status
    }

    /// `computeSubstance`: what fills the block, and whether the fluid there may flow.
    pub fn substance(&mut self, block: [i32; 3], density: f64) -> (Substance, bool) {
        if density > 0.0 {
            return (Substance::Solid, false);
        }
        let [x, y, z] = block;
        let global = self.fluids.global(y).at(y);
        if y > self.skip_above {
            return (global, false);
        }
        if self.fluids.is_lava(global) {
            return (Substance::Lava, false);
        }

        // The four closest of the twelve centres around the block, closest first; of two
        // at the same distance, the later one comes first.
        let anchor = [(x - 5) >> 4, grid_y(y + 1), (z - 5) >> 4];
        if self.near.anchor != Some(anchor) {
            self.surround(anchor);
        }
        // A distance and, under it, the rank of the centre counted from the last: the
        // four smallest of these keys, without a branch.
        let mut closest = [i32::MAX; 4];
        for (k, centre) in (0..).zip(&self.near.centres) {
            let [dx, dy, dz] = [centre[0] - x, centre[1] - y, centre[2] - z];
            let mut key = ((dx * dx + dy * dy + dz * dz) << 4) | (15 - k);
            for slot in &mut closest {
                let larger = key.max(*slot);
                *slot = key.min(*slot);
                key = larger;
            }
        }
        let [(d1, i1), (d2, i2), (d3, i3), (d4, i4)] =
            closest.map(|key| (key >> 4, self.near.indices[(15 - (key & 15)) as usize]));

        let ids = [i1, i2, i3, i4];
        let distances = [d1, d2, d3, d4];
        let alike = |a: usize, b: usize| similarity(distances[a], distances[b]);
        let nearest = self.status(ids[0]);
        let fluid = nearest.at(y);
        let first_pair = alike(0, 1);
        if first_pair <= 0.0 {
            let flows = first_pair >= STILL_BELOW && nearest != self.status(ids[1]);
            return (fluid, flows);
        }
        if self.fluids.is_water(fluid) && self.fluids.is_lava(self.fluids.global(y - 1).at(y - 1)) {
            return (fluid, true);
        }

        // Stone where the pressure between two of the three nearest beats the density.
        let mut walls = Walls {
            barrier: &self.aquifer.barrier,
            fluids: self.fluids,
            block,
            noise: None,
        };
        let mut levels = [nearest; 3];
        for [a, b] in [[0, 1], [0, 2], [1, 2]] {
            levels[b] = self.status(ids[b]);
            let between = alike(a, b);
            if between > 0.0 {
                // The walls of the third fade with the first two.
                let weight = if b == 1 {
                    between
                } else {
                    first_pair * between
                };
                if density + weight * walls.pressure(levels[a], levels[b]) > 0.0 {
                    return (Substance::Solid, false);
                }
            }
        }

        let close = |a, b| alike(a, b) >= STILL_BELOW;
        let differ = |a: usize, b: usize| levels[a] != levels[b];
        let flows = differ(0, 1)
            || close(1, 2) && differ(1, 2)
            || close(0, 2) && differ(0, 2)
            || close(0, 2) && close(0, 3) && nearest != self.status(ids[3]);
        (fluid, flows)
    }

    /// The level and fluid around a centre.
    fn status_of(&mut self, centre: [i32; 3]) -> Status {
        let global = self.fluids.global(centre[1]);
        match self.survey(centre) {
            Surroundings::Settled(status) => status,
            Surroundings::Ground { lowest, under_sea } => {
                let level = self.fluid_level(centre, global, lowest, under_sea);
                Status {
                    level,
                    fluid: self.fluid_filling(centre, global, level),
                }
            }
        }
    }

    /// Reads the surface above the centre, then around it, in the order of the offsets,
    /// up to the first column which settles the level.
    fn survey(&mut self, [x, y, z]: [i32; 3]) -> Surroundings {
        let [own, around @ ..] = COLUMNS_AROUND;
        let mut surface = |[dx, dz]: [i32; 2]| self.surface_level(x + dx * 16, z + dz * 16);
        let above = surface(own);
        let top = above.wrapping_add(8);
        // Far above the ground of its own column.
        if y - 12 > top {
            return Surroundings::Settled(self.fluids.global(y));
        }
        let sea = self.fluid_over(top);
        if let Some(sea) = sea.filter(|_| y + 12 > top) {
            return Surroundings::Settled(sea);
        }
        let mut lowest = above;
        for offset in around {
            let ground = self.surface_level(x + offset[0] * 16, z + offset[1] * 16);
            let top = ground.wrapping_add(8);
            // A centre which pokes out of this column shares what covers it.
            if y + 12 > top
                && let Some(covering) = self.fluid_over(top)
            {
                return Surroundings::Settled(covering);
            }
            lowest = lowest.min(ground);
        }
        Surroundings::Ground {
            lowest,
            under_sea: sea.is_some(),
        }
    }

    /// The global fluid which covers a surface whose top is at `top`, if any.
    fn fluid_over(&self, top: i32) -> Option<Status> {
        let status = self.fluids.global(top);
        (!self.fluids.is_air(status.at(top))).then_some(status)
    }

    /// The level of a centre below the ground: the global one, a level of its own or
    /// none, as the floodedness noise passes thresholds which rise with the depth under
    /// a sea.
    fn fluid_level(&self, centre: [i32; 3], global: Status, lowest: i32, under_sea: bool) -> i32 {
        let [x, y, z] = centre;
        if self.aquifer.exclusion.sample(x, y, z) > 0.0 {
            return NO_LEVEL;
        }
        // 0 at the surface under a sea, 1 from 64 blocks below it, or without a sea.
        let depth = lowest.wrapping_add(8).wrapping_sub(y);
        let far = if under_sea {
            (f64::from(depth) / 64.0).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let noise = f64::from(self.aquifer.floodedness.sample(x, y, z)).clamp(-1.0, 1.0);
        let passes = |near: f64, away: f64| noise - (near + far * (away - near)) > 0.0;
        if passes(-0.3, 0.8) {
            global.level
        } else if passes(-0.8, 0.4) {
            self.local_level(centre, lowest)
        } else {
            NO_LEVEL
        }
    }

    /// A level of its own: the middle of a slab of 40 blocks, moved in steps of 3 by
    /// the spread noise, and no higher than the ground.
    fn local_level(&self, [x, y, z]: [i32; 3], lowest: i32) -> i32 {
        let [cx, cy, cz] = [x.div_euclid(16), y.div_euclid(40), z.div_euclid(16)];
        let moved = self.aquifer.spread.sample(cx, cy, cz) * 10.0;
        let steps = (f64::from(moved) / 3.0).floor() as i32;
        let middle = cy * 40 + 20;
        lowest.min(middle.wrapping_add(steps.wrapping_mul(3)))
    }

    /// Lava in some deep pockets, else the global fluid.
    fn fluid_filling(&self, [x, y, z]: [i32; 3], global: Status, level: i32) -> Substance {
        let deep = level <= -10 && level != NO_LEVEL && global.fluid != Substance::Lava;
        let lava = deep && {
            let [cx, cy, cz] = [x.div_euclid(64), y.div_euclid(40), z.div_euclid(64)];
            f64::from(self.aquifer.lava.sample(cx, cy, cz)).abs() > 0.3
        };
        if lava { Substance::Lava } else { global.fluid }
    }
}

/// What the surface says about a centre.
enum Surroundings {
    /// A global level, whatever the noises say.
    Settled(Status),
    /// Under the ground all around, whose lowest column is at `lowest`.
    Ground { lowest: i32, under_sea: bool },
}

/// The walls around one block, with the barrier noise read there at most once, and only
/// by a wall it can change.
struct Walls<'a> {
    barrier: &'a Function,
    fluids: &'a Fluids,
    block: [i32; 3],
    noise: Option<f64>,
}

impl Walls<'_> {
    /// What the wall between two levels adds to the density.
    fn pressure(&mut self, first: Status, second: Status) -> f64 {
        let [x, y, z] = self.block;
        let here = [first.at(y), second.at(y)];
        // Lava and water never touch.
        if here.iter().any(|&s| self.fluids.is_lava(s))
            && here.iter().any(|&s| self.fluids.is_water(s))
        {
            return 2.0;
        }
        let gap = first.level.wrapping_sub(second.level).wrapping_abs();
        if gap == 0 {
            return 0.0;
        }
        // The height over the middle of the two levels, and how far inside half their
        // gap that is.
        let height = f64::from(y) + 0.5 - 0.5 * f64::from(first.level.wrapping_add(second.level));
        let inside = f64::from(gap) / 2.0 - height.abs();
        // The wall reaches further under the middle than over it.
        let (shift, within, beyond) = if height > 0.0 {
            (0.0, 1.5, 2.5)
        } else {
            (3.0, 3.0, 10.0)
        };
        let reach = shift + inside;
        let slope = reach / if reach > 0.0 { within } else { beyond };
        let noise = if (-2.0..=2.0).contains(&slope) {
            *self
                .noise
                .get_or_insert_with(|| f64::from(self.barrier.sample(x, y, z)))
        } else {
            0.0
        };
        2.0 * (noise + slope)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::{
        density::Registries,
        random::{LegacyRandom, RandomSource},
    };

    /// SplitMix64.
    struct Draws(u64);

    impl Draws {
        fn next(&mut self, bound: u64) -> i32 {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            ((z ^ (z >> 31)) % bound) as i32
        }
    }

    fn aquifer() -> Aquifer {
        aquifer_of(|name| match name {
            // A barrier noise which changes with the height, both ways.
            "barrier" => gradient("y", -20, 20, -1.5, 1.5),
            _ => json!(0.0),
        })
    }

    fn gradient(axis: &str, from: i32, to: i32, low: f64, high: f64) -> Value {
        json!({"type": "minecraft:gradient", "axis": axis, "tiling": "mirrored_repeat",
            "from_coordinate": from, "to_coordinate": to, "from_value": low, "to_value": high})
    }

    fn aquifer_of(json: impl Fn(&str) -> Value) -> Aquifer {
        let registry = |(name, entries): &(&str, &[(&str, &str)])| {
            let entries = entries.iter();
            let entries = entries.map(|(name, json)| ((*name).to_owned(), Value::from(*json)));
            ((*name).to_owned(), Value::Object(entries.collect()))
        };
        let entries = blazerod_data::WORLDGEN.iter().map(registry);
        let registries = Registries::from_entries(&Value::Object(entries.collect())).unwrap();
        let function = |name: &str| registries.function(&json(name), "minecraft:overworld", 0);
        let random = LegacyRandom::new(1).fork_positional();
        Aquifer::new(function, random).unwrap()
    }

    /// The block, the walls and the flow for random centres and levels around it: every
    /// pair of fluids, levels near and far, and densities of both sides of the walls.
    #[test]
    fn random_levels_keep_their_walls_and_flows() {
        let aquifer = aquifer();
        let fluids: Vec<Fluids> = ["minecraft:water", "minecraft:lava"]
            .iter()
            .map(|id| {
                let block = BlockName {
                    id: (*id).to_owned(),
                    properties: Vec::new(),
                };
                Fluids::new(&block, 3)
            })
            .collect();
        let kinds = [Substance::Air, Substance::DefaultFluid, Substance::Lava];
        let mut draws = Draws(346);
        let mut digest = 0xcbf2_9ce4_8422_2325_u64;
        let mut seen = [0_u32; 3];
        for round in 0..400_000 {
            let block = [draws.next(16), draws.next(40) - 20, draws.next(16)];
            let [x, y, z] = block;
            let anchor = [(x - 5) >> 4, grid_y(y + 1), (z - 5) >> 4];
            let spread = 1 + draws.next(12) as u64;
            let centres =
                [(); 12].map(|()| block.map(|v| v + draws.next(spread) - draws.next(spread)));
            let base = y + draws.next(9) - 4;
            let kind = kinds[draws.next(3) as usize];
            let statuses = (0..12)
                .map(|_| {
                    Some(Status {
                        level: match draws.next(4) {
                            0 => base,
                            1 => y + draws.next(61) - 30,
                            _ => base + draws.next(7) - 3,
                        },
                        fluid: if draws.next(2) == 0 {
                            kind
                        } else {
                            kinds[draws.next(3) as usize]
                        },
                    })
                })
                .collect();
            let mut chunk = ChunkAquifer {
                aquifer: &aquifer,
                fluids: &fluids[round % 2],
                min: [0; 3],
                size: [1; 3],
                centres: vec![None; 12],
                near: Near {
                    anchor: Some(anchor),
                    centres,
                    indices: std::array::from_fn(|i| i),
                },
                statuses,
                surface_levels: HashMap::new(),
                skip_above: i32::MAX,
            };
            let density = -f64::from(draws.next(2000) as u32) / 1000.0;
            let (substance, flows) = chunk.substance(block, density);
            // Walls, still fluid or air, and flowing.
            let outcome = match substance {
                Substance::Solid => 0,
                _ => 1 + usize::from(flows),
            };
            seen[outcome] += 1;
            let value = (substance as u64) << 1 | u64::from(flows);
            digest = (digest ^ value).wrapping_mul(0x0100_0000_01b3);
        }
        assert!(seen.iter().all(|&n| n > 10_000), "{seen:?}");
        assert_eq!(digest, 0xf5a6_7433_45ed_b29a, "{digest:#x} {seen:?}");
    }

    /// The level and fluid of centres at random heights under random surfaces, with
    /// functions which pass through every threshold.
    #[test]
    fn random_centres_keep_their_levels() {
        // Each function varies along an axis of its own.
        let aquifer = aquifer_of(|name| match name {
            "exclusion" => gradient("x", -40, 90, -1.0, 0.3),
            "fluid_level_floodedness" => gradient("z", -23, 31, -1.3, 1.3),
            "fluid_level_spread" => gradient("x", -3, 4, -1.5, 1.5),
            "lava" => gradient("z", -2, 3, -0.8, 0.8),
            _ => json!(0.0),
        });
        let fluids: Vec<Fluids> = [
            ("minecraft:water", 63),
            ("minecraft:lava", 32),
            ("minecraft:air", 0),
        ]
        .iter()
        .map(|&(id, sea)| {
            let block = BlockName {
                id: id.to_owned(),
                properties: Vec::new(),
            };
            Fluids::new(&block, sea)
        })
        .collect();
        let mut draws = Draws(346);
        let mut digest = 0xcbf2_9ce4_8422_2325_u64;
        let mut seen = [0_u32; 4];
        for round in 0..100_000 {
            let centre = [
                draws.next(400) - 200,
                draws.next(220) - 90,
                draws.next(400) - 200,
            ];
            let ground = draws.next(160) - 70;
            let rough = 1 + draws.next(60) as u64;
            let surface_levels = COLUMNS_AROUND
                .iter()
                .map(|offset| {
                    let column = [centre[0] + offset[0] * 16, centre[2] + offset[1] * 16];
                    (
                        column.map(|v| v & !3),
                        ground + draws.next(rough) - draws.next(rough),
                    )
                })
                .collect();
            let mut chunk = ChunkAquifer {
                aquifer: &aquifer,
                fluids: &fluids[round % 3],
                min: [0; 3],
                size: [1; 3],
                centres: Vec::new(),
                near: Near::default(),
                statuses: Vec::new(),
                surface_levels,
                skip_above: i32::MAX,
            };
            let status = chunk.status_of(centre);
            let global = fluids[round % 3].global(centre[1]);
            let kind = if status.level == NO_LEVEL {
                0
            } else if status == global {
                1
            } else if status.fluid == global.fluid {
                2
            } else {
                3
            };
            seen[kind] += 1;
            let value = (status.level as u64) << 2 | status.fluid as u64;
            digest = (digest ^ value).wrapping_mul(0x0100_0000_01b3);
        }
        assert!(seen.iter().all(|&n| n > 500), "{seen:?}");
        assert_eq!(digest, 0x3998_3953_de49_00ab, "{digest:#x} {seen:?}");
    }
}
