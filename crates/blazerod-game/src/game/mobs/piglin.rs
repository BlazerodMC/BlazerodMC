//! What players and piglins do to one another (`PiglinAi.mobInteract`, `stopHoldingOffHandItem`
//! and `wasHurtBy`): gold handed over, and what is thrown back for it.

use blazerod_data::Item;
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::{Hand, SwingAnimation, SwingKind};
use blazerod_world::save::GameType;

use super::Mob;
use crate::game::Game;
use crate::game::movement::View;
use crate::inventory::Stack;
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
        mob.set_offhand(Some(one.entry()));
        mob.admire(ADMIRES);
        self.use_up(id, slot);
        true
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
        if mob.piglin() && !mob.baby() && mob.holds_currency() {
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
