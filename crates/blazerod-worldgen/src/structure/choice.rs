//! `StructureSet.tryGenerateStartInChunk`: which structure of a set starts in a chunk
//! the placement chose. Whether one can start is asked of the caller, one at a time.

use super::{Entry, StructureSet};
use crate::random::{LegacyRandom, Random, RandomSource, WorldgenRandom};

/// What became of one structure asked to start.
#[derive(Debug)]
pub enum Attempt<T> {
    /// It starts, as `T`.
    Start(T),
    /// It cannot here: vanilla draws another of the set.
    Cannot,
    /// Its type is not written: whether it can is not known.
    Unwritten,
}

/// What a set gives for one chunk.
#[derive(Debug, PartialEq, Eq)]
pub enum Chosen<T> {
    /// The structure, as an index in [`super::Structures::structures`], and its start.
    Start(usize, T),
    /// No structure of the set can start.
    Nothing,
    /// The answer depends on this structure, whose type is not written.
    Unwritten(usize),
}

impl StructureSet {
    /// Draws the structures by weight, without putting back, until `attempt` starts
    /// one. A set of one structure draws nothing.
    pub fn choose<T>(
        &self,
        seed: i64,
        chunk: [i32; 2],
        mut attempt: impl FnMut(usize) -> Attempt<T>,
    ) -> Chosen<T> {
        let mut left: Vec<Entry> = self.entries.clone();
        let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
        random.set_large_feature_seed(seed, chunk[0], chunk[1]);
        while !left.is_empty() {
            // With one left there is nothing to draw, and nothing is drawn after it.
            let index = if left.len() > 1 {
                drawn(&left, &mut random)
            } else {
                0
            };
            let structure = left.remove(index).structure;
            match attempt(structure) {
                Attempt::Start(start) => return Chosen::Start(structure, start),
                Attempt::Unwritten => return Chosen::Unwritten(structure),
                Attempt::Cannot => {}
            }
        }
        Chosen::Nothing
    }
}

/// The index of one of `entries`, which is not empty, drawn by weight.
fn drawn(entries: &[Entry], random: &mut impl RandomSource) -> usize {
    // At most `i32::MAX`, as checked at load.
    let total = entries.iter().map(|entry| entry.weight).sum();
    let mut under = random.next_int_bounded(total);
    let index = entries.iter().position(|entry| {
        under -= entry.weight;
        under < 0
    });
    // The draw is below the sum of the weights, so one is found.
    index.unwrap_or(entries.len() - 1)
}
