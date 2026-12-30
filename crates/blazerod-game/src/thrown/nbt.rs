//! A thrown item in the entity list of its chunk.

use blazerod_nbt::{Compound, Tag};

use super::{KINDS, Thrown};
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

crate::entities::described::kept!(Thrown, fresh);

impl Thrown {
    /// The entry of the entity list of its chunk.
    pub(crate) fn save(&self) -> Compound {
        let mut data = match &self.saved {
            Some(saved) => (**saved).clone(),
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
        put("Item", Tag::Compound(self.stack.entry()));
        data
    }

    /// None for what is not a projectile we can hold: the caller keeps it as it is.
    pub(crate) fn load(id: i32, data: &Compound, new_uuid: u128) -> Option<Self> {
        let Some(Tag::String(name)) = data.get("id") else {
            return None;
        };
        let name = name.to_string_lossy();
        let &(kind, default) = KINDS.iter().find(|(kind, _)| kind.name() == name)?;
        let position: [f64; 3] = numbers(data.get("Pos"))?;
        if !position.iter().all(|n| n.is_finite()) {
            return None;
        }
        let position = std::array::from_fn(|a| position[a].clamp(-FARTHEST[a], FARTHEST[a]));
        let stack = match data.get("Item").map(read_slot) {
            // `setItem` keeps one.
            Some(Slot::Stack(stack)) if stack.count > 0 => stack.with_count(1),
            _ => Stack::plain(default, 1),
        };
        let own = uuid(data.get("UUID")).unwrap_or(new_uuid);
        let mut thrown = Self::new(id, own, kind, position, stack);
        thrown.velocity = motion(data.get("Motion"));
        [thrown.yaw, thrown.pitch] = rotation(data.get("Rotation"));
        let number = |key| data.get(key).and_then(Tag::as_int);
        thrown.on_ground = number("OnGround").unwrap_or(0) != 0;
        thrown.owner = uuid(data.get("Owner"));
        thrown.ticks = u32::from(number("HasBeenShot").unwrap_or(0) != 0);
        thrown.left_owner = number("LeftOwner").unwrap_or(0) != 0;
        thrown.needs_sync = true;
        thrown.saved = Some(Box::new(data.clone()));
        Some(thrown)
    }
}
