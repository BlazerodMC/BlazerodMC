//! An enderman which goes through a portal with its block.

use blazerod_data::Block;

use super::*;

#[test]
fn an_enderman_crosses_with_its_block_and_there_is_one_of_each() {
    let mut game = portal();
    game.run_console(
        &format!(
            "summon enderman 2.5 {FLOOR} -1.0 \
             {{carriedBlockState:\"minecraft:tnt\",Motion:[0.0d,0.0d,0.6d]}}"
        ),
        true,
    );
    serve_for(&mut game, 30);
    let carrying = |entity: &Entity| {
        matches!(entity, Entity::Mob(mob)
            if mob.enderman.carried == Some(Block::TNT.default_state()))
    };
    assert_eq!(held(&mut game, carrying), [0, 1]);
    assert_eq!(
        held(&mut game, |entity| matches!(entity, Entity::Mob(_))),
        [0, 1]
    );
}
