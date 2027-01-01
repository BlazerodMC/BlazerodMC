//! What is the pig's own.

use blazerod_data::Item;

use super::tests::{only, ready, received, run};
use crate::game::{Game, Input};
use crate::mob::goals::Goal;
use crate::mob::{Mob, PIG, Species};

fn pig_before(data: &str) -> (Game, i32) {
    let (mut game, player) = ready();
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..20 {
        game.tick();
    }
    game.take_out(player);
    let [x, y, z] = game.players[&player].player.position;
    let command = format!("summon pig {x} {y} {} {data}", z + 2.0);
    run(&mut game, command.trim_end());
    (game, player)
}

#[test]
fn a_summoned_pig_is_shown_with_its_size_health_and_looks() {
    let (mut game, player) = pig_before(r#"{variant:"cold",sound_variant:"mini"}"#);
    game.tick();
    let mob = only(&game);
    assert_eq!(mob.species.kind, PIG.kind);
    assert_eq!((mob.health, mob.eye_height()), (10.0, f64::from(0.765_f32)));
    let saved = mob.save();
    for (key, name) in [
        ("variant", "minecraft:cold"),
        ("sound_variant", "minecraft:mini"),
    ] {
        let wanted = blazerod_nbt::Tag::String(name.into());
        let (got, wanted) = (saved.get(key), Some(&wanted));
        assert_eq!(format!("{got:?}"), format!("{wanted:?}"), "{key}");
    }
    let packets = received(&mut game, player).join("\n");
    for wanted in ["PigVariant(", "PigSoundVariant(", "Float(10.0)"] {
        assert!(packets.contains(wanted), "{wanted}: {packets}");
    }
    let looks: Vec<u8> = super::data(only(&game))
        .iter()
        .map(|field| field.0)
        .filter(|&at| at >= 18)
        .collect();
    assert_eq!(looks, [19, 20]);
}

#[test]
fn a_pig_has_its_own_voice_grown_and_young() {
    use blazerod_data::SoundEvent;
    let moody = |baby| PIG.voice(2, baby).unwrap().hurt;
    assert_eq!(moody(false), SoundEvent::ENTITY_PIG_MINI_HURT);
    assert_eq!(moody(true), SoundEvent::ENTITY_BABY_PIG_HURT);
    let names = [
        SoundEvent::ENTITY_PIG_BIG_DEATH,
        SoundEvent::ENTITY_PIG_DEATH,
        SoundEvent::ENTITY_PIG_MINI_DEATH,
    ];
    for (at, death) in names.into_iter().enumerate() {
        assert_eq!(PIG.voice(at as u16, false).unwrap().death, death);
    }
}

#[test]
fn a_dead_pig_leaves_pork_cooked_if_it_burnt() {
    for (data, meat) in [("", Item::PORKCHOP), ("{Fire:200}", Item::COOKED_PORKCHOP)] {
        let (mut game, _) = pig_before(data);
        run(&mut game, "kill @e[type=pig]");
        let dropped: Vec<Item> = game
            .items()
            .iter()
            .map(|item| item.stack.kind.item)
            .collect();
        assert!(dropped.contains(&meat), "{dropped:?}");
    }
}

/// The wheat of a cow does nothing to a pig; a carrot feeds it, and a carrot on a stick only
/// draws it.
#[test]
fn a_pig_eats_its_own_food_and_follows_a_carrot_on_a_stick() {
    for (item, love, comes) in [
        (Item::CARROT, 600, true),
        (Item::POTATO, 600, true),
        (Item::BEETROOT, 600, true),
        (Item::WHEAT, 0, false),
        (Item::CARROT_ON_A_STICK, 0, true),
    ] {
        let (mut game, player) = pig_before("{NoAI:1b}");
        let playing = game.players.get_mut(&player).unwrap();
        let slot = playing.hand_slot(false);
        playing.player.inventory_mut().slots[slot] =
            crate::inventory::Slot::Stack(crate::inventory::Stack::plain(item, 4));
        let id = only(&game).id;
        game.input(
            player,
            Input::Interact {
                target: id,
                offhand: false,
                location: [0.0; 3],
            },
        )
        .unwrap();
        assert_eq!(only(&game).love, love, "{item:?}");

        // Six blocks off, one with no mind but for what tempts it: it walks for that alone.
        static TEMPTED: Species = Species {
            goals: &[(4, Goal::Tempt(1.2))],
            ..PIG
        };
        let [x, y, z] = game.players[&player].player.position;
        run(&mut game, "kill @e[type=pig]");
        for _ in 0..30 {
            game.tick();
        }
        let pig = game.new_mob(&TEMPTED, [x, y, z + 6.0]);
        game.add_entity(pig);
        for _ in 0..80 {
            game.tick();
        }
        let pig: &Mob = game.mobs().iter().find(|mob| !mob.dead()).unwrap();
        let apart = (pig.position[2] - z).abs().max((pig.position[0] - x).abs());
        assert_eq!(apart < 3.5, comes, "{item:?} {apart}");
    }
}

/// The numbers of `Pig`: its size, its attributes, its goals with their priorities.
#[test]
fn a_pig_is_made_as_vanillas() {
    assert_eq!(PIG.size, [[0.9, 0.9, 0.765], [0.45, 0.45, 0.40625]]);
    assert_eq!(
        [PIG.max_health, PIG.speed, PIG.follow_range],
        [10.0, f64::from(0.25_f32), 16.0]
    );
    assert_eq!(
        PIG.goals,
        [
            (0, Goal::Float),
            (1, Goal::Panic(1.25)),
            (3, Goal::Breed(1.0)),
            (4, Goal::Tempt(1.2)),
            (5, Goal::FollowParent(1.1)),
            (6, Goal::Stroll(1.0)),
            (7, Goal::LookAtPlayer(6.0)),
            (8, Goal::LookAround),
        ]
    );
    assert_eq!(
        PIG.voice(1, true).unwrap().death,
        blazerod_data::SoundEvent::ENTITY_BABY_PIG_DEATH
    );
}

/// The look is that of the climate of the biome.
#[test]
fn a_pig_looks_as_its_biome_has_it() {
    let biome = |name| blazerod_data::synced::WORLDGEN_BIOME.registry.id(name);
    let look = |name| {
        blazerod_data::synced::PIG_VARIANT
            .registry
            .id(name)
            .unwrap()
    };
    for (at, variant) in [
        ("minecraft:plains", "minecraft:temperate"),
        ("minecraft:snowy_plains", "minecraft:cold"),
        ("minecraft:desert", "minecraft:warm"),
    ] {
        assert_eq!(PIG.variants_for(biome(at)), [look(variant)], "{at}");
    }
}

/// Fed, grown or young, it is heard to eat in its own voice, unless it is silent.
#[test]
fn a_fed_pig_is_heard_to_eat() {
    use blazerod_data::SoundEvent;
    for (data, heard) in [
        (
            r#"{NoAI:1b,sound_variant:"mini"}"#,
            Some(SoundEvent::ENTITY_PIG_MINI_EAT),
        ),
        (
            r#"{NoAI:1b,sound_variant:"big"}"#,
            Some(SoundEvent::ENTITY_PIG_BIG_EAT),
        ),
        (
            "{NoAI:1b,Age:-24000}",
            Some(SoundEvent::ENTITY_BABY_PIG_EAT),
        ),
        ("{NoAI:1b,Silent:1b}", None),
    ] {
        let (mut game, player) = pig_before(data);
        game.tick();
        let playing = game.players.get_mut(&player).unwrap();
        let slot = playing.hand_slot(false);
        playing.player.inventory_mut().slots[slot] =
            crate::inventory::Slot::Stack(crate::inventory::Stack::plain(Item::CARROT, 4));
        game.take_out(player);
        let target = only(&game).id;
        game.input(
            player,
            Input::Interact {
                target,
                offhand: false,
                location: [0.0; 3],
            },
        )
        .unwrap();
        let packets = received(&mut game, player);
        let sounds: Vec<&String> = packets.iter().filter(|p| p.contains("Sound")).collect();
        assert_eq!(
            sounds.len(),
            usize::from(heard.is_some()),
            "{data}: {packets:?}"
        );
        if let Some(heard) = heard {
            let id = heard.id().to_string();
            assert!(sounds[0].contains(&id), "{data}: {id} {sounds:?}");
            let written = sounds[0].split("pitch: ").nth(1).unwrap();
            let end = written.find([',', ' ']).unwrap();
            let pitch: f32 = written[..end].parse().unwrap();
            let base = if data.contains("Age") { 1.5 } else { 1.0 };
            assert!((pitch - base).abs() <= 0.2, "{data}: {pitch}");
            // As loud as any creature, where a cow is not.
            assert!(sounds[0].contains("volume: 1.0,"), "{sounds:?}");
        }
    }
    let eats = |species: &Species| species.voice(0, false).and_then(|voice| voice.eat);
    assert_eq!(eats(&PIG), Some(SoundEvent::ENTITY_PIG_BIG_EAT));
    assert_eq!(eats(&crate::mob::COW), None);
    assert!(PIG.peaceful && !PIG.despawns_far);
}
