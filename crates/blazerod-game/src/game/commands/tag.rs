//! `TagCommand`, and the tags entities carry (`Entity.addTag`), which their file keeps in
//! `Tags` and a selector asks for with `tag=`.

use std::collections::BTreeSet;

use blazerod_nbt::{JavaString, Tag};
use blazerod_protocol::commands::EntityFlags;
use blazerod_text::{Color, Text};

use super::{Action, ConsoleOutput, Source, format_list};
use crate::command::{ArgumentType, Tree, Value};
use crate::game::Game;
use crate::item_entity::ItemEntity;
use crate::mob::Mob;

/// `MAX_ENTITY_TAG_COUNT`.
const MOST: usize = 1024;

/// What `tag <targets>` is asked to do.
#[derive(Debug, Clone, Copy)]
pub(super) enum Asked {
    Add,
    Remove,
    List,
}

pub(super) fn register(tree: &mut Tree<Action>, root: usize) {
    let command = tree.literal(root, "tag");
    tree.require(command, 2);
    let entities = ArgumentType::Entity(EntityFlags {
        single: false,
        players_only: false,
    });
    let targets = tree.argument(command, "targets", entities);
    for (literal, kind, asked) in [
        ("add", ArgumentType::Word, Asked::Add),
        ("remove", ArgumentType::TagName, Asked::Remove),
    ] {
        let literal = tree.literal(targets, literal);
        let name = tree.argument(literal, "name", kind);
        tree.executes(name, Action::Tag(asked));
    }
    let list = tree.literal(targets, "list");
    tree.executes(list, Action::Tag(Asked::List));
}

/// The strings of a `Tags` list.
fn strings(tags: Option<&Tag>) -> impl Iterator<Item = &JavaString> {
    let list = match tags {
        Some(Tag::List(list)) => list.as_slice(),
        _ => &[],
    };
    list.iter().take(MOST).filter_map(|tag| match tag {
        Tag::String(name) => Some(name),
        _ => None,
    })
}

/// Whether `tag` is `name`, without making a string of it.
fn is(tag: &JavaString, name: &str) -> bool {
    tag.units().eq(name.encode_utf16())
}

/// What `tag=name` asks: the tag, or with no name that there is none.
pub(super) fn tagged(tags: Option<&Tag>, name: &str) -> bool {
    let mut tags = strings(tags);
    match name {
        "" => tags.next().is_none(),
        name => tags.any(|tag| is(tag, name)),
    }
}

impl Game {
    pub(super) fn tag_command(
        &mut self,
        source: &Source,
        asked: Asked,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let (mut targets, mut name) = (None, "");
        for (argument, value) in arguments {
            match (*argument, value) {
                ("targets", Value::Selector(found)) => targets = Some(found),
                ("name", Value::String(found)) => name = found,
                _ => {}
            }
        }
        let Some(targets) = targets else {
            return;
        };
        let victims = self.find_entities(source, targets);
        if victims.is_empty() {
            let error = Text::translatable("argument.entity.notfound.entity");
            return self.fail(source, error, output);
        }
        if let Asked::List = asked {
            return self.list_tags(source, &victims, output);
        }
        let changed: Vec<i32> = victims
            .into_iter()
            .filter(|&id| self.change_tag(id, name, matches!(asked, Asked::Add)))
            .collect();
        let key = match asked {
            Asked::Add => "add",
            _ => "remove",
        };
        let said = match changed[..] {
            [] => {
                let error = Text::translatable(format!("commands.tag.{key}.failed"));
                return self.fail(source, error, output);
            }
            [one] => {
                let whom = self.entity_name(one).unwrap_or_else(|| Text::literal(""));
                Text::translatable(format!("commands.tag.{key}.success.single"))
                    .arg(name.to_owned())
                    .arg(whom)
            }
            _ => Text::translatable(format!("commands.tag.{key}.success.multiple"))
                .arg(name.to_owned())
                .arg(i32::try_from(changed.len()).unwrap_or(i32::MAX)),
        };
        self.succeed(source, said, true, output);
    }

    /// Adds or removes `name` on `id`; whether that changed anything.
    fn change_tag(&mut self, id: i32, name: &str, add: bool) -> bool {
        let tags = self.entity_tags(id);
        let has = strings(tags).any(|tag| is(tag, name));
        if has == add || add && strings(tags).count() >= MOST {
            return false;
        }
        let mut list: Vec<Tag> = strings(tags)
            .filter(|tag| add || !is(tag, name))
            .map(|tag| Tag::String(tag.clone()))
            .collect();
        if add {
            list.push(Tag::String(name.into()));
        }
        let list = Tag::List(list);
        if let Some(playing) = self.players.get_mut(&id) {
            playing.player.set_tags(list);
        } else if let Some(mob) = self.entities.store.get_mut::<Mob>(id) {
            mob.set_tags(list);
        } else if let Some(item) = self.entities.store.get_mut::<ItemEntity>(id) {
            item.set_tags(list);
        }
        true
    }

    /// The `Tags` of a player, a creature or an item.
    fn entity_tags(&self, id: i32) -> Option<&Tag> {
        if let Some(playing) = self.players.get(&id) {
            return playing.player.tags();
        }
        if let Some(mob) = self.mobs().get(id) {
            return mob.tag("Tags");
        }
        self.items().get(id).and_then(ItemEntity::tags)
    }

    /// `listTags`: the tags of all of them together, sorted.
    fn list_tags(&mut self, source: &Source, victims: &[i32], output: &mut ConsoleOutput) {
        let mut all = BTreeSet::new();
        let mut with = Vec::new();
        for &id in victims {
            let mut tags = strings(self.entity_tags(id)).peekable();
            if tags.peek().is_some() {
                with.push(id);
            }
            all.extend(tags.map(|tag| tag.to_string_lossy()));
        }
        // Vanilla counts those who have a tag, so with no tag at all it counts nobody.
        let count = i32::try_from(with.len()).unwrap_or(i32::MAX);
        let tags = i32::try_from(all.len()).unwrap_or(i32::MAX);
        let shown = all.into_iter();
        let shown = shown.map(|tag| Text::literal(tag).color(Color::GREEN));
        let shown = format_list(shown.collect());
        let said = |key: &str| Text::translatable(format!("commands.tag.list.{key}"));
        let message = match with[..] {
            [] => said("multiple.empty").arg(count),
            [one] => {
                let whom = self.entity_name(one).unwrap_or_else(|| Text::literal(""));
                said("single.success").arg(whom).arg(tags).arg(shown)
            }
            _ => said("multiple.success").arg(count).arg(tags).arg(shown),
        };
        self.succeed(source, message, false, output);
    }
}

#[cfg(test)]
mod tests;
