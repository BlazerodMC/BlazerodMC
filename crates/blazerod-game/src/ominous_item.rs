//! An ominous item spawner (`OminousItemSpawner`): it hangs over somebody for a few seconds,
//! then lets its item fall or fly. The game makes it (`game/trials/items.rs`).

use std::ops::{Deref, DerefMut};

use blazerod_data::EntityType;
use blazerod_nbt::{Compound, Tag};

use crate::body::Body;
use crate::inventory::{Slot, Stack, read_slot};
use crate::item_entity::nbt::{FARTHEST, numbers, uuid, words};

/// The ticks before its item that it says the item is coming.
pub(crate) const WARNING: i64 = 36;

#[derive(Debug, Clone)]
pub struct OminousItem {
    pub id: i32,
    pub uuid: u128,
    /// It has no box and does not move.
    pub(crate) body: Body,
    /// What it will let go; gone once it has.
    pub(crate) item: Option<Stack>,
    /// `spawn_item_after_ticks`.
    pub(crate) after: i64,
    /// `tickCount`, which is not saved.
    age: i64,
    pub(crate) removed: bool,
    saved: Option<Box<Compound>>,
}

crate::entities::described::kept!(OminousItem, Compound::new);

impl Deref for OminousItem {
    type Target = Body;

    fn deref(&self) -> &Body {
        &self.body
    }
}

impl DerefMut for OminousItem {
    fn deref_mut(&mut self) -> &mut Body {
        &mut self.body
    }
}

impl OminousItem {
    #[must_use]
    pub fn new(id: i32, uuid: u128, position: [f64; 3], item: Option<Stack>, after: i64) -> Self {
        Self {
            id,
            uuid,
            body: Body::new(0.0, 0.0, position, [0.0; 3]),
            item,
            after,
            age: 0,
            removed: false,
            saved: None,
        }
    }

    /// Whether the game has something to do with it at this tick.
    pub(crate) fn tick(&mut self) -> bool {
        self.age = self.age.saturating_add(1);
        self.due() || self.age == self.after.saturating_sub(WARNING)
    }

    /// Whether its time has come.
    pub(crate) fn due(&self) -> bool {
        self.age >= self.after
    }

    /// The entry of the entity list of its chunk.
    pub(crate) fn save(&self) -> Compound {
        let mut data = Compound::new();
        // An item let go is not to come back with what was read.
        for (key, value) in self.saved.iter().flat_map(|saved| saved.iter()) {
            if key.to_string_lossy() != "item" {
                data.insert(key.clone(), value.clone());
            }
        }
        let kind = EntityType::OMINOUS_ITEM_SPAWNER;
        data.insert("id", Tag::String(kind.name().into()));
        data.insert("Pos", Tag::List(self.position.map(Tag::Double).to_vec()));
        data.insert("UUID", words(self.uuid));
        if let Some(item) = &self.item {
            data.insert("item", Tag::Compound(item.entry()));
        }
        data.insert("spawn_item_after_ticks", Tag::Long(self.after));
        data
    }

    /// None for what is not one we can hold: the caller keeps it as it is.
    pub(crate) fn load(id: i32, data: &Compound, new_uuid: u128) -> Option<Self> {
        let Some(Tag::String(name)) = data.get("id") else {
            return None;
        };
        if name.to_string_lossy() != EntityType::OMINOUS_ITEM_SPAWNER.name() {
            return None;
        }
        let position: [f64; 3] = numbers(data.get("Pos"))?;
        if !position.iter().all(|n| n.is_finite()) {
            return None;
        }
        let position = std::array::from_fn(|a| position[a].clamp(-FARTHEST[a], FARTHEST[a]));
        let own = uuid(data.get("UUID")).unwrap_or(new_uuid);
        let item = match data.get("item").map(read_slot) {
            Some(Slot::Stack(stack)) => Some(stack),
            Some(Slot::Empty) | None => None,
            // The caller keeps one whose item we cannot read as it is.
            Some(Slot::Unreadable(_)) => return None,
        };
        let after = data.get("spawn_item_after_ticks").and_then(Tag::as_double);
        let mut made = Self::new(
            id,
            own,
            position,
            item,
            after.map_or(0, |after| after as i64),
        );
        made.saved = Some(Box::new(data.clone()));
        Some(made)
    }
}
