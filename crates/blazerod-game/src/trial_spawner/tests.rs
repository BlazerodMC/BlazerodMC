use super::*;

fn text(value: &str) -> Tag {
    Tag::String(value.into())
}

fn ids(potentials: &[(i32, Compound)]) -> Vec<(i32, String)> {
    let id = |data: &Compound| creature(data).unwrap().as_str().to_owned();
    potentials.iter().map(|p| (p.0, id(&p.1))).collect()
}

#[test]
fn a_config_is_named_or_written_in_the_entry() {
    let mut entry = Compound::new();
    assert!(potentials(&entry, false).is_empty());
    entry.insert("normal_config", text("trial_chamber/breeze/normal"));
    let breeze = [(1, "minecraft:breeze".to_owned())];
    assert_eq!(ids(&potentials(&entry, false)), breeze);
    assert!(potentials(&entry, true).is_empty());
    let mut entity = Compound::new();
    entity.insert("id", text("minecraft:zombie"));
    let mut data = Compound::new();
    data.insert("entity", Tag::Compound(entity));
    let potential = |weight: i32| {
        let mut potential = Compound::new();
        potential.insert("weight", Tag::Int(weight));
        potential.insert("data", Tag::Compound(data.clone()));
        Tag::Compound(potential)
    };
    let mut config = Compound::new();
    let listed = Tag::List(vec![potential(-1), potential(0), potential(3)]);
    config.insert("spawn_potentials", listed);
    entry.insert("ominous_config", Tag::Compound(config));
    let zombie = |weight| (weight, "minecraft:zombie".to_owned());
    assert_eq!(ids(&potentials(&entry, true)), [zombie(0), zombie(3)]);
}

#[test]
fn the_range_is_from_1_to_128_and_14_without() {
    let range = |value: i32| {
        let mut entry = Compound::new();
        entry.insert("required_player_range", Tag::Int(value));
        player_range(&entry)
    };
    assert_eq!(player_range(&Compound::new()), 14);
    assert_eq!([0, 1, 128, 129].map(range), [14, 1, 128, 14]);
}

#[test]
fn what_it_keeps_is_read_back_and_the_rest_left_alone() {
    let mut entry = Compound::new();
    entry.insert("normal_config", text("trial_chamber/breeze/normal"));
    let mut next = Compound::new();
    next.insert("entity", Tag::Compound(Compound::new()));
    let data = Data {
        players: vec![2, u128::MAX],
        next: Some(next),
        spawns_at: 1 << 40,
        mobs: vec![3, 5],
        total: 6,
        cooldown_ends_at: 1 << 41,
        ejecting: Some("minecraft:blocks/dirt".to_owned()),
    };
    data.write(&mut entry);
    assert_eq!(Data::read(&entry), data);
    Data::default().write(&mut entry);
    assert_eq!(entry.len(), 1);
    assert_eq!(
        entry.get("normal_config"),
        Some(&text("trial_chamber/breeze/normal"))
    );
}

#[test]
fn the_time_of_the_next_creature_is_sent_while_it_makes_them() {
    let mut entry = Compound::new();
    let data = Data {
        spawns_at: 90,
        ..Data::default()
    };
    data.write(&mut entry);
    let block = blazerod_data::Block::TRIAL_SPAWNER.default_state();
    assert!(update_tag(block, &entry).is_empty());
    let active = block
        .set(properties::TRIAL_SPAWNER_STATE, TrialSpawnerState::Active)
        .unwrap();
    let sent = update_tag(active, &entry);
    assert_eq!(sent.get("next_mob_spawns_at"), Some(&Tag::Long(90)));
    assert_eq!(sent.len(), 1);
    // Even when none is set.
    let empty = update_tag(active, &Compound::new());
    assert_eq!(empty.get("next_mob_spawns_at"), Some(&Tag::Long(0)));
}

#[test]
fn the_waves_of_a_config_grow_with_the_players() {
    let entry = |fields: &[(&str, f32)]| {
        let mut config = Compound::new();
        for &(key, value) in fields {
            config.insert(key, Tag::Float(value));
        }
        let mut entry = Compound::new();
        entry.insert("normal_config", Tag::Compound(config));
        entry
    };
    let counts = |entry: &Compound| {
        let waves = Waves::read(entry, false);
        let all = [waves.total(0), waves.total(3)];
        let at_once = [waves.at_once(0), waves.at_once(3)];
        (waves.spawn_range, waves.between, all, at_once)
    };
    assert_eq!(counts(&Compound::new()), (4, 40, [6, 12], [2, 5]));
    let given = entry(&[
        ("spawn_range", 128.0),
        ("ticks_between_spawn", 0.0),
        ("total_mobs", 2.5),
        ("total_mobs_added_per_player", 0.5),
        ("simultaneous_mobs", 1.5),
        ("simultaneous_mobs_added_per_player", 0.5),
    ]);
    assert_eq!(counts(&given), (128, 0, [2, 4], [1, 3]));
    let wrong = entry(&[
        ("spawn_range", 129.0),
        ("ticks_between_spawn", -1.0),
        ("total_mobs", -1.0),
        ("total_mobs_added_per_player", -1.0),
        ("simultaneous_mobs", -1.0),
        ("simultaneous_mobs_added_per_player", -1.0),
    ]);
    assert_eq!(counts(&wrong), (4, 40, [6, 12], [2, 5]));
    assert_eq!(
        Waves::read(&entry(&[("spawn_range", 0.0)]), false).spawn_range,
        4
    );
}

#[test]
fn the_cooldown_is_half_an_hour_unless_said() {
    let length = |value: i32| {
        let mut entry = Compound::new();
        entry.insert("target_cooldown_length", Tag::Int(value));
        cooldown_length(&entry)
    };
    assert_eq!(cooldown_length(&Compound::new()), 36000);
    assert_eq!([-1, 0, 7].map(length), [36000, 0, 7]);
}

#[test]
fn a_config_without_rewards_gives_those_of_a_trial_chamber() {
    let chamber = |of| (1, format!("minecraft:spawners/trial_chamber/{of}"));
    let mut entry = Compound::new();
    assert_eq!(
        rewards(&entry, false),
        [chamber("consumables"), chamber("key")]
    );
    let reward = |table: &str, weight: i32| {
        let mut reward = Compound::new();
        reward.insert("data", text(table));
        reward.insert("weight", Tag::Int(weight));
        Tag::Compound(reward)
    };
    let mut config = Compound::new();
    let list = vec![
        reward("blocks/dirt", 0),
        reward("blocks/stone", -1),
        reward("a:b", 3),
    ];
    config.insert("loot_tables_to_eject", Tag::List(list));
    entry.insert("ominous_config", Tag::Compound(config));
    let listed = [
        (0, "minecraft:blocks/dirt".to_owned()),
        (3, "a:b".to_owned()),
    ];
    assert_eq!(rewards(&entry, true), listed);
    let mut config = Compound::new();
    config.insert("loot_tables_to_eject", Tag::List(Vec::new()));
    entry.insert("normal_config", Tag::Compound(config));
    assert!(rewards(&entry, false).is_empty());
}

#[test]
fn a_spawn_egg_leaves_the_table_being_thrown_out() {
    let mut entry = Compound::new();
    let table = Tag::String("minecraft:blocks/dirt".into());
    entry.insert("ejecting_loot_table", table);
    let mut zombie = Compound::new();
    zombie.insert("id", Tag::String("minecraft:zombie".into()));
    override_entity(&mut entry, zombie);
    let kept = Data::read(&entry).ejecting;
    assert_eq!(kept.as_deref(), Some("minecraft:blocks/dirt"));
}
