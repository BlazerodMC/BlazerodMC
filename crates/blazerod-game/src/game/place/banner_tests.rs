//! Banners placed with what a loom wove on them.

use blazerod_data::{Block, BlockEntityType};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::Direction;
use blazerod_world::save::GameType;

use super::tests::{block_at, builder, click, click_face, give, held};
use crate::block_entity;
use crate::game::Game;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::world_change::UPDATE_ALL;

const Y: i32 = FLOOR as i32;
const UNDER: [i32; 3] = [2, Y - 1, 0];
const CELL: [i32; 3] = [2, Y, 0];
const BANNER: &str = "minecraft:white_banner";

fn compound<const N: usize>(entries: [(&str, Tag); N]) -> Compound {
    let mut compound = Compound::new();
    for (key, value) in entries {
        compound.insert(key, value);
    }
    compound
}

fn text(value: &str) -> Tag {
    Tag::String(value.into())
}

fn layers() -> Tag {
    let layer = [
        ("pattern", text("minecraft:stripe_top")),
        ("color", text("red")),
    ];
    Tag::List(vec![Tag::Compound(compound(layer))])
}

/// What a loom and an anvil leave on a banner, with one component its entry has no field for.
fn woven() -> Vec<(&'static str, Tag)> {
    vec![
        ("minecraft:banner_patterns", layers()),
        ("minecraft:custom_name", text("Flag")),
        ("minecraft:rarity", text("uncommon")),
    ]
}

/// The `block_entity_data` of banners which `id` is told.
fn told(game: &mut Game, id: i32) -> Vec<Option<Tag>> {
    let data = |packet| match packet {
        Clientbound::BlockEntityData(data) => {
            assert_eq!(data.kind.name(), "minecraft:banner");
            Some(data.tag)
        }
        _ => None,
    };
    packets(game, id).into_iter().filter_map(data).collect()
}

/// The components of the only item on the ground.
fn dropped(game: &Game) -> Compound {
    let [item] = &game.items().iter().collect::<Vec<_>>()[..] else {
        panic!("not one item");
    };
    assert_eq!(item.stack.kind.item.name(), BANNER);
    match item.stack.kind.raw.get("components") {
        Some(Tag::Compound(components)) => components.clone(),
        _ => Compound::new(),
    }
}

#[test]
fn a_woven_banner_keeps_its_patterns_from_the_hand_to_the_ground() {
    let (mut game, id) = builder(GameType::Survival, BANNER, &[]);
    give(&mut game, id, 0, BANNER, 3, woven());
    game.chunks
        .change_block(UNDER, Block::STONE.default_state(), UPDATE_ALL);
    game.tick();
    game.take_out(id);
    click(&mut game, id, UNDER, false);
    assert_eq!(block_at(&game, CELL), Block::WHITE_BANNER);
    assert_eq!(held(&game, id, 0), 2);
    let entry = game.chunks.block_entity(CELL).unwrap();
    assert_eq!(entry.get("patterns"), Some(&layers()));
    assert_eq!(entry.get("CustomName"), Some(&text("Flag")));
    let rest = compound([("minecraft:rarity", text("uncommon"))]);
    assert_eq!(entry.get("components"), Some(&Tag::Compound(rest)));
    // Told at once, as the chunk lists it for who comes later.
    game.tick();
    let sent = told(&mut game, id);
    let [Some(Tag::Compound(sent))] = &sent[..] else {
        panic!("{sent:?}");
    };
    assert_eq!(sent.get("patterns"), Some(&layers()));
    assert_eq!(sent.get("CustomName"), Some(&text("Flag")));
    assert_eq!(sent.get("x"), None);
    // It goes with its support, as the stack it was.
    game.chunks
        .change_block(UNDER, Block::AIR.default_state(), UPDATE_ALL);
    game.tick();
    assert_eq!(block_at(&game, CELL), Block::AIR);
    let back = dropped(&game);
    for (name, value) in woven() {
        assert_eq!(back.get(name), Some(&value), "{name}");
    }
}

#[test]
fn a_plain_banner_on_a_wall_is_sent_with_nothing_and_goes_with_its_wall() {
    let wall = [CELL[0] + 1, CELL[1], CELL[2]];
    let (mut game, id) = builder(GameType::Survival, BANNER, &[(wall, Block::STONE)]);
    game.take_out(id);
    click_face(&mut game, id, wall, Direction::West);
    assert_eq!(block_at(&game, CELL), Block::WHITE_WALL_BANNER);
    let entry = game.chunks.block_entity(CELL).unwrap();
    assert!(entry.get("patterns").is_none() && entry.get("components").is_none());
    game.tick();
    assert_eq!(told(&mut game, id), [Some(Tag::Compound(Compound::new()))]);
    game.chunks
        .change_block(wall, Block::AIR.default_state(), UPDATE_ALL);
    game.tick();
    assert_eq!(block_at(&game, CELL), Block::AIR);
    assert_eq!(dropped(&game), Compound::new());
}

/// Only banners are told so: a chest put down says nothing of its entry.
#[test]
fn no_other_block_is_told_as_a_banner() {
    let (mut game, id) = world(GameType::Creative, &[]);
    game.take_out(id);
    for block in [Block::CHEST, Block::SKELETON_SKULL, Block::CAMPFIRE] {
        game.chunks
            .change_block(CELL, block.default_state(), UPDATE_ALL);
        game.tick();
        assert_eq!(told(&mut game, id), [], "{}", block.name());
    }
}

#[test]
fn what_a_banner_cannot_keep_is_not_placed() {
    for (name, value) in [
        (
            "minecraft:block_entity_data",
            Tag::Compound(Compound::new()),
        ),
        ("minecraft:banner_patterns", text("stripes")),
    ] {
        let (mut game, id) = builder(GameType::Survival, BANNER, &[]);
        give(&mut game, id, 0, BANNER, 3, vec![(name, value)]);
        click(&mut game, id, UNDER, false);
        assert_eq!(block_at(&game, CELL), Block::AIR, "{name}");
        assert_eq!(held(&game, id, 0), 3);
    }
}

#[test]
fn the_fields_of_a_banner_are_those_of_its_components() {
    let banner = BlockEntityType::from_name("minecraft:banner").unwrap();
    let skull = BlockEntityType::from_name("minecraft:skull").unwrap();
    let fields = |components| block_entity::from_components(banner, &components);
    assert_eq!(block_entity::from_components(skull, &Compound::new()), None);
    // No patterns, and a component taken away, leave nothing.
    let empty = compound([
        ("minecraft:banner_patterns", Tag::List(Vec::new())),
        ("!minecraft:rarity", Tag::Compound(Compound::new())),
    ]);
    assert_eq!(fields(empty), Some(Compound::new()));
    // A name without its namespace is the same component.
    let short = compound([("banner_patterns", layers())]);
    assert_eq!(fields(short), Some(compound([("patterns", layers())])));
}

/// A piston does not move a banner, which has a block entity. What it does break keeps what
/// its entry held: here a shulker box and its name.
#[test]
fn a_piston_leaves_a_banner_and_breaks_a_box_with_what_it_holds() {
    let at = |x| [CELL[0] - x, CELL[1], CELL[2]];
    for block in [Block::WHITE_BANNER, Block::SHULKER_BOX] {
        let (mut game, _) = world(GameType::Spectator, &[]);
        game.chunks
            .change_block(UNDER, Block::STONE.default_state(), UPDATE_ALL);
        game.chunks
            .change_block(CELL, block.default_state(), UPDATE_ALL);
        let mut entry = game.chunks.block_entity(CELL).unwrap().clone();
        entry.insert("CustomName", text("Mine"));
        game.chunks.keep_block_entity(CELL, entry);
        let piston = Block::PISTON.default_state();
        let piston = piston.with_property("facing", "east").unwrap();
        game.chunks.change_block(at(1), piston, UPDATE_ALL);
        let power = Block::REDSTONE_BLOCK.default_state();
        game.chunks.change_block(at(2), power, UPDATE_ALL);
        for _ in 0..4 {
            game.tick();
        }
        if block == Block::WHITE_BANNER {
            assert_eq!(block_at(&game, CELL), block);
            continue;
        }
        let [item] = &game.items().iter().collect::<Vec<_>>()[..] else {
            panic!("not one item");
        };
        let Some(Tag::Compound(components)) = item.stack.kind.raw.get("components") else {
            panic!("plain");
        };
        assert_eq!(components.get("minecraft:custom_name"), Some(&text("Mine")));
    }
}

/// What one banner held is not given to the next which goes at the same place.
#[test]
fn what_a_gone_banner_held_is_forgotten() {
    let (mut game, _) = world(GameType::Spectator, &[]);
    let set = |game: &mut Game, pos, block: Block| {
        game.chunks
            .change_block(pos, block.default_state(), UPDATE_ALL);
        game.tick();
    };
    for woven in [true, false] {
        set(&mut game, UNDER, Block::STONE);
        set(&mut game, CELL, Block::WHITE_BANNER);
        if woven {
            let mut entry = game.chunks.block_entity(CELL).unwrap().clone();
            entry.insert("patterns", layers());
            game.chunks.keep_block_entity(CELL, entry);
        }
        set(&mut game, UNDER, Block::AIR);
    }
    let items: Vec<_> = game.items().iter().collect();
    let patterned = |item: &crate::item_entity::ItemEntity| {
        let components = item.stack.kind.raw.get("components");
        matches!(components, Some(Tag::Compound(c)) if c.get("minecraft:banner_patterns").is_some())
    };
    assert_eq!(items.len(), 2);
    assert_eq!(items.iter().filter(|item| patterned(item)).count(), 1);
}
