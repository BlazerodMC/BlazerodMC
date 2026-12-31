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
use crate::entities::{PistonReaction, section};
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

// What a moving block does to an entity is a matter of one axis, that of its motion: each box is
// a span along it, from its back face to its front one, counted the way the block goes. A front
// face which passes through an entity during the stroke leaves it ahead of where it ends, and the
// foremost of those faces says how far.

fn axis(towards: Direction) -> usize {
    towards
        .from([0, 0, 0])
        .iter()
        .position(|&s| s != 0)
        .unwrap_or(0)
}

/// The back and front faces of `bounds` for something which goes `towards`.
fn span(bounds: Bounds, towards: Direction) -> (f64, f64) {
    let a = axis(towards);
    if towards.from([0, 0, 0])[a] > 0 {
        (bounds.min[a], bounds.max[a])
    } else {
        (-bounds.max[a], -bounds.min[a])
    }
}

fn overlap(a: Bounds, b: Bounds, i: usize) -> bool {
    a.min[i] < b.max[i] && a.max[i] > b.min[i]
}

fn meet(a: Bounds, b: Bounds) -> bool {
    (0..3).all(|i| overlap(a, b, i))
}

/// How far `entity` has to go `towards` to be ahead of the front faces of `boxes` which pass
/// through it in this stroke; 0 if none does.
fn way_out(boxes: &[Bounds], towards: Direction, entity: Bounds) -> f64 {
    let along = axis(towards);
    let (back, front) = span(entity, towards);
    let abreast = |b: &&Bounds| (0..3).all(|i| i == along || overlap(**b, entity, i));
    let faces = boxes.iter().filter(abreast).map(|&b| span(b, towards).1);
    faces
        .filter(|&face| back < face + STROKE && front > face)
        .map(|face| face + STROKE - back)
        .fold(0.0, f64::max)
}

/// `bounds` with all that it goes through in a stroke `towards`.
fn stretched(mut bounds: Bounds, towards: Direction) -> Bounds {
    let a = axis(towards);
    if towards.from([0, 0, 0])[a] > 0 {
        bounds.max[a] += STROKE;
    } else {
        bounds.min[a] -= STROKE;
    }
    bounds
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
                self.chunks.step_piston(pos);
            }
        }
    }

    /// The entities which the moving block at `pos` meets in this stroke are put ahead of it.
    fn push_entities(&mut self, pos: [i32; 3], moving: &Moving, shoved: &mut Shoved) {
        let shape = pushing(moving).collision_shape();
        if shape.is_empty() {
            return;
        }
        let towards = moving.towards();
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
        let reach = stretched(whole, towards);
        // An entity is in the section of its feet, and none is more than 2 wide or tall.
        let low = section(reach.min.map(|c| c - 2.0));
        let high = section(reach.max.map(|c| c + 2.0));
        let mut found = Vec::new();
        self.entities.store.find(
            low,
            high,
            None,
            |_, entity| {
                !entity.removed()
                    && entity.piston_reaction() == PistonReaction::Push
                    // A frame is thinner than its body says.
                    && match entity {
                        crate::entities::Entity::Frame(frame) => {
                            meet(crate::hanging::frame_box(frame.block, frame.facing), reach)
                        }
                        _ => meet(entity.body().bounds(), reach),
                    }
            },
            &mut found,
        );
        let home = Bounds {
            min: pos.map(f64::from),
            max: pos.map(|c| f64::from(c) + 1.0),
        };
        let mut hung = Vec::new();
        for at in found {
            let entry = self.entities.store.entry_mut(at);
            let id = entry.entity.id();
            // `BlockAttachedEntity.move`: what hangs does not move, it comes down.
            if let crate::entities::Entity::Frame(frame) = &entry.entity {
                if !frame.fixed {
                    hung.push(id);
                }
                continue;
            }
            let body = entry.entity.body_mut();
            if moving.carried.block() == Block::SLIME_BLOCK {
                for a in 0..3 {
                    if way[a] != 0 {
                        body.velocity[a] = f64::from(towards.from([0, 0, 0])[a]);
                    }
                }
            }
            let far = way_out(&boxes, towards, body.bounds());
            if far <= 0.0 {
                continue;
            }
            let view = View::new(&self.chunks).noclip(towards);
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
                // Only one which does not stick out past the other side of the cell.
                let back = towards.opposite();
                let (rear, _) = span(body.bounds(), back);
                let (near, far_side) = span(home, back);
                if near - rear < PAST {
                    shove(body, back, (far_side - rear + PAST).min(STROKE) + PAST);
                }
            }
            let tickets = &self.tickets;
            let chunks = &self.chunks;
            self.entities
                .store
                .reindex(at, &|chunk| super::entities::listed(chunks, tickets, chunk));
        }
        // After the walk: taking one out moves the others in the list.
        for id in hung {
            if self.break_frame(id, false) {
                self.remove_entities(&[id]);
            }
        }
    }
}

#[cfg(test)]
mod tests;
