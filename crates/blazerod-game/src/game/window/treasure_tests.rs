//! The maps of the chests of wrecks, from the click on the chest.

use blazerod_data::{Block, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::PlayerActionKind as Kind;
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use super::container_tests::{AT, EAST, double, open, player, set as put, survival};
use super::tests::window;
use crate::collision::BlockView;
use crate::container;
use crate::game::breaking::tests::{AT as DUG, dig, mine};
use crate::game::{Game, Interaction, LocateJob, Wanted};
use crate::inventory::{Slot, Stack};
use crate::loot::Chart;
use crate::map::PIXELS;
use crate::world_change::UPDATE_ALL;

const TABLE: &str = "minecraft:chests/shipwreck_map";
/// Where the search of the tests ends.
const FOUND: [i32; 3] = [648, 90, -360];
const CHART: Chart = Chart {
    structures: &["minecraft:buried_treasure"],
    mark: 26,
    scale: 1,
    radius: 50,
};

fn give_table(game: &mut Game, at: [i32; 3]) {
    let kind = container::kind(Block::CHEST).unwrap();
    let mut entity = container::entity(kind, at);
    entity.insert("LootTable", Tag::String(TABLE.into()));
    entity.insert("LootTableSeed", Tag::Long(5));
    game.chunks.keep_block_entity(at, entity);
}

fn chest() -> (Game, i32) {
    let (mut game, id) = survival(Block::CHEST, &[]);
    give_table(&mut game, AT);
    (game, id)
}

/// The searches asked for, which are all of maps.
fn asked(game: &mut Game) -> Vec<LocateJob> {
    let jobs = game.take_locate_jobs();
    for job in &jobs {
        assert!(matches!(job.wanted, Wanted::Chart(CHART)), "{job:?}");
    }
    jobs
}

fn found(game: &mut Game, request: u64) {
    let colors = Box::new([7; PIXELS]);
    game.charted(request, Some((FOUND, colors)));
}

fn items(game: &mut Game, at: [i32; 3]) -> Vec<(Item, i32)> {
    let slots = game.chunks.container(at).unwrap().iter();
    let mut items: Vec<_> = slots
        .filter_map(|slot| match slot {
            Slot::Stack(stack) => Some((stack.kind.item, stack.count)),
            _ => None,
        })
        .collect();
    items.sort_by_key(|&(item, count)| (item.id(), count));
    items
}

/// The components of the map of the chest at `at`.
fn map_in(game: &mut Game, at: [i32; 3]) -> Option<Compound> {
    let slots = game.chunks.container(at).unwrap().iter();
    let map = slots.filter_map(|slot| match slot {
        Slot::Stack(stack) if stack.kind.item == Item::BURIED_TREASURE_MAP => Some(stack),
        _ => None,
    });
    let map = map.map(|stack| match stack.kind.raw.get("components") {
        Some(Tag::Compound(components)) => components.clone(),
        other => panic!("{other:?}"),
    });
    map.into_iter().next()
}

fn entry_keeps_table(game: &Game, at: [i32; 3]) -> bool {
    game.chunks
        .block_entity(at)
        .unwrap()
        .get("LootTable")
        .is_some()
}

#[test]
fn the_chest_opens_once_its_map_is_found() {
    let (mut game, id) = chest();
    open(&mut game, id, AT);
    let jobs = asked(&mut game);
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].origin, AT);
    let request = jobs[0].request;
    assert!(game.is_hunt(request) && !game.is_hunt(request + 1));
    assert_eq!(window(&game, id), 0);
    assert!(entry_keeps_table(&game, AT));
    // Clicked again before the answer: no second search, still shut.
    open(&mut game, id, AT);
    assert_eq!(asked(&mut game).len(), 0);
    assert_eq!(window(&game, id), 0);
    // The answer of another search changes nothing.
    found(&mut game, request + 1);
    open(&mut game, id, AT);
    assert_eq!(window(&game, id), 0);

    found(&mut game, request);
    assert!(!game.is_hunt(request));
    open(&mut game, id, AT);
    assert_ne!(window(&game, id), 0);
    assert!(!entry_keeps_table(&game, AT));
    let map = map_in(&mut game, AT).expect("no map");
    assert_eq!(map.get("minecraft:map_id"), Some(&Tag::Int(0)));
    let Some(Tag::Compound(marks)) = map.get("minecraft:map_decorations") else {
        panic!("{map:?}");
    };
    let Some(Tag::Compound(mark)) = marks.get("+") else {
        panic!("{marks:?}");
    };
    assert_eq!(
        mark.get("type"),
        Some(&Tag::String("minecraft:red_x".into()))
    );
    assert_eq!(mark.get("x"), Some(&Tag::Double(648.0)));
    assert_eq!(mark.get("z"), Some(&Tag::Double(-360.0)));
    assert_eq!(mark.get("rotation"), Some(&Tag::Float(180.0)));
    // The map is centred on the grid of its scale, shows the preview and marks far beyond.
    let data = game.maps.data(0).expect("no data");
    assert_eq!((data.center, data.scale), ([576, -448], 1));
    assert!(data.tracking_position && data.unlimited_tracking && !data.locked);
    assert!(data.colors.iter().all(|&color| color == 7));
    // Nothing is left to search.
    open(&mut game, id, AT);
    assert_eq!(asked(&mut game).len(), 0);
    // A chest put there again has a search of its own.
    give_table(&mut game, AT);
    open(&mut game, id, AT);
    assert_eq!(asked(&mut game).len(), 1);
}

#[test]
fn each_half_of_a_double_chest_has_its_own_search() {
    let (mut game, id) = double(&[]);
    give_table(&mut game, AT);
    give_table(&mut game, EAST);
    open(&mut game, id, AT);
    // One after the other, and the chest stays shut until both are over.
    let mut jobs = asked(&mut game);
    assert_eq!(jobs.len(), 1);
    found(&mut game, jobs[0].request);
    jobs.extend(asked(&mut game));
    assert_eq!(jobs.len(), 2);
    let mut origins = [jobs[0].origin, jobs[1].origin];
    origins.sort_unstable();
    let mut halves = [AT, EAST];
    halves.sort_unstable();
    assert_eq!(origins, halves);
    open(&mut game, id, AT);
    assert_eq!(window(&game, id), 0);
    assert!(entry_keeps_table(&game, AT));
    found(&mut game, jobs[1].request);
    open(&mut game, id, AT);
    assert_ne!(window(&game, id), 0);
    let mut ids = [AT, EAST].map(|at| {
        let map = map_in(&mut game, at).unwrap();
        map.get("minecraft:map_id").and_then(Tag::as_int)
    });
    ids.sort_unstable();
    assert_eq!(ids, [Some(0), Some(1)]);
}

/// The chest is filled like any other, but for the map.
#[test]
fn without_a_structure_the_chest_opens_without_a_map() {
    let (mut with, id) = chest();
    open(&mut with, id, AT);
    let request = asked(&mut with)[0].request;
    found(&mut with, request);
    open(&mut with, id, AT);

    let (mut without, id) = chest();
    open(&mut without, id, AT);
    let request = asked(&mut without)[0].request;
    without.charted(request, None);
    open(&mut without, id, AT);
    assert_ne!(window(&without, id), 0);
    assert_eq!(map_in(&mut without, AT), None);
    let mut others = items(&mut with, AT);
    others.retain(|&(item, _)| item != Item::BURIED_TREASURE_MAP);
    let total = |items: &[(Item, i32)]| items.iter().map(|&(_, count)| count).sum::<i32>();
    assert!(total(&others) > 0);
    assert_eq!(total(&items(&mut without, AT)), total(&others));
}

#[test]
fn a_spectator_asks_for_nothing() {
    let (mut game, id) = player(GameType::Spectator, Block::CHEST, &[]);
    give_table(&mut game, AT);
    open(&mut game, id, AT);
    assert_eq!(asked(&mut game).len(), 0);
}

#[test]
fn a_chest_broken_before_the_answer_drops_its_things_without_a_map() {
    let (mut game, miner, watcher) = mine(GameType::Survival, Block::CHEST);
    let at = [DUG.x, DUG.y, DUG.z];
    give_table(&mut game, at);
    // Too far to pick up what comes out without a delay.
    for (id, away) in [(miner, 2.0), (watcher, 8.0)] {
        game.players.get_mut(&id).unwrap().player.position[0] -= away;
    }
    dig(&mut game, miner, Kind::StartDestroyBlock, DUG, 1);
    dig(&mut game, miner, Kind::StopDestroyBlock, DUG, 2);
    for _ in 0..400 {
        if game.state_at(DUG).block() != Block::CHEST {
            break;
        }
        game.tick();
    }
    assert_eq!(game.state_at(DUG).block(), Block::AIR);
    let dropped: Vec<_> = game
        .items()
        .iter()
        .map(|item| item.stack.kind.item)
        .collect();
    assert!(dropped.len() > 1, "{dropped:?}");
    assert!(!dropped.contains(&Item::BURIED_TREASURE_MAP));
    assert!(game.maps.data(0).is_none());
}

/// The search starts when the chunk arrives, so that the first click opens the chest.
#[test]
fn a_chunk_which_arrives_has_its_searches_made_and_forgets_them_when_released() {
    let (mut game, _) = chest();
    let pos = ChunkPos {
        x: AT[0] >> 4,
        z: AT[2] >> 4,
    };
    let chunk = game.chunks.get(pos).unwrap().clone();
    game.chunk_loaded(pos, Ok(chunk.clone()));
    let jobs = asked(&mut game);
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].origin, AT);
    let request = jobs[0].request;
    // Another arrival of the same chunk asks nothing new.
    game.chunk_loaded(pos, Ok(chunk.clone()));
    assert_eq!(asked(&mut game).len(), 0);
    // Releasing another chunk keeps the search, releasing this one forgets it.
    let other = ChunkPos {
        x: pos.x + 1,
        z: pos.z,
    };
    game.chunks.want(other, false);
    game.take_chunk_requests();
    assert!(game.is_hunt(request));
    game.chunks.want(pos, false);
    game.take_chunk_requests();
    game.chunks.want(pos, true);
    game.chunk_loaded(pos, Ok(chunk));
    // The search of the chest which left is still being made: the next waits for it.
    assert_eq!(asked(&mut game).len(), 0);
    found(&mut game, request);
    let again = asked(&mut game);
    assert_eq!(again.len(), 1);
    assert_ne!(again[0].request, request);
}

#[test]
fn a_chunk_which_comes_and_goes_piles_up_no_search() {
    let (mut game, _) = chest();
    let pos = ChunkPos {
        x: AT[0] >> 4,
        z: AT[2] >> 4,
    };
    let chunk = game.chunks.get(pos).unwrap().clone();
    let mut jobs = Vec::new();
    for _ in 0..100 {
        game.chunk_loaded(pos, Ok(chunk.clone()));
        jobs.extend(asked(&mut game));
        game.chunks.want(pos, false);
        game.take_chunk_requests();
        game.chunks.want(pos, true);
    }
    assert_eq!(jobs.len(), 1);
    // Its chest is gone when the answer comes: nothing is left to search.
    game.chunks.want(pos, false);
    game.take_chunk_requests();
    found(&mut game, jobs[0].request);
    assert_eq!(asked(&mut game).len(), 0);
}

#[test]
fn the_chests_which_wait_are_lined_up_once_and_the_gone_ones_skipped() {
    let (mut game, _, places) = chests(3);
    let pos = ChunkPos { x: 0, z: 0 };
    let chunk = game.chunks.get(pos).unwrap().clone();
    game.chunk_loaded(pos, Ok(chunk.clone()));
    let first = asked(&mut game).remove(0);
    // Another arrival of the chunk lines nothing up again.
    game.chunk_loaded(pos, Ok(chunk.clone()));
    assert_eq!(game.hunts.queue.len(), 2);
    // Gone and back while the others wait: they wait once.
    game.chunks.want(pos, false);
    game.take_chunk_requests();
    game.chunks.want(pos, true);
    game.chunk_loaded(pos, Ok(chunk));
    assert_eq!(game.hunts.queue.len(), 3);
    // An answer to nothing asked changes nothing.
    found(&mut game, first.request + 100);
    assert_eq!(asked(&mut game).len(), 0);
    // The next in line is broken before its turn: the one after is searched.
    let next = game.hunts.queue[0];
    put(&mut game, next, Block::AIR.default_state());
    found(&mut game, first.request);
    let second = asked(&mut game);
    assert_eq!(second.len(), 1);
    assert!(places.contains(&second[0].origin) && second[0].origin != next);
    assert!(!game.hunts.known(next));
}

/// A chunk with a chest of a map in each of the first `count` places of its floor.
fn chests(count: i32) -> (Game, i32, Vec<[i32; 3]>) {
    let (mut game, id) = survival(Block::CHEST, &[]);
    let places: Vec<_> = (0..count)
        .map(|n| [n % 16, AT[1] + 1 + n / 16, 0])
        .collect();
    for &at in &places {
        put(&mut game, at, Block::CHEST.default_state());
        give_table(&mut game, at);
    }
    (game, id, places)
}

#[test]
fn one_search_is_made_at_a_time_and_those_which_wait_are_bounded() {
    let (mut game, _, places) = chests(80);
    let pos = ChunkPos { x: 0, z: 0 };
    let chunk = game.chunks.get(pos).unwrap().clone();
    game.chunk_loaded(pos, Ok(chunk));
    let mut origins = Vec::new();
    loop {
        let jobs = asked(&mut game);
        let [job] = jobs.as_slice() else {
            assert!(jobs.is_empty(), "{}", jobs.len());
            break;
        };
        origins.push(job.origin);
        found(&mut game, job.request);
    }
    // Those which found room in line and no more, each once.
    assert_eq!(origins.len(), 64);
    origins.sort_unstable();
    origins.dedup();
    assert_eq!(origins.len(), 64);
    assert!(origins.iter().all(|at| places.contains(at)));
}

#[test]
fn a_clicked_chest_is_searched_before_those_which_wait() {
    let (mut game, _, places) = chests(70);
    let pos = ChunkPos { x: 0, z: 0 };
    let chunk = game.chunks.get(pos).unwrap().clone();
    game.chunk_loaded(pos, Ok(chunk));
    let first = asked(&mut game).remove(0);
    let lined: Vec<[i32; 3]> = game.hunts.queue.iter().copied().collect();
    assert_eq!(lined.len(), 63);
    // Two which found no room: the second takes the place of the last in line.
    let outside: Vec<[i32; 3]> = places
        .iter()
        .copied()
        .filter(|at| *at != first.origin && !lined.contains(at))
        .collect();
    assert!(game.hunt(outside[0], true));
    assert_eq!(game.hunts.queue.len(), 64);
    assert!(game.hunts.known(lined[62]));
    assert!(game.hunt(outside[1], true));
    assert_eq!(game.hunts.queue.len(), 64);
    assert!(!game.hunts.known(lined[62]));
    // One which waits goes first, and is there once.
    assert!(game.hunt(lined[40], true));
    assert_eq!(game.hunts.queue.len(), 64);
    let ahead = [game.hunts.queue[0], game.hunts.queue[1]];
    assert_eq!(ahead, [lined[40], outside[1]]);
    let places = game.hunts.queue.iter().filter(|at| **at == lined[40]);
    assert_eq!(places.count(), 1);
    found(&mut game, first.request);
    assert_eq!(asked(&mut game)[0].origin, lined[40]);
    // The one being made is awaited and not asked again.
    assert!(game.hunt(lined[40], true));
    assert_eq!(asked(&mut game).len(), 0);
}

#[test]
fn what_looks_into_a_chest_does_not_get_ahead_of_who_clicked() {
    let (mut game, id, places) = chests(8);
    let pos = ChunkPos { x: 0, z: 0 };
    let chunk = game.chunks.get(pos).unwrap().clone();
    game.chunk_loaded(pos, Ok(chunk));
    let first = asked(&mut game).remove(0);
    let clicked = places[3];
    assert_ne!(clicked, first.origin);
    open(&mut game, id, clicked);
    // Hoppers under two which wait, one of them behind the clicked one and one ahead.
    for at in [places[1], places[4]] {
        let [x, y, z] = at;
        set(&mut game, [x, y - 1, z], Block::HOPPER, &[]);
    }
    for _ in 0..12 {
        game.tick();
    }
    // The clicked one first, and the others where they were.
    let line = [3, 1, 2, 4, 5, 6, 7].map(|n: usize| places[n]);
    assert_eq!(game.hunts.queue, line);
    found(&mut game, first.request);
    assert_eq!(asked(&mut game)[0].origin, clicked);
}

/// What only looks into a chest takes no room from those which are lined up.
#[test]
fn what_looks_into_a_chest_waits_for_room() {
    let (mut game, _, places) = chests(70);
    let pos = ChunkPos { x: 0, z: 0 };
    let chunk = game.chunks.get(pos).unwrap().clone();
    game.chunk_loaded(pos, Ok(chunk));
    let first = asked(&mut game).remove(0);
    let lined: Vec<[i32; 3]> = game.hunts.queue.iter().copied().collect();
    let mut outside = places
        .iter()
        .copied()
        .filter(|at| *at != first.origin && !lined.contains(at));
    let [one, other] = [outside.next().unwrap(), outside.next().unwrap()];
    // The one being made has left room for one.
    assert!(game.hunt(one, false));
    assert_eq!(game.hunts.queue.back(), Some(&one));
    assert!(game.hunt(other, false));
    assert_eq!(game.hunts.queue.len(), 64);
    assert!(!game.hunts.known(other));
    assert!(lined.iter().all(|&at| game.hunts.known(at)));
}

/// A chest drawn without its search leaves no place behind in the line.
#[test]
fn a_chest_which_is_drawn_leaves_the_line() {
    let (mut game, _, places) = chests(8);
    let pos = ChunkPos { x: 0, z: 0 };
    let chunk = game.chunks.get(pos).unwrap().clone();
    game.chunk_loaded(pos, Ok(chunk));
    let [x, y, z] = places[3];
    game.hunted(BlockPos { x, y, z });
    assert_eq!(game.hunts.queue.len(), 6);
    assert!(!game.hunts.queue.contains(&places[3]));
}

/// A block `dy` above and `dx` east of the chest.
fn by(dx: i32, dy: i32) -> [i32; 3] {
    [AT[0] + dx, AT[1] + dy, AT[2]]
}

fn set(game: &mut Game, at: [i32; 3], block: Block, properties: &[(&str, &str)]) {
    let mut state = block.default_state();
    for (name, value) in properties {
        state = state.with_property(name, value).expect("property");
    }
    game.chunks.change_block(at, state, UPDATE_ALL);
}

fn put_stone(game: &mut Game, at: [i32; 3]) {
    let mut slots = game.chunks.container(at).unwrap().to_vec();
    slots[0] = Slot::Stack(Stack::plain(Item::STONE, 2));
    game.chunks.set_container(at, &slots);
}

#[test]
fn a_hopper_waits_for_the_map_of_the_chest_above() {
    let (mut game, _) = chest();
    set(&mut game, by(0, -1), Block::HOPPER, &[]);
    // In its bowl, under the chest: taken only if there were no container.
    let [x, y, z] = by(0, -1).map(f64::from);
    let item = game.new_item([x + 0.5, y + 0.75, z + 0.5], Stack::plain(Item::DIRT, 1));
    game.add_item(item);
    for _ in 0..12 {
        game.tick();
    }
    assert!(entry_keeps_table(&game, AT));
    assert_eq!(items(&mut game, by(0, -1)), []);
    let jobs = asked(&mut game);
    assert_eq!(jobs.len(), 1);
    found(&mut game, jobs[0].request);
    game.tick();
    assert!(!entry_keeps_table(&game, AT));
    assert!(!items(&mut game, by(0, -1)).is_empty());
    let kept = map_in(&mut game, AT).is_some() || map_in(&mut game, by(0, -1)).is_some();
    assert!(kept, "the map is lost");
}

#[test]
fn a_hopper_keeps_what_it_would_push_into_a_chest_which_waits() {
    let (mut game, _) = chest();
    set(&mut game, by(-1, 0), Block::HOPPER, &[("facing", "east")]);
    put_stone(&mut game, by(-1, 0));
    for _ in 0..12 {
        game.tick();
    }
    assert!(entry_keeps_table(&game, AT));
    assert_eq!(items(&mut game, by(-1, 0)), [(Item::STONE, 2)]);
}

#[test]
fn a_dropper_keeps_its_item_while_the_chest_it_faces_waits() {
    let (mut game, _) = chest();
    set(&mut game, by(-1, 0), Block::DROPPER, &[("facing", "east")]);
    put_stone(&mut game, by(-1, 0));
    game.tick_dropper(by(-1, 0));
    assert!(entry_keeps_table(&game, AT));
    assert_eq!(items(&mut game, by(-1, 0)), [(Item::STONE, 2)]);
    assert_eq!(game.items().iter().count(), 0);
    let jobs = asked(&mut game);
    found(&mut game, jobs[0].request);
    game.tick_dropper(by(-1, 0));
    assert_eq!(items(&mut game, by(-1, 0)), [(Item::STONE, 1)]);
    assert!(map_in(&mut game, AT).is_some());
}

#[test]
fn a_dropper_waits_for_the_other_half_of_a_double_chest() {
    let (mut game, _) = survival(Block::STONE, &[]);
    let other = [AT[0], AT[1], AT[2] + 1];
    set(
        &mut game,
        AT,
        Block::CHEST,
        &[("facing", "west"), ("type", "right")],
    );
    set(
        &mut game,
        other,
        Block::CHEST,
        &[("facing", "west"), ("type", "left")],
    );
    give_table(&mut game, other);
    set(&mut game, by(-1, 0), Block::DROPPER, &[("facing", "east")]);
    put_stone(&mut game, by(-1, 0));
    game.tick_dropper(by(-1, 0));
    assert_eq!(items(&mut game, by(-1, 0)), [(Item::STONE, 2)]);
    assert_eq!(items(&mut game, AT), []);
    assert_eq!(game.items().iter().count(), 0);
}

#[test]
fn a_dropper_whose_own_map_is_awaited_does_nothing() {
    let (mut game, _) = survival(Block::STONE, &[]);
    set(&mut game, AT, Block::DROPPER, &[("facing", "east")]);
    let mut entity = container::entity(container::kind(Block::DROPPER).unwrap(), AT);
    entity.insert("LootTable", Tag::String(TABLE.into()));
    game.chunks.keep_block_entity(AT, entity);
    game.tick_dropper(AT);
    assert!(entry_keeps_table(&game, AT));
    assert_eq!(asked(&mut game).len(), 1);
}

#[test]
fn a_comparator_draws_the_loot_it_reads_once_the_map_is_found() {
    let (mut game, _) = chest();
    set(&mut game, by(-1, -1), Block::STONE, &[]);
    set(
        &mut game,
        by(-1, 0),
        Block::COMPARATOR,
        &[("facing", "east")],
    );
    // As a change of the chest does.
    game.chunks.output_changed(AT, Block::CHEST);
    for _ in 0..6 {
        game.tick();
    }
    assert!(entry_keeps_table(&game, AT));
    let jobs = asked(&mut game);
    assert_eq!(jobs.len(), 1);
    found(&mut game, jobs[0].request);
    for _ in 0..6 {
        game.tick();
    }
    assert!(!entry_keeps_table(&game, AT));
    assert!(map_in(&mut game, AT).is_some());
    let [x, y, z] = by(-1, 0);
    let state = game.chunks.block_state(x, y, z).unwrap();
    assert_eq!(state.get(blazerod_data::properties::POWERED), Some(true));
}

/// Blown before its map is found, it drops the rest once, and the answer brings nothing.
#[test]
fn a_chest_blown_before_the_answer_drops_its_things_once() {
    let (mut game, id) = chest();
    open(&mut game, id, AT);
    let request = asked(&mut game)[0].request;
    game.players.get_mut(&id).unwrap().player.position[0] -= 12.0;
    let [x, y, z] = AT.map(f64::from);
    game.explode([x + 1.5, y + 0.5, z + 0.5], 4.0, Interaction::Tnt);
    let dropped = |game: &Game| {
        let items = game.items();
        items
            .iter()
            .map(|one| (one.stack.kind.item, one.stack.count))
            .collect::<Vec<_>>()
    };
    let before = dropped(&game);
    assert!(before.len() > 1, "{before:?}");
    found(&mut game, request);
    game.tick();
    let total = |of: &[(Item, i32)]| of.iter().map(|one| one.1).sum::<i32>();
    assert_eq!(total(&dropped(&game)), total(&before));
    assert!(before.iter().all(|one| one.0 != Item::BURIED_TREASURE_MAP));
    assert!(game.maps.data(0).is_none());
}
