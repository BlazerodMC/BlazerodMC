use blazerod_data::Item;
use blazerod_nbt::Tag;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_worldgen::random::LegacyRandom;

use crate::game::mobs::tests::{ready, run};
use crate::game::{Game, Input};
use crate::inventory::{Slot, Stack};
use crate::mob::PIGLIN;
use crate::mob::{Mob, Pack};

/// A player with `gold` ingots in hand, and a piglin beside them.
fn met(gold: i32, data: &str) -> (Game, i32, i32) {
    let (mut game, player) = ready();
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..20 {
        game.tick();
    }
    run(&mut game, "gamemode survival @a");
    let playing = game.players.get_mut(&player).unwrap();
    playing.player.selected_slot = 0;
    let stack = Stack::plain(Item::GOLD_INGOT, gold);
    playing.player.inventory_mut().slots[0] = Slot::Stack(stack);
    let [x, y, z] = playing.player.position;
    run(
        &mut game,
        &format!("summon piglin {x} {y} {} {data}", z + 2.0),
    );
    let piglin = game.mobs().iter().next().unwrap().id;
    game.tick();
    game.take_out(player);
    (game, player, piglin)
}

const GROWN: &str = "{PersistenceRequired:1b}";

fn give(game: &mut Game, player: i32, piglin: i32) {
    let input = Input::Interact {
        target: piglin,
        offhand: false,
        location: [0.0; 3],
    };
    game.input(player, input).unwrap();
}

fn gold(game: &Game, player: i32) -> i32 {
    match &game.players[&player].player.inventory().slots[0] {
        Slot::Stack(stack) => stack.count,
        Slot::Empty => 0,
        _ => panic!("another thing"),
    }
}

fn mob(game: &Game, id: i32) -> &Mob {
    game.mobs().get(id).unwrap()
}

/// What lies on the ground, and what was thrown is no gold ingot alone.
fn thrown(game: &Game) -> usize {
    game.items().iter().count()
}

#[test]
fn it_takes_one_ingot_admires_it_and_pays() {
    let (mut game, player, piglin) = met(3, GROWN);
    give(&mut game, player, piglin);
    assert_eq!(gold(&game, player), 2);
    assert!(mob(&game, piglin).holds_in_offhand());
    // It takes no second one meanwhile.
    give(&mut game, player, piglin);
    assert_eq!(gold(&game, player), 2);
    for _ in 0..110 {
        game.tick();
    }
    assert!(mob(&game, piglin).holds_in_offhand() && thrown(&game) == 0);
    for _ in 0..15 {
        game.tick();
    }
    assert!(!mob(&game, piglin).holds_in_offhand());
    let paid = game.items().iter().next().expect("something for the gold");
    // Towards the player, who is north of it.
    assert!(paid.velocity[2] < 0.0, "{:?}", paid.velocity);
    // And again.
    give(&mut game, player, piglin);
    assert_eq!(gold(&game, player), 1);
}

#[test]
fn a_creative_player_keeps_the_gold() {
    let (mut game, player, piglin) = met(3, GROWN);
    game.players
        .get_mut(&player)
        .unwrap()
        .player
        .abilities
        .instabuild = true;
    give(&mut game, player, piglin);
    assert_eq!(gold(&game, player), 3);
    assert!(mob(&game, piglin).holds_in_offhand());
}

#[test]
fn a_child_takes_none() {
    let (mut game, player, piglin) = met(3, "{PersistenceRequired:1b,IsBaby:1b}");
    give(&mut game, player, piglin);
    assert_eq!(gold(&game, player), 3);
    assert!(!mob(&game, piglin).holds_in_offhand());
}

#[test]
fn a_hit_loses_the_ingot_and_puts_it_off_gold_for_twenty_seconds() {
    let (mut game, player, piglin) = met(3, "{PersistenceRequired:1b,NoAI:0b,Health:16f}");
    give(&mut game, player, piglin);
    run(
        &mut game,
        "damage @e[type=piglin,limit=1] 1 minecraft:player_attack by @p",
    );
    assert!(!mob(&game, piglin).holds_in_offhand());
    for _ in 0..390 {
        game.tick();
    }
    assert_eq!(thrown(&game), 0, "nothing is paid for it");
    // Back beside the player.
    let [x, y, z] = game.players[&player].player.position;
    let held = game.entities.store.get_mut::<Mob>(piglin).unwrap();
    held.position = [x, y, z + 2.0];
    give(&mut game, player, piglin);
    assert_eq!(gold(&game, player), 2);
    for _ in 0..20 {
        game.tick();
    }
    let held = game.entities.store.get_mut::<Mob>(piglin).unwrap();
    held.position = [x, y, z + 2.0];
    give(&mut game, player, piglin);
    assert_eq!(gold(&game, player), 1);
}

#[test]
fn a_new_one_is_a_child_one_time_in_five_and_the_grown_hold_a_weapon() {
    let mut random = LegacyRandom::new(1);
    let (mut children, mut crossbows, mut swords, mut spears, mut armoured) = (0, 0, 0, 0, 0);
    let spawn = PIGLIN.spawn.unwrap();
    for _ in 0..2000 {
        let mut one = Mob::new(&PIGLIN, 1, 2, [0.0; 3]);
        spawn(&mut one, &mut random, 0.0, &mut Pack::default());
        let worn = match one.tag("equipment") {
            Some(Tag::Compound(worn)) => format!("{:?}", worn.get("mainhand")),
            _ => String::new(),
        };
        children += u32::from(one.baby());
        if one.baby() {
            assert!(one.tag("equipment").is_none());
            continue;
        }
        let holds = one.tag("equipment").and_then(|all| match all {
            Tag::Compound(all) => all.get("mainhand"),
            _ => None,
        });
        let name = match holds {
            Some(Tag::Compound(item)) => match item.get("id") {
                Some(Tag::String(id)) => id.to_string_lossy(),
                _ => String::new(),
            },
            _ => panic!("no weapon: {worn}"),
        };
        crossbows += u32::from(name == "minecraft:crossbow");
        swords += u32::from(name == "minecraft:golden_sword");
        spears += u32::from(name == "minecraft:golden_spear");
        let pieces = match one.tag("equipment") {
            Some(Tag::Compound(all)) => all.iter().count(),
            _ => 0,
        };
        armoured += u32::try_from(pieces - 1).unwrap();
    }
    assert!((340..460).contains(&children), "{children}");
    assert!((700..900).contains(&crossbows), "{crossbows}");
    assert!((600..840).contains(&swords), "{swords}");
    assert!((40..130).contains(&spears), "{spears}");
    assert!((540..740).contains(&armoured), "{armoured}");
}

#[test]
fn the_child_flag_is_told_at_its_own_place_and_a_child_is_quicker() {
    let mut child = Mob::new(&PIGLIN, 1, 2, [0.0; 3]);
    child.set_age(-1);
    let told = crate::game::mobs::data(&child);
    assert!(told.contains(&(17, EntityValue::Boolean(true))), "{told:?}");
    assert!(told.iter().all(|one| one.0 != 16), "{told:?}");
    assert_eq!(child.young_boost().map(|boost| boost.2), Some(0.2));
    assert_eq!(child.dimensions()[0], 0.49);
}

#[test]
fn only_a_grown_ones_gold_ingot_is_paid_for() {
    for (data, item) in [
        (GROWN, "minecraft:diamond_block"),
        (GROWN, "minecraft:golden_apple"),
        ("{PersistenceRequired:1b,IsBaby:1b}", "minecraft:gold_ingot"),
    ] {
        let held = format!(
            "{{equipment:{{offhand:{{id:\"{item}\",count:1}}}},{}",
            &data[1..]
        );
        let (mut game, _, piglin) = met(1, &held);
        for _ in 0..200 {
            game.tick();
        }
        assert!(mob(&game, piglin).holds_in_offhand(), "{item}");
        assert_eq!(thrown(&game), 0, "{item}");
        run(
            &mut game,
            "damage @e[type=piglin,limit=1] 1 minecraft:player_attack by @p",
        );
        let child = data.contains("IsBaby");
        let kept = child || item != "minecraft:gold_ingot";
        assert_eq!(mob(&game, piglin).holds_in_offhand(), kept, "{item}");
    }
}

#[test]
fn nothing_is_thrown_to_a_spectator() {
    let (mut game, player, piglin) = met(3, GROWN);
    let watcher = crate::game::tests::join(&mut game, 7);
    let [x, y, z] = game.players[&player].player.position;
    let them = game.players.get_mut(&watcher).unwrap();
    // Nearer than the one who pays, on the far side of the piglin.
    them.player.position = [x, y, z + 3.0];
    them.player.game_mode = blazerod_world::save::GameType::Spectator;
    give(&mut game, player, piglin);
    for _ in 0..125 {
        game.tick();
    }
    let paid = game.items().iter().next().expect("something for the gold");
    assert!(paid.velocity[2] < 0.0, "{:?}", paid.velocity);
}
