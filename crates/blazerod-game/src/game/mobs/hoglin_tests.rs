use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{Block, EntityType, Item, MobEffect, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::LegacyRandom;

use crate::game::level::tests::load;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::{Game, Input};
use crate::inventory::{Slot, Stack};
use crate::mob::{BABY_AGE, HOGLIN, Mob, PIG};
use crate::world_change::UPDATE_ALL;

const Y: f64 = FLOOR;

fn flat() -> (Game, i32) {
    let (mut game, id) = world(GameType::Creative, &[]);
    game.game_rules.values.spawn_mobs = false;
    game.run_console("difficulty hard", true);
    packets(&mut game, id);
    (game, id)
}

fn summon(game: &mut Game, line: &str) -> i32 {
    let before: Vec<i32> = game.mobs().iter().map(|mob| mob.id).collect();
    game.run_console(&format!("summon {line}"), true);
    let mut made = game.mobs().iter().map(|mob| mob.id);
    made.find(|id| !before.contains(id)).expect("summoned")
}

fn mob(game: &Game, id: i32) -> &Mob {
    game.mobs().get(id).expect("there")
}

#[test]
fn it_is_there_big_or_young_and_grows_up() {
    let (mut game, _) = flat();
    let grown = summon(&mut game, &format!("hoglin 5.5 {Y} 0.5 {{Age:0}}"));
    let young = summon(&mut game, &format!("hoglin 8.5 {Y} 0.5 {{Age:-2}}"));
    let (big, little) = (mob(&game, grown), mob(&game, young));
    assert!(std::ptr::eq(big.species, &HOGLIN));
    assert_eq!(big.species.kind, EntityType::HOGLIN);
    assert_eq!((big.max_health(), big.attack_damage()), (40.0, 6.0));
    assert_eq!(big.knockback_resistance(), f64::from(0.6_f32));
    assert_eq!(big.dimensions()[1], 1.4);
    assert!(little.baby());
    assert_eq!(little.attack_damage(), 0.5);
    assert_eq!(little.dimensions()[1], 0.85);
    for _ in 0..3 {
        game.tick();
    }
    assert!(!mob(&game, young).baby());
    assert_eq!(mob(&game, young).attack_damage(), 6.0);
}

#[test]
fn one_in_five_of_those_made_is_young() {
    let (mut game, _) = flat();
    let mut young = 0;
    for _ in 0..200 {
        let id = summon(&mut game, &format!("hoglin 5.5 {Y} 0.5"));
        let made = mob(&game, id);
        young += u32::from(made.baby());
        assert!(!made.baby() || made.age == BABY_AGE);
        game.run_console("kill @e[type=hoglin]", true);
        for _ in 0..21 {
            game.tick();
        }
    }
    assert!((20..=70).contains(&young), "{young}");
}

#[test]
fn what_its_file_says_of_turning_is_kept_and_a_new_one_says_so() {
    let (mut game, _) = flat();
    let tags = "{TimeInOverworld:120,IsImmuneToZombification:1b,CannotBeHunted:1b,Age:0}";
    let kept = summon(&mut game, &format!("hoglin 5.5 {Y} 0.5 {tags}"));
    let fresh = summon(&mut game, &format!("hoglin 8.5 {Y} 0.5"));
    let saved = mob(&game, kept).save();
    assert_eq!(saved.get("TimeInOverworld"), Some(&Tag::Int(120)));
    assert_eq!(saved.get("IsImmuneToZombification"), Some(&Tag::Byte(1)));
    assert_eq!(saved.get("CannotBeHunted"), Some(&Tag::Byte(1)));
    assert!(saved.get("Age").is_some());
    let saved = mob(&game, fresh).save();
    assert_eq!(saved.get("TimeInOverworld"), Some(&Tag::Int(0)));
    assert_eq!(saved.get("IsImmuneToZombification"), Some(&Tag::Byte(0)));
    assert_eq!(saved.get("CannotBeHunted"), Some(&Tag::Byte(0)));
}

#[test]
fn players_are_told_when_one_will_not_shake() {
    for (tags, immune) in [
        ("{Age:0}", false),
        ("{Age:0,IsImmuneToZombification:1b}", true),
    ] {
        let (mut game, id) = flat();
        summon(&mut game, &format!("hoglin 5.5 {Y} 0.5 {tags}"));
        game.tick();
        let told = packets(&mut game, id);
        let data = told.iter().find_map(|packet| match packet {
            Clientbound::SetEntityData(data) => Some(data.values.clone()),
            _ => None,
        });
        let data = data.expect("data");
        assert_eq!(data.contains(&(18, EntityValue::Boolean(true))), immune);
    }
}

#[test]
fn a_young_one_killed_gives_three_points_and_nothing_else() {
    for (age, points) in [("{Age:-200}", 3), ("{Age:0}", 5)] {
        let (mut game, id) = flat();
        let hoglin = summon(&mut game, &format!("hoglin 5.5 {Y} 0.5 {age}"));
        let kind = DAMAGE_TYPE.registry.id("minecraft:player_attack");
        game.hurt_mob(hoglin, kind.expect("a kind"), 1000.0, Some(id));
        let given: i32 = game.orbs().iter().map(|orb| orb.value * orb.count).sum();
        assert_eq!(given, points, "{age}");
        assert_eq!(game.items().iter().count() == 0, points == 3, "{age}");
    }
}

#[test]
fn one_which_vanilla_saved_young_grows_into_its_6_points() {
    let (mut game, _) = flat();
    let tags = r#"{Age:-2,attributes:[{id:"minecraft:attack_damage",base:0.5d}]}"#;
    let young = summon(&mut game, &format!("hoglin 5.5 {Y} 0.5 {tags}"));
    assert_eq!(mob(&game, young).attack_damage(), 0.5);
    for _ in 0..3 {
        game.tick();
    }
    assert_eq!(mob(&game, young).attack_damage(), 6.0);
}

/// A survival player beside a grown hoglin, `block` at five blocks east of them.
fn beside(block: Option<Block>) -> (Game, i32, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.game_rules.values.spawn_mobs = false;
    game.run_console("difficulty hard", true);
    let at = game.players[&id].player.position;
    let tags = "{IsBaby:0b,Age:0,IsImmuneToZombification:1b}";
    let hoglin = summon(
        &mut game,
        &format!("hoglin {} {Y} {} {tags}", at[0] + 2.0, at[2]),
    );
    if let Some(block) = block {
        let cell = [(at[0] + 5.0).floor() as i32, Y as i32, at[2].floor() as i32];
        game.chunks
            .change_block(cell, block.default_state(), UPDATE_ALL);
    }
    packets(&mut game, id);
    (game, id, hoglin)
}

#[test]
fn it_goes_after_a_player_and_its_blow_tosses_and_is_heard() {
    let (mut game, id, hoglin) = beside(None);
    let mut told = Vec::new();
    for _ in 0..100 {
        game.tick();
        told.extend(packets(&mut game, id));
        if game.players[&id].player.health < 20.0 {
            break;
        }
    }
    assert!(game.players[&id].player.health <= 17.0);
    let sound = i32::from(SoundEvent::ENTITY_HOGLIN_ATTACK.id());
    assert!(told.iter().any(|packet| matches!(packet,
        Clientbound::SoundEntity(heard) if heard.sound.registered() == Some(sound))));
    assert!(told.iter().any(|packet| matches!(packet,
        Clientbound::EntityEvent(event) if event.entity_id == hoglin && event.event == 4)));
}

#[test]
fn warped_fungus_keeps_it_from_anybody_and_drives_it_off() {
    let (mut game, id, hoglin) = beside(Some(Block::WARPED_FUNGUS));
    for _ in 0..60 {
        game.tick();
    }
    assert_eq!(game.players[&id].player.health, 20.0);
    let mob = mob(&game, hoglin);
    assert!(mob.hunt.target.is_none());
    assert!(mob.pacified > 150, "{}", mob.pacified);
    // Away from the fungus, which stands east of the player.
    let at = game.players[&id].player.position;
    assert!(mob.position[0] < at[0] + 2.0, "{:?}", mob.position);
}

/// The kinds of the creatures there are, and the ticks it took for the hoglin to go.
fn turning(tags: &str) -> (Vec<EntityType>, usize) {
    let (mut game, _) = flat();
    let hoglin = summon(&mut game, &format!("hoglin 5.5 {Y} 0.5 {tags}"));
    let mut ticks = 0;
    while ticks < 400 && game.mobs().get(hoglin).is_some() {
        game.tick();
        ticks += 1;
    }
    let kinds = game.mobs().iter().map(|mob| mob.species.kind).collect();
    (kinds, ticks)
}

#[test]
fn outside_the_nether_it_turns_into_a_zoglin_after_300_ticks() {
    let (kinds, ticks) = turning("{Age:0}");
    assert_eq!(kinds, [EntityType::ZOGLIN]);
    assert_eq!(ticks, 301);
    let (kinds, ticks) = turning("{Age:0,TimeInOverworld:290}");
    assert_eq!((kinds, ticks), (vec![EntityType::ZOGLIN], 11));
    for tags in [
        "{Age:0,IsImmuneToZombification:1b}",
        "{Age:0,NoAI:1b,TimeInOverworld:300}",
    ] {
        let (kinds, _) = turning(tags);
        assert_eq!(kinds, [EntityType::HOGLIN], "{tags}");
    }
}

#[test]
fn the_zoglin_is_sick_keeps_its_youth_and_name_and_a_sound_is_heard() {
    let (mut game, id) = flat();
    let tags = r#"{Age:-24000,TimeInOverworld:300,CustomName:"Bo"}"#;
    summon(&mut game, &format!("hoglin 5.5 {Y} 0.5 {tags}"));
    packets(&mut game, id);
    game.tick();
    let zoglin = game.mobs().iter().next().expect("a zoglin");
    assert_eq!(zoglin.species.kind, EntityType::ZOGLIN);
    assert!(zoglin.baby());
    assert!(zoglin.tag("CustomName").is_some());
    let nausea = zoglin.effects.get(MobEffect::NAUSEA).expect("sick");
    assert!(
        (199..=200).contains(&nausea.duration),
        "{}",
        nausea.duration
    );
    let sound = i32::from(SoundEvent::ENTITY_HOGLIN_CONVERTED_TO_ZOMBIFIED.id());
    assert!(packets(&mut game, id).iter().any(|packet| matches!(packet,
        Clientbound::Sound(heard) if heard.sound.registered() == Some(sound))));
}

#[test]
fn in_the_nether_they_stay_and_their_count_starts_over() {
    let (mut game, _) = flat();
    assert!(game.open_dimension("minecraft:the_nether"));
    let tags = "{Age:0,TimeInOverworld:299}";
    let summoned = game.in_dimension("minecraft:the_nether", |game| {
        load(game);
        ["hoglin", "piglin", "piglin_brute"].map(|kind| {
            let line = format!("{kind} 5.5 {Y} 0.5 {tags}");
            summon(game, &line)
        })
    });
    let summoned = summoned.expect("the Nether");
    for _ in 0..400 {
        game.tick();
    }
    game.in_dimension("minecraft:the_nether", |game| {
        for id in summoned {
            let mob = mob(game, id);
            assert_eq!(mob.tag("TimeInOverworld"), Some(&Tag::Int(0)));
        }
    });
}

#[test]
fn a_piglin_drops_what_it_admired_and_a_brute_keeps_its_own() {
    for (kind, sound) in [
        ("piglin", SoundEvent::ENTITY_PIGLIN_CONVERTED_TO_ZOMBIFIED),
        (
            "piglin_brute",
            SoundEvent::ENTITY_PIGLIN_BRUTE_CONVERTED_TO_ZOMBIFIED,
        ),
    ] {
        let (mut game, id) = flat();
        let tags = r#"{TimeInOverworld:300,equipment:{offhand:{id:"minecraft:gold_ingot"}}}"#;
        summon(&mut game, &format!("{kind} 5.5 {Y} 0.5 {tags}"));
        packets(&mut game, id);
        game.tick();
        let zombie = game.mobs().iter().next().expect("a zombie");
        assert_eq!(zombie.species.kind, EntityType::ZOMBIFIED_PIGLIN);
        let brute = kind == "piglin_brute";
        assert_eq!(zombie.offhand().is_some(), brute, "{kind}");
        let fell: Vec<_> = game.items().iter().map(|i| i.stack.kind.item).collect();
        let dropped: &[Item] = if brute { &[] } else { &[Item::GOLD_INGOT] };
        assert_eq!(fell, dropped, "{kind}");
        let sound = i32::from(sound.id());
        assert!(packets(&mut game, id).iter().any(|packet| matches!(packet,
            Clientbound::Sound(heard) if heard.sound.registered() == Some(sound))));
    }
}

#[test]
fn players_are_told_which_piglin_will_not_shake() {
    let (mut game, id) = flat();
    let line = format!("piglin 5.5 {Y} 0.5 {{IsImmuneToZombification:1b}}");
    summon(&mut game, &line);
    game.tick();
    let told = packets(&mut game, id);
    let immune = told.iter().any(|packet| {
        matches!(packet,
        Clientbound::SetEntityData(data)
            if data.values.contains(&(16, EntityValue::Boolean(true))))
    });
    assert!(immune);
}

/// A creative player who holds crimson fungus, and uses it on `hoglin`.
fn feed(game: &mut Game, player: i32, hoglin: i32) {
    let playing = game.players.get_mut(&player).unwrap();
    let slot = playing.hand_slot(false);
    let stack = Stack::plain(Item::CRIMSON_FUNGUS, 1);
    playing.player.inventory_mut().slots[slot] = Slot::Stack(stack);
    let input = Input::Interact {
        target: hoglin,
        offhand: false,
        location: [0.0; 3],
    };
    game.input(player, input).unwrap();
}

/// A creative player and two grown hoglins beside them.
fn pair() -> (Game, i32, [i32; 2]) {
    let (mut game, id) = world(GameType::Creative, &[]);
    game.game_rules.values.spawn_mobs = false;
    let at = game.players[&id].player.position;
    let tags = "{IsBaby:0b,Age:0,IsImmuneToZombification:1b}";
    let pair = [(2.0, 0.0), (0.0, 2.0)].map(|(x, z)| {
        let line = format!("hoglin {} {Y} {} {tags}", at[0] + x, at[2] + z);
        summon(&mut game, &line)
    });
    game.tick();
    (game, id, pair)
}

#[test]
fn two_fed_with_crimson_fungus_have_a_young_and_all_three_stay() {
    let (mut game, id, pair) = pair();
    assert!(!mob(&game, pair[0]).persistent);
    for one in pair {
        feed(&mut game, id, one);
        assert!(mob(&game, one).persistent);
    }
    for _ in 0..200 {
        game.tick();
        if game.mobs().iter().count() == 3 {
            break;
        }
    }
    let young: Vec<_> = game.mobs().iter().filter(|mob| mob.baby()).collect();
    assert_eq!(young.len(), 1);
    assert_eq!(young[0].species.kind, EntityType::HOGLIN);
    assert!(young[0].persistent);
}

#[test]
fn one_which_something_repels_does_not_fall_in_love() {
    let (mut game, id, [one, _]) = pair();
    game.entities.store.get_mut::<Mob>(one).unwrap().pacified = 200;
    feed(&mut game, id, one);
    assert!(!mob(&game, one).persistent);
    game.entities.store.get_mut::<Mob>(one).unwrap().pacified = 0;
    feed(&mut game, id, one);
    assert!(mob(&game, one).persistent);
}

#[test]
fn a_young_one_which_is_fed_grows_and_stays_and_a_fed_pig_may_still_go() {
    let (mut game, id, _) = pair();
    let at = game.players[&id].player.position;
    let tags = "{Age:-24000,IsImmuneToZombification:1b}";
    let line = format!("hoglin {} {Y} {} {tags}", at[0] - 2.0, at[2]);
    let young = summon(&mut game, &line);
    game.tick();
    feed(&mut game, id, young);
    assert!(mob(&game, young).persistent);
    assert_eq!(mob(&game, young).age, -21_619);
    // Nothing of that for the others: a pig which is fed may still go.
    let mut pig = Mob::new(&PIG, 1, 2, [0.0; 3]);
    assert!(pig.feed(3).is_some());
    assert!(!pig.persistent);
}

#[test]
fn a_blow_ends_its_calm_and_it_fights_back() {
    let (mut game, id, hoglin) = beside(None);
    game.entities.store.get_mut::<Mob>(hoglin).unwrap().pacified = 10_000;
    for _ in 0..60 {
        game.tick();
    }
    assert_eq!(game.players[&id].player.health, 20.0);
    let name = format!("p{}", 1);
    game.run_console(
        &format!("damage @e[type=hoglin,limit=1] 1 minecraft:player_attack by {name}"),
        true,
    );
    assert_eq!(mob(&game, hoglin).pacified, 0);
    for _ in 0..100 {
        game.tick();
    }
    assert!(game.players[&id].player.health < 20.0);
}

/// How far a young hoglin and the grown one which stands east of it are after 60 ticks,
/// a player of `mode` standing west of the young one. The draws are always the same: one which
/// sees the player late first walks after its parent, three times in 400 too far to be back.
fn apart_after(mode: GameType) -> f64 {
    let (mut game, id) = world(mode, &[]);
    game.entities.random = LegacyRandom::new(1);
    game.game_rules.values.spawn_mobs = false;
    game.run_console("difficulty hard", true);
    let at = game.players[&id].player.position;
    let [grown, young] = [("Age:0", 10.0), ("Age:-24000", 3.0)].map(|(age, east)| {
        let tags = format!(
            "{{{age},IsImmuneToZombification:1b,NoAI:{}}}",
            u8::from(age == "Age:0")
        );
        let line = format!("hoglin {} {Y} {} {tags}", at[0] + east, at[2]);
        summon(&mut game, &line)
    });
    for _ in 0..60 {
        game.tick();
    }
    mob(&game, grown).position[0] - mob(&game, young).position[0]
}

#[test]
fn a_young_one_follows_a_grown_one_and_not_while_it_fights() {
    assert!(apart_after(GameType::Creative) < 5.0);
    assert!(apart_after(GameType::Survival) > 7.0);
}

#[test]
fn two_which_court_strike_nobody() {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.game_rules.values.spawn_mobs = false;
    game.run_console("difficulty hard", true);
    let at = game.players[&id].player.position;
    let tags = "{IsBaby:0b,Age:0,IsImmuneToZombification:1b}";
    let pair = [(2.0, 0.0), (0.0, 2.0)].map(|(x, z)| {
        let line = format!("hoglin {} {Y} {} {tags}", at[0] + x, at[2] + z);
        summon(&mut game, &line)
    });
    game.tick();
    let health = game.players[&id].player.health;
    for one in pair {
        feed(&mut game, id, one);
        assert!(mob(&game, one).persistent);
    }
    for _ in 0..40 {
        game.tick();
    }
    assert_eq!(game.players[&id].player.health, health);
}
