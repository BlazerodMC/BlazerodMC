//! `TellRawCommand` and `TitleCommand`: a text of an operator, on the screen of the targets.

use blazerod_nbt::write_network;
use blazerod_protocol::RawNbt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{
    ClearTitles, SetActionBarText, SetSubtitleText, SetTitleText, SetTitlesAnimation,
};
use blazerod_text::{Arg, Content, HoverEvent, Text};

use super::admin::count;
use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, Selector, Tree, Value};
use crate::game::{Game, decorated_name, encoded};
use blazerod_protocol::commands::EntityFlags;

/// What `title` does to the screen of its targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Clear,
    Reset,
    Title,
    Subtitle,
    ActionBar,
    Times,
}

fn targets(tree: &mut Tree<Action>, under: usize) -> usize {
    let players = ArgumentType::Entity(EntityFlags {
        single: false,
        players_only: true,
    });
    tree.argument(under, "targets", players)
}

pub(super) fn register_tellraw(tree: &mut Tree<Action>, root: usize) {
    let tellraw = tree.literal(root, "tellraw");
    tree.require(tellraw, 2);
    let targets = targets(tree, tellraw);
    let message = tree.argument(targets, "message", ArgumentType::Component);
    tree.executes(message, Action::Tellraw);
}

pub(super) fn register(tree: &mut Tree<Action>, root: usize) {
    let title = tree.literal(root, "title");
    tree.require(title, 2);
    let targets = targets(tree, title);
    for (name, part) in [("clear", Part::Clear), ("reset", Part::Reset)] {
        let literal = tree.literal(targets, name);
        tree.executes(literal, Action::Title(part));
    }
    for (name, part) in [
        ("title", Part::Title),
        ("subtitle", Part::Subtitle),
        ("actionbar", Part::ActionBar),
    ] {
        let literal = tree.literal(targets, name);
        let text = tree.argument(literal, "title", ArgumentType::Component);
        tree.executes(text, Action::Title(part));
    }
    let times = tree.literal(targets, "times");
    let fade_in = tree.argument(times, "fadeIn", ArgumentType::Time(Some(0)));
    let stay = tree.argument(fade_in, "stay", ArgumentType::Time(Some(0)));
    let fade_out = tree.argument(stay, "fadeOut", ArgumentType::Time(Some(0)));
    tree.executes(fade_out, Action::Title(Part::Times));
}

/// `ComponentUtils.resolve` of what is read here: there is no scoreboard, so a score is empty.
fn resolved(text: &Text) -> Text {
    let mut shown = text.clone();
    resolve(&mut shown);
    shown
}

fn resolve(text: &mut Text) {
    match &mut text.content {
        Content::Score(_) => text.content = Content::Literal("".into()),
        Content::Translate(translation) => {
            for arg in &mut translation.args {
                if let Arg::Text(arg) = arg {
                    resolve(arg);
                }
            }
        }
        Content::Atlas(atlas) => {
            if let Some(fallback) = &mut atlas.fallback {
                resolve(fallback);
            }
        }
        _ => {}
    }
    if let Some(HoverEvent::ShowText(hover)) = &mut text.style_mut().hover {
        resolve(hover);
    }
    text.children.iter_mut().for_each(resolve);
}

/// The text of a line and the players it names, or the error when there is none.
fn asked<'a>(arguments: &'a [(&str, Value)]) -> (Option<&'a Selector>, Option<&'a Text>) {
    let (mut targets, mut text) = (None, None);
    for (_, value) in arguments {
        match value {
            Value::Selector(found) => targets = Some(&**found),
            Value::Component(found) => text = Some(found.as_ref()),
            _ => {}
        }
    }
    (targets, text)
}

impl Game {
    /// `tellraw <targets> <message>`, which says nothing to who runs it.
    pub(super) fn tellraw_command(
        &mut self,
        source: &Source,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let (Some(targets), Some(text)) = asked(arguments) else {
            return;
        };
        let players = self.find_players(source, targets);
        if players.is_empty() {
            let error = Text::translatable("argument.entity.notfound.player");
            return self.fail(source, error, output);
        }
        // Nothing in it depends on who reads: it is written once.
        self.tell_all(&players, &resolved(text));
        output.result = Some(count(players.len()));
    }

    /// `title <targets> <part>`.
    pub(super) fn title_command(
        &mut self,
        source: &Source,
        part: Part,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let (Some(targets), text) = asked(arguments) else {
            return;
        };
        let players = self.find_players(source, targets);
        if players.is_empty() {
            let error = Text::translatable("argument.entity.notfound.player");
            return self.fail(source, error, output);
        }
        let mut nbt = Vec::new();
        if let Some(text) = text
            && write_network(Some(&resolved(text).to_nbt()), &mut nbt).is_err()
        {
            return;
        }
        let ticks = |name| {
            let found = arguments.iter().find(|(found, _)| *found == name);
            match found {
                Some(&(_, Value::Integer(ticks))) => ticks,
                _ => 0,
            }
        };
        let text = RawNbt(&nbt);
        let (packet, key) = match part {
            Part::Clear | Part::Reset => {
                let reset_times = part == Part::Reset;
                let key = if reset_times { "reset" } else { "cleared" };
                let packet = ClearTitles { reset_times };
                (Clientbound::ClearTitles(packet), key)
            }
            Part::Title => (
                Clientbound::SetTitleText(SetTitleText { text }),
                "show.title",
            ),
            Part::Subtitle => {
                let packet = SetSubtitleText { text };
                (Clientbound::SetSubtitleText(packet), "show.subtitle")
            }
            Part::ActionBar => {
                let packet = SetActionBarText { text };
                (Clientbound::SetActionBarText(packet), "show.actionbar")
            }
            Part::Times => {
                let packet = SetTitlesAnimation {
                    fade_in: ticks("fadeIn"),
                    stay: ticks("stay"),
                    fade_out: ticks("fadeOut"),
                };
                (Clientbound::SetTitlesAnimation(packet), "times")
            }
        };
        let Ok(out) = encoded(&packet) else {
            return;
        };
        let mut told = Vec::new();
        for id in players {
            if let Some(playing) = self.players.get_mut(&id) {
                playing.out.push(out.clone());
                told.push(decorated_name(playing));
            }
        }
        let reached = count(told.len());
        let message = match told.len() {
            0 => return,
            1 => Text::translatable(format!("commands.title.{key}.single")).arg(told.remove(0)),
            count => Text::translatable(format!("commands.title.{key}.multiple"))
                .arg(i32::try_from(count).unwrap_or(i32::MAX)),
        };
        self.succeed(source, message, true, reached, output);
    }
}

#[cfg(test)]
mod tests;
