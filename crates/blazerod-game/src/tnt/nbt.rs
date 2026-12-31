//! A primed TNT in the entity list of its chunk.

use blazerod_data::{Block, EntityType};
use blazerod_nbt::{Compound, Tag};

use super::{FUSE, Tnt};
use crate::arrow::nbt::{state_of, state_tag};
use crate::item_entity::nbt::{FARTHEST, motion, numbers, uuid, words};

impl Tnt {
    /// The entry of the entity list of its chunk.
    pub(crate) fn save(&self) -> Compound {
        let mut data = self
            .saved
            .as_ref()
            .map_or_else(Compound::new, |saved| (**saved).clone());
        let mut put = |key: &str, tag| {
            data.insert(key, tag);
        };
        put("id", Tag::String(EntityType::TNT.name().into()));
        put("Pos", Tag::List(self.position.map(Tag::Double).to_vec()));
        put("Motion", Tag::List(self.velocity.map(Tag::Double).to_vec()));
        put("OnGround", Tag::Byte(self.on_ground.into()));
        put("UUID", words(self.uuid));
        put("block_state", state_tag(self.state));
        // A short in vanilla too.
        put("fuse", Tag::Short(self.fuse as i16));
        if let Some(owner) = self.owner {
            put("owner", words(owner));
        }
        data
    }

    /// None for what is not a primed TNT: the caller keeps it as it is.
    pub(crate) fn load(id: i32, data: &Compound, new_uuid: u128) -> Option<Self> {
        let Some(Tag::String(name)) = data.get("id") else {
            return None;
        };
        if name.to_string_lossy() != EntityType::TNT.name() {
            return None;
        }
        let position: [f64; 3] = numbers(data.get("Pos"))?;
        if !position.iter().all(|n| n.is_finite()) {
            return None;
        }
        let position = std::array::from_fn(|a| position[a].clamp(-FARTHEST[a], FARTHEST[a]));
        let own = uuid(data.get("UUID")).unwrap_or(new_uuid);
        let mut tnt = Self::new(id, own, position);
        tnt.velocity = motion(data.get("Motion"));
        let state = data.get("block_state").and_then(state_of);
        tnt.state = state.unwrap_or(Block::TNT.default_state());
        // Read as a short: what is larger wraps.
        let fuse = data.get("fuse").and_then(Tag::as_int);
        tnt.fuse = fuse.map_or(FUSE, |fuse| i32::from(fuse as i16));
        tnt.owner = uuid(data.get("owner"));
        tnt.saved = Some(Box::new(data.clone()));
        Some(tnt)
    }
}

crate::entities::described::kept!(Tnt, Compound::new);
