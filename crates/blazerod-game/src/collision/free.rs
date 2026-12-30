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
