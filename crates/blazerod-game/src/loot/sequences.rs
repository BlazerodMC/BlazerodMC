//! `RandomSequences`: the named generators that loot tables draw from, saved with the world in
//! `data/minecraft/random_sequences.dat`. Each starts from the world seed and its name, then
//! goes on from where it was saved.

use crate::player::codec_int;
use std::collections::BTreeMap;

use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::Identifier;
use blazerod_worldgen::random::XoroshiroRandom;

/// The saved data of a world. The server owns one and writes it when [`Self::dirty`].
#[derive(Debug, Clone)]
pub struct RandomSequences {
    salt: i32,
    include_world_seed: bool,
    include_sequence_id: bool,
    sequences: BTreeMap<String, XoroshiroRandom>,
    /// A generator was handed out since the last [`Self::save`].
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
        let seed = if self.include_world_seed {
            world_seed
        } else {
            0
        } ^ i64::from(self.salt);
        let with_name = self.include_sequence_id;
        self.sequences
            .entry(name.to_owned())
            .or_insert_with(|| XoroshiroRandom::sequence(seed, with_name.then_some(name)))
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
