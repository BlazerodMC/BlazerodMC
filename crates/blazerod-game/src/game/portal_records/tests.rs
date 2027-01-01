use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use crate::game::movement::tests::world;

#[test]
fn a_search_is_taken_once_and_its_answer_kept_for_who_waits() {
    let (mut game, _) = world(GameType::Creative, &[]);
    let kept = game.ask_portals([8, 64, 8], 16);
    let dropped = game.ask_portals([0, 64, 0], 128);
    game.forget_portals(dropped);
    assert!(game.take_portal_searches(0).is_empty());
    let searches = game.take_portal_searches(8);
    assert_eq!(searches.len(), 1);
    assert_eq!(
        (searches[0].request, searches[0].dimension),
        (kept, "minecraft:overworld")
    );
    assert!(game.take_portal_searches(8).is_empty());
    assert_eq!(game.portals_found(kept), None);
    game.portals_read(kept, Vec::new());
    game.portals_read(dropped, Vec::new());
    assert_eq!(game.portals_found(kept), Some(Vec::new()));
    // Taken, and what nobody waits for was not kept.
    assert_eq!(game.portals_found(kept), None);
    assert_eq!(game.portals_found(dropped), None);
}

#[test]
fn a_search_reads_the_chunks_of_its_square() {
    let (mut game, _) = world(GameType::Creative, &[]);
    for (reach, side) in [(16, 3), (128, 17)] {
        game.ask_portals([8, 64, -8], reach);
        let search = game.take_portal_searches(1).remove(0);
        let chunks: Vec<_> = search.chunks().collect();
        assert_eq!(chunks.len(), side * side, "{reach}");
        assert!(chunks.contains(&ChunkPos { x: 0, z: -1 }));
    }
}
