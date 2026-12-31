use blazerod_data::{Block, EntityType, SoundEvent};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::{BlockPos, VarInt};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::*;
use crate::game::breaking::tests::hold;
use crate::game::dispensers::tests::{dispenser, stack};
use crate::game::movement::tests::{FLOOR, advance, packets, world};
use crate::game::{GameType, Input};
use crate::mob::Mob;
use blazerod_protocol::play::serverbound::Direction;

const SEED: i64 = 82;
/// The block which is clicked, in the floor.
const GROUND: [i32; 3] = [3, -61, 2];

/// A player with three rockets in hand, standing at the spawn.
fn holder(mode: GameType) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    advance(&mut game, &[]);
    hold(&mut game, id, 0, "minecraft:firework_rocket", None);
    let playing = game.players.get_mut(&id).unwrap();
    let slots = &mut playing.player.inventory_mut().slots;
    if let Slot::Stack(stack) = &slots[0] {
        slots[0] = Slot::Stack(stack.with_count(3));
    }
    playing.loading = 0;
    packets(&mut game, id);
    (game, id)
}

fn click(game: &mut Game, id: i32, [x, y, z]: [i32; 3], face: Direction, cursor: [f32; 3]) {
    let input = Input::UseItemOn {
        position: BlockPos { x, y, z },
        face,
        cursor,
        sequence: 1,
        offhand: false,
    };
    game.input(id, input).unwrap();
}

fn held(game: &mut Game, id: i32) -> i32 {
    let player = &mut game.players.get_mut(&id).unwrap().player;
    match &player.inventory_mut().slots[0] {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    }
}

fn rocket(game: &Game) -> Option<&Rocket> {
    game.entities.store.of::<Rocket>().iter().next()
}

/// A rocket of `text`, at rest at `at`, which goes off in the next tick.
fn due(game: &mut Game, at: [f64; 3], text: &str) -> i32 {
    game.last_entity_id += 1;
    let id = game.last_entity_id;
    let mut one = Rocket::new(
        id,
        u128::from(id as u32),
        at,
        stack(text),
        &mut LegacyRandom::new(SEED),
    );
    (one.shot, one.velocity, one.life, one.lifetime) = (true, [0.0; 3], 1, 1);
    game.add_entity(one);
    id
}

fn with_blasts(blasts: usize) -> String {
    let one = "{shape:'star',colors:[1]}";
    let list = vec![one; blasts].join(",");
    format!("{{id:'firework_rocket',count:1,components:{{fireworks:{{explosions:[{list}]}}}}}}")
}

fn health(game: &Game, id: i32) -> f32 {
    game.players[&id].player.health
}

/// The events of an entity which `id` was sent.
fn bursts(sent: &[Clientbound]) -> Vec<i32> {
    let found = sent.iter().filter_map(|packet| match packet {
        Clientbound::EntityEvent(event) if event.event == 17 => Some(event.entity_id),
        _ => None,
    });
    found.collect()
}

fn heard(sent: &[Clientbound], sound: SoundEvent) -> Vec<(f32, f32)> {
    let wanted = i32::from(sound.id());
    let found = sent.iter().filter_map(|packet| match packet {
        Clientbound::Sound(heard) if heard.sound.registered() == Some(wanted) => {
            Some((heard.volume, heard.pitch))
        }
        _ => None,
    });
    found.collect()
}

#[test]
fn a_rocket_used_on_a_block_leaves_from_the_face_and_one_is_spent() {
    let (mut game, id) = holder(GameType::Survival);
    game.entities.random = LegacyRandom::new(SEED);
    let mut drawn = LegacyRandom::new(SEED);
    // Its identifier is drawn first.
    drawn.next_long();
    drawn.next_long();
    let sway = [drawn.triangle(0.0, 0.002297), drawn.triangle(0.0, 0.002297)];
    // A rocket of flight 1: two times ten ticks, and what is drawn.
    let lifetime = 20 + drawn.next_int_bounded(6) + drawn.next_int_bounded(7);
    click(&mut game, id, GROUND, Direction::Up, [0.25, 1.0, 0.75]);
    assert_eq!(held(&mut game, id), 2);
    let owner = game.players[&id].uuid;
    let one = rocket(&game).unwrap();
    assert_eq!(one.position, [3.25, FLOOR + 0.15, 2.75]);
    assert_eq!(one.velocity, [sway[0], 0.05, sway[1]]);
    assert_eq!((one.lifetime, one.life, one.shot), (lifetime, 0, false));
    assert_eq!((one.owner, one.owner_id), (Some(owner), id));
    assert_eq!(one.stack.count, 1);
    let entity = one.id;

    advance(&mut game, &[]);
    let sent = packets(&mut game, id);
    let spawned = sent.iter().any(|packet| {
        matches!(packet, Clientbound::AddEntity(add)
            if add.kind.0 == EntityType::FIREWORK_ROCKET && add.data.0 == id)
    });
    assert!(spawned);
    let told = sent.iter().any(|packet| {
        matches!(packet, Clientbound::SetEntityData(data)
            if data.entity_id == entity && data.values.iter().map(|v| v.0).eq([8]))
    });
    assert!(told);
    assert_eq!(
        heard(&sent, SoundEvent::ENTITY_FIREWORK_ROCKET_LAUNCH),
        [(3.0, 1.0)]
    );
}

#[test]
fn creative_spends_none_and_every_face_sends_it_its_way() {
    let (mut game, id) = holder(GameType::Creative);
    let faces = [
        (Direction::Down, [0.0, -0.15, 0.0]),
        (Direction::Up, [0.0, 0.15, 0.0]),
        (Direction::North, [0.0, 0.0, -0.15]),
        (Direction::South, [0.0, 0.0, 0.15]),
        (Direction::West, [-0.15, 0.0, 0.0]),
        (Direction::East, [0.15, 0.0, 0.0]),
    ];
    for (face, off) in faces {
        click(&mut game, id, GROUND, face, [0.5, 0.5, 0.5]);
        let last = game.entities.store.of::<Rocket>().iter().last().unwrap();
        let middle = [3.5, -60.5, 2.5];
        assert_eq!(
            last.position,
            [0, 1, 2].map(|a| middle[a] + off[a]),
            "{face:?}"
        );
    }
    assert_eq!(held(&mut game, id), 3);
}

#[test]
fn it_climbs_ever_faster_until_its_time_is_over() {
    let (mut game, id) = holder(GameType::Creative);
    click(&mut game, id, GROUND, Direction::Up, [0.5, 1.0, 0.5]);
    let one = rocket(&game).unwrap();
    let (start, [x, y, z], lifetime, entity) = (one.position, one.velocity, one.lifetime, one.id);
    advance(&mut game, &[]);
    let one = rocket(&game).unwrap();
    let first = [x * 1.15, y + 0.04, z * 1.15];
    assert_eq!(one.velocity, first);
    assert_eq!(one.position, [0, 1, 2].map(|a| start[a] + first[a]));
    packets(&mut game, id);
    for _ in 1..lifetime {
        advance(&mut game, &[]);
    }
    assert!(rocket(&game).is_some(), "it lasts as long as its time");
    assert!(bursts(&packets(&mut game, id)).is_empty());
    advance(&mut game, &[]);
    assert!(rocket(&game).is_none());
    let sent = packets(&mut game, id);
    assert_eq!(bursts(&sent), [entity]);
    assert!(
        sent.iter()
            .any(|packet| matches!(packet, Clientbound::RemoveEntities(gone)
        if gone.entity_ids.0.contains(&VarInt(entity))))
    );
}

#[test]
fn a_blast_hurts_less_the_farther_and_more_with_more_stars() {
    for (blasts, far, expected) in [
        (1, 0.0, 7.0),
        (2, 0.0, 9.0),
        (1, 3.2, 7.0 * 0.6),
        (3, 4.9, 1.555),
    ] {
        let (mut game, id) = holder(GameType::Survival);
        let feet = game.players[&id].player.position;
        due(
            &mut game,
            [feet[0], feet[1], feet[2] - far],
            &with_blasts(blasts),
        );
        advance(&mut game, &[]);
        let lost = 20.0 - health(&game, id);
        assert!((lost - expected).abs() < 0.01, "{blasts} at {far}: {lost}");
    }
}

#[test]
fn a_blast_does_not_reach_past_five_blocks_nor_without_a_star() {
    for (far, blasts) in [(5.01, 1), (0.0, 0)] {
        let (mut game, id) = holder(GameType::Survival);
        let feet = game.players[&id].player.position;
        due(
            &mut game,
            [feet[0], feet[1], feet[2] - far],
            &with_blasts(blasts),
        );
        packets(&mut game, id);
        advance(&mut game, &[]);
        assert_eq!(health(&game, id), 20.0, "{far} {blasts}");
        assert!(rocket(&game).is_none(), "it goes off all the same");
        assert_eq!(bursts(&packets(&mut game, id)).len(), 1);
    }
}

#[test]
fn a_wall_shelters_and_the_middle_of_a_body_is_enough_to_be_seen() {
    // Feet hidden by one block, the middle above it; then both hidden.
    for (height, hurt) in [(1, true), (3, false)] {
        let wall: Vec<_> = (0..height)
            .flat_map(|y| (-3..4).map(move |x| ([x, -60 + y, -1], Block::STONE)))
            .collect();
        let (mut game, id) = world(GameType::Survival, &wall);
        game.players.get_mut(&id).unwrap().loading = 0;
        due(&mut game, [0.5, FLOOR + 1.5, -1.5], &with_blasts(1));
        advance(&mut game, &[]);
        assert_eq!(health(&game, id) < 20.0, hurt, "{height}");
    }
}

#[test]
fn a_blast_throws_away_from_it_and_hurts_creatures() {
    for (from, axis, way) in [
        ([0.0, 0.0, -2.0], 2, 1.0),
        ([0.0, 0.0, 2.0], 2, -1.0),
        ([-2.0, 0.0, 0.0], 0, 1.0),
        ([2.0, 0.0, 0.0], 0, -1.0),
    ] {
        let (mut game, id) = holder(GameType::Survival);
        let feet = game.players[&id].player.position;
        due(
            &mut game,
            [0, 1, 2].map(|a| feet[a] + from[a]),
            &with_blasts(1),
        );
        advance(&mut game, &[]);
        let speed = game.players[&id].body.velocity[axis];
        assert!(speed * way > 0.1, "{from:?}: {speed}");
    }
    let (mut game, id) = holder(GameType::Spectator);
    game.run_console("summon cow 0.5 -60 3.5 {NoAI:1b}", true);
    game.tick();
    let cow = game.mobs().iter().next().unwrap().id;
    let before = game.entities.store.get_mut::<Mob>(cow).unwrap().health;
    due(&mut game, [0.5, FLOOR, 1.5], &with_blasts(1));
    advance(&mut game, &[]);
    let mob = game.entities.store.get_mut::<Mob>(cow).unwrap();
    assert!(
        (before - mob.health - 7.0 * 0.6_f32.sqrt()).abs() < 0.01,
        "{}",
        mob.health
    );
    assert!(mob.velocity[2] > 0.0);
    let _ = id;
}

#[test]
fn the_owner_is_spared_with_pvp_off_only_by_another() {
    let (mut game, id) = holder(GameType::Survival);
    let owner = game.players[&id].uuid;
    game.game_rules.values.pvp = false;
    let feet = game.players[&id].player.position;
    let entity = due(&mut game, feet, &with_blasts(1));
    game.entities.store.get_mut::<Rocket>(entity).unwrap().owner = Some(owner);
    advance(&mut game, &[]);
    assert_eq!(health(&game, id), 20.0);
}

#[test]
fn it_goes_off_against_a_creature_and_against_a_block_only_with_a_star() {
    for blasts in [0, 1] {
        let (mut game, id) = holder(GameType::Creative);
        game.run_console("summon cow 6.5 -60 0.5 {NoAI:1b}", true);
        game.tick();
        let entity = due(&mut game, [6.5, FLOOR + 3.0, 0.5], &with_blasts(blasts));
        let one = game.entities.store.get_mut::<Rocket>(entity).unwrap();
        (one.velocity, one.life, one.lifetime) = ([0.0, -2.0, 0.0], 1, 1000);
        advance(&mut game, &[]);
        assert!(rocket(&game).is_none(), "the creature, {blasts}");

        let entity = due(&mut game, [9.5, FLOOR + 1.0, 0.5], &with_blasts(blasts));
        let one = game.entities.store.get_mut::<Rocket>(entity).unwrap();
        (one.velocity, one.lifetime) = ([0.0, -2.0, 0.0], 1000);
        advance(&mut game, &[]);
        assert_eq!(rocket(&game).is_some(), blasts == 0, "the floor, {blasts}");
        let _ = id;
    }
}

#[test]
fn a_dispenser_shoots_it_straight_out_of_its_face() {
    let (mut game, id) = dispenser("east", stack("{id:'firework_rocket',count:2}"));
    game.entities.random = LegacyRandom::new(SEED);
    let slot = 4;
    let at = crate::game::dispensers::tests::AT;
    let facing = crate::block::Direction::East;
    let held = stack("{id:'firework_rocket',count:2}");
    packets(&mut game, id);
    game.dispense(at, facing, slot, &held);
    assert_eq!(crate::game::dispensers::tests::left(&mut game, at), 1);
    let one = rocket(&game).unwrap();
    let start = [0, 1, 2].map(|a| f64::from(at[a]) + 0.5);
    assert_eq!(
        one.position,
        [start[0] + 0.500_009_999_999_747_4, start[1], start[2]]
    );
    assert!(one.shot && one.owner.is_none());
    let speed = one.velocity;
    assert!(
        (speed[0] - 0.5).abs() < 0.05 && speed[1].abs() < 0.05,
        "{speed:?}"
    );
    let entity = one.id;
    advance(&mut game, &[]);
    assert_eq!(
        rocket(&game).unwrap().velocity,
        speed,
        "no pull and no haste"
    );
    let sent = packets(&mut game, id);
    assert_eq!(
        heard(&sent, SoundEvent::ENTITY_FIREWORK_ROCKET_SHOOT),
        [(1.0, 1.2)]
    );
    assert!(
        sent.iter()
            .any(|packet| matches!(packet, Clientbound::SetEntityData(data)
        if data.entity_id == entity && data.values.iter().map(|v| v.0).eq([8, 10])))
    );
}

/// A rocket summoned as silent is not heard as it leaves, another one is.
#[test]
fn a_silent_rocket_leaves_without_a_sound() {
    for (tags, sounds) in [("Silent:1b,", 0), ("", 1)] {
        let (mut game, id) = holder(GameType::Creative);
        let what = format!("summon firework_rocket 0.5 -59 3.5 {{{tags}LifeTime:50}}");
        game.run_console(&what, true);
        advance(&mut game, &[]);
        assert_eq!(rocket(&game).map(|one| one.life), Some(1), "{tags}");
        let sent = packets(&mut game, id);
        let launched = heard(&sent, SoundEvent::ENTITY_FIREWORK_ROCKET_LAUNCH);
        assert_eq!(launched.len(), sounds, "{tags}");
    }
}

#[test]
fn it_leaves_its_owner_behind_without_going_off_against_them() {
    for owned in [true, false] {
        let (mut game, id) = holder(GameType::Survival);
        let owner = game.players[&id].uuid;
        let feet = game.players[&id].player.position;
        let beside = [feet[0], feet[1] + 0.5, feet[2] - 1.0];
        let entity = due(&mut game, beside, &with_blasts(1));
        let one = game.entities.store.get_mut::<Rocket>(entity).unwrap();
        (one.velocity, one.lifetime) = ([0.0, 0.0, 0.9], 1000);
        one.owner = owned.then_some(owner);
        advance(&mut game, &[]);
        assert_eq!(rocket(&game).is_some(), owned);
    }
}
