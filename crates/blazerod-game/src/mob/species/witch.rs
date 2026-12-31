//! `Witch`: what it is, and what `finalizeSpawn` draws for a new one.

use blazerod_data::{EntityType, SoundEvent};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::{Category, Pack, SpawnRule, Species, Voice};
use crate::mob::Mob;
use crate::mob::goals::Goal;

pub static WITCH: Species = Species {
    kind: EntityType::WITCH,
    name: "entity.minecraft.witch",
    category: Category::Monster,
    peaceful: false,
    despawns_far: true,
    spawn_rule: Some(SpawnRule::Monster),
    size: [[0.6, 1.95, 1.62]; 2],
    max_health: 26.0,
    speed: 0.25,
    follow_range: 16.0,
    attack_damage: 2.0,
    armor: 0.0,
    variants: None,
    volume: 1.0,
    // Its steps are those of the blocks, which are not read yet.
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_WITCH_HURT,
            death: SoundEvent::ENTITY_WITCH_DEATH,
            ambient: Some(SoundEvent::ENTITY_WITCH_AMBIENT),
            step: None,
            eat: None,
        },
    )],
    young_voice: None,
    loot: "minecraft:entities/witch",
    young_flag: false,
    burns_in_day: false,
    spawn: Some(spawn),
    food: None,
    lure: None,
    wool: false,
    lays: None,
    goals: &[
        (1, Goal::Float),
        (2, Goal::Throw(1.0)),
        (2, Goal::Stroll(1.0)),
        (3, Goal::LookAtPlayer(8.0)),
        (3, Goal::LookAround),
    ],
};

/// The draw of a patrol leader, which a witch never is.
fn spawn(_mob: &mut Mob, random: &mut LegacyRandom, _special: f32, _pack: &mut Pack) {
    random.next_float();
}
