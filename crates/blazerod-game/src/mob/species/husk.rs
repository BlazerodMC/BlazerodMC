//! `Husk`: a zombie of the desert. What it does besides is in its conversions and its blow.

use blazerod_data::{EntityType, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::{Pack, SpawnRule, Species, Voice, zombie};
use crate::mob::Mob;

pub static HUSK: Species = Species {
    kind: EntityType::HUSK,
    name: "entity.minecraft.husk",
    spawn_rule: Some(SpawnRule::SurfaceMonster),
    size: [[0.6, 1.95, 1.74], [0.49, 0.98, 0.825]],
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_HUSK_HURT,
            death: SoundEvent::ENTITY_HUSK_DEATH,
            ambient: Some(SoundEvent::ENTITY_HUSK_AMBIENT),
            step: Some(SoundEvent::ENTITY_HUSK_STEP),
            eat: None,
        },
    )],
    loot: "minecraft:entities/husk",
    burns_in_day: false,
    spawn: Some(spawn),
    ..zombie::BASE
};

/// A zombie's, then whether it picks things up once more. Vanilla's camel husk and its riders
/// are not there.
fn spawn(mob: &mut Mob, random: &mut LegacyRandom, special: f32, pack: &mut Pack) {
    zombie::spawn(mob, random, special, pack);
    let picks_up = random.next_float() < 0.55 * special;
    mob.set_tag("CanPickUpLoot", Tag::Byte(picks_up.into()));
}
