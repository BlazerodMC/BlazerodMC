//! What a copper golem statue holds while it weathers.

use blazerod_nbt::{Compound, Tag};

use super::*;
use crate::world_change::UPDATE_ALL;

#[test]
fn a_statue_keeps_its_name_as_it_weathers() {
    let pos = [2, -60, 2];
    let statue = Block::COPPER_GOLEM_STATUE.default_state();
    let (mut game, _) = world_of(GameType::Creative, &[(pos, statue)]);
    let mut entity = Compound::new();
    entity.insert("id", Tag::String("minecraft:copper_golem_statue".into()));
    entity.insert("CustomName", Tag::String("Bob".into()));
    for (at, value) in ["x", "y", "z"].into_iter().zip(pos) {
        entity.insert(at, Tag::Int(value));
    }
    game.chunks.keep_block_entity(pos, entity);
    let exposed = Block::EXPOSED_COPPER_GOLEM_STATUE.default_state();
    game.chunks.change_block(pos, exposed, UPDATE_ALL);
    let kept = game.chunks.block_entity(pos).expect("statue");
    assert!(kept.get("CustomName").is_some(), "{kept:?}");
}
