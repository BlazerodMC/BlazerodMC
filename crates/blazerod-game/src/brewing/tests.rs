//! `recipe_vectors.txt` holds what vanilla's `BrewingRecipe` answers for five bottles, with every
//! potion and none, against every item: a line for each match, after the reagents and the inputs.

use std::collections::BTreeSet;

use blazerod_data::Registry;

use super::*;

fn item(name: &str) -> Item {
    Item::from_name(&format!("minecraft:{name}")).unwrap()
}

fn all_items() -> impl Iterator<Item = Item> {
    (0..=u16::MAX).map_while(Item::from_id)
}

fn short(name: &str) -> &str {
    name.trim_start_matches("minecraft:")
}

fn stack(name: &str, count: i32) -> Slot {
    Slot::Stack(Stack::plain(item(name), count))
}

fn potion(bottle: &str, potion: &str) -> Slot {
    let mut contents = Compound::new();
    let name = format!("minecraft:{potion}");
    contents.insert("potion", Tag::String(name.as_str().into()));
    let mut components = Compound::new();
    components.insert("minecraft:potion_contents", Tag::Compound(contents));
    let mut raw = Compound::new();
    raw.insert("id", Tag::String(item(bottle).name().into()));
    raw.insert("components", Tag::Compound(components));
    Slot::Stack(Stack::new(item(bottle), 1, raw))
}

/// A stand with two bottles of water, nether wart and blaze powder.
fn stand() -> (Brewing, [Slot; SLOTS]) {
    let water = || potion("potion", "water");
    let slots = [
        water(),
        Slot::Empty,
        water(),
        stack("nether_wart", 2),
        stack("blaze_powder", 2),
    ];
    (Brewing::new(), slots)
}

fn run(brewing: &mut Brewing, slots: &mut [Slot; SLOTS], ticks: usize) {
    for _ in 0..ticks {
        brewing.tick(slots);
    }
}

#[test]
fn recipes_are_those_of_vanilla() {
    let potions: &Registry = &Potion::REGISTRY;
    let mut found = BTreeSet::new();
    let bottles = [
        "potion",
        "splash_potion",
        "lingering_potion",
        "glass_bottle",
        "tipped_arrow",
    ];
    for bottle in bottles {
        let none = [("-", stack(bottle, 1))];
        let held = potions.entries.iter().map(|name| {
            let name = short(name);
            (name, potion(bottle, name))
        });
        for (name, slot) in none.into_iter().chain(held) {
            for reagent in all_items() {
                let Some(recipe) = recipe(&slot, reagent) else {
                    continue;
                };
                let out = brewed(recipe);
                assert_eq!(out.count, 1);
                let given = potion_of(&out).unwrap();
                found.insert(format!(
                    "{bottle} {name} {} {} {}",
                    short(reagent.name()),
                    short(out.kind.item.name()),
                    short(given.name())
                ));
            }
        }
    }
    let listed = |is: fn(Item) -> bool| {
        let names: BTreeSet<_> = all_items()
            .filter(|&i| is(i))
            .map(|i| short(i.name()))
            .collect();
        names.into_iter().collect::<Vec<_>>().join(" ")
    };
    let mut vectors = include_str!("recipe_vectors.txt").lines();
    let reagents = format!("reagents {}", listed(recipes::is_brewing_reagent));
    assert_eq!(vectors.next(), Some(reagents.as_str()));
    let inputs = format!("inputs {}", listed(recipes::is_brewing_input));
    assert_eq!(vectors.next(), Some(inputs.as_str()));
    let vectors: BTreeSet<String> = vectors.map(str::to_owned).collect();
    assert_eq!(vectors.len(), 292);
    assert_eq!(found, vectors);
}

#[test]
fn a_brew_takes_400_ticks_and_one_use_of_blaze_powder() {
    let (mut brewing, mut slots) = stand();
    let ticked = brewing.tick(&mut slots);
    assert!(ticked.changed);
    assert_eq!(ticked.bottles, Some([true, false, true]));
    assert_eq!((brewing.fuel, brewing.total_fuel), (19, 20));
    assert_eq!((brewing.brew_time, brewing.total_brew_time), (400, 400));
    assert_eq!(slots[FUEL], stack("blaze_powder", 1));
    for _ in 0..399 {
        assert!(brewing.tick(&mut slots).is_quiet());
    }
    assert_eq!(slots[0], potion("potion", "water"));
    let ticked = brewing.tick(&mut slots);
    assert!(ticked.changed && ticked.brewed && ticked.dropped.is_empty());
    assert_eq!(slots[0], potion("potion", "awkward"));
    assert_eq!(slots[1], Slot::Empty);
    assert_eq!(slots[2], potion("potion", "awkward"));
    assert_eq!(slots[INGREDIENT], stack("nether_wart", 1));
    // Awkward potions take no more nether wart: nothing else happens.
    assert!(brewing.tick(&mut slots).is_quiet() && brewing.asleep());
    assert_eq!(brewing.fuel, 19);
    brewing.wake();
    assert!(!brewing.asleep());
}

#[test]
fn a_brew_stops_when_its_ingredient_changes_or_nothing_is_left_to_brew() {
    for (slot, other) in [
        (INGREDIENT, stack("redstone", 1)),
        (INGREDIENT, Slot::Empty),
        (0, Slot::Empty),
    ] {
        let (mut brewing, mut slots) = stand();
        slots[2] = Slot::Empty;
        // Redstone turns water into mundane: only the change of ingredient stops this brew.
        run(&mut brewing, &mut slots, 10);
        slots[slot] = other;
        let ticked = brewing.tick(&mut slots);
        assert_eq!((ticked.changed, brewing.brew_time), (true, 0));
        assert_eq!(brewing.fuel, 19);
    }
}

#[test]
fn what_an_ingredient_and_a_fuel_leave_takes_their_place_or_drops() {
    let breath = |count| {
        let slots = [
            potion("splash_potion", "water"),
            Slot::Empty,
            Slot::Empty,
            stack("dragon_breath", count),
            stack("blaze_powder", 1),
        ];
        let mut slots = slots;
        let mut brewing = Brewing::new();
        run(&mut brewing, &mut slots, 400);
        (brewing.tick(&mut slots).dropped, slots)
    };
    let (dropped, slots) = breath(1);
    assert!(dropped.is_empty());
    assert_eq!(slots[INGREDIENT], stack("glass_bottle", 1));
    assert_eq!(slots[FUEL], Slot::Empty);
    assert_eq!(slots[0], potion("lingering_potion", "water"));
    let (dropped, slots) = breath(2);
    assert_eq!(dropped, [Stack::plain(item("glass_bottle"), 1)]);
    assert_eq!(slots[INGREDIENT], stack("dragon_breath", 1));
}

#[test]
fn a_stack_can_say_what_it_gives_as_a_fuel() {
    let with = |key: &str, value: Tag| {
        let mut components = Compound::new();
        components.insert(key, value);
        let mut raw = Compound::new();
        raw.insert("id", Tag::String("minecraft:blaze_powder".into()));
        raw.insert("components", Tag::Compound(components));
        Stack::new(item("blaze_powder"), 1, raw)
    };
    let mut set = Compound::new();
    set.insert("uses", Tag::Int(3));
    set.insert("speed_multiplier", Tag::Float(3.0));
    let set = with("minecraft:brewing_fuel", Tag::Compound(set));
    assert_eq!(fuel(&set), Some((3, 3.0)));
    let mut named = Compound::new();
    let uses = "minecraft:brewing/uses_default";
    named.insert("uses", Tag::String(uses.into()));
    let speed = "minecraft:brewing/speed_default";
    named.insert("speed_multiplier", Tag::String(speed.into()));
    let named = with("minecraft:brewing_fuel", Tag::Compound(named));
    assert_eq!(fuel(&named), Some((20, 1.0)));
    let removed = with("!minecraft:brewing_fuel", Tag::Compound(Compound::new()));
    assert_eq!(fuel(&removed), None);
    // What the fuel slot takes is what has the component.
    assert!(is_fuel(&set) && !is_fuel(&removed));
    assert_eq!(
        fuel(&Stack::plain(item("blaze_powder"), 1)),
        Some((20, 1.0))
    );
    assert_eq!(fuel(&Stack::plain(item("coal"), 1)), None);
    let (mut brewing, mut slots) = stand();
    slots[FUEL] = Slot::Stack(set);
    brewing.tick(&mut slots);
    // 400 ticks at thrice the speed, rounded up.
    assert_eq!(
        (brewing.fuel, brewing.total_fuel, brewing.brew_time),
        (2, 3, 134)
    );
}

#[test]
fn the_counters_are_read_and_written_with_their_names() {
    let (mut brewing, mut slots) = stand();
    run(&mut brewing, &mut slots, 11);
    let mut entity = Compound::new();
    brewing.write(&mut entity);
    for (key, value) in [
        ("BrewTime", Tag::Int(390)),
        ("total_brew_time", Tag::Int(400)),
        ("Fuel", Tag::Int(19)),
        ("total_fuel", Tag::Int(20)),
        ("speed_multiplier", Tag::Float(1.0)),
    ] {
        assert_eq!(entity.get(key), Some(&value), "{key}");
    }
    // It goes on where it was, with the ingredient it began with.
    let mut read = Brewing::read(&entity, &slots);
    assert!(!read.tick(&mut slots).changed);
    assert_eq!((read.brew_time, read.fuel), (389, 19));
    entity.insert("speed_multiplier", Tag::Float(2.5));
    assert_eq!(Brewing::read(&entity, &[]).speed_multiplier, 2.5);
    let empty = Brewing::read(&Compound::new(), &[]);
    let counters = (empty.brew_time, empty.total_brew_time, empty.fuel);
    assert_eq!(counters, (0, 400, 0));
    assert_eq!((empty.total_fuel, empty.speed_multiplier), (20, 1.0));
}

#[test]
fn a_fuel_is_taken_only_once_the_last_use_is_spent() {
    let (mut brewing, mut slots) = stand();
    brewing.fuel = 1;
    for bottle in &mut slots[..BOTTLES] {
        *bottle = Slot::Empty;
    }
    brewing.tick(&mut slots);
    assert_eq!((brewing.fuel, &slots[FUEL]), (1, &stack("blaze_powder", 2)));
}

#[test]
fn no_brew_starts_without_fuel() {
    let (mut brewing, mut slots) = stand();
    slots[FUEL] = Slot::Empty;
    assert!(!brewing.tick(&mut slots).changed);
    assert_eq!((brewing.fuel, brewing.brew_time), (0, 0));
}

#[test]
fn a_speed_of_zero_counts_as_one() {
    let (mut brewing, mut slots) = stand();
    (brewing.fuel, brewing.speed_multiplier) = (1, 0.0);
    brewing.tick(&mut slots);
    assert_eq!(brewing.brew_time, 400);
}

#[test]
fn another_ingredient_of_the_last_tick_is_brewed() {
    let (mut brewing, mut slots) = stand();
    run(&mut brewing, &mut slots, 400);
    // `serverTick` asks whether the brew is over before whether the ingredient is the same.
    slots[INGREDIENT] = stack("redstone", 1);
    assert!(brewing.tick(&mut slots).brewed);
    assert_eq!(slots[0], potion("potion", "mundane"));
}
