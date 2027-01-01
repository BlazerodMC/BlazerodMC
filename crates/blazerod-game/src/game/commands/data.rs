//! `DataCommands`: `data get`, `merge`, `remove` and `modify` of an entity, a block entity or the
//! storage.

mod pretty;
#[cfg(test)]
mod tests;
mod write;

pub(super) use write::{Change, one};

use blazerod_data::Block;
use blazerod_nbt::{Compound, Tag};
use blazerod_text::Text;

use super::world_border::fixed;
use super::{ConsoleOutput, Source};
use crate::block_data;
use crate::collision::BlockView;
use crate::command::{ArgumentType, NbtPath, Selector, Tree, Value, Vec3};
use crate::game::Game;
use crate::game::prediction::chunk_of;

pub(super) fn register(tree: &mut Tree<super::Action>, root: usize) {
    let data = tree.literal(root, "data");
    tree.require(data, 2);
    write::register_merge(tree, data);
    let get = tree.literal(data, "get");
    let one = ArgumentType::Entity(blazerod_protocol::commands::EntityFlags {
        single: true,
        players_only: false,
    });
    for (literal, argument) in [("entity", one), ("block", ArgumentType::BlockPos)] {
        let kind = tree.literal(get, literal);
        let target = tree.argument(kind, "target", argument);
        tree.executes(target, super::Action::DataGet);
        let path = tree.argument(target, "path", ArgumentType::NbtPath);
        tree.executes(path, super::Action::DataGet);
        let scale = ArgumentType::Double(Default::default());
        let scale = tree.argument(path, "scale", scale);
        tree.executes(scale, super::Action::DataGet);
    }
    let kind = tree.literal(get, "storage");
    let target = tree.argument(kind, "target", ArgumentType::Storage);
    tree.executes(target, super::Action::DataGet);
    let path = tree.argument(target, "path", ArgumentType::NbtPath);
    tree.executes(path, super::Action::DataGet);
    let scale = ArgumentType::Double(Default::default());
    let scale = tree.argument(path, "scale", scale);
    tree.executes(scale, super::Action::DataGet);
    write::register_rest(tree, data);
}

/// Whose data is asked for (`DataAccessor`).
#[derive(Debug, Clone)]
pub(super) enum Holder {
    Entity(i32, Text),
    Block([i32; 3]),
    Storage(String),
}

impl Holder {
    /// The message with all of its data.
    fn query(&self, shown: Text) -> Text {
        match self {
            Self::Entity(_, name) => Text::translatable("commands.data.entity.query")
                .arg(name.clone())
                .arg(shown),
            Self::Block([x, y, z]) => Text::translatable("commands.data.block.query")
                .arg(*x)
                .arg(*y)
                .arg(*z)
                .arg(shown),
            Self::Storage(id) => Text::translatable("commands.data.storage.query")
                .arg(id.clone())
                .arg(shown),
        }
    }

    /// The message of a change.
    fn modified(&self) -> Text {
        match self {
            Self::Entity(_, name) => {
                Text::translatable("commands.data.entity.modified").arg(name.clone())
            }
            Self::Block([x, y, z]) => Text::translatable("commands.data.block.modified")
                .arg(*x)
                .arg(*y)
                .arg(*z),
            Self::Storage(id) => {
                Text::translatable("commands.data.storage.modified").arg(id.clone())
            }
        }
    }

    /// The message of a number read with a scale.
    fn scaled(&self, path: String, scale: f64, value: i32) -> Text {
        let text = match self {
            Self::Entity(_, name) => Text::translatable("commands.data.entity.get")
                .arg(path)
                .arg(name.clone()),
            Self::Block([x, y, z]) => Text::translatable("commands.data.block.get")
                .arg(path)
                .arg(*x)
                .arg(*y)
                .arg(*z),
            Self::Storage(id) => Text::translatable("commands.data.storage.get")
                .arg(path)
                .arg(id.clone()),
        };
        text.arg(fixed(scale, 2)).arg(value)
    }
}

impl Game {
    /// `data get (entity|block) <target> [<path>] [<scale>]`.
    pub(super) fn data_get_command(
        &mut self,
        source: &Source,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let (mut entity, mut block, mut path, mut scale) = (None, None, None, None);
        let mut storage = None;
        for (_, value) in arguments {
            match value {
                Value::Selector(found) => entity = Some(found.as_ref()),
                Value::BlockPos(found) => block = Some(*found),
                Value::String(found) => storage = Some(found),
                Value::NbtPath(found) => path = Some(found.as_ref()),
                Value::Double(found) => scale = Some(*found),
                _ => {}
            }
        }
        let found = match (entity, block) {
            (Some(target), _) => self.entity_data(source, target),
            (None, Some(pos)) => self.block_entity_data(source, pos),
            (None, None) => match storage {
                Some(id) => Ok(self.storage_data(id)),
                None => return,
            },
        };
        let answer = found.and_then(|(holder, data)| answer(&holder, data, path, scale));
        match answer {
            Ok((message, result)) => self.succeed(source, message, false, result, output),
            Err(error) => self.fail(source, error, output),
        }
    }

    /// The data of the entity, block or storage which `value` names (`ArgProvider.access`).
    pub(super) fn data_of(
        &mut self,
        source: &Source,
        value: &Value,
    ) -> Result<(Holder, Compound), Text> {
        match value {
            Value::Selector(target) => self.entity_data(source, target),
            Value::BlockPos(pos) => self.block_entity_data(source, *pos),
            Value::String(id) => Ok(self.storage_data(id)),
            _ => Err(Text::translatable("commands.data.block.invalid")),
        }
    }

    /// `StorageDataAccessor`: every id has data, empty if nothing was put there.
    fn storage_data(&self, id: &str) -> (Holder, Compound) {
        (Holder::Storage(id.to_owned()), self.command_storage.get(id))
    }

    /// `EntityDataAccessor`: what this server saves of the entity, and of a player also the
    /// stack in hand.
    fn entity_data(
        &mut self,
        source: &Source,
        target: &Selector,
    ) -> Result<(Holder, Compound), Text> {
        let found = self.find_entities(source, target).first().copied();
        let found = found.and_then(|id| Some((id, self.entity_name(id)?)));
        let Some((id, name)) = found else {
            return Err(Text::translatable("argument.entity.notfound.entity"));
        };
        let data = match self.players.get(&id) {
            Some(playing) => {
                let mut player = playing.player.clone();
                player.motion = playing.body.velocity;
                with_selected(player.data(playing.uuid))
            }
            // The entry of a chunk names its kind, which `saveWithoutId` does not.
            None => self.stored(id).map_or_else(Compound::new, |entity| {
                block_data::without(&entity.save(), &["id"])
            }),
        };
        Ok((Holder::Entity(id, name), data))
    }

    /// `BlockDataAccessor`: the entry of the block entity, with what is held written in it.
    fn block_entity_data(
        &mut self,
        source: &Source,
        pos: Vec3,
    ) -> Result<(Holder, Compound), Text> {
        let pos @ [x, y, z] = self.loaded_block_pos(source, pos)?;
        let block = self.chunks.block_state(x, y, z).map(|state| state.block());
        let block = block.filter(|&block| block_data::kind_of(block).is_some());
        let Some(block) = block else {
            return Err(Text::translatable("commands.data.block.invalid"));
        };
        self.chunks
            .sync_spawners(chunk_of(blazerod_protocol::BlockPos { x, y, z }));
        let entry = self.chunks.synced_block_entity(pos).cloned();
        let entry = entry.or_else(|| block_data::fresh(block, pos));
        // Vanilla answers with these at least, also for what has no entry here.
        let entry = entry.unwrap_or_else(|| bare(block, pos));
        // `keepPacked` is of the chunk and not of the block entity.
        let data = block_data::without(&entry, &["keepPacked"]);
        Ok((Holder::Block(pos), data))
    }
}

/// `id`, `x`, `y` and `z` of the block entity of `block`.
fn bare(block: Block, pos: [i32; 3]) -> Compound {
    let mut entry = Compound::new();
    if let Some(kind) = block_data::kind_of(block) {
        entry.insert("id", Tag::String(kind.name().into()));
    }
    for (key, value) in ["x", "y", "z"].into_iter().zip(pos) {
        entry.insert(key, Tag::Int(value));
    }
    entry
}

/// `SelectedItem`: the entry of `Inventory` of the slot in hand, without its place.
fn with_selected(mut data: Compound) -> Compound {
    let selected = match data.get("SelectedItemSlot") {
        Some(&Tag::Int(slot)) => slot,
        _ => return data,
    };
    let Some(Tag::List(inventory)) = data.get("Inventory") else {
        return data;
    };
    let held = inventory.iter().find_map(|entry| match entry {
        Tag::Compound(entry) => match entry.get("Slot") {
            Some(&Tag::Byte(slot)) if i32::from(slot) == selected => {
                Some(block_data::without(entry, &["Slot"]))
            }
            _ => None,
        },
        _ => None,
    });
    if let Some(held) = held {
        data.insert("SelectedItem", Tag::Compound(held));
    }
    data
}

/// The message of the command and its result (`getData`, `getNumeric`).
fn answer(
    holder: &Holder,
    data: Compound,
    path: Option<&NbtPath>,
    scale: Option<f64>,
) -> Result<(Text, i32), Text> {
    let data = Tag::Compound(data);
    let Some(path) = path else {
        return Ok((holder.query(pretty::pretty(&data)), 1));
    };
    let found = path
        .get(&data)
        .map_err(|so_far| Text::translatable("arguments.nbtpath.nothing_found").arg(so_far))?;
    let [tag] = found.as_slice() else {
        return Err(Text::translatable("commands.data.get.multiple"));
    };
    let number = match **tag {
        Tag::Byte(value) => Some(f64::from(value)),
        Tag::Short(value) => Some(f64::from(value)),
        Tag::Int(value) => Some(f64::from(value)),
        Tag::Long(value) => Some(value as f64),
        Tag::Float(value) => Some(f64::from(value)),
        Tag::Double(value) => Some(value),
        _ => None,
    };
    // `Mth.floor`, and Java's cast of a double to an int.
    let floor = |value: f64| value.floor() as i32;
    if let Some(scale) = scale {
        let Some(number) = number else {
            let error = Text::translatable("commands.data.get.invalid");
            return Err(error.arg(path.written()));
        };
        let value = floor(number * scale);
        return Ok((holder.scaled(path.written(), scale, value), value));
    }
    let length = |length: usize| i32::try_from(length).unwrap_or(i32::MAX);
    let result = match &**tag {
        Tag::String(text) => length(text.len_utf16()),
        Tag::List(list) => length(list.len()),
        Tag::ByteArray(array) => length(array.len()),
        Tag::IntArray(array) => length(array.len()),
        Tag::LongArray(array) => length(array.len()),
        Tag::Compound(compound) => length(compound.len()),
        _ => number.map_or(0, floor),
    };
    Ok((holder.query(pretty::pretty(tag)), result))
}
