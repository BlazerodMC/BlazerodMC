//! The chest of a boat, through what a player does (`game/boats/cargo.rs`).

use blazerod_data::{Block, BlockState, EntityType, Item};
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::{ContainerInput, PlayerCommandAction};

use super::tests::{accept, boat, told, use_it};
use crate::boat::Boat;
use crate::game::EntityJob;
use crate::game::explosion::Interaction;
use crate::game::mobs::tests::{ready, run};
use crate::game::tests::{advance, join};
use crate::game::{Game, Input};
use crate::inventory::{Slot, Stack};
use crate::world_change::UPDATE_ALL;

/// The first slot of the chest, and the first of the main inventory and of the hotbar below it.
const CHEST: i16 = 0;
const STORAGE: i16 = 27;

/// A chest boat two blocks south of a player in survival who holds nothing but five diamonds
/// in the main inventory.
fn beside_a_chest_boat() -> (Game, i32, i32) {
    let (mut game, player) = ready();
    accept(&mut game, player);
    run(&mut game, "gamemode survival @a");
    let [x, floor, z] = game.players[&player].player.position;
    let at = format!("{x} {floor} {}", z + 2.0);
    run(&mut game, &format!("summon oak_chest_boat {at}"));
    game.tick();
    let boat = game.boats().iter().next().unwrap().id;
    let playing = game.players.get_mut(&player).unwrap();
    playing.player.inventory_mut().slots[9] = Slot::Stack(Stack::plain(Item::DIAMOND, 5));
    (game, player, boat)
}

fn sneak_use(game: &mut Game, player: i32, target: i32) {
    game.input(player, Input::Sneak(true)).unwrap();
    use_it(game, player, target);
    game.input(player, Input::Sneak(false)).unwrap();
}

fn click(game: &mut Game, player: i32, slot: i16) {
    let input = Input::Click {
        container: game.players[&player].window_id(),
        slot,
        button: 0,
        input: ContainerInput::Pickup,
        seen: Default::default(),
    };
    game.input(player, input).unwrap();
}

fn count(slot: &Slot) -> i32 {
    match slot {
        Slot::Stack(stack) if stack.kind.item == Item::DIAMOND => stack.count,
        _ => 0,
    }
}

fn in_chest(game: &Game, id: i32) -> i32 {
    boat(game, id)
        .cargo
        .as_ref()
        .map_or(0, |held| count(&held[0]))
}

/// The diamonds in the first slot of the window of `player`.
fn shown(game: &mut Game, player: i32) -> i32 {
    let playing = game.players.get_mut(&player).unwrap();
    count(&playing.player.inventory_mut().container_slots()[0])
}

fn cursor(game: &Game, player: i32) -> i32 {
    let held = game.players[&player].player.inventory().cursor;
    held.filter(|stack| stack.kind.item == Item::DIAMOND)
        .map_or(0, |stack| stack.count)
}

#[test]
fn who_sneaks_opens_the_chest_and_what_is_put_there_stays() {
    let (mut game, player, id) = beside_a_chest_boat();
    game.take_out(player);
    sneak_use(&mut game, player, id);
    let menus = told(&mut game, player, |packet| match packet {
        Clientbound::OpenScreen(screen) => Some(screen.menu.0),
        _ => None,
    });
    assert_eq!(menus, [2]);
    assert_eq!(game.players[&player].riding(), None);
    click(&mut game, player, STORAGE);
    click(&mut game, player, CHEST);
    assert_eq!(in_chest(&game, id), 5);
    game.input(player, Input::CloseContainer).unwrap();
    sneak_use(&mut game, player, id);
    click(&mut game, player, CHEST);
    assert_eq!((in_chest(&game, id), cursor(&game, player)), (0, 5));
}

#[test]
fn one_sits_ahead_of_the_chest_and_opens_it_with_the_inventory_key() {
    let (mut game, player, id) = beside_a_chest_boat();
    let ask = || Input::Command(PlayerCommandAction::OpenInventory);
    game.input(player, ask()).unwrap();
    assert_eq!(game.players[&player].open_vehicle(), None);
    use_it(&mut game, player, id);
    assert_eq!(game.players[&player].riding(), Some(id));
    let [_, _, z] = game.players[&player].player.position;
    let ahead = z - boat(&game, id).position[2];
    assert!((ahead - f64::from(0.15_f32)).abs() < 1.0e-6, "{ahead}");
    game.input(player, ask()).unwrap();
    assert_eq!(game.players[&player].open_vehicle(), Some(id));
}

#[test]
fn a_taken_boat_shows_its_chest_and_both_see_one_another_at_work() {
    let (mut game, player, id) = beside_a_chest_boat();
    use_it(&mut game, player, id);
    accept(&mut game, player);
    let other = join(&mut game, 2);
    accept(&mut game, other);
    // There is one seat: who finds it taken gets the chest.
    use_it(&mut game, other, id);
    assert_eq!(game.players[&other].riding(), None);
    assert_eq!(game.players[&other].open_vehicle(), Some(id));
    game.input(player, Input::Command(PlayerCommandAction::OpenInventory))
        .unwrap();
    click(&mut game, player, STORAGE);
    click(&mut game, player, CHEST);
    // The other window has them before any click of its own.
    assert_eq!(shown(&mut game, other), 5);
    // What the other took since is not handed out twice.
    click(&mut game, other, CHEST);
    click(&mut game, player, CHEST);
    let total = cursor(&game, player) + cursor(&game, other) + in_chest(&game, id);
    assert_eq!(total, 5);
    assert_eq!(cursor(&game, other), 5);
}

fn dropped(game: &Game) -> (i32, i32) {
    let items = game.items();
    let live = items.iter().filter(|item| !item.removed);
    live.fold((0, 0), |(diamonds, boats), item| {
        let count = item.stack.count;
        match item.stack.kind.item {
            Item::DIAMOND => (diamonds + count, boats),
            Item::OAK_CHEST_BOAT => (diamonds, boats + count),
            _ => (diamonds, boats),
        }
    })
}

#[test]
fn a_broken_boat_spills_its_chest_once_and_shuts_it() {
    let (mut game, player, id) = beside_a_chest_boat();
    sneak_use(&mut game, player, id);
    click(&mut game, player, STORAGE);
    click(&mut game, player, CHEST);
    game.break_boat(id, true);
    game.take_out(player);
    // Before the window is closed, a click gets nothing out of it.
    click(&mut game, player, CHEST);
    assert_eq!(cursor(&game, player), 0);
    assert_eq!(game.players[&player].open_vehicle(), None);
    assert_eq!(dropped(&game), (5, 1));
    let closed = told(&mut game, player, |packet| match packet {
        Clientbound::ContainerClose(_) => Some(()),
        _ => None,
    });
    assert_eq!(closed.len(), 1);
}

#[test]
fn a_window_closes_when_the_boat_is_far_or_gone() {
    let (mut game, player, id) = beside_a_chest_boat();
    sneak_use(&mut game, player, id);
    game.tick();
    assert_eq!(game.players[&player].open_vehicle(), Some(id));
    game.entities.store.get_mut::<Boat>(id).unwrap().position[2] += 8.0;
    game.tick();
    assert_eq!(game.players[&player].open_vehicle(), None);
    // Too far to open it, too.
    game.open_cargo(player, id);
    game.tick();
    assert_eq!(game.players[&player].open_vehicle(), None);
}

#[test]
fn with_entity_drops_off_nothing_is_spilled() {
    let (mut game, player, id) = beside_a_chest_boat();
    sneak_use(&mut game, player, id);
    click(&mut game, player, STORAGE);
    click(&mut game, player, CHEST);
    run(&mut game, "gamerule entity_drops false");
    game.break_boat(id, true);
    assert_eq!(dropped(&game), (0, 0));
}

#[test]
fn what_a_chest_boat_holds_is_saved_with_it() {
    let (mut game, player, id) = beside_a_chest_boat();
    sneak_use(&mut game, player, id);
    click(&mut game, player, STORAGE);
    click(&mut game, player, CHEST);
    let saved = boat(&game, id).save();
    let loaded = Boat::load(1, &saved, 1).unwrap();
    assert_eq!(loaded.kind, EntityType::OAK_CHEST_BOAT);
    assert_eq!(count(&loaded.cargo.unwrap()[0]), 5);
    // A plain boat has no chest.
    let raft = Boat::new(1, 1, EntityType::BAMBOO_RAFT, [0.0; 3]);
    assert!(raft.cargo.is_none() && raft.save().get("Items").is_none());
}

#[test]
fn a_table_which_cannot_be_drawn_is_kept_and_its_chest_stays_shut() {
    let (mut game, player, id) = beside_a_chest_boat();
    let mut saved = boat(&game, id).save();
    let table = Tag::String("minecraft:chests/no_such_table".into());
    saved.insert("LootTable", table.clone());
    let loaded = Boat::load(id, &saved, 1).unwrap();
    assert!(loaded.cargo.is_none());
    assert_eq!(loaded.save().get("LootTable"), Some(&table));
    *game.entities.store.get_mut::<Boat>(id).unwrap() = loaded;
    sneak_use(&mut game, player, id);
    assert_eq!(game.players[&player].open_vehicle(), None);
}

/// The cell the boat of [`beside_a_chest_boat`] lies in.
fn cell(game: &Game, id: i32) -> [i32; 3] {
    boat(game, id).position.map(|c| c.floor() as i32)
}

fn set(game: &mut Game, at: [i32; 3], block: Block, facing: &str) {
    let state: BlockState = block.default_state();
    let state = state.with_property("facing", facing).unwrap_or(state);
    game.chunks.change_block(at, state, UPDATE_ALL);
}

fn give(game: &mut Game, at: [i32; 3], count_of: i32) {
    let stack = Stack::plain(Item::DIAMOND, count_of);
    game.chunks.set_slot(at, 0, Slot::Stack(stack));
}

fn held(game: &mut Game, at: [i32; 3]) -> i32 {
    game.chunks
        .container(at)
        .map_or(0, |slots| count(&slots[0]))
}

fn ticks(game: &mut Game, number: usize) {
    for _ in 0..number {
        game.tick();
    }
}

#[test]
fn a_hopper_fills_a_chest_boat_and_who_looks_sees_it() {
    let (mut game, player, id) = beside_a_chest_boat();
    let [x, y, z] = cell(&game, id);
    sneak_use(&mut game, player, id);
    set(&mut game, [x, y + 1, z], Block::HOPPER, "down");
    give(&mut game, [x, y + 1, z], 3);
    game.take_out(player);
    ticks(&mut game, 40);
    assert_eq!(
        (in_chest(&game, id), held(&mut game, [x, y + 1, z])),
        (3, 0)
    );
    let shown = told(&mut game, player, |packet| match packet {
        Clientbound::ContainerSetSlot(_) | Clientbound::ContainerSetContent(_) => Some(()),
        _ => None,
    });
    assert!(!shown.is_empty());
    assert_eq!(self::shown(&mut game, player), 3);
    // What the window hands out is what is there.
    click(&mut game, player, CHEST);
    assert_eq!((in_chest(&game, id), cursor(&game, player)), (0, 3));
}

#[test]
fn a_hopper_under_a_chest_boat_empties_it() {
    let (mut game, _, id) = beside_a_chest_boat();
    let [x, y, z] = cell(&game, id);
    game.set_cargo_slot(id, 0, Slot::Stack(Stack::plain(Item::DIAMOND, 4)));
    set(&mut game, [x, y - 1, z], Block::HOPPER, "down");
    ticks(&mut game, 60);
    assert_eq!(
        (in_chest(&game, id), held(&mut game, [x, y - 1, z])),
        (0, 4)
    );
}

#[test]
fn a_dropper_puts_into_a_chest_boat() {
    let (mut game, _, id) = beside_a_chest_boat();
    let [x, y, z] = cell(&game, id);
    set(&mut game, [x, y, z - 1], Block::DROPPER, "south");
    give(&mut game, [x, y, z - 1], 2);
    game.tick();
    set(&mut game, [x + 1, y, z - 1], Block::REDSTONE_BLOCK, "");
    ticks(&mut game, 8);
    assert_eq!(
        (in_chest(&game, id), held(&mut game, [x, y, z - 1])),
        (1, 1)
    );
}

/// The boat read back with the loot table of a mineshaft still to draw.
fn sealed(game: &mut Game, id: i32) {
    let mut saved = boat(game, id).save();
    let table = Tag::String("minecraft:chests/simple_dungeon".into());
    saved.insert("LootTable", table);
    saved.insert("LootTableSeed", Tag::Long(7));
    let loaded = Boat::load(id, &saved, 1).unwrap();
    assert!(loaded.cargo.is_none());
    assert!(loaded.save().get("LootTable").is_some());
    *game.entities.store.get_mut::<Boat>(id).unwrap() = loaded;
}

fn things(held: &[Slot]) -> i32 {
    let count = |slot: &Slot| match slot {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    };
    held.iter().map(count).sum()
}

#[test]
fn the_loot_of_a_chest_boat_is_drawn_once_by_who_looks_first() {
    let (mut game, player, id) = beside_a_chest_boat();
    sealed(&mut game, id);
    // A spectator draws nothing.
    run(&mut game, "gamemode spectator @a");
    game.open_cargo(player, id);
    assert!(boat(&game, id).cargo.is_none());
    assert_eq!(game.players[&player].open_vehicle(), None);
    run(&mut game, "gamemode survival @a");
    sneak_use(&mut game, player, id);
    assert_eq!(game.players[&player].open_vehicle(), Some(id));
    let drawn = things(boat(&game, id).cargo.as_ref().unwrap());
    assert!(drawn > 0);
    let saved = boat(&game, id).save();
    assert!(saved.get("LootTable").is_none() && saved.get("LootTableSeed").is_none());
    let loaded = Boat::load(1, &saved, 1).unwrap();
    assert_eq!(things(&loaded.cargo.unwrap()), drawn);
}

fn lying(game: &Game) -> i32 {
    let items = game.items();
    let live = items.iter().filter(|item| !item.removed);
    let inside = live.filter(|item| item.stack.kind.item != Item::OAK_CHEST_BOAT);
    inside.map(|item| item.stack.count).sum()
}

#[test]
fn a_boat_broken_unopened_spills_its_loot_even_in_creative() {
    let (mut game, _, id) = beside_a_chest_boat();
    sealed(&mut game, id);
    game.break_boat(id, false);
    assert!(lying(&game) > 0);
    assert_eq!(dropped(&game).1, 0);
}

#[test]
fn a_hopper_draws_the_loot_before_it_takes() {
    let (mut game, _, id) = beside_a_chest_boat();
    let [x, y, z] = cell(&game, id);
    sealed(&mut game, id);
    set(&mut game, [x, y - 1, z], Block::HOPPER, "down");
    ticks(&mut game, 10);
    assert!(boat(&game, id).cargo.is_some());
    assert!(things(game.chunks.container([x, y - 1, z]).unwrap()) > 0);
}

/// A dispenser five blocks east of the boat, facing south, with `item` in it; then powered.
fn launch(game: &mut Game, id: i32, item: Item, water: [i32; 3]) -> [i32; 3] {
    let [x, y, z] = cell(game, id);
    let at = [x + 5, y, z];
    set(game, at, Block::DISPENSER, "south");
    game.chunks
        .set_slot(at, 0, Slot::Stack(Stack::plain(item, 1)));
    let [dx, dy, dz] = water;
    set(game, [at[0] + dx, at[1] + dy, at[2] + dz], Block::WATER, "");
    set(game, [at[0] + 1, at[1], at[2]], Block::REDSTONE_BLOCK, "");
    ticks(game, 5);
    at
}

#[test]
fn a_dispenser_launches_a_boat_on_water_and_drops_it_elsewhere() {
    // In the cell ahead, then under it, then nowhere near.
    for (water, lift) in [
        ([0, 0, 1], Some(1.0)),
        ([0, -1, 1], Some(0.0)),
        ([-3, 0, 0], None),
    ] {
        let (mut game, _, id) = beside_a_chest_boat();
        let [x, y, z] = launch(&mut game, id, Item::OAK_CHEST_BOAT, water);
        assert_eq!(things(game.chunks.container([x, y, z]).unwrap()), 0);
        let launched = game.boats().iter().find(|other| other.id != id);
        match lift {
            Some(lift) => {
                let launched = launched.expect("a boat");
                assert_eq!(launched.kind, EntityType::OAK_CHEST_BOAT);
                assert_eq!(launched.yaw, 0.0);
                let [bx, by, bz] = launched.position;
                assert_eq!(bx, f64::from(x) + 0.5);
                assert_eq!(bz, f64::from(z) + 1.75);
                // It has floated or fallen for the ticks since.
                assert!((by - f64::from(y) - lift).abs() < 0.6, "{by}");
                assert_eq!(dropped(&game).1, 0);
            }
            None => {
                assert!(launched.is_none());
                assert_eq!(dropped(&game).1, 1);
            }
        }
    }
}

/// What the files written say of chest boats, once all is unloaded: the diamonds of each.
fn filed(game: &mut Game) -> Vec<i32> {
    game.release_entities();
    let written = game
        .take_entity_jobs()
        .into_iter()
        .flat_map(|job| match job {
            EntityJob::Write { entities, .. } => entities,
            EntityJob::Read { .. } => Vec::new(),
        });
    written
        .filter_map(|entry| Boat::load(1, &entry, 1))
        .map(|boat| boat.cargo.map_or(-1, |held| things(&held)))
        .collect()
}

#[test]
fn a_chest_boat_which_is_destroyed_drops_what_it_holds_and_one_unloaded_keeps_it() {
    type Way = fn(&mut Game, i32, i32);
    // The way out, the diamonds which lie, the boat items, and what the file holds.
    let ways: [(&str, Way, i32, i32, &[i32]); 7] = [
        ("broken", |game, _, id| game.break_boat(id, true), 5, 1, &[]),
        (
            "broken in creative",
            |game, player, id| {
                run(game, "gamemode creative @a");
                game.input(player, Input::Attack(id)).unwrap();
            },
            5,
            0,
            &[],
        ),
        (
            "killed",
            |game, _, _| {
                run(game, "kill @e[type=oak_chest_boat]");
            },
            5,
            0,
            &[],
        ),
        (
            "fallen out of the world",
            |game, _, id| {
                game.entities.store.get_mut::<Boat>(id).unwrap().position[1] = -200.0;
                game.tick();
            },
            5,
            0,
            &[],
        ),
        (
            "blown up",
            |game, _, id| {
                let at = game.boats().get(id).unwrap().position;
                game.explode(at, 4.0, Interaction::None);
            },
            5,
            1,
            &[],
        ),
        (
            "discarded",
            |game, _, id| game.remove_entities(&[id]),
            5,
            0,
            &[],
        ),
        // Nothing changes dimension yet: it would be as this one.
        ("unloaded", |_, _, _| {}, 0, 0, &[5]),
    ];
    for (name, way, diamonds, boats, file) in ways {
        let (mut game, player, id) = beside_a_chest_boat();
        sneak_use(&mut game, player, id);
        click(&mut game, player, STORAGE);
        click(&mut game, player, CHEST);
        game.input(player, Input::CloseContainer).unwrap();
        way(&mut game, player, id);
        let lying: Vec<i32> = dropped_counts(&game);
        assert_eq!(lying, [diamonds, boats], "{name}");
        game.tick();
        // No second time once it has left, and nothing of it stays.
        if name != "fallen out of the world" {
            assert_eq!(dropped_counts(&game), [diamonds, boats], "{name}");
        }
        assert_eq!(filed(&mut game), file, "{name}");
    }
}

fn dropped_counts(game: &Game) -> Vec<i32> {
    let (diamonds, boats) = dropped(game);
    vec![diamonds, boats]
}

#[test]
fn a_chest_boat_killed_with_its_table_undrawn_draws_it_and_with_no_drops_keeps_quiet() {
    let (mut game, _, id) = beside_a_chest_boat();
    sealed(&mut game, id);
    run(&mut game, "kill @e[type=oak_chest_boat]");
    assert!(lying(&game) > 0);

    let (mut game, _, id) = beside_a_chest_boat();
    sealed(&mut game, id);
    run(&mut game, "gamerule entity_drops false");
    run(&mut game, "kill @e[type=oak_chest_boat]");
    assert_eq!(lying(&game), 0);
}

#[test]
fn a_spectator_looks_into_the_chest_and_changes_nothing() {
    let (mut game, player, id) = beside_a_chest_boat();
    game.set_cargo_slot(id, 0, Slot::Stack(Stack::plain(Item::DIAMOND, 4)));
    run(&mut game, "gamemode spectator @a");
    use_it(&mut game, player, id);
    assert_eq!(game.players[&player].open_vehicle(), Some(id));
    assert_eq!(game.players[&player].riding(), None);
    click(&mut game, player, CHEST);
    assert_eq!((in_chest(&game, id), cursor(&game, player)), (4, 0));
}

#[test]
fn a_hopper_never_looks_into_a_boat_without_a_chest() {
    let (mut game, _, id) = beside_a_chest_boat();
    let [x, y, z] = boat(&game, id).position;
    run(&mut game, &format!("summon oak_boat {x} {y} {z}"));
    let cell = cell(&game, id);
    for _ in 0..20 {
        assert_eq!(game.cargo_at(cell), Some(id));
    }
}

#[test]
fn a_boat_broken_by_a_blow_leaves_the_world_and_its_rider_is_set_down() {
    let (mut game, player, id) = beside_a_chest_boat();
    use_it(&mut game, player, id);
    accept(&mut game, player);
    let other = join(&mut game, 2);
    accept(&mut game, other);
    advance(&mut game);
    game.take_out(player);
    run(&mut game, "gamemode creative @a");
    game.input(other, Input::Attack(id)).unwrap();
    assert!(game.boats().get(id).is_none());
    assert_eq!(game.players[&player].riding(), None);
    let removed = told(&mut game, player, |packet| match packet {
        Clientbound::RemoveEntities(gone) => Some(gone),
        _ => None,
    });
    assert_eq!(removed.len(), 1);
}
