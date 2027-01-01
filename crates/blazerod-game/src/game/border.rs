//! The world border (`WorldBorder`): its `world_border.dat`, what the client is told of it, its
//! growing and shrinking, and what it lets a player reach.
//!
//! `/worldborder` changes it, and tells who plays. Nothing collides with it here: the client
//! does.

use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::VarInt;
use blazerod_protocol::VarLong;
use blazerod_protocol::play::clientbound::InitializeBorder;

use super::Game;

/// `WorldBorder.MAX_SIZE`: vanilla writes it as a float.
pub(crate) const MAX_SIZE: f64 = 5.999_997e7_f32 as f64;
/// `WorldBorder.MAX_CENTER_COORDINATE`.
pub(crate) const MAX_CENTER: f64 = 2.999_998_4e7;
/// How far under an upper edge a box still counts as within.
const EDGE: f64 = 1.0e-5_f32 as f64;

/// A size on its way from `from` to `to` (`MovingBorderExtent`).
#[derive(Debug, Clone, Copy)]
struct Moving {
    from: f64,
    to: f64,
    duration: i64,
    left: i64,
    /// The size of the tick before: the edges are judged from it.
    previous: f64,
}

#[derive(Debug, Clone)]
pub(crate) struct WorldBorder {
    pub(crate) center: [f64; 2],
    pub(crate) size: f64,
    moving: Option<Moving>,
    pub(crate) damage_per_block: f64,
    pub(crate) safe_zone: f64,
    pub(crate) warning_blocks: i32,
    pub(crate) warning_time: i32,
    /// `max-world-size`: no edge is further from the origin.
    pub(crate) absolute_max: i32,
    /// Whether the file is behind.
    pub(crate) dirty: bool,
    /// The file as read: what is not run of it is written back.
    read: Compound,
}

impl Default for WorldBorder {
    fn default() -> Self {
        Self {
            center: [0.0; 2],
            size: MAX_SIZE,
            moving: None,
            damage_per_block: 0.2,
            safe_zone: 5.0,
            warning_blocks: 5,
            warning_time: 300,
            absolute_max: 29_999_984,
            dirty: true,
            read: Compound::new(),
        }
    }
}

/// A numeric tag as `Codec.LONG` reads it (`Number.longValue`).
#[allow(clippy::cast_possible_truncation)]
fn long(tag: &Tag) -> Option<i64> {
    match tag {
        Tag::Long(value) => Some(*value),
        tag => tag.as_double().map(|value| value as i64),
    }
}

impl WorldBorder {
    /// The border of a world without the file.
    pub(crate) fn new(absolute_max: i32) -> Self {
        Self {
            absolute_max,
            ..Self::default()
        }
    }

    /// The border of the `data` of a `world_border.dat`; `None` if vanilla would not read it:
    /// every field is required, and the centre has a range.
    fn read(data: &Tag, absolute_max: i32) -> Option<Self> {
        let Tag::Compound(read) = data else {
            return None;
        };
        let double = |name| read.get(name).and_then(Tag::as_double);
        let int = |name| read.get(name).and_then(Tag::as_int);
        let center = [double("center_x")?, double("center_z")?];
        if center
            .iter()
            .any(|at| !(-MAX_CENTER..=MAX_CENTER).contains(at))
        {
            return None;
        }
        let (size, lerp_time) = (double("size")?, read.get("lerp_time").and_then(long)?);
        let lerp_target = double("lerp_target")?;
        let mut border = Self {
            center,
            size,
            moving: None,
            damage_per_block: double("damage_per_block")?,
            safe_zone: double("safe_zone")?,
            warning_blocks: int("warning_blocks")?,
            warning_time: int("warning_time")?,
            absolute_max,
            dirty: true,
            read: read.clone(),
        };
        if lerp_time > 0 {
            border.lerp(size, lerp_target, lerp_time);
        }
        Some(border)
    }

    /// What `world_border.dat` must hold now.
    fn write(&self) -> Tag {
        let mut data = self.read.clone();
        let (lerp_time, lerp_target) = self.transition();
        let fields = [
            ("center_x", Tag::Double(self.center[0])),
            ("center_z", Tag::Double(self.center[1])),
            ("damage_per_block", Tag::Double(self.damage_per_block)),
            ("safe_zone", Tag::Double(self.safe_zone)),
            ("warning_blocks", Tag::Int(self.warning_blocks)),
            ("warning_time", Tag::Int(self.warning_time)),
            ("size", Tag::Double(self.size)),
            ("lerp_time", Tag::Long(lerp_time)),
            ("lerp_target", Tag::Double(lerp_target)),
        ];
        for (name, value) in fields {
            data.insert(name, value);
        }
        Tag::Compound(data)
    }

    /// `setSize`: at once, ending any transition.
    pub(crate) fn resize(&mut self, size: f64) {
        self.size = size;
        self.moving = None;
    }

    /// `lerpSizeBetween`, over at least one tick.
    pub(crate) fn lerp(&mut self, from: f64, to: f64, ticks: i64) {
        #[allow(clippy::float_cmp)]
        let still = from == to;
        self.size = if still { to } else { from };
        self.moving = (!still).then_some(Moving {
            from,
            to,
            duration: ticks,
            left: ticks,
            previous: from,
        });
    }

    /// The ticks left of the transition, and the size it ends at.
    pub(crate) fn transition(&self) -> (i64, f64) {
        self.moving
            .map_or((0, self.size), |moving| (moving.left, moving.to))
    }

    /// `MovingBorderExtent.update`.
    pub(crate) fn tick(&mut self) {
        let Some(mut moving) = self.moving else {
            return;
        };
        moving.left -= 1;
        moving.previous = self.size;
        #[allow(clippy::cast_precision_loss)]
        let progress = (moving.duration - moving.left) as f64 / moving.duration as f64;
        self.size = if progress < 1.0 {
            moving.from + progress * (moving.to - moving.from)
        } else {
            moving.to
        };
        self.moving = (moving.left > 0).then_some(moving);
        self.dirty = true;
    }

    /// The west, north, east and south edges.
    pub(crate) fn edges(&self) -> [f64; 4] {
        let size = self.moving.map_or(self.size, |moving| moving.previous);
        let max = f64::from(self.absolute_max);
        let [x, z] = self.center;
        let half = size / 2.0;
        [x - half, z - half, x + half, z + half].map(|edge| edge.clamp(-max, max))
    }

    /// `isWithinBounds(x, z)`.
    fn holds(&self, x: f64, z: f64) -> bool {
        let [west, north, east, south] = self.edges();
        x >= west && x < east && z >= north && z < south
    }

    /// `isWithinBounds(BlockPos)`.
    pub(crate) fn holds_block(&self, x: i32, z: i32) -> bool {
        self.holds(x.into(), z.into())
    }

    /// `isWithinBounds(AABB)`, of the corners of its floor.
    pub(crate) fn holds_box(&self, min: [f64; 2], max: [f64; 2]) -> bool {
        self.holds(min[0], min[1]) && self.holds(max[0] - EDGE, max[1] - EDGE)
    }

    /// What hurts a player at `x`, `z` whose box, `half` wide on each side, is not within: each
    /// block past the safe zone.
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn damage(&self, [x, z]: [f64; 2], half: f64) -> Option<f32> {
        if self.holds_box([x - half, z - half], [x + half, z + half]) {
            return None;
        }
        let [west, north, east, south] = self.edges();
        let inside = (x - west).min(east - x).min(z - north).min(south - z);
        let past = inside + self.safe_zone;
        let damage = (-past * self.damage_per_block).floor() as i32;
        #[allow(clippy::cast_precision_loss)]
        (past < 0.0 && self.damage_per_block > 0.0).then(|| damage.max(1) as f32)
    }

    /// `ClientboundInitializeBorderPacket`.
    pub(crate) fn packet(&self) -> InitializeBorder {
        let (lerp_time, new_size) = self.transition();
        InitializeBorder {
            center_x: self.center[0],
            center_z: self.center[1],
            old_size: self.size,
            new_size,
            lerp_time: VarLong(lerp_time),
            absolute_max_size: VarInt(self.absolute_max),
            warning_blocks: VarInt(self.warning_blocks),
            warning_time: VarInt(self.warning_time),
        }
    }
}

impl Game {
    /// Takes the data of `world_border.dat`. False, and nothing taken, if vanilla would not
    /// read it.
    #[must_use]
    pub fn load_border(&mut self, data: &Tag) -> bool {
        let read = WorldBorder::read(data, self.border.absolute_max);
        let taken = read.is_some();
        if let Some(border) = read {
            self.border = border;
        }
        taken
    }

    /// What `world_border.dat` must hold, if it changed since it was last taken.
    pub fn take_border(&mut self) -> Option<Tag> {
        std::mem::take(&mut self.border.dirty).then(|| self.border.write())
    }
}

/// Whether `data` is a border as vanilla writes one.
#[must_use]
pub fn border_is_read(data: &Tag) -> bool {
    WorldBorder::read(data, WorldBorder::default().absolute_max).is_some()
}

#[cfg(test)]
mod tests;
