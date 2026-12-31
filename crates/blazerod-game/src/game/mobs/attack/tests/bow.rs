use blazerod_data::{EntityType, SoundEvent};
use blazerod_nbt::Tag;

use super::*;
use crate::arrow::Arrow;

/// A skeleton which stands still, `south` blocks from the player, and has its bow.
fn archer(game: &mut Game, player: i32, [east, south]: [f64; 2]) -> i32 {
    let [x, y, z] = game.players[&player].player.position;
    let line = format!("summon skeleton {} {y} {}", x + east, z + south);
    run(game, &line);
    let id = game.mobs().iter().last().unwrap().id;
    change(game, id, |mob| mob.no_ai = true);
    id
}

/// The arrow which one shot makes.
fn shot(game: &mut Game, id: i32, player: i32) -> Arrow {
    // Given draws: the spread of the arrow is drawn.
    game.entities.random = LegacyRandom::new(7);
    change(game, id, |mob| mob.bow.shot = Some(player));
    game.mob_attacks();
    game.arrows().iter().last().unwrap().clone()
}

/// A summoned one holds a bow, which those who see it are shown.
#[test]
fn a_summoned_skeleton_holds_a_bow() {
    let (mut game, player) = ready();
    game.take_out(player);
    let id = archer(&mut game, player, [0.0, 5.0]);
    advance(&mut game);
    assert!(mob(&game, id).holds_bow());
    let sent = packets(&mut game, player);
    let held = format!("SetEquipment(SetEquipment {{ entity_id: VarInt({id})");
    assert!(sent.iter().any(|one| one.starts_with(&held)), "{sent:?}");
}

/// The arm is raised while the bow is drawn.
#[test]
fn the_drawn_bow_is_told() {
    let (mut game, player) = ready();
    let id = archer(&mut game, player, [0.0, 5.0]);
    let flags = |game: &Game| {
        let data = crate::game::mobs::data(&mob(game, id));
        let found = data.into_iter().find(|field| field.0 == 8);
        found.map(|field| format!("{:?}", field.1))
    };
    assert_eq!(flags(&game), None);
    change(&mut game, id, |mob| mob.bow.drawn = Some(3));
    assert_eq!(flags(&game), Some("Byte(1)".to_owned()));
}

/// The arrow leaves from under its eyes towards the player, lobbed, at 1.6 blocks a tick, with
/// the sound of the bow; it is its own and nobody picks it up.
#[test]
fn an_arrow_leaves_towards_the_player() {
    for [east, south] in [[10.0, 0.0], [-10.0, 0.0], [0.0, 10.0], [0.0, -10.0]] {
        let (mut game, player) = ready();
        let id = archer(&mut game, player, [east, south]);
        game.take_out(player);
        let arrow = shot(&mut game, id, player);
        let [x, y, z] = mob(&game, id).position;
        assert_eq!(
            arrow.position,
            [x, y + f64::from(1.74_f32) - f64::from(0.1_f32), z]
        );
        let [vx, vy, vz] = arrow.velocity;
        let level = (vx * vx + vz * vz).sqrt();
        // Towards the player, within the spread.
        assert!(
            (vx * -east + vz * -south) / (level * 10.0) > 0.98,
            "{vx} {vz}"
        );
        // Down to the chest, less the lob of 2 blocks in 10: about level.
        assert!((vy / level - 0.096).abs() < 0.19, "{vy} {level}");
        assert!(((level * level + vy * vy).sqrt() - 1.6).abs() < 0.25);
        assert_eq!(arrow.kind, EntityType::ARROW);
        assert_eq!(arrow.owner, Some(mob(&game, id).uuid));
        assert!(arrow.pickup == crate::arrow::Pickup::Disallowed);
        let sound = format!(
            "Registered({}), source: VarInt(5)",
            i32::from(SoundEvent::ENTITY_SKELETON_SHOOT.id())
        );
        let sent = packets(&mut game, player);
        assert!(
            sent.iter().any(|one| one.contains(&sound)),
            "{sound} {sent:?}"
        );
    }
}

/// The base damage is 2, more with the difficulty, spread by 0.57; the aim is truer and the
/// next shot comes sooner on hard.
#[test]
fn the_shot_follows_the_difficulty() {
    let (mut game, player) = ready();
    let id = archer(&mut game, player, [0.0, 10.0]);
    for (difficulty, mean, wide) in [("easy", 2.11, 0.19), ("hard", 2.33, 0.038)] {
        run(&mut game, &format!("difficulty {difficulty}"));
        let mut draws = LegacyRandom::new(7);
        let mut damage = 0.0;
        let mut most: f64 = 0.0;
        let mut rise = 0.0;
        let mut furthest: f64 = 0.0;
        for _ in 0..200 {
            change(&mut game, id, |mob| mob.bow.shot = Some(player));
            std::mem::swap(&mut game.entities.random, &mut draws);
            game.mob_attacks();
            std::mem::swap(&mut game.entities.random, &mut draws);
            let arrow = game.arrows().iter().last().unwrap().clone();
            assert!(
                (arrow.base_damage - mean).abs() < 0.575,
                "{}",
                arrow.base_damage
            );
            damage += arrow.base_damage;
            furthest = furthest.max((arrow.base_damage - mean).abs());
            let [x, _, z] = arrow.velocity;
            most = most.max((x / z).abs());
            rise += arrow.velocity[1] / z.abs();
        }
        assert!(
            (damage / 200.0 - mean).abs() < 0.05,
            "{difficulty} {damage}"
        );
        // Six times wider on easy than on hard.
        assert!(most < wide && most > wide / 4.0, "{difficulty} {most}");
        assert!(furthest > 0.3, "{difficulty} {furthest}");
        // From the eyes to the chest, and a fifth of the distance above it.
        assert!((rise / 200.0 - 0.096).abs() < 0.01, "{difficulty} {rise}");
    }
}

/// A skeleton shoots a player down to less health, who is told of it.
#[test]
fn a_skeleton_shoots_a_player() {
    let (mut game, player) = ready();
    let [x, y, z] = game.players[&player].player.position;
    run(&mut game, &format!("summon skeleton {x} {y} {}", z + 8.0));
    game.take_out(player);
    let mut shot_at = false;
    for _ in 0..900 {
        game.tick();
        shot_at |= !game.arrows().is_empty();
        if game.players[&player].player.health < 20.0 {
            break;
        }
    }
    let health = game.players[&player].player.health;
    assert!(shot_at && health < 20.0, "{health}");
    let id = game.mobs().iter().next().unwrap().id;
    let cause = format!("source_cause: VarInt({}),", id + 1);
    let sent = packets(&mut game, player);
    let struck = |one: &String| one.starts_with("DamageEvent") && one.contains(&cause);
    let damage: Vec<_> = sent
        .iter()
        .filter(|one| one.starts_with("Damage"))
        .collect();
    assert!(sent.iter().any(struck), "{cause} {damage:?}");
}

/// Killed by its arrow, the message names the skeleton.
#[test]
fn the_death_message_names_the_skeleton() {
    let (mut game, player) = ready();
    let id = archer(&mut game, player, [0.0, 3.0]);
    game.players.get_mut(&player).unwrap().player.health = 0.5;
    game.take_out(player);
    shot(&mut game, id, player);
    for _ in 0..10 {
        game.tick();
    }
    let sent = packets(&mut game, player).join("\n");
    let key = |name: &str| format!("{:?}", name.as_bytes());
    let key = |name: &str| key(name).trim_matches(['[', ']']).to_owned();
    for name in ["death.attack.arrow", "entity.minecraft.skeleton"] {
        assert!(sent.contains(&key(name)), "{name} {sent}");
    }
}

/// An arrow of a skeleton spares nobody else: a zombie in its way is hurt.
#[test]
fn an_arrow_hurts_a_creature_in_its_way() {
    let (mut game, player) = ready();
    let id = archer(&mut game, player, [0.0, 10.0]);
    let other = summon(&mut game, player, [0.0, 0.0, 8.0], "{NoAI:1b,Health:20f}");
    shot(&mut game, id, player);
    for _ in 0..10 {
        game.tick();
    }
    assert!(mob(&game, other).health < 20.0);
    assert_eq!(mob(&game, id).health, 20.0);
}

/// Those who already see it are told of the arms it raises and of the bow it draws, and of
/// their end, as the values change.
#[test]
fn a_change_is_told_to_those_who_see_it() {
    let (mut game, player) = ready();
    let id = archer(&mut game, player, [0.0, 5.0]);
    // One in twenty is made left-handed, which shares the byte of the arms.
    change(&mut game, id, |mob| mob.left_handed = false);
    advance(&mut game);
    game.take_out(player);
    let told = |game: &mut Game, field: &str| {
        game.tick();
        let sent = packets(game, player);
        let data = format!("SetEntityData(SetEntityData {{ entity_id: {id},");
        sent.iter()
            .any(|one| one.starts_with(&data) && one.contains(field))
    };
    assert!(!told(&mut game, "(8, "));
    change(&mut game, id, |mob| mob.bow.drawn = Some(0));
    assert!(told(&mut game, "(8, Byte(1))"));
    change(&mut game, id, |mob| mob.bow.drawn = None);
    assert!(told(&mut game, "(8, Byte(0))"));
    change(&mut game, id, |mob| mob.hunt.aggressive = true);
    assert!(told(&mut game, "(15, Byte(5))"));
    change(&mut game, id, |mob| mob.hunt.aggressive = false);
    assert!(told(&mut game, "(15, Byte(1))"));
}

/// A strike by the difficulty: the arrow of a creature hurts less on easy, more on hard.
#[test]
fn its_arrow_hurts_by_the_difficulty() {
    let health = |difficulty: &str| {
        let (mut game, player) = ready();
        let id = archer(&mut game, player, [0.0, 3.0]);
        run(&mut game, &format!("difficulty {difficulty}"));
        let arrow = shot(&mut game, id, player).id;
        let arrow = game.entities.store.get_mut::<Arrow>(arrow).unwrap();
        arrow.base_damage = 2.0;
        arrow.velocity = [0.0, 0.0, -1.6];
        for _ in 0..5 {
            game.tick();
        }
        game.players[&player].player.health
    };
    // 2 at 1.6 blocks a tick, rounded up: 4.
    assert_eq!(health("easy"), 17.0);
    assert_eq!(health("normal"), 16.0);
    assert_eq!(health("hard"), 14.0);
}

/// Without a bow it does not shoot; with one it raises its arms, and lowers them and the bow
/// when its target can no longer be hurt.
#[test]
fn it_shoots_only_with_a_bow_and_lowers_it() {
    let (mut game, player) = ready();
    let [x, y, z] = game.players[&player].player.position;
    run(
        &mut game,
        &format!("summon skeleton {x} {y} {} {{Silent:1b}}", z + 8.0),
    );
    let bare = game.mobs().iter().next().unwrap().id;
    change(&mut game, bare, |mob| mob.hunt.target = Some(player));
    for _ in 0..80 {
        game.tick();
    }
    assert!(!mob(&game, bare).hunt.aggressive && game.arrows().is_empty());
    run(&mut game, "kill @e[type=skeleton]");
    run(&mut game, &format!("summon skeleton {x} {y} {}", z + 8.0));
    let armed = game.mobs().iter().last().unwrap().id;
    change(&mut game, armed, |mob| mob.hunt.target = Some(player));
    for _ in 0..20 {
        game.tick();
    }
    let now = mob(&game, armed);
    assert!(now.hunt.aggressive && now.bow.drawn.is_some());
    run(&mut game, "gamemode creative @a");
    for _ in 0..5 {
        game.tick();
    }
    let now = mob(&game, armed);
    assert!(!now.hunt.aggressive && now.bow.drawn.is_none());
}

/// The next arrow comes after two seconds, after one on hard.
#[test]
fn hard_draws_again_sooner() {
    let (mut game, player) = ready();
    let id = archer(&mut game, player, [0.0, 5.0]);
    for (difficulty, wait) in [("easy", 40), ("normal", 40), ("hard", 20)] {
        run(&mut game, &format!("difficulty {difficulty}"));
        change(&mut game, id, |mob| mob.bow.wait = 40);
        shot(&mut game, id, player);
        assert_eq!(mob(&game, id).bow.wait, wait, "{difficulty}");
    }
}

#[test]
fn a_silent_skeleton_shoots_without_a_sound() {
    let (mut game, player) = ready();
    let id = archer(&mut game, player, [0.0, 5.0]);
    change(&mut game, id, |mob| mob.set_tag("Silent", Tag::Byte(1)));
    game.take_out(player);
    shot(&mut game, id, player);
    let sound = format!(
        "Registered({})",
        i32::from(SoundEvent::ENTITY_SKELETON_SHOOT.id())
    );
    let sent = packets(&mut game, player);
    assert!(sent.iter().all(|one| !one.contains(&sound)), "{sent:?}");
}

/// The enchantments of the bow it holds go with its arrow: Flame as it leaves, Power and Punch
/// where it arrives.
#[test]
fn a_skeleton_shoots_with_the_enchantments_of_its_bow() {
    let (mut game, player) = ready();
    let id = archer(&mut game, player, [0.0, 5.0]);
    let plain = shot(&mut game, id, player);
    assert!(plain.fire <= 0);
    let [x, y, z] = game.players[&player].player.position;
    let bow = "{id:\"minecraft:bow\",count:1,components:{\"minecraft:enchantments\":\
               {\"minecraft:flame\":1,\"minecraft:power\":2}}}";
    let line = format!(
        "summon skeleton {x} {y} {} {{NoAI:1b,equipment:{{mainhand:{bow}}}}}",
        z + 5.0
    );
    run(&mut game, &line);
    let armed = game.mobs().iter().last().unwrap().id;
    let arrow = shot(&mut game, armed, player);
    assert_eq!(arrow.fire, 2000);
    let weapon = arrow.weapon.expect("the bow");
    assert_eq!(
        crate::tool::enchantment(Some(&weapon), "minecraft:power"),
        2
    );
}
