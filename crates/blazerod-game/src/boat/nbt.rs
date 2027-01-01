//! A boat in the entity list of its chunk.

use blazerod_data::{Block, EntityType};
use blazerod_nbt::{Compound, Tag};

use super::{Boat, has_chest, is_boat};
use crate::container;
use crate::item_entity::nbt::{FARTHEST, motion, numbers, uuid, words};

impl Boat {
    /// The entry of the entity list of its chunk.
    pub(crate) fn save(&self) -> Compound {
        let mut data = self
            .saved
            .as_ref()
            .map_or_else(Compound::new, |saved| (**saved).clone());
        let mut put = |key: &str, tag| {
            data.insert(key, tag);
        };
        put("id", Tag::String(self.kind.name().into()));
        put("Pos", Tag::List(self.position.map(Tag::Double).to_vec()));
        put("Motion", Tag::List(self.velocity.map(Tag::Double).to_vec()));
        put("OnGround", Tag::Byte(self.on_ground.into()));
        put("UUID", words(self.uuid));
        let rotation = [self.yaw, 0.0].map(Tag::Float);
        put("Rotation", Tag::List(rotation.to_vec()));
        if let Some(cargo) = &self.cargo {
            container::write(&mut data, cargo);
        }
        data
    }

    /// The entry of a chest whose loot table is not drawn.
    pub(crate) fn sealed(&self) -> Option<&Compound> {
        let entry = self.saved.as_deref().filter(|_| self.cargo.is_none());
        entry.filter(|entry| entry.get("LootTable").is_some())
    }

    /// Takes the entry once its table is drawn.
    pub(crate) fn unseal(&mut self, entry: Compound) {
        self.cargo = container::read(Block::CHEST, &entry);
        self.saved = Some(Box::new(entry));
    }

    /// None for what is not a boat: the caller keeps it as it is.
    pub(crate) fn load(id: i32, data: &Compound, new_uuid: u128) -> Option<Self> {
        let Some(Tag::String(name)) = data.get("id") else {
            return None;
        };
        let name = name.to_string_lossy();
        let kind = EntityType::from_name(&name).filter(|_| is_boat(&name))?;
        // Who sits in it is only in this entry, and would go with the boat when it is
        // destroyed: not ours until creatures sit in vehicles.
        if data.get("Passengers").is_some() {
            return None;
        }
        let position: [f64; 3] = numbers(data.get("Pos"))?;
        if !position.iter().all(|n| n.is_finite()) {
            return None;
        }
        let position = std::array::from_fn(|a| position[a].clamp(-FARTHEST[a], FARTHEST[a]));
        let own = uuid(data.get("UUID")).unwrap_or(new_uuid);
        let mut boat = Self::new(id, own, kind, position);
        boat.velocity = motion(data.get("Motion"));
        if let Some(Tag::List(turn)) = data.get("Rotation") {
            let yaw = turn.first().and_then(Tag::as_float);
            boat.yaw = yaw.filter(|yaw| yaw.is_finite()).unwrap_or(0.0);
        }
        // With a loot table still to draw, the entry is kept as it is.
        if has_chest(&name) {
            boat.cargo = container::read(Block::CHEST, data);
        }
        boat.saved = Some(Box::new(data.clone()));
        Some(boat)
    }
}

crate::entities::described::kept!(Boat, Compound::new);
