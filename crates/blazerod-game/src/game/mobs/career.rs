//! What a trade does for the villager who made it (`Villager.rewardTradeXp`): experience, the
//! orbs which fall, and the next level with its offers.

use blazerod_data::MobEffect;
use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::random::RandomSource;

use crate::effect::Instance;
use crate::experience_orb::ExperienceOrb;
use crate::game::Game;
use crate::loot::Offer;
use crate::mob::Mob;

/// The experience at which a villager leaves level 1, 2, 3 and 4 (`VillagerData`). The fifth
/// is the last.
const NEXT_LEVEL: [i32; 4] = [10, 70, 150, 250];
/// The orb of a trade: this and up to three more, and five more when the level rises.
const ORB: i32 = 3;
const ORB_MORE: i32 = 4;
const ORB_RISING: i32 = 5;
/// The ticks of the regeneration of one who rises.
const REGENERATION: i32 = 200;

impl Game {
    /// The villager `id` has sold `offer` once. Whether it rose a level, which changes what it
    /// offers.
    pub(in crate::game) fn reward_trade(&mut self, id: i32, offer: &Offer) -> bool {
        let amount = ORB + self.entities.random.next_int_bounded(ORB_MORE);
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return false;
        };
        let xp = mob.tag("Xp").and_then(Tag::as_int).unwrap_or(0);
        let xp = xp.saturating_add(offer.xp);
        mob.set_tag("Xp", Tag::Int(xp));
        let level = mob.villager_data()[2];
        let next = usize::try_from(level - 1).ok();
        let next = next.and_then(|at| NEXT_LEVEL.get(at));
        let rises = next.is_some_and(|&next| xp >= next);
        let mut amount = amount;
        if rises {
            amount += ORB_RISING;
            let data = mob.tag("VillagerData").cloned();
            let mut data = match data {
                Some(Tag::Compound(data)) => data,
                _ => Compound::new(),
            };
            data.insert("level", Tag::Int(level + 1));
            mob.set_tag("VillagerData", Tag::Compound(data));
            mob.add_effect(MobEffect::REGENERATION, Instance::new(REGENERATION, 0));
        }
        let [x, y, z] = mob.position;
        if rises {
            self.add_offers(id);
        }
        if offer.reward_xp {
            self.drop_orb([x, y + 0.5, z], amount);
        }
        rises
    }

    /// `updateTrades`: the offers of the level which the villager has now join those it has.
    fn add_offers(&mut self, id: i32) {
        let Some(drawn) = self.draw_offers(id) else {
            return;
        };
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        let mut offers = match mob.tag("Offers") {
            Some(Tag::Compound(offers)) => offers.clone(),
            _ => Compound::new(),
        };
        let mut recipes = match offers.get("Recipes") {
            Some(Tag::List(recipes)) => recipes.clone(),
            _ => Vec::new(),
        };
        recipes.extend(drawn);
        offers.insert("Recipes", Tag::List(recipes));
        mob.set_tag("Offers", Tag::Compound(offers));
    }

    /// One orb of `value`, which joins no other.
    fn drop_orb(&mut self, position: [f64; 3], value: i32) {
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let random = &mut self.entities.random;
        let id = self.last_entity_id;
        let orb = ExperienceOrb::thrown(id, uuid, position, [0.0; 3], value, random);
        self.add_entity(orb);
    }
}
