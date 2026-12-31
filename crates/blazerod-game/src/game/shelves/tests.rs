//! What a player does with shelves.

use blazerod_data::packets::play::clientbound as ids;
use blazerod_data::properties::{self, Facing, SideChain};
use blazerod_data::{Block, BlockState, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::SoundHolder;
use blazerod_protocol::play::serverbound::Direction;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::{RandomSource, XoroshiroRandom};

use crate::collision::BlockView;
use crate::entity_data::SHIFT;
use crate::game::movement::tests::{FLOOR, arrive, packets, world_of};
use crate::game::place::tests::give;
use crate::game::{Game, Input, Out};
use crate::inventory::{Slot, Stack};
use crate::world_change::UPDATE_ALL;

const Y: i32 = FLOOR as i32 + 1;
/// The middle shelf of the tests, which faces north: its left, as seen from the front, is east.
const AT: [i32; 3] = [2, Y, 1];
const LEFT: [i32; 3] = [3, Y, 1];
const RIGHT: [i32; 3] = [1, Y, 1];

fn shelf(facing: Facing) -> BlockState {
    let state = Block::OAK_SHELF.default_state();
    state.set(properties::FACING, facing).expect("facing")
}

fn state(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).expect("chunk")
}

fn set(game: &mut Game, at: [i32; 3], state: BlockState) {
    game.chunks.change_block(at, state, UPDATE_ALL);
}

/// Gives or takes the signal of the shelf at `at`, from under it.
fn power(game: &mut Game, [x, y, z]: [i32; 3], on: bool) {
    let block = if on {
        Block::REDSTONE_BLOCK
    } else {
        Block::STONE
    };
    set(game, [x, y - 1, z], block.default_state());
}

fn part(game: &Game, at: [i32; 3]) -> SideChain {
    state(game, at).get(properties::SIDE_CHAIN).expect("chain")
}

fn parts<const N: usize>(game: &Game, at: [[i32; 3]; N]) -> [SideChain; N] {
    at.map(|at| part(game, at))
}

/// A survival player in front of these shelves, looking south at them.
fn player(shelves: &[[i32; 3]]) -> (Game, i32) {
    let blocks: Vec<_> = shelves
        .iter()
        .map(|&at| (at, shelf(Facing::North)))
        .collect();
    let (mut game, id) = world_of(GameType::Survival, &blocks);
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.yaw = 0.0;
    game.take_out(id);
    (game, id)
}

fn click_at(game: &mut Game, id: i32, [x, y, z]: [i32; 3], face: Direction, cursor: [f32; 3]) {
    let input = Input::UseItemOn {
        position: BlockPos { x, y, z },
        face,
        cursor,
        sequence: 1,
        offhand: false,
    };
    game.input(id, input).unwrap();
}

/// A click on the front of the north facing shelf at `at`, on the third `place` from the left
/// as the player sees it.
fn click(game: &mut Game, id: i32, at: [i32; 3], place: usize) {
    let x = [0.8, 0.5, 0.2][place];
    click_at(game, id, at, Direction::North, [x, 0.5, 0.6875]);
}

fn hold(game: &mut Game, id: i32, item: &str, count: i32) {
    give(game, id, 0, item, count, Vec::new());
}

fn kinds(slots: &[Slot]) -> Vec<Option<(Item, i32)>> {
    let kind = |slot: &Slot| match slot {
        Slot::Stack(stack) => Some((stack.kind.item, stack.count)),
        _ => None,
    };
    slots.iter().map(kind).collect()
}

fn on_shelf(game: &mut Game, at: [i32; 3]) -> Vec<Option<(Item, i32)>> {
    kinds(game.chunks.container(at).expect("shelf"))
}

fn hotbar(game: &Game, id: i32) -> Vec<Option<(Item, i32)>> {
    kinds(&game.players[&id].player.inventory().slots[..9])
}

fn fill(game: &mut Game, at: [i32; 3], items: [Item; 3]) {
    let slots = items.map(|item| match item {
        Item::AIR => Slot::Empty,
        _ => Slot::Stack(Stack::plain(item, 5)),
    });
    game.chunks.set_container(at, &slots);
}

/// The sounds `id` is told of, by their number.
fn sounds(game: &mut Game, id: i32) -> Vec<(i32, f32, f32)> {
    let heard = |packet: Clientbound| match packet {
        Clientbound::Sound(sound) => match sound.sound {
            SoundHolder::Registered(event) => Some((event, sound.volume, sound.pitch)),
            SoundHolder::Named(..) => None,
        },
        _ => None,
    };
    packets(game, id).into_iter().filter_map(heard).collect()
}

#[test]
fn a_placed_shelf_faces_the_player_and_takes_the_signal_and_water_it_finds() {
    for (yaw, facing) in [
        (0.0, Facing::North),
        (90.0, Facing::East),
        (180.0, Facing::South),
        (-90.0, Facing::West),
    ] {
        let (mut game, id) = player(&[]);
        game.players.get_mut(&id).unwrap().player.yaw = yaw;
        hold(&mut game, id, "minecraft:oak_shelf", 1);
        let floor = [2, FLOOR as i32 - 1, 2];
        click_at(&mut game, id, floor, Direction::Up, [0.5, 1.0, 0.5]);
        let placed = state(&game, [2, FLOOR as i32, 2]);
        assert_eq!(placed, shelf(facing), "{yaw}");
    }
    let (mut game, id) = player(&[]);
    set(&mut game, [2, Y, 2], Block::REDSTONE_BLOCK.default_state());
    set(&mut game, [2, Y - 1, 1], Block::WATER.default_state());
    hold(&mut game, id, "minecraft:oak_shelf", 1);
    click_at(&mut game, id, [2, Y, 2], Direction::North, [0.5, 0.5, 0.0]);
    let placed = state(&game, AT);
    assert_eq!(placed.get(properties::POWERED), Some(true));
    assert_eq!(placed.get(properties::WATERLOGGED), Some(false));
}

#[test]
fn a_signal_is_heard_and_joins_three_shelves_at_most() {
    let far = [4, Y, 1];
    for order in [[RIGHT, AT, LEFT], [LEFT, AT, RIGHT], [LEFT, RIGHT, AT]] {
        let (mut game, id) = player(&[RIGHT, AT, LEFT, far]);
        for at in order {
            power(&mut game, at, true);
        }
        use SideChain::{Center, Left, Right, Unconnected};
        let row = [LEFT, AT, RIGHT];
        assert_eq!(parts(&game, row), [Left, Center, Right], "{order:?}");
        power(&mut game, far, true);
        assert_eq!(part(&game, far), Unconnected, "{order:?}");
        assert_eq!(parts(&game, row), [Left, Center, Right], "{order:?}");
        game.tick();
        let on = i32::from(blazerod_data::SoundEvent::BLOCK_SHELF_ACTIVATE.id());
        let heard = sounds(&mut game, id);
        assert_eq!(heard.iter().filter(|s| **s == (on, 1.0, 1.0)).count(), 4);
        // The middle one without a signal parts the others, and is silent about them.
        power(&mut game, AT, false);
        assert_eq!(parts(&game, row), [Unconnected; 3]);
        game.tick();
        let off = i32::from(blazerod_data::SoundEvent::BLOCK_SHELF_DEACTIVATE.id());
        assert_eq!(sounds(&mut game, id), [(off, 1.0, 1.0)]);
    }
}

#[test]
fn an_end_which_goes_leaves_a_row_of_two_and_a_broken_shelf_drops_its_items() {
    use SideChain::{Left, Right, Unconnected};
    let (mut game, id) = player(&[RIGHT, AT, LEFT]);
    for at in [RIGHT, AT, LEFT] {
        power(&mut game, at, true);
    }
    power(&mut game, RIGHT, false);
    assert_eq!(parts(&game, [LEFT, AT, RIGHT]), [Left, Right, Unconnected]);
    power(&mut game, RIGHT, true);
    power(&mut game, LEFT, false);
    assert_eq!(parts(&game, [LEFT, AT, RIGHT]), [Unconnected, Left, Right]);
    fill(&mut game, AT, [Item::STICK, Item::AIR, Item::STONE]);
    game.players.get_mut(&id).unwrap().player.game_mode = GameType::Survival;
    set(&mut game, AT, Block::AIR.default_state());
    assert_eq!(part(&game, RIGHT), Unconnected);
    game.tick();
    let mut dropped: Vec<_> = game
        .items()
        .iter()
        .map(|item| (item.stack.kind.item, item.stack.count))
        .collect();
    dropped.sort_by_key(|item| item.1);
    let total: i32 = dropped.iter().map(|item| item.1).sum();
    assert_eq!(total, 10, "{dropped:?}");
    assert!(
        dropped
            .iter()
            .all(|item| [Item::STICK, Item::STONE].contains(&item.0))
    );
}

#[test]
fn shelves_which_face_another_way_or_stand_above_do_not_join() {
    let above = [AT[0], Y + 1, AT[2]];
    let (mut game, _) = player(&[AT, above]);
    set(&mut game, LEFT, shelf(Facing::South));
    for at in [AT, LEFT] {
        power(&mut game, at, true);
    }
    set(
        &mut game,
        [above[0], above[1], above[2] + 1],
        Block::REDSTONE_BLOCK.default_state(),
    );
    assert_eq!(parts(&game, [AT, LEFT, above]), [SideChain::Unconnected; 3]);
    // Turned to face west or east, a row runs from north to south.
    for (facing, step) in [(Facing::West, 1), (Facing::East, -1)] {
        let (mut game, _) = player(&[]);
        let first = [2, Y, 2];
        let second = [2, Y, 2 + step];
        for at in [first, second] {
            set(&mut game, at, shelf(facing));
            power(&mut game, at, true);
        }
        let row = parts(&game, [first, second]);
        assert_eq!(row, [SideChain::Left, SideChain::Right], "{facing:?}");
    }
}

#[test]
fn each_third_takes_the_whole_stack_and_gives_it_back() {
    let take = blazerod_data::SoundEvent::BLOCK_SHELF_TAKE_ITEM;
    let put = blazerod_data::SoundEvent::BLOCK_SHELF_PLACE_ITEM;
    let swap = blazerod_data::SoundEvent::BLOCK_SHELF_SINGLE_SWAP;
    for place in 0..3 {
        let (mut game, id) = player(&[AT]);
        hold(&mut game, id, "minecraft:stick", 7);
        click(&mut game, id, AT, place);
        let mut expected = [None; 3];
        expected[place] = Some((Item::STICK, 7));
        assert_eq!(on_shelf(&mut game, AT), expected, "{place}");
        assert_eq!(hotbar(&game, id)[0], None);
        assert_eq!(sounds(&mut game, id), [(i32::from(put.id()), 1.0, 1.0)]);
        // Another stack changes places with it, and an empty hand takes it.
        hold(&mut game, id, "minecraft:stone", 2);
        click(&mut game, id, AT, place);
        assert_eq!(hotbar(&game, id)[0], Some((Item::STICK, 7)));
        assert_eq!(on_shelf(&mut game, AT)[place], Some((Item::STONE, 2)));
        assert_eq!(sounds(&mut game, id), [(i32::from(swap.id()), 1.0, 1.0)]);
        game.players
            .get_mut(&id)
            .unwrap()
            .player
            .inventory_mut()
            .slots[0] = Slot::Empty;
        click(&mut game, id, AT, place);
        assert_eq!(hotbar(&game, id)[0], Some((Item::STONE, 2)));
        assert_eq!(on_shelf(&mut game, AT), [None; 3]);
        assert_eq!(sounds(&mut game, id), [(i32::from(take.id()), 1.0, 1.0)]);
        // Nothing for nothing.
        game.players
            .get_mut(&id)
            .unwrap()
            .player
            .inventory_mut()
            .slots[0] = Slot::Empty;
        click(&mut game, id, AT, place);
        assert_eq!(sounds(&mut game, id), []);
    }
}

#[test]
fn a_third_ends_where_the_sixteen_pixels_say() {
    // 16/3 pixels each: the second starts past 0.333 of the way from the left.
    for (x, place) in [
        (0.99, 0),
        (0.67, 0),
        (0.66, 1),
        (0.34, 1),
        (0.33, 2),
        (0.0, 2),
        (1.0, 0),
    ] {
        let (mut game, id) = player(&[AT]);
        hold(&mut game, id, "minecraft:stick", 1);
        click_at(&mut game, id, AT, Direction::North, [x, 0.5, 0.6875]);
        let on = on_shelf(&mut game, AT);
        assert_eq!(on.iter().position(Option::is_some), Some(place), "{x}");
    }
    for (facing, face, cursor) in [
        (Facing::South, Direction::South, [0.1, 0.5, 0.3]),
        (Facing::West, Direction::West, [0.7, 0.5, 0.1]),
        (Facing::East, Direction::East, [0.3, 0.5, 0.9]),
    ] {
        let (mut game, id) = player(&[]);
        set(&mut game, AT, shelf(facing));
        hold(&mut game, id, "minecraft:stick", 1);
        click_at(&mut game, id, AT, face, cursor);
        let on = on_shelf(&mut game, AT);
        assert_eq!(on.iter().position(Option::is_some), Some(0), "{facing:?}");
    }
}

#[test]
fn another_face_the_off_hand_a_spectator_and_a_sneaking_hand_leave_the_shelf_alone() {
    let (mut game, id) = player(&[AT]);
    hold(&mut game, id, "minecraft:stone", 3);
    // On its side, the stone is placed beside it.
    click_at(&mut game, id, AT, Direction::West, [0.0, 0.5, 0.8]);
    assert_eq!(state(&game, RIGHT).block(), Block::STONE);
    let playing = game.players.get_mut(&id).unwrap();
    playing.body.data.set_flag(SHIFT, true);
    click(&mut game, id, AT, 1);
    assert_eq!(on_shelf(&mut game, AT), [None; 3]);
    let playing = game.players.get_mut(&id).unwrap();
    playing.body.data.set_flag(SHIFT, false);
    let off = Input::UseItemOn {
        position: BlockPos {
            x: AT[0],
            y: AT[1],
            z: AT[2],
        },
        face: Direction::North,
        cursor: [0.5, 0.5, 0.0],
        sequence: 2,
        offhand: true,
    };
    give(&mut game, id, 0, "minecraft:stick", 1, Vec::new());
    game.input(id, off).unwrap();
    assert_eq!(on_shelf(&mut game, AT), [None; 3]);
    game.players.get_mut(&id).unwrap().player.game_mode = GameType::Spectator;
    click(&mut game, id, AT, 1);
    assert_eq!(on_shelf(&mut game, AT), [None; 3]);
}

#[test]
fn creative_leaves_a_copy_in_hand_where_nothing_comes_back() {
    let (mut game, id) = player(&[AT]);
    game.players
        .get_mut(&id)
        .unwrap()
        .player
        .abilities
        .instabuild = true;
    hold(&mut game, id, "minecraft:stick", 3);
    click(&mut game, id, AT, 0);
    assert_eq!(hotbar(&game, id)[0], Some((Item::STICK, 3)));
    assert_eq!(on_shelf(&mut game, AT)[0], Some((Item::STICK, 3)));
    hold(&mut game, id, "minecraft:stone", 1);
    click(&mut game, id, AT, 0);
    assert_eq!(hotbar(&game, id)[0], Some((Item::STICK, 3)));
}

#[test]
fn others_see_what_lies_on_it_and_it_is_saved() {
    let (mut game, id) = player(&[AT]);
    let other = arrive(&mut game, GameType::Survival, 2);
    game.tick();
    game.take_out(other);
    hold(&mut game, id, "minecraft:stick", 4);
    click(&mut game, id, AT, 2);
    game.tick();
    let told = packets(&mut game, other);
    let sent = told.iter().find_map(|packet| match packet {
        Clientbound::BlockEntityData(data) => data.tag.clone(),
        _ => None,
    });
    let holds = |tag: &Compound| {
        let Some(Tag::List(items)) = tag.get("Items") else {
            return false;
        };
        items.iter().any(|item| match item {
            Tag::Compound(item) => {
                item.get("id") == Some(&Tag::String("minecraft:stick".into()))
                    && item.get("Slot") == Some(&Tag::Byte(2))
            }
            _ => false,
        })
    };
    let Some(Tag::Compound(sent)) = sent else {
        panic!("{told:?}");
    };
    assert!(holds(&sent), "{sent:?}");
    let saved = game.chunks.block_entity(AT).expect("entity");
    assert!(holds(saved), "{saved:?}");
    // The client has not swung by itself.
    let swung = packets(&mut game, id)
        .iter()
        .any(|p| matches!(p, Clientbound::SwingAnimation(swing) if swing.entity_id.0 == id));
    assert!(swung, "{told:?}");
}

/// The hotbar slots 0 to 8, each with its own stack.
fn numbered(game: &mut Game, id: i32) {
    let slots = &mut game
        .players
        .get_mut(&id)
        .unwrap()
        .player
        .inventory_mut()
        .slots;
    for (i, slot) in slots.iter_mut().take(9).enumerate() {
        *slot = Slot::Stack(Stack::plain(Item::STICK, i as i32 + 1));
    }
}

#[test]
fn a_powered_row_swaps_the_right_end_of_the_hotbar() {
    let swap = blazerod_data::SoundEvent::BLOCK_SHELF_MULTI_SWAP;
    for row in [&[AT][..], &[LEFT, AT], &[LEFT, AT, RIGHT]] {
        let (mut game, id) = player(row);
        for &at in row {
            power(&mut game, at, true);
        }
        game.tick();
        game.take_out(id);
        numbered(&mut game, id);
        // Whichever third of whichever shelf is clicked.
        click(&mut game, id, AT, 0);
        let first = 9 - 3 * row.len();
        let stick = |i: usize| Some((Item::STICK, i as i32 + 1));
        for (part, &at) in row.iter().enumerate() {
            let start = first + 3 * part;
            let expected: Vec<_> = (start..start + 3).map(stick).collect();
            assert_eq!(on_shelf(&mut game, at), expected, "{row:?}");
        }
        for slot in 0..9 {
            let kept = (slot < first).then(|| stick(slot)).flatten();
            assert_eq!(hotbar(&game, id)[slot], kept, "{row:?}");
        }
        assert_eq!(sounds(&mut game, id), [(i32::from(swap.id()), 1.0, 1.0)]);
        // And back, each slot which changed told at once.
        click(&mut game, id, AT, 2);
        let set = u8::try_from(ids::CONTAINER_SET_SLOT).unwrap();
        let told = game.take_out(id);
        let told = told.iter().filter(|out| match out {
            Out::Packet(packet) => packet[0] == set,
            _ => false,
        });
        assert_eq!(told.count(), 3 * row.len(), "{row:?}");
        for slot in 0..9 {
            assert_eq!(hotbar(&game, id)[slot], stick(slot), "{row:?}");
        }
    }
    // Nothing on either side: not a sound.
    let (mut game, id) = player(&[AT]);
    power(&mut game, AT, true);
    game.tick();
    game.take_out(id);
    click(&mut game, id, AT, 1);
    assert_eq!(sounds(&mut game, id), []);
}

#[test]
fn a_comparator_behind_reads_which_places_are_taken() {
    let behind = [AT[0], Y, AT[2] + 1];
    let comparator = Block::COMPARATOR.default_state();
    let comparator = comparator.set(properties::FACING, Facing::North).unwrap();
    for (items, signal) in [
        ([Item::AIR, Item::AIR, Item::AIR], 0),
        ([Item::STICK, Item::AIR, Item::AIR], 1),
        ([Item::AIR, Item::STICK, Item::AIR], 2),
        ([Item::AIR, Item::AIR, Item::STICK], 4),
        ([Item::STICK, Item::STICK, Item::STICK], 7),
    ] {
        let (mut game, _) = player(&[AT]);
        set(
            &mut game,
            [behind[0], Y - 1, behind[2]],
            Block::STONE.default_state(),
        );
        set(&mut game, behind, comparator);
        let side = [AT[0] + 1, Y, AT[2]];
        set(
            &mut game,
            [side[0], Y - 1, side[2]],
            Block::STONE.default_state(),
        );
        let west = comparator.set(properties::FACING, Facing::West).unwrap();
        set(&mut game, side, west);
        fill(&mut game, AT, items);
        for _ in 0..4 {
            game.tick();
        }
        assert_eq!(game.chunks.comparator_output(behind), signal, "{items:?}");
        // From a side, nothing is read.
        assert_eq!(game.chunks.comparator_output(side), 0, "{items:?}");
    }
}

#[test]
fn no_click_makes_or_loses_an_item() {
    let (mut game, id) = player(&[LEFT, AT, RIGHT]);
    let other = arrive(&mut game, GameType::Survival, 2);
    let mut random = XoroshiroRandom::new(7);
    for who in [id, other] {
        numbered(&mut game, who);
    }
    let total = |game: &mut Game| {
        let mut sum = 0;
        for who in [id, other] {
            let slots = &game.players[&who].player.inventory().slots;
            sum += kinds(slots).iter().flatten().map(|s| s.1).sum::<i32>();
        }
        for at in [LEFT, AT, RIGHT] {
            sum += on_shelf(game, at)
                .iter()
                .flatten()
                .map(|s| s.1)
                .sum::<i32>();
        }
        sum
    };
    let before = total(&mut game);
    for _ in 0..3000 {
        let who = if random.next_bool() { id } else { other };
        let at = [LEFT, AT, RIGHT][random.next_int_bounded(3) as usize];
        match random.next_int_bounded(8) {
            0 => power(&mut game, at, random.next_bool()),
            1 => {
                game.players.get_mut(&who).unwrap().player.selected_slot =
                    random.next_int_bounded(9) as u8
            }
            _ => click(&mut game, who, at, random.next_int_bounded(3) as usize),
        }
    }
    game.tick();
    assert_eq!(total(&mut game), before);
}

#[test]
fn a_row_longer_than_the_hotbar_swaps_what_has_a_slot() {
    for length in [4, 5] {
        let shelves: Vec<[i32; 3]> = (0..length).map(|i| [4 - i, Y, 1]).collect();
        let (mut game, id) = player(&shelves);
        for &at in &shelves {
            power(&mut game, at, true);
        }
        // What a command or a world may write: every one in the middle of a row.
        for &at in &shelves {
            let centre = state(&game, at).set(properties::SIDE_CHAIN, SideChain::Center);
            set(&mut game, at, centre.unwrap());
        }
        for &at in &shelves {
            fill(&mut game, at, [Item::STICK; 3]);
        }
        numbered(&mut game, id);
        let before: i32 = hotbar(&game, id).iter().flatten().map(|s| s.1).sum();
        // The third shelf from the left walks two to each side.
        click(&mut game, id, shelves[2], 0);
        assert_eq!(hotbar(&game, id), [Some((Item::STICK, 5)); 9], "{length}");
        let held = shelves
            .iter()
            .flat_map(|&at| on_shelf(&mut game, at))
            .flatten();
        let held: i32 = held.map(|s| s.1).sum();
        assert_eq!(held, before + 5 * (3 * length - 9), "{length}");
    }
}

/// An entry of an item which this server does not know.
fn unknown(slot: i8) -> Slot {
    let mut entry = Compound::new();
    entry.insert("Slot", Tag::Byte(slot));
    entry.insert("id", Tag::String("elsewhere:thing".into()));
    entry.insert("count", Tag::Int(1));
    Slot::Unreadable(std::sync::Arc::new(Tag::Compound(entry)))
}

#[test]
fn an_entry_which_cannot_be_read_never_moves() {
    for powered in [false, true] {
        let (mut game, id) = player(&[AT]);
        power(&mut game, AT, powered);
        let mut held = vec![Slot::Empty; 3];
        held[1] = unknown(1);
        assert!(game.chunks.set_container(AT, &held) || !held.is_empty());
        // Of the hotbar: empty against the unreadable, and unreadable against an empty place.
        let slots = &mut game
            .players
            .get_mut(&id)
            .unwrap()
            .player
            .inventory_mut()
            .slots;
        let across = if powered { 6 } else { 0 };
        slots[across] = unknown(5);
        let selected = &mut game.players.get_mut(&id).unwrap().player.selected_slot;
        *selected = across as u8;
        for place in [0, 1] {
            click(&mut game, id, AT, place);
        }
        let slots = &game.players[&id].player.inventory().slots;
        assert!(slots[across] == unknown(5), "{powered}");
        let held = game.chunks.container(AT).expect("shelf");
        assert!(held[1] == unknown(1), "{powered}");
        assert!(held[0] == Slot::Empty, "{powered}");
    }
    // An empty hand or another stack leaves it where it is too.
    let (mut game, id) = player(&[AT]);
    let held = [Slot::Empty, unknown(1), Slot::Empty];
    game.chunks.set_container(AT, &held);
    hold(&mut game, id, "minecraft:stick", 1);
    click(&mut game, id, AT, 1);
    assert!(game.chunks.container(AT).expect("shelf")[1] == unknown(1));
    assert_eq!(hotbar(&game, id)[0], Some((Item::STICK, 1)));
}

#[test]
fn a_shelf_keeps_the_components_of_a_loot_table_and_a_name() {
    let mut loot = Compound::new();
    loot.insert(
        "loot_table",
        Tag::String("minecraft:chests/simple_dungeon".into()),
    );
    for (component, value) in [
        ("container_loot", Tag::Compound(loot)),
        ("custom_name", Tag::String("Mine".into())),
    ] {
        let (mut game, id) = player(&[]);
        let under = [AT[0], Y - 1, AT[2]];
        set(&mut game, under, Block::STONE.default_state());
        give(
            &mut game,
            id,
            0,
            "minecraft:oak_shelf",
            1,
            vec![(&format!("minecraft:{component}"), value)],
        );
        click_at(&mut game, id, under, Direction::Up, [0.5, 1.0, 0.5]);
        assert_eq!(state(&game, AT).block(), Block::OAK_SHELF, "{component}");
        let entry = game.chunks.block_entity(AT).expect("entry");
        assert!(entry.get("components").is_some(), "{component}");
        assert!(entry.get("LootTable").is_none(), "{component}");
        assert!(entry.get("CustomName").is_none(), "{component}");
        // The shelf works.
        hold(&mut game, id, "minecraft:stick", 1);
        let front = state(&game, AT).get(properties::FACING).expect("facing");
        assert_eq!(front, Facing::North);
        click(&mut game, id, AT, 0);
        assert_eq!(
            on_shelf(&mut game, AT)[0],
            Some((Item::STICK, 1)),
            "{component}"
        );
    }
}

#[test]
fn a_loot_table_written_on_a_shelf_is_not_waited_for() {
    let mut entry = Compound::new();
    entry.insert(
        "LootTable",
        Tag::String("minecraft:chests/simple_dungeon".into()),
    );
    assert!(!crate::container::awaits_loot(Block::OAK_SHELF, &entry));
    assert!(crate::container::awaits_loot(Block::CHEST, &entry));
}

/// Six shelves side by side, from the left as they are seen.
fn six() -> Vec<[i32; 3]> {
    (0..6).map(|i| [5 - i, Y, 1]).collect()
}

#[test]
fn two_rows_side_by_side_are_swapped_apart() {
    let shelves = six();
    let (mut game, id) = player(&shelves);
    for &at in &shelves {
        power(&mut game, at, true);
    }
    let row = [SideChain::Left, SideChain::Center, SideChain::Right];
    let all: Vec<_> = shelves.iter().map(|&at| part(&game, at)).collect();
    assert_eq!(all, [row, row].concat());
    numbered(&mut game, id);
    click(&mut game, id, shelves[2], 0);
    for &at in &shelves[3..] {
        assert_eq!(on_shelf(&mut game, at), [None; 3]);
    }
    assert!(
        shelves[..3]
            .iter()
            .all(|&at| on_shelf(&mut game, at) != [None; 3])
    );
}

#[test]
fn a_shelf_joins_no_row_which_would_be_too_long() {
    use SideChain::{Center, Left, Right, Unconnected};
    let shelves = six();
    let (mut game, _) = player(&shelves);
    // Two on the left, one on the right, then the one between them.
    for i in [0, 1, 3] {
        power(&mut game, shelves[i], true);
    }
    power(&mut game, shelves[2], true);
    let parts: Vec<_> = shelves[..4].iter().map(|&at| part(&game, at)).collect();
    assert_eq!(parts, [Left, Center, Right, Unconnected]);
}
