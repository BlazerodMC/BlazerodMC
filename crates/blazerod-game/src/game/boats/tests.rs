use blazerod_data::{Block, EntityType, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::Direction;
use blazerod_world::ChunkPos;

use crate::boat::Boat;
use crate::collision::BlockView;
use crate::game::explosion::{Interaction, Source};
use crate::game::mobs::tests::{ready, received, run};
use crate::game::tests::join;
use crate::game::{EntityJob, Game, Input};
use crate::inventory::{OFFHAND, Slot, Stack};
use crate::world_change::UPDATE_ALL;

/// A player who holds an oak boat and looks down at a water source three blocks south.
fn holding(water: bool) -> (Game, i32, i32) {
    let (mut game, player) = ready();
    let accept = Input::AcceptTeleport {
        id: 1,
        position: game.players[&player].player.position,
        rotation: [0.0; 2],
    };
    game.input(player, accept).unwrap();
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
    let (mut game, player, _) = holding(false);
    run(&mut game, "gamemode creative @a");
    game.place_boat(player, false);
    game.place_boat(player, false);
    assert_eq!(boats(&game).len(), 1);
    let id = boats(&game)[0].id;
    game.break_boat(id, false);
    game.tick();
    // Around the eyes.
    let [x, y, z] = game.players[&player].player.position;
    let y = y + 1.3;
    run(&mut game, &format!("summon oak_boat {x} {y} {z}"));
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
    // Then the two oars, which nobody pulls.
    let oars = "(11, Boolean(false)), (12, Boolean(false))";
    assert_eq!(
        data,
        format!("[(8, Int(10)), (9, Int(-1)), (10, Float({first:?})), {oars}]")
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

/// A use of what is in this hand, as the client asks for it.
fn use_item(game: &mut Game, player: i32, offhand: bool) {
    let pitch = game.players[&player].player.pitch;
    let input = Input::UseItem {
        sequence: 1,
        offhand,
        rotation: [5.0, pitch],
    };
    game.input(player, input).unwrap();
    game.tick();
}

#[test]
fn a_use_of_either_hand_sets_a_boat_down() {
    for offhand in [false, true] {
        let (mut game, player, _) = holding(false);
        if offhand {
            let playing = game.players.get_mut(&player).unwrap();
            let slot = usize::from(playing.player.selected_slot);
            let inventory = playing.player.inventory_mut();
            inventory.slots[OFFHAND] = std::mem::replace(&mut inventory.slots[slot], Slot::Empty);
        }
        use_item(&mut game, player, offhand);
        assert_eq!(boats(&game).len(), 1, "{offhand}");
    }
}

#[test]
fn a_spectator_sets_no_boat_down_and_is_in_nobody_s_way() {
    let (mut game, player, _) = holding(false);
    run(&mut game, "gamemode spectator @a");
    use_item(&mut game, player, false);
    assert!(boats(&game).is_empty());
    let other = join(&mut game, 2);
    run(&mut game, "gamemode survival p1");
    // The other hovers where the eyes are.
    let eyes = game.players[&player].player.position;
    game.players.get_mut(&other).unwrap().player.position = eyes;
    run(&mut game, "gamemode survival p2");
    game.place_boat(player, false);
    assert!(boats(&game).is_empty());
    run(&mut game, "gamemode spectator p2");
    game.place_boat(player, false);
    assert_eq!(boats(&game).len(), 1);
}

#[test]
fn a_boat_broken_in_this_tick_is_not_broken_again() {
    let (mut game, player, _) = holding(false);
    game.place_boat(player, false);
    let id = boats(&game)[0].id;
    game.break_boat(id, true);
    game.break_boat(id, true);
    game.attack_packet(player, id);
    assert_eq!(items(&game), 1);
    assert_eq!(game.players[&player].player.exhaustion, 0.0);
}

#[test]
fn a_blow_costs_food_and_the_knocks_are_forgotten_in_time() {
    let (mut game, player, _) = holding(false);
    game.place_boat(player, false);
    for _ in 0..30 {
        game.tick();
    }
    let id = boats(&game)[0].id;
    game.attack_packet(player, id);
    assert_eq!(game.players[&player].player.exhaustion, 0.1);
    let knocked = boats(&game)[0].damage;
    game.tick();
    assert_eq!(boats(&game)[0].damage, knocked - 1.0);
}

#[test]
fn no_block_is_set_where_a_boat_is() {
    let (mut game, player, floor) = holding(false);
    game.place_boat(player, false);
    let id = boats(&game)[0].id;
    let [x, _, z] = boats(&game)[0].position.map(|c| c.floor() as i32);
    let playing = game.players.get_mut(&player).unwrap();
    let slot = usize::from(playing.player.selected_slot);
    playing.player.inventory_mut().slots[slot] = Slot::Stack(Stack::plain(Item::STONE, 1));
    let click = |game: &mut Game, sequence: i32| {
        let input = Input::UseItemOn {
            position: BlockPos { x, y: floor - 1, z },
            face: Direction::Up,
            cursor: [0.5, 1.0, 0.5],
            sequence,
            offhand: false,
        };
        game.input(player, input).unwrap();
        game.tick();
        game.chunks.block_state(x, floor, z).unwrap().block()
    };
    assert_eq!(click(&mut game, 1), Block::AIR);
    game.break_boat(id, false);
    game.tick();
    assert_eq!(click(&mut game, 2), Block::STONE);
}

#[test]
fn a_boat_with_somebody_in_its_entry_is_kept_in_the_file_as_it_is() {
    let (mut game, _) = ready();
    let mut sitter = Compound::new();
    sitter.insert("id", Tag::String("minecraft:villager".into()));
    let mut entry = Boat::new(1, 9, EntityType::OAK_BOAT, [2.5, -60.0, 2.5]).save();
    entry.insert("Passengers", Tag::List(vec![Tag::Compound(sitter)]));
    let here = ChunkPos { x: 0, z: 0 };
    game.follow_entities(&[(here, false)]);
    game.take_entity_jobs();
    game.follow_entities(&[(here, true)]);
    let jobs = game.take_entity_jobs();
    let [EntityJob::Read { request, .. }] = jobs[..] else {
        panic!("{jobs:?}");
    };
    game.entities_read(here, request, vec![entry.clone()]);
    assert!(game.boats().is_empty());
    run(&mut game, "kill @e[type=!player]");
    game.tick();
    game.release_entities();
    let written = game
        .take_entity_jobs()
        .into_iter()
        .find_map(|job| match job {
            EntityJob::Write { entities, .. } => Some(entities),
            EntityJob::Read { .. } => None,
        });
    assert_eq!(written, Some(vec![entry]));
}
