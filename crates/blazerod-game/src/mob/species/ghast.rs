//! `Ghast`: a monster of the Nether which floats about and shoots large fireballs from afar.

use blazerod_data::{EntityType, SoundEvent};

use super::{Category, SpawnRule, Species, Voice};
use crate::mob::goals::Goal;

pub static GHAST: Species = Species {
    kind: EntityType::GHAST,
    name: "entity.minecraft.ghast",
    category: Category::Monster,
    peaceful: false,
    despawns_far: true,
    spawn_rule: Some(SpawnRule::Ghast),
    size: [[4.0, 4.0, 2.6]; 2],
    max_health: 10.0,
    speed: 0.7_f32 as f64,
    follow_range: 100.0,
    attack_damage: 2.0,
    armor: 0.0,
    variants: None,
    volume: 5.0,
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_GHAST_HURT,
            death: SoundEvent::ENTITY_GHAST_DEATH,
            ambient: Some(SoundEvent::ENTITY_GHAST_AMBIENT),
            step: None,
            eat: None,
        },
    )],
    young_voice: None,
    loot: "minecraft:entities/ghast",
    young_flag: false,
    burns_in_day: false,
    spawn: None,
    food: None,
    lure: None,
    goals: &[(5, Goal::Drift), (7, Goal::FaceWay), (7, Goal::Fireball)],
    wool: false,
    lays: None,
};
