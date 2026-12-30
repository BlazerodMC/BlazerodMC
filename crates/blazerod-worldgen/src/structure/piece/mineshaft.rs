//! `MineshaftPieces`: where the room, the corridors, the crossings and the stairs of a
//! mineshaft are, and, in `place`, their blocks.

mod place;

pub(super) use place::{kept, place};

use super::{BoundingBox, Facing, Piece, PieceKind};
use crate::random::{LegacyRandom, Random, RandomSource, WorldgenRandom};

/// How many pieces from the room a branch goes (`MineshaftPieces.MAX_DEPTH`).
const DEEPEST: i32 = 8;
/// How far from the room, along `x` and `z`, a piece may start.
const REACH: i32 = 80;

/// What a part of a mineshaft is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shaft {
    /// The dirt-floored room everything starts from, and where its branches leave it.
    Room {
        entrances: Vec<BoundingBox>,
    },
    Corridor {
        rails: bool,
        spiders: bool,
        /// The spawner of a spider corridor has been placed (`hps`).
        spawner: bool,
        /// Lengths of five blocks.
        sections: i32,
    },
    Crossing {
        from: Facing,
        two_floored: bool,
    },
    Stairs,
}

/// The pieces of the mineshaft which starts in `chunk`, the room first, at their height
/// (`MineshaftStructure.generatePiecesAndAdjust`). `surface` is given for the dark wood
/// mineshaft of badlands, which is raised towards the ground: the first free height of a
/// column.
pub fn mineshaft(
    seed: i64,
    chunk: [i32; 2],
    sea_level: i32,
    min_y: i32,
    surface: Option<&dyn Fn(i32, i32) -> i32>,
) -> Vec<Piece> {
    let mesa = surface.is_some();
    let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
    random.set_large_feature_seed(seed, chunk[0], chunk[1]);
    // `findGenerationPoint` draws one number and does nothing with it.
    random.next_double();
    let [x, z] = chunk.map(|c| c.wrapping_mul(16).wrapping_add(2));
    let max = [
        x + 7 + random.next_int_bounded(6),
        54 + random.next_int_bounded(6),
        z + 7 + random.next_int_bounded(6),
    ];
    let room = BoundingBox {
        min: [x, 50, z],
        max,
    };
    let entrances = Vec::new();
    let mut builder = Builder {
        random,
        mesa,
        pieces: vec![piece(mesa, Shaft::Room { entrances }, room, None, 0)],
    };
    builder.leave_room(room);
    let mut pieces = builder.pieces;
    let mut random = builder.random;
    let all = pieces.iter().map(|piece| piece.bounds);
    let all = all.fold(room, |a, b| a.union(&b));
    let span = all.max[1] - all.min[1] + 1;
    let rise = match surface {
        // `moveBelowSeaLevel`, ten blocks under it.
        None => {
            let ceiling = sea_level - 10;
            let mut top = span + min_y + 1;
            if top < ceiling {
                top += random.next_int_bounded(ceiling - top);
            }
            top - all.max[1]
        }
        Some(surface) => {
            let centre: [i32; 3] =
                std::array::from_fn(|a| all.min[a] + (all.max[a] - all.min[a] + 1) / 2);
            let ground = surface(centre[0], centre[2]);
            let target = if ground <= sea_level {
                sea_level
            } else {
                sea_level + random.next_int_bounded(ground - sea_level + 1)
            };
            target - centre[1]
        }
    };
    for piece in &mut pieces {
        raise(&mut piece.bounds, rise);
        if let PieceKind::Mineshaft {
            part: Shaft::Room { entrances },
            ..
        } = &mut piece.kind
        {
            entrances.iter_mut().for_each(|bounds| raise(bounds, rise));
        }
    }
    pieces
}

fn piece(
    mesa: bool,
    part: Shaft,
    bounds: BoundingBox,
    facing: Option<Facing>,
    gen_depth: i32,
) -> Piece {
    Piece {
        kind: PieceKind::Mineshaft { mesa, part },
        bounds,
        facing,
        gen_depth,
        height_position: -1,
    }
}

fn raise(bounds: &mut BoundingBox, by: i32) {
    bounds.min[1] += by;
    bounds.max[1] += by;
}

/// The box from the corner `at` moved by `low` to `at` moved by `high`.
fn around(at: [i32; 3], low: [i32; 3], high: [i32; 3]) -> BoundingBox {
    BoundingBox {
        min: std::array::from_fn(|a| at[a] + low[a]),
        max: std::array::from_fn(|a| at[a] + high[a]),
    }
}

/// The pieces made so far, each branch made to its end before the next one.
struct Builder {
    random: WorldgenRandom,
    mesa: bool,
    pieces: Vec<Piece>,
}

impl Builder {
    fn free(&self, bounds: &BoundingBox) -> bool {
        !self.pieces.iter().any(|p| p.bounds.intersects(bounds))
    }

    /// `generateAndAddPiece`: a piece at `foot`, going `towards`, `depth` pieces from the
    /// room, then its branches. Gives its box, if there was room for one.
    fn grow(&mut self, foot: [i32; 3], towards: Facing, depth: i32) -> Option<BoundingBox> {
        let start = self.pieces[0].bounds.min;
        if depth > DEEPEST
            || (foot[0] - start[0]).abs() > REACH
            || (foot[2] - start[2]).abs() > REACH
        {
            return None;
        }
        let gen_depth = depth + 1;
        let (part, bounds, facing) = self.choose(foot, towards)?;
        let made = piece(self.mesa, part.clone(), bounds, facing, gen_depth);
        self.pieces.push(made);
        match part {
            Shaft::Corridor { .. } => self.leave_corridor(bounds, towards, gen_depth),
            Shaft::Crossing { from, two_floored } => {
                self.leave_crossing(bounds, from, two_floored, gen_depth);
            }
            Shaft::Stairs => {
                let [x, y, z] = bounds.min;
                let foot = match towards {
                    Facing::North => [x, y, z - 1],
                    Facing::South => [x, y, bounds.max[2] + 1],
                    Facing::West => [x - 1, y, z],
                    Facing::East => [bounds.max[0] + 1, y, z],
                };
                self.grow(foot, towards, gen_depth);
            }
            Shaft::Room { .. } => {}
        }
        Some(bounds)
    }

    /// `createRandomShaftPiece`.
    fn choose(
        &mut self,
        foot: [i32; 3],
        towards: Facing,
    ) -> Option<(Shaft, BoundingBox, Option<Facing>)> {
        let kind = self.random.next_int_bounded(100);
        let (shaft, bounds, facing) = if kind >= 80 {
            let top = if self.random.next_int_bounded(4) == 0 {
                6
            } else {
                2
            };
            let (low, high) = match towards {
                Facing::North => ([-1, 0, -4], [3, top, 0]),
                Facing::South => ([-1, 0, 0], [3, top, 4]),
                Facing::West => ([-4, 0, -1], [0, top, 3]),
                Facing::East => ([0, 0, -1], [4, top, 3]),
            };
            let bounds = around(foot, low, high);
            let crossing = Shaft::Crossing {
                from: towards,
                two_floored: top > 2,
            };
            (crossing, self.free(&bounds).then_some(bounds)?, None)
        } else if kind >= 70 {
            let (low, high) = match towards {
                Facing::North => ([0, -5, -8], [2, 2, 0]),
                Facing::South => ([0, -5, 0], [2, 2, 8]),
                Facing::West => ([-8, -5, 0], [0, 2, 2]),
                Facing::East => ([0, -5, 0], [8, 2, 2]),
            };
            let bounds = around(foot, low, high);
            (
                Shaft::Stairs,
                self.free(&bounds).then_some(bounds)?,
                Some(towards),
            )
        } else {
            // The longest of two to four sections, or a shorter one which fits.
            let longest = self.random.next_int_bounded(3) + 2;
            let (sections, bounds) = (1..=longest).rev().find_map(|sections| {
                let end = sections * 5 - 1;
                let (low, high) = match towards {
                    Facing::North => ([0, 0, -end], [2, 2, 0]),
                    Facing::South => ([0, 0, 0], [2, 2, end]),
                    Facing::West => ([-end, 0, 0], [0, 2, 2]),
                    Facing::East => ([0, 0, 0], [end, 2, 2]),
                };
                let bounds = around(foot, low, high);
                self.free(&bounds).then_some((sections, bounds))
            })?;
            let rails = self.random.next_int_bounded(3) == 0;
            let spiders = !rails && self.random.next_int_bounded(23) == 0;
            let corridor = Shaft::Corridor {
                rails,
                spiders,
                spawner: false,
                sections,
            };
            (corridor, bounds, Some(towards))
        };
        Some((shaft, bounds, facing))
    }

    /// A branch at the far end of a corridor, then some along its sides.
    fn leave_corridor(&mut self, bounds: BoundingBox, towards: Facing, depth: i32) {
        let ([x0, y, z0], [x1, _, z1]) = (bounds.min, bounds.max);
        let end = self.random.next_int_bounded(4);
        // Straight on, or to either side of the far end.
        let (column, next) = match (towards, end) {
            (Facing::North, 0 | 1) => ([x0, z0 - 1], towards),
            (Facing::North, 2) => ([x0 - 1, z0], Facing::West),
            (Facing::North, _) => ([x1 + 1, z0], Facing::East),
            (Facing::South, 0 | 1) => ([x0, z1 + 1], towards),
            (Facing::South, 2) => ([x0 - 1, z1 - 3], Facing::West),
            (Facing::South, _) => ([x1 + 1, z1 - 3], Facing::East),
            (Facing::West, 0 | 1) => ([x0 - 1, z0], towards),
            (Facing::West, 2) => ([x0, z0 - 1], Facing::North),
            (Facing::West, _) => ([x0, z1 + 1], Facing::South),
            (Facing::East, 0 | 1) => ([x1 + 1, z0], towards),
            (Facing::East, 2) => ([x1 - 3, z0 - 1], Facing::North),
            (Facing::East, _) => ([x1 - 3, z1 + 1], Facing::South),
        };
        let height = y - 1 + self.random.next_int_bounded(3);
        self.grow([column[0], height, column[1]], next, depth);
        if depth >= DEEPEST {
            return;
        }
        let along_z = matches!(towards, Facing::North | Facing::South);
        let (mut at, last) = if along_z { (z0, z1) } else { (x0, x1) };
        at += 3;
        while at + 3 <= last {
            let side = self.random.next_int_bounded(5);
            let (foot, next) = match (along_z, side) {
                (true, 0) => ([x0 - 1, y, at], Facing::West),
                (true, 1) => ([x1 + 1, y, at], Facing::East),
                (false, 0) => ([at, y, z0 - 1], Facing::North),
                (false, 1) => ([at, y, z1 + 1], Facing::South),
                _ => {
                    at += 5;
                    continue;
                }
            };
            self.grow(foot, next, depth + 1);
            at += 5;
        }
    }

    /// The three ways out of a crossing, then maybe four on its upper floor.
    fn leave_crossing(&mut self, bounds: BoundingBox, from: Facing, two_floored: bool, depth: i32) {
        let ([x0, y, z0], [x1, _, z1]) = (bounds.min, bounds.max);
        let way = |facing: Facing, y: i32| match facing {
            Facing::North => [x0 + 1, y, z0 - 1],
            Facing::South => [x0 + 1, y, z1 + 1],
            Facing::West => [x0 - 1, y, z0 + 1],
            Facing::East => [x1 + 1, y, z0 + 1],
        };
        let back = match from {
            Facing::North => Facing::South,
            Facing::South => Facing::North,
            Facing::West => Facing::East,
            Facing::East => Facing::West,
        };
        for next in [Facing::North, Facing::South, Facing::West, Facing::East] {
            if next != back {
                self.grow(way(next, y), next, depth);
            }
        }
        if two_floored {
            for next in [Facing::North, Facing::West, Facing::East, Facing::South] {
                if self.random.next_bool() {
                    self.grow(way(next, y + 4), next, depth);
                }
            }
        }
    }

    /// The branches of the room, one side after another, with the doorway of each.
    fn leave_room(&mut self, room: BoundingBox) {
        let ([x0, y, z0], [x1, y1, z1]) = (room.min, room.max);
        let spare = (y1 - y + 1 - 3 - 1).max(1);
        let mut entrances = Vec::new();
        for next in [Facing::North, Facing::South, Facing::West, Facing::East] {
            let across = if matches!(next, Facing::North | Facing::South) {
                x1 - x0 + 1
            } else {
                z1 - z0 + 1
            };
            let mut at = 0;
            while at < across {
                at += self.random.next_int_bounded(across);
                if at + 3 > across {
                    break;
                }
                let height = y + self.random.next_int_bounded(spare) + 1;
                let foot = match next {
                    Facing::North => [x0 + at, height, z0 - 1],
                    Facing::South => [x0 + at, height, z1 + 1],
                    Facing::West => [x0 - 1, height, z0 + at],
                    Facing::East => [x1 + 1, height, z0 + at],
                };
                if let Some(mut door) = self.grow(foot, next, 0) {
                    let (axis, from, to) = match next {
                        Facing::North => (2, z0, z0 + 1),
                        Facing::South => (2, z1 - 1, z1),
                        Facing::West => (0, x0, x0 + 1),
                        Facing::East => (0, x1 - 1, x1),
                    };
                    (door.min[axis], door.max[axis]) = (from, to);
                    entrances.push(door);
                }
                at += 4;
            }
        }
        let part = Shaft::Room { entrances };
        self.pieces[0].kind = PieceKind::Mineshaft {
            mesa: self.mesa,
            part,
        };
    }
}

#[cfg(test)]
mod tests;
