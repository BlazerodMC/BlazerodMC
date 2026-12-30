//! `Cow` and `AbstractCow`.

use blazerod_data::synced::{COW_SOUND_VARIANT, COW_VARIANT};
use blazerod_data::{EntityType, SoundEvent};
use blazerod_protocol::play::entity::EntityValue;

use super::{Category, SpawnRule, Species, Variants};
use crate::mob::goals::Goal;

pub static COW: Species = Species {
    kind: EntityType::COW,
    name: "entity.minecraft.cow",
    category: Category::Creature,
    peaceful: true,
    despawns_far: false,
    spawn_rule: Some(SpawnRule::Animal),
    size: [[0.9, 1.4, 1.3], [0.45, 0.7, 0.69]],
    max_health: 10.0,
    speed: 0.2_f32 as f64,
    follow_range: 16.0,
    attack_damage: 0.0,
    armor: 0.0,
    variants: Some(Variants {
        at: 18,
        looks: (&COW_VARIANT, EntityValue::CowVariant),
        voices: (&COW_SOUND_VARIANT, EntityValue::CowSoundVariant),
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
    volume: 0.4,
    voices: &[
        (
            "minecraft:classic",
            [SoundEvent::ENTITY_COW_HURT, SoundEvent::ENTITY_COW_DEATH],
        ),
        (
            "minecraft:moody",
            [
                SoundEvent::ENTITY_COW_MOODY_HURT,
                SoundEvent::ENTITY_COW_MOODY_DEATH,
            ],
        ),
    ],
    young_voice: None,
    eating: &[],
    young_eating: None,
    ambient: None,
    loot: "minecraft:entities/cow",
    young_flag: false,
    burns_in_day: false,
    spawn: None,
    food: Some("minecraft:cow_food"),
    lure: None,
    goals: &[
        (0, Goal::Float),
        (1, Goal::Panic(2.0)),
        (2, Goal::Breed(1.0)),
        (3, Goal::Tempt(1.25)),
        (4, Goal::FollowParent(1.25)),
        (5, Goal::Stroll(1.0)),
        (6, Goal::LookAtPlayer(6.0)),
        (7, Goal::LookAround),
    ],
};
