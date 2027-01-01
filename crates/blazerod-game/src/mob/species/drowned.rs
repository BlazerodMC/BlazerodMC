//! `Drowned`: a zombie of the water. It goes for nobody who is on land by day.

use blazerod_data::{EntityType, Item, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::{Pack, SpawnRule, Species, Voice, zombie};
use crate::mob::Mob;
use crate::mob::goals::Goal;

pub static DROWNED: Species = Species {
    kind: EntityType::DROWNED,
    name: "entity.minecraft.drowned",
    spawn_rule: Some(SpawnRule::Drowned),
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_DROWNED_HURT,
            death: SoundEvent::ENTITY_DROWNED_DEATH,
            ambient: Some(SoundEvent::ENTITY_DROWNED_AMBIENT),
            step: Some(SoundEvent::ENTITY_DROWNED_STEP),
            eat: None,
        },
    )],
    loot: "minecraft:entities/drowned",
    spawn: Some(spawn),
    goals: &[
        (1, Goal::ToWater(1.0)),
        (2, Goal::Attack(1.0)),
        (5, Goal::ToBeach(1.0)),
        (6, Goal::SwimUp(1.0)),
        (7, Goal::Stroll(1.0)),
        (8, Goal::LookAtPlayer(8.0)),
        (8, Goal::LookAround),
    ],
    ..zombie::BASE
};

/// What it says when it is in water.
pub(crate) const IN_WATER: Voice = Voice {
    hurt: SoundEvent::ENTITY_DROWNED_HURT_WATER,
    death: SoundEvent::ENTITY_DROWNED_DEATH_WATER,
    ambient: Some(SoundEvent::ENTITY_DROWNED_AMBIENT_WATER),
    step: Some(SoundEvent::ENTITY_DROWNED_STEP),
    eat: None,
};

fn stack(item: &str) -> Tag {
    let mut stack = Compound::new();
    stack.insert("id", Tag::String(item.into()));
    stack.insert("count", Tag::Int(1));
    Tag::Compound(stack)
}

/// A zombie's with what is in its hand, then the shell some hold in the other. The mount of
/// those with a trident is not there, and neither are their enchantments.
fn spawn(mob: &mut Mob, random: &mut LegacyRandom, special: f32, pack: &mut Pack) {
    let mut held = Compound::new();
    zombie::spawn_armed(mob, random, special, pack, |mob, random| {
        // `populateDefaultEquipmentSlots`, then the draw of an enchantment on what it holds.
        if f64::from(random.next_float()) > 0.9 {
            let trident = random.next_int_bounded(16) < 10;
            let item = if trident {
                "minecraft:trident"
            } else {
                "minecraft:fishing_rod"
            };
            held.insert("mainhand", stack(item));
            mob.set_tag("equipment", Tag::Compound(held.clone()));
        }
    });
    // What it holds may have been enchanted since.
    let mut held = match mob.tag("equipment") {
        Some(Tag::Compound(worn)) => worn.clone(),
        _ => held,
    };
    let trident = mob
        .equipped("mainhand")
        .is_some_and(|stack| stack.kind.item == Item::TRIDENT);
    if random.next_float() < 0.03 {
        held.insert("offhand", stack("minecraft:nautilus_shell"));
        // `setGuaranteedDrop`.
        let mut chances = Compound::new();
        chances.insert("offhand", Tag::Float(2.0));
        mob.set_tag("drop_chances", Tag::Compound(chances));
    }
    // The draw of the mount of one with a trident.
    if trident {
        random.next_float();
    }
    if !held.is_empty() {
        mob.set_tag("equipment", Tag::Compound(held));
    }
}
