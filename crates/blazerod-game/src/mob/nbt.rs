//! A creature as the entity files hold it (`Entity.saveWithoutId` and `load`, then those of
//! `LivingEntity`, `Mob`, `AgeableMob`, `Animal` and the species).

use blazerod_data::synced::SyncedRegistry;
use blazerod_nbt::{Compound, Tag};

use super::{Mob, Species};
use crate::item_entity::nbt::{FARTHEST, motion, numbers, rotation, uuid, words};

/// The modifier `finalizeSpawn` draws on the follow range.
const SPAWN_BONUS: &str = "minecraft:random_spawn_bonus";

fn attribute(name: &str, base: f64) -> Compound {
    let mut entry = Compound::new();
    entry.insert("id", Tag::String(name.into()));
    entry.insert("base", Tag::Double(base));
    entry
}

/// What vanilla writes for a creature that nothing has touched, besides what `save` puts.
pub(super) fn fresh(species: &Species) -> Compound {
    let mut data = Compound::new();
    data.insert("id", Tag::String(species.kind.name().into()));
    let attributes = [
        attribute("minecraft:follow_range", 16.0),
        attribute("minecraft:movement_speed", species.speed),
    ];
    data.insert(
        "attributes",
        Tag::List(attributes.map(Tag::Compound).to_vec()),
    );
    let mut brain = Compound::new();
    brain.insert("memories", Tag::Compound(Compound::new()));
    data.insert("Brain", Tag::Compound(brain));
    for key in ["Invulnerable", "CanPickUpLoot", "PersistenceRequired"] {
        data.insert(key, Tag::Byte(0));
    }
    data.insert("FallFlying", Tag::Byte(0));
    for key in ["HurtTime", "DeathTime"] {
        data.insert(key, Tag::Short(0));
    }
    data.insert("AbsorptionAmount", Tag::Float(0.0));
    for key in [
        "PortalCooldown",
        "current_impulse_context_reset_grace_time",
        "InLove",
        "ForcedAge",
    ] {
        data.insert(key, Tag::Int(0));
    }
    data.insert("Fire", Tag::Short(0));
    data.insert("Air", Tag::Short(300));
    data
}

fn name(registry: &SyncedRegistry, rank: u16) -> Option<&'static str> {
    registry.registry.entries.get(usize::from(rank)).copied()
}

impl Mob {
    /// The entry of the entity list of its chunk.
    pub(crate) fn save(&self) -> Compound {
        let mut data = (*self.data).clone();
        let mut put = |key: &str, tag| {
            data.insert(key, tag);
        };
        put("Pos", Tag::List(self.position.map(Tag::Double).to_vec()));
        put("Motion", Tag::List(self.velocity.map(Tag::Double).to_vec()));
        put(
            "Rotation",
            Tag::List(vec![Tag::Float(self.yaw), Tag::Float(self.pitch)]),
        );
        put("fall_distance", Tag::Double(self.fall_distance));
        put("OnGround", Tag::Byte(self.on_ground.into()));
        put("UUID", words(self.uuid));
        put("Health", Tag::Float(self.health));
        put("Age", Tag::Int(self.age));
        put("AgeLocked", Tag::Byte(self.age_locked.into()));
        put("LeftHanded", Tag::Byte(self.left_handed.into()));
        if let Some(variant) = name(self.species.variants.0, self.variant) {
            put("variant", Tag::String(variant.into()));
        }
        if let Some(sound) = name(self.species.sounds.0, self.sound) {
            put("sound_variant", Tag::String(sound.into()));
        }
        data
    }

    /// None for what is not a creature we can hold: the caller keeps it as it is. A creature with
    /// passengers is one: their entries stay in its own.
    pub(crate) fn load(id: i32, data: &Compound, new_uuid: u128) -> Option<Self> {
        let Some(Tag::String(kind)) = data.get("id") else {
            return None;
        };
        let species = Species::of(&kind.to_string_lossy())?;
        let position: [f64; 3] = match data.get("Pos") {
            Some(pos) => numbers(Some(pos))?,
            None => [0.0; 3],
        };
        if !position.iter().all(|n| n.is_finite()) {
            return None;
        }
        let position = std::array::from_fn(|a| position[a].clamp(-FARTHEST[a], FARTHEST[a]));
        let own = uuid(data.get("UUID")).unwrap_or(new_uuid);
        let mut mob = Self::new(species, id, own, position);
        mob.velocity = motion(data.get("Motion"));
        [mob.yaw, mob.pitch] = rotation(data.get("Rotation"));
        mob.head_yaw = mob.yaw;
        // What the file says replaces what is new, and the rest stays.
        for (key, value) in data.iter() {
            mob.data.insert(key.clone(), value.clone());
        }
        let number = |key| data.get(key).and_then(Tag::as_double);
        let flag = |key| data.get(key).and_then(Tag::as_int).unwrap_or(0) != 0;
        let health = number("Health").map(|health| health as f32);
        if let Some(health) = health.filter(|health| health.is_finite()) {
            mob.health = health.clamp(0.0, species.max_health as f32);
        }
        mob.fall_distance = number("fall_distance")
            .filter(|n| n.is_finite())
            .unwrap_or(0.0);
        mob.on_ground = flag("OnGround");
        mob.age_locked = flag("AgeLocked");
        mob.left_handed = flag("LeftHanded");
        mob.no_ai = flag("NoAI");
        mob.no_gravity = flag("NoGravity");
        mob.set_age(data.get("Age").and_then(Tag::as_int).unwrap_or(0));
        // An entry unknown to the registry leaves the default.
        let rank = |key, registry: &SyncedRegistry| {
            let Some(Tag::String(name)) = data.get(key) else {
                return None;
            };
            let name = name.to_string_lossy();
            let full = if name.contains(':') {
                name
            } else {
                format!("minecraft:{name}")
            };
            registry.registry.id(&full)
        };
        mob.variant = rank("variant", species.variants.0).unwrap_or(mob.variant);
        mob.sound = rank("sound_variant", species.sounds.0).unwrap_or(mob.sound);
        Some(mob)
    }

    /// The attributes, as `AttributeInstance.Packed` holds them.
    pub(crate) fn attributes(&self) -> Option<&Tag> {
        self.data.get("attributes")
    }

    pub(crate) fn tag(&self, key: &str) -> Option<&Tag> {
        self.data.get(key)
    }

    /// The bonus on the follow range which `Mob.finalizeSpawn` draws.
    pub(crate) fn set_spawn_bonus(&mut self, amount: f64) {
        let mut bonus = Compound::new();
        bonus.insert("id", Tag::String(SPAWN_BONUS.into()));
        bonus.insert("amount", Tag::Double(amount));
        bonus.insert("operation", Tag::String("add_multiplied_base".into()));
        let mut follow = attribute("minecraft:follow_range", 16.0);
        follow.insert("modifiers", Tag::List(vec![Tag::Compound(bonus)]));
        let speed = attribute("minecraft:movement_speed", self.species.speed);
        let list = vec![Tag::Compound(follow), Tag::Compound(speed)];
        self.data.insert("attributes", Tag::List(list));
    }
}
