//! `data merge` and `data remove` of a block entity.

use blazerod_nbt::{Compound, Tag};
use blazerod_text::Text;

use super::Holder;
use crate::command::{ArgumentType, NbtPath, Tree, Value, merge};
use crate::game::Game;
use crate::game::commands::{Action, ConsoleOutput, Source};

#[derive(Debug, Clone, Copy)]
pub(in crate::game::commands) enum Change {
    Merge,
    Remove,
}

/// `data merge block <target> <nbt>`.
pub(super) fn register_merge(tree: &mut Tree<Action>, data: usize) {
    let merge = tree.literal(data, "merge");
    let target = block(tree, merge, "target");
    let nbt = tree.argument(target, "nbt", ArgumentType::Compound);
    tree.executes(nbt, Action::DataChange(Change::Merge));
}

/// `data remove`, which comes after `data get`.
pub(super) fn register_rest(tree: &mut Tree<Action>, data: usize) {
    let remove = tree.literal(data, "remove");
    let target = block(tree, remove, "target");
    let path = tree.argument(target, "path", ArgumentType::NbtPath);
    tree.executes(path, Action::DataChange(Change::Remove));
}

/// `block <name>` under `parent`.
fn block(tree: &mut Tree<Action>, parent: usize, name: &str) -> usize {
    let block = tree.literal(parent, "block");
    tree.argument(block, name, ArgumentType::BlockPos)
}

/// The arguments of both commands, by name.
#[derive(Default)]
struct Asked<'a> {
    target: Option<&'a Value>,
    nbt: Option<&'a Compound>,
    path: Option<&'a NbtPath>,
}

impl<'a> Asked<'a> {
    fn read(arguments: &'a [(&str, Value)]) -> Self {
        let mut asked = Self::default();
        for (name, value) in arguments {
            match (*name, value) {
                ("target", value) => asked.target = Some(value),
                ("nbt", Value::Compound(found)) => asked.nbt = Some(found.as_ref()),
                ("path", Value::NbtPath(found)) => asked.path = Some(found),
                _ => {}
            }
        }
        asked
    }
}

impl Game {
    pub(in crate::game::commands) fn data_change_command(
        &mut self,
        source: &Source,
        change: Change,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        match self.data_change(source, change, &Asked::read(arguments)) {
            Ok(([x, y, z], result)) => {
                let message = Text::translatable("commands.data.block.modified");
                let message = message.arg(x).arg(y).arg(z);
                self.succeed(source, message, true, result, output);
            }
            Err(error) => self.fail(source, error, output),
        }
    }

    /// The block whose data was changed and the result of the command.
    fn data_change(
        &mut self,
        source: &Source,
        change: Change,
        asked: &Asked,
    ) -> Result<([i32; 3], i32), Text> {
        let Some(&Value::BlockPos(pos)) = asked.target else {
            return Err(Text::translatable("commands.data.block.invalid"));
        };
        let (holder, data) = self.block_entity_data(source, pos)?;
        let Holder::Block(pos) = holder else {
            return Err(Text::translatable("commands.data.block.invalid"));
        };
        let (data, changed) = changed(change, data, asked)?;
        // `remove` gives back how much it took out, `merge` one.
        let result = i32::try_from(changed).unwrap_or(i32::MAX);
        if !self.chunks.set_block_data(pos, &data) {
            // Vanilla takes any data: this server only what it can keep.
            return Err(Text::translatable("commands.setblock.failed"));
        }
        Ok((pos, result))
    }
}

/// `data` once changed, and by how much.
fn changed(change: Change, mut data: Compound, asked: &Asked) -> Result<(Compound, usize), Text> {
    let unchanged = || Text::translatable("commands.data.merge.failed");
    match (change, asked.nbt, asked.path) {
        (Change::Merge, Some(nbt), _) => {
            let before = data.clone();
            merge(&mut data, nbt);
            if data == before {
                Err(unchanged())
            } else {
                Ok((data, 1))
            }
        }
        (Change::Remove, _, Some(path)) => {
            let mut root = Tag::Compound(data);
            let removed = path.remove(&mut root);
            match root {
                Tag::Compound(data) if removed > 0 => Ok((data, removed)),
                _ => Err(unchanged()),
            }
        }
        _ => Err(unchanged()),
    }
}
