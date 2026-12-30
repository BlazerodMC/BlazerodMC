//! The window of an anvil (`AnvilMenu`): the item, what is added to it, the result, the storage
//! and the hotbar. The result repairs the item, gathers the enchantments of both or renames it,
//! for a price in levels which grows with each use.

use std::sync::Arc;

use blazerod_data::synced::{ENCHANTMENT, TAGS};
use blazerod_nbt::{Compound, Tag};
use blazerod_text::Text;

use super::crafting::{ANVIL, GRIDS};
use super::grindstone::{crafting_component, levels, wear, with_levels};
use super::{Bench, Inventory, MENU_SLOTS, Slot, Stack};
use crate::enchantment::definition;
use crate::game::wear::item_in;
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
fn hover_name(stack: &Stack) -> String {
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
        "minecraft:player_head" => {
            let owner = text(stack.component("profile"), "name");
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

/// Whether `set`, a tag, a name or a list of names of enchantments, holds `name`.
fn lists(set: &Tag, name: &str) -> bool {
    match set {
        Tag::List(all) => all.iter().any(|one| lists(one, name)),
        Tag::String(set) => {
            let set = set.to_string_lossy();
            let Some(tag) = set.strip_prefix('#') else {
                return set == name;
            };
            let of = TAGS
                .iter()
                .find(|t| t.registry == ENCHANTMENT.registry.name);
            let ids = of.and_then(|t| t.tags.iter().find(|t| t.0 == tag));
            let id = ENCHANTMENT.registry.id(name);
            ids.is_some_and(|t| id.is_some_and(|id| t.1.contains(&id)))
        }
        _ => false,
    }
}

/// `Enchantment.areCompatible`, for two different enchantments.
fn compatible(name: &str, definition: &Compound, other: &str) -> bool {
    let excludes = |of: &Compound, name: &str| {
        let set = of.get("exclusive_set");
        set.is_some_and(|set| lists(set, name))
    };
    !excludes(definition, other)
        && !self::definition(other).is_some_and(|other| excludes(&other, name))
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

/// What the menu shows for its inputs.
#[derive(Debug, Default)]
struct Forged {
    result: Option<Stack>,
    cost: i32,
    material: i32,
    renaming: bool,
}

/// `createResult`.
fn forged(input: &Stack, addition: Option<&Stack>, name: Option<&str>, infinite: bool) -> Forged {
    let none = Forged::default();
    if !holds(input, crafting_component(input)) {
        return none;
    }
    let mut result = input.clone();
    let before = levels(input, crafting_component(input));
    let mut enchantments = before.clone();
    enchantments.retain(|(name, _)| ENCHANTMENT.registry.id(name).is_some());
    let known = enchantments.len();
    let mut changed = false;
    let mut price = 0i64;
    let mut material = 0;
    let (damage, max) = wear(input);
    let damageable = input.durability().is_some();
    if let Some(addition) = addition {
        let book = holds(addition, "stored_enchantments");
        if damageable && repairs(input, addition) {
            let mut left = damage;
            while left.min(max / 4) > 0 && material < addition.count {
                left -= left.min(max / 4);
                price += 1;
                material += 1;
            }
            if material == 0 {
                return none;
            }
            result = result.with_component("damage", (left != 0).then_some(Tag::Int(left)));
        } else {
            let same = input.kind.item == addition.kind.item;
            if !book && (!same || !damageable) {
                return none;
            }
            if damageable && !book {
                let (other_damage, other_max) = wear(addition);
                let left = (max - damage)
                    .saturating_add(other_max - other_damage)
                    .saturating_add(max.saturating_mul(12) / 100);
                let repaired = max.saturating_sub(left).max(0);
                if repaired < damage {
                    let repaired_to = (repaired != 0).then_some(Tag::Int(repaired));
                    result = result.with_component("damage", repaired_to);
                    price += 2;
                }
            }
            let (mut fits, mut unfit) = (false, false);
            for (name, level) in levels(addition, crafting_component(addition)) {
                let Some(definition) = definition(&name) else {
                    continue;
                };
                let number = |key| definition.get(key).and_then(codec_int).unwrap_or(0);
                let at = enchantments.iter().position(|(other, _)| *other == name);
                let current = at.map_or(0, |at| enchantments[at].1);
                let level = if current == level {
                    level + 1
                } else {
                    level.max(current)
                };
                let supported = definition.get("supported_items").is_some_and(|set| {
                    let among = |set: &Tag| match set {
                        Tag::String(set) => item_in(&set.to_string_lossy(), input.kind.item),
                        _ => false,
                    };
                    match set {
                        Tag::List(all) => all.iter().any(among),
                        set => among(set),
                    }
                });
                let mut applies =
                    supported || infinite || input.kind.item.name() == "minecraft:enchanted_book";
                for (other, _) in &enchantments {
                    if *other != name && !compatible(&name, &definition, other) {
                        applies = false;
                        price += 1;
                    }
                }
                if !applies {
                    unfit = true;
                    continue;
                }
                fits = true;
                let level = level.min(number("max_level"));
                changed = true;
                match at {
                    Some(at) => enchantments[at].1 = level,
                    None => enchantments.push((name, level)),
                }
                let mut fee = number("anvil_cost");
                if book {
                    fee = (fee / 2).max(1);
                }
                price += i64::from(fee) * i64::from(level);
                if input.count > 1 {
                    price = TOO_EXPENSIVE;
                }
            }
            if unfit && !fits {
                return none;
            }
        }
    }
    let mut naming = 0;
    match name.filter(|name| !blank(name)) {
        Some(name) if name != hover_name(input) => {
            naming = 1;
            result = result.with_component("custom_name", Some(Tag::String(name.into())));
        }
        None if input.component("custom_name").is_some() => {
            naming = 1;
            result = result.with_component("custom_name", None);
        }
        _ => {}
    }
    price += naming;
    if price <= 0 {
        return none;
    }
    let tax = [Some(input), addition].into_iter().flatten();
    let tax: i64 = tax.map(|stack| i64::from(prior_work(stack))).sum();
    let mut cost = (tax + price).min(i64::from(i32::MAX));
    let renaming = naming == price;
    if renaming {
        cost = cost.min(TOO_EXPENSIVE - 1);
    }
    let result = (cost < TOO_EXPENSIVE || infinite).then(|| {
        let mut work = prior_work(&result).max(addition.map_or(0, prior_work));
        // A new name alone is no use of the anvil which counts.
        if !renaming {
            work = work.saturating_mul(2).saturating_add(1);
        }
        if changed || enchantments.len() != known {
            result = with_levels(&result, &enchantments);
        }
        result.with_component("repair_cost", (work != 0).then_some(Tag::Int(work)))
    });
    Forged {
        result: result.map(|result| result.with_count(input.count)),
        cost: cost as i32,
        material,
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
        let name = self.typed_name.clone();
        let Some(&mut Anvil { infinite, .. }) = self.anvil() else {
            return self.set(GRIDS[ANVIL].result, None);
        };
        let [input, addition] =
            [0, 1].map(
                |place| match &self.slots[GRIDS[ANVIL].cells.start + place] {
                    Slot::Stack(stack) => Some(stack),
                    _ => None,
                },
            );
        let mut made = input.map_or_else(Forged::default, |input| {
            forged(input, addition, name.as_deref(), infinite)
        });
        if let Some(input) = input {
            let inputs = [Some(input), addition].into_iter().flatten();
            self.built += inputs.map(|stack| stack.kind.weight).sum::<usize>();
            if let Some(result) = &mut made.result {
                result.kind.charge_as(&Arc::clone(&input.kind));
            }
        }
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
            let made = forged(&input, addition.as_ref(), name, fields[3] == "true");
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
        assert_eq!(forged(&removed, None, Some("a"), false).cost, 0);
        assert_eq!(forged(&pickaxe, None, Some("a"), false).cost, 1);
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
