//! The data of a map (`MapItemSavedData`, saved as `data/minecraft/maps/<id>.dat`) and the
//! counter of the ids (`MapIndex`, `maps/last_id.dat`). The terrain is drawn by [`draw`].

pub mod draw;
#[cfg(test)]
mod tests;

use blazerod_nbt::{Compound, Tag};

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

const MARKERS: [&str; 2] = ["banners", "frames"];

impl MapData {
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

    /// The `data` tag of a map file; `None` if vanilla would not read it. The scale is brought
    /// into its range and colours of another length are dropped, as vanilla does.
    #[must_use]
    pub fn read(data: &Tag) -> Option<Self> {
        let Tag::Compound(data) = data else {
            return None;
        };
        let Tag::String(dimension) = data.get("dimension")? else {
            return None;
        };
        let dimension = dimension.to_string_lossy();
        let dimension = if dimension.contains(':') {
            dimension
        } else {
            format!("minecraft:{dimension}")
        };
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
                Some(Tag::List(saved)) => list.clone_from(saved),
                Some(_) => return None,
            }
        }
        let scale = (number("scale", 0)? as i8).clamp(0, MAX_SCALE as i8);
        Some(Self {
            dimension,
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
