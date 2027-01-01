//! `/advancement`: what it changes, what the client, the chat and the file are told.

use blazerod_protocol::play::Clientbound;

use crate::advancements::tree::VANILLA as TREE;
use crate::game::Game;
use crate::game::movement::tests::packets;
use crate::game::tests::{advance, game, join};

fn run(game: &mut Game, line: &str) -> String {
    game.run_console(line, true).lines.join("\n")
}

/// What the player is sent of the screen: reset, added, removed, and the met criteria.
type Told = (bool, Vec<String>, Vec<String>, Vec<(String, usize)>);

fn told(sent: &[Clientbound]) -> Vec<Told> {
    let screens = sent.iter().filter_map(|packet| match packet {
        Clientbound::UpdateAdvancements(sent) => {
            let added = sent.added.0.iter().map(|one| one.id.as_str().to_owned());
            let removed = sent.removed.0.iter().map(|one| one.as_str().to_owned());
            let progress = sent.progress.0.iter().map(|one| {
                let met = one.criteria.0.iter().filter(|one| one.1.is_some()).count();
                (one.id.as_str().to_owned(), met)
            });
            let mut added: Vec<String> = added.collect();
            let mut removed: Vec<String> = removed.collect();
            added.sort();
            removed.sort();
            Some((sent.reset, added, removed, progress.collect()))
        }
        _ => None,
    });
    screens.collect()
}

fn chat(sent: &[Clientbound]) -> Vec<String> {
    let said = sent.iter().filter_map(|packet| match packet {
        Clientbound::SystemChat(chat) => Some(format!("{chat:?}")),
        _ => None,
    });
    said.collect()
}

/// What the player is sent up to the end of their next tick.
fn sent(game: &mut Game, id: i32) -> Vec<Clientbound> {
    game.tick();
    packets(game, id)
}

fn player() -> (Game, i32) {
    let mut game = game();
    let id = join(&mut game, 1);
    advance(&mut game);
    game.tick();
    packets(&mut game, id);
    (game, id)
}

fn file(game: &Game, id: i32) -> Option<String> {
    let advancements = &game.players[&id].player.advancements;
    advancements.write(|_| "2026-01-02 03:04:05 +0000".to_owned())
}

#[test]
fn a_grant_shows_the_tree_tells_the_chat_and_goes_to_the_file() {
    let (mut game, id) = player();
    assert_eq!(file(&game, id), None);
    let said = run(&mut game, "advancement grant p1 only minecraft:story/root");
    assert!(
        said.contains("advancement") || said.contains("p1"),
        "{said}"
    );
    let packets = sent(&mut game, id);
    let [(reset, added, removed, met)] = &told(&packets)[..] else {
        panic!("one packet: {packets:?}");
    };
    assert!(!reset && removed.is_empty());
    let shown = ["mine_stone", "root", "upgrade_tools"];
    assert_eq!(added, &shown.map(|name| format!("minecraft:story/{name}")));
    assert_eq!(met, &[("minecraft:story/root".to_owned(), 1)]);
    let announced = chat(&packets);
    let found = announced
        .iter()
        .filter(|one| one.contains("chat.type.advancement."));
    // The root of a tab is not announced.
    assert_eq!(found.count(), 0, "{announced:?}");
    let written = file(&game, id).expect("a file");
    let written: serde_json::Value = serde_json::from_str(&written).unwrap();
    let root = &written["minecraft:story/root"];
    assert_eq!(root["done"], true);
    assert_eq!(
        root["criteria"]["crafting_table"],
        "2026-01-02 03:04:05 +0000"
    );

    run(
        &mut game,
        "advancement grant p1 only minecraft:story/mine_stone",
    );
    let packets = sent(&mut game, id);
    let announced = chat(&packets);
    let found = announced
        .iter()
        .filter(|one| one.contains("chat.type.advancement.task"));
    assert_eq!(found.count(), 1, "{announced:?}");
    // What was there is not added again, and what comes into view is.
    let [(_, added, _, met)] = &told(&packets)[..] else {
        panic!("one packet");
    };
    assert_eq!(added, &["minecraft:story/iron_tools".to_owned()]);
    assert_eq!(met, &[("minecraft:story/mine_stone".to_owned(), 1)]);
}

#[test]
fn a_second_grant_fails_and_says_nothing_more() {
    let (mut game, id) = player();
    run(
        &mut game,
        "advancement grant p1 only minecraft:story/mine_stone",
    );
    sent(&mut game, id);
    let said = run(
        &mut game,
        "advancement grant p1 only minecraft:story/mine_stone",
    );
    assert!(said.contains("fail") || said.contains("ouldn"), "{said}");
    let packets = sent(&mut game, id);
    assert!(told(&packets).is_empty() && chat(&packets).is_empty(), "{packets:?}");
}

#[test]
fn a_revoke_takes_it_out_of_view_and_out_of_the_file() {
    let (mut game, id) = player();
    run(&mut game, "advancement grant p1 only minecraft:story/root");
    sent(&mut game, id);
    run(&mut game, "advancement revoke p1 only minecraft:story/root");
    let packets = sent(&mut game, id);
    let [(reset, added, removed, _)] = &told(&packets)[..] else {
        panic!("one packet: {packets:?}");
    };
    assert!(!reset && added.is_empty());
    assert_eq!(removed.len(), 3);
    let written = file(&game, id).expect("a file");
    assert!(!written.contains("story/root"), "{written}");
}

/// `from`, `until`, `through` and one criterion of several.
#[test]
fn the_modes_name_the_branch() {
    let (mut game, id) = player();
    let done = |game: &Game, name: &str| {
        let node = TREE
            .iter()
            .find(|node| node.id == format!("minecraft:story/{name}"));
        let node = node.expect(name);
        let mine = &game.players[&id].player.advancements;
        node.done(|one| mine.met(&node.id, one).is_some())
    };
    run(
        &mut game,
        "advancement grant p1 until minecraft:story/upgrade_tools",
    );
    assert!(done(&game, "root") && done(&game, "mine_stone") && done(&game, "upgrade_tools"));
    assert!(!done(&game, "iron_tools"));
    run(&mut game, "advancement revoke p1 everything");
    assert!(!done(&game, "root"));
    run(
        &mut game,
        "advancement grant p1 from minecraft:story/upgrade_tools",
    );
    assert!(done(&game, "upgrade_tools") && done(&game, "iron_tools"));
    assert!(!done(&game, "root"));
    run(&mut game, "advancement revoke p1 everything");
    run(
        &mut game,
        "advancement grant p1 through minecraft:story/upgrade_tools",
    );
    assert!(done(&game, "root") && done(&game, "iron_tools"));
    assert!(!done(&game, "deflect_arrow"));
}

#[test]
fn a_criterion_is_granted_alone_and_an_unknown_one_refused() {
    let (mut game, id) = player();
    let node = TREE
        .iter()
        .find(|node| node.requirements.len() > 1)
        .expect("several groups");
    let first = node.requirements[0][0].clone();
    run(
        &mut game,
        &format!("advancement grant p1 only {} {first}", node.id),
    );
    let mine = &game.players[&id].player.advancements;
    assert!(mine.met(&node.id, &first).is_some());
    assert!(!node.done(|one| mine.met(&node.id, one).is_some()));
    let said = run(
        &mut game,
        &format!("advancement grant p1 only {} nothing", node.id),
    );
    assert!(said.contains("criteri"), "{said}");
}

#[test]
fn the_gamerule_keeps_the_chat_quiet() {
    let (mut game, id) = player();
    run(&mut game, "gamerule show_advancement_messages false");
    sent(&mut game, id);
    run(
        &mut game,
        "advancement grant p1 only minecraft:story/mine_stone",
    );
    let packets = sent(&mut game, id);
    assert!(
        chat(&packets)
            .iter()
            .all(|one| !one.contains("chat.type.advancement."))
    );
    assert_eq!(told(&packets).len(), 1);
}

/// What several commands change between two ticks goes in one packet.
#[test]
fn a_tick_gathers_its_changes() {
    let (mut game, id) = player();
    run(&mut game, "advancement grant p1 only minecraft:story/root");
    run(
        &mut game,
        "advancement grant p1 only minecraft:story/mine_stone",
    );
    // Nothing of the screen before the tick.
    assert!(told(&packets(&mut game, id)).is_empty());
    let seen = told(&sent(&mut game, id));
    let [(reset, added, _, met)] = &seen[..] else {
        panic!("one packet: {seen:?}");
    };
    assert!(!reset);
    assert_eq!(added.len(), 4);
    assert_eq!(met.iter().filter(|one| one.1 == 1).count(), 2);
    assert!(told(&sent(&mut game, id)).is_empty());
}

/// What the advancement rewards comes when it is done, once.
#[test]
fn a_done_advancement_gives_its_experience() {
    let (mut game, id) = player();
    let node = game
        .advancement_tree
        .iter()
        .find(|node| node.experience != 0)
        .expect("one with a reward");
    let (name, points) = (node.id.clone(), node.experience);
    let total = |game: &Game| game.players[&id].player.xp_total;
    let before = total(&game);
    run(&mut game, &format!("advancement grant p1 only {name}"));
    assert_eq!(total(&game) - before, points);
    run(&mut game, &format!("advancement grant p1 only {name}"));
    assert_eq!(total(&game) - before, points);
}
