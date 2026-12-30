//! The window of an enchanting table (`EnchantmentMenu`): the item, the lapis lazuli, the
//! storage and the hotbar. Three offers, drawn from the seed of the player and the bookshelves
//! around the table, each with one enchantment shown as a clue.

use std::sync::{Arc, LazyLock};

use blazerod_data::Item;
use blazerod_data::synced::{ENCHANTMENT, TAGS};
use blazerod_nbt::Tag;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::crafting::{ENCHANT, GRIDS};
use super::grindstone::{crafting_component, levels, transmuted, with_levels};
use super::{Bench, Inventory, MENU_SLOTS, Slot, Stack};
use crate::enchantment::{Facts, among, definition, facts};
use crate::player::codec_int;

/// Its slots: the item, the lapis lazuli, then the storage and the hotbar.
pub(super) const INPUTS: usize = 2;
pub(super) const LAPIS: usize = 1;
pub(super) const STORAGE: usize = 2;
pub(super) const HOTBAR: usize = 29;
pub(super) const SLOTS: usize = 38;
const _: () = assert!(SLOTS < MENU_SLOTS);

const OFFERS: usize = 3;
/// Bookshelves past this number add nothing.
const MOST_SHELVES: u32 = 15;

/// The offers of the window, and what it reads of its player and of the world.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Offers {
    /// The levels each offer needs, 0 for none.
    costs: [i32; OFFERS],
    /// The enchantment shown for each offer and its level, -1 for none.
    clues: [i32; OFFERS],
    levels: [i32; OFFERS],
    /// The player's seed, as of the opening or the last enchantment.
    seed: i32,
    /// The bookshelves around the table, the player's level and whether they pay, as of their
    /// last action on the window.
    shelves: u32,
    level: i32,
    infinite: bool,
    /// The levels due for an enchantment made since the last [`Inventory::take_enchanted`].
    taken: Option<i32>,
}

impl Offers {
    pub(crate) fn new(seed: i32) -> Self {
        let none = Self {
            seed,
            ..Self::default()
        };
        none.cleared()
    }

    /// With no offer.
    fn cleared(self) -> Self {
        Self {
            costs: [0; OFFERS],
            clues: [-1; OFFERS],
            levels: [-1; OFFERS],
            ..self
        }
    }

    /// The ten values the window shows, in the order of their IDs: the costs, the seed, the
    /// clues, their levels.
    fn data(self) -> [i16; 10] {
        let mut data = [0; 10];
        let all = self.costs.into_iter().chain([self.seed]);
        let all = all.chain(self.clues).chain(self.levels);
        for (to, value) in data.iter_mut().zip(all) {
            // A short on the wire.
            *to = value as i16;
        }
        data
    }
}

/// The slot of [`Inventory::slots`] shown by menu slot `menu`.
pub(super) fn index(menu: usize) -> Option<usize> {
    match menu {
        0..INPUTS => Some(GRIDS[ENCHANT].cells.start + menu),
        STORAGE..HOTBAR => Some(menu - STORAGE + 9),
        HOTBAR..SLOTS => Some(menu - HOTBAR),
        _ => None,
    }
}

/// What the table needs of an enchantment it may offer, besides what a menu reads of any.
struct Offered {
    name: &'static str,
    /// Its ID in the registry.
    id: usize,
    facts: &'static Facts,
    weight: i32,
    /// The base and the step of the least and the largest cost.
    min_cost: (i32, i32),
    max_cost: (i32, i32),
    primary: Option<Tag>,
}

/// The tag `#minecraft:in_enchanting_table`, in its order, which the draws follow.
static OFFERED: LazyLock<Vec<Offered>> = LazyLock::new(|| {
    let of = TAGS
        .iter()
        .find(|t| t.registry == ENCHANTMENT.registry.name);
    let tag = of.and_then(|t| {
        t.tags
            .iter()
            .find(|t| t.0 == "minecraft:in_enchanting_table")
    });
    let offered = tag.map_or(&[][..], |t| t.1).iter().filter_map(|&id| {
        let name = *ENCHANTMENT.registry.entries.get(usize::from(id))?;
        let ((id, facts), definition) = (facts(name)?, definition(name)?);
        let number = |of: Option<&Tag>| of.and_then(codec_int).unwrap_or(0);
        let cost = |field| match definition.get(field) {
            Some(Tag::Compound(cost)) => (
                number(cost.get("base")),
                number(cost.get("per_level_above_first")),
            ),
            _ => (0, 0),
        };
        Some(Offered {
            name,
            id,
            facts,
            weight: number(definition.get("weight")),
            min_cost: cost("min_cost"),
            max_cost: cost("max_cost"),
            primary: definition.get("primary_items").cloned(),
        })
    });
    offered.collect()
});

/// The `value` of `enchantable`, `None` for an item which has none.
fn enchantability(stack: &Stack) -> Option<i32> {
    match stack.patch("enchantable") {
        Some(Some(Tag::Compound(own))) => own.get("value").and_then(codec_int).filter(|&v| v > 0),
        Some(_) => None,
        None => stack.kind.item.defaults().enchantability,
    }
}

/// `ItemStack.isEnchantable`: enchantable, and not enchanted yet.
fn enchantable(stack: &Stack) -> bool {
    enchantability(stack).is_some()
        && stack.patch("enchantments") != Some(None)
        && levels(stack, "enchantments").is_empty()
}

/// `getEnchantmentCost`: the levels offer `offer` needs with these bookshelves.
fn cost(random: &mut LegacyRandom, offer: usize, shelves: u32) -> i32 {
    let shelves = shelves.min(MOST_SHELVES) as i32;
    let drawn =
        random.next_int_bounded(8) + 1 + (shelves >> 1) + random.next_int_bounded(shelves + 1);
    match offer {
        0 => (drawn / 3).max(1),
        1 => drawn * 2 / 3 + 1,
        _ => drawn.max(shelves * 2),
    }
}

/// One of `among`, places in [`OFFERED`] with their level, by weight (`WeightedRandom`).
fn weighted(random: &mut LegacyRandom, among: &[(usize, i32)]) -> Option<(usize, i32)> {
    let weight = |&(at, _): &(usize, i32)| OFFERED[at].weight;
    let total: i32 = among.iter().map(weight).sum();
    if total <= 0 {
        return None;
    }
    let mut left = random.next_int_bounded(total);
    among.iter().copied().find(|one| {
        left -= weight(one);
        left < 0
    })
}

/// `getEnchantmentList`: what offer `offer` of `cost` levels gives, by name, and the generator
/// after its draws. The draws are vanilla's, in number and order.
fn list(
    stack: &Stack,
    seed: i32,
    offer: usize,
    cost: i32,
) -> (Vec<(&'static str, i32)>, LegacyRandom) {
    let mut random = LegacyRandom::new(i64::from(seed.wrapping_add(offer as i32)));
    let Some(value) = enchantability(stack) else {
        return (Vec::new(), random);
    };
    let spread = value / 4 + 1;
    let mut power = cost
        .saturating_add(1)
        .saturating_add(random.next_int_bounded(spread))
        .saturating_add(random.next_int_bounded(spread));
    // Then up to 15% more or less, rounded half up as Java does.
    let span = (random.next_float() + random.next_float() - 1.0) * 0.15;
    let whole = power as f32;
    power = (((whole + whole * span) + 0.5).floor() as i32).max(1);
    let item = stack.kind.item;
    let book = item.name() == "minecraft:book";
    let mut available: Vec<(usize, i32)> = Vec::new();
    for (at, one) in OFFERED.iter().enumerate() {
        let primary = one.primary.as_ref().is_none_or(|set| among(set, item));
        if !book && !(one.facts.supports(item) && primary) {
            continue;
        }
        let cost = |(base, step): (i32, i32), level: i32| base + step * (level - 1);
        let level = (1..=one.facts.max_level).rev().find(|&level| {
            power >= cost(one.min_cost, level) && power <= cost(one.max_cost, level)
        });
        available.extend(level.map(|level| (at, level)));
    }
    let mut drawn: Vec<(usize, i32)> = Vec::new();
    if !available.is_empty() {
        drawn.extend(weighted(&mut random, &available));
        while random.next_int_bounded(50) <= power {
            if let Some(&(last, _)) = drawn.last() {
                available.retain(|&(at, _)| !OFFERED[last].facts.excludes(OFFERED[at].id));
            }
            if available.is_empty() {
                break;
            }
            drawn.extend(weighted(&mut random, &available));
            power /= 2;
        }
    }
    // A book keeps one less than drawn.
    if book && drawn.len() > 1 {
        let out = random.next_int_bounded(drawn.len() as i32);
        drawn.remove(out as usize);
    }
    let named = drawn
        .into_iter()
        .map(|(at, level)| (OFFERED[at].name, level));
    (named.collect(), random)
}

/// `slotsChanged`: the costs of the three offers, then the clue of each.
fn offers(stack: &Stack, mut offers: Offers) -> Offers {
    offers = offers.cleared();
    if !enchantable(stack) {
        return offers;
    }
    let mut random = LegacyRandom::new(i64::from(offers.seed));
    for offer in 0..OFFERS {
        let cost = cost(&mut random, offer, offers.shelves);
        offers.costs[offer] = if cost > offer as i32 { cost } else { 0 };
    }
    for offer in 0..OFFERS {
        if offers.costs[offer] <= 0 {
            continue;
        }
        let (list, mut random) = list(stack, offers.seed, offer, offers.costs[offer]);
        if list.is_empty() {
            continue;
        }
        let (name, level) = list[random.next_int_bounded(list.len() as i32) as usize];
        offers.clues[offer] = ENCHANTMENT.registry.id(name).map_or(-1, i32::from);
        offers.levels[offer] = level;
    }
    offers
}

/// `stack` with these enchantments added, a book becoming an enchanted book.
fn enchanted(stack: &Stack, list: &[(&str, i32)]) -> Stack {
    let mut new = stack.clone();
    if stack.kind.item.name() == "minecraft:book"
        && let Some(book) = Item::from_name("minecraft:enchanted_book")
    {
        new = transmuted(stack, book);
    }
    let mut all = levels(&new, crafting_component(&new));
    for &(name, level) in list {
        match all.iter_mut().find(|(other, _)| other == name) {
            Some(there) => there.1 = there.1.max(level),
            None => all.push((name.to_owned(), level)),
        }
    }
    with_levels(&new, &all)
}

impl Inventory {
    fn offering(&mut self) -> Option<&mut Offers> {
        match &mut self.bench {
            Some(Bench::Enchanting(offers)) => Some(offers),
            _ => None,
        }
    }

    fn table_input(&self, place: usize) -> Option<&Stack> {
        match &self.slots[GRIDS[ENCHANT].cells.start + place] {
            Slot::Stack(stack) => Some(stack),
            _ => None,
        }
    }

    /// What the menu reads of its player and of the world, before each thing they do with it.
    pub(crate) fn seat_at_table(&mut self, level: i32, infinite: bool, shelves: u32) {
        if let Some(offers) = self.offering() {
            (offers.level, offers.infinite, offers.shelves) = (level, infinite, shelves);
        }
    }

    /// The seed of the player, new after an enchantment.
    pub(crate) fn seed_table(&mut self, seed: i32) {
        if let Some(offers) = self.offering() {
            offers.seed = seed;
        }
    }

    pub(super) fn refresh_offers(&mut self) {
        let Some(&mut was) = self.offering() else {
            return;
        };
        let new = match self.table_input(0) {
            Some(stack) => {
                let weight = stack.kind.weight;
                let new = offers(stack, was);
                self.built += weight;
                new
            }
            None => was.cleared(),
        };
        if let Some(offers) = self.offering() {
            *offers = new;
        }
    }

    /// The ten values of the window of an enchanting table.
    pub(crate) fn offer_data(&self) -> Option<[i16; 10]> {
        match self.bench {
            Some(Bench::Enchanting(offers)) => Some(offers.data()),
            _ => None,
        }
    }

    /// `clickMenuButton`: the button names an offer. It costs one lapis lazuli and one level for
    /// the first, up to three of each for the third, and needs the levels the offer shows.
    pub(super) fn press_offer(&mut self, button: i32) -> bool {
        let Some(&mut was) = self.offering() else {
            return false;
        };
        let Some(offer) = usize::try_from(button).ok().filter(|&b| b < OFFERS) else {
            return false;
        };
        let price = offer as i32 + 1;
        let lapis = self.table_input(LAPIS).map_or(0, |stack| stack.count);
        let need = was.costs[offer];
        if need <= 0 || (!was.infinite && (lapis < price || was.level < need)) {
            return false;
        }
        let Some(stack) = self.table_input(0) else {
            return false;
        };
        let (list, _) = list(stack, was.seed, offer, need);
        if list.is_empty() {
            return false;
        }
        let new = enchanted(stack, &list);
        let source = Arc::clone(&stack.kind);
        new.kind.charge_as(&source);
        self.built += source.weight;
        let cells = GRIDS[ENCHANT].cells.clone();
        self.transaction(|inventory| {
            inventory.set(cells.start, Some(new));
            if !was.infinite {
                inventory.add_count(cells.start + LAPIS, -price);
            }
            if let Some(offers) = inventory.offering() {
                offers.taken = Some(price);
            }
            true
        })
    }

    /// The levels due for the enchantment made since the last call, `None` if none was made.
    pub(crate) fn take_enchanted(&mut self) -> Option<i32> {
        self.offering().and_then(|offers| offers.taken.take())
    }
}

#[cfg(test)]
mod tests {
    use blazerod_nbt::Compound;

    use super::*;

    const SEEDS: [i32; 14] = [
        0,
        1,
        -1,
        i32::MAX,
        i32::MIN,
        i32::MAX - 1,
        42,
        829,
        -123_456_789,
        987_654_321,
        31337,
        -31337,
        1_000_003,
        -7,
    ];

    /// An item, written `name` or `name:enchantability` for one which sets its own.
    fn made(spec: &str) -> Stack {
        let (name, value) = match spec.split_once(':') {
            Some((name, value)) => (name, Some(value.parse().unwrap())),
            None => (spec, None),
        };
        let item = Item::from_name(&format!("minecraft:{name}")).unwrap();
        let mut components = Compound::new();
        if let Some(value) = value {
            let mut enchantable = Compound::new();
            enchantable.insert("value", Tag::Int(value));
            components.insert("minecraft:enchantable", Tag::Compound(enchantable));
        }
        crate::crafting::stack(item, 1, Some(&Tag::Compound(components)))
    }

    /// The line of the vectors for these shelves and this seed: for each offer its cost, the
    /// clue and its level, and what it would give.
    fn line(stack: &Stack, shelves: u32, seed: i32) -> String {
        let was = Offers {
            shelves,
            ..Offers::new(seed)
        };
        let shown = offers(stack, was);
        let mut line = format!("{shelves} {seed}");
        for offer in 0..OFFERS {
            let cost = shown.costs[offer];
            let given = match cost {
                0 => Vec::new(),
                _ => list(stack, seed, offer, cost).0,
            };
            let given: Vec<String> = given
                .iter()
                .map(|(name, level)| format!("{}={level}", &name["minecraft:".len()..]))
                .collect();
            let (clue, level) = (shown.clues[offer], shown.levels[offer]);
            line += &format!(" | {cost} {clue} {level} {}", given.join(","));
        }
        line.trim_end().to_owned()
    }

    /// Random clicks, buttons and closings with everything paid: nothing is made or lost, but
    /// the lapis lazuli of an enchantment.
    #[test]
    fn no_click_makes_or_loses_an_item() {
        use blazerod_protocol::play::serverbound::ContainerInput as Input;

        use super::super::Clicker;

        let stacks = [
            ("diamond_sword", 1),
            ("book", 64),
            ("lapis_lazuli", 64),
            ("lapis_lazuli", 40),
            ("iron_pickaxe", 1),
            ("stone", 33),
        ];
        let mut list = Vec::new();
        for (slot, (item, count)) in (0i8..).zip(stacks) {
            let mut entry = Compound::new();
            entry.insert("Slot", Tag::Byte(slot));
            let id = format!("minecraft:{item}");
            entry.insert("id", Tag::String(id.as_str().into()));
            entry.insert("count", Tag::Int(count));
            list.push(Tag::Compound(entry));
        }
        let mut file = Compound::new();
        file.insert("Inventory", Tag::List(list));
        let inputs = [
            Input::Pickup,
            Input::QuickMove,
            Input::Swap,
            Input::Throw,
            Input::PickupAll,
            Input::QuickCraft,
        ];
        // The items of each kind held, books and enchanted books together.
        let held = |inventory: &Inventory, dropped: &[Stack]| {
            let slots = inventory.slots.iter().filter_map(|slot| match slot {
                Slot::Stack(stack) => Some(stack),
                _ => None,
            });
            let all = slots.chain(&inventory.cursor).chain(&inventory.thrown);
            let mut counts = std::collections::BTreeMap::new();
            for stack in all.chain(dropped) {
                let name = stack.kind.item.name().replace("enchanted_book", "book");
                *counts.entry(name).or_insert(0) += stack.count;
            }
            counts
        };
        let mut made = 0;
        for seed in 1..80u64 {
            let mut state = seed;
            let mut next = |bound: u64| {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                (state >> 33) % bound
            };
            let mut inventory = Inventory::read(&file);
            inventory.open_bench(0, Bench::Enchanting(Offers::new(seed as i32)));
            for _ in 0..600 {
                inventory.seat_at_table(30, false, 15);
                let before = held(&inventory, &[]);
                if next(60) == 0 {
                    let left = inventory.put_away(0);
                    assert_eq!(held(&inventory, &left), before, "close");
                    inventory.open_bench(0, Bench::Enchanting(Offers::new(seed as i32)));
                    continue;
                }
                if next(5) == 0 {
                    let button = next(3) as i32;
                    let pressed = inventory.press_button(button);
                    let mut left = before;
                    if pressed {
                        made += 1;
                        assert_eq!(inventory.take_enchanted(), Some(button + 1));
                        let lapis = left.entry("minecraft:lapis_lazuli".to_owned());
                        *lapis.or_insert(0) -= button + 1;
                        left.retain(|_, count| *count != 0);
                    }
                    assert_eq!(held(&inventory, &[]), left, "button {button}");
                    continue;
                }
                let slot = if next(2) == 0 {
                    next(2)
                } else {
                    next(SLOTS as u64 + 1)
                };
                let slot = if slot == SLOTS as u64 {
                    -999
                } else {
                    slot as i16
                };
                let input = inputs[next(6) as usize];
                let button = match input {
                    Input::Swap => next(9) as i8,
                    Input::QuickCraft => next(11) as i8,
                    _ => next(2) as i8,
                };
                let who = Clicker {
                    selected: 0,
                    creative: false,
                    infinite: false,
                };
                let dropped = inventory.click(slot, button, input, who);
                let after = held(&inventory, &dropped);
                inventory.thrown.clear();
                assert_eq!(after, before, "{slot} {button} {input:?}");
                let first = inventory.table_input(0);
                assert!(first.is_none_or(|stack| stack.count == 1));
            }
        }
        assert!(made > 20, "{made} enchantments");
    }

    /// `isEnchantable` asks for the component: an item which had it removed has no offer.
    #[test]
    fn an_item_without_its_enchantments_component_has_no_offer() {
        let sword = Item::from_name("minecraft:diamond_sword").unwrap();
        let mut components = Compound::new();
        components.insert("!minecraft:enchantments", Tag::Compound(Compound::new()));
        let removed = crate::crafting::stack(sword, 1, Some(&Tag::Compound(components)));
        assert_eq!(removed.patch("enchantments"), Some(None));
        assert!(enchantable(&made("diamond_sword")));
        assert!(!enchantable(&removed));
    }

    /// The offers and the enchanted item are built from the item: each counts what it weighs.
    #[test]
    fn building_counts_what_the_item_weighs() {
        let mut inventory = Inventory::read(&Compound::new());
        inventory.open_bench(0, Bench::Enchanting(Offers::new(829)));
        inventory.seat_at_table(30, true, 15);
        let sword = made("diamond_sword");
        let weight = sword.kind.weight;
        inventory.set(GRIDS[ENCHANT].cells.start, Some(sword));
        let before = inventory.built;
        inventory.refresh_offers();
        assert_eq!(inventory.built, before + weight);
        assert!(inventory.press_offer(0));
        assert!(inventory.built >= before + 2 * weight);
    }

    /// Vanilla's `getEnchantmentCost` and `getEnchantmentList`, run for 23 items, 18 counts of
    /// bookshelves and 14 seeds: a digest of the 252 lines of each item, and some lines in full.
    #[test]
    fn every_offer_is_what_vanillas_classes_compute() {
        let mut digests = 0;
        for vector in include_str!("enchanting_vectors.txt").lines() {
            let (kind, rest) = vector.split_once(' ').unwrap();
            let (spec, rest) = rest.split_once(' ').unwrap();
            let stack = made(spec);
            if kind == "case" {
                let mut words = rest.split(' ');
                let shelves = words.next().unwrap().parse().unwrap();
                let seed = words.next().unwrap().parse().unwrap();
                assert_eq!(line(&stack, shelves, seed), rest, "{spec}");
                continue;
            }
            digests += 1;
            let mut hash = 0xcbf2_9ce4_8422_2325u64;
            for shelves in 0..=17 {
                for seed in SEEDS {
                    for byte in line(&stack, shelves, seed).bytes().chain(*b"\n") {
                        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
                    }
                }
            }
            assert_eq!(format!("{hash:016x}"), rest, "{spec}");
        }
        assert_eq!(digests, 23);
    }
}
