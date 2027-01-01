//! The breeze: its slides, its charges, and what it turns back.

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{Block, EntityType, Item, SoundEvent};
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_protocol::play::clientbound::SoundHolder;
use blazerod_protocol::play::entity::Pose;
use blazerod_worldgen::random::LegacyRandom;

use blazerod_text::Text;

use super::*;
use crate::arrow::Arrow;
use crate::collision::BlockView;
use crate::game::Input;
use crate::game::damage::Placed;
use crate::game::tests::{advance, game, join};
use crate::world_change::UPDATE_ALL;

fn run(game: &mut Game, line: &str) {
    game.run_console(line, true);
}

/// A game at night with a loaded player of the game mode `mode`, and the cell of their feet.
fn ready(mode: &str) -> (Game, i32, [i32; 3]) {
    let mut game = game();
    // Every draw of a test comes from one seed.
    game.entities.random = LegacyRandom::new(7);
    let player = join(&mut game, 1);
    advance(&mut game);
    advance(&mut game);
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..80 {
        game.tick();
    }
    run(&mut game, "time set midnight");
    run(&mut game, &format!("gamemode {mode} @a"));
    let at = game.players[&player].player.position;
    (game, player, at.map(|c| c.floor() as i32))
}

fn breeze(game: &mut Game, [x, y, z]: [i32; 3], south: i32) -> i32 {
    run(game, &format!("summon breeze {x}.5 {y} {}.5", z + south));
    game.mobs().iter().last().unwrap().id
}

fn charges(game: &Game) -> Vec<WindCharge> {
    let charges = game.entities.store.of::<WindCharge>();
    charges.iter().cloned().collect()
}

/// What the player is sent in a tick: the sounds heard, and the poses told.
fn told(game: &mut Game, player: i32) -> (Vec<(i32, f32)>, usize) {
    let (mut sounds, mut bursts) = (Vec::new(), 0);
    for out in game.take_out(player) {
        let crate::game::Out::Packet(body) = out else {
            continue;
        };
        match Packet::decode(&body).unwrap() {
            Packet::Sound(sound) => {
                if let SoundHolder::Registered(id) = sound.sound {
                    sounds.push((id, sound.volume));
                }
            }
            Packet::Explode(explode) if explode.radius == 3.0 => bursts += 1,
            _ => {}
        }
    }
    (sounds, bursts)
}

fn id(sound: SoundEvent) -> i32 {
    i32::from(sound.id())
}

#[test]
fn a_summoned_breeze_is_as_vanillas() {
    let (mut game, _, feet) = ready("creative");
    let one = breeze(&mut game, feet, 6);
    let one = game.mobs().get(one).unwrap();
    assert_eq!(one.health, 30.0);
    assert_eq!(one.dimensions(), [0.6, 1.77, 1.3452]);
}

#[test]
fn it_slides_then_inhales_and_shoots_at_a_player() {
    let (mut game, player, feet) = ready("survival");
    let one = breeze(&mut game, feet, 8);
    let (mut slid, mut shot, mut inhaled) = (None, None, None);
    for tick in 0..300 {
        game.tick();
        let (sounds, _) = told(&mut game, player);
        let heard = |sound| sounds.iter().any(|s| s.0 == id(sound));
        let pose = game.mobs().get(one).map(Mob::pose);
        if slid.is_none() && heard(SoundEvent::ENTITY_BREEZE_SLIDE) {
            assert_eq!(pose, Some(Pose::Sliding));
            slid = Some(tick);
        }
        if inhaled.is_none() && heard(SoundEvent::ENTITY_BREEZE_INHALE) {
            assert_eq!(pose, Some(Pose::Shooting));
            inhaled = Some(tick);
        }
        if heard(SoundEvent::ENTITY_BREEZE_SHOOT) {
            assert!(sounds.contains(&(id(SoundEvent::ENTITY_BREEZE_SHOOT), 1.5)));
            shot = Some(tick);
            break;
        }
    }
    let (slid, inhaled, shot) = (slid.unwrap(), inhaled.unwrap(), shot.unwrap());
    assert!(slid < inhaled);
    assert_eq!(shot - inhaled, 16);
    let charge = &charges(&game)[0];
    assert!(charge.breeze);
    assert_eq!(charge.kind(), EntityType::BREEZE_WIND_CHARGE);
    assert_eq!(charge.owner_id, one);
}

#[test]
fn nobody_to_shoot_at_means_no_charge() {
    let (mut game, _, feet) = ready("creative");
    breeze(&mut game, feet, 8);
    for _ in 0..200 {
        game.tick();
        assert!(charges(&game).is_empty());
    }
}

#[test]
fn its_charge_bursts_wide() {
    let (mut game, player, feet) = ready("creative");
    let one = breeze(&mut game, feet, 8);
    game.take_out(player);
    game.breeze_shot(one, player);
    let mut bursts = 0;
    for _ in 0..40 {
        game.tick();
        let (sounds, found) = told(&mut game, player);
        bursts += found;
        let thrown = id(SoundEvent::ENTITY_WIND_CHARGE_WIND_BURST);
        assert!(sounds.iter().all(|s| s.0 != thrown));
    }
    assert_eq!(bursts, 1);
}

#[test]
fn without_mob_griefing_its_charge_opens_nothing() {
    for griefs in [true, false] {
        let (mut game, player, feet) = ready("creative");
        run(&mut game, &format!("gamerule mob_griefing {griefs}"));
        let one = breeze(&mut game, feet, 8);
        let [x, y, z] = feet;
        let at = [x + 1, y, z];
        let lever = Block::LEVER.default_state().with_property("face", "floor");
        assert!(game.chunks.change_block(at, lever.unwrap(), UPDATE_ALL));
        game.breeze_shot(one, player);
        for _ in 0..40 {
            game.tick();
        }
        let state = game.chunks.block_state(at[0], at[1], at[2]).unwrap();
        let pulled = state.properties().any(|p| p == ("powered", "true"));
        assert_eq!(pulled, griefs);
    }
}

#[test]
fn a_breeze_is_not_hurt_by_a_breeze() {
    let (mut game, _, feet) = ready("creative");
    let (one, other) = (breeze(&mut game, feet, 6), breeze(&mut game, feet, 10));
    let kind = DAMAGE_TYPE.registry.id("minecraft:wind_charge").unwrap();
    let cause = |id| Placed {
        cause: Some((id, Text::literal("Breeze"))),
        ..Placed::default()
    };
    assert!(!game.hurt_mob_from(one, kind, 1.0, None, None, &cause(other)));
    assert_eq!(game.mobs().get(one).unwrap().health, 30.0);
    assert!(game.hurt_mob(one, kind, 1.0, None));
}

#[test]
fn an_arrow_comes_back_off_a_breeze() {
    let (mut game, player, feet) = ready("creative");
    let one = breeze(&mut game, feet, 5);
    let at = game.mobs().get(one).unwrap().position;
    let from = [at[0], at[1] + 1.0, at[2] - 1.5];
    let ammunition = crate::crafting::stack(Item::ARROW, 1, None);
    let mut arrow = Arrow::new(10_000, 7, from, ammunition);
    arrow.velocity = [0.0, 0.0, 1.0];
    game.add_entity(arrow);
    game.take_out(player);
    let mut heard = Vec::new();
    for _ in 0..3 {
        game.tick();
        heard.extend(told(&mut game, player).0);
    }
    let deflected = id(SoundEvent::ENTITY_BREEZE_DEFLECT);
    assert!(heard.iter().any(|s| s.0 == deflected));
    let arrow = game.entities.store.get::<Arrow>(10_000).unwrap();
    assert!(arrow.velocity[2] < 0.0);
    assert_eq!(game.mobs().get(one).unwrap().health, 30.0);
}
