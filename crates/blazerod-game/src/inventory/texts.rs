//! The text components of a stack (`custom_name`, `item_name`, `lore`), those of the stacks it
//! holds included. The protocol carries them as NBT: what they say is looked at here.

use blazerod_nbt::Tag;
use blazerod_protocol::play::item::{Component, ItemStack, Value};
use blazerod_text::{ReadError, Text};

/// What is known of a value as a text component (`ComponentSerialization`).
enum Read {
    /// Vanilla reads it; this is what it writes.
    Text(Box<Text>),
    /// A form which `blazerod-text` does not read yet (`selector`, `nbt`, `object`): it is sent
    /// as it stands.
    AsItStands,
    /// Vanilla refuses it. A `show_item` hover, of which nothing is looked at, stands here too.
    NoText,
}

fn read(value: &Tag) -> Read {
    match Text::from_nbt(value) {
        (Some(text), None) => Read::Text(Box::new(text)),
        (_, Some(ReadError::Unsupported(what))) if what != "show_item" => Read::AsItStands,
        _ => Read::NoText,
    }
}

/// The component as it is to be sent, `None` for one which a client must not get.
fn canonical(bytes: &[u8]) -> Option<Vec<u8>> {
    let (tag, _) = blazerod_nbt::read_network(bytes, u64::MAX).ok()?;
    match read(&tag?) {
        Read::Text(text) => {
            let mut written = Vec::new();
            blazerod_nbt::write_network(Some(&text.to_nbt()), &mut written).ok()?;
            Some(written)
        }
        Read::AsItStands => Some(bytes.to_vec()),
        Read::NoText => None,
    }
}

/// Writes every text of `stack` as vanilla does. A component holding one which is none goes:
/// a client which is sent it leaves the game. Whether all were texts.
pub(crate) fn settle(stack: &mut ItemStack) -> bool {
    let mut all = true;
    stack.added.retain_mut(|component| {
        let kept = match component {
            Component::CustomName(bytes) | Component::ItemName(bytes) => {
                canonical(bytes).map(|written| *bytes = written).is_some()
            }
            Component::Lore(lines) => lines
                .iter_mut()
                .all(|bytes| canonical(bytes).map(|written| *bytes = written).is_some()),
            Component::Data(_, value) => {
                all &= settle_held(value);
                true
            }
            _ => true,
        };
        all &= kept;
        kept
    });
    all
}

/// The stacks which a value holds.
fn settle_held(value: &mut Value) -> bool {
    match value {
        Value::Stack(Some(stack)) => settle(stack),
        // Every one of them, whatever the first which is no text.
        Value::List(values) => settle_all(values.iter_mut()),
        Value::Record(fields) => settle_all(fields.iter_mut().flatten()),
        _ => true,
    }
}

fn settle_all<'a>(values: impl Iterator<Item = &'a mut Value>) -> bool {
    values.map(settle_held).filter(|held| !held).count() == 0
}

/// Whether `value` of a file or a command is a text component.
pub(crate) fn is_text(value: &Tag) -> bool {
    !matches!(read(value), Read::NoText)
}

#[cfg(test)]
mod tests;
