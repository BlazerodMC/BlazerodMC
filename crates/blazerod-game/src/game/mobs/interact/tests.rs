use blazerod_data::Item;

use super::*;
use crate::game::Input;
use crate::game::mobs::tests::{facing, only, received, run};
use crate::inventory::{Slot, Stack};

/// Gives the player `count` of `item` in one hand.
fn give(game: &mut Game, player: i32, offhand: bool, item: Item, count: i32) {
    let playing = game.players.get_mut(&player).unwrap();
    let slot = playing.hand_slot(offhand);
    playing.player.inventory_mut().slots[slot] = Slot::Stack(Stack::plain(item, count));
    playing.player.game_mode = GameType::Survival;
    playing.player.abilities.instabuild = false;
}

/// How many the player holds in that hand.
fn held(game: &Game, player: i32, offhand: bool) -> i32 {
    let playing = &game.players[&player];
    match &playing.player.inventory().slots[playing.hand_slot(offhand)] {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    }
}

fn feed(game: &mut Game, player: i32, target: i32, offhand: bool) {
    game.input(
        player,
        Input::Interact {
            target,
            offhand,
            location: [0.0; 3],
        },
    )
    .unwrap();
}

#[test]
fn wheat_from_either_hand_puts_a_cow_in_love() {
    for offhand in [false, true] {
        let (mut game, player, cow) = facing("{NoAI:1b}");
        give(&mut game, player, offhand, Item::WHEAT, 2);
        received(&mut game, player);
        feed(&mut game, player, cow, offhand);
        assert_eq!(only(&game).love, 600);
        assert_eq!(only(&game).love_cause, Some(game.players[&player].uuid));
        assert_eq!(held(&game, player, offhand), 1);
        let packets = received(&mut game, player).join("\n");
        assert!(packets.contains("event: 18"), "{packets}");
        // The swing is left to the server, which tells the player too.
        assert!(packets.contains("SwingAnimation"), "{packets}");
        // Already in love: nothing is taken.
        feed(&mut game, player, cow, offhand);
        assert_eq!(held(&game, player, offhand), 1);
    }
}

#[test]
fn the_last_of_the_food_leaves_the_hand_empty_and_creative_keeps_it() {
    let (mut game, player, cow) = facing("{NoAI:1b}");
    give(&mut game, player, false, Item::WHEAT, 1);
    feed(&mut game, player, cow, false);
    assert_eq!(held(&game, player, false), 0);

    let (mut game, player, cow) = facing("{NoAI:1b}");
    give(&mut game, player, false, Item::WHEAT, 1);
    game.players
        .get_mut(&player)
        .unwrap()
        .player
        .abilities
        .instabuild = true;
    feed(&mut game, player, cow, false);
    assert_eq!((only(&game).love, held(&game, player, false)), (600, 1));
}

#[test]
fn nothing_is_fed_with_something_else_from_afar_by_a_spectator_or_to_a_dead_cow() {
    let untouched = |change: &dyn Fn(&mut Game, i32)| {
        let (mut game, player, cow) = facing("{NoAI:1b}");
        give(&mut game, player, false, Item::WHEAT, 3);
        change(&mut game, player);
        feed(&mut game, player, cow, false);
        assert_eq!(held(&game, player, false), 3);
        assert_eq!(only(&game).love, 0);
    };
    untouched(&|game, player| {
        let slot = game.players[&player].hand_slot(false);
        let playing = game.players.get_mut(&player).unwrap();
        playing.player.inventory_mut().slots[slot] = Slot::Stack(Stack::plain(Item::STICK, 3));
    });
    // Its box begins 1.55 blocks ahead of the player: the reach is 3, and 3 more.
    untouched(&|game, player| {
        let playing = game.players.get_mut(&player).unwrap();
        playing.player.position[2] -= 4.6;
    });
    untouched(&|game, player| {
        game.players.get_mut(&player).unwrap().player.game_mode = GameType::Spectator;
    });
    untouched(&|game, _| {
        run(game, "kill @e[type=cow]");
    });

    // Just within reach.
    let (mut game, player, cow) = facing("{NoAI:1b}");
    give(&mut game, player, false, Item::WHEAT, 3);
    game.players.get_mut(&player).unwrap().player.position[2] -= 4.3;
    feed(&mut game, player, cow, false);
    assert_eq!(only(&game).love, 600);
    // Whatever the client aims at is of no matter.
    feed(&mut game, player, -5, false);
}

#[test]
fn a_fed_calf_grows_and_shows_it() {
    let (mut game, player, cow) = facing("{NoAI:1b,Age:-24000}");
    give(&mut game, player, false, Item::WHEAT, 2);
    received(&mut game, player);
    feed(&mut game, player, cow, false);
    assert_eq!((only(&game).age, held(&game, player, false)), (-21_600, 1));
    game.tick();
    let shown = received(&mut game, player)
        .iter()
        .filter(|packet| packet.starts_with("LevelParticles"))
        .count();
    assert_eq!(shown, 1);
}

/// The hand of the player changes on their own screen, and the swing of a calf fed is their
/// client's to show.
#[test]
fn the_player_is_told_of_their_slot_and_swings_a_calf_food_alone() {
    let (mut game, player, cow) = facing("{NoAI:1b,Age:-24000}");
    give(&mut game, player, false, Item::WHEAT, 2);
    received(&mut game, player);
    feed(&mut game, player, cow, false);
    let packets = received(&mut game, player).join("\n");
    assert!(packets.contains("ContainerSetSlot"), "{packets}");
    assert!(!packets.contains("SwingAnimation"), "{packets}");
}

#[test]
fn a_creative_player_reaches_two_blocks_farther_and_none_beyond_the_border() {
    let (mut game, player, cow) = facing("{NoAI:1b}");
    give(&mut game, player, false, Item::WHEAT, 2);
    let playing = game.players.get_mut(&player).unwrap();
    playing.player.game_mode = GameType::Creative;
    playing.player.position[2] -= 6.0;
    feed(&mut game, player, cow, false);
    assert_eq!(only(&game).love, 600);

    let (mut game, player, cow) = facing("{NoAI:1b}");
    give(&mut game, player, false, Item::WHEAT, 2);
    run(&mut game, "worldborder center 100 100");
    run(&mut game, "worldborder set 10");
    feed(&mut game, player, cow, false);
    assert_eq!((only(&game).love, held(&game, player, false)), (0, 2));
}

/// Whatever it aims at, the packet is one by which a player is heard from, which the check for
/// flying waits for.
#[test]
fn an_interaction_is_heard() {
    let (mut game, player, _) = facing("{NoAI:1b}");
    game.players.get_mut(&player).unwrap().watch.heard = false;
    feed(&mut game, player, -5, false);
    assert!(game.players[&player].watch.heard);
}

/// Neither a player being put out nor wheat whose cooldown runs feeds (`Player.interactOn`).
#[test]
fn nothing_is_fed_by_a_player_put_out_or_with_food_which_cools_down() {
    let refused = |change: &dyn Fn(&mut Game, i32)| {
        let (mut game, player, cow) = facing("{NoAI:1b}");
        give(&mut game, player, false, Item::WHEAT, 3);
        change(&mut game, player);
        feed(&mut game, player, cow, false);
        assert_eq!((only(&game).love, held(&game, player, false)), (0, 3));
    };
    refused(&|game, player| game.expelled.push((player, "disconnect.spam")));
    refused(&|game, player| {
        let playing = game.players.get_mut(&player).unwrap();
        let group = Item::WHEAT.name().to_owned();
        playing.cooldowns.insert(group, 5);
    });
}

/// Also where the creature does not tick again to say otherwise.
#[test]
fn a_particle_of_growth_is_shown_once() {
    let (mut game, _, _) = facing("{NoAI:1b,Age:-24000}");
    let id = only(&game).id;
    game.entities
        .store
        .get_mut::<crate::mob::Mob>(id)
        .unwrap()
        .shows_growth = true;
    game.show_growth();
    assert!(!only(&game).shows_growth);
}

/// A client may have milked, sheared or fed by itself with what this server does nothing with:
/// what it then holds is taken back.
#[test]
fn a_use_on_a_creature_which_does_nothing_is_answered_by_the_whole_content() {
    for offhand in [false, true] {
        let (mut game, player, cow) = facing("{NoAI:1b}");
        give(&mut game, player, offhand, Item::STICK, 3);
        game.tick();
        received(&mut game, player);
        feed(&mut game, player, cow, offhand);
        game.tick();
        let packets = received(&mut game, player).join("\n");
        assert!(packets.contains("ContainerSetContent"), "{packets}");
    }
}
