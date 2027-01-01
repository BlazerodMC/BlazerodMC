//! An armor stand in the entity list of its chunk.

use blazerod_data::EntityType;
use blazerod_nbt::{Compound, Tag};

use super::{ArmorStand, HEALTH, Pose, STANDING};
use crate::inventory::{Slot, read_slot};
use crate::item_entity::nbt::{FARTHEST, motion, numbers, uuid, words};

/// The names of `equipment`, by the places of the stand.
const PLACES: [&str; 6] = ["head", "chest", "legs", "feet", "mainhand", "offhand"];
/// Those of the parts of `Pose`, in the order of [`Pose`].
const PARTS: [&str; 6] = ["Head", "Body", "LeftArm", "RightArm", "LeftLeg", "RightLeg"];

/// `Rotations`: less than a full turn, and nothing for what is not a number.
fn turn(angle: f32) -> f32 {
    if angle.is_finite() {
        angle % 360.0
    } else {
        0.0
    }
}

fn pose(saved: Option<&Tag>) -> Pose {
    let mut pose = STANDING;
    let Some(Tag::Compound(saved)) = saved else {
        return pose;
    };
    for (part, name) in pose.iter_mut().zip(PARTS) {
        let Some(Tag::List(angles)) = saved.get(name) else {
            continue;
        };
        let angles: Vec<f32> = angles.iter().filter_map(Tag::as_float).collect();
        if let [x, y, z] = angles[..] {
            *part = [x, y, z].map(turn);
        }
    }
    pose
}

impl ArmorStand {
    /// The entry of the entity list of its chunk.
    pub(crate) fn save(&self) -> Compound {
        let mut data = self
            .saved
            .as_ref()
            .map_or_else(Compound::new, |saved| (**saved).clone());
        let mut put = |key: &str, tag| {
            data.insert(key, tag);
        };
        put("id", Tag::String(EntityType::ARMOR_STAND.name().into()));
        put("Pos", Tag::List(self.position.map(Tag::Double).to_vec()));
        put("Motion", Tag::List(self.velocity.map(Tag::Double).to_vec()));
        put("OnGround", Tag::Byte(self.on_ground.into()));
        put("UUID", words(self.uuid));
        let rotation = [self.yaw, 0.0].map(Tag::Float);
        put("Rotation", Tag::List(rotation.to_vec()));
        put("Invisible", Tag::Byte(self.invisible.into()));
        put("Small", Tag::Byte(self.small.into()));
        put("ShowArms", Tag::Byte(self.show_arms.into()));
        put("DisabledSlots", Tag::Int(self.disabled));
        put("NoBasePlate", Tag::Byte(self.no_base_plate.into()));
        put("Marker", Tag::Byte(self.marker.into()));
        put("NoGravity", Tag::Byte(self.no_gravity.into()));
        put("Fire", Tag::Short(self.fire as i16));
        put("Health", Tag::Float(self.health));
        let mut parts = Compound::new();
        for ((part, standing), name) in self.pose.iter().zip(STANDING).zip(PARTS) {
            if *part != standing {
                parts.insert(name, Tag::List(part.map(Tag::Float).to_vec()));
            }
        }
        put("Pose", Tag::Compound(parts));
        let mut worn = Compound::new();
        // What could not be read is written back as it was.
        if let Some(Tag::Compound(read)) = self.saved.as_ref().and_then(|s| s.get("equipment")) {
            for name in PLACES {
                if let Some(entry) = read.get(name)
                    && matches!(read_slot(entry), Slot::Unreadable(_))
                {
                    worn.insert(name, entry.clone());
                }
            }
        }
        for (stack, name) in self.equipment.iter().zip(PLACES) {
            if let Some(stack) = stack {
                worn.insert(name, Tag::Compound(stack.entry()));
            }
        }
        put("equipment", Tag::Compound(worn));
        data
    }

    /// None for what is not an armor stand: the caller keeps it as it is.
    pub(crate) fn load(id: i32, data: &Compound, new_uuid: u128) -> Option<Self> {
        let Some(Tag::String(name)) = data.get("id") else {
            return None;
        };
        if name.to_string_lossy() != EntityType::ARMOR_STAND.name() {
            return None;
        }
        let position: [f64; 3] = numbers(data.get("Pos"))?;
        if !position.iter().all(|n| n.is_finite()) {
            return None;
        }
        let position = std::array::from_fn(|a| position[a].clamp(-FARTHEST[a], FARTHEST[a]));
        let own = uuid(data.get("UUID")).unwrap_or(new_uuid);
        let mut stand = Self::new(id, own, position);
        stand.velocity = motion(data.get("Motion"));
        if let Some(Tag::List(angles)) = data.get("Rotation") {
            stand.yaw = turn(angles.first().and_then(Tag::as_float).unwrap_or(0.0));
        }
        let set = |key: &str| data.get(key).and_then(Tag::as_int).unwrap_or(0) != 0;
        stand.on_ground = set("OnGround");
        stand.invisible = set("Invisible");
        stand.small = set("Small");
        stand.show_arms = set("ShowArms");
        stand.no_base_plate = set("NoBasePlate");
        stand.marker = set("Marker");
        stand.no_gravity = set("NoGravity");
        let fire = data.get("Fire").and_then(Tag::as_int).unwrap_or(0);
        stand.fire = fire.clamp(0, i16::MAX.into());
        let health = data.get("Health").and_then(Tag::as_float);
        stand.health = health.filter(|h| h.is_finite()).unwrap_or(HEALTH);
        stand.health = stand.health.clamp(0.0, HEALTH);
        stand.disabled = data.get("DisabledSlots").and_then(Tag::as_int).unwrap_or(0);
        stand.pose = pose(data.get("Pose"));
        if let Some(Tag::Compound(worn)) = data.get("equipment") {
            for (place, name) in stand.equipment.iter_mut().zip(PLACES) {
                if let Some(Slot::Stack(stack)) = worn.get(name).map(read_slot) {
                    *place = Some(stack);
                }
            }
        }
        stand.saved = Some(Box::new(data.clone()));
        stand.resize();
        Some(stand)
    }
}
