use blazerod_data::{Block, BlockState, EntityType, Item, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::falling::FallingBlock;
use crate::game::Game;
use crate::game::movement::tests::{packets, world};
use crate::game::window::anvil::is_anvil;
use crate::world_change::UPDATE_ALL;

/// The flat world of the tests has stone up to -61.
const Y: i32 = -60;

fn flat() -> Game {
    world(GameType::Spectator, &[]).0
}

fn set(game: &mut Game, pos: [i32; 3], block: Block) {
    set_state(game, pos, block.default_state());
}

fn set_state(game: &mut Game, pos: [i32; 3], state: BlockState) {
    game.chunks.change_block(pos, state, UPDATE_ALL);
}

fn at(game: &Game, [x, y, z]: [i32; 3]) -> Block {
    game.chunks.block_state(x, y, z).expect("loaded").block()
}

fn run(game: &mut Game, ticks: u32) {
    for _ in 0..ticks {
        game.tick();
    }
}

fn falling(game: &Game) -> Vec<&FallingBlock> {
    game.entities.store.of::<FallingBlock>().iter().collect()
}

/// How many of each item lie on the ground.
fn dropped(game: &Game) -> Vec<(Item, i32)> {
    let item = |item: &crate::item_entity::ItemEntity| (item.stack.kind.item, item.stack.count);
    game.items().iter().map(item).collect()
}

fn item(block: Block) -> Item {
    Item::from_name(block.name()).expect("item")
}

#[test]
fn sand_hung_in_the_air_falls_and_is_set_down_below() {
    let powder = Block::WHITE_CONCRETE_POWDER;
    for block in [
        Block::SAND,
        Block::GRAVEL,
        Block::RED_SAND,
        Block::ANVIL,
        powder,
    ] {
        let mut game = flat();
        set(&mut game, [0, Y + 5, 0], block);
        // It waits two ticks where it is.
        run(&mut game, 1);
        assert_eq!(at(&game, [0, Y + 5, 0]), block);
        run(&mut game, 1);
        assert_eq!(at(&game, [0, Y + 5, 0]), Block::AIR);
        let [one] = falling(&game)[..] else {
            panic!("one falls");
        };
        assert_eq!((one.state.block(), one.start), (block, [0, Y + 5, 0]));
        run(&mut game, 40);
        // An anvil may wear as it lands.
        let landed = at(&game, [0, Y, 0]);
        let worn = block == Block::ANVIL && is_anvil(landed);
        assert!(landed == block || worn, "{}", block.name());
        assert!(falling(&game).is_empty());
        assert!(dropped(&game).is_empty());
    }
}

#[test]
fn a_dragon_egg_waits_longer() {
    let mut game = flat();
    set(&mut game, [0, Y + 5, 0], Block::DRAGON_EGG);
    run(&mut game, 4);
    assert_eq!(at(&game, [0, Y + 5, 0]), Block::DRAGON_EGG);
    run(&mut game, 1);
    assert_eq!(at(&game, [0, Y + 5, 0]), Block::AIR);
}

#[test]
fn what_is_dug_away_under_a_column_brings_all_of_it_down() {
    let mut game = flat();
    for y in Y..Y + 4 {
        let block = if y == Y { Block::STONE } else { Block::SAND };
        set(&mut game, [0, y, 0], block);
    }
    run(&mut game, 10);
    assert_eq!(at(&game, [0, Y + 3, 0]), Block::SAND, "it stands");
    set(&mut game, [0, Y, 0], Block::AIR);
    run(&mut game, 40);
    let column = [Y, Y + 1, Y + 2, Y + 3].map(|y| at(&game, [0, y, 0]));
    assert_eq!(column, [Block::SAND, Block::SAND, Block::SAND, Block::AIR]);
}

#[test]
fn what_lands_where_it_cannot_stand_is_dropped_as_its_item() {
    // A torch, a bottom slab: neither gives way.
    for holder in [Block::TORCH, Block::STONE_SLAB] {
        let mut game = flat();
        set(&mut game, [0, Y, 0], holder);
        set(&mut game, [0, Y + 5, 0], Block::SAND);
        while game.items().is_empty() {
            run(&mut game, 1);
        }
        // Not to be picked up at once.
        let delay = game.items().iter().next().expect("an item").pickup_delay;
        assert!((8..=10).contains(&delay), "{delay}");
        assert_eq!(at(&game, [0, Y, 0]), holder);
        assert_eq!(
            dropped(&game),
            [(item(Block::SAND), 1)],
            "{}",
            holder.name()
        );
        assert!(falling(&game).is_empty());
    }
}

#[test]
fn what_gives_way_is_taken_the_place_of() {
    for soft in [Block::SHORT_GRASS, Block::WATER, Block::SNOW] {
        let mut game = flat();
        set(&mut game, [0, Y - 1, 0], Block::DIRT);
        set(&mut game, [0, Y, 0], soft);
        set(&mut game, [0, Y + 5, 0], Block::GRAVEL);
        run(&mut game, 60);
        assert_eq!(at(&game, [0, Y, 0]), Block::GRAVEL, "{}", soft.name());
        assert!(dropped(&game).is_empty());
    }
    // Deeper snow holds it above its cell, which it cannot take.
    let mut game = flat();
    let snow = Block::SNOW.default_state();
    let snow = snow.set(properties::LAYERS, 3).expect("layers");
    set_state(&mut game, [0, Y, 0], snow);
    set(&mut game, [0, Y + 5, 0], Block::GRAVEL);
    run(&mut game, 60);
    assert_eq!(at(&game, [0, Y, 0]), Block::SNOW);
    assert_eq!(dropped(&game), [(item(Block::GRAVEL), 1)]);
}

#[test]
fn the_rule_entity_drops_keeps_the_item_back() {
    let mut game = flat();
    game.game_rules.values.entity_drops = false;
    set(&mut game, [0, Y, 0], Block::TORCH);
    set(&mut game, [0, Y + 5, 0], Block::SAND);
    run(&mut game, 40);
    assert!(dropped(&game).is_empty());
    assert!(falling(&game).is_empty());
}

#[test]
fn it_waits_for_a_block_which_a_piston_moves() {
    let mut game = flat();
    set(&mut game, [0, Y - 1, 0], Block::DIRT);
    set(&mut game, [0, Y, 0], Block::MOVING_PISTON);
    set(&mut game, [0, Y + 2, 0], Block::SAND);
    run(&mut game, 30);
    assert_eq!(falling(&game).len(), 1, "still falling");
    assert!(dropped(&game).is_empty());
    // It keeps part of its speed while it waits.
    let block = game.entities.store.live_mut().next().expect("there");
    block.entity.body_mut().velocity = [0.1, 0.0, 0.0];
    run(&mut game, 1);
    let [x, ..] = falling(&game)[0].velocity;
    assert!((x - 0.1 * 0.7 * 0.98).abs() < 1.0e-9, "{x}");
}

#[test]
fn it_gains_speed_as_vanilla_says_and_players_are_told_what_it_is() {
    let (mut game, id) = world(GameType::Spectator, &[]);
    packets(&mut game, id);
    let y = Y + 20;
    set(&mut game, [0, y, 0], Block::SAND);
    run(&mut game, 4);
    let speed = (0..3).fold(0.0, |speed, _| (speed - 0.04) * 0.98);
    let [_, vertical, _] = falling(&game)[0].velocity;
    assert!((vertical - speed).abs() < 1.0e-12, "{vertical}");
    let sent = packets(&mut game, id);
    let state = i32::from(Block::SAND.default_state().id());
    let added = sent.iter().find_map(|packet| match packet {
        Clientbound::AddEntity(add) => Some((add.kind.0, add.data.0)),
        _ => None,
    });
    assert_eq!(added, Some((EntityType::FALLING_BLOCK, state)));
    let from = EntityValue::BlockPos(BlockPos { x: 0, y, z: 0 });
    let told = |packet: &&Clientbound| match packet {
        Clientbound::SetEntityData(data) => data.values.iter().any(|v| *v == (8, from.clone())),
        _ => false,
    };
    // As it appears, and again at its first announcement, as vanilla does.
    assert_eq!(sent.iter().filter(told).count(), 2);
    // A summoned one did not fall from anywhere: clients are told nothing of it.
    game.run_console("summon falling_block 4.5 -40 0.5", true);
    run(&mut game, 2);
    let sent = packets(&mut game, id);
    assert!(
        !sent
            .iter()
            .any(|p| matches!(p, Clientbound::SetEntityData(_)))
    );
}

#[test]
fn what_rests_on_the_edge_of_a_block_beside_its_cell_is_dropped() {
    let mut game = flat();
    set(&mut game, [1, Y, 0], Block::STONE);
    game.run_console(&format!("summon falling_block 0.9 {} 0.5", Y + 3), true);
    run(&mut game, 30);
    assert_eq!(at(&game, [0, Y + 1, 0]), Block::AIR);
    assert_eq!(dropped(&game), [(item(Block::SAND), 1)]);
}

#[test]
fn one_of_air_goes_at_once_and_one_above_the_world_is_given_up_sooner() {
    let mut game = flat();
    let y = Y + 3;
    let air = format!("summon falling_block 0.5 {y} 0.5 {{BlockState:\"minecraft:air\"}}");
    game.run_console(&air, true);
    game.run_console("summon falling_block 4.5 500 0.5", true);
    run(&mut game, 1);
    assert_eq!(falling(&game).len(), 1);
    assert!(dropped(&game).is_empty());
    run(&mut game, 110);
    assert!(falling(&game).is_empty());
    assert_eq!(dropped(&game), [(item(Block::SAND), 1)]);
}

#[test]
fn a_file_is_read_with_care() {
    let tag = |entries: &[(&str, Tag)]| {
        let mut data = Compound::new();
        for (key, value) in entries {
            data.insert(*key, value.clone());
        }
        data
    };
    let list = |at: [f64; 3]| Tag::List(at.map(Tag::Double).to_vec());
    let id = Tag::String(EntityType::FALLING_BLOCK.name().into());
    let load = |data: &Compound| FallingBlock::load(1, data, 5);
    let pos = list([1.0e30, 2.0, 3.0]);
    let read = load(&tag(&[("id", id.clone()), ("Pos", pos)])).expect("read");
    assert_eq!(read.state, Block::SAND.default_state());
    assert_eq!((read.time, read.drop_item, read.uuid), (0, true, 5));
    assert!(read.position[0] < 1.0e8, "{:?}", read.position);
    let nowhere = list([f64::NAN, 2.0, 3.0]);
    assert!(load(&tag(&[("id", id), ("Pos", nowhere)])).is_none());
    let other = Tag::String("minecraft:pig".into());
    assert!(load(&tag(&[("id", other), ("Pos", list([0.0; 3]))])).is_none());
}

#[test]
fn an_anvil_is_heard_as_it_lands_and_as_it_breaks() {
    let (mut game, id) = world(GameType::Spectator, &[]);
    set(&mut game, [2, Y, 0], Block::TORCH);
    let y = Y + 3;
    let heard = |game: &mut Game, x: i32, data: &str| {
        packets(game, id);
        let line = format!("summon falling_block {x}.5 {y} 0.5 {{{data}}}");
        game.run_console(&line, true);
        run(game, 30);
        let event = |packet| match packet {
            Clientbound::LevelEvent(event) => Some(event.event),
            _ => None,
        };
        let events: Vec<_> = packets(game, id).into_iter().filter_map(event).collect();
        events
    };
    let anvil = "BlockState:\"minecraft:anvil\"";
    assert_eq!(heard(&mut game, 0, anvil), [1031]);
    assert_eq!(heard(&mut game, 2, anvil), [1029]);
    let silent = "BlockState:\"minecraft:anvil\",Silent:1b";
    assert_eq!(heard(&mut game, 4, silent), Vec::<i32>::new());
    assert_eq!(heard(&mut game, 6, ""), Vec::<i32>::new());
    // Given up in the air, it breaks on nothing.
    let lost = "BlockState:\"minecraft:anvil\",Time:600";
    assert_eq!(heard(&mut game, 8, lost), Vec::<i32>::new());
}

#[test]
fn one_which_stays_too_long_in_the_air_is_given_up() {
    let mut game = flat();
    set(&mut game, [0, Y + 40, 0], Block::SAND);
    run(&mut game, 2);
    let at_in_store = |game: &mut Game| {
        let block = game.entities.store.live_mut().next().expect("there");
        match &mut block.entity {
            crate::entities::Entity::Falling(block) => block.time = 600,
            other => panic!("{other:?}"),
        }
    };
    at_in_store(&mut game);
    run(&mut game, 1);
    assert!(falling(&game).is_empty());
    assert_eq!(dropped(&game), [(item(Block::SAND), 1)]);
}

#[test]
fn what_falls_out_of_the_world_is_given_up_sooner() {
    let mut game = flat();
    for y in -64..Y {
        set(&mut game, [0, y, 0], Block::AIR);
    }
    set(&mut game, [0, Y, 0], Block::SAND);
    run(&mut game, 2);
    assert_eq!(falling(&game).len(), 1);
    run(&mut game, 90);
    assert_eq!(falling(&game).len(), 1);
    run(&mut game, 20);
    assert!(falling(&game).is_empty());
}

#[test]
fn it_is_saved_in_its_fall_and_read_back() {
    let mut game = flat();
    set(&mut game, [0, Y + 40, 0], Block::GRAVEL);
    run(&mut game, 10);
    let [one] = falling(&game)[..] else {
        panic!("one falls");
    };
    let saved = one.save();
    let name = EntityType::FALLING_BLOCK.name();
    assert_eq!(saved.get("id"), Some(&Tag::String(name.into())));
    assert_eq!(saved.get("Time"), Some(&Tag::Int(9)));
    let read = FallingBlock::load(7, &saved, 1).expect("a falling block");
    assert_eq!(read.state, one.state);
    assert_eq!((read.time, read.drop_item), (9, true));
    assert_eq!((read.position, read.velocity), (one.position, one.velocity));
    assert_eq!(read.uuid, one.uuid);
    assert_eq!(read.save(), saved);
}

#[test]
fn one_is_summoned_as_sand_or_as_the_block_of_its_data() {
    let mut game = flat();
    let y = Y + 3;
    let told = game.run_console(&format!("summon falling_block 0.5 {y} 0.5"), true);
    // Named after its block.
    assert_eq!(told.lines, ["System chat: Summoned new Falling Sand"]);
    let line =
        format!("summon falling_block 4.5 {y} 0.5 {{BlockState:{{id:\"anvil\"}},DropItem:0b}}");
    game.run_console(&line, true);
    let kinds: Vec<_> = falling(&game).iter().map(|one| one.state.block()).collect();
    assert_eq!(kinds, [Block::SAND, Block::ANVIL]);
    run(&mut game, 30);
    assert_eq!(at(&game, [0, Y, 0]), Block::SAND);
    assert_eq!(at(&game, [4, Y, 0]), Block::ANVIL);
    // Without `DropItem`, one which cannot be set down leaves nothing.
    set(&mut game, [8, Y, 0], Block::TORCH);
    let line = format!("summon falling_block 8.5 {y} 0.5 {{DropItem:0b}}");
    game.run_console(&line, true);
    run(&mut game, 30);
    assert!(falling(&game).is_empty());
    assert!(dropped(&game).is_empty());
}

/// `FallingBlockEntity.tick`: told of one which touches something, the position goes in full.
#[test]
fn against_a_wall_its_exact_position_is_sent() {
    let (mut game, id) = world(GameType::Spectator, &[]);
    for y in Y..Y + 12 {
        set(&mut game, [2, y, 0], Block::STONE);
    }
    let line = format!(
        "summon falling_block 1.2 {} 0.5 {{Motion:[0.5d,0d,0d]}}",
        Y + 10
    );
    game.run_console(&line, true);
    packets(&mut game, id);
    // The first announcement is that of its first tick, which takes it to the wall.
    run(&mut game, 1);
    assert!(falling(&game)[0].horizontal_collision);
    let sent = packets(&mut game, id);
    let full = |p: &&Clientbound<'static>| matches!(p, Clientbound::EntityPositionSync(_));
    assert_eq!(sent.iter().filter(full).count(), 1);
}

/// Ten thousand hung at once: all of them land, none is lost and none doubled.
#[test]
fn ten_thousand_fall_at_once() {
    let mut game = flat();
    let layers = 10_000 / (25 * 25);
    for y in Y + 2..Y + 2 + layers {
        for x in -12..13 {
            for z in -12..13 {
                set(&mut game, [x, y, z], Block::SAND);
            }
        }
    }
    run(&mut game, 200);
    let cells =
        (Y..Y + 40).flat_map(|y| (-12..13).flat_map(move |x| (-12..13).map(move |z| [x, y, z])));
    let landed = cells.filter(|&pos| at(&game, pos) == Block::SAND).count();
    assert!(falling(&game).is_empty());
    assert_eq!(landed + dropped(&game).len(), 625 * layers as usize);
}

#[test]
fn it_falls_into_water_and_out_of_the_bottom_of_the_world() {
    let mut game = flat();
    set(&mut game, [0, Y + 2, 0], Block::WATER);
    set(&mut game, [0, Y + 3, 0], Block::SAND);
    // Nothing is below the lowest level.
    let lowest = -64;
    set(&mut game, [3, lowest, 0], Block::AIR);
    set(&mut game, [3, lowest, 0], Block::SAND);
    run(&mut game, 2);
    assert_eq!(at(&game, [0, Y + 3, 0]), Block::AIR);
    assert_eq!(at(&game, [3, lowest, 0]), Block::AIR);
}

#[test]
fn one_given_up_just_above_the_ground_is_not_set_down() {
    let mut game = flat();
    let y = f64::from(Y) + 0.5;
    game.run_console(
        &format!("summon falling_block 0.5 {y} 0.5 {{Time:600}}"),
        true,
    );
    run(&mut game, 1);
    assert_eq!(at(&game, [0, Y, 0]), Block::AIR);
    assert_eq!(dropped(&game), [(item(Block::SAND), 1)]);
}

#[test]
fn a_piston_pushes_one_in_its_fall() {
    let mut game = flat();
    let y = Y + 6;
    let east = Block::PISTON
        .default_state()
        .with_property("facing", "east");
    set_state(&mut game, [0, y, 0], east.expect("a facing"));
    set(&mut game, [-1, y, 0], Block::REDSTONE_BLOCK);
    game.run_console(&format!("summon falling_block 1.5 {y} 0.5"), true);
    run(&mut game, 2);
    let [one] = falling(&game)[..] else {
        panic!("one falls");
    };
    assert!(one.position[0] > 2.0, "{:?}", one.position);
}

/// A survival player at the middle of the cell the falling block comes to.
fn under() -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.players.get_mut(&id).unwrap().player.position = [0.5, f64::from(Y), 0.5];
    (game, id)
}

/// Ticks until nothing falls any more, and the health of `id` as it landed.
fn land(game: &mut Game, id: i32) -> f32 {
    run(game, 3);
    for _ in 0..100 {
        if falling(game).is_empty() {
            break;
        }
        game.tick();
    }
    game.players[&id].player.health
}

/// 2 for each block fallen but the first, rounded up.
#[test]
fn an_anvil_hurts_what_it_lands_on() {
    let (mut game, id) = under();
    set(&mut game, [0, Y + 5, 0], Block::ANVIL);
    game.run_console(&format!("summon cow 0.5 {Y} 0.5 {{NoAI:1b}}"), true);
    let cow = |game: &Game| game.mobs().iter().next().map(|cow| cow.health);
    assert_eq!(land(&mut game, id), 12.0);
    assert_eq!(cow(&game), Some(2.0));
}

#[test]
fn sand_and_an_anvil_beside_hurt_nobody() {
    for (block, x) in [(Block::SAND, 0), (Block::ANVIL, 2)] {
        let (mut game, id) = under();
        set(&mut game, [x, Y + 5, 0], block);
        assert_eq!(land(&mut game, id), 20.0, "{}", block.name());
    }
}

#[test]
fn creative_players_are_spared() {
    let (mut game, id) = under();
    game.players.get_mut(&id).unwrap().player.game_mode = GameType::Creative;
    set(&mut game, [0, Y + 5, 0], Block::ANVIL);
    assert_eq!(land(&mut game, id), 20.0);
}

/// A long fall always wears it: the chance is 0.05 for each block and 0.05.
#[test]
fn an_anvil_wears_as_it_lands_and_breaks_in_the_end() {
    for (block, after) in [
        (Block::ANVIL, Block::CHIPPED_ANVIL),
        (Block::CHIPPED_ANVIL, Block::DAMAGED_ANVIL),
        (Block::DAMAGED_ANVIL, Block::AIR),
    ] {
        let mut game = flat();
        set(&mut game, [0, Y + 25, 0], block);
        run(&mut game, 100);
        assert_eq!(at(&game, [0, Y, 0]), after, "{}", block.name());
        assert!(falling(&game).is_empty());
        assert!(dropped(&game).is_empty());
    }
}

/// Summoned, an anvil does the harm its entry says, which is none by default.
#[test]
fn the_entry_says_how_much_a_falling_block_hurts() {
    let sand = "BlockState:{Name:\"minecraft:sand\"}";
    let anvil = "BlockState:{Name:\"minecraft:anvil\"}";
    let cases = [
        (format!("{{{anvil}}}"), 20.0),
        (
            format!("{{{sand},HurtEntities:1b,FallHurtAmount:3.0f}}"),
            8.0,
        ),
        (
            format!("{{{sand},HurtEntities:1b,FallHurtAmount:3.0f,FallHurtMax:5}}"),
            15.0,
        ),
        (
            format!("{{{anvil},HurtEntities:0b,FallHurtAmount:3.0f}}"),
            20.0,
        ),
    ];
    for (data, health) in cases {
        let (mut game, id) = under();
        game.run_console(
            &format!("summon falling_block 0.5 {} 0.5 {data}", Y + 5),
            true,
        );
        assert_eq!(falling(&game).len(), 1, "{data}");
        let block = falling(&game)[0];
        let read = FallingBlock::load(1, &block.save(), 1).unwrap();
        assert_eq!(
            (read.hurts, read.cancel_drop),
            (block.hurts, false),
            "{data}"
        );
        assert_eq!(land(&mut game, id), health, "{data}");
    }
}

/// A stalactite of `length` whose tip is at `low`, under stone which is taken away.
fn let_go(game: &mut Game, block: Block, low: i32, length: i32) {
    let down = properties::VerticalDirection::Down;
    let hanging = block.default_state();
    let hanging = hanging
        .set(properties::VERTICAL_DIRECTION, down)
        .expect("down");
    set(game, [0, low + length, 0], Block::STONE);
    for y in (low..low + length).rev() {
        let thickness = match y - low {
            0 => properties::Thickness::Tip,
            1 => properties::Thickness::Frustum,
            _ => properties::Thickness::Middle,
        };
        let piece = hanging
            .set(properties::THICKNESS, thickness)
            .expect("thickness");
        set_state(game, [0, y, 0], piece);
    }
    set(game, [0, low + length, 0], Block::AIR);
}

#[test]
fn a_stalactite_falls_whole_and_its_tip_hits_by_its_length() {
    let mut game = flat();
    let_go(&mut game, Block::POINTED_DRIPSTONE, Y + 5, 8);
    run(&mut game, 2);
    assert!((5..13).all(|y| at(&game, [0, Y + y, 0]) == Block::AIR));
    let mut hurts: Vec<_> = falling(&game)
        .iter()
        .map(|one| (one.start[1] - Y, one.hurts))
        .collect();
    hurts.sort_by_key(|one| one.0);
    assert_eq!(hurts[0], (5, Some((8.0, 40))));
    assert_eq!(hurts.len(), 8);
    assert!(hurts[1..].iter().all(|one| one.1.is_none()));
}

/// 6 for each block but the first at least: 12 after three blocks.
#[test]
fn a_falling_stalactite_hurts_and_breaks_into_its_item() {
    let breaking = [
        (Block::POINTED_DRIPSTONE, 1045),
        (Block::SULFUR_SPIKE, 1052),
        (Block::ICICLE, 1055),
    ];
    for (block, sound) in breaking {
        let (mut game, id) = under();
        let_go(&mut game, block, Y + 3, 1);
        assert_eq!(land(&mut game, id), 8.0, "{}", block.name());
        assert_eq!(at(&game, [0, Y, 0]), Block::AIR);
        assert_eq!(dropped(&game), [(item(block), 1)]);
        let heard = packets(&mut game, id)
            .into_iter()
            .any(|packet| matches!(packet, Clientbound::LevelEvent(event) if event.event == sound));
        assert!(heard, "{}", block.name());
    }
}

#[test]
fn water_or_a_vine_on_the_way_ends_the_harm() {
    for (block, y) in [(Block::WATER, 1), (Block::VINE, 4)] {
        let (mut game, id) = under();
        set(&mut game, [0, Y + y, 0], block);
        set(&mut game, [0, Y + 12, 0], Block::ANVIL);
        let health = land(&mut game, id);
        // The vine lets the four blocks below it count.
        let expected = if block == Block::WATER { 20.0 } else { 14.0 };
        assert_eq!(health, expected, "{}", block.name());
    }
}

/// 2 a block would be 48 after 25 blocks.
#[test]
fn an_anvil_does_40_at_most() {
    let mut game = flat();
    let data = "{NoAI:1b,Health:100f,attributes:[{id:\"minecraft:max_health\",base:100.0d}]}";
    game.run_console(&format!("summon cow 0.5 {Y} 0.5 {data}"), true);
    set(&mut game, [0, Y + 25, 0], Block::ANVIL);
    run(&mut game, 100);
    let health = game.mobs().iter().next().map(|cow| cow.health);
    assert_eq!(health, Some(60.0));
}

#[test]
fn a_block_which_cancels_its_drop_leaves_nothing() {
    let mut game = flat();
    let data = "{BlockState:{id:\"minecraft:sand\"},CancelDrop:1b}";
    game.run_console(
        &format!("summon falling_block 0.5 {} 0.5 {data}", Y + 3),
        true,
    );
    run(&mut game, 40);
    assert!(falling(&game).is_empty());
    assert_eq!(at(&game, [0, Y, 0]), Block::AIR);
    assert!(dropped(&game).is_empty());
}

/// An anvil which wears as it lands on a torch drops what it was.
#[test]
fn a_worn_anvil_which_cannot_stand_drops_as_it_fell() {
    let mut game = flat();
    set(&mut game, [0, Y, 0], Block::TORCH);
    set(&mut game, [0, Y + 25, 0], Block::ANVIL);
    run(&mut game, 100);
    assert_eq!(dropped(&game), [(item(Block::ANVIL), 1)]);
}

#[test]
fn concrete_powder_hardens_in_the_first_water_it_meets() {
    // From low, and so fast that it could cross a cell in one tick.
    for height in [8, 60] {
        let mut game = flat();
        for y in 0..4 {
            set(&mut game, [0, Y + y, 0], Block::WATER);
        }
        set(&mut game, [0, Y + height, 0], Block::WHITE_CONCRETE_POWDER);
        run(&mut game, 100);
        assert_eq!(at(&game, [0, Y + 3, 0]), Block::WHITE_CONCRETE, "{height}");
        assert_eq!(at(&game, [0, Y + 2, 0]), Block::WATER, "{height}");
        assert!(falling(&game).is_empty());
    }
}

/// Summoned just above the floor, so that it lands before the water has moved.
#[test]
fn concrete_powder_hardens_as_it_lands_beside_water() {
    let mut game = flat();
    set(&mut game, [1, Y, 0], Block::WATER);
    let data = "{BlockState:{id:\"minecraft:red_concrete_powder\"}}";
    game.run_console(
        &format!("summon falling_block 0.5 {} 0.5 {data}", f64::from(Y) + 0.1),
        true,
    );
    run(&mut game, 3);
    assert!(falling(&game).is_empty());
    assert_eq!(at(&game, [0, Y, 0]), Block::RED_CONCRETE);
    assert_eq!(at(&game, [0, Y, -1]), Block::AIR);
}

/// Three blocks in one tick, past one cell of water with air under it: only a source stops it.
#[test]
fn fast_powder_stops_in_a_source_it_would_cross_and_not_in_flowing_water() {
    for level in ["0", "1"] {
        let mut game = flat();
        let water = Block::WATER.default_state();
        let water = water.with_property("level", level).expect("a level");
        set_state(&mut game, [0, Y + 3, 0], water);
        let data = "{BlockState:{id:\"minecraft:white_concrete_powder\"},Motion:[0.0d,-3.0d,0.0d]}";
        game.run_console(
            &format!("summon falling_block 0.5 {} 0.5 {data}", Y + 5),
            true,
        );
        run(&mut game, 1);
        let stopped = level == "0";
        assert_eq!(at(&game, [0, Y + 3, 0]) == Block::WHITE_CONCRETE, stopped);
        assert_eq!(falling(&game).is_empty(), stopped, "{level}");
    }
}

#[test]
fn a_suspicious_block_falls_when_its_hold_is_dug_away_and_breaks_into_pieces() {
    for (silent, event) in [("0b", 2001), ("1b", 2014)] {
        let (mut game, id) = under();
        game.players.get_mut(&id).unwrap().player.position = [4.5, f64::from(Y), 0.5];
        let data = format!(
            "{{BlockState:{{id:\"minecraft:suspicious_sand\"}},Silent:{silent},CancelDrop:1b}}"
        );
        game.run_console(
            &format!("summon falling_block 0.5 {} 0.5 {data}", Y + 2),
            true,
        );
        run(&mut game, 30);
        let heard = packets(&mut game, id)
            .into_iter()
            .any(|packet| matches!(packet, Clientbound::LevelEvent(told) if told.event == event));
        assert!(heard, "{event}");
    }
    let mut game = flat();
    set(&mut game, [0, Y + 3, 0], Block::STONE);
    set(&mut game, [0, Y + 4, 0], Block::SUSPICIOUS_GRAVEL);
    run(&mut game, 5);
    assert_eq!(at(&game, [0, Y + 4, 0]), Block::SUSPICIOUS_GRAVEL);
    set(&mut game, [0, Y + 3, 0], Block::AIR);
    run(&mut game, 3);
    assert_eq!(at(&game, [0, Y + 4, 0]), Block::AIR);
    assert_eq!(falling(&game).len(), 1);
}

#[test]
fn suspicious_blocks_fall_and_break_leaving_nothing() {
    for block in [Block::SUSPICIOUS_SAND, Block::SUSPICIOUS_GRAVEL] {
        let mut game = flat();
        set(&mut game, [0, Y + 5, 0], block);
        run(&mut game, 3);
        assert_eq!(falling(&game).len(), 1, "{}", block.name());
        run(&mut game, 40);
        assert!(falling(&game).is_empty());
        assert_eq!(at(&game, [0, Y, 0]), Block::AIR);
        assert!(dropped(&game).is_empty());
    }
}

#[test]
fn a_waterlogged_stalactite_falls_dry() {
    let mut game = flat();
    set(&mut game, [0, Y + 9, 0], Block::STONE);
    let down = properties::VerticalDirection::Down;
    let piece = Block::POINTED_DRIPSTONE.default_state();
    let piece = piece.set(properties::VERTICAL_DIRECTION, down);
    let piece = piece.and_then(|piece| piece.set(properties::WATERLOGGED, true));
    set_state(&mut game, [0, Y + 8, 0], piece.expect("a wet stalactite"));
    set(&mut game, [0, Y + 9, 0], Block::AIR);
    run(&mut game, 2);
    let fallen = falling(&game);
    assert_eq!(fallen.len(), 1);
    assert_eq!(fallen[0].state.get(properties::WATERLOGGED), Some(false));
}

#[test]
fn what_is_set_down_in_a_source_holds_its_water() {
    let mut game = flat();
    set(&mut game, [0, Y, 0], Block::WATER);
    let data = "{BlockState:{id:\"minecraft:oak_slab\"}}";
    game.run_console(
        &format!("summon falling_block 0.5 {} 0.5 {data}", Y + 3),
        true,
    );
    run(&mut game, 30);
    let state = game.chunks.block_state(0, Y, 0).expect("loaded");
    assert_eq!(
        state.block(),
        Block::OAK_SLAB,
        "{:?} {:?}",
        dropped(&game),
        falling(&game).len()
    );
    assert_eq!(state.get(properties::WATERLOGGED), Some(true));
}

#[test]
fn what_is_set_down_in_flowing_water_stays_dry() {
    let mut game = flat();
    let water = Block::WATER.default_state();
    let water = water.with_property("level", "1").expect("a level");
    set_state(&mut game, [0, Y, 0], water);
    let data = "{BlockState:{id:\"minecraft:oak_slab\"}}";
    let at_height = f64::from(Y) + 0.1;
    game.run_console(
        &format!("summon falling_block 0.5 {at_height} 0.5 {data}"),
        true,
    );
    run(&mut game, 3);
    let state = game.chunks.block_state(0, Y, 0).expect("loaded");
    assert_eq!(state.block(), Block::OAK_SLAB);
    assert_eq!(state.get(properties::WATERLOGGED), Some(false));
}
