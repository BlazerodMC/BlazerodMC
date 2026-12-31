//! `vectors.txt` comes from the classes of vanilla 26.4.1, called by a small Java program without a
//! server: `ReloadableServerRegistries.reload`, then `LootTable.getRandomItems` on a
//! `LootContext` with a `RandomSource.create(seed)`. One roll per line: table, seed, bits of the
//! explosion radius, bits of the luck, block state, tool item, enchantments, stacks, then the
//! `nextLong` that follows, which proves that as much was drawn. The `test:` tables are in
//! `synthetic.json`; vanilla read the same ones.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use blazerod_data::{Block, BlockState, Item, LOOT_TABLES, PREDICATES};
use blazerod_text::json::{self, Json};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::*;

/// The vanilla tables and the synthetic ones.
static TABLES: LazyLock<LootTables> = LazyLock::new(|| {
    let text = resolved(include_str!("synthetic.json"));
    let Some(Json::Object(entries)) = json::parse(&text) else {
        panic!("synthetic.json");
    };
    let synthetic: Vec<(String, String)> = entries
        .iter()
        .map(|(name, table)| (name.clone(), table.to_string()))
        .collect();
    let mut all = LOOT_TABLES.to_vec();
    all.extend(synthetic.iter().map(|(n, t)| (n.as_str(), t.as_str())));
    LootTables::load(&all, PREDICATES)
});

/// The synthetic tables hold no copy of the datapack: where one needs a part of it, it holds
/// `{"$vanilla": [registry, name, JSON pointer]}`, replaced here by that part.
fn resolved(text: &str) -> String {
    use serde_json::Value;
    fn resolve(value: &mut Value, entries: &Value) {
        if let Some(place) = value.get("$vanilla") {
            let part = |i: usize| place[i].as_str().unwrap_or_default();
            let found = entries[part(0)][part(1)]
                .as_str()
                .and_then(|text| serde_json::from_str::<Value>(text).ok())
                .and_then(|entry| entry.pointer(part(2)).cloned());
            *value = found.unwrap_or_else(|| panic!("nothing at {place} in the datapack"));
            return;
        }
        match value {
            Value::Array(values) => values.iter_mut().for_each(|v| resolve(v, entries)),
            Value::Object(fields) => fields.values_mut().for_each(|v| resolve(v, entries)),
            _ => {}
        }
    }
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data/generated/datapack_entries.json"
    );
    let entries = std::fs::read_to_string(path).expect("run `cargo xtask vanilla`");
    let entries = serde_json::from_str(&entries).unwrap();
    let mut tables: Value = serde_json::from_str(text).unwrap();
    resolve(&mut tables, &entries);
    tables.to_string()
}

/// The number of cases that match; panics on the first that does not.
fn check(vectors: &str) -> usize {
    let number = |text: &str| text.parse::<i64>().unwrap();
    let float = |text: &str| f32::from_bits(number(text) as u32);
    for line in vectors.lines() {
        let fields: Vec<&str> = line.split(' ').collect();
        let [
            name,
            seed,
            radius,
            luck,
            state,
            tool,
            enchantments,
            drops,
            after,
        ] = fields[..]
        else {
            panic!("{line}");
        };
        let name = match name.contains(':') {
            true => name.to_owned(),
            false => format!("minecraft:{name}"),
        };
        let table = TABLES.get(&name).unwrap_or_else(|_| panic!("{line}"));
        let enchantments: Vec<(String, i32)> = enchantments
            .split(',')
            .filter_map(|e| e.split_once(':'))
            .map(|(id, level)| (format!("minecraft:{id}"), number(level) as i32))
            .collect();
        let enchantments: Vec<(&str, i32)> = enchantments
            .iter()
            .map(|(id, level)| (id.as_str(), *level))
            .collect();
        let context = Context {
            block_state: BlockState::from_id(number(state) as u16),
            tool: (tool != "-").then(|| Tool {
                item: Item::from_id(number(tool) as u16).unwrap(),
                enchantments: &enchantments,
            }),
            explosion_radius: (radius != "-").then(|| float(radius)),
            luck: float(luck),
            ..Context::default()
        };
        let mut random = LegacyRandom::new(number(seed));
        let rolled: Vec<String> = table
            .roll(&context, &mut random)
            .iter()
            .map(|d| format!("{}:{}", d.item.id(), d.count))
            .collect();
        let expected: Vec<&str> = drops.split(',').filter(|&d| d != "-").collect();
        assert_eq!(rolled, expected, "{line}");
        assert_eq!(random.next_long(), number(after), "draws: {line}");
    }
    vectors.lines().count()
}

#[test]
fn rolls_match_vanilla() {
    assert!(check(include_str!("vectors.txt")) > 2000);
}

/// `reward_vectors.txt` comes from vanilla as `vectors.txt` does, with the components of each
/// stack: table, seed, stacks, then the `nextLong` which follows.
#[test]
fn the_trial_rewards_match_vanilla_to_their_components() {
    let short = |name: &str| name.replace("minecraft:", "");
    let describe = |drop: &Drop| {
        let mut out = format!("{}:{}", drop.item.id(), drop.count);
        if drop.damage > 0 {
            out += &format!("/damage={}", drop.damage);
        }
        if let Some(amplifier) = drop.amplifier {
            out += &format!("/amplifier={amplifier}");
        }
        if let Some(potion) = drop.potion {
            out += &format!("/potion={}", short(potion));
        }
        let mut levels: Vec<String> = drop
            .enchantments
            .iter()
            .map(|(name, level)| format!("{}={level}", short(name)))
            .collect();
        levels.sort_unstable();
        levels
            .iter()
            .fold(out, |out, level| format!("{out}/{level}"))
    };
    let vectors = include_str!("reward_vectors.txt");
    for line in vectors.lines() {
        let fields: Vec<&str> = line.split(' ').collect();
        let [name, seed, drops, after] = fields[..] else {
            panic!("{line}");
        };
        let table = TABLES.get(&format!("minecraft:{name}")).expect(name);
        let mut random = LegacyRandom::new(seed.parse().unwrap());
        let rolled = table.roll(&Context::default(), &mut random);
        let rolled: Vec<String> = rolled.iter().map(describe).collect();
        let expected: Vec<&str> = drops.split(',').filter(|&d| d != "-").collect();
        assert_eq!(rolled, expected, "{line}");
        assert_eq!(
            random.next_long(),
            after.parse::<i64>().unwrap(),
            "draws: {line}"
        );
    }
    assert_eq!(vectors.lines().count(), 240);
}

/// `BLAZEROD_LOOT_VECTORS=<file> cargo test -p blazerod-game --release -- --ignored loot`.
#[test]
#[ignore = "large draw, generated outside the repository"]
fn a_large_draw_matches_vanilla() {
    let path = std::env::var("BLAZEROD_LOOT_VECTORS").expect("BLAZEROD_LOOT_VECTORS");
    let count = check(&std::fs::read_to_string(path).unwrap());
    println!("{count} cases");
}

/// The first `nextFloat` of this seed is exactly 0.25.
const QUARTER: i64 = 177_407_125_015_748;

/// Seeds almost never draw exactly a threshold. From vanilla's comparisons: `<=` in
/// `ExplosionCondition` and `ApplyExplosionDecay`, `<` in the random chance, the table bonus and
/// the two binomials.
#[test]
fn a_draw_on_the_threshold_compares_like_vanilla() {
    assert_eq!(LegacyRandom::new(QUARTER).next_float(), 0.25);
    let stacks = |entry: &str, radius| {
        let json = format!(r#"{{"pools":[{{"rolls":1,"entries":[{entry}]}}]}}"#);
        let tables = LootTables::load(&[("a:t", &json)], &[]);
        let context = Context {
            explosion_radius: radius,
            ..Context::default()
        };
        let table = tables.get("a:t").unwrap();
        table
            .roll(&context, &mut LegacyRandom::new(QUARTER))
            .iter()
            .map(|d| d.count)
            .sum::<i32>()
    };
    let item = |rest: &str| format!(r#"{{"type":"item","name":"stone",{rest}}}"#);
    let survives = item(r#""condition":{"type":"survives_explosion"}"#);
    assert_eq!(stacks(&survives, Some(4.0)), 1);
    let decay = item(r#""modifier":{"type":"explosion_decay"}"#);
    assert_eq!(stacks(&decay, Some(4.0)), 1);
    let chance = item(r#""condition":{"type":"random_chance","chance":0.25}"#);
    assert_eq!(stacks(&chance, None), 0);
    let bonus =
        item(r#""condition":{"type":"table_bonus","enchantment":"fortune","chances":[0.25]}"#);
    assert_eq!(stacks(&bonus, None), 0);
    let number =
        item(r#""modifier":{"type":"set_count","count":{"type":"binomial","n":1,"p":0.25}}"#);
    assert_eq!(stacks(&number, None), 0);
    let formula = item(
        r#""modifier":{"type":"apply_bonus","enchantment":"fortune","formula":"binomial_with_bonus_count","parameters":{"extra":1,"probability":0.25}}"#,
    );
    let tool = Some(Tool {
        item: Item::STICK,
        enchantments: &[],
    });
    let json = format!(r#"{{"pools":[{{"rolls":1,"entries":[{formula}]}}]}}"#);
    let tables = LootTables::load(&[("a:t", &json)], &[]);
    let context = Context {
        tool,
        ..Context::default()
    };
    let drops = tables
        .get("a:t")
        .unwrap()
        .roll(&context, &mut LegacyRandom::new(QUARTER));
    assert_eq!(drops[0].count, 1);
}

#[test]
fn the_vanilla_tables_not_handled_yet_are_refused_with_their_reason() {
    let tables = LootTables::vanilla();
    let mut reasons = BTreeMap::new();
    for reason in tables.refused().values() {
        *reasons.entry(reason.as_str()).or_insert(0) += 1;
    }
    let blocks = |name: &&String| name.starts_with("minecraft:blocks/");
    let refused_blocks = tables.refused().keys().filter(blocks).count();
    let all_blocks = LOOT_TABLES
        .iter()
        .filter(|t| t.0.starts_with("minecraft:blocks/"));
    assert_eq!(
        (all_blocks.count() - refused_blocks, refused_blocks),
        (1226, 0)
    );
    // A table is refused for the first thing it uses that is not handled.
    let expected = [
        (
            "unsupported condition `minecraft:damage_source_properties`",
            3,
        ),
        ("unsupported decoration `minecraft:ancient_city`", 1),
        ("unsupported entity predicate", 4),
        ("unsupported entry `minecraft:loot_table`", 3),
        ("unsupported function `minecraft:set_instrument`", 1),
        ("unsupported function `minecraft:set_name`", 1),
        ("unsupported key `limit`", 3),
        ("unsupported location offset", 3),
    ];
    assert_eq!(reasons.into_iter().collect::<Vec<_>>(), expected);
}

/// Each level names the next one twice: 2^15 conditions once expanded.
#[test]
fn a_predicate_that_expands_without_end_is_refused() {
    let names: Vec<String> = (0..16).map(|i| format!("a:p{i}")).collect();
    let texts: Vec<String> = (1..16)
        .map(|i| format!(r#"{{"type":"all_of","terms":["a:p{i}","a:p{i}"]}}"#))
        .chain([r#"{"type":"survives_explosion"}"#.to_owned()])
        .collect();
    let predicates: Vec<(&str, &str)> = names
        .iter()
        .zip(&texts)
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    let table =
        |first: &str| format!(r#"{{"pools":[{{"rolls":1,"condition":"{first}","entries":[]}}]}}"#);
    let (large, small) = (table("a:p0"), table("a:p8"));
    let tables = LootTables::load(&[("a:large", &large), ("a:small", &small)], &predicates);
    assert_eq!(
        tables.get("a:large").map(|_| ()),
        Err(Some("too many conditions"))
    );
    assert!(tables.get("a:small").is_ok());
}

#[test]
fn what_is_not_understood_is_refused_not_ignored() {
    let table = |entry: &str| format!(r#"{{"pools":[{{"rolls":1,"entries":[{entry}]}}]}}"#);
    let item = |rest: &str| table(&format!(r#"{{"type":"item","name":"stone"{rest}}}"#));
    let cases = [
        (item(r#","colour":1"#), "unsupported key `colour`"),
        (
            item(r#","modifier":{"type":"copy_name"}"#),
            "unsupported function `minecraft:copy_name`",
        ),
        (
            item(r#","modifier":"a:b""#),
            "unsupported item modifier reference `a:b`",
        ),
        (
            item(r#","condition":"a:loop""#),
            "predicate loop at `a:loop`",
        ),
        (
            item(r#","condition":"a:none""#),
            "unknown predicate `a:none`",
        ),
        (item(r#","weight":1.5"#), "integer expected: 1.5"),
        (
            table(r#"{"type":"tag","items":"logs"}"#),
            "unsupported entry `minecraft:tag`",
        ),
        (
            table(r#"{"type":"item","name":"a:b"}"#),
            "unknown item `a:b`",
        ),
        ("{".to_owned(), "invalid JSON"),
    ];
    let looping = [("a:loop", r#"{"type":"inverted","term":"a:loop"}"#)];
    for (json, reason) in cases {
        let tables = LootTables::load(&[("a:t", &json)], &looping);
        let refusal = Err(Some(reason));
        assert_eq!(tables.get("a:t").map(|_| ()), refusal, "{json}");
        assert_eq!(tables.refused()["a:t"], reason, "{json}");
    }
}

/// `ItemStack.EMPTY` has no `enchantments` component, so even an empty list of predicates fails
/// on an empty hand.
#[test]
fn an_enchantment_predicate_does_not_match_an_empty_hand() {
    let json = r#"{"pools":[{"rolls":1,"entries":[{"type":"item","name":"diamond","condition":
        {"type":"match_tool","predicate":{"predicates":{"minecraft:enchantments":[]}}}}]}]}"#;
    let tables = LootTables::load(&[("a:t", json)], &[]);
    let stacks = |item| {
        let context = Context {
            tool: Some(Tool {
                item,
                enchantments: &[],
            }),
            ..Context::default()
        };
        let table = tables.get("a:t").unwrap();
        let drops = table.roll(&context, &mut LegacyRandom::new(1));
        drops.len()
    };
    assert_eq!((stacks(Item::AIR), stacks(Item::STICK)), (0, 1));
    assert_eq!(tables.get("a:none").map(|_| ()), Err(None));
}

/// `cargo test -p blazerod-game --release -- --ignored --nocapture cost`.
#[test]
#[ignore = "measurement"]
fn cost_of_one_roll() {
    let start = std::time::Instant::now();
    let tables = LootTables::vanilla();
    println!("load: {:?}", start.elapsed());
    let fortune = [("minecraft:fortune", 3)];
    for name in ["stone", "diamond_ore", "oak_leaves", "wheat"] {
        let table = tables.get(&format!("minecraft:blocks/{name}")).unwrap();
        let block = Block::from_name(&format!("minecraft:{name}")).unwrap();
        let context = Context {
            block_state: block.states().last(),
            tool: Some(Tool {
                item: Item::from_name("minecraft:diamond_pickaxe").unwrap(),
                enchantments: &fortune,
            }),
            ..Context::default()
        };
        let mut random = LegacyRandom::new(1);
        let mut drops = 0;
        let start = std::time::Instant::now();
        for _ in 0..1_000_000 {
            drops += std::hint::black_box(table.roll(&context, &mut random)).len();
        }
        println!(
            "{name}: {} ns per roll ({drops} stacks)",
            start.elapsed().as_nanos() / 1_000_000
        );
    }

    let block = Block::from_name("minecraft:stone").unwrap();
    let broken = Broken {
        correct_tool: true,
        state: block.default_state(),
        cause: Cause::Player(Tool {
            item: Item::from_name("minecraft:diamond_pickaxe").unwrap(),
            enchantments: &fortune,
        }),
        above: None,
        below: None,
    };
    let (mut sequences, mut level) = (RandomSequences::default(), LegacyRandom::new(1));
    let mut drops = 0;
    let start = std::time::Instant::now();
    for _ in 0..1_000_000 {
        let given =
            tables.block_drops(std::hint::black_box(&broken), &mut sequences, 1, &mut level);
        drops += given.unwrap().stacks.len();
    }
    println!(
        "block_drops of stone: {} ns ({drops} stacks)",
        start.elapsed().as_nanos() / 1_000_000
    );
}

/// `entities/cow`: the beef is cooked from a cow on fire, and looting adds to both stacks.
#[test]
fn the_table_of_cows_cooks_what_burns_and_gives_more_to_looting() {
    let tables = LootTables::vanilla();
    let table = tables.get("minecraft:entities/cow").unwrap();
    let rolled = |on_fire, looting: i32, seed| {
        let enchantments = [("minecraft:looting", looting)];
        let context = Context {
            tool: Some(Tool {
                item: Item::STONE,
                enchantments: &enchantments,
            }),
            on_fire,
            ..Context::default()
        };
        table.roll(&context, &mut LegacyRandom::new(seed))
    };
    let count = |looting| -> i32 {
        let all = (0..200).flat_map(|seed| rolled(false, looting, seed));
        all.map(|drop| drop.count).sum()
    };
    assert!(count(3) > count(0) + 200, "{} {}", count(3), count(0));
    let beef = |on_fire| rolled(on_fire, 0, 7).last().unwrap().item;
    assert_eq!(beef(false), Item::BEEF);
    assert_eq!(beef(true), Item::COOKED_BEEF);
}

/// How many items a table of one stick behind `condition` gives in `context`.
fn gated(condition: &str, context: &Context) -> usize {
    let entry = format!(r#"{{"type":"item","name":"stick","condition":{condition}}}"#);
    let json = format!(r#"{{"pools":[{{"rolls":1,"entries":[{entry}]}}]}}"#);
    let tables = LootTables::load(&[("a:t", &json)], &[]);
    let table = tables.get("a:t").unwrap();
    table.roll(context, &mut LegacyRandom::new(1)).len()
}

#[test]
fn what_only_a_player_or_the_young_drop_asks_for_them() {
    let no_one = Context::default();
    let by_player = Context {
        killed_by_player: true,
        ..no_one
    };
    let player = r#"{"type":"killed_by_player"}"#;
    assert_eq!((gated(player, &no_one), gated(player, &by_player)), (0, 1));
    let baby = r#"{"type":"entity_properties","entity":"this","predicate":{"minecraft:flags":{"is_baby":true}}}"#;
    let young = Context {
        baby: true,
        ..no_one
    };
    assert_eq!((gated(baby, &no_one), gated(baby, &young)), (0, 1));
}

/// Without the enchantment the first chance, with it the linear one from its level.
#[test]
fn an_enchanted_bonus_follows_the_level() {
    let condition = r#"{"type":"random_chance_with_enchanted_bonus","enchantment":"looting","unenchanted_chance":1.0,"enchanted_chance":{"type":"linear","base":0.0,"per_level_above_first":1.0}}"#;
    let stacks = |level: i32| {
        let enchantments = [("minecraft:looting", level)];
        let context = Context {
            tool: (level > 0).then_some(Tool {
                item: Item::STICK,
                enchantments: &enchantments,
            }),
            ..Context::default()
        };
        gated(condition, &context)
    };
    assert_eq!([stacks(0), stacks(1), stacks(2)], [1, 0, 1]);
}

/// Each thing of `exploration_map` and of `filtered` which is read, and what is refused.
#[test]
fn what_is_not_handled_of_an_exploration_map_refuses_its_table() {
    let read = |function: &str| {
        let text = format!(
            r#"{{"pools":[{{"rolls":1,"entries":[{{"type":"item","name":"minecraft:map",
            "modifier":[{function}]}}]}}]}}"#
        );
        let tables = LootTables::load(&[("a:t", &text)], &[]);
        let chart = tables.get("a:t").map(Table::chart);
        chart.map_err(|why| why.unwrap_or_default().to_owned())
    };
    let explore = |rest: &str| {
        read(&format!(
            r##"{{"type":"minecraft:exploration_map","destination":"#minecraft:on_treasure_maps",
            "decoration":"minecraft:red_x","skip_existing_chunks":false{rest}}}"##
        ))
    };
    let chart = |scale, radius| {
        Ok(Some(Chart {
            structures: &["minecraft:buried_treasure"],
            mark: 26,
            scale,
            radius,
        }))
    };
    // The defaults, then what is asked, held within its bounds.
    assert_eq!(explore(""), chart(2, 50));
    assert_eq!(explore(r#","zoom":1,"search_radius":7"#), chart(1, 7));
    assert_eq!(explore(r#","zoom":9,"search_radius":900"#), chart(4, 100));
    assert_eq!(explore(r#","zoom":0,"search_radius":-1"#), chart(0, 0));
    let filtered = |predicates: &str, fail: &str| {
        read(&format!(
            r#"{{"type":"minecraft:filtered","item_filter":{{"predicates":{{{predicates}}}}},
            "on_fail":{{"type":"{fail}"}}}}"#
        ))
    };
    assert_eq!(
        filtered(r#""minecraft:map_id":{}"#, "minecraft:discard"),
        Ok(None)
    );
    let refused = [
        filtered("", "minecraft:discard"),
        filtered(r#""minecraft:damage":{}"#, "minecraft:discard"),
        filtered(r#""minecraft:map_id":{}"#, "minecraft:set_count"),
        read(r#"{"type":"minecraft:exploration_map"}"#),
        read(
            r##"{"type":"minecraft:exploration_map","destination":"minecraft:buried_treasure",
            "decoration":"minecraft:red_x","skip_existing_chunks":false}"##,
        ),
        read(
            r##"{"type":"minecraft:exploration_map","destination":"#minecraft:nowhere",
            "decoration":"minecraft:red_x","skip_existing_chunks":false}"##,
        ),
        read(
            r##"{"type":"minecraft:exploration_map","destination":"#minecraft:on_treasure_maps",
            "skip_existing_chunks":false}"##,
        ),
        read(
            r##"{"type":"minecraft:exploration_map","destination":"#minecraft:on_treasure_maps",
            "decoration":"minecraft:red_x"}"##,
        ),
        explore(r#","other":1"#),
    ];
    for (n, refused) in refused.into_iter().enumerate() {
        assert!(refused.is_err(), "{n}: {refused:?}");
    }
}

/// What a named table draws goes through the functions of the entry which names it, those of
/// its own first. One which cannot be read refuses it, and so does one which names itself.
#[test]
fn a_named_table_gives_all_it_would() {
    let entry = |kind: &str, key: &str, value: &str, functions: &str| {
        format!(r#"{{"type":"minecraft:{kind}","{key}":"{value}","modifier":[{functions}]}}"#)
    };
    let table = |rolls: i32, entry: &str| {
        format!(r#"{{"pools":[{{"rolls":{rolls},"entries":[{entry}]}}]}}"#)
    };
    let count = |count: i32, add: bool| {
        format!(r#"{{"type":"minecraft:set_count","count":{count},"add":{add}}}"#)
    };
    let stone = entry("item", "name", "minecraft:stone", &count(2, false));
    let inner = table(2, &stone);
    let naming =
        |name: &str, functions: &str| table(1, &entry("loot_table", "value", name, functions));
    let outer = naming("a:inner", &count(3, true));
    let twice = naming("a:outer", &count(1, true));
    let selfish = naming("a:selfish", "");
    let unknown = table(1, r#"{"type":"minecraft:nothing"}"#);
    let broken = naming("a:unknown", "");
    let missing = naming("a:missing", "");
    let loaded = LootTables::load(
        &[
            ("a:inner", &inner),
            ("a:outer", &outer),
            ("a:twice", &twice),
            ("a:selfish", &selfish),
            ("a:unknown", &unknown),
            ("a:broken", &broken),
            ("a:missing_name", &missing),
        ],
        &[],
    );
    let counts = |name: &str| -> Vec<i32> {
        let table = loaded.get(name).expect(name);
        let drops = table.roll(&Context::default(), &mut LegacyRandom::new(1));
        drops.iter().map(|drop| drop.count).collect()
    };
    assert_eq!(counts("a:outer"), [5, 5]);
    assert_eq!(counts("a:twice"), [6, 6]);
    for refused in ["a:selfish", "a:broken", "a:missing_name"] {
        assert!(loaded.get(refused).is_err(), "{refused}");
    }
}

#[test]
fn an_emptied_stack_draws_nothing_and_a_smelted_one_is_what_it_became() {
    let after = |item: &str, functions: &str| {
        let table = format!(
            r#"{{"pools":[{{"rolls":1,"entries":[{{"type":"minecraft:item",
            "name":"minecraft:{item}","modifier":[{functions}]}}]}}]}}"#
        );
        let loaded = LootTables::load(&[("a:t", &table)], &[]);
        let mut random = LegacyRandom::new(1);
        let table = loaded.get("a:t").expect(functions);
        let drops = table.roll(&Context::default(), &mut random);
        (drops, random.next_long())
    };
    let none = r#"{"type":"minecraft:set_count","count":0}"#;
    let number = r#"{"type":"minecraft:uniform","min":1,"max":3}"#;
    let damage = format!(r#"{{"type":"minecraft:set_damage","damage":{number}}}"#);
    let levels = format!(
        r#"{{"type":"minecraft:set_enchantments",
        "enchantments":{{"minecraft:sharpness":{number}}}}}"#
    );
    for drawing in [damage.clone(), levels] {
        let emptied = after("shield", &format!("{none},{drawing}"));
        assert_eq!(emptied.1, after("shield", none).1, "{drawing}");
        assert_ne!(emptied.1, after("shield", &drawing).1, "{drawing}");
    }
    let smelt = r#"{"type":"minecraft:furnace_smelt"}"#;
    let (drops, next) = after("iron_pickaxe", &format!("{smelt},{damage}"));
    assert_eq!((drops[0].item, drops[0].damage), (Item::IRON_NUGGET, 0));
    assert_eq!(next, after("iron_pickaxe", smelt).1);
}

#[test]
fn the_functions_of_the_rewards_at_their_ends() {
    let rolled = |item: &str, function: &str| {
        let table = format!(
            r#"{{"pools":[{{"rolls":1,"entries":[{{"type":"minecraft:item",
            "name":"minecraft:{item}","modifier":[{function}]}}]}}]}}"#
        );
        let loaded = LootTables::load(&[("a:t", &table)], &[]);
        let table = loaded.get("a:t").expect(function);
        table.roll(&Context::default(), &mut LegacyRandom::new(1))
    };
    let damage = |item: &str, damage: &str, add: bool| {
        let function =
            format!(r#"{{"type":"minecraft:set_damage","damage":{damage},"add":{add}}}"#);
        rolled(item, &function)[0].damage
    };
    assert_eq!(damage("shield", "1.0", false), 0);
    assert_eq!(damage("shield", "0.0", false), 336);
    assert_eq!(damage("shield", "0.5", false), 168);
    assert_eq!(damage("shield", "7", false), 0);
    assert_eq!(damage("shield", "-1", false), 336);
    // What is left already is whole on a new one.
    assert_eq!(damage("shield", "0.0", true), 0);
    assert_eq!(damage("stone", "0.5", false), 0);
    let amplifier = |value: i32| {
        let function =
            format!(r#"{{"type":"minecraft:set_ominous_bottle_amplifier","amplifier":{value}}}"#);
        rolled("ominous_bottle", &function)[0].amplifier
    };
    let amplifiers = [-1, 0, 4, 5].map(amplifier);
    assert_eq!(amplifiers, [Some(0), Some(0), Some(4), Some(4)]);
    let set = |item: &str, level: i32| {
        let function = format!(
            r#"{{"type":"minecraft:set_enchantments",
            "enchantments":{{"minecraft:sharpness":{level}}}}}"#
        );
        let drop = rolled(item, &function).remove(0);
        (drop.item, drop.enchantments)
    };
    let sharpness = |level| vec![("minecraft:sharpness", level)];
    assert_eq!(set("book", 2), (Item::ENCHANTED_BOOK, sharpness(2)));
    assert_eq!(set("stick", 300), (Item::STICK, sharpness(255)));
    assert_eq!(set("stick", 0), (Item::STICK, Vec::new()));
    // Both are told of the stack.
    let told = |item: &str, function: &str| rolled(item, function)[0].components().unwrap();
    let worn = r#"{"type":"minecraft:set_damage","damage":0.5}"#;
    let tag = told("shield", worn);
    assert_eq!(tag.get("minecraft:damage"), Some(&Tag::Int(168)));
    let ominous = r#"{"type":"minecraft:set_ominous_bottle_amplifier","amplifier":4}"#;
    let tag = told("ominous_bottle", ominous);
    let amplifier = tag.get("minecraft:ominous_bottle_amplifier");
    assert_eq!(amplifier, Some(&Tag::Int(4)));
    // Neither a constant damage nor what cannot be damaged draws anything.
    let after = |item: &str, before: &str| {
        let level = r#"{"type":"minecraft:set_enchantments","enchantments":
            {"minecraft:sharpness":{"type":"minecraft:uniform","min":1,"max":200}}}"#;
        rolled(item, &format!("{before}{level}"))
            .remove(0)
            .enchantments
    };
    let spread = r#"{"type":"minecraft:set_damage",
        "damage":{"type":"minecraft:uniform","min":0.0,"max":1.0}},"#;
    assert_eq!(after("shield", &format!("{worn},")), after("shield", ""));
    assert_eq!(after("stick", spread), after("stick", ""));
    assert_ne!(after("shield", spread), after("shield", ""));
}
