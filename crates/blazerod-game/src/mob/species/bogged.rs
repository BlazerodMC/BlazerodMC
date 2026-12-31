//! `Bogged`: a skeleton of the swamps, frailer and slower with its bow, whose arrows poison and
//! whose mushrooms can be shorn.

use blazerod_data::{EntityType, SoundEvent};

use super::{Species, Voice, skeleton};

pub static BOGGED: Species = Species {
    kind: EntityType::BOGGED,
    name: "entity.minecraft.bogged",
    max_health: 16.0,
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_BOGGED_HURT,
            death: SoundEvent::ENTITY_BOGGED_DEATH,
            ambient: Some(SoundEvent::ENTITY_BOGGED_AMBIENT),
            step: Some(SoundEvent::ENTITY_BOGGED_STEP),
            eat: None,
        },
    )],
    loot: "minecraft:entities/bogged",
    ..skeleton::BASE
};
