//! The data of a map (`MapItemSavedData`, saved as `data/minecraft/maps/<id>.dat`) and the
//! counter of the ids (`MapIndex`, `maps/last_id.dat`). The terrain is drawn by [`draw`].

pub mod draw;
pub mod preview;
#[cfg(test)]
mod tests;

use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::Identifier;

/// Pixels along a side.
pub const SIDE: usize = 128;
/// Bytes of the colours of a map.
pub const PIXELS: usize = SIDE * SIDE;
/// The widest scale: a pixel is then 16 blocks.
pub const MAX_SCALE: u8 = 4;
/// The id of the saved data which counts the maps.
pub const COUNTER: &str = "minecraft:maps/last_id";

/// The id of the saved data of the map `id`.
#[must_use]
pub fn file_id(id: i32) -> String {
    format!("minecraft:maps/{id}")
}

/// The next free id, taken from what the counter file holds (`None` if there is none yet),
/// and what the file holds afterwards.
#[must_use]
pub fn next_id(counter: Option<&Tag>) -> (i32, Tag) {
    let last = match counter {
        Some(Tag::Compound(data)) => data.get("map").and_then(Tag::as_int),
        _ => None,
    };
    // As vanilla, which wraps around after the last id.
    let next = last.unwrap_or(-1).wrapping_add(1);
    let mut data = Compound::new();
    data.insert("map", Tag::Int(next));
    (next, Tag::Compound(data))
}

#[derive(Debug, Clone, PartialEq)]
pub struct MapData {
    pub dimension: String,
    /// The block in the middle, x and z.
    pub center: [i32; 2],
    /// From 0 to [`MAX_SCALE`]: a pixel is `1 << scale` blocks.
    pub scale: u8,
    /// Packed colours, row after row from the north.
    pub colors: Box<[u8; PIXELS]>,
    pub tracking_position: bool,
    pub unlimited_tracking: bool,
    pub locked: bool,
    /// The banners and frames of the file, as they were read.
    markers: [Vec<Tag>; 2],
}

/// The lists of markers of a file.
const MARKERS: [&str; 2] = ["banners", "frames"];
/// Vanilla refuses a banner past 256 markers, so writes no more than these.
const BANNERS: usize = 257;
/// Vanilla sets no limit to frames. Those past these are left out: it writes the entry of a
/// framed map again every 10 ticks, so nothing lasting goes.
const FRAMES: usize = 4096;

impl MapData {
    /// The blank map covering twice as much on each side, around the same place
    /// (`MapItemSavedData.scaled`).
    pub(crate) fn scaled(&self) -> Self {
        let [x, z] = self.center.map(f64::from);
        let mut new = Self::new(&self.dimension, [x, z], self.scale + 1);
        new.tracking_position = self.tracking_position;
        new.unlimited_tracking = self.unlimited_tracking;
        new
    }

    /// The same map, never drawn on again (`MapItemSavedData.locked`). The markers of the
    /// frames stay with the map which hangs in them.
    pub(crate) fn locked(&self) -> Self {
        let mut new = self.clone();
        new.locked = true;
        new.markers[1].clear();
        new
    }

    /// A blank map on the grid of its scale which holds the position `x`, `z`.
    #[must_use]
    pub fn new(dimension: &str, [x, z]: [f64; 2], scale: u8) -> Self {
        let scale = scale.min(MAX_SCALE);
        let width = (SIDE as i32) << scale;
        let half = SIDE as i32 / 2;
        let center = [x, z].map(|at| {
            let cell = ((at + f64::from(half)) / f64::from(width)).floor() as i32;
            cell.wrapping_mul(width).wrapping_add(width / 2 - half)
        });
        Self {
            dimension: dimension.to_owned(),
            center,
            scale,
            colors: Box::new([0; PIXELS]),
            tracking_position: true,
            unlimited_tracking: false,
            locked: false,
            markers: Default::default(),
        }
    }

    /// How many banners and frames are marked on it.
    pub(crate) fn marked(&self) -> usize {
        self.markers.iter().map(Vec::len).sum()
    }

    /// The cells and turns of the frames which are marked on the map.
    pub(crate) fn frames(&self) -> impl Iterator<Item = ([i32; 2], i32)> {
        self.markers[1].iter().filter_map(|frame| {
            let Tag::Compound(frame) = frame else {
                return None;
            };
            let Some(Tag::IntArray(cell)) = frame.get("pos") else {
                return None;
            };
            let turn = frame.get("rotation").and_then(Tag::as_int)?;
            Some(([*cell.first()?, *cell.get(2)?], turn))
        })
    }

    fn frame_at(&self, cell: [i32; 3]) -> Option<usize> {
        let there = |frame: &Tag| match frame {
            Tag::Compound(frame) => {
                matches!(frame.get("pos"), Some(Tag::IntArray(at)) if at[..] == cell)
            }
            _ => false,
        };
        self.markers[1].iter().position(there)
    }

    /// Marks the frame `entity` of `cell`, turned `turn` degrees: one mark for a cell. Returns
    /// whether the map changed.
    pub(crate) fn mark_frame(&mut self, cell: [i32; 3], turn: i32, entity: i32) -> bool {
        let mut mark = Compound::new();
        mark.insert("pos", Tag::IntArray(cell.to_vec()));
        mark.insert("rotation", Tag::Int(turn));
        mark.insert("entity_id", Tag::Int(entity));
        let mark = Tag::Compound(mark);
        match self.frame_at(cell) {
            Some(at) if self.markers[1][at] == mark => false,
            Some(at) => {
                self.markers[1][at] = mark;
                true
            }
            None if self.markers[1].len() < FRAMES => {
                self.markers[1].push(mark);
                true
            }
            None => false,
        }
    }

    /// Takes the mark of the frame of `cell` away. Returns whether there was one.
    pub(crate) fn unmark_frame(&mut self, cell: [i32; 3]) -> bool {
        let at = self.frame_at(cell);
        at.map(|at| self.markers[1].remove(at)).is_some()
    }

    /// The `data` tag of a map file; `None` if a field is not of its type, the dimension is no
    /// identifier, or there are more than [`BANNERS`] banners. The scale is brought into its
    /// range and colours of another length are dropped, as vanilla does; only the first
    /// [`FRAMES`] frames are kept.
    #[must_use]
    pub fn read(data: &Tag) -> Option<Self> {
        let Tag::Compound(data) = data else {
            return None;
        };
        let Tag::String(dimension) = data.get("dimension")? else {
            return None;
        };
        let dimension = Identifier::parse(&dimension.to_string_lossy()).ok()?;
        let number = |key: &str, default: i32| match data.get(key) {
            None => Some(default),
            Some(tag) => tag.as_int(),
        };
        let flag = |key: &str, default: bool| {
            // A byte, as `Codec.BOOL` takes it from any number.
            number(key, i32::from(default)).map(|value| value as i8 != 0)
        };
        let Tag::ByteArray(saved) = data.get("colors")? else {
            return None;
        };
        let mut colors = Box::new([0; PIXELS]);
        if saved.len() == PIXELS {
            for (color, saved) in colors.iter_mut().zip(saved) {
                *color = saved.cast_unsigned();
            }
        }
        let mut markers: [Vec<Tag>; 2] = Default::default();
        for (list, key) in markers.iter_mut().zip(MARKERS) {
            match data.get(key) {
                None => {}
                Some(Tag::List(saved))
                    if saved.iter().all(|one| matches!(one, Tag::Compound(_))) =>
                {
                    let kept = if key == "banners" {
                        saved.len()
                    } else {
                        FRAMES
                    };
                    list.extend(saved.iter().take(kept).cloned());
                }
                Some(_) => return None,
            }
        }
        if markers[0].len() > BANNERS {
            return None;
        }
        let scale = (number("scale", 0)? as i8).clamp(0, MAX_SCALE as i8);
        Some(Self {
            dimension: dimension.as_str().to_owned(),
            center: [
                data.get("xCenter")?.as_int()?,
                data.get("zCenter")?.as_int()?,
            ],
            scale: scale.cast_unsigned(),
            colors,
            tracking_position: flag("trackingPosition", true)?,
            unlimited_tracking: flag("unlimitedTracking", false)?,
            locked: flag("locked", false)?,
            markers,
        })
    }

    /// What the file of this map holds.
    #[must_use]
    pub fn write(&self) -> Tag {
        let mut data = Compound::new();
        data.insert("dimension", Tag::String(self.dimension.as_str().into()));
        data.insert("xCenter", Tag::Int(self.center[0]));
        data.insert("zCenter", Tag::Int(self.center[1]));
        data.insert("scale", Tag::Byte(self.scale.cast_signed()));
        let colors = self.colors.iter().map(|color| color.cast_signed());
        data.insert("colors", Tag::ByteArray(colors.collect()));
        for (key, flag) in [
            ("trackingPosition", self.tracking_position),
            ("unlimitedTracking", self.unlimited_tracking),
            ("locked", self.locked),
        ] {
            data.insert(key, Tag::Byte(flag.into()));
        }
        for (list, key) in self.markers.iter().zip(MARKERS) {
            data.insert(key, Tag::List(list.clone()));
        }
        Tag::Compound(data)
    }
}

/// The id of a mark in `map_decoration_type`: those which tables put on their maps.
pub(crate) fn map_decoration(name: &str) -> Option<i32> {
    (name == "minecraft:red_x").then_some(26)
}
