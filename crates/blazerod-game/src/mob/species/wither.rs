//! `WitherBoss`: the boss which players build out of soul sand and three skulls.

use blazerod_data::{EntityType, SoundEvent};

use super::{Category, Species, Voice};
use crate::mob::goals::Goal;

pub static WITHER: Species = Species {
    kind: EntityType::WITHER,
    name: "entity.minecraft.wither",
    category: Category::Monster,
    peaceful: false,
    despawns_far: false,
    spawn_rule: None,
    size: [[0.9, 3.5, 2.975]; 2],
    max_health: 300.0,
    speed: 0.6_f32 as f64,
    follow_range: 40.0,
    attack_damage: 2.0,
    armor: 4.0,
    variants: None,
    volume: 1.0,
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_WITHER_HURT,
            death: SoundEvent::ENTITY_WITHER_DEATH,
            ambient: Some(SoundEvent::ENTITY_WITHER_AMBIENT),
            step: None,
            eat: None,
        },
    )],
    young_voice: None,
    loot: "minecraft:entities/wither",
    young_flag: false,
    burns_in_day: false,
    spawn: None,
    food: None,
    lure: None,
    goals: &[
        (2, Goal::WitherShoot),
        (6, Goal::LookAtPlayer(8.0)),
        (7, Goal::LookAround),
    ],
    wool: false,
    lays: None,
};
