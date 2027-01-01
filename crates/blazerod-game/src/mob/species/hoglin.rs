//! `Hoglin`: the beast of the crimson forest, which ages as an animal does. It goes after players
//! and tosses them as a zoglin does, and breeds when it is fed.

use blazerod_data::{EntityType, SoundEvent};

use super::{Category, SpawnRule, Species, Voice};
use crate::mob::goals::Goal;

pub static HOGLIN: Species = Species {
    kind: EntityType::HOGLIN,
    name: "entity.minecraft.hoglin",
    category: Category::Monster,
    peaceful: false,
    despawns_far: true,
    // `checkHoglinSpawnRules` asks what a piglin's does: no nether wart below.
    spawn_rule: Some(SpawnRule::Piglin),
    size: [[1.396_484_4, 1.4, 1.19], [0.75, 0.85, 0.625]],
    max_health: 40.0,
    speed: 0.3_f32 as f64,
    follow_range: 16.0,
    attack_damage: 6.0,
    armor: 0.0,
    variants: None,
    volume: 1.0,
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_HOGLIN_HURT,
            death: SoundEvent::ENTITY_HOGLIN_DEATH,
            ambient: Some(SoundEvent::ENTITY_HOGLIN_AMBIENT),
            step: Some(SoundEvent::ENTITY_HOGLIN_STEP),
            eat: None,
        },
    )],
    young_voice: None,
    loot: "minecraft:entities/hoglin",
    young_flag: false,
    burns_in_day: false,
    spawn: None,
    // It is fed with it, but does not follow it: no `Goal::Tempt`.
    food: Some("minecraft:hoglin_food"),
    lure: None,
    goals: &[
        // `AnimalMakeLove` stands in its fight too, before its blows.
        (2, Goal::Breed(0.6_f32 as f64)),
        (3, Goal::Attack(1.0)),
        (5, Goal::FollowParent(0.6_f32 as f64)),
        (7, Goal::Stroll(0.4_f32 as f64)),
        (8, Goal::LookAtPlayer(8.0)),
        (8, Goal::LookAround),
    ],
    wool: false,
    lays: None,
};
