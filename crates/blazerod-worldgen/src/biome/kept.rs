//! The climate at the corner of the chunks where carvers start, kept between chunks:
//! each chunk asks that of the 17 x 17 around it, most of them asked by its neighbours.

use std::sync::{Mutex, MutexGuard, PoisonError};

use super::Target;

/// Chunks along each side of the square of slots.
const SIDE: usize = 256;

/// What is computed once for a chunk: a pure function of its position.
#[derive(Clone, Copy, Debug)]
pub(super) struct Climate {
    pub target: Target,
    /// The entry of the parameter list closest to `target`, if it is alone to be so.
    pub only: Option<u32>,
}

/// The chunk whose climate a slot holds, and that climate.
type Slot = Option<([i32; 2], Climate)>;

/// The climates of one terrain and one biome source, shared by the threads which carve.
///
/// It holds at most `SIDE * SIDE` = 65,536 chunks, about 4 MB: the slot of a chunk is
/// given by the low bits of its position, and a chunk 256 further takes its place.
#[derive(Default)]
pub struct SourceClimates(Mutex<Vec<Slot>>);

impl std::fmt::Debug for SourceClimates {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SourceClimates").finish_non_exhaustive()
    }
}

fn slot([x, z]: [i32; 2]) -> usize {
    (x as usize % SIDE) * SIDE + z as usize % SIDE
}

impl SourceClimates {
    fn slots(&self) -> MutexGuard<'_, Vec<Slot>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The climate of each of `chunks`, `make` giving those not held.
    pub(super) fn climates(
        &self,
        chunks: &[[i32; 2]],
        mut make: impl FnMut([i32; 2]) -> Climate,
    ) -> Vec<Climate> {
        let found: Vec<Option<Climate>> = {
            let slots = self.slots();
            let held = |&chunk: &[i32; 2]| match slots.get(slot(chunk)) {
                Some(&Some((held, climate))) if held == chunk => Some(climate),
                _ => None,
            };
            chunks.iter().map(held).collect()
        };
        // Outside the lock: two threads may compute the same, to the same value.
        let mut made = Vec::new();
        let climates: Vec<Climate> = chunks
            .iter()
            .zip(found)
            .map(|(&chunk, found)| {
                found.unwrap_or_else(|| {
                    let climate = make(chunk);
                    made.push((chunk, climate));
                    climate
                })
            })
            .collect();
        if !made.is_empty() {
            let mut slots = self.slots();
            slots.resize(SIDE * SIDE, None);
            for (chunk, climate) in made {
                slots[slot(chunk)] = Some((chunk, climate));
            }
        }
        climates
    }
}
