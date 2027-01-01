//! The End, which is not open yet.

use super::*;
use crate::players::dimensions::{END, END_LACKS, end_is_open};

#[test]
fn the_end_stays_closed_while_a_line_stands() {
    let line = [("a thing", "why")];
    let land = ["minecraft:end_spike".to_owned()];
    assert!(end_is_open(&[], &[]));
    assert!(!end_is_open(&[], &line));
    assert!(!end_is_open(&land, &[]));
    // Striking the last line is the day this changes.
    assert!(!end_is_open(&[], END_LACKS));
}

/// Who was saved in the End while it is closed is set down at the spawn and is of the
/// overworld from then on, as for a closed Nether.
#[test]
fn a_player_saved_in_the_closed_end_is_set_down_at_the_spawn() {
    let (dir, world, mut players, requests) = flat("end-closed", "");
    let (_sender, mut queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    players.close();
    let mut file = world.dir.load_player(1).unwrap().value.unwrap();
    file.insert("Dimension", Tag::String(END.into()));
    world.dir.save_player(1, file).unwrap();
    drop((world, queue));

    let (world, mut players, requests) = reopen(&dir, "");
    let (_sender, new_queue) = connect(&mut players, &requests, 1);
    queue = new_queue;
    run_until(&mut players, &mut queue, |players, chunks| {
        players.entering.is_empty() && chunks > 0
    });
    assert!(players.game.open_dimensions().is_empty());
    players.close();
    let file = world.dir.load_player(1).unwrap().value.unwrap();
    let overworld = Tag::String("minecraft:overworld".into());
    assert_eq!(file.get("Dimension"), Some(&overworld));
    drop(world);
    std::fs::remove_dir_all(dir).unwrap();
}

/// The server itself, with an End whose generator it has: the gate keeps it shut, and none
/// of its files is made.
#[test]
fn the_server_does_not_offer_its_end() {
    let settings = "level-type=minecraft:normal\nexperimental-noise-terrain=true\nlevel-seed=1";
    let (dir, world, mut players, _requests) = flat("end-gate", settings);
    assert!(world.end.is_some());
    assert!(!players.game.reach_dimension(END));
    assert!(!world.dir.dimension_dir(END).unwrap().exists());
    players.close();
    drop(world);
    std::fs::remove_dir_all(dir).unwrap();
}
