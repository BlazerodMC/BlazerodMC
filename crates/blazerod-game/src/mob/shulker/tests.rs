use std::collections::HashMap;

use blazerod_data::{Block, BlockState, SoundEvent};
use blazerod_nbt::Tag;

use crate::collision::{BlockView, Collider};
use crate::mob::harm::Harm;
use crate::mob::{Mob, SHULKER};

#[derive(Default)]
struct World(HashMap<[i32; 3], BlockState>);

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        let state = self.0.get(&[x, y, z]).copied();
        Some(state.unwrap_or_else(|| Block::AIR.default_state()))
    }
}

/// A floor of stone under height 0.
fn floor() -> World {
    let mut world = World::default();
    for x in -12..=12 {
        for z in -12..=12 {
            world.0.insert([x, -1, z], Block::STONE.default_state());
        }
    }
    world
}

fn stone(world: &mut World, at: [i32; 3]) {
    world.0.insert(at, Block::STONE.default_state());
}

fn shulker(at: [f64; 3]) -> Mob {
    Mob::new(&SHULKER, 1, 2, at)
}

fn armor(mob: &Mob) -> f64 {
    mob.value("minecraft:armor", 0.0, [0.0, 30.0])
}

fn ticks(mob: &mut Mob, world: &World, count: u32) {
    let mut collider = Collider::default();
    for _ in 0..count {
        mob.tick(world, &mut collider, &[], -64);
    }
}

#[test]
fn a_shulker_sits_in_the_middle_of_its_cell_and_does_not_fall() {
    let mut world = World::default();
    stone(&mut world, [2, 4, 0]);
    // West of the stone, which it holds on to by its east face.
    let mut mob = shulker([1.2, 4.3, 0.9]);
    ticks(&mut mob, &world, 20);
    assert_eq!(mob.position, [1.5, 4.0, 0.5]);
    assert_eq!(mob.shell.face, 5);
}

#[test]
fn it_takes_the_first_face_which_holds_in_vanillas_order() {
    for (at, face) in [
        ([0, -1, 0], 0),
        ([0, 2, 0], 1),
        ([0, 1, -1], 2),
        ([0, 1, 1], 3),
        ([-1, 1, 0], 4),
        ([1, 1, 0], 5),
    ] {
        let mut world = World::default();
        stone(&mut world, at);
        let cell = if face == 0 { 0.0 } else { 1.0 };
        let mut mob = shulker([0.5, cell, 0.5]);
        // Asked to hold on by a face which does not.
        mob.shell.face = if face == 0 { 1 } else { 0 };
        ticks(&mut mob, &world, 1);
        assert_eq!(mob.shell.face, face, "{at:?}");
    }
}

#[test]
fn one_with_nothing_to_hold_goes_where_it_can() {
    let mut mob = shulker([0.5, 5.0, 0.5]);
    ticks(&mut mob, &floor(), 100);
    assert_eq!((mob.position[1], mob.shell.face), (0.0, 0));
    assert_ne!([mob.position[0], mob.position[2]], [0.5, 0.5]);
}

#[test]
fn a_teleport_is_heard_and_told_with_where_it_left() {
    let mut mob = shulker([0.5, 0.0, 0.5]);
    let world = floor();
    let mut collider = Collider::default();
    // Until one of the tries lands on the floor.
    while !mob.teleport_shell(&world, &mut collider, -64) {}
    assert!(mob.harms.contains(&Harm::Jumped([0, 0, 0])));
    let sound = SoundEvent::ENTITY_SHULKER_TELEPORT;
    assert!(mob.noises.iter().any(|noise| noise.sound == sound));
    let [x, y, z] = mob.position;
    // On the floor, or hanging under it.
    let on = y == 0.0 || y == -2.0;
    assert!(x.abs() <= 8.5 && z.abs() <= 8.5 && on, "{x} {y} {z}");
}

#[test]
fn the_lid_opens_a_step_at_a_time_and_the_box_with_it() {
    let world = floor();
    let mut mob = shulker([0.5, 0.0, 0.5]);
    // Without its goals, which shut it again.
    mob.no_ai = true;
    ticks(&mut mob, &world, 1);
    assert_eq!(mob.body.height(), 1.0);
    mob.set_peek(100);
    ticks(&mut mob, &world, 1);
    assert!(mob.body.height() > 1.0 && mob.body.height() < 1.1);
    ticks(&mut mob, &world, 40);
    assert!((mob.body.height() - 2.0).abs() < 1.0e-3);
}

#[test]
fn a_shut_shell_is_covered_with_twenty_armor_and_opens_without() {
    let mut mob = shulker([0.5, 0.0, 0.5]);
    mob.set_peek(0);
    assert_eq!(armor(&mob), 20.0);
    mob.set_peek(0);
    assert_eq!(armor(&mob), 20.0);
    mob.set_peek(30);
    assert_eq!(armor(&mob), 0.0);
}

#[test]
fn the_face_the_peek_and_the_colour_are_saved_and_read() {
    let mut mob = shulker([0.5, 0.0, 0.5]);
    (mob.shell.face, mob.shell.peek, mob.shell.color) = (3, 30, 14);
    let read = Mob::load(9, &mob.save(), 5).unwrap();
    assert_eq!(
        (read.shell.face, read.shell.peek, read.shell.color),
        (3, 30, 14)
    );
    // A file may say anything.
    let mut saved = mob.save();
    saved.insert("AttachFace", Tag::Byte(6));
    saved.insert("Peek", Tag::Byte(-1));
    saved.insert("Color", Tag::Byte(17));
    let read = Mob::load(9, &saved, 5).unwrap();
    assert_eq!(
        (read.shell.face, read.shell.peek, read.shell.color),
        (0, 0, 16)
    );
}

#[test]
fn a_face_with_no_room_to_open_away_from_it_is_not_taken() {
    let mut world = floor();
    // On the floor it would open into the stone over its cell.
    stone(&mut world, [0, 1, 0]);
    let mut mob = shulker([0.5, 0.0, 0.5]);
    ticks(&mut mob, &world, 1);
    assert_ne!(mob.shell.face, 0);
}

#[test]
fn a_shut_shell_says_nothing_and_is_hurt_with_a_sound_of_its_own() {
    let mut mob = shulker([0.5, 0.0, 0.5]);
    let hurt = |mob: &Mob| mob.voice().map(|voice| voice.hurt);
    assert_eq!(hurt(&mob), Some(SoundEvent::ENTITY_SHULKER_HURT_CLOSED));
    mob.play_ambient();
    assert!(mob.noises.is_empty(), "{:?}", mob.noises);
    mob.set_peek(30);
    mob.noises.clear();
    assert_eq!(hurt(&mob), Some(SoundEvent::ENTITY_SHULKER_HURT));
    mob.play_ambient();
    let ambient = SoundEvent::ENTITY_SHULKER_AMBIENT;
    assert!(mob.noises.iter().any(|noise| noise.sound == ambient));
}

#[test]
fn it_peeks_now_and_then_and_shuts_again() {
    let world = floor();
    let mut mob = shulker([0.5, 0.0, 0.5]);
    let mut collider = Collider::default();
    let mut seen = Vec::new();
    for _ in 0..3000 {
        mob.idle = 0;
        mob.tick(&world, &mut collider, &[], -64);
        if seen.last() != Some(&mob.shell.peek) {
            seen.push(mob.shell.peek);
        }
    }
    assert!(seen.windows(3).any(|three| three == [0, 30, 0]), "{seen:?}");
}
