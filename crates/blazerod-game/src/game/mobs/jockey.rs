//! Who `finalizeSpawn` puts on the back of a new creature (`Strider.finalizeSpawn`).

use blazerod_nbt::{Compound, Tag};
use blazerod_world::save::Difficulty;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use crate::mob::{BABY_AGE, Mob, Pack, STRIDER, ZOMBIFIED_PIGLIN};

/// The chance of a guaranteed drop (`DropChances.PRESERVE_ITEM_THRESHOLD` and over).
const GUARANTEED: f32 = 2.0;

fn one(item: &str) -> Tag {
    let mut stack = Compound::new();
    stack.insert("id", Tag::String(item.into()));
    stack.insert("count", Tag::Int(1));
    Tag::Compound(stack)
}

/// `setItemSlot`.
fn put(mob: &mut Mob, slot: &str, item: &str) {
    let mut equipment = match mob.tag("equipment") {
        Some(Tag::Compound(equipment)) => equipment.clone(),
        _ => Compound::new(),
    };
    equipment.insert(slot, one(item));
    mob.set_tag("equipment", Tag::Compound(equipment));
}

impl Game {
    /// One strider in thirty carries a zombified piglin which holds a warped fungus on a
    /// stick, where monsters appear; else one in ten carries a young one. `pack` says that
    /// this one is that young one, which carries nobody.
    pub(super) fn strider_jockey(&mut self, mob: &mut Mob, at: [f64; 3], pack: &Pack) {
        if pack.young == Some(true) {
            mob.set_age(BABY_AGE);
            return;
        }
        let monsters =
            self.game_rules.values.spawn_monsters && self.rules.difficulty != Difficulty::Peaceful;
        if self.entities.random.next_int_bounded(30) == 0 && monsters {
            // `Zombie.getSpawnAsBabyOdds`.
            let mut pack = Pack {
                young: Some(self.entities.random.next_float() < 0.05),
                ..Pack::default()
            };
            let mut rider = self.new_mob_of_pack(&ZOMBIFIED_PIGLIN, at, 0, &mut pack);
            put(&mut rider, "mainhand", "minecraft:warped_fungus_on_a_stick");
            put(mob, "saddle", "minecraft:saddle");
            let mut chances = Compound::new();
            chances.insert("saddle", Tag::Float(GUARANTEED));
            mob.set_tag("drop_chances", Tag::Compound(chances));
            mob.jockey = Some(Box::new(rider));
        } else if self.entities.random.next_int_bounded(10) == 0 {
            let mut pack = Pack {
                young: Some(true),
                ..Pack::default()
            };
            let rider = self.new_mob_of_pack(&STRIDER, at, 0, &mut pack);
            mob.jockey = Some(Box::new(rider));
        }
    }
}
