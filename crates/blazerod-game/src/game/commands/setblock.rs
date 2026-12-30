//! `SetBlockCommand`, and what it shares with the other commands which write blocks.

use super::rotate::Stance;
use blazerod_data::{Block, BlockState};
use blazerod_protocol::BlockPos;
use blazerod_text::Text;

use super::{Action, ConsoleOutput, Source};
use crate::collision::BlockView;
use crate::command::{ArgumentType, BlockInput, Tree, Value, Vec3};
use crate::fluid::left_by;
use crate::game::Game;
use crate::game::breaking::DESTROY_PARTICLES;
use crate::game::drops::kept_back;
use crate::game::prediction::chunk_of;
use crate::loot::{Broken, Cause};
use crate::world_change::{
    UPDATE_ALL, UPDATE_CLIENTS, UPDATE_KNOWN_SHAPE, UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS,
    UPDATE_SKIP_ON_PLACE, UPDATE_SUPPRESS_DROPS,
};

/// The bounds of `Level.isInWorldBounds` across.
const WIDTH_LIMIT: i32 = 30_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Replace,
    Destroy,
    Keep,
    Strict,
}

pub(super) fn register(tree: &mut Tree<Action>, root: usize) {
    let setblock = tree.literal(root, "setblock");
    tree.require(setblock, 2);
    let pos = tree.argument(setblock, "pos", ArgumentType::BlockPos);
    let block = tree.argument(pos, "block", ArgumentType::BlockState);
    tree.executes(block, Action::SetBlock(Mode::Replace));
    for (name, mode) in [
        ("destroy", Mode::Destroy),
        ("keep", Mode::Keep),
        ("replace", Mode::Replace),
        ("strict", Mode::Strict),
    ] {
        let literal = tree.literal(block, name);
        tree.executes(literal, Action::SetBlock(mode));
    }
}

/// The flags of a block written by a command: told to the watchers, what a block entity which
/// goes held being lost with it. A strict write leaves everything around as it is too.
pub(super) fn write_flags(strict: bool) -> u16 {
    let flags = UPDATE_CLIENTS | UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS;
    match strict {
        true => flags | UPDATE_KNOWN_SHAPE | UPDATE_SUPPRESS_DROPS | UPDATE_SKIP_ON_PLACE,
        false => flags,
    }
}

impl Game {
    /// `setblock <pos> <block> [destroy|keep|replace|strict]`.
    pub(super) fn set_block_command(
        &mut self,
        source: &Source,
        mode: Mode,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let (mut pos, mut block) = (None, None);
        for (_, value) in arguments {
            match value {
                Value::BlockPos(found) => pos = Some(*found),
                Value::Block(found) => block = Some(found.as_ref()),
                _ => {}
            }
        }
        let (Some(pos), Some(block)) = (pos, block) else {
            return;
        };
        let written = self
            .loaded_block_pos(source, pos)
            .and_then(|at| self.command_set_block(at, block, mode).map(|()| at));
        match written {
            Ok([x, y, z]) => {
                let message = Text::translatable("commands.setblock.success");
                let message = message.arg(x).arg(y).arg(z);
                self.succeed(source, message, true, 1, output);
            }
            Err(error) => self.fail(source, error, output),
        }
    }

    /// `getLoadedBlockPos`: the block `pos` names for `source`, in a loaded chunk and in the
    /// world.
    pub(super) fn loaded_block_pos(&self, source: &Source, pos: Vec3) -> Result<[i32; 3], Text> {
        let Stance {
            position: at,
            rotation: looking,
            ..
        } = self.stance(source);
        // Saturating, as Java's cast.
        let pos = pos.place(at, looking).map(|c| c.floor() as i32);
        let Some(heights) = self.chunks.heights(pos) else {
            return Err(Text::translatable("argument.pos.unloaded"));
        };
        let across = -WIDTH_LIMIT..WIDTH_LIMIT;
        let [x, y, z] = pos;
        if !heights.contains(&y) || !across.contains(&x) || !across.contains(&z) {
            return Err(Text::translatable("argument.pos.outofworld"));
        }
        Ok(pos)
    }

    /// Writes `block` at `pos`, which is loaded and in the world.
    fn command_set_block(
        &mut self,
        pos: [i32; 3],
        block: &BlockInput,
        mode: Mode,
    ) -> Result<(), Text> {
        let failed = || Text::translatable("commands.setblock.failed");
        let [x, y, z] = pos;
        let there = |game: &Self| game.chunks.block_state(x, y, z).ok_or_else(failed);
        if mode == Mode::Keep && !there(self)?.air() {
            return Err(failed());
        }
        let mut wanted = true;
        if mode == Mode::Destroy {
            self.destroy_by_command(pos).ok_or_else(failed)?;
            // Air asked for where only air is left: nothing to write.
            wanted = !block.state.air() || !there(self)?.air();
        }
        let old = there(self)?;
        let strict = mode == Mode::Strict;
        if wanted && !self.chunks.place_input(pos, block, write_flags(strict)) {
            return Err(failed());
        }
        if !strict {
            self.chunks.update_neighbors_on_set(pos, old);
        }
        Ok(())
    }

    /// `Level.destroyBlock` with drops and nobody who breaks: the particles, what the block
    /// gives without a tool, what it held, and the fluid it leaves. A block which holds what
    /// would be lost on the way stays: `None`. Else whether a block was broken.
    pub(super) fn destroy_by_command(&mut self, pos: [i32; 3]) -> Option<bool> {
        let [x, y, z] = pos;
        let Some(state) = self
            .chunks
            .block_state(x, y, z)
            .filter(|state| !state.air())
        else {
            return Some(false);
        };
        let at = BlockPos { x, y, z };
        self.chunks.sync_containers(chunk_of(at));
        if state.block_entity() {
            self.unpack_loot(at, None);
        }
        let entity = state.block_entity().then(|| self.chunks.block_entity(pos));
        let entity = entity.flatten().cloned();
        if let Some(why) = entity
            .as_ref()
            .and_then(|held| kept_back(state, held, true))
        {
            log::debug!("{} at {pos:?} stays: it holds {why}", state.block().name());
            return None;
        }
        if !matches!(state.block(), Block::FIRE | Block::SOUL_FIRE) {
            self.level_event(DESTROY_PARTICLES, pos, state.id().into());
        }
        let beside = |y: i32| self.chunks.block_state(x, y, z);
        // A moving block drops what it carries (`MovingPistonBlock.getDrops`).
        let carried = self.chunks.moving(pos).map(|moving| moving.carried);
        let entity = entity.filter(|_| carried.is_none());
        let broken = Broken {
            state: carried.unwrap_or(state),
            cause: Cause::World,
            correct_tool: false,
            above: beside(y + 1),
            below: beside(y - 1),
        };
        self.drop_block(at, &broken, entity.as_ref());
        let left: BlockState = left_by(state);
        let destroyed = self.chunks.change_block(pos, left, UPDATE_ALL);
        self.spill_removed();
        Some(destroyed)
    }
}

#[cfg(test)]
mod tests;
