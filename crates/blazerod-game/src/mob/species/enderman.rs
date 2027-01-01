//! `Enderman`: a tall monster which leaves players alone until one looks at it or hurts it, and
//! which teleports. It carries no block yet.

use blazerod_data::{EntityType, SoundEvent};

use super::{Category, SpawnRule, Species, Voice};
use crate::mob::goals::Goal;

pub static ENDERMAN: Species = Species {
    kind: EntityType::ENDERMAN,
    name: "entity.minecraft.enderman",
    category: Category::Monster,
    peaceful: false,
    despawns_far: true,
    spawn_rule: Some(SpawnRule::Monster),
    size: [[0.6, 2.9, 2.55]; 2],
    max_health: 40.0,
    speed: 0.3_f32 as f64,
    follow_range: 64.0,
    attack_damage: 7.0,
    armor: 0.0,
    variants: None,
    volume: 1.0,
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_ENDERMAN_HURT,
            death: SoundEvent::ENTITY_ENDERMAN_DEATH,
            ambient: Some(SoundEvent::ENTITY_ENDERMAN_AMBIENT),
            step: None,
            eat: None,
        },
    )],
    young_voice: None,
    loot: "minecraft:entities/enderman",
    young_flag: false,
    burns_in_day: false,
    spawn: None,
    food: None,
    lure: None,
    goals: &[
        (0, Goal::Float),
        (1, Goal::Freeze),
        (2, Goal::Attack(1.0)),
        (7, Goal::Stroll(1.0)),
        (8, Goal::LookAtPlayer(8.0)),
        (8, Goal::LookAround),
    ],
    wool: false,
    lays: None,
};
