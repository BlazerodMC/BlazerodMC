//! The command tree (`CommandNode`) and its packet (`SuggestionBox.toPacket`).

use blazerod_protocol::commands::{Commands, Node as WireNode, NodeKind, Suggestions};
use blazerod_protocol::{List, McString};

use super::{ArgumentType, Offer};

pub type NodeId = usize;

#[derive(Debug)]
pub(super) enum Kind {
    Root,
    Literal(String),
    Argument(String, ArgumentType),
}

#[derive(Debug)]
pub(super) struct Redirect<C> {
    pub target: NodeId,
    /// Changes the source at execution.
    pub modifier: Option<C>,
    pub forks: bool,
}

#[derive(Debug)]
pub(super) struct Node<C> {
    pub kind: Kind,
    /// Required operator level, 0 for everyone.
    pub level: u8,
    pub command: Option<C>,
    pub redirect: Option<Redirect<C>>,
    pub children: Vec<NodeId>,
}

impl<C> Node<C> {
    fn name(&self) -> &str {
        match &self.kind {
            Kind::Root => "",
            Kind::Literal(name) | Kind::Argument(name, _) => name,
        }
    }
}

/// The tree, built once then only read. `C` designates what a command executes.
#[derive(Debug)]
pub struct Tree<C> {
    pub(super) nodes: Vec<Node<C>>,
}

impl<C> Default for Tree<C> {
    fn default() -> Self {
        let mut tree = Self { nodes: Vec::new() };
        tree.push(Kind::Root);
        tree
    }
}

impl<C> Tree<C> {
    pub const ROOT: NodeId = 0;

    fn push(&mut self, kind: Kind) -> NodeId {
        self.nodes.push(Node {
            kind,
            level: 0,
            command: None,
            redirect: None,
            children: Vec::new(),
        });
        self.nodes.len() - 1
    }

    /// As in `addChild`, a child with the same name is reused rather than duplicated.
    fn child(&mut self, parent: NodeId, kind: Kind, name: &str) -> NodeId {
        debug_assert!(
            self.nodes[parent].redirect.is_none(),
            "{name}: the parent is redirected"
        );
        let same = |&child: &NodeId| self.nodes[child].name() == name;
        if let Some(child) = self.nodes[parent].children.iter().copied().find(same) {
            return child;
        }
        let child = self.push(kind);
        self.nodes[parent].children.push(child);
        child
    }

    pub fn literal(&mut self, parent: NodeId, name: &str) -> NodeId {
        self.child(parent, Kind::Literal(name.to_owned()), name)
    }

    pub fn argument(&mut self, parent: NodeId, name: &str, kind: ArgumentType) -> NodeId {
        self.child(parent, Kind::Argument(name.to_owned(), kind), name)
    }

    /// Reserves the node and what follows to operators of this level.
    pub fn require(&mut self, node: NodeId, level: u8) {
        self.nodes[node].level = level;
    }

    pub fn executes(&mut self, node: NodeId, command: C) {
        self.nodes[node].command = Some(command);
    }

    /// `redirect`: the rest of the line is read from `target`.
    pub fn redirect(&mut self, node: NodeId, target: NodeId, modifier: Option<C>) {
        self.set_redirect(node, target, modifier, false);
    }

    /// `fork`: like [`Tree::redirect`], for each of the sources `modifier` returns.
    pub fn fork(&mut self, node: NodeId, target: NodeId, modifier: C) {
        self.set_redirect(node, target, Some(modifier), true);
    }

    fn set_redirect(&mut self, node: NodeId, target: NodeId, modifier: Option<C>, forks: bool) {
        debug_assert!(
            self.nodes[node].children.is_empty(),
            "the node already has children"
        );
        self.nodes[node].redirect = Some(Redirect {
            target,
            modifier,
            forks,
        });
    }

    /// The `commands` packet of a player of this level. As in vanilla, a node requiring a
    /// permission is flagged, and a redirect to a node not copied yet is lost.
    pub fn packet(&self, level: u8) -> Commands<'_> {
        // The copy made by `fillUsableCommands`: depth first, in the order of the children.
        let mut children = vec![Vec::new(); self.nodes.len()];
        let mut redirect = vec![None; self.nodes.len()];
        let mut copied = vec![false; self.nodes.len()];
        copied[Self::ROOT] = true;
        let mut pending = vec![(Self::ROOT, 0)];
        while let Some((parent, next)) = pending.pop() {
            let Some(&child) = self.nodes[parent].children.get(next) else {
                continue;
            };
            pending.push((parent, next + 1));
            let node = &self.nodes[child];
            if node.level > level {
                continue;
            }
            redirect[child] = node
                .redirect
                .as_ref()
                .map(|r| r.target)
                .filter(|&t| copied[t]);
            copied[child] = true;
            children[parent].push(child);
            pending.push((child, 0));
        }
        // Then the ranks of `enumerateNodes`: breadth first, children then redirect.
        let mut rank = vec![None; self.nodes.len()];
        let mut order = Vec::new();
        let mut queue = std::collections::VecDeque::from([Self::ROOT]);
        while let Some(i) = queue.pop_front() {
            if rank[i].is_none() {
                rank[i] = Some(order.len() as i32);
                order.push(i);
                queue.extend(&children[i]);
                queue.extend(redirect[i]);
            }
        }
        let ranked = |i: usize| rank[i].unwrap_or(0);
        let nodes = order.iter().map(|&i| {
            let node = &self.nodes[i];
            WireNode {
                kind: match &node.kind {
                    Kind::Root => NodeKind::Root,
                    Kind::Literal(name) => NodeKind::Literal(McString(name.as_str().into())),
                    Kind::Argument(name, kind) => NodeKind::Argument {
                        name: McString(name.as_str().into()),
                        parser: kind.wire(),
                        suggestions: match kind {
                            ArgumentType::GameProfile(offer) if *offer != Offer::Online => {
                                Some(Suggestions::AskServer)
                            }
                            ArgumentType::EntityType => Some(Suggestions::SummonableEntities),
                            // `SuggestLiteralString`: fixed words, named in the tree.
                            ArgumentType::TickRate => Some(literal(&["20"])),
                            ArgumentType::TickTime(words) => Some(literal(words)),
                            ArgumentType::Sound => Some(Suggestions::AvailableSounds),
                            // `SuggestionProviders.serverOnly`.
                            ArgumentType::Timeline
                            | ArgumentType::TimeMarker
                            | ArgumentType::Sequence
                            | ArgumentType::Recipe
                            | ArgumentType::AdvancementCriterion
                            | ArgumentType::Modifier
                            | ArgumentType::TagName
                            | ArgumentType::Storage
                            | ArgumentType::ScoreHolder { .. }
                            | ArgumentType::TriggerObjective(_) => Some(Suggestions::AskServer),
                            _ => None,
                        },
                    },
                },
                executable: node.command.is_some(),
                restricted: node.level > 0,
                redirect: redirect[i].map(ranked),
                children: children[i].iter().map(|&c| ranked(c)).collect(),
            }
        });
        Commands {
            nodes: nodes.collect(),
            root: 0,
        }
    }
}

/// The words of `SuggestLiteralString`, as the packet names them.
fn literal(words: &[&'static str]) -> Suggestions<'static> {
    let words = words.iter().map(|&word| McString(word.into()));
    Suggestions::Literal(List(words.collect()))
}
