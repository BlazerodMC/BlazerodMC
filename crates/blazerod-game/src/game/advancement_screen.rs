//! The advancements as a client shows them (`PlayerAdvancements.flushDirty`): at the first tick
//! after each join the screen is emptied and told all which it may show, with what is met of it.

use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{
    AdvancementDisplay, AdvancementEntry, AdvancementProgress, UpdateAdvancements,
};
use blazerod_protocol::play::item::ItemTemplate;
use blazerod_protocol::{Identifier, List, McString, RawNbt, VarInt};

use super::Playing;
use crate::advancements::Advancements;
use crate::advancements::tree::{Node, TREE, visible};
use crate::inventory::wire_stack;

fn name(id: &str) -> Option<Identifier> {
    Identifier::parse(id).ok()
}

fn entry(tree: &'static [Node], node: &'static Node) -> Option<AdvancementEntry<'static>> {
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
        id: name(node.id)?,
        parent: node.parent.and_then(|at| name(tree[at].id)),
        display,
        requirements: List(groups.collect()),
        telemetry: node.telemetry,
        x: node.at[0],
        y: node.at[1],
    })
}

/// Every criterion of `node` with when it was met, if it was.
fn progress(node: &'static Node, of: &Advancements) -> Option<AdvancementProgress<'static>> {
    let criteria: Vec<(McString<'static>, Option<i64>)> = node
        .requirements
        .iter()
        .flatten()
        .map(|one| (McString(one.as_str().into()), of.met(node.id, one)))
        .collect();
    Some(AdvancementProgress {
        id: name(node.id)?,
        criteria: List(criteria),
    })
}

impl Playing {
    /// `ServerPlayer.tick`: the first one after a login sends the screen.
    pub(super) fn send_advancements(&mut self) {
        if std::mem::replace(&mut self.advancements_sent, true) {
            return;
        }
        let tree: &'static [Node] = &TREE;
        let mine = &self.player.advancements;
        let done: Vec<bool> = tree
            .iter()
            .map(|node| node.done(|one| mine.met(node.id, one).is_some()))
            .collect();
        let shown = tree.iter().zip(visible(tree, &done));
        let shown = shown.filter_map(|(node, shown)| shown.then_some(node));
        let mut added = Vec::new();
        let mut met = Vec::new();
        for node in shown {
            added.extend(entry(tree, node));
            met.extend(progress(node, mine));
        }
        let packet = UpdateAdvancements {
            reset: true,
            added: List(added),
            removed: List(Vec::new()),
            progress: List(met),
            show: true,
        };
        self.send(&Clientbound::UpdateAdvancements(packet));
    }
}

#[cfg(test)]
mod tests;
