//! The free place nearest to a point for a box which has grown (`CollisionGetter.findFreePosition`).

use super::shape::{Region, gather};
use super::{BlockView, Bounds, Collider, EPSILON, Mover};

/// Past this many pieces the search gives up: a bound of ours.
const PIECES: usize = 4096;

impl Collider {
    /// The centre nearest to `center`, at most half of `room` from it on each axis, where a box
    /// of `size` overlaps no block.
    pub(crate) fn free_position(
        &mut self,
        view: &impl BlockView,
        mover: Mover,
        center: [f64; 3],
        room: [f64; 3],
        size: [f64; 3],
    ) -> Option<[f64; 3]> {
        let allowed = Bounds {
            min: [0, 1, 2].map(|a| center[a] - room[a] / 2.0),
            max: [0, 1, 2].map(|a| center[a] + room[a] / 2.0),
        };
        let search = Bounds {
            min: [0, 1, 2].map(|a| allowed.min[a] - size[a]),
            max: [0, 1, 2].map(|a| allowed.max[a] + size[a]),
        };
        gather(view, Some(mover), Region::new(search), &mut self.solids);
        let inside = |[x, z]: [f64; 2]| {
            view.border().is_none_or(|[west, north, east, south]| {
                x >= west && x < east && z >= north && z < south
            })
        };
        // What is left of the room once each block, widened by half the box, is taken from it.
        let mut pieces = vec![allowed];
        for solid in &self.solids {
            for block in solid.world_boxes() {
                if !inside([block.min[0], block.min[2]]) || !inside([block.max[0], block.max[2]]) {
                    continue;
                }
                let taken = Bounds {
                    min: [0, 1, 2].map(|a| block.min[a] - size[a] / 2.0),
                    max: [0, 1, 2].map(|a| block.max[a] + size[a] / 2.0),
                };
                pieces = without(pieces, taken);
                if pieces.len() > PIECES {
                    return None;
                }
            }
        }
        let nearest =
            |piece: &Bounds| [0, 1, 2].map(|a| center[a].clamp(piece.min[a], piece.max[a]));
        let away = |point: &[f64; 3]| (0..3).map(|a| (point[a] - center[a]).powi(2)).sum::<f64>();
        pieces
            .iter()
            .map(nearest)
            .min_by(|a, b| away(a).total_cmp(&away(b)))
    }
}

/// The parts of `pieces` outside `taken`, none thinner than 1e-7.
fn without(pieces: Vec<Bounds>, taken: Bounds) -> Vec<Bounds> {
    let mut left = Vec::with_capacity(pieces.len());
    for mut piece in pieces {
        let apart = (0..3).any(|a| {
            taken.min[a] >= piece.max[a] - EPSILON || taken.max[a] <= piece.min[a] + EPSILON
        });
        if apart {
            left.push(piece);
            continue;
        }
        for a in 0..3 {
            if piece.min[a] < taken.min[a] - EPSILON {
                let mut below = piece;
                below.max[a] = taken.min[a];
                left.push(below);
                piece.min[a] = taken.min[a];
            }
            if piece.max[a] > taken.max[a] + EPSILON {
                let mut above = piece;
                above.min[a] = taken.max[a];
                left.push(above);
                piece.max[a] = taken.max[a];
            }
        }
    }
    left
}

#[cfg(test)]
mod tests {
    use blazerod_data::{Block, BlockState};

    use super::*;

    /// Stone at each cell of `stone`, and a world border.
    struct World {
        stone: Vec<[i32; 3]>,
        border: Option<[f64; 4]>,
    }

    impl BlockView for World {
        fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
            let stone = self.stone.contains(&[x, y, z]);
            let block = if stone { Block::STONE } else { Block::AIR };
            Some(block.default_state())
        }

        fn border(&self) -> Option<[f64; 4]> {
            self.border
        }
    }

    fn free(world: &World, center: [f64; 3], room: f64) -> Option<[f64; 3]> {
        Collider::default().free_position(world, Mover::default(), center, [room; 3], [1.0; 3])
    }

    #[test]
    fn the_nearest_of_the_places_left_is_taken() {
        let mut world = World {
            stone: vec![[1, 0, 0]],
            border: None,
        };
        // Free air: where it asks.
        assert_eq!(free(&world, [5.0, 0.5, 0.5], 1.0), Some([5.0, 0.5, 0.5]));
        // Beside the block, which is nearer to one side.
        assert_eq!(free(&world, [0.75, 0.5, 0.5], 1.0), Some([0.5, 0.5, 0.5]));
        assert_eq!(free(&world, [2.25, 0.5, 0.5], 1.0), Some([2.5, 0.5, 0.5]));
        // Too little room to get clear of it.
        assert_eq!(free(&world, [1.5, 0.5, 0.5], 1.0), None);
        // A block outside the border is in nobody's way.
        world.border = Some([-8.0, -8.0, 1.5, 8.0]);
        assert_eq!(free(&world, [0.75, 0.5, 0.5], 1.0), Some([0.75, 0.5, 0.5]));
    }

    #[test]
    fn of_two_places_at_different_distances_the_nearer_is_taken() {
        // A block in the middle of the room: what is left is on both sides of it.
        let world = World {
            stone: vec![[1, 0, 0]],
            border: None,
        };
        assert_eq!(free(&world, [1.25, 0.5, 0.5], 3.0), Some([0.5, 0.5, 0.5]));
        assert_eq!(free(&world, [1.75, 0.5, 0.5], 3.0), Some([2.5, 0.5, 0.5]));
    }

    #[test]
    fn a_gap_thinner_than_the_margin_is_no_place() {
        let taken = |max: f64| Bounds {
            min: [0.0; 3],
            max: [max, 1.0, 1.0],
        };
        // What is left beside it is 5e-8 wide, then 5e-7.
        let room = |width: f64| vec![taken(1.0 + width)];
        assert_eq!(without(room(5.0e-8), taken(1.0)).len(), 0);
        assert_eq!(without(room(5.0e-7), taken(1.0)).len(), 1);
        // One which reaches in by less than the margin takes nothing away.
        let mut beside = taken(2.0);
        beside.min[0] = 1.0 - 5.0e-8;
        let left = without(vec![taken(1.0)], beside);
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].max[0], 1.0);
    }
}
