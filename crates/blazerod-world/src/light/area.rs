//! The chunks that a light computation reads and writes, and what their sections keep, with the
//! result of `LayerLightSectionStorage` and `DataLayer`.

use std::sync::{Arc, LazyLock};

use blazerod_data::BlockState;

use super::{ChunkLight, SectionLight, SkySources};
use crate::{ChunkPos, chunk::Chunk};

struct Column<'a> {
    chunk: &'a Chunk,
    /// The layer the window computes.
    light: &'a mut [SectionLight],
    /// For sky only.
    sources: Option<&'a SkySources>,
}

/// A window over a light layer of the loaded chunks of a region: blocks ([`LightArea::new`]) or sky
/// ([`LightArea::sky`]). A chunk that is not in it is treated as not loaded: a wall without light.
///
/// A computation writes the light of chunks at most 1 away from a change (2 through a chunk not yet
/// lit) and reads blocks at most 2 away: the window must therefore contain **all** loaded chunks
/// within this distance. A region made of loaded chunks that touch each other, corners included, is
/// enough: nothing is read or written outside it.
///
/// A window that is too small gives wrong light: in debug builds, each computation checks it with
/// `loaded`, which says whether a chunk is loaded, and panics.
pub struct LightArea<'a> {
    origin: ChunkPos,
    width: usize,
    cells: Vec<Option<Column<'a>>>,
    /// Per cell: lit ([`Self::lit`]).
    lit: Vec<bool>,
    /// Per cell: its light is to be pulled ([`Self::pull_from`]).
    pulled: Vec<bool>,
    loaded: Box<dyn Fn(ChunkPos) -> bool + 'a>,
    /// Ordinate of the lowest light section, below the world.
    bottom: i32,
    sky: bool,
    /// Light sections of a column.
    pub(super) sections: usize,
    /// Per cell and section: to be sent.
    pub(super) touched: Vec<bool>,
}

impl<'a> LightArea<'a> {
    /// Block light. The rectangle surrounding the given chunks is allocated: they must be close
    /// together.
    ///
    /// # Panics
    ///
    /// If the chunks do not have the same height or a light of another size.
    pub fn new(
        chunks: impl IntoIterator<Item = (&'a Chunk, &'a mut ChunkLight)>,
        loaded: impl Fn(ChunkPos) -> bool + 'a,
    ) -> Self {
        let columns = chunks.into_iter().map(|(chunk, light)| Column {
            chunk,
            light: &mut light.block,
            sources: None,
        });
        Self::build(columns.collect(), Box::new(loaded), false)
    }

    /// Sky light, for a dimension that has it. Like [`LightArea::new`], with the sources of each
    /// chunk, up to date.
    ///
    /// # Panics
    ///
    /// Like [`LightArea::new`].
    pub fn sky(
        chunks: impl IntoIterator<Item = (&'a Chunk, &'a mut ChunkLight, &'a SkySources)>,
        loaded: impl Fn(ChunkPos) -> bool + 'a,
    ) -> Self {
        let columns = chunks.into_iter().map(|(chunk, light, sources)| Column {
            chunk,
            light: &mut light.sky,
            sources: Some(sources),
        });
        Self::build(columns.collect(), Box::new(loaded), true)
    }

    fn build(
        columns: Vec<Column<'a>>,
        loaded: Box<dyn Fn(ChunkPos) -> bool + 'a>,
        sky: bool,
    ) -> Self {
        let x = |c: &Column| c.chunk.pos().x;
        let z = |c: &Column| c.chunk.pos().z;
        let origin = ChunkPos {
            x: columns.iter().map(x).min().unwrap_or(0),
            z: columns.iter().map(z).min().unwrap_or(0),
        };
        let width = columns.iter().map(x).max().map_or(0, |m| m - origin.x + 1) as usize;
        let depth = columns.iter().map(z).max().map_or(0, |m| m - origin.z + 1) as usize;
        let min_y = columns.first().map_or(0, |c| c.chunk.min_y());
        let sections = columns.first().map_or(0, |c| c.chunk.sections().len() + 2);
        let mut cells: Vec<Option<Column>> = Vec::new();
        cells.resize_with(width * depth, || None);
        for column in columns {
            assert!(column.chunk.min_y() == min_y, "different heights");
            assert!(column.chunk.sections().len() + 2 == sections);
            assert!(column.light.len() == sections, "light of another size");
            let index = (z(&column) - origin.z) as usize * width + (x(&column) - origin.x) as usize;
            cells[index] = Some(column);
        }
        Self {
            origin,
            width,
            touched: vec![false; cells.len() * sections],
            lit: vec![true; cells.len()],
            pulled: vec![false; cells.len()],
            cells,
            loaded,
            sky,
            bottom: (min_y >> 4) - 1,
            sections,
        }
    }

    /// Says which chunks of the window are lit: without this call, all of them are. A chunk that is
    /// not lit is between [`super::LightEngine::initialize`] and [`super::LightEngine::light`]: it
    /// receives the light of its neighbors, but has no source or emission of its own.
    #[must_use]
    pub fn lit(mut self, lit: impl Fn(ChunkPos) -> bool) -> Self {
        for (cell, column) in self.cells.iter().enumerate() {
            if let Some(column) = column {
                self.lit[cell] = lit(column.chunk.pos());
            }
        }
        self
    }

    /// Says from which chunks [`super::LightEngine::light`] pulls light into those it lights next
    /// to them: those whose light could not have entered by itself, because it is read back from
    /// disk ([`super::LightEngine::load`]) or because they were lit before those arrived. Without
    /// this call, none, as in vanilla.
    #[must_use]
    pub fn pull_from(mut self, from: impl Fn(ChunkPos) -> bool) -> Self {
        for (cell, column) in self.cells.iter().enumerate() {
            if let Some(column) = column {
                self.pulled[cell] = from(column.chunk.pos());
            }
        }
        self
    }

    pub(super) fn pulls_from(&self, cell: usize) -> bool {
        self.pulled[cell]
    }

    #[inline]
    pub(super) fn is_lit(&self, cell: usize) -> bool {
        self.lit[cell]
    }

    pub(super) fn set_lit(&mut self, chunks: &[ChunkPos], lit: bool) {
        for pos in chunks {
            if let Some(cell) = self.cell(pos.x, pos.z) {
                self.lit[cell] = lit;
            }
        }
    }

    pub(super) fn is_sky(&self) -> bool {
        self.sky
    }

    /// The lowest sky source of the column of block `x, z`.
    pub(super) fn lowest(&self, cell: usize, x: i32, z: i32) -> i32 {
        let sources = self.cells[cell].as_ref().and_then(|c| c.sources);
        sources.map_or(i32::MIN, |sources| sources.lowest(x, z))
    }

    /// A change in chunk `(x, z)`, which is gone since: nothing to compute.
    pub(super) fn gone(&self, x: i32, z: i32) -> bool {
        self.cell(x, z).is_none() && !(self.loaded)(ChunkPos { x, z })
    }

    /// In debug builds: all loaded chunks at most 2 away from `(x, z)` are in the window.
    pub(super) fn check_window(&self, x: i32, z: i32) {
        if cfg!(debug_assertions) {
            for dz in -2..=2 {
                for dx in -2..=2 {
                    let pos = ChunkPos {
                        x: x.saturating_add(dx),
                        z: z.saturating_add(dz),
                    };
                    assert!(
                        self.cell(pos.x, pos.z).is_some() || !(self.loaded)(pos),
                        "light window too small: {pos:?} is loaded"
                    );
                }
            }
        }
    }

    /// Rank of the chunk's column, if it is there.
    #[inline]
    pub(super) fn cell(&self, x: i32, z: i32) -> Option<usize> {
        let dx = usize::try_from(x.wrapping_sub(self.origin.x)).ok()?;
        let dz = usize::try_from(z.wrapping_sub(self.origin.z)).ok()?;
        let index = dz.checked_mul(self.width)?.checked_add(dx)?;
        (dx < self.width && self.cells.get(index)?.is_some()).then_some(index)
    }

    /// Rank of the light section that contains `y`.
    #[inline]
    pub(super) fn section(&self, y: i32) -> Option<usize> {
        let index = usize::try_from((y >> 4) - self.bottom).ok()?;
        (index < self.sections).then_some(index)
    }

    /// The light ranks of sections `y - 1` to `y + 1` of the world.
    pub(super) fn around_section(&self, y: i32) -> std::ops::Range<usize> {
        let middle = y.saturating_sub(self.bottom);
        let clamp = |v: i32| usize::try_from(v).unwrap_or(0).min(self.sections);
        clamp(middle.saturating_sub(1))..clamp(middle.saturating_add(2))
    }

    /// Block ordinate of the bottom of a light section.
    pub(super) fn section_y(&self, section: usize) -> i32 {
        (self.bottom + section as i32) * 16
    }

    pub(super) fn chunk(&self, cell: usize) -> Option<&'a Chunk> {
        self.cells[cell].as_ref().map(|c| c.chunk)
    }

    #[inline]
    pub(super) fn state(&self, cell: usize, x: i32, y: i32, z: i32) -> Option<BlockState> {
        Some(self.chunk(cell)?.block(x, y, z))
    }

    pub(super) fn light(&self, cell: usize, section: usize) -> Option<&SectionLight> {
        Some(&self.cells[cell].as_ref()?.light[section])
    }

    /// `None` if nothing is kept for the section.
    #[inline]
    pub(super) fn level(&self, cell: usize, x: i32, y: i32, z: i32) -> Option<u8> {
        let section = self.section(y)?;
        match self.light(cell, section)? {
            SectionLight::Absent | SectionLight::Waiting(_) => None,
            SectionLight::Uniform(level) => Some(*level),
            SectionLight::Data(data) => {
                let (byte, shift) = nibble(x, y, z);
                Some(data[byte] >> shift & 15)
            }
        }
    }

    /// Like `DataLayer`, a uniform section gets its array on the first write. The sections touching
    /// the block or its 26 neighbors are to be sent.
    pub(super) fn set_level(&mut self, cell: usize, x: i32, y: i32, z: i32, level: u8) {
        let Some(section) = self.section(y) else {
            return;
        };
        let Some(column) = &mut self.cells[cell] else {
            return;
        };
        let light = &mut column.light[section];
        if let SectionLight::Uniform(value) = *light {
            *light = SectionLight::Data(shared(value));
        }
        let SectionLight::Data(data) = light else {
            return;
        };
        let (byte, shift) = nibble(x, y, z);
        let data = Arc::make_mut(data);
        data[byte] = data[byte] & !(15 << shift) | level << shift;

        let inside = |v: i32| (1..15).contains(&(v & 15));
        if inside(x) && inside(y) && inside(z) {
            self.touched[cell * self.sections + section] = true;
        } else {
            self.touch([x, y, z].map(|v| ((v - 1) >> 4, (v + 1) >> 4)));
        }
    }

    /// Marks as to-be-sent the loaded sections of a box, bounds included.
    fn touch(&mut self, [x, y, z]: [(i32, i32); 3]) {
        for cz in z.0..=z.1 {
            for cx in x.0..=x.1 {
                let Some(cell) = self.cell(cx, cz) else {
                    continue;
                };
                for sy in y.0..=y.1 {
                    if let Some(section) = self.section(sy * 16) {
                        self.touched[cell * self.sections + section] = true;
                    }
                }
            }
        }
    }

    /// The engine keeps a section if it or one of its 26 neighbors has a block.
    fn kept(&self, x: i32, z: i32, section: usize) -> bool {
        self.kept_by(x, z, section, |_, _| true)
    }

    /// [`Self::kept`], over only the neighbors that `counted` retains, given as chunk offsets.
    fn kept_by(&self, x: i32, z: i32, section: usize, counted: impl Fn(i32, i32) -> bool) -> bool {
        // Light section `i` is section `i - 1` of the chunk.
        let around = section.saturating_sub(2)..(section + 1).min(self.sections - 2);
        (-1..=1).any(|dz| {
            (-1..=1).any(|dx| {
                if !counted(dx, dz) {
                    return false;
                }
                self.cell(x + dx, z + dz)
                    .and_then(|cell| self.chunk(cell))
                    .is_some_and(|chunk| {
                        let sections = chunk.sections().get(around.clone()).unwrap_or(&[]);
                        sections.iter().any(|s| s.counts().non_empty != 0)
                    })
            })
        })
    }

    /// What a section receives when created: nothing for blocks; for sky, the bottom layer of the
    /// kept section above, otherwise 15 in a lit chunk.
    fn initial(&self, cell: usize, section: usize) -> SectionLight {
        if !self.sky {
            return SectionLight::Uniform(0);
        }
        let above = (section + 1..self.sections)
            .filter_map(|section| self.light(cell, section))
            .find(|light| light.stored());
        match above {
            None => SectionLight::Uniform(if self.is_lit(cell) { 15 } else { 0 }),
            Some(SectionLight::Data(data)) => {
                let mut copy = [0; 2048];
                for layer in copy.chunks_mut(128) {
                    layer.copy_from_slice(&data[..128]);
                }
                SectionLight::Data(match copy {
                    _ if copy == [0; 2048] => shared(0),
                    _ if copy == [0xff; 2048] => shared(15),
                    _ => Arc::new(copy),
                })
            }
            Some(uniform) => uniform.clone(),
        }
    }

    /// Creates the sections of the columns neighboring `(x, z)` that must now be kept, and marks
    /// them and their neighbors to be sent.
    pub(super) fn create(&mut self, x: i32, z: i32, sections: std::ops::Range<usize>) {
        for (x, z) in around(x, z) {
            let Some(cell) = self.cell(x, z) else {
                continue;
            };
            for section in sections.clone() {
                if self.light(cell, section).is_none_or(SectionLight::stored)
                    || !self.kept(x, z, section)
                {
                    continue;
                }
                let light = match self.light(cell, section) {
                    Some(SectionLight::Waiting(data)) => SectionLight::Data(data.clone()),
                    _ => self.initial(cell, section),
                };
                if let Some(column) = &mut self.cells[cell] {
                    column.light[section] = light;
                }
                let y = self.bottom + section as i32;
                self.touch([(x - 1, x + 1), (y - 1, y + 1), (z - 1, z + 1)]);
            }
        }
    }

    /// After propagation, removes the sections neighboring `(x, z)` that are no longer kept.
    pub(super) fn drop_unused(&mut self, x: i32, z: i32, sections: std::ops::Range<usize>) {
        for (x, z) in around(x, z) {
            let Some(cell) = self.cell(x, z) else {
                continue;
            };
            for section in sections.clone() {
                if !self.kept(x, z, section)
                    && let Some(column) = &mut self.cells[cell]
                    && column.light[section].stored()
                {
                    column.light[section] = SectionLight::Absent;
                }
            }
        }
    }

    /// Forgets the light of an arriving chunk.
    pub(super) fn reset(&mut self, cell: usize) {
        if let Some(column) = &mut self.cells[cell] {
            column.light.fill(SectionLight::Absent);
        }
    }

    /// In a chunk being lit, sets the sources of kept sections to 15. The rest keeps the light
    /// already received from neighbors.
    pub(super) fn write_sources(&mut self, cell: usize) {
        let floor = self.section_y(0);
        let Some(column) = &mut self.cells[cell] else {
            return;
        };
        let Some(sources) = column.sources else {
            return;
        };
        let highest = sources.highest();
        for (section, light) in column.light.iter_mut().enumerate() {
            let bottom = floor + section as i32 * 16;
            let mut data = match light {
                SectionLight::Uniform(level) => [*level * 0x11; 2048],
                SectionLight::Data(data) => **data,
                SectionLight::Absent | SectionLight::Waiting(_) => continue,
            };
            let mut any = highest <= bottom;
            if any {
                data = [0xff; 2048];
            } else {
                for index in 0..256 {
                    let lowest = sources.lowest(index & 15, index >> 4);
                    for y in lowest.saturating_sub(bottom).clamp(0, 16)..16 {
                        let (byte, shift) = nibble(index & 15, y, index >> 4);
                        data[byte] |= 15 << shift;
                        any = true;
                    }
                }
            }
            if any {
                *light = SectionLight::Data(if data == [0xff; 2048] {
                    shared(15)
                } else {
                    Arc::new(data)
                });
                self.touched[cell * self.sections + section] = true;
            }
        }
    }

    /// A chunk read back with its light: creates its sections in the order vanilla does, which
    /// decides what those without data receive. The layer holds the saved data; that of a section
    /// not kept waits ([`SectionLight::Waiting`]).
    ///
    /// `later` are the chunks of the same batch read back after this one: like vanilla, which takes
    /// them one by one, their blocks do not count yet.
    pub(super) fn restore(&mut self, cell: usize, later: &[ChunkPos]) {
        let Some(chunk) = self.chunk(cell) else {
            return;
        };
        let (x, z) = (chunk.pos().x, chunk.pos().z);
        let Some(column) = &mut self.cells[cell] else {
            return;
        };
        // The engine takes them as arrays, as vanilla does with those from disk.
        let saved = column.light.iter().map(|light| match light {
            SectionLight::Uniform(level) => SectionLight::Data(shared(*level)),
            SectionLight::Waiting(data) => SectionLight::Data(data.clone()),
            other => other.clone(),
        });
        let saved: Vec<SectionLight> = saved.collect();
        column.light.fill(SectionLight::Absent);
        // First those the neighbors already kept, without light.
        for section in 0..self.sections {
            if self.kept_by(x, z, section, |dx, dz| {
                let pos = ChunkPos {
                    x: x + dx,
                    z: z + dz,
                };
                (dx, dz) != (0, 0) && !later.contains(&pos)
            }) {
                self.put(cell, section, SectionLight::Uniform(0));
            }
        }
        // Then, for each section with blocks from bottom to top: itself, the one below, the one
        // above. Each receives its data as soon as it is created.
        for (i, blocks) in chunk.sections().iter().enumerate() {
            if blocks.counts().non_empty == 0 {
                continue;
            }
            for section in [i + 1, i, i + 2] {
                if self.light(cell, section) != Some(&SectionLight::Absent) {
                    continue;
                }
                let light = match &saved[section] {
                    SectionLight::Absent => self.initial(cell, section),
                    data => data.clone(),
                };
                self.put(cell, section, light);
            }
        }
        for (section, data) in saved.into_iter().enumerate() {
            let stored = self.light(cell, section).is_some_and(SectionLight::stored);
            let light = match data {
                SectionLight::Absent => continue,
                SectionLight::Data(data) if !stored => SectionLight::Waiting(data),
                data => data,
            };
            self.put(cell, section, light);
        }
    }

    fn put(&mut self, cell: usize, section: usize, light: SectionLight) {
        if let Some(column) = &mut self.cells[cell] {
            column.light[section] = light;
            self.touched[cell * self.sections + section] = true;
        }
    }

    /// After [`Self::restore`]: the sky sections without data and above all sources are 15. Uniform
    /// arrays are shared.
    pub(super) fn adopt(&mut self, cell: usize) {
        let floor = self.section_y(0);
        let Some(column) = &mut self.cells[cell] else {
            return;
        };
        // As in vanilla, nothing is filled in a chunk without any contact.
        let highest = column.sources.map(SkySources::highest);
        let highest = highest.filter(|&highest| highest != i32::MIN);
        for (section, light) in column.light.iter_mut().enumerate() {
            let bottom = floor + section as i32 * 16;
            let above = highest.is_some_and(|h| bottom >= ((h - 1) & !15) + 16);
            match light {
                SectionLight::Uniform(0) if above => *light = SectionLight::Uniform(15),
                SectionLight::Data(data) | SectionLight::Waiting(data) => {
                    if **data == [0; 2048] {
                        *data = shared(0);
                    } else if **data == [0xff; 2048] {
                        *data = shared(15);
                    }
                }
                _ => {}
            }
        }
    }

    /// The marked sections, which are unmarked.
    pub(super) fn take_touched(&mut self, out: &mut Vec<(ChunkPos, usize)>) {
        for (i, touched) in self.touched.iter_mut().enumerate() {
            if std::mem::take(touched) {
                let (cell, section) = (i / self.sections, i % self.sections);
                let pos = ChunkPos {
                    x: self.origin.x + (cell % self.width) as i32,
                    z: self.origin.z + (cell / self.width) as i32,
                };
                out.push((pos, section));
            }
        }
    }
}

/// The array of a section entirely at level `level`, shared by all when it is 0 or 15. Writing it
/// copies it.
fn shared(level: u8) -> Arc<[u8; 2048]> {
    static DARK: LazyLock<Arc<[u8; 2048]>> = LazyLock::new(|| Arc::new([0; 2048]));
    static FULL: LazyLock<Arc<[u8; 2048]>> = LazyLock::new(|| Arc::new([0xff; 2048]));
    match level {
        0 => DARK.clone(),
        15 => FULL.clone(),
        _ => Arc::new([level * 0x11; 2048]),
    }
}

fn around(x: i32, z: i32) -> impl Iterator<Item = (i32, i32)> {
    (-1..=1).flat_map(move |dz| (-1..=1).map(move |dx| (x + dx, z + dz)))
}

/// Byte and shift of a block in a `DataLayer`.
#[inline]
fn nibble(x: i32, y: i32, z: i32) -> (usize, u32) {
    let index = ((y & 15) << 8 | (z & 15) << 4 | (x & 15)) as usize;
    (index >> 1, 4 * (index as u32 & 1))
}
