//! Paletted container (`world/level/chunk/PalettedContainer`): a single value without an array,
//! then a palette and packed indices, then direct values.
//!
//! The representation changes follow those of vanilla (`onResize`, `copyFrom`): the same sequence
//! of writes gives the same network bytes.

use std::{collections::HashMap, mem, ops::Range};

use crate::Error;

/// `LEN` entries. The palette uses from `MIN` to `MAX` bits per index (`Strategy`).
#[derive(Debug, Clone)]
pub struct Container<const LEN: usize, const MIN: u8, const MAX: u8> {
    data: Data<LEN>,
    /// Registry size: bounds the values and gives the direct width.
    pub(super) registry: u16,
}

/// Block states of a section.
pub type Blocks = Container<4096, 4, 8>;
/// Biomes of a section, one per block since 26.4 (`Strategy.createForBiomes`).
pub type Biomes = Container<4096, 1, 8>;
/// Noise biomes of a section, one per cube of 4 blocks (`Strategy.createForNoiseBiomes`): they are
/// used for generation and saving (`noise_biomes`).
pub type NoiseBiomes = Container<64, 1, 3>;

#[derive(Debug, Clone)]
enum Data<const LEN: usize> {
    Single(u16),
    Paletted(Paletted),
    Direct(Box<[u16; LEN]>),
}

/// Indices packed as in `util/SimpleBitStorage`: none straddles two words.
#[derive(Debug, Clone)]
struct Paletted {
    bits: u8,
    per_word: u8,
    /// `index * reciprocal >> 18` equals `index / per_word` for all `index < 4096`.
    reciprocal: u32,
    palette: Vec<u16>,
    words: Box<[u64]>,
}

/// Rejected network data.
fn corrupt(what: &str) -> Error {
    Error::Corrupt(format!("section: {what}"))
}

/// `Mth.ceillog2`.
fn bits_for(count: usize) -> u8 {
    (usize::BITS - count.saturating_sub(1).leading_zeros()) as u8
}

impl Paletted {
    fn new(bits: u8, len: usize, first: u16) -> Self {
        let per_word = 64 / bits;
        let mut palette = Vec::with_capacity(1 << bits);
        palette.push(first);
        Self {
            bits,
            per_word,
            reciprocal: (1 << 18) / u32::from(per_word) + 1,
            palette,
            words: vec![0; len.div_ceil(usize::from(per_word))].into(),
        }
    }

    #[inline]
    fn slot(&self, index: usize) -> (usize, u32) {
        let word = (index as u32 * self.reciprocal) >> 18;
        let rank = index as u32 - word * u32::from(self.per_word);
        (word as usize, rank * u32::from(self.bits))
    }

    #[inline]
    fn get(&self, index: usize) -> usize {
        let (word, shift) = self.slot(index);
        (self.words[word] >> shift) as usize & ((1 << self.bits) - 1)
    }

    /// Writes an index and returns the old one.
    #[inline]
    fn replace(&mut self, index: usize, id: usize) -> usize {
        let (word, shift) = self.slot(index);
        let mask = (1u64 << self.bits) - 1;
        let old = (self.words[word] >> shift) & mask;
        self.words[word] = self.words[word] & !(mask << shift) | (id as u64) << shift;
        old as usize
    }

    /// Calls `output` with the `len` indices in order, read word by word.
    fn for_each_id(&self, len: usize, mut output: impl FnMut(usize, usize)) {
        let mask = (1 << self.bits) - 1;
        let per_word = usize::from(self.per_word);
        for (start, &word) in (0..len).step_by(per_word).zip(&self.words) {
            let mut word = word;
            for index in start..len.min(start + per_word) {
                output(index, (word & mask) as usize);
                word >>= self.bits;
            }
        }
    }

    /// Adds to `counts` the number of entries of each index.
    fn count(&self, len: usize, counts: &mut [u16; 256]) {
        let (bits, mask) = (self.bits, (1 << self.bits) - 1);
        let per_word = usize::from(self.per_word);
        // A word whose entries all equal `id` is equal to `id * ones`.
        let ones = (0..self.per_word).fold(0, |ones, rank| ones | 1u64 << (rank * bits));
        for (start, &word) in (0..len).step_by(per_word).zip(&self.words) {
            let entries = per_word.min(len - start);
            let first = word & mask;
            if word == first * ones {
                counts[first as usize] += entries as u16;
            } else {
                let mut word = word;
                for _ in 0..entries {
                    counts[(word & mask) as usize] += 1;
                    word >>= bits;
                }
            }
        }
    }

    /// Index of `value`, added to the palette if needed; `None` if it is full.
    fn id_for(&mut self, value: u16) -> Option<usize> {
        // One mask per packet, without a branch per entry: the comparison is vectorized.
        let (chunks, rest) = self.palette.as_chunks::<16>();
        let mask = |chunk: &[u16]| {
            let bits = chunk.iter().enumerate();
            bits.fold(0u32, |mask, (i, &v)| mask | u32::from(v == value) << i)
        };
        let found = chunks
            .iter()
            .map(|chunk| mask(chunk))
            .chain([mask(rest)])
            .enumerate()
            .find(|&(_, mask)| mask != 0)
            .map(|(chunk, mask)| chunk * 16 + mask.trailing_zeros() as usize);
        found.or_else(|| {
            let id = self.palette.len();
            (id < 1 << self.bits).then(|| {
                self.palette.push(value);
                id
            })
        })
    }
}

impl<const LEN: usize, const MIN: u8, const MAX: u8> Container<LEN, MIN, MAX> {
    /// Uniform container.
    ///
    /// # Panics
    ///
    /// If `value` is not less than `registry`, the registry size.
    #[must_use]
    pub fn new(value: u16, registry: u16) -> Self {
        assert!(value < registry, "value outside the registry");
        Self {
            data: Data::Single(value),
            registry,
        }
    }

    /// # Panics
    ///
    /// Si `index >= LEN`.
    #[inline]
    #[must_use]
    pub fn get(&self, index: usize) -> u16 {
        assert!(index < LEN);
        match &self.data {
            Data::Single(value) => *value,
            Data::Paletted(p) => p.palette[p.get(index)],
            Data::Direct(values) => values[index],
        }
    }

    /// Writes a value and returns the old one.
    ///
    /// # Panics
    ///
    /// If `index >= LEN` or if `value` is outside the registry.
    #[inline]
    pub fn set(&mut self, index: usize, value: u16) -> u16 {
        assert!(index < LEN && value < self.registry);
        loop {
            match &mut self.data {
                Data::Single(old) if *old == value => return value,
                Data::Single(_) => {}
                Data::Paletted(p) => {
                    if let Some(id) = p.id_for(value) {
                        let old = p.replace(index, id);
                        return p.palette[old];
                    }
                }
                Data::Direct(values) => return mem::replace(&mut values[index], value),
            }
            self.grow();
        }
    }

    /// Like [`Self::set`] on each entry of `range`, in order: only the first write can change the
    /// palette or the width.
    ///
    /// # Panics
    ///
    /// If `range` is empty or exceeds `LEN`, or if `value` is outside the registry.
    pub(super) fn fill(&mut self, range: Range<usize>, value: u16) {
        assert!(range.start < range.end && range.end <= LEN);
        self.set(range.start, value);
        match &mut self.data {
            // The container stayed uniform: it already equals `value`.
            Data::Single(_) => {}
            Data::Paletted(p) => {
                // The value is already in the palette.
                if let Some(id) = p.id_for(value) {
                    range.for_each(|index| _ = p.replace(index, id));
                }
            }
            Data::Direct(values) => values[range].fill(value),
        }
    }

    /// Moves to the next width. As in vanilla, unused entries disappear and the palette goes back
    /// to the order of first appearance.
    fn grow(&mut self) {
        let next = match &self.data {
            Data::Single(value) => Data::Paletted(Paletted::new(MIN, LEN, *value)),
            Data::Paletted(old) if old.bits < MAX => {
                let mut new = Paletted::new(old.bits + 1, LEN, old.palette[old.get(0)]);
                // The new palette is wider than the old one: it does not overflow.
                let mut last = (old.get(0), 0);
                old.for_each_id(LEN, |index, id| {
                    if id != last.0 {
                        last = (id, new.id_for(old.palette[id]).unwrap_or(0));
                    }
                    new.replace(index, last.1);
                });
                Data::Paletted(new)
            }
            _ => {
                let mut values = Box::new([0; LEN]);
                for (index, value) in values.iter_mut().enumerate() {
                    *value = self.get(index);
                }
                Data::Direct(values)
            }
        };
        self.data = next;
    }

    /// Can a value of the section satisfy `test` (`PalettedContainer.maybeHas`)? Only the palette
    /// is read.
    pub fn maybe_has(&self, test: impl Fn(u16) -> bool) -> bool {
        match &self.data {
            Data::Single(value) => test(*value),
            Data::Paletted(p) => p.palette.iter().any(|&value| test(value)),
            Data::Direct(_) => true,
        }
    }

    /// The `LEN` values in order, with the words read only once.
    ///
    /// # Panics
    ///
    /// If `out` does not have `LEN` entries.
    pub fn unpack(&self, out: &mut [u16]) {
        assert_eq!(out.len(), LEN);
        match &self.data {
            Data::Single(value) => out.fill(*value),
            Data::Paletted(p) => p.for_each_id(LEN, |index, id| out[index] = p.palette[id]),
            Data::Direct(values) => out.copy_from_slice(&values[..]),
        }
    }

    /// Calls `output` with values and their number of entries, whose sum is `LEN`. A value can come
    /// back several times.
    pub fn count(&self, mut output: impl FnMut(u16, u16)) {
        match &self.data {
            Data::Single(value) => output(*value, LEN as u16),
            Data::Paletted(p) => {
                let mut counts = [0u16; 256];
                p.count(LEN, &mut counts);
                for (&value, &count) in p.palette.iter().zip(&counts) {
                    if count > 0 {
                        output(value, count);
                    }
                }
            }
            Data::Direct(values) => values.iter().for_each(|&value| output(value, 1)),
        }
    }

    /// Palette without useless entries, in order of first appearance, and the index of each entry:
    /// the content of `PalettedContainer.pack`, for saving.
    #[must_use]
    pub fn to_palette(&self) -> (Vec<u16>, Box<[u16; LEN]>) {
        let mut indices = Box::new([0; LEN]);
        if let Data::Single(value) = self.data {
            return (vec![value], indices);
        }
        let (mut palette, mut ids) = (Vec::new(), HashMap::new());
        // No value reaches `u16::MAX`, since they are under `registry`.
        let mut last = (u16::MAX, 0);
        for (index, id) in indices.iter_mut().enumerate() {
            let value = self.get(index);
            if value != last.0 {
                let new = || {
                    palette.push(value);
                    (palette.len() - 1) as u16
                };
                last = (value, *ids.entry(value).or_insert_with(new));
            }
            *id = last.1;
        }
        (palette, indices)
    }

    /// The saved form (`PalettedContainer.pack`): the palette of [`Self::to_palette`] and its
    /// indices packed to `max(ceillog2(palette), MIN)` bits, with no words for a single value.
    #[must_use]
    pub fn to_packed(&self) -> (Vec<u16>, Vec<u64>) {
        let (palette, indices) = self.to_palette();
        let bits = bits_for(palette.len());
        let words = match bits {
            0 => Vec::new(),
            _ => pack(&indices[..], bits.max(MIN)).collect(),
        };
        (palette, words)
    }

    /// The inverse (`PalettedContainer.unpack`), which takes the words back as is as long as the
    /// palette fits in `MAX` bits.
    ///
    /// # Errors
    ///
    /// [`Error::Unsupported`] if the palette has more entries than the registry: vanilla reads it,
    /// with duplicates, but does not write it. This is not data to regenerate. [`Error::Corrupt`]
    /// if the palette is empty or has a value outside the registry, if the number of words is wrong
    /// or if an index falls outside the palette.
    pub fn from_packed(palette: &[u16], words: &[u64], registry: u16) -> Result<Self, Error> {
        // Before any computation: the width then fits in 16 bits.
        if palette.len() > usize::from(registry) {
            return Err(Error::Unsupported(format!(
                "section: palette of {} entries for a registry of {registry}",
                palette.len()
            )));
        }
        let Some(&first) = palette.first() else {
            return Err(corrupt("empty palette"));
        };
        if palette.iter().any(|&value| value >= registry) {
            return Err(corrupt("value outside the registry"));
        }
        let bits = bits_for(palette.len());
        if bits == 0 {
            return Ok(Self::new(first, registry));
        }
        let bits = bits.max(MIN);
        if words.len() != LEN.div_ceil(usize::from(64 / bits)) {
            return Err(corrupt("wrong number of words"));
        }
        let index_error = || corrupt("index outside the palette");
        if bits > MAX {
            let mut indices = Box::new([0; LEN]);
            for (chunk, &word) in indices.chunks_mut(usize::from(64 / bits)).zip(words) {
                for (rank, id) in chunk.iter_mut().enumerate() {
                    let mask = (1u64 << bits) - 1;
                    *id = ((word >> (rank * usize::from(bits))) & mask) as u16;
                }
            }
            return Self::from_palette(palette, &indices, registry).ok_or_else(index_error);
        }
        let mut p = Paletted::new(bits, LEN, first);
        p.palette.extend_from_slice(&palette[1..]);
        p.words.copy_from_slice(words);
        let mut max = 0;
        p.for_each_id(LEN, |_, id| max = max.max(id));
        if max >= palette.len() {
            return Err(index_error());
        }
        Ok(Self {
            data: Data::Paletted(p),
            registry,
        })
    }

    /// Like `PalettedContainer.unpack`: the palette keeps its order as long as it fits in `MAX`
    /// bits. `None` if the palette or an index is invalid.
    #[must_use]
    pub fn from_palette(palette: &[u16], indices: &[u16; LEN], registry: u16) -> Option<Self> {
        let valid = (1..=usize::from(registry)).contains(&palette.len())
            && palette.iter().all(|&value| value < registry)
            && indices.iter().all(|&id| usize::from(id) < palette.len());
        if !valid {
            return None;
        }
        let bits = bits_for(palette.len());
        let data = if bits == 0 {
            Data::Single(palette[0])
        } else if bits <= MAX {
            let mut p = Paletted::new(bits.max(MIN), LEN, palette[0]);
            p.palette.extend_from_slice(&palette[1..]);
            for (index, &id) in indices.iter().enumerate() {
                p.replace(index, usize::from(id));
            }
            Data::Paletted(p)
        } else {
            let mut values = Box::new([0; LEN]);
            for (value, &id) in values.iter_mut().zip(indices) {
                *value = palette[usize::from(id)];
            }
            Data::Direct(values)
        };
        Some(Self { data, registry })
    }

    /// Appends the network format (`PalettedContainer.Data.write`): the width, the palette, then
    /// the words, without a length.
    pub fn write(&self, out: &mut Vec<u8>) {
        match &self.data {
            Data::Single(value) => {
                out.push(0);
                write_var_int(out, *value);
            }
            Data::Paletted(p) => {
                out.push(p.bits);
                write_var_int(out, p.palette.len() as u16);
                p.palette.iter().for_each(|&v| write_var_int(out, v));
                out.extend(p.words.iter().flat_map(|w| w.to_be_bytes()));
            }
            Data::Direct(values) => {
                let bits = bits_for(usize::from(self.registry));
                out.push(bits);
                if bits == 16 {
                    // All block states: constant-width loop, faster.
                    let start = out.len();
                    out.resize(start + 2 * LEN, 0);
                    let words = out[start..].as_chunks_mut::<8>().0;
                    for (word, &[a, b, c, d]) in words.iter_mut().zip(values.as_chunks().0) {
                        let value = u64::from(d) << 48 | u64::from(c) << 32;
                        *word = (value | u64::from(b) << 16 | u64::from(a)).to_be_bytes();
                    }
                } else {
                    out.extend(pack(&values[..], bits).flat_map(u64::to_be_bytes));
                }
            }
        }
    }

    /// Reads the network format, advancing `input`.
    ///
    /// # Errors
    ///
    /// If the data is truncated or inconsistent.
    pub fn read(input: &mut &[u8], registry: u16) -> Result<Self, Error> {
        let [bits] = take(input)?;
        let data = if bits == 0 {
            Data::Single(read_value(input, registry)?)
        } else if bits <= MAX {
            let bits = bits.max(MIN);
            let size = read_var_int(input)?;
            if !(1..=1 << bits).contains(&size) {
                return Err(corrupt("impossible palette size"));
            }
            let mut p = Paletted::new(bits, LEN, read_value(input, registry)?);
            for _ in 1..size {
                p.palette.push(read_value(input, registry)?);
            }
            for word in &mut p.words {
                *word = u64::from_be_bytes(take(input)?);
            }
            let mut max = 0;
            p.for_each_id(LEN, |_, id| max = max.max(id));
            if max >= p.palette.len() {
                return Err(corrupt("index outside the palette"));
            }
            Data::Paletted(p)
        } else {
            // Vanilla then ignores the announced width and takes that of the registry.
            let bits = bits_for(usize::from(registry));
            if bits <= MAX {
                return Err(corrupt("impossible entry width"));
            }
            let mut values = Box::new([0; LEN]);
            for chunk in values.chunks_mut(usize::from(64 / bits)) {
                let mut word = u64::from_be_bytes(take(input)?);
                for value in chunk {
                    *value = (word & ((1 << bits) - 1)) as u16;
                    if *value >= registry {
                        return Err(corrupt("value outside the registry"));
                    }
                    word >>= bits;
                }
            }
            Data::Direct(values)
        };
        Ok(Self { data, registry })
    }
}

/// The words of `SimpleBitStorage` for `values`: none straddles two words.
fn pack(values: &[u16], bits: u8) -> impl Iterator<Item = u64> {
    values.chunks(usize::from(64 / bits)).map(move |chunk| {
        let values = chunk.iter().rev();
        values.fold(0, |word, &v| word << bits | u64::from(v))
    })
}

pub(super) fn take<const N: usize>(input: &mut &[u8]) -> Result<[u8; N], Error> {
    let (head, tail) = input
        .split_first_chunk()
        .ok_or_else(|| corrupt("truncated"))?;
    *input = tail;
    Ok(*head)
}

fn write_var_int(out: &mut Vec<u8>, mut value: u16) {
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// `network/VarInt.read`: 5 bytes at most.
fn read_var_int(input: &mut &[u8]) -> Result<u32, Error> {
    let mut value = 0;
    for shift in (0..35).step_by(7) {
        let [byte] = take(input)?;
        value |= u32::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return Ok(value);
        }
    }
    Err(corrupt("VarInt too long"))
}

fn read_value(input: &mut &[u8], registry: u16) -> Result<u16, Error> {
    let value =
        u16::try_from(read_var_int(input)?).map_err(|_| corrupt("value outside the registry"))?;
    (value < registry)
        .then_some(value)
        .ok_or_else(|| corrupt("value outside the registry"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_is_the_exact_division_for_every_width() {
        for bits in 1..=8 {
            let p = Paletted::new(bits, 4096, 0);
            for index in 0..4096 {
                let per_word = usize::from(64 / bits);
                let expected = (
                    index / per_word,
                    (index % per_word) as u32 * u32::from(bits),
                );
                assert_eq!(p.slot(index), expected, "{bits} bits, {index}");
            }
        }
    }

    /// Heap bytes: palette and words, or direct values.
    fn heap<const LEN: usize, const MIN: u8, const MAX: u8>(c: &Container<LEN, MIN, MAX>) -> usize {
        match &c.data {
            Data::Single(_) => 0,
            Data::Paletted(p) => p.palette.capacity() * 2 + p.words.len() * 8,
            Data::Direct(values) => size_of_val(&**values),
        }
    }

    #[test]
    fn fill_is_a_set_of_every_entry_of_the_range() {
        let (mut filled, mut set) = (Blocks::new(0, 40000), Blocks::new(0, 40000));
        // Uniform, palette, widenings then direct, over unaligned ranges.
        for value in 0..300 {
            let start = usize::from(value) * 13;
            filled.fill(start..start + 7 + usize::from(value % 40), value);
            (start..start + 7 + usize::from(value % 40)).for_each(|i| _ = set.set(i, value));
            let (mut a, mut b) = (Vec::new(), Vec::new());
            filled.write(&mut a);
            set.write(&mut b);
            assert_eq!(a, b, "value {value}");
        }
    }

    #[test]
    fn representations_change_at_vanilla_thresholds() {
        let mut blocks = Blocks::new(0, 40000);
        assert_eq!(heap(&blocks), 0);
        blocks.set(0, 0);
        assert_eq!(heap(&blocks), 0);
        // Distinct values written, then the expected width and heap bytes.
        let steps = [
            (2, 4, 32 + 2048),
            (16, 4, 32 + 2048),
            (17, 5, 64 + 342 * 8),
            (256, 8, 512 + 4096),
            (257, 16, 8192),
        ];
        let mut written = 1;
        for (distinct, bits, bytes) in steps {
            for value in written..distinct {
                blocks.set(usize::from(value), value);
            }
            written = distinct;
            let mut out = Vec::new();
            blocks.write(&mut out);
            assert_eq!((out[0], heap(&blocks)), (bits, bytes), "{distinct} values");
        }
        let mut biomes = Biomes::new(0, 66);
        biomes.set(0, 1);
        assert_eq!(heap(&biomes), 4 + 64 * 8);
    }
}
