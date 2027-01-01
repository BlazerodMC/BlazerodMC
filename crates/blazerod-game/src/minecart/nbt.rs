//! A minecart in the entity list of its chunk.

use blazerod_data::EntityType;
use blazerod_nbt::{Compound, Tag};

use super::Minecart;
use crate::item_entity::nbt::{FARTHEST, motion, numbers, uuid, words};

impl Minecart {
    /// The entry of the entity list of its chunk.
    pub(crate) fn save(&self) -> Compound {
        let mut data = self
            .saved
            .as_ref()
            .map_or_else(Compound::new, |saved| (**saved).clone());
        let mut put = |key: &str, tag| {
            data.insert(key, tag);
        };
        put("id", Tag::String(EntityType::MINECART.name().into()));
        put("Pos", Tag::List(self.position.map(Tag::Double).to_vec()));
        put("Motion", Tag::List(self.velocity.map(Tag::Double).to_vec()));
        put("OnGround", Tag::Byte(self.on_ground.into()));
        put("UUID", words(self.uuid));
        let rotation = [self.yaw, 0.0].map(Tag::Float);
        put("Rotation", Tag::List(rotation.to_vec()));
        put("FlippedRotation", Tag::Byte(self.flipped.into()));
        data
    }

    /// None for what is not a minecart: the caller keeps it as it is.
    pub(crate) fn load(id: i32, data: &Compound, new_uuid: u128) -> Option<Self> {
        let Some(Tag::String(name)) = data.get("id") else {
            return None;
        };
        if name.to_string_lossy() != EntityType::MINECART.name() {
            return None;
        }
        // Who sits in it is only in this entry, and would go with the cart when it is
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
        let mut cart = Self::new(id, own, position);
        cart.velocity = motion(data.get("Motion"));
        if let Some(Tag::List(turn)) = data.get("Rotation") {
            let yaw = turn.first().and_then(Tag::as_float);
            cart.yaw = yaw.filter(|yaw| yaw.is_finite()).unwrap_or(0.0);
        }
        cart.flipped = data.get("FlippedRotation").and_then(Tag::as_int) == Some(1);
        cart.saved = Some(Box::new(data.clone()));
        Some(cart)
    }
}

crate::entities::described::kept!(Minecart, Compound::new);
