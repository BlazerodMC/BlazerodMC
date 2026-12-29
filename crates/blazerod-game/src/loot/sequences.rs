//! `RandomSequences`: the named generators that loot tables draw from, saved with the world in
//! `data/minecraft/random_sequences.dat`. Each starts from the world seed and its name, then
//! goes on from where it was saved.

use crate::player::codec_int;
use std::collections::BTreeMap;

use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::Identifier;
use blazerod_worldgen::random::{RandomSource, XoroshiroRandom};

/// The saved data of a world. The server owns one and writes it when [`Self::dirty`].
#[derive(Debug, Clone)]
pub struct RandomSequences {
    salt: i32,
    include_world_seed: bool,
    include_sequence_id: bool,
    sequences: BTreeMap<String, XoroshiroRandom>,
    /// A generator was drawn from since the last [`Self::save`].
    dirty: bool,
}

impl Default for RandomSequences {
    fn default() -> Self {
        Self {
            salt: 0,
            include_world_seed: true,
            include_sequence_id: true,
            sequences: BTreeMap::new(),
            dirty: false,
        }
    }
}

impl RandomSequences {
    /// `RandomSequences.get`: the sequence `name`, a full name, created at its first use.
    pub fn get(&mut self, name: &str, world_seed: i64) -> &mut XoroshiroRandom {
        self.dirty = true;
        self.created(name, world_seed)
    }

    /// The same without saying that it was drawn from, which is for the caller to do.
    fn created(&mut self, name: &str, world_seed: i64) -> &mut XoroshiroRandom {
        let fresh = self.fresh(name, world_seed, self.defaults());
        self.sequences.entry(name.to_owned()).or_insert(fresh)
    }

    /// What a new sequence starts from: the salt, and whether the seed of the world and the
    /// name of the sequence count.
    fn defaults(&self) -> (i32, bool, bool) {
        (self.salt, self.include_world_seed, self.include_sequence_id)
    }

    fn fresh(
        &self,
        name: &str,
        world_seed: i64,
        (salt, with_seed, with_name): (i32, bool, bool),
    ) -> XoroshiroRandom {
        let seed = if with_seed { world_seed } else { 0 } ^ i64::from(salt);
        XoroshiroRandom::sequence(seed, with_name.then_some(name))
    }

    /// `/random value` and `roll`: an integer under `bound` from the sequence `name`. Without
    /// a bound nothing is drawn, but the sequence is created all the same.
    pub(crate) fn draw(&mut self, name: &str, world_seed: i64, bound: Option<i32>) -> Option<i32> {
        let sequence = self.created(name, world_seed);
        let drawn = bound.map(|bound| sequence.next_int_bounded(bound));
        self.dirty |= drawn.is_some();
        drawn
    }

    /// `reset` of one sequence, from `seeding` (salt, world seed, name) or the defaults. As in
    /// vanilla, neither this nor what follows makes the data to be saved: the next draw does.
    pub(crate) fn reset(
        &mut self,
        name: &str,
        world_seed: i64,
        seeding: Option<(i32, bool, bool)>,
    ) {
        let seeding = seeding.unwrap_or_else(|| self.defaults());
        let fresh = self.fresh(name, world_seed, seeding);
        self.sequences.insert(name.to_owned(), fresh);
    }

    /// `setSeedDefaults`.
    pub(crate) fn set_defaults(&mut self, (salt, with_seed, with_name): (i32, bool, bool)) {
        self.salt = salt;
        self.include_world_seed = with_seed;
        self.include_sequence_id = with_name;
    }

    /// Forgets every sequence, and returns how many there were.
    pub(crate) fn clear(&mut self) -> usize {
        std::mem::take(&mut self.sequences).len()
    }

    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        self.sequences.keys().map(String::as_str)
    }

    #[must_use]
    pub fn dirty(&self) -> bool {
        self.dirty
    }

    /// The `data` tag of the saved data. `None` if anything is not as vanilla writes it: vanilla
    /// then starts again from empty data.
    #[must_use]
    pub fn load(data: &Tag) -> Option<Self> {
        let Tag::Compound(data) = data else {
            return None;
        };
        let flag = |key| match data.get(key) {
            None => Some(true),
            // `Codec.BOOL` and `Codec.INT` take any number.
            Some(value) => codec_int(value).map(|value| value as u8 != 0),
        };
        let (Some(salt), Some(Tag::Compound(saved))) =
            (data.get("salt").and_then(codec_int), data.get("sequences"))
        else {
            return None;
        };
        let mut sequences = BTreeMap::new();
        for (name, sequence) in saved.iter() {
            let name = Identifier::parse(&name.to_string_lossy()).ok()?;
            let Tag::Compound(sequence) = sequence else {
                return None;
            };
            let Some(Tag::LongArray(words)) = sequence.get("source") else {
                return None;
            };
            let [low, high] = words[..] else {
                return None;
            };
            let source = XoroshiroRandom::from_state(low as u64, high as u64);
            sequences.insert(name.as_str().to_owned(), source);
        }
        Some(Self {
            salt,
            include_world_seed: flag("include_world_seed")?,
            include_sequence_id: flag("include_sequence_id")?,
            sequences,
            dirty: false,
        })
    }

    /// The `data` tag to write.
    pub fn save(&mut self) -> Tag {
        self.dirty = false;
        let mut sequences = Compound::new();
        for (name, source) in &self.sequences {
            let (low, high) = source.state();
            let mut sequence = Compound::new();
            sequence.insert("source", Tag::LongArray(vec![low as i64, high as i64]));
            sequences.insert(name.as_str(), Tag::Compound(sequence));
        }
        let mut data = Compound::new();
        data.insert("salt", Tag::Int(self.salt));
        data.insert(
            "include_world_seed",
            Tag::Byte(self.include_world_seed.into()),
        );
        data.insert(
            "include_sequence_id",
            Tag::Byte(self.include_sequence_id.into()),
        );
        data.insert("sequences", Tag::Compound(sequences));
        Tag::Compound(data)
    }
}
