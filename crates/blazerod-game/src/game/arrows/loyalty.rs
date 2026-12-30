//! Loyalty (`ThrownTrident.tick`): a trident which has had its hit flies back to whoever threw
//! it, or falls as an item if they can no longer take it.

use blazerod_data::SoundEvent;
use blazerod_world::save::GameType;

use super::NEUTRAL_SOURCE;
use crate::arrow::{Arrow, Pickup};
use crate::game::Game;
use crate::game::entities::ticks;
use crate::game::posture;

/// How much of the way up it is lifted, and what pulls it, for each level.
const LIFT: f64 = 0.015;
const PULL: f64 = 0.05;
/// What it keeps of its speed.
const KEPT: f64 = 0.95;
/// The pickup delay of `spawnAtLocation`.
const DELAY: i32 = 10;

impl Game {
    /// Before the arrows move: what their owners pull back.
    pub(in crate::game) fn bring_back_tridents(&mut self) {
        let loyal: Vec<i32> = self
            .arrows()
            .iter()
            .filter(|arrow| arrow.loyalty() > 0 && (arrow.dealt || arrow.returning))
            .filter(|arrow| {
                let [x, _, z] = arrow.position.map(|c| c.floor() as i32);
                ticks(&self.chunks, &self.tickets, [x >> 4, z >> 4])
            })
            .map(|arrow| arrow.id)
            .collect();
        for id in loyal {
            self.bring_back(id);
        }
    }

    fn bring_back(&mut self, id: i32) {
        let Some(owner) = self.entities.store.get::<Arrow>(id).and_then(|a| a.owner) else {
            return;
        };
        // Of one who is not there, it stays where it is.
        let Some(playing) = self.players.values().find(|playing| playing.uuid == owner) else {
            return;
        };
        let player = &playing.player;
        let can_take = player.health > 0.0 && player.game_mode != GameType::Spectator;
        let [x, y, z] = player.position;
        let eyes = [x, y + f64::from(posture::size(playing.body.pose).1), z];
        let Some(trident) = self.entities.store.get_mut::<Arrow>(id) else {
            return;
        };
        if !can_take {
            let (pickup, stack) = (trident.pickup, trident.stack.clone());
            let [x, y, z] = trident.position;
            self.remove_entities(&[id]);
            if pickup == Pickup::Allowed {
                let mut item = self.new_item([x, y + f64::from(0.1_f32), z], stack);
                item.pickup_delay = DELAY;
                self.add_item(item);
            }
            return;
        }
        let way: [f64; 3] = std::array::from_fn(|a| eyes[a] - trident.position[a]);
        let level = f64::from(trident.loyalty());
        trident.position[1] += way[1] * LIFT * level;
        let length = way.iter().map(|v| v * v).sum::<f64>().sqrt();
        // `Vec3.normalize`: nothing for what is as good as no way at all.
        let pull = if length < f64::from(1.0e-5_f32) {
            0.0
        } else {
            PULL * level / length
        };
        trident.velocity = std::array::from_fn(|a| trident.velocity[a] * KEPT + way[a] * pull);
        trident.needs_sync = true;
        if !std::mem::replace(&mut trident.returning, true) {
            trident.dirty = true;
            let at = trident.position;
            let sound = i32::from(SoundEvent::ITEM_TRIDENT_RETURN.id());
            self.play_sound(None, at, sound, NEUTRAL_SOURCE, 10.0, 1.0);
        }
    }
}
