//! The grid after a click on a recipe, and that nothing is made or lost by it.

use std::collections::BTreeMap;

use blazerod_data::recipes::{BOOK, book_index};
use blazerod_nbt::{Compound, Tag};

use super::*;
use crate::furnace::FurnaceKind;
use crate::inventory::SLOTS;

/// The first slot of the grid of the inventory and of the table.
const OWN_GRID: usize = 42;
const TABLE_GRID: usize = 47;

fn entry(slot: usize, item: &str, count: i32, components: &[(&str, Tag)]) -> Tag {
    let mut entry = Compound::new();
    entry.insert("Slot", Tag::Byte(slot as i8));
    entry.insert(
        "id",
        Tag::String(format!("minecraft:{item}").as_str().into()),
    );
    entry.insert("count", Tag::Int(count));
    if !components.is_empty() {
        let mut given = Compound::new();
        for (name, value) in components {
            given.insert(*name, value.clone());
        }
        entry.insert("components", Tag::Compound(given));
    }
    Tag::Compound(entry)
}

fn read(entries: Vec<Tag>) -> Inventory {
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(entries));
    Inventory::read(&file)
}

fn inventory(stacks: &[(usize, &str, i32)]) -> Inventory {
    let entries = stacks
        .iter()
        .map(|&(slot, item, count)| entry(slot, item, count, &[]));
    read(entries.collect())
}

fn table(stacks: &[(usize, &str, i32)]) -> Inventory {
    let mut inventory = inventory(stacks);
    inventory.open_bench(0, Bench::Table);
    inventory
}

fn who(creative: bool) -> Clicker {
    Clicker {
        selected: 0,
        creative,
        infinite: creative,
    }
}

fn recipe(name: &str) -> &'static BookRecipe {
    let index = book_index(&format!("minecraft:{name}")).unwrap();
    &BOOK[usize::from(index)]
}

fn place(inventory: &mut Inventory, name: &str, most: bool) -> Placed {
    inventory.place_recipe(recipe(name), most, who(false))
}

fn at(inventory: &Inventory, slot: usize) -> Option<(&'static str, i32)> {
    match &inventory.slots[slot] {
        Slot::Stack(stack) => Some((
            stack.kind.item.name().trim_start_matches("minecraft:"),
            stack.count,
        )),
        _ => None,
    }
}

/// The cells of a grid which hold something, counted from its first.
fn cells(inventory: &Inventory, first: usize, size: usize) -> Vec<(usize, &'static str, i32)> {
    let held = |cell| at(inventory, first + cell).map(|(item, count)| (cell, item, count));
    (0..size).filter_map(held).collect()
}

/// Every item there is, wherever it is, but for the result of a grid which is only shown.
fn everything(inventory: &Inventory) -> BTreeMap<&'static str, i32> {
    let mut all = BTreeMap::new();
    let shown = [SLOTS, SLOTS + 5];
    let slots = inventory.slots.iter().enumerate();
    let kept = slots.filter(|(slot, _)| !shown.contains(slot));
    let held = kept.filter_map(|(_, slot)| match slot {
        Slot::Stack(stack) => Some(stack),
        _ => None,
    });
    for stack in held.chain(&inventory.thrown) {
        *all.entry(stack.kind.item.name()).or_default() += stack.count;
    }
    all
}

#[test]
fn a_click_lays_one_set_and_the_next_one_more() {
    let mut inventory = inventory(&[(9, "oak_log", 3)]);
    assert_eq!(place(&mut inventory, "oak_planks", false), Placed::Filled);
    assert_eq!(cells(&inventory, OWN_GRID, 4), [(0, "oak_log", 1)]);
    assert_eq!(at(&inventory, 9), Some(("oak_log", 2)));
    assert_eq!(at(&inventory, SLOTS), Some(("oak_planks", 4)));
    for count in [2, 3] {
        assert_eq!(place(&mut inventory, "oak_planks", false), Placed::Filled);
        assert_eq!(cells(&inventory, OWN_GRID, 4), [(0, "oak_log", count)]);
    }
    // All of it lies there.
    assert_eq!(place(&mut inventory, "oak_planks", false), Placed::Nothing);
    assert_eq!(cells(&inventory, OWN_GRID, 4), [(0, "oak_log", 3)]);
}

#[test]
fn shift_lays_as_many_as_can_be_made() {
    let mut inventory = inventory(&[(9, "oak_planks", 5), (30, "oak_planks", 4)]);
    assert_eq!(
        place(&mut inventory, "crafting_table", true),
        Placed::Filled
    );
    let two = |cell| (cell, "oak_planks", 2);
    assert_eq!(
        cells(&inventory, OWN_GRID, 4),
        [two(0), two(1), two(2), two(3)]
    );
    assert_eq!(everything(&inventory)["minecraft:oak_planks"], 9);
}

/// `PlaceRecipeHelper`: less than half as wide or high, it is centred.
#[test]
fn a_pattern_goes_where_vanilla_puts_it() {
    let filled = |stacks: &[(usize, &str, i32)], name| {
        let mut inventory = table(stacks);
        assert_eq!(place(&mut inventory, name, false), Placed::Filled);
        let cells = cells(&inventory, TABLE_GRID, 9);
        cells.iter().map(|cell| cell.0).collect::<Vec<_>>()
    };
    // One wide: the middle column. One high: the middle row.
    assert_eq!(filled(&[(0, "oak_planks", 2)], "stick"), [1, 4]);
    assert_eq!(filled(&[(0, "oak_planks", 3)], "oak_slab"), [3, 4, 5]);
    assert_eq!(
        filled(&[(0, "oak_planks", 6)], "oak_door"),
        [0, 1, 3, 4, 6, 7]
    );
    let stairs = filled(&[(0, "oak_planks", 6)], "oak_stairs");
    assert_eq!(stairs, [0, 3, 4, 6, 7, 8]);
    let mut own = inventory(&[(0, "oak_planks", 2)]);
    assert_eq!(place(&mut own, "stick", false), Placed::Filled);
    let at: Vec<usize> = cells(&own, OWN_GRID, 4).iter().map(|c| c.0).collect();
    assert_eq!(at, [0, 2]);
}

#[test]
fn what_lay_in_the_grid_goes_back_even_when_things_are_missing() {
    let mut inventory = inventory(&[(9, "dirt", 7), (10, "oak_log", 1)]);
    inventory.slots.swap(9, OWN_GRID + 3);
    assert_eq!(place(&mut inventory, "stick", false), Placed::Missing);
    assert_eq!(cells(&inventory, OWN_GRID, 4), []);
    assert_eq!(at(&inventory, 0), Some(("dirt", 7)));
    assert_eq!(at(&inventory, 10), Some(("oak_log", 1)));
}

#[test]
fn a_grid_which_cannot_be_emptied_stays_in_survival_and_drops_in_creative() {
    let full: Vec<(usize, &str, i32)> = (0..36).map(|slot| (slot, "oak_log", 64)).collect();
    let mut inventory = inventory(&full);
    let dirt = Stack::plain(Item::DIRT, 5);
    inventory.slots[OWN_GRID + 1] = Slot::Stack(dirt);
    assert_eq!(place(&mut inventory, "oak_planks", false), Placed::Nothing);
    assert_eq!(cells(&inventory, OWN_GRID, 4), [(1, "dirt", 5)]);
    let placed = inventory.place_recipe(recipe("oak_planks"), false, who(true));
    assert_eq!(placed, Placed::Filled);
    assert_eq!(cells(&inventory, OWN_GRID, 4), [(0, "oak_log", 1)]);
    assert_eq!(inventory.thrown.len(), 1);
    assert_eq!(inventory.thrown[0].count, 5);
}

/// `testClearGrid`: two stacks of one item share a free slot, three of them may not.
#[test]
fn stacks_of_the_grid_share_the_free_slots() {
    let mut stacks: Vec<(usize, &str, i32)> = (0..35).map(|slot| (slot, "oak_log", 64)).collect();
    stacks.push((35, "oak_planks", 1));
    for (dirt, placed) in [([30, 30], Placed::Filled), ([30, 40], Placed::Nothing)] {
        let mut inventory = inventory(&stacks);
        inventory.slots[35] = Slot::Empty;
        for (cell, count) in dirt.into_iter().enumerate() {
            inventory.slots[OWN_GRID + cell] = Slot::Stack(Stack::plain(Item::DIRT, count));
        }
        assert_eq!(
            place(&mut inventory, "oak_planks", false),
            placed,
            "{dirt:?}"
        );
    }
}

#[test]
fn what_is_damaged_enchanted_or_renamed_is_not_taken() {
    let level = Tag::Compound({
        let mut levels = Compound::new();
        levels.insert("minecraft:unbreaking", Tag::Int(1));
        levels
    });
    let marked = [
        ("minecraft:enchantments", level),
        ("minecraft:custom_name", Tag::String("x".into())),
        ("minecraft:damage", Tag::Int(1)),
    ];
    for mark in &marked {
        let rod = entry(9, "fishing_rod", 1, std::slice::from_ref(mark));
        let mut inventory = read(vec![rod, entry(10, "carrot", 1, &[])]);
        let placed = place(&mut inventory, "carrot_on_a_stick", false);
        assert_eq!(placed, Placed::Missing, "{}", mark.0);
    }
    let rod = entry(9, "fishing_rod", 1, &[]);
    let mut unmarked = read(vec![rod, entry(10, "carrot", 1, &[])]);
    let placed = place(&mut unmarked, "carrot_on_a_stick", false);
    assert_eq!(placed, Placed::Filled);
    // An empty list of enchantments marks nothing.
    let none = [("minecraft:enchantments", Tag::Compound(Compound::new()))];
    let mut inventory = read(vec![entry(9, "oak_planks", 2, &none)]);
    assert_eq!(place(&mut inventory, "stick", false), Placed::Filled);
}

/// An ingredient which takes several items gives way to one which takes only one of them.
#[test]
fn each_ingredient_gets_an_item_if_any_choice_gives_one() {
    let either: &[u16] = &[1, 2];
    let first: &[u16] = &[1];
    let stock = [(1, 1), (2, 1)];
    assert_eq!(pick(&stock, &[either, first], 1), Some(vec![2, 1]));
    assert_eq!(pick(&stock, &[either, first], 2), None);
    assert_eq!(pick(&stock, &[either, either, either], 1), None);
    assert_eq!(biggest(&[(1, 9), (2, 4)], &[either, either, either]), 4);
    assert_eq!(biggest(&[(1, 7)], &[first, first]), 3);
    assert_eq!(biggest(&[(1, 1)], &[first, first]), 0);
}

#[test]
fn no_more_is_laid_than_the_item_stacks_to() {
    let mut inventory = table(&[
        (9, "ender_pearl", 16),
        (10, "ender_pearl", 16),
        (11, "blaze_powder", 40),
    ]);
    assert_eq!(place(&mut inventory, "ender_eye", true), Placed::Filled);
    let laid = cells(&inventory, TABLE_GRID, 9);
    assert_eq!(laid, [(0, "ender_pearl", 16), (1, "blaze_powder", 16)]);
}

#[test]
fn a_recipe_too_large_or_for_another_window_does_nothing() {
    let planks = [(9, "oak_planks", 64), (10, "raw_iron", 4)];
    for name in ["oak_door", "iron_ingot_from_smelting_raw_iron"] {
        let mut inventory = inventory(&planks);
        let before = inventory.clone();
        assert_eq!(
            place(&mut inventory, name, false),
            Placed::Nothing,
            "{name}"
        );
        assert_eq!(inventory, before);
    }
}

fn furnace(stacks: &[(usize, &str, i32)], held: [Slot; 3]) -> Inventory {
    let mut inventory = inventory(stacks);
    inventory.furnace = Some(FurnaceKind::Furnace);
    inventory.show_container(&mut held.to_vec());
    inventory
}

#[test]
fn a_furnace_gets_its_input_and_gives_back_the_result_and_not_the_fuel() {
    let stack = |item, count| Slot::Stack(Stack::plain(item, count));
    let held = [
        stack(Item::DIRT, 2),
        stack(Item::COAL, 3),
        stack(Item::IRON_INGOT, 4),
    ];
    let mut inventory = furnace(&[(9, "raw_iron", 5)], held);
    let name = "iron_ingot_from_smelting_raw_iron";
    assert_eq!(place(&mut inventory, name, true), Placed::Filled);
    let inside = cells(&inventory, ALL, 3);
    assert_eq!(inside, [(0, "raw_iron", 5), (1, "coal", 3)]);
    let all = everything(&inventory);
    assert_eq!(all["minecraft:dirt"], 2);
    assert_eq!(all["minecraft:iron_ingot"], 4);
    // A crafting recipe is not for it.
    assert_eq!(place(&mut inventory, "stick", false), Placed::Nothing);
}

/// Clicks by the thousand on any recipe in any window: every item stays somewhere.
#[test]
fn a_thousand_clicks_on_recipes_make_and_lose_nothing() {
    let items = [
        "oak_planks",
        "spruce_planks",
        "oak_log",
        "stick",
        "coal",
        "cobblestone",
        "iron_ingot",
        "raw_iron",
    ];
    let names = [
        "oak_planks",
        "stick",
        "crafting_table",
        "torch",
        "furnace",
        "iron_pickaxe",
        "oak_door",
        "iron_ingot_from_smelting_raw_iron",
    ];
    let mut seed = 12_345_u64;
    let mut draw = move |bound: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        ((seed >> 33) % bound) as usize
    };
    let mut filled = 0;
    for round in 0..300 {
        let stacks: Vec<(usize, &str, i32)> = (0..36)
            .filter(|_| draw(3) > 0)
            .collect::<Vec<_>>()
            .into_iter()
            .map(|slot| (slot, items[draw(8)], 1 + draw(64) as i32))
            .collect();
        let mut inventory = match round % 3 {
            0 => inventory(&stacks),
            1 => table(&stacks),
            _ => furnace(&stacks, Default::default()),
        };
        let before = everything(&inventory);
        for _ in 0..10 {
            let name = names[draw(8)];
            let creative = draw(2) == 0;
            let placed = inventory.place_recipe(recipe(name), draw(2) == 0, who(creative));
            filled += usize::from(placed == Placed::Filled);
            assert_eq!(everything(&inventory), before, "round {round}, {name}");
        }
    }
    assert!(filled > 500, "{filled}");
}

/// A full inventory and a grid which holds more than a stack: in creative what does not fit is
/// thrown, and nothing is lost.
#[test]
fn a_stack_larger_than_fits_is_thrown_and_not_lost() {
    let mut inventory = inventory(&[(9, "oak_log", 2)]);
    inventory.slots[OWN_GRID + 1] = Slot::Stack(Stack::plain(Item::DIRT, 99));
    for (slot, held) in inventory.slots.iter_mut().enumerate().take(36).skip(1) {
        if slot != 9 {
            *held = Slot::Stack(Stack::plain(Item::STONE, 64));
        }
    }
    let before = everything(&inventory);
    // One slot is free: it takes 64 of the 99.
    let placed = inventory.place_recipe(recipe("oak_planks"), false, who(true));
    assert_eq!(placed, Placed::Filled);
    assert_eq!(everything(&inventory), before);
    assert_eq!(at(&inventory, 0), Some(("dirt", 64)));
    assert_eq!(inventory.thrown[0].count, 35);
}

/// Stacks whose own `max_stack_size` is below the item's are not piled up past it.
#[test]
fn no_stack_grows_past_its_own_size() {
    let one = [("minecraft:max_stack_size", Tag::Int(1))];
    let planks = (9..15).map(|slot| entry(slot, "oak_planks", 1, &one));
    let mut inventory = read(planks.collect());
    assert_eq!(place(&mut inventory, "stick", true), Placed::Filled);
    let laid = cells(&inventory, OWN_GRID, 4);
    assert_eq!(laid, [(0, "oak_planks", 1), (2, "oak_planks", 1)]);
    assert_eq!(everything(&inventory)["minecraft:oak_planks"], 6);
}
