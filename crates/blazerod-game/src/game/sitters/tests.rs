use blazerod_data::EntityType;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_world::ChunkPos;

use crate::boat::Boat;
use crate::game::mobs::tests::{ready, run};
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
                Some(Tag::String(id)) => id.to_string_lossy().into_owned(),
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
                Some(Tag::String(id)) => id.to_string_lossy().into_owned(),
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
