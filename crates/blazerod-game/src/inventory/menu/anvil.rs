//! The window of an anvil (`AnvilMenu`): the item, what is added to it, the result, the storage
//! and the hotbar. The result repairs the item, gathers the enchantments of both or renames it,
//! for a price in levels which grows with each use.

use std::sync::Arc;

use blazerod_nbt::Tag;
use blazerod_text::Text;

use super::crafting::{ANVIL, GRIDS};
use super::grindstone::{crafting_component, levels, wear, with_levels};
use super::{Bench, Inventory, MENU_SLOTS, Slot, Stack};
use crate::enchantment::facts;
use crate::game::wear::item_in;
use crate::inventory::stack::Kind;
use crate::player::codec_int;

/// Its slots: the two inputs, the result, then the storage and the hotbar.
pub(super) const INPUTS: usize = 2;
pub(super) const RESULT: usize = 2;
pub(super) const STORAGE: usize = 3;
pub(super) const HOTBAR: usize = 30;
pub(super) const SLOTS: usize = 39;
const _: () = assert!(SLOTS < MENU_SLOTS);

/// The most a name typed in the window may have, in UTF-16 units.
const NAME_LENGTH: usize = 50;
/// From this price on, only who has infinite materials gets a result.
const TOO_EXPENSIVE: i64 = 40;

/// What the menu remembers beside its slots and the typed name.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Anvil {
    /// The price of the result in levels, shown even when it is too high for one.
    cost: i32,
    /// How many items of the second input a repair with its material uses, 0 for another work.
    material: i32,
    /// Nothing but the name changes: the second input stays.
    renaming: bool,
    /// Of the player, as of their last action on the window.
    level: i32,
    infinite: bool,
    /// The levels to take for a result taken since the last [`Inventory::take_forged`].
    taken: Option<i32>,
}

/// The slot of [`Inventory::slots`] shown by menu slot `menu`.
pub(super) fn index(menu: usize) -> Option<usize> {
    match menu {
        0..INPUTS => Some(GRIDS[ANVIL].cells.start + menu),
        RESULT => Some(GRIDS[ANVIL].result),
        STORAGE..HOTBAR => Some(menu - STORAGE + 9),
        HOTBAR..SLOTS => Some(menu - HOTBAR),
        _ => None,
    }
}

/// `StringUtil.isBlank`.
fn blank(name: &str) -> bool {
    name.chars().all(|c| c.is_whitespace() && c != '\u{85}')
}

/// `validateName`: without what a chat cannot write, `None` if it is then too long.
fn typed(name: &str) -> Option<String> {
    let allowed = |&c: &char| c >= ' ' && c != '\u{7f}' && c != '§';
    let name: String = name.chars().filter(allowed).collect();
    (name.encode_utf16().count() <= NAME_LENGTH).then_some(name)
}

/// The string of the field `name` of a compound.
fn text(tag: Option<&Tag>, name: &str) -> Option<String> {
    let Some(Tag::Compound(all)) = tag else {
        return None;
    };
    match all.get(name) {
        Some(Tag::String(text)) => Some(text.to_string_lossy()),
        _ => None,
    }
}

fn component_text(tag: &Tag) -> String {
    Text::from_nbt(tag)
        .0
        .map_or_else(String::new, |t| t.plain())
}

/// `ItemStack.getHoverName`, in English: what the window first writes in its field.
pub(crate) fn hover_name(stack: &Stack) -> String {
    if let Some(name) = stack.component("custom_name") {
        return component_text(name);
    }
    let title = stack.component("written_book_content");
    if let Some(Tag::Compound(book)) = title {
        let title = match book.get("title") {
            Some(Tag::String(title)) => Some(title.to_string_lossy()),
            other => text(other, "raw"),
        };
        if let Some(title) = title.filter(|title| !blank(title)) {
            return title;
        }
    }
    let item = stack.kind.item;
    let key = item.defaults().name;
    // The items which name themselves after a component of theirs.
    let own = match item.name() {
        "minecraft:potion"
        | "minecraft:splash_potion"
        | "minecraft:lingering_potion"
        | "minecraft:tipped_arrow" => stack.component("potion_contents").map(|contents| {
            let id = match contents {
                Tag::String(id) => Some(id.to_string_lossy()),
                _ => text(Some(contents), "potion"),
            };
            let potion = text(Some(contents), "custom_name").or_else(|| {
                let id = id?;
                let path = id.strip_prefix("minecraft:").unwrap_or(&id);
                let plain = path.strip_prefix("long_");
                let plain = plain.or_else(|| path.strip_prefix("strong_"));
                Some(plain.unwrap_or(path).to_owned())
            });
            let potion = potion.unwrap_or_else(|| "empty".to_owned());
            Text::translatable(format!("{key}.effect.{potion}"))
        }),
        "minecraft:shield" => match stack.component("base_color") {
            Some(Tag::String(colour)) => Some(Text::translatable(format!(
                "{key}.{}",
                colour.to_string_lossy()
            ))),
            _ => None,
        },
        "minecraft:compass" => stack
            .component("lodestone_tracker")
            .map(|_| Text::translatable("item.minecraft.lodestone_compass")),
        "minecraft:player_head" => {
            let owner = match stack.component("profile") {
                Some(Tag::String(name)) => Some(name.to_string_lossy()),
                profile => text(profile, "name"),
            };
            owner.map(|owner| Text::translatable(format!("{key}.named")).arg(Text::literal(owner)))
        }
        _ => None,
    };
    match (own, stack.component("item_name")) {
        (Some(own), _) => own.plain(),
        (None, Some(name)) => component_text(name),
        (None, None) => Text::translatable(key).plain(),
    }
}

/// The `repair_cost` of a stack, what its earlier uses of an anvil add to the next.
fn prior_work(stack: &Stack) -> i32 {
    let cost = stack.component("repair_cost").and_then(codec_int);
    cost.unwrap_or(0).max(0)
}

/// `isValidRepairItem`: whether `material` is in the `repairable` of `stack`.
fn repairs(stack: &Stack, material: &Stack) -> bool {
    let item = material.kind.item;
    let among = |set: &Tag| match set {
        Tag::String(set) => item_in(&set.to_string_lossy(), item),
        Tag::List(all) => all.iter().any(|one| match one {
            Tag::String(one) => item_in(&one.to_string_lossy(), item),
            _ => false,
        }),
        _ => false,
    };
    match stack.patch("repairable") {
        Some(Some(Tag::Compound(own))) => own.get("items").is_some_and(among),
        Some(_) => false,
        None => stack
            .kind
            .item
            .defaults()
            .repairable
            .is_some_and(|set| item_in(set, item)),
    }
}

/// Whether the stack has the component `name`, an enchanted book having
/// `stored_enchantments` and every item `enchantments` unless it was removed.
fn holds(stack: &Stack, name: &str) -> bool {
    let book = stack.kind.item.name() == "minecraft:enchanted_book";
    match stack.patch(name) {
        Some(own) => own.is_some(),
        None => name == "enchantments" || book,
    }
}

/// What the two inputs give whatever the name typed: kept until they change, so that a rename
/// costs no more than the name.
#[derive(Debug)]
struct Labour {
    /// The first input, repaired and enchanted.
    stack: Stack,
    /// The levels the repair and the enchantments are worth.
    points: i64,
    /// How many items of the second input a repair with its material uses.
    material: i32,
    /// The earlier uses of both inputs, in levels, and the larger number of the two.
    paid: i64,
    worked: i32,
    /// What the client writes in the field, and whether the input was given it.
    shown: String,
    named: bool,
}

/// The inputs and the mode a [`Labour`] was made from.
#[derive(Debug, Clone)]
pub(crate) struct Kept {
    inputs: [Option<(Arc<Kind>, i32)>; 2],
    infinite: bool,
    labour: Option<Arc<Labour>>,
}

/// A cache of what the slots give: two inventories do not differ by it.
impl PartialEq for Kept {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Kept {
    fn is_of(&self, inputs: [Option<&Stack>; 2], infinite: bool) -> bool {
        let same = |kept: &Option<(Arc<Kind>, i32)>, now: Option<&Stack>| match (kept, now) {
            (Some((kind, count)), Some(now)) => Arc::ptr_eq(kind, &now.kind) && *count == now.count,
            (None, None) => true,
            _ => false,
        };
        self.infinite == infinite && self.inputs.iter().zip(inputs).all(|(k, n)| same(k, n))
    }
}

/// The stack with `damage` wear. An item which wears out only by its own components keeps the
/// component at 0, without which it would no longer wear out.
pub(super) fn worn_to(stack: &Stack, damage: i32) -> Stack {
    let whole = damage == 0 && stack.kind.item.defaults().max_damage > 0;
    stack.with_component("damage", (!whole).then_some(Tag::Int(damage)))
}

/// A quarter of the durability for each item of material, one level each, until whole or out of
/// items. Nothing for an item which is whole.
fn mended(input: &Stack, items: i32) -> Option<(Stack, i64, i32)> {
    let (mut damage, max) = wear(input);
    let quarter = max / 4;
    let mut used = 0;
    while used < items && damage.min(quarter) > 0 {
        damage -= damage.min(quarter);
        used += 1;
    }
    (used > 0).then(|| (worn_to(input, damage), used.into(), used))
}

/// The uses left of both and 12% of the durability, for two levels if that repairs anything.
fn joined(input: &Stack, other: &Stack) -> (Stack, i64) {
    let (damage, max) = wear(input);
    let (other_damage, other_max) = wear(other);
    let bonus = max.saturating_mul(12) / 100;
    let left = (max - damage)
        .saturating_add(other_max - other_damage)
        .saturating_add(bonus);
    let joined = max.saturating_sub(left).max(0);
    if joined < damage {
        (worn_to(input, joined), 2)
    } else {
        (input.clone(), 0)
    }
}

/// The enchantments of `source`, a book or an item, onto `stack`, which becomes what it returns
/// with the levels they are worth. `None` if it has some and none may go on.
fn gathered(stack: Stack, source: &Stack, book: bool, infinite: bool) -> Option<(Stack, i64)> {
    let anything = infinite || stack.kind.item.name() == "minecraft:enchanted_book";
    let mut held = levels(&stack, crafting_component(&stack));
    held.retain(|(name, _)| facts(name).is_some());
    let (mut points, mut taken, mut refused) = (0i64, false, false);
    for (name, level) in levels(source, crafting_component(source)) {
        let Some((id, facts_of)) = facts(&name) else {
            continue;
        };
        let at = held.iter().position(|(other, _)| *other == name);
        // A level for each one held which excludes it, whether or not it goes on.
        let excluding = held.iter().filter(|(other, _)| {
            *other != name && facts(other).is_some_and(|(_, other)| other.excludes(id))
        });
        let excluding = excluding.count();
        points += excluding as i64;
        if excluding > 0 || !(anything || facts_of.supports(stack.kind.item)) {
            refused = true;
            continue;
        }
        taken = true;
        let there = at.map_or(0, |at| held[at].1);
        // Two equal levels make one more.
        let both = if there == level {
            level + 1
        } else {
            level.max(there)
        };
        let level = both.min(facts_of.max_level);
        match at {
            Some(at) => held[at].1 = level,
            None => held.push((name, level)),
        }
        let price = facts_of.anvil_cost;
        let price = if book { (price / 2).max(1) } else { price };
        points += i64::from(price) * i64::from(level);
        // A stack cannot be enchanted: its price is out of reach.
        if stack.count > 1 {
            points = TOO_EXPENSIVE;
        }
    }
    if refused && !taken {
        return None;
    }
    let stack = if taken {
        with_levels(&stack, &held)
    } else {
        stack
    };
    Some((stack, points))
}

/// What the inputs give before any name: `None` if they make nothing, whatever is typed.
fn labour(input: &Stack, other: Option<&Stack>, infinite: bool) -> Option<Labour> {
    if !holds(input, crafting_component(input)) {
        return None;
    }
    let mut work = (input.clone(), 0, 0);
    if let Some(other) = other {
        let wears = input.durability().is_some();
        if wears && repairs(input, other) {
            work = mended(input, other.count)?;
        } else {
            let book = holds(other, "stored_enchantments");
            if !book && !(wears && input.kind.item == other.kind.item) {
                return None;
            }
            let (stack, repair) = match wears && !book {
                true => joined(input, other),
                false => (input.clone(), 0),
            };
            let (stack, enchanting) = gathered(stack, other, book, infinite)?;
            work = (stack, repair + enchanting, 0);
        }
    }
    let both = [Some(input), other].into_iter().flatten();
    Some(Labour {
        stack: work.0,
        points: work.1,
        material: work.2,
        paid: both.clone().map(|stack| i64::from(prior_work(stack))).sum(),
        worked: both.map(prior_work).max().unwrap_or(0),
        shown: hover_name(input),
        named: input.component("custom_name").is_some(),
    })
}

/// What the menu shows for its inputs.
#[derive(Debug, Default)]
struct Forged {
    result: Option<Stack>,
    cost: i32,
    material: i32,
    renaming: bool,
}

/// The labour with the typed name: a level more if the name changes, the earlier uses, and what
/// is left of the result at that price.
fn priced(labour: &Labour, typed: Option<&str>, infinite: bool) -> Forged {
    // The new `custom_name` of the result, if it changes: none takes the old one away.
    let name = match typed.filter(|name| !blank(name)) {
        Some(name) => (name != labour.shown).then_some(Some(name)),
        None => labour.named.then_some(None),
    };
    let points = labour.points + i64::from(name.is_some());
    if points <= 0 {
        return Forged::default();
    }
    // Only the name changes: never out of reach, and no use of the anvil.
    let renaming = name.is_some() && labour.points == 0;
    let mut cost = (labour.paid + points).min(i32::MAX.into());
    if renaming {
        cost = cost.min(TOO_EXPENSIVE - 1);
    }
    let result = (cost < TOO_EXPENSIVE || infinite).then(|| {
        let mut stack = labour.stack.clone();
        if let Some(name) = name {
            let name = name.map(|name| Tag::String(name.into()));
            stack = stack.with_component("custom_name", name);
        }
        let mut worked = labour.worked;
        if !renaming {
            worked = worked.saturating_mul(2).saturating_add(1);
        }
        stack.with_component("repair_cost", (worked != 0).then_some(Tag::Int(worked)))
    });
    Forged {
        result,
        cost: cost as i32,
        material: labour.material,
        renaming,
    }
}

impl Inventory {
    fn anvil(&mut self) -> Option<&mut Anvil> {
        match &mut self.bench {
            Some(Bench::Anvil(anvil)) => Some(anvil),
            _ => None,
        }
    }

    /// What the menu reads of its player, before each thing they do with it.
    pub(crate) fn seat_at_anvil(&mut self, level: i32, infinite: bool) {
        if let Some(anvil) = self.anvil() {
            (anvil.level, anvil.infinite) = (level, infinite);
        }
    }

    /// `setItemName`, from the network. False, changing nothing, for a name which is too long
    /// or the one already there.
    pub(crate) fn rename(&mut self, name: &str) -> bool {
        if self.anvil().is_none() {
            return false;
        }
        let Some(name) = typed(name) else {
            return false;
        };
        if self.typed_name.as_deref() == Some(name.as_str()) {
            return false;
        }
        self.typed_name = Some(name.into());
        self.refresh_anvil();
        true
    }

    /// `createResult`.
    pub(super) fn refresh_anvil(&mut self) {
        let Some(&mut Anvil { infinite, .. }) = self.anvil() else {
            return self.set(GRIDS[ANVIL].result, None);
        };
        let inputs = [0, 1].map(
            |place| match &self.slots[GRIDS[ANVIL].cells.start + place] {
                Slot::Stack(stack) => Some(stack),
                _ => None,
            },
        );
        let kept = self.kept.take();
        let kept = kept.filter(|kept| kept.is_of(inputs, infinite));
        let kept = kept.unwrap_or_else(|| {
            let [input, other] = inputs;
            let weights = inputs.into_iter().flatten().map(|stack| stack.kind.weight);
            self.built += weights.sum::<usize>();
            Kept {
                inputs: inputs.map(|one| one.map(|one| (Arc::clone(&one.kind), one.count))),
                infinite,
                labour: input
                    .and_then(|input| labour(input, other, infinite))
                    .map(Arc::new),
            }
        });
        let name = self.typed_name.as_deref();
        let mut made = kept
            .labour
            .as_ref()
            .map_or_else(Forged::default, |labour| priced(labour, name, infinite));
        if let (Some(result), [Some((source, _)), _]) = (&mut made.result, &kept.inputs) {
            // The name is written into a copy of the whole stack.
            self.built += source.weight;
            result.kind.charge_as(source);
        }
        self.kept = Some(kept);
        if let Some(result) = &mut made.result
            && result.kind.max > 1
        {
            self.adopt(result);
        }
        self.set(GRIDS[ANVIL].result, made.result);
        if let Some(anvil) = self.anvil() {
            (anvil.cost, anvil.material, anvil.renaming) =
                (made.cost, made.material, made.renaming);
        }
    }

    /// `mayPickup` of the result.
    pub(super) fn may_forge(&self) -> bool {
        match self.bench {
            Some(Bench::Anvil(anvil)) => {
                anvil.cost > 0 && (anvil.infinite || anvil.level >= anvil.cost)
            }
            _ => false,
        }
    }

    /// The price of the result, which the window shows.
    pub(super) fn forging_cost(anvil: Anvil) -> i16 {
        anvil.cost as i16
    }

    /// `onTake` of the result: what it was made of is used up, and its price is due.
    pub(super) fn forge(&mut self) {
        let Some(anvil) = self.anvil().copied() else {
            return;
        };
        let cells = GRIDS[ANVIL].cells.clone();
        if anvil.material > 0 {
            self.add_count(cells.start + 1, -anvil.material);
        } else if !anvil.renaming {
            self.set(cells.start + 1, None);
        }
        self.set(cells.start, None);
        if let Some(state) = self.anvil() {
            state.taken = Some(if state.infinite { 0 } else { state.cost });
        }
        self.refresh_anvil();
    }

    /// The levels due for the result taken since the last call, `None` if none was taken.
    pub(crate) fn take_forged(&mut self) -> Option<i32> {
        self.anvil().and_then(|anvil| anvil.taken.take())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use blazerod_nbt::{Compound, Tag};
    use blazerod_protocol::play::serverbound::ContainerInput as Input;

    use super::super::Clicker;
    use super::*;

    /// How many of each stack the player holds or has thrown, by all it is made of.
    fn held(inventory: &Inventory, dropped: &[Stack]) -> BTreeMap<String, i32> {
        let slots = inventory.slots.iter().filter_map(|slot| match slot {
            Slot::Stack(stack) => Some(stack),
            _ => None,
        });
        // The result is not held until it is taken.
        let result = &inventory.slots[GRIDS[ANVIL].result];
        let slots =
            slots.filter(|&stack| !matches!(result, Slot::Stack(r) if std::ptr::eq(r, stack)));
        let mut all = BTreeMap::new();
        for stack in slots
            .chain(&inventory.cursor)
            .chain(&inventory.thrown)
            .chain(dropped)
        {
            let item = stack.kind.item.name();
            *all.entry(format!("{item} {:?}", stack.kind.raw.get("components")))
                .or_insert(0) += stack.count;
        }
        all
    }

    fn total(all: &BTreeMap<String, i32>, item: &str) -> i32 {
        let of = all
            .iter()
            .filter(|(key, _)| key.split(' ').next() == Some(item));
        of.map(|(_, count)| count).sum()
    }

    fn with(item: blazerod_data::Item, components: &[(&str, Tag)]) -> Stack {
        let mut all = Compound::new();
        for (name, value) in components {
            all.insert(*name, value.clone());
        }
        crate::crafting::stack(item, 1, Some(&Tag::Compound(all)))
    }

    /// A stack written `item count damage name=level,... cost:N name:X`, all but the first two
    /// optional.
    fn parsed(text: &str) -> Stack {
        let mut words = text.split(' ');
        let item = format!("minecraft:{}", words.next().unwrap());
        let count: i32 = words.next().unwrap().parse().unwrap();
        let mut components = Compound::new();
        for word in words {
            if let Some(cost) = word.strip_prefix("cost:") {
                components.insert("minecraft:repair_cost", Tag::Int(cost.parse().unwrap()));
            } else if let Some(name) = word.strip_prefix("name:") {
                components.insert("minecraft:custom_name", Tag::String(name.into()));
            } else if word.contains('=') {
                let mut levels = Compound::new();
                for one in word.split(',') {
                    let (name, level) = one.split_once('=').unwrap();
                    let name = format!("minecraft:{name}");
                    levels.insert(name.as_str(), Tag::Int(level.parse().unwrap()));
                }
                let component = if item == "minecraft:enchanted_book" {
                    "minecraft:stored_enchantments"
                } else {
                    "minecraft:enchantments"
                };
                components.insert(component, Tag::Compound(levels));
            } else {
                components.insert("minecraft:damage", Tag::Int(word.parse().unwrap()));
            }
        }
        let item = blazerod_data::Item::from_name(&item).unwrap();
        crate::crafting::stack(item, count, Some(&Tag::Compound(components)))
    }

    /// The same text for a result.
    fn written(stack: &Stack) -> String {
        let name = stack.kind.item.name().strip_prefix("minecraft:").unwrap();
        let mut text = format!("{name} {}", stack.count);
        if let Some((damage, _)) = stack.durability()
            && damage > 0
        {
            text += &format!(" {damage}");
        }
        for component in ["enchantments", "stored_enchantments"] {
            let mut all: Vec<String> = levels(stack, component)
                .iter()
                .map(|(name, level)| {
                    format!("{}={level}", name.strip_prefix("minecraft:").unwrap())
                })
                .collect();
            if !all.is_empty() {
                all.sort_unstable();
                text += &format!(" {}", all.join(","));
            }
        }
        let cost = prior_work(stack);
        if cost != 0 {
            text += &format!(" cost:{cost}");
        }
        if let Some(name) = stack.component("custom_name") {
            text += &format!(" name:{}", component_text(name));
        }
        text
    }

    /// `createResult` of vanilla's `AnvilMenu`, run on inputs of ours: the two stacks, the
    /// typed name or `*` for none, whether creative; then the result and the price, and for a
    /// result the material used and whether only the name changes.
    #[test]
    fn every_result_is_what_vanillas_class_computes() {
        let mut wrong = Vec::new();
        let cases = include_str!("anvil_vectors.txt").lines();
        for case in cases.clone() {
            let fields: Vec<&str> = case.split('|').collect();
            let input = parsed(fields[0]);
            let addition = (fields[1] != "-").then(|| parsed(fields[1]));
            let name = (fields[2] != "*").then_some(fields[2]);
            let infinite = fields[3] == "true";
            let made = labour(&input, addition.as_ref(), infinite)
                .map_or_else(Forged::default, |labour| priced(&labour, name, infinite));
            let mut got = made.result.as_ref().map_or_else(|| "-".to_owned(), written);
            got += &format!("|{}", made.cost);
            if made.result.is_some() {
                got += &format!("|{}|{}", made.material, made.renaming);
            }
            if got != fields[4..].join("|") {
                wrong.push(format!("{case} -> {got}"));
            }
        }
        assert!(cases.count() >= 700);
        assert!(
            wrong.is_empty(),
            "{}: {:#?}",
            wrong.len(),
            &wrong[..wrong.len().min(12)]
        );
    }

    fn compound(field: &str, value: &str) -> Tag {
        let mut all = Compound::new();
        all.insert(field, Tag::String(value.into()));
        Tag::Compound(all)
    }

    /// The name compared with the typed one, which the client writes in the field.
    #[test]
    fn a_stack_is_named_as_the_client_names_it() {
        let item =
            |name: &str| blazerod_data::Item::from_name(&format!("minecraft:{name}")).unwrap();
        let string = |text: &str| Tag::String(text.into());
        let cases = [
            ("stone", vec![], "Stone"),
            ("stone", vec![("minecraft:item_name", string("Own"))], "Own"),
            (
                "stone",
                vec![("minecraft:custom_name", string("Given"))],
                "Given",
            ),
            (
                "written_book",
                vec![("minecraft:written_book_content", compound("title", "Title"))],
                "Title",
            ),
            (
                "written_book",
                vec![("minecraft:written_book_content", compound("title", " "))],
                "Written Book",
            ),
            (
                "potion",
                vec![(
                    "minecraft:potion_contents",
                    compound("potion", "minecraft:long_swiftness"),
                )],
                "Potion of Swiftness",
            ),
            (
                "splash_potion",
                vec![(
                    "minecraft:potion_contents",
                    string("minecraft:strong_healing"),
                )],
                "Splash Potion of Healing",
            ),
            (
                "shield",
                vec![("minecraft:base_color", string("red"))],
                "Red Shield",
            ),
            (
                "compass",
                vec![("minecraft:lodestone_tracker", compound("target", ""))],
                "Lodestone Compass",
            ),
            (
                "player_head",
                vec![("minecraft:profile", string("BuseThai"))],
                "BuseThai's Head",
            ),
            (
                "player_head",
                vec![("minecraft:profile", compound("name", "BuseThai"))],
                "BuseThai's Head",
            ),
        ];
        for (name, components, shown) in cases {
            assert_eq!(hover_name(&with(item(name), &components)), shown, "{name}");
        }
    }

    #[test]
    fn the_stack_says_what_repairs_it_and_whether_it_holds_enchantments() {
        let item =
            |name: &str| blazerod_data::Item::from_name(&format!("minecraft:{name}")).unwrap();
        let pickaxe = with(item("iron_pickaxe"), &[]);
        let ingot = with(item("iron_ingot"), &[]);
        let stone = with(item("stone"), &[]);
        assert!(repairs(&pickaxe, &ingot) && !repairs(&pickaxe, &stone));
        assert!(!repairs(&stone, &ingot));
        let listed = Tag::List(vec![Tag::String("minecraft:stone".into())]);
        for items in [Tag::String("minecraft:stone".into()), listed] {
            let mut own = Compound::new();
            own.insert("items", items);
            let own = with(
                item("iron_pickaxe"),
                &[("minecraft:repairable", Tag::Compound(own))],
            );
            assert!(repairs(&own, &stone) && !repairs(&own, &ingot));
        }
        let none = Tag::Compound(Compound::new());
        let removed = with(
            item("iron_pickaxe"),
            &[("!minecraft:repairable", none.clone())],
        );
        assert!(!repairs(&removed, &ingot));
        assert!(holds(&pickaxe, "enchantments") && !holds(&pickaxe, "stored_enchantments"));
        let removed = with(item("iron_pickaxe"), &[("!minecraft:enchantments", none)]);
        assert!(!holds(&removed, "enchantments"));
        assert!(labour(&removed, None, false).is_none());
        let plain = labour(&pickaxe, None, false).unwrap();
        assert_eq!(priced(&plain, Some("a"), false).cost, 1);
    }

    /// Only infinity names the set which keeps it from mending: it excludes both ways.
    #[test]
    fn an_exclusion_holds_whichever_of_the_two_names_it() {
        for (held, given) in [("infinity", "mending"), ("mending", "infinity")] {
            let bow = parsed(&format!("bow 1 {held}=1"));
            let book = parsed(&format!("enchanted_book 1 {given}=1"));
            assert!(labour(&bow, Some(&book), false).is_none(), "{held} {given}");
        }
    }

    #[test]
    fn a_repair_leaves_an_item_wearing_out_by_its_own_components() {
        let stick = |damage| {
            with(
                blazerod_data::Item::STICK,
                &[
                    ("minecraft:max_damage", Tag::Int(100)),
                    ("minecraft:damage", Tag::Int(damage)),
                ],
            )
        };
        let made = labour(&stick(20), Some(&stick(0)), false).unwrap();
        assert_eq!(made.stack.durability(), Some((0, 100)));
        // An item which wears out by itself needs no component at 0.
        let pickaxe = parsed("iron_pickaxe 1 20");
        let made = labour(&pickaxe, Some(&parsed("iron_pickaxe 1")), false).unwrap();
        assert_eq!(made.stack.patch("damage"), None);
    }

    /// Weighing two inputs costs both, result or none.
    #[test]
    fn new_inputs_count_what_both_weigh() {
        let mut inventory = Inventory::read(&Compound::new());
        inventory.open_bench(0, Bench::Anvil(Anvil::default()));
        let cells = GRIDS[ANVIL].cells.clone();
        let inputs = [parsed("stone 1"), parsed("dirt 1")];
        let weights: usize = inputs.iter().map(|stack| stack.kind.weight).sum();
        for (slot, input) in cells.zip(inputs) {
            inventory.set(slot, Some(input));
        }
        let before = inventory.built;
        inventory.refresh_anvil();
        assert_eq!(inventory.built, before + weights);
    }

    /// A name costs what the name does: the labour is that of the inputs.
    #[test]
    fn a_rename_keeps_what_the_inputs_give() {
        let mut inventory = Inventory::read(&Compound::new());
        inventory.open_bench(0, Bench::Anvil(Anvil::default()));
        let cells = GRIDS[ANVIL].cells.clone();
        inventory.set(cells.start, Some(parsed("diamond_sword 1 sharpness=1")));
        inventory.set(
            cells.start + 1,
            Some(parsed("enchanted_book 1 smite=1,looting=1")),
        );
        inventory.refresh_anvil();
        let labour = |inventory: &Inventory| inventory.kept.as_ref().unwrap().labour.clone();
        let first = labour(&inventory).unwrap();
        assert!(inventory.rename("a") && inventory.rename("b"));
        assert!(Arc::ptr_eq(&first, &labour(&inventory).unwrap()));
        // Another input, another labour.
        inventory.set(cells.start + 1, Some(parsed("enchanted_book 1 looting=2")));
        inventory.refresh_anvil();
        assert!(!Arc::ptr_eq(&first, &labour(&inventory).unwrap()));
    }

    /// Random clicks, names and levels: nothing changes unless a result is taken and paid for,
    /// and no taking makes an item.
    #[test]
    fn no_click_makes_or_loses_an_item() {
        let stacks = [
            ("iron_pickaxe", 1, 200),
            ("iron_pickaxe", 1, 100),
            ("iron_ingot", 7, 0),
            ("stone", 64, 0),
            ("stone", 40, 0),
            ("diamond", 3, 0),
        ];
        let mut list = Vec::new();
        for (slot, (item, count, damage)) in (0i8..).zip(stacks) {
            let mut entry = Compound::new();
            entry.insert("Slot", Tag::Byte(slot));
            entry.insert(
                "id",
                Tag::String(format!("minecraft:{item}").as_str().into()),
            );
            entry.insert("count", Tag::Int(count));
            if damage > 0 {
                let mut components = Compound::new();
                components.insert("minecraft:damage", Tag::Int(damage));
                entry.insert("components", Tag::Compound(components));
            }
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
        let mut taken = 0;
        for seed in 1..60u64 {
            let mut state = seed;
            let mut next = |bound: u64| {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                (state >> 33) % bound
            };
            let mut inventory = Inventory::read(&file);
            inventory.open_bench(0, Bench::Anvil(Anvil::default()));
            for _ in 0..600 {
                let level = next(8) as i32;
                inventory.seat_at_anvil(level, false);
                if next(10) == 0 {
                    inventory.rename(["", "a", "b"][next(3) as usize]);
                }
                // The inputs and the result come up as often as the rest.
                let slot = if next(2) == 0 {
                    next(3)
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
                // The window is closed and opened again now and then.
                if next(50) == 0 {
                    let before = held(&inventory, &[]);
                    let left = inventory.put_away(0);
                    assert_eq!(held(&inventory, &left), before, "close");
                    inventory.open_bench(0, Bench::Anvil(Anvil::default()));
                }
                let before = held(&inventory, &[]);
                let who = Clicker {
                    selected: 0,
                    creative: false,
                    infinite: false,
                };
                let dropped = inventory.click(slot, button, input, who);
                let after = held(&inventory, &dropped);
                inventory.thrown.clear();
                match inventory.take_forged() {
                    None => assert_eq!(after, before, "{slot} {button} {input:?}"),
                    Some(cost) => {
                        taken += 1;
                        assert!(cost > 0 && cost <= level, "{cost} at {level}");
                        for item in ["iron_pickaxe", "iron_ingot", "stone", "diamond"] {
                            let item = format!("minecraft:{item}");
                            assert!(total(&after, &item) <= total(&before, &item), "{item}");
                        }
                    }
                }
            }
        }
        assert!(taken > 50, "{taken} results taken");
    }
}
