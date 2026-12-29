//! Packets rewritten before being traced, so that only what a player can observe is compared.
//!
//! Palettes are sorted: vanilla keeps in a palette the order in which the blocks were placed, and
//! rewrites it in order of first appearance when it saves a chunk (`PalettedContainer.pack`), so the
//! same chunk has both forms, depending on whether it was reloaded. The command tree becomes one
//! line per command, so that a missing command does not hide a fault in another one.

use blazerod_protocol::commands::{Commands, NodeKind};
use blazerod_protocol::{Decode, Encode, Reader, VarInt};

/// Deeper than any vanilla command; a tree with a loop stops there.
const DEPTH: usize = 32;

/// `play commands/<name> <subtree>` for each command under the root.
pub(crate) fn commands(tree: &Commands) -> Vec<String> {
    let node = |rank: i32| usize::try_from(rank).ok().and_then(|i| tree.nodes.get(i));
    let children = node(tree.root).map_or(&[][..], |root| &root.children);
    children
        .iter()
        .map(|&rank| {
            let Some(child) = node(rank) else {
                return format!("play commands/? child {rank} of the root is out of range");
            };
            let name = match &child.kind {
                NodeKind::Literal(name) => &*name.0,
                _ => "?",
            };
            let mut line = format!("play commands/{name} ");
            render(tree, rank, 0, &mut line);
            line
        })
        .collect()
}

/// A node and what is below it, without the ranks, which depend on the other commands.
fn render(tree: &Commands, rank: i32, depth: usize, out: &mut String) {
    let node = |rank: i32| usize::try_from(rank).ok().and_then(|i| tree.nodes.get(i));
    let Some(this) = node(rank).filter(|_| depth < DEPTH) else {
        return out.push('?');
    };
    let target = this.redirect.and_then(node).map(|target| &target.kind);
    *out += &format!(
        "{:?} executable: {} restricted: {} redirect: {target:?} [",
        this.kind, this.executable, this.restricted
    );
    for &child in &this.children {
        render(tree, child, depth + 1, out);
        out.push(';');
    }
    out.push(']');
}

/// The containers of a section: (entries, largest number of bits with a palette).
const CONTAINERS: [(usize, u32); 2] = [(4096, 8), (64, 3)];

/// The same sections with each palette sorted and the data renumbered to match. `None` if they do
/// not read: they are then compared as they are.
pub(crate) fn sorted(sections: &[u8]) -> Option<Vec<u8>> {
    let mut reader = Reader::new(sections);
    let mut out = Vec::new();
    while reader.remaining() > 0 {
        // The counts of non-empty blocks and of fluids.
        out.extend(reader.take(4).ok()?);
        for (entries, indirect) in CONTAINERS {
            container(&mut reader, entries, indirect, &mut out)?;
        }
    }
    Some(out)
}

fn container(reader: &mut Reader, entries: usize, indirect: u32, out: &mut Vec<u8>) -> Option<()> {
    let bits = u32::from(u8::decode(reader).ok()?);
    out.push(bits as u8);
    if bits == 0 {
        return VarInt::decode(reader).ok()?.encode(out).ok();
    }
    let mut palette = Vec::new();
    if bits <= indirect {
        for _ in 0..VarInt::decode(reader).ok()?.0 {
            palette.push(VarInt::decode(reader).ok()?.0);
        }
    }
    let mut new = palette.clone();
    new.sort_unstable();
    if !palette.is_empty() {
        VarInt(new.len() as i32).encode(out).ok()?;
        new.iter().try_for_each(|&id| VarInt(id).encode(out)).ok()?;
    }
    let per_long = (64 / bits.min(64)) as usize;
    let mask = u64::MAX >> (64 - bits.min(64));
    for _ in 0..entries.div_ceil(per_long) {
        let mut long = u64::decode(reader).ok()?;
        if !palette.is_empty() {
            let old = std::mem::take(&mut long);
            for i in 0..per_long {
                let shift = i as u32 * bits;
                let id = palette.get((old >> shift & mask) as usize)?;
                long |= (new.binary_search(id).ok()? as u64) << shift;
            }
        }
        long.encode(out).ok()?;
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A section of one block container of 4 bits and one single-value biome container.
    fn section(palette: &[i32], first: u64, rest: u64) -> Vec<u8> {
        let mut out = vec![0, 1, 0, 0, 4, palette.len() as u8];
        out.extend(palette.iter().map(|&id| id as u8));
        out.extend(first.to_be_bytes());
        (0..255).for_each(|_| out.extend(rest.to_be_bytes()));
        out.extend([0, 7]);
        out
    }

    #[test]
    fn only_the_order_of_a_palette_is_ignored() {
        // The same blocks: 9, 10, 9, then 10s in the first long and 9s after it.
        let rest = 0x1111_1111_1111_1111;
        let one = section(&[9, 10], 0x1111_1111_1111_1010, 0);
        let other = section(&[10, 9], 0x0000_0000_0000_0101, rest);
        assert_ne!(one, other);
        assert_eq!(sorted(&one), sorted(&other));
        // One block differs.
        let changed = section(&[10, 9], 0x0000_0000_0000_0100, rest);
        assert_ne!(sorted(&one), sorted(&changed));
        // An index out of its palette is left as it is.
        assert_eq!(sorted(&section(&[9], 2, 0)), None);
    }
}
