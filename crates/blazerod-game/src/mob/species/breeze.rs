//! `Breeze`: a monster of the trial chambers, which slides about its target and shoots wind
//! charges at it.

use blazerod_data::{EntityType, SoundEvent};

use super::{Category, Species, Voice};
use crate::mob::goals::Goal;

pub static BREEZE: Species = Species {
    kind: EntityType::BREEZE,
    name: "entity.minecraft.breeze",
    category: Category::Monster,
    peaceful: false,
    despawns_far: true,
    // No biome lists it: trial spawners and spawners make it.
    spawn_rule: None,
    size: [[0.6, 1.77, 1.3452]; 2],
    max_health: 30.0,
    speed: 0.63_f32 as f64,
    follow_range: 24.0,
    attack_damage: 3.0,
    armor: 0.0,
    variants: None,
    volume: 1.0,
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_BREEZE_HURT,
            death: SoundEvent::ENTITY_BREEZE_DEATH,
            ambient: Some(SoundEvent::ENTITY_BREEZE_IDLE_GROUND),
            step: None,
            eat: None,
        },
    )],
    young_voice: None,
    loot: "minecraft:entities/breeze",
    young_flag: false,
    burns_in_day: false,
    spawn: None,
    food: None,
    lure: None,
    goals: &[(1, Goal::Float), (5, Goal::Stroll(0.6))],
    wool: false,
    lays: None,
};
