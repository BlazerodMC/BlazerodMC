//! The window of a loom (`LoomMenu`): the banner, the dye, the pattern item, the result, the
//! storage and the hotbar. A button chooses a pattern, and the result is the banner with one
//! more layer.

use std::borrow::Cow;

use blazerod_data::{DataComponentType, synced};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::Identifier;

use super::crafting::{GRIDS, LOOM};
use super::{Bench, Inventory, MENU_SLOTS, Slot, Stack};
use crate::inventory::item_tagged;

/// Its slots: the three inputs, the result, then the storage and the hotbar.
pub(super) const BANNER: usize = 0;
pub(super) const DYE: usize = 1;
pub(super) const PATTERN: usize = 2;
pub(super) const RESULT: usize = 3;
pub(super) const STORAGE: usize = 4;
pub(super) const HOTBAR: usize = 31;
pub(super) const SLOTS: usize = 40;
const _: () = assert!(SLOTS < MENU_SLOTS);

/// The most layers a banner of the loom can have.
const MAX_LAYERS: usize = 6;

/// What the menu remembers beside its slots. It is lost with the window.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Loom {
    /// The chosen button, as the client is told, and its pattern, an id of the
    /// `banner_pattern` registry. Both are set when an input or the choice changes, so that
    /// nothing is listed again at each tick.
    chosen: Option<(u16, u16)>,
    /// An input has changed since the window was opened: until then the client is told of
    /// the button 0, as the data slot of vanilla starts.
    changed: bool,
    /// A result has been taken since the last [`Inventory::take_woven`].
    taken: bool,
}

/// The slot of [`Inventory::slots`] shown by menu slot `menu`.
pub(super) fn index(menu: usize) -> Option<usize> {
    match menu {
        BANNER..RESULT => Some(GRIDS[LOOM].cells.start + menu),
        RESULT => Some(GRIDS[LOOM].result),
        STORAGE..HOTBAR => Some(menu - STORAGE + 9),
        HOTBAR..SLOTS => Some(menu - HOTBAR),
        _ => None,
    }
}

/// The entries of a `banner_pattern` tag, in its order.
fn pattern_tag(tag: &str) -> &'static [u16] {
    let registry = synced::BANNER_PATTERN.registry.name;
    let patterns = synced::TAGS.iter().find(|t| t.registry == registry);
    let found = patterns.and_then(|t| t.tags.iter().find(|t| t.0 == tag));
    found.map_or(&[], |t| t.1)
}

/// The component `name` of a stack: its own, else its item's, a string. `None` if it has none,
/// as when the stack removes it.
fn value<'a>(stack: &'a Stack, name: &str, kind: DataComponentType) -> Option<Cow<'a, Tag>> {
    if let Some(patch) = stack.patch(name) {
        return patch.map(Cow::Borrowed);
    }
    let mut plain = stack.kind.item.defaults().plain.iter();
    let (_, snbt) = plain.find(|(other, _)| *other == kind)?;
    let text = snbt.trim_matches(['"', '\'']);
    Some(Cow::Owned(Tag::String(text.into())))
}

/// The `dye` of a stack of the `loom_dyes`.
fn dye(stack: &Stack) -> Option<String> {
    if !item_tagged(stack.kind.item, "minecraft:loom_dyes") {
        return None;
    }
    match value(stack, "dye", DataComponentType::DYE)?.as_ref() {
        Tag::String(color) => Some(color.to_string_lossy().to_owned()),
        _ => None,
    }
}

/// The component which makes a stack of the `loom_patterns` a pattern item.
fn provides(stack: &Stack) -> Option<Cow<'_, Tag>> {
    if !item_tagged(stack.kind.item, "minecraft:loom_patterns") {
        return None;
    }
    let kind = DataComponentType::PROVIDES_BANNER_PATTERNS;
    value(stack, "provides_banner_patterns", kind)
}

/// The patterns of a pattern item, one button each. A list is read no further than the registry
/// has entries: only a made up one is longer, and a stack may hold hundreds of thousands.
fn provided(stack: &Stack) -> Vec<u16> {
    let id = |tag: &Tag| match tag {
        Tag::String(name) => {
            #[cfg(test)]
            NAMES_READ.with(|read| read.set(read.get() + 1));
            let name = Identifier::parse(&name.to_string_lossy()).ok()?;
            synced::BANNER_PATTERN.registry.id(name.as_str())
        }
        _ => None,
    };
    let Some(provides) = provides(stack) else {
        return Vec::new();
    };
    let most = synced::BANNER_PATTERN.registry.entries.len();
    let ids: Option<Vec<u16>> = match provides.as_ref() {
        Tag::List(names) => names.iter().take(most).map(id).collect(),
        Tag::String(name) => match name.to_string_lossy().strip_prefix('#') {
            Some(tag) => Identifier::parse(tag)
                .ok()
                .map(|tag| pattern_tag(tag.as_str()).to_vec()),
            None => id(&provides).map(|id| vec![id]),
        },
        _ => None,
    };
    ids.unwrap_or_default()
}

#[cfg(test)]
thread_local! {
    /// The pattern names read, for the tests to count the work.
    pub(crate) static NAMES_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn layers(banner: &Stack) -> &[Tag] {
    match banner.component("banner_patterns") {
        Some(Tag::List(layers)) => layers,
        _ => &[],
    }
}

/// Whether the loom takes `stack` in input `place`.
pub(super) fn takes(place: usize, stack: &Stack) -> bool {
    match place {
        BANNER => item_tagged(stack.kind.item, "minecraft:banners"),
        DYE => dye(stack).is_some(),
        _ => provides(stack).is_some(),
    }
}

impl Inventory {
    fn loom(&mut self) -> Option<&mut Loom> {
        match &mut self.bench {
            Some(Bench::Loom(loom)) => Some(loom),
            _ => None,
        }
    }

    fn woven_input(&self, place: usize) -> Option<&Stack> {
        match &self.slots[GRIDS[LOOM].cells.start + place] {
            Slot::Stack(stack) => Some(stack),
            _ => None,
        }
    }

    /// The patterns of the buttons, none without a banner and a dye (`getSelectablePatterns`).
    fn selectable(&self) -> Vec<u16> {
        if self.woven_input(BANNER).is_none() || self.woven_input(DYE).is_none() {
            return Vec::new();
        }
        match self.woven_input(PATTERN) {
            None => pattern_tag("minecraft:no_item_required").to_vec(),
            Some(stack) => provided(stack),
        }
    }

    fn full(&self) -> bool {
        self.woven_input(BANNER)
            .is_some_and(|banner| layers(banner).len() >= MAX_LAYERS)
    }

    /// `slotsChanged` and `setupResultSlot`: a lone pattern is chosen, the choice is kept while
    /// the list has its pattern, and a full banner takes no more.
    pub(super) fn refresh_loom(&mut self) {
        let selectable = self.selectable();
        let full = self.full();
        let Some(loom) = self.loom() else {
            return self.set(GRIDS[LOOM].result, None);
        };
        loom.changed = true;
        let kept = match selectable.as_slice() {
            [only] => Some((0, *only)),
            all => loom.chosen.and_then(|(_, pattern)| {
                let place = all.iter().position(|&other| other == pattern)?;
                Some((place as u16, pattern))
            }),
        };
        loom.chosen = kept.filter(|_| !full);
        let chosen = loom.chosen;
        let result = chosen.and_then(|(_, pattern)| self.woven(pattern));
        self.set(GRIDS[LOOM].result, result);
    }

    /// The banner with a layer of `pattern` in the colour of the dye.
    fn woven(&mut self, pattern: u16) -> Option<Stack> {
        let banner = self.woven_input(BANNER)?;
        let color = dye(self.woven_input(DYE)?)?;
        let name = *synced::BANNER_PATTERN
            .registry
            .entries
            .get(usize::from(pattern))?;
        let mut layer = Compound::new();
        layer.insert("pattern", Tag::String(name.into()));
        layer.insert("color", Tag::String(color.as_str().into()));
        let mut all = layers(banner).to_vec();
        all.push(Tag::Compound(layer));
        let weight = banner.kind.weight;
        let mut result = banner
            .with_component("banner_patterns", Some(Tag::List(all)))
            .with_count(1);
        result.kind.charge_as(&banner.kind);
        self.built += weight;
        if result.kind.max > 1 {
            self.adopt(&mut result);
        }
        Some(result)
    }

    /// `onTake` of the result: a banner and a dye are used up, the pattern item stays.
    pub(super) fn weave(&mut self) {
        let cells = GRIDS[LOOM].cells.start;
        self.add_count(cells + BANNER, -1);
        self.add_count(cells + DYE, -1);
        let emptied = self.woven_input(BANNER).is_none() || self.woven_input(DYE).is_none();
        if let Some(loom) = self.loom() {
            loom.taken = true;
            if emptied {
                loom.chosen = None;
            }
        }
        self.refresh_loom();
    }

    /// `clickMenuButton`: the button names a pattern by its place. A full banner takes no
    /// other layer: vanilla does not check that here.
    pub(super) fn press_pattern(&mut self, button: i32) -> bool {
        let selectable = self.selectable();
        let Some(place) = u16::try_from(button).ok() else {
            return false;
        };
        let Some(&pattern) = selectable.get(usize::from(place)) else {
            return false;
        };
        let full = self.full();
        let Some(loom) = self.loom() else {
            return false;
        };
        if full || loom.chosen == Some((place, pattern)) {
            return false;
        }
        loom.chosen = Some((place, pattern));
        let result = self.woven(pattern);
        self.set(GRIDS[LOOM].result, result);
        true
    }

    /// A click has been made on `slot`. That on an input of the loom marks its inputs changed
    /// (`Slot.setChanged`), whether anything moved or not.
    pub(super) fn touched(&mut self, slot: usize) {
        if GRIDS[LOOM].cells.contains(&slot)
            && let Some(loom) = self.loom()
        {
            loom.changed = true;
        }
    }

    /// The data slot: the place of the chosen pattern, -1 for none.
    pub(super) fn chosen_pattern(loom: Loom) -> i16 {
        let none = if loom.changed { -1 } else { 0 };
        loom.chosen.map_or(none, |(place, _)| place as i16)
    }

    /// Whether a result was taken since the last call.
    pub(crate) fn take_woven(&mut self) -> bool {
        self.loom()
            .is_some_and(|loom| std::mem::take(&mut loom.taken))
    }

    /// The input a shift-click sends `stack` to.
    pub(super) fn loom_input(&self, stack: &Stack) -> Option<usize> {
        [BANNER, DYE, PATTERN]
            .into_iter()
            .find(|&place| takes(place, stack))
    }
}
