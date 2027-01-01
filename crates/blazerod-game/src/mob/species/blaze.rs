//! `Blaze`: a monster of the Nether's fortresses, which hovers and shoots small fireballs.

use blazerod_data::{EntityType, SoundEvent};

use super::{Category, SpawnRule, Species, Voice};
use crate::mob::goals::Goal;

pub static BLAZE: Species = Species {
    kind: EntityType::BLAZE,
    name: "entity.minecraft.blaze",
    category: Category::Monster,
    peaceful: false,
    despawns_far: true,
    spawn_rule: Some(SpawnRule::AnyLight),
    size: [[0.6, 1.8, 1.53]; 2],
    max_health: 20.0,
    speed: 0.23_f32 as f64,
    follow_range: 48.0,
    attack_damage: 6.0,
    armor: 0.0,
    variants: None,
    volume: 1.0,
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_BLAZE_HURT,
            death: SoundEvent::ENTITY_BLAZE_DEATH,
            ambient: Some(SoundEvent::ENTITY_BLAZE_AMBIENT),
            step: None,
            eat: None,
        },
    )],
    young_voice: None,
    loot: "minecraft:entities/blaze",
    young_flag: false,
    burns_in_day: false,
    spawn: None,
    food: None,
    lure: None,
    goals: &[
        (4, Goal::Blaze),
        (7, Goal::Stroll(1.0)),
        (8, Goal::LookAtPlayer(8.0)),
        (8, Goal::LookAround),
    ],
    wool: false,
    lays: None,
};
