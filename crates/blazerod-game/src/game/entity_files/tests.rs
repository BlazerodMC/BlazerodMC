use crate::item_entity::ItemEntity;
use blazerod_data::Item;
use blazerod_nbt::Tag;

use super::*;
use crate::bolt::Bolt;
use crate::game::tests::{advance, game, join};
use crate::inventory::Stack;

const HERE: ChunkPos = ChunkPos { x: 0, z: 0 };
/// Never asked for.
const AWAY: ChunkPos = ChunkPos { x: 500, z: 0 };

fn stone(count: i32) -> Stack {
    let stone = Item::from_name("minecraft:stone").unwrap();
    let mut raw = Compound::new();
    raw.insert("id", Tag::String("minecraft:stone".into()));
    Stack::new(stone, count, raw)
}

/// A world whose chunks around spawn have been asked for and found without entities.
fn read_game() -> Game {
    let mut game = game();
    join(&mut game, 1);
    advance(&mut game);
    for job in game.take_entity_jobs() {
        let EntityJob::Read { pos, request } = job else {
            panic!("{job:?}");
        };
        game.entities_read(pos, request, Vec::new());
    }
    game
}

/// The writes queued: chunk, entities, whether whole.
fn writes(game: &mut Game) -> Vec<(ChunkPos, Vec<Compound>, bool)> {
    let jobs = game.take_entity_jobs().into_iter();
    jobs.filter_map(|job| match job {
        EntityJob::Write {
            pos,
            entities,
            whole,
        } => Some((pos, entities, whole)),
        EntityJob::Read { .. } => None,
    })
    .collect()
}

/// Asks for `pos` again and answers with `entities`.
fn read_again(game: &mut Game, pos: ChunkPos, entities: Vec<Compound>) {
    game.follow_entities(&[(pos, true)]);
    let jobs = game.take_entity_jobs();
    let [EntityJob::Read { request, .. }] = jobs[..] else {
        panic!("{jobs:?}");
    };
    game.entities_read(pos, request, entities);
}

fn wolf() -> Compound {
    let mut wolf = Compound::new();
    wolf.insert("id", Tag::String("minecraft:wolf".into()));
    wolf
}

#[test]
fn a_released_chunk_takes_its_items_and_gives_them_back() {
    let mut game = read_game();
    let id = game.spawn_item([0.5, -60.0, 0.5], stone(5));
    let item = game.entities.store.get_mut::<ItemEntity>(id).unwrap();
    (item.age, item.pickup_delay, item.thrower) = (1234, 7, Some(42));
    let before = item.save();
    game.follow_entities(&[(HERE, false)]);
    let written = writes(&mut game);
    assert_eq!(written, [(HERE, vec![before.clone()], true)]);
    assert!(game.items().is_empty());
    read_again(&mut game, HERE, vec![before.clone()]);
    let item = game.items().iter().next().unwrap();
    assert_eq!(item.save(), before);
    assert_ne!(item.id, id);
}

#[test]
fn an_autosave_keeps_the_items_and_the_entities_we_do_not_handle() {
    let mut game = read_game();
    game.follow_entities(&[(HERE, false)]);
    writes(&mut game);
    read_again(&mut game, HERE, vec![wolf()]);
    game.spawn_item([0.5, -60.0, 0.5], stone(1));
    for _ in 0..2 {
        game.save_entities();
        let written = writes(&mut game);
        let [(HERE, entities, true)] = &written[..] else {
            panic!("{written:?}");
        };
        assert_eq!((entities.len(), &entities[1]), (2, &wolf()));
        assert_eq!(game.items().len(), 1);
    }
}

#[test]
fn an_emptied_chunk_is_written_once_empty() {
    let mut game = read_game();
    let id = game.spawn_item([0.5, -60.0, 0.5], stone(1));
    game.save_entities();
    writes(&mut game);
    game.remove_entities(&[id]);
    game.save_entities();
    assert_eq!(writes(&mut game), [(HERE, Vec::new(), true)]);
    game.save_entities();
    assert!(writes(&mut game).is_empty());
}

#[test]
fn items_in_a_chunk_not_read_join_its_file() {
    let mut game = read_game();
    // Never asked for: handed over at the next save.
    game.spawn_item([8000.5, -60.0, 0.5], stone(2));
    game.save_entities();
    let written = writes(&mut game);
    assert!(matches!(&written[..], [(AWAY, list, false)] if list.len() == 1));
    assert!(game.items().is_empty());

    // Being read: the save waits for the answer, the release does not.
    game.follow_entities(&[(AWAY, true)]);
    game.spawn_item([8000.5, -60.0, 0.5], stone(2));
    game.save_entities();
    assert!(writes(&mut game).is_empty());
    assert_eq!(game.items().len(), 1);
    game.follow_entities(&[(AWAY, false)]);
    let written = writes(&mut game);
    assert!(matches!(&written[..], [(AWAY, list, false)] if list.len() == 1));
}

#[test]
fn a_uuid_already_there_and_a_late_answer_are_ignored() {
    let mut game = read_game();
    let id = game.spawn_item([0.5, -60.0, 0.5], stone(1));
    let copy = game.items().get(id).unwrap().save();
    game.follow_entities(&[(AWAY, true)]);
    let jobs = game.take_entity_jobs();
    let [EntityJob::Read { request, .. }] = jobs[..] else {
        panic!("{jobs:?}");
    };
    game.follow_entities(&[(AWAY, false)]);
    game.entities_read(AWAY, request, vec![wolf()]);
    read_again(&mut game, AWAY, vec![copy]);
    assert_eq!(game.items().len(), 1);
}

#[test]
fn the_stop_writes_everything() {
    let mut game = read_game();
    game.spawn_item([0.5, -60.0, 0.5], stone(1));
    game.spawn_item([8000.5, -60.0, 0.5], stone(2));
    game.release_entities();
    let written = writes(&mut game);
    let chunks: Vec<_> = written.iter().map(|w| (w.0, w.1.len(), w.2)).collect();
    assert_eq!(chunks, [(HERE, 1, true), (AWAY, 1, false)]);
    assert!(game.items().is_empty());
}

#[test]
fn what_a_leaving_cursor_held_is_written_at_the_stop() {
    let mut game = read_game();
    let id = game.ids()[0];
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.inventory_mut().cursor = Some(stone(7));
    game.leave(id).unwrap();
    game.release_entities();
    let written = writes(&mut game);
    let [(HERE, entities, true)] = &written[..] else {
        panic!("{written:?}");
    };
    let Some(Tag::Compound(item)) = entities[0].get("Item") else {
        panic!("{entities:?}");
    };
    assert_eq!(item.get("count"), Some(&Tag::Int(7)));
}

/// The tickets may release a chunk and ask for it again between two calls: its entities are
/// written before it is read again, whether it had been read or not.
#[test]
fn a_chunk_released_and_asked_in_one_batch_is_written_then_read() {
    let mut game = read_game();
    game.spawn_item([0.5, -60.0, 0.5], stone(1));
    for whole in [true, false] {
        game.follow_entities(&[(HERE, false), (HERE, true)]);
        let jobs = game.take_entity_jobs();
        let [
            EntityJob::Write {
                entities,
                whole: written,
                ..
            },
            EntityJob::Read { .. },
        ] = &jobs[..]
        else {
            panic!("{jobs:?}");
        };
        assert_eq!((entities.len(), *written), (1, whole));
        assert!(game.items().is_empty());
        // Never answered: the next round finds it being read.
        game.spawn_item([0.5, -60.0, 0.5], stone(1));
    }
}

/// `storeChunkSections`: section by section, those below zero last, each by arrival.
#[test]
fn a_chunk_is_written_section_by_section_then_by_arrival() {
    let mut game = read_game();
    let dirt = Item::from_name("minecraft:dirt").unwrap();
    let ids: Vec<i32> = (0..6)
        .map(|n| {
            // Two kinds in turn, which a section keeps apart.
            let mut stack = stone(1);
            if n % 2 == 1 {
                stack = Stack::new(dirt, 1, Compound::new());
            }
            let y = if n == 3 { 5.0 } else { -60.0 };
            game.spawn_item([0.5, y, 0.5], stack)
        })
        .collect();
    let saved = |n: usize| game.items().get(ids[n]).unwrap().save();
    let expected: Vec<Compound> = [3, 0, 1, 2, 4, 5].into_iter().map(saved).collect();
    game.save_entities();
    assert_eq!(writes(&mut game), [(HERE, expected, true)]);
}

/// Vanilla's type is `noSave`: one in a file strikes, and none is ever written.
#[test]
fn a_lightning_bolt_is_read_but_never_written() {
    let mut game = read_game();
    game.follow_entities(&[(HERE, false)]);
    writes(&mut game);
    let mut bolt = Compound::new();
    bolt.insert("id", Tag::String("minecraft:lightning_bolt".into()));
    let at = [0.5, -60.0, 0.5].map(Tag::Double).to_vec();
    bolt.insert("Pos", Tag::List(at));
    read_again(&mut game, HERE, vec![bolt]);
    let bolts = |game: &Game| game.entities.store.of::<Bolt>().len();
    assert_eq!(bolts(&game), 1);
    game.save_entities();
    for (_, entities, _) in writes(&mut game) {
        assert_eq!(entities, []);
    }
    game.release_entities();
    for (_, entities, _) in writes(&mut game) {
        assert_eq!(entities, []);
    }
    assert_eq!(bolts(&game), 0);
}

/// Vanilla takes the scores of what is destroyed, not of what leaves with its chunk.
#[test]
fn a_released_chunk_keeps_the_scores_of_its_entities() {
    let mut game = read_game();
    let id = game.spawn_item([0.5, -60.0, 0.5], stone(1));
    let uuid = game.entities.store.get_mut::<ItemEntity>(id).unwrap().uuid;
    let holder = blazerod_world::save::hyphenated(uuid);
    game.run_console("scoreboard objectives add a dummy", false);
    game.set_score(&holder, "a", 4);
    game.follow_entities(&[(HERE, false)]);
    assert!(game.items().is_empty(), "the chunk has left");
    let score = game.run_console(&format!("scoreboard players get {holder} a"), false);
    assert_eq!(score.result, Some(4), "{:?}", score.lines);
}
