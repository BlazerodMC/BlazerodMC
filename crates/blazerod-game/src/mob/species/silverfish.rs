//! `Silverfish`: a small monster which hides in stone, and calls the others out of it.

use blazerod_data::{EntityType, SoundEvent};

use super::{Category, Species, Voice};
use crate::mob::goals::Goal;

pub static SILVERFISH: Species = Species {
    kind: EntityType::SILVERFISH,
    name: "entity.minecraft.silverfish",
    category: Category::Monster,
    peaceful: false,
    despawns_far: true,
    // No biome lists it: only spawners, the infested blocks and the Infested effect make one.
    spawn_rule: None,
    size: [[0.4, 0.3, 0.13]; 2],
    max_health: 8.0,
    speed: 0.25,
    follow_range: 16.0,
    attack_damage: 1.0,
    armor: 0.0,
    variants: None,
    volume: 1.0,
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_SILVERFISH_HURT,
            death: SoundEvent::ENTITY_SILVERFISH_DEATH,
            ambient: Some(SoundEvent::ENTITY_SILVERFISH_AMBIENT),
            step: Some(SoundEvent::ENTITY_SILVERFISH_STEP),
            eat: None,
        },
    )],
    young_voice: None,
    loot: "minecraft:entities/silverfish",
    young_flag: false,
    burns_in_day: false,
    spawn: None,
    food: None,
    lure: None,
    goals: &[
        (1, Goal::Float),
        (3, Goal::CallFriends),
        (4, Goal::Attack(1.0)),
        (5, Goal::Hide(1.0)),
    ],
    wool: false,
    lays: None,
};
