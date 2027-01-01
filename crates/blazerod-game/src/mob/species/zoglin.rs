//! `Zoglin`: a hoglin gone to rot, which goes after all that lives but its own kind and
//! creepers, and tosses what it hits.

use blazerod_data::{EntityType, SoundEvent};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::{Category, Pack, Species, Voice};
use crate::mob::Mob;
use crate::mob::goals::Goal;

pub static ZOGLIN: Species = Species {
    kind: EntityType::ZOGLIN,
    name: "entity.minecraft.zoglin",
    category: Category::Monster,
    peaceful: false,
    despawns_far: true,
    // No biome of ours lists it: a hoglin turns into one outside the Nether.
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
            hurt: SoundEvent::ENTITY_ZOGLIN_HURT,
            death: SoundEvent::ENTITY_ZOGLIN_DEATH,
            ambient: Some(SoundEvent::ENTITY_ZOGLIN_AMBIENT),
            step: Some(SoundEvent::ENTITY_ZOGLIN_STEP),
            eat: None,
        },
    )],
    young_voice: None,
    loot: "minecraft:entities/zoglin",
    young_flag: true,
    burns_in_day: false,
    spawn: Some(spawn),
    food: None,
    lure: None,
    goals: &[
        (3, Goal::Attack(1.0)),
        (7, Goal::Stroll(0.4_f32 as f64)),
        (8, Goal::LookAtPlayer(8.0)),
        (8, Goal::LookAround),
    ],
    wool: false,
    lays: None,
};

/// `finalizeSpawn`: one in five is young.
fn spawn(mob: &mut Mob, random: &mut LegacyRandom, _special: f32, _pack: &mut Pack) {
    if random.next_float() < 0.2 {
        mob.set_age(-1);
    }
}
