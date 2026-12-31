use blazerod_data::{Block, BlockState, EntityType, Item};
use blazerod_nbt::Tag;
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::LegacyRandom;

use crate::crafting;
use crate::game::movement::tests::{packets, world};
use crate::game::place::Click;
use crate::game::{Game, SHIFT};
use crate::inventory::Slot;
use crate::tnt::Tnt;
use crate::world_change::UPDATE_ALL;

/// The flat world of the tests has stone up to -61.
const Y: i32 = -60;

fn flat() -> Game {
    world(GameType::Spectator, &[]).0
}

fn set(game: &mut Game, pos: [i32; 3], state: BlockState) {
    game.chunks.change_block(pos, state, UPDATE_ALL);
}

fn block(game: &Game, [x, y, z]: [i32; 3]) -> Block {
    use crate::collision::BlockView;
    game.chunks.block_state(x, y, z).expect("loaded").block()
}

fn run(game: &mut Game, ticks: u32) {
    for _ in 0..ticks {
        game.tick();
    }
}

fn lit(game: &Game) -> Vec<&Tnt> {
    game.entities.store.of::<Tnt>().iter().collect()
}

/// Puts `item` in the first hand slot of `id` and clicks the top of `pos` with it.
fn click(game: &mut Game, id: i32, item: Item, [x, y, z]: [i32; 3]) {
    let stack = crafting::stack(item, 1, None);
    let playing = game.players.get_mut(&id).expect("in");
    playing.player.inventory_mut().slots[0] = Slot::Stack(stack);
    playing.player.selected_slot = 0;
    playing.player.position = [2.5, f64::from(Y), 2.5];
    let click = Click {
        pos: BlockPos { x, y, z },
        face: Face::Up,
        cursor: [0.5, 1.0, 0.5],
        offhand: false,
    };
    game.place(id, click);
}

#[test]
fn fire_which_eats_it_lights_it() {
    let mut game = flat();
    game.set_fire_spread_radius(-1);
    set(&mut game, [2, Y, 0], Block::TNT.default_state());
    let heights = game.chunks.heights([2, Y + 1, 0]).expect("loaded");
    let fire = Block::FIRE.default_state();
    let random = &mut game.loot.level;
    crate::block::place_fire(
        &mut game.chunks,
        heights,
        [2, Y + 1, 0],
        fire,
        UPDATE_ALL,
        random,
    );
    for _ in 0..3000 {
        game.tick();
        if !lit(&game).is_empty() {
            break;
        }
    }
    assert_eq!(lit(&game).len(), 1);
    assert_ne!(block(&game, [2, Y, 0]), Block::TNT);
}

#[test]
fn a_signal_lights_it_and_it_goes_after_its_fuse() {
    let mut game = flat();
    let tnt = Block::TNT.default_state();
    let signal = Block::REDSTONE_BLOCK.default_state();
    // A signal which comes, and one which is there already.
    set(&mut game, [0, Y, 0], tnt);
    run(&mut game, 1);
    assert!(lit(&game).is_empty());
    set(&mut game, [1, Y, 0], signal);
    set(&mut game, [5, Y, 0], signal);
    set(&mut game, [4, Y, 0], tnt);
    assert_eq!(block(&game, [0, Y, 0]), Block::AIR);
    assert_eq!(block(&game, [4, Y, 0]), Block::AIR);
    run(&mut game, 1);
    let at = |one: &&Tnt| (one.fuse, one.position[0].floor());
    let mut both: Vec<_> = lit(&game).iter().map(at).collect();
    both.sort_by(|a, b| a.1.total_cmp(&b.1));
    assert_eq!(both, [(79, 0.0), (79, 4.0)]);
    run(&mut game, 78);
    assert_eq!(lit(&game).len(), 2);
    run(&mut game, 1);
    assert!(lit(&game).is_empty());
}

#[test]
fn it_hops_as_it_is_lit_and_comes_down() {
    let mut game = flat();
    game.prime_tnt([0, Y, 0]);
    let [one] = lit(&game)[..] else {
        panic!("one");
    };
    let [x, up, z] = one.velocity;
    assert_eq!(up, f64::from(0.2_f32));
    assert!((x.hypot(z) - 0.02).abs() < 1.0e-12, "{x} {z}");
    game.prime_tnt([4, Y, 0]);
    let sides: Vec<_> = lit(&game).iter().map(|one| one.velocity[0]).collect();
    assert!(sides[0] != sides[1], "a side drawn for each: {sides:?}");
    run(&mut game, 1);
    let speed = (f64::from(0.2_f32) - 0.04) * 0.98;
    let [_, vertical, _] = lit(&game)[0].velocity;
    assert!((vertical - speed).abs() < 1.0e-12, "{vertical}");
    run(&mut game, 40);
    let one = lit(&game)[0];
    assert!(one.on_ground);
    assert_eq!(one.position[1], f64::from(Y));
    let [x, _, z] = one.velocity;
    assert!(x.hypot(z) < 1.0e-4, "{x} {z}");
}

/// `PrimedTnt.tick`: on the ground it touches it, and its position goes in full each tick.
#[test]
fn on_the_ground_its_exact_position_is_sent_every_tick() {
    let (mut game, id) = world(GameType::Spectator, &[]);
    game.prime_tnt([0, Y, 0]);
    let told = |game: &mut Game| {
        let sent = packets(game, id).into_iter();
        let sent = sent.filter(|p| matches!(p, Clientbound::EntityPositionSync(_)));
        sent.count()
    };
    run(&mut game, 40);
    assert!(lit(&game)[0].on_ground);
    told(&mut game);
    run(&mut game, 5);
    assert_eq!(told(&mut game), 5);
}

#[test]
fn flint_and_steel_and_fire_charges_light_it() {
    for item in [Item::FLINT_AND_STEEL, Item::FIRE_CHARGE] {
        let (mut game, id) = world(GameType::Survival, &[]);
        set(&mut game, [2, Y, 0], Block::TNT.default_state());
        click(&mut game, id, item, [2, Y, 0]);
        assert_eq!(block(&game, [2, Y, 0]), Block::AIR);
        assert_eq!(block(&game, [2, Y + 1, 0]), Block::AIR, "no fire");
        assert_eq!(lit(&game).len(), 1);
    }
}

#[test]
fn with_the_rule_off_nothing_lights_it() {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.run_console("gamerule tnt_explodes false", true);
    set(&mut game, [2, Y, 0], Block::TNT.default_state());
    set(&mut game, [3, Y, 0], Block::REDSTONE_BLOCK.default_state());
    assert_eq!(block(&game, [2, Y, 0]), Block::TNT);
    // The lighter is left to its item, which puts a fire on it.
    click(&mut game, id, Item::FLINT_AND_STEEL, [2, Y, 0]);
    assert_eq!(block(&game, [2, Y + 1, 0]), Block::FIRE);
    run(&mut game, 2);
    assert!(lit(&game).is_empty());
}

#[test]
fn fire_eats_it_without_lighting_it_with_the_rule_off() {
    let mut game = flat();
    game.run_console("gamerule tnt_explodes false", true);
    game.set_fire_spread_radius(-1);
    set(&mut game, [2, Y, 0], Block::TNT.default_state());
    let heights = game.chunks.heights([2, Y + 1, 0]).expect("loaded");
    let fire = Block::FIRE.default_state();
    let random = &mut game.loot.level;
    let at = [2, Y + 1, 0];
    crate::block::place_fire(&mut game.chunks, heights, at, fire, UPDATE_ALL, random);
    for _ in 0..3000 {
        game.tick();
        assert!(lit(&game).is_empty());
        if block(&game, [2, Y, 0]) != Block::TNT {
            break;
        }
    }
    assert_ne!(block(&game, [2, Y, 0]), Block::TNT, "eaten");
    run(&mut game, 1);
    assert!(lit(&game).is_empty());
}

#[test]
fn a_sneaking_player_puts_a_fire_on_it() {
    for item in [Item::FLINT_AND_STEEL, Item::FIRE_CHARGE] {
        let (mut game, id) = world(GameType::Survival, &[]);
        set(&mut game, [2, Y, 0], Block::TNT.default_state());
        let playing = game.players.get_mut(&id).expect("in");
        playing.body.data.set_flag(SHIFT, true);
        click(&mut game, id, item, [2, Y, 0]);
        assert_eq!(block(&game, [2, Y, 0]), Block::TNT);
        assert_eq!(block(&game, [2, Y + 1, 0]), Block::FIRE);
        assert!(lit(&game).is_empty());
    }
}

/// Vanilla draws the side before the pitch of the sound, with the charge as with the flint.
#[test]
fn a_fire_charge_throws_it_to_the_side_the_flint_would() {
    let thrown = |item| {
        let (mut game, id) = world(GameType::Survival, &[]);
        game.loot.level = LegacyRandom::new(7);
        set(&mut game, [2, Y, 0], Block::TNT.default_state());
        click(&mut game, id, item, [2, Y, 0]);
        lit(&game)[0].velocity
    };
    assert_eq!(thrown(Item::FIRE_CHARGE), thrown(Item::FLINT_AND_STEEL));
}

#[test]
fn it_is_heard_as_it_is_lit() {
    let (mut game, id) = world(GameType::Spectator, &[]);
    packets(&mut game, id);
    game.prime_tnt([0, Y, 0]);
    let sent = packets(&mut game, id);
    let heard = |packet: &&Clientbound<'static>| matches!(packet, Clientbound::Sound(_));
    assert_eq!(sent.iter().filter(heard).count(), 1);
}

/// The entity data of each packet which gives some.
fn values(sent: &[Clientbound<'static>]) -> Vec<Vec<(u8, EntityValue<'static>)>> {
    let of = |packet: &Clientbound<'static>| match packet {
        Clientbound::SetEntityData(data) => Some(data.values.clone()),
        _ => None,
    };
    sent.iter().filter_map(of).collect()
}

#[test]
fn clients_are_told_its_fuse_and_another_block() {
    let (mut game, id) = world(GameType::Spectator, &[]);
    packets(&mut game, id);
    let stone = Block::STONE.default_state();
    let y = f64::from(Y);
    let line = format!("summon tnt 0.5 {y} 0.5 {{fuse:5s,block_state:\"minecraft:stone\"}}");
    let told = game.run_console(&line, true);
    assert_eq!(told.lines, ["System chat: Summoned new Primed TNT"]);
    let sent = packets(&mut game, id);
    let added = sent.iter().find_map(|packet| match packet {
        Clientbound::AddEntity(add) => Some((add.kind.0, add.data.0)),
        _ => None,
    });
    assert_eq!(added, Some((EntityType::TNT, 0)));
    let state = (9, EntityValue::BlockState(i32::from(stone.id())));
    let fuse = |ticks| (8, EntityValue::Int(ticks));
    assert_eq!(values(&sent), [vec![fuse(5), state.clone()]]);
    run(&mut game, 1);
    assert_eq!(values(&packets(&mut game, id)), [vec![fuse(4), state]]);
    run(&mut game, 4);
    assert!(lit(&game).is_empty());
}

#[test]
fn it_is_saved_and_read_back() {
    let mut game = flat();
    game.prime_tnt([0, Y, 0]);
    run(&mut game, 3);
    let one = lit(&game)[0];
    let saved = one.save();
    assert_eq!(saved.get("fuse"), Some(&Tag::Short(77)));
    let read = Tnt::load(7, &saved, 1).expect("a TNT");
    assert_eq!(
        (read.fuse, read.state, read.uuid),
        (77, one.state, one.uuid)
    );
    assert_eq!((read.position, read.velocity), (one.position, one.velocity));
    assert_eq!(read.save(), saved);
}

#[test]
fn a_file_is_read_with_care() {
    use blazerod_nbt::Compound;
    let tag = |id: &str, at: [f64; 3]| {
        let mut data = Compound::new();
        data.insert("id", Tag::String(id.into()));
        data.insert("Pos", Tag::List(at.map(Tag::Double).to_vec()));
        data
    };
    let load = |data: &Compound| Tnt::load(1, data, 5);
    let read = load(&tag("minecraft:tnt", [1.0e30, 2.0, 3.0])).expect("read");
    assert_eq!((read.fuse, read.uuid), (80, 5));
    assert_eq!(read.state, Block::TNT.default_state());
    assert!(read.position[0] < 1.0e8, "{:?}", read.position);
    assert!(load(&tag("minecraft:tnt", [f64::NAN, 2.0, 3.0])).is_none());
    assert!(load(&tag("minecraft:pig", [0.0; 3])).is_none());
    let mut long = tag("minecraft:tnt", [0.0; 3]);
    long.insert("fuse", Tag::Int(100_000));
    assert_eq!(load(&long).expect("read").fuse, -31072);
}
