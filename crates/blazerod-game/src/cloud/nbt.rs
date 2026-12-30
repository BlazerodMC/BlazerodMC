//! A cloud in the entity list of its chunk.

use blazerod_data::EntityType;
use blazerod_nbt::{Compound, Tag};

use super::{Cloud, DELAY, FOREVER, RADIUS, WAIT};
use crate::item_entity::nbt::{FARTHEST, numbers, uuid, words};

crate::entities::described::kept!(Cloud, Compound::new);

impl Cloud {
    /// The entry of the entity list of its chunk.
    pub(crate) fn save(&self) -> Compound {
        let mut data = self
            .saved
            .as_ref()
            .map_or_else(Compound::new, |saved| (**saved).clone());
        let mut put = |key: &str, tag| {
            data.insert(key, tag);
        };
        let kind = EntityType::AREA_EFFECT_CLOUD;
        put("id", Tag::String(kind.name().into()));
        put("Pos", Tag::List(self.position.map(Tag::Double).to_vec()));
        put("UUID", words(self.uuid));
        put("Age", Tag::Int(self.age));
        put("Duration", Tag::Int(self.duration));
        put("WaitTime", Tag::Int(self.wait));
        put("ReapplicationDelay", Tag::Int(self.reapplication));
        put("DurationOnUse", Tag::Int(self.duration_on_use));
        put("RadiusOnUse", Tag::Float(self.radius_on_use));
        put("RadiusPerTick", Tag::Float(self.radius_per_tick));
        put("Radius", Tag::Float(self.radius));
        if let Some(owner) = self.owner {
            put("Owner", words(owner));
        }
        if let Some(contents) = &self.contents {
            put("potion_contents", contents.clone());
        }
        if self.scale != 1.0 {
            put("potion_duration_scale", Tag::Float(self.scale));
        }
        data
    }

    /// None for what is not a cloud we can hold: the caller keeps it as it is.
    pub(crate) fn load(id: i32, data: &Compound, new_uuid: u128) -> Option<Self> {
        let Some(Tag::String(name)) = data.get("id") else {
            return None;
        };
        if name.to_string_lossy() != EntityType::AREA_EFFECT_CLOUD.name() {
            return None;
        }
        let position: [f64; 3] = numbers(data.get("Pos"))?;
        if !position.iter().all(|n| n.is_finite()) {
            return None;
        }
        let position = std::array::from_fn(|a| position[a].clamp(-FARTHEST[a], FARTHEST[a]));
        let own = uuid(data.get("UUID")).unwrap_or(new_uuid);
        let mut cloud = Self::new(id, own, position);
        let int = |key, other| data.get(key).and_then(Tag::as_int).unwrap_or(other);
        let float = |key, other: f32| data.get(key).and_then(Tag::as_float).unwrap_or(other);
        let finite = |value: f32| if value.is_finite() { value } else { 0.0 };
        cloud.age = int("Age", 0);
        cloud.duration = int("Duration", FOREVER);
        cloud.wait = int("WaitTime", WAIT);
        cloud.reapplication = int("ReapplicationDelay", DELAY);
        cloud.duration_on_use = int("DurationOnUse", 0);
        cloud.radius_on_use = finite(float("RadiusOnUse", 0.0));
        cloud.radius_per_tick = finite(float("RadiusPerTick", 0.0));
        cloud.set_radius(float("Radius", RADIUS));
        cloud.owner = uuid(data.get("Owner"));
        cloud.hold(data.get("potion_contents").cloned());
        cloud.scale = float("potion_duration_scale", 1.0);
        cloud.waiting = false;
        cloud.dirty = false;
        cloud.saved = Some(Box::new(data.clone()));
        Some(cloud)
    }
}
