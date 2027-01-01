//! `WitherSkeleton`: a tall skeleton of the fortresses with a stone sword, whose blow withers.

use blazerod_data::{EntityType, Item, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::{Pack, Species, Voice, skeleton};
use crate::mob::Mob;
use crate::mob::goals::Goal;

pub static WITHER_SKELETON: Species = Species {
    kind: EntityType::WITHER_SKELETON,
    name: "entity.minecraft.wither_skeleton",
    size: [[0.7, 2.4, 2.1], [0.7, 2.4, 2.1]],
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_WITHER_SKELETON_HURT,
            death: SoundEvent::ENTITY_WITHER_SKELETON_DEATH,
            ambient: Some(SoundEvent::ENTITY_WITHER_SKELETON_AMBIENT),
            step: Some(SoundEvent::ENTITY_WITHER_SKELETON_STEP),
            eat: None,
        },
    )],
    loot: "minecraft:entities/wither_skeleton",
    burns_in_day: false,
    spawn: Some(spawn),
    // With no bow, the melee goal of `AbstractSkeleton`.
    goals: &[
        (4, Goal::Attack(1.2)),
        (5, Goal::Stroll(1.0)),
        (6, Goal::LookAtPlayer(8.0)),
        (6, Goal::LookAround),
    ],
    ..skeleton::BASE
};

/// A stone sword, never enchanted, whether it picks things up, and a blow twice a skeleton's.
fn spawn(mob: &mut Mob, random: &mut LegacyRandom, special: f32, _pack: &mut Pack) {
    mob.equip("mainhand", Item::STONE_SWORD);
    let picks_up = random.next_float() < 0.55 * special;
    mob.set_tag("CanPickUpLoot", Tag::Byte(picks_up.into()));
    mob.set_base("minecraft:attack_damage", 4.0);
}
