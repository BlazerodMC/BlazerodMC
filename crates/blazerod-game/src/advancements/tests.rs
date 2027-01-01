use std::time::SystemTime;

use blazerod_data::recipes::{BOOK, book_index};
use serde_json::Value;

use super::*;

fn date(_: SystemTime) -> String {
    "2026-01-02 03:04:05 +0000".to_owned()
}

fn recipe(name: &str) -> u16 {
    book_index(&format!("minecraft:{name}")).unwrap()
}

fn written(advancements: &Advancements) -> Value {
    serde_json::from_str(&advancements.write(date).expect("a file")).unwrap()
}

#[test]
fn an_earned_advancement_is_written_as_vanilla_writes_it_and_read_back() {
    let mut advancements = Advancements::default();
    assert_eq!(advancements.write(date), None);
    let cauldron = recipe("cauldron");
    assert!(!advancements.has(cauldron));
    advancements.earn(cauldron);
    assert!(advancements.has(cauldron));
    let file = written(&advancements);
    let entry = &file["minecraft:recipes/brewing/cauldron"];
    let expected = json!({
        "criteria": {"has_the_recipe": "2026-01-02 03:04:05 +0000"},
        "done": true,
    });
    assert_eq!(entry, &expected);
    assert_eq!(file["DataVersion"], DATA_VERSION);
    let read = Advancements::read(&file.to_string(), 1);
    assert!(read.has(cauldron));
    assert!(!read.has(recipe("bucket")));
    assert_eq!(read.write(date), None);
}

/// Any criterion completes a recipe advancement; what else the file holds stays as it was.
#[test]
fn a_file_of_vanilla_is_kept_whole() {
    let file = json!({
        "minecraft:recipes/brewing/cauldron": {
            "criteria": {"has_water_bucket": "2020-05-05 05:05:05 +0200"},
            "done": true,
        },
        "minecraft:story/root": {"criteria": {}, "done": false},
        "example:of/a_pack": {"criteria": {"x": "y"}, "done": true},
        "DataVersion": 4000,
    });
    let mut advancements = Advancements::read(&file.to_string(), 1);
    assert!(advancements.has(recipe("cauldron")));
    advancements.earn(recipe("bucket"));
    let new = written(&advancements);
    for (name, entry) in file.as_object().unwrap() {
        assert_eq!(&new[name], entry, "{name}");
    }
    assert_eq!(new.as_object().unwrap().len(), 5);
}

/// An advancement without any criterion met is not done.
#[test]
fn an_advancement_with_no_criterion_is_not_done() {
    let file = json!({"minecraft:recipes/brewing/cauldron": {"criteria": {}, "done": false}});
    let advancements = Advancements::read(&file.to_string(), 1);
    assert!(!advancements.has(recipe("cauldron")));
}

#[test]
fn a_file_which_cannot_be_read_is_not_written_over() {
    for text in ["", "{", "[]", "3"] {
        let mut advancements = Advancements::read(text, 1);
        advancements.earn(recipe("cauldron"));
        assert!(advancements.has(recipe("cauldron")), "{text}");
        assert_eq!(advancements.write(date), None, "{text}");
    }
}

/// What the file is keyed by: one advancement for each recipe which has one.
#[test]
fn every_advancement_names_its_recipe() {
    let named = (0..u16::try_from(BOOK.len()).unwrap()).filter_map(advancement);
    let names: std::collections::BTreeSet<_> = named.collect();
    assert_eq!(names.len(), 1791);
    assert!(
        names
            .iter()
            .all(|name| name.starts_with("minecraft:recipes/"))
    );
}

/// The dates of the file, to the millisecond, with their zones; what is not one is none.
#[test]
fn a_date_of_the_file_is_read() {
    let read = |date: &str| {
        let file = format!(r#"{{"a":{{"criteria":{{"c":"{date}"}}}}}}"#);
        Advancements::read(&file, 1).met("a", "c")
    };
    assert_eq!(read("1970-01-01 00:00:00 +0000"), Some(0));
    assert_eq!(read("2000-03-01 00:00:00 +0000"), Some(951_868_800_000));
    assert_eq!(read("2000-02-29 23:59:59 +0000"), Some(951_868_799_000));
    assert_eq!(read("2026-01-02 03:04:05 +0100"), Some(1_767_319_445_000));
    assert_eq!(read("2026-01-02 03:04:05 -0230"), Some(1_767_332_045_000));
    for bad in [
        "2026-13-01 00:00:00 +0000",
        "2026-00-01 00:00:00 +0000",
        "2026-01-01 24:00:00 +0000",
        "2026-01-01 00:00:00",
        "2026-01-01 00:00:00 0000",
        "2026-01-01 00:00:00 +00",
        "2026-01-01 00:00:00 +0000 x",
        "yesterday",
        "",
    ] {
        assert_eq!(read(bad), None, "{bad}");
    }
}
