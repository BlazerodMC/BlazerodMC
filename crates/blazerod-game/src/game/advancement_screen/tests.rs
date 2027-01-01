use std::sync::Arc;

use blazerod_data::Item;
use blazerod_protocol::play::Clientbound;

use crate::advancements::Advancements;
use crate::advancements::tree::{TREE, visible};
use crate::game::movement::tests::packets;
use crate::game::tests::{advance, game, join};
use crate::game::{Arrival, Game};

/// The names of the advancements of each packet, with each criterion of those with progress.
type Told = (bool, Vec<String>, Vec<(String, Vec<(String, Option<i64>)>)>);

fn told(game: &mut Game, player: i32) -> Vec<Told> {
    let packets = packets(game, player);
    let sent = packets.iter().filter_map(|packet| match packet {
        Clientbound::UpdateAdvancements(sent) => {
            assert!(sent.show && sent.removed.0.is_empty());
            let added = sent.added.0.iter().map(|one| one.id.as_str().to_owned());
            let progress = sent.progress.0.iter().map(|one| {
                let criteria = one.criteria.0.iter();
                let criteria = criteria.map(|(name, at)| (name.0.to_string(), *at));
                (one.id.as_str().to_owned(), criteria.collect())
            });
            Some((sent.reset, added.collect(), progress.collect()))
        }
        _ => None,
    });
    sent.collect()
}

const ROOT_DONE: &str = r#"{"minecraft:story/root":{"criteria":
    {"crafting_table":"2026-01-02 03:04:05 +0100"},"done":true}}"#;

/// A player whose file says this joins, leaves and joins again: told the same each time.
#[test]
fn every_join_empties_the_screen_and_tells_all_it_shows() {
    let mut game = game();
    let first = join(&mut game, 1);
    advance(&mut game);
    assert_eq!(told(&mut game, first), [(true, vec![], vec![])]);

    let (uuid, mut player) = game.leave(first).unwrap();
    player.advancements = Arc::new(Advancements::read(ROOT_DONE, uuid));
    let arrival = |player| Arrival {
        player,
        uuid,
        name: "p".to_owned(),
        properties: Default::default(),
        client: crate::game::tests::client(0),
        latency: 0,
        transferred: false,
    };
    let second = game.join(arrival(player)).unwrap();
    let seen = told(&mut game, second);
    let [(reset, added, progress)] = &seen[..] else {
        panic!("{seen:?}");
    };
    assert!(reset);
    // The root, and what is at most two below it.
    let expected = [
        "minecraft:story/iron_tools",
        "minecraft:story/mine_stone",
        "minecraft:story/root",
        "minecraft:story/upgrade_tools",
    ];
    let mut names = added.clone();
    names.sort();
    assert!(
        !names.contains(&"minecraft:story/iron_tools".to_owned()),
        "{names:?}"
    );
    assert_eq!(names, &expected[1..]);
    let at = 1_767_319_445_000;
    let root = ("crafting_table".to_owned(), Some(at));
    assert_eq!(progress, &[("minecraft:story/root".to_owned(), vec![root])]);

    let (_, player) = game.leave(second).unwrap();
    let third = game.join(arrival(player)).unwrap();
    assert_eq!(told(&mut game, third), seen);
}

/// The layout against what vanilla's `TreeNodePosition` gives for the same brothers in the
/// same order.
#[test]
fn every_advancement_stands_where_vanilla_places_it() {
    let places = include_str!("../../advancements/places.txt");
    assert_eq!(places.lines().count(), TREE.len());
    assert_eq!(TREE.len(), 127);
    for line in places.lines() {
        let mut parts = line.split(' ');
        let name = parts.next().unwrap();
        let at: [f32; 2] = std::array::from_fn(|_| parts.next().unwrap().parse().unwrap());
        let node = TREE.iter().find(|node| node.id == name).expect(name);
        assert_eq!(node.at, at, "{name}");
    }
}

/// Every one is read whole: a title, a description, an icon, requirements and a parent.
#[test]
fn every_advancement_is_read_whole() {
    let roots = TREE.iter().filter(|node| node.parent.is_none()).count();
    assert_eq!(roots, 5);
    for node in TREE.iter() {
        let display = node.display.as_ref().expect(node.id);
        assert!(
            display.title.len() > 4 && display.description.len() > 4,
            "{}",
            node.id
        );
        assert!(display.icon.kind.item != Item::AIR, "{}", node.id);
        assert!(!node.requirements.is_empty(), "{}", node.id);
        assert_eq!(
            display.background.is_some(),
            node.parent.is_none(),
            "{}",
            node.id
        );
    }
}

/// `AdvancementVisibilityEvaluator`: done ones and those up to them, two below a done one,
/// and a hidden one only once it or one below it is done.
#[test]
fn what_shows_depends_on_what_is_done() {
    let at = |name: &str| TREE.iter().position(|node| node.id == name).expect(name);
    let shown = |done: &[&str]| {
        let mut mask = vec![false; TREE.len()];
        for name in done {
            mask[at(name)] = true;
        }
        let shown = visible(&TREE, &mask);
        move |name: &str| shown[at(name)]
    };
    assert!(!shown(&[])("minecraft:story/root"));
    // A done leaf shows the way up to the root, and nothing two away from the root alone.
    let deep = shown(&["minecraft:story/iron_tools"]);
    for name in [
        "root",
        "mine_stone",
        "upgrade_tools",
        "iron_tools",
        "mine_diamond",
    ] {
        assert!(deep(&format!("minecraft:story/{name}")), "{name}");
    }
    assert!(!deep("minecraft:nether/root"));

    let hidden = TREE
        .iter()
        .find(|node| node.display.as_ref().unwrap().hidden);
    let hidden = hidden.expect("a hidden one");
    let parent = TREE[hidden.parent.unwrap()].id;
    assert!(!shown(&[parent])(hidden.id));
    assert!(shown(&[hidden.id])(hidden.id));
}

#[test]
fn requirements_need_one_of_each_group() {
    let node = TREE
        .iter()
        .find(|node| node.requirements.len() > 1)
        .expect("several groups");
    let first: Vec<&str> = node
        .requirements
        .iter()
        .map(|group| group[0].as_str())
        .collect();
    assert!(node.done(|one| first.contains(&one)));
    assert!(!node.done(|one| first[1..].contains(&one)));
    assert!(!node.done(|_| false));
}
