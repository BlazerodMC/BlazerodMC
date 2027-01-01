//! `BucketItem.use`: what a bucket points at is taken into it, or it is emptied there.

use blazerod_data::{Block, Fluid, Item, ParticleType, SoundEvent};
use blazerod_protocol::BlockPos;
use blazerod_world::save::GameType;
use blazerod_worldgen::mth::{cos, sin};

use super::place::BLOCKS_SOURCE;
use super::{Game, Playing, eating};
use crate::collision::BlockView;
use crate::fluid::bucket::{Emptied, User};
use crate::inventory::{Slot, Stack};
use crate::raycast;

/// `blockInteractionRange`, which creative widens.
pub(super) const RANGE: f64 = 4.5;
pub(super) const CREATIVE_RANGE: f64 = 0.5;
/// `LevelEvent.PARTICLES_DESTROY_BLOCK`.
const BREAK: i32 = 2001;

/// What a bucket item holds, `None` for any other item.
pub(super) fn content(item: Item) -> Option<Fluid> {
    match item.name() {
        "minecraft:bucket" => Some(Fluid::EMPTY),
        "minecraft:water_bucket" => Some(Fluid::WATER),
        "minecraft:lava_bucket" => Some(Fluid::LAVA),
        _ => None,
    }
}

/// `Player.calculateViewVector`.
pub(super) fn view(yaw: f32, pitch: f32) -> [f64; 3] {
    let x = pitch.to_radians();
    let y = -yaw.to_radians();
    let [across, up] = [cos(x), sin(x)];
    [sin(y) * across, -up, cos(y) * across].map(f64::from)
}

impl Playing {
    pub(super) fn holds_bucket(&mut self, offhand: bool) -> bool {
        let slot = match offhand {
            true => eating::OFF_HAND_SLOT,
            false => self.player.selected_slot.into(),
        };
        let stack = &self.player.inventory_mut().slots[slot];
        matches!(stack, Slot::Stack(stack) if content(stack.kind.item).is_some())
    }
}

impl Game {
    /// The use of the bucket in this hand.
    pub(super) fn use_bucket(&mut self, id: i32, offhand: bool) {
        let Some(changed) = self.try_bucket(id, offhand) else {
            return;
        };
        self.spawn_tosses(id);
        if let Some(playing) = self.players.get_mut(&id) {
            playing.send_slots(&changed);
        }
    }

    /// The slots to tell the client about, `None` if the hand holds no bucket which acts.
    fn try_bucket(&mut self, id: i32, offhand: bool) -> Option<Vec<usize>> {
        let playing = self.players.get_mut(&id)?;
        let slot = match offhand {
            true => eating::OFF_HAND_SLOT,
            false => playing.player.selected_slot.into(),
        };
        let Slot::Stack(stack) = &playing.player.inventory_mut().slots[slot] else {
            return None;
        };
        let (stack, fluid) = (stack.clone(), content(stack.kind.item)?);
        if playing.cooling_down(&stack) {
            return None;
        }
        let user = User {
            sneaking: playing.body.data.flag(crate::entity_data::SHIFT),
            creative: playing.player.game_mode == GameType::Creative,
        };
        let range = RANGE + if user.creative { CREATIVE_RANGE } else { 0.0 };
        let [x, y, z] = playing.player.position;
        let eye = [x, y + f64::from(playing.size().eye), z];
        let towards = view(playing.player.yaw, playing.player.pitch);
        let to = std::array::from_fn(|i| eye[i] + towards[i] * range);
        let hit = raycast::clip(&self.chunks, eye, to, fluid == Fluid::EMPTY)?;
        // Whatever follows, the client has predicted something of the hand.
        let kept = Some(vec![slot]);

        let playing = self.players.get(&id)?;
        let [x, y, z] = hit.pos;
        let pos = BlockPos { x, y, z };
        let inside = self.border.holds_block(x, z);
        // Adventure mode places through `can_place_on`, which is not read.
        if !playing.player.abilities.may_build || !inside || self.protected(playing, pos) {
            return kept;
        }

        if fluid == Fluid::EMPTY {
            let state = self.chunks.block_state(x, y, z)?;
            let Some(taken) = self.chunks.pick_up(hit.pos, user) else {
                return kept;
            };
            // Powder snow breaks as it is scooped (`PowderSnowBlock.pickupBlock`).
            if state.block() == Block::POWDER_SNOW {
                self.level_event(BREAK, hit.pos, state.id().into());
            }
            let at = self.players.get(&id)?.player.position;
            let sound = i32::from(taken.sound.id());
            self.play_sound(Some(id), at, sound, eating::PLAYERS_SOURCE, 1.0, 1.0);
            self.swing_arm(id, offhand);
            let item = Item::from_name(taken.item)?;
            let new = Stack::plain(item, 1);
            return Some(
                self.filled(id, slot, new, true)
                    .unwrap_or_else(|| vec![slot]),
            );
        }

        let beside = hit.face.from(hit.pos);
        let into = self.chunks.holds_water_itself(hit.pos) && fluid == Fluid::WATER;
        let at = if into { hit.pos } else { beside };
        let other = Some(beside);
        let Some(emptied) = self.chunks.empty_bucket(at, other, fluid, user) else {
            return kept;
        };
        self.swing_arm(id, offhand);
        match emptied {
            Emptied::Poured(at) => {
                let sound = match fluid {
                    Fluid::LAVA => SoundEvent::ITEM_BUCKET_EMPTY_LAVA,
                    _ => SoundEvent::ITEM_BUCKET_EMPTY,
                };
                let at = at.map(|c| f64::from(c) + 0.5);
                let sound = i32::from(sound.id());
                self.play_sound(Some(id), at, sound, BLOCKS_SOURCE, 1.0, 1.0);
            }
            Emptied::Evaporated(at) => {
                let at = at.map(|c| f64::from(c) + 0.5);
                let pitch = self.triangle(2.6, 0.8);
                let sound = i32::from(SoundEvent::BLOCK_FIRE_EXTINGUISH.id());
                self.play_sound(Some(id), at, sound, BLOCKS_SOURCE, 0.5, pitch);
                self.evaporation_smoke(at);
            }
        }
        if user.creative {
            return kept;
        }
        let empty = Item::from_name("minecraft:bucket")?;
        let new = Stack::plain(empty, 1);
        Some(
            self.filled(id, slot, new, true)
                .unwrap_or_else(|| vec![slot]),
        )
    }

    /// The smoke of the water which evaporates in the cell of middle `at`, around its corner.
    pub(super) fn evaporation_smoke(&mut self, at: [f64; 3]) {
        let corner = at.map(f64::floor);
        // `ALTERNATIVE`.
        self.send_particles_drawn(ParticleType::LARGE_SMOKE, corner, [1.0; 3], 0.0, 8, 1);
    }

    /// `ItemUtils.createFilledResult`: the item in `slot` becomes `new`, or one of the stack
    /// does. A creative player keeps it, and gets the new one too, unless `limited` and he has
    /// one. The slots changed, `None` if the slot may not change.
    pub(super) fn filled(
        &mut self,
        id: i32,
        slot: usize,
        mut new: Stack,
        limited: bool,
    ) -> Option<Vec<usize>> {
        let mut changed = vec![slot];
        let playing = self.players.get_mut(&id)?;
        let creative = playing.player.game_mode == GameType::Creative;
        let selected = playing.player.selected_slot.into();
        let inventory = playing.player.inventory_mut();
        if creative && limited {
            let has = |kept: &Slot| matches!(kept, Slot::Stack(kept) if kept.kind == new.kind);
            if !inventory.slots.iter().any(has) {
                changed.extend(inventory.add(&mut new, selected, true).unwrap_or_default());
            }
            return Some(changed);
        }
        // A slot which may not change gives nothing, or it would fill forever.
        if !creative && !inventory.take_one(slot) {
            return None;
        }
        inventory.built += new.kind.weight;
        // Only stacks which share their kind combine.
        inventory.adopt(&mut new);
        if !creative && inventory.slots[slot] == Slot::Empty {
            inventory.fill(slot, new);
        } else {
            changed.extend(
                inventory
                    .add(&mut new, selected, creative)
                    .unwrap_or_default(),
            );
            if new.count > 0 {
                playing.drop_item(new, false);
            }
        }
        Some(changed)
    }
}

#[cfg(test)]
mod tests;
