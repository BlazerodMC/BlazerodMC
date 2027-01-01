//! `Shulker`: a monster of the End's cities, which holds on to a block in its shell.

use blazerod_data::{EntityType, SoundEvent};

use super::{Category, Species, Voice};
use crate::mob::goals::Goal;

pub static SHULKER: Species = Species {
    kind: EntityType::SHULKER,
    name: "entity.minecraft.shulker",
    category: Category::Monster,
    peaceful: true,
    despawns_far: false,
    spawn_rule: None,
    size: [[1.0, 1.0, 0.5]; 2],
    max_health: 30.0,
    speed: 0.7_f32 as f64,
    follow_range: 16.0,
    attack_damage: 0.0,
    armor: 0.0,
    variants: None,
    volume: 1.0,
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_SHULKER_HURT,
            death: SoundEvent::ENTITY_SHULKER_DEATH,
            ambient: Some(SoundEvent::ENTITY_SHULKER_AMBIENT),
            step: None,
            eat: None,
        },
    )],
    young_voice: None,
    loot: "minecraft:entities/shulker",
    young_flag: false,
    burns_in_day: false,
    spawn: None,
    food: None,
    lure: None,
    wool: false,
    lays: None,
    goals: &[
        (1, Goal::LookAtPlayer(8.0)),
        (7, Goal::Peek),
        (8, Goal::LookAround),
    ],
};
