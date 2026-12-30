//! What players get from experience orbs: the pickup, what mending takes of it, and the points.

use blazerod_data::SoundEvent;
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::TakeItemEntity;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::drop::PLAYER_HALF_WIDTH;
use super::posture;
use super::{Game, encoded};
use crate::collision::Bounds;
use crate::experience_orb::ExperienceOrb;
use crate::inventory::{OFFHAND, Slot};
use crate::tool;

const PLAYERS_SOURCE: i32 = 7;
/// Ticks between two orbs taken by one player (`takeXpDelay`).
const TAKE_DELAY: u8 = 2;
/// The slots of `EquipmentSlot.VALUES` a player has, but the main hand: off hand, feet, legs,
/// chest and head.
const WORN: [usize; 5] = [OFFHAND, 36, 37, 38, 39];

impl Game {
    /// The part of `Player.aiStep` about orbs: one of those touched, drawn at random.
    pub(super) fn pick_up_orbs(&mut self) {
        if self.orbs().is_empty() {
            return;
        }
        let ids: Vec<i32> = self.players.keys().copied().collect();
        for id in ids {
            let Some(playing) = self.players.get(&id) else {
                continue;
            };
            let player = &playing.player;
            if player.health <= 0.0
                || player.game_mode == GameType::Spectator
                || playing.take_xp_delay > 0
            {
                continue;
            }
            let [x, y, z] = player.position;
            let half = f64::from(PLAYER_HALF_WIDTH);
            let height = f64::from(posture::size(playing.body.pose).0);
            let area = Bounds {
                min: [x - half - 1.0, y - 0.5, z - half - 1.0],
                max: [x + half + 1.0, y + height + 0.5, z + half + 1.0],
            };
            let touched = self.entities.store.orbs_touching(area);
            let Ok(count @ 1..) = i32::try_from(touched.len()) else {
                continue;
            };
            let drawn = self.entities.random.next_int_bounded(count);
            if let Some(&orb) = touched.get(drawn.unsigned_abs() as usize) {
                self.take_orb(id, orb);
            }
        }
    }

    /// `ExperienceOrb.playerTouch`.
    fn take_orb(&mut self, id: i32, orb_id: i32) {
        let Some(orb) = self.entities.store.get_mut::<ExperienceOrb>(orb_id) else {
            return;
        };
        let value = orb.value;
        orb.count -= 1;
        let last = orb.count <= 0;
        orb.removed |= last;
        let take = encoded(&Clientbound::TakeItemEntity(TakeItemEntity {
            item_id: VarInt(orb_id),
            player_id: VarInt(id),
            amount: VarInt(1),
        }));
        let viewers = self.entities.store.index(orb_id);
        let viewers = viewers.map(|at| &self.entities.store.entry(at).tracked.viewers);
        if let (Ok(take), Some(viewers)) = (take, viewers) {
            for viewer in viewers {
                if let Some(viewer) = self.players.get_mut(viewer) {
                    viewer.out.push(take.clone());
                }
            }
        }
        if let Some(playing) = self.players.get_mut(&id) {
            playing.take_xp_delay = TAKE_DELAY;
        }
        let left = self.mend(id, value);
        if left > 0 {
            self.give_experience(id, left);
        }
        if last {
            self.remove_entities(&[orb_id]);
        }
    }

    /// `repairPlayerItems`: the points mend the damaged equipment with mending, one stack drawn
    /// at a time. Returns those left.
    fn mend(&mut self, id: i32, mut amount: i32) -> i32 {
        while amount > 0 {
            let Some(playing) = self.players.get_mut(&id) else {
                break;
            };
            let selected = usize::from(playing.player.selected_slot);
            let slots = &playing.player.inventory_mut().slots;
            let damaged: Vec<_> = std::iter::once(selected)
                .chain(WORN)
                .filter_map(|slot| {
                    let Slot::Stack(stack) = &slots[slot] else {
                        return None;
                    };
                    let (damage, _) = stack.durability().filter(|&(damage, _)| damage > 0)?;
                    (tool::enchantment(Some(stack), "minecraft:mending") > 0)
                        .then_some((slot, damage))
                })
                .collect();
            let Ok(count @ 1..) = i32::try_from(damaged.len()) else {
                break;
            };
            let drawn = self.entities.random.next_int_bounded(count);
            let Some(&(slot, damage)) = damaged.get(drawn.unsigned_abs() as usize) else {
                break;
            };
            // `enchantment/mending.json`: two points of durability for one of experience.
            let repairs = amount.saturating_mul(2);
            let repair = repairs.min(damage);
            let inventory = playing.player.inventory_mut();
            let Slot::Stack(stack) = &inventory.slots[slot] else {
                break;
            };
            let mended = stack.damaged(damage - repair);
            inventory.slots[slot] = Slot::Stack(mended);
            let out = &mut playing.out;
            let changed = &inventory.slots[slot];
            playing.body.equipment.send_changed(slot, changed, out);
            // In `long`: `repair * amount` may not fit, the quotient does.
            let spent = i64::from(repair) * i64::from(amount) / i64::from(repairs);
            amount -= i32::try_from(spent).unwrap_or(amount);
        }
        amount
    }

    /// `giveExperiencePoints`, with the sound of every fifth level.
    pub(super) fn give_experience(&mut self, id: i32, points: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if let Some(level) = playing.player.give_experience(points) {
            self.level_up_sound(id, level);
        }
    }

    /// The sound of a fifth level gained, once in five seconds.
    pub(super) fn level_up_sound(&mut self, id: i32, level: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if playing.level_up_at.saturating_add(100) >= playing.ticks {
            return;
        }
        playing.level_up_at = playing.ticks;
        let at = playing.player.position;
        let volume = if level > 30 { 1.0 } else { level as f32 / 30.0 };
        let sound = i32::from(SoundEvent::ENTITY_PLAYER_LEVELUP.id());
        self.play_sound(None, at, sound, PLAYERS_SOURCE, volume * 0.75, 1.0);
    }
}

#[cfg(test)]
mod tests;
