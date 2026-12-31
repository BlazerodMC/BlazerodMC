//! The client predicts what it does; the server returns the truth: the content of its inventory
//! after a click (replayed on the server's own stacks) or a use, the held slot after a drop, the
//! blocks and `block_changed_ack` after a break or placement (`ServerGamePacketListenerImpl`,
//! `ServerPlayerGameMode.handleBlockBreakAction`). The only stacks applied from a client are those
//! of creative mode; breaking is in [`super::breaking`], placing in [`super::place`].

use blazerod_data::{Block, Item};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{BlockChangedAck, BlockUpdate};
use blazerod_protocol::play::serverbound::{ContainerInput, Direction, PlayerActionKind};
use blazerod_protocol::{BlockPos, VarInt};
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use super::place::Click;
use super::window::bookshelves;
use super::{Playing, Seen};
use crate::inventory::{Clicker, Creative, Inventory, MENU_SLOTS, Stack, index};
use crate::loaded_chunks::LoadedChunks;

/// `Player.DEFAULT_BLOCK_INTERACTION_RANGE`.
const BLOCK_RANGE: f64 = 4.5;
/// What creative mode adds to it (`creative_mode_block_range`).
const CREATIVE_RANGE: f64 = 0.5;
/// The server's margin on this reach.
const RANGE_BUFFER: f64 = 1.0;
/// Blocks to resend per player and per tick. Beyond that, the acknowledgment is enough: the client
/// goes back to what it knew, and nothing has changed. An honest client targets a few.
const STALE_BLOCKS: usize = 64;

/// What is waiting for the end of the tick.
#[derive(Debug, Default)]
pub(super) struct Predictions {
    /// The highest sequence to acknowledge (`ackBlockChangesUpTo`).
    ack: Option<i32>,
    stale: Vec<BlockPos>,
    /// A click on a block, for the game to answer.
    pub click: Option<Click>,
    /// The hand of a use which acts where it aims, a bucket or what is laid on water, for the
    /// game to answer.
    pub aimed: Option<bool>,
    /// The same of a spawn egg, which may act on water.
    pub egg: Option<bool>,
    /// A negative sequence: vanilla throws an exception and cuts the connection.
    pub broken: bool,
}

impl Predictions {
    /// False for a sequence that vanilla rejects.
    fn acknowledge(&mut self, sequence: i32) -> bool {
        if sequence < 0 {
            self.broken = true;
            return false;
        }
        self.ack = self.ack.max(Some(sequence));
        true
    }

    pub(super) fn resend(&mut self, pos: BlockPos) {
        if self.stale.len() < STALE_BLOCKS && !self.stale.contains(&pos) {
            self.stale.push(pos);
        }
    }
}

/// The first and last height of the world, if the chunk of `pos` is in memory.
pub(super) fn heights(chunks: &LoadedChunks, pos: BlockPos) -> Option<(i32, i32)> {
    let chunk = &chunks.get(chunk_of(pos))?.chunk;
    let height = chunk.sections().len() as i32 * 16;
    Some((chunk.min_y(), chunk.min_y() + height - 1))
}

pub(super) fn chunk_of(pos: BlockPos) -> ChunkPos {
    ChunkPos {
        x: pos.x >> 4,
        z: pos.z >> 4,
    }
}

/// `BlockPos.relative`.
fn beside(BlockPos { x, y, z }: BlockPos, face: Direction) -> BlockPos {
    let [dx, dy, dz] = match face {
        Direction::Down => [0, -1, 0],
        Direction::Up => [0, 1, 0],
        Direction::North => [0, 0, -1],
        Direction::South => [0, 0, 1],
        Direction::West => [-1, 0, 0],
        Direction::East => [1, 0, 0],
    };
    BlockPos {
        x: x + dx,
        y: y + dy,
        z: z + dz,
    }
}

/// `TickThrottler` of `dropSpamThrottler`: what a drop adds, and where drops are refused.
const DROP_SPAM_STEP: u32 = 20;
const DROP_SPAM_THRESHOLD: u32 = 1480;

impl Playing {
    /// `handleContainerClick`: a click in another window than the open one is ignored. Vanilla
    /// only sends the slots the client did not predict; with no hashes to know that, everything is
    /// sent again.
    pub(super) fn container_click(
        &mut self,
        chunks: &LoadedChunks,
        container: i32,
        slot: i16,
        button: i8,
        input: ContainerInput,
        seen: Seen,
    ) {
        self.acted();
        if container != self.window_id() {
            return;
        }
        if self.player.game_mode != GameType::Spectator && self.player.health > 0.0 {
            if !self.window_valid(chunks) {
                return;
            }
            let inventory = self.player.changed_inventory();
            let slots = inventory.map_or(MENU_SLOTS, Inventory::menu_len);
            if slot >= slots as i16 {
                return;
            }
            let who = Clicker {
                selected: self.player.selected_slot.into(),
                creative: self.player.game_mode == GameType::Creative,
                infinite: self.player.abilities.instabuild,
            };
            let mut before = self.worn_stacks();
            let level = self.player.xp_level;
            self.seat_at_table(chunks);
            let inventory = self.player.inventory_mut();
            inventory.seat_at_anvil(level, who.infinite);
            let dropped = inventory.click(slot, button, input, who);
            let let_go = std::mem::take(&mut inventory.thrown);
            self.body.equipment.touch();
            // Button 40 of a swap fills the off hand through `Inventory.setItem`, which is
            // silent: only the slot under the pointer is set by the player.
            if input == ContainerInput::Swap && button == 40 {
                let [.., off] = self.worn_stacks();
                before[4] = off;
            }
            self.heard_equipping(&before);
            for stack in dropped {
                self.drop_item(stack, true);
            }
            for stack in let_go {
                self.drop_item(stack, false);
            }
            // A click made on what the menu was before is not believed.
            if seen.state_id == self.body.equipment.state_id() {
                let equipment = &mut self.body.equipment;
                equipment.claimed(seen.changed, seen.carried);
                return;
            }
        }
        self.body.equipment.refresh();
    }

    /// What an enchanting table reads of the player and of the world.
    fn seat_at_table(&mut self, chunks: &LoadedChunks) {
        let Some(pos) = self.table() else {
            return;
        };
        let shelves = bookshelves(chunks, pos);
        let (level, infinite) = (self.player.xp_level, self.player.abilities.instabuild);
        self.player
            .inventory_mut()
            .seat_at_table(level, infinite, shelves);
    }

    /// `handleContainerButtonClick`: only the open window hears it, and a window has its
    /// buttons only while it is valid.
    pub(super) fn container_button(&mut self, chunks: &LoadedChunks, container: i32, button: i32) {
        self.acted();
        // The inventory's window, 0, has no button.
        if container == 0
            || container != self.window_id()
            || self.player.game_mode == GameType::Spectator
            || !self.window_valid(chunks)
        {
            return;
        }
        self.seat_at_table(chunks);
        if self.player.inventory_mut().press_button(button) {
            self.body.equipment.touch();
            self.body.equipment.refresh();
        }
    }

    /// `handleRenameItem`: the name typed at an anvil.
    pub(super) fn rename_item(&mut self, chunks: &LoadedChunks, name: &str) {
        if !self.window_valid(chunks) {
            return;
        }
        let (level, infinite) = (self.player.xp_level, self.player.abilities.instabuild);
        let Some(_) = self.player.changed_inventory() else {
            return;
        };
        let inventory = self.player.inventory_mut();
        inventory.seat_at_anvil(level, infinite);
        if inventory.rename(name) {
            self.body.equipment.touch();
            self.body.equipment.refresh();
        }
    }

    /// `handleContainerClose`, whatever the window the packet names: the cursor and the
    /// crafting grid go back into the inventory.
    pub(super) fn close_container(&mut self) {
        let selected = self.player.selected_slot.into();
        let held = self
            .player
            .changed_inventory()
            .is_some_and(|inventory| inventory.window_open() || !inventory.is_put_away());
        if held {
            let left = self.player.inventory_mut().put_away(selected);
            self.body.equipment.changed();
            for stack in left {
                self.drop_item(stack, false);
            }
        }
        self.forget_window();
    }

    /// `handleSetCreativeModeSlot`, which does not count as an action.
    pub(super) fn creative_slot(&mut self, slot: i16, stack: Creative) {
        if !self.player.abilities.instabuild {
            return;
        }
        let stack = match stack {
            Creative::Set(stack) => stack,
            Creative::Ignored => return,
            Creative::Refused(refusal) => {
                // Not a warning: a client could fill the log with it.
                log::debug!("Refused the creative stack of {}: {refusal:?}", self.name);
                self.body.equipment.refresh();
                return;
            }
        };
        if slot < 0 {
            self.creative_throw(stack);
        } else if (1..MENU_SLOTS as i16).contains(&slot) {
            let menu = slot as usize;
            let stripped = self.body.equipment.stripped();
            let before = self.worn_stacks();
            let inventory = self.player.inventory_mut();
            if inventory.creative_set(menu, stack, stripped, &mut self.originals) {
                self.heard_equipping(&before);
                self.body.equipment.sent(stripped & !(1 << menu));
                if let Some(written) = index(menu) {
                    let now = self.player.inventory_mut().slots[written].clone();
                    self.body.equipment.creative_set(written, &now);
                }
                // A grid slot: the result changes with it (`slotChangedCraftingGrid`).
                if (1..5).contains(&menu) {
                    self.body.equipment.refresh();
                }
            } else {
                self.body.equipment.refresh();
            }
        }
    }

    /// A creative drop, limited by `dropSpamThrottler`, which an empty stack counts against too.
    fn creative_throw(&mut self, stack: Option<Stack>) {
        if self.drop_spam >= DROP_SPAM_THRESHOLD {
            log::debug!("{} drops items too fast in creative mode", self.name);
            return;
        }
        self.drop_spam += DROP_SPAM_STEP;
        let Some(stack) = stack else {
            return;
        };
        let inventory = self.player.inventory_mut();
        match inventory.creative_drop(stack, &mut self.originals) {
            Some(stack) => self.drop_item(stack, true),
            None => self.body.equipment.refresh(),
        }
    }

    /// `handlePlayerAction`, once the client is loaded: any action counts. Mining is carried out
    /// by [`super::breaking`], which needs the whole game.
    pub(super) fn player_action(
        &mut self,
        action: PlayerActionKind,
        pos: BlockPos,
        face: u8,
        sequence: i32,
    ) {
        use PlayerActionKind as Kind;
        self.acted();
        let spectator = self.player.game_mode == GameType::Spectator;
        match action {
            Kind::SwapItemWithOffhand if !spectator => {
                let before = self.worn_stacks();
                self.swap_hands();
                self.heard_equipping(&before);
                self.stop_using();
            }
            Kind::ReleaseUseItem => self.release_using(),
            Kind::CancelUseItem => self.stop_using(),
            Kind::DropItem | Kind::DropAllItems if !spectator => {
                self.drop_held(action == Kind::DropAllItems);
                // `ServerPlayer.drop`.
                self.charge.reset();
            }
            Kind::StartDestroyBlock
            | Kind::ChangeDestroyDirection
            | Kind::AbortDestroyBlock
            | Kind::StopDestroyBlock => {
                if self.predictions.acknowledge(sequence) {
                    self.mining.request = Some((action, pos, face));
                }
            }
            _ => {}
        }
    }

    /// `handleUseItemOn`, once the client is loaded. The targeted point is relative to `pos`.
    pub(super) fn use_item_on(&mut self, chunks: &LoadedChunks, click: Click, sequence: i32) {
        if !self.predictions.acknowledge(sequence) {
            return;
        }
        // Filling or emptying what is held may give an item anywhere.
        let hand = self.hand_slot(click.offhand);
        let bottle = self.held(click.offhand);
        let bottle = bottle.is_some_and(|stack| stack.kind.item == Item::GLASS_BOTTLE);
        if bottle || self.holds_bucket(click.offhand) {
            self.body.equipment.refresh();
        } else {
            self.body.equipment.used(&[hand]);
        }
        let Click {
            pos, face, cursor, ..
        } = click;
        let on_the_block = [pos.x, pos.y, pos.z].iter().zip(cursor).all(|(&at, c)| {
            let at = f64::from(at);
            // False for NaN too.
            ((at + f64::from(c)) - (at + 0.5)).abs() < 1.000_000_1
        });
        if !self.within_reach(pos) || !on_the_block {
            return;
        }
        self.acted();
        // Whatever comes of it, the client receives these two as they end up. Outside the height,
        // only a message.
        if heights(chunks, pos).is_some_and(|(min, max)| (min..=max).contains(&pos.y)) {
            self.predictions.resend(pos);
            self.predictions.resend(beside(pos, face));
        }
        self.predictions.click = Some(click);
    }

    /// The weight of the results built in this tick.
    pub(super) fn built(&self) -> usize {
        let held = self.player.changed_inventory();
        held.map_or(0, |inventory| inventory.built)
    }

    /// What was built since `before` costs the tick like a stack a creative player sends.
    pub(super) fn charge_builds(&mut self, before: usize, load: &mut u64) {
        let price = (self.built().saturating_sub(before) / 8) as u64;
        self.travel.spent += price;
        *load += price;
    }

    /// `handleUseItem`, once the client is loaded.
    pub(super) fn use_item(&mut self, sequence: i32, offhand: bool, rotation: [f32; 2]) {
        if self.predictions.acknowledge(sequence) {
            self.acted();
            // The click looks where the client does.
            if rotation.iter().all(|a| a.is_finite()) {
                self.turn(rotation);
            }
            if self.holds_bucket(offhand) || self.floating_slot(offhand).is_some() {
                self.predictions.aimed = Some(offhand);
            } else if self.holds_egg(offhand) {
                self.predictions.egg = Some(offhand);
            } else if !self.start_using(offhand) {
                self.swap_equipment(offhand);
                let hand = self.hand_slot(offhand);
                // The hand, then the armor which the client may have put on.
                self.body.equipment.used(&[hand, 36, 37, 38, 39]);
            }
        }
    }

    /// `isWithinBlockInteractionRange` with its margin, from the eyes.
    pub(super) fn within_reach(&self, pos: BlockPos) -> bool {
        self.in_range(pos, RANGE_BUFFER)
    }

    /// `isWithinBlockInteractionRange(pos, buffer)`.
    pub(super) fn in_range(&self, pos: BlockPos, buffer: f64) -> bool {
        let creative = self.player.game_mode == GameType::Creative;
        let range = BLOCK_RANGE + if creative { CREATIVE_RANGE } else { 0.0 } + buffer;
        let [x, y, z] = self.player.position;
        let eye = [x, y + f64::from(self.size().eye), z];
        let gaps = eye.iter().zip([pos.x, pos.y, pos.z]).map(|(&eye, low)| {
            let low = f64::from(low);
            (low - eye).max(eye - (low + 1.0)).max(0.0)
        });
        gaps.map(|gap| gap * gap).sum::<f64>() < range * range
    }

    /// At the end of the tick: the blocks, then the acknowledgment.
    pub(super) fn settle_predictions(&mut self, chunks: &LoadedChunks) {
        for position in std::mem::take(&mut self.predictions.stale) {
            let Some(loaded) = chunks.get(chunk_of(position)) else {
                continue;
            };
            let state = match heights(chunks, position) {
                Some((min, max)) if (min..=max).contains(&position.y) => {
                    loaded.chunk.block(position.x, position.y, position.z)
                }
                // `Level.getBlockState` outside the height.
                _ => Block::VOID_AIR.default_state(),
            };
            let state = VarInt(state.id().into());
            self.send(&Clientbound::BlockUpdate(BlockUpdate { position, state }));
        }
        if let Some(sequence) = self.predictions.ack.take() {
            let sequence = VarInt(sequence);
            self.send(&Clientbound::BlockChangedAck(BlockChangedAck { sequence }));
        }
    }
}

#[cfg(test)]
mod tests;
