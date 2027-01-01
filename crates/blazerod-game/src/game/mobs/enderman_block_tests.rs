//! The blocks an enderman carries.

use blazerod_data::{Block, Item};
use blazerod_nbt::Tag;

use super::enderman_tests::{mob, packets, ready, run, summon};
use super::*;
use crate::collision::BlockView;
use crate::experience_orb::Follower;

#[test]
fn it_takes_up_what_may_be_carried_and_nothing_else() {
    let (mut game, player, at) = ready();
    let one = summon(&mut game, at, 8.0);
    let [x, y, z] = mob(&game, one).position.map(|c| c.floor() as i32);
    // Each side in turn: north, south, west and east.
    for [dx, dz] in [[0, -1], [0, 1], [-1, 0], [1, 0]] {
        let cell = [x + dx, y, z + dz];
        run(
            &mut game,
            &format!("setblock {} {y} {} stone", cell[0], cell[2]),
        );
        assert!(!game.take_block(one, cell), "stone {cell:?}");
        run(
            &mut game,
            &format!("setblock {} {y} {} tnt", cell[0], cell[2]),
        );
        assert!(game.take_block(one, cell), "{cell:?}");
        assert!(game.chunks.block_state(cell[0], y, cell[2]).unwrap().air());
        let held = game.entities.store.get_mut::<Mob>(one).unwrap();
        assert_eq!(
            held.enderman.carried.take(),
            Some(Block::TNT.default_state())
        );
    }
    // One behind a wall is out of reach.
    run(&mut game, &format!("setblock {} {y} {z} stone", x + 1));
    run(&mut game, &format!("setblock {} {y} {z} tnt", x + 2));
    assert!(!game.take_block(one, [x + 2, y, z]));
    // Its data says what it holds, and who comes is shown it.
    run(&mut game, &format!("setblock {x} {y} {} tnt", z + 1));
    packets(&mut game, player);
    assert!(game.take_block(one, [x, y, z + 1]));
    game.tick();
    let sent = packets(&mut game, player).join("\n");
    assert!(sent.contains("OptionalBlockState"), "{sent}");
    let saved = mob(&game, one).save();
    assert_eq!(
        saved.get("carriedBlockState"),
        Some(&Tag::String("minecraft:tnt".into()))
    );
    let loaded = Mob::load(one, &saved, 1).unwrap();
    assert_eq!(loaded.enderman.carried, Some(Block::TNT.default_state()));
}

#[test]
fn it_sets_its_block_down_on_a_whole_block_in_empty_air() {
    let (mut game, _, at) = ready();
    let one = summon(&mut game, at, 8.0);
    let [x, y, z] = at.map(|c| c.floor() as i32);
    let tnt = Block::TNT.default_state();
    let hold = |game: &mut Game| {
        game.entities
            .store
            .get_mut::<Mob>(one)
            .unwrap()
            .enderman
            .carried = Some(tnt);
    };
    hold(&mut game);
    // Not into a block, nor onto air, a slab or bedrock, nor where somebody stands.
    run(&mut game, &format!("setblock {} {y} {z} stone", x + 2));
    assert!(!game.leave_block(one, [x + 2, y, z], tnt));
    assert!(!game.leave_block(one, [x + 3, y + 2, z], tnt));
    run(&mut game, &format!("setblock {} {y} {z} stone_slab", x + 4));
    assert!(!game.leave_block(one, [x + 4, y + 1, z], tnt));
    run(
        &mut game,
        &format!("setblock {} {} {z} bedrock", x + 5, y - 1),
    );
    assert!(!game.leave_block(one, [x + 5, y, z], tnt));
    assert!(!game.leave_block(one, [x, y, z], tnt));
    assert_eq!(mob(&game, one).enderman.carried, Some(tnt));
    // A spectator is nobody, and neither is an entity elsewhere.
    run(
        &mut game,
        &format!(
            "summon item {x}.5 {y} {}.5 {{Item:{{id:\"minecraft:stick\"}}}}",
            z + 3
        ),
    );
    assert!(
        !game.leave_block(one, [x, y, z + 3], tnt),
        "an item is there"
    );
    assert!(game.leave_block(one, [x - 2, y, z], tnt));
    assert_eq!(game.chunks.block_state(x - 2, y, z), Some(tnt));
    assert_eq!(mob(&game, one).enderman.carried, None);
}

#[test]
fn over_time_it_takes_blocks_only_while_creatures_may_grief() {
    for (rule, takes) in [("true", true), ("false", false)] {
        let (mut game, _, at) = ready();
        run(&mut game, &format!("gamerule mob_griefing {rule}"));
        let one = summon(&mut game, at, 8.0);
        let [x, y, z] = mob(&game, one).position.map(|c| c.floor() as i32);
        run(
            &mut game,
            &format!(
                "fill {} {y} {} {} {} {} tnt",
                x - 3,
                z - 3,
                x + 3,
                y + 3,
                z + 3
            ),
        );
        run(
            &mut game,
            &format!("fill {x} {y} {z} {x} {} {z} air", y + 2),
        );
        let place = mob(&game, one).position;
        let took = (0..2000).any(|_| {
            game.entities.store.get_mut::<Mob>(one).unwrap().position = place;
            game.entities.store.get_mut::<Mob>(one).unwrap().health = 40.0;
            game.tick();
            mob(&game, one).enderman.carried.is_some()
        });
        assert_eq!(took, takes, "{rule}");
    }
}

#[test]
fn one_which_carries_a_block_stays_and_drops_it_when_it_dies() {
    let (mut game, _, at) = ready();
    let one = summon(&mut game, at, 8.0);
    let held = game.entities.store.get_mut::<Mob>(one).unwrap();
    held.enderman.carried = Some(Block::GRASS_BLOCK.default_state());
    // Nobody within 128 blocks: one with empty hands goes, this one stays.
    let away = [Follower {
        position: [at[0] + 500.0, at[1], at[2]],
        ..game.followers()[0]
    }];
    let held = game.entities.store.get_mut::<Mob>(one).unwrap();
    assert!(!held.check_despawn(&away));
    let mut empty = held.clone();
    empty.enderman.carried = None;
    assert!(empty.check_despawn(&away));
    game.kill_mob(one);
    let items = game.items();
    let grass = items
        .iter()
        .filter(|item| item.stack.kind.item == Item::GRASS_BLOCK);
    assert_eq!(grass.count(), 1);
}

#[test]
fn a_mushroom_beside_it_is_taken_though_the_ray_passes_over_it() {
    let (mut game, _, at) = ready();
    let one = summon(&mut game, at, 8.0);
    let [x, y, z] = mob(&game, one).position.map(|c| c.floor() as i32);
    for [dx, dz] in [[0, -1], [0, 1], [-1, 0], [1, 0]] {
        let cell = [x + dx, y, z + dz];
        run(
            &mut game,
            &format!("setblock {} {y} {} brown_mushroom", cell[0], cell[2]),
        );
        assert!(game.take_block(one, cell), "{cell:?}");
        let held = game.entities.store.get_mut::<Mob>(one).unwrap();
        held.enderman.carried = None;
    }
}

#[test]
fn over_time_it_sets_its_block_down_and_counts_for_the_cap_again() {
    let (mut game, _, at) = ready();
    let one = summon(&mut game, at, 8.0);
    let place = mob(&game, one).position;
    let monsters = |game: &Game| game.entities.store.census().total;
    let empty_handed = format!("{:?}", monsters(&game));
    let held = game.entities.store.get_mut::<Mob>(one).unwrap();
    held.enderman.carried = Some(Block::TNT.default_state());
    game.tick();
    assert!(game.entities.store.census_is_exact());
    assert_ne!(format!("{:?}", monsters(&game)), empty_handed);
    // One chance in a thousand at each check, and a place to be drawn.
    let set_down = (0..60_000).any(|_| {
        let held = game.entities.store.get_mut::<Mob>(one).unwrap();
        (held.position, held.health) = (place, 40.0);
        game.tick();
        mob(&game, one).enderman.carried.is_none()
    });
    assert!(set_down);
}
