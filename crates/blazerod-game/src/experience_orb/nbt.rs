//! An orb as the entity files hold it (`Entity.saveWithoutId` and `load`,
//! `ExperienceOrb.addAdditionalSaveData` and `readAdditionalSaveData`).

use blazerod_nbt::{Compound, Tag};

use super::ExperienceOrb;
use crate::item_entity::nbt::{FARTHEST, motion, numbers, rotation, uuid, words};

const ID: &str = "minecraft:experience_orb";

crate::entities::described::kept!(ExperienceOrb, fresh);

impl ExperienceOrb {
    /// The entry of the entity list of its chunk.
    pub fn save(&self) -> Compound {
        let mut data = match &self.saved {
            Some(saved) => (**saved).clone(),
            None => fresh(),
        };
        let pitch = rotation(data.get("Rotation"))[1];
        let mut put = |key: &str, tag| {
            data.insert(key, tag);
        };
        put("id", Tag::String(ID.into()));
        put("Pos", Tag::List(self.position.map(Tag::Double).to_vec()));
        put("Motion", Tag::List(self.velocity.map(Tag::Double).to_vec()));
        put(
            "Rotation",
            Tag::List(vec![Tag::Float(self.yaw), Tag::Float(pitch)]),
        );
        put("fall_distance", Tag::Double(self.fall_distance));
        put("OnGround", Tag::Byte(self.on_ground.into()));
        put("UUID", words(self.uuid));
        put("Health", Tag::Short(self.health as i16));
        put("Age", Tag::Short(self.age as i16));
        put("Value", Tag::Short(self.value as i16));
        put("Count", Tag::Int(self.count));
        data
    }

    /// None for what is not an orb we can hold: the caller keeps it as it is.
    pub fn load(id: i32, data: &Compound, new_uuid: u128) -> Option<Self> {
        if !matches!(data.get("id"), Some(Tag::String(kind)) if kind == ID) {
            return None;
        }
        let position: [f64; 3] = numbers(data.get("Pos"))?;
        if !position.iter().all(|n| n.is_finite()) {
            return None;
        }
        let position = std::array::from_fn(|a| position[a].clamp(-FARTHEST[a], FARTHEST[a]));
        let number = |key| data.get(key).and_then(Tag::as_int);
        // `getShortOr`.
        let short = |key, or| i32::from(number(key).map_or(or, |number| number as i16));
        let own = uuid(data.get("UUID")).unwrap_or(new_uuid);
        let mut orb = Self::new(id, own, position, short("Value", 0));
        orb.velocity = motion(data.get("Motion"));
        orb.yaw = rotation(data.get("Rotation"))[0];
        orb.no_gravity = number("NoGravity").unwrap_or(0) != 0;
        orb.health = short("Health", 5);
        orb.age = short("Age", 0);
        // `POSITIVE_INT`.
        orb.count = number("Count").unwrap_or(1).max(1);
        orb.on_ground = number("OnGround").unwrap_or(0) != 0;
        let fallen = data.get("fall_distance").and_then(Tag::as_double);
        orb.fall_distance = fallen.unwrap_or(0.0);
        orb.needs_sync = true;
        orb.saved = Some(Box::new(data.clone()));
        Some(orb)
    }
}

/// What vanilla writes for an orb that nothing has touched, besides what `save` puts.
fn fresh() -> Compound {
    let mut data = Compound::new();
    data.insert("Air", Tag::Short(300));
    data.insert("Fire", Tag::Short(0));
    data.insert("Invulnerable", Tag::Byte(0));
    data.insert("PortalCooldown", Tag::Int(0));
    data
}
