//! `FillCommand`.

use blazerod_data::Block;
use blazerod_text::Text;

use super::setblock::write_flags;
use super::{Action, ConsoleOutput, Source};
use crate::collision::BlockView;
use crate::command::{ArgumentType, BlockInput, BlockPredicate, Tree, Value};
use crate::game::Game;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Replace,
    Outline,
    Hollow,
    Destroy,
    Strict,
    Keep,
}

/// The modes which may follow a block and a filter, in vanilla's order.
const MODES: [(&str, Mode); 4] = [
    ("outline", Mode::Outline),
    ("hollow", Mode::Hollow),
    ("destroy", Mode::Destroy),
    ("strict", Mode::Strict),
];

/// What a position of the box must be for something to be done there.
#[derive(Clone, Copy)]
enum Filter<'a> {
    All,
    Air,
    Matching(&'a BlockPredicate),
}

pub(super) fn register(tree: &mut Tree<Action>, root: usize) {
    let fill = tree.literal(root, "fill");
    tree.require(fill, 2);
    let from = tree.argument(fill, "from", ArgumentType::BlockPos);
    let to = tree.argument(from, "to", ArgumentType::BlockPos);
    let block = tree.argument(to, "block", ArgumentType::BlockState);
    let with_modes = |tree: &mut Tree<Action>, node| {
        tree.executes(node, Action::Fill(Mode::Replace));
        for (name, mode) in MODES {
            let literal = tree.literal(node, name);
            tree.executes(literal, Action::Fill(mode));
        }
    };
    with_modes(tree, block);
    let replace = tree.literal(block, "replace");
    tree.executes(replace, Action::Fill(Mode::Replace));
    let filter = tree.argument(replace, "filter", ArgumentType::BlockPredicate);
    with_modes(tree, filter);
    let keep = tree.literal(block, "keep");
    tree.executes(keep, Action::Fill(Mode::Keep));
}

impl Game {
    /// `fill <from> <to> <block> [destroy|hollow|keep|outline|replace [<filter>]|strict]`.
    pub(super) fn fill_command(
        &mut self,
        source: &Source,
        mode: Mode,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let (mut corners, mut block, mut filter) = (Vec::new(), None, None);
        for (_, value) in arguments {
            match value {
                Value::BlockPos(found) => corners.push(*found),
                Value::Block(found) => block = Some(found.as_ref()),
                Value::Filter(found) => filter = Some(Filter::Matching(found)),
                _ => {}
            }
        }
        let (&[from, to], Some(block)) = (&corners[..], block) else {
            return;
        };
        if mode == Mode::Keep {
            filter = Some(Filter::Air);
        }
        let done = self
            .loaded_block_pos(source, from)
            .and_then(|from| Ok((from, self.loaded_block_pos(source, to)?)))
            .and_then(|(from, to)| self.fill(from, to, block, mode, filter.unwrap_or(Filter::All)));
        match done {
            Ok(count) => {
                let message = Text::translatable("commands.fill.success").arg(count);
                self.succeed(source, message, true, count, output);
            }
            Err(error) => self.fail(source, error, output),
        }
    }

    /// `fillBlocks`: how many positions of the box between the corners changed.
    fn fill(
        &mut self,
        from: [i32; 3],
        to: [i32; 3],
        block: &BlockInput,
        mode: Mode,
        filter: Filter<'_>,
    ) -> Result<i32, Text> {
        let low: [i32; 3] = std::array::from_fn(|axis| from[axis].min(to[axis]));
        let high: [i32; 3] = std::array::from_fn(|axis| from[axis].max(to[axis]));
        // Corners are in the world: the product of the sides fits in 64 bits, not in 32.
        let spans = [0, 1, 2].map(|axis| i64::from(high[axis]) - i64::from(low[axis]) + 1);
        let volume: i64 = spans.iter().product();
        let limit = self.game_rules.values.max_block_modifications;
        if volume > i64::from(limit) {
            let message = Text::translatable("commands.fill.toobig");
            return Err(message.arg(limit).arg(volume.to_string()));
        }
        let hollow = BlockInput {
            state: Block::AIR.default_state(),
            properties: Vec::new(),
            data: None,
        };
        let strict = mode == Mode::Strict;
        let mut count = 0;
        let mut written = Vec::new();
        let mut read = None;
        // `BlockPos.betweenClosed`: along x first, then y.
        for z in low[2]..=high[2] {
            for y in low[1]..=high[1] {
                for x in low[0]..=high[0] {
                    let pos = [x, y, z];
                    // A chunk between the corners may not be loaded: nothing is done there.
                    let Some(state) = self.chunks.block_state(x, y, z) else {
                        continue;
                    };
                    let passes = match filter {
                        Filter::All => true,
                        Filter::Air => state.air(),
                        Filter::Matching(predicate) => predicate.matches(state),
                    };
                    if !passes {
                        continue;
                    }
                    let destroyed = match mode {
                        Mode::Destroy => match self.destroy_by_command(pos) {
                            Some(destroyed) => destroyed,
                            // What it holds would be lost: nothing is written over it.
                            None => continue,
                        },
                        _ => false,
                    };
                    let inside = (0..3).all(|a| pos[a] != low[a] && pos[a] != high[a]);
                    let wanted = match mode {
                        Mode::Outline if inside => None,
                        Mode::Hollow if inside => Some(&hollow),
                        _ => Some(block),
                    };
                    let flags = write_flags(strict);
                    if wanted
                        .is_some_and(|block| self.chunks.place_input(pos, block, flags, &mut read))
                    {
                        count += 1;
                        if !strict {
                            written.push((pos, state));
                        }
                    } else if destroyed {
                        count += 1;
                    }
                }
            }
        }
        for (pos, old) in written {
            self.chunks.update_neighbors_on_set(pos, old);
        }
        match count {
            0 => Err(Text::translatable("commands.fill.failed")),
            count => Ok(count),
        }
    }
}

#[cfg(test)]
mod tests;
