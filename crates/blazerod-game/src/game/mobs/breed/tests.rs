use crate::game::Game;
use crate::game::mobs::tests::{ready, received, run};
use crate::mob::Mob;

fn mobs(game: &Game) -> Vec<&Mob> {
    game.mobs().iter().collect()
}

/// Ticks until there are `count` creatures, and says how many it took.
fn until(game: &mut Game, count: usize, most: u32) -> Option<u32> {
    (1..=most).find(|_| {
        game.tick();
        mobs(game).len() == count
    })
}

#[test]
fn two_cows_in_love_come_together_and_have_one_calf() {
    let (mut game, player) = ready();
    game.input(player, crate::game::Input::Loaded).unwrap();
    run(&mut game, "summon cow 0.5 -60 3.5 {InLove:600}");
    run(&mut game, "summon cow 4.5 -60 3.5 {InLove:600}");
    received(&mut game, player);
    let took = until(&mut game, 3, 400).expect("no calf");
    assert!(took >= 58, "{took}");
    let all = mobs(&game);
    let [first, second, young] = [all[0], all[1], all[2]];
    assert!(young.baby() && young.age <= -23_999, "{}", young.age);
    for parent in [first, second] {
        assert!((5_990..=6_000).contains(&parent.age), "{}", parent.age);
        assert_eq!(parent.love, 0);
    }
    let apart = |a: &Mob, b: &Mob| {
        let [x, z] = [0, 2].map(|i| a.position[i] - b.position[i]);
        x.hypot(z)
    };
    assert!(apart(young, first) < 0.5, "born where the first stands");
    assert!(apart(first, second) < 3.0, "{}", apart(first, second));
    let orbs: Vec<i32> = game.orbs().iter().map(|orb| orb.value).collect();
    let got = game.players[&player].player.xp_total;
    assert!(
        got > 0 || (orbs.len() == 1 && (1..=7).contains(&orbs[0])),
        "{orbs:?}"
    );
    let packets = received(&mut game, player).join("\n");
    assert_eq!(packets.matches("event: 18").count(), 1, "{packets}");
    for _ in 0..200 {
        game.tick();
    }
    assert_eq!(mobs(&game).len(), 3);
}

#[test]
fn one_cow_in_love_alone_or_beside_one_which_is_not_has_no_calf() {
    let (mut game, _) = ready();
    run(&mut game, "summon cow 0.5 -60 3.5 {InLove:600}");
    run(&mut game, "summon cow 2.5 -60 3.5");
    assert_eq!(until(&mut game, 3, 300), None);
}

#[test]
fn a_calf_takes_the_look_of_either_parent() {
    let mut seen = [false; 2];
    for _ in 0..24 {
        let (mut game, _) = ready();
        run(
            &mut game,
            r#"summon cow 0.5 -60 3.5 {InLove:600,variant:"cold"}"#,
        );
        run(
            &mut game,
            r#"summon cow 2.5 -60 3.5 {InLove:600,variant:"warm"}"#,
        );
        until(&mut game, 3, 400).expect("no calf");
        let all = mobs(&game);
        assert_eq!(all[2].sound, Mob::new(all[2].species, 1, 1, [0.0; 3]).sound);
        let of = [all[0].variant, all[1].variant].map(|v| v == all[2].variant);
        assert!(of[0] != of[1], "{of:?}");
        seen[usize::from(of[1])] = true;
        if seen == [true, true] {
            return;
        }
    }
    panic!("always the same parent");
}

#[test]
fn a_calf_walks_after_a_grown_cow() {
    let (mut game, _) = ready();
    run(&mut game, "summon cow 0.5 -60 3.5 {Age:-24000}");
    run(&mut game, "summon cow 7.5 -60 3.5 {NoAI:1b}");
    for _ in 0..200 {
        game.tick();
    }
    let all = mobs(&game);
    let apart = (all[1].position[0] - all[0].position[0]).hypot(all[1].position[2] - 3.5);
    assert!(apart < 4.0, "{apart}");
}

/// Each of the two may ask in the same tick.
#[test]
fn two_who_ask_at_once_have_one_calf_and_ask_no_more() {
    let (mut game, _) = ready();
    run(&mut game, "summon cow 0.5 -60 3.5 {InLove:600,NoAI:1b}");
    run(&mut game, "summon cow 2.5 -60 3.5 {InLove:600,NoAI:1b}");
    let ids: Vec<i32> = mobs(&game).iter().map(|mob| mob.id).collect();
    for (id, partner) in [(ids[0], ids[1]), (ids[1], ids[0])] {
        game.entities.store.get_mut::<Mob>(id).unwrap().bred_with = Some(partner);
    }
    game.bear_young();
    assert_eq!(mobs(&game).len(), 3);
    assert!(mobs(&game).iter().all(|mob| mob.bred_with.is_none()));
}
