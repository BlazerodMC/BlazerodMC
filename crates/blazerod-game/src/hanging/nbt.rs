//! An item frame or a painting in the entity list of its chunk.

use blazerod_data::EntityType;
use blazerod_nbt::{Compound, Tag};

use super::{Canvas, Frame};
use crate::block::Direction;
use crate::inventory::{Slot, read_slot};
use crate::item_entity::nbt::{numbers, uuid, words};

/// The six ways, numbered as vanilla saves and sends them (`Direction.get3DDataValue`).
pub(crate) const WAYS: [Direction; 6] = [
    Direction::Down,
    Direction::Up,
    Direction::North,
    Direction::South,
    Direction::West,
    Direction::East,
];

/// The ways of a painting, numbered as it is saved (`Direction.get2DDataValue`).
const TURNS: [Direction; 4] = [
    Direction::South,
    Direction::West,
    Direction::North,
    Direction::East,
];

/// How far from where it is a frame may say its cell is (`closerThan`).
const NEAR: f64 = 16.0;

impl Frame {
    /// The entry of the entity list of its chunk.
    pub(crate) fn save(&self) -> Compound {
        let mut data = Compound::new();
        // All it was read with, but the item: an emptied frame has none.
        for (key, value) in self.saved.iter().flat_map(|saved| saved.iter()) {
            if key.as_bytes() != b"Item" {
                data.insert(key.clone(), value.clone());
            }
        }
        let mut put = |key: &str, tag| {
            data.insert(key, tag);
        };
        let [x, y, z] = self.position;
        let middle = [x, y + self.height() / 2.0, z];
        put("id", Tag::String(self.kind().name().into()));
        put("Pos", Tag::List(middle.map(Tag::Double).to_vec()));
        put("Motion", Tag::List([0.0; 3].map(Tag::Double).to_vec()));
        put("UUID", words(self.uuid));
        put("block_pos", Tag::IntArray(self.block.to_vec()));
        if let Some(canvas) = self.painting {
            let turn = TURNS.iter().position(|way| *way == self.facing);
            put("facing", Tag::Byte(turn.unwrap_or(0) as i8));
            let name = &blazerod_data::synced::PAINTING_VARIANT.registry;
            let name = name.entries.get(usize::from(canvas.variant));
            if let Some(&name) = name {
                put("variant", Tag::String(name.into()));
            }
            return data;
        }
        if let Some(item) = &self.item {
            put("Item", Tag::Compound(item.entry()));
        }
        put("ItemRotation", Tag::Byte(self.rotation as i8));
        put("ItemDropChance", Tag::Float(self.drop_chance));
        put("Facing", Tag::Byte(self.facing as i8));
        put("Invisible", Tag::Byte(self.invisible.into()));
        put("Fixed", Tag::Byte(self.fixed.into()));
        data
    }

    /// None for what is neither, or a painting of a picture not known: the caller keeps it
    /// as it is.
    pub(crate) fn load(id: i32, data: &Compound, new_uuid: u128) -> Option<Self> {
        let Some(Tag::String(name)) = data.get("id") else {
            return None;
        };
        let name = name.to_string_lossy();
        let glow = name == EntityType::GLOW_ITEM_FRAME.name();
        let painted = name == EntityType::PAINTING.name();
        if !glow && !painted && name != EntityType::ITEM_FRAME.name() {
            return None;
        }
        let at: [f64; 3] = numbers(data.get("Pos"))?;
        if !at.iter().all(|c| c.is_finite()) {
            return None;
        }
        let cell = at.map(|c| c.floor() as i32);
        let said: Option<[i32; 3]> = match data.get("block_pos") {
            Some(Tag::IntArray(block)) => block.as_slice().try_into().ok(),
            _ => None,
        };
        // Where it says it is, if that is near where it is: else, as for one summoned, where
        // it is.
        let near = |block: &[i32; 3]| {
            let apart = |a: usize| (f64::from(block[a]) - f64::from(cell[a])).powi(2);
            (0..3).map(apart).sum::<f64>() < NEAR * NEAR
        };
        let block = said.filter(near).unwrap_or(cell);
        let own = uuid(data.get("UUID")).unwrap_or(new_uuid);
        if painted {
            let Some(Tag::String(variant)) = data.get("variant") else {
                return None;
            };
            let canvas = Canvas::named(&variant.to_string_lossy())?;
            let turn = data.get("facing").and_then(Tag::as_int).unwrap_or(0);
            let facing = TURNS[turn.unsigned_abs() as usize % TURNS.len()];
            let mut painting = Self::painting(id, own, block, facing, canvas);
            painting.saved = Some(Box::new(data.clone()));
            return Some(painting);
        }
        let way = data.get("Facing").and_then(Tag::as_int).unwrap_or(0);
        // `BY_ID` of `Direction` wraps around.
        let facing = WAYS[way.unsigned_abs() as usize % WAYS.len()];
        let mut frame = Self::new(id, own, glow, block, facing);
        frame.item = match data.get("Item").map(read_slot) {
            Some(Slot::Stack(mut stack)) => {
                stack.count = 1;
                Some(stack)
            }
            _ => None,
        };
        let turned = data.get("ItemRotation").and_then(Tag::as_int).unwrap_or(0);
        frame.rotation = turned.rem_euclid(8) as u8;
        let chance = data.get("ItemDropChance").and_then(Tag::as_float);
        frame.drop_chance = chance.unwrap_or(1.0);
        let set = |key: &str| data.get(key).and_then(Tag::as_int).unwrap_or(0) != 0;
        frame.invisible = set("Invisible");
        frame.fixed = set("Fixed");
        frame.saved = Some(Box::new(data.clone()));
        Some(frame)
    }
}
