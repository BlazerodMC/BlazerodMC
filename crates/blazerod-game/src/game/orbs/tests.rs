//! Experience orbs in the world.

use crate::experience_orb::ExperienceOrb;
use blazerod_data::EntityType;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use crate::game::movement::tests::{advance, arrive, go, packets, world};
use crate::game::{EntityJob, Game, Input};

const HERE: ChunkPos = ChunkPos { x: 0, z: 0 };

/// A survival player, and the point `east` blocks east of them.
fn beside(east: f64) -> (Game, i32, [f64; 3]) {
    let (mut game, id) = world(GameType::Creative, &[]);
    packets(&mut game, id);
    let [x, y, z] = game.players[&id].player.position;
    (game, id, [x + east, y, z])
}

fn distance(game: &Game, id: i32, from: [f64; 3]) -> f64 {
    let orb = game.orbs().iter().find(|orb| orb.id == id).unwrap();
    (0..3)
        .map(|a| (orb.position[a] - from[a]).powi(2))
        .sum::<f64>()
        .sqrt()
}

#[test]
fn an_award_makes_orbs_which_the_players_near_see() {
    let (mut game, id, at) = beside(20.0);
    game.award_experience(at, [0.0; 3], 10);
    let orbs: Vec<_> = game
        .orbs()
        .iter()
        .map(|orb| (orb.value, orb.count))
        .collect();
    assert_eq!(orbs, [(7, 1), (3, 1)]);
    let sent = packets(&mut game, id);
    let kind = EntityType::from_name("minecraft:experience_orb").unwrap();
    let added = sent
        .iter()
        .filter(|packet| matches!(packet, Clientbound::AddEntity(add) if add.kind.0 == kind))
        .count();
    assert_eq!(added, 2);
    let values: Vec<_> = sent
        .iter()
        .filter_map(|packet| match packet {
            Clientbound::SetEntityData(data) => Some(data.values.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        values,
        [
            vec![(8, EntityValue::Int(7))],
            vec![(8, EntityValue::Int(3))]
        ]
    );
}

#[test]
fn awards_at_one_spot_end_up_in_few_orbs() {
    let (mut game, _, at) = beside(20.0);
    for _ in 0..1_000 {
        game.award_experience(at, [0.0; 3], 1);
    }
    let counted: i32 = game.orbs().iter().map(|orb| orb.count).sum();
    assert_eq!(counted, 1_000);
    // One group of forty is drawn each time: an orb is made until its group has one.
    assert!(game.orbs().len() <= 40, "{}", game.orbs().len());
}

#[test]
fn an_orb_comes_to_the_player_and_ends_after_five_minutes() {
    let (mut game, id, at) = beside(5.0);
    let player = game.players[&id].player.position;
    game.award_experience(at, [0.0; 3], 3);
    let orb = game.orbs().iter().next().unwrap().id;
    packets(&mut game, id);
    // Without the throw, which is drawn at random.
    game.entities
        .store
        .get_mut::<ExperienceOrb>(orb)
        .unwrap()
        .velocity = [0.0; 3];
    for _ in 0..20 {
        game.tick();
    }
    assert!(distance(&game, orb, player) < 4.8);
    // Its movements are told.
    let moved = packets(&mut game, id).iter().any(|packet| {
        matches!(packet, Clientbound::SetEntityMotion(motion) if motion.entity_id.0 == orb)
    });
    assert!(moved);
    game.entities
        .store
        .get_mut::<ExperienceOrb>(orb)
        .unwrap()
        .age = 5999;
    game.tick();
    assert!(game.orbs().is_empty() && game.entities.store.live().next().is_none());
    let removed = packets(&mut game, id).iter().any(|packet| {
        matches!(packet, Clientbound::RemoveEntities(gone) if gone.entity_ids.0.iter().any(|id| id.0 == orb))
    });
    assert!(removed);
}

fn writes(game: &mut Game) -> Vec<(ChunkPos, Vec<Compound>)> {
    let jobs = game.take_entity_jobs().into_iter();
    jobs.filter_map(|job| match job {
        EntityJob::Write { pos, entities, .. } => Some((pos, entities)),
        EntityJob::Read { .. } => None,
    })
    .collect()
}

fn read_again(game: &mut Game, entities: Vec<Compound>) {
    game.follow_entities(&[(HERE, true)]);
    let jobs = game.take_entity_jobs();
    let [EntityJob::Read { request, .. }] = jobs[..] else {
        panic!("{jobs:?}");
    };
    game.entities_read(HERE, request, entities);
}

/// An orb of a vanilla file, kept as it was until now.
#[test]
fn an_orb_of_a_file_lives_and_goes_back_once() {
    let (mut game, _) = world(GameType::Creative, &[]);
    for job in game.take_entity_jobs() {
        if let EntityJob::Read { pos, request } = job {
            game.entities_read(pos, request, Vec::new());
        }
    }
    game.follow_entities(&[(HERE, false)]);
    writes(&mut game);
    let mut orb = Compound::new();
    orb.insert("id", Tag::String("minecraft:experience_orb".into()));
    orb.insert(
        "Pos",
        Tag::List([0.5, -60.0, 0.5].map(Tag::Double).to_vec()),
    );
    orb.insert("UUID", Tag::IntArray(vec![1, 2, 3, 4]));
    orb.insert("Value", Tag::Short(17));
    orb.insert("Count", Tag::Int(4));
    orb.insert("Age", Tag::Short(100));
    // The same entity twice in a file is one.
    read_again(&mut game, vec![orb.clone(), orb]);
    let held: Vec<_> = game
        .orbs()
        .iter()
        .map(|orb| (orb.value, orb.count, orb.age))
        .collect();
    assert_eq!(held, [(17, 4, 100)]);
    for _ in 0..2 {
        game.save_entities();
        let written = writes(&mut game);
        let here = written.iter().find(|(pos, _)| *pos == HERE).unwrap();
        assert_eq!(here.1.len(), 1);
    }
    game.follow_entities(&[(HERE, false)]);
    let written = writes(&mut game);
    let [(HERE, entities)] = &written[..] else {
        panic!("{written:?}");
    };
    assert_eq!(entities.len(), 1);
    assert_eq!(entities[0].get("Value"), Some(&Tag::Short(17)));
    assert!(game.orbs().is_empty() && game.entities.store.live().next().is_none());
    read_again(&mut game, entities.clone());
    assert_eq!(game.orbs().len(), 1);
}

#[test]
fn a_player_who_arrives_or_comes_back_sees_the_orbs() {
    let (mut game, _, at) = beside(20.0);
    game.award_experience(at, [0.0; 3], 3);
    let other = arrive(&mut game, GameType::Creative, 2);
    for _ in 0..4 {
        game.update_view(other);
        advance(&mut game, &[]);
        game.input(other, Input::ChunkBatch(64.0)).unwrap();
    }
    // As for items, a player who has not moved since is not looked at again.
    let [x, y, z] = game.players[&other].player.position;
    go(&mut game, other, [x + 0.1, y, z], true);
    game.update_view(other);
    let kind = EntityType::from_name("minecraft:experience_orb").unwrap();
    let sees =
        |packet: &Clientbound| matches!(packet, Clientbound::AddEntity(add) if add.kind.0 == kind);
    assert!(packets(&mut game, other).iter().any(sees));
    game.leave(other);
    let viewers = |game: &Game| {
        game.entities
            .store
            .live()
            .next()
            .map(|e| e.tracked.viewers.len())
    };
    assert_eq!(viewers(&game), Some(1));
}

/// Vanilla takes a dead player out of `level.players()` with their body, 20 ticks on.
#[test]
fn a_dead_player_holds_the_orbs_until_their_body_leaves() {
    let (mut game, dead) = world(GameType::Survival, &[]);
    let alive = arrive(&mut game, GameType::Survival, 2);
    for _ in 0..4 {
        game.update_view(alive);
        advance(&mut game, &[]);
        game.input(alive, Input::ChunkBatch(64.0)).unwrap();
    }
    let [x, y, z] = game.players[&dead].player.position;
    game.players.get_mut(&alive).unwrap().player.position = [x + 6.0, y, z];
    assert!(game.hurt(dead, "minecraft:generic_kill", 1000.0));
    game.award_experience([x + 2.0, y, z], [0.0; 3], 3);
    // Without the throw, which is drawn at random and may take it far enough to change which
    // player is nearest.
    game.entities
        .store
        .all_mut::<ExperienceOrb>()
        .for_each(|orb| orb.velocity = [0.0; 3]);
    let following = |game: &Game| game.orbs().iter().next().unwrap().following;
    for _ in 0..19 {
        game.tick();
        assert_eq!(following(&game), None);
    }
    for _ in 0..3 {
        game.tick();
    }
    assert!(game.players[&dead].death.buried);
    assert_eq!(following(&game), Some(alive));
}

#[test]
fn a_new_orb_has_its_value_sent_again_at_its_first_announcement() {
    let (mut game, id, at) = beside(20.0);
    game.award_experience(at, [0.0; 3], 3);
    let data = |game: &mut Game| {
        packets(game, id)
            .iter()
            .filter(|packet| matches!(packet, Clientbound::SetEntityData(_)))
            .count()
    };
    assert_eq!(data(&mut game), 1);
    game.tick();
    assert_eq!(data(&mut game), 1);
    for _ in 0..40 {
        game.tick();
    }
    assert_eq!(data(&mut game), 0);
}

/// A push is told once: the velocity of a falling orb is then left to the interval.
#[test]
fn a_pushed_orb_is_announced_as_pushed_once() {
    let (mut game, id, [x, y, z]) = beside(20.0);
    game.award_experience([x, y + 20.0, z], [0.0; 3], 3);
    for _ in 0..3 {
        game.tick();
    }
    packets(&mut game, id);
    for orb in game.entities.store.all_mut::<ExperienceOrb>() {
        orb.needs_sync = true;
    }
    for _ in 0..5 {
        game.tick();
    }
    let pushed = packets(&mut game, id)
        .iter()
        .filter(|packet| matches!(packet, Clientbound::SetEntityMotion(_)))
        .count();
    assert_eq!(pushed, 1);
}

/// Vanilla discards an emptied orb as it is taken, before the next player touches another.
#[test]
fn an_emptied_orb_is_removed_before_the_next_one_is_taken() {
    let mut game = crate::game::tests::game();
    let first = crate::game::tests::join(&mut game, 1);
    crate::game::tests::join(&mut game, 2);
    for _ in 0..30 {
        crate::game::tests::advance(&mut game);
    }
    let at = game.players[&first].player.position;
    game.award_experience(at, [0.0; 3], 10);
    game.take_out(first);
    game.pick_up_orbs();
    let told: Vec<(&str, i32)> = packets(&mut game, first)
        .iter()
        .filter_map(|packet| match packet {
            Clientbound::TakeItemEntity(take) => Some(("take", take.item_id.0)),
            Clientbound::RemoveEntities(gone) => Some(("remove", gone.entity_ids.0[0].0)),
            _ => None,
        })
        .collect();
    let (one, other) = (told[0].1, told[2].1);
    assert_ne!(one, other);
    let expected = [
        ("take", one),
        ("remove", one),
        ("take", other),
        ("remove", other),
    ];
    assert_eq!(told, expected);
}
