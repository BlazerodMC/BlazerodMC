//! What the enchantments of a weapon add to what it does, read from their definitions
//! (`data/minecraft/enchantment`): `EnchantmentHelper.modifyDamage`, `modifyKnockback` and the
//! fire after a blow. Sweeping Edge is an attribute, which the equipment already gives.

use blazerod_data::EntityType;
use blazerod_data::synced::TAGS;
use blazerod_nbt::{Compound, Tag};

use crate::enchantment;
use crate::game::Game;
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

impl Game {
    /// The type of the player or creature `id`.
    pub(in crate::game) fn kind_of(&self, id: i32) -> Option<EntityType> {
        match self.players.contains_key(&id) {
            true => Some(EntityType::PLAYER),
            false => self.mobs().get(id).map(|mob| mob.species.kind),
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
