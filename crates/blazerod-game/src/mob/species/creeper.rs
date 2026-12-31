//! `Creeper`: what it is.

use blazerod_data::{EntityType, SoundEvent};

use super::{Category, SpawnRule, Species, Voice};
use crate::mob::goals::Goal;

pub static CREEPER: Species = Species {
    kind: EntityType::CREEPER,
    name: "entity.minecraft.creeper",
    category: Category::Monster,
    peaceful: false,
    despawns_far: true,
    spawn_rule: Some(SpawnRule::Monster),
    size: [[0.6, 1.7, 1.7 * 0.85], [0.6, 1.7, 1.7 * 0.85]],
    max_health: 20.0,
    speed: 0.25,
    follow_range: 16.0,
    attack_damage: 2.0,
    armor: 0.0,
    variants: None,
    volume: 1.0,
    // It is silent when idle, and its steps are those of the blocks, which are not read yet.
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_CREEPER_HURT,
            death: SoundEvent::ENTITY_CREEPER_DEATH,
            ambient: None,
            step: None,
            eat: None,
        },
    )],
    young_voice: None,
    loot: "minecraft:entities/creeper",
    young_flag: false,
    burns_in_day: false,
    spawn: None,
    food: None,
    lure: None,
    lays: None,
    wool: false,
    goals: &[
        (1, Goal::Float),
        (2, Goal::Swell),
        (4, Goal::Attack(1.0)),
        (5, Goal::Stroll(0.8)),
        (6, Goal::LookAtPlayer(8.0)),
        (6, Goal::LookAround),
    ],
};
