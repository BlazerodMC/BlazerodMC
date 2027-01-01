//! The text components of a stack (`custom_name`, `item_name`, `lore`), those of the stacks it
//! holds included. The protocol carries them as NBT: what they say is looked at here.

use blazerod_nbt::Tag;
use blazerod_protocol::play::item::{COMPONENT_NBT_QUOTA, Component, ItemStack, Value};
use blazerod_text::{ReadError, Text};

/// What is known of a value as a text component (`ComponentSerialization`). The worst stands
/// last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Verdict {
    /// Every part of it is read: it may be sent.
    Text,
    /// It has a form which `blazerod-text` does not read yet (`selector`, `nbt`, `object`, a
    /// `show_item` hover): what else is in it is not known.
    NotReadHere,
    /// Vanilla refuses it.
    NoText,
}

fn read(value: &Tag) -> (Option<Text>, Verdict) {
    match Text::from_nbt(value) {
        (Some(text), None) => (Some(text), Verdict::Text),
        (_, Some(ReadError::Unsupported(_))) => (None, Verdict::NotReadHere),
        _ => (None, Verdict::NoText),
    }
}

/// Whether `value` of a file, a command or a client is a text component.
pub(crate) fn verdict(value: &Tag) -> Verdict {
    read(value).1
}

/// The component as vanilla writes it. Nothing else leaves for a client: a part which was not
/// read and accepted could put it out.
fn canonical(bytes: &[u8]) -> Result<Vec<u8>, Verdict> {
    #[cfg(test)]
    tests::READ.with(|read| read.set(read.get() + 1));
    let (tag, _) =
        blazerod_nbt::read_network(bytes, COMPONENT_NBT_QUOTA).map_err(|_| Verdict::NoText)?;
    let (text, verdict) = read(&tag.ok_or(Verdict::NoText)?);
    let text = text.ok_or(verdict)?;
    let mut written = Vec::new();
    blazerod_nbt::write_network(Some(&text.to_nbt()), &mut written).map_err(|_| Verdict::NoText)?;
    // Written out, a list may nest deeper than it did: a client reads it within the same bounds.
    blazerod_nbt::read_network(&written, COMPONENT_NBT_QUOTA).map_err(|_| Verdict::NotReadHere)?;
    Ok(written)
}

/// A page of a written book (`flatRestrictedCodec(32767)`): no longer as JSON.
const PAGE: usize = 32_767;

fn page(bytes: &mut Vec<u8>) -> Verdict {
    let long = blazerod_nbt::read_network(bytes, COMPONENT_NBT_QUOTA)
        .ok()
        .and_then(|(tag, _)| Text::from_nbt(&tag?).0)
        .is_some_and(|text| text.to_json().encode_utf16().count() > PAGE);
    if long {
        return Verdict::NoText;
    }
    rewrite(bytes)
}

/// Writes `bytes` as vanilla does, and says what they are.
fn rewrite(bytes: &mut Vec<u8>) -> Verdict {
    match canonical(bytes) {
        Ok(written) => {
            *bytes = written;
            Verdict::Text
        }
        Err(verdict) => verdict,
    }
}

/// Writes every text of `stack` as vanilla does, and takes out each component with one which may
/// not be sent. The worst which was found.
pub(crate) fn settle(stack: &mut ItemStack) -> Verdict {
    let mut worst = Verdict::Text;
    stack.added.retain_mut(|component| {
        let found = match component {
            Component::CustomName(bytes) | Component::ItemName(bytes) => rewrite(bytes),
            Component::Lore(lines) => lines.iter_mut().map(rewrite).max().unwrap_or(Verdict::Text),
            Component::WrittenBook(book) => book
                .pages
                .iter_mut()
                .flat_map(|page| std::iter::once(&mut page.raw).chain(page.filtered.as_mut()))
                .map(page)
                .max()
                .unwrap_or(Verdict::Text),
            Component::Data(_, value) => {
                // The component stays: what may not be sent is gone from the stacks in it.
                worst = worst.max(settle_held(value));
                Verdict::Text
            }
            _ => Verdict::Text,
        };
        worst = worst.max(found);
        found == Verdict::Text
    });
    worst
}

/// The stacks which a value holds.
fn settle_held(value: &mut Value) -> Verdict {
    match value {
        Value::Stack(Some(stack)) => settle(stack),
        // Every one of them, whatever the first which is no text.
        Value::List(values) => settle_all(values.iter_mut()),
        Value::Record(fields) => settle_all(fields.iter_mut().flatten()),
        _ => Verdict::Text,
    }
}

fn settle_all<'a>(values: impl Iterator<Item = &'a mut Value>) -> Verdict {
    values.map(settle_held).max().unwrap_or(Verdict::Text)
}

#[cfg(test)]
mod tests;
