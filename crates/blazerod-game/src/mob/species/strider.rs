//! `Strider`, without its saddle.

use blazerod_data::{EntityType, Item, SoundEvent};

use super::{Category, SpawnRule, Species, Voice};
use crate::mob::goals::Goal;

pub static STRIDER: Species = Species {
    kind: EntityType::STRIDER,
    name: "entity.minecraft.strider",
    category: Category::Creature,
    peaceful: true,
    despawns_far: false,
    spawn_rule: Some(SpawnRule::Strider),
    size: [[0.9, 1.7, 1.445], [0.45, 0.85, 0.4375]],
    max_health: 20.0,
    speed: 0.175_f32 as f64,
    follow_range: 16.0,
    attack_damage: 0.0,
    armor: 0.0,
    variants: None,
    volume: 1.0,
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_STRIDER_HURT,
            death: SoundEvent::ENTITY_STRIDER_DEATH,
            ambient: Some(SoundEvent::ENTITY_STRIDER_AMBIENT),
            step: Some(SoundEvent::ENTITY_STRIDER_STEP),
            eat: Some(SoundEvent::ENTITY_STRIDER_EAT),
        },
    )],
    young_voice: None,
    loot: "minecraft:entities/strider",
    young_flag: false,
    burns_in_day: false,
    spawn: None,
    food: Some("minecraft:strider_food"),
    lure: Some(Item::WARPED_FUNGUS_ON_A_STICK),
    lays: None,
    wool: false,
    goals: &[
        (1, Goal::Panic(1.65)),
        (2, Goal::Breed(1.0)),
        (3, Goal::Tempt(1.4)),
        (4, Goal::ToLava(1.0)),
        (5, Goal::FollowParent(1.0)),
        (7, Goal::Stroll(1.0)),
        (8, Goal::LookAtPlayer(8.0)),
        (8, Goal::LookAround),
    ],
};
