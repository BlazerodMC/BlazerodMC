//! End crystals: where they may be placed, what blows them up and what does not, their file and
//! what the clients are told.

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{Block, Item};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_world::save::GameType;

use super::*;
use crate::collision::BlockView;
use crate::game::Input;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::place::tests::give;
use crate::game::window::tests::use_block;
use crate::inventory::Slot;

const Y: i32 = FLOOR as i32;
/// A block of the floor a few east of the player.
const AT: [i32; 3] = [3, Y - 1, 0];

fn run(game: &mut Game, line: &str) {
    game.run_console(line, true);
}

/// A player holding crystals beside a block of `on`.
fn holding(mode: GameType, on: Block) -> (Game, i32) {
    let (mut game, id) = world(mode, &[(AT, on)]);
    give(&mut game, id, 0, "minecraft:end_crystal", 4, Vec::new());
    (game, id)
}

fn crystals(game: &Game) -> Vec<&EndCrystal> {
    game.entities.store.of::<EndCrystal>().iter().collect()
}

fn held(game: &Game, id: i32) -> i32 {
    match &game.players[&id].player.inventory().slots[0] {
        Slot::Stack(stack) if stack.kind.item == Item::END_CRYSTAL => stack.count,
        _ => 0,
    }
}

#[test]
fn it_is_placed_on_obsidian_or_bedrock_with_room_over_it_and_no_second_one() {
    for (on, placed) in [
        (Block::OBSIDIAN, 1),
        (Block::BEDROCK, 1),
        (Block::STONE, 0),
        (Block::CRYING_OBSIDIAN, 0),
    ] {
        let (mut game, id) = holding(GameType::Survival, on);
        use_block(&mut game, id, AT, false);
        game.tick();
        assert_eq!(crystals(&game).len(), placed, "{on:?}");
        assert_eq!(held(&game, id), 4 - placed as i32, "{on:?}");
        // The first is in the way of a second.
        use_block(&mut game, id, AT, false);
        game.tick();
        assert_eq!(crystals(&game).len(), placed, "{on:?}");
    }
    let (mut game, id) = holding(GameType::Creative, Block::OBSIDIAN);
    use_block(&mut game, id, AT, false);
    assert_eq!((crystals(&game).len(), held(&game, id)), (1, 4));
    let one = crystals(&game)[0];
    let above = [f64::from(AT[0]) + 0.5, f64::from(Y), f64::from(AT[2]) + 0.5];
    assert_eq!((one.position, one.show_bottom), (above, false));
    // A block above, or something in the two blocks of it.
    for blocked in [
        "setblock 3 -60 0 torch",
        "summon item 3.5 -59 0.5 {Item:{id:stone}}",
    ] {
        let (mut game, id) = holding(GameType::Survival, Block::OBSIDIAN);
        run(&mut game, blocked);
        use_block(&mut game, id, AT, false);
        assert_eq!(crystals(&game).len(), 0, "{blocked}");
    }
}

#[test]
fn a_blow_blows_it_up_and_a_blast_only_takes_it() {
    // By hand, by an arrow's way in and by a snowball's: each is a blow with a blast.
    for kind in [
        "minecraft:player_attack",
        "minecraft:arrow",
        "minecraft:thrown",
    ] {
        let (mut game, id) = holding(GameType::Survival, Block::OBSIDIAN);
        use_block(&mut game, id, AT, false);
        let one = crystals(&game)[0].id;
        // Beside it: the obsidian under it shields the floor.
        run(&mut game, "setblock 5 -60 0 stone");
        packets(&mut game, id);
        let blow = DAMAGE_TYPE.registry.id(kind).unwrap();
        assert!(game.hurt_mob(one, blow, 0.0, Some(id)), "{kind}");
        game.tick();
        assert!(crystals(&game).is_empty(), "{kind}");
        let mut told = packets(&mut game, id).into_iter();
        assert!(told.any(|p| matches!(p, Clientbound::Explode(_))), "{kind}");
        let beside = game.chunks.block_state(AT[0] + 2, Y, AT[2]);
        assert!(beside.is_some_and(|s| s.air()), "{kind}");
    }
    // A blast takes one without a blast of its own.
    let (mut game, id) = holding(GameType::Survival, Block::OBSIDIAN);
    use_block(&mut game, id, AT, false);
    let one = crystals(&game)[0].id;
    run(&mut game, "setblock 5 -60 0 stone");
    packets(&mut game, id);
    let blast = DAMAGE_TYPE.registry.id("minecraft:explosion").unwrap();
    assert!(game.hurt_mob(one, blast, 1.0, None));
    game.tick();
    assert!(crystals(&game).is_empty());
    let mut told = packets(&mut game, id).into_iter();
    assert!(!told.any(|p| matches!(p, Clientbound::Explode(_))));
    let beside = game.chunks.block_state(AT[0] + 2, Y, AT[2]);
    assert!(beside.is_some_and(|s| s.block() == Block::STONE));
}

// The ways in, each from end to end.
#[test]
fn a_hand_an_arrow_a_snowball_and_a_tnt_reach_it() {
    for line in [
        "summon arrow 3.5 -59 2.5 {Motion:[0.0,0.0,-1.0]}",
        "summon snowball 3.5 -59 2.5 {Motion:[0.0,0.0,-1.0]}",
        "summon tnt 3.5 -60 2.5 {fuse:1s}",
    ] {
        let (mut game, id) = holding(GameType::Creative, Block::OBSIDIAN);
        use_block(&mut game, id, AT, false);
        run(&mut game, line);
        for _ in 0..10 {
            let a: Vec<_> = game.arrows().iter().map(|a| (a.position, a.velocity)).collect();
            eprintln!("DBG {a:?} {} {:?}", crystals(&game).len(), game.entities.store.any_within(crystals(&game).first().map_or(crate::collision::Bounds { min: [0.0; 3], max: [0.0; 3] }, |c| c.bounds())));
            game.tick();
        }
        assert!(crystals(&game).is_empty(), "{line}");
    }
    let (mut game, id) = holding(GameType::Survival, Block::OBSIDIAN);
    use_block(&mut game, id, AT, false);
    let one = crystals(&game)[0].id;
    packets(&mut game, id);
    game.input(id, Input::Attack(one)).unwrap();
    game.tick();
    assert!(crystals(&game).is_empty());
    let mut told = packets(&mut game, id).into_iter();
    assert!(told.any(|p| matches!(p, Clientbound::Explode(_))));
}

#[test]
fn an_invulnerable_one_holds_but_against_who_may_harm_anything_and_kill_takes_it() {
    let (mut game, id) = world(GameType::Survival, &[]);
    run(
        &mut game,
        "summon end_crystal 3.5 -60 0.5 {Invulnerable:1b}",
    );
    let one = crystals(&game)[0].id;
    let blow = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
    assert!(!game.hurt_mob(one, blow, 1.0, Some(id)));
    assert_eq!(crystals(&game).len(), 1);
    run(&mut game, "gamemode creative @a");
    assert!(game.hurt_mob(one, blow, 1.0, Some(id)));
    game.tick();
    assert!(crystals(&game).is_empty());
    // `/kill` discards it, with no blast.
    run(&mut game, "summon end_crystal 3.5 -60 0.5");
    packets(&mut game, id);
    run(&mut game, "kill @e[type=end_crystal]");
    game.tick();
    assert!(crystals(&game).is_empty());
    let mut told = packets(&mut game, id).into_iter();
    assert!(!told.any(|p| matches!(p, Clientbound::Explode(_))));
}

#[test]
fn its_file_keeps_the_base_and_the_beam_and_the_clients_are_told_both() {
    let (mut game, id) = world(GameType::Creative, &[]);
    run(&mut game, "summon end_crystal 3.5 -60 0.5");
    let one = crystals(&game)[0];
    assert!(one.show_bottom && one.beam_target.is_none());
    run(
        &mut game,
        "summon end_crystal 5.5 -60 0.5 {ShowBottom:0b,beam_target:[I;1,2,3]}",
    );
    let two = crystals(&game)[1];
    assert_eq!((two.show_bottom, two.beam_target), (false, Some([1, 2, 3])));
    let read = EndCrystal::load(9, &two.save(), 9).unwrap();
    assert_eq!(
        (read.show_bottom, read.beam_target),
        (false, Some([1, 2, 3]))
    );
    // Aimed elsewhere, then nowhere: told, and written.
    let two = two.id;
    packets(&mut game, id);
    for target in [Some([7, 8, 9]), None] {
        game.aim_end_crystal(two, target);
        game.tick();
        let value = EntityValue::OptionalBlockPos(target.map(|[x, y, z]| BlockPos { x, y, z }));
        let told = packets(&mut game, id).into_iter().any(|packet| {
            matches!(packet, Clientbound::SetEntityData(data)
                if data.entity_id == two && data.values.contains(&(BEAM_TARGET, value.clone())))
        });
        assert!(told, "{target:?}");
        let saved = game.entities.store.get::<EndCrystal>(two).unwrap().save();
        assert_eq!(saved.get("beam_target").is_some(), target.is_some());
    }
}

#[test]
fn fire_stands_under_one_in_the_end_alone() {
    for (dimension, burns) in [(0, false), (END, true)] {
        let (mut game, _) = world(GameType::Creative, &[]);
        run(&mut game, "summon end_crystal 3.5 -60 0.5");
        game.dimension = dimension;
        game.light_end_crystals();
        let there = game.chunks.block_state(3, Y, 0).unwrap();
        assert_eq!(there.block() == Block::FIRE, burns, "{dimension}");
    }
}

#[test]
fn the_blast_is_blamed_on_who_struck_and_what_it_reaches_is_theirs() {
    // A cow killed by a player leaves experience; one killed by nobody's blast does not.
    for by_a_player in [true, false] {
        let (mut game, id) = world(GameType::Creative, &[]);
        run(&mut game, "summon end_crystal 5.5 -60 0.5");
        run(&mut game, "summon cow 7.5 -60 0.5 {Health:1f}");
        let one = crystals(&game)[0].id;
        let blow = DAMAGE_TYPE.registry.id("minecraft:arrow").unwrap();
        assert!(game.hurt_mob(one, blow, 1.0, by_a_player.then_some(id)));
        for _ in 0..25 {
            game.tick();
        }
        assert!(game.mobs().iter().next().is_none());
        assert_eq!(!game.orbs().is_empty(), by_a_player, "{by_a_player}");
    }
}
