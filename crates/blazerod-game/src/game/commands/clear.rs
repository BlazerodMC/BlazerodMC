//! `ClearInventoryCommands`.

use blazerod_protocol::commands::{Bounds, EntityFlags};
use blazerod_text::Text;

use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, ItemPredicate, Tree, Value};
use crate::game::{Game, decorated_name};

pub(super) fn register(tree: &mut Tree<Action>, root: usize) {
    let clear = tree.literal(root, "clear");
    tree.require(clear, 2);
    tree.executes(clear, Action::Clear);
    let players = ArgumentType::Entity(EntityFlags {
        single: false,
        players_only: true,
    });
    let targets = tree.argument(clear, "targets", players);
    tree.executes(targets, Action::Clear);
    let item = tree.argument(targets, "item", ArgumentType::ItemPredicate);
    tree.executes(item, Action::Clear);
    let none_or_more = Bounds {
        min: Some(0),
        max: None,
    };
    let most = tree.argument(item, "maxCount", ArgumentType::Integer(none_or_more));
    tree.executes(most, Action::Clear);
}

impl Game {
    /// `clear [<targets> [<item> [<maxCount>]]]`: the sender without targets, every item
    /// without one, and all of them without a count. A count of zero only counts.
    pub(super) fn clear_command(
        &mut self,
        source: &Source,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let (mut targets, mut wanted, mut most) = (None, ItemPredicate::Any, -1);
        for (_, value) in arguments {
            match value {
                Value::Selector(found) => targets = Some(&**found),
                Value::ItemPredicate(found) => wanted = found.clone(),
                Value::Integer(found) => most = *found,
                _ => {}
            }
        }
        let players = match targets {
            Some(targets) => self.find_players(source, targets),
            None => match source.entity.filter(|id| self.players.contains_key(id)) {
                Some(id) => vec![id],
                None => {
                    let error = Text::translatable("permissions.requires.player");
                    return self.fail(source, error, output);
                }
            },
        };
        if players.is_empty() {
            let error = Text::translatable("argument.entity.notfound.player");
            return self.fail(source, error, output);
        }
        // What is found, and who has some of it.
        let (mut total, mut owners) = (0_i32, Vec::new());
        for &id in &players {
            let Some(playing) = self.players.get_mut(&id) else {
                continue;
            };
            let inventory = playing.player.inventory_mut();
            let found = inventory.clear_matching(|item| wanted.matches(item), most);
            if found == 0 {
                continue;
            }
            total = total.saturating_add(found);
            owners.push(id);
            if most != 0 {
                playing.body.equipment.touch();
                playing.body.equipment.refresh();
            }
        }
        let name = |game: &Self, id: i32| game.players.get(&id).map(decorated_name);
        let count = |all: usize| i32::try_from(all).unwrap_or(i32::MAX);
        if owners.is_empty() {
            let error = match players[..] {
                [id] => {
                    name(self, id).map(|name| Text::translatable("clear.failed.single").arg(name))
                }
                _ => None,
            };
            let error = error.unwrap_or_else(|| {
                Text::translatable("clear.failed.multiple").arg(count(players.len()))
            });
            return self.fail(source, error, output);
        }
        let done = if most == 0 { "test" } else { "success" };
        let alone = match owners[..] {
            [id] => name(self, id),
            _ => None,
        };
        let message = match alone {
            Some(name) => Text::translatable(format!("commands.clear.{done}.single"))
                .arg(total)
                .arg(name),
            None => Text::translatable(format!("commands.clear.{done}.multiple"))
                .arg(total)
                .arg(count(owners.len())),
        };
        self.succeed(source, message, true, total, output);
    }
}

#[cfg(test)]
mod tests;
