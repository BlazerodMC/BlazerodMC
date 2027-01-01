//! `CloneCommands`.

use std::collections::VecDeque;

use blazerod_data::{Block, BlockState};
use blazerod_nbt::{Compound, Tag};
use blazerod_text::Text;
use blazerod_world::ChunkPos;

use super::setblock::write_flags;
use super::{Action, ConsoleOutput, Source};
use crate::collision::BlockView;
use crate::command::{ArgumentType, BlockPredicate, Tree, Value};
use crate::game::Game;
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS};

/// What the line asks for beside the positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Copying {
    /// Air is left out.
    masked: bool,
    mode: Mode,
    strict: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// The two boxes may not share a block.
    Normal,
    Force,
    /// What is copied is taken from where it was.
    Move,
}

pub(super) fn register(tree: &mut Tree<Action>, root: usize) {
    let clone = tree.literal(root, "clone");
    tree.require(clone, 2);
    corners(tree, clone);
    let from = tree.literal(clone, "from");
    let dimension = tree.argument(from, "sourceDimension", ArgumentType::Dimension);
    corners(tree, dimension);
}

fn corners(tree: &mut Tree<Action>, under: usize) {
    let begin = tree.argument(under, "begin", ArgumentType::BlockPos);
    let end = tree.argument(begin, "end", ArgumentType::BlockPos);
    destination(tree, end);
    let to = tree.literal(end, "to");
    let dimension = tree.argument(to, "targetDimension", ArgumentType::Dimension);
    destination(tree, dimension);
}

fn destination(tree: &mut Tree<Action>, under: usize) {
    let destination = tree.argument(under, "destination", ArgumentType::BlockPos);
    choices(tree, destination, false);
    let strict = tree.literal(destination, "strict");
    choices(tree, strict, true);
}

fn choices(tree: &mut Tree<Action>, under: usize, strict: bool) {
    let how = |masked, mode| {
        Action::Clone(Copying {
            masked,
            mode,
            strict,
        })
    };
    tree.executes(under, how(false, Mode::Normal));
    let replace = tree.literal(under, "replace");
    let masked = tree.literal(under, "masked");
    let filtered = tree.literal(under, "filtered");
    let filter = tree.argument(filtered, "filter", ArgumentType::BlockPredicate);
    for (node, air_left_out) in [(replace, false), (masked, true), (filter, false)] {
        tree.executes(node, how(air_left_out, Mode::Normal));
        for (name, mode) in [
            ("force", Mode::Force),
            ("move", Mode::Move),
            ("normal", Mode::Normal),
        ] {
            let literal = tree.literal(node, name);
            tree.executes(literal, how(air_left_out, mode));
        }
    }
}

/// A block on its way, with what was where it goes.
struct Copied {
    pos: [i32; 3],
    state: BlockState,
    entity: Option<Compound>,
    before: BlockState,
}

/// The box between two corners, both in it.
#[derive(Clone, Copy)]
pub(super) struct Area {
    pub(super) low: [i32; 3],
    pub(super) high: [i32; 3],
}

impl Area {
    pub(super) fn between(a: [i32; 3], b: [i32; 3]) -> Self {
        Self {
            low: std::array::from_fn(|axis| a[axis].min(b[axis])),
            high: std::array::from_fn(|axis| a[axis].max(b[axis])),
        }
    }

    fn overlaps(self, other: Self) -> bool {
        (0..3).all(|a| self.low[a] <= other.high[a] && other.low[a] <= self.high[a])
    }

    pub(super) fn volume(self) -> i64 {
        let span = |a: usize| i64::from(self.high[a]) - i64::from(self.low[a]) + 1;
        span(0) * span(1) * span(2)
    }

    pub(super) fn chunks(self) -> impl Iterator<Item = ChunkPos> {
        let (low, high) = (self.low, self.high);
        (low[2] >> 4..=high[2] >> 4)
            .flat_map(move |z| (low[0] >> 4..=high[0] >> 4).map(move |x| ChunkPos { x, z }))
    }
}

impl Game {
    /// `clone [from <dimension>] <begin> <end> [to <dimension>] <destination> [strict]
    /// [replace|masked|filtered <filter>] [force|move|normal]`.
    pub(super) fn clone_command(
        &mut self,
        source: &Source,
        how: Copying,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let value = |wanted: &str| {
            let found = arguments.iter().find(|(name, _)| *name == wanted);
            found.map(|(_, value)| value)
        };
        // Each position in its dimension, in the order of the line: without one, that of
        // the command.
        let mut position = |dimension, pos| {
            let level = match value(dimension) {
                Some(Value::Dimension(id)) => self.reach_rank(id).ok_or_else(|| {
                    Text::translatable("argument.dimension.invalid").arg(id.clone())
                })?,
                _ => self.rank(),
            };
            let unloaded = || Text::translatable("argument.pos.unloaded");
            let Some(&Value::BlockPos(pos)) = value(pos) else {
                return Err(unloaded());
            };
            let found = self.in_level(level, |game| game.loaded_block_pos(source, pos));
            let found = found.unwrap_or_else(|| Err(unloaded()));
            found.map(|pos| (level, pos))
        };
        let asked = position("sourceDimension", "begin").and_then(|(from, begin)| {
            let (_, end) = position("sourceDimension", "end")?;
            let (to, destination) = position("targetDimension", "destination")?;
            Ok(([from, to], Area::between(begin, end), destination))
        });
        let filter = match value("filter") {
            Some(Value::Filter(filter)) => Some(filter.as_ref()),
            _ => None,
        };
        let cloned =
            asked.and_then(|(levels, from, to)| self.clone_blocks(levels, from, to, how, filter));
        match cloned {
            Ok(count) => {
                let message = Text::translatable("commands.clone.success").arg(count);
                self.succeed(source, message, true, count, output);
            }
            Err(error) => self.fail(source, error, output),
        }
    }

    /// Copies `from`, of the dimension of rank `source`, to the box of the same size which
    /// starts at `to` in the dimension of rank `target`: how many blocks were written there.
    fn clone_blocks(
        &mut self,
        [source, target]: [usize; 2],
        from: Area,
        to: [i32; 3],
        how: Copying,
        filter: Option<&BlockPredicate>,
    ) -> Result<i32, Text> {
        // Corners are in the world: far from the ends of the numbers.
        let offset: [i32; 3] = std::array::from_fn(|axis| to[axis] - from.low[axis]);
        let moved = |pos: [i32; 3]| std::array::from_fn(|axis| pos[axis] + offset[axis]);
        let destination = Area {
            low: to,
            high: moved(from.high),
        };
        if how.mode == Mode::Normal && source == target && from.overlaps(destination) {
            return Err(Text::translatable("commands.clone.overlap"));
        }
        let volume = from.volume();
        let limit = self.game_rules.values.max_block_modifications;
        if volume > i64::from(limit) {
            let message = Text::translatable("commands.clone.toobig");
            return Err(message.arg(limit).arg(volume.to_string()));
        }
        for (level, area) in [(source, from), (target, destination)] {
            if self.in_level(level, |game| game.all_loaded(area)) != Some(true) {
                return Err(Text::translatable("argument.pos.unloaded"));
            }
        }
        let read = self.in_level(source, |game| game.read_copy(from, how, filter, moved));
        let Some((mut copied, taken)) = read else {
            return Err(Text::translatable("argument.pos.unloaded"));
        };
        // What stands where they go, before anything is written.
        self.in_level(target, |game| {
            let air = Block::AIR.default_state();
            for block in &mut copied {
                let [x, y, z] = block.pos;
                block.before = game.chunks.block_state(x, y, z).unwrap_or(air);
            }
        });
        let quiet = write_flags(true);
        let flags = if how.strict { quiet } else { UPDATE_CLIENTS };
        if how.mode == Mode::Move {
            self.in_level(source, |game| {
                // Barriers first, so that nothing falls or drops while the box empties.
                for &pos in &taken {
                    let barrier = Block::BARRIER.default_state();
                    game.chunks.change_block(pos, barrier, quiet);
                }
                let flags = if how.strict { quiet } else { UPDATE_ALL };
                for &pos in &taken {
                    game.chunks
                        .change_block(pos, Block::AIR.default_state(), flags);
                }
            });
        }
        let count = self.in_level(target, |game| game.write_copy(&copied, how, flags));
        // Vanilla takes the ticks last, whatever the writes have asked for since.
        let ticks = self.in_level(source, |game| {
            game.chunks.block_ticks_in(from.low, from.high)
        });
        self.in_level(target, |game| {
            let ticks = ticks.unwrap_or_default();
            game.chunks.paste_block_ticks(ticks, offset);
        });
        match count.unwrap_or(0) {
            0 => Err(Text::translatable("commands.clone.failed")),
            count => Ok(count),
        }
    }

    /// Writes what was read, in the dimension in the fields: how many blocks changed.
    fn write_copy(&mut self, copied: &[Copied], how: Copying, flags: u16) -> i32 {
        let quiet = write_flags(true);
        for block in copied.iter().rev() {
            let barrier = Block::BARRIER.default_state();
            self.chunks.change_block(block.pos, barrier, quiet);
        }
        let mut count = 0;
        for block in copied {
            if self.chunks.change_block(block.pos, block.state, flags) {
                count += 1;
            }
        }
        for block in copied {
            let [x, y, z] = block.pos;
            let there = self.chunks.block_state(x, y, z);
            if let Some(entity) = &block.entity
                && there.is_some_and(|there| there.block() == block.state.block())
            {
                let mut entity = entity.clone();
                for (key, at) in [("x", x), ("y", y), ("z", z)] {
                    entity.insert(key, Tag::Int(at));
                }
                self.chunks.restore_block_entity(block.pos, entity);
            }
            // Vanilla writes the state again, which the writes since may have changed.
            if block.state.block_entity() {
                self.chunks.change_block(block.pos, block.state, flags);
            }
        }
        if !how.strict {
            for block in copied.iter().rev() {
                self.chunks.update_neighbors_on_set(block.pos, block.before);
            }
        }
        count
    }

    /// `hasChunksAt`, of a box with a corner in the world. It stops at the first chunk which
    /// is not there: a huge box costs no more than what is loaded.
    pub(super) fn all_loaded(&self, area: Area) -> bool {
        area.chunks().all(|at| self.chunks.get(at).is_some())
    }

    /// What the filter lets through of `from`, in the order to write it: the full blocks, those
    /// with a block entity, then the rest, which may hang on them. With it, the positions to
    /// empty for `move`, those which hang first.
    fn read_copy(
        &mut self,
        from: Area,
        how: Copying,
        filter: Option<&BlockPredicate>,
        moved: impl Fn([i32; 3]) -> [i32; 3],
    ) -> (Vec<Copied>, VecDeque<[i32; 3]>) {
        for at in from.chunks() {
            self.chunks.sync_containers(at);
            self.chunks.sync_movers(at);
        }
        let (mut full, mut entities, mut rest) = (Vec::new(), Vec::new(), Vec::new());
        let mut taken = VecDeque::new();
        let air = Block::AIR.default_state();
        for z in from.low[2]..=from.high[2] {
            for y in from.low[1]..=from.high[1] {
                for x in from.low[0]..=from.high[0] {
                    let pos = [x, y, z];
                    let state = self.chunks.block_state(x, y, z).unwrap_or(air);
                    if how.masked && state.air() || filter.is_some_and(|f| !f.matches(state)) {
                        continue;
                    }
                    let there = moved(pos);
                    let [x, y, z] = there;
                    let mut block = Copied {
                        pos: there,
                        state,
                        entity: None,
                        before: self.chunks.block_state(x, y, z).unwrap_or(air),
                    };
                    if state.block_entity() {
                        block.entity = self.chunks.block_entity(pos).cloned();
                        entities.push(block);
                        taken.push_back(pos);
                    } else if !state.solid_render() && !full_cube(state) {
                        rest.push(block);
                        taken.push_front(pos);
                    } else {
                        full.push(block);
                        taken.push_back(pos);
                    }
                }
            }
        }
        full.append(&mut entities);
        full.append(&mut rest);
        (full, taken)
    }
}

/// `isCollisionShapeFullBlock`.
fn full_cube(state: BlockState) -> bool {
    matches!(state.collision_shape(), [shape] if *shape == [0.0, 0.0, 0.0, 1.0, 1.0, 1.0])
}

#[cfg(test)]
mod tests;
