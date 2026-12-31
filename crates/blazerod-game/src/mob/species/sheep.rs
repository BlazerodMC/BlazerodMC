//! `Sheep`.

use blazerod_data::{EntityType, SoundEvent};

use super::{Category, SpawnRule, Species, Voice};
use crate::mob::goals::Goal;

pub static SHEEP: Species = Species {
    kind: EntityType::SHEEP,
    name: "entity.minecraft.sheep",
    category: Category::Creature,
    peaceful: true,
    despawns_far: false,
    spawn_rule: Some(SpawnRule::Animal),
    size: [[0.9, 1.3, 1.235], [0.45, 0.65, 0.65625]],
    max_health: 8.0,
    speed: 0.23_f32 as f64,
    follow_range: 16.0,
    attack_damage: 0.0,
    armor: 0.0,
    variants: None,
    volume: 1.0,
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_SHEEP_HURT,
            death: SoundEvent::ENTITY_SHEEP_DEATH,
            ambient: Some(SoundEvent::ENTITY_SHEEP_AMBIENT),
            step: Some(SoundEvent::ENTITY_SHEEP_STEP),
            eat: None,
        },
    )],
    young_voice: None,
    loot: "minecraft:entities/sheep",
    young_flag: false,
    burns_in_day: false,
    spawn: None,
    food: Some("minecraft:sheep_food"),
    lure: None,
    lays: None,
    wool: true,
    goals: &[
        (0, Goal::Float),
        (1, Goal::Panic(1.25)),
        (2, Goal::Breed(1.0)),
        (3, Goal::Tempt(1.1)),
        (4, Goal::FollowParent(1.1)),
        (5, Goal::EatGrass),
        (6, Goal::Stroll(1.0)),
        (7, Goal::LookAtPlayer(6.0)),
        (8, Goal::LookAround),
    ],
};
