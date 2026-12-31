//! `Chicken`. Its jockeys are not made yet: one read from a file lays nothing.

use blazerod_data::synced::{CHICKEN_SOUND_VARIANT, CHICKEN_VARIANT};
use blazerod_data::{EntityType, SoundEvent};
use blazerod_protocol::play::entity::EntityValue;

use super::{Category, SpawnRule, Species, Variants, Voice};
use crate::mob::goals::Goal;

pub static CHICKEN: Species = Species {
    kind: EntityType::CHICKEN,
    name: "entity.minecraft.chicken",
    category: Category::Creature,
    peaceful: true,
    despawns_far: false,
    spawn_rule: Some(SpawnRule::Animal),
    size: [[0.4, 0.7, 0.644], [0.3, 0.4, 0.28125]],
    max_health: 4.0,
    speed: 0.25_f32 as f64,
    follow_range: 16.0,
    attack_damage: 0.0,
    armor: 0.0,
    variants: Some(Variants {
        at: 18,
        looks: (&CHICKEN_VARIANT, EntityValue::ChickenVariant),
        voices: (&CHICKEN_SOUND_VARIANT, EntityValue::ChickenSoundVariant),
        defaults: ["minecraft:temperate", "minecraft:classic"],
        climates: &[
            (
                "minecraft:cold",
                Some("minecraft:spawns_cold_variant_farm_animals"),
            ),
            ("minecraft:temperate", None),
            (
                "minecraft:warm",
                Some("minecraft:spawns_warm_variant_farm_animals"),
            ),
        ],
    }),
    volume: 1.0,
    voices: &[
        (
            "minecraft:classic",
            Voice {
                hurt: SoundEvent::ENTITY_CHICKEN_HURT,
                death: SoundEvent::ENTITY_CHICKEN_DEATH,
                ambient: Some(SoundEvent::ENTITY_CHICKEN_AMBIENT),
                step: Some(SoundEvent::ENTITY_CHICKEN_STEP),
                eat: None,
            },
        ),
        (
            "minecraft:picky",
            Voice {
                hurt: SoundEvent::ENTITY_CHICKEN_PICKY_HURT,
                death: SoundEvent::ENTITY_CHICKEN_PICKY_DEATH,
                ambient: Some(SoundEvent::ENTITY_CHICKEN_PICKY_AMBIENT),
                step: Some(SoundEvent::ENTITY_CHICKEN_PICKY_STEP),
                eat: None,
            },
        ),
    ],
    young_voice: Some(Voice {
        hurt: SoundEvent::ENTITY_BABY_CHICKEN_HURT,
        death: SoundEvent::ENTITY_BABY_CHICKEN_DEATH,
        ambient: Some(SoundEvent::ENTITY_BABY_CHICKEN_AMBIENT),
        step: Some(SoundEvent::ENTITY_BABY_CHICKEN_STEP),
        eat: None,
    }),
    loot: "minecraft:entities/chicken",
    young_flag: false,
    burns_in_day: false,
    spawn: None,
    food: Some("minecraft:chicken_food"),
    lure: None,
    lays: Some("minecraft:gameplay/chicken_lay"),
    wool: false,
    goals: &[
        (0, Goal::Float),
        (1, Goal::Panic(1.4)),
        (2, Goal::Breed(1.0)),
        (3, Goal::Tempt(1.0)),
        (4, Goal::FollowParent(1.1)),
        (5, Goal::Stroll(1.0)),
        (6, Goal::LookAtPlayer(6.0)),
        (7, Goal::LookAround),
    ],
};
