//! Arrows which press wooden buttons (`ButtonBlock.entityInside`, `checkPressed`).

use blazerod_data::{Block, BlockState};

use super::Game;
use super::entities::ticks;
use super::place::BLOCKS_SOURCE;
use super::plates::cells;
use crate::block::{self, has_tag};
use crate::collision::{BlockView, Bounds};
use crate::entities::Entity;

/// Whether arrows press the block: the buttons of wood.
pub(super) fn answers_arrows(block: Block) -> bool {
    has_tag(block, "minecraft:wooden_buttons")
}

/// Whether `body` reaches into the outline of the button `state` at `pos`.
fn touches(body: &Bounds, state: BlockState, pos: [i32; 3]) -> bool {
    // A box is its lowest corner then its highest.
    state.outline_shape().iter().any(|shape| {
        (0..3).all(|i| {
            let at = f64::from(pos[i]);
            body.max[i] > at + shape[i] && body.min[i] < at + shape[i + 3]
        })
    })
}

impl Game {
    /// The arrows which have come to a button that is up press it.
    pub(super) fn press_buttons(&mut self) {
        if self.arrows().is_empty() {
            return;
        }
        let mut reached = Vec::new();
        for entry in self.entities.store.live() {
            let Entity::Arrow(arrow) = &entry.entity else {
                continue;
            };
            // A trident on its way back touches no block (`noPhysics`), though one which is
            // in a button at its tick holds it.
            if arrow.returning {
                continue;
            }
            let chunk = [0, 2].map(|i| (arrow.position[i].floor() as i32) >> 4);
            if !ticks(&self.chunks, &self.tickets, chunk) {
                continue;
            }
            let body = arrow.bounds();
            for pos @ [x, y, z] in cells(&body) {
                let state = self.chunks.block_state(x, y, z);
                if state.is_some_and(|state| {
                    answers_arrows(state.block()) && touches(&body, state, pos)
                }) {
                    reached.push(pos);
                }
            }
        }
        for pos @ [x, y, z] in reached {
            let Some(state) = self.chunks.block_state(x, y, z) else {
                continue;
            };
            // Nothing for one which is down already, by this arrow or another.
            if let Some(used) = block::used(state, 0.0) {
                self.chunks.write_used(pos, &used);
                let at = pos.map(|c| f64::from(c) + 0.5);
                self.play_sound(None, at, used.sound, BLOCKS_SOURCE, 1.0, 1.0);
            }
        }
    }

    /// Whether an arrow holds down the button `state` at `pos`, at its scheduled tick.
    pub(super) fn held_by_arrow(&self, pos @ [x, _, z]: [i32; 3], state: BlockState) -> bool {
        // An arrow is half a block wide: its chunk may be the one beside.
        let columns = |at: i32| (at - 1) >> 4..=(at + 1) >> 4;
        columns(x).any(|column_x| {
            columns(z).any(|column_z| {
                let there = self.entities.store.in_chunk([column_x, column_z]);
                there.into_iter().any(|at| {
                    matches!(&self.entities.store.entry(at).entity, Entity::Arrow(arrow)
                        if touches(&arrow.bounds(), state, pos))
                })
            })
        })
    }
}

#[cfg(test)]
mod tests;
