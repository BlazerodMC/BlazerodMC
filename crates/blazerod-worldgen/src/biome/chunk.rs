//! The biomes of a chunk: one per quart as its source gives them (`NoiseBiomeChunk`),
//! then one per block, zoomed from those around (`CachedChunkBiomeResolver`).

use sha2::{Digest as _, Sha256};

/// The biomes of the quarts of a chunk (the `noise_biomes` step).
#[derive(Debug)]
pub struct NoiseBiomes {
    pub(crate) chunk: [i32; 2],
    pub(crate) min_quart_y: i32,
    pub(crate) quarts: u32,
    /// `x` first, then `z`, then `y`.
    pub(crate) biomes: Vec<u16>,
}

impl NoiseBiomes {
    /// The biome of the first quart of each section, from the bottom up: vanilla's
    /// palette of a section starts from it (`CachedChunkBiomeResolver.fillSection`).
    pub fn section_corners(&self) -> impl Iterator<Item = u16> {
        let sections = self.biomes.len() / 16 / 4;
        let first = self.biomes.iter().step_by(4);
        first.take(sections).copied()
    }

    /// The biome of a quart of this chunk; only the low bits of `x` and `z` count, and
    /// `y` stays within the world.
    pub fn get(&self, x: i32, y: i32, z: i32) -> u16 {
        let top = self.quarts.saturating_sub(1) as i32;
        let y = y.saturating_sub(self.min_quart_y).clamp(0, top);
        let column = (z & 3) + (x & 3) * 4;
        self.biomes[y as usize + column as usize * self.quarts as usize]
    }
}

/// The biome of each block of a chunk (the `biomes` step).
#[derive(Debug)]
pub struct ChunkBiomes {
    pub(crate) chunk: [i32; 2],
    min_y: i32,
    height: u32,
    /// `y` first, then `z`, then `x`.
    biomes: Vec<u16>,
}

impl ChunkBiomes {
    /// The biomes `biome_at` gives for the blocks of a chunk, at their place in the
    /// world. `height` must not be 0.
    pub fn from_fn(
        chunk_x: i32,
        chunk_z: i32,
        min_y: i32,
        height: u32,
        mut biome_at: impl FnMut(i32, i32, i32) -> u16,
    ) -> Self {
        assert!(height > 0, "a chunk without height has no biome");
        let [first_x, first_z] = [chunk_x, chunk_z].map(|chunk| chunk.wrapping_mul(16));
        let mut biomes = Vec::with_capacity(256 * height as usize);
        for y in 0..height {
            for z in 0..16 {
                for x in 0..16 {
                    let [x, z] = [first_x.wrapping_add(x), first_z.wrapping_add(z)];
                    biomes.push(biome_at(x, min_y.wrapping_add(y as i32), z));
                }
            }
        }
        Self {
            chunk: [chunk_x, chunk_z],
            min_y,
            height,
            biomes,
        }
    }

    /// The biome of a block of this chunk; only the low bits of `x` and `z` count, and
    /// `y` stays within the world (`ChunkAccess.getBiome`).
    pub fn get(&self, x: i32, y: i32, z: i32) -> u16 {
        let y = y
            .saturating_sub(self.min_y)
            .clamp(0, self.height as i32 - 1);
        self.biomes[((y * 16 + (z & 15)) * 16 + (x & 15)) as usize]
    }

    /// The biomes of the 16 layers of blocks from the height `y`, `x` first, then `z`,
    /// then `y`. Panics if they are not all of this chunk.
    pub fn section(&self, y: i32) -> &[u16] {
        let from = usize::try_from(i64::from(y) - i64::from(self.min_y));
        let from = from.expect("layers of the chunk") * 256;
        &self.biomes[from..from + 4096]
    }

    /// Zoomed from the quarts of the chunk and its neighbours: `around[(z + 1) * 3 + x
    /// + 1]` for the offsets `x` and `z`.
    pub(crate) fn zoomed(
        seed: i64,
        chunk: [i32; 2],
        min_y: i32,
        height: u32,
        around: [&NoiseBiomes; 9],
    ) -> Self {
        for (i, biomes) in around.iter().enumerate() {
            let offset = [i as i32 % 3 - 1, i as i32 / 3 - 1];
            let expected = [0, 1].map(|a| chunk[a].wrapping_add(offset[a]));
            assert_eq!(biomes.chunk, expected, "not the chunks around");
        }
        let noise = |x: i32, y: i32, z: i32| {
            let offset = |quart: i32, chunk: i32| (quart >> 2).wrapping_sub(chunk) + 1;
            let i = offset(z, chunk[1]) * 3 + offset(x, chunk[0]);
            around[i as usize].get(x, y, z)
        };
        let mut biomes = vec![0; 256 * height as usize];
        let first = [
            chunk[0].wrapping_mul(4),
            min_y >> 2,
            chunk[1].wrapping_mul(4),
        ];
        // The blocks between the same eight quarts form a cell, two blocks off the
        // quarts.
        let cells = [5, height as i32 / 4 + 1, 5];
        for cx in 0..cells[0] {
            for cz in 0..cells[2] {
                for cy in 0..cells[1] {
                    let cell = [cx, cy, cz];
                    let parent = [0, 1, 2].map(|a| first[a].wrapping_add(cell[a] - 1));
                    let corners: [u16; 8] = std::array::from_fn(|i| {
                        let [x, y, z] = corner(parent, i);
                        noise(x, y, z)
                    });
                    let uniform = corners.iter().all(|&biome| biome == corners[0]);
                    let fiddles: [[f64; 3]; 8] = if uniform {
                        [[0.0; 3]; 8]
                    } else {
                        std::array::from_fn(|i| fiddle(seed, corner(parent, i)))
                    };
                    let limit = [16, height as i32, 16];
                    let [xs, ys, zs] = [0, 1, 2].map(|a| {
                        let from = cell[a] * 4 - 2;
                        from.max(0)..(from + 4).min(limit[a])
                    });
                    for y in ys {
                        for z in zs.clone() {
                            for x in xs.clone() {
                                let biome = if uniform {
                                    corners[0]
                                } else {
                                    let fraction = [x, y, z].map(|b| f64::from((b + 2) & 3) / 4.0);
                                    let near = nearest(&fiddles, fraction, |[x, y, z]| x + y + z);
                                    corners[near]
                                };
                                biomes[((y * 16 + z) * 16 + x) as usize] = biome;
                            }
                        }
                    }
                }
            }
        }
        Self {
            chunk,
            min_y,
            height,
            biomes,
        }
    }
}

/// `BiomeManager.obfuscateSeed`: the seed the zoom is drawn from, which clients know.
pub fn hash_seed(seed: i64) -> i64 {
    let digest = Sha256::digest(seed.to_le_bytes());
    let mut first = [0; 8];
    first.copy_from_slice(&digest[..8]);
    i64::from_le_bytes(first)
}

/// `BiomeManager.getBiome`: the quart whose biome a block has, where no chunk holds it.
/// `seed` is that of [`hash_seed`].
pub fn zoom(seed: i64, x: i32, y: i32, z: i32) -> [i32; 3] {
    let block = [x, y, z].map(|b| b.wrapping_sub(2));
    let parent = block.map(|b| b >> 2);
    let fraction = block.map(|b| f64::from(b & 3) / 4.0);
    let fiddles = std::array::from_fn(|i| fiddle(seed, corner(parent, i)));
    // Vanilla adds the three squares in this order here, and in the other in chunks.
    corner(parent, nearest(&fiddles, fraction, |[x, y, z]| z + y + x))
}

/// The `i`th of the eight quarts from `parent`: a step along `x` for the bit 4, along
/// `y` for 2 and `z` for 1.
fn corner(parent: [i32; 3], i: usize) -> [i32; 3] {
    std::array::from_fn(|a| parent[a].wrapping_add(((i >> (2 - a)) & 1) as i32))
}

/// The corner closest to a point at `fraction` of the cell, each corner moved by its
/// fiddle.
fn nearest(fiddles: &[[f64; 3]; 8], fraction: [f64; 3], sum: impl Fn([f64; 3]) -> f64) -> usize {
    let mut closest = (0, f64::INFINITY);
    for (i, fiddle) in fiddles.iter().enumerate() {
        let squares = std::array::from_fn(|a| {
            let distance = fraction[a] - ((i >> (2 - a)) & 1) as f64;
            let moved = distance + fiddle[a];
            moved * moved
        });
        let distance = sum(squares);
        if closest.1 > distance {
            closest = (i, distance);
        }
    }
    closest.0
}

/// How far a quart is moved along each axis, within 0.45 of a quart.
fn fiddle(seed: i64, [x, y, z]: [i32; 3]) -> [f64; 3] {
    // `LinearCongruentialGenerator.next`.
    let next = |state: i64, salt: i64| {
        let factor = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        state.wrapping_mul(factor).wrapping_add(salt)
    };
    let mut state = [x, y, z, x, y, z]
        .iter()
        .fold(seed, |state, &c| next(state, i64::from(c)));
    std::array::from_fn(|a| {
        if a > 0 {
            state = next(state, seed);
        }
        ((state >> 24).rem_euclid(1024) as f64 / 1024.0 - 0.5) * 0.9
    })
}
