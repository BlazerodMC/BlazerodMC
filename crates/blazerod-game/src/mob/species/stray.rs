//! `Stray`: a skeleton of the cold, whose arrows slow.

use blazerod_data::{EntityType, SoundEvent};

use super::{SpawnRule, Species, Voice, skeleton};

pub static STRAY: Species = Species {
    kind: EntityType::STRAY,
    name: "entity.minecraft.stray",
    spawn_rule: Some(SpawnRule::ColdMonster),
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_STRAY_HURT,
            death: SoundEvent::ENTITY_STRAY_DEATH,
            ambient: Some(SoundEvent::ENTITY_STRAY_AMBIENT),
            step: Some(SoundEvent::ENTITY_STRAY_STEP),
            eat: None,
        },
    )],
    loot: "minecraft:entities/stray",
    ..skeleton::BASE
};
