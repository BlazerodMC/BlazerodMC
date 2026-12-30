//! The tick of the moving pistons and what stands in their way
//! (`PistonMovingBlockEntity.moveCollidedEntities`). Players move themselves: their client runs
//! the same pistons.

use std::collections::HashMap;

use blazerod_data::{Block, BlockState, properties};
use blazerod_world::ChunkPos;

use super::Game;
use super::movement::View;
use crate::block::{Direction, piston};
use crate::chunk_levels::BLOCK_TICKING_LEVEL;
use crate::collision::Bounds;
use crate::entities::section;
use crate::loaded_chunks::Moving;

/// How far a moving block goes in a tick.
const STROKE: f64 = 0.5;
/// How much further than its way an entity is put (`PUSH_OFFSET`).
const PAST: f64 = 0.01;
/// How far pistons move an entity along an axis in one tick at most (`limitPistonMovement`).
const LIMIT: f64 = 0.51;

/// What each entity has been moved by along each axis in this tick.
type Shoved = HashMap<i32, [f64; 3]>;

/// The box of what a moving block pushes with: the head for a piston which draws itself in.
fn pushing(moving: &Moving) -> BlockState {
    let carried = moving.carried;
    if moving.extending || !moving.source || !piston::is_piston(carried) {
        return carried;
    }
    let sticky = carried.block() == Block::STICKY_PISTON;
    let head = piston::turned(Block::PISTON_HEAD, moving.facing, sticky);
    let short = moving.progress > 0.25;
    head.set(properties::SHORT, short).unwrap_or(head)
}

fn meet(a: Bounds, b: Bounds) -> bool {
    (0..3).all(|i| a.min[i] < b.max[i] && a.max[i] > b.min[i])
}

/// `PistonMath.getMovementArea`: what the face of `bounds` turned `towards` passes through.
fn swept(mut bounds: Bounds, towards: Direction) -> Bounds {
    let step = towards.from([0, 0, 0]);
    for a in 0..3 {
        if step[a] > 0 {
            bounds.min[a] = bounds.max[a];
            bounds.max[a] += STROKE;
        } else if step[a] < 0 {
            bounds.max[a] = bounds.min[a];
            bounds.min[a] -= STROKE;
        }
    }
    bounds
}

/// How far `entity` must go `towards` to be clear of `area` (`getMovement`).
fn clear_of(area: Bounds, towards: Direction, entity: Bounds) -> f64 {
    let step = towards.from([0, 0, 0]);
    let axis = step.iter().position(|&s| s != 0).unwrap_or(0);
    if step[axis] > 0 {
        area.max[axis] - entity.min[axis]
    } else {
        entity.max[axis] - area.min[axis]
    }
}

impl Game {
    pub(super) fn tick_pistons(&mut self) {
        let mut shoved = Shoved::new();
        for (turn, pos) in self.chunks.piston_order() {
            let at = ChunkPos {
                x: pos[0] >> 4,
                z: pos[2] >> 4,
            };
            let levels = self.tickets.levels(at);
            if levels.loading > BLOCK_TICKING_LEVEL || levels.simulation > BLOCK_TICKING_LEVEL {
                continue;
            }
            if let Some(moving) = self.chunks.tick_piston(turn, pos) {
                self.push_entities(pos, &moving, &mut shoved);
            }
        }
    }

    /// The entities which the moving block at `pos` meets in this stroke are put ahead of it.
    fn push_entities(&mut self, pos: [i32; 3], moving: &Moving, shoved: &mut Shoved) {
        let shape = pushing(moving).collision_shape();
        if shape.is_empty() {
            return;
        }
        let towards = if moving.extending {
            moving.facing
        } else {
            moving.facing.opposite()
        };
        let behind = if moving.extending {
            f64::from(moving.progress) - 1.0
        } else {
            1.0 - f64::from(moving.progress)
        };
        let way = moving.facing.from([0, 0, 0]);
        let corner: [f64; 3] =
            std::array::from_fn(|a| f64::from(pos[a]) + behind * f64::from(way[a]));
        let boxes: Vec<Bounds> = shape
            .iter()
            .map(|b| Bounds {
                min: std::array::from_fn(|a| corner[a] + b[a]),
                max: std::array::from_fn(|a| corner[a] + b[a + 3]),
            })
            .collect();
        let whole = boxes.iter().skip(1).fold(boxes[0], |all, b| Bounds {
            min: std::array::from_fn(|a| all.min[a].min(b.min[a])),
            max: std::array::from_fn(|a| all.max[a].max(b.max[a])),
        });
        let front = swept(whole, towards);
        let reach = Bounds {
            min: std::array::from_fn(|a| whole.min[a].min(front.min[a])),
            max: std::array::from_fn(|a| whole.max[a].max(front.max[a])),
        };
        // An entity is in the section of its feet, and none is more than 2 wide or tall.
        let low = section(reach.min.map(|c| c - 2.0));
        let high = section(reach.max.map(|c| c + 2.0));
        let mut found = Vec::new();
        self.entities.store.find(
            low,
            high,
            None,
            |_, entity| !entity.removed() && meet(entity.body().bounds(), reach),
            &mut found,
        );
        let edges = self.border.edges();
        let home = Bounds {
            min: pos.map(f64::from),
            max: pos.map(|c| f64::from(c) + 1.0),
        };
        for at in found {
            let entry = self.entities.store.entry_mut(at);
            let id = entry.entity.id();
            let body = entry.entity.body_mut();
            if moving.carried.block() == Block::SLIME_BLOCK {
                for a in 0..3 {
                    if way[a] != 0 {
                        body.velocity[a] = f64::from(towards.from([0, 0, 0])[a]);
                    }
                }
            }
            let bounds = body.bounds();
            let far = boxes
                .iter()
                .map(|&b| swept(b, towards))
                .filter(|&area| meet(area, bounds))
                .map(|area| clear_of(area, towards, bounds))
                .fold(0.0, f64::max);
            if far <= 0.0 {
                continue;
            }
            let view = View::new(&self.chunks).bordered(edges);
            let collider = &mut self.collider;
            let mut shove = |body: &mut crate::body::Body, towards: Direction, far: f64| {
                let step = towards.from([0, 0, 0]);
                let had = shoved.entry(id).or_default();
                let by = std::array::from_fn(|a| {
                    let asked = far * f64::from(step[a]);
                    let new = (had[a] + asked).clamp(-LIMIT, LIMIT);
                    let allowed = new - had[a];
                    had[a] = new;
                    allowed
                });
                body.shove(&view, collider, by);
            };
            shove(body, towards, far.min(STROKE) + PAST);
            // A head drawn in does not leave an entity inside the piston (`fixEntityWithinPistonBase`).
            if !moving.extending && moving.source && meet(body.bounds(), home) {
                let back = towards.opposite();
                let bounds = body.bounds();
                let inside = Bounds {
                    min: std::array::from_fn(|a| bounds.min[a].max(home.min[a])),
                    max: std::array::from_fn(|a| bounds.max[a].min(home.max[a])),
                };
                let out = clear_of(home, back, bounds) + PAST;
                if (out - (clear_of(home, back, inside) + PAST)).abs() < PAST {
                    shove(body, back, out.min(STROKE) + PAST);
                }
            }
            let tickets = &self.tickets;
            let chunks = &self.chunks;
            self.entities
                .store
                .reindex(at, &|chunk| super::entities::ticks(chunks, tickets, chunk));
        }
    }
}

#[cfg(test)]
mod tests;
