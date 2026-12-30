//! `chest_vectors.txt`: what vanilla 26.4.1's own classes put in the 27 slots of a container
//! (`LootTable.fill`) for the chest tables of desert pyramids and buried treasures, of a
//! shipwreck's supplies and of ruined portals, and for those of the ice box of an ancient
//! city, of desert wells and of bartering piglins: `V` with a seed, `Q` two draws in a row from the sequence of the table in a world of that seed.
//! Then the slots already taken, and what each other slot got.

use blazerod_worldgen::random::LegacyRandom;

use blazerod_data::MobEffect;

use super::*;

/// A slot and its stack as the vectors write them.
fn written((slot, drop): &(usize, Drop)) -> String {
    let short = |name: &str| name.trim_start_matches("minecraft:").to_owned();
    let mut text = format!("{slot}={}*{}", short(drop.item.name()), drop.count);
    if let Some(potion) = drop.potion {
        text += &format!("@{}", short(potion));
    }
    if let Some((name, level)) = drop.enchantment {
        text += &format!("@{}:{level}", short(name));
    }
    if let Some((effect, duration)) = drop.stew {
        text += &format!("@{}:{duration}", short(effect.name()));
    }
    text
}

#[test]
fn chests_are_filled_as_vanilla_fills_them() {
    let tables = LootTables::vanilla();
    let context = Context::default();
    let mut sequences = RandomSequences::default();
    let mut level = LegacyRandom::new(0);
    let lines = include_str!("chest_vectors.txt").lines();
    let mut checked = 0;
    for line in lines {
        let mut words = line.split(' ');
        let mut word = || words.next().unwrap();
        let (kind, name, seed, taken) = (word(), word(), word(), word());
        let taken: Vec<usize> = taken.split(',').filter_map(|s| s.parse().ok()).collect();
        let empty = (0..27).filter(|slot| !taken.contains(slot)).collect();
        let seed: i64 = seed.parse().unwrap();
        let (seed, world_seed) = match kind {
            "V" => (seed, 0),
            _ => (0, seed),
        };
        let name = format!("minecraft:{name}");
        let mut filled = tables
            .chest_loot(
                &name,
                seed,
                &context,
                empty,
                &mut sequences,
                world_seed,
                &mut level,
            )
            .unwrap();
        filled.sort_by_key(|&(slot, _)| slot);
        let filled: Vec<String> = filled.iter().map(written).collect();
        assert_eq!(filled, words.collect::<Vec<_>>(), "{line}");
        checked += 1;
    }
    assert_eq!(checked, 122);
}

#[test]
fn a_drawn_component_is_given_to_the_stack() {
    let mut drop = Drop {
        item: Item::ENCHANTED_BOOK,
        count: 1,
        copied: 0,
        potion: None,
        enchantment: None,
        stew: None,
        chart: None,
    };
    assert_eq!(drop.components(), None);
    drop.enchantment = Some(("minecraft:mending", 1));
    let components = drop.components().unwrap();
    let mut stored = Compound::new();
    stored.insert("minecraft:mending", Tag::Int(1));
    assert_eq!(
        components.get("minecraft:stored_enchantments"),
        Some(&Tag::Compound(stored))
    );
}

/// `enchant_randomly` and `set_stew_effect` are refused where the stack may already have
/// what they give: only once, in the entry of an item.
#[test]
fn a_component_drawn_twice_or_out_of_an_entry_is_refused() {
    let enchant = r##"{"type":"enchant_randomly","options":"#on_random_loot"}"##;
    let table = |entry: &str, pool: &str| {
        let json = format!(r#"{{"pools":[{{"rolls":1,"entries":[{entry}]{pool}}}]}}"#);
        let tables = LootTables::load(&[("a:t", &json)], &[]);
        tables.get("a:t").is_ok()
    };
    let entry = |item: &str, modifier: &str| {
        format!(r#"{{"type":"item","name":"{item}","modifier":{modifier}}}"#)
    };
    let stew = r#"{"type":"set_stew_effect","effects":[]}"#;
    let plain = r#"{"type":"item","name":"book"}"#;
    for function in [enchant, stew] {
        assert!(table(&entry("book", function), ""));
        assert!(table(&entry("stick", function), ""));
        let twice = format!("[{function},{function}]");
        assert!(!table(&entry("book", &twice), ""));
        assert!(!table(plain, &format!(r#","modifier":{function}"#)));
        let group = format!(r#"{{"type":"group","children":[{plain}],"modifier":{function}}}"#);
        assert!(!table(&group, ""));
    }
    assert!(!table(&entry("book", &format!("[{enchant},{stew}]")), ""));
    let effect = r#"{"type":"poison","duration":1}"#;
    let twice = format!(r#"{{"type":"set_stew_effect","effects":[{effect},{effect}]}}"#);
    assert!(!table(&entry("suspicious_stew", &twice), ""));
}

/// What neither function changes: a stack it does not fit gets nothing and draws nothing.
#[test]
fn a_stack_which_nothing_fits_draws_nothing() {
    let fill = |item: &str, modifier: &str| {
        let entry = format!(r#"{{"type":"item","name":"{item}"{modifier}}}"#);
        let gold = r#"{"type":"item","name":"gold_ingot","modifier":
            {"type":"set_count","count":{"type":"uniform","min":2,"max":8}}}"#;
        let json = format!(
            r#"{{"pools":[{{"rolls":1,"entries":[{entry}]}},{{"rolls":4,"entries":[{gold}]}}]}}"#
        );
        let tables = LootTables::load(&[("a:t", &json)], &[]);
        let table = tables.get("a:t").unwrap();
        let mut random = LegacyRandom::new(7);
        table.fill(&Context::default(), (0..27).collect(), &mut random)
    };
    let enchant = r##","modifier":{"type":"enchant_randomly","options":"#on_random_loot"}"##;
    let stew = r#","modifier":{"type":"set_stew_effect",
        "effects":[{"type":"poison","duration":5}]}"#;
    assert_eq!(fill("stick", enchant), fill("stick", ""));
    assert_eq!(fill("stick", stew), fill("stick", ""));
    // An emptied stew is none.
    let emptied = r#"{"type":"set_count","count":0}"#;
    let stew = stew.replace(r#""modifier":"#, &format!(r#""modifier":[{emptied},"#)) + "]";
    let empty = format!(r#","modifier":{emptied}"#);
    assert_eq!(
        fill("suspicious_stew", &stew),
        fill("suspicious_stew", &empty)
    );
}

/// The effect of a stew as vanilla writes it, and the enchantments of what is no book.
#[test]
fn a_stew_and_an_enchanted_armour_are_given_their_components() {
    let mut drop = Drop {
        item: Item::SUSPICIOUS_STEW,
        count: 1,
        copied: 0,
        potion: None,
        enchantment: None,
        stew: Some((MobEffect::POISON, 200)),
        chart: None,
    };
    let entries = |drop: &Drop| {
        let components = drop.components().unwrap();
        components.get("minecraft:suspicious_stew_effects").cloned()
    };
    let mut entry = Compound::new();
    entry.insert("id", Tag::String("minecraft:poison".into()));
    entry.insert("duration", Tag::Int(200));
    let written = Tag::List(vec![Tag::Compound(entry.clone())]);
    assert_eq!(entries(&drop), Some(written));
    // The default duration is left out.
    drop.stew = Some((MobEffect::POISON, 160));
    let mut entry = Compound::new();
    entry.insert("id", Tag::String("minecraft:poison".into()));
    assert_eq!(entries(&drop), Some(Tag::List(vec![Tag::Compound(entry)])));

    drop.item = Item::LEATHER_HELMET;
    (drop.stew, drop.enchantment) = (None, Some(("minecraft:unbreaking", 2)));
    let components = drop.components().unwrap();
    let mut held = Compound::new();
    held.insert("minecraft:unbreaking", Tag::Int(2));
    assert_eq!(
        components.get("minecraft:enchantments"),
        Some(&Tag::Compound(held))
    );
}

/// The count which a book had is lost as it is enchanted, and an emptied one draws
/// nothing: what follows in the table is drawn as vanilla 26.4.1's own classes draw it.
#[test]
fn a_book_enchanted_is_one_book() {
    let expected = [
        (
            3,
            1,
            "3=gold_ingot*1 4=gold_ingot*2 5=gold_ingot*1 11=enchanted_book*1@lure:2 14=gold_ingot*1 15=gold_ingot*3 16=gold_ingot*1 19=gold_ingot*7 21=gold_ingot*1 22=gold_ingot*1 23=gold_ingot*1 24=gold_ingot*2",
        ),
        (
            3,
            5,
            "0=gold_ingot*1 3=gold_ingot*1 5=enchanted_book*1@thorns:2 8=gold_ingot*3 9=gold_ingot*1 10=gold_ingot*3 13=gold_ingot*1 20=gold_ingot*1 22=gold_ingot*4 25=gold_ingot*1",
        ),
        (
            3,
            7531,
            "0=gold_ingot*1 1=gold_ingot*1 2=gold_ingot*1 7=gold_ingot*1 11=gold_ingot*1 12=gold_ingot*1 13=gold_ingot*1 17=gold_ingot*1 18=gold_ingot*6 21=enchanted_book*1@impaling:1 22=gold_ingot*5",
        ),
        (
            0,
            1,
            "4=gold_ingot*5 8=gold_ingot*5 9=gold_ingot*1 11=gold_ingot*1 13=gold_ingot*1 19=gold_ingot*1 21=gold_ingot*1 22=gold_ingot*1 24=gold_ingot*1",
        ),
        (
            0,
            5,
            "2=gold_ingot*2 3=gold_ingot*2 4=gold_ingot*1 8=gold_ingot*4 11=gold_ingot*1 12=gold_ingot*1 17=gold_ingot*4 19=gold_ingot*2 25=gold_ingot*1",
        ),
        (
            0,
            7531,
            "0=gold_ingot*1 3=gold_ingot*1 5=gold_ingot*1 6=gold_ingot*1 7=gold_ingot*1 16=gold_ingot*1 17=gold_ingot*1 19=gold_ingot*1 21=gold_ingot*1 24=gold_ingot*1 25=gold_ingot*5",
        ),
    ];
    for (count, seed, expected) in expected {
        let book = format!(
            r##"{{"type":"item","name":"book","modifier":[{{"type":"set_count","count":{count}}},
            {{"type":"enchant_randomly","options":"#on_random_loot"}}]}}"##
        );
        let gold = r#"{"type":"item","name":"gold_ingot","modifier":
            {"type":"set_count","count":{"type":"uniform","min":2,"max":8}}}"#;
        let json = format!(
            r#"{{"pools":[{{"rolls":1,"entries":[{book}]}},{{"rolls":4,"entries":[{gold}]}}]}}"#
        );
        let tables = LootTables::load(&[("a:t", &json)], &[]);
        let mut random = LegacyRandom::new(seed);
        let table = tables.get("a:t").unwrap();
        let mut filled = table.fill(&Context::default(), (0..27).collect(), &mut random);
        filled.sort_by_key(|&(slot, _)| slot);
        let filled: Vec<String> = filled.iter().map(written).collect();
        assert_eq!(filled.join(" "), expected, "{count} {seed}");
    }
}

/// The chart of a map is told by its table before it is drawn.
#[test]
fn the_tables_of_maps_tell_what_their_map_leads_to() {
    let tables = LootTables::vanilla();
    let chart = Chart {
        structures: &["minecraft:buried_treasure"],
        mark: 26,
        scale: 1,
        radius: 50,
    };
    for name in [
        "shipwreck_map",
        "underwater_ruin_big",
        "underwater_ruin_small",
    ] {
        let table = tables.get(&format!("minecraft:chests/{name}")).unwrap();
        assert_eq!(table.chart(), Some(chart), "{name}");
    }
    for name in ["shipwreck_treasure", "shipwreck_supply"] {
        let table = tables.get(&format!("minecraft:chests/{name}")).unwrap();
        assert_eq!(table.chart(), None, "{name}");
    }
}
