//! An item as the entity files hold it (`Entity.saveWithoutId` and `load`,
//! `ItemEntity.addAdditionalSaveData` and `readAdditionalSaveData`).

use blazerod_nbt::{Compound, Tag};

use super::ItemEntity;
use crate::inventory::{Slot, read_slot};

const ID: &str = "minecraft:item";
/// The bounds that `Entity.load` puts on a position.
pub(crate) const FARTHEST: [f64; 3] = [3.000_051_2e7, 2.0e7, 3.000_051_2e7];
/// Above this on an axis, `Entity.load` drops the velocity of that axis.
pub(crate) const FASTEST: f64 = 10.0;

/// The numbers of a list, if there are `N`.
pub(crate) fn numbers<const N: usize>(tag: Option<&Tag>) -> Option<[f64; N]> {
    let Some(Tag::List(list)) = tag else {
        return None;
    };
    let numbers: Vec<f64> = list.iter().filter_map(Tag::as_double).collect();
    numbers.try_into().ok()
}

/// `setDeltaMovement` of `Entity.load`: an axis too fast is dropped, and a velocity which is not
/// finite altogether.
pub(crate) fn motion(tag: Option<&Tag>) -> [f64; 3] {
    let motion: [f64; 3] = numbers(tag).unwrap_or_default();
    let motion = motion.map(|v| if v.abs() > FASTEST { 0.0 } else { v });
    if motion.iter().all(|v| v.is_finite()) {
        motion
    } else {
        [0.0; 3]
    }
}

/// Yaw and pitch as `setYRot` and `setXRot` take them: what is not finite as a `float` stays 0,
/// and the pitch is within a quarter turn.
pub(crate) fn rotation(tag: Option<&Tag>) -> [f32; 2] {
    let read: [f64; 2] = numbers(tag).unwrap_or_default();
    let [yaw, pitch] = read.map(|angle| Some(angle as f32).filter(|a| a.is_finite()));
    [
        yaw.unwrap_or(0.0),
        pitch.map_or(0.0, |p| (p % 360.0).clamp(-90.0, 90.0)),
    ]
}

/// `UUIDUtil.CODEC`.
pub(crate) fn uuid(tag: Option<&Tag>) -> Option<u128> {
    let Some(Tag::IntArray(words)) = tag else {
        return None;
    };
    let &[a, b, c, d] = words.as_slice() else {
        return None;
    };
    Some(
        [a, b, c, d]
            .iter()
            .fold(0, |id, &word| id << 32 | u128::from(word as u32)),
    )
}

pub(crate) fn words(id: u128) -> Tag {
    Tag::IntArray([96, 64, 32, 0].map(|shift| (id >> shift) as i32).to_vec())
}

/// An item with no health left, which only a file written before such a one was taken out
/// holds.
pub(crate) fn is_ghost(entry: &Compound) -> bool {
    matches!(entry.get("id"), Some(Tag::String(kind)) if kind == ID)
        && entry
            .get("Health")
            .and_then(Tag::as_int)
            .is_some_and(|left| left <= 0)
}

impl ItemEntity {
    /// Puts the list of `Tags` in what will be saved.
    pub(crate) fn set_tags(&mut self, tags: Tag) {
        let saved = self.saved.get_or_insert_with(|| Box::new(fresh()));
        crate::player::put_tags(saved, tags);
    }

    /// The entry of the entity list of its chunk.
    pub(crate) fn save(&self) -> Compound {
        let mut data = match &self.saved {
            Some(saved) => (**saved).clone(),
            None => fresh(),
        };
        let mut put = |key: &str, tag| {
            data.insert(key, tag);
        };
        put("id", Tag::String(ID.into()));
        put("Pos", Tag::List(self.position.map(Tag::Double).to_vec()));
        put("Motion", Tag::List(self.velocity.map(Tag::Double).to_vec()));
        put(
            "Rotation",
            Tag::List(vec![Tag::Float(self.yaw), Tag::Float(self.pitch)]),
        );
        put("fall_distance", Tag::Double(self.fall_distance));
        put("OnGround", Tag::Byte(self.on_ground.into()));
        put("UUID", words(self.uuid));
        put("Age", Tag::Short(self.age as i16));
        put("Fire", Tag::Short(self.fire as i16));
        put("PickupDelay", Tag::Short(self.pickup_delay as i16));
        // Nothing changes them once read: a value we could not read stays.
        if let Some(thrower) = self.thrower {
            put("Thrower", words(thrower));
        }
        if let Some(target) = self.target {
            put("Owner", words(target));
        }
        put("Item", Tag::Compound(self.stack.entry()));
        data
    }

    /// None for what is not an item we can hold: the caller keeps it as it is.
    pub(crate) fn load(id: i32, data: &Compound, new_uuid: u128) -> Option<Self> {
        if !matches!(data.get("id"), Some(Tag::String(kind)) if kind == ID) {
            return None;
        }
        let Slot::Stack(stack) = read_slot(data.get("Item")?) else {
            return None;
        };
        if stack.count <= 0 {
            return None;
        }
        let position: [f64; 3] = numbers(data.get("Pos"))?;
        if !position.iter().all(|n| n.is_finite()) {
            return None;
        }
        let position = std::array::from_fn(|a| position[a].clamp(-FARTHEST[a], FARTHEST[a]));
        let motion = motion(data.get("Motion"));
        let own = uuid(data.get("UUID")).unwrap_or(new_uuid);
        let mut item = Self::new(id, own, position, motion, stack);
        // `getShortOr`.
        let short = |key, or| {
            let number = data.get(key).and_then(Tag::as_int);
            i32::from(number.map_or(or, |number| number as i16))
        };
        [item.yaw, item.pitch] = rotation(data.get("Rotation"));
        item.age = short("Age", 0);
        item.fire = short("Fire", 0);
        item.pickup_delay = short("PickupDelay", 0);
        let no_gravity = data.get("NoGravity").and_then(Tag::as_int);
        item.no_gravity = no_gravity.unwrap_or(0) != 0;
        item.thrower = uuid(data.get("Thrower"));
        item.target = uuid(data.get("Owner"));
        item.on_ground = data.get("OnGround").and_then(Tag::as_int).unwrap_or(0) != 0;
        let fallen = data.get("fall_distance").and_then(Tag::as_double);
        item.fall_distance = fallen.unwrap_or(0.0);
        item.needs_sync = true;
        item.saved = Some(Box::new(data.clone()));
        Some(item)
    }
}

/// What vanilla writes for an item that nothing has touched, besides what `save` puts.
pub(super) fn fresh() -> Compound {
    let mut data = Compound::new();
    data.insert("Air", Tag::Short(300));
    data.insert("Fire", Tag::Short(0));
    data.insert("Health", Tag::Short(5));
    data.insert("Invulnerable", Tag::Byte(0));
    data.insert("PortalCooldown", Tag::Int(0));
    data
}

#[cfg(test)]
mod tests;
