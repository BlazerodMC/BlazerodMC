//! The biome sources (`BiomeSource`): which biome each quart of the world has.

use serde_json::Value;

use super::{ParameterList, SourceClimates, kept::Climate, quantize};
use crate::{
    density::{LoadError, Output, Registries, Router, Volume},
    random::RandomSource,
    terrain::Biome,
};

/// The outputs of the router the climate is read from, in the order of a target.
const CLIMATE: [Output; 6] = [
    Output::Temperature,
    Output::Vegetation,
    Output::Continents,
    Output::Erosion,
    Output::Depth,
    Output::Ridges,
];

/// A `biome_source` of a world, giving biomes as indices in the registry of the world.
#[derive(Clone, Debug)]
pub struct BiomeSource(Kind);

#[derive(Clone, Debug)]
enum Kind {
    Fixed(u16),
    Checkerboard {
        biomes: Vec<u16>,
        shift: u32,
    },
    MultiNoise {
        list: ParameterList,
        /// The registry index of each biome of the list.
        biomes: Vec<u16>,
    },
    /// The centre, the highlands, the midlands, the small islands and the barrens.
    TheEnd([u16; 5]),
}

impl BiomeSource {
    /// The source `json` describes, in a world whose biomes are `registry`: the list
    /// given to [`crate::terrain::Terrain::rules`]. Biome tags are not read.
    pub fn from_json(
        registries: &Registries,
        json: &Value,
        registry: &[Biome],
    ) -> Result<Self, LoadError> {
        let invalid = |what: &str| LoadError(format!("biome source: {what}"));
        let id = |name: &str| {
            let name = if name.contains(':') {
                name.to_owned()
            } else {
                format!("minecraft:{name}")
            };
            let index = registry.iter().position(|biome| biome.name == name);
            let index = index.and_then(|index| u16::try_from(index).ok());
            index.ok_or_else(|| LoadError(format!("biome source: unknown biome {name}")))
        };
        let named = |value: &Value| id(value.as_str().ok_or_else(|| invalid("biome"))?);
        let kind = json["type"].as_str().unwrap_or_default();
        Ok(Self(
            match kind.strip_prefix("minecraft:").unwrap_or(kind) {
                "fixed" => Kind::Fixed(named(&json["biome"])?),
                "checkerboard" => {
                    let biomes = match &json["biomes"] {
                        Value::Array(list) => {
                            list.iter().map(named).collect::<Result<Vec<_>, _>>()?
                        }
                        one => vec![named(one)?],
                    };
                    if biomes.is_empty() {
                        return Err(invalid("no biome"));
                    }
                    let scale = match json.get("scale") {
                        // `Codec.intRange` reads any number as an `int`: 2.5 is 2.
                        Some(scale) => scale.as_f64().map(|scale| scale as i64),
                        None => Some(2),
                    };
                    let scale = scale.filter(|scale| (0..=62).contains(scale));
                    let scale = scale.ok_or_else(|| invalid("scale"))? as u32;
                    // Java shifts an `int` by the low five bits of the count.
                    Kind::Checkerboard {
                        biomes,
                        shift: (scale + 2) & 31,
                    }
                }
                "multi_noise" => {
                    let list = ParameterList::from_source(registries, json)?;
                    let biomes = list
                        .biomes()
                        .iter()
                        .map(|name| id(name))
                        .collect::<Result<_, _>>()?;
                    Kind::MultiNoise { list, biomes }
                }
                "the_end" => Kind::TheEnd([
                    id("the_end")?,
                    id("end_highlands")?,
                    id("end_midlands")?,
                    id("small_end_islands")?,
                    id("end_barrens")?,
                ]),
                _ => return Err(invalid("unknown type")),
            },
        ))
    }

    /// The biomes this source can give, without repeats, in the order vanilla finds them
    /// (`BiomeSource.possibleBiomes`): the order of the features depends on it.
    pub fn possible_biomes(&self) -> Vec<u16> {
        let biomes = match &self.0 {
            Kind::Fixed(biome) => std::slice::from_ref(biome),
            Kind::Checkerboard { biomes, .. } | Kind::MultiNoise { biomes, .. } => biomes,
            Kind::TheEnd(biomes) => biomes,
        };
        let mut seen = std::collections::HashSet::new();
        biomes.iter().copied().filter(|&b| seen.insert(b)).collect()
    }

    /// `findBiomeHorizontal` at the height 0: among the quarts within `radius` blocks of
    /// `[x, z]` whose biome `allowed` takes, one drawn by `random`, as a block `[x, z]`.
    pub(crate) fn find_horizontal(
        &self,
        router: &Router,
        [x, z]: [i32; 2],
        radius: i32,
        allowed: impl Fn(u16) -> bool,
        random: &mut impl RandomSource,
    ) -> Option<[i32; 2]> {
        if let &Kind::Fixed(biome) = &self.0 {
            // `FixedBiomeSource` draws a block, not a quart.
            let mut near = |c: i32| c - radius + random.next_int_bounded(radius * 2 + 1);
            return allowed(biome).then(|| [near(x), near(z)]);
        }
        let mut search = match &self.0 {
            Kind::MultiNoise { list, .. } => Some(list.search()),
            _ => None,
        };
        let mut biome_at = |quart_x: i32, quart_z: i32| match &self.0 {
            &Kind::Fixed(biome) => biome,
            Kind::Checkerboard { biomes, shift } => checkerboard(biomes, *shift, quart_x, quart_z),
            Kind::TheEnd(biomes) => the_end(biomes, router, [quart_x, 0, quart_z]),
            Kind::MultiNoise { biomes, .. } => {
                let [x, z] = [quart_x, quart_z].map(|q| q.wrapping_mul(4));
                let target = CLIMATE.map(|output| quantize(router.sample(output, x, 0, z)));
                let found = search.as_mut().map_or(0, |search| search.find(&target));
                biomes[usize::from(found)]
            }
        };
        let (centre_x, centre_z, radius) = (x >> 2, z >> 2, radius >> 2);
        let mut result = None;
        let mut found = 0;
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let quart = [centre_x.wrapping_add(dx), centre_z.wrapping_add(dz)];
                if allowed(biome_at(quart[0], quart[1])) {
                    if result.is_none() || random.next_int_bounded(found + 1) == 0 {
                        result = Some(quart.map(|q| q.wrapping_mul(4)));
                    }
                    found += 1;
                }
            }
        }
        result
    }

    /// `BiomeSource.findClosestBiome3d`: the first block which `allowed` takes, column by
    /// column along a square spiral of `steps` columns around `[x, z]`, `step` blocks
    /// apart, each column at the heights `ys` in order.
    pub(crate) fn find_closest(
        &self,
        router: &Router,
        [x, z]: [i32; 2],
        steps: i32,
        step: i32,
        ys: &[i32],
        allowed: impl Fn(u16) -> bool,
    ) -> Option<([i32; 3], u16)> {
        let mut search = match &self.0 {
            Kind::MultiNoise { list, .. } => Some(list.search()),
            _ => None,
        };
        let mut biome_at = |quart: [i32; 3]| match &self.0 {
            &Kind::Fixed(biome) => biome,
            Kind::Checkerboard { biomes, shift } => {
                checkerboard(biomes, *shift, quart[0], quart[2])
            }
            Kind::TheEnd(biomes) => the_end(biomes, router, quart),
            Kind::MultiNoise { biomes, .. } => {
                let [x, y, z] = quart.map(|q| q.wrapping_mul(4));
                let target = CLIMATE.map(|output| quantize(router.sample(output, x, y, z)));
                let found = search.as_mut().map_or(0, |search| search.find(&target));
                biomes[usize::from(found)]
            }
        };
        spiral(steps).find_map(|[column_x, column_z]| {
            let at = |base: i32, column: i32| base.wrapping_add(column.wrapping_mul(step));
            let (x, z) = (at(x, column_x), at(z, column_z));
            ys.iter().find_map(|&y| {
                let biome = biome_at([x >> 2, y >> 2, z >> 2]);
                allowed(biome).then_some(([x, y, z], biome))
            })
        })
    }

    /// The biome of the quart at the corner of each chunk, at the height 0, asked in
    /// their order, with what `kept` already holds of their climates.
    pub(crate) fn at_corners(
        &self,
        router: &Router,
        chunks: &[[i32; 2]],
        kept: &SourceClimates,
    ) -> Vec<u16> {
        // The quart of the corner of each chunk.
        let corner = |chunk: &[i32; 2]| chunk.map(|c| c.wrapping_mul(4));
        let quarts = chunks.iter().map(corner);
        match &self.0 {
            &Kind::Fixed(biome) => quarts.map(|_| biome).collect(),
            Kind::Checkerboard { biomes, shift } => quarts
                .map(|[x, z]| checkerboard(biomes, *shift, x, z))
                .collect(),
            Kind::TheEnd(biomes) => quarts
                .map(|[x, z]| the_end(biomes, router, [x, 0, z]))
                .collect(),
            Kind::MultiNoise { list, biomes } => {
                let climates = kept.climates(chunks, |chunk| {
                    let [x, z] = corner(&chunk).map(|q| q.wrapping_mul(4));
                    let target = CLIMATE.map(|output| quantize(router.sample(output, x, 0, z)));
                    let only = list.only_closest(&target);
                    Climate { target, only }
                });
                let found = list.answers(&climates).into_iter();
                found.map(|biome| biomes[usize::from(biome)]).collect()
            }
        }
    }

    /// The biomes of a square of `width` x `width` columns of quarts from the quart
    /// `first`, `quarts` high from `min_quart_y`, `x` first, then `z`, then `y`: the
    /// biomes of a chunk for a width of 4.
    pub(crate) fn fill(
        &self,
        router: &Router,
        first: [i32; 2],
        width: u32,
        min_quart_y: i32,
        quarts: u32,
    ) -> Vec<u16> {
        let height = quarts as usize;
        let across = width as usize;
        let size = across * across * height;
        let quart = |i: usize| {
            let [y, z, x] = [
                i % height.max(1),
                i / height.max(1) % across.max(1),
                i / height.max(1) / across.max(1),
            ];
            [
                first[0].wrapping_add(x as i32),
                min_quart_y.wrapping_add(y as i32),
                first[1].wrapping_add(z as i32),
            ]
        };
        match &self.0 {
            &Kind::Fixed(biome) => vec![biome; size],
            Kind::Checkerboard { biomes, shift } => (0..size)
                .map(|i| {
                    let [x, _, z] = quart(i);
                    checkerboard(biomes, *shift, x, z)
                })
                .collect(),
            Kind::TheEnd(biomes) => (0..size)
                .map(|i| the_end(biomes, router, quart(i)))
                .collect(),
            Kind::MultiNoise { list, biomes } => {
                let volume = Volume {
                    min: [first[0], min_quart_y, first[1]].map(|q| q.wrapping_mul(4)),
                    size: [width, quarts, width],
                };
                let climate = CLIMATE.map(|output| router.fill_apart(output, volume, 4));
                let mut found = vec![0; size];
                // Vanilla asks section by section, then `x`, `y`, `z`: the order decides
                // ties. A chunk starts with nothing remembered, like a new thread.
                let mut search = list.search();
                for section in (0..height).step_by(4) {
                    for x in 0..across {
                        for y in section..height.min(section + 4) {
                            for z in 0..across {
                                let i = y + (z + x * across) * height;
                                let target = std::array::from_fn(|p| quantize(climate[p][i]));
                                found[i] = biomes[usize::from(search.find(&target))];
                            }
                        }
                    }
                }
                found
            }
        }
    }
}

fn checkerboard(biomes: &[u16], shift: u32, x: i32, z: i32) -> u16 {
    let square = (x >> shift).wrapping_add(z >> shift);
    biomes[square.rem_euclid(biomes.len() as i32) as usize]
}

/// `TheEndBiomeSource.getNoiseBiome`, at one quart.
fn the_end(
    &[centre, highlands, midlands, islands, barrens]: &[u16; 5],
    router: &Router,
    quart: [i32; 3],
) -> u16 {
    let [x, y, z] = quart.map(|q| q.wrapping_mul(4));
    let [chunk_x, chunk_z] = [x >> 4, z >> 4].map(i64::from);
    if chunk_x * chunk_x + chunk_z * chunk_z <= 4096 {
        return centre;
    }
    let inside = |block: i32| (block >> 4).wrapping_mul(2).wrapping_add(1) * 8;
    let erosion = router.sample(Output::Erosion, inside(x), y, inside(z));
    let erosion = f64::from(erosion);
    if erosion > 0.25 {
        highlands
    } else if erosion >= -0.0625 {
        midlands
    } else if erosion < -0.21875 {
        islands
    } else {
        barrens
    }
}

/// `BlockPos.spiralAround(ZERO, radius, EAST, SOUTH)`: the columns of the square of this
/// radius, from the middle outwards.
fn spiral(radius: i32) -> impl Iterator<Item = [i32; 2]> {
    const LEGS: [[i32; 2]; 4] = [[1, 0], [0, 1], [-1, 0], [0, -1]];
    let side = usize::try_from(radius).map_or(0, |radius| 2 * radius + 1);
    let moves = (0..).flat_map(|leg: usize| std::iter::repeat_n(LEGS[leg % 4], leg / 2 + 1));
    let columns = moves.scan([0, 0], |at, step| {
        *at = [at[0] + step[0], at[1] + step[1]];
        Some(*at)
    });
    std::iter::once([0, 0]).chain(columns).take(side * side)
}

/// `Mth.outFromOrigin`: `origin`, clamped to the bounds, then the heights `step` apart
/// above and below it in turn.
pub(crate) fn out_from(origin: i32, min: i32, max: i32, step: i32) -> Vec<i32> {
    let origin = origin.clamp(min, max);
    let mut found = vec![origin];
    let mut distance = step;
    while origin - distance >= min || origin + distance <= max {
        found.extend(
            [origin + distance, origin - distance]
                .into_iter()
                .filter(|y| (min..=max).contains(y)),
        );
        distance += step;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The order of `BlockPos.spiralAround` and of `Mth.outFromOrigin`.
    #[test]
    fn a_search_goes_outwards_in_vanillas_order() {
        let square: Vec<_> = spiral(1).collect();
        let vanilla = [
            [0, 0],
            [1, 0],
            [1, 1],
            [0, 1],
            [-1, 1],
            [-1, 0],
            [-1, -1],
            [0, -1],
            [1, -1],
        ];
        assert_eq!(square, vanilla);
        assert_eq!(spiral(200).count(), 401 * 401);
        assert_eq!(out_from(70, -63, 320, 64), [70, 134, 6, 198, -58, 262]);
        assert_eq!(out_from(900, -63, 320, 64), [320, 256, 192, 128, 64, 0]);
    }
}
