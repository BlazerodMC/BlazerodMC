//! `commands` packet, common to the `configuration` and `play` states
//! (`network/protocol/game/ClientboundCommandsPacket`): the flattened Brigadier tree, each node
//! referring to the others by their rank.

mod argument;

pub use argument::{Argument, Bounds, EntityFlags, Pattern, Suggestions};

use crate::codec::write_length;
use crate::{Decode, Encode, Error, List, McString, Reader, VarInt};

const TYPE_MASK: u8 = 3;
const LITERAL: u8 = 1;
const ARGUMENT: u8 = 2;
const EXECUTABLE: u8 = 4;
const REDIRECT: u8 = 8;
const SUGGESTIONS: u8 = 16;
const RESTRICTED: u8 = 32;

/// What a node is.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum NodeKind<'a> {
    #[default]
    Root,
    Literal(McString<'a>),
    Argument {
        name: McString<'a>,
        parser: Argument<'a>,
        suggestions: Option<Suggestions<'a>>,
    },
}

/// A node. `redirect` and `children` are ranks in [`Commands::nodes`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Node<'a> {
    pub kind: NodeKind<'a>,
    pub executable: bool,
    /// The command requires a permission.
    pub restricted: bool,
    pub redirect: Option<i32>,
    pub children: Vec<i32>,
}

impl Encode for Node<'_> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        let kind = match &self.kind {
            NodeKind::Root => 0,
            NodeKind::Literal(_) => LITERAL,
            NodeKind::Argument { suggestions, .. } => {
                ARGUMENT
                    | if suggestions.is_some() {
                        SUGGESTIONS
                    } else {
                        0
                    }
            }
        };
        let flag = |set: bool, bit: u8| if set { bit } else { 0 };
        out.push(
            kind | flag(self.executable, EXECUTABLE)
                | flag(self.restricted, RESTRICTED)
                | flag(self.redirect.is_some(), REDIRECT),
        );
        write_length(out, self.children.len(), usize::MAX)?;
        for &child in &self.children {
            VarInt(child).encode(out)?;
        }
        if let Some(redirect) = self.redirect {
            VarInt(redirect).encode(out)?;
        }
        match &self.kind {
            NodeKind::Root => Ok(()),
            NodeKind::Literal(name) => name.encode(out),
            NodeKind::Argument {
                name,
                parser,
                suggestions,
            } => {
                name.encode(out)?;
                parser.encode(out)?;
                suggestions.iter().try_for_each(|s| s.encode(out))
            }
        }
    }
}

impl<'a> Decode<'a> for Node<'a> {
    /// As in vanilla, bits 64 and 128 are ignored, so is the suggestions bit outside an argument,
    /// and type 3 counts as a root.
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let flags = u8::decode(reader)?;
        let children: List<VarInt> = Decode::decode(reader)?;
        let redirect = if flags & REDIRECT != 0 {
            Some(reader.var_int()?)
        } else {
            None
        };
        let kind = match flags & TYPE_MASK {
            LITERAL => NodeKind::Literal(Decode::decode(reader)?),
            ARGUMENT => NodeKind::Argument {
                name: Decode::decode(reader)?,
                parser: Decode::decode(reader)?,
                suggestions: if flags & SUGGESTIONS != 0 {
                    Some(Decode::decode(reader)?)
                } else {
                    None
                },
            },
            _ => NodeKind::Root,
        };
        Ok(Self {
            kind,
            executable: flags & EXECUTABLE != 0,
            restricted: flags & RESTRICTED != 0,
            redirect,
            children: children.0.into_iter().map(|child| child.0).collect(),
        })
    }
}

/// `ClientboundCommandsPacket`. Encoding writes the tree as is; decoding rejects what the vanilla
/// client rejects.
#[derive(Debug, Clone, PartialEq)]
pub struct Commands<'a> {
    pub nodes: Vec<Node<'a>>,
    /// Rank of the root.
    pub root: i32,
}

impl Encode for Commands<'_> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        write_length(out, self.nodes.len(), usize::MAX)?;
        self.nodes.iter().try_for_each(|node| node.encode(out))?;
        VarInt(self.root).encode(out)
    }
}

impl<'a> Decode<'a> for Commands<'a> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let nodes: List<Node> = Decode::decode(reader)?;
        let packet = Self {
            nodes: nodes.0,
            root: reader.var_int()?,
        };
        packet.validate()?;
        Ok(packet)
    }
}

impl Commands<'_> {
    /// `validateEntries`, at vanilla decoding, then `getRoot`, on reception by the client. Linear
    /// time and memory, without recursion.
    fn validate(&self) -> Result<(), Error> {
        let len = self.nodes.len();
        let index = |i: i32| usize::try_from(i).ok().filter(|&i| i < len);
        // The redirects alone, then the children alone, have no cycle. An out-of-bounds rank does
        // not count there.
        let redirects_ok = acyclic(len, |i| self.nodes[i].redirect.and_then(index).into_iter());
        let children_ok = acyclic(len, |i| {
            self.nodes[i].children.iter().filter_map(|&c| index(c))
        });
        if !redirects_ok || !children_ok {
            return Err(Error::InvalidCommandTree);
        }
        // The client only builds what the root reaches: an out-of-bounds rank is only rejected
        // there.
        let root = index(self.root)
            .filter(|&root| self.nodes[root].kind == NodeKind::Root)
            .ok_or(Error::InvalidCommandTree)?;
        let mut seen = vec![false; len];
        seen[root] = true;
        let mut pending = vec![root];
        while let Some(i) = pending.pop() {
            let node = &self.nodes[i];
            // The redirect of a root is not followed.
            let redirect = node.redirect.filter(|_| node.kind != NodeKind::Root);
            for &next in node.children.iter().chain(&redirect) {
                let next = index(next).ok_or(Error::InvalidCommandTree)?;
                if !std::mem::replace(&mut seen[next], true) {
                    pending.push(next);
                }
            }
        }
        Ok(())
    }
}

/// Topological sort: true if the graph of `len` vertices has no cycle.
fn acyclic<E: Iterator<Item = usize>>(len: usize, edges: impl Fn(usize) -> E) -> bool {
    let mut incoming = vec![0_usize; len];
    (0..len).flat_map(&edges).for_each(|to| incoming[to] += 1);
    let mut ready: Vec<usize> = (0..len).filter(|&i| incoming[i] == 0).collect();
    let mut done = 0;
    while let Some(from) = ready.pop() {
        done += 1;
        for to in edges(from) {
            incoming[to] -= 1;
            if incoming[to] == 0 {
                ready.push(to);
            }
        }
    }
    done == len
}
