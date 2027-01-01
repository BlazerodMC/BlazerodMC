use blazerod_data::{Block, BlockState, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::{Direction as Face, Input as PlayerKeys};

use crate::game::explosion::Interaction;
use crate::game::mobs::tests::{ready, run};
use crate::game::tests::join;
use crate::game::{Game, Input};
use crate::inventory::{Slot, Stack};
use crate::minecart::Minecart;

/// The flat floor is at -61: rails lie in the layer over it.
const Y: i32 = -60;

fn rail(block: Block, shape: &str) -> BlockState {
    let state = block.default_state();
    state.with_property("shape", shape).unwrap()
}

/// With no update: what is laid stays as it is laid.
fn lay(game: &mut Game, at: [i32; 3], state: BlockState) {
    game.chunks.change_block(at, state, 2 | 16);
}

/// A redstone block under a powered rail keeps it powered.
fn power(game: &mut Game, at: [i32; 3], on: bool) {
    let block = if on {
        Block::REDSTONE_BLOCK
    } else {
        Block::STONE
    };
    lay(game, at, block.default_state());
}

/// A straight line of rails from `x = 2` to `x = 12` on `z = 5`, of `block`.
fn line(block: Block) -> (Game, i32) {
    let (mut game, player) = ready();
    for x in 2..=12 {
        lay(&mut game, [x, Y, 5], rail(block, "east_west"));
    }
    (game, player)
}

fn cart(game: &mut Game, at: [f64; 3], velocity: [f64; 3]) -> i32 {
    let [x, y, z] = at;
    run(game, &format!("summon minecart {x} {y} {z}"));
    let id = game.minecarts().iter().last().unwrap().id;
    game.entities
        .store
        .get_mut::<Minecart>(id)
        .unwrap()
        .velocity = velocity;
    id
}

/// A use of what is held on the top of the block at `[x, y, z]`.
fn click(game: &mut Game, player: i32, [x, y, z]: [i32; 3]) {
    let input = Input::UseItemOn {
        position: BlockPos { x, y, z },
        face: Face::Up,
        cursor: [0.5, 1.0, 0.5],
        sequence: 1,
        offhand: false,
    };
    game.input(player, input).unwrap();
    game.tick();
}

fn of(game: &Game, id: i32) -> &Minecart {
    game.minecarts().get(id).unwrap()
}

fn ticks(game: &mut Game, number: usize) {
    for _ in 0..number {
        game.tick();
    }
}

const FLOOR: f64 = -60.0 + 0.0625;

#[test]
fn a_cart_rolls_along_a_rail_and_slows() {
    let (mut game, _) = line(Block::RAIL);
    let id = cart(&mut game, [3.5, FLOOR, 5.5], [0.2, 0.0, 0.0]);
    game.tick();
    let one = of(&game, id);
    assert!((one.position[0] - 3.7).abs() < 1.0e-9, "{:?}", one.position);
    assert_eq!([one.position[1], one.position[2]], [FLOOR, 5.5]);
    assert!(
        (one.velocity[0] - 0.192).abs() < 1.0e-9,
        "{:?}",
        one.velocity
    );
    ticks(&mut game, 200);
    let stopped = of(&game, id).position[0];
    assert!(stopped > 7.0 && stopped < 8.6, "{stopped}");
}

#[test]
fn a_cart_goes_no_faster_than_eight_blocks_a_second() {
    let (mut game, _) = line(Block::RAIL);
    let id = cart(&mut game, [3.5, FLOOR, 5.5], [2.0, 0.0, 0.0]);
    game.tick();
    assert!((of(&game, id).position[0] - 3.9).abs() < 1.0e-9);
}

#[test]
fn a_cart_turns_with_the_rail() {
    let (mut game, _) = ready();
    lay(&mut game, [3, Y, 5], rail(Block::RAIL, "east_west"));
    lay(&mut game, [4, Y, 5], rail(Block::RAIL, "south_west"));
    lay(&mut game, [4, Y, 6], rail(Block::RAIL, "north_south"));
    lay(&mut game, [4, Y, 7], rail(Block::RAIL, "north_south"));
    let id = cart(&mut game, [3.5, FLOOR, 5.5], [0.4, 0.0, 0.0]);
    ticks(&mut game, 8);
    let [x, _, z] = of(&game, id).position;
    assert!((x - 4.5).abs() < 0.05 && z > 6.0, "{x} {z}");
}

#[test]
fn a_cart_rolls_down_a_slope() {
    let (mut game, _) = line(Block::RAIL);
    // It climbs to the east: one left on it goes west.
    lay(&mut game, [8, Y, 5], rail(Block::RAIL, "ascending_east"));
    let id = cart(&mut game, [8.5, FLOOR + 0.5, 5.5], [0.0; 3]);
    ticks(&mut game, 40);
    let [x, y, _] = of(&game, id).position;
    assert!(x < 7.0, "{x}");
    assert_eq!(y, FLOOR);
}

#[test]
fn a_powered_rail_drives_a_cart_and_an_unpowered_one_stops_it() {
    let powered = |on: bool| {
        let state = rail(Block::POWERED_RAIL, "east_west");
        state
            .with_property("powered", if on { "true" } else { "false" })
            .unwrap()
    };
    for (on, faster) in [(true, true), (false, false)] {
        let (mut game, _) = line(Block::RAIL);
        for x in 2..=12 {
            power(&mut game, [x, Y - 1, 5], on);
            lay(&mut game, [x, Y, 5], powered(on));
        }
        let id = cart(&mut game, [3.5, FLOOR, 5.5], [0.2, 0.0, 0.0]);
        game.tick();
        let speed = of(&game, id).velocity[0];
        match faster {
            true => assert!((speed - (0.2 * 0.96 + 0.06)).abs() < 1.0e-9, "{speed}"),
            false => assert!((speed - 0.096).abs() < 1.0e-9, "{speed}"),
        }
        ticks(&mut game, 20);
        assert_eq!(of(&game, id).velocity[0] == 0.0, !faster);
    }
}

#[test]
fn a_powered_rail_starts_a_cart_away_from_a_solid_block() {
    for (block, towards) in [(2, 1.0), (4, -1.0)] {
        let (mut game, _) = ready();
        let on = rail(Block::POWERED_RAIL, "east_west");
        let on = on.with_property("powered", "true").unwrap();
        power(&mut game, [3, Y - 1, 5], true);
        lay(&mut game, [3, Y, 5], on);
        lay(&mut game, [block, Y, 5], Block::STONE.default_state());
        let id = cart(&mut game, [3.5, FLOOR, 5.5], [0.0; 3]);
        game.tick();
        assert_eq!(of(&game, id).velocity[0], 0.02 * towards);
    }
}

#[test]
fn off_the_rail_a_cart_falls_and_stops_soon_on_the_ground() {
    let (mut game, _) = ready();
    let id = cart(&mut game, [3.5, -58.0, 5.5], [0.4, 0.0, 0.0]);
    game.tick();
    let one = of(&game, id);
    assert!(
        one.position[1] < -58.0 && one.position[0] > 3.8,
        "{:?}",
        one.position
    );
    ticks(&mut game, 40);
    let one = of(&game, id);
    assert_eq!(one.position[1], -60.0);
    assert!(one.velocity[0].abs() < 1.0e-3, "{:?}", one.velocity);
}

#[test]
fn a_cart_is_set_on_a_rail_by_hand_and_breaks_back_into_its_item() {
    for creative in [false, true] {
        let (mut game, player) = line(Block::RAIL);
        let mode = if creative { "creative" } else { "survival" };
        run(&mut game, &format!("gamemode {mode} @a"));
        let accept = Input::AcceptTeleport {
            id: game.players[&player].teleport_id(),
            position: game.players[&player].player.position,
            rotation: [0.0; 2],
        };
        if game.players[&player].awaits_teleport() {
            game.input(player, accept).unwrap();
        }
        game.input(player, Input::Loaded).unwrap();
        let slot = usize::from(game.players[&player].player.selected_slot);
        let playing = game.players.get_mut(&player).unwrap();
        playing.player.position = [2.5, -60.0, 5.5];
        playing.player.inventory_mut().slots[slot] = Slot::Stack(Stack::plain(Item::MINECART, 1));
        // Nothing on the bare floor.
        click(&mut game, player, [3, Y - 1, 3]);
        assert!(game.minecarts().is_empty());
        click(&mut game, player, [3, Y, 5]);
        let one = game.minecarts().iter().next().unwrap();
        assert_eq!(one.position, [3.5, FLOOR, 5.5]);
        let id = one.id;
        let held = game.players[&player].player.inventory().slots[slot] != Slot::Empty;
        assert_eq!(held, creative);
        // A fist which is not ready knocks little: enough of them all the same.
        for _ in 0..40 {
            game.hit_cart(player, id, None);
        }
        assert!(game.minecarts().get(id).is_none());
        let items = game.items();
        assert_eq!(items.iter().count(), usize::from(!creative));
    }
}

#[test]
fn a_cart_is_saved_with_the_end_it_leads_with() {
    let (mut game, _) = line(Block::RAIL);
    let id = cart(&mut game, [8.5, FLOOR, 5.5], [-0.3, 0.0, 0.0]);
    game.tick();
    // It went west and then back: the other end leads.
    let first = (of(&game, id).yaw, of(&game, id).flipped);
    game.entities
        .store
        .get_mut::<Minecart>(id)
        .unwrap()
        .velocity = [0.3, 0.0, 0.0];
    game.tick();
    let back = (of(&game, id).yaw, of(&game, id).flipped);
    assert_eq!((first.0, back.0), (first.0, first.0));
    assert_ne!(first.1, back.1);
    let loaded = Minecart::load(1, &of(&game, id).save(), 1).unwrap();
    let one = of(&game, id);
    assert_eq!(
        (loaded.yaw, loaded.flipped, loaded.position),
        (one.yaw, one.flipped, one.position)
    );
}

/// Sat in, by the use of it.
fn aboard(at: [f64; 3]) -> (Game, i32, i32) {
    let (mut game, player) = line(Block::RAIL);
    game.input(player, Input::Loaded).unwrap();
    run(&mut game, "gamemode survival @a");
    let playing = game.players.get_mut(&player).unwrap();
    playing.player.position = [at[0], -60.0, at[2] + 1.0];
    let id = cart(&mut game, at, [0.0; 3]);
    game.tick();
    use_it(&mut game, player, id);
    (game, player, id)
}

fn use_it(game: &mut Game, player: i32, target: i32) {
    let input = Input::Interact {
        target,
        offhand: false,
        location: [0.0; 3],
    };
    game.input(player, input).unwrap();
}

fn keys(forward: bool, shift: bool) -> Input {
    Input::Keys(PlayerKeys {
        forward,
        shift,
        ..PlayerKeys::default()
    })
}

#[test]
fn who_uses_a_cart_sits_in_it_and_rides_it_along_the_rail() {
    let (mut game, player, id) = aboard([3.5, FLOOR, 5.5]);
    assert_eq!(of(&game, id).riders, [player]);
    game.entities
        .store
        .get_mut::<Minecart>(id)
        .unwrap()
        .velocity = [0.3, 0.0, 0.0];
    ticks(&mut game, 10);
    // The seat is where the cart was as the tick began.
    let before = of(&game, id).position[0];
    game.tick();
    let [x, y, z] = game.players[&player].player.position;
    assert_eq!([x, z], [before, 5.5]);
    assert!((y - (FLOOR + 0.1875 - 0.6)).abs() < 1.0e-6, "{y}");
    assert!(before > 5.0, "{before}");
}

#[test]
fn a_rider_who_pushes_forward_starts_a_cart_and_who_sneaks_gets_out() {
    let (mut game, player, id) = aboard([3.5, FLOOR, 5.5]);
    // Looking east.
    game.players.get_mut(&player).unwrap().player.yaw = -90.0;
    game.input(player, keys(true, false)).unwrap();
    ticks(&mut game, 20);
    assert!(
        of(&game, id).position[0] > 3.6,
        "{:?}",
        of(&game, id).position
    );
    game.input(player, keys(false, true)).unwrap();
    game.tick();
    assert!(of(&game, id).riders.is_empty());
    assert!(game.players[&player].riding().is_none());
    // Beside the cart, on the floor.
    let [x, y, z] = game.players[&player].player.position;
    assert_eq!(y, -60.0);
    assert!((z - 5.5).abs() == 1.0, "{x} {z}");
}

#[test]
fn a_cart_has_one_seat_and_a_broken_one_puts_its_rider_down() {
    let (mut game, player, id) = aboard([3.5, FLOOR, 5.5]);
    let other = join(&mut game, 2);
    game.input(other, Input::Loaded).unwrap();
    use_it(&mut game, other, id);
    assert_eq!(of(&game, id).riders, [player]);
    game.break_cart(id, true);
    assert!(game.players[&player].riding().is_none());
    assert!(game.minecarts().is_empty());
}

#[test]
fn a_blast_throws_a_cart_which_it_does_not_break() {
    let (mut game, _) = line(Block::RAIL);
    let id = cart(&mut game, [5.5, FLOOR, 5.5], [0.0; 3]);
    game.tick();
    game.explode([4.0, FLOOR, 5.5], 1.0, Interaction::None);
    assert!(
        of(&game, id).velocity[0] > 0.0,
        "{:?}",
        of(&game, id).velocity
    );
    game.tick();
    assert!(of(&game, id).position[0] > 5.5);
}

#[test]
fn a_cart_with_somebody_in_its_entry_is_not_taken_apart() {
    let mut entry = Minecart::new(1, 9, [2.5, -60.0, 2.5]).save();
    let mut sitter = Compound::new();
    sitter.insert("id", Tag::String("minecraft:villager".into()));
    entry.insert("Passengers", Tag::List(vec![Tag::Compound(sitter)]));
    assert!(Minecart::load(1, &entry, 1).is_none());
}
