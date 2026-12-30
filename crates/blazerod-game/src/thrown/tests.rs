use super::*;
use crate::loaded_chunks::LoadedChunks;

fn snowball(velocity: [f64; 3]) -> Thrown {
    let stack = Stack::plain(Item::SNOWBALL, 1);
    let mut one = Thrown::new(5, 7, EntityType::SNOWBALL, [0.5, 100.0, 0.5], stack);
    one.launch(velocity);
    one
}

/// Gravity, then the drag, then the move.
#[test]
fn it_falls_and_slows_as_it_flies() {
    let world = LoadedChunks::default();
    let mut one = snowball([1.0, 0.0, 0.0]);
    one.tick(&world, -64, &[]);
    let inertia = f64::from(0.99_f32);
    assert_eq!(one.velocity, [inertia, -0.03 * inertia, 0.0]);
    assert_eq!(one.position, [0.5 + inertia, 100.0 - 0.03 * inertia, 0.5]);
    assert_eq!((one.struck, one.removed), (None, false));
}

#[test]
fn it_goes_once_far_below_the_world() {
    let world = LoadedChunks::default();
    let mut one = snowball([0.0, -1.0, 0.0]);
    one.tick(&world, 164, &[]);
    assert!(one.removed);
}

#[test]
fn what_is_saved_is_read_back() {
    let mut one = snowball([0.1, 0.2, -0.3]);
    (one.owner, one.left_owner, one.ticks) = (Some(9), true, 4);
    let read = Thrown::load(3, &one.save(), 1).unwrap();
    assert_eq!((read.kind, read.uuid), (EntityType::SNOWBALL, 7));
    assert_eq!(read.stack.kind.item, Item::SNOWBALL);
    assert_eq!(read.position, one.position);
    assert_eq!(read.velocity, one.velocity);
    assert_eq!(
        (read.owner, read.left_owner, read.ticks),
        (Some(9), true, 1)
    );
}
