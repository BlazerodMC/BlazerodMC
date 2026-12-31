//! `Villager`: what it is.

use blazerod_data::{EntityType, SoundEvent};

use super::{Category, Species, Voice};
use crate::mob::goals::Goal;

pub static VILLAGER: Species = Species {
    kind: EntityType::VILLAGER,
    name: "entity.minecraft.villager",
    category: Category::Misc,
    peaceful: true,
    despawns_far: false,
    spawn_rule: None,
    size: [[0.6, 1.95, 1.62], [0.49, 0.98, 0.63]],
    max_health: 20.0,
    speed: 0.5,
    follow_range: 16.0,
    attack_damage: 0.0,
    armor: 0.0,
    variants: None,
    volume: 1.0,
    // Its steps are those of the blocks, which are not read yet.
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_VILLAGER_HURT,
            death: SoundEvent::ENTITY_VILLAGER_DEATH,
            ambient: Some(SoundEvent::ENTITY_VILLAGER_AMBIENT),
            step: None,
            eat: None,
        },
    )],
    young_voice: None,
    loot: "minecraft:entities/villager",
    young_flag: false,
    burns_in_day: false,
    spawn: None,
    food: None,
    lure: None,
    lays: None,
    wool: false,
    goals: &[
        (0, Goal::Float),
        (1, Goal::Flee(0.75)),
        (2, Goal::Stroll(0.5)),
        (8, Goal::LookAtPlayer(8.0)),
    ],
};
