use std::collections::HashSet;

use blazerod_data::{Block, BlockState, Item};
use blazerod_protocol::play::Clientbound;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::{Cell, Interaction, RAYS, as_java_set, blown, read, resistance};
use crate::collision::BlockView;
use crate::game::Game;
use crate::game::movement::tests::{packets, world};
use crate::inventory::{Slot, Stack};
use crate::loaded_chunks::LoadedChunks;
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
    for block in [Block::OBSIDIAN, Block::WATER, Block::TRIAL_SPAWNER] {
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

/// Each kind decays by its own rule, whatever the two others say.
#[test]
fn each_kind_of_explosion_decays_by_its_own_rule() {
    let kinds = [
        ("tnt", Interaction::Tnt),
        ("block", Interaction::Block),
        ("mob", Interaction::Mob),
    ];
    for (own, interaction) in kinds {
        let count = |decay: bool| {
            let mut game = flat();
            for (other, _) in kinds {
                let rule = if other == own { decay } else { !decay };
                let line = format!("gamerule {other}_explosion_drop_decay {rule}");
                game.run_console(&line, true);
            }
            cube(&mut game, Block::DIRT);
            game.explode(MIDDLE, 4.0, interaction);
            dropped(&game, item("minecraft:dirt")).0
        };
        let (all, some) = (count(false), count(true));
        assert!(all > 20 && some < all * 2 / 3, "{own}: {some} of {all}");
    }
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

/// `getRandomShortFuse`: from an eighth of a fuse to three eighths.
#[test]
fn the_short_fuses_are_from_10_to_29_ticks() {
    let mut game = flat();
    for _ in 0..600 {
        game.set_off_tnt([0, -50, 0], None);
    }
    let lit = game.entities.store.of::<Tnt>();
    let fuses: Vec<i32> = lit.iter().map(|tnt| tnt.fuse).collect();
    let ends = (fuses.iter().min(), fuses.iter().max());
    assert_eq!(ends, (Some(&10), Some(&29)));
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
    let debris: Vec<_> = big.block_particles.0.iter().collect();
    let debris: Vec<_> = debris
        .iter()
        .map(|one| (one.scaling, one.speed, one.weight.0))
        .collect();
    assert_eq!(debris, [(0.5, 1.0, 1), (1.0, 1.0, 1)]);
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

/// One draw for each of the 1352 rays, then those of the shuffle, one less than the cells.
#[test]
fn the_rays_and_the_shuffle_draw_from_the_level() {
    let (mut game, id) = world(GameType::Spectator, &[]);
    game.players.get_mut(&id).unwrap().player.position = [0.5, -49.5, 3.5];
    packets(&mut game, id);
    let mut expected = game.loot.level.clone();
    game.explode(MIDDLE, 4.0, Interaction::Tnt);
    let count = packets(&mut game, id)
        .into_iter()
        .find_map(|packet| match packet {
            Clientbound::Explode(packet) => Some(packet.block_count),
            _ => None,
        })
        .expect("told");
    for _ in 0..1352 {
        expected.next_float();
    }
    for left in (2..=count).rev() {
        expected.next_int_bounded(left);
    }
    assert!(count > 100, "{count}");
    assert_eq!(game.loot.level.next_long(), expected.next_long());
}

#[test]
fn the_cells_come_in_the_order_of_their_set() {
    let mut game = flat();
    let cells = blown(
        &game.chunks,
        [0.5, -60.0, 0.5],
        4.0,
        &mut game.loot.level,
        resistance,
    );
    assert_eq!(cells, as_java_set(cells.clone()));
}

#[test]
fn no_stack_of_the_drops_holds_more_than_16() {
    let mut game = flat();
    cube(&mut game, Block::DIRT);
    game.explode(MIDDLE, 4.0, Interaction::Tnt);
    let counts: Vec<i32> = game.items().iter().map(|one| one.stack.count).collect();
    assert_eq!(counts.iter().max(), Some(&16), "{counts:?}");
}

#[test]
fn without_block_drops_nothing_falls() {
    let mut game = flat();
    game.run_console("gamerule block_drops false", true);
    cube(&mut game, Block::DIRT);
    game.explode(MIDDLE, 4.0, Interaction::Tnt);
    assert_eq!(at(&game, [0, -50, 0]), Block::AIR);
    assert_eq!(game.items().iter().count(), 0);
}

/// Whether a TNT summoned with `data` and no time left breaks the floor under it.
fn breaks(rule: bool, data: &str) -> bool {
    let mut game = flat();
    game.run_console(&format!("gamerule tnt_explodes {rule}"), true);
    game.run_console(&format!("summon tnt 0.5 -60 0.5 {data}"), true);
    for _ in 0..3 {
        game.tick();
    }
    at(&game, [0, Y - 1, 0]) == Block::AIR
}

#[test]
fn its_power_is_read_and_the_rule_holds_it_back() {
    assert!(breaks(true, "{fuse:1s}"));
    for none in ["0f", "0d", "0", "0b"] {
        let data = format!("{{fuse:1s,explosion_power:{none}}}");
        assert!(!breaks(true, &data), "{none}");
    }
    assert!(!breaks(false, "{fuse:1s}"));
}

/// A ray of power 4 starts with 5.2 at the most and loses a step of 0.3 for 0.225 of it: in the
/// air it reaches 7 blocks.
#[test]
fn a_ray_goes_as_far_as_its_strength_takes_it() {
    let mut game = flat();
    let cells = blown(&game.chunks, MIDDLE, 4.0, &mut game.loot.level, resistance);
    let far = cells
        .iter()
        .map(|cell| {
            let apart = (0..3).map(|a| (f64::from(cell[a]) + 0.5 - MIDDLE[a]).powi(2));
            apart.sum::<f64>().sqrt()
        })
        .fold(0.0, f64::max);
    assert!((6.0..7.8).contains(&far), "{far}");
}

/// Dust which a block cuts from the dust above it: the block going, the TNT beside that one is
/// powered, and lit in the same explosion.
#[test]
fn what_a_block_going_powers_is_lit_at_once() {
    let mut game = flat();
    set(&mut game, [-1, Y, 0], Block::REDSTONE_BLOCK.default_state());
    set(&mut game, [1, Y, 0], Block::STONE.default_state());
    set(&mut game, [0, Y + 1, 0], Block::STONE.default_state());
    game.run_console("setblock 0 -60 0 redstone_wire", true);
    game.run_console("setblock 1 -59 0 redstone_wire", true);
    set(&mut game, [2, Y + 1, 0], Block::TNT.default_state());
    assert_eq!(at(&game, [2, Y + 1, 0]), Block::TNT);
    game.blow_up(&mut [[0, Y + 1, 0]], None, None);
    assert_eq!(at(&game, [2, Y + 1, 0]), Block::AIR);
    assert_eq!(game.entities.store.of::<Tnt>().len(), 1);
}

/// `MovingPistonBlock.getDrops`: what a piston carries falls when its cell is blown.
#[test]
fn the_block_which_a_piston_carries_is_not_lost() {
    for (block, name) in [
        (Block::DIRT, "minecraft:dirt"),
        (Block::TNT, "minecraft:tnt"),
    ] {
        carried_and_blown(block, name);
    }
}

fn carried_and_blown(block: Block, name: &str) {
    let mut game = flat();
    let piston = Block::PISTON.default_state();
    let piston = piston.with_property("facing", "east").expect("facing");
    set(&mut game, [0, -50, 0], piston);
    set(&mut game, [1, -50, 0], block.default_state());
    set(
        &mut game,
        [-1, -50, 0],
        Block::REDSTONE_BLOCK.default_state(),
    );
    game.tick();
    assert_eq!(at(&game, [2, -50, 0]), Block::MOVING_PISTON);
    game.explode([2.5, -49.5, 1.5], 4.0, Interaction::Tnt);
    assert_eq!(at(&game, [2, -50, 0]), Block::AIR);
    assert_eq!(dropped(&game, item(name)).0, 1);
}

#[test]
fn the_blocks_go_in_an_order_drawn() {
    let mut game = flat();
    let row: [[i32; 3]; 20] = std::array::from_fn(|x| [x as i32, -50, 0]);
    let mut cells = row;
    game.blow_up(&mut cells, None, None);
    assert_ne!(cells, row);
}

/// Nothing else has been written since the box was filled: its entry is behind.
#[test]
fn a_box_filled_and_blown_at_once_keeps_what_it_holds() {
    let mut game = flat();
    game.run_console("setblock 1 -50 0 shulker_box", true);
    let mut slots = game.chunks.container([1, -50, 0]).expect("a box").to_vec();
    slots[0] = Slot::Stack(Stack::plain(item("minecraft:diamond"), 3));
    assert!(game.chunks.set_container([1, -50, 0], &slots));
    game.blow_up(&mut [[1, -50, 0]], None, None);
    assert_eq!(crate::game::broken_tests::lying(&game, Item::DIAMOND), 3);
}

/// The same cells whether each is read once or for every ray, past what is kept too.
#[test]
fn reading_each_cell_once_changes_nothing() {
    let (mut game, _) = world(GameType::Creative, &[]);
    for x in -20..=20 {
        for z in -20..=20 {
            if (x * 7 + z * 3) % 5 == 0 {
                let stone = Block::STONE.default_state();
                game.chunks.change_block([x, -59, z], stone, UPDATE_ALL);
            }
        }
    }
    for (power, seed) in [(4.0, 7), (14.0, 8)] {
        let center = [0.5, -58.7, 0.5];
        let mut random = LegacyRandom::new(seed);
        let kept = blown(&game.chunks, center, power, &mut random, resistance);
        let mut random = LegacyRandom::new(seed);
        assert_eq!(kept, ray_by_ray(&game.chunks, center, power, &mut random));
        assert!(!kept.is_empty());
    }
}

fn ray_by_ray(
    chunks: &LoadedChunks,
    center: [f64; 3],
    power: f32,
    random: &mut LegacyRandom,
) -> Vec<[i32; 3]> {
    let (mut seen, mut cells) = (HashSet::new(), Vec::new());
    let on_side = |i| i == 0 || i == RAYS - 1;
    for x in 0..RAYS {
        for y in 0..RAYS {
            for z in 0..RAYS {
                if !(on_side(x) || on_side(y) || on_side(z)) {
                    continue;
                }
                let way = [x, y, z].map(|i| f64::from(i as f32 / 15.0 * 2.0 - 1.0));
                let length = way.iter().map(|c| c * c).sum::<f64>().sqrt();
                let step = way.map(|c| c / length * f64::from(0.3_f32));
                let mut left = power * (0.7 + random.next_float() * 0.6);
                let mut at = center;
                while left > 0.0 {
                    let cell = at.map(|c| c.floor() as i32);
                    let Cell::Takes { loss, .. } = read(chunks, cell, resistance) else {
                        break;
                    };
                    left -= loss;
                    if left > 0.0 && seen.insert(cell) {
                        cells.push(cell);
                    }
                    at = [0, 1, 2].map(|a| at[a] + step[a]);
                    left -= 0.225_000_01;
                }
            }
        }
    }
    as_java_set(cells)
}

/// The tick in which 1,000 TNT go off at once, for the figures of a pull request:
/// `cargo test --release -p blazerod-game --lib -- --ignored --nocapture a_thousand_tnt`.
#[test]
#[ignore = "a measurement, for a quiet machine"]
fn a_thousand_tnt() {
    let (mut game, _) = world(GameType::Creative, &[]);
    for _ in 0..1000 {
        game.prime_tnt([0, Y, 0]);
    }
    let mut longest = std::time::Duration::ZERO;
    for _ in 0..100 {
        let start = std::time::Instant::now();
        game.tick();
        longest = longest.max(start.elapsed());
    }
    assert!(game.entities.store.of::<Tnt>().is_empty());
    println!("longest tick: {longest:?}");
}
