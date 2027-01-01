use blazerod_data::properties::{EXTENDED, HINGE, LIT, OPEN, POWERED};
use blazerod_data::{BlockState, EntityType, Item, SoundEvent};
use blazerod_nbt::Compound;
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::EntityKind;
use blazerod_protocol::play::serverbound::PlayerCommandAction;
use blazerod_world::save::{GameType, Spawn};

use crate::collision::BlockView;
use crate::entities::Entity;
use crate::game::explosion::Interaction;
use crate::game::movement::View;
use crate::game::movement::tests::{FLOOR, SPAWN, advance, arrive, arrive_as, go, packets, world};
use crate::game::place::tests::click;
use crate::game::{Game, Input};
use crate::inventory::{Slot, Stack};
use crate::player::{JoinRules, Player};
use crate::wind_charge::WindCharge;

/// A player on the floor, four charges in hand, looking `pitch` degrees down.
fn holder(mode: GameType, pitch: f32) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    advance(&mut game, &[]);
    let playing = game.players.get_mut(&id).unwrap();
    let slot = playing.hand_slot(false);
    let four = Stack::new(Item::WIND_CHARGE, 4, Compound::new());
    playing.player.inventory_mut().slots[slot] = Slot::Stack(four);
    playing.loading = 0;
    playing.player.pitch = pitch;
    packets(&mut game, id);
    (game, id)
}

fn throw(game: &mut Game, id: i32) {
    let pitch = game.players[&id].player.pitch;
    let input = Input::UseItem {
        sequence: 1,
        offhand: false,
        rotation: [0.0, pitch],
    };
    game.input(id, input).unwrap();
    advance(game, &[]);
}

fn flying(game: &Game) -> Vec<&WindCharge> {
    game.entities.store.of::<WindCharge>().iter().collect()
}

fn count(game: &mut Game, id: i32) -> i32 {
    let playing = game.players.get_mut(&id).unwrap();
    playing.held(false).map_or(0, |one| one.count)
}

#[test]
fn a_charge_thrown_flies_straight_and_cools_the_hand_down() {
    let (mut game, id) = holder(GameType::Survival, -60.0);
    packets(&mut game, id);
    throw(&mut game, id);
    assert_eq!(count(&mut game, id), 3);
    let first = flying(&game)[0].velocity;
    let speed = first.iter().map(|v| v * v).sum::<f64>().sqrt();
    assert!((speed - 1.5).abs() < 0.2, "{speed}");
    assert!(first[1] > 1.0 && first[2] > 0.6, "{first:?}");
    let sent = packets(&mut game, id);
    assert!(sent.iter().any(|packet| matches!(packet,
        Clientbound::AddEntity(add)
            if add.kind == EntityKind(EntityType::WIND_CHARGE) && add.data == VarInt(id))));
    // Within the half second, nothing more leaves the hand.
    throw(&mut game, id);
    assert_eq!((count(&mut game, id), flying(&game).len()), (3, 1));
    // No gravity and no drag.
    assert_eq!(flying(&game)[0].velocity, first);
    for _ in 0..10 {
        advance(&mut game, &[]);
    }
    throw(&mut game, id);
    assert_eq!(count(&mut game, id), 2);
}

#[test]
fn a_charge_thrown_at_the_feet_lifts_the_thrower_without_harm_and_forgives_the_fall() {
    let (mut game, id) = holder(GameType::Survival, 90.0);
    let health = game.players[&id].player.health;
    throw(&mut game, id);
    // From the eyes to the floor in its second tick.
    advance(&mut game, &[]);
    let sent = packets(&mut game, id);
    assert!(flying(&game).is_empty());
    let playing = &game.players[&id];
    assert_eq!(playing.player.health, health);
    assert_eq!(playing.damage.impulse, Some(playing.player.position));
    assert!(playing.damage.grace > 30, "{}", playing.damage.grace);
    let lift = sent.iter().find_map(|packet| match packet {
        Clientbound::AddEntityMotion(motion) if motion.entity_id == VarInt(id) => {
            Some(format!("{:?}", motion.impulse))
        }
        _ => None,
    });
    assert!(lift.is_some(), "{sent:?}");
    assert!(
        playing.body.velocity[1] > 0.5,
        "{:?}",
        playing.body.velocity
    );
    let burst = sent.iter().find_map(|packet| match packet {
        Clientbound::Explode(burst) => Some(burst),
        _ => None,
    });
    let burst = burst.unwrap();
    assert_eq!(burst.radius, 1.2);
    // A quarter of a block off the face it met.
    assert!(
        (burst.center.y - FLOOR - 0.25).abs() < 1e-9,
        "{}",
        burst.center.y
    );
    let sound = i32::from(SoundEvent::ENTITY_WIND_CHARGE_WIND_BURST.id());
    assert!(format!("{:?}", burst.sound).contains(&sound.to_string()));
    // The floor stands.
    let below = [SPAWN[0] as i32, FLOOR as i32 - 1, SPAWN[2] as i32];
    let [x, y, z] = below;
    assert!(!View::new(&game.chunks).block_state(x, y, z).unwrap().air());
}

#[test]
fn a_creative_thrower_keeps_the_charge() {
    let (mut game, id) = holder(GameType::Creative, -60.0);
    throw(&mut game, id);
    assert_eq!((count(&mut game, id), flying(&game).len()), (4, 1));
}

#[test]
fn a_charge_hurts_who_it_flies_into_by_one() {
    let (mut game, id) = holder(GameType::Survival, 0.0);
    let friend = arrive(&mut game, GameType::Survival, 2);
    for _ in 0..3 {
        advance(&mut game, &[]);
    }
    let [x, y, z] = game.players[&id].player.position;
    game.players.get_mut(&friend).unwrap().player.position = [x, y, z + 4.0];
    throw(&mut game, id);
    for _ in 0..4 {
        advance(&mut game, &[]);
    }
    assert!(flying(&game).is_empty());
    assert_eq!(game.players[&friend].player.health, 19.0);
    let by = game.players[&friend].damage.credit.map(|(by, _)| by);
    assert_eq!(by, Some(id));
    assert!(game.players[&friend].damage.impulse.is_some());
}

#[test]
fn a_burst_leaves_items_and_charges_where_they_are_and_needs_no_throw() {
    let (mut game, id) = holder(GameType::Survival, -90.0);
    let at = game.players[&id].player.position;
    let near = [at[0] + 0.5, at[1] + 0.5, at[2]];
    let stack = Stack::new(Item::STICK, 1, Compound::new());
    game.spawn_item(near, stack);
    let velocity = item_velocity(&game);
    let before = game.players[&id].body.velocity[1];
    game.wind_burst([at[0], at[1] + 0.2, at[2]]);
    assert_eq!(item_velocity(&game), velocity);
    // 0.2 off the feet, of a radius of 1.2, pushed 1.22 times as far.
    let lift = game.players[&id].body.velocity[1] - before;
    let expected = (1.0 - 0.2 / 2.4) * f64::from(1.22_f32);
    assert!((lift - expected).abs() < 1e-6, "{lift}");
}

fn item_velocity(game: &Game) -> [f64; 3] {
    let found = game.entities.store.entities().find_map(|one| match one {
        Entity::Item(item) => Some(item.velocity),
        _ => None,
    });
    found.unwrap()
}

#[test]
fn a_charge_is_kept_with_its_chunk() {
    let (mut game, id) = holder(GameType::Survival, -60.0);
    throw(&mut game, id);
    let charge = flying(&game)[0];
    let saved = charge.save();
    let back = WindCharge::load(charge.id, &saved, 7).unwrap();
    assert_eq!(
        (back.position, back.velocity, back.owner, back.uuid),
        (charge.position, charge.velocity, charge.owner, charge.uuid)
    );
}

/// Up `height` blocks from where it is, then back to the floor.
fn leap(game: &mut Game, id: i32, height: f64) {
    let [x, y, z] = game.players[&id].player.position;
    go(game, id, [x, y + height, z], false);
    go(game, id, [x, FLOOR, z], true);
    advance(game, &[]);
}

#[test]
fn who_threw_at_the_feet_falls_without_harm_down_to_there() {
    let (mut game, id) = holder(GameType::Survival, 90.0);
    let health = game.players[&id].player.health;
    throw(&mut game, id);
    advance(&mut game, &[]);
    leap(&mut game, id, 8.0);
    assert_eq!(game.players[&id].player.health, health);
    // Without a charge, the same fall hurts.
    for _ in 0..60 {
        advance(&mut game, &[]);
    }
    leap(&mut game, id, 8.0);
    assert!(game.players[&id].player.health < health);
}

#[test]
fn a_charge_takes_the_speed_of_who_throws_it() {
    let (mut game, id) = holder(GameType::Creative, 0.0);
    game.players.get_mut(&id).unwrap().known_movement = [0.5, 0.0, 0.0];
    throw(&mut game, id);
    let along = flying(&game)[0].velocity[0];
    assert!((along - 0.5).abs() < 0.1, "{along}");
}

#[test]
fn a_charge_hurts_a_creature_by_one() {
    let (mut game, id) = holder(GameType::Survival, 15.0);
    let [x, y, z] = game.players[&id].player.position;
    let line = format!("summon pig {x} {y} {} {{NoAI:1b}}", z + 4.0);
    game.run_console(&line, false);
    let pig = game.mobs().iter().last().unwrap();
    let (pig, health) = (pig.id, pig.health);
    throw(&mut game, id);
    for _ in 0..4 {
        advance(&mut game, &[]);
    }
    assert!(flying(&game).is_empty());
    assert_eq!(game.mobs().get(pig).unwrap().health, health - 1.0);
}

/// A player up in the air over `block`, forgiven since a burst whose grace is over.
fn forgiven(block: Option<&str>) -> (Game, i32, [f64; 3]) {
    let (mut game, id) = holder(GameType::Survival, 0.0);
    let [x, _, z] = game.players[&id].player.position;
    if let Some(block) = block {
        let [x, z] = [x.floor(), z.floor()];
        let line = format!("setblock {x} {} {z} {block}", FLOOR + 4.0);
        game.run_console(&line, false);
    }
    let at = [x, FLOOR + 6.0, z];
    let playing = game.players.get_mut(&id).unwrap();
    playing.place(at);
    (playing.damage.impulse, playing.damage.grace) = (Some(at), 0);
    (game, id, at)
}

/// Whether it still is after a movement to `down` blocks under `at`.
fn still(game: &mut Game, id: i32, at: [f64; 3], down: f64) -> bool {
    go(game, id, [at[0], at[1] - down, at[2]], false);
    advance(game, &[]);
    game.players[&id].damage.impulse.is_some()
}

#[test]
fn a_movement_through_the_air_keeps_what_a_burst_forgave() {
    let (mut game, id, at) = forgiven(None);
    assert!(still(&mut game, id, at, 0.5));
}

#[test]
fn liquids_and_what_holds_the_feet_end_what_a_burst_forgave() {
    for block in [
        "water",
        "lava",
        "cobweb",
        "ladder",
        "sweet_berry_bush[age=1]",
    ] {
        let (mut game, id, at) = forgiven(Some(block));
        assert!(!still(&mut game, id, at, 1.5), "{block}");
    }
}

#[test]
fn a_glide_ends_what_a_burst_forgave_once_the_grace_is_over() {
    for (grace, kept) in [(0, false), (30, true)] {
        let (mut game, id, at) = forgiven(None);
        let playing = game.players.get_mut(&id).unwrap();
        playing.damage.grace = grace;
        let wings = Stack::new(Item::ELYTRA, 1, Compound::new());
        playing.player.inventory_mut().slots[38] = Slot::Stack(wings);
        advance(&mut game, &[]);
        let command = Input::Command(PlayerCommandAction::StartFallFlying);
        game.input(id, command).unwrap();
        assert_eq!(still(&mut game, id, at, 0.5), kept, "{grace}");
    }
}

#[test]
fn creative_and_a_spectator_end_what_a_burst_forgave() {
    let (mut game, id, _) = forgiven(None);
    game.run_console("gamemode creative @a", false);
    assert_eq!(game.players[&id].damage.impulse, None);

    let (mut game, id, at) = forgiven(None);
    game.run_console("gamemode spectator @a", false);
    assert!(!still(&mut game, id, at, 0.5));
    // Nor does a burst forgive them anything.
    let playing = &game.players[&id];
    game.wind_burst(playing.player.position);
    assert_eq!(game.players[&id].damage.impulse, None);
}

#[test]
fn an_ender_pearl_ends_what_a_burst_forgave() {
    let (mut game, id) = holder(GameType::Survival, 90.0);
    throw(&mut game, id);
    advance(&mut game, &[]);
    assert!(game.players[&id].damage.impulse.is_some());
    let playing = game.players.get_mut(&id).unwrap();
    let slot = playing.hand_slot(false);
    let pearl = Stack::new(Item::ENDER_PEARL, 1, Compound::new());
    playing.player.inventory_mut().slots[slot] = Slot::Stack(pearl);
    throw(&mut game, id);
    for _ in 0..3 {
        advance(&mut game, &[]);
    }
    assert_eq!(game.players[&id].damage.impulse, None);
}

#[test]
fn a_burst_throws_a_creature_and_tells_a_player_how_far() {
    let (mut game, id) = holder(GameType::Survival, 0.0);
    let [x, y, z] = game.players[&id].player.position;
    game.run_console(&format!("summon pig {x} {y} {z} {{NoAI:1b}}"), false);
    advance(&mut game, &[]);
    let pig = game.mobs().iter().last().unwrap().id;
    let before = game.mobs().get(pig).unwrap().velocity[1];
    packets(&mut game, id);
    game.wind_burst([x, y + 0.2, z]);
    let lift = game.mobs().get(pig).unwrap().velocity[1] - before;
    assert!(lift > 0.9, "{lift}");
    // 0.2 off the feet, of a radius of 1.2, pushed 1.22 times as far.
    let told = packets(&mut game, id)
        .into_iter()
        .find_map(|packet| match packet {
            Clientbound::AddEntityMotion(motion) if motion.entity_id == VarInt(id) => {
                Some(motion.impulse.y)
            }
            _ => None,
        })
        .unwrap();
    let expected = (1.0 - 0.2 / 2.4) * f64::from(1.22_f32);
    assert!((told - expected).abs() < 1e-3, "{told}");
}

#[test]
fn an_explosion_which_is_no_charge_ends_the_grace() {
    let (mut game, id) = holder(GameType::Survival, 0.0);
    let [x, y, z] = game.players[&id].player.position;
    let playing = game.players.get_mut(&id).unwrap();
    (playing.damage.impulse, playing.damage.grace) = (Some([x, y, z]), 30);
    game.explode([x + 2.0, y, z], 1.0, Interaction::None);
    assert_eq!(game.players[&id].damage.grace, 0);
}

#[test]
fn a_charge_bursts_thirty_blocks_over_the_world() {
    let (mut game, id) = holder(GameType::Creative, -90.0);
    let [x, _, z] = game.players[&id].player.position;
    // The world ends at 319.
    game.players.get_mut(&id).unwrap().place([x, 340.0, z]);
    advance(&mut game, &[]);
    throw(&mut game, id);
    assert_eq!(flying(&game).len(), 1);
    for _ in 0..8 {
        advance(&mut game, &[]);
    }
    assert!(flying(&game).is_empty());
}

#[test]
fn a_charge_spares_who_threw_it_while_it_leaves_them() {
    let (mut game, id) = holder(GameType::Survival, 0.0);
    let health = game.players[&id].player.health;
    let slot = game.players.get_mut(&id).unwrap().hand_slot(false);
    game.throw_wind_charge(id, slot);
    // A block and a half on, across its way.
    let playing = game.players.get_mut(&id).unwrap();
    let [x, y, z] = playing.player.position;
    playing.place([x, y, z + 1.0]);
    advance(&mut game, &[]);
    assert_eq!(flying(&game).len(), 1);
    assert_eq!(game.players[&id].player.health, health);
}

/// The state of the block `block` put two cells east of the player, after a burst at it.
fn after_a_burst(block: &str) -> BlockState {
    let (mut game, id) = holder(GameType::Creative, 0.0);
    let [x, y, z] = game.players[&id].player.position;
    let cell = [x.floor() as i32 + 2, y as i32, z.floor() as i32];
    let [a, b, c] = cell;
    // A support for what hangs on the east side.
    game.run_console(&format!("setblock {} {b} {c} stone", a + 1), false);
    game.run_console(&format!("setblock {a} {b} {c} {block}"), false);
    game.wind_burst([f64::from(a) + 0.5, f64::from(b) + 0.5, f64::from(c) + 0.5]);
    View::new(&game.chunks).block_state(a, b, c).unwrap()
}

#[test]
fn a_burst_turns_what_a_hand_turns_and_no_iron() {
    for (block, property) in [
        ("oak_door[half=lower]", OPEN),
        ("copper_door[half=lower]", OPEN),
        ("oak_trapdoor", OPEN),
        ("oak_fence_gate", OPEN),
        ("stone_button[face=wall,facing=west]", POWERED),
        ("lever[face=wall,facing=west]", POWERED),
    ] {
        let after = after_a_burst(block);
        assert_eq!(after.get(property), Some(true), "{block}");
    }
    for block in [
        "iron_door[half=lower]",
        "iron_trapdoor",
        "oak_trapdoor[powered=true]",
        "oak_fence_gate[powered=true]",
        "oak_door[half=lower,powered=true]",
    ] {
        assert_eq!(after_a_burst(block).get(OPEN), Some(false), "{block}");
    }
}

#[test]
fn a_burst_puts_a_candle_out_and_rings_a_bell() {
    let (mut game, id) = holder(GameType::Creative, 0.0);
    let [x, y, z] = game.players[&id].player.position;
    let (a, b, c) = (x.floor() as i32 + 1, y as i32, z.floor() as i32);
    game.run_console(&format!("setblock {a} {b} {c} candle[lit=true]"), false);
    game.run_console(&format!("setblock {a} {b} {} bell", c + 1), false);
    advance(&mut game, &[]);
    packets(&mut game, id);
    game.wind_burst([f64::from(a) + 0.5, f64::from(b) + 0.5, f64::from(c) + 0.5]);
    let candle = View::new(&game.chunks).block_state(a, b, c).unwrap();
    assert_eq!(candle.get(LIT), Some(false));
    advance(&mut game, &[]);
    let sent = packets(&mut game, id);
    assert!(
        sent.iter().any(|p| matches!(p, Clientbound::BlockEvent(_))),
        "{sent:?}"
    );
    let heard = i32::from(SoundEvent::BLOCK_CANDLE_EXTINGUISH.id()).to_string();
    assert!(
        sent.iter().any(
            |p| matches!(p, Clientbound::Sound(s) if format!("{:?}", s.sound).contains(&heard))
        )
    );
}

#[test]
fn a_dispenser_and_an_ominous_spawner_let_charges_go() {
    let (mut game, id) = holder(GameType::Creative, 0.0);
    let [x, y, z] = game.players[&id].player.position;
    let (a, b, c) = (x.floor() as i32, y as i32 + 3, z.floor() as i32);
    let items = "{Items:[{Slot:0b,id:\"minecraft:wind_charge\",count:2}]}";
    game.run_console(
        &format!("setblock {a} {b} {c} dispenser[facing=east]{items}"),
        false,
    );
    packets(&mut game, id);
    game.run_console(&format!("setblock {} {b} {c} redstone_block", a - 1), false);
    for _ in 0..6 {
        advance(&mut game, &[]);
    }
    let heard = i32::from(SoundEvent::ENTITY_WIND_CHARGE_THROW.id()).to_string();
    let sounds = packets(&mut game, id);
    let thrown = sounds.iter().find_map(|packet| match packet {
        Clientbound::Sound(sound) if format!("{:?}", sound.sound).contains(&heard) => Some(sound),
        _ => None,
    });
    let thrown = thrown.expect("heard");
    assert_eq!(thrown.volume, 0.5);
    assert!((0.33..0.5).contains(&thrown.pitch), "{}", thrown.pitch);
    let shot = flying(&game);
    assert_eq!(shot.len(), 1);
    let [dx, dy, dz] = shot[0].velocity;
    assert!(
        (dx - 1.0).abs() < 0.12 && dy.abs() < 0.12 && dz.abs() < 0.12,
        "{dx} {dy} {dz}"
    );
    assert_eq!(shot[0].owner, None);
    // It does not leave quite straight.
    assert!(dy != 0.0 && dz != 0.0 && dx != 1.0, "{dx} {dy} {dz}");
    let below = [f64::from(a) + 0.5, f64::from(b) + 4.0, f64::from(c) + 0.5];
    game.let_go(below, Stack::new(Item::WIND_CHARGE, 1, Compound::new()));
    let down = flying(&game)[1].velocity;
    assert!(down[1] < -0.88 && down[0].abs() < 0.12, "{down:?}");
}

#[test]
fn a_burst_opens_whole_doors_as_a_player_places_them() {
    let (mut game, id) = holder(GameType::Creative, 45.0);
    let [x, _, z] = game.players[&id].player.position;
    let (x, y, z) = (x.floor() as i32, FLOOR as i32, z.floor() as i32 + 2);
    let playing = game.players.get_mut(&id).unwrap();
    let slot = playing.hand_slot(false);
    let doors = Stack::new(Item::OAK_DOOR, 2, Compound::new());
    playing.player.inventory_mut().slots[slot] = Slot::Stack(doors);
    for x in [x, x - 1] {
        click(&mut game, id, [x, y - 1, z], false);
        advance(&mut game, &[]);
    }
    let halves = [[x, y, z], [x, y + 1, z], [x - 1, y, z], [x - 1, y + 1, z]];
    let state =
        |game: &Game, [x, y, z]: [i32; 3]| View::new(&game.chunks).block_state(x, y, z).unwrap();
    for at in halves {
        assert_eq!(state(&game, at).get(OPEN), Some(false), "{at:?}");
    }
    // A double door: one hinge on each side.
    assert_ne!(
        state(&game, halves[0]).get(HINGE),
        state(&game, halves[2]).get(HINGE)
    );
    game.wind_burst([f64::from(x), f64::from(y) + 0.5, f64::from(z) - 0.2]);
    for at in halves {
        assert_eq!(state(&game, at).get(OPEN), Some(true), "{at:?}");
    }
}

#[test]
fn a_gate_turned_by_a_burst_tells_its_neighbours() {
    let (mut game, id) = holder(GameType::Creative, 0.0);
    let [x, y, z] = game.players[&id].player.position;
    let (x, y, z) = (x.floor() as i32 + 2, y as i32, z.floor() as i32);
    // A gate beside a piston, then the block which powers the piston from two over it: nothing
    // tells the piston.
    for line in [
        format!("setblock {x} {y} {z} piston[facing=east]"),
        format!("setblock {} {y} {z} oak_fence_gate", x - 1),
        format!("setblock {x} {} {z} redstone_block", y + 2),
    ] {
        game.run_console(&line, false);
    }
    let extended = |game: &Game| {
        let state = View::new(&game.chunks).block_state(x, y, z).unwrap();
        state.get(EXTENDED)
    };
    for _ in 0..4 {
        advance(&mut game, &[]);
    }
    assert_eq!(extended(&game), Some(false));
    game.wind_burst([f64::from(x) - 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5]);
    for _ in 0..4 {
        advance(&mut game, &[]);
    }
    assert_eq!(extended(&game), Some(true));
}

#[test]
fn a_way_up_through_water_keeps_what_a_burst_forgave() {
    // The water is under the player, who rises out of it.
    let (mut game, id, at) = forgiven(Some("water"));
    let playing = game.players.get_mut(&id).unwrap();
    playing.place([at[0], at[1] - 1.5, at[2]]);
    assert!(still(&mut game, id, [at[0], at[1] - 1.5, at[2]], -0.3));
}

#[test]
fn what_a_burst_forgave_is_kept_with_the_player() {
    let (mut game, id, at) = forgiven(None);
    game.players.get_mut(&id).unwrap().damage.grace = 7;
    let (uuid, gone) = game.leave(id).unwrap();
    let saved = gone.save(uuid);
    let rules = JoinRules {
        default_game_mode: GameType::Survival,
        forced_game_mode: None,
        dimensions: &[],
        spawn: &Spawn::default(),
        random_yaw: 0.0,
    };
    let back = Player::join(Some(saved), &rules, |_, _| SPAWN).unwrap();
    let id = arrive_as(&mut game, back, uuid);
    let damage = &game.players[&id].damage;
    assert_eq!((damage.impulse, damage.grace), (Some(at), 7));
}

#[test]
fn a_burst_throws_a_boat() {
    let (mut game, id) = holder(GameType::Creative, 0.0);
    let [x, y, z] = game.players[&id].player.position;
    let line = format!("summon oak_boat {:?} {y:?} {z:?}", x + 1.0);
    game.run_console(&line, false);
    advance(&mut game, &[]);
    let boat = game.boats().iter().next().unwrap().id;
    let before = game.boats().get(boat).unwrap().velocity[0];
    game.wind_burst([x, y + 0.3, z]);
    let thrown = game.boats().get(boat).unwrap().velocity[0] - before;
    assert!(thrown > 0.3, "{thrown}");
}

/// A fall from twelve blocks up, three and a half at a movement, through what `layers` puts at
/// those heights over the floor, after a burst or without one; then the floor.
fn fall_through(layers: &[(i32, &str)], after_a_burst: bool) -> (f32, bool) {
    let (mut game, id) = holder(GameType::Survival, 0.0);
    let [x, _, z] = game.players[&id].player.position;
    for (up, block) in layers {
        let (x, y, z) = (x.floor(), FLOOR as i32 + up, z.floor());
        game.run_console(&format!("setblock {x} {y} {z} {block}"), false);
    }
    let top = [x, FLOOR + 12.0, z];
    game.players.get_mut(&id).unwrap().place(top);
    if after_a_burst {
        game.wind_burst([x, top[1] + 0.2, z]);
        // Its grace over, as after a long flight.
        let damage = &mut game.players.get_mut(&id).unwrap().damage;
        assert!(damage.impulse.is_some());
        damage.grace = 0;
    }
    let mut height = 12.0;
    while height > 0.0 {
        height = f64::max(height - 3.5, 0.0);
        go(&mut game, id, [x, FLOOR + height, z], height == 0.0);
    }
    advance(&mut game, &[]);
    let playing = &game.players[&id];
    (playing.player.health, playing.damage.impulse.is_some())
}

#[test]
fn water_which_a_forgiven_fall_goes_through_ends_it_as_any_other() {
    // The fall without water hurts, less of it after a burst.
    assert!(fall_through(&[], false).0 < 20.0);
    for layers in [
        // One block which a movement goes right through, from above it to under it.
        &[(4, "water")][..],
        &[(3, "water"), (4, "water"), (5, "water")],
    ] {
        for after_a_burst in [false, true] {
            let (health, forgiven) = fall_through(layers, after_a_burst);
            assert_eq!(health, 20.0, "{layers:?} {after_a_burst}");
            assert!(!forgiven, "{layers:?}");
        }
    }
}

#[test]
fn lava_which_a_forgiven_fall_enters_ends_the_forgiveness() {
    for layers in [&[(5, "lava")][..], &[(8, "water"), (2, "lava")]] {
        assert!(!fall_through(layers, true).1, "{layers:?}");
    }
}
