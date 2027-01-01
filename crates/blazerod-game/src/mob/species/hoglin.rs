//! `Hoglin`: the beast of the crimson forest, which ages as an animal does. It does not fight,
//! breed or turn into a zoglin yet; what of that its file holds is kept.

use blazerod_data::{EntityType, SoundEvent};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::{Category, Species, Voice};
use crate::mob::goals::Goal;

pub static HOGLIN: Species = Species {
    kind: EntityType::HOGLIN,
    name: "entity.minecraft.hoglin",
    category: Category::Monster,
    peaceful: false,
    despawns_far: true,
    // The Nether does not make it yet: bastions and `/summon` do.
    spawn_rule: None,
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
    food: None,
    lure: None,
    goals: &[
        (7, Goal::Stroll(0.4_f32 as f64)),
        (8, Goal::LookAtPlayer(8.0)),
        (8, Goal::LookAround),
    ],
    wool: false,
    lays: None,
};

/// `Hoglin.finalizeSpawn`, before that of every animal and creature: one in five is young.
pub(crate) fn young(random: &mut LegacyRandom) -> bool {
    random.next_float() < 0.2
}
