//! The components whose lists are read while a player mines or at each hit. A stack with a list
//! longer than any real one, which only a written file or a creative client can make, is read
//! and sent as if it did not set that component: the item's own applies. Its entry keeps it.
//! Decided once, when the stack is built.

use blazerod_data::synced::{DAMAGE_TYPE, ENCHANTMENT};
use blazerod_nbt::{Compound, Tag};

/// The most entries of the lists of a `tool` or of a `can_break`: over every block of the game
/// named once, which no item and hardly a data pack reaches.
const MOST_ENTRIES: usize = 2048;

/// How many entries the list `set` and the block lists of its compounds have in all, `set`
/// alone being one. A list already too long is not walked.
fn entries(set: &Tag) -> usize {
    let blocks = |one: &Tag| match one {
        Tag::Compound(one) => match one.get("blocks") {
            Some(Tag::List(blocks)) => blocks.len(),
            _ => 0,
        },
        _ => 0,
    };
    match set {
        Tag::List(all) if all.len() > MOST_ENTRIES => all.len(),
        Tag::List(all) => all.len() + all.iter().map(blocks).sum::<usize>(),
        one => 1 + blocks(one),
    }
}

/// The most entries of all the lists of a `blocks_attacks`, each of which every hit reads.
const MOST_BLOCKING: usize = 64;

/// How many entries the lists of a `blocks_attacks` have in all. A list already too long is not
/// walked.
fn blocking_entries(written: &Compound) -> usize {
    let len = |set: Option<&Tag>| match set {
        Some(Tag::List(all)) => all.len(),
        _ => 0,
    };
    let typed = match written.get("damage_reductions") {
        Some(Tag::List(all)) if all.len() <= MOST_BLOCKING => {
            let types = all.iter().map(|one| match one {
                Tag::Compound(one) => len(one.get("type")),
                _ => 0,
            });
            types.sum()
        }
        _ => 0,
    };
    len(written.get("damage_reductions")) + len(written.get("bypassed_by")) + typed
}

/// Whether the component `name`, written as `value`, is too long to be read.
fn too_long(name: &str, value: &Tag) -> bool {
    let data = match value {
        Tag::Compound(data) => Some(data),
        _ => None,
    };
    let field = |key| data.and_then(|data| data.get(key));
    match name.strip_prefix("minecraft:").unwrap_or(name) {
        "tool" => field("rules").is_some_and(|rules| entries(rules) > MOST_ENTRIES),
        "can_break" => entries(value) > MOST_ENTRIES,
        // Read at each click on an anvil.
        "repairable" => matches!(field("items"), Some(Tag::List(items))
            if items.len() > MOST_ENTRIES),
        // As many types, or enchantments, as there are: a longer one repeats or invents some.
        "damage_resistant" => matches!(field("types"), Some(Tag::List(types))
            if types.len() > DAMAGE_TYPE.registry.entries.len()),
        "enchantments" | "stored_enchantments" => {
            data.is_some_and(|levels| levels.len() > ENCHANTMENT.registry.entries.len())
        }
        "blocks_attacks" => data.is_some_and(|data| blocking_entries(data) > MOST_BLOCKING),
        _ => false,
    }
}

/// The components of `raw` which are read, if some of them are too long to be.
pub(super) fn cut(raw: &Compound) -> Option<Compound> {
    let Some(Tag::Compound(components)) = raw.get("components") else {
        return None;
    };
    let long = |key: &blazerod_nbt::JavaString, value| too_long(&key.to_string_lossy(), value);
    if !components.iter().any(|(key, value)| long(key, value)) {
        return None;
    }
    let mut read = Compound::new();
    for (key, value) in components.iter().filter(|&(key, value)| !long(key, value)) {
        read.insert(key.clone(), value.clone());
    }
    Some(read)
}

#[cfg(test)]
mod tests;
