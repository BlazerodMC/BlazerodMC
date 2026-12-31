use blazerod_data::{Block, EntityType, Item};
use blazerod_nbt::Tag;

use crate::boat::Boat;
use crate::game::explosion::{Interaction, Source};
use crate::game::mobs::tests::{ready, received, run};
use crate::game::{Game, Input};
use crate::inventory::{Slot, Stack};
use crate::world_change::UPDATE_ALL;

/// A player who holds an oak boat and looks down at a water source three blocks south.
fn holding(water: bool) -> (Game, i32, i32) {
    let (mut game, player) = ready();
    game.input(player, Input::Loaded).unwrap();
    run(&mut game, "gamemode survival @a");
    let [x, floor, z] = game.players[&player].player.position;
    let floor = floor.floor() as i32;
    if water {
        // A pool as wide as the boat and more.
        for (dx, dz) in (-2..=2).flat_map(|dx| (2..=5).map(move |dz| (dx, dz))) {
            let at = [x.floor() as i32 + dx, floor - 1, z.floor() as i32 + dz];
            game.chunks
                .change_block(at, Block::WATER.default_state(), UPDATE_ALL);
        }
    }
    let playing = game.players.get_mut(&player).unwrap();
    let slot = usize::from(playing.player.selected_slot);
    playing.player.inventory_mut().slots[slot] = Slot::Stack(Stack::plain(Item::OAK_BOAT, 1));
    (playing.player.yaw, playing.player.pitch) = (5.0, 28.0);
    (game, player, floor)
}

fn boats(game: &Game) -> Vec<&Boat> {
    let all = game.boats();
    all.iter().filter(|boat| !boat.removed).collect()
}

fn items(game: &Game) -> usize {
    let items = game.items();
    let oak = items.iter().filter(|item| !item.removed);
    oak.filter(|item| item.stack.kind.item == Item::OAK_BOAT)
        .count()
}

#[test]
fn a_boat_is_set_where_the_player_looks_and_leaves_their_hand() {
    for water in [false, true] {
        let (mut game, player, floor) = holding(water);
        game.place_boat(player, false);
        let [boat] = boats(&game)[..] else {
            panic!("no boat, water {water}");
        };
        assert_eq!((boat.kind, boat.yaw), (EntityType::OAK_BOAT, 5.0));
        // On the ground, or at the top of the water, a ninth below.
        let top = f64::from(floor) - if water { 1.0 / 9.0 } else { 0.0 };
        assert!(
            (boat.position[1] - top).abs() < 1.0e-6,
            "{:?}",
            boat.position
        );
        let playing = &game.players[&player];
        let slot = usize::from(playing.player.selected_slot);
        let held = &playing.player.inventory().slots[slot];
        assert!(matches!(held, Slot::Empty), "{water}");
    }
}

#[test]
fn a_blow_shakes_a_boat_and_enough_of_them_give_it_back() {
    let (mut game, player, _) = holding(false);
    game.place_boat(player, false);
    let id = boats(&game)[0].id;
    for _ in 0..30 {
        game.tick();
    }
    game.attack_packet(player, id);
    let boat = boats(&game)[0];
    assert!(boat.shake > 0 && boat.damage > 0.0);
    for _ in 0..20 {
        game.attack_packet(player, id);
        if boats(&game).is_empty() {
            break;
        }
        for _ in 0..5 {
            game.tick();
        }
    }
    assert!(boats(&game).is_empty());
    assert_eq!(items(&game), 1);
}

#[test]
fn in_creative_one_blow_removes_it_and_nothing_drops() {
    let (mut game, player, _) = holding(false);
    game.place_boat(player, false);
    let id = boats(&game)[0].id;
    run(&mut game, "gamemode creative @a");
    game.attack_packet(player, id);
    assert!(boats(&game).is_empty());
    assert_eq!(items(&game), 0);
}

#[test]
fn a_boat_is_summoned_and_broken_without_a_drop_where_the_rule_says_so() {
    let (mut game, player, floor) = holding(false);
    run(&mut game, "gamerule entity_drops false");
    run(&mut game, &format!("summon spruce_boat 0.5 {floor} 2.5"));
    let id = boats(&game)[0].id;
    assert_eq!(boats(&game)[0].kind, EntityType::SPRUCE_BOAT);
    game.break_boat(id, true);
    game.tick();
    assert!(boats(&game).is_empty());
    assert!(game.items().iter().next().is_none());
    let _ = player;
}

#[test]
fn a_named_boat_keeps_its_name_as_a_boat_and_as_an_item() {
    let (mut game, player, _) = holding(false);
    let name = Tag::String("Ark".into());
    let playing = game.players.get_mut(&player).unwrap();
    let slot = usize::from(playing.player.selected_slot);
    playing.player.inventory_mut().slots[slot] = Slot::Stack(
        Stack::plain(Item::OAK_BOAT, 1).with_component("custom_name", Some(name.clone())),
    );
    game.place_boat(player, false);
    let boat = boats(&game)[0];
    assert_eq!(boat.tag("CustomName"), Some(&name));
    let id = boat.id;
    game.break_boat(id, true);
    let items = game.items();
    let dropped = items.iter().next().unwrap();
    assert_eq!(dropped.stack.component("custom_name"), Some(&name));
}

#[test]
fn an_explosion_breaks_a_boat_but_not_that_of_a_creature_without_mob_griefing() {
    for (griefing, left) in [(true, 0), (false, 1)] {
        let (mut game, player, _) = holding(false);
        game.place_boat(player, false);
        run(&mut game, &format!("gamerule mob_griefing {griefing}"));
        let at = boats(&game)[0].position;
        let creeper = Source {
            creature: true,
            ..Source::default()
        };
        game.explode_from(at, 3.0, Interaction::None, &creeper);
        assert_eq!(boats(&game).len(), left, "{griefing}");
        assert_eq!(items(&game), 1 - left, "{griefing}");
    }
}

#[test]
fn a_boat_is_not_set_into_another_nor_from_within_one() {
    let (mut game, player, floor) = holding(false);
    run(&mut game, "gamemode creative @a");
    game.place_boat(player, false);
    game.place_boat(player, false);
    assert_eq!(boats(&game).len(), 1);
    let id = boats(&game)[0].id;
    game.break_boat(id, false);
    game.tick();
    run(&mut game, &format!("summon oak_boat 0.5 {} 0.5", floor + 1));
    game.place_boat(player, false);
    assert_eq!(boats(&game).len(), 1);
}

#[test]
fn an_invulnerable_boat_takes_no_blow_but_in_creative() {
    let (mut game, player, floor) = holding(false);
    run(
        &mut game,
        &format!("summon oak_boat 0.5 {floor} 2.5 {{Invulnerable:1b}}"),
    );
    let id = boats(&game)[0].id;
    for _ in 0..30 {
        game.tick();
    }
    game.attack_packet(player, id);
    assert_eq!(boats(&game)[0].shake, 0);
    run(&mut game, "gamemode creative @a");
    game.attack_packet(player, id);
    assert!(boats(&game).is_empty());
}

/// What a client is told of the shake, its side and the knocks, and that a blow at once after
/// another is a weak one.
#[test]
fn a_blow_is_told_to_those_who_see_it() {
    let (mut game, player, _) = holding(false);
    game.place_boat(player, false);
    for _ in 0..30 {
        game.tick();
    }
    let id = boats(&game)[0].id;
    received(&mut game, player);
    game.attack_packet(player, id);
    let first = boats(&game)[0].damage;
    let data = format!("{:?}", super::data(boats(&game)[0]));
    assert_eq!(
        data,
        format!("[(8, Int(10)), (9, Int(-1)), (10, Float({first:?}))]")
    );
    game.tick();
    let told = received(&mut game, player);
    assert!(
        told.iter()
            .any(|packet| packet.starts_with("SetEntityData"))
    );
    game.attack_packet(player, id);
    assert!(boats(&game)[0].damage < first * 1.5, "{first}");
}

#[test]
fn a_boat_is_not_set_into_a_block() {
    let (mut game, player, floor) = holding(false);
    let [x, _, z] = game.players[&player].player.position;
    // Beside where the player looks, not in the way of the look.
    let at = [x.floor() as i32 - 1, floor, z.floor() as i32 + 3];
    game.chunks
        .change_block(at, Block::STONE.default_state(), UPDATE_ALL);
    game.place_boat(player, false);
    assert!(boats(&game).is_empty());
}

#[test]
fn what_the_tnt_of_one_in_creative_breaks_leaves_nothing() {
    let (mut game, player, _) = holding(false);
    game.place_boat(player, false);
    run(&mut game, "gamemode creative @a");
    let at = boats(&game)[0].position;
    let lit = Source {
        owner: Some(player),
        ..Source::default()
    };
    game.explode_from(at, 3.0, Interaction::None, &lit);
    assert!(boats(&game).is_empty());
    assert_eq!(items(&game), 0);
}
