//! `Slime`: what it is, and the size `finalizeSpawn` draws for a new one.

use blazerod_data::{EntityType, SoundEvent};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::{Category, Pack, SpawnRule, Species, Voice};
use crate::mob::Mob;
use crate::mob::goals::Goal;

/// What a magma cube has too.
pub(super) const BASE: Species = Species {
    kind: EntityType::SLIME,
    name: "entity.minecraft.slime",
    category: Category::Monster,
    peaceful: false,
    despawns_far: true,
    spawn_rule: Some(SpawnRule::Slime),
    // Of the smallest one: the others are so many times it.
    size: [[0.52, 0.52, 0.325]; 2],
    max_health: 1.0,
    speed: 0.3,
    follow_range: 16.0,
    attack_damage: 1.0,
    armor: 0.0,
    variants: None,
    // Four tenths for each size (`getSoundVolume`).
    volume: 0.4,
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_SLIME_HURT,
            death: SoundEvent::ENTITY_SLIME_DEATH,
            ambient: None,
            step: None,
            eat: None,
        },
    )],
    // That of a tiny one, young or not.
    young_voice: Some(Voice {
        hurt: SoundEvent::ENTITY_SLIME_HURT_SMALL,
        death: SoundEvent::ENTITY_SLIME_DEATH_SMALL,
        ambient: None,
        step: None,
        eat: None,
    }),
    loot: "minecraft:entities/slime",
    young_flag: false,
    burns_in_day: false,
    spawn: Some(spawn),
    food: None,
    lure: None,
    wool: false,
    lays: None,
    goals: &[
        (1, Goal::CubeFloat),
        (2, Goal::CubeAttack),
        (4, Goal::CubeTurn),
        (5, Goal::CubeHop),
    ],
};

pub static SLIME: Species = BASE;

/// `setSpawnSize`: one, two or four, a size larger more often where it is harder.
fn spawn(mob: &mut Mob, random: &mut LegacyRandom, special: f32, _pack: &mut Pack) {
    let mut scale = random.next_int_bounded(3);
    if scale < 2 && random.next_float() < 0.5 * special {
        scale += 1;
    }
    mob.set_size(1 << scale);
}
