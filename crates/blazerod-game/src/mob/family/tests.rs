use std::collections::HashMap;

use blazerod_data::{Block, BlockState, Item};

use super::*;
use crate::experience_orb::Follower;
use crate::mob::{COW, Species};

struct World(HashMap<[i32; 3], BlockState>);

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.0.get(&[x, y, z]).copied()
    }
}

fn meadow() -> World {
    let mut world = World(HashMap::new());
    for x in -24..=24 {
        for z in -24..=24 {
            world
                .0
                .insert([x, -1, z], Block::GRASS_BLOCK.default_state());
        }
    }
    world
}

fn cow(age: i32, love: i32) -> Mob {
    let mut mob = Mob::new(&COW, 1, 2, [0.5, 0.0, 0.5]);
    mob.set_age(age);
    mob.love = love;
    mob.on_ground = true;
    mob
}

/// Another cow of this `id`, `east` blocks away.
fn other(id: i32, east: f64, change: impl Fn(&mut Kin)) -> Kin {
    let mut kin = Kin::of(&Mob::new(&COW, id, 3, [0.5 + east, 0.0, 0.5]));
    kin.in_love = true;
    change(&mut kin);
    kin
}

fn seen<'a>(world: &'a World, kin: &'a [Kin]) -> Seen<'a, World> {
    Seen {
        world,
        players: &[],
        others: &[],
        kin,
        fluids: (0.0, 0.0),
        min_y: -64,
    }
}

fn partner(love: i32, kin: &[Kin]) -> Option<i32> {
    let world = meadow();
    let mut mob = cow(0, love);
    let found = mob.finds_partner(&seen(&world, kin));
    assert_eq!(found, mob.ai.mate.is_some());
    mob.ai.mate
}

#[test]
fn the_partner_is_the_nearest_in_love_within_eight_blocks_which_does_not_flee() {
    let near = |id, east| other(id, east, |_| {});
    assert_eq!(partner(600, &[near(5, 6.0), near(6, 3.0)]), Some(6));
    assert_eq!(partner(600, &[near(5, 8.0)]), Some(5));
    assert_eq!(partner(600, &[near(5, 8.1)]), None);
    assert_eq!(partner(0, &[near(5, 3.0)]), None);
    assert_eq!(partner(600, &[other(5, 3.0, |k| k.in_love = false)]), None);
    assert_eq!(partner(600, &[other(5, 3.0, |k| k.panicking = true)]), None);
}

#[test]
fn courting_goes_on_for_sixty_askings_while_the_partner_loves_and_does_not_flee() {
    let world = meadow();
    let goes_on = |courting, change: &dyn Fn(&mut Kin)| {
        let mut mob = cow(0, 0);
        (mob.ai.mate, mob.ai.courting) = (Some(5), courting);
        let mut kin = other(5, 30.0, |_| {});
        change(&mut kin);
        mob.goes_on_courting(&seen(&world, &[kin]))
    };
    assert!(goes_on(59, &|_| {}));
    assert!(!goes_on(60, &|_| {}));
    assert!(!goes_on(0, &|k| k.in_love = false));
    assert!(!goes_on(0, &|k| k.panicking = true));
    assert!(!goes_on(0, &|k| k.id = 6));
}

#[test]
fn a_birth_is_asked_after_thirty_askings_within_three_blocks() {
    let world = meadow();
    let asked = |courting, east| {
        let mut mob = cow(0, 600);
        (mob.ai.mate, mob.ai.courting) = (Some(5), courting);
        let kin = [other(5, east, |_| {})];
        mob.court(&seen(&world, &kin), &mut Collider::default(), 1.0);
        assert_eq!(mob.ai.courting, courting + 1);
        mob.bred_with
    };
    assert_eq!(asked(29, 2.9), Some(5));
    assert_eq!(asked(28, 2.9), None);
    assert_eq!(asked(29, 3.0), None);
}

#[test]
fn a_calf_follows_the_nearest_grown_one_of_its_box_from_three_blocks() {
    let world = meadow();
    let parent = |age, kin: &[Kin]| {
        let mut mob = cow(age, 0);
        mob.finds_parent(&seen(&world, kin));
        mob.ai.mate
    };
    let at = |id, east| other(id, east, |_| {});
    let calf = -24_000;
    assert_eq!(parent(calf, &[at(5, 7.0), at(6, 4.0)]), Some(6));
    assert_eq!(parent(0, &[at(5, 4.0)]), None);
    assert_eq!(parent(calf, &[other(5, 4.0, |k| k.grown = false)]), None);
    assert_eq!(parent(calf, &[at(5, 3.0)]), Some(5));
    assert_eq!(parent(calf, &[at(5, 2.9)]), None);
    // A grown one too near keeps a farther one from being chosen.
    assert_eq!(parent(calf, &[at(5, 2.0), at(6, 5.0)]), None);
    // Eight blocks beyond both boxes, a quarter and 0.45 of a block, across.
    assert_eq!(parent(calf, &[at(5, 8.6)]), Some(5));
    assert_eq!(parent(calf, &[at(5, 8.7)]), None);
    assert_eq!(parent(calf, &[at(5, -8.6)]), Some(5));
    assert_eq!(parent(calf, &[at(5, -8.7)]), None);
    let south = |z: f64| other(5, 0.0, |k| k.position[2] = 0.5 + z);
    assert_eq!(parent(calf, &[south(8.6)]), Some(5));
    assert_eq!(parent(calf, &[south(8.7)]), None);
    assert_eq!(parent(calf, &[south(-8.7)]), None);
    // Four blocks above the calf's head (0.7) and below its feet.
    let up = |y: f64| other(5, 4.0, |k| k.position[1] = y);
    assert_eq!(parent(calf, &[up(4.6)]), Some(5));
    assert_eq!(parent(calf, &[up(4.8)]), None);
    assert_eq!(parent(calf, &[up(-5.3)]), Some(5));
    assert_eq!(parent(calf, &[up(-5.5)]), None);
}

#[test]
fn a_calf_goes_on_following_between_three_and_sixteen_blocks() {
    let world = meadow();
    let goes_on = |age, east| {
        let mut mob = cow(age, 0);
        mob.ai.mate = Some(5);
        mob.goes_on_following(&seen(&world, &[other(5, east, |_| {})]))
    };
    assert!(goes_on(-100, 3.0));
    assert!(goes_on(-100, 16.0));
    assert!(!goes_on(-100, 2.9));
    assert!(!goes_on(-100, 16.1));
    assert!(!goes_on(0, 5.0));
}

#[test]
fn the_way_to_the_parent_is_looked_for_every_fifth_asking() {
    let world = meadow();
    let mut mob = cow(-24_000, 0);
    mob.ai.mate = Some(5);
    let mut ways = Vec::new();
    for asking in 0..11 {
        mob.walk.stop();
        let kin = [other(5, 6.0, |_| {})];
        mob.follow_parent(&seen(&world, &kin), &mut Collider::default(), 1.25);
        if !mob.walk.done() {
            ways.push(asking);
        }
    }
    assert_eq!(ways, [0, 5, 10]);
}

/// What one tick of gathering gives the creature of ID 1, among `others`.
fn gathered(mob: Mob, others: Vec<Mob>) -> Vec<Kin> {
    let mut store = Store::default();
    let at = store.insert(mob);
    for other in others {
        store.insert(other);
    }
    store.gather_kin(at);
    store.at::<Mob>(at).unwrap().kin.clone()
}

fn numbered(id: i32, east: f64) -> Mob {
    Mob::new(&COW, id, id.unsigned_abs().into(), [0.5 + east, 0.0, 0.5])
}

#[test]
fn those_of_its_species_alive_around_it_are_gathered_and_the_one_it_is_with_however_far() {
    static OTHER: Species = Species { ..COW };
    let ids = |kin: Vec<Kin>| kin.iter().map(|one| one.id).collect::<Vec<_>>();
    let dead = |mut mob: Mob| {
        mob.health = 0.0;
        mob
    };
    let around = || {
        let stranger = Mob::new(&OTHER, 4, 4, [3.5, 0.0, 0.5]);
        vec![
            numbered(2, 3.0),
            dead(numbered(3, 3.0)),
            stranger,
            numbered(5, 100.0),
        ]
    };
    let mut lover = numbered(1, 0.0);
    lover.love = 600;
    assert_eq!(ids(gathered(lover.clone(), around())), [2]);
    lover.ai.mate = Some(5);
    assert_eq!(ids(gathered(lover.clone(), around())), [2, 5]);
    lover.ai.mate = Some(3);
    assert_eq!(ids(gathered(lover.clone(), around())), [2]);
    lover.no_ai = true;
    assert!(gathered(lover, around()).is_empty());
    // One which was with another goes on looking, though no longer in love.
    let mut after = numbered(1, 0.0);
    after.ai.mate = Some(5);
    assert_eq!(ids(gathered(after, around())), [2, 5]);
    assert!(gathered(numbered(1, 0.0), around()).is_empty());
}

#[test]
fn what_is_known_of_another_is_its_age_its_love_and_its_flight() {
    let mut lover = numbered(1, 0.0);
    lover.love = 600;
    let mut calf = numbered(3, 2.0);
    calf.set_age(-100);
    let mut fleeing = numbered(4, 2.0);
    fleeing.love = 1;
    fleeing.ai.running = 1 << 1;
    let kin = gathered(lover, vec![numbered(2, 2.0), calf, fleeing]);
    let known: Vec<_> = kin
        .iter()
        .map(|one| (one.grown, one.in_love, one.panicking))
        .collect();
    assert_eq!(
        known,
        [
            (true, false, false),
            (false, false, false),
            (true, true, true)
        ]
    );
}

/// Ticks `mob` with `kin` around it and `players` in sight, `ticks` times.
fn live(mob: &mut Mob, kin: &[Kin], players: &[Follower], ticks: u32) {
    let world = meadow();
    let mut collider = Collider::default();
    for _ in 0..ticks {
        mob.kin = kin.to_vec();
        mob.tick(&world, &mut collider, players, -64);
    }
}

fn holding_wheat() -> Follower {
    Follower {
        id: 9,
        position: [0.5, 0.0, 4.5],
        eye_height: 1.62,
        yaw: 0.0,
        alive: true,
        height: 1.8,
        width: 0.6_f32.into(),
        attackable: true,
        visibility: 1.0,
        hands: [Item::WHEAT, Item::AIR],
        crouching: false,
        gilded: false,
        uuid: 0,
    }
}

/// The places of `Breed`, `Tempt` and `FollowParent` among the goals of a cow.
const BREED: usize = 2;
const TEMPT: usize = 3;
const FOLLOW: usize = 4;

#[test]
fn courting_holds_off_food_walks_at_its_own_pace_and_looks_at_the_partner() {
    let mut mob = cow(0, 600);
    let kin = [other(5, 5.0, |_| {})];
    live(&mut mob, &kin, &[holding_wheat()], 4);
    assert!(mob.runs(BREED) && !mob.runs(TEMPT));
    assert_eq!(mob.walk.modifier, 1.0);
    let eyes = [5.5, f64::from(1.3_f32), 0.5];
    assert_eq!(mob.control.aim(), (eyes, Some(10.0)));
    // Its partner out of love and itself too, it forgets it.
    let gone = [other(5, 5.0, |k| k.in_love = false)];
    mob.love = 0;
    live(&mut mob, &gone, &[], 4);
    assert!(!mob.runs(BREED));
    assert_eq!((mob.ai.mate, mob.ai.courting), (None, 0));
}

#[test]
fn a_calf_follows_at_its_pace_while_it_heeds_food_and_looks_again_every_tenth_tick() {
    let mut mob = cow(-24_000, 0);
    let kin = [other(5, 6.0, |_| {})];
    mob.ai.way_in = 4;
    live(&mut mob, &kin, &[], 1);
    assert!(mob.runs(FOLLOW));
    // It looks for its way as it starts.
    assert_eq!(mob.ai.way_in, 5);
    assert_eq!(mob.walk.modifier, 1.25);
    live(&mut mob, &kin, &[], 2);
    assert_eq!(mob.ai.way_in, 4);

    let mut mob = cow(-24_000, 0);
    live(&mut mob, &kin, &[holding_wheat()], 4);
    assert!(mob.runs(FOLLOW) && mob.runs(TEMPT));
}

/// The list goes from the store to the creature and back, and grows no more once it has held
/// them all.
#[test]
fn the_list_of_those_around_is_filled_again_and_not_made_anew() {
    let world = meadow();
    let mut store = Store::default();
    let mut lover = numbered(1, 0.0);
    lover.love = 600;
    let at = store.insert(lover);
    for id in 2..=30 {
        store.insert(numbered(id, f64::from(id % 4)));
    }
    let tick = |store: &mut Store| {
        store.gather_kin(at);
        let mob = store.at_mut::<Mob>(at).unwrap();
        mob.tick(&world, &mut Collider::default(), &[], -64);
    };
    let room = |store: &Store| {
        let held = store.at::<Mob>(at).unwrap().kin.capacity();
        (held, store.kin.capacity())
    };
    tick(&mut store);
    tick(&mut store);
    let (held, spare) = room(&store);
    assert!(held >= 29 && spare >= 29, "{held} {spare}");
    let first = store.at::<Mob>(at).unwrap().kin.as_ptr();
    let second = store.kin.as_ptr();
    // Two lists change places, and no third one is made.
    tick(&mut store);
    assert_eq!(store.at::<Mob>(at).unwrap().kin.as_ptr(), second);
    assert_eq!(store.kin.as_ptr(), first);
}

/// A young zombie has no grown one to follow.
#[test]
fn a_young_one_of_a_kind_without_family_gathers_nobody() {
    let young = |species| {
        let mut mob = Mob::new(species, 1, 1, [0.5, 0.0, 0.5]);
        mob.set_age(-1);
        assert!(mob.baby());
        let other = Mob::new(species, 2, 2, [3.5, 0.0, 0.5]);
        gathered(mob, vec![other]).len()
    };
    assert_eq!(young(&crate::mob::ZOMBIE), 0);
    assert_eq!(young(&COW), 1);
}

#[test]
fn the_kin_of_a_scaled_cow_is_as_large_as_it() {
    let mut cow = crate::mob::Mob::new(&crate::mob::COW, 1, 1, [0.0; 3]);
    let plain = super::Kin::of(&cow);
    cow.scale = 2.0;
    let scaled = super::Kin::of(&cow);
    assert_eq!(scaled.height, 2.0 * plain.height);
    assert_eq!(scaled.half_width, 2.0 * plain.half_width);
}
