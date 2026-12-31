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
