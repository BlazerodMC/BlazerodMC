//! The stop takes the light which has already arrived before its first write.

use super::*;

/// The chunk is then written once, with its light, before the wait which the process may not
/// outlive.
#[test]
fn the_stop_writes_the_light_which_has_arrived_before_it_waits() {
    let (path, world, mut players, _requests) = flat("save-arrived-light", "");
    let at = ChunkPos { x: 0, z: 0 };
    hold(&mut players, at);
    let glass = Block::GLASS.default_state();
    players.game.set_block(at, BOTTOM, glass).unwrap();
    // The thread is told of the block; its answer waits for the game to take it.
    players.receive();
    players.light.settle();
    let dir = world.dir.clone();
    let seen = std::rc::Rc::new(std::cell::Cell::new(None));
    let look = seen.clone();
    players.before_the_light = Some(Box::new(move |_| {
        let deadline = patient();
        while filed(&dir, at).is_none_or(|(block, _)| block != Block::GLASS) {
            waited(deadline);
        }
        look.set(filed(&dir, at));
    }));
    players.close();
    assert_eq!(seen.get(), Some((Block::GLASS, true)));
    std::fs::remove_dir_all(path).unwrap();
}
