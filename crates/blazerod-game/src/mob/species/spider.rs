//! `Spider` and `CaveSpider`: what they are, and what `finalizeSpawn` draws for a new spider.
//! Vanilla's skeleton jockeys are not there: nothing rides a creature yet.

use blazerod_data::{EntityType, MobEffect, SoundEvent};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::{Category, Pack, SpawnRule, Species, Voice};
use crate::effect::{INFINITE, Instance};
use crate::mob::Mob;
use crate::mob::goals::Goal;

const VOICES: &[(&str, Voice)] = &[(
    "",
    Voice {
        hurt: SoundEvent::ENTITY_SPIDER_HURT,
        death: SoundEvent::ENTITY_SPIDER_DEATH,
        ambient: Some(SoundEvent::ENTITY_SPIDER_AMBIENT),
        step: Some(SoundEvent::ENTITY_SPIDER_STEP),
        eat: None,
    },
)];

const GOALS: &[(u8, Goal)] = &[
    (1, Goal::Float),
    (3, Goal::Leap(0.4_f32 as f64)),
    (4, Goal::Bite(1.0)),
    (5, Goal::Stroll(0.8)),
    (6, Goal::LookAtPlayer(8.0)),
    (6, Goal::LookAround),
];

pub static SPIDER: Species = Species {
    kind: EntityType::SPIDER,
    name: "entity.minecraft.spider",
    category: Category::Monster,
    peaceful: false,
    despawns_far: true,
    spawn_rule: Some(SpawnRule::Monster),
    size: [[1.4, 0.9, 0.65]; 2],
    max_health: 16.0,
    speed: 0.3_f32 as f64,
    follow_range: 16.0,
    attack_damage: 2.0,
    armor: 0.0,
    variants: None,
    volume: 1.0,
    voices: VOICES,
    young_voice: None,
    loot: "minecraft:entities/spider",
    young_flag: false,
    burns_in_day: false,
    spawn: Some(spawn),
    food: None,
    lure: None,
    goals: GOALS,
    wool: false,
    lays: None,
};

pub static CAVE_SPIDER: Species = Species {
    kind: EntityType::CAVE_SPIDER,
    name: "entity.minecraft.cave_spider",
    size: [[0.7, 0.5, 0.45]; 2],
    max_health: 12.0,
    loot: "minecraft:entities/cave_spider",
    // Its `finalizeSpawn` draws nothing.
    spawn: None,
    ..SPIDER
};

/// The draw of a jockey, then on hard the effect which the whole pack has, if it has one.
fn spawn(mob: &mut Mob, random: &mut LegacyRandom, special: f32, pack: &mut Pack) {
    random.next_int_bounded(100);
    let hard = pack.hard;
    let effect = *pack.effect.get_or_insert_with(|| {
        if !(hard && random.next_float() < 0.1 * special) {
            return None;
        }
        Some(match random.next_int_bounded(5) {
            0 | 1 => MobEffect::SPEED,
            2 => MobEffect::STRENGTH,
            3 => MobEffect::REGENERATION,
            _ => MobEffect::INVISIBILITY,
        })
    });
    if let Some(effect) = effect {
        mob.add_effect(effect, Instance::new(INFINITE, 0));
    }
}
