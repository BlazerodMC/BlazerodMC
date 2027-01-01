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
            let mut progress: Vec<(String, usize)> = progress.collect();
            added.sort();
            removed.sort();
            progress.sort();
            Some((sent.reset, added, removed, progress))
        }
        _ => None,
    });
    screens.collect()
}

fn chat(sent: &[Clientbound]) -> Vec<String> {
    let said = sent.iter().filter_map(|packet| match packet {
        Clientbound::SystemChat(chat) => {
            let read = blazerod_nbt::read_network(chat.content.0, u64::MAX);
            let tag = read.expect("a text").0.expect("a text");
            Some(blazerod_nbt::snbt::to_string(&tag))
        }
        _ => None,
    });
    said.collect()
}

/// What the player is sent up to the end of their next tick.
fn sent(game: &mut Game, id: i32) -> Vec<Clientbound<'_>> {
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
    // The recipes are in the file already: no advancement of a tab is.
    assert!(
        !file(&game, id)
            .unwrap_or_default()
            .contains("minecraft:story/")
    );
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
    // The progress of each one which comes into view, and only the root has one criterion met.
    let met_of = |name: &str, count| (format!("minecraft:story/{name}"), count);
    let expected = [
        met_of("mine_stone", 0),
        met_of("root", 1),
        met_of("upgrade_tools", 0),
    ];
    assert_eq!(met, &expected);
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
    assert_eq!(added, &["minecraft:story/smelt_iron".to_owned()]);
    let expected = [met_of("mine_stone", 1), met_of("smelt_iron", 0)];
    assert_eq!(met, &expected);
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
    assert!(
        told(&packets).is_empty() && chat(&packets).is_empty(),
        "{packets:?}"
    );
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
    // Those above it, and all below: the shield is four steps down, the other tabs are not.
    assert!(done(&game, "root") && done(&game, "iron_tools") && done(&game, "deflect_arrow"));
    let mine = &game.players[&id].player.advancements;
    let nether = TREE
        .iter()
        .find(|node| node.id == "minecraft:nether/root")
        .expect("nether");
    assert!(!nether.done(|one| mine.met(&nether.id, one).is_some()));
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

/// A target in another dimension is given it, told with the others and counted.
#[test]
fn a_player_in_the_nether_is_given_it_too() {
    let (mut game, id) = player();
    assert!(game.open_dimension("minecraft:the_nether"));
    let there = "execute in minecraft:the_nether run tp p1 0 40 0";
    game.run_console(there, true);
    assert_eq!(game.elsewhere(id), Some(1));
    let points = |game: &mut Game| {
        let total = game.in_level(1, |game| game.players[&id].player.xp_total);
        total.unwrap()
    };
    let node = game
        .advancement_tree
        .iter()
        .find(|node| node.experience != 0)
        .expect("one with a reward");
    let (name, reward) = (node.id.clone(), node.experience);
    let before = points(&mut game);
    let said = run(&mut game, &format!("advancement grant p1 only {name}"));
    assert!(said.contains("Granted the advancement"), "{said}");
    assert!(said.contains("] to p1"), "{said}");
    assert_eq!(points(&mut game) - before, reward);
}

/// `grant everything` shows no toast, and what waited before it keeps its own.
#[test]
fn everything_granted_at_once_shows_no_toast() {
    let (mut game, id) = player();
    run(&mut game, "advancement grant p1 only minecraft:story/root");
    run(&mut game, "advancement grant p1 everything");
    let shows = |packets: &[Clientbound]| {
        let found = packets.iter().filter_map(|packet| match packet {
            Clientbound::UpdateAdvancements(sent) => Some(sent.show),
            _ => None,
        });
        found.collect::<Vec<_>>()
    };
    assert_eq!(shows(&sent(&mut game, id)), [true, false]);
    // Taken away, and given one: shown as any other.
    run(&mut game, "advancement revoke p1 everything");
    assert_eq!(shows(&sent(&mut game, id)), [true]);
}

/// Done by any one of its criteria, it is given nothing more, and told once.
#[test]
fn a_done_advancement_is_neither_filled_nor_told_again() {
    let (mut game, id) = player();
    let node = TREE
        .iter()
        .find(|node| {
            let told = node
                .display
                .as_ref()
                .is_some_and(|display| display.announce);
            told && node.requirements.len() == 1 && node.requirements[0].len() > 1
        })
        .expect("one criterion of several");
    let [first, second] = [0, 1].map(|at| node.requirements[0][at].clone());
    let grant = format!("advancement grant p1 only {}", node.id);
    run(&mut game, &format!("{grant} {first}"));
    assert_eq!(chat(&sent(&mut game, id)).len(), 1);
    let said = run(&mut game, &grant);
    assert!(!said.contains("Granted"), "{said}");
    let mine = &game.players[&id].player.advancements;
    assert!(mine.met(&node.id, &second).is_none());
    // One criterion more is given when it is asked for by name, and is no news.
    run(&mut game, &format!("{grant} {second}"));
    assert!(chat(&sent(&mut game, id)).is_empty());
}

/// Taken away, its entry leaves the file which had it.
#[test]
fn a_revoked_advancement_of_the_file_leaves_it() {
    let (mut game, id) = player();
    let entry = r#"{"minecraft:story/root":{"criteria":{"crafting_table":
        "2026-01-02 03:04:05 +0000"},"done":true}}"#;
    let read = crate::advancements::Advancements::read(entry, 1);
    game.players.get_mut(&id).unwrap().player.advancements = std::sync::Arc::new(read);
    run(&mut game, "advancement revoke p1 only minecraft:story/root");
    let written = file(&game, id).expect("a file");
    assert!(!written.contains("minecraft:story/root"), "{written}");
}
