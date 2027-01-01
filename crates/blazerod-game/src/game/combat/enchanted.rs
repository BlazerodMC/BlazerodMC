//! What the enchantments of a weapon add to what it does, read from their definitions
//! (`data/minecraft/enchantment`): `EnchantmentHelper.modifyDamage`, `modifyKnockback` and the
//! fire after a blow. Sweeping Edge is an attribute, which the equipment already gives.

use blazerod_data::synced::TAGS;
use blazerod_data::{EntityType, MobEffect};
use blazerod_nbt::{Compound, Tag};

use blazerod_worldgen::random::RandomSource;

use crate::arrow::Arrow;
use crate::effect::Instance;
use crate::enchantment;
use crate::entities::Entity as Stored;
use crate::game::Game;
use crate::game::mobs::attack::mainhand;
use crate::inventory::Stack;
use crate::mob::Mob;
use crate::tool;

pub(in crate::game) const DAMAGE: &str = "minecraft:damage";
pub(in crate::game) const KNOCKBACK: &str = "minecraft:knockback";
pub(in crate::game) const SMASH_PER_BLOCK: &str = "minecraft:smash_damage_per_fallen_block";

/// Whether the type `kind` is what `wanted`, a name or a `#` tag, says.
fn is_kind(kind: EntityType, wanted: &str) -> bool {
    let Some(tag) = wanted.strip_prefix('#') else {
        return kind.name() == wanted;
    };
    TAGS.iter()
        .filter(|registry| registry.registry == EntityType::REGISTRY.name)
        .flat_map(|registry| registry.tags)
        .any(|(name, ids)| *name == tag && ids.contains(&kind.id()))
}

/// Whether the `requirements` of an effect hold against `target` with a blow of `direct`. A
/// condition of another shape than the type of one of the two is taken not to hold.
///
/// `damage_source_properties` is only read for a direct blow, which `is_direct` asks for.
fn holds(requirements: Option<&Tag>, target: Option<EntityType>, direct: EntityType) -> bool {
    let Some(requirements) = requirements else {
        return true;
    };
    let Tag::Compound(requirements) = requirements else {
        return false;
    };
    let text = |of: &Compound, key: &str| match of.get(key) {
        Some(Tag::String(text)) => Some(text.to_string_lossy().to_string()),
        _ => None,
    };
    match text(requirements, "type").as_deref() {
        Some("minecraft:all_of") => {
            return matches!(requirements.get("terms"), Some(Tag::List(terms))
                if terms.iter().all(|term| holds(Some(term), target, direct)));
        }
        Some("minecraft:damage_source_properties") => {
            let Some(Tag::Compound(predicate)) = requirements.get("predicate") else {
                return false;
            };
            let asked = predicate.get("is_direct").and_then(Tag::as_int);
            return predicate.iter().count() == 1 && asked == Some(1);
        }
        _ => {}
    }
    let kind = match text(requirements, "entity").as_deref() {
        Some("this") => target,
        Some("direct_attacker") => Some(direct),
        _ => None,
    };
    let Some(Tag::Compound(predicate)) = requirements.get("predicate") else {
        return false;
    };
    let wanted = text(predicate, "minecraft:entity_type");
    kind.zip(wanted)
        .is_some_and(|(kind, wanted)| is_kind(kind, &wanted))
}

/// Each entry of the effects `component` of the enchantments of `weapon`, with its level.
fn entries(weapon: Option<&Stack>, component: &str, mut each: impl FnMut(&Compound, i32)) {
    for (name, level) in tool::enchantments(weapon) {
        let Some(definition) = enchantment::definition(name) else {
            continue;
        };
        for entry in enchantment::effects(&definition, component) {
            if let Tag::Compound(entry) = entry {
                each(entry, level);
            }
        }
    }
}

/// `base` with what the `component` of the enchantments of `weapon` adds to it against `target`,
/// struck by `direct`: who holds it, or what it shot or threw.
pub(in crate::game) fn enchanted(
    weapon: Option<&Stack>,
    component: &str,
    target: Option<EntityType>,
    direct: EntityType,
    base: f32,
) -> f32 {
    let mut value = base;
    entries(weapon, component, |entry, level| {
        let Some(Tag::Compound(effect)) = entry.get("effect") else {
            return;
        };
        let adds = matches!(effect.get("type"),
            Some(Tag::String(kind)) if kind.to_string_lossy() == "minecraft:add");
        if adds
            && holds(entry.get("requirements"), target, direct)
            && let Some(more) = effect.get("value")
            && let Some(more) = enchantment::at_level(more, level)
        {
            value += more;
        }
    });
    value
}

/// The seconds of fire a blow of the hand with `weapon` gives (`post_attack`: Fire Aspect).
pub(in crate::game) fn fire_seconds(weapon: Option<&Stack>) -> f32 {
    let mut seconds = 0.0_f32;
    entries(weapon, "minecraft:post_attack", |entry, level| {
        if let Some(Tag::Compound(effect)) = entry.get("effect")
            && matches!(effect.get("type"),
                Some(Tag::String(kind)) if kind.to_string_lossy() == "minecraft:ignite")
            && let Some(duration) = effect.get("duration")
            && let Some(duration) = enchantment::at_level(duration, level)
        {
            seconds = seconds.max(duration);
        }
    });
    seconds
}

/// `ApplyMobEffect` of the `post_attack` of `weapon` on what a blow of the hand hurt, of the
/// type `target`: the effect and the bounds of its seconds and amplifier (Bane of Arthropods).
fn inflicted(weapon: Option<&Stack>, target: EntityType) -> Vec<(MobEffect, [f32; 4])> {
    let mut found = Vec::new();
    entries(weapon, "minecraft:post_attack", |entry, level| {
        let is = |of: &Compound, key: &str, wanted: &str| matches!(of.get(key), Some(Tag::String(text)) if text.to_string_lossy() == wanted);
        let Some(Tag::Compound(effect)) = entry.get("effect") else {
            return;
        };
        if !is(effect, "type", "minecraft:apply_mob_effect")
            || !is(entry, "affected", "victim")
            || !holds(entry.get("requirements"), Some(target), EntityType::PLAYER)
        {
            return;
        }
        let Some(Tag::String(name)) = effect.get("to_apply") else {
            return;
        };
        let bound = |key| enchantment::at_level(effect.get(key)?, level);
        let bounds = [
            "min_duration",
            "max_duration",
            "min_amplifier",
            "max_amplifier",
        ]
        .map(bound);
        if let (Some(kind), [Some(a), Some(b), Some(c), Some(d)]) =
            (MobEffect::from_name(&name.to_string_lossy()), bounds)
        {
            found.push((kind, [a, b, c, d]));
        }
    });
    found
}

impl Game {
    /// What the weapon of `by`, who or what struck, adds to the share which the armor of a
    /// `target` takes (`EnchantmentHelper.modifyArmorEffectiveness`, `getWeaponItem`).
    pub(in crate::game) fn armor_effectiveness(&self, by: Option<i32>, target: EntityType) -> f32 {
        let Some(by) = by else {
            return 0.0;
        };
        let weapon = if let Some(playing) = self.players.get(&by) {
            playing.held_stack()
        } else if let Some(mob) = self.mobs().get(by) {
            mainhand(mob)
        } else if let Some(arrow) = self.entities.store.get::<Arrow>(by) {
            let trident = (arrow.kind == EntityType::TRIDENT).then(|| arrow.stack.clone());
            trident.or_else(|| arrow.weapon.clone())
        } else {
            None
        };
        let direct = self.kind_of(by).unwrap_or(EntityType::ARROW);
        enchanted(
            weapon.as_ref(),
            "minecraft:armor_effectiveness",
            Some(target),
            direct,
            0.0,
        )
    }

    /// What `post_attack` does to the player or creature `target` which a blow of the hand
    /// with `weapon` hurt: fire, then for a creature the effects.
    pub(in crate::game) fn after_blow(&mut self, target: i32, weapon: Option<&Stack>) {
        self.ignite_for(target, fire_seconds(weapon));
        let Some(kind) = self.mobs().get(target).map(|mob| mob.species.kind) else {
            return;
        };
        for (effect, [shortest, longest, least, most]) in inflicted(weapon, kind) {
            let Some(mob) = self.entities.store.get_mut::<Mob>(target) else {
                return;
            };
            // The effect is picked among one, then its duration and amplifier.
            let random = &mut mob.ai.random;
            random.next_int_bounded(1);
            let seconds = random.next_float() * (longest - shortest) + shortest;
            let amplifier = random.next_float() * (most - least) + least;
            let ticks = (seconds * 20.0).round() as i32;
            let amplifier = amplifier.round().clamp(0.0, 255.0) as u8;
            self.add_mob_effect(target, effect, Instance::new(ticks, amplifier));
        }
    }

    /// The type of the player or creature `id`.
    pub(in crate::game) fn kind_of(&self, id: i32) -> Option<EntityType> {
        if self.players.contains_key(&id) {
            return Some(EntityType::PLAYER);
        }
        // Who strikes by a command may be in another dimension.
        match self.stored(id) {
            Some(Stored::Mob(mob)) => Some(mob.species.kind),
            _ => None,
        }
    }

    /// `igniteForSeconds`, of the player or creature `target`.
    pub(in crate::game) fn ignite_for(&mut self, target: i32, seconds: f32) {
        let ticks = (seconds * 20.0).floor() as i32;
        if ticks <= 0 {
            return;
        }
        if let Some(playing) = self.players.get_mut(&target) {
            playing.ignite(ticks);
        } else if let Some(mob) = self.entities.store.get_mut::<Mob>(target) {
            mob.ignite(ticks);
        }
    }
}
