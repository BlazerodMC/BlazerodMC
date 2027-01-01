//! Coming back in the Nether, and what opening it the server's way leaves to who asks.

use blazerod_world::ChunkPos;

use super::*;

/// The Nether opened the server's way is searched by `/locate` in what it saved, and holds
/// what it is given after `save-off`.
#[test]
fn a_nether_opened_by_who_asks_is_searched_in_its_files_and_holds_after_save_off() {
    use blazerod_game::game::{Answer, LocateJob, Wanted};

    // The overworld the player enters is flat: real terrain, slow to make in a debug build,
    // is for the search of the nether alone.
    let (dir, world, mut players, requests) = flat("locate-saved", "");
    offering(&mut players);
    let settings = "level-type=minecraft:normal\nexperimental-noise-terrain=true\nlevel-seed=1";
    let properties = format!("view-distance=2\n{settings}");
    let config = Config::load(&mut Properties::parse(&properties).unwrap()).unwrap();
    let noise_dir = test_dir("locate-saved-noise");
    let noise = world::open(&config, &noise_dir).unwrap().unwrap();
    players.locator =
        super::super::locator(&noise, &players.source, &players.nether_files).unwrap();
    let (_sender, mut queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    let fortress = |players: &Players, request| {
        players.locator.ask(LocateJob {
            request,
            dimension: NETHER,
            origin: [0, 70, 0],
            asked: "minecraft:fortress".to_owned(),
            wanted: Wanted::Structures(vec!["minecraft:fortress"]),
        });
        let deadline = patient();
        loop {
            if let Some((_, answer)) = players.locator.found().next() {
                let Ok(Answer::Place(Some(([x, _, z], _)))) = answer else {
                    panic!("{answer:?}");
                };
                return ChunkPos {
                    x: x >> 4,
                    z: z >> 4,
                };
            }
            waited(deadline);
        }
    };
    let by_terrain = fortress(&players, 1);

    // Land saved there, where the terrain would have one, which has none.
    let mut saved = blazerod_nbt::Compound::new();
    saved.insert("status", Tag::String("minecraft:full".into()));
    let mut structures = blazerod_nbt::Compound::new();
    structures.insert("starts", Tag::Compound(blazerod_nbt::Compound::new()));
    saved.insert("structures", Tag::Compound(structures));
    let mut nbt = Vec::new();
    blazerod_nbt::write_named(&saved, &mut nbt);
    let folder = world.dir.dimension_dir(NETHER).unwrap().join("region");
    std::fs::create_dir_all(&folder).unwrap();
    let mut regions = RegionStorage::new(&folder, Compression::Deflate, false);
    regions.write(by_terrain, &nbt).unwrap();
    regions.close().unwrap();

    players.run_console("save-off", true);
    players.run_console(GO, true);
    run_until(&mut players, &mut queue, |players, chunks| {
        players.dimensions.len() == 1 && chunks > 0
    });
    assert!(players.dimensions[0].saver().is_held());
    assert_ne!(fortress(&players, 2), by_terrain);
    players.close();
    std::fs::remove_dir_all(noise_dir).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}

/// With the world's spawn in the nether, a player who was never there appears in it, on its
/// ground.
#[test]
fn a_new_player_appears_at_a_world_spawn_of_the_nether() {
    let (dir, _world, mut players, requests) = flat("nether-new-player", "");
    offering(&mut players);
    let (_first, mut first) = connect(&mut players, &requests, 1);
    settle(&mut players);
    players.run_console("execute in the_nether run setworldspawn 8 40 8", true);
    let (_second, mut second) = connect(&mut players, &requests, 2);
    run_until(&mut players, &mut second, |players, chunks| {
        while first.try_next().is_some() {}
        players.entering.is_empty() && chunks > 0
    });
    let id = players.game.entity_id(2).expect("joined");
    let placed = players.game.in_dimension(NETHER, |game| {
        let saved = game.save_players();
        saved.filter(|p| p.0 == 2).map(|p| p.2.position).next()
    });
    let [x, y, z] = placed
        .flatten()
        .unwrap_or_else(|| panic!("{id} is not there"));
    // The floor of the flat Nether of the tests; and around the spawn, not on it.
    assert_eq!(y, -60.0, "{x} {z}");
    assert!(
        (x - 8.5).abs() <= 10.0 && (z - 8.5).abs() <= 10.0,
        "{x} {z}"
    );
    players.close();
    std::fs::remove_dir_all(dir).unwrap();
}
