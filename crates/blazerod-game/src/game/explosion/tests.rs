use blazerod_data::{Block, BlockState, Item};
use blazerod_protocol::play::Clientbound;
use blazerod_world::save::GameType;

use super::{Interaction, as_java_set, resistance};
use crate::collision::BlockView;
use crate::game::Game;
use crate::game::movement::tests::{packets, world};
use crate::inventory::{Slot, Stack};
use crate::tnt::Tnt;
use crate::world_change::UPDATE_ALL;

/// The flat world of the tests has stone up to -61.
const Y: i32 = -60;
/// Above the floor, in the air.
const MIDDLE: [f64; 3] = [0.5, -49.5, 0.5];

fn flat() -> Game {
    world(GameType::Spectator, &[]).0
}

fn set(game: &mut Game, pos: [i32; 3], state: BlockState) {
    game.chunks.change_block(pos, state, UPDATE_ALL);
}

fn at(game: &Game, [x, y, z]: [i32; 3]) -> Block {
    game.chunks.block_state(x, y, z).expect("loaded").block()
}

/// How many of `item` lie on the ground, and in how many stacks.
fn dropped(game: &Game, item: Item) -> (i32, usize) {
    let items = game.items();
    let of = items.iter().filter(|one| one.stack.kind.item == item);
    let counts: Vec<i32> = of.map(|one| one.stack.count).collect();
    (counts.iter().sum(), counts.len())
}

fn item(name: &str) -> Item {
    Item::from_name(name).expect("item")
}

/// A cube of `block` of 5 a side around the middle.
fn cube(game: &mut Game, block: Block) {
    for x in -2..=2 {
        for y in -52..=-48 {
            for z in -2..=2 {
                set(game, [x, y, z], block.default_state());
            }
        }
    }
}

#[test]
fn a_tnt_which_burns_down_digs_a_hole() {
    let mut game = flat();
    game.prime_tnt([0, Y, 0]);
    for _ in 0..79 {
        game.tick();
    }
    assert_eq!(at(&game, [0, Y - 1, 0]), Block::STONE);
    game.tick();
    assert_eq!(at(&game, [0, Y - 1, 0]), Block::AIR);
    // Without decay, as TNT is by default, each block leaves its item, joined with others.
    let (count, stacks) = dropped(&game, item("minecraft:cobblestone"));
    assert!(count > 4 && stacks < count as usize, "{count} {stacks}");
}

#[test]
fn with_its_decay_on_part_of_the_drops_is_lost() {
    let count = |decay| {
        let mut game = flat();
        game.run_console(&format!("gamerule tnt_explosion_drop_decay {decay}"), true);
        cube(&mut game, Block::DIRT);
        game.explode(MIDDLE, 4.0, Interaction::Tnt);
        dropped(&game, item("minecraft:dirt")).0
    };
    let (all, some) = (count(false), count(true));
    assert!(all > 20 && some < all * 2 / 3, "{some} of {all}");
}

#[test]
fn hard_blocks_and_water_hold() {
    for block in [Block::OBSIDIAN, Block::WATER] {
        let mut game = flat();
        cube(&mut game, block);
        game.explode(MIDDLE, 4.0, Interaction::Tnt);
        assert_eq!(at(&game, [1, -50, 0]), block);
    }
    let waterlogged = Block::OAK_SLAB.default_state();
    let waterlogged = waterlogged.with_property("waterlogged", "true");
    assert_eq!(resistance(waterlogged.expect("a slab")), Some(100.0));
    assert_eq!(resistance(Block::AIR.default_state()), None);
    assert_eq!(resistance(Block::STONE.default_state()), Some(6.0));
}

#[test]
fn the_game_rules_say_what_each_kind_takes() {
    let takes = |rule: &str, interaction| {
        let mut game = flat();
        game.run_console(rule, true);
        set(&mut game, [1, -50, 0], Block::DIRT.default_state());
        game.explode(MIDDLE, 4.0, interaction);
        at(&game, [1, -50, 0]) == Block::AIR
    };
    let as_is = "gamerule mob_griefing true";
    assert!(!takes(as_is, Interaction::None));
    assert!(takes(as_is, Interaction::Block));
    assert!(takes(as_is, Interaction::Mob));
    assert!(!takes("gamerule mob_griefing false", Interaction::Mob));
    assert!(takes("gamerule mob_griefing false", Interaction::Tnt));
}

#[test]
fn another_tnt_goes_off_soon_after() {
    let mut game = flat();
    set(&mut game, [2, -50, 0], Block::TNT.default_state());
    game.explode(MIDDLE, 4.0, Interaction::Tnt);
    assert_eq!(at(&game, [2, -50, 0]), Block::AIR);
    let lit: Vec<&Tnt> = game.entities.store.of::<Tnt>().iter().collect();
    assert_eq!(lit.len(), 1);
    assert!((10..30).contains(&lit[0].fuse), "{}", lit[0].fuse);
    assert_eq!(dropped(&game, item("minecraft:tnt")), (0, 0));
}

/// Every diamond put in a container once it stands comes out once, not yet written in its entry
/// as it goes.
#[test]
fn what_a_container_holds_drops_once() {
    for container in [
        "chest",
        "trapped_chest",
        "barrel",
        "hopper",
        "furnace",
        "dispenser",
        "dropper",
        "brewing_stand",
    ] {
        let mut game = flat();
        game.run_console(&format!("setblock 1 -50 0 {container}"), true);
        let mut slots = game
            .chunks
            .container([1, -50, 0])
            .expect(container)
            .to_vec();
        slots[0] = Slot::Stack(Stack::plain(item("minecraft:diamond"), 3));
        assert!(game.chunks.set_container([1, -50, 0], &slots));
        game.explode(MIDDLE, 4.0, Interaction::Tnt);
        assert_eq!(at(&game, [1, -50, 0]), Block::AIR, "{container}");
        let loose = dropped(&game, item("minecraft:diamond")).0;
        assert_eq!(loose, 3, "{container}");
    }
}

#[test]
fn those_near_are_told() {
    let (mut game, id) = world(GameType::Spectator, &[]);
    let told = |game: &mut Game, from: f64, power, interaction| {
        game.players.get_mut(&id).expect("in").player.position = [from, -50.0, 0.5];
        packets(game, id);
        game.explode(MIDDLE, power, interaction);
        packets(game, id)
            .into_iter()
            .find_map(|packet| match packet {
                Clientbound::Explode(explode) => Some(explode),
                _ => None,
            })
    };
    let big = told(&mut game, 0.5, 4.0, Interaction::Tnt).expect("told");
    assert_eq!(big.radius, 4.0);
    assert!(big.block_count > 100, "{}", big.block_count);
    let small = told(&mut game, 0.5, 1.0, Interaction::Tnt).expect("told");
    assert_ne!(big.particle, small.particle);
    let kept = told(&mut game, 0.5, 4.0, Interaction::None).expect("told");
    assert_eq!(kept.particle, small.particle);
    assert!(told(&mut game, 65.0, 4.0, Interaction::Tnt).is_none());
}

/// The slot of each in a table of 16, then of 32 once there are more than 12.
#[test]
fn the_cells_are_gone_through_as_a_java_set_would() {
    let row = |count: i32| (0..count).rev().map(|x| [x, 0, 0]).collect::<Vec<_>>();
    let sorted = |count: i32| (0..count).map(|x| [x, 0, 0]).collect::<Vec<_>>();
    assert_eq!(as_java_set(row(12)), sorted(12));
    // In one slot, they stay as they came.
    let same = vec![[16, 0, 0], [0, 0, 0]];
    assert_eq!(as_java_set(same.clone()), same);
    let mut grown = same;
    grown.extend((1..12).map(|x| [x, 0, 0]));
    assert_eq!(as_java_set(grown)[0], [0, 0, 0]);
}
