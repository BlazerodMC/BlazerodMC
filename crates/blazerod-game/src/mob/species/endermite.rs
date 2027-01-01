//! `Endermite`: the little monster an ender pearl may leave behind, which lasts two minutes
//! and which endermen go for.

use blazerod_data::{EntityType, SoundEvent};

use super::{Category, Species, Voice};
use crate::mob::goals::Goal;

pub static ENDERMITE: Species = Species {
    kind: EntityType::ENDERMITE,
    name: "entity.minecraft.endermite",
    category: Category::Monster,
    peaceful: false,
    despawns_far: true,
    // No biome lists it.
    spawn_rule: None,
    size: [[0.4, 0.3, 0.13]; 2],
    max_health: 8.0,
    speed: 0.25,
    follow_range: 16.0,
    attack_damage: 2.0,
    armor: 0.0,
    variants: None,
    volume: 1.0,
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_ENDERMITE_HURT,
            death: SoundEvent::ENTITY_ENDERMITE_DEATH,
            ambient: Some(SoundEvent::ENTITY_ENDERMITE_AMBIENT),
            step: Some(SoundEvent::ENTITY_ENDERMITE_STEP),
            eat: None,
        },
    )],
    young_voice: None,
    loot: "minecraft:entities/endermite",
    young_flag: false,
    burns_in_day: false,
    spawn: None,
    food: None,
    lure: None,
    goals: &[
        (1, Goal::Float),
        (2, Goal::Attack(1.0)),
        (3, Goal::Stroll(1.0)),
        (7, Goal::LookAtPlayer(8.0)),
        (8, Goal::LookAround),
    ],
    wool: false,
    lays: None,
};
