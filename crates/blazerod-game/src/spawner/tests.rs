use super::{equipment_of, worn};
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_protocol::Identifier;
use blazerod_worldgen::random::LegacyRandom;

use super::{Spawner, entity_of, rules_of};

fn compound(text: &str) -> Compound {
    let units: Vec<u16> = text.encode_utf16().collect();
    let (Tag::Compound(found), _) = snbt::parse_argument(&units, 0).unwrap() else {
        panic!("{text}");
    };
    found
}

fn id(data: &Compound) -> String {
    let id = entity_of(data).unwrap().get("id").unwrap();
    Identifier::from_nbt(id).unwrap().as_str().to_owned()
}

#[test]
fn an_empty_entry_has_the_defaults() {
    let spawner = Spawner::read(&Compound::new());
    let fields = [
        spawner.delay,
        spawner.min_delay,
        spawner.max_delay,
        spawner.count,
        spawner.max_nearby,
        spawner.player_range,
        spawner.range,
    ];
    assert_eq!(fields, [20, 200, 800, 4, 6, 16, 4]);
}

#[test]
fn what_is_written_is_read_the_same() {
    let text = r#"{Delay:7s,MinSpawnDelay:30s,MaxSpawnDelay:40s,SpawnData:{entity:{id:"minecraft:cow"}},SpawnPotentials:[{weight:3,data:{entity:{id:"minecraft:pig"}}}]}"#;
    let mut written = Compound::new();
    Spawner::read(&compound(text)).write(&mut written);
    let mut again = Compound::new();
    Spawner::read(&written).write(&mut again);
    assert_eq!(written, again);
    assert_eq!(written.get("Delay"), Some(&Tag::Short(7)));
    assert!(written.get("SpawnPotentials").is_some());
}

#[test]
fn a_wait_draws_the_delay_then_the_next_by_weight() {
    let text = r#"{SpawnPotentials:[{weight:1,data:{entity:{id:"a"}}},{weight:3,data:{entity:{id:"b"}}}]}"#;
    let mut spawner = Spawner::read(&compound(text));
    let mut random = LegacyRandom::new(1);
    let mut picked = [0; 2];
    for _ in 0..4000 {
        assert!(spawner.wait(&mut random));
        assert!((200..800).contains(&spawner.delay));
        picked[usize::from(id(spawner.next(&mut random)).ends_with(":b"))] += 1;
    }
    assert!((850..1150).contains(&picked[0]), "{picked:?}");
    // Without a spread, the delay is the least, and no weight picks nothing.
    let text = "{MinSpawnDelay:5s,MaxSpawnDelay:5s,SpawnPotentials:[]}";
    let mut spawner = Spawner::read(&compound(text));
    assert!(!spawner.wait(&mut random));
    assert_eq!(spawner.delay, 5);
}

#[test]
fn light_limits_are_one_number_or_two_within_the_levels() {
    let limits = |text: &str| {
        let data = compound(&format!("{{custom_spawn_rules:{text}}}"));
        rules_of(&data).map(|rules| (rules.block_light, rules.sky_light))
    };
    assert_eq!(limits("{}"), Some((0..=15, 0..=15)));
    let both = "{block_light_limit:7,sky_light_limit:[1,9]}";
    assert_eq!(limits(both), Some((7..=7, 1..=9)));
    let named = "{block_light_limit:{min_inclusive:2,max_inclusive:3}}";
    assert_eq!(limits(named), Some((2..=3, 0..=15)));
    // One which does not parse counts as absent; one out of the levels spoils the rules.
    assert_eq!(limits("{block_light_limit:[9,1]}"), Some((0..=15, 0..=15)));
    assert_eq!(limits("{sky_light_limit:16}"), None);
    assert_eq!(rules_of(&Compound::new()), None);
}

#[test]
fn a_spawn_data_without_a_list_is_the_list_and_a_placed_spawner_has_none() {
    let mut random = LegacyRandom::new(1);
    let mut alone = Spawner::read(&compound(r#"{SpawnData:{entity:{id:"a"}}}"#));
    assert!(alone.wait(&mut random));
    let mut written = Compound::new();
    alone.write(&mut written);
    assert_eq!(written.get("SpawnPotentials"), None);
    let mut placed = Spawner::read(&Compound::new());
    assert!(!placed.wait(&mut random));
    let mut written = Compound::new();
    placed.write(&mut written);
    assert_eq!(written.get("SpawnPotentials"), Some(&Tag::List(Vec::new())));
}

#[test]
fn each_of_what_is_drawn_goes_to_a_slot_of_its_own() {
    let of = |item, count| crate::crafting::stack(item, count, None);
    let drawn = vec![
        of(blazerod_data::Item::DIAMOND_HELMET, 1),
        of(blazerod_data::Item::IRON_HELMET, 1),
        of(blazerod_data::Item::STICK, 3),
        of(blazerod_data::Item::IRON_SWORD, 1),
        of(blazerod_data::Item::LEATHER_BOOTS, 2),
        of(blazerod_data::Item::SHIELD, 1),
        of(blazerod_data::Item::WOLF_ARMOR, 2),
        of(blazerod_data::Item::SADDLE, 2),
    ];
    let worn: Vec<_> = worn(drawn)
        .into_iter()
        .map(|(slot, stack)| (slot, stack.kind.item, stack.count))
        .collect();
    let expected = [
        ("head", blazerod_data::Item::DIAMOND_HELMET, 1),
        ("mainhand", blazerod_data::Item::STICK, 3),
        ("feet", blazerod_data::Item::LEATHER_BOOTS, 1),
        ("offhand", blazerod_data::Item::SHIELD, 1),
        ("body", blazerod_data::Item::WOLF_ARMOR, 1),
        ("saddle", blazerod_data::Item::SADDLE, 1),
    ];
    assert_eq!(worn, expected);
}

#[test]
fn a_spawn_data_says_its_table_and_its_drop_chances() {
    let data = |chances: Option<Tag>| {
        let mut equipment = Compound::new();
        equipment.insert("loot_table", Tag::String("equipment/trial_chamber".into()));
        if let Some(chances) = chances {
            equipment.insert("slot_drop_chances", chances);
        }
        let mut data = Compound::new();
        data.insert("equipment", Tag::Compound(equipment));
        data
    };
    let (table, chances) = equipment_of(&data(None)).unwrap();
    assert_eq!(table, "minecraft:equipment/trial_chamber");
    assert!(chances.is_empty());
    let all = equipment_of(&data(Some(Tag::Float(0.5)))).unwrap().1;
    assert_eq!(all.len(), 8);
    assert!(all.iter().all(|&(_, chance)| chance == 0.5));
    let mut each = Compound::new();
    each.insert("head", Tag::Float(1.0));
    let one = equipment_of(&data(Some(Tag::Compound(each)))).unwrap().1;
    assert_eq!(one, [("head", 1.0)]);
    assert_eq!(equipment_of(&Compound::new()), None);
    let mut empty = Compound::new();
    empty.insert("equipment", Tag::Compound(Compound::new()));
    assert_eq!(equipment_of(&empty), None);
}
