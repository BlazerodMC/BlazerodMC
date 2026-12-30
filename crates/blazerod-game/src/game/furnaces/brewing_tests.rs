//! Brewing stands in the world.

use blazerod_data::{Block, Item, Potion, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::PlayerActionKind;
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use super::tests::{AT, holds, items, ticks};
use crate::brewing::{Brewing, recipe};
use crate::collision::BlockView;
use crate::game::Game;
use crate::game::breaking::tests::dig;
use crate::game::movement::tests::{packets, world};
use crate::world_change::UPDATE_ALL;

const HOME: ChunkPos = ChunkPos { x: 0, z: 0 };

/// Entries of water bottles in these slots.
pub(super) fn water_bottles(slots: &[i8]) -> Vec<Tag> {
    let bottles: Vec<_> = slots
        .iter()
        .map(|&slot| (slot, "minecraft:potion", 1))
        .collect();
    let Tag::List(mut bottles) = items(&bottles) else {
        unreachable!();
    };
    for bottle in &mut bottles {
        let Tag::Compound(bottle) = bottle else {
            unreachable!();
        };
        let mut contents = Compound::new();
        contents.insert("potion", Tag::String("minecraft:water".into()));
        let mut components = Compound::new();
        components.insert("minecraft:potion_contents", Tag::Compound(contents));
        bottle.insert("components", Tag::Compound(components));
    }
    bottles
}

/// A game with a stand which holds two bottles, nether wart and blaze powder.
fn stand() -> (Game, i32) {
    let (mut game, id) = world(GameType::Creative, &[]);
    let state = Block::BREWING_STAND.default_state();
    assert!(game.chunks.change_block(AT, state, UPDATE_ALL));
    let mut bottles = water_bottles(&[0, 2]);
    let others = [
        (3, "minecraft:nether_wart", 1),
        (4, "minecraft:blaze_powder", 1),
    ];
    if let Tag::List(others) = items(&others) {
        bottles.extend(others);
    }
    let mut fields = Compound::new();
    fields.insert("Items", Tag::List(bottles));
    game.chunks.fill_container(AT, fields);
    packets(&mut game, id);
    (game, id)
}

fn counters(game: &mut Game) -> Brewing {
    game.chunks.sync_containers(HOME);
    Brewing::read(game.chunks.block_entity(AT).unwrap(), &[])
}

fn shown(game: &Game) -> [bool; 3] {
    let state = game.chunks.block_state(AT[0], AT[1], AT[2]).unwrap();
    [
        properties::HAS_BOTTLE_0,
        properties::HAS_BOTTLE_1,
        properties::HAS_BOTTLE_2,
    ]
    .map(|property| state.get(property).unwrap())
}

fn brew_sounds(game: &mut Game, id: i32) -> usize {
    let sent = packets(game, id);
    let brewed =
        |packet: &&Clientbound| matches!(packet, Clientbound::LevelEvent(e) if e.event == 1035);
    sent.iter().filter(brewed).count()
}

#[test]
fn a_stand_brews_where_it_stands_and_shows_its_bottles() {
    let (mut game, id) = stand();
    ticks(&mut game, 1);
    assert_eq!(shown(&game), [true, false, true]);
    game.chunks.get(HOME).unwrap().mark_saved();
    ticks(&mut game, 399);
    assert_eq!(counters(&mut game).brew_time, 1);
    assert_eq!(brew_sounds(&mut game, id), 0);
    ticks(&mut game, 1);
    assert_eq!(brew_sounds(&mut game, id), 1);
    // What was brewed is to be saved.
    assert!(game.chunks.get(HOME).unwrap().is_unsaved());
    assert_eq!(holds(&mut game, AT)[3], ("", 0));
    // Sugar makes swiftness of the awkward potion, and only of it.
    for bottle in [0, 2] {
        let slot = &game.chunks.container(AT).unwrap()[bottle];
        let next = recipe(slot, Item::SUGAR).unwrap();
        assert_eq!(
            next.result,
            Potion::from_name("minecraft:swiftness").unwrap()
        );
    }
}

#[test]
fn a_stand_goes_on_after_its_chunk_comes_back() {
    let (mut game, _) = stand();
    ticks(&mut game, 100);
    game.chunks.want(HOME, false);
    let chunk = game.chunks.take_unloaded().pop().unwrap();
    game.chunks.want(HOME, true);
    game.chunks.insert(HOME, Ok(chunk));
    ticks(&mut game, 1);
    let after = counters(&mut game);
    assert_eq!((after.brew_time, after.fuel), (300, 19));
}

#[test]
fn a_broken_stand_lets_out_what_it_holds() {
    let (mut game, id) = stand();
    ticks(&mut game, 1);
    let position = BlockPos {
        x: AT[0],
        y: AT[1],
        z: AT[2],
    };
    dig(
        &mut game,
        id,
        PlayerActionKind::StartDestroyBlock,
        position,
        1,
    );
    let mut out: Vec<_> = game
        .items()
        .iter()
        .map(|item| item.stack.kind.item.name())
        .collect();
    out.sort_unstable();
    // The blaze powder was used up as the brew began.
    assert_eq!(
        out,
        [
            "minecraft:nether_wart",
            "minecraft:potion",
            "minecraft:potion"
        ]
    );
    ticks(&mut game, 2);
    assert!(game.chunks.container(AT).is_none());
}

/// A new stand has its counters in its entry, and `LootTable` says nothing of it.
#[test]
fn a_stand_is_kept_with_all_its_fields() {
    let (mut game, _) = world(GameType::Creative, &[]);
    let state = Block::BREWING_STAND.default_state();
    assert!(game.chunks.change_block(AT, state, UPDATE_ALL));
    let entity = game.chunks.block_entity(AT).unwrap().clone();
    let id = Tag::String("minecraft:brewing_stand".into());
    assert_eq!(entity.get("id"), Some(&id));
    for key in [
        "BrewTime",
        "total_brew_time",
        "Fuel",
        "total_fuel",
        "speed_multiplier",
        "Items",
    ] {
        assert!(entity.get(key).is_some(), "{key}");
    }
    let mut fields = Compound::new();
    fields.insert(
        "LootTable",
        Tag::String("minecraft:chests/simple_dungeon".into()),
    );
    game.chunks.fill_container(AT, fields);
    assert_eq!(game.chunks.container(AT).map(<[_]>::len), Some(5));
}
