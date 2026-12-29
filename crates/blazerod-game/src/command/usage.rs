//! `CommandDispatcher.getSmartUsage`, what `/help` shows.

use super::tree::{Kind, NodeId, Tree};

impl<C> Tree<C> {
    fn usage_text(&self, node: NodeId) -> String {
        match &self.nodes[node].kind {
            Kind::Root => String::new(),
            Kind::Literal(name) => name.clone(),
            Kind::Argument(name, _) => format!("<{name}>"),
        }
    }

    /// One usage per child of `node` a source of this level may use, in their order.
    pub fn smart_usage(&self, node: NodeId, level: u8) -> Vec<String> {
        let optional = self.nodes[node].command.is_some();
        let children = self.usable(node, level);
        children
            .map(|child| self.usage_of(child, level, optional, false))
            .collect()
    }

    fn usable(&self, node: NodeId, level: u8) -> impl Iterator<Item = NodeId> {
        let children = self.nodes[node].children.iter().copied();
        children.filter(move |&child| self.nodes[child].level <= level)
    }

    /// Recurses only down a chain of single children: the depth of the tree at most.
    fn usage_of(&self, node: NodeId, level: u8, optional: bool, deep: bool) -> String {
        let data = &self.nodes[node];
        let mut own = self.usage_text(node);
        if optional {
            own = format!("[{own}]");
        }
        if deep {
            return own;
        }
        if let Some(redirect) = &data.redirect {
            return match redirect.target {
                Tree::<C>::ROOT => format!("{own} ..."),
                target => format!("{own} -> {}", self.usage_text(target)),
            };
        }
        let child_optional = data.command.is_some();
        let children: Vec<NodeId> = self.usable(node, level).collect();
        match children[..] {
            [] => own,
            [child] => {
                let usage = self.usage_of(child, level, child_optional, child_optional);
                format!("{own} {usage}")
            }
            _ => {
                let mut usages = children
                    .iter()
                    .map(|&child| self.usage_of(child, level, child_optional, true));
                let first = usages.next().unwrap_or_default();
                if usages.all(|usage| usage == first) {
                    return match child_optional {
                        true => format!("{own} [{first}]"),
                        false => format!("{own} {first}"),
                    };
                }
                let names: Vec<String> = children.iter().map(|&c| self.usage_text(c)).collect();
                let (open, close) = if child_optional {
                    ('[', ']')
                } else {
                    ('(', ')')
                };
                format!("{own} {open}{}{close}", names.join("|"))
            }
        }
    }
}
