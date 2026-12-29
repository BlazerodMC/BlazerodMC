//! `save-off` and `save-on`: what stays off the disk meanwhile, and that none of it is lost.

use super::*;

const AT: ChunkPos = ChunkPos { x: 3, z: 3 };

fn run(players: &mut Players, line: &str) {
    players.run_console(line, true);
}

/// Loads [`AT`] and writes `block` at its bottom.
fn set(players: &mut Players, block: Block) {
    hold(players, AT);
    let state = block.default_state();
    assert!(players.game.set_block(AT, BOTTOM, state).is_some());
    light_is_back(players);
}

/// Ticks until the ticket of the entry has expired, and the chunk is released.
fn release(players: &mut Players) {
    let deadline = patient();
    while players.game.has_chunk(AT) {
        waited(deadline);
        players.tick();
        players.receive();
    }
}

/// The block of [`AT`] on disk, once the writer has done what it was told.
fn on_disk(players: &Players, dir: &WorldDir) -> Option<Block> {
    players.saver.settle();
    stored(dir, AT)
}

fn border_center(dir: &WorldDir) -> Option<Tag> {
    let data = dir.load_saved_data(Some(OVERWORLD), "minecraft:world_border");
    let Some(Tag::Compound(data)) = data.unwrap() else {
        return None;
    };
    data.get("center_x").cloned()
}

/// Neither the autosave, the eager saves nor the unloading write, and what was unloaded is
/// read back from memory until `save-on`.
#[test]
fn chunks_changed_while_saving_is_off_stay_in_memory() {
    let (path, world, mut players, _requests) = flat("save-off-chunks", "");
    set(&mut players, Block::GLASS);
    players.save();
    assert!(players.saver.flush());
    let region = || std::fs::read(region_file(&world.dir)).unwrap();
    let before = region();

    run(&mut players, "save-off");
    set(&mut players, Block::STONE);
    players.tick();
    players.save();
    assert_eq!(on_disk(&players, &world.dir), Some(Block::GLASS));
    release(&mut players);
    assert_eq!(on_disk(&players, &world.dir), Some(Block::GLASS));
    assert_eq!(region(), before);
    hold(&mut players, AT);
    // What was there is what another block replaces.
    let other = Block::DIRT.default_state();
    let loaded = players.game.set_block(AT, BOTTOM, other).unwrap();
    assert_eq!(loaded.block(), Block::STONE);
    light_is_back(&mut players);
    release(&mut players);

    run(&mut players, "save-on");
    assert_eq!(on_disk(&players, &world.dir), Some(Block::DIRT));
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// `save-all` saves all the same, and saving stays off.
#[test]
fn save_all_writes_while_saving_is_off() {
    let (path, world, mut players, _requests) = flat("save-off-all", "");
    run(&mut players, "save-off");
    run(&mut players, "worldborder center 8.0 8.0");
    // One already unloaded, then one loaded.
    set(&mut players, Block::STONE);
    release(&mut players);
    assert_eq!(on_disk(&players, &world.dir), None);
    run(&mut players, "save-all");
    assert_eq!(on_disk(&players, &world.dir), Some(Block::STONE));
    set(&mut players, Block::DIRT);
    run(&mut players, "save-all flush");
    assert_eq!(stored(&world.dir, AT), Some(Block::DIRT));
    // The border too, which the autosave leaves out.
    assert_eq!(border_center(&world.dir), Some(Tag::Double(8.0)));
    set(&mut players, Block::SAND);
    release(&mut players);
    assert_eq!(on_disk(&players, &world.dir), Some(Block::DIRT));
    players.close();
    assert_eq!(stored(&world.dir, AT), Some(Block::SAND));
    std::fs::remove_dir_all(path).unwrap();
}

/// As vanilla: the autosave keeps writing the players and what belongs to no level, not the
/// entities nor the border; an entity which is unloaded is written.
#[test]
fn the_autosave_still_writes_the_players_and_the_server_data() {
    let (path, world, mut players, requests) = flat("save-off-rest", "");
    let (_sender, _queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    players.save();
    assert!(players.storage.flush());
    let center = border_center(&world.dir);
    assert!(center.is_some());
    run(&mut players, "save-off");
    run(&mut players, "worldborder center 8.0 8.0");
    run(&mut players, "gamerule random_tick_speed 8");
    // Out of the reach of the player, who holds the chunks around the spawn.
    let far = ChunkPos { x: 20, z: 3 };
    hold(&mut players, far);
    players.game.spawn_item([328.5, -60.0, 56.5], stone());
    for _ in 0..3 {
        players.receive();
    }
    players.save();
    assert!(players.storage.flush());
    assert!(players.entity_files.flush());
    assert!(saved(&world.dir, 1));
    let time = players.game.time();
    assert_eq!(world.dir.load_level().unwrap().unwrap().value.time, time);
    let rules = world.dir.load_saved_data(None, "minecraft:game_rules");
    assert!(rules.unwrap().is_some());
    assert_eq!(border_center(&world.dir), center);
    assert_eq!(items_filed(&world.dir, far), 0);

    let deadline = patient();
    while players.game.has_chunk(far) {
        waited(deadline);
        players.tick();
        players.receive();
    }
    assert!(players.entity_files.flush());
    assert_eq!(items_filed(&world.dir, far), 1);
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// `stopServer` turns saving back on: nothing is lost by a stop with it off.
#[test]
fn a_stop_with_saving_off_writes_everything() {
    let (path, world, mut players, _requests) = flat("save-off-stop", "");
    run(&mut players, "save-off");
    run(&mut players, "worldborder center 8.0 8.0");
    set(&mut players, Block::STONE);
    release(&mut players);
    let other = ChunkPos { x: 20, z: 3 };
    hold(&mut players, other);
    let state = Block::GLASS.default_state();
    assert!(players.game.set_block(other, BOTTOM, state).is_some());
    players.game.spawn_item([328.5, -60.0, 56.5], stone());
    players.close();
    assert_eq!(stored(&world.dir, AT), Some(Block::STONE));
    assert_eq!(stored(&world.dir, other), Some(Block::GLASS));
    assert_eq!(items_filed(&world.dir, other), 1);
    assert_eq!(border_center(&world.dir), Some(Tag::Double(8.0)));
    std::fs::remove_dir_all(path).unwrap();
}

/// `ChunkMap.tick` saves nothing eagerly after `save-off`.
#[test]
fn nothing_is_saved_eagerly_while_saving_is_off() {
    let (path, _world, mut players, _requests) = flat("save-off-eager", "");
    let handed = std::rc::Rc::new(std::cell::Cell::new(false));
    let look = |players: &mut Players| {
        let seen = handed.clone();
        players.at_the_hand_over = Some(Box::new(move |_| seen.set(true)));
    };
    run(&mut players, "save-off");
    set(&mut players, Block::STONE);
    look(&mut players);
    players.tick();
    assert!(!handed.get());
    // The chunk was due all along.
    run(&mut players, "save-on");
    players.tick();
    assert!(handed.get());
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// At the stop, what players changed and is still loaded is released with the rest of what
/// was built, before the terrain generated meanwhile.
#[test]
fn a_stop_writes_the_loaded_chunks_before_the_new_terrain() {
    let (path, world, mut players, _requests) = flat("save-off-stop-order", "");
    run(&mut players, "save-off");
    let new = ChunkPos { x: 40, z: 40 };
    let source = players.source.clone();
    let terrain = source.load(&mut source.regions(), new).unwrap();
    // The writer stays at the terrain until this is released.
    let (written, release, waited) = crate::storage::Written::by_hand();
    players
        .saver
        .save_together(vec![terrain], 1, Some(&written));
    set(&mut players, Block::STONE);
    let dir = world.dir.clone();
    players.before_the_light = Some(Box::new(move |_| {
        let _ = waited.recv_timeout(Duration::from_secs(30));
        assert_eq!(stored(&dir, AT), Some(Block::STONE));
        drop(release);
    }));
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}
