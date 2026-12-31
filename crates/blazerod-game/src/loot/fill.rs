//! `LootTable.fill`: the stacks of a table spread over the empty slots of a container.

use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::{Context, Drop, LootTables, RandomSequences, Refusal, Table};

/// `Mth.nextInt`: nothing is drawn for a range of one value.
pub(super) fn int_between(random: &mut dyn RandomSource, min: i32, max: i32) -> i32 {
    match min < max {
        true => random.next_int_bounded(max - min + 1) + min,
        false => min,
    }
}

/// `Util.shuffle`.
fn shuffle<T>(list: &mut [T], random: &mut dyn RandomSource) {
    for size in (2..=list.len()).rev() {
        let other = random.next_int_bounded(size as i32) as usize;
        list.swap(size - 1, other);
    }
}

/// While slots are left over, a stack of several is cut in two, its parts may be cut again
/// (`LootTable.shuffleAndSplitItems`), then all are shuffled.
fn spread(mut stacks: Vec<Drop>, slots: usize, random: &mut dyn RandomSource) -> Vec<Drop> {
    let mut several: Vec<Drop> = stacks.extract_if(.., |stack| stack.count > 1).collect();
    while slots > stacks.len() + several.len() && !several.is_empty() {
        let mut stack = several.remove(int_between(random, 0, several.len() as i32 - 1) as usize);
        let cut = int_between(random, 1, stack.count / 2);
        stack.count -= cut;
        let other = Drop {
            count: cut,
            ..stack.clone()
        };
        for part in [stack, other] {
            if part.count > 1 && random.next_bool() {
                several.push(part);
            } else {
                stacks.push(part);
            }
        }
    }
    stacks.append(&mut several);
    shuffle(&mut stacks, random);
    stacks
}

impl Table {
    /// The stacks of one draw, each with the slot it goes to among `empty`, which are the
    /// empty slots of the container from the first to the last. What finds no slot is left
    /// out.
    pub fn fill(
        &self,
        context: &Context,
        mut empty: Vec<usize>,
        random: &mut dyn RandomSource,
    ) -> Vec<(usize, Drop)> {
        let stacks = self.roll(context, random);
        shuffle(&mut empty, random);
        let stacks = spread(stacks, empty.len(), random);
        empty.into_iter().rev().zip(stacks).collect()
    }
}

impl LootTables {
    /// One draw of the table `name`, with the generators of [`Self::chest_loot`].
    ///
    /// # Errors
    ///
    /// The table is not handled: nothing is drawn.
    pub fn draw(
        &self,
        name: &str,
        seed: i64,
        context: &Context,
        sequences: &mut RandomSequences,
        world_seed: i64,
        level_random: &mut dyn RandomSource,
    ) -> Result<Vec<Drop>, Refusal> {
        let table = self
            .get(name)
            .map_err(|reason| Refusal::Table(reason.unwrap_or("unknown").to_owned()))?;
        Ok(match (seed, table.sequence()) {
            (0, Some(sequence)) => table.roll(context, sequences.get(sequence, world_seed)),
            (0, None) => table.roll(context, level_random),
            _ => table.roll(context, &mut LegacyRandom::new(seed)),
        })
    }

    /// What the table `name` puts in a container (`RandomizableContainer.unpackLootTable`).
    /// The draws are those of `seed`; without one (0), those of the sequence of the table,
    /// or of `level_random` if it has none.
    ///
    /// # Errors
    ///
    /// The table is not handled: nothing is drawn.
    #[expect(clippy::too_many_arguments, reason = "the generators vanilla may use")]
    pub fn chest_loot(
        &self,
        name: &str,
        seed: i64,
        context: &Context,
        empty: Vec<usize>,
        sequences: &mut RandomSequences,
        world_seed: i64,
        level_random: &mut dyn RandomSource,
    ) -> Result<Vec<(usize, Drop)>, Refusal> {
        let table = self
            .get(name)
            .map_err(|reason| Refusal::Table(reason.unwrap_or("unknown").to_owned()))?;
        Ok(match (seed, table.sequence()) {
            (0, Some(sequence)) => table.fill(context, empty, sequences.get(sequence, world_seed)),
            (0, None) => table.fill(context, empty, level_random),
            _ => table.fill(context, empty, &mut LegacyRandom::new(seed)),
        })
    }
}
