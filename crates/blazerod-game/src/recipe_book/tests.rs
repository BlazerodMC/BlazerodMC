use blazerod_data::Item;
use blazerod_protocol::{Encode, Reader};

use super::*;

fn index(name: &str) -> u16 {
    book_index(&format!("minecraft:{name}")).unwrap()
}

fn item(name: &str) -> i32 {
    Item::from_name(&format!("minecraft:{name}"))
        .unwrap()
        .id()
        .into()
}

fn bytes(numbers: &[i32]) -> Vec<u8> {
    let mut out = Vec::new();
    for &number in numbers {
        VarInt(number).encode(&mut out).unwrap();
    }
    out
}

fn text(value: &str) -> Vec<u8> {
    let mut out = bytes(&[value.len() as i32]);
    out.extend_from_slice(value.as_bytes());
    out
}

/// The group of an entry: what stands before its category and requirements.
fn group_of(body: &[u8], after: usize) -> i32 {
    Reader::new(&body[after..]).var_int().unwrap()
}

/// The bytes of `oak_planks`, as `ShapelessCraftingRecipeDisplay`, its slot displays and
/// `RecipeDisplayEntry` write them, with the numbers of vanilla's report.
#[test]
fn a_shapeless_recipe_of_a_tag_is_written_as_vanilla_writes_it() {
    let body = BOOK[usize::from(index("oak_planks"))].displays[0];
    // Shapeless, one ingredient: a `tag` display of a named set.
    let mut start = bytes(&[0, 1, 6, 0]);
    start.extend(text("minecraft:oak_logs"));
    // Four planks as an `item_stack`, then the crafting table as an `item`.
    start.extend(bytes(&[5, item("oak_planks"), 4, 0, 0]));
    start.extend(bytes(&[4, item("crafting_table")]));
    assert_eq!(body[..start.len()], start);
    let group = group_of(body, start.len());
    assert!(group > 0, "`planks`");
    // Building blocks, then one requirement.
    let mut end = bytes(&[0, 1, 1, 0]);
    end.extend(text("minecraft:oak_logs"));
    assert_eq!(body[start.len() + bytes(&[group]).len()..], end);
}

#[test]
fn a_smelting_recipe_has_its_time_and_experience() {
    let recipe = &BOOK[usize::from(index("iron_ingot_from_smelting_raw_iron"))];
    let body = recipe.displays[0];
    // A furnace display: the one item as a direct set, any fuel, the result, the furnace.
    let mut start = bytes(&[2, 6, 2, item("raw_iron"), 1]);
    start.extend(bytes(&[
        5,
        item("iron_ingot"),
        1,
        0,
        0,
        4,
        item("furnace"),
        200,
    ]));
    start.extend(0.7_f32.to_be_bytes());
    assert_eq!(body[..start.len()], start);
    let group = group_of(body, start.len());
    // `furnace_misc`, then the ingredient again.
    let end = bytes(&[6, 1, 1, 2, item("raw_iron")]);
    assert_eq!(body[start.len() + bytes(&[group]).len()..], end);
}

/// A trim names its pattern, the second of the registry, and a stew carries its effect.
#[test]
fn a_trim_names_its_pattern_and_a_stew_keeps_its_effect() {
    let trim = index("coast_armor_trim_smithing_template_smithing_trim");
    let body = BOOK[usize::from(trim)].displays[0];
    let mut wanted = bytes(&[8, 6, 0]);
    wanted.extend(text("minecraft:trimmable_armor"));
    wanted.extend(bytes(&[6, 0]));
    wanted.extend(text("minecraft:trim_materials"));
    // `coast` is the second pattern: a holder is one more than its number.
    wanted.extend(bytes(&[2, 4, item("smithing_table")]));
    assert!(body.windows(wanted.len()).any(|at| at == wanted));

    let stew = index("suspicious_stew_from_poppy");
    let body = BOOK[usize::from(stew)].displays[0];
    // One component added, `suspicious_stew_effects` (56): night vision (15) for 100 ticks.
    let wanted = bytes(&[5, item("suspicious_stew"), 1, 1, 0, 56, 1, 15, 100]);
    assert!(body.windows(wanted.len()).any(|at| at == wanted));
}

#[test]
fn a_transmutation_has_a_display_for_each_number_of_materials() {
    let recipe = &BOOK[usize::from(index("map_cloning"))];
    assert_eq!(recipe.displays.len(), 8);
    for (more, body) in recipe.displays.iter().enumerate() {
        // Shapeless, the map to copy and the empty ones.
        assert_eq!(body[..2], [0, more as u8 + 2]);
        // The result counts the map copied and one for each empty one.
        let count = more as i32 + 2;
        let result = bytes(&[5, item("filled_map"), count, 0, 0]);
        assert!(body.windows(result.len()).any(|at| at == result));
    }
}

/// Reads an entry as the client does, to the last byte: what would cut its connection.
fn check(body: &[u8]) {
    fn holders(reader: &mut Reader) {
        match reader.var_int().unwrap() {
            0 => {
                let length = reader.var_int().unwrap();
                let name = reader.take(length as usize).unwrap();
                assert!(name.starts_with(b"minecraft:"));
            }
            n => (1..n).for_each(|_| assert!(reader.var_int().unwrap() > 0)),
        }
    }
    fn slot(reader: &mut Reader) {
        match reader.var_int().unwrap() {
            0 | 1 => {}
            2 => slot(reader),
            3 => {
                slot(reader);
                reader.var_int().unwrap();
            }
            4 => {
                reader.var_int().unwrap();
            }
            5 => {
                let [_, count, added, removed] = [0; 4].map(|_| reader.var_int().unwrap());
                assert!(count > 0 && removed == 0);
                for _ in 0..added {
                    reader.var_int().unwrap();
                    for _ in 0..reader.var_int().unwrap() * 2 {
                        reader.var_int().unwrap();
                    }
                }
            }
            6 => holders(reader),
            7 => (0..2).for_each(|_| slot(reader)),
            8 => {
                (0..2).for_each(|_| slot(reader));
                assert!(reader.var_int().unwrap() > 0);
            }
            10 => (0..reader.var_int().unwrap()).for_each(|_| slot(reader)),
            other => panic!("slot display {other}"),
        }
    }
    let reader = &mut Reader::new(body);
    let slots = |reader: &mut Reader, count: i32| (0..count).for_each(|_| slot(reader));
    match reader.var_int().unwrap() {
        0 => {
            let count = reader.var_int().unwrap();
            slots(reader, count + 2);
        }
        1 => {
            let [width, height, count] = [0; 3].map(|_| reader.var_int().unwrap());
            assert_eq!(width * height, count);
            slots(reader, count + 2);
        }
        2 => {
            slots(reader, 4);
            reader.var_int().unwrap();
            reader.take(4).unwrap();
        }
        3 => slots(reader, 3),
        4 => slots(reader, 5),
        other => panic!("recipe display {other}"),
    }
    reader.var_int().unwrap();
    assert!(reader.var_int().unwrap() < 13, "a category");
    assert_eq!(reader.take(1).unwrap(), [1]);
    for _ in 0..reader.var_int().unwrap() {
        holders(reader);
    }
    assert_eq!(reader.remaining(), 0);
}

#[test]
fn every_entry_reads_to_its_end_and_has_its_own_number() {
    let mut next = 0;
    for (at, recipe) in BOOK.iter().enumerate() {
        assert_eq!(recipe.first_display, next, "{}", recipe.name);
        for body in recipe.displays {
            check(body);
            assert_eq!(displayed(next.into()), Some(at as u16));
            next += 1;
        }
        assert_eq!(book_index(recipe.name), Some(at as u16), "sorted by name");
    }
    assert_eq!(displayed(-1), None);
    assert_eq!(displayed(next.into()), None);
    assert_eq!(displayed(i32::MAX), None);
}

fn flags(entries: &RecipeEntries, recipe: u16) -> u8 {
    let entry = &BOOK[usize::from(recipe)];
    let mut wanted = bytes(&[entry.first_display.into()]);
    wanted.extend_from_slice(entry.displays[0]);
    let at = entries
        .bytes
        .windows(wanted.len())
        .position(|w| w == wanted);
    entries.bytes[at.unwrap() + wanted.len()]
}

#[test]
fn a_recipe_is_learned_once_and_shows_a_toast_unless_it_says_not_to() {
    let mut book = RecipeBook::default();
    let (planks, table) = (index("oak_planks"), index("crafting_table"));
    let entries = book.add([planks, table, planks]);
    assert_eq!(entries.count, 2);
    assert_eq!(flags(&entries, planks), 3, "a toast and a highlight");
    assert_eq!(flags(&entries, table), 2, "no toast");
    assert_eq!(book.add([planks]), RecipeEntries::default());
    assert!(book.knows(planks) && !book.knows(index("stick")));
}

#[test]
fn the_login_says_which_are_still_new_and_without_a_toast() {
    let mut book = RecipeBook::default();
    let (planks, maps) = (index("oak_planks"), index("map_cloning"));
    assert_eq!(book.add([planks, maps]).count, 9);
    let (_, entries) = book.initial();
    assert_eq!(entries.count, 9);
    assert_eq!(flags(&entries, planks), 2);
    // Any of its displays says which recipe was looked at.
    let last = BOOK[usize::from(maps)].first_display + 7;
    book.seen(last.into());
    book.seen(-1);
    let (_, entries) = book.initial();
    assert_eq!(flags(&entries, maps), 0);
    assert_eq!(flags(&entries, planks), 2);
}

#[test]
fn a_recipe_taken_loses_all_its_displays() {
    let mut book = RecipeBook::default();
    let maps = index("map_cloning");
    assert_eq!(book.remove([maps]), []);
    book.add([maps]);
    let first = i32::from(BOOK[usize::from(maps)].first_display);
    let wanted: Vec<VarInt> = (first..first + 8).map(VarInt).collect();
    assert_eq!(book.remove([maps]), wanted);
    assert!(!book.knows(maps));
    assert_eq!(book, RecipeBook::default(), "nothing is left as new");
}

fn compound(entries: &[(&str, Tag)]) -> Tag {
    let mut compound = Compound::new();
    for (name, tag) in entries {
        compound.insert(*name, tag.clone());
    }
    Tag::Compound(compound)
}

fn strings(names: &[&str]) -> Tag {
    Tag::List(names.iter().map(|&n| Tag::String(n.into())).collect())
}

#[test]
fn the_file_of_vanilla_is_read_and_written() {
    let saved = compound(&[
        ("isGuiOpen", Tag::Byte(1)),
        ("isFurnaceFilteringCraftable", Tag::Int(1)),
        ("isBlastingFurnaceGuiOpen", Tag::Byte(1)),
        ("isSmokerFilteringCraftable", Tag::Byte(1)),
        (
            "recipes",
            strings(&[
                "mypack:torch",
                "minecraft:stick",
                "oak_planks",
                "minecraft:gone",
            ]),
        ),
        (
            "toBeDisplayed",
            strings(&["minecraft:stick", "mypack:torch"]),
        ),
    ]);
    let book = RecipeBook::read(Some(&saved));
    assert!(book.knows(index("stick")) && book.knows(index("oak_planks")));
    let (settings, entries) = book.initial();
    let kind = |open, filtering| BookSettings { open, filtering };
    assert_eq!(
        settings,
        RecipeBookSettings {
            crafting: kind(true, false),
            furnace: kind(false, true),
            blast_furnace: kind(true, false),
            smoker: kind(false, true),
        }
    );
    assert_eq!(flags(&entries, index("stick")), 2);
    assert_eq!(flags(&entries, index("oak_planks")), 0);
    let Tag::Compound(written) = book.write() else {
        panic!("a compound");
    };
    // Those of a data pack come back, after ours and only in their own list.
    let names = strings(&[
        "minecraft:oak_planks",
        "minecraft:stick",
        "mypack:torch",
        "minecraft:gone",
    ]);
    assert_eq!(written.get("recipes"), Some(&names));
    let new = strings(&["minecraft:stick", "mypack:torch"]);
    assert_eq!(written.get("toBeDisplayed"), Some(&new));
    assert_eq!(entries.count, 2, "an unknown one is not sent");
    assert_eq!(written.get("isGuiOpen"), Some(&Tag::Byte(1)));
    assert_eq!(written.get("isFurnaceGuiOpen"), None, "off is not written");
    assert_eq!(RecipeBook::read(Some(&book.write())), book);
}

#[test]
fn a_book_without_one_of_its_lists_is_not_read() {
    for saved in [
        compound(&[
            ("isGuiOpen", Tag::Byte(1)),
            ("recipes", strings(&["stick"])),
        ]),
        compound(&[("toBeDisplayed", strings(&["stick"]))]),
        Tag::Int(1),
    ] {
        assert_eq!(RecipeBook::read(Some(&saved)), RecipeBook::default());
    }
    assert_eq!(RecipeBook::read(None), RecipeBook::default());
}
