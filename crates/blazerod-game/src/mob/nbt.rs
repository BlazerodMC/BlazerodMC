//! A creature as the entity files hold it (`Entity.saveWithoutId` and `load`, then those of
//! `LivingEntity`, `Mob`, `AgeableMob`, `Animal` and the species).

use blazerod_data::EntityType;
use blazerod_data::synced::SyncedRegistry;
use blazerod_nbt::{Compound, Tag};

use super::convert::Tracker;
use super::{Mob, Species};
use crate::effect::Effects;
use crate::game::LEVELS;
use crate::item_entity::nbt::{FARTHEST, motion, numbers, rotation, uuid, words};

/// The memory of whom a piglin is angry at.
const ANGRY: &str = "minecraft:angry_at";
/// The modifier `finalizeSpawn` draws on the follow range.
const SPAWN_BONUS: &str = "minecraft:random_spawn_bonus";
/// The memories of the points a villager holds.
const HOME: &str = "minecraft:home";
const JOB: &str = "minecraft:job_site";
const POTENTIAL: &str = "minecraft:potential_job_site";

fn compound(tag: Option<&Tag>) -> Compound {
    match tag {
        Some(Tag::Compound(data)) => data.clone(),
        _ => Compound::new(),
    }
}

fn position_of(tag: &Tag) -> Option<[i32; 3]> {
    match tag {
        Tag::IntArray(at) => at.as_slice().try_into().ok(),
        _ => None,
    }
}

/// The point of the memory `key`, and the rank in `LEVELS` of its dimension.
fn memory(data: &Compound, key: &str) -> Option<([i32; 3], usize)> {
    let memories = compound(compound(data.get("Brain")).get("memories"));
    let at = compound(compound(memories.get(key)).get("value"));
    let Some(Tag::String(name)) = at.get("dimension") else {
        return None;
    };
    let name = name.to_string_lossy();
    let dimension = LEVELS.iter().position(|&level| level == name)?;
    Some((at.get("pos").and_then(position_of)?, dimension))
}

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
        attribute("minecraft:follow_range", species.follow_range),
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
    for key in ["PortalCooldown", "current_impulse_context_reset_grace_time"] {
        data.insert(key, Tag::Int(0));
    }
    data.insert("Fire", Tag::Short(0));
    data.insert("Air", Tag::Short(300));
    // `AbstractPiglin` picks things up from the start.
    if matches!(species.kind, EntityType::PIGLIN | EntityType::PIGLIN_BRUTE) {
        data.insert("CanPickUpLoot", Tag::Byte(1));
    }
    data
}

fn name(registry: &SyncedRegistry, rank: u16) -> Option<&'static str> {
    registry.registry.entries.get(usize::from(rank)).copied()
}

/// The rank in `registry` of the entry which `tag` names.
fn known(registry: &SyncedRegistry, tag: &Tag) -> Option<u16> {
    let Tag::String(name) = tag else {
        return None;
    };
    let name = name.to_string_lossy();
    if name.contains(':') {
        registry.registry.id(&name)
    } else {
        registry.registry.id(&format!("minecraft:{name}"))
    }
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
        put("PersistenceRequired", Tag::Byte(self.persistent.into()));
        put("UUID", words(self.uuid));
        put("Health", Tag::Float(self.health));
        let held = |n: i32| i16::try_from(n).unwrap_or(if n < 0 { i16::MIN } else { i16::MAX });
        put("Air", Tag::Short(held(self.air)));
        // What a hoglin always writes; the values read are kept.
        if self.species.kind == EntityType::HOGLIN {
            for (key, tag) in [
                ("IsImmuneToZombification", Tag::Byte(0)),
                ("TimeInOverworld", Tag::Int(0)),
                ("CannotBeHunted", Tag::Byte(0)),
            ] {
                if self.tag(key).is_none() {
                    put(key, tag);
                }
            }
        }
        if self.saddle().is_some() {
            put("item_based_steering", Tag::Compound(self.steering.save()));
        }
        if self.is_shulker() {
            for (key, tag) in self.shell_tags() {
                put(key, tag);
            }
        }
        put("Fire", Tag::Short(held(self.fire)));
        let short = |ticks: u32| Tag::Short(i16::try_from(ticks).unwrap_or(i16::MAX));
        put("HurtTime", short(self.hurt_time));
        put("DeathTime", short(self.death_time));
        if self.species.ages() {
            put("Age", Tag::Int(self.age));
            put("AgeLocked", Tag::Byte(self.age_locked.into()));
            put("ForcedAge", Tag::Int(self.forced_age));
            put("InLove", Tag::Int(self.love));
            if let Some(cause) = self.love_cause {
                put("LoveCause", words(cause));
            }
        }
        put("LeftHanded", Tag::Byte(self.left_handed.into()));
        if self.species.lays.is_some() {
            put("EggLayTime", Tag::Int(self.egg_time));
        }
        if self.species.wool {
            put("Color", Tag::Byte(self.color() as i8));
            put("Sheared", Tag::Byte(self.shorn().into()));
        }
        if self.species.kind == EntityType::ENDERMITE {
            put("Lifetime", Tag::Int(self.lifetime));
        }
        if let Some(state) = self.enderman.carried {
            put("carriedBlockState", crate::arrow::nbt::state_tag(state));
        }
        if self.neutral() {
            let end = if self.anger.end > 0 {
                self.anger.end
            } else {
                -1
            };
            put("anger_end_time", Tag::Long(end));
            if let Some(at) = self.anger.at {
                put("angry_at", words(at));
            }
        }
        if self.species.kind == EntityType::BOGGED {
            put("sheared", Tag::Byte(self.shorn().into()));
        }
        if let Some(size) = self.cube_size() {
            put("Size", Tag::Int(i32::from(size) - 1));
            put("wasOnGround", Tag::Byte(self.cube.was_on_ground.into()));
        }
        if self.is_dragon() {
            put("DragonPhase", Tag::Int(self.dragon.phase));
            put("DragonDeathTime", Tag::Int(self.dragon.dying));
            put(
                "sitting_damage_received",
                Tag::Float(self.dragon.sat_through),
            );
        }
        if self.is_wither() {
            put("Invul", Tag::Int(self.wither.birth));
        }
        if self.is_ghast() {
            put("ExplosionPower", Tag::Byte(self.ghast.power));
        }
        if self.species.young_flag {
            put("IsBaby", Tag::Byte(self.baby().into()));
        }
        for (conversion, tracker) in self.species.conversions().iter().zip(&self.converting) {
            put(conversion.tags[0], Tag::Int(tracker.afflicted));
            put(conversion.tags[1], Tag::Int(tracker.left.unwrap_or(-1)));
        }
        let looks = self.species.variants.iter().flat_map(|variants| {
            [
                ("variant", variants.looks.0, self.variant),
                ("sound_variant", variants.voices.0, self.sound),
            ]
        });
        for (key, registry, rank) in looks {
            let unknown = data
                .get(key)
                .is_some_and(|tag| known(registry, tag).is_none());
            if let Some(name) = name(registry, rank).filter(|_| !unknown) {
                data.insert(key, Tag::String(name.into()));
            }
        }
        if self.piglin_kind() {
            self.save_anger(&mut data);
        }
        if let Some(effects) = self.effects.write() {
            data.insert("active_effects", effects);
        }
        // A villager's bed, job and home, and a brute's home.
        if self.villager() || self.brute() {
            self.save_bed(&mut data);
        }
        data
    }

    /// `sleeping_pos` and the memories of what it holds, as they are now.
    fn save_bed(&self, data: &mut Compound) {
        let mut kept = Compound::new();
        for (name, value) in data.iter() {
            if name.as_bytes() != b"sleeping_pos" {
                kept.insert(name.clone(), value.clone());
            }
        }
        *data = kept;
        if let Some(bed) = self.asleep {
            data.insert("sleeping_pos", Tag::IntArray(bed.to_vec()));
        }
        let mut brain = compound(data.get("Brain"));
        let old = compound(brain.get("memories"));
        let mut memories = Compound::new();
        let held = [
            (HOME, self.brain.home, self.brain.home_in),
            (JOB, self.brain.job, self.brain.job_in),
            (POTENTIAL, self.brain.potential, self.brain.potential_in),
        ];
        for (name, value) in old.iter() {
            if !held.iter().any(|one| name.as_bytes() == one.0.as_bytes()) {
                memories.insert(name.clone(), value.clone());
            }
        }
        for (key, point, dimension) in held {
            let Some(point) = point else {
                continue;
            };
            let mut at = Compound::new();
            at.insert("dimension", Tag::String(LEVELS[dimension].into()));
            at.insert("pos", Tag::IntArray(point.to_vec()));
            let mut memory = Compound::new();
            memory.insert("value", Tag::Compound(at));
            memories.insert(key, Tag::Compound(memory));
        }
        brain.insert("memories", Tag::Compound(memories));
        data.insert("Brain", Tag::Compound(brain));
    }

    /// The `angry_at` memory of a piglin of either kind, with the ticks it has left.
    fn save_anger(&self, data: &mut Compound) {
        let mut brain = compound(data.get("Brain"));
        let mut memories = Compound::new();
        for (name, value) in compound(brain.get("memories")).iter() {
            if name.as_bytes() != ANGRY.as_bytes() {
                memories.insert(name.clone(), value.clone());
            }
        }
        if let (Some(at), Some(left)) = (self.brain.angry_at.get(), self.brain.angry_at.left()) {
            let mut memory = Compound::new();
            memory.insert("value", words(at));
            memory.insert("ttl", Tag::Long(left.into()));
            memories.insert(ANGRY, Tag::Compound(memory));
        }
        brain.insert("memories", Tag::Compound(memories));
        data.insert("Brain", Tag::Compound(brain));
    }

    /// None for what is not a creature we can hold: the caller keeps it as it is.
    pub(crate) fn load(id: i32, data: &Compound, new_uuid: u128) -> Option<Self> {
        let Some(Tag::String(kind)) = data.get("id") else {
            return None;
        };
        let species = Species::of(&kind.to_string_lossy())?;
        // Its riders would go with it when it is removed: not ours until they are spawned.
        if data.get("Passengers").is_some() {
            return None;
        }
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
        mob.control.body_yaw = mob.yaw;
        // Before the file's own attributes, which have the last word.
        let size = data.get("Size").and_then(Tag::as_int).unwrap_or(0);
        mob.set_size(size.saturating_add(1));
        // What the file says replaces what is new, and the rest stays.
        // The effects are written from what is held, and not at all once there are none.
        for (key, value) in data.iter().filter(|e| e.0.as_bytes() != b"active_effects") {
            mob.data.insert(key.clone(), value.clone());
        }
        let number = |key| data.get(key).and_then(Tag::as_double);
        let flag = |key| data.get(key).and_then(Tag::as_int).unwrap_or(0) != 0;
        mob.persistent = flag("PersistenceRequired");
        // As vanilla: the modifiers of the effects are those which the attributes hold.
        mob.effects = Effects::read(data.get("active_effects"));
        // `setHealth`: within the maximum which the entry's own attributes make, which is also
        // the health of an entry without one.
        let most = mob.max_health();
        let health = number("Health").map(|health| health as f32);
        let health = health.filter(|health| health.is_finite());
        mob.health = health.unwrap_or(most).clamp(0.0, most);
        let ticks = |key| {
            let ticks = data.get(key).and_then(Tag::as_int).unwrap_or(0);
            u32::try_from(ticks).unwrap_or(0)
        };
        (mob.hurt_time, mob.death_time) = (ticks("HurtTime"), ticks("DeathTime"));
        let short = |key, or| data.get(key).and_then(Tag::as_int).unwrap_or(or);
        (mob.air, mob.fire) = (short("Air", mob.air), short("Fire", 0));
        mob.fall_distance = number("fall_distance")
            .filter(|n| n.is_finite())
            .unwrap_or(0.0);
        mob.on_ground = flag("OnGround");
        mob.left_handed = flag("LeftHanded");
        mob.no_ai = flag("NoAI");
        mob.no_gravity = flag("NoGravity");
        mob.cube.was_on_ground = flag("wasOnGround");
        if mob.is_dragon() {
            let number = |key| data.get(key).and_then(Tag::as_int);
            if let Some(phase) = number("DragonPhase").filter(|phase| (0..=10).contains(phase)) {
                mob.dragon.phase = phase;
            }
            mob.dragon.dying = number("DragonDeathTime").unwrap_or(0).max(0);
            let sat = data.get("sitting_damage_received").and_then(Tag::as_double);
            mob.dragon.sat_through = sat.filter(|sat| sat.is_finite()).unwrap_or(0.0) as f32;
        }
        if mob.is_wither() {
            let birth = data.get("Invul").and_then(Tag::as_int);
            mob.wither.birth = birth.unwrap_or(0).max(0);
        }
        if mob.is_ghast() {
            let power = data.get("ExplosionPower").and_then(Tag::as_int);
            mob.ghast.power = power.map_or(1, |power| power as i8);
        }
        if species.ages() {
            mob.age_locked = flag("AgeLocked");
            (mob.forced_age, mob.love) = (short("ForcedAge", 0), short("InLove", 0));
            mob.love_cause = uuid(data.get("LoveCause"));
            mob.set_age(data.get("Age").and_then(Tag::as_int).unwrap_or(0));
        }
        mob.steering.load(data.get("item_based_steering"));
        if mob.is_shulker() {
            let tag = |key: &str| data.get(key).and_then(Tag::as_int).map(i64::from);
            mob.shell.load(tag);
        }
        if species.young_flag && flag("IsBaby") {
            mob.set_age(-1);
        }
        for (at, conversion) in species.conversions().iter().enumerate() {
            let left = short(conversion.tags[1], -1);
            mob.converting[at] = Tracker {
                afflicted: short(conversion.tags[0], 0),
                left: (left != -1).then_some(left),
            };
        }
        if let Some(time) = data.get("EggLayTime").and_then(Tag::as_int) {
            mob.egg_time = time;
        }
        if species.wool {
            let color = data.get("Color").and_then(Tag::as_int).unwrap_or(0);
            // Vanilla takes white for a number no colour has.
            mob.set_color(u8::try_from(color).ok().filter(|&c| c < 16).unwrap_or(0));
            mob.set_shorn(flag("Sheared"));
        }
        if species.kind == EntityType::ENDERMITE {
            mob.lifetime = data.get("Lifetime").and_then(Tag::as_int).unwrap_or(0);
        }
        if mob.is_enderman() {
            let carried = data.get("carriedBlockState");
            let carried = carried.and_then(crate::arrow::nbt::state_of);
            mob.enderman.carried = carried.filter(|state| !state.air());
        }
        if mob.neutral() {
            mob.anger.end = match data.get("anger_end_time") {
                Some(&Tag::Long(end)) => end,
                _ => -1,
            };
            mob.anger.at = uuid(data.get("angry_at"));
        }
        if species.kind == EntityType::BOGGED {
            mob.set_shorn(flag("sheared"));
        }
        if mob.villager() || mob.brute() {
            mob.asleep = data.get("sleeping_pos").and_then(position_of);
            if let Some((bed, dimension)) = memory(data, HOME) {
                (mob.brain.home, mob.brain.home_in) = (Some(bed), dimension);
            }
            if let Some((site, dimension)) = memory(data, JOB) {
                (mob.brain.job, mob.brain.job_in) = (Some(site), dimension);
            }
            if let Some((site, dimension)) = memory(data, POTENTIAL) {
                (mob.brain.potential, mob.brain.potential_in) = (Some(site), dimension);
            }
        }
        if mob.piglin_kind() {
            let memories = compound(compound(data.get("Brain")).get("memories"));
            let angry = compound(memories.get(ANGRY));
            let left = angry.get("ttl").and_then(Tag::as_int);
            let left = left.and_then(|left| u32::try_from(left).ok());
            if let (Some(at), Some(left)) = (uuid(angry.get("value")), left) {
                mob.brain.angry_at.set_for(at, left);
            }
        }
        mob.refit();
        // An entry unknown to the registry leaves the default, and is written back as it is.
        let rank = |key, registry| data.get(key).and_then(|tag| known(registry, tag));
        if let Some(variants) = &species.variants {
            mob.variant = rank("variant", variants.looks.0).unwrap_or(mob.variant);
            mob.sound = rank("sound_variant", variants.voices.0).unwrap_or(mob.sound);
        }
        Some(mob)
    }

    /// The attributes, as `AttributeInstance.Packed` holds them.
    pub(crate) fn attributes(&self) -> Option<&Tag> {
        self.data.get("attributes")
    }

    pub(crate) fn tag(&self, key: &str) -> Option<&Tag> {
        self.data.get(key)
    }

    /// Puts `value` in what the file of the creature keeps.
    pub(crate) fn set_tag(&mut self, key: &str, value: Tag) {
        self.data.insert(key, value);
    }

    /// Takes `key` out of what the file of the creature keeps.
    pub(crate) fn remove_tag(&mut self, key: &str) {
        let mut kept = Compound::new();
        for (name, value) in self.data.iter() {
            if name.as_bytes() != key.as_bytes() {
                kept.insert(name.clone(), value.clone());
            }
        }
        *self.data = kept;
    }

    /// The entry of the attribute `name` among those the file keeps, made with `base` if it is
    /// not there, then changed by `change`.
    fn attribute_entry(&mut self, name: &str, base: f64, change: impl FnOnce(&mut Compound)) {
        let mut list = match self.data.get("attributes") {
            Some(Tag::List(list)) => list.clone(),
            _ => Vec::new(),
        };
        let wanted = Tag::String(name.into());
        let has = |tag: &Tag| matches!(tag, Tag::Compound(e) if e.get("id") == Some(&wanted));
        let at = list.iter().position(has).unwrap_or_else(|| {
            list.push(Tag::Compound(attribute(name, base)));
            list.len() - 1
        });
        if let Tag::Compound(entry) = &mut list[at] {
            change(entry);
        }
        self.data.insert("attributes", Tag::List(list));
    }

    /// `setBaseValue`.
    pub(crate) fn set_base(&mut self, name: &str, base: f64) {
        self.attribute_entry(name, base, |entry| {
            entry.insert("base", Tag::Double(base));
        });
    }

    /// `addPermanentModifier`, one which the attribute does not have yet.
    pub(crate) fn add_modifier(
        &mut self,
        (name, base): (&str, f64),
        id: &str,
        amount: f64,
        operation: &str,
    ) {
        let mut modifier = Compound::new();
        modifier.insert("id", Tag::String(id.into()));
        modifier.insert("amount", Tag::Double(amount));
        modifier.insert("operation", Tag::String(operation.into()));
        self.attribute_entry(name, base, |entry| {
            let mut modifiers = match entry.get("modifiers") {
                Some(Tag::List(modifiers)) => modifiers.clone(),
                _ => Vec::new(),
            };
            modifiers.push(Tag::Compound(modifier));
            entry.insert("modifiers", Tag::List(modifiers));
        });
    }

    /// `removeModifier`.
    pub(crate) fn remove_modifier(&mut self, name: &str, id: &str) {
        let Some(Tag::List(list)) = self.data.get("attributes") else {
            return;
        };
        let mut list = list.clone();
        let named = |tag: &Tag, wanted: &str| match tag {
            Tag::Compound(entry) => {
                matches!(entry.get("id"), Some(Tag::String(id)) if id.to_string_lossy() == wanted)
            }
            _ => false,
        };
        for entry in &mut list {
            if !named(entry, name) {
                continue;
            }
            if let Tag::Compound(entry) = entry
                && let Some(Tag::List(modifiers)) = entry.get("modifiers")
            {
                let kept = modifiers.iter().filter(|one| !named(one, id)).cloned();
                let kept = kept.collect();
                entry.insert("modifiers", Tag::List(kept));
            }
        }
        self.data.insert("attributes", Tag::List(list));
    }

    /// The list of `Tags`.
    pub(crate) fn set_tags(&mut self, tags: Tag) {
        crate::player::put_tags(&mut self.data, tags);
    }

    /// The bonus on the follow range which `Mob.finalizeSpawn` draws.
    pub(crate) fn set_spawn_bonus(&mut self, amount: f64) {
        let mut bonus = Compound::new();
        bonus.insert("id", Tag::String(SPAWN_BONUS.into()));
        bonus.insert("amount", Tag::Double(amount));
        bonus.insert("operation", Tag::String("add_multiplied_base".into()));
        let mut follow = attribute("minecraft:follow_range", self.species.follow_range);
        follow.insert("modifiers", Tag::List(vec![Tag::Compound(bonus)]));
        let speed = attribute("minecraft:movement_speed", self.species.speed);
        let list = vec![Tag::Compound(follow), Tag::Compound(speed)];
        self.data.insert("attributes", Tag::List(list));
    }
}
