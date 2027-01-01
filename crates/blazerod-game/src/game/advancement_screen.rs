//! The advancements as a client shows them (`PlayerAdvancements.flushDirty`): at the first tick
//! after each join the screen is emptied and told all which it may show, with what is met of it.

use std::sync::Arc;
use std::time::SystemTime;

use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{
    AdvancementDisplay, AdvancementEntry, AdvancementProgress, UpdateAdvancements,
};
use blazerod_protocol::play::item::ItemTemplate;
use blazerod_protocol::{Identifier, List, McString, RawNbt, VarInt};
use blazerod_text::Text;

use super::{Game, Playing, decorated_name, system_chat};
use crate::advancements::Advancements;
use crate::advancements::tree::{Node, visible};
use crate::inventory::wire_stack;

fn name(id: &str) -> Option<Identifier> {
    Identifier::parse(id).ok()
}

fn entry<'a>(tree: &'a [Node], node: &'a Node) -> Option<AdvancementEntry<'a>> {
    let display = node.display.as_ref().map(|display| AdvancementDisplay {
        title: RawNbt(&display.title),
        description: RawNbt(&display.description),
        icon: ItemTemplate(wire_stack(&display.icon)),
        frame: VarInt(display.frame),
        toast: display.toast,
        hidden: display.hidden,
        background: display.background.as_deref().and_then(name),
    });
    let groups = node.requirements.iter().map(|group| {
        let group = group.iter().map(|one| McString(one.as_str().into()));
        List(group.collect())
    });
    Some(AdvancementEntry {
        id: name(&node.id)?,
        parent: node.parent.and_then(|at| name(&tree[at].id)),
        display,
        requirements: List(groups.collect()),
        telemetry: node.telemetry,
        x: node.at[0],
        y: node.at[1],
    })
}

/// Every criterion of `node` with when it was met, if it was.
fn progress<'a>(node: &'a Node, of: &Advancements) -> Option<AdvancementProgress<'a>> {
    let criteria: Vec<(McString<'a>, Option<i64>)> = node
        .requirements
        .iter()
        .flatten()
        .map(|one| (McString(one.as_str().into()), of.met(&node.id, one)))
        .collect();
    Some(AdvancementProgress {
        id: name(&node.id)?,
        criteria: List(criteria),
    })
}

/// Which advancements `of` shows.
fn shown(tree: &[Node], of: &Advancements) -> Vec<bool> {
    let done: Vec<bool> = tree
        .iter()
        .map(|node| node.done(|one| of.met(&node.id, one).is_some()))
        .collect();
    visible(tree, &done)
}

impl Playing {
    /// `ServerPlayer.tick`: the first one after a login sends the screen, the later ones what
    /// has changed since.
    pub(super) fn send_advancements(&mut self, tree: &[Node]) {
        self.flush_dirty(tree, true);
    }

    /// With `show` false, the client shows no toast for what this packet tells.
    fn flush_dirty(&mut self, tree: &[Node], show: bool) {
        let first = self.advancements_shown.is_empty();
        if first {
            self.advancements_shown = vec![false; tree.len()];
        } else if self.advancements_changed.is_empty() {
            return;
        }
        let changed = std::mem::take(&mut self.advancements_changed);
        self.flush_advancements(tree, first, &changed, show);
    }

    /// `flushDirty`: what has come into view and gone out of it since the last packet, and the
    /// progress of what is new in view and of `changed`. With `reset`, the screen is emptied
    /// first.
    fn flush_advancements(&mut self, tree: &[Node], reset: bool, changed: &[usize], show: bool) {
        let mine = &self.player.advancements;
        let now = shown(tree, mine);
        let (mut added, mut removed, mut met) = (Vec::new(), Vec::new(), Vec::new());
        for (at, node) in tree.iter().enumerate() {
            let was = self.advancements_shown.get(at) == Some(&true);
            if now[at] && !was {
                added.extend(entry(tree, node));
                met.extend(progress(node, mine));
            } else if now[at] && changed.contains(&at) {
                met.extend(progress(node, mine));
            } else if was && !now[at] {
                removed.extend(name(&node.id));
            }
        }
        self.advancements_shown = now;
        if !reset && added.is_empty() && removed.is_empty() && met.is_empty() {
            return;
        }
        let packet = UpdateAdvancements {
            reset,
            added: List(added),
            removed: List(removed),
            progress: List(met),
            show,
        };
        self.send(&Clientbound::UpdateAdvancements(packet));
    }
}

impl Game {
    /// `/advancement` for one player: each of `asked` is given whole or taken whole, or only
    /// its `criterion`. How many of them changed. Those done by it are told to the chat; the
    /// player's screen follows at their next tick, or at once and with no toast if `quiet`.
    /// `id` is a player of the level in the fields.
    pub(super) fn change_advancements(
        &mut self,
        id: i32,
        grant: bool,
        asked: &[usize],
        criterion: Option<&str>,
        quiet: bool,
    ) -> i32 {
        let tree = self.advancement_tree.clone();
        let Some(playing) = self.players.get_mut(&id) else {
            return 0;
        };
        // `Action.perform`: what waits is sent first, with its toasts. A player who has no
        // screen yet gets all of it at their first tick, which shows none.
        let quiet = quiet && !playing.advancements_shown.is_empty();
        if quiet {
            playing.send_advancements(&tree);
        }
        let now = SystemTime::now();
        let mine = Arc::make_mut(&mut playing.player.advancements);
        let mut changed = Vec::new();
        let mut done = Vec::new();
        for &at in asked {
            let node = &tree[at];
            let was = node.done(|one| mine.met(&node.id, one).is_some());
            let mut any = false;
            for one in node.requirements.iter().flatten() {
                if criterion.is_none_or(|asked| asked == one) {
                    // One already done is given nothing more (`getRemainingCriteria`).
                    if grant && criterion.is_none() && was {
                        break;
                    }
                    any |= mine.set(node, one, grant, now);
                }
            }
            if !any {
                continue;
            }
            changed.push(at);
            if !was && node.done(|one| mine.met(&node.id, one).is_some()) {
                done.push(at);
            }
        }
        let count = i32::try_from(changed.len()).unwrap_or(i32::MAX);
        let name = decorated_name(playing);
        playing.advancements_changed.extend(changed);
        if quiet {
            playing.flush_dirty(&tree, false);
        }
        // `award`: the rewards, then the chat.
        for at in done {
            let node = &tree[at];
            if node.experience != 0 {
                self.give_experience(id, node.experience);
            }
            if self.game_rules.values.show_advancement_messages {
                self.announce_advancement(node, name.clone());
            }
        }
        count
    }

    /// `AdvancementType.createAnnouncement`, to all.
    fn announce_advancement(&mut self, node: &Node, who: Text) {
        let Some(display) = node.display.as_ref().filter(|display| display.announce) else {
            return;
        };
        let frame = match display.frame {
            1 => "challenge",
            2 => "goal",
            _ => "task",
        };
        let message = Text::translatable(format!("chat.type.advancement.{frame}"))
            .arg(who)
            .arg(node.name());
        log::info!("{}", message.plain());
        if let Ok(message) = system_chat(&message) {
            self.broadcast(&message);
        }
    }
}

#[cfg(test)]
mod command_tests;
#[cfg(test)]
mod tests;
