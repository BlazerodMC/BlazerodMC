//! The terrain around the holder of a map (`MapItem.update`): a sixteenth of the columns in
//! sight at each call.

use blazerod_data::{Block, BlockState, Fluid};
use blazerod_world::{ChunkPos, chunk::Chunk, heightmap::HeightmapType};

use super::{MapData, SIDE};
use crate::block::Direction;

/// The shades of a map colour, by their number in a packed colour.
const DARK: u8 = 0;
const PLAIN: u8 = 1;
const LIGHT: u8 = 2;
/// Map colours a packed colour has room for.
const COLORS: usize = 64;
/// One column in this many is drawn at a call, and the one after a column which changed.
const PHASES: i32 = 16;

/// The pixels which changed: the smallest rectangle around them, both corners included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Changed {
    pub min: [u8; 2],
    pub max: [u8; 2],
}

impl Changed {
    pub fn add(changed: &mut Option<Self>, at: [u8; 2]) {
        let around = changed.get_or_insert(Self { min: at, max: at });
        for axis in 0..2 {
            around.min[axis] = around.min[axis].min(at[axis]);
            around.max[axis] = around.max[axis].max(at[axis]);
        }
    }
}

/// Where the map is drawn from.
pub struct Level<'a, F: Fn(ChunkPos) -> Option<&'a Chunk>> {
    /// The loaded chunks: what is in none is left as it is.
    pub chunk: F,
    /// Under a roof (the Nether), a map shows noise, half as far.
    pub ceiling: bool,
}

/// Draws the columns of this `step` around the holder at `x`, `z`, who is in the dimension of
/// the map. `step` is counted for each holder, from 1.
pub fn draw<'a>(
    map: &mut MapData,
    level: &Level<'a, impl Fn(ChunkPos) -> Option<&'a Chunk>>,
    [x, z]: [f64; 2],
    step: u32,
) -> Option<Changed> {
    let blocks = 1 << map.scale;
    let side = SIDE as i32;
    let half = side / 2;
    let center = map.center;
    let [px, py] = [(x, center[0]), (z, center[1])]
        .map(|(at, center)| ((at - f64::from(center)).floor() as i32 / blocks).wrapping_add(half));
    let radius = side / blocks / if level.ceiling { 2 } else { 1 };
    let mut changed = None;
    let mut again = false;
    for column in px.saturating_sub(radius).saturating_add(1)..px.saturating_add(radius) {
        if column & (PHASES - 1) != (step as i32) & (PHASES - 1) && !again {
            continue;
        }
        again = false;
        if !(0..side).contains(&column) {
            continue;
        }
        // The row above the first drawn only serves the shade of the first.
        let mut above = 0.0;
        let first = py.saturating_sub(radius).saturating_sub(1).max(-1);
        for row in first..py.saturating_add(radius).min(side) {
            let [dx, dy] = [column - px, row - py];
            let away = dx * dx + dy * dy;
            let [wx, wz] = [(center[0], column), (center[1], row)].map(|(center, at)| {
                (center / blocks)
                    .wrapping_add(at - half)
                    .wrapping_mul(blocks)
            });
            let pos = ChunkPos {
                x: wx >> 4,
                z: wz >> 4,
            };
            let Some(chunk) = (level.chunk)(pos) else {
                continue;
            };
            let area = if level.ceiling {
                roof(wx, wz)
            } else {
                survey(chunk, [wx, wz], blocks)
            };
            let checker = (column + row) & 1;
            let shade = if area.color == water() {
                let depth = f64::from(area.water_depth) * 0.1 + f64::from(checker) * 0.2;
                match depth {
                    d if d < 0.5 => LIGHT,
                    d if d > 0.9 => DARK,
                    _ => PLAIN,
                }
            } else {
                let rise = (area.height - above) * 4.0 / f64::from(blocks + 4)
                    + (f64::from(checker) - 0.5) * 0.4;
                match rise {
                    r if r > 0.6 => LIGHT,
                    r if r < -0.6 => DARK,
                    _ => PLAIN,
                }
            };
            above = area.height;
            // The disc in sight, its rim drawn one pixel in two.
            let rim = away > (radius - 2) * (radius - 2);
            if row < 0 || away >= radius * radius || rim && checker == 0 {
                continue;
            }
            let pixel = &mut map.colors[column as usize + row as usize * SIDE];
            let color = area.color << 2 | shade;
            if *pixel != color {
                *pixel = color;
                Changed::add(&mut changed, [column as u8, row as u8]);
                again = true;
            }
        }
    }
    changed
}

/// What the blocks under a pixel look like from above.
struct Area {
    /// The colour most of them have, the first met of those which have as many.
    color: u8,
    height: f64,
    water_depth: i32,
}

fn water() -> u8 {
    Block::WATER.default_state().map_color()
}

/// Under a roof, dirt and stone in a pattern of the position.
fn roof(x: i32, z: i32) -> Area {
    let seed = x.wrapping_add(z.wrapping_mul(231_871));
    let noise = seed
        .wrapping_mul(seed)
        .wrapping_mul(31_287_121)
        .wrapping_add(seed.wrapping_mul(11));
    let block = if noise >> 20 & 1 == 0 {
        Block::DIRT
    } else {
        Block::STONE
    };
    Area {
        color: block.default_state().map_color(),
        height: 100.0,
        water_depth: 0,
    }
}

/// The `blocks` by `blocks` columns from `x`, `z`, read in one chunk.
fn survey(chunk: &Chunk, [x, z]: [i32; 2], blocks: i32) -> Area {
    let mut counts = [0u16; COLORS];
    let mut met = [0u8; COLORS];
    let mut kinds = 0;
    let mut height = 0.0;
    let mut water_depth = 0;
    let columns = f64::from(blocks * blocks);
    let floor = chunk.min_y();
    let surface = chunk.heightmap(HeightmapType::WorldSurface);
    for x in x..x + blocks {
        for z in z..z + blocks {
            let free = surface.get((x & 15) as usize, (z & 15) as usize);
            let mut y = floor + free as i32;
            let state = if y <= floor {
                Block::BEDROCK.default_state()
            } else {
                // Down to the first block which has a colour.
                let mut state;
                loop {
                    y -= 1;
                    state = chunk.block(x, y, z);
                    if state.map_color() != 0 || y <= floor {
                        break;
                    }
                }
                if y > floor && state.fluid() != Fluid::EMPTY {
                    let mut below = y - 1;
                    loop {
                        let under = chunk.block(x, below, z);
                        below -= 1;
                        water_depth += 1;
                        if below <= floor || under.fluid() == Fluid::EMPTY {
                            break;
                        }
                    }
                    state = seen_through(state);
                }
                state
            };
            height += f64::from(y) / columns;
            let color = usize::from(state.map_color()) % COLORS;
            if counts[color] == 0 {
                met[kinds] = color as u8;
                kinds += 1;
            }
            counts[color] += 1;
        }
    }
    let mut color = met[0];
    for &other in &met[1..kinds] {
        if counts[usize::from(other)] > counts[usize::from(color)] {
            color = other;
        }
    }
    Area {
        color,
        height,
        water_depth: water_depth / (blocks * blocks),
    }
}

/// A block in a fluid shows the fluid unless its top face is whole.
fn seen_through(state: BlockState) -> BlockState {
    let top = 1 << (Direction::Up as u32 * 3);
    if state.sturdy_faces() & top != 0 {
        state
    } else if state.fluid() == Fluid::LAVA {
        Block::LAVA.default_state()
    } else {
        Block::WATER.default_state()
    }
}
