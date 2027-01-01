//! `PiglinBrute`: what it is, and what `finalizeSpawn` gives a new one.

use blazerod_data::{EntityType, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::random::LegacyRandom;

use super::{Category, Pack, Species, Voice};
use crate::body::cell;
use crate::mob::Mob;
use crate::mob::goals::Goal;

pub static PIGLIN_BRUTE: Species = Species {
    kind: EntityType::PIGLIN_BRUTE,
    name: "entity.minecraft.piglin_brute",
    category: Category::Monster,
    peaceful: false,
    despawns_far: false,
    spawn_rule: None,
    size: [[0.6, 1.95, 1.79]; 2],
    max_health: 50.0,
    speed: 0.35_f32 as f64,
    follow_range: 12.0,
    attack_damage: 7.0,
    armor: 0.0,
    variants: None,
    volume: 1.0,
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_PIGLIN_BRUTE_HURT,
            death: SoundEvent::ENTITY_PIGLIN_BRUTE_DEATH,
            ambient: Some(SoundEvent::ENTITY_PIGLIN_BRUTE_AMBIENT),
            step: Some(SoundEvent::ENTITY_PIGLIN_BRUTE_STEP),
            eat: None,
        },
    )],
    young_voice: None,
    loot: "minecraft:entities/piglin_brute",
    young_flag: false,
    burns_in_day: false,
    spawn: Some(spawn),
    food: None,
    lure: None,
    lays: None,
    wool: false,
    // The rest is its brain's.
    goals: &[(0, Goal::Float)],
};

/// A golden axe, and where it appears is its home.
fn spawn(mob: &mut Mob, _random: &mut LegacyRandom, _special: f32, _pack: &mut Pack) {
    let mut axe = Compound::new();
    axe.insert("id", Tag::String("minecraft:golden_axe".into()));
    axe.insert("count", Tag::Int(1));
    let mut held = Compound::new();
    held.insert("mainhand", Tag::Compound(axe));
    mob.set_tag("equipment", Tag::Compound(held));
    mob.brain.home = Some(cell(mob.position));
}
