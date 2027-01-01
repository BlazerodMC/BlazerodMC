//! `EnderDragon`: the boss of the End. Its flight and its parts are its own, in
//! [`crate::mob::dragon`]; no goal moves it.

use blazerod_data::{EntityType, SoundEvent};

use super::{Category, Species, Voice};

pub static ENDER_DRAGON: Species = Species {
    kind: EntityType::ENDER_DRAGON,
    name: "entity.minecraft.ender_dragon",
    category: Category::Monster,
    peaceful: true,
    despawns_far: false,
    spawn_rule: None,
    size: [[16.0, 8.0, 6.8]; 2],
    max_health: 200.0,
    speed: 0.7_f32 as f64,
    follow_range: 16.0,
    attack_damage: 2.0,
    armor: 0.0,
    variants: None,
    volume: 5.0,
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_ENDER_DRAGON_HURT,
            death: SoundEvent::ENTITY_ENDER_DRAGON_DEATH,
            ambient: Some(SoundEvent::ENTITY_ENDER_DRAGON_AMBIENT),
            step: None,
            eat: None,
        },
    )],
    young_voice: None,
    loot: "minecraft:entities/ender_dragon",
    young_flag: false,
    burns_in_day: false,
    spawn: None,
    food: None,
    lure: None,
    goals: &[],
    wool: false,
    lays: None,
};
