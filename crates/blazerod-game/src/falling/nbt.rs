//! A falling block in the entity list of its chunk.

use blazerod_data::{Block, EntityType};
use blazerod_nbt::{Compound, Tag};

use super::FallingBlock;
use crate::arrow::nbt::{state_of, state_tag};
use crate::item_entity::nbt::{FARTHEST, motion, numbers, uuid, words};

/// The most damage, where the entry does not say.
const MOST: i32 = 40;

impl FallingBlock {
    /// The entry of the entity list of its chunk.
    pub(crate) fn save(&self) -> Compound {
        let mut data = self
            .saved
            .as_ref()
            .map_or_else(Compound::new, |saved| (**saved).clone());
        let mut put = |key: &str, tag| {
            data.insert(key, tag);
        };
        let kind = EntityType::FALLING_BLOCK;
        put("id", Tag::String(kind.name().into()));
        put("Pos", Tag::List(self.position.map(Tag::Double).to_vec()));
        put("Motion", Tag::List(self.velocity.map(Tag::Double).to_vec()));
        put("OnGround", Tag::Byte(self.on_ground.into()));
        put("UUID", words(self.uuid));
        put("BlockState", state_tag(self.state));
        put("Time", Tag::Int(self.time));
        put("DropItem", Tag::Byte(self.drop_item.into()));
        put("fall_distance", Tag::Double(self.fall_distance));
        put("HurtEntities", Tag::Byte(self.hurts.is_some().into()));
        let (each, most) = self.hurts.unwrap_or((0.0, MOST));
        put("FallHurtAmount", Tag::Float(each));
        put("FallHurtMax", Tag::Int(most));
        put("CancelDrop", Tag::Byte(self.cancel_drop.into()));
        data
    }

    /// None for what is not a falling block we can hold: the caller keeps it as it is.
    pub(crate) fn load(id: i32, data: &Compound, new_uuid: u128) -> Option<Self> {
        let Some(Tag::String(name)) = data.get("id") else {
            return None;
        };
        if name.to_string_lossy() != EntityType::FALLING_BLOCK.name() {
            return None;
        }
        let position: [f64; 3] = numbers(data.get("Pos"))?;
        if !position.iter().all(|n| n.is_finite()) {
            return None;
        }
        let position = std::array::from_fn(|a| position[a].clamp(-FARTHEST[a], FARTHEST[a]));
        let own = uuid(data.get("UUID")).unwrap_or(new_uuid);
        let sand = Block::SAND.default_state();
        let state = data.get("BlockState").and_then(state_of).unwrap_or(sand);
        let mut block = Self::new(id, own, position, state);
        block.velocity = motion(data.get("Motion"));
        block.time = data.get("Time").and_then(Tag::as_int).unwrap_or(0);
        block.drop_item = data.get("DropItem").and_then(Tag::as_int) != Some(0);
        if let Some(Tag::Double(fallen)) = data.get("fall_distance")
            && fallen.is_finite()
        {
            block.fall_distance = *fallen;
        }
        // An anvil hurts unless its entry says otherwise.
        let hurts = data.get("HurtEntities").and_then(Tag::as_int);
        if hurts.map_or(state.block().class() == "AnvilBlock", |v| v != 0) {
            let each = data.get("FallHurtAmount").and_then(Tag::as_float);
            let most = data.get("FallHurtMax").and_then(Tag::as_int);
            block.hurts = Some((each.unwrap_or(0.0), most.unwrap_or(MOST)));
        }
        block.cancel_drop = data.get("CancelDrop").and_then(Tag::as_int).unwrap_or(0) != 0;
        // Vanilla does not save where it fell from.
        block.start = [0; 3];
        block.saved = Some(Box::new(data.clone()));
        Some(block)
    }
}

crate::entities::described::kept!(FallingBlock, blazerod_nbt::Compound::new);
