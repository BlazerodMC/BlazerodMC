//! What players hear of the creatures around them.

use blazerod_data::SoundEvent;
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_protocol::play::clientbound::Sound;

use crate::game::tests::{advance, game, join};
use crate::game::{Game, Out};
use crate::mob::{COW, Mob};

/// A game with a loaded player, and a cow four blocks south of them on the ground.
fn facing() -> (Game, i32, i32) {
    let mut game = game();
    let player = join(&mut game, 1);
    advance(&mut game);
    advance(&mut game);
    game.input(player, crate::game::Input::Loaded).unwrap();
    for _ in 0..20 {
        game.tick();
    }
    let [x, y, z] = game.players[&player].player.position;
    let mut mob = game.new_mob(&COW, [x, y, z + 4.0]);
    mob.sound = 0;
    let id = mob.id;
    game.add_entity(mob);
    game.take_out(player);
    (game, player, id)
}

fn cow(game: &mut Game, id: i32) -> &mut Mob {
    game.entities.store.get_mut::<Mob>(id).unwrap()
}

/// The sounds of a creature among what the player is told, as `play_sound` writes them.
fn heard(game: &mut Game, player: i32) -> Vec<Sound> {
    let out = game.take_out(player);
    let packets = out.iter().filter_map(|out| match out {
        Out::Packet(body) => match Packet::decode(body) {
            Ok(Packet::Sound(sound)) if sound.source.0 == 6 => Some(sound),
            _ => None,
        },
        _ => None,
    });
    packets.collect()
}

fn written(game: &mut Game, player: i32, event: SoundEvent) -> String {
    let at = game.players[&player].player.position;
    game.take_out(player);
    game.play_sound(None, at, i32::from(event.id()), 6, 1.0, 1.0);
    format!("{:?}", heard(game, player)[0].sound)
}

#[test]
fn a_cow_left_to_itself_is_heard_now_and_then() {
    let (mut game, player, id) = facing();
    let ambient = written(&mut game, player, SoundEvent::ENTITY_COW_AMBIENT);
    cow(&mut game, id).no_ai = true;
    cow(&mut game, id).ambient_time = 2000;
    game.tick();
    let said = heard(&mut game, player);
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(format!("{:?}", said[0].sound), ambient);
    assert_eq!(said[0].volume, 0.4);
    // Said from where the cow is, in eighths of a block.
    let [x, y, z] = cow(&mut game, id).position.map(|c| (c * 8.0) as i32);
    assert_eq!([said[0].x, said[0].y, said[0].z], [x, y, z]);
    assert!(cow(&mut game, id).noises.is_empty());
    // What it was said with keeps its room for the next.
    assert!(cow(&mut game, id).noises.capacity() > 0);
    // A hit is heard in its place, and puts it off as much.
    cow(&mut game, id).ambient_time = 500;
    let kind = blazerod_data::synced::DAMAGE_TYPE
        .registry
        .id("minecraft:generic")
        .unwrap();
    game.hurt_mob(id, kind, 1.0, None);
    assert_eq!(cow(&mut game, id).ambient_time, -120);
    // The dead say no more.
    game.kill_mob(id);
    game.take_out(player);
    cow(&mut game, id).ambient_time = 2000;
    game.tick();
    assert_eq!(heard(&mut game, player), []);
}

#[test]
fn a_cow_is_heard_to_walk() {
    let (mut game, player, id) = facing();
    let step = written(&mut game, player, SoundEvent::ENTITY_COW_STEP);
    cow(&mut game, id).ambient_time = -10_000;
    let mut steps = 0;
    for _ in 0..30 {
        // Pushed along, it walks whatever its mind says.
        cow(&mut game, id).velocity[0] = 0.2;
        game.tick();
        for sound in heard(&mut game, player) {
            assert_eq!(format!("{:?}", sound.sound), step);
            assert_eq!((sound.volume, sound.pitch), (0.15, 1.0));
            steps += 1;
        }
    }
    assert!((2..=6).contains(&steps), "{steps}");
}
