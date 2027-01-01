//! A fireball in the entity list of its chunk.

use blazerod_data::EntityType;
use blazerod_nbt::{Compound, Tag};

use super::{ACCELERATION, Fireball};
use crate::item_entity::nbt::{FARTHEST, motion, numbers, rotation, uuid, words};

/// What vanilla writes for a projectile that nothing has touched, besides what `save` puts.
fn fresh() -> Compound {
    let mut data = Compound::new();
    data.insert("Air", Tag::Short(300));
    data.insert("Invulnerable", Tag::Byte(0));
    data.insert("PortalCooldown", Tag::Int(0));
    data.insert("fall_distance", Tag::Double(0.0));
    let mut item = Compound::new();
    item.insert("id", Tag::String("minecraft:fire_charge".into()));
    item.insert("count", Tag::Int(1));
    data.insert("Item", Tag::Compound(item));
    // It burns as long as it flies.
    data.insert("Fire", Tag::Short(20));
    data
}

/// The same for a wither skull, which neither burns nor is an item.
fn fresh_skull() -> Compound {
    let mut data = Compound::new();
    data.insert("Air", Tag::Short(300));
    data.insert("Fire", Tag::Short(0));
    data.insert("Invulnerable", Tag::Byte(0));
    data.insert("PortalCooldown", Tag::Int(0));
    data.insert("fall_distance", Tag::Double(0.0));
    data
}

crate::entities::described::kept!(Fireball, fresh);

impl Fireball {
    /// The entry of the entity list of its chunk.
    pub(crate) fn save(&self) -> Compound {
        let mut data = match &self.saved {
            Some(saved) => (**saved).clone(),
            None if self.kind == EntityType::WITHER_SKULL => fresh_skull(),
            None => fresh(),
        };
        let mut put = |key: &str, tag| {
            data.insert(key, tag);
        };
        put("id", Tag::String(self.kind.name().into()));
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
        put("acceleration_power", Tag::Double(self.acceleration));
        if self.kind == EntityType::WITHER_SKULL {
            put("dangerous", Tag::Byte(self.dangerous.into()));
        } else if self.kind == EntityType::FIREBALL {
            put("ExplosionPower", Tag::Byte(self.power));
        }
        data
    }

    /// None for what is not a fireball: the caller keeps it as it is.
    pub(crate) fn load(id: i32, data: &Compound, new_uuid: u128) -> Option<Self> {
        let Some(Tag::String(name)) = data.get("id") else {
            return None;
        };
        let name = name.to_string_lossy();
        let kind = [
            EntityType::SMALL_FIREBALL,
            EntityType::FIREBALL,
            EntityType::WITHER_SKULL,
        ]
        .into_iter()
        .find(|kind| kind.name() == name)?;
        let position: [f64; 3] = numbers(data.get("Pos"))?;
        if !position.iter().all(|n| n.is_finite()) {
            return None;
        }
        let position = std::array::from_fn(|a| position[a].clamp(-FARTHEST[a], FARTHEST[a]));
        let own = uuid(data.get("UUID")).unwrap_or(new_uuid);
        let mut ball = Self::new(id, own, kind, position);
        ball.velocity = motion(data.get("Motion"));
        [ball.yaw, ball.pitch] = rotation(data.get("Rotation"));
        let number = |key| data.get(key).and_then(Tag::as_int);
        ball.on_ground = number("OnGround").unwrap_or(0) != 0;
        ball.owner = uuid(data.get("Owner"));
        ball.left_owner = number("LeftOwner").unwrap_or(0) != 0;
        ball.ticks = u32::from(number("HasBeenShot").unwrap_or(0) != 0);
        ball.acceleration = data
            .get("acceleration_power")
            .and_then(Tag::as_double)
            .filter(|power| power.is_finite())
            .unwrap_or(ACCELERATION);
        // `getByteOr`.
        ball.power = number("ExplosionPower").map_or(1, |power| power as i8);
        ball.dangerous = number("dangerous").unwrap_or(0) != 0;
        ball.needs_sync = true;
        ball.saved = Some(Box::new(data.clone()));
        Some(ball)
    }
}
