//! Strays and bogged: what they do besides being skeletons.

use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_data::{Block, Item, MobEffect, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_world::save::GameType;

use super::husk_tests::{beside, last, pit_of, ready, run, set, summon, told};
use super::*;
use crate::game::Input;
use crate::game::spawning::place::cold_underground;
use crate::inventory::Stack;
use crate::mob::{BOGGED, SKELETON, STRAY};

const BOW: &str = r#"{equipment:{mainhand:{id:"minecraft:bow",count:1}}}"#;

/// A player ten blocks from a creature of `kind` with a bow, on `difficulty`.
fn archer(kind: &str, difficulty: &str) -> (Game, i32, i32) {
    let (mut game, player) = ready("midnight", "survival");
    run(&mut game, &format!("difficulty {difficulty}"));
    let at = beside(&game, player, 0, 10);
    let id = summon(&mut game, kind, at, BOW);
    (game, player, id)
}

#[test]
fn the_arrows_of_a_stray_slow_and_those_of_a_bogged_poison() {
    for (kind, effect, lasts) in [
        ("stray", Some(MobEffect::SLOWNESS), 600),
        ("bogged", Some(MobEffect::POISON), 100),
        ("skeleton", None, 0),
    ] {
        let (mut game, player, _) = archer(kind, "normal");
        for _ in 0..600 {
            game.tick();
            if game.players[&player].player.health < 20.0 {
                break;
            }
        }
        assert!(
            game.players[&player].player.health < 20.0,
            "{kind}: no arrow"
        );
        let effects = &game.players[&player].player.effects;
        let got: Vec<_> = effects.iter().map(|(of, one)| (of, one.duration)).collect();
        match effect {
            Some(effect) => {
                let [(of, left)] = got[..] else {
                    panic!("{kind}: {got:?}");
                };
                assert_eq!(of, effect);
                assert!((lasts - 2..=lasts).contains(&left), "{kind}: {left}");
            }
            None => assert!(got.is_empty(), "{got:?}"),
        }
    }
}

#[test]
fn a_bogged_is_slower_with_its_bow() {
    for (kind, difficulty, wait) in [
        ("skeleton", "normal", 40),
        ("skeleton", "hard", 20),
        ("bogged", "normal", 70),
        ("bogged", "hard", 50),
        ("stray", "normal", 40),
    ] {
        let (mut game, _, id) = archer(kind, difficulty);
        for _ in 0..600 {
            game.tick();
            if !game.arrows().is_empty() {
                break;
            }
        }
        assert!(!game.arrows().is_empty(), "{kind}: no arrow");
        let got = game.mobs().get(id).unwrap().bow.wait;
        assert_eq!(got, wait, "{kind} {difficulty}");
    }
}

#[test]
fn a_bogged_is_frailer() {
    let (mut game, player) = ready("midnight", "spectator");
    for (kind, health) in [("bogged", 16.0), ("stray", 20.0), ("skeleton", 20.0)] {
        let at = beside(&game, player, 0, 4);
        summon(&mut game, kind, at, "");
        assert_eq!(last(&game).health, health, "{kind}");
    }
}

#[test]
fn a_skeleton_in_powder_snow_becomes_a_stray_with_its_bow() {
    let data = r#"{FreezingTime:139,equipment:{mainhand:{id:"minecraft:bow",count:1}}}"#;
    let (mut game, player, _) = pit_of("skeleton", Block::POWDER_SNOW, data);
    game.take_out(player);
    game.tick();
    assert_eq!(last(&game).converting[0].left, Some(300));
    assert!(told(&mut game, player, 16).contains(&true));
    let saved = last(&game).save();
    let left = saved.get("StrayConversionTime").and_then(Tag::as_int);
    assert_eq!(left, Some(300));
    let data = "{StrayConversionTime:0,Health:7f,\
        equipment:{mainhand:{id:\"minecraft:bow\",count:1}}}";
    let (mut game, _, _) = pit_of("skeleton", Block::POWDER_SNOW, data);
    game.tick();
    let stray = last(&game);
    assert_eq!(stray.species.kind, STRAY.kind);
    assert_eq!(stray.health, 20.0);
    assert!(stray.holds_bow());
    let (mut game, _, _) = pit_of("stray", Block::POWDER_SNOW, "{FreezingTime:500}");
    game.tick();
    assert_eq!(last(&game).species.kind, STRAY.kind);
}

/// A player with `item` in hand, in survival, beside a bogged.
fn shearer(item: Item, data: &str) -> (Game, i32, i32) {
    let (mut game, player) = ready("midnight", "survival");
    let at = beside(&game, player, 0, 2);
    let id = summon(&mut game, "bogged", at, data);
    let playing = game.players.get_mut(&player).unwrap();
    let slot = playing.hand_slot(false);
    playing.player.inventory_mut().slots[slot] = Slot::Stack(Stack::plain(item, 1));
    playing.player.game_mode = GameType::Survival;
    game.take_out(player);
    (game, player, id)
}

fn click(game: &mut Game, player: i32, target: i32) {
    let offhand = false;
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

/// The mushrooms on the ground.
fn mushrooms(game: &Game) -> i32 {
    let items = game.items();
    let of = items.iter().filter(|one| {
        let item = one.stack.kind.item;
        item == Item::BROWN_MUSHROOM || item == Item::RED_MUSHROOM
    });
    of.map(|one| one.stack.count).sum()
}

fn damage(game: &Game, player: i32) -> i32 {
    let playing = &game.players[&player];
    match &playing.player.inventory().slots[playing.hand_slot(false)] {
        Slot::Stack(stack) => stack.durability().map_or(-1, |(damage, _)| damage),
        _ => -1,
    }
}

#[test]
fn shears_take_the_mushrooms_of_a_bogged_once() {
    let (mut game, player, id) = shearer(Item::SHEARS, "{NoAI:1b}");
    click(&mut game, player, id);
    assert_eq!((mushrooms(&game), damage(&game, player)), (2, 1));
    assert!(game.items().iter().all(|one| {
        let height = f64::from(BOGGED.size[0][1]);
        (one.body.position[1] - last(&game).position[1] - height).abs() < 1.0
    }));
    game.tick();
    let shorn = last(&game);
    assert!(shorn.shorn());
    let saved = shorn.save();
    assert_eq!(saved.get("sheared"), Some(&Tag::Byte(1)));
    let sound = format!("Registered({})", SoundEvent::ENTITY_BOGGED_SHEAR.id());
    let mut heard = Vec::new();
    for out in game.take_out(player) {
        if let crate::game::Out::Packet(body) = out {
            let packet = blazerod_protocol::play::Clientbound::decode(&body);
            heard.push(format!("{:?}", packet.unwrap()));
        }
    }
    assert!(heard.iter().any(|one| one.contains(&sound)));
    click(&mut game, player, id);
    assert_eq!((mushrooms(&game), damage(&game, player)), (2, 1));
}

#[test]
fn a_shorn_one_is_read_back_shorn_and_told_so() {
    let (mut game, player) = ready("midnight", "spectator");
    game.take_out(player);
    let at = beside(&game, player, 0, 3);
    let id = summon(&mut game, "bogged", at, "{sheared:1b,NoAI:1b}");
    assert!(game.mobs().get(id).unwrap().shorn());
    game.tick();
    assert!(told(&mut game, player, 16).contains(&true));
}

#[test]
fn a_stick_takes_nothing_from_a_bogged() {
    let (mut game, player, id) = shearer(Item::STICK, "{NoAI:1b}");
    click(&mut game, player, id);
    assert_eq!(mushrooms(&game), 0);
    assert!(!last(&game).shorn());
}

#[test]
fn a_dispenser_shears_a_bogged_too() {
    let (mut game, player) = ready("midnight", "spectator");
    let at = beside(&game, player, 0, 3);
    summon(&mut game, "bogged", at, "{NoAI:1b}");
    let shears = Stack::plain(Item::SHEARS, 1);
    assert!(game.shear_in_cell(at, &shears));
    assert_eq!(mushrooms(&game), 2);
    assert!(!game.shear_in_cell(at, &shears));
}

#[test]
fn a_stray_appears_under_the_sky_and_under_snow_which_is() {
    let (mut game, player) = ready("midnight", "spectator");
    let at = beside(&game, player, 0, 3);
    let holds = |game: &mut Game, species, pos| (0..200).any(|_| game.rule_holds(species, pos));
    assert!(holds(&mut game, &STRAY, at));
    set(&mut game, at, Block::POWDER_SNOW);
    set(&mut game, [at[0], at[1] + 1, at[2]], Block::POWDER_SNOW);
    assert!(holds(&mut game, &STRAY, at));
    let hole = [at[0] + 2, at[1] - 2, at[2]];
    set(&mut game, hole, Block::AIR);
    assert!(holds(&mut game, &SKELETON, hole));
    assert!(!holds(&mut game, &STRAY, hole));
    // In ice caves the sky is not asked for.
    let of = |name| WORLDGEN_BIOME.registry.id(name);
    assert!(cold_underground(of("minecraft:ice_caves")));
    assert!(!cold_underground(of("minecraft:snowy_plains")));
}
