use blazerod_data::{Block, CustomStat, StatType};
use serde_json::{Value, json};

use super::{Stat, Statistics};

fn jumps() -> Stat {
    Stat::custom(CustomStat::JUMP)
}

#[test]
fn a_file_of_vanilla_is_read_and_written() {
    let file = json!({
        "stats": {
            "minecraft:custom": {"minecraft:jump": 7, "minecraft:walk_one_cm": 3000},
            "minecraft:mined": {"minecraft:stone": 2},
        },
        "DataVersion": blazerod_world::save::DATA_VERSION,
    });
    let stats = Statistics::read(&file.to_string(), 1);
    assert_eq!(stats.get(jumps()), 7);
    let stone = Stat {
        kind: StatType::MINED.id(),
        value: Block::STONE.id(),
    };
    assert_eq!(stats.get(stone), 2);
    let written: Value = serde_json::from_str(&stats.write().unwrap()).unwrap();
    assert_eq!(written, file);
}

#[test]
fn what_is_not_known_is_left_out() {
    let file = r#"{"stats": {"minecraft:custom": {"minecraft:jump": 1, "a:b": 2},
        "a:kind": {"minecraft:jump": 3}, "minecraft:mined": {"a:b": 4}}}"#;
    let written: Value = serde_json::from_str(&Statistics::read(file, 1).write().unwrap()).unwrap();
    assert_eq!(
        written["stats"],
        json!({"minecraft:custom": {"minecraft:jump": 1}})
    );
}

#[test]
fn a_file_which_cannot_be_read_is_left() {
    let mut stats = Statistics::read("not json", 1);
    stats.add(jumps(), 1);
    assert_eq!(stats.write(), None);
    assert_eq!(Statistics::default().write(), None);
}

#[test]
fn a_count_stops_at_the_highest_number_and_is_sent_once_changed() {
    let mut stats = Statistics::default();
    stats.add(jumps(), i32::MAX);
    stats.add(jumps(), 5);
    assert_eq!(stats.take_changed(), [(jumps(), i32::MAX)]);
    assert_eq!(stats.take_changed(), []);
    stats.reset(jumps());
    assert_eq!(stats.take_changed(), [(jumps(), 0)]);
    // What comes from the file is sent at the first request.
    let file = r#"{"stats": {"minecraft:custom": {"minecraft:jump": 2}}}"#;
    let mut read = Statistics::read(file, 1);
    assert_eq!(read.take_changed(), [(jumps(), 2)]);
}
