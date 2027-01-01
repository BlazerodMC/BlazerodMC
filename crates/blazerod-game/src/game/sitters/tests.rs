use blazerod_data::EntityType;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_world::ChunkPos;

use crate::boat::Boat;
use crate::game::mobs::tests::{ready, run};
use crate::game::tests::{advance, join};
use crate::game::{EntityJob, Game};
use crate::minecart::Minecart;

const HERE: ChunkPos = ChunkPos { x: 0, z: 0 };

fn entry(id: &str) -> Compound {
    let mut entry = Compound::new();
    entry.insert("id", Tag::String(id.into()));
    entry
}

/// A boat entry at `[2.5, -60, 2.5]` in which these sit.
fn boat_with(riders: Vec<Compound>) -> Compound {
    let mut boat = Boat::new(1, 9, EntityType::OAK_BOAT, [2.5, -60.0, 2.5]).save();
    let riders = riders.into_iter().map(Tag::Compound).collect();
    boat.insert("Passengers", Tag::List(riders));
    boat
}

/// The chunk leaves, and its file is read again with `entries`.
fn read(game: &mut Game, entries: Vec<Compound>) {
    game.follow_entities(&[(HERE, false)]);
    game.take_entity_jobs();
    game.follow_entities(&[(HERE, true)]);
    let jobs = game.take_entity_jobs();
    let [EntityJob::Read { request, .. }] = jobs[..] else {
        panic!("{jobs:?}");
    };
    game.entities_read(HERE, request, entries);
}

fn written(game: &mut Game) -> Vec<Compound> {
    game.release_entities();
    let jobs = game.take_entity_jobs().into_iter();
    jobs.flat_map(|job| match job {
        EntityJob::Write { entities, .. } => entities,
        EntityJob::Read { .. } => Vec::new(),
    })
    .collect()
}

/// The ids of the riders of an entry.
fn riders(entry: &Compound) -> Vec<String> {
    let Some(Tag::List(riders)) = entry.get("Passengers") else {
        return Vec::new();
    };
    riders
        .iter()
        .map(|rider| match rider {
            Tag::Compound(rider) => match rider.get("id") {
                Some(Tag::String(id)) => id.to_string_lossy(),
                _ => panic!("{rider:?}"),
            },
            _ => panic!("{rider:?}"),
        })
        .collect()
}

fn villager() -> Compound {
    entry("minecraft:villager")
}

#[test]
fn a_boat_of_a_file_is_read_with_who_sits_in_it_and_written_back() {
    let (mut game, _) = ready();
    // A kind we do not have sits beside a villager.
    read(
        &mut game,
        vec![boat_with(vec![villager(), entry("minecraft:mule")])],
    );
    let [boat] = &game.boats().iter().collect::<Vec<_>>()[..] else {
        panic!("one boat");
    };
    let id = boat.id;
    let mob = game.mobs().iter().next().expect("the villager");
    assert_eq!(boat.riders, [mob.id]);
    game.tick();
    let mob = game.mobs().iter().next().unwrap();
    let boat = game.boats().get(id).unwrap();
    assert_eq!(mob.position[0], boat.position[0]);
    assert!((mob.position[1] - boat.position[1] - 0.1875).abs() < 0.01);
    let entries = written(&mut game);
    let [one] = &entries[..] else {
        panic!("one entry: {entries:?}");
    };
    assert_eq!(riders(one), ["minecraft:villager", "minecraft:mule"]);
    // And so again.
    read(&mut game, entries);
    assert_eq!((game.boats().len(), game.mobs().len()), (1, 1));
}

#[test]
fn who_sits_stays_in_their_seat_as_the_boat_moves() {
    let (mut game, _) = ready();
    read(&mut game, vec![boat_with(vec![entry("minecraft:zombie")])]);
    for _ in 0..40 {
        game.tick();
    }
    let boat = game.boats().iter().next().unwrap();
    let mob = game.mobs().iter().next().unwrap();
    assert!((mob.position[0] - boat.position[0]).abs() < 0.3);
    assert!((mob.position[2] - boat.position[2]).abs() < 0.3);
}

#[test]
fn a_boat_which_goes_sets_its_riders_down_and_keeps_those_we_cannot_hold() {
    for way in ["broken", "killed"] {
        let (mut game, _) = ready();
        read(
            &mut game,
            vec![boat_with(vec![villager(), entry("minecraft:mule")])],
        );
        let id = game.boats().iter().next().unwrap().id;
        if way == "broken" {
            game.break_boat(id, false);
        } else {
            run(&mut game, "kill @e[type=oak_boat]");
        }
        game.tick();
        assert!(game.boats().is_empty(), "{way}");
        let mob = game.mobs().iter().next().expect("the villager");
        assert!(mob.vehicle.is_none(), "{way}");
        let entries = written(&mut game);
        let mut ids: Vec<String> = entries
            .iter()
            .map(|one| match one.get("id") {
                Some(Tag::String(id)) => id.to_string_lossy(),
                _ => panic!("{one:?}"),
            })
            .collect();
        ids.sort();
        assert_eq!(ids, ["minecraft:mule", "minecraft:villager"], "{way}");
    }
}

#[test]
fn a_rider_which_dies_gives_its_seat_up() {
    let (mut game, _) = ready();
    read(&mut game, vec![boat_with(vec![villager()])]);
    run(&mut game, "kill @e[type=villager]");
    for _ in 0..40 {
        game.tick();
    }
    let boat = game.boats().iter().next().unwrap();
    assert!(boat.riders.is_empty());
    assert!(game.mobs().is_empty());
}

#[test]
fn summon_makes_a_boat_with_riders_and_a_cart_with_one() {
    let (mut game, player) = ready();
    for line in [
        r#"summon oak_boat 2.5 -60 2.5 {Passengers:[{id:"minecraft:cow"}]}"#,
        r#"summon minecart 4.5 -60 4.5 {Passengers:[{id:"minecraft:villager"}]}"#,
    ] {
        game.take_out(player);
        run(&mut game, line);
    }
    let boat = game.boats().iter().next().unwrap();
    let cart = game.minecarts().iter().next().unwrap();
    assert_eq!((boat.riders.len(), cart.riders.len()), (1, 1));
    game.tick();
    let told = game.take_out(player);
    let seats = told.iter().filter(|out| match out {
        crate::game::Out::Packet(body) => {
            matches!(Clientbound::decode(body), Ok(Clientbound::SetPassengers(_)))
        }
        _ => false,
    });
    assert!(seats.count() >= 2);
}

#[test]
fn a_boat_takes_up_who_touches_it_and_a_cart_only_when_it_rolls() {
    let (mut game, _) = ready();
    run(&mut game, "summon oak_boat 2.5 -60 2.5");
    run(&mut game, "summon cow 2.5 -60 2.5");
    run(&mut game, "summon minecart 7.5 -60 7.5");
    run(&mut game, "summon pig 7.5 -60 7.5");
    game.tick();
    assert_eq!(game.boats().iter().next().unwrap().riders.len(), 1);
    assert!(game.minecarts().iter().next().unwrap().riders.is_empty());
    let cart = game.minecarts().iter().next().unwrap().id;
    let rolling = game.entities.store.get_mut::<Minecart>(cart).unwrap();
    rolling.velocity = [0.2, 0.0, 0.0];
    game.tick();
    assert_eq!(game.minecarts().get(cart).unwrap().riders.len(), 1);
}

#[test]
fn who_sits_low_is_set_down_on_the_floor_and_not_in_it() {
    for rider in ["minecraft:zombie", "minecraft:piglin"] {
        let (mut game, _) = ready();
        read(&mut game, vec![boat_with(vec![entry(rider)])]);
        for _ in 0..20 {
            game.tick();
        }
        let boat = game.boats().iter().next().unwrap();
        let (id, bottom) = (boat.id, boat.position[1]);
        let mob = game.mobs().iter().next().unwrap();
        assert!(
            (mob.position[1] - (bottom + 0.1875 - 0.7)).abs() < 0.01,
            "{rider}"
        );
        game.break_boat(id, false);
        game.tick();
        let mob = game.mobs().iter().next().unwrap();
        assert!(mob.position[1] >= bottom, "{rider}: {}", mob.position[1]);
    }
}

/// Whether the store has a creature filed in the sections around `at`.
fn filed_by(game: &Game, at: [f64; 3]) -> bool {
    let section = crate::entities::section(at);
    let mut found = Vec::new();
    let is_mob =
        |_, entity: &crate::entities::Entity| matches!(entity, crate::entities::Entity::Mob(_));
    let store = &game.entities.store;
    store.find(section, section, None, is_mob, &mut found);
    !found.is_empty()
}

#[test]
fn who_sits_is_filed_where_the_vehicle_is() {
    let (mut game, _) = ready();
    run(
        &mut game,
        r#"summon minecart -40 -60 -40 {Passengers:[{id:"minecraft:villager"}]}"#,
    );
    assert!(filed_by(&game, [-40.0, -60.0, -40.0]));
    assert!(!filed_by(&game, [0.0, -60.0, 0.0]));
    run(&mut game, "tp @e[type=minecart] 40 -60 40");
    game.tick();
    assert!(filed_by(&game, [40.0, -60.0, 40.0]));
    assert!(!filed_by(&game, [-40.0, -60.0, -40.0]));
}

#[test]
fn a_sunk_boat_puts_its_creatures_out_and_takes_no_other() {
    let (mut game, _) = ready();
    run(&mut game, "fill 0 -60 0 5 -45 5 water");
    read(&mut game, vec![boat_with(vec![villager()])]);
    for _ in 0..70 {
        game.tick();
    }
    let boat = game.boats().iter().next().unwrap();
    assert!(boat.riders.is_empty(), "{:?}", boat.position);
    let mob = game.mobs().iter().next().unwrap();
    assert!(mob.vehicle.is_none());
    for _ in 0..5 {
        game.tick();
    }
    assert!(game.boats().iter().next().unwrap().riders.is_empty());
}

#[test]
fn a_boat_takes_up_from_the_other_side_of_a_section_too() {
    let (mut game, _) = ready();
    run(&mut game, "summon oak_boat 0.2 -60 0.2");
    run(&mut game, "summon cow -0.9 -60 -0.9");
    game.tick();
    assert_eq!(game.boats().iter().next().unwrap().riders.len(), 1);
}

#[test]
fn riders_we_cannot_hold_leave_no_seat_for_a_player() {
    let (mut game, player) = ready();
    let mule = || entry("minecraft:mule");
    read(&mut game, vec![boat_with(vec![mule(), mule()])]);
    let boat = game.boats().iter().next().unwrap().id;
    game.board(player, boat);
    assert!(game.boats().get(boat).unwrap().riders.is_empty());
}

#[test]
fn who_sits_does_not_despawn_far_from_everybody() {
    let (mut game, _) = ready();
    read(&mut game, vec![boat_with(vec![entry("minecraft:zombie")])]);
    let id = game.mobs().iter().next().unwrap().id;
    let far = crate::experience_orb::Follower {
        id: 7,
        position: [1000.0, -60.0, 0.0],
        eye_height: 1.62,
        yaw: 0.0,
        alive: true,
        height: 1.8,
        width: 0.6_f32.into(),
        attackable: true,
        visibility: 1.0,
        hands: [blazerod_data::Item::AIR; 2],
        crouching: false,
        gilded: false,
        uuid: 7,
    };
    let zombie = game.entities.store.get_mut::<crate::mob::Mob>(id).unwrap();
    assert!(!zombie.check_despawn(&[far]));
}

#[test]
fn a_change_of_data_keeps_who_sits() {
    let (mut game, _) = ready();
    read(
        &mut game,
        vec![boat_with(vec![villager(), entry("minecraft:mule")])],
    );
    let before = game.boats().iter().next().unwrap().riders.clone();
    run(
        &mut game,
        "data merge entity @e[type=oak_boat,limit=1] {Glowing:1b}",
    );
    let boat = game.boats().iter().next().unwrap();
    assert_eq!((&boat.riders, boat.stowed.len()), (&before, 1));
    let cart = r#"summon minecart 4.5 -60 4.5 {Passengers:[{id:"minecraft:villager"}]}"#;
    run(&mut game, cart);
    run(
        &mut game,
        "data merge entity @e[type=minecart,limit=1] {Glowing:1b}",
    );
    assert_eq!(game.minecarts().iter().next().unwrap().riders.len(), 1);
}

#[test]
fn a_boat_with_creatures_alone_in_it_falls_and_floats_as_an_empty_one() {
    let (mut game, _) = ready();
    run(&mut game, "fill 0 -60 0 5 -60 5 water");
    run(
        &mut game,
        r#"summon oak_boat 2.5 -55 2.5 {Passengers:[{id:"minecraft:villager"}]}"#,
    );
    for _ in 0..60 {
        game.tick();
    }
    let boat = game.boats().iter().next().unwrap();
    assert_eq!(boat.riders.len(), 1);
    assert!(
        (-60.0..-58.5).contains(&boat.position[1]),
        "{:?}",
        boat.position
    );
}

/// A strider with a zombified piglin on it.
fn jockey() -> Compound {
    let mut strider = entry("minecraft:strider");
    let piglin = vec![Tag::Compound(entry("minecraft:zombified_piglin"))];
    strider.insert("Passengers", Tag::List(piglin));
    strider
}

fn of(game: &Game, kind: EntityType) -> &crate::mob::Mob {
    let mut mobs = game.mobs().iter();
    mobs.find(|mob| mob.species.kind == kind).unwrap()
}

/// The chunk leaves with everybody, and what was written is read again.
fn left_and_read(game: &mut Game) -> Compound {
    let entries = written(game);
    let [one] = &entries[..] else {
        panic!("one entry: {entries:?}");
    };
    let one = one.clone();
    game.follow_entities(&[(HERE, false)]);
    game.take_entity_jobs();
    game.tick();
    assert!(game.mobs().is_empty() && game.boats().is_empty());
    assert!(game.minecarts().is_empty());
    read(game, entries);
    one
}

#[test]
fn a_tower_is_written_whole_and_read_back_in_every_vehicle() {
    let mut minecart = Minecart::new(1, 9, [4.5, -60.0, 4.5]).save();
    minecart.insert("Passengers", Tag::List(vec![Tag::Compound(jockey())]));
    let mut alone = jockey();
    alone.insert(
        "Pos",
        Minecart::new(1, 9, [4.5, -60.0, 4.5])
            .save()
            .get("Pos")
            .unwrap()
            .clone(),
    );
    for entry in [boat_with(vec![jockey()]), minecart, alone] {
        let (mut game, _) = ready();
        read(&mut game, vec![entry]);
        for round in 0..2 {
            game.tick();
            let strider = of(&game, EntityType::STRIDER).id;
            let piglin = of(&game, EntityType::ZOMBIFIED_PIGLIN);
            assert_eq!(piglin.vehicle, Some(strider), "{round}");
            left_and_read(&mut game);
        }
    }
}

#[test]
fn a_boat_takes_up_a_creature_with_its_rider_and_sets_it_down_so() {
    let (mut game, _) = ready();
    run(&mut game, "summon oak_boat 2.5 -60 2.5");
    let jockey = r#"summon chicken 2.5 -60 2.5 {Passengers:[{id:"minecraft:zombie"}]}"#;
    run(&mut game, jockey);
    game.tick();
    let boat = game.boats().iter().next().unwrap().id;
    let chicken = of(&game, EntityType::CHICKEN).id;
    assert_eq!(game.boats().get(boat).unwrap().riders, [chicken]);
    let one = left_and_read(&mut game);
    assert_eq!(riders(&one), ["minecraft:chicken"]);
    game.tick();
    let boat = game.boats().iter().next().unwrap().id;
    game.break_boat(boat, false);
    game.tick();
    let chicken = of(&game, EntityType::CHICKEN);
    assert_eq!(chicken.vehicle, None);
    assert_eq!(of(&game, EntityType::ZOMBIE).vehicle, Some(chicken.id));
}

/// The lengths of the lists of passengers of `vehicle` which the player was told, in order.
fn told(game: &mut Game, player: i32, vehicle: i32) -> Vec<usize> {
    let out = game.take_out(player).into_iter();
    out.filter_map(|out| match out {
        crate::game::Out::Packet(body) => match Clientbound::decode(&body) {
            Ok(Clientbound::SetPassengers(set)) if set.vehicle.0 == vehicle => {
                Some(set.passengers.0.len())
            }
            _ => None,
        },
        _ => None,
    })
    .collect()
}

#[test]
fn who_watches_is_told_who_sits_on_a_creature_and_who_no_longer_does() {
    let (mut game, player) = ready();
    game.take_out(player);
    run(
        &mut game,
        r#"summon strider 2.5 -60 2.5 {Passengers:[{id:"minecraft:zombified_piglin"}]}"#,
    );
    let strider = of(&game, EntityType::STRIDER).id;
    game.tick();
    assert_eq!(told(&mut game, player, strider).last(), Some(&1));
    run(&mut game, "kill @e[type=zombified_piglin]");
    for _ in 0..30 {
        game.tick();
    }
    assert_eq!(told(&mut game, player, strider).last(), Some(&0));
}

#[test]
fn who_comes_near_later_is_told_who_sits_on_what() {
    let (mut game, _) = ready();
    // A tower of three, a boat and a cart, each with somebody already in.
    run(
        &mut game,
        r#"summon chicken 12.5 -60 12.5 {Passengers:[{id:"minecraft:strider",Passengers:[{id:"minecraft:villager"}]}]}"#,
    );
    run(
        &mut game,
        r#"summon oak_boat 2.5 -60 2.5 {Passengers:[{id:"minecraft:cow"}]}"#,
    );
    run(
        &mut game,
        r#"summon minecart 8.5 -60 8.5 {Passengers:[{id:"minecraft:pig"}]}"#,
    );
    for _ in 0..5 {
        game.tick();
    }
    let vehicles = [
        of(&game, EntityType::CHICKEN).id,
        of(&game, EntityType::STRIDER).id,
        game.boats().iter().next().unwrap().id,
        game.minecarts().iter().next().unwrap().id,
    ];
    let newcomer = join(&mut game, 2);
    game.input(newcomer, crate::game::Input::Loaded).unwrap();
    // The chunks go in batches, and what stands on them is shown once they are sent.
    for _ in 0..10 {
        advance(&mut game);
        let received = crate::game::Input::ChunkBatch(64.0);
        game.input(newcomer, received).unwrap();
    }
    // As when they move (`ChunkMap.move`).
    game.reconsider_entities(newcomer);
    let mut lists = vec![Vec::new(); vehicles.len()];
    for out in game.take_out(newcomer) {
        let crate::game::Out::Packet(body) = out else {
            continue;
        };
        if let Ok(Clientbound::SetPassengers(set)) = Clientbound::decode(&body)
            && let Some(at) = vehicles.iter().position(|&id| id == set.vehicle.0)
        {
            lists[at].push(set.passengers.0.len());
        }
    }
    // Each is told twice, and of one rider: with what carries, and with who sits.
    for list in &lists {
        assert_eq!(list, &[1, 1], "{vehicles:?}: {lists:?}");
    }
}
