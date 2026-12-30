//! The maps of the chests of wrecks, from the click on the chest.

use blazerod_data::{Block, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::serverbound::PlayerActionKind as Kind;
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use super::container_tests::{AT, EAST, double, open, player, survival};
use super::tests::window;
use crate::container;
use crate::game::breaking::tests::{AT as DUG, dig, mine};
use crate::game::{Game, LocateJob, Wanted};
use crate::inventory::Slot;
use crate::loot::Chart;
use crate::map::PIXELS;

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
    let jobs = asked(&mut game);
    assert_eq!(jobs.len(), 2);
    let mut origins = [jobs[0].origin, jobs[1].origin];
    origins.sort_unstable();
    let mut halves = [AT, EAST];
    halves.sort_unstable();
    assert_eq!(origins, halves);
    found(&mut game, jobs[0].request);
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
    assert!(!game.is_hunt(request));
    game.chunks.want(pos, true);
    game.chunk_loaded(pos, Ok(chunk));
    assert_eq!(asked(&mut game).len(), 1);
}
