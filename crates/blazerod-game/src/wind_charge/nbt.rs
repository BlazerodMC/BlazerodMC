//! A wind charge in the entity list of its chunk.

use blazerod_data::EntityType;
use blazerod_nbt::{Compound, Tag};

use super::WindCharge;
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

crate::entities::described::kept!(WindCharge, fresh);

impl WindCharge {
    /// The entry of the entity list of its chunk.
    pub(crate) fn save(&self) -> Compound {
        let mut data = match &self.saved {
            Some(saved) => (**saved).clone(),
            None => fresh(),
        };
        let mut put = |key: &str, tag| {
            data.insert(key, tag);
        };
        put("id", Tag::String(self.kind().name().into()));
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
        put("HasBeenShot", Tag::Byte((self.ticks > 0).into()));
        put("acceleration_power", Tag::Double(0.0));
        data
    }

    /// None for what is not a wind charge: the caller keeps it as it is.
    pub(crate) fn load(id: i32, data: &Compound, new_uuid: u128) -> Option<Self> {
        let Some(Tag::String(name)) = data.get("id") else {
            return None;
        };
        let name = name.to_string_lossy();
        let breeze = name == EntityType::BREEZE_WIND_CHARGE.name();
        if !breeze && name != EntityType::WIND_CHARGE.name() {
            return None;
        }
        let position: [f64; 3] = numbers(data.get("Pos"))?;
        if !position.iter().all(|n| n.is_finite()) {
            return None;
        }
        let position = std::array::from_fn(|a| position[a].clamp(-FARTHEST[a], FARTHEST[a]));
        let own = uuid(data.get("UUID")).unwrap_or(new_uuid);
        let mut charge = Self::new(id, own, position);
        charge.breeze = breeze;
        charge.velocity = motion(data.get("Motion"));
        [charge.yaw, charge.pitch] = rotation(data.get("Rotation"));
        let number = |key| data.get(key).and_then(Tag::as_int);
        charge.on_ground = number("OnGround").unwrap_or(0) != 0;
        charge.owner = uuid(data.get("Owner"));
        charge.left_owner = number("LeftOwner").unwrap_or(0) != 0;
        charge.ticks = u32::from(number("HasBeenShot").unwrap_or(0) != 0);
        charge.needs_sync = true;
        charge.saved = Some(Box::new(data.clone()));
        Some(charge)
    }
}
