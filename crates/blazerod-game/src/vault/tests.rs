use super::*;

fn entry(key: &str, value: Compound) -> Compound {
    let mut entry = Compound::new();
    entry.insert(key, Tag::Compound(value));
    entry
}

fn config(fields: &[(&str, Tag)]) -> Config {
    let mut config = Compound::new();
    for (key, value) in fields {
        config.insert(*key, value.clone());
    }
    Config::read(&entry("config", config))
}

#[test]
fn a_config_is_read_whole_or_left_as_by_default() {
    assert_eq!(Config::read(&Compound::new()), Config::default());
    let named = |name: &str| Tag::String(name.into());
    let read = config(&[
        ("loot_table", named("blocks/dirt")),
        ("activation_range", Tag::Double(5.0)),
        ("deactivation_range", Tag::Double(5.0)),
        ("override_loot_table_to_display", named("blocks/sand")),
    ]);
    assert_eq!(read.table, "minecraft:blocks/dirt");
    assert_eq!(read.display.as_deref(), Some("minecraft:blocks/sand"));
    assert_eq!((read.activation, read.deactivation), (5.0, 5.0));
    assert_eq!(read.key, None);
    let wrong = config(&[("activation_range", Tag::Double(4.6))]);
    assert_eq!(wrong, Config::default());
}

#[test]
fn what_it_keeps_is_read_back_as_written() {
    let mut data = Data {
        shown: Some(Stack::plain(Item::APPLE, 2)),
        connected: vec![3, 9],
        particles: Some(6.0),
        rewarded: vec![u128::MAX, 1],
        resumes_at: 1 << 40,
        eject: vec![Stack::plain(Item::DIRT, 1), Stack::plain(Item::STICK, 5)],
        ejections: 3,
    };
    let mut entry = Compound::new();
    data.write(&mut entry);
    assert_eq!(resumes_at(&entry), 1 << 40);
    let read = Data::read(&entry);
    assert_eq!(format!("{read:?}"), format!("{data:?}"));
    // The default range is not written.
    data.particles = Some(DEACTIVATION);
    data.write(&mut entry);
    assert_eq!(Data::read(&entry).particles, None);
    // With nothing to keep, both are there and empty.
    Data::default().write(&mut entry);
    for key in ["shared_data", "server_data"] {
        assert_eq!(entry.get(key), Some(&Tag::Compound(Compound::new())));
    }
}

#[test]
fn the_oldest_rewarded_player_is_forgotten_past_the_hundred_and_twenty_eighth() {
    let mut data = Data::default();
    for player in 0..128 {
        data.reward(player);
    }
    data.reward(5);
    assert!(data.has_rewarded(0));
    data.reward(128);
    assert!(!data.has_rewarded(0));
    assert!(data.has_rewarded(1) && data.has_rewarded(128));
}

#[test]
fn the_pitch_rises_from_the_first_stack_to_the_last() {
    let progress = |left: usize, ejections| {
        let data = Data {
            eject: vec![Stack::plain(Item::DIRT, 1); left],
            ejections,
            ..Data::default()
        };
        data.progress()
    };
    assert_eq!(progress(1, 1), 1.0);
    assert_eq!(progress(3, 3), 0.0);
    assert_eq!(progress(2, 3), 0.5);
    assert_eq!(progress(1, 3), 1.0);
}
