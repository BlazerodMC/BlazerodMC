//! `MagmaCube`: a slime of the Nether, in armour by its size, which fire leaves alone.

use blazerod_data::{EntityType, SoundEvent};

use super::{SpawnRule, Species, Voice, slime};

pub static MAGMA_CUBE: Species = Species {
    kind: EntityType::MAGMA_CUBE,
    name: "entity.minecraft.magma_cube",
    spawn_rule: Some(SpawnRule::MagmaCube),
    speed: 0.2,
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_MAGMA_CUBE_HURT,
            death: SoundEvent::ENTITY_MAGMA_CUBE_DEATH,
            ambient: None,
            step: None,
            eat: None,
        },
    )],
    young_voice: Some(Voice {
        hurt: SoundEvent::ENTITY_MAGMA_CUBE_HURT_SMALL,
        death: SoundEvent::ENTITY_MAGMA_CUBE_DEATH_SMALL,
        ambient: None,
        step: None,
        eat: None,
    }),
    loot: "minecraft:entities/magma_cube",
    ..slime::BASE
};
