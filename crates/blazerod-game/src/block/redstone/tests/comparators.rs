//! Comparators beyond the random circuits: what they read in containers, what they keep.

use std::time::Instant;

use blazerod_data::{Block, BlockState, Item, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_world::ChunkPos;

use super::{Circuit, run, state, stone_under};
use crate::fluid::tests::chunks_to;
use crate::inventory::{Slot, Stack};

/// Where the comparator is; it looks west and gives east, to wire.
const AT: [i32; 3] = [0, 64, 0];
const BEHIND: [i32; 3] = [-1, 64, 0];
const FARTHER: [i32; 3] = [-2, 64, 0];
const AHEAD: [i32; 3] = [1, 64, 0];
const SIDE: [i32; 3] = [0, 64, 1];

fn comparator() -> Circuit {
    let comparator = state(Block::COMPARATOR, &[("facing", "west")]);
    let wire = Block::REDSTONE_WIRE.default_state();
    Circuit::new(&[
        stone_under(AT),
        stone_under(AHEAD),
        stone_under(SIDE),
        (AT, comparator),
        (AHEAD, wire),
    ])
}

/// What the wire ahead has, after the comparator's tick.
fn given(circuit: &mut Circuit) -> u8 {
    run(circuit, 2);
    let wire = circuit.state(AHEAD);
    wire.get(properties::POWER).expect("wire")
}

fn slots(size: usize, filled: usize, count: i32) -> Vec<Slot> {
    let item = Item::from_name("minecraft:cobblestone").expect("item");
    let stack = Slot::Stack(Stack::new(item, count, Compound::new()));
    (0..size)
        .map(|at| {
            if at < filled {
                stack.clone()
            } else {
                Slot::Empty
            }
        })
        .collect()
}

#[test]
fn what_comes_from_the_side_is_compared_or_taken_away() {
    let mut circuit = comparator();
    // Wire at the side, three blocks from its source: 13.
    for z in 2..=3 {
        circuit.set(stone_under([0, 64, z]).0, Block::STONE.default_state());
    }
    for z in 1..=3 {
        circuit.set([0, 64, z], Block::REDSTONE_WIRE.default_state());
    }
    circuit.set([0, 64, 4], Block::REDSTONE_BLOCK.default_state());
    circuit.set(BEHIND, Block::REDSTONE_BLOCK.default_state());
    assert_eq!(given(&mut circuit), 15);
    circuit.click(AT);
    assert_eq!(given(&mut circuit), 2);
    circuit.click(AT);
    assert_eq!(given(&mut circuit), 15);
    // As strong at the side as behind: on when it compares, off when it takes away.
    circuit.set(SIDE, Block::REDSTONE_BLOCK.default_state());
    assert_eq!(given(&mut circuit), 15);
    circuit.click(AT);
    assert_eq!(given(&mut circuit), 0);
}

#[test]
fn a_block_behind_or_behind_a_conductor_shows_how_full_it_is() {
    let cake = state(Block::CAKE, &[("bites", "2")]);
    let composter = state(Block::COMPOSTER, &[("level", "6")]);
    let cauldron = state(Block::WATER_CAULDRON, &[("level", "3")]);
    let frame = state(Block::END_PORTAL_FRAME, &[("eye", "true")]);
    let anchor = state(Block::RESPAWN_ANCHOR, &[("charges", "2")]);
    let nest = state(Block::BEE_NEST, &[("honey_level", "4")]);
    let lava = Block::LAVA_CAULDRON.default_state();
    let states: [(BlockState, u8); 7] = [
        (cake, 10),
        (composter, 6),
        (cauldron, 3),
        (frame, 15),
        (anchor, 7),
        (nest, 4),
        (lava, 3),
    ];
    for (block, signal) in states {
        for through in [false, true] {
            let mut circuit = comparator();
            if through {
                circuit.set(BEHIND, Block::STONE.default_state());
                circuit.set(FARTHER, block);
                // Nothing tells it from there: the conductor says so.
                circuit.set([-1, 64, -1], Block::REDSTONE_BLOCK.default_state());
                circuit.set([-1, 64, -1], Block::AIR.default_state());
            } else {
                circuit.set(BEHIND, block);
            }
            assert_eq!(given(&mut circuit), signal, "{block:?} {through}");
        }
    }
}

#[test]
fn a_container_which_changes_tells_the_comparator_by_itself() {
    for (block, through) in [(Block::BARREL, false), (Block::BARREL, true)] {
        let mut circuit = comparator();
        let at = if through { FARTHER } else { BEHIND };
        if through {
            circuit.set(BEHIND, Block::STONE.default_state());
        }
        circuit.set(at, block.default_state());
        for (filled, count, signal) in [(1, 1, 1), (9, 64, 5), (27, 64, 15), (0, 0, 0)] {
            assert!(circuit.chunks.set_container(at, &slots(27, filled, count)));
            assert_eq!(given(&mut circuit), signal, "{filled} of {count}");
        }
    }
    let mut circuit = comparator();
    circuit.set(BEHIND, Block::FURNACE.default_state());
    circuit.chunks.set_container(BEHIND, &slots(3, 2, 64));
    assert_eq!(given(&mut circuit), 10);
    circuit.set(BEHIND, Block::AIR.default_state());
    assert_eq!(given(&mut circuit), 0);
}

#[test]
fn a_double_chest_is_read_whole_and_gives_nothing_when_it_cannot_open() {
    let mut circuit = comparator();
    let half = |kind| state(Block::CHEST, &[("facing", "north"), ("type", kind)]);
    // Facing north, the left half has the right one to its east.
    let other = [-2, 64, 0];
    circuit.set(other, half("left"));
    circuit.set(BEHIND, half("right"));
    circuit.chunks.set_container(other, &slots(27, 27, 64));
    circuit.chunks.set_container(BEHIND, &slots(27, 1, 1));
    // Half of 54 slots full, and one item.
    assert_eq!(given(&mut circuit), 8);
    circuit.set([-2, 65, 0], Block::STONE.default_state());
    circuit.chunks.set_container(BEHIND, &slots(27, 2, 1));
    assert_eq!(given(&mut circuit), 0);
}

#[test]
fn what_cannot_be_read_leaves_the_comparator_as_it_is() {
    let mut circuit = comparator();
    circuit.set(BEHIND, Block::REDSTONE_BLOCK.default_state());
    assert_eq!(given(&mut circuit), 15);
    // What a sculk sensor gives a comparator is not known here.
    circuit.set(BEHIND, Block::SCULK_SENSOR.default_state());
    assert_eq!(given(&mut circuit), 15);
    circuit.set(BEHIND, Block::JUKEBOX.default_state());
    assert_eq!(given(&mut circuit), 0);
}

#[test]
fn chests_which_face_different_ways_are_not_one() {
    let mut circuit = comparator();
    let half = |facing, kind| state(Block::CHEST, &[("facing", facing), ("type", kind)]);
    circuit.set(FARTHER, half("south", "left"));
    circuit.set(BEHIND, half("north", "right"));
    circuit.chunks.set_container(FARTHER, &slots(27, 27, 64));
    circuit.chunks.set_container(BEHIND, &slots(27, 1, 1));
    assert_eq!(given(&mut circuit), 1);
}

#[test]
fn a_container_with_an_item_which_is_not_known_leaves_the_comparator_as_it_is() {
    for block in [Block::BARREL, Block::SHULKER_BOX] {
        let mut circuit = comparator();
        circuit.set(BEHIND, Block::REDSTONE_BLOCK.default_state());
        assert_eq!(given(&mut circuit), 15);
        circuit.set(BEHIND, block.default_state());
        let mut entity = entry(BEHIND, block, "minecraft:cobblestone", 0);
        let mut unknown = Compound::new();
        unknown.insert("Slot", Tag::Byte(0));
        unknown.insert("id", Tag::String("minecraft:no_such_item".into()));
        unknown.insert("count", Tag::Int(1));
        entity.insert("Items", Tag::List(vec![Tag::Compound(unknown)]));
        circuit.chunks.replace_container(BEHIND, entity);
        assert_eq!(given(&mut circuit), 15, "{block:?}");
    }
}

#[test]
fn what_it_gives_is_kept_with_its_chunk() {
    let chunk = ChunkPos { x: 0, z: 0 };
    let mut circuit = comparator();
    let saved = |c: &mut Circuit| {
        c.chunks.sync_containers(chunk);
        let entity = c.chunks.block_entity(AT)?;
        Some((
            entity.get("id").cloned(),
            entity.get("OutputSignal").cloned(),
        ))
    };
    let kept = |signal| {
        let id = Tag::String("minecraft:comparator".into());
        Some((Some(id), Some(Tag::Int(signal))))
    };
    circuit.set(BEHIND, state(Block::COMPOSTER, &[("level", "5")]));
    given(&mut circuit);
    assert_eq!(saved(&mut circuit), kept(5));
    // Read back, it gives what the file says.
    let mut entity = circuit.chunks.block_entity(AT).expect("kept").clone();
    entity.insert("OutputSignal", Tag::Int(9));
    circuit.chunks.keep_block_entity(AT, entity);
    circuit.chunks.hold_comparators(chunk);
    assert_eq!(circuit.chunks.output_of(AT), 9);
    circuit.set(AT, Block::AIR.default_state());
    assert_eq!(
        (saved(&mut circuit), circuit.chunks.output_of(AT)),
        (None, 0)
    );
}

#[test]
fn an_emptied_cauldron_tells_through_a_block_that_it_gives_nothing() {
    let mut circuit = comparator();
    circuit.set(BEHIND, Block::STONE.default_state());
    circuit.set(FARTHER, state(Block::WATER_CAULDRON, &[("level", "3")]));
    circuit.set([-1, 64, -1], Block::REDSTONE_BLOCK.default_state());
    circuit.set([-1, 64, -1], Block::AIR.default_state());
    assert_eq!(given(&mut circuit), 3);
    circuit.set(FARTHER, Block::CAULDRON.default_state());
    assert_eq!(given(&mut circuit), 0);
}

#[test]
fn what_it_gives_is_written_with_its_chunk_and_read_back() {
    let chunk = ChunkPos { x: 0, z: 0 };
    let mut circuit = comparator();
    circuit.set(BEHIND, state(Block::COMPOSTER, &[("level", "5")]));
    let start = Instant::now();
    // What the circuit itself wrote is taken first: only the comparator may mark it again.
    circuit.chunks.take_changed(start);
    circuit.tick();
    circuit.tick();
    let written = circuit.chunks.take_changed(start);
    let written = written.into_iter().find(|c| c.chunk.pos() == chunk);
    let written = written.expect("to be written");
    circuit.chunks.want(chunk, false);
    assert_eq!(circuit.chunks.output_of(AT), 0);
    circuit.chunks.want(chunk, true);
    circuit.chunks.insert(chunk, Ok(written));
    assert_eq!(circuit.chunks.output_of(AT), 5);
}

#[test]
fn an_output_which_changes_alone_has_its_chunk_written() {
    let chunk = ChunkPos { x: 0, z: 0 };
    // No block is written first: a chunk whose light is behind stays in the list of its own.
    let mut chunks = chunks_to(2);
    let start = Instant::now();
    chunks.take_changed(start);
    chunks.set_output(AT, 7);
    let written = chunks.take_changed(start);
    assert!(written.iter().any(|c| c.chunk.pos() == chunk));
}

#[test]
fn a_furnace_which_takes_fuel_tells_the_comparator() {
    let mut circuit = comparator();
    circuit.set(BEHIND, Block::FURNACE.default_state());
    let stack = |name, count| {
        let item = Item::from_name(name).expect("item");
        Slot::Stack(Stack::new(item, count, Compound::new()))
    };
    // 14 items of 3 times 64 give 2, 13 give 1: the fuel burnt makes the difference.
    let slots = [
        stack("minecraft:raw_iron", 13),
        stack("minecraft:coal", 1),
        Slot::Empty,
    ];
    circuit.chunks.set_container(BEHIND, &slots);
    assert_eq!(given(&mut circuit), 2);
    circuit.chunks.tick_containers(|_| true);
    assert_eq!(given(&mut circuit), 1);
}

#[test]
fn a_comparator_at_its_side_holds_a_repeater() {
    let repeater = state(Block::REPEATER, &[("facing", "west")]);
    let side = state(Block::COMPARATOR, &[("facing", "south")]);
    let cells = [
        stone_under(AT),
        stone_under(SIDE),
        (AT, repeater),
        (SIDE, side),
    ];
    let mut circuit = Circuit::new(&cells);
    circuit.set([0, 64, 2], Block::REDSTONE_BLOCK.default_state());
    run(&mut circuit, 2);
    let locked = circuit.state(AT).get(properties::LOCKED);
    assert_eq!(locked, Some(true));
}

/// An entry of `block` at `pos` whose first slots hold `count` of `item`, as a command leaves it.
fn entry([x, y, z]: [i32; 3], block: Block, item: &str, filled: usize) -> Compound {
    let mut entity = Compound::new();
    entity.insert("id", Tag::String(block.name().into()));
    for (key, value) in [("x", x), ("y", y), ("z", z)] {
        entity.insert(key, Tag::Int(value));
    }
    let item = Item::from_name(item).expect("item");
    let mut stack = Stack::plain(item, 1);
    stack.count = stack.kind.max;
    let stack = Slot::Stack(stack);
    let mut held = vec![Slot::Empty; crate::container::size(block)];
    held[..filled].fill(stack);
    crate::container::write(&mut entity, &held);
    entity
}

#[test]
fn each_container_gives_what_its_stacks_fill_of_it() {
    let pearl = "minecraft:ender_pearl";
    let shovel = "minecraft:iron_shovel";
    let stone = "minecraft:cobblestone";
    for (block, item, filled, signal) in [
        // Full stacks of 16 and of 1 fill their slot as much as one of 64.
        (Block::BARREL, pearl, 27, 15),
        (Block::BARREL, shovel, 14, 8),
        (Block::TRAPPED_CHEST, stone, 14, 8),
        (Block::HOPPER, stone, 3, 9),
        (Block::DROPPER, stone, 9, 15),
        (Block::DISPENSER, shovel, 1, 2),
        (Block::SHULKER_BOX, stone, 27, 15),
    ] {
        let mut circuit = comparator();
        circuit.set(BEHIND, block.default_state());
        let entity = entry(BEHIND, block, item, filled);
        circuit.chunks.replace_container(BEHIND, entity);
        assert_eq!(given(&mut circuit), signal, "{block:?} {item}");
        // Read again after it changes: what was kept of it is not.
        circuit
            .chunks
            .replace_container(BEHIND, entry(BEHIND, block, item, 0));
        assert_eq!(given(&mut circuit), 0, "{block:?} emptied");
    }
    // Waxed or not, two classes of bulb.
    let bulb = state(Block::COPPER_BULB, &[("lit", "true")]);
    let waxed = state(Block::WAXED_COPPER_BULB, &[("lit", "true")]);
    let cake = Block::CANDLE_CAKE.default_state();
    for (block, signal) in [(bulb, 15), (waxed, 15), (cake, 14)] {
        let mut circuit = comparator();
        circuit.set(BEHIND, block);
        assert_eq!(given(&mut circuit), signal, "{block:?}");
    }
}

#[test]
fn a_container_whose_loot_is_not_drawn_leaves_the_comparator_as_it_is() {
    for block in [Block::BARREL, Block::HOPPER] {
        let mut circuit = comparator();
        circuit.set(BEHIND, Block::REDSTONE_BLOCK.default_state());
        assert_eq!(given(&mut circuit), 15);
        circuit.set(BEHIND, block.default_state());
        let mut entity = entry(BEHIND, block, "minecraft:cobblestone", 0);
        let table = Tag::String("minecraft:chests/simple_dungeon".into());
        entity.insert("LootTable", table);
        circuit.chunks.replace_container(BEHIND, entity);
        assert_eq!(given(&mut circuit), 15, "{block:?}");
    }
}

#[test]
fn a_container_filled_as_it_is_placed_tells_the_comparator() {
    let mut circuit = comparator();
    circuit.set(BEHIND, Block::BARREL.default_state());
    assert_eq!(given(&mut circuit), 0);
    let entity = entry(BEHIND, Block::BARREL, "minecraft:cobblestone", 27);
    let mut fields = Compound::new();
    fields.insert("Items", entity.get("Items").expect("items").clone());
    circuit.chunks.fill_container(BEHIND, fields);
    assert_eq!(given(&mut circuit), 15);
}

#[test]
fn a_container_broken_behind_a_conductor_tells_the_comparator() {
    let mut circuit = comparator();
    circuit.set(BEHIND, Block::STONE.default_state());
    circuit.set(FARTHER, Block::BARREL.default_state());
    circuit.chunks.set_container(FARTHER, &slots(27, 27, 64));
    assert_eq!(given(&mut circuit), 15);
    circuit.set(FARTHER, Block::AIR.default_state());
    assert_eq!(given(&mut circuit), 0);
}

#[test]
fn a_block_powered_to_the_full_is_not_read_through() {
    let mut circuit = comparator();
    circuit.set(BEHIND, Block::STONE.default_state());
    circuit.set(FARTHER, Block::BARREL.default_state());
    circuit.chunks.set_container(FARTHER, &slots(27, 1, 1));
    assert_eq!(given(&mut circuit), 1);
    let lever = [-1, 64, -1];
    let on_the_side = [("face", "wall"), ("facing", "north")];
    circuit.set(lever, state(Block::LEVER, &on_the_side));
    circuit.click(lever);
    assert_eq!(given(&mut circuit), 15);
}

#[test]
fn a_brew_which_ends_tells_the_comparator() {
    let mut circuit = comparator();
    circuit.set(BEHIND, Block::BREWING_STAND.default_state());
    let stack = |name: &str, count, components| {
        let item = Item::from_name(name).expect("item");
        Slot::Stack(Stack::new(item, count, components))
    };
    let mut contents = Compound::new();
    contents.insert("potion", Tag::String("minecraft:water".into()));
    let mut water = Compound::new();
    water.insert("minecraft:potion_contents", Tag::Compound(contents));
    let mut bottle = Compound::new();
    bottle.insert("id", Tag::String("minecraft:potion".into()));
    bottle.insert("components", Tag::Compound(water));
    // One bottle and 6 others of 3 slots full by 64 give 4; the fuel burnt still does; an
    // ingredient used, 3.
    let slots = [
        stack("minecraft:potion", 1, bottle),
        Slot::Empty,
        Slot::Empty,
        stack("minecraft:nether_wart", 5, Compound::new()),
        stack("minecraft:blaze_powder", 1, Compound::new()),
    ];
    circuit.chunks.set_container(BEHIND, &slots);
    assert_eq!(given(&mut circuit), 4);
    for _ in 0..410 {
        circuit.chunks.tick_containers(|_| true);
    }
    assert_eq!(given(&mut circuit), 3);
}

/// `cargo test --release -p blazerod-game --lib cost_of_comparators -- --ignored --nocapture`.
///
/// 1,024 comparators, each reading a container in the same chunks: all filled, then all told
/// once more of a content which has not changed.
#[test]
#[ignore = "benchmark"]
fn cost_of_comparators() {
    let cells: Vec<[i32; 3]> = (0..1024)
        .map(|at| [at % 16 * 2 - 16, 64 + at / 256 * 2, at / 16 % 16 - 8])
        .collect();
    let comparator = state(Block::COMPARATOR, &[("facing", "west")]);
    for block in [Block::BARREL, Block::HOPPER, Block::SHULKER_BOX] {
        let mut circuit = Circuit::new(&[]);
        for &[x, y, z] in &cells {
            circuit.set([x, y - 1, z], Block::STONE.default_state());
            circuit.set([x, y, z], comparator);
            circuit.set([x - 1, y, z], block.default_state());
        }
        run(&mut circuit, 4);
        let size = crate::container::size(block);
        let start = Instant::now();
        for &[x, y, z] in &cells {
            let behind = [x - 1, y, z];
            if block == Block::BARREL {
                circuit.chunks.set_container(behind, &slots(size, size, 64));
            } else {
                let entity = entry(behind, block, "minecraft:cobblestone", size);
                circuit.chunks.replace_container(behind, entity);
            }
        }
        let filled = start.elapsed();
        run(&mut circuit, 4);
        assert!(cells.iter().all(|&pos| circuit.chunks.output_of(pos) == 15));
        let start = Instant::now();
        for &[x, y, z] in &cells {
            circuit.chunks.output_changed([x - 1, y, z], block);
        }
        let told = start.elapsed();
        println!("{block:?}: filled {filled:?}, told again {told:?}");
    }
}
