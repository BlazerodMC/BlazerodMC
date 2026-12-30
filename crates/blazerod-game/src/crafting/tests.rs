use std::collections::BTreeSet;

use blazerod_data::recipes::{CRAFTING, Pattern};
use blazerod_data::{DataComponentType, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::serverbound::ContainerInput;

use super::*;
use crate::inventory::{Clicker, Inventory};

/// A recipe with its stacks built.
#[derive(Debug, PartialEq)]
struct Made {
    recipe: &'static str,
    result: Stack,
    remainders: [Option<Stack>; 9],
}

fn owned(width: usize, slots: &[Slot]) -> Option<Made> {
    craft(width, slots).map(|craft| Made {
        recipe: craft.recipe,
        result: craft.result(),
        remainders: craft.remainders(),
    })
}

fn slot(item: Item) -> Slot {
    Slot::Stack(stack(item, 1, None))
}

fn item(name: &str) -> Item {
    Item::from_name(&format!("minecraft:{name}")).unwrap()
}

/// A stack of `name` with the given components.
fn with(name: &str, components: &[(&str, Tag)]) -> Slot {
    let mut patch = Compound::new();
    for (key, value) in components {
        patch.insert(*key, value.clone());
    }
    Slot::Stack(stack(item(name), 1, Some(&Tag::Compound(patch))))
}

/// A grid of `width` columns, the names row by row, `""` for an empty slot.
fn grid(width: usize, names: &[&str]) -> Option<Made> {
    let slots: Vec<Slot> = names
        .iter()
        .map(|&name| {
            if name.is_empty() {
                Slot::Empty
            } else {
                slot(item(name))
            }
        })
        .collect();
    owned(width, &slots)
}

fn result(made: Option<Made>) -> Option<(&'static str, i32)> {
    made.map(|made| (made.result.kind.item.name(), made.result.count))
}

/// The grids of a recipe: every position and the mirror for a pattern, shifted and reversed
/// positions otherwise. `turn` chooses the item of each ingredient.
fn grids(recipe: &CraftingRecipe, turn: usize) -> Vec<(usize, Vec<Slot>)> {
    let choose = |ingredient: Ingredient| slot(ingredient[turn % ingredient.len()]);
    let spread = |stacks: Vec<Slot>| {
        let mut grids = Vec::new();
        for width in 1..=3 {
            for height in 1..=3 {
                if width * height < stacks.len() {
                    continue;
                }
                for shift in 0..width * height {
                    for reversed in [false, true] {
                        let mut cells = stacks.clone();
                        cells.resize(width * height, Slot::Empty);
                        cells.rotate_left(shift);
                        if reversed {
                            cells.reverse();
                        }
                        grids.push((width, cells));
                    }
                }
            }
        }
        grids
    };
    match recipe.pattern {
        Pattern::Shaped {
            width,
            height,
            cells,
        } => {
            let (w, h) = (usize::from(width), usize::from(height));
            let mut grids = Vec::new();
            for (gw, gh) in (w..=3).flat_map(|gw| (h..=3).map(move |gh| (gw, gh))) {
                for (left, top) in (0..=gw - w).flat_map(|x| (0..=gh - h).map(move |y| (x, y))) {
                    for mirrored in [false, true] {
                        let mut slots = vec![Slot::Empty; gw * gh];
                        for (index, cell) in cells.iter().enumerate() {
                            let (x, y) = (index % w, index / w);
                            let x = if mirrored { w - 1 - x } else { x };
                            if let Some(ingredient) = cell {
                                slots[(top + y) * gw + left + x] = choose(ingredient);
                            }
                        }
                        grids.push((gw, slots));
                    }
                }
            }
            grids
        }
        Pattern::Shapeless(ingredients) => spread(ingredients.iter().map(|i| choose(i)).collect()),
        Pattern::Imbue { source, material } => {
            let mut slots = vec![choose(material); CELLS];
            slots[CELLS / 2] = choose(source);
            vec![(SIDE, slots)]
        }
        Pattern::Transmute {
            input,
            material,
            min,
            max,
            ..
        } => (min..=max)
            .flat_map(|count| {
                let mut stacks = vec![choose(input)];
                stacks.extend((0..count).map(|_| choose(material)));
                spread(stacks)
            })
            .collect(),
    }
}

#[test]
fn every_vanilla_recipe_is_found_from_its_ingredients() {
    let (mut grids_tried, mut refused) = (0, BTreeSet::new());
    for recipe in CRAFTING {
        let choices = match recipe.pattern {
            Pattern::Shaped { cells, .. } => cells.iter().flatten().map(|i| i.len()).max(),
            Pattern::Shapeless(ingredients) => ingredients.iter().map(|i| i.len()).max(),
            Pattern::Imbue { source, material } => Some(source.len().max(material.len())),
            Pattern::Transmute {
                input, material, ..
            } => Some(input.len().max(material.len())),
        };
        for turn in 0..choices.unwrap() {
            for (width, slots) in grids(recipe, turn) {
                grids_tried += 1;
                let made = owned(width, &slots);
                let Some(output) = recipe.output else {
                    assert_eq!(made, None, "{}", recipe.name);
                    refused.insert(recipe.name);
                    continue;
                };
                // Dyeing an item the color it already has gives nothing.
                let same = matches!(recipe.pattern, Pattern::Transmute { input, .. }
                    if output.count == 1 && output.item == Some(input[turn % input.len()]));
                if same && !matches!(recipe.pattern, Pattern::Transmute { max: 8, .. }) {
                    assert_eq!(made, None, "{}", recipe.name);
                    continue;
                }
                let made = made.unwrap_or_else(|| panic!("{}: nothing", recipe.name));
                assert_eq!(made.recipe, recipe.name);
                if let Some(wanted) = output.item {
                    assert_eq!(made.result.kind.item, wanted, "{}", recipe.name);
                    if !matches!(recipe.pattern, Pattern::Transmute { .. }) {
                        assert_eq!(
                            made.result.count,
                            i32::from(output.count),
                            "{}",
                            recipe.name
                        );
                    }
                }
            }
        }
    }
    let shaped = CRAFTING
        .iter()
        .filter(|r| matches!(r.pattern, Pattern::Shaped { .. }));
    assert_eq!((CRAFTING.len(), shaped.count()), (1257, 848));
    assert_eq!(refused.len(), 17);
    assert!(
        refused
            .iter()
            .all(|name| name.contains("suspicious_stew_from_"))
    );
    assert!(grids_tried > 50_000, "{grids_tried}");
}

#[test]
fn a_shape_is_trimmed_mirrored_and_keeps_its_holes() {
    let planks = "oak_planks";
    assert_eq!(
        result(grid(2, &[planks, "", planks, ""])),
        Some(("minecraft:stick", 4))
    );
    let axe = [planks, planks, "", planks, "stick", "", "", "stick", ""];
    let mirrored = [planks, planks, "", "stick", planks, "", "stick", "", ""];
    for cells in [axe, mirrored] {
        assert_eq!(result(grid(3, &cells)), Some(("minecraft:wooden_axe", 1)));
    }
    // Flipped upside down, or a hole filled: nothing.
    let upside_down = ["", "stick", "", planks, "stick", "", planks, planks, ""];
    assert_eq!(grid(3, &upside_down), None);
    let filled = [planks, planks, planks, planks, "stick", "", "", "stick", ""];
    assert_eq!(grid(3, &filled), None);
}

#[test]
fn shapeless_gives_each_ingredient_its_own_stack() {
    // `mushroom_stew`: a bowl and both mushrooms, one does not stand in for the other.
    let stew = ["bowl", "red_mushroom", "brown_mushroom", ""];
    assert_eq!(result(grid(2, &stew)), Some(("minecraft:mushroom_stew", 1)));
    let red = ["bowl", "red_mushroom", "red_mushroom", ""];
    assert_eq!(result(grid(2, &red)), Some(("minecraft:mushroom_stew", 1)));
    assert_eq!(grid(2, &["bowl", "bowl", "red_mushroom", ""]), None);
    assert_eq!(grid(2, &["bowl", "red_mushroom", "", ""]), None);
    let extra = ["bowl", "red_mushroom", "brown_mushroom", "dirt"];
    assert_eq!(grid(2, &extra), None);
    // Two mushrooms of the same tag and the flower match, with no result written.
    let suspicious = ["bowl", "red_mushroom", "red_mushroom", "poppy"];
    assert_eq!(grid(2, &suspicious), None);
}

#[test]
fn overlapping_ingredients_are_reassigned() {
    // Ingredients are sorted by ID: the bowl before the stick.
    let (a, b): (Ingredient, Ingredient) = (&[Item::BOWL, Item::STICK], &[Item::BOWL]);
    let slots = [slot(Item::BOWL), slot(Item::STICK)];
    let grid = Grid::new(2, &slots).unwrap();
    // The first ingredient first takes the bowl, which only the second one accepts.
    assert!(grid.shapeless(&[a, b]));
    assert!(!grid.shapeless(&[b, b]));
}

#[test]
fn damaged_and_named_stacks_are_ingredients_like_others() {
    let marked = with(
        "oak_planks",
        &[
            ("minecraft:damage", Tag::Int(3)),
            ("minecraft:custom_name", Tag::String("x".into())),
        ],
    );
    let made = owned(1, &[marked.clone(), marked]).unwrap();
    assert_eq!(made.result, stack(Item::STICK, 4, None));
}

#[test]
fn a_pot_of_marked_bricks_is_not_given_without_their_components() {
    let brick = slot(item("brick"));
    let named = with(
        "brick",
        &[("minecraft:custom_name", Tag::String("x".into()))],
    );
    let pot = |first: &Slot| {
        let mut slots = vec![Slot::Empty; 9];
        slots[1] = first.clone();
        for place in [3, 5, 7] {
            slots[place] = brick.clone();
        }
        result(owned(3, &slots))
    };
    assert_eq!(pot(&brick), Some(("minecraft:decorated_pot", 1)));
    assert_eq!(pot(&named), None);
}

/// A result placed on an equal stack read from the file is added to it, once adopted.
#[test]
fn a_crafted_stack_joins_an_equal_one_of_the_inventory() {
    let mut saved = Compound::new();
    saved.insert("id", Tag::String("minecraft:stick".into()));
    saved.insert("count", Tag::Int(4));
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(vec![Tag::Compound(saved)]));
    let held = |adopt: bool| {
        let mut inventory = Inventory::read(&file);
        let mut made = grid(1, &["oak_planks", "oak_planks"]).unwrap().result;
        if adopt {
            inventory.adopt(&mut made);
        }
        inventory.cursor = Some(made);
        let who = Clicker {
            selected: 0,
            creative: false,
            infinite: false,
        };
        // The first hotbar slot.
        inventory.click(36, 0, ContainerInput::Pickup, who);
        match &inventory.slots[0] {
            Slot::Stack(stack) => stack.count,
            _ => 0,
        }
    };
    assert_eq!(held(true), 8);
    // Without adoption the two stacks are swapped.
    assert_eq!(held(false), 4);
}

#[test]
fn nothing_comes_out_of_an_empty_unreadable_or_oversized_grid() {
    assert_eq!(owned(3, &vec![Slot::Empty; 9]), None);
    assert_eq!(owned(0, &[]), None);
    assert_eq!(owned(4, &vec![slot(item("oak_log")); 4]), None);
    assert_eq!(owned(3, &vec![slot(item("oak_log")); 4]), None);
    assert_eq!(owned(2, &vec![slot(item("oak_log")); 10]), None);
    // A column of four slots exceeds the height.
    let mut column = vec![Slot::Empty; 4];
    column[0] = slot(item("oak_log"));
    assert_eq!(owned(1, &column), None);
    let log = slot(item("oak_log"));
    let odd = Slot::Unreadable(std::sync::Arc::new(Tag::Int(1)));
    assert!(owned(2, &[log.clone(), Slot::Empty]).is_some());
    assert_eq!(owned(2, &[log, odd]), None);
}

#[test]
fn remainders_stay_in_their_cells() {
    let cake = [
        "milk_bucket",
        "milk_bucket",
        "milk_bucket",
        "sugar",
        "egg",
        "sugar",
        "wheat",
        "wheat",
        "wheat",
    ];
    let made = grid(3, &cake).unwrap();
    let mut left: [Option<Stack>; 9] = Default::default();
    left[..3].fill(Some(stack(Item::BUCKET, 1, None)));
    assert_eq!(made.remainders, left);
    // A single `Kind`, without which the returned buckets would not stack.
    let kind = |place: usize| &made.remainders[place].as_ref().unwrap().kind;
    assert!(std::sync::Arc::ptr_eq(kind(0), kind(2)));
    // In the grid as it is, not in the trimmed rectangle.
    let honey = grid(3, &["", "", "", "", "", "", "", "", "honey_bottle"]).unwrap();
    let bottle = stack(item("glass_bottle"), 1, None);
    assert_eq!(honey.remainders[8], Some(bottle));
    assert_eq!(honey.remainders.iter().flatten().count(), 1);
}

#[test]
fn a_transmutation_keeps_the_components_of_its_input() {
    let name = ("minecraft:custom_name", Tag::String("chest".into()));
    let shulker = with("red_shulker_box", std::slice::from_ref(&name));
    let made = owned(2, &[shulker, slot(item("blue_dye"))]).unwrap();
    assert_eq!(made.result.kind.item, item("blue_shulker_box"));
    let Some(Tag::Compound(kept)) = made.result.kind.raw.get("components") else {
        panic!("components lost");
    };
    assert_eq!(kept.get(name.0), Some(&name.1));
    assert_eq!(made.result.count, 1);
    assert_eq!(grid(2, &["red_shulker_box", "red_dye"]), None);
    assert_eq!(
        grid(2, &["red_shulker_box", "blue_dye", "blue_dye", ""]),
        None
    );
    assert_eq!(grid(2, &["red_shulker_box", "blue_shulker_box"]), None);
    let two = ["red_shulker_box", "white_shulker_box", "blue_dye", ""];
    assert_eq!(grid(2, &two), None);
}

/// The original is consumed when taken: without its components, the map would be lost.
#[test]
fn cloned_maps_keep_the_components_of_the_original() {
    let id = ("minecraft:map_id", Tag::Int(7));
    let map = with("filled_map", std::slice::from_ref(&id));
    let made = owned(2, &[map, slot(item("map"))]).unwrap();
    assert_eq!(made.result.count, 2);
    let Some(Tag::Compound(kept)) = made.result.kind.raw.get("components") else {
        panic!("components lost");
    };
    assert_eq!(kept.get(id.0), Some(&id.1));
}

/// Without material, the input alone is not dyed.
#[test]
fn a_transmutation_needs_its_material() {
    for alone in ["red_shulker_box", "white_bundle", "filled_map"] {
        assert_eq!(grid(1, &[alone]), None, "{alone}");
    }
}

#[test]
fn map_cloning_counts_the_blank_maps_within_the_stack_size() {
    let mut names = vec!["filled_map"];
    names.resize(9, "map");
    assert_eq!(result(grid(3, &names)), Some(("minecraft:filled_map", 9)));
    let pair = |components: &[(&str, Tag)]| {
        let map = with("filled_map", components);
        result(owned(2, &[map, slot(item("map"))]))
    };
    let size = |size| vec![(DataComponentType::MAX_STACK_SIZE.name(), Tag::Int(size))];
    assert_eq!(pair(&[]), Some(("minecraft:filled_map", 2)));
    assert_eq!(pair(&size(2)), Some(("minecraft:filled_map", 2)));
    assert_eq!(pair(&size(1)), None);
    let removed = [("!minecraft:max_stack_size", Tag::Compound(Compound::new()))];
    assert_eq!(pair(&removed), None);
    // Two empty maps would make three copies, beyond a stack of two.
    let limited = with("filled_map", &size(2));
    let blank = slot(item("map"));
    let trio = [limited, blank.clone(), blank, Slot::Empty];
    assert_eq!(owned(2, &trio), None);
}

/// The longest lookup, to run with `--release -- --ignored --nocapture`.
#[test]
#[ignore = "measurement"]
fn worst_search_time() {
    let mut worst = (std::time::Duration::ZERO, "");
    let mut time = |name: &'static str, width: usize, slots: &[Slot]| {
        // The best of 20 batches: a busy machine only makes it longer.
        let batch = || {
            let start = std::time::Instant::now();
            for _ in 0..50 {
                std::hint::black_box(craft(width, std::hint::black_box(slots)));
            }
            start.elapsed() / 50
        };
        let one = (0..20).map(|_| batch()).min().unwrap_or_default();
        if one > worst.0 {
            worst = (one, name);
        }
    };
    for recipe in CRAFTING {
        let all = grids(recipe, 0);
        let (width, slots) = &all[0];
        time(recipe.name, *width, slots);
        // The same, off by one slot: the whole table is scanned.
        let mut wrong = slots.clone();
        if let Some(last) = wrong.iter_mut().rfind(|slot| **slot != Slot::Empty) {
            *last = slot(item("barrier"));
        }
        time(recipe.name, *width, &wrong);
    }
    for name in [
        "oak_planks",
        "stick",
        "white_wool",
        "cobblestone",
        "barrier",
    ] {
        time(name, 3, &vec![slot(item(name)); 9]);
    }
    println!("slowest search: {:?} ({})", worst.0, worst.1);
}

/// Eight arrows around a lingering potion, and nothing but its potion passes to them.
#[test]
fn arrows_around_a_lingering_potion_take_its_potion() {
    let potion = Tag::String("minecraft:poison".into());
    let named = Tag::String("mine".into());
    let held = with(
        "lingering_potion",
        &[
            ("minecraft:potion_contents", potion.clone()),
            ("minecraft:custom_name", named),
        ],
    );
    let mut cells = vec![slot(item("arrow")); 9];
    cells[4] = held.clone();
    let made = owned(3, &cells).expect("tipped arrows");
    assert_eq!(
        (made.result.kind.item, made.result.count),
        (Item::TIPPED_ARROW, 8)
    );
    assert_eq!(made.result.patch("potion_contents"), Some(Some(&potion)));
    assert_eq!(made.result.patch("custom_name"), None);
    assert!(made.remainders.iter().all(Option::is_none));
    // A potion with nothing written gives arrows with nothing written.
    cells[4] = slot(item("lingering_potion"));
    let plain = owned(3, &cells).expect("tipped arrows");
    assert!(!plain.result.has_patch());

    // The potion elsewhere, another potion, one arrow short, another arrow: nothing.
    for (at, what) in [
        (4, slot(item("splash_potion"))),
        (4, slot(item("arrow"))),
        (0, Slot::Empty),
        (8, slot(item("spectral_arrow"))),
        (1, held.clone()),
    ] {
        let mut cells = vec![slot(item("arrow")); 9];
        cells[4] = held.clone();
        cells[at] = what;
        assert_eq!(owned(3, &cells), None, "{at}");
    }
    let mut aside = vec![slot(item("arrow")); 9];
    aside[0] = held;
    assert_eq!(owned(3, &aside), None);
}
