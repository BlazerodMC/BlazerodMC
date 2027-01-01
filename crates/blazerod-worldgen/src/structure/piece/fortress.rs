//! `NetherFortressPieces`: the parts of a nether fortress and where they are.
//!
//! The blocks of a part are written by `place` in `fortress/place.rs`:
//! `place(piece: &Piece, part: &mut Part, placing: &mut Placing)`, places being within the
//! piece as `Piece::world_pos` turns them.

mod place;

pub(super) use place::place;

use super::{BoundingBox, Facing, Piece, PieceKind, stronghold::oriented};
use crate::random::{LegacyRandom, Random, RandomSource, WorldgenRandom};

/// How many parts from the first one a branch goes.
const DEEPEST: i32 = 30;
/// How far from the first part, along `x` and `z`, a part may start.
const REACH: i32 = 112;
/// A part is made no lower than above this, before the whole is moved.
const LOWEST: i32 = 10;
/// The heights within which the whole fortress is moved.
const HEIGHTS: [i32; 2] = [48, 70];

/// One part of a fortress, with what was drawn for it and what it has made. Widths,
/// heights and depths are of the part before it is turned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// `NeBS`, 5 x 10 x 19.
    BridgeStraight,
    /// `NeBCr`, 19 x 10 x 19. `NeStart`, the part everything starts from, is one too.
    BridgeCrossing { start: bool },
    /// `NeRC`, 7 x 9 x 7.
    RoomCrossing,
    /// `NeSR`, 7 x 11 x 7.
    StairsRoom,
    /// `NeMT`, 7 x 8 x 9, with the spawner of blazes. `spawner` once it is set (`Mob`).
    MonsterThrone { spawner: bool },
    /// `NeCE`, 13 x 14 x 13.
    CastleEntrance,
    /// `NeSC`, 5 x 7 x 5.
    SmallCorridor,
    /// `NeSCSC`, 5 x 7 x 5.
    SmallCorridorCrossing,
    /// `NeSCRT`, 5 x 7 x 5. `chest` while it still has one to make (`Chest`).
    RightTurn { chest: bool },
    /// `NeSCLT`, 5 x 7 x 5. As `RightTurn`.
    LeftTurn { chest: bool },
    /// `NeCCS`, 5 x 14 x 10.
    CorridorStairs,
    /// `NeCTB`, 9 x 7 x 9.
    TBalcony,
    /// `NeCSR`, 13 x 14 x 13, with the nether wart.
    StalkRoom,
    /// `NeBEF`, 5 x 10 x 8: a broken end, drawn from its own `seed`.
    EndFiller { seed: i32 },
}

/// What is drawn among: a part and how it is sized.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    BridgeStraight,
    BridgeCrossing,
    RoomCrossing,
    StairsRoom,
    MonsterThrone,
    CastleEntrance,
    SmallCorridor,
    SmallCorridorCrossing,
    RightTurn,
    LeftTurn,
    CorridorStairs,
    TBalcony,
    StalkRoom,
}

impl Kind {
    /// `orientBox`: the offset across and up from the foot, then the size.
    fn shape(self) -> ([i32; 2], [i32; 3]) {
        match self {
            Self::BridgeStraight => ([-1, -3], [5, 10, 19]),
            Self::BridgeCrossing => ([-8, -3], [19, 10, 19]),
            Self::RoomCrossing => ([-2, 0], [7, 9, 7]),
            Self::StairsRoom => ([-2, 0], [7, 11, 7]),
            Self::MonsterThrone => ([-2, 0], [7, 8, 9]),
            Self::CastleEntrance | Self::StalkRoom => ([-5, -3], [13, 14, 13]),
            Self::SmallCorridor
            | Self::SmallCorridorCrossing
            | Self::RightTurn
            | Self::LeftTurn => ([-1, 0], [5, 7, 5]),
            Self::CorridorStairs => ([-1, -7], [5, 14, 10]),
            Self::TBalcony => ([-3, 0], [9, 7, 9]),
        }
    }
}

struct Weight {
    kind: Kind,
    weight: i32,
    /// None if there may be any number of it.
    most: Option<u32>,
    /// Whether it may follow itself.
    in_row: bool,
}

const fn weight(kind: Kind, weight: i32, most: u32) -> Weight {
    Weight {
        kind,
        weight,
        most: if most == 0 { None } else { Some(most) },
        in_row: false,
    }
}

const fn repeated(mut of: Weight) -> Weight {
    of.in_row = true;
    of
}

/// The parts of the bridges, then from [`CASTLE`] those of the castles.
const WEIGHTS: [Weight; 13] = [
    repeated(weight(Kind::BridgeStraight, 30, 0)),
    weight(Kind::BridgeCrossing, 10, 4),
    weight(Kind::RoomCrossing, 10, 4),
    weight(Kind::StairsRoom, 10, 3),
    weight(Kind::MonsterThrone, 5, 2),
    weight(Kind::CastleEntrance, 5, 1),
    repeated(weight(Kind::SmallCorridor, 25, 0)),
    weight(Kind::SmallCorridorCrossing, 15, 5),
    weight(Kind::RightTurn, 5, 10),
    weight(Kind::LeftTurn, 5, 10),
    repeated(weight(Kind::CorridorStairs, 10, 3)),
    weight(Kind::TBalcony, 7, 2),
    weight(Kind::StalkRoom, 5, 2),
];
const CASTLE: usize = 6;

#[derive(Clone, Copy)]
struct Laid {
    part: Part,
    bounds: BoundingBox,
    facing: Facing,
    depth: i32,
}

/// The side of a part a way leaves it by.
#[derive(Clone, Copy)]
enum Side {
    Forward,
    Left,
    Right,
}

struct Builder<'r> {
    random: &'r mut WorldgenRandom,
    pieces: Vec<Laid>,
    /// The parts whose ways are not followed yet, as indices in `pieces`.
    pending: Vec<usize>,
    /// What may still be drawn for a bridge and for a castle, as indices in [`WEIGHTS`].
    left: [Vec<usize>; 2],
    made: [u32; WEIGHTS.len()],
    previous: Option<usize>,
}

/// The pieces of the fortress which starts in `chunk` of the world of `seed`.
#[must_use]
pub fn fortress(seed: i64, chunk: [i32; 2]) -> Vec<Piece> {
    let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
    random.set_large_feature_seed(seed, chunk[0], chunk[1]);
    let mut pieces = lay(&mut random, chunk);
    move_inside(&mut random, &mut pieces);
    let piece = |laid: Laid| Piece {
        kind: PieceKind::Fortress(laid.part),
        bounds: laid.bounds,
        facing: Some(laid.facing),
        gen_depth: laid.depth,
        height_position: -1,
    };
    pieces.into_iter().map(piece).collect()
}

fn lay(random: &mut WorldgenRandom, chunk: [i32; 2]) -> Vec<Laid> {
    use Facing::{East, North, South, West};
    let [x, z] = chunk.map(|c| c.wrapping_mul(16).wrapping_add(2));
    let facing = [North, East, South, West][random.next_int_bounded(4) as usize];
    let start = Laid {
        part: Part::BridgeCrossing { start: true },
        bounds: BoundingBox {
            min: [x, 64, z],
            max: [x + 18, 73, z + 18],
        },
        facing,
        depth: 0,
    };
    let mut builder = Builder {
        random,
        pieces: vec![start],
        pending: Vec::new(),
        left: [
            (0..CASTLE).collect(),
            (CASTLE..WEIGHTS.len()).collect(),
        ],
        made: [0; WEIGHTS.len()],
        previous: None,
    };
    builder.follow(start);
    while !builder.pending.is_empty() {
        let at = builder
            .random
            .next_int_bounded(builder.pending.len() as i32);
        let piece = builder.pending.remove(at as usize);
        builder.follow(builder.pieces[piece]);
    }
    builder.pieces
}

/// `moveInsideHeights`.
fn move_inside(random: &mut WorldgenRandom, pieces: &mut [Laid]) {
    let lowest = pieces.iter().map(|p| p.bounds.min[1]).min().unwrap_or(0);
    let highest = pieces.iter().map(|p| p.bounds.max[1]).max().unwrap_or(0);
    let room = HEIGHTS[1] - HEIGHTS[0] + 1 - (highest - lowest + 1);
    let bottom = if room > 1 {
        HEIGHTS[0] + random.next_int_bounded(room)
    } else {
        HEIGHTS[0]
    };
    for piece in pieces {
        piece.bounds.min[1] += bottom - lowest;
        piece.bounds.max[1] += bottom - lowest;
    }
}

impl Builder<'_> {
    /// `addChildren`: the parts at the ways out of `piece`.
    fn follow(&mut self, piece: Laid) {
        use Side::{Forward, Left, Right};
        match piece.part {
            Part::BridgeCrossing { .. } => {
                self.way(piece, Forward, [8, 3], false);
                self.way(piece, Left, [3, 8], false);
                self.way(piece, Right, [3, 8], false);
            }
            Part::BridgeStraight => self.way(piece, Forward, [1, 3], false),
            Part::RoomCrossing => {
                self.way(piece, Forward, [2, 0], false);
                self.way(piece, Left, [0, 2], false);
                self.way(piece, Right, [0, 2], false);
            }
            Part::StairsRoom => self.way(piece, Right, [6, 2], false),
            Part::CastleEntrance => self.way(piece, Forward, [5, 3], true),
            Part::SmallCorridor | Part::CorridorStairs => {
                self.way(piece, Forward, [1, 0], true);
            }
            Part::SmallCorridorCrossing => {
                self.way(piece, Forward, [1, 0], true);
                self.way(piece, Left, [0, 1], true);
                self.way(piece, Right, [0, 1], true);
            }
            Part::RightTurn { .. } => self.way(piece, Right, [0, 1], true),
            Part::LeftTurn { .. } => self.way(piece, Left, [0, 1], true),
            Part::TBalcony => {
                let along = match piece.facing {
                    Facing::West | Facing::North => 5,
                    Facing::East | Facing::South => 1,
                };
                // Mostly a castle's, sometimes a bridge's.
                for side in [Left, Right] {
                    let castle = self.random.next_int_bounded(8) > 0;
                    self.way(piece, side, [0, along], castle);
                }
            }
            Part::StalkRoom => {
                self.way(piece, Forward, [5, 3], true);
                self.way(piece, Forward, [5, 11], true);
            }
            Part::MonsterThrone { .. } | Part::EndFiller { .. } => {}
        }
    }

    /// `generateChildForward`, `Left` and `Right`: for a way ahead `offset` is across and
    /// up, for one to a side it is up and along.
    fn way(&mut self, piece: Laid, side: Side, offset: [i32; 2], castle: bool) {
        use Facing::{East, North, South, West};
        let BoundingBox { min, max } = piece.bounds;
        let along_z = matches!(piece.facing, North | South);
        let [first, second] = offset;
        let (foot, towards) = match side {
            Side::Forward => {
                let y = min[1] + second;
                let foot = match piece.facing {
                    North => [min[0] + first, y, min[2] - 1],
                    South => [min[0] + first, y, max[2] + 1],
                    West => [min[0] - 1, y, min[2] + first],
                    East => [max[0] + 1, y, min[2] + first],
                };
                (foot, piece.facing)
            }
            // Which way the sides of a part go does not turn with it.
            Side::Left if along_z => ([min[0] - 1, min[1] + first, min[2] + second], West),
            Side::Left => ([min[0] + second, min[1] + first, min[2] - 1], North),
            Side::Right if along_z => ([max[0] + 1, min[1] + first, min[2] + second], East),
            Side::Right => ([min[0] + second, min[1] + first, max[2] + 1], South),
        };
        self.add(foot, towards, piece.depth, castle);
    }

    /// `generateAndAddPiece`.
    fn add(&mut self, foot: [i32; 3], towards: Facing, depth: i32, castle: bool) {
        let from = self.pieces[0].bounds.min;
        if (foot[0] - from[0]).abs() > REACH || (foot[2] - from[2]).abs() > REACH {
            // Made and thrown away: only its draw is left.
            self.filler(foot, towards, depth);
            return;
        }
        let depth = depth + 1;
        let made = self
            .drawn(foot, towards, depth, usize::from(castle))
            .or_else(|| self.filler(foot, towards, depth));
        if let Some(made) = made {
            self.pending.push(self.pieces.len());
            self.pieces.push(made);
        }
    }

    /// The part of the list which the draws give, if one fits.
    fn drawn(&mut self, foot: [i32; 3], towards: Facing, depth: i32, list: usize) -> Option<Laid> {
        let left = &self.left[list];
        // With nothing but parts without a limit, nothing is drawn.
        let limited = left.iter().any(|&i| WEIGHTS[i].most.is_some_and(|most| self.made[i] < most));
        let total: i32 = left.iter().map(|&i| WEIGHTS[i].weight).sum();
        if !limited || depth > DEEPEST {
            return None;
        }
        for _ in 0..5 {
            let mut drawn = self.random.next_int_bounded(total);
            for at in 0..self.left[list].len() {
                let index = self.left[list][at];
                let weight = &WEIGHTS[index];
                drawn -= weight.weight;
                if drawn >= 0 {
                    continue;
                }
                if self.previous == Some(index) && !weight.in_row {
                    break;
                }
                // Where it does not fit, the next of the list is tried.
                let Some(bounds) = self.fits(weight.kind, foot, towards) else {
                    continue;
                };
                let part = self.part(weight.kind);
                self.made[index] += 1;
                self.previous = Some(index);
                if weight.most.is_some_and(|most| self.made[index] >= most) {
                    self.left[list].remove(at);
                }
                return Some(Laid {
                    part,
                    bounds,
                    facing: towards,
                    depth,
                });
            }
        }
        None
    }

    fn fits(&self, kind: Kind, foot: [i32; 3], towards: Facing) -> Option<BoundingBox> {
        let (offset, size) = kind.shape();
        self.free(oriented(foot, offset, size, towards))
    }

    /// `isOkBox`, and no part there already.
    fn free(&self, bounds: BoundingBox) -> Option<BoundingBox> {
        let free = bounds.min[1] > LOWEST
            && !self.pieces.iter().any(|p| p.bounds.intersects(&bounds));
        free.then_some(bounds)
    }

    fn part(&mut self, kind: Kind) -> Part {
        match kind {
            Kind::BridgeStraight => Part::BridgeStraight,
            Kind::BridgeCrossing => Part::BridgeCrossing { start: false },
            Kind::RoomCrossing => Part::RoomCrossing,
            Kind::StairsRoom => Part::StairsRoom,
            Kind::MonsterThrone => Part::MonsterThrone { spawner: false },
            Kind::CastleEntrance => Part::CastleEntrance,
            Kind::SmallCorridor => Part::SmallCorridor,
            Kind::SmallCorridorCrossing => Part::SmallCorridorCrossing,
            Kind::RightTurn => Part::RightTurn {
                chest: self.random.next_int_bounded(3) == 0,
            },
            Kind::LeftTurn => Part::LeftTurn {
                chest: self.random.next_int_bounded(3) == 0,
            },
            Kind::CorridorStairs => Part::CorridorStairs,
            Kind::TBalcony => Part::TBalcony,
            Kind::StalkRoom => Part::StalkRoom,
        }
    }

    /// The broken end where nothing else fits, if it does.
    fn filler(&mut self, foot: [i32; 3], towards: Facing, depth: i32) -> Option<Laid> {
        let bounds = self.free(oriented(foot, [-1, -3], [5, 10, 8], towards))?;
        Some(Laid {
            part: Part::EndFiller {
                seed: self.random.next_int(),
            },
            bounds,
            facing: towards,
            depth,
        })
    }
}
