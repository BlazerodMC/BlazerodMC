//! `RecipeCommand`.

use blazerod_data::recipes::BOOK;
use blazerod_protocol::commands::EntityFlags;
use blazerod_text::Text;

use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, Tree, Value};
use crate::game::{Game, decorated_name};

pub(super) fn register(tree: &mut Tree<Action>, root: usize) {
    let recipe = tree.literal(root, "recipe");
    tree.require(recipe, 2);
    for (name, give) in [("give", true), ("take", false)] {
        let action = tree.literal(recipe, name);
        let players = ArgumentType::Entity(EntityFlags {
            single: false,
            players_only: true,
        });
        let targets = tree.argument(action, "targets", players);
        let one = tree.argument(targets, "recipe", ArgumentType::Recipe);
        tree.executes(one, Action::Recipe { give });
        let all = tree.literal(targets, "*");
        tree.executes(all, Action::Recipe { give });
    }
}

impl Game {
    /// `recipe (give|take) <targets> (<recipe>|*)`.
    pub(super) fn recipe_command(
        &mut self,
        source: &Source,
        give: bool,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let (mut targets, mut one) = (None, None);
        for (_, value) in arguments {
            match value {
                Value::Selector(found) => targets = Some(&**found),
                Value::Recipe(found) => one = Some(*found),
                _ => {}
            }
        }
        let players = targets.map_or_else(Vec::new, |t| self.find_players(source, t));
        if players.is_empty() {
            let error = Text::translatable("argument.entity.notfound.player");
            return self.fail(source, error, output);
        }
        // Without a recipe, the command ends with `*`: every one of them.
        let recipes: Vec<u16> = match one {
            Some(recipe) => vec![recipe],
            None => (0..).take(BOOK.len()).collect(),
        };
        // The displays added or removed, and who saw some.
        let (mut total, mut changed) = (0_i32, Vec::new());
        for id in players {
            let Some(playing) = self.players.get_mut(&id) else {
                continue;
            };
            let count = if give {
                playing.award_recipes(&recipes)
            } else {
                playing.reset_recipes(&recipes)
            };
            if count != 0 {
                total = total.saturating_add(count);
                changed.push(id);
            }
        }
        let done = if give { "give" } else { "take" };
        if changed.is_empty() {
            let error = Text::translatable(format!("commands.recipe.{done}.failed"));
            return self.fail(source, error, output);
        }
        let alone = match changed[..] {
            [id] => self.players.get(&id).map(decorated_name),
            _ => None,
        };
        let message = match alone {
            Some(name) => Text::translatable(format!("commands.recipe.{done}.success.single"))
                .arg(total)
                .arg(name),
            None => Text::translatable(format!("commands.recipe.{done}.success.multiple"))
                .arg(total)
                .arg(i32::try_from(changed.len()).unwrap_or(i32::MAX)),
        };
        self.succeed(source, message, true, total, output);
    }
}

#[cfg(test)]
mod tests;
