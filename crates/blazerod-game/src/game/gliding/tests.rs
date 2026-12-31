use crate::game::dispensers::tests::stack;
use crate::rocket::Rocket;
use blazerod_data::Item;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::{EntityValue, Pose};
use blazerod_protocol::play::serverbound::Direction;
use blazerod_protocol::play::serverbound::PlayerCommandAction;
use blazerod_world::save::GameType;

use super::*;
use crate::entity_data::FALL_FLYING;
use crate::game::Input;
use crate::game::movement::tests::{FLOOR, advance, arrive, packets, world};

/// Puts `item`, worn by `damage`, in the armor slot of the chest.
fn wear_on_chest(game: &mut Game, id: i32, item: Item, damage: i32) {
    let mut components = Compound::new();
    components.insert("minecraft:damage", Tag::Int(damage));
    let mut raw = Compound::new();
    if damage > 0 {
        raw.insert("components", Tag::Compound(components));
    }
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.inventory_mut().slots[38] = Slot::Stack(Stack::new(item, 1, raw));
}

/// A player high in the air, an elytra on their back.
fn flyer() -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    advance(&mut game, &[]);
    wear_on_chest(&mut game, id, Item::ELYTRA, 0);
    let playing = game.players.get_mut(&id).unwrap();
    playing.loading = 0;
    playing.player.position = [0.5, FLOOR + 60.0, 0.5];
    playing.player.on_ground = false;
    advance(&mut game, &[]);
    (game, id)
}

fn ask(game: &mut Game, id: i32) {
    let command = Input::Command(PlayerCommandAction::StartFallFlying);
    game.input(id, command).unwrap();
    advance(game, &[]);
}

fn run(game: &mut Game, ticks: usize) {
    for _ in 0..ticks {
        advance(game, &[]);
    }
}

fn worn_of(game: &Game, id: i32) -> i32 {
    match &game.players[&id].player.inventory().slots[38] {
        Slot::Stack(stack) => stack.durability().unwrap().0,
        _ => panic!("no elytra"),
    }
}

#[test]
fn an_elytra_glides_and_the_body_lies_flat() {
    let (mut game, id) = flyer();
    ask(&mut game, id);
    let playing = &game.players[&id];
    assert!(playing.gliding());
    assert_eq!(playing.body.pose, Pose::FallFlying);
    assert_eq!(playing.size().height, 0.6);
}

#[test]
fn no_glide_without_wings_on_the_ground_in_water_or_floating() {
    let cases: [fn(&mut Game, i32); 6] = [
        |game, id| wear_on_chest(game, id, Item::STICK, 0),
        |game, id| wear_on_chest(game, id, Item::ELYTRA, 431),
        |game, id| game.players.get_mut(&id).unwrap().player.on_ground = true,
        |game, id| game.players.get_mut(&id).unwrap().body.wet.water = true,
        |game, id| game.players.get_mut(&id).unwrap().player.abilities.flying = true,
        |game, _| {
            game.run_console("effect give @a levitation 100", true);
        },
    ];
    for (n, case) in cases.into_iter().enumerate() {
        let (mut game, id) = flyer();
        case(&mut game, id);
        game.players.get_mut(&id).unwrap().start_gliding();
        assert!(!game.players[&id].gliding(), "case {n}");
    }
}

#[test]
fn a_glide_wears_the_wings_every_second_and_stops_before_they_break() {
    let (mut game, id) = flyer();
    ask(&mut game, id);
    run(&mut game, 17);
    assert_eq!(worn_of(&game, id), 0);
    run(&mut game, 3);
    assert_eq!(worn_of(&game, id), 1);
    run(&mut game, 20);
    assert_eq!(worn_of(&game, id), 2);
    wear_on_chest(&mut game, id, Item::ELYTRA, 430);
    run(&mut game, 45);
    assert_eq!(worn_of(&game, id), 431);
    assert!(!game.players[&id].gliding());
}

#[test]
fn a_glide_ends_on_the_ground_and_when_the_wings_are_taken_off() {
    let (mut game, id) = flyer();
    ask(&mut game, id);
    game.players.get_mut(&id).unwrap().player.on_ground = true;
    run(&mut game, 1);
    assert!(!game.players[&id].gliding());

    let (mut game, id) = flyer();
    ask(&mut game, id);
    game.players
        .get_mut(&id)
        .unwrap()
        .player
        .inventory_mut()
        .slots[38] = Slot::Empty;
    run(&mut game, 1);
    assert!(!game.players[&id].gliding());
}

#[test]
fn a_level_glide_forgets_the_fall_and_a_dive_keeps_it() {
    let (mut game, id) = flyer();
    ask(&mut game, id);
    let playing = game.players.get_mut(&id).unwrap();
    (playing.player.fall_distance, playing.body.velocity) = (30.0, [0.0, -0.4, 1.0]);
    game.tick_gliding();
    assert_eq!(game.players[&id].player.fall_distance, 1.0);
    let playing = game.players.get_mut(&id).unwrap();
    (playing.player.fall_distance, playing.body.velocity) = (30.0, [0.0, -0.6, 1.0]);
    game.tick_gliding();
    assert_eq!(game.players[&id].player.fall_distance, 30.0);
}

#[test]
fn a_wall_hurts_by_the_speed_lost_on_it() {
    let (mut game, id) = flyer();
    ask(&mut game, id);
    let y = FLOOR as i32 + 55;
    game.run_console(&format!("fill -2 {y} 2 2 {} 2 stone", y + 10), true);
    let before = game.players[&id].player.health;
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.position = [0.5, FLOOR + 60.0, 0.5];
    playing.body.velocity = [0.0, 0.0, 1.5];
    run(&mut game, 1);
    let lost = before - game.players[&id].player.health;
    // Ten times the speed lost, less three: about 1.49 blocks a tick.
    assert!(lost > 11.0 && lost < 12.5, "{lost}");
    assert_eq!(crash(0.3), None);
    assert_eq!(crash(0.5), Some(2.0));
}

#[test]
fn a_glider_may_move_farther_in_a_packet() {
    for glides in [false, true] {
        let (mut game, id) = flyer();
        if glides {
            ask(&mut game, id);
        }
        let from = game.players[&id].player.position;
        let to = [from[0], from[1], from[2] + 14.0];
        let input = Input::Move {
            position: Some(to),
            rotation: None,
            on_ground: false,
        };
        game.input(id, input).unwrap();
        assert_eq!(game.players[&id].player.position == to, glides);
    }
}

#[test]
fn a_tick_of_glide() {
    let close = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1.0e-4);
    // Level: a quarter of the gravity, a tenth of which turns into speed ahead.
    let level = glide([0.0, 0.0, 1.0], 0.0, 0.0, 0.08);
    assert!(close(level, [0.0, -0.01764, 0.991_782]), "{level:?}");
    // Nose up at 30 degrees: speed turns into height.
    let up = glide([0.0, 0.0, 1.0], 0.0, -30.0, 0.08);
    assert!(close(up, [0.0, 0.030_989, 0.974_52]), "{up:?}");
    // Looking west takes the speed round.
    let turned = glide([0.0, 0.0, 1.0], 90.0, 0.0, 0.08);
    assert!(turned[0] < -0.09 && turned[2] < 0.9, "{turned:?}");
}

#[test]
fn others_see_the_glide_and_a_refusal_is_answered() {
    let (mut game, friend) = world(GameType::Survival, &[]);
    let id = arrive(&mut game, GameType::Survival, 2);
    run(&mut game, 3);
    wear_on_chest(&mut game, id, Item::ELYTRA, 0);
    let playing = game.players.get_mut(&id).unwrap();
    playing.loading = 0;
    playing.player.position = [0.5, FLOOR + 3.0, 0.5];
    playing.player.on_ground = false;
    packets(&mut game, friend);
    ask(&mut game, id);
    // A player is told of every other tick.
    run(&mut game, 2);
    let seen = packets(&mut game, friend);
    let flags = format!("{:?}", EntityValue::Byte(FALL_FLYING as i8));
    let told = |packets: &[Clientbound]| {
        packets.iter().any(|packet| {
            matches!(packet, Clientbound::SetEntityData(data)
                if data.entity_id == id && format!("{data:?}").contains(&flags))
        })
    };
    assert!(told(&seen), "{seen:?}");

    let (mut game, id) = flyer();
    wear_on_chest(&mut game, id, Item::STICK, 0);
    packets(&mut game, id);
    ask(&mut game, id);
    let answered = packets(&mut game, id);
    assert!(answered.iter().any(|packet| matches!(packet,
        Clientbound::SetEntityData(data) if data.entity_id == id)));
}

#[test]
fn wings_go_through_vines() {
    let (mut game, id) = flyer();
    let [x, y, z] = [0, FLOOR as i32 + 60, 0];
    game.run_console(&format!("setblock {x} {y} {z} vine[north=true]"), true);
    assert!(game.players[&id].climbing(&game.chunks));
    ask(&mut game, id);
    assert!(!game.players[&id].climbing(&game.chunks));
}

#[test]
fn a_glider_is_not_kicked_for_floating() {
    let (mut game, id) = flyer();
    ask(&mut game, id);
    for _ in 0..100 {
        let at = game.players[&id].player.position;
        let input = Input::Move {
            position: Some([at[0], at[1], at[2] + 0.3]),
            rotation: None,
            on_ground: false,
        };
        game.input(id, input).unwrap();
        advance(&mut game, &[]);
        game.input(id, Input::TickEnd).unwrap();
        let out = packets(&mut game, id);
        assert!(!out.iter().any(|p| matches!(p, Clientbound::Disconnect(_))));
    }
    assert!(game.players[&id].gliding());
}

/// Puts `count` rockets in a hand of the player, of one blast if asked.
fn rockets(game: &mut Game, id: i32, offhand: bool, count: i32, blasts: bool) {
    let blast = if blasts {
        ",components:{fireworks:{explosions:[{shape:'star',colors:[1]}]}}"
    } else {
        ""
    };
    let text = format!("{{id:'firework_rocket',count:1{blast}}}");
    let playing = game.players.get_mut(&id).unwrap();
    let slot = playing.hand_slot(offhand);
    playing.player.inventory_mut().slots[slot] = Slot::Stack(stack(&text).with_count(count));
}

fn light(game: &mut Game, id: i32, offhand: bool) {
    let input = Input::UseItem {
        sequence: 1,
        offhand,
        rotation: [0.0, 0.0],
    };
    game.input(id, input).unwrap();
    advance(game, &[]);
}

fn lit(game: &Game) -> Vec<&Rocket> {
    game.entities.store.of::<Rocket>().iter().collect()
}

fn hand_count(game: &mut Game, id: i32) -> i32 {
    let playing = game.players.get_mut(&id).unwrap();
    playing.held(false).map_or(0, |one| one.count)
}

/// Where the rocket is from the player.
fn aside(game: &Game, id: i32) -> [f64; 3] {
    let at = game.players[&id].player.position;
    let rocket = lit(game)[0].position;
    std::array::from_fn(|a| rocket[a] - at[a])
}

#[test]
fn a_rocket_used_in_a_glide_pushes_and_stays_with_the_glider() {
    let (mut game, id) = flyer();
    ask(&mut game, id);
    rockets(&mut game, id, false, 3, false);
    packets(&mut game, id);
    light(&mut game, id, false);
    run(&mut game, 2);
    assert_eq!(hand_count(&mut game, id), 2);
    let speed = game.players[&id].body.velocity[2];
    assert!(speed > 1.2, "{speed}");
    assert_eq!(lit(&game).len(), 1);
    assert!(close(aside(&game, id), [-0.492_404, 0.0, 0.086_824]));
    let rocket = lit(&game)[0].id;
    let sent = packets(&mut game, id);
    assert!(sent.iter().any(|packet| matches!(packet,
        Clientbound::SetEntityData(data) if data.entity_id == rocket
            && data.values.contains(&(9, EntityValue::OptionalUnsignedInt(Some(id)))))));
    // The client pushes itself: it is told no velocity.
    assert!(!sent.iter().any(|packet| matches!(packet,
        Clientbound::SetEntityMotion(motion) if motion.entity_id == id)));
    // It follows a player put elsewhere.
    game.players.get_mut(&id).unwrap().player.position[0] += 3.0;
    run(&mut game, 1);
    assert!(close(aside(&game, id), [-0.492_404, 0.0, 0.086_824]));
    // Once on the ground it pushes no more, and goes on following.
    game.players.get_mut(&id).unwrap().player.on_ground = true;
    run(&mut game, 1);
    let speed = game.players[&id].body.velocity[2];
    run(&mut game, 1);
    assert!(game.players[&id].body.velocity[2] < speed);
    assert!(close(aside(&game, id), [0.0; 3]));
}

#[test]
fn a_rocket_in_the_other_hand_alone_is_held_on_that_side() {
    let (mut game, id) = flyer();
    ask(&mut game, id);
    rockets(&mut game, id, true, 2, false);
    light(&mut game, id, true);
    run(&mut game, 1);
    assert!(close(aside(&game, id), [0.492_404, 0.0, 0.086_824]));
}

#[test]
fn a_rocket_pushes_nobody_who_does_not_glide_and_a_block_launches_none() {
    let (mut game, id) = flyer();
    rockets(&mut game, id, false, 3, false);
    light(&mut game, id, false);
    assert_eq!((lit(&game).len(), hand_count(&mut game, id)), (0, 3));
    // In a glide, the use on a block is left to the use of the item.
    ask(&mut game, id);
    let [x, y, z] = [0, FLOOR as i32 + 59, 0];
    game.run_console(&format!("setblock {x} {y} {z} stone"), true);
    let input = Input::UseItemOn {
        position: BlockPos { x, y, z },
        face: Direction::Up,
        cursor: [0.5, 1.0, 0.5],
        sequence: 2,
        offhand: false,
    };
    game.input(id, input).unwrap();
    advance(&mut game, &[]);
    assert_eq!((lit(&game).len(), hand_count(&mut game, id)), (0, 3));
}

#[test]
fn a_rocket_with_a_blast_hurts_the_glider_in_full_when_its_time_is_over() {
    let (mut game, id) = flyer();
    ask(&mut game, id);
    rockets(&mut game, id, false, 1, true);
    light(&mut game, id, false);
    // The last of the stack still pushes.
    assert_eq!((lit(&game).len(), hand_count(&mut game, id)), (1, 0));
    let before = game.players[&id].player.health;
    run(&mut game, 40);
    assert!(lit(&game).is_empty());
    assert_eq!(before - game.players[&id].player.health, 7.0);
}

#[test]
fn a_rocket_lets_go_of_a_dead_glider() {
    let (mut game, id) = flyer();
    ask(&mut game, id);
    rockets(&mut game, id, false, 1, false);
    light(&mut game, id, false);
    game.players.get_mut(&id).unwrap().player.health = 0.0;
    run(&mut game, 1);
    assert_eq!(lit(&game)[0].attached, Some(0));
}

#[test]
fn a_creative_glider_keeps_the_rockets() {
    let (mut game, id) = flyer();
    ask(&mut game, id);
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.abilities.instabuild = true;
    rockets(&mut game, id, false, 3, false);
    light(&mut game, id, false);
    assert_eq!((lit(&game).len(), hand_count(&mut game, id)), (1, 3));
}
