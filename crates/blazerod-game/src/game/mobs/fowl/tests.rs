use blazerod_data::{Item, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::*;
use crate::game::Input;
use crate::game::mobs::tests::{only, ready, received, run};
use crate::mob::CHICKEN;

fn chicken(data: &str) -> (Game, i32, i32) {
    let (mut game, player) = ready();
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..20 {
        game.tick();
    }
    let [x, y, z] = game.players[&player].player.position;
    let line = format!("summon chicken {x} {y} {} {data}", z + 3.0);
    run(&mut game, &line);
    game.take_out(player);
    let id = only(&game).id;
    (game, player, id)
}

fn lying(game: &Game) -> Vec<(Item, i32)> {
    let items = game.items();
    let stacks = items
        .iter()
        .map(|one| (one.stack.kind.item, one.stack.count));
    stacks.collect()
}

fn sound_of(event: SoundEvent) -> String {
    format!("Registered({})", event.id())
}

#[test]
fn a_chicken_lays_the_egg_of_its_look_with_a_pop() {
    for (look, egg) in [
        ("temperate", Item::EGG),
        ("warm", Item::BROWN_EGG),
        ("cold", Item::BLUE_EGG),
    ] {
        let data = format!("{{NoAI:1b,EggLayTime:1,variant:\"{look}\"}}");
        let (mut game, player, id) = chicken(&data);
        game.tick();
        assert_eq!(lying(&game), [(egg, 1)], "{look}");
        let item = game.items().iter().next().unwrap();
        assert_eq!(item.pickup_delay, 10);
        let wait = only(&game).egg_time;
        assert!((5999..12_000).contains(&wait), "{wait}");
        let packets = received(&mut game, player).join("\n");
        let pop = sound_of(SoundEvent::ENTITY_CHICKEN_EGG);
        assert!(packets.contains(&pop), "{packets}");
        let saved = game.mobs().get(id).unwrap().save();
        assert_eq!(saved.get("EggLayTime").and_then(Tag::as_int), Some(wait));
    }
}

#[test]
fn a_chicken_falls_unhurt_and_unheard_as_a_fall() {
    let (mut game, player, _) = chicken("{NoAI:0b}");
    let [x, y, z] = game.players[&player].player.position;
    run(&mut game, "kill @e[type=chicken]");
    run(
        &mut game,
        &format!("summon chicken {x} {} {}", y + 20.0, z + 3.0),
    );
    for _ in 0..300 {
        game.tick();
    }
    let mob = game.mobs().iter().find(|mob| !mob.dead()).unwrap();
    assert_eq!((mob.health, mob.position[1]), (4.0, y));
}

#[test]
fn a_chicken_is_shown_with_its_size_health_and_looks() {
    let data = r#"{NoAI:1b,variant:"warm",sound_variant:"picky"}"#;
    let (mut game, player, _) = chicken("{NoAI:1b}");
    run(&mut game, "kill @e[type=chicken]");
    for _ in 0..30 {
        game.tick();
    }
    game.take_out(player);
    let [x, y, z] = game.players[&player].player.position;
    run(
        &mut game,
        &format!("summon chicken {x} {y} {} {data}", z + 3.0),
    );
    game.tick();
    let mob = only(&game);
    assert_eq!((mob.health, mob.eye_height()), (4.0, f64::from(0.644_f32)));
    let packets = received(&mut game, player).join("\n");
    for wanted in ["ChickenVariant(", "ChickenSoundVariant(", "Float(4.0)"] {
        assert!(packets.contains(wanted), "{wanted}: {packets}");
    }
    let fields = super::super::data(only(&game));
    let looks: Vec<u8> = fields
        .iter()
        .map(|field| field.0)
        .filter(|&at| at >= 18)
        .collect();
    assert_eq!(looks, [18, 19]);
}

#[test]
fn a_chicken_and_a_chick_have_their_voices() {
    let hurt = |sound, baby| CHICKEN.voice(sound, baby).unwrap().hurt;
    assert_eq!(hurt(0, false), SoundEvent::ENTITY_CHICKEN_HURT);
    assert_eq!(hurt(1, false), SoundEvent::ENTITY_CHICKEN_PICKY_HURT);
    assert_eq!(hurt(1, true), SoundEvent::ENTITY_BABY_CHICKEN_HURT);
}

/// The draws of an egg: none, one chick or four, by a seed found for each.
fn seed(chicks: usize) -> i64 {
    let found = (0..100_000).find(|&seed| {
        let mut random = LegacyRandom::new(seed);
        let hatches = random.next_int_bounded(8) == 0;
        let got = match hatches {
            false => 0,
            true if random.next_int_bounded(32) == 0 => 4,
            true => 1,
        };
        got == chicks
    });
    found.unwrap()
}

#[test]
fn a_thrown_egg_gives_no_chick_one_or_four_of_the_look_of_the_egg() {
    for (item, chicks, look) in [
        (Item::EGG, 0, "minecraft:temperate"),
        (Item::EGG, 1, "minecraft:temperate"),
        (Item::BROWN_EGG, 1, "minecraft:warm"),
        (Item::BLUE_EGG, 4, "minecraft:cold"),
    ] {
        let (mut game, player, _) = chicken("{NoAI:1b}");
        run(&mut game, "kill @e[type=chicken]");
        for _ in 0..30 {
            game.tick();
        }
        let [x, y, z] = game.players[&player].player.position;
        game.entities.random = LegacyRandom::new(seed(chicks));
        game.hatch(&Stack::plain(item, 1), [x, y, z + 3.0], 37.0);
        let born: Vec<&Mob> = game.mobs().iter().collect();
        assert_eq!(born.len(), chicks, "{item:?}");
        let rank = CHICKEN_VARIANT.registry.id(look).unwrap();
        for chick in born {
            assert!(chick.baby() && chick.age == BABY_AGE);
            assert_eq!((chick.variant, chick.yaw), (rank, 37.0));
            assert_eq!(chick.position, [x, y, z + 3.0]);
            assert!(chick.egg_time >= 6000);
        }
    }
}

/// An egg broken against a wall leaves its chick beside it.
#[test]
fn a_chick_is_moved_out_of_the_wall() {
    let (mut game, player, _) = chicken("{NoAI:1b}");
    run(&mut game, "kill @e[type=chicken]");
    for _ in 0..30 {
        game.tick();
    }
    let [x, y, z] = game.players[&player].player.position.map(f64::floor);
    let stone = blazerod_data::Block::STONE.default_state();
    let wall = [x as i32, y as i32, z as i32 + 3];
    game.chunks.change_block(wall, stone, 0);
    game.entities.random = LegacyRandom::new(seed(1));
    let at = [x + 0.5, y, z + 2.9];
    game.hatch(&Stack::plain(Item::EGG, 1), at, 0.0);
    let chick = only(&game);
    assert!(
        chick.position[2] <= z + 3.0 - 0.15 + 1.0e-6,
        "{:?}",
        chick.position
    );
}

/// Eggs which break on the ground, as thrown ones do: some hatch, in the look they say.
#[test]
fn a_thrown_egg_hatches_now_and_then_in_the_look_it_says() {
    for (stack, look) in [
        ("id:\"minecraft:blue_egg\"", "minecraft:cold"),
        (
            "id:\"minecraft:egg\",components:{\"minecraft:chicken/variant\":\"warm\"}",
            "minecraft:warm",
        ),
    ] {
        let (mut game, player, _) = chicken("{NoAI:1b}");
        run(&mut game, "kill @e[type=chicken]");
        for _ in 0..30 {
            game.tick();
        }
        game.entities.random = LegacyRandom::new(5);
        let [x, y, z] = game.players[&player].player.position;
        for _ in 0..40 {
            let line = format!(
                "summon egg {x} {} {} {{Item:{{{stack},count:1}}}}",
                y + 1.0,
                z + 6.0
            );
            run(&mut game, &line);
        }
        for _ in 0..40 {
            game.tick();
            game.take_out(player);
        }
        let born: Vec<&Mob> = game.mobs().iter().filter(|mob| !mob.dead()).collect();
        assert!((1..20).contains(&born.len()), "{}", born.len());
        let rank = CHICKEN_VARIANT.registry.id(look).unwrap();
        assert!(
            born.iter()
                .all(|chick| chick.baby() && chick.variant == rank),
            "{look}"
        );
    }
}
