//! `data merge`, `data remove` and `data modify`.

use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_text::Text;

use super::Holder;
use crate::MAX_KEPT_DEPTH;
use crate::command::{ArgumentType, NbtPath, Refused, Tree, Value, merge};
use crate::game::Game;
use crate::game::commands::{Action, ConsoleOutput, Source};

/// The operation of `data modify`.
#[derive(Debug, Clone, Copy)]
pub(in crate::game::commands) enum Operation {
    Insert,
    Prepend,
    Append,
    Set,
    Merge,
}

/// Where `data modify` takes its values from.
#[derive(Debug, Clone, Copy)]
pub(in crate::game::commands) enum Origin {
    /// Another's data, as it is.
    From,
    /// Strings and numbers of it, as text.
    Text,
    Value,
}

#[derive(Debug, Clone, Copy)]
pub(in crate::game::commands) enum Change {
    Merge,
    Remove,
    Modify(Operation, Origin),
}

/// `data merge <target> <nbt>`.
pub(super) fn register_merge(tree: &mut Tree<Action>, data: usize) {
    let merge = tree.literal(data, "merge");
    for target in targets(tree, merge) {
        let nbt = tree.argument(target, "nbt", ArgumentType::Compound);
        tree.executes(nbt, Action::DataChange(Change::Merge));
    }
}

/// `data remove` and `data modify`, which come after `data get`.
pub(super) fn register_rest(tree: &mut Tree<Action>, data: usize) {
    let remove = tree.literal(data, "remove");
    for target in targets(tree, remove) {
        let path = tree.argument(target, "path", ArgumentType::NbtPath);
        tree.executes(path, Action::DataChange(Change::Remove));
    }
    let modify = tree.literal(data, "modify");
    for target in targets(tree, modify) {
        let path = tree.argument(target, "targetPath", ArgumentType::NbtPath);
        register_operations(tree, path);
    }
}

/// `entity <target>`, `block <target>` and `storage <target>` under `parent`.
fn targets(tree: &mut Tree<Action>, parent: usize) -> [usize; 3] {
    let kinds = [
        ("entity", one()),
        ("block", ArgumentType::BlockPos),
        ("storage", ArgumentType::Storage),
    ];
    kinds.map(|(literal, argument)| {
        let literal = tree.literal(parent, literal);
        tree.argument(literal, "target", argument)
    })
}

/// A selector of one entity.
fn one() -> ArgumentType {
    ArgumentType::Entity(blazerod_protocol::commands::EntityFlags {
        single: true,
        players_only: false,
    })
}

/// What `data modify` does with what it takes, under its target path.
fn register_operations(tree: &mut Tree<Action>, path: usize) {
    let operations = [
        ("insert", Operation::Insert),
        ("prepend", Operation::Prepend),
        ("append", Operation::Append),
        ("set", Operation::Set),
        ("merge", Operation::Merge),
    ];
    for (name, operation) in operations {
        let mut after = tree.literal(path, name);
        if let Operation::Insert = operation {
            let index = ArgumentType::Integer(Default::default());
            after = tree.argument(after, "index", index);
        }
        let asked = |origin| Action::DataChange(Change::Modify(operation, origin));
        for (literal, origin) in [("from", Origin::From), ("string", Origin::Text)] {
            let literal = tree.literal(after, literal);
            let sources = [
                ("entity", one()),
                ("block", ArgumentType::BlockPos),
                ("storage", ArgumentType::Storage),
            ];
            for (kind, argument) in sources {
                let kind = tree.literal(literal, kind);
                let source = tree.argument(kind, "source", argument);
                tree.executes(source, asked(origin));
                let from = tree.argument(source, "sourcePath", ArgumentType::NbtPath);
                tree.executes(from, asked(origin));
                if let Origin::Text = origin {
                    let number = ArgumentType::Integer(Default::default());
                    let start = tree.argument(from, "start", number);
                    tree.executes(start, asked(origin));
                    let end = tree.argument(start, "end", number);
                    tree.executes(end, asked(origin));
                }
            }
        }
        let value = tree.literal(after, "value");
        let value = tree.argument(value, "value", ArgumentType::Nbt);
        tree.executes(value, asked(Origin::Value));
    }
}

/// The arguments of the three commands, by name.
#[derive(Default)]
struct Asked<'a> {
    target: Option<&'a Value>,
    source: Option<&'a Value>,
    nbt: Option<&'a Compound>,
    path: Option<&'a NbtPath>,
    source_path: Option<&'a NbtPath>,
    value: Option<&'a Tag>,
    index: i32,
    start: Option<i32>,
    end: Option<i32>,
}

impl<'a> Asked<'a> {
    fn read(arguments: &'a [(&str, Value)]) -> Self {
        let mut asked = Self::default();
        for (name, value) in arguments {
            match (*name, value) {
                ("target", value) => asked.target = Some(value),
                ("source", value) => asked.source = Some(value),
                ("nbt", Value::Compound(found)) => asked.nbt = Some(found.as_ref()),
                ("path" | "targetPath", Value::NbtPath(found)) => asked.path = Some(found),
                ("sourcePath", Value::NbtPath(found)) => asked.source_path = Some(found),
                ("value", Value::Nbt(found)) => asked.value = Some(found.as_ref()),
                ("index", Value::Integer(found)) => asked.index = *found,
                ("start", Value::Integer(found)) => asked.start = Some(*found),
                ("end", Value::Integer(found)) => asked.end = Some(*found),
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
            Ok((holder, result)) => {
                self.succeed(source, holder.modified(), true, result, output);
            }
            Err(error) => self.fail(source, error, output),
        }
    }

    /// Whose data was changed and the result of the command.
    fn data_change(
        &mut self,
        source: &Source,
        change: Change,
        asked: &Asked,
    ) -> Result<(Holder, i32), Text> {
        // What is taken from another is read before the target is looked at.
        let values = match change {
            Change::Modify(_, origin) => self.origin_values(source, origin, asked)?,
            _ => Vec::new(),
        };
        let (holder, data) = match asked.target {
            Some(Value::Selector(target)) => self.entity_data(source, target)?,
            Some(&Value::BlockPos(pos)) => self.block_entity_data(source, pos)?,
            Some(Value::String(id)) => self.storage_data(id),
            _ => return Err(Text::translatable("commands.data.block.invalid")),
        };
        let (data, changed) = changed(change, data, &values, asked)?;
        // `remove` and `modify` give back how many places changed, `merge` one.
        let result = i32::try_from(changed).unwrap_or(i32::MAX);
        match &holder {
            Holder::Storage(id) => self.command_storage.set(id, data),
            Holder::Block(pos) if self.chunks.set_block_data(*pos, &data) => {}
            Holder::Entity(id, _) if self.players.contains_key(id) => {
                return Err(Text::translatable("commands.data.entity.invalid"));
            }
            Holder::Entity(id, _) if self.reload_entity(*id, &data) => {}
            // Vanilla takes any data: this server only what it can keep.
            Holder::Block(_) => return Err(Text::translatable("commands.setblock.failed")),
            Holder::Entity(..) => return Err(Text::translatable("commands.summon.failed")),
        }
        // Vanilla names the entity as it is now.
        let holder = match holder {
            Holder::Entity(id, name) => Holder::Entity(id, self.entity_name(id).unwrap_or(name)),
            other => other,
        };
        Ok((holder, result))
    }

    fn origin_values(
        &mut self,
        source: &Source,
        origin: Origin,
        asked: &Asked,
    ) -> Result<Vec<Tag>, Text> {
        if let Origin::Value = origin {
            return Ok(asked.value.cloned().into_iter().collect());
        }
        let data = match asked.source {
            Some(Value::Selector(target)) => self.entity_data(source, target)?.1,
            Some(&Value::BlockPos(pos)) => self.block_entity_data(source, pos)?.1,
            Some(Value::String(id)) => self.storage_data(id).1,
            _ => return Ok(Vec::new()),
        };
        let data = Tag::Compound(data);
        let found = match asked.source_path {
            None => vec![data],
            Some(path) => {
                let found = path.get(&data).map_err(nothing_found)?;
                found.into_iter().map(|tag| tag.into_owned()).collect()
            }
        };
        match origin {
            Origin::Text => found
                .iter()
                .map(|tag| text(tag, asked.start, asked.end))
                .collect(),
            _ => Ok(found),
        }
    }
}

fn nothing_found(so_far: String) -> Text {
    Text::translatable("arguments.nbtpath.nothing_found").arg(so_far)
}

fn refused(why: Refused) -> Text {
    match why {
        Refused::NothingFound(so_far) => nothing_found(so_far),
        Refused::ExpectedList(found) => {
            Text::translatable("commands.data.modify.expected_list").arg(snbt::to_string(&found))
        }
        Refused::InvalidIndex(index) => {
            Text::translatable("commands.data.modify.invalid_index").arg(index.to_string())
        }
        Refused::TooDeep => Text::translatable("arguments.nbtpath.too_deep"),
    }
}

/// `data` once changed, and by how much.
fn changed(
    change: Change,
    mut data: Compound,
    values: &[Tag],
    asked: &Asked,
) -> Result<(Compound, usize), Text> {
    let unchanged = || Text::translatable("commands.data.merge.failed");
    if let Change::Merge = change {
        let before = data.clone();
        if let Some(nbt) = asked.nbt {
            merge(&mut data, nbt);
        }
        return if data == before {
            Err(unchanged())
        } else {
            Ok((data, 1))
        };
    }
    let Some(path) = asked.path else {
        return Err(unchanged());
    };
    let mut root = Tag::Compound(data);
    let changed = match change {
        Change::Modify(Operation::Set, _) => match values.last() {
            Some(value) => path.set(&mut root, value).map_err(refused)?,
            None => 0,
        },
        Change::Modify(Operation::Merge, _) => merge_at(path, &mut root, values)?,
        Change::Modify(operation, _) => {
            let index = match operation {
                Operation::Prepend => 0,
                Operation::Append => -1,
                _ => asked.index,
            };
            path.insert(&mut root, index, values).map_err(refused)?
        }
        Change::Merge | Change::Remove => path.remove(&mut root).map_err(refused)?,
    };
    if changed == 0 {
        return Err(unchanged());
    }
    // What is kept has to be read again from its file.
    if root.nests_more_than(MAX_KEPT_DEPTH) {
        return Err(refused(Refused::TooDeep));
    }
    match root {
        Tag::Compound(data) => Ok((data, changed)),
        _ => Err(unchanged()),
    }
}

/// `data modify ... merge`: the compounds of `values` in each compound the path leads to.
fn merge_at(path: &NbtPath, root: &mut Tag, values: &[Tag]) -> Result<usize, Text> {
    let expected = |found: &Tag| {
        let error = Text::translatable("commands.data.modify.expected_object");
        error.arg(snbt::to_string(found))
    };
    let mut combined = Compound::new();
    for value in values {
        let Tag::Compound(value) = value else {
            return Err(expected(value));
        };
        merge(&mut combined, value);
    }
    let mut changed = 0;
    let new = || Tag::Compound(Compound::new());
    if path.get_or_create(root, new).map_err(refused)?.is_empty()
        && let Some(element) = path.array_element(root)
    {
        return Err(expected(&element));
    }
    for target in path.get_or_create(root, new).map_err(refused)? {
        let Tag::Compound(target) = target else {
            return Err(expected(target));
        };
        let before = target.clone();
        merge(target, &combined);
        changed += usize::from(*target != before);
    }
    Ok(changed)
}

/// `getAsText`, cut from `start` to `end`: each counts from the end below zero.
fn text(tag: &Tag, start: Option<i32>, end: Option<i32>) -> Result<Tag, Text> {
    let text = match tag {
        Tag::String(text) => text.to_string_lossy(),
        Tag::Byte(_) | Tag::Short(_) | Tag::Int(_) | Tag::Long(_) => snbt::to_string(tag),
        Tag::Float(_) | Tag::Double(_) => snbt::to_string(tag),
        _ => {
            let error = Text::translatable("commands.data.modify.expected_value");
            return Err(error.arg(snbt::to_string(tag)));
        }
    };
    let Some(start) = start else {
        return Ok(Tag::String(text.as_str().into()));
    };
    let units: Vec<u16> = text.encode_utf16().collect();
    let length = units.len() as i64;
    let offset = |index: i32| match i64::from(index) {
        index if index >= 0 => index,
        index => length + index,
    };
    let (start, end) = (offset(start), end.map_or(length, offset));
    if start < 0 || end > length || start > end {
        let error = Text::translatable("commands.data.modify.invalid_substring");
        return Err(error.arg(start.to_string()).arg(end.to_string()));
    }
    let cut = &units[start as usize..end as usize];
    Ok(Tag::String(String::from_utf16_lossy(cut).as_str().into()))
}
