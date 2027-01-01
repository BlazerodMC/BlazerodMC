//! `StrongholdPieces`: where the rooms, the corridors and the stairs of a stronghold are.

mod place;

pub(super) use place::place;

use super::{BoundingBox, Facing, Piece, PieceKind};
use crate::random::{LegacyRandom, Random, RandomSource, WorldgenRandom};

/// How many pieces from the first one a branch goes.
const DEEPEST: i32 = 50;
/// How far from the first piece, along `x` and `z`, a piece may start.
const REACH: i32 = 112;
/// A piece starts no lower than just above this, before the whole is moved down.
const LOWEST: i32 = 10;

/// What closes the way into a piece (`SmallDoorType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Door {
    Opening,
    Wood,
    Grates,
    Iron,
}

/// What a part of a stronghold is, with what was drawn for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Room {
    /// The stairs everything starts from are the `source`.
    Stairs {
        door: Door,
        source: bool,
    },
    Straight {
        door: Door,
        left: bool,
        right: bool,
    },
    PrisonHall {
        door: Door,
    },
    LeftTurn {
        door: Door,
    },
    RightTurn {
        door: Door,
    },
    /// `kind` is what stands in the middle of it.
    Crossing {
        door: Door,
        kind: u8,
    },
    StraightStairs {
        door: Door,
    },
    /// Which of the four side ways it has, at the lower and the upper floor.
    FiveCrossing {
        door: Door,
        left_low: bool,
        left_high: bool,
        right_low: bool,
        right_high: bool,
    },
    ChestCorridor {
        door: Door,
        chest: bool,
    },
    Library {
        door: Door,
        tall: bool,
    },
    PortalRoom {
        spawner: bool,
    },
    /// A dead end of `steps` blocks, up to what it ran into.
    Filler {
        steps: i32,
    },
}

/// One piece as it is laid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Laid {
    pub room: Room,
    pub bounds: BoundingBox,
    pub facing: Facing,
    pub gen_depth: i32,
}

impl Laid {
    /// The piece of a start which is built of it.
    #[must_use]
    pub fn piece(self) -> Piece {
        Piece {
            kind: PieceKind::Stronghold(self.room),
            bounds: self.bounds,
            facing: Some(self.facing),
            gen_depth: self.gen_depth,
            height_position: -1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Straight,
    PrisonHall,
    LeftTurn,
    RightTurn,
    Crossing,
    StraightStairs,
    Stairs,
    FiveCrossing,
    ChestCorridor,
    Library,
    PortalRoom,
}

/// How often a kind is drawn, how many of it there may be (0 for any number), and how
/// deep it must be.
struct Weight {
    kind: Kind,
    weight: i32,
    most: u32,
    below: i32,
}

const fn weight(kind: Kind, weight: i32, most: u32, below: i32) -> Weight {
    Weight {
        kind,
        weight,
        most,
        below,
    }
}

/// `STRONGHOLD_PIECE_WEIGHTS`, in its order.
const WEIGHTS: [Weight; 11] = [
    weight(Kind::Straight, 40, 0, 0),
    weight(Kind::PrisonHall, 5, 5, 0),
    weight(Kind::LeftTurn, 20, 0, 0),
    weight(Kind::RightTurn, 20, 0, 0),
    weight(Kind::Crossing, 10, 6, 0),
    weight(Kind::StraightStairs, 5, 5, 0),
    weight(Kind::Stairs, 5, 5, 0),
    weight(Kind::FiveCrossing, 5, 4, 0),
    weight(Kind::ChestCorridor, 5, 4, 0),
    weight(Kind::Library, 10, 2, 4),
    weight(Kind::PortalRoom, 20, 1, 5),
];

struct Builder<'r> {
    random: &'r mut WorldgenRandom,
    pieces: Vec<Laid>,
    /// The pieces whose ways are not followed yet, as indices in `pieces`.
    pending: Vec<usize>,
    /// The kinds which may still be drawn, as indices in [`WEIGHTS`].
    left: Vec<usize>,
    made: [u32; WEIGHTS.len()],
    previous: Option<usize>,
    /// What the next piece is if there is room for it, whatever is drawn.
    imposed: Option<Kind>,
}

/// The pieces of the stronghold which starts in `chunk`, the first stairs first, at their
/// height (`StrongholdStructure.generatePieces`): laid again from the next seed until one
/// of them holds a portal room.
pub fn stronghold(seed: i64, chunk: [i32; 2], sea_level: i32, min_y: i32) -> Vec<Laid> {
    let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
    let mut tries = 0_i64;
    loop {
        random.set_large_feature_seed(seed.wrapping_add(tries), chunk[0], chunk[1]);
        tries += 1;
        let mut pieces = lay(&mut random, chunk);
        sink(&mut random, &mut pieces, sea_level, min_y);
        let portal = |piece: &Laid| matches!(piece.room, Room::PortalRoom { .. });
        if pieces.iter().any(portal) {
            return pieces;
        }
    }
}

fn lay(random: &mut WorldgenRandom, chunk: [i32; 2]) -> Vec<Laid> {
    let [x, z] = chunk.map(|c| c.wrapping_mul(16).wrapping_add(2));
    let facing = Facing::random(random);
    // Five blocks wide and deep: the same box whichever way it faces.
    let start = Laid {
        room: Room::Stairs {
            door: Door::Opening,
            source: true,
        },
        bounds: BoundingBox {
            min: [x, 64, z],
            max: [x + 4, 74, z + 4],
        },
        facing,
        gen_depth: 0,
    };
    let mut builder = Builder {
        random,
        pieces: vec![start],
        pending: Vec::new(),
        left: (0..WEIGHTS.len()).collect(),
        made: [0; WEIGHTS.len()],
        previous: None,
        imposed: None,
    };
    builder.follow(start);
    while !builder.pending.is_empty() {
        let next = builder
            .random
            .next_int_bounded(builder.pending.len() as i32);
        let next = builder.pending.remove(next as usize);
        builder.follow(builder.pieces[next]);
    }
    builder.pieces
}

/// `StructurePiecesBuilder.moveBelowSeaLevel`, ten blocks under it.
fn sink(random: &mut WorldgenRandom, pieces: &mut [Laid], sea_level: i32, min_y: i32) {
    let all = pieces.iter().map(|piece| piece.bounds);
    let Some(all) = all.reduce(|a, b| a.union(&b)) else {
        return;
    };
    let ceiling = sea_level.saturating_sub(10);
    let mut top = (all.max[1] - all.min[1] + 1)
        .saturating_add(min_y)
        .saturating_add(1);
    if top < ceiling {
        top += random.next_int_bounded(ceiling.saturating_sub(top));
    }
    let by = top.saturating_sub(all.max[1]);
    for piece in pieces {
        let bounds = &mut piece.bounds;
        bounds.min[1] = bounds.min[1].saturating_add(by);
        bounds.max[1] = bounds.max[1].saturating_add(by);
    }
}

/// The side of a piece a way leaves it by.
#[derive(Clone, Copy)]
enum Side {
    Forward,
    Left,
    Right,
}

/// `BoundingBox.orientBox`: a box of `size` (width, height, depth) before `foot`, moved
/// by `offset` across and up from it.
pub(super) fn oriented(
    foot: [i32; 3],
    offset: [i32; 2],
    size: [i32; 3],
    towards: Facing,
) -> BoundingBox {
    let [x, y, z] = foot;
    let [across, up] = offset;
    let [width, height, depth] = size;
    let y = y + up;
    let (min, max) = match towards {
        Facing::South => ([x + across, z], [x + across + width - 1, z + depth - 1]),
        Facing::North => ([x + across, z - depth + 1], [x + across + width - 1, z]),
        Facing::West => ([x - depth + 1, z + across], [x, z + across + width - 1]),
        Facing::East => ([x, z + across], [x + depth - 1, z + across + width - 1]),
    };
    BoundingBox {
        min: [min[0], y, min[1]],
        max: [max[0], y + height - 1, max[1]],
    }
}

impl Builder<'_> {
    /// `addChildren`: the pieces at the ways out of `piece`.
    fn follow(&mut self, piece: Laid) {
        use Side::{Forward, Left, Right};
        // Which way the sides of a piece go does not turn with it.
        let low_end = matches!(piece.facing, Facing::North | Facing::East);
        match piece.room {
            Room::Stairs { source, .. } => {
                if source {
                    self.imposed = Some(Kind::FiveCrossing);
                }
                self.way(piece, Forward, 1, 1);
            }
            Room::PrisonHall { .. } | Room::StraightStairs { .. } | Room::ChestCorridor { .. } => {
                self.way(piece, Forward, 1, 1)
            }
            Room::Straight { left, right, .. } => {
                self.way(piece, Forward, 1, 1);
                if left {
                    self.way(piece, Left, 1, 2);
                }
                if right {
                    self.way(piece, Right, 1, 2);
                }
            }
            // A turn facing south or west goes to the other side.
            Room::LeftTurn { .. } => self.way(piece, if low_end { Left } else { Right }, 1, 1),
            Room::RightTurn { .. } => self.way(piece, if low_end { Right } else { Left }, 1, 1),
            Room::Crossing { .. } => {
                self.way(piece, Forward, 4, 1);
                self.way(piece, Left, 1, 4);
                self.way(piece, Right, 1, 4);
            }
            Room::FiveCrossing {
                left_low,
                left_high,
                right_low,
                right_high,
                ..
            } => {
                let turned = matches!(piece.facing, Facing::West | Facing::North);
                let [low, high] = if turned { [5, 3] } else { [3, 5] };
                self.way(piece, Forward, 5, 1);
                if left_low {
                    self.way(piece, Left, low, 1);
                }
                if left_high {
                    self.way(piece, Left, high, 7);
                }
                if right_low {
                    self.way(piece, Right, low, 1);
                }
                if right_high {
                    self.way(piece, Right, high, 7);
                }
            }
            Room::Library { .. } | Room::PortalRoom { .. } | Room::Filler { .. } => {}
        }
    }

    /// A way out of `piece`: forward it is `first` across and `second` up, to a side it
    /// is `first` up and `second` along. A piece is added there if one fits.
    fn way(&mut self, piece: Laid, side: Side, first: i32, second: i32) {
        let BoundingBox { min, max } = piece.bounds;
        let along_z = matches!(piece.facing, Facing::North | Facing::South);
        let (foot, towards) = match (side, along_z) {
            (Side::Forward, _) => {
                let across = [min[0] + first, min[1] + second, min[2] + first];
                let foot = match piece.facing {
                    Facing::North => [across[0], across[1], min[2] - 1],
                    Facing::South => [across[0], across[1], max[2] + 1],
                    Facing::West => [min[0] - 1, across[1], across[2]],
                    Facing::East => [max[0] + 1, across[1], across[2]],
                };
                (foot, piece.facing)
            }
            (Side::Left, true) => ([min[0] - 1, min[1] + first, min[2] + second], Facing::West),
            (Side::Left, false) => ([min[0] + second, min[1] + first, min[2] - 1], Facing::North),
            (Side::Right, true) => ([max[0] + 1, min[1] + first, min[2] + second], Facing::East),
            (Side::Right, false) => ([min[0] + second, min[1] + first, max[2] + 1], Facing::South),
        };
        self.grow(foot, towards, piece.gen_depth);
    }

    /// `generateAndAddPiece`.
    fn grow(&mut self, foot: [i32; 3], towards: Facing, depth: i32) {
        let start = self.pieces[0].bounds.min;
        if depth > DEEPEST
            || (foot[0] - start[0]).abs() > REACH
            || (foot[2] - start[2]).abs() > REACH
        {
            return;
        }
        if let Some((room, bounds)) = self.choose(foot, towards, depth + 1) {
            self.pending.push(self.pieces.len());
            self.pieces.push(Laid {
                room,
                bounds,
                facing: towards,
                gen_depth: depth + 1,
            });
        }
    }

    /// `generatePieceFromSmallDoor`: nothing once no counted kind is left to make, else
    /// the imposed piece, else one drawn by weight in five tries, else a dead end.
    fn choose(
        &mut self,
        foot: [i32; 3],
        towards: Facing,
        depth: i32,
    ) -> Option<(Room, BoundingBox)> {
        let counted = |&i: &usize| WEIGHTS[i].most > 0 && self.made[i] < WEIGHTS[i].most;
        if !self.left.iter().any(counted) {
            return None;
        }
        if let Some(kind) = self.imposed.take()
            && let Some(made) = self.create(kind, foot, towards)
        {
            return Some(made);
        }
        let total: i32 = self.left.iter().map(|&i| WEIGHTS[i].weight).sum();
        for _ in 0..5 {
            let mut drawn = self.random.next_int_bounded(total);
            for at in 0..self.left.len() {
                let index = self.left[at];
                let entry = &WEIGHTS[index];
                drawn -= entry.weight;
                if drawn >= 0 {
                    continue;
                }
                let used_up = entry.most > 0 && self.made[index] >= entry.most;
                if used_up || depth <= entry.below || self.previous == Some(index) {
                    break;
                }
                // One which does not fit gives its turn to the next of the list.
                if let Some(made) = self.create(entry.kind, foot, towards) {
                    self.made[index] += 1;
                    self.previous = Some(index);
                    if entry.most > 0 && self.made[index] >= entry.most {
                        self.left.remove(at);
                    }
                    return Some(made);
                }
            }
        }
        self.filler(foot, towards)
    }

    /// The piece of `kind` before `foot`, if there is room for it.
    fn create(
        &mut self,
        kind: Kind,
        foot: [i32; 3],
        towards: Facing,
    ) -> Option<(Room, BoundingBox)> {
        let (offset, mut size) = match kind {
            Kind::Straight | Kind::ChestCorridor => ([-1, -1], [5, 5, 7]),
            Kind::PrisonHall => ([-1, -1], [9, 5, 11]),
            Kind::LeftTurn | Kind::RightTurn => ([-1, -1], [5, 5, 5]),
            Kind::Crossing => ([-4, -1], [11, 7, 11]),
            Kind::StraightStairs => ([-1, -7], [5, 11, 8]),
            Kind::Stairs => ([-1, -7], [5, 11, 5]),
            Kind::FiveCrossing => ([-4, -3], [10, 9, 11]),
            Kind::Library => ([-4, -1], [14, 11, 15]),
            Kind::PortalRoom => ([-4, -1], [11, 8, 16]),
        };
        let mut bounds = oriented(foot, offset, size, towards);
        if !self.fits(&bounds) {
            if kind != Kind::Library {
                return None;
            }
            // A library with no room for its gallery.
            size[1] = 6;
            bounds = oriented(foot, offset, size, towards);
            if !self.fits(&bounds) {
                return None;
            }
        }
        let room = self.draw(kind, size[1] > 6);
        Some((room, bounds))
    }

    fn fits(&self, bounds: &BoundingBox) -> bool {
        bounds.min[1] > LOWEST && !self.pieces.iter().any(|p| p.bounds.intersects(bounds))
    }

    /// What the constructor of a piece draws.
    fn draw(&mut self, kind: Kind, tall: bool) -> Room {
        if kind == Kind::PortalRoom {
            return Room::PortalRoom { spawner: false };
        }
        let random = &mut *self.random;
        let door = match random.next_int_bounded(5) {
            2 => Door::Wood,
            3 => Door::Grates,
            4 => Door::Iron,
            _ => Door::Opening,
        };
        match kind {
            Kind::Straight => {
                let left = random.next_int_bounded(2) == 0;
                let right = random.next_int_bounded(2) == 0;
                Room::Straight { door, left, right }
            }
            Kind::PrisonHall => Room::PrisonHall { door },
            Kind::LeftTurn => Room::LeftTurn { door },
            Kind::RightTurn => Room::RightTurn { door },
            Kind::Crossing => Room::Crossing {
                door,
                kind: random.next_int_bounded(5) as u8,
            },
            Kind::StraightStairs => Room::StraightStairs { door },
            Kind::Stairs => Room::Stairs {
                door,
                source: false,
            },
            Kind::FiveCrossing => {
                let left_low = random.next_bool();
                let left_high = random.next_bool();
                let right_low = random.next_bool();
                let right_high = random.next_int_bounded(3) > 0;
                Room::FiveCrossing {
                    door,
                    left_low,
                    left_high,
                    right_low,
                    right_high,
                }
            }
            Kind::ChestCorridor => Room::ChestCorridor { door, chest: false },
            Kind::Library => Room::Library { door, tall },
            Kind::PortalRoom => Room::PortalRoom { spawner: false },
        }
    }

    /// The dead end of a way which leads into another piece on the same floor.
    fn filler(&self, foot: [i32; 3], towards: Facing) -> Option<(Room, BoundingBox)> {
        let long = |depth| oriented(foot, [-1, -1], [5, 5, depth], towards);
        let full = long(4);
        let hit = self.pieces.iter().find(|p| p.bounds.intersects(&full))?;
        if hit.bounds.min[1] != full.min[1] {
            return None;
        }
        let clear = [2, 1]
            .into_iter()
            .find(|&d| !hit.bounds.intersects(&long(d)))?;
        // One block into what it ran into.
        let steps = clear + 1;
        let bounds = long(steps);
        (bounds.min[1] > 1).then_some((Room::Filler { steps }, bounds))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `isOkBox`: a piece starts above 10.
    #[test]
    fn a_piece_starts_no_lower_than_eleven() {
        let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
        let builder = Builder {
            random: &mut random,
            pieces: Vec::new(),
            pending: Vec::new(),
            left: Vec::new(),
            made: [0; WEIGHTS.len()],
            previous: None,
            imposed: None,
        };
        let at = |y| BoundingBox {
            min: [0, y, 0],
            max: [4, y + 4, 4],
        };
        assert!(builder.fits(&at(11)));
        assert!(!builder.fits(&at(10)));
    }
}
