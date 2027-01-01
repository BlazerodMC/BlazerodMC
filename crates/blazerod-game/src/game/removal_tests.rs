//! Whatever is destroyed leaves the world: by every way an item goes, and for every kind of
//! entity. What is destroyed is not saved, and what it spills is there once.

use std::collections::HashSet;

use blazerod_data::{Block, EntityType, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_world::ChunkPos;

use crate::armor_stand::ArmorStand;
use crate::arrow::Arrow;
use crate::boat::Boat;
use crate::bobber::Bobber;
use crate::bolt::Bolt;
use crate::cloud::Cloud;
use crate::end_crystal::EndCrystal;
use crate::entities::{Entity, KINDS};
use crate::experience_orb::ExperienceOrb;
use crate::falling::FallingBlock;
use crate::fireball::Fireball;
use crate::game::dispensers::tests::stack;
use crate::game::explosion::Interaction;
use crate::game::mobs::tests::{ready, run};
use crate::game::{EntityJob, Game};
use crate::hanging::Frame;
use crate::inventory::{Slot, Stack};
use crate::item_entity::ItemEntity;
use crate::minecart::Minecart;
use crate::ominous_item::OminousItem;
use crate::rocket::Rocket;
use crate::thrown::Thrown;
use crate::tnt::Tnt;
use crate::wind_charge::WindCharge;
use crate::world_change::UPDATE_ALL;

const AT: [f64; 3] = [5.5, -60.0, 5.5];
const CELL: [i32; 3] = [5, -60, 5];

fn boxed() -> Stack {
    stack(concat!(
        r#"{id:"minecraft:shulker_box",count:1,components:{"minecraft:container":"#,
        r#"[{slot:0,item:{id:"minecraft:diamond",count:3}}]}}"#
    ))
}

fn set(game: &mut Game, at: [i32; 3], block: Block) {
    game.chunks
        .change_block(at, block.default_state(), UPDATE_ALL);
}

/// The shulker boxes and the diamonds which lie, `(0, 0)` with nothing.
fn lying(items: impl Iterator<Item = (Item, i32)>) -> (i32, i32) {
    items.fold((0, 0), |(boxes, diamonds), (item, count)| match item {
        Item::SHULKER_BOX => (boxes + count, diamonds),
        Item::DIAMOND => (boxes, diamonds + count),
        _ => (boxes, diamonds),
    })
}

fn live(game: &Game) -> (i32, i32) {
    let items = game.items();
    lying(
        items
            .iter()
            .map(|one| (one.stack.kind.item, one.stack.count)),
    )
}

/// Everything leaves with its chunk: the entries written.
fn written(game: &mut Game) -> Vec<Compound> {
    game.release_entities();
    let jobs = game.take_entity_jobs().into_iter();
    jobs.flat_map(|job| match job {
        EntityJob::Write { entities, .. } => entities,
        EntityJob::Read { .. } => Vec::new(),
    })
    .collect()
}

/// [`lying`] in what the files hold.
fn filed(entries: &[Compound]) -> (i32, i32) {
    let items = entries.iter().filter_map(|e| ItemEntity::load(1, e, 1));
    lying(items.map(|one| (one.stack.kind.item, one.stack.count)))
}

/// Ticks until the box is gone, then takes away what destroyed it, before it harms the spill.
fn until_destroyed(game: &mut Game, block: Block, floor: Block) {
    let under = [CELL[0], CELL[1] - 1, CELL[2]];
    set(game, under, floor);
    set(game, CELL, block);
    for _ in 0..200 {
        game.tick();
        if live(game).0 == 0 {
            set(game, CELL, Block::AIR);
            set(game, under, Block::STONE);
            return;
        }
    }
    panic!("the box survives {block:?}");
}

type Way = fn(&mut Game, i32, i32);

#[test]
fn an_item_which_goes_by_any_way_is_gone_from_the_world_and_from_the_file() {
    // The way out, and the boxes and diamonds which are left lying.
    let ways: [(&str, Way, (i32, i32)); 9] = [
        (
            "fire",
            |game, _, _| until_destroyed(game, Block::FIRE, Block::NETHERRACK),
            (0, 3),
        ),
        (
            "lava",
            |game, _, _| until_destroyed(game, Block::LAVA, Block::STONE),
            (0, 3),
        ),
        (
            "cactus",
            |game, _, _| until_destroyed(game, Block::AIR, Block::CACTUS),
            (0, 3),
        ),
        (
            "explosion",
            |game, _, _| {
                game.explode(AT, 4.0, Interaction::None);
            },
            (0, 3),
        ),
        (
            "the void",
            |game, _, item| {
                let item = game.entities.store.get_mut::<ItemEntity>(item);
                item.unwrap().position[1] = -200.0;
                game.tick();
            },
            (0, 0),
        ),
        (
            "age",
            |game, _, item| {
                let item = game.entities.store.get_mut::<ItemEntity>(item);
                item.unwrap().age = 5999;
                game.tick();
            },
            (0, 0),
        ),
        (
            "picked up",
            |game, player, item| {
                let item = game.entities.store.get_mut::<ItemEntity>(item);
                item.unwrap().pickup_delay = 0;
                let playing = game.players.get_mut(&player).unwrap();
                playing.player.position = AT;
                game.tick();
                let slots = &game.players[&player].player.inventory().slots;
                let taken = slots.iter().filter(|slot| **slot != Slot::Empty);
                assert_eq!(taken.count(), 1);
            },
            (0, 0),
        ),
        (
            "killed",
            |game, _, _| {
                run(game, "kill @e[type=item]");
            },
            (0, 0),
        ),
        (
            "a hopper",
            |game, _, _| {
                let below = [CELL[0], CELL[1] - 1, CELL[2]];
                set(game, below, Block::HOPPER);
                for _ in 0..10 {
                    game.tick();
                }
                let held = game.chunks.container(below).unwrap();
                assert!(held[0] != Slot::Empty);
            },
            (0, 0),
        ),
    ];
    for (name, way, left) in ways {
        let (mut game, player) = ready();
        let item = game.spawn_item(AT, boxed());
        let thrown = game.entities.store.get_mut::<ItemEntity>(item).unwrap();
        thrown.velocity = [0.0; 3];
        thrown.pickup_delay = 1000;
        way(&mut game, player, item);
        assert!(game.items().get(item).is_none(), "{name}");
        assert_eq!(live(&game), left, "{name}");
        // Read back, there is no box, and what it spilled is there once.
        let entries = written(&mut game);
        assert_eq!(filed(&entries), left, "{name}");
    }
}

#[test]
fn two_items_which_merge_are_one_in_the_file() {
    let (mut game, _) = ready();
    let item = Item::DIAMOND;
    let first = game.spawn_item(AT, Stack::plain(item, 2));
    let second = game.spawn_item(AT, Stack::plain(item, 1));
    // Lying side by side: nothing throws them apart.
    for id in [first, second] {
        game.entities
            .store
            .get_mut::<ItemEntity>(id)
            .unwrap()
            .velocity = [0.0; 3];
    }
    for _ in 0..41 {
        game.tick();
    }
    let gone = [first, second].map(|id| game.items().get(id).is_none());
    assert_eq!(gone.iter().filter(|gone| **gone).count(), 1);
    let entries = written(&mut game);
    assert_eq!((entries.len(), filed(&entries)), (1, (0, 3)));
}

/// One of each kind, as `add_entity` takes them.
fn one_of_each(game: &mut Game) -> Vec<Entity> {
    let diamond = || Stack::plain(Item::DIAMOND, 1);
    let state = Block::SAND.default_state();
    let random = &mut game.entities.random;
    let rocket = Rocket::new(10, 10, AT, Stack::plain(Item::FIREWORK_ROCKET, 1), random);
    let bobber = Bobber::cast(11, 11, (1, 1), AT, [0.0; 2], random);
    let snowball = EntityType::SNOWBALL;
    let mut all: Vec<Entity> = vec![
        ItemEntity::new(1, 1, AT, [0.0; 3], diamond()).into(),
        ExperienceOrb::new(2, 2, AT, 1).into(),
        Arrow::new(3, 3, AT, Stack::plain(Item::ARROW, 1)).into(),
        Thrown::new(4, 4, snowball, AT, Stack::plain(Item::SNOWBALL, 1)).into(),
        Cloud::new(5, 5, AT).into(),
        FallingBlock::new(6, 6, AT, state).into(),
        Tnt::new(7, 7, AT).into(),
        Boat::new(8, 8, EntityType::OAK_BOAT, AT).into(),
        Bolt::new(9, 9, AT).into(),
        rocket.into(),
        bobber.into(),
        OminousItem::new(12, 12, AT, None, 100).into(),
        Frame::new(13, 13, false, CELL, crate::block::Direction::Up).into(),
        WindCharge::new(14, 14, AT).into(),
        ArmorStand::new(15, 15, AT).into(),
        Minecart::new(16, 16, AT).into(),
        Fireball::new(17, 17, EntityType::SMALL_FIREBALL, AT).into(),
        EndCrystal::new(18, 18, AT).into(),
    ];
    // The creature, as the world makes one.
    run(game, "summon cow 5.5 -60 5.5");
    let cow = game.mobs().iter().next().unwrap().clone();
    game.remove_entities(&[cow.id]);
    all.push(Entity::Mob(Box::new(cow)));
    all
}

#[test]
fn a_mark_on_any_kind_takes_it_out_and_keeps_it_out_of_the_file() {
    let (mut probe, _) = ready();
    let all = one_of_each(&mut probe);
    let kinds: HashSet<usize> = all.iter().map(Entity::kind).collect();
    assert_eq!(kinds.len(), KINDS);
    // By the end of the next tick, or with no tick before the files are written.
    for tick in [true, false] {
        for number in 0..KINDS {
            let (mut game, _) = ready();
            let mut entity = one_of_each(&mut game).swap_remove(number);
            let (kind, id) = (entity.kind(), entity.id());
            entity.remove();
            game.entities.store.add(entity, |_| true);
            if tick {
                game.tick();
                assert!(game.entities.store.index(id).is_none(), "{kind}");
            }
            assert!(written(&mut game).is_empty(), "{kind} {tick}");
        }
    }
}

#[test]
fn a_ghost_read_from_a_file_is_dropped_but_not_one_a_command_makes() {
    let (mut game, _) = ready();
    let mut ghost = game.new_item(AT, boxed()).save();
    ghost.insert("Health", Tag::Short(0));
    let sound = game.new_item(AT, Stack::plain(Item::DIAMOND, 1)).save();
    // The chunk leaves, and its file is read again.
    let here = ChunkPos { x: 0, z: 0 };
    game.follow_entities(&[(here, false)]);
    game.take_entity_jobs();
    game.follow_entities(&[(here, true)]);
    let jobs = game.take_entity_jobs();
    let [EntityJob::Read { request, .. }] = jobs[..] else {
        panic!("{jobs:?}");
    };
    game.entities_read(here, request, vec![ghost, sound]);
    assert_eq!(live(&game), (0, 1));
    assert_eq!(filed(&written(&mut game)), (0, 1));

    let (mut game, _) = ready();
    run(
        &mut game,
        "summon item 5.5 -60 5.5 {Item:{id:\"minecraft:diamond\",count:1},Health:0s}",
    );
    game.tick();
    assert_eq!(live(&game), (0, 1));
}
