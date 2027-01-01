use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{Block, Item, MobEffect};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::save::{Difficulty, GameType};

use super::*;
use crate::effect::Instance;
use crate::game::Input;
use crate::game::mobs::tests::{only, ready, received, run};
use crate::world_change::UPDATE_ALL;

/// The foot of the shapes built here, on the flat world.
const FOOT: [i32; 3] = [4, -60, 4];

fn set(game: &mut Game, at: [i32; 3], block: Block) {
    assert!(
        game.chunks
            .change_block(at, block.default_state(), UPDATE_ALL)
    );
}

fn there(game: &Game, [x, y, z]: [i32; 3]) -> Block {
    game.chunks.block_state(x, y, z).unwrap().block()
}

/// The cell `along` the arms from their middle and `up` from the foot.
fn cell(axis: usize, along: i32, up: i32) -> [i32; 3] {
    let mut at = FOOT;
    at[axis] += along;
    at[1] += up;
    at
}

/// The T of soul sand, its arms along `axis`, with the skulls of `skulls` on it.
fn body(game: &mut Game, axis: usize, skulls: &[i32]) {
    set(game, cell(axis, 0, 0), Block::SOUL_SAND);
    for along in -1..=1 {
        set(game, cell(axis, along, 1), Block::SOUL_SOIL);
    }
    for &along in skulls {
        set(game, cell(axis, along, 2), Block::WITHER_SKELETON_SKULL);
    }
}

fn built() -> (Game, i32) {
    let (mut game, player) = ready();
    body(&mut game, 0, &[-1, 0, 1]);
    game.take_out(player);
    game.build_wither(cell(0, 1, 2));
    (game, player)
}

fn ticks(game: &mut Game, count: i32) {
    for _ in 0..count {
        game.tick();
    }
}

fn bars(seen: &[String]) -> Vec<&String> {
    let bars = seen.iter().filter(|packet| packet.starts_with("BossEvent"));
    bars.collect()
}

#[test]
fn the_third_skull_a_player_places_makes_a_wither() {
    let (mut game, player) = crate::game::movement::tests::world(GameType::Creative, &[]);
    body(&mut game, 0, &[-1, 0]);
    assert_eq!(game.mobs().iter().count(), 0);
    let skull = crate::inventory::Stack::plain(Item::WITHER_SKELETON_SKULL, 1);
    let inventory = game
        .players
        .get_mut(&player)
        .unwrap()
        .player
        .inventory_mut();
    inventory.slots[0] = crate::inventory::Slot::Stack(skull);
    game.players.get_mut(&player).unwrap().player.position = [6.5, -60.0, 6.5];
    let [x, y, z] = cell(0, 1, 1);
    let click = Input::UseItemOn {
        position: BlockPos { x, y, z },
        face: Face::Up,
        cursor: [0.5, 1.0, 0.5],
        sequence: 1,
        offhand: false,
    };
    game.input(player, click).unwrap();
    for along in -1..=1 {
        assert_eq!(there(&game, cell(0, along, 2)), Block::AIR);
        assert_eq!(there(&game, cell(0, along, 1)), Block::AIR);
    }
    assert_eq!(there(&game, FOOT), Block::AIR);
    let wither = only(&game);
    assert_eq!(wither.species.name, "entity.minecraft.wither");
    assert_eq!(wither.position, [4.5, -59.45, 4.5]);
    assert_eq!((wither.yaw, wither.wither.birth), (90.0, 220));
    assert_eq!((wither.health, wither.wither.bar), (100.0, 0.0));
    ticks(&mut game, 1);
    let seen = received(&mut game, player);
    let broken = seen.iter().filter(|packet| packet.contains("event: 2001"));
    assert_eq!(broken.count(), 9);
    let bar = bars(&seen);
    assert!(bar[0].contains("action: Add"), "{bar:?}");
    assert!(bar[0].contains("color: VarInt(5)"), "{bar:?}");
}

#[test]
fn it_is_built_any_way_round() {
    // Arms along z.
    let (mut game, _) = ready();
    body(&mut game, 2, &[-1, 0, 1]);
    game.build_wither(cell(2, 0, 2));
    assert_eq!(only(&game).yaw, 0.0);
    // Hanging from its foot.
    let (mut game, _) = ready();
    set(&mut game, cell(0, 0, 3), Block::SOUL_SAND);
    for along in -1..=1 {
        set(&mut game, cell(0, along, 2), Block::SOUL_SAND);
        set(&mut game, cell(0, along, 1), Block::WITHER_SKELETON_SKULL);
    }
    game.build_wither(cell(0, 0, 1));
    assert_eq!(only(&game).position, [4.5, -56.45, 4.5]);
}

#[test]
fn a_wrong_shape_or_peaceful_makes_nothing() {
    for wrong in 0..3 {
        let (mut game, _) = ready();
        body(&mut game, 0, &[-1, 0, 1]);
        match wrong {
            0 => game.rules.difficulty = Difficulty::Peaceful,
            // No air under the arms.
            1 => set(&mut game, cell(0, 1, 0), Block::STONE),
            _ => set(&mut game, cell(0, -1, 1), Block::SAND),
        }
        game.build_wither(cell(0, 0, 2));
        assert_eq!(game.mobs().iter().count(), 0, "{wrong}");
        assert_eq!(there(&game, FOOT), Block::SOUL_SAND);
    }
    let (mut game, _) = ready();
    body(&mut game, 0, &[-1, 1]);
    game.build_wither(cell(0, 1, 2));
    assert_eq!(game.mobs().iter().count(), 0);
}

#[test]
fn a_dispenser_places_the_skull_over_the_body_and_keeps_it_without_one() {
    // The skulls there, and whether a wither comes of it; without one, whether the body stands.
    for (skulls, body_stands) in [
        (&[-1, 0][..], true),
        (&[-1][..], true),
        (&[-1, 0][..], false),
    ] {
        let (mut game, _) = ready();
        body(&mut game, 0, skulls);
        if !body_stands {
            set(&mut game, FOOT, Block::AIR);
        }
        let [x, y, z] = cell(0, 1, 2);
        let from = [x, y, z + 1];
        set(&mut game, from, Block::DISPENSER);
        let skull = crate::inventory::Stack::plain(Item::WITHER_SKELETON_SKULL, 2);
        let mut slots = game.chunks.container(from).unwrap().to_vec();
        slots[0] = crate::inventory::Slot::Stack(skull);
        game.chunks.set_container(from, &slots);
        game.tick_dropper(from);
        let left = crate::game::dispensers::tests::left(&mut game, from);
        assert_eq!(left, if body_stands { 1 } else { 2 });
        let built = body_stands && skulls.len() == 2;
        assert_eq!(game.mobs().iter().count(), usize::from(built));
        let placed = body_stands && !built;
        let skull = Block::WITHER_SKELETON_SKULL;
        assert_eq!(there(&game, [x, y, z]) == skull, placed);
    }
}

#[test]
fn its_birth_fills_the_bar_and_ends_with_a_blast() {
    let (mut game, player) = built();
    let beside = [6, -60, 4];
    set(&mut game, beside, Block::DIRT);
    ticks(&mut game, 110);
    let half = only(&game).wither.bar;
    assert!((half - 0.5).abs() < 0.01, "{half}");
    ticks(&mut game, 109);
    assert_eq!(only(&game).wither.birth, 1);
    assert_eq!(there(&game, beside), Block::DIRT);
    let before = received(&mut game, player);
    let moved = before.iter().filter(|packet| packet.contains("Progress("));
    assert!(moved.count() >= 200);
    assert!(!before.iter().any(|packet| packet.contains("event: 1023")));
    ticks(&mut game, 1);
    assert_eq!(there(&game, beside), Block::AIR);
    let wither = only(&game);
    // Its own blast does it no harm.
    assert_eq!((wither.wither.birth, wither.health), (0, 300.0));
    let seen = received(&mut game, player);
    assert!(seen.iter().any(|packet| packet.contains("event: 1023")));
}

#[test]
fn the_blast_leaves_the_blocks_without_mob_griefing() {
    let (mut game, _) = built();
    run(&mut game, "gamerule mob_griefing false");
    set(&mut game, [6, -60, 4], Block::DIRT);
    ticks(&mut game, 221);
    assert_eq!(there(&game, [6, -60, 4]), Block::DIRT);
}

#[test]
fn nothing_takes_hold_of_it_and_nothing_hurts_it_while_it_is_born() {
    let (mut game, player) = built();
    let id = only(&game).id;
    let generic = DAMAGE_TYPE.registry.id("minecraft:generic").unwrap();
    // `wither_immune_to`.
    let drown = DAMAGE_TYPE.registry.id("minecraft:drown").unwrap();
    assert!(!game.hurt_mob(id, generic, 10.0, Some(player)));
    let poison = Instance::new(600, 0);
    let mob = game.entities.store.get_mut::<Mob>(id).unwrap();
    assert!(!mob.add_effect(MobEffect::POISON, poison));
    ticks(&mut game, 221);
    assert!(!game.hurt_mob(id, drown, 10.0, None));
    assert!(game.hurt_mob(id, generic, 10.0, Some(player)));
    assert!(only(&game).health < 300.0);
}

#[test]
fn what_takes_it_away_takes_its_bar() {
    for way in ["kill @e[type=wither]", "difficulty peaceful"] {
        let (mut game, player) = built();
        ticks(&mut game, 5);
        game.take_out(player);
        run(&mut game, way);
        ticks(&mut game, 30);
        let seen = received(&mut game, player);
        let bar = bars(&seen);
        assert!(
            bar.last().unwrap().contains("action: Remove"),
            "{way}: {bar:?}"
        );
    }
}

#[test]
fn a_player_who_goes_far_or_to_the_nether_loses_the_bar() {
    for way in [
        "tp @e[type=wither] 2000 -60 2000",
        "execute in the_nether run tp @a 0 100 0",
    ] {
        let (mut game, player) = built();
        assert!(game.open_dimension("minecraft:the_nether"));
        ticks(&mut game, 5);
        game.take_out(player);
        run(&mut game, way);
        game.input(player, Input::Loaded).unwrap();
        ticks(&mut game, 30);
        let seen = received(&mut game, player);
        let bar = bars(&seen);
        let last = bar.iter().rev().find(|bar| bar.contains("action: Remove"));
        assert!(last.is_some(), "{way}: {bar:?}");
    }
}

#[test]
fn the_ticks_of_its_birth_are_saved() {
    let (mut game, _) = built();
    ticks(&mut game, 20);
    let mob = only(&game);
    let saved = mob.save();
    assert_eq!(
        saved.get("Invul").and_then(blazerod_nbt::Tag::as_int),
        Some(200)
    );
    run(&mut game, "kill @e[type=wither]");
    ticks(&mut game, 30);
    run(&mut game, "summon wither 4 -50 4 {Invul:40}");
    assert_eq!(only(&game).wither.birth, 40);
}

#[test]
fn it_sinks_slowly_when_nothing_holds_it_up() {
    let (mut game, _) = ready();
    run(&mut game, "summon wither 4 -30 4");
    let mut fastest = 0.0_f64;
    for _ in 0..60 {
        let from = only(&game).position[1];
        ticks(&mut game, 1);
        fastest = fastest.max(from - only(&game).position[1]);
    }
    // A fall which is not slowed passes a block a tick in that time.
    assert!(fastest > 0.05 && fastest < 0.25, "{fastest}");
}

#[test]
fn a_nether_portal_does_not_take_it() {
    let (mut game, _) = ready();
    for up in 0..4 {
        let portal = [4, -60 + up, 4];
        set(&mut game, portal, Block::NETHER_PORTAL);
    }
    assert!(game.open_dimension("minecraft:the_nether"));
    run(&mut game, "summon wither 4.5 -60 4.5 {NoAI:1b}");
    ticks(&mut game, 200);
    assert_eq!(only(&game).position[0], 4.5);
}
