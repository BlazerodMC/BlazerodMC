//! Command engine: the tree, the parsing of a line, its errors and its suggestions, as in
//! Brigadier 1.3.11 and `net.minecraft.commands.Commands`. Commands run in `game`.
//!
//! The line is read in UTF-16 units: positions and slices are Java's.

mod argument;
mod block;
mod item;
mod nbt_path;
mod parse;
mod particle;
mod reader;
mod selector;
mod suggest;
mod tree;
mod usage;

pub use argument::{ArgumentType, Offer, Value, Vec2, Vec3};
pub use block::{BlockInput, BlockPredicate};
pub use item::{ItemInput, ItemPredicate};
pub(crate) use nbt_path::merge;
pub use nbt_path::{NbtPath, Refused};
pub use parse::{Parsed, Stage};
pub use reader::SyntaxError;
#[cfg(feature = "test-support")]
pub use reader::read;
pub use selector::{Order, Range, Selector, Target};
pub use suggest::Suggestions;
pub use tree::{NodeId, Tree};

/// The item argument, for the tests of `/give`.
#[cfg(test)]
pub(crate) fn parse_item(units: &[u16]) -> Result<ItemInput, SyntaxError> {
    item::parse(&mut reader::Reader {
        input: units,
        cursor: 0,
    })
}
