//! `Piglin`: what it is, and what `finalizeSpawn` draws for a new one.

use blazerod_data::{EntityType, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::{Category, Pack, SpawnRule, Species, Voice};
use crate::mob::Mob;
use crate::mob::goals::Goal;

pub static PIGLIN: Species = Species {
    kind: EntityType::PIGLIN,
    name: "entity.minecraft.piglin",
    category: Category::Monster,
    peaceful: true,
    despawns_far: true,
    spawn_rule: Some(SpawnRule::Piglin),
    size: [[0.6, 1.95, 1.79], [0.49, 0.98, 0.78]],
    max_health: 16.0,
    speed: 0.35_f32 as f64,
    follow_range: 16.0,
    attack_damage: 5.0,
    armor: 0.0,
    variants: None,
    volume: 1.0,
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_PIGLIN_HURT,
            death: SoundEvent::ENTITY_PIGLIN_DEATH,
            ambient: Some(SoundEvent::ENTITY_PIGLIN_AMBIENT),
            step: Some(SoundEvent::ENTITY_PIGLIN_STEP),
            eat: None,
        },
    )],
    young_voice: None,
    loot: "minecraft:entities/piglin",
    young_flag: true,
    burns_in_day: false,
    spawn: Some(spawn),
    food: None,
    lure: None,
    lays: None,
    wool: false,
    // The rest is its brain's.
    goals: &[(0, Goal::Float)],
};

fn stack(item: &str) -> Tag {
    let mut stack = Compound::new();
    stack.insert("id", Tag::String(item.into()));
    stack.insert("count", Tag::Int(1));
    Tag::Compound(stack)
}

/// One in five is a child; a grown one holds a crossbow or a golden weapon; each piece of
/// golden armor one time in ten.
fn spawn(mob: &mut Mob, random: &mut LegacyRandom, special: f32, _pack: &mut Pack) {
    let mut held = Compound::new();
    if random.next_float() < 0.2 {
        mob.set_age(-1);
    } else if !mob.baby() {
        let weapon = if random.next_float() < 0.5 {
            "minecraft:crossbow"
        } else if random.next_int_bounded(10) == 0 {
            "minecraft:golden_spear"
        } else {
            "minecraft:golden_sword"
        };
        held.insert("mainhand", stack(weapon));
    }
    if !mob.baby() {
        for (slot, piece) in [
            ("head", "minecraft:golden_helmet"),
            ("chest", "minecraft:golden_chestplate"),
            ("legs", "minecraft:golden_leggings"),
            ("feet", "minecraft:golden_boots"),
        ] {
            if random.next_float() < 0.1 {
                held.insert(slot, stack(piece));
            }
        }
    }
    if !held.is_empty() {
        mob.set_tag("equipment", Tag::Compound(held));
    }
    mob.enchant_equipment(random, special);
}
