//! `Pig`, without its saddle.

use blazerod_data::synced::{PIG_SOUND_VARIANT, PIG_VARIANT};
use blazerod_data::{EntityType, Item, SoundEvent};
use blazerod_protocol::play::entity::EntityValue;

use super::{Category, SpawnRule, Species, Variants, Voice};
use crate::mob::goals::Goal;

pub static PIG: Species = Species {
    kind: EntityType::PIG,
    name: "entity.minecraft.pig",
    category: Category::Creature,
    peaceful: true,
    despawns_far: false,
    spawn_rule: Some(SpawnRule::Animal),
    size: [[0.9, 0.9, 0.765], [0.45, 0.45, 0.40625]],
    max_health: 10.0,
    speed: 0.25_f32 as f64,
    follow_range: 16.0,
    attack_damage: 0.0,
    armor: 0.0,
    variants: Some(Variants {
        // The ticks of a boost come first (`DATA_BOOST_TIME`).
        at: 19,
        looks: (&PIG_VARIANT, EntityValue::PigVariant),
        voices: (&PIG_SOUND_VARIANT, EntityValue::PigSoundVariant),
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
            "minecraft:big",
            Voice {
                hurt: SoundEvent::ENTITY_PIG_BIG_HURT,
                death: SoundEvent::ENTITY_PIG_BIG_DEATH,
                ambient: Some(SoundEvent::ENTITY_PIG_BIG_AMBIENT),
                step: Some(SoundEvent::ENTITY_PIG_STEP),
                eat: Some(SoundEvent::ENTITY_PIG_BIG_EAT),
            },
        ),
        (
            "minecraft:classic",
            Voice {
                hurt: SoundEvent::ENTITY_PIG_HURT,
                death: SoundEvent::ENTITY_PIG_DEATH,
                ambient: Some(SoundEvent::ENTITY_PIG_AMBIENT),
                step: Some(SoundEvent::ENTITY_PIG_STEP),
                eat: Some(SoundEvent::ENTITY_PIG_EAT),
            },
        ),
        (
            "minecraft:mini",
            Voice {
                hurt: SoundEvent::ENTITY_PIG_MINI_HURT,
                death: SoundEvent::ENTITY_PIG_MINI_DEATH,
                ambient: Some(SoundEvent::ENTITY_PIG_MINI_AMBIENT),
                step: Some(SoundEvent::ENTITY_PIG_STEP),
                eat: Some(SoundEvent::ENTITY_PIG_MINI_EAT),
            },
        ),
    ],
    young_voice: Some(Voice {
        hurt: SoundEvent::ENTITY_BABY_PIG_HURT,
        death: SoundEvent::ENTITY_BABY_PIG_DEATH,
        ambient: Some(SoundEvent::ENTITY_BABY_PIG_AMBIENT),
        step: Some(SoundEvent::ENTITY_BABY_PIG_STEP),
        eat: Some(SoundEvent::ENTITY_BABY_PIG_EAT),
    }),
    loot: "minecraft:entities/pig",
    young_flag: false,
    burns_in_day: false,
    spawn: None,
    food: Some("minecraft:pig_food"),
    lure: Some(Item::CARROT_ON_A_STICK),
    lays: None,
    wool: false,
    goals: &[
        (0, Goal::Float),
        (1, Goal::Panic(1.25)),
        (3, Goal::Breed(1.0)),
        // Vanilla has one goal for the stick and one for the food, of the same priority.
        (4, Goal::Tempt(1.2)),
        (5, Goal::FollowParent(1.1)),
        (6, Goal::Stroll(1.0)),
        (7, Goal::LookAtPlayer(6.0)),
        (8, Goal::LookAround),
    ],
};
