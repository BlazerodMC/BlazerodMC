use blazerod_data::{Block, BlockState, Item, SoundEvent, properties};
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_protocol::play::Clientbound;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::window::tests::use_block;
use crate::game::{Game, Input};
use crate::inventory::{Inventory, Slot};
use crate::world_change::UPDATE_ALL;

const AT: [i32; 3] = [2, FLOOR as i32, 0];
const OFFHAND: usize = 40;

fn hive(block: Block, level: &str) -> BlockState {
    let state = block.default_state();
    state.with_property("honey_level", level).expect("level")
}

fn stack(text: &str) -> Slot {
    let units: Vec<u16> = text.encode_utf16().collect();
    let (tag, _) = snbt::parse_argument(&units, 0).unwrap();
    crate::inventory::read_slot(&tag)
}

/// A player with `held` in their hand, before a full hive.
fn before(mode: GameType, block: Block, level: &str, held: &str) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    game.chunks.change_block(AT, hive(block, level), UPDATE_ALL);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    *player.inventory_mut() = Inventory::read(&Compound::new());
    let selected = usize::from(player.selected_slot);
    player.inventory_mut().slots[selected] = stack(held);
    packets(&mut game, id);
    (game, id)
}

fn honey(game: &Game, [x, y, z]: [i32; 3]) -> Option<u8> {
    let state = game.chunks.block_state(x, y, z).unwrap();
    state.get(properties::HONEY_LEVEL)
}

/// The item, count and damage of the `Inventory` slot.
fn slot(game: &Game, id: i32, slot: usize) -> Option<(Item, i32, i32)> {
    let inventory = game.players[&id].player.inventory();
    match &inventory.slots[slot] {
        Slot::Stack(stack) => {
            let damage = match stack.component("damage") {
                Some(Tag::Int(damage)) => *damage,
                _ => 0,
            };
            Some((stack.kind.item, stack.count, damage))
        }
        _ => None,
    }
}

fn hand(game: &Game, id: i32) -> Option<(Item, i32, i32)> {
    let selected = usize::from(game.players[&id].player.selected_slot);
    slot(game, id, selected)
}

/// The items on the ground, with their counts.
fn lying(game: &mut Game) -> i32 {
    game.tick();
    let items = game.items();
    items.iter().map(|item| item.stack.count).sum()
}

fn heard(game: &mut Game, id: i32) -> Vec<i32> {
    let sent = packets(game, id).into_iter();
    sent.filter_map(|packet| match packet {
        Clientbound::Sound(sound) => sound.sound.registered(),
        _ => None,
    })
    .collect()
}

#[test]
fn shears_take_three_combs_from_a_full_hive_and_wear() {
    for block in [Block::BEEHIVE, Block::BEE_NEST] {
        let (mut game, id) = before(
            GameType::Survival,
            block,
            "5",
            "{id:\"minecraft:shears\",count:1}",
        );
        use_block(&mut game, id, AT, false);
        assert_eq!(honey(&game, AT), Some(0));
        assert_eq!(hand(&game, id), Some((Item::SHEARS, 1, 1)));
        let shear = i32::from(SoundEvent::BLOCK_BEEHIVE_SHEAR.id());
        assert!(heard(&mut game, id).contains(&shear));
        assert_eq!(lying(&mut game), 3);
    }
}

#[test]
fn a_bottle_of_the_stack_becomes_honey() {
    let bottles = "{id:\"minecraft:glass_bottle\",count:2}";
    for mode in [GameType::Survival, GameType::Creative] {
        let (mut game, id) = before(mode, Block::BEEHIVE, "5", bottles);
        use_block(&mut game, id, AT, false);
        assert_eq!(honey(&game, AT), Some(0));
        assert_eq!(hand(&game, id), Some((Item::GLASS_BOTTLE, 1, 0)));
        let inventory = &game.players[&id].player.inventory().slots;
        let honey_bottles = inventory.iter().filter(|slot| {
            matches!(slot, Slot::Stack(s) if s.kind.item == Item::HONEY_BOTTLE && s.count == 1)
        });
        assert_eq!(honey_bottles.count(), 1);
    }
    // The last one of the hand.
    let (mut game, id) = before(
        GameType::Survival,
        Block::BEEHIVE,
        "5",
        "{id:\"minecraft:glass_bottle\",count:1}",
    );
    use_block(&mut game, id, AT, false);
    assert_eq!(hand(&game, id), Some((Item::HONEY_BOTTLE, 1, 0)));
    // The player who clicked has played the sound already.
    let fill = i32::from(SoundEvent::ITEM_BOTTLE_FILL.id());
    assert!(!heard(&mut game, id).contains(&fill));
}

#[test]
fn the_other_hand_holds_the_bottle_and_a_full_inventory_drops_the_honey() {
    let (mut game, id) = before(
        GameType::Survival,
        Block::BEEHIVE,
        "5",
        "{id:\"minecraft:stone\",count:1}",
    );
    let player = &mut game.players.get_mut(&id).unwrap().player;
    let inventory = player.inventory_mut();
    for slot in inventory.slots.iter_mut().take(36) {
        *slot = stack("{id:\"minecraft:stone\",count:64}");
    }
    inventory.slots[OFFHAND] = stack("{id:\"minecraft:glass_bottle\",count:2}");
    use_block(&mut game, id, AT, true);
    assert_eq!(slot(&game, id, OFFHAND), Some((Item::GLASS_BOTTLE, 1, 0)));
    assert_eq!(lying(&mut game), 1);
}

#[test]
fn what_is_not_full_and_who_sneaks_or_watches_takes_nothing() {
    let shears = "{id:\"minecraft:shears\",count:1}";
    let (mut game, id) = before(GameType::Survival, Block::BEEHIVE, "4", shears);
    use_block(&mut game, id, AT, false);
    assert_eq!((honey(&game, AT), lying(&mut game)), (Some(4), 0));
    let (mut game, id) = before(GameType::Spectator, Block::BEEHIVE, "5", shears);
    use_block(&mut game, id, AT, false);
    assert_eq!((honey(&game, AT), lying(&mut game)), (Some(5), 0));
    let (mut game, id) = before(GameType::Survival, Block::BEEHIVE, "5", shears);
    game.input(id, Input::Sneak(true)).unwrap();
    use_block(&mut game, id, AT, false);
    assert_eq!((honey(&game, AT), lying(&mut game)), (Some(5), 0));
}

#[test]
fn without_block_drops_the_honey_goes_and_no_comb_falls() {
    let shears = "{id:\"minecraft:shears\",count:1}";
    let (mut game, id) = before(GameType::Survival, Block::BEEHIVE, "5", shears);
    game.set_block_drops(false);
    use_block(&mut game, id, AT, false);
    assert_eq!((honey(&game, AT), lying(&mut game)), (Some(0), 0));
}

const BEES: &str = "[{entity_data:{id:\"minecraft:bee\"},ticks_in_hive:3,min_ticks_in_hive:600}]";

#[test]
fn a_placed_hive_has_the_honey_and_the_bees_of_its_item() {
    let item = format!(
        "{{id:\"minecraft:bee_nest\",count:1,components:{{\
        \"minecraft:block_state\":{{honey_level:\"3\",colour:\"red\",facing:\"nowhere\"}},\
        \"minecraft:bees\":{BEES}}}}}"
    );
    let under = [4, FLOOR as i32 - 1, 0];
    let placed = [4, FLOOR as i32, 0];
    let (mut game, id) = before(GameType::Survival, Block::BEEHIVE, "0", &item);
    use_block(&mut game, id, under, false);
    let [x, y, z] = placed;
    let state = game.chunks.block_state(x, y, z).unwrap();
    assert_eq!(
        (state.block(), honey(&game, placed)),
        (Block::BEE_NEST, Some(3))
    );
    let entry = game.chunks.worker_entry(placed).cloned();
    let entry = entry.or_else(|| game.chunks.block_entity(placed).cloned());
    let entry = entry.unwrap();
    // What the block state took is not kept beside the bees.
    assert_eq!(entry.get("components"), None);
    let Some(Tag::List(bees)) = entry.get("bees").cloned() else {
        panic!("no bees");
    };
    assert_eq!(bees.len(), 1);
    assert_eq!(hand(&game, id), None);
}

#[test]
fn setblock_and_a_saved_entry_keep_the_bees() {
    let (mut game, _) = world(GameType::Creative, &[]);
    let data = format!("setblock 6 -59 0 beehive{{bees:{BEES},flower_pos:[I;1,2,3]}}");
    game.run_console(&data, true);
    let entry = game.chunks.block_entity([6, -59, 0]).unwrap();
    assert!(matches!(entry.get("bees"), Some(Tag::List(bees)) if bees.len() == 1));
    assert_eq!(entry.get("flower_pos"), Some(&Tag::IntArray(vec![1, 2, 3])));
    game.run_console(
        "setblock 7 -59 0 bee_nest{bees:[1,2],flower_pos:[I;1]}",
        true,
    );
    let entry = game.chunks.block_entity([7, -59, 0]).unwrap();
    assert_eq!(entry.get("bees"), Some(&Tag::List(Vec::new())));
    assert_eq!(entry.get("flower_pos"), None);
}

#[test]
fn a_comparator_reads_the_honey() {
    let (mut game, _) = world(GameType::Survival, &[]);
    let [x, y, z] = [AT[0] + 1, AT[1], AT[2]];
    game.run_console("setblock 3 -60 0 comparator[facing=west]", true);
    for (level, lit) in [("3", true), ("0", false), ("5", true)] {
        game.chunks
            .change_block(AT, hive(Block::BEE_NEST, level), UPDATE_ALL);
        for _ in 0..4 {
            game.tick();
        }
        let state = game.chunks.block_state(x, y, z).unwrap();
        assert_eq!(state.get(properties::POWERED), Some(lit), "{level}");
    }
}

/// What stands at these offsets from where a stack with `block_state` was placed on the floor.
type Placed = &'static [([i32; 3], &'static [(&'static str, &'static str)])];

/// `block_state` holds for every block which is placed, those of two blocks included.
#[test]
fn the_block_state_of_a_stack_is_that_of_what_is_placed() {
    let cases: &[(&str, &str, Placed)] = &[
        (
            "oak_door",
            "open:\"true\",hinge:\"right\"",
            &[
                (
                    [0, 0, 0],
                    &[("open", "true"), ("hinge", "right"), ("half", "lower")],
                ),
                (
                    [0, 1, 0],
                    &[("open", "true"), ("hinge", "right"), ("half", "upper")],
                ),
            ],
        ),
        (
            "iron_door",
            "powered:\"true\",facing:\"east\"",
            &[([0, 1, 0], &[("powered", "true"), ("facing", "east")])],
        ),
        (
            "red_bed",
            "facing:\"east\"",
            &[
                ([0, 0, 0], &[("facing", "east"), ("part", "foot")]),
                ([1, 0, 0], &[("facing", "east"), ("part", "head")]),
            ],
        ),
        (
            "tall_grass",
            "half:\"sideways\",colour:\"red\"",
            &[
                ([0, 0, 0], &[("half", "lower")]),
                ([0, 1, 0], &[("half", "upper")]),
            ],
        ),
        (
            "chest",
            "type:\"left\",facing:\"west\"",
            &[([0, 0, 0], &[("type", "left"), ("facing", "west")])],
        ),
        (
            "oak_stairs",
            "shape:\"outer_left\",half:\"top\"",
            &[([0, 0, 0], &[("shape", "outer_left"), ("half", "top")])],
        ),
        (
            "oak_fence",
            "east:\"true\",waterlogged:\"true\"",
            &[([0, 0, 0], &[("east", "true"), ("waterlogged", "true")])],
        ),
        (
            "oak_slab",
            "type:\"double\"",
            &[([0, 0, 0], &[("type", "double")])],
        ),
        (
            "oak_sign",
            "rotation:\"4\"",
            &[([0, 0, 0], &[("rotation", "4")])],
        ),
        (
            "oak_log",
            "axis:\"w\",age:\"3\"",
            &[([0, 0, 0], &[("axis", "y")])],
        ),
    ];
    for &(block, set, expected) in cases {
        let item = format!(
            "{{id:\"minecraft:{block}\",count:1,components:{{\"minecraft:block_state\":{{{set}}}}}}}"
        );
        let (mut game, id) = before(GameType::Survival, Block::BEEHIVE, "0", &item);
        // Ground which the plants of two blocks take.
        game.chunks.change_block(
            [5, FLOOR as i32 - 1, 0],
            Block::GRASS_BLOCK.default_state(),
            UPDATE_ALL,
        );
        use_block(&mut game, id, [5, FLOOR as i32 - 1, 0], false);
        for &(offset, wanted) in expected {
            let [x, y, z] = [5 + offset[0], FLOOR as i32 + offset[1], offset[2]];
            let state = game.chunks.block_state(x, y, z).unwrap();
            assert_eq!(
                state.block().name(),
                format!("minecraft:{block}"),
                "{block}"
            );
            for &(name, value) in wanted {
                assert_eq!(
                    state.with_property(name, value),
                    Some(state),
                    "{block} {name}"
                );
            }
        }
        assert_eq!(hand(&game, id), None, "{block}");
    }
}

#[test]
fn a_dispensed_shulker_box_takes_its_block_state() {
    let (mut game, _) = crate::game::dispensers::tests::dispenser("east", {
        let Slot::Stack(stack) = stack(
            "{id:\"minecraft:shulker_box\",count:1,\
             components:{\"minecraft:block_state\":{facing:\"north\"}}}",
        ) else {
            unreachable!()
        };
        stack
    });
    let from = crate::game::dispensers::tests::AT;
    game.tick_dropper(from);
    let state = game
        .chunks
        .block_state(from[0] + 1, from[1], from[2])
        .unwrap();
    assert_eq!(state.block(), Block::SHULKER_BOX);
    assert_eq!(state.with_property("facing", "north"), Some(state));
}

/// A player mines a full hive with bees in creative mode, and places what fell.
#[test]
fn a_mined_hive_is_placed_back_with_its_honey_and_bees() {
    let (mut game, id) = before(
        GameType::Creative,
        Block::BEE_NEST,
        "5",
        "{id:\"minecraft:stick\",count:1}",
    );
    game.run_console(
        &format!("data merge block 2 {FLOOR} 0 {{bees:{BEES}}}"),
        true,
    );
    let position = blazerod_protocol::BlockPos {
        x: AT[0],
        y: AT[1],
        z: AT[2],
    };
    let mine = Input::Action {
        action: blazerod_protocol::play::serverbound::PlayerActionKind::StartDestroyBlock,
        position,
        face: 1,
        sequence: 2,
    };
    game.input(id, mine).unwrap();
    game.tick();
    let items = game.items();
    let dropped: Vec<_> = items.iter().map(|item| item.stack.clone()).collect();
    assert_eq!(dropped.len(), 1);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    let selected = usize::from(player.selected_slot);
    player.inventory_mut().slots[selected] = Slot::Stack(dropped[0].clone());
    use_block(&mut game, id, [5, FLOOR as i32 - 1, 0], false);
    let placed = [5, FLOOR as i32, 0];
    assert_eq!(honey(&game, placed), Some(5));
    let entry = game.chunks.synced_block_entity(placed).unwrap();
    assert!(matches!(entry.get("bees"), Some(Tag::List(bees)) if bees.len() == 1));
}
