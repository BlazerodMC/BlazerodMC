//! What hangs on a face of a block: item frames (`ItemFrame`, `GlowItemFrame`) and paintings
//! (`Painting`). The game hangs them, takes them down and answers clicks (`game/frames.rs`).

mod nbt;

use std::ops::{Deref, DerefMut};

use blazerod_data::synced::PAINTING_VARIANT;
use blazerod_data::{EntityType, Item};
use blazerod_nbt::{Compound, Tag, read_network};

use crate::block::Direction;
use crate::body::Body;
use crate::collision::Bounds;
use crate::inventory::Stack;

/// The sides of a frame, and how thick it is.
const WIDE: f64 = 0.75;
const THICK: f64 = 0.0625;
/// The sides of one which holds a map.
const MAP_WIDE: f64 = 1.0;
/// From the middle of its cell to that of a frame, towards what holds it.
const BACK: f64 = 0.46875;
/// The ticks between two looks at what holds it, less the one which looks.
const CHECK_INTERVAL: u32 = 100;
/// The ticks between two showings of the map in a frame.
const MAP_INTERVAL: u32 = 10;

/// The picture of a painting: an entry of `painting_variant` and its sides in blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Canvas {
    pub variant: u16,
    pub width: i32,
    pub height: i32,
}

impl Canvas {
    /// None for a number which the registry does not hold.
    #[must_use]
    pub fn of(variant: u16) -> Option<Self> {
        let entry = PAINTING_VARIANT.values.get(usize::from(variant))?;
        let Ok((Some(Tag::Compound(data)), _)) = read_network(entry.nbt, u64::MAX) else {
            return None;
        };
        let side = |key: &str| data.get(key).and_then(Tag::as_int);
        let (width, height) = (side("width")?, side("height")?);
        Some(Self {
            variant,
            width,
            height,
        })
    }

    /// The entry called `name`, with or without its namespace.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        let registry = &PAINTING_VARIANT.registry;
        let id = match name.contains(':') {
            true => registry.id(name),
            false => registry.id(&format!("minecraft:{name}")),
        };
        Self::of(id?)
    }
}

/// A frame, or with `painting` a painting, which shares all but what it shows.
#[derive(Debug, Clone)]
pub struct Frame {
    pub id: i32,
    pub uuid: u128,
    /// Its place is the middle of the underside of its box.
    pub(crate) body: Body,
    pub glow: bool,
    /// The cell it is in.
    pub block: [i32; 3],
    /// The way it looks: away from what holds it.
    pub facing: Direction,
    /// The picture, for a painting: horizontal ways only.
    pub painting: Option<Canvas>,
    /// What it shows, one of it.
    pub item: Option<Stack>,
    /// How far that is turned, in eighths.
    pub rotation: u8,
    pub(crate) drop_chance: f32,
    /// Set by a command: nothing takes it down, turns it or empties it.
    pub(crate) fixed: bool,
    pub(crate) invisible: bool,
    since_check: u32,
    age: u32,
    /// What the tick just past found due.
    pub(crate) check_due: bool,
    pub(crate) map_due: bool,
    /// What it shows has changed.
    pub(crate) dirty: bool,
    pub(crate) removed: bool,
    /// The entry it was read from, for what is not held here.
    saved: Option<Box<Compound>>,
}

impl Deref for Frame {
    type Target = Body;

    fn deref(&self) -> &Body {
        &self.body
    }
}

impl DerefMut for Frame {
    fn deref_mut(&mut self) -> &mut Body {
        &mut self.body
    }
}

/// The box of a frame looking `facing` from the cell `block`.
pub(crate) fn frame_box(block: [i32; 3], facing: Direction) -> Bounds {
    sided_box(block, facing, WIDE)
}

fn sided_box(block: [i32; 3], facing: Direction, side: f64) -> Bounds {
    let step = facing.from([0; 3]);
    let middle: [f64; 3] =
        std::array::from_fn(|a| f64::from(block[a]) + 0.5 - f64::from(step[a]) * BACK);
    let half: [f64; 3] = std::array::from_fn(|a| if step[a] == 0 { side } else { THICK } / 2.0);
    Bounds {
        min: std::array::from_fn(|a| middle[a] - half[a]),
        max: std::array::from_fn(|a| middle[a] + half[a]),
    }
}

/// The box of a painting of `canvas` looking `facing`, a horizontal way, from the cell
/// `block`: an even side reaches half a block further, to its left and up.
fn painting_box(block: [i32; 3], facing: Direction, canvas: Canvas) -> Bounds {
    let step = facing.from([0; 3]).map(f64::from);
    let even = |side: i32| if side % 2 == 0 { 0.5 } else { 0.0 };
    let left = [step[2], 0.0, -step[0]];
    let middle: [f64; 3] = std::array::from_fn(|a| {
        let up = if a == 1 { even(canvas.height) } else { 0.0 };
        f64::from(block[a]) + 0.5 - step[a] * BACK + left[a] * even(canvas.width) + up
    });
    let size: [f64; 3] = std::array::from_fn(|a| match a {
        1 => f64::from(canvas.height),
        _ if step[a] == 0.0 => f64::from(canvas.width),
        _ => THICK,
    });
    Bounds {
        min: std::array::from_fn(|a| middle[a] - size[a] / 2.0),
        max: std::array::from_fn(|a| middle[a] + size[a] / 2.0),
    }
}

impl Frame {
    /// An empty one in the cell `block`, looking `facing`.
    #[must_use]
    pub fn new(id: i32, uuid: u128, glow: bool, block: [i32; 3], facing: Direction) -> Self {
        Self::hung(id, uuid, block, facing, glow, None)
    }

    /// A painting of `canvas` in the cell `block`, looking `facing`.
    #[must_use]
    pub fn painting(
        id: i32,
        uuid: u128,
        block: [i32; 3],
        facing: Direction,
        canvas: Canvas,
    ) -> Self {
        Self::hung(id, uuid, block, facing, false, Some(canvas))
    }

    /// Its box, as thin as it is: a map makes that of a frame the side of a block.
    pub(crate) fn shape(&self) -> Bounds {
        match self.painting {
            Some(canvas) => painting_box(self.block, self.facing, canvas),
            None if self.map().is_some() => sided_box(self.block, self.facing, MAP_WIDE),
            None => frame_box(self.block, self.facing),
        }
    }

    /// The box which has to be free for it to stay (`getPopBox`): a map does not widen it.
    pub(crate) fn pop_box(&self) -> Bounds {
        match self.painting {
            Some(_) => self.shape(),
            None => frame_box(self.block, self.facing),
        }
    }

    fn hung(
        id: i32,
        uuid: u128,
        block: [i32; 3],
        facing: Direction,
        glow: bool,
        painting: Option<Canvas>,
    ) -> Self {
        let bounds = match painting {
            Some(canvas) => painting_box(block, facing, canvas),
            None => frame_box(block, facing),
        };
        let size = |a: usize| bounds.max[a] - bounds.min[a];
        let position = [
            (bounds.min[0] + bounds.max[0]) / 2.0,
            bounds.min[1],
            (bounds.min[2] + bounds.max[2]) / 2.0,
        ];
        // A box of the other entities is as deep as it is wide: the thin side of one on a wall
        // is `frame_box`'s to say.
        let width = size(0).max(size(2));
        Self {
            id,
            uuid,
            body: Body::new(width, size(1), position, [0.0; 3]),
            glow,
            block,
            facing,
            painting,
            item: None,
            rotation: 0,
            drop_chance: 1.0,
            fixed: false,
            invisible: false,
            since_check: 0,
            age: 0,
            check_due: false,
            map_due: false,
            dirty: false,
            removed: false,
            saved: None,
        }
    }

    pub(crate) fn kind(&self) -> EntityType {
        if self.painting.is_some() {
            EntityType::PAINTING
        } else if self.glow {
            EntityType::GLOW_ITEM_FRAME
        } else {
            EntityType::ITEM_FRAME
        }
    }

    /// `Invulnerable`, which a creative player alone goes through.
    pub(crate) fn invulnerable(&self) -> bool {
        self.tag("Invulnerable").and_then(Tag::as_int).unwrap_or(0) != 0
    }

    /// `BlockAttachedEntity.setPos`: to the cell which holds `position`, box and all.
    pub(crate) fn move_to(&mut self, position: [f64; 3]) {
        self.block = position.map(|c| c.floor() as i32);
        let bounds = self.shape();
        self.body.position = [
            (bounds.min[0] + bounds.max[0]) / 2.0,
            bounds.min[1],
            (bounds.min[2] + bounds.max[2]) / 2.0,
        ];
        self.dirty = true;
    }

    /// The map it shows, if it shows one (`hasFramedMap`).
    pub(crate) fn map(&self) -> Option<i32> {
        let stack = self.item.as_ref()?;
        (stack.kind.item == Item::FILLED_MAP).then_some(stack.kind.map?)
    }

    /// What comparators behind its wall read of it (`getAnalogOutput`); a painting has none.
    pub(crate) fn signal(&self) -> Option<u8> {
        let shown = self.item.as_ref().map_or(0, |_| self.rotation % 8 + 1);
        self.painting.is_none().then_some(shown)
    }

    /// Whether there is something to do at this tick: to look at what holds it
    /// (`BlockAttachedEntity`), or to show its map (`ServerEntity`).
    pub(crate) fn tick(&mut self) -> bool {
        self.check_due = self.since_check >= CHECK_INTERVAL;
        self.since_check = if self.check_due {
            0
        } else {
            self.since_check + 1
        };
        self.map_due = self.age.is_multiple_of(MAP_INTERVAL) && self.map().is_some();
        self.age = self.age.wrapping_add(1);
        self.check_due || self.map_due
    }
}

crate::entities::described::kept!(Frame, Compound::new);
