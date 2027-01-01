//! `ZombifiedPiglin`: a zombie of the Nether with a golden sword, which leaves players alone
//! until one hurts it or those around (`NeutralMob`).

use blazerod_data::{EntityType, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::{Pack, Species, Voice, zombie};
use crate::mob::Mob;
use crate::mob::goals::Goal;

pub static ZOMBIFIED_PIGLIN: Species = Species {
    kind: EntityType::ZOMBIFIED_PIGLIN,
    name: "entity.minecraft.zombified_piglin",
    // Portals and the Nether do not make it yet.
    spawn_rule: None,
    size: [[0.6, 1.95, 1.79], [0.49, 0.98, 0.78]],
    attack_damage: 5.0,
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_ZOMBIFIED_PIGLIN_HURT,
            death: SoundEvent::ENTITY_ZOMBIFIED_PIGLIN_DEATH,
            ambient: Some(SoundEvent::ENTITY_ZOMBIFIED_PIGLIN_AMBIENT),
            step: Some(SoundEvent::ENTITY_ZOMBIE_STEP),
            eat: None,
        },
    )],
    loot: "minecraft:entities/zombified_piglin",
    burns_in_day: false,
    spawn: Some(spawn),
    goals: &[
        (2, Goal::Attack(1.0)),
        (7, Goal::Stroll(1.0)),
        (8, Goal::LookAtPlayer(8.0)),
        (8, Goal::LookAround),
    ],
    ..zombie::BASE
};

/// A zombie's, with a golden sword in its hand, or one time in twenty a golden spear.
fn spawn(mob: &mut Mob, random: &mut LegacyRandom, special: f32, pack: &mut Pack) {
    zombie::spawn_armed(mob, random, special, pack, |mob, random| {
        let item = match random.next_int_bounded(20) {
            0 => "minecraft:golden_spear",
            _ => "minecraft:golden_sword",
        };
        let mut held = Compound::new();
        held.insert("id", Tag::String(item.into()));
        held.insert("count", Tag::Int(1));
        let mut equipment = Compound::new();
        equipment.insert("mainhand", Tag::Compound(held));
        mob.set_tag("equipment", Tag::Compound(equipment));
    });
}
