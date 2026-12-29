//! The window of a loom (`LoomMenu`): the banner, the dye, the pattern item, the result, the
//! storage and the hotbar. A button chooses a pattern, and the result is the banner with one
//! more layer.

use blazerod_data::{DataComponentType, Item, synced};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::Identifier;

use super::crafting::{GRIDS, LOOM};
use super::{Bench, Inventory, MENU_SLOTS, Slot, Stack};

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
    /// The pattern of the button pressed, an id of the `banner_pattern` registry.
    chosen: Option<u16>,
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

fn item_tagged(item: Item, tag: &str) -> bool {
    let items = synced::TAGS.iter().find(|t| t.registry == "minecraft:item");
    let ids = items.and_then(|t| t.tags.iter().find(|t| t.0 == tag));
    ids.is_some_and(|t| t.1.contains(&item.id()))
}

/// The entries of a `banner_pattern` tag, in its order.
fn pattern_tag(tag: &str) -> &'static [u16] {
    let patterns = synced::TAGS.iter().find(|t| {
        t.registry == "minecraft:worldgen/banner_pattern"
            || t.registry == "minecraft:banner_pattern"
    });
    let found = patterns.and_then(|t| t.tags.iter().find(|t| t.0 == tag));
    found.map_or(&[], |t| t.1)
}

/// The strings of the component `name` of a stack: its own, else its item's. `None` if it has
/// none, as when the stack removes it.
fn strings(stack: &Stack, name: &str, kind: DataComponentType) -> Option<Vec<String>> {
    let string = |tag: &Tag| match tag {
        Tag::String(value) => Some(value.to_string_lossy().to_owned()),
        _ => None,
    };
    if let Some(patch) = stack.patch(name) {
        return match patch? {
            Tag::List(values) => values.iter().map(string).collect(),
            value => Some(vec![string(value)?]),
        };
    }
    let mut plain = stack.kind.item.defaults().plain.iter();
    let (_, snbt) = plain.find(|(other, _)| *other == kind)?;
    Some(vec![snbt.trim_matches(['"', '\'']).to_owned()])
}

/// The `dye` of a stack of the `loom_dyes`.
fn dye(stack: &Stack) -> Option<String> {
    if !item_tagged(stack.kind.item, "minecraft:loom_dyes") {
        return None;
    }
    strings(stack, "dye", DataComponentType::DYE)?.pop()
}

/// The patterns a stack of the `loom_patterns` gives.
fn provided(stack: &Stack) -> Option<Vec<u16>> {
    if !item_tagged(stack.kind.item, "minecraft:loom_patterns") {
        return None;
    }
    let kind = DataComponentType::PROVIDES_BANNER_PATTERNS;
    let names = strings(stack, "provides_banner_patterns", kind)?;
    if let [name] = names.as_slice()
        && let Some(tag) = name.strip_prefix('#')
    {
        let tag = Identifier::parse(tag).ok()?;
        return Some(pattern_tag(tag.as_str()).to_vec());
    }
    let id = |name: &String| {
        let name = Identifier::parse(name).ok()?;
        synced::BANNER_PATTERN.registry.id(name.as_str())
    };
    names.iter().map(id).collect()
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
        _ => provided(stack).is_some(),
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
            Some(stack) => provided(stack).unwrap_or_default(),
        }
    }

    /// `slotsChanged` and `setupResultSlot`: a lone pattern is chosen, the choice is kept while
    /// it can be, and a full banner takes no more.
    pub(super) fn refresh_loom(&mut self) {
        let selectable = self.selectable();
        let full = self
            .woven_input(BANNER)
            .is_some_and(|banner| layers(banner).len() >= MAX_LAYERS);
        let Some(loom) = self.loom() else {
            return self.set(GRIDS[LOOM].result, None);
        };
        loom.chosen = match selectable.as_slice() {
            [only] => Some(*only),
            all => loom.chosen.filter(|pattern| all.contains(pattern)),
        };
        if full {
            loom.chosen = None;
        }
        let chosen = loom.chosen;
        let result = chosen.and_then(|pattern| self.woven(pattern));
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
        let full = self
            .woven_input(BANNER)
            .is_some_and(|banner| layers(banner).len() >= MAX_LAYERS);
        let place = usize::try_from(button).ok();
        let Some(&pattern) = place.and_then(|place| selectable.get(place)) else {
            return false;
        };
        let Some(loom) = self.loom() else {
            return false;
        };
        if full || loom.chosen == Some(pattern) {
            return false;
        }
        loom.chosen = Some(pattern);
        self.refresh_loom();
        true
    }

    /// The data slot: the place of the chosen pattern, -1 for none.
    pub(super) fn chosen_pattern(&self, loom: Loom) -> i16 {
        let selectable = self.selectable();
        let place = |pattern| selectable.iter().position(|&other| other == pattern);
        let place = loom.chosen.and_then(place);
        place.map_or(-1, |place| place as i16)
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
