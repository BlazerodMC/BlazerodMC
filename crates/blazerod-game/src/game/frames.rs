//! Item frames: hung from their items, clicked, hit, and taken down.

use blazerod_data::{Block, Item, SoundEvent};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::arrows::NEUTRAL_SOURCE;
use super::place::{Click, towards};
use crate::block::Direction;
use crate::collision::{BlockView, Bounds, Collider, Mover};
use crate::entities::{Entity, section};
use crate::hanging::{Frame, frame_box};
use crate::inventory::{Slot, Stack, wire};

/// `Entity`'s flags, and the bit which hides it.
const FLAGS: u8 = 0;
const INVISIBLE: i8 = 0x20;
const DATA_DIRECTION: u8 = 8;
const DATA_ITEM: u8 = 9;
const DATA_ROTATION: u8 = 10;
/// What `handleInteract` allows beyond the reach of the player.
const BEYOND: f64 = 3.0;

/// What players are told of a frame.
pub(super) fn data(frame: &Frame) -> Vec<(u8, EntityValue<'static>)> {
    let slot = frame.item.clone().map_or(Slot::Empty, Slot::Stack);
    let flags = frame
        .invisible
        .then_some((FLAGS, EntityValue::Byte(INVISIBLE)));
    let shown = [
        (DATA_DIRECTION, EntityValue::Direction(frame.facing as i32)),
        (DATA_ITEM, EntityValue::ItemStack(wire(&slot))),
        (DATA_ROTATION, EntityValue::Int(frame.rotation.into())),
    ];
    flags.into_iter().chain(shown).collect()
}

fn inside(one: &Bounds, other: &Bounds) -> bool {
    (0..3).all(|a| one.min[a] < other.max[a] && one.max[a] > other.min[a])
}

fn middle(bounds: &Bounds) -> [f64; 3] {
    std::array::from_fn(|a| (bounds.min[a] + bounds.max[a]) / 2.0)
}

impl Game {
    /// Those which hang in this world.
    #[must_use]
    pub fn frames(&self) -> crate::entities::Of<'_, Frame> {
        self.entities.store.of()
    }

    /// `HangingEntityItem.useOn` of an item frame. False where nothing comes of it at all.
    pub(super) fn hang_frame(
        &mut self,
        id: i32,
        click: Click,
        slot: usize,
        heights: &std::ops::RangeInclusive<i32>,
    ) -> bool {
        let facing = towards(click.face);
        let BlockPos { x, y, z } = click.pos;
        let block = facing.from([x, y, z]);
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        let inventory = playing.player.inventory();
        let Slot::Stack(stack) = &inventory.slots[slot] else {
            return false;
        };
        let glow = stack.kind.item == Item::GLOW_ITEM_FRAME;
        if !heights.contains(&block[1]) {
            return false;
        }
        let uuid = self.random_uuid();
        let frame = Frame::new(self.last_entity_id + 1, uuid, glow, block, facing);
        // What may not hang there uses the click up all the same (`CONSUME`).
        if !self.border.holds_block(block[0], block[2]) || !self.holds_frame(&frame) {
            return true;
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return true;
        };
        let mut inventory = playing.player.inventory();
        if !playing.player.abilities.instabuild && inventory.take_one(slot) {
            *playing.player.inventory_mut() = inventory;
            playing.body.equipment.touch();
        }
        let sound = if glow {
            SoundEvent::ENTITY_GLOW_ITEM_FRAME_PLACE
        } else {
            SoundEvent::ENTITY_ITEM_FRAME_PLACE
        };
        self.frame_sound(&frame, sound);
        self.last_entity_id += 1;
        self.add_entity(frame);
        self.swing_arm(id, click.offhand);
        true
    }

    /// `ItemFrame.survives`: nothing in its way, something solid behind it, and no other frame
    /// where it is (two which look different ways never meet).
    fn holds_frame(&self, frame: &Frame) -> bool {
        if frame.fixed {
            return true;
        }
        let bounds = frame_box(frame.block, frame.facing);
        let within = Bounds {
            min: bounds.min.map(|c| c + 1.0e-7),
            max: bounds.max.map(|c| c - 1.0e-7),
        };
        if Collider::default().touches(&self.chunks, Mover::default(), within) {
            return false;
        }
        let step = frame.facing.from([0; 3]);
        let [x, y, z]: [i32; 3] = std::array::from_fn(|a| frame.block[a] - step[a]);
        // What cannot be looked at leaves it where it is.
        let Some(state) = self.chunks.block_state(x, y, z) else {
            return true;
        };
        let flat = !matches!(frame.facing, Direction::Down | Direction::Up);
        let diode = matches!(state.block(), Block::REPEATER | Block::COMPARATOR);
        if !(state.legacy_solid() || flat && diode) {
            return false;
        }
        let mut found = Vec::new();
        self.entities.store.find(
            section(bounds.min.map(|c| c - 1.0)),
            section(bounds.max.map(|c| c + 1.0)),
            None,
            |_, entity| match entity {
                Entity::Frame(other) => {
                    !other.removed
                        && other.id != frame.id
                        && inside(&frame_box(other.block, other.facing), &bounds)
                }
                _ => false,
            },
            &mut found,
        );
        found.is_empty()
    }

    fn frame_sound(&mut self, frame: &Frame, sound: SoundEvent) {
        let at = middle(&frame_box(frame.block, frame.facing));
        self.play_sound(None, at, i32::from(sound.id()), NEUTRAL_SOURCE, 1.0, 1.0);
    }

    /// `ItemFrame.interact`: the item of the hand goes in an empty frame, a full one turns.
    pub(super) fn use_frame(&mut self, id: i32, target: i32, offhand: bool) {
        let Some(frame) = self.entities.store.get::<Frame>(target) else {
            return;
        };
        let bounds = frame_box(frame.block, frame.facing);
        let (fixed, full, [x, _, z]) = (frame.fixed, frame.item.is_some(), frame.block);
        if !self.border.holds_block(x, z) {
            return;
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if playing.player.game_mode == GameType::Spectator
            || !playing.reaches_to_use(&bounds, BEYOND)
        {
            return;
        }
        // The client has filled or turned it by itself: everything is sent back.
        playing.answer_use(offhand, None, None);
        let slot = playing.hand_slot(offhand);
        let stack = playing.held(offhand);
        if fixed || (!full && stack.is_none()) {
            return;
        }
        if !full && !playing.player.abilities.instabuild {
            self.use_up(id, slot);
        }
        let Some(frame) = self.entities.store.get_mut::<Frame>(target) else {
            return;
        };
        let glow = frame.glow;
        let sound = if full {
            frame.rotation = (frame.rotation + 1) % 8;
            if glow {
                SoundEvent::ENTITY_GLOW_ITEM_FRAME_ROTATE_ITEM
            } else {
                SoundEvent::ENTITY_ITEM_FRAME_ROTATE_ITEM
            }
        } else {
            frame.item = stack.map(|mut stack| {
                stack.count = 1;
                stack
            });
            if glow {
                SoundEvent::ENTITY_GLOW_ITEM_FRAME_ADD_ITEM
            } else {
                SoundEvent::ENTITY_ITEM_FRAME_ADD_ITEM
            }
        };
        frame.dirty = true;
        let frame = frame.clone();
        self.frame_sound(&frame, sound);
        self.swing_arm(id, offhand);
    }

    /// `ItemFrame.hurtServer` for a blow of a player: what it shows falls first, then the frame.
    pub(super) fn punch_frame(&mut self, id: i32, target: i32) {
        let Some(frame) = self.entities.store.get::<Frame>(target) else {
            return;
        };
        let bounds = frame_box(frame.block, frame.facing);
        let (fixed, full, block) = (frame.fixed, frame.item.is_some(), frame.block);
        let invulnerable = frame.invulnerable();
        let [x, y, z] = block;
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let creative = playing.player.abilities.instabuild;
        if !self.border.holds_block(x, z)
            || self.protected(playing, BlockPos { x, y, z })
            || !playing.reaches(playing.held_stack().as_ref(), &bounds)
            || ((fixed || invulnerable) && !creative)
        {
            return;
        }
        if full && !fixed {
            self.empty_frame(target, creative);
        } else if self.break_frame(target, creative) {
            self.remove_entities(&[target]);
        }
    }

    fn empty_frame(&mut self, target: i32, creative: bool) {
        let Some(frame) = self.entities.store.get_mut::<Frame>(target) else {
            return;
        };
        let item = frame.item.take();
        frame.dirty = true;
        let frame = frame.clone();
        if !creative {
            self.drop_from_frame(&frame, None, item);
        }
        self.frame_sound(
            &frame,
            if frame.glow {
                SoundEvent::ENTITY_GLOW_ITEM_FRAME_REMOVE_ITEM
            } else {
                SoundEvent::ENTITY_ITEM_FRAME_REMOVE_ITEM
            },
        );
    }

    /// Takes the frame `target` down with what it shows, which `creative` blows do not give.
    /// Returns whether it was there: it is then marked, and the caller takes it out.
    pub(super) fn break_frame(&mut self, target: i32, creative: bool) -> bool {
        let Some(frame) = self.entities.store.get_mut::<Frame>(target) else {
            return false;
        };
        if frame.removed {
            return false;
        }
        frame.removed = true;
        let frame = frame.clone();
        self.frame_sound(
            &frame,
            if frame.glow {
                SoundEvent::ENTITY_GLOW_ITEM_FRAME_BREAK
            } else {
                SoundEvent::ENTITY_ITEM_FRAME_BREAK
            },
        );
        // What a fixed one holds goes with it.
        if !creative && !frame.fixed {
            let kind = if frame.glow {
                Item::GLOW_ITEM_FRAME
            } else {
                Item::ITEM_FRAME
            };
            let own = Stack::plain(kind, 1);
            self.drop_from_frame(&frame, Some(own), frame.item.clone());
        }
        true
    }

    /// The frame itself, always, then what it showed, by its drop chance: under the game rule
    /// `entity_drops`.
    fn drop_from_frame(&mut self, frame: &Frame, own: Option<Stack>, item: Option<Stack>) {
        if !self.game_rules.values.entity_drops {
            return;
        }
        let item = item.filter(|_| self.entities.random.next_float() < frame.drop_chance);
        let step = frame.facing.from([0; 3]);
        let mut at = middle(&frame_box(frame.block, frame.facing));
        at[0] += f64::from(step[0]) * f64::from(0.15_f32);
        at[2] += f64::from(step[2]) * f64::from(0.15_f32);
        if frame.facing == Direction::Down {
            at[1] -= 0.25;
        }
        for stack in own.into_iter().chain(item) {
            let mut entity = self.new_item(at, stack);
            entity.pickup_delay = 10;
            self.add_item(entity);
        }
    }

    /// The look at what holds it, at the frame at `at` of the list, if it is one.
    pub(super) fn check_frame(&mut self, at: usize) -> bool {
        let Some(frame) = self.entities.store.at::<Frame>(at) else {
            return false;
        };
        if !self.holds_frame(frame) {
            let id = frame.id;
            self.break_frame(id, false);
        }
        true
    }

    /// A blast takes down whole whatever is not fixed to stay. That of `owner`, a creative
    /// player, goes through `Invulnerable` and gives nothing.
    pub(super) fn frame_in_blast(&mut self, target: i32, owner: Option<i32>) {
        let Some(frame) = self.entities.store.get::<Frame>(target) else {
            return;
        };
        let owner = owner.and_then(|id| self.players.get(&id));
        let creative = owner.is_some_and(|playing| playing.player.abilities.instabuild);
        let spared = frame.invulnerable() && !creative;
        if !frame.fixed && !spared && self.break_frame(target, creative) {
            self.remove_entities(&[target]);
        }
    }
}

#[cfg(test)]
mod tests;
