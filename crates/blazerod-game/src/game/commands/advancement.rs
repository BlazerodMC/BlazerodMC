//! `AdvancementCommands`.

use blazerod_protocol::commands::EntityFlags;
use blazerod_text::Text;

use super::{Action, ConsoleOutput, Source};
use crate::advancements::tree::Node;
use crate::command::{ArgumentType, Tree, Value};
use crate::game::{Game, decorated_name};

/// Which advancements of the tree a command names beside the one it says.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Mode {
    Only,
    Through,
    From,
    Until,
}

pub(super) fn register(tree: &mut Tree<Action>, root: usize) {
    let command = tree.literal(root, "advancement");
    tree.require(command, 2);
    for (name, grant) in [("grant", true), ("revoke", false)] {
        let action = tree.literal(command, name);
        let players = ArgumentType::Entity(EntityFlags {
            single: false,
            players_only: true,
        });
        let targets = tree.argument(action, "targets", players);
        let modes = [
            ("only", Mode::Only),
            ("from", Mode::From),
            ("until", Mode::Until),
            ("through", Mode::Through),
        ];
        for (word, mode) in modes {
            let literal = tree.literal(targets, word);
            let one = tree.argument(literal, "advancement", ArgumentType::Advancement);
            tree.executes(one, Action::Advancement { grant, mode });
            if matches!(mode, Mode::Only) {
                let criterion = tree.argument(one, "criterion", ArgumentType::AdvancementCriterion);
                tree.executes(criterion, Action::Advancement { grant, mode });
            }
        }
        let all = tree.literal(targets, "everything");
        let mode = Mode::Only;
        tree.executes(all, Action::Advancement { grant, mode });
    }
}

/// `getAdvancements`: the one named, with those above it and below it as `mode` asks.
fn named(tree: &[Node], at: usize, mode: Mode) -> Vec<usize> {
    /// `addChildren`: each child with all below it, before the next.
    fn below(tree: &[Node], at: usize, found: &mut Vec<usize>) {
        for &child in &tree[at].children {
            found.push(child);
            below(tree, child, found);
        }
    }
    let mut found = Vec::new();
    if matches!(mode, Mode::Through | Mode::Until) {
        let mut above = tree[at].parent;
        while let Some(parent) = above {
            found.push(parent);
            above = tree[parent].parent;
        }
    }
    found.push(at);
    if matches!(mode, Mode::Through | Mode::From) {
        below(tree, at, &mut found);
    }
    found
}

impl Game {
    /// `advancement (grant|revoke) <targets> (only <advancement> [<criterion>]|
    /// (from|until|through) <advancement>|everything)`.
    pub(super) fn advancement_command(
        &mut self,
        source: &Source,
        grant: bool,
        mode: Mode,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let tree = self.advancement_tree.clone();
        let (mut targets, mut one, mut criterion) = (None, None, None);
        for (name, value) in arguments {
            match value {
                Value::Selector(found) => targets = Some(&**found),
                Value::Advancement(found) => one = Some(found.as_str()),
                Value::String(found) if *name == "criterion" => criterion = Some(&**found),
                _ => {}
            }
        }
        let players = targets.map_or_else(Vec::new, |t| self.find_players(source, t));
        if players.is_empty() {
            let error = Text::translatable("argument.entity.notfound.player");
            return self.fail(source, error, output);
        }
        // A data pack may name more than the vanilla tree: the name is looked up in ours.
        let at = one.and_then(|named| tree.iter().position(|node| node.id == named));
        if let (Some(named), None) = (one, at) {
            let error = Text::translatable("argument.resource.not_found")
                .arg(Text::literal(named.to_owned()))
                .arg(Text::literal("minecraft:advancement"));
            return self.fail(source, error, output);
        }
        let one = at;
        let verb = if grant { "grant" } else { "revoke" };
        if let (Some(at), Some(criterion)) = (one, criterion)
            && !tree[at]
                .requirements
                .iter()
                .flatten()
                .any(|one| one == criterion)
        {
            let error = Text::translatable("commands.advancement.criterionNotFound")
                .arg(tree[at].name())
                .arg(Text::literal(criterion.to_owned()));
            return self.fail(source, error, output);
        }
        let asked = match one {
            Some(at) => named(&tree, at, mode),
            None => (0..tree.len()).collect(),
        };
        // How many advancements changed in all, and for whom.
        let (mut total, mut changed) = (0_i32, Vec::new());
        for &id in &players {
            // `grant ... everything` shows no toast (`showAdvancements`).
            let quiet = grant && one.is_none();
            let count = self
                .at_player(id, |game| {
                    game.change_advancements(id, grant, &asked, criterion, quiet)
                })
                .unwrap_or(0);
            if count != 0 {
                total = total.saturating_add(count);
                changed.push(id);
            }
        }
        // The messages name one advancement or count several, one player or count several.
        let single = (asked.len() == 1).then(|| tree[asked[0]].name());
        let count = i32::try_from(asked.len()).unwrap_or(i32::MAX);
        let seen = if changed.is_empty() {
            &players
        } else {
            &changed
        };
        let alone = match seen[..] {
            [id] => self.player_mut(id).map(|playing| decorated_name(playing)),
            _ => None,
        };
        let many = i32::try_from(seen.len()).unwrap_or(i32::MAX);
        let end = if changed.is_empty() {
            "failure"
        } else {
            "success"
        };
        let to = if alone.is_some() { "one" } else { "many" };
        let who = |message: Text| match alone.clone() {
            Some(name) => message.arg(name),
            None => message.arg(many),
        };
        let message = match (criterion, single) {
            (Some(criterion), Some(name)) => {
                let key = format!("commands.advancement.{verb}.criterion.to.{to}.{end}");
                who(Text::translatable(key)
                    .arg(Text::literal(criterion.to_owned()))
                    .arg(name))
            }
            (None, Some(name)) => {
                let key = format!("commands.advancement.{verb}.one.to.{to}.{end}");
                who(Text::translatable(key).arg(name))
            }
            (_, None) => {
                let key = format!("commands.advancement.{verb}.many.to.{to}.{end}");
                who(Text::translatable(key).arg(count))
            }
        };
        if changed.is_empty() {
            return self.fail(source, message, output);
        }
        self.succeed(source, message, true, total, output);
    }
}
