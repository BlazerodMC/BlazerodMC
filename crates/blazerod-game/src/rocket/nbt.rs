//! A rocket in the entity list of its chunk.

use blazerod_data::{EntityType, Item};
use blazerod_nbt::{Compound, Tag};

use super::Rocket;
use crate::inventory::{Slot, Stack, read_slot};
use crate::item_entity::nbt::{FARTHEST, motion, numbers, rotation, uuid, words};

/// What vanilla writes for a projectile that nothing has touched, besides what `save` puts.
fn fresh() -> Compound {
    let mut data = Compound::new();
    data.insert("Air", Tag::Short(300));
    data.insert("Fire", Tag::Short(0));
    data.insert("Invulnerable", Tag::Byte(0));
    data.insert("PortalCooldown", Tag::Int(0));
    data.insert("fall_distance", Tag::Double(0.0));
    data
}

crate::entities::described::kept!(Rocket, fresh);

impl Rocket {
    /// The entry of the entity list of its chunk.
    pub(crate) fn save(&self) -> Compound {
        let mut data = match &self.saved {
            Some(saved) => (**saved).clone(),
            None => fresh(),
        };
        let mut put = |key: &str, tag| {
            data.insert(key, tag);
        };
        put("id", Tag::String(EntityType::FIREWORK_ROCKET.name().into()));
        put("Pos", Tag::List(self.position.map(Tag::Double).to_vec()));
        put("Motion", Tag::List(self.velocity.map(Tag::Double).to_vec()));
        put(
            "Rotation",
            Tag::List(vec![Tag::Float(self.yaw), Tag::Float(self.pitch)]),
        );
        put("UUID", words(self.uuid));
        put("OnGround", Tag::Byte(self.on_ground.into()));
        if let Some(owner) = self.owner {
            put("Owner", words(owner));
        }
        if self.left_owner {
            put("LeftOwner", Tag::Byte(1));
        }
        put("HasBeenShot", Tag::Byte((self.life > 0).into()));
        put("Life", Tag::Int(self.life));
        put("LifeTime", Tag::Int(self.lifetime));
        put("FireworksItem", Tag::Compound(self.stack.entry()));
        put("ShotAtAngle", Tag::Byte(self.shot.into()));
        data
    }

    /// None for what is not a rocket we can hold: the caller keeps it as it is.
    pub(crate) fn load(id: i32, data: &Compound, new_uuid: u128) -> Option<Self> {
        let Some(Tag::String(name)) = data.get("id") else {
            return None;
        };
        if name.to_string_lossy() != EntityType::FIREWORK_ROCKET.name() {
            return None;
        }
        let position: [f64; 3] = numbers(data.get("Pos"))?;
        if !position.iter().all(|n| n.is_finite()) {
            return None;
        }
        let position = std::array::from_fn(|a| position[a].clamp(-FARTHEST[a], FARTHEST[a]));
        let stack = match data.get("FireworksItem").map(read_slot) {
            Some(Slot::Stack(stack)) if stack.count > 0 => stack,
            _ => Stack::plain(Item::FIREWORK_ROCKET, 1),
        };
        let own = uuid(data.get("UUID")).unwrap_or(new_uuid);
        let mut rocket = Self::bare(id, own, position, stack);
        rocket.velocity = motion(data.get("Motion"));
        [rocket.yaw, rocket.pitch] = rotation(data.get("Rotation"));
        let number = |key| data.get(key).and_then(Tag::as_int);
        rocket.on_ground = number("OnGround").unwrap_or(0) != 0;
        rocket.owner = uuid(data.get("Owner"));
        rocket.left_owner = number("LeftOwner").unwrap_or(0) != 0;
        rocket.life = number("Life").unwrap_or(0);
        rocket.lifetime = number("LifeTime").unwrap_or(0);
        rocket.shot = number("ShotAtAngle").unwrap_or(0) != 0;
        rocket.needs_sync = true;
        rocket.saved = Some(Box::new(data.clone()));
        Some(rocket)
    }
}
