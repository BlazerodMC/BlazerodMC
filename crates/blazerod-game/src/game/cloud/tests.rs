use blazerod_data::{EntityType, Item, MobEffect, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_world::save::GameType;

use super::*;
use crate::game::movement::tests::{FLOOR, advance, arrive, packets, world};
use crate::inventory::Stack;
use crate::mob::Mob;

const AT: [f64; 3] = [0.5, FLOOR, 0.5];

/// One player at `AT`, the second `east` of it.
fn pair(east: f64) -> (Game, i32, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    advance(&mut game, &[]);
    let other = arrive(&mut game, GameType::Survival, 2);
    game.run_console("gamerule natural_health_regeneration false", true);
    for (who, x) in [(id, 0.0), (other, east)] {
        let playing = game.players.get_mut(&who).unwrap();
        playing.player.position = [AT[0] + x, AT[1], AT[2]];
        (playing.loading, playing.player.health) = (0, 10.0);
        packets(&mut game, who);
    }
    (game, id, other)
}

fn flask(potion: &str) -> Stack {
    Stack::plain(Item::LINGERING_POTION, 1)
        .with_component("potion_contents", Some(Tag::String(potion.into())))
}

/// A lingering potion of `potion` of the player `owner` breaks at `AT`.
fn breaks(game: &mut Game, potion: &str, owner: i32, struck: Struck) {
    let hit = Hit {
        yaw: 0.0,
        id: 999,
        kind: EntityType::LINGERING_POTION,
        stack: flask(potion),
        ticks: 0,
        owner: Some(game.players[&owner].uuid),
        position: AT,
        velocity: [0.0; 3],
        last: AT,
    };
    game.splash(&hit, struck);
}

const FLOOR_HIT: Struck = Struck::Block([0, -61, 0], crate::block::Direction::Up);

fn run(game: &mut Game, ticks: usize) {
    for _ in 0..ticks {
        advance(game, &[]);
    }
}

fn cloud(game: &Game) -> Option<&Cloud> {
    game.entities.store.of::<Cloud>().iter().next()
}

fn speed(game: &Game, id: i32) -> Option<i32> {
    let held = game.players[&id].player.effects.get(MobEffect::SPEED);
    held.map(|one| one.duration)
}

#[test]
fn a_cloud_is_left_with_the_numbers_of_a_lingering_potion() {
    let (mut game, id, _) = pair(9.0);
    breaks(&mut game, "minecraft:swiftness", id, FLOOR_HIT);
    let one = cloud(&game).unwrap();
    assert_eq!(one.position, AT);
    assert_eq!((one.radius, one.duration, one.wait), (3.0, 600, 10));
    assert_eq!((one.radius_on_use, one.radius_per_tick), (-0.5, -0.005));
    assert_eq!((one.scale, one.owner), (0.25, Some(game.players[&id].uuid)));
}

#[test]
fn water_leaves_no_cloud_and_one_broken_on_somebody_is_under_them() {
    let (mut game, id, other) = pair(2.0);
    breaks(&mut game, "minecraft:water", id, FLOOR_HIT);
    assert!(cloud(&game).is_none());
    breaks(&mut game, "minecraft:swiftness", id, Struck::Entity(other));
    assert_eq!(cloud(&game).unwrap().position, [2.5, FLOOR, 0.5]);
    game.run_console(&format!("summon cow -3.5 {FLOOR} 0.5 {{NoAI:1b}}"), true);
    advance(&mut game, &[]);
    let cow = game.mobs().iter().next().unwrap().id;
    breaks(&mut game, "minecraft:swiftness", id, Struck::Entity(cow));
    let last = game.entities.store.of::<Cloud>().iter().last().unwrap();
    assert_eq!(last.position, [-3.5, FLOOR, 0.5]);
}

/// After its wait, those in it are given a quarter of the duration, and it shrinks for each.
#[test]
fn those_in_it_are_given_the_effects_once_it_has_waited() {
    let (mut game, id, other) = pair(9.0);
    breaks(&mut game, "minecraft:swiftness", id, FLOOR_HIT);
    run(&mut game, 9);
    assert_eq!(speed(&game, id), None);
    run(&mut game, 1);
    assert_eq!(speed(&game, id), Some(899));
    assert_eq!(speed(&game, other), None);
    assert_eq!(cloud(&game).unwrap().radius, 3.0 - 0.005 - 0.5);
    // The player ticks after the cloud. Again 20 ticks later, and not sooner.
    run(&mut game, 19);
    assert_eq!(speed(&game, id), Some(880));
    run(&mut game, 1);
    assert_eq!(speed(&game, id), Some(899));
}

#[test]
fn it_goes_when_used_up() {
    let (mut game, id, _) = pair(0.0);
    breaks(&mut game, "minecraft:swiftness", id, FLOOR_HIT);
    // Two of them each time, a block of radius: gone at the third look, 20 ticks apart.
    run(&mut game, 49);
    assert!(cloud(&game).is_some());
    run(&mut game, 1);
    assert!(cloud(&game).is_none());
}

#[test]
fn left_alone_it_shrinks_away() {
    let (mut game, id, _) = pair(9.0);
    game.players.get_mut(&id).unwrap().player.position = [20.0, FLOOR, 0.5];
    breaks(&mut game, "minecraft:swiftness", id, FLOOR_HIT);
    run(&mut game, 500);
    assert!(cloud(&game).is_some());
    run(&mut game, 12);
    assert!(cloud(&game).is_none());
}

#[test]
fn each_use_may_take_from_the_duration() {
    let (mut game, id, _) = pair(9.0);
    let line = format!(
        "summon area_effect_cloud 0.5 {FLOOR} 0.5 {{WaitTime:0,Duration:100,DurationOnUse:-100,potion_contents:\"minecraft:swiftness\"}}"
    );
    game.run_console(&line, true);
    run(&mut game, 4);
    assert!(cloud(&game).is_some());
    run(&mut game, 1);
    assert_eq!(speed(&game, id), Some(3599));
    assert!(cloud(&game).is_none());
}

#[test]
fn only_the_living_within_its_radius_are_given() {
    for (mode, health, x, y, given) in [
        (GameType::Survival, 10.0, 2.9, 0.0, true),
        (GameType::Survival, 10.0, 3.1, 0.0, false),
        (GameType::Survival, 10.0, -2.9, 0.0, true),
        (GameType::Survival, 10.0, 0.0, 0.4, true),
        (GameType::Survival, 10.0, 0.0, 0.6, false),
        (GameType::Spectator, 10.0, 0.0, 0.0, false),
        (GameType::Survival, 0.0, 0.0, 0.0, false),
    ] {
        let (mut game, id, other) = pair(9.0);
        breaks(&mut game, "minecraft:swiftness", id, FLOOR_HIT);
        // Nobody else in it, who would shrink it first.
        game.players.get_mut(&id).unwrap().player.position = [20.0, FLOOR, 0.5];
        let player = &mut game.players.get_mut(&other).unwrap().player;
        (player.game_mode, player.health) = (mode, health);
        player.position = [AT[0] + x, AT[1] + y, AT[2]];
        run(&mut game, 10);
        assert_eq!(speed(&game, other).is_some(), given, "{x} {y} {health}");
    }
}

/// Half of an instant effect, away from the middle, in the name of the cloud.
#[test]
fn harm_is_halved_and_creatures_are_reached() {
    let (mut game, id, other) = pair(2.0);
    game.run_console(&format!("summon cow -0.5 {FLOOR} 0.5 {{NoAI:1b}}"), true);
    advance(&mut game, &[]);
    let cow = game.mobs().iter().next().unwrap().id;
    breaks(&mut game, "minecraft:harming", id, FLOOR_HIT);
    run(&mut game, 9);
    packets(&mut game, other);
    run(&mut game, 1);
    assert_eq!(game.players[&other].player.health, 7.0);
    let health = game.entities.store.get_mut::<Mob>(cow).unwrap().health;
    assert_eq!(health, 7.0);
    let pushed = packets(&mut game, other).iter().any(|packet| {
        matches!(packet, Clientbound::SetEntityMotion(motion)
            if motion.entity_id.0 == other && motion.movement.x > 0.0)
    });
    assert!(pushed);
}

#[test]
fn a_cloud_which_gives_nothing_shrinks_no_further() {
    let (mut game, _, _) = pair(9.0);
    let line = format!("summon area_effect_cloud 0.5 {FLOOR} 0.5 {{WaitTime:0,RadiusOnUse:-1f}}");
    game.run_console(&line, true);
    run(&mut game, 10);
    assert_eq!(cloud(&game).unwrap().radius, 3.0);
}

/// Its colour at its appearance, then the end of its wait and its radius.
#[test]
fn the_client_is_told_its_colour_its_wait_and_its_radius() {
    let (mut game, id, _) = pair(9.0);
    game.players.get_mut(&id).unwrap().player.position = [8.5, FLOOR, 0.5];
    breaks(&mut game, "minecraft:swiftness", id, FLOOR_HIT);
    let color =
        crate::game::potions::contents_of(Some(&Tag::String("minecraft:swiftness".into()))).color();
    let of = cloud(&game).unwrap().id;
    let told = |game: &mut Game| {
        let mut values = Vec::new();
        for packet in packets(game, id) {
            if let Clientbound::SetEntityData(data) = packet
                && data.entity_id == of
            {
                values.extend(data.values);
            }
        }
        values
    };
    let first = told(&mut game);
    assert_eq!(first, [(10, particle(color | !0x00FF_FFFF))]);
    run(&mut game, 1);
    assert_eq!(told(&mut game), [(9, EntityValue::Boolean(true))]);
    run(&mut game, 8);
    assert_eq!(told(&mut game), []);
    run(&mut game, 1);
    let ended = [
        (8, EntityValue::Float(2.995)),
        (9, EntityValue::Boolean(false)),
    ];
    assert_eq!(told(&mut game), ended);
    run(&mut game, 1);
    let shrunk = [(8, EntityValue::Float(2.995 - 0.005))];
    assert_eq!(told(&mut game), shrunk);
}

#[test]
fn a_thrown_lingering_potion_leaves_a_cloud_and_is_heard() {
    let (mut game, id) = world(GameType::Survival, &[]);
    advance(&mut game, &[]);
    crate::game::breaking::tests::hold(&mut game, id, 0, "minecraft:lingering_potion", None);
    let playing = game.players.get_mut(&id).unwrap();
    (playing.loading, playing.player.pitch) = (0, 90.0);
    packets(&mut game, id);
    let input = crate::game::Input::UseItem {
        sequence: 1,
        offhand: false,
        rotation: [0.0, 90.0],
    };
    game.input(id, input).unwrap();
    let thrown = game.thrown().iter().next().unwrap();
    assert_eq!(thrown.kind, EntityType::LINGERING_POTION);
    // As heavy as a splash potion.
    let fallen = (thrown.velocity[1] - 0.05) * f64::from(0.99_f32);
    assert_eq!(thrown.next_movement()[1], fallen);
    let sound = i32::from(SoundEvent::ENTITY_LINGERING_POTION_THROW.id());
    assert!(packets(&mut game, id).iter().any(|packet| matches!(
        packet,
        Clientbound::Sound(heard) if heard.sound.registered() == Some(sound) && heard.source.0 == 6
    )));
    run(&mut game, 20);
    // It holds no potion: nothing is left.
    assert!(cloud(&game).is_none() && game.thrown().is_empty());
    let line = format!(
        "summon lingering_potion 0.5 {} 0.5 {{Item:{{id:\"minecraft:lingering_potion\",count:1,components:{{\"minecraft:potion_contents\":\"minecraft:swiftness\"}}}},Motion:[0.0d,-1.0d,0.0d]}}",
        FLOOR + 2.0
    );
    game.run_console(&line, true);
    run(&mut game, 5);
    assert!(cloud(&game).is_some());
}

/// Its owner is credited, and with `pvp` off their cloud hurts nobody else.
#[test]
fn a_cloud_hurts_in_the_name_of_its_owner() {
    for pvp in [true, false] {
        let (mut game, id, other) = pair(1.0);
        game.run_console(&format!("gamerule pvp {pvp}"), true);
        breaks(&mut game, "minecraft:harming", id, FLOOR_HIT);
        run(&mut game, 10);
        let them = &game.players[&other];
        assert_eq!(them.player.health < 10.0, pvp);
        let credited = them.damage.credit.map(|(by, _)| by);
        assert_eq!(credited, pvp.then_some(id));
    }
}

#[test]
fn an_endless_cloud_is_given_no_end_by_its_use() {
    let (mut game, _, _) = pair(9.0);
    let line = format!(
        "summon area_effect_cloud 0.5 {FLOOR} 0.5 {{WaitTime:0,DurationOnUse:-100,potion_contents:\"minecraft:swiftness\"}}"
    );
    game.run_console(&line, true);
    run(&mut game, 5);
    assert_eq!(cloud(&game).map(|one| one.duration), Some(-1));
}

#[test]
fn a_colour_of_its_own_is_told_opaque() {
    let (mut game, _, _) = pair(9.0);
    let line = format!(
        "summon area_effect_cloud 0.5 {FLOOR} 0.5 {{potion_contents:{{custom_color:1193046}}}}"
    );
    game.run_console(&line, true);
    let shown = (10, particle(0xFF12_3456_u32 as i32));
    assert!(data(cloud(&game).unwrap()).contains(&shown));
}
