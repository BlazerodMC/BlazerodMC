//! `Skeleton`: what it is, and what `finalizeSpawn` gives a new one.

use blazerod_data::{EntityType, Item, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::{Category, Pack, SpawnRule, Species, Voice};
use crate::mob::Mob;
use crate::mob::goals::Goal;

/// What a stray and a bogged have too.
pub(super) const BASE: Species = Species {
    kind: EntityType::SKELETON,
    name: "entity.minecraft.skeleton",
    category: Category::Monster,
    peaceful: false,
    despawns_far: true,
    spawn_rule: Some(SpawnRule::Monster),
    size: [[0.6, 1.99, 1.74], [0.6, 1.99, 1.74]],
    max_health: 20.0,
    speed: 0.25,
    follow_range: 16.0,
    attack_damage: 2.0,
    armor: 0.0,
    variants: None,
    volume: 1.0,
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_SKELETON_HURT,
            death: SoundEvent::ENTITY_SKELETON_DEATH,
            ambient: Some(SoundEvent::ENTITY_SKELETON_AMBIENT),
            step: Some(SoundEvent::ENTITY_SKELETON_STEP),
            eat: None,
        },
    )],
    young_voice: None,
    loot: "minecraft:entities/skeleton",
    young_flag: false,
    burns_in_day: true,
    spawn: Some(spawn),
    food: None,
    lure: None,
    wool: false,
    lays: None,
    goals: &[
        (4, Goal::Bow(1.0)),
        (5, Goal::Stroll(1.0)),
        (6, Goal::LookAtPlayer(8.0)),
        (6, Goal::LookAround),
    ],
};

pub static SKELETON: Species = BASE;

/// Now and then armour, the bow in its hand, their enchantments, and whether it picks things
/// up. Vanilla's pumpkin heads of Halloween are not there.
pub(super) fn spawn(mob: &mut Mob, random: &mut LegacyRandom, special: f32, pack: &mut Pack) {
    mob.armor_up(random, special, pack.hard);
    mob.equip("mainhand", Item::BOW);
    mob.enchant_equipment(random, special);
    let picks_up = random.next_float() < 0.55 * special;
    mob.set_tag("CanPickUpLoot", Tag::Byte(picks_up.into()));
}
