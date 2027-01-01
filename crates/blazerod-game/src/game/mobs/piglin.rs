//! What players and piglins do to one another (`PiglinAi.mobInteract`, `stopHoldingOffHandItem`
//! and `wasHurtBy`): gold handed over, and what is thrown back for it.

use blazerod_data::{EntityType, Item};
use blazerod_nbt::Tag;
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::{Hand, SwingAnimation, SwingKind, TakeItemEntity};
use blazerod_world::save::GameType;

use super::Mob;
use crate::collision::Bounds;
use crate::game::Game;
use crate::game::movement::View;
use crate::inventory::Stack;
use crate::item_entity::ItemEntity;
use crate::loot::Context;
use crate::raycast::clip_colliders;

/// `ADMIRE_DURATION`.
const ADMIRES: u32 = 119;
/// The ticks it admires nothing after a player hurt it.
const PUT_OFF: u32 = 400;
const TABLE: &str = "minecraft:gameplay/piglin_bartering";
/// `BehaviorUtils.throwItem`: how far below the eyes, and how fast.
const HAND_BELOW_EYES: f64 = 0.3;
const THROW: f64 = 0.3;
const SWING: i32 = 6;
/// The ticks between two looks for gold, how far one is seen from and walked to from, and the
/// ticks it tries to reach one, and then leaves it be.
const LOOKS_EVERY: i64 = 20;
const SEES: f64 = 32.0;
const WALKS_WITHIN: f64 = 9.0;
const TRIES: u32 = 200;
/// How far the grown ones hear of a hit.
const BROADCAST: f64 = 16.0;
/// How much farther than its target one may be, in squared blocks, and still be turned to.
const FARTHER: f64 = 16.0;
/// The eyes of a standing player.
const EYES: f64 = 1.62;

impl Game {
    /// A gold ingot held to a piglin which may take it: it takes one.
    pub(super) fn barter_with(&mut self, id: i32, target: i32, stack: &Stack, slot: usize) -> bool {
        let Some(mob) = self.entities.store.get_mut::<Mob>(target) else {
            return false;
        };
        if !mob.piglin() || stack.kind.item != Item::GOLD_INGOT || !mob.may_admire() {
            return false;
        }
        let mut one = stack.clone();
        one.count = 1;
        mob.hold_gold(one.entry());
        mob.admire(ADMIRES);
        self.use_up(id, slot);
        true
    }

    /// `PiglinAi.angerNearbyPiglins`: `player` opened or mined what piglins guard. Those
    /// within 16 blocks of their box who idle turn against them; with `seen_only`, those who
    /// see them.
    pub(in crate::game) fn anger_piglins(&mut self, player: i32, seen_only: bool) {
        let Some(playing) = self.players.get(&player) else {
            return;
        };
        let bounds = playing.bounds();
        let area = Bounds {
            min: bounds.min.map(|c| c - BROADCAST),
            max: bounds.max.map(|c| c + BROADCAST),
        };
        let piglins = self.entities.store.mobs_within(area, |mob| {
            mob.species.kind == EntityType::PIGLIN && !mob.dead()
        });
        if piglins.is_empty() {
            return;
        }
        let followers = self.followers();
        let Some(one) = followers.into_iter().find(|one| one.id == player) else {
            return;
        };
        let [x, y, z] = one.position;
        let theirs = [x, y + one.eye_height, z];
        for id in piglins {
            let view = View::new(&self.chunks);
            let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
                continue;
            };
            let [x, y, z] = mob.position;
            let eyes = [x, y + mob.eye_height(), z];
            if !seen_only || clip_colliders(&view, eyes, theirs).is_none() {
                mob.takes_offence(&one);
            }
        }
    }

    /// Gold on the ground (`NearestItemSensor`, `GoToWantedItem`, `StartAdmiringItemIfSeen`,
    /// the two ways of giving it up, and `pickUpItem`), for the grown piglins.
    pub(in crate::game) fn piglins_seek_gold(&mut self) {
        let seekers: Vec<i32> = self
            .mobs()
            .iter()
            .filter(|mob| mob.piglin() && !mob.baby() && !mob.dead() && !mob.no_ai)
            .map(|mob| mob.id)
            .collect();
        for id in seekers {
            self.seek_gold(id);
        }
    }

    fn seek_gold(&mut self, id: i32) {
        let Some(mob) = self.entities.store.get::<Mob>(id) else {
            return;
        };
        // `mobGriefing`, and `CanPickUpLoot`.
        if !mob.griefs || mob.tag("CanPickUpLoot").and_then(Tag::as_int) != Some(1) {
            return;
        }
        let [x, y, z] = mob.position;
        let eyes = [x, y + mob.eye_height(), z];
        let mut wanted = mob.brain.wanted;
        if (self.time + i64::from(id)).rem_euclid(LOOKS_EVERY) == 0 {
            wanted = self.nearest_gold(mob.position, eyes);
        }
        let item = wanted.and_then(|item| {
            let found = self.entities.store.get::<ItemEntity>(item)?;
            (!found.removed).then(|| (item, found.position))
        });
        let holds = mob.holds_in_offhand();
        let bounds = mob.body.bounds();
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        mob.brain.wanted = item.map(|item| item.0);
        if holds {
            return;
        }
        let near = item.filter(|&(_, at)| {
            let squared: f64 = (0..3).map(|i| (at[i] - mob.position[i]).powi(2)).sum();
            squared < WALKS_WITHIN * WALKS_WITHIN
        });
        if !mob.admiring() {
            if near.is_some() && mob.may_seek() {
                mob.admire(ADMIRES);
            }
            return;
        }
        let Some((item, at)) = near else {
            mob.stop_admiring(false, 0);
            return;
        };
        // `StopAdmiringIfTiredOfTryingToReachItem`.
        mob.brain.reaching += 1;
        if mob.brain.reaching > TRIES {
            mob.stop_admiring(false, 0);
            mob.give_up_walking(TRIES);
            mob.brain.reaching = 0;
            return;
        }
        mob.seek(at);
        let reach = Bounds {
            min: [bounds.min[0] - 1.0, bounds.min[1], bounds.min[2] - 1.0],
            max: [bounds.max[0] + 1.0, bounds.max[1], bounds.max[2] + 1.0],
        };
        if self
            .entities
            .store
            .items_within(reach, |one| one.pickup_delay == 0)
            .contains(&item)
        {
            self.take_gold(id, item);
        }
    }

    /// The nearest gold ingot within 32 blocks, 16 up or down, which is in sight.
    fn nearest_gold(&self, from: [f64; 3], eyes: [f64; 3]) -> Option<i32> {
        let [x, y, z] = from;
        let area = Bounds {
            min: [x - SEES, y - SEES / 2.0, z - SEES],
            max: [x + SEES, y + SEES / 2.0, z + SEES],
        };
        let gold = self
            .entities
            .store
            .items_within(area, |item| item.stack.kind.item == Item::GOLD_INGOT);
        let view = View::new(&self.chunks);
        let mut near: Vec<(f64, [f64; 3], i32)> = gold
            .into_iter()
            .filter_map(|id| {
                let at = self.entities.store.get::<ItemEntity>(id)?.position;
                let squared: f64 = (0..3).map(|i| (at[i] - from[i]).powi(2)).sum();
                (squared <= SEES * SEES).then_some((squared, at, id))
            })
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Nearest first: the first one seen ends the search.
        let seen =
            |at: [f64; 3]| clip_colliders(&view, eyes, [at[0], at[1] + 0.125, at[2]]).is_none();
        near.into_iter().find(|one| seen(one.1)).map(|one| one.2)
    }

    /// One ingot off the pile into its other hand, which all who see it are shown.
    fn take_gold(&mut self, id: i32, item: i32) {
        let Some(found) = self.entities.store.get_mut::<ItemEntity>(item) else {
            return;
        };
        let mut one = found.stack.clone();
        one.count = 1;
        found.stack.count -= 1;
        found.removed = found.stack.count == 0;
        let gone = found.removed;
        if let Some(mob) = self.entities.store.get_mut::<Mob>(id) {
            mob.hold_gold(one.entry());
            mob.admire(ADMIRES);
            mob.brain.reaching = 0;
        }
        let take = Clientbound::TakeItemEntity(TakeItemEntity {
            item_id: VarInt(item),
            player_id: VarInt(id),
            amount: VarInt(1),
        });
        self.send_to_viewers(item, &take);
        if gone {
            self.remove_entities(&[item]);
        }
    }

    /// The admiring is over: the gold is gone, and something is thrown for it.
    pub(super) fn barter(&mut self, id: i32) {
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        if mob.baby() || !mob.holds_currency() {
            return;
        }
        mob.set_offhand(None);
        let (position, eyes) = (mob.position, mob.eye_height());
        let context = Context {
            this_entity: true,
            ..Context::default()
        };
        let stacks = self.roll_entity_loot(TABLE, None, &context);
        if stacks.is_empty() {
            return;
        }
        // Towards the nearest player it may see, at the height of their chest.
        let near = |at: [f64; 3]| (0..3).map(|i| (at[i] - position[i]).powi(2)).sum::<f64>();
        // `NEAREST_VISIBLE_PLAYER`: no spectator, and in sight.
        let view = View::new(&self.chunks);
        let mine = [position[0], position[1] + eyes, position[2]];
        let nearest = self
            .players
            .values()
            .filter(|playing| playing.player.game_mode != GameType::Spectator)
            .map(|playing| playing.player.position)
            .filter(|&at| near(at) <= 16.0 * 16.0)
            .filter(|&[x, y, z]| clip_colliders(&view, mine, [x, y + EYES, z]).is_none())
            .min_by(|&a, &b| near(a).total_cmp(&near(b)));
        let towards = match nearest {
            Some([x, y, z]) => [x, y + 1.0, z],
            None => [position[0], position[1] + 1.0, position[2]],
        };
        let mut way: [f64; 3] = std::array::from_fn(|i| towards[i] - position[i]);
        let length = way.iter().map(|c| c * c).sum::<f64>().sqrt();
        way = way.map(|c| {
            if length > 1.0e-4 {
                c / length * THROW
            } else {
                0.0
            }
        });
        let hand = [
            position[0],
            position[1] + eyes - HAND_BELOW_EYES,
            position[2],
        ];
        let swing = Clientbound::SwingAnimation(SwingAnimation {
            entity_id: VarInt(id),
            hand: Hand::Off,
            kind: SwingKind::Whack,
            duration: VarInt(SWING),
        });
        self.send_to_viewers(id, &swing);
        for stack in stacks {
            let mut item = self.new_item(hand, stack);
            item.velocity = way;
            item.pickup_delay = crate::game::drops::DEFAULT_PICKUP_DELAY;
            self.add_item(item);
        }
    }

    /// `wasHurtBy`: a hit ends the admiring, and what it held is lost to all; a player who
    /// dealt it is hated by the grown ones around.
    pub(super) fn hurt_piglin(&mut self, id: i32, player: Option<i32>) {
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        if !mob.piglin_kind() {
            return;
        }
        // `stopHoldingOffHandItem` with no barter: the currency of a grown one is lost. A
        // brute's hands are left alone.
        // One which the hit killed has it still, and drops it.
        if mob.piglin() && !mob.baby() && !mob.dead() && mob.holds_currency() {
            mob.set_offhand(None);
        }
        mob.stop_admiring(player.is_some(), PUT_OFF);
        let Some(by) = player else {
            return;
        };
        let Some((hated, them)) = self
            .players
            .get(&by)
            .map(|one| (one.uuid, one.player.position))
        else {
            return;
        };
        // `maybeRetaliate`: not to one much farther than whom it is already after.
        let far = |from: [f64; 3], to: [f64; 3]| {
            let squared: f64 = (0..3).map(|i| (from[i] - to[i]).powi(2)).sum();
            squared.sqrt()
        };
        let at = mob.position;
        let after = mob.hunt.target.and_then(|id| self.players.get(&id));
        if after.is_some_and(|one| {
            far(at, them).powi(2) > far(at, one.player.position).powi(2) + FARTHER
        }) {
            return;
        }
        // `broadcastAngerTarget`: the grown ones around turn to the nearer of the two.
        let near: Vec<(i32, bool)> = self
            .mobs()
            .iter()
            .filter(|one| one.piglin_kind() && !one.baby() && !one.dead())
            .filter(|one| far(one.position, at) <= BROADCAST)
            .map(|one| {
                let angry = one.brain.angry_at.get().and_then(|uuid| {
                    let mut players = self.players.values();
                    players.find(|playing| playing.uuid == uuid)
                });
                let nearer = angry.is_none_or(|angry| {
                    far(one.position, them) < far(one.position, angry.player.position)
                });
                (one.id, nearer || one.id == id)
            })
            .collect();
        for (one, turns) in near {
            if turns && let Some(mob) = self.entities.store.get_mut::<Mob>(one) {
                mob.anger_at(hated);
            }
        }
    }
}

#[cfg(test)]
mod tests;
