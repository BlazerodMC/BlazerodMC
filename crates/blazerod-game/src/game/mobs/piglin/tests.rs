use crate::boat::Boat;
use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{Block, Item};
use blazerod_nbt::Tag;
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_worldgen::random::LegacyRandom;

use crate::game::mobs::tests::{ready, received, run};
use crate::game::{Game, Input};
use crate::inventory::{Slot, Stack};
use crate::item_entity::ItemEntity;
use crate::mob::PIGLIN;
use crate::mob::{Mob, Pack};
use crate::world_change::UPDATE_ALL;

/// `data` of a piglin which does not turn: these tests are in an overworld, and long.
fn staying(data: &str) -> String {
    data.replacen('{', "{IsImmuneToZombification:1b,", 1)
}

/// A player with `gold` ingots in hand, and a piglin beside them.
fn met(gold: i32, data: &str) -> (Game, i32, i32) {
    let (mut game, player) = ready();
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..20 {
        game.tick();
    }
    run(&mut game, "gamemode survival @a");
    wear(&mut game, player, FEET, Item::GOLDEN_BOOTS);
    let playing = game.players.get_mut(&player).unwrap();
    playing.player.selected_slot = 0;
    let stack = Stack::plain(Item::GOLD_INGOT, gold);
    playing.player.inventory_mut().slots[0] = Slot::Stack(stack);
    // Gold on the feet: the piglin has nothing against them.
    let [x, y, z] = playing.player.position;
    run(
        &mut game,
        &format!("summon piglin {x} {y} {} {}", z + 2.0, staying(data)),
    );
    let piglin = game.mobs().iter().next().unwrap().id;
    game.tick();
    game.take_out(player);
    (game, player, piglin)
}

/// The inventory slots of the boots and of the helmet.
const FEET: usize = 36;
const HEAD: usize = 39;

fn wear(game: &mut Game, player: i32, slot: usize, piece: Item) {
    let playing = game.players.get_mut(&player).unwrap();
    playing.player.inventory_mut().slots[slot] = Slot::Stack(Stack::plain(piece, 1));
}

const GROWN: &str = "{PersistenceRequired:1b}";

fn give(game: &mut Game, player: i32, piglin: i32) {
    let input = Input::Interact {
        target: piglin,
        offhand: false,
        location: [0.0; 3],
    };
    game.input(player, input).unwrap();
}

fn gold(game: &Game, player: i32) -> i32 {
    match &game.players[&player].player.inventory().slots[0] {
        Slot::Stack(stack) => stack.count,
        Slot::Empty => 0,
        _ => panic!("another thing"),
    }
}

fn mob(game: &Game, id: i32) -> &Mob {
    game.mobs().get(id).unwrap()
}

/// What lies on the ground, and what was thrown is no gold ingot alone.
fn thrown(game: &Game) -> usize {
    game.items().iter().count()
}

#[test]
fn it_takes_one_ingot_admires_it_and_pays() {
    let (mut game, player, piglin) = met(3, GROWN);
    give(&mut game, player, piglin);
    assert_eq!(gold(&game, player), 2);
    assert!(mob(&game, piglin).holds_in_offhand());
    // It takes no second one meanwhile.
    give(&mut game, player, piglin);
    assert_eq!(gold(&game, player), 2);
    for _ in 0..110 {
        game.tick();
    }
    assert!(mob(&game, piglin).holds_in_offhand() && thrown(&game) == 0);
    for _ in 0..15 {
        game.tick();
    }
    assert!(!mob(&game, piglin).holds_in_offhand());
    let paid = game.items().iter().next().expect("something for the gold");
    // Towards the player, who is north of it.
    assert!(paid.velocity[2] < 0.0, "{:?}", paid.velocity);
    // And again.
    give(&mut game, player, piglin);
    assert_eq!(gold(&game, player), 1);
}

#[test]
fn a_creative_player_keeps_the_gold() {
    let (mut game, player, piglin) = met(3, GROWN);
    game.players
        .get_mut(&player)
        .unwrap()
        .player
        .abilities
        .instabuild = true;
    give(&mut game, player, piglin);
    assert_eq!(gold(&game, player), 3);
    assert!(mob(&game, piglin).holds_in_offhand());
}

#[test]
fn a_child_takes_none() {
    let (mut game, player, piglin) = met(3, "{PersistenceRequired:1b,IsBaby:1b}");
    give(&mut game, player, piglin);
    assert_eq!(gold(&game, player), 3);
    assert!(!mob(&game, piglin).holds_in_offhand());
}

#[test]
fn a_hit_loses_the_ingot_and_puts_it_off_gold_for_twenty_seconds() {
    let (mut game, player, piglin) = met(3, "{PersistenceRequired:1b,NoAI:0b,Health:16f}");
    give(&mut game, player, piglin);
    run(
        &mut game,
        "damage @e[type=piglin,limit=1] 1 minecraft:player_attack by @p",
    );
    assert!(!mob(&game, piglin).holds_in_offhand());
    // It is angry now, gold or not: the player is kept alive.
    for _ in 0..390 {
        game.tick();
        game.players.get_mut(&player).unwrap().player.health = 20.0;
    }
    assert_eq!(thrown(&game), 0, "nothing is paid for it");
    // Back beside the player.
    let [x, y, z] = game.players[&player].player.position;
    let held = game.entities.store.get_mut::<Mob>(piglin).unwrap();
    held.position = [x, y, z + 2.0];
    give(&mut game, player, piglin);
    assert_eq!(gold(&game, player), 2);
    for _ in 0..20 {
        game.tick();
        game.players.get_mut(&player).unwrap().player.health = 20.0;
    }
    let held = game.entities.store.get_mut::<Mob>(piglin).unwrap();
    held.position = [x, y, z + 2.0];
    give(&mut game, player, piglin);
    assert_eq!(gold(&game, player), 1);
}

#[test]
fn a_new_one_is_a_child_one_time_in_five_and_the_grown_hold_a_weapon() {
    let mut random = LegacyRandom::new(1);
    let (mut children, mut crossbows, mut swords, mut spears, mut armoured) = (0, 0, 0, 0, 0);
    let spawn = PIGLIN.spawn.unwrap();
    for _ in 0..2000 {
        let mut one = Mob::new(&PIGLIN, 1, 2, [0.0; 3]);
        spawn(&mut one, &mut random, 0.0, &mut Pack::default());
        let worn = match one.tag("equipment") {
            Some(Tag::Compound(worn)) => format!("{:?}", worn.get("mainhand")),
            _ => String::new(),
        };
        children += u32::from(one.baby());
        if one.baby() {
            assert!(one.tag("equipment").is_none());
            continue;
        }
        let holds = one.tag("equipment").and_then(|all| match all {
            Tag::Compound(all) => all.get("mainhand"),
            _ => None,
        });
        let name = match holds {
            Some(Tag::Compound(item)) => match item.get("id") {
                Some(Tag::String(id)) => id.to_string_lossy(),
                _ => String::new(),
            },
            _ => panic!("no weapon: {worn}"),
        };
        crossbows += u32::from(name == "minecraft:crossbow");
        swords += u32::from(name == "minecraft:golden_sword");
        spears += u32::from(name == "minecraft:golden_spear");
        let pieces = match one.tag("equipment") {
            Some(Tag::Compound(all)) => all.iter().count(),
            _ => 0,
        };
        armoured += u32::try_from(pieces - 1).unwrap();
    }
    assert!((340..460).contains(&children), "{children}");
    assert!((700..900).contains(&crossbows), "{crossbows}");
    assert!((600..840).contains(&swords), "{swords}");
    assert!((40..130).contains(&spears), "{spears}");
    assert!((540..740).contains(&armoured), "{armoured}");
}

#[test]
fn the_child_flag_is_told_at_its_own_place_and_a_child_is_quicker() {
    let mut child = Mob::new(&PIGLIN, 1, 2, [0.0; 3]);
    child.set_age(-1);
    let told = crate::game::mobs::data(&child);
    assert!(told.contains(&(17, EntityValue::Boolean(true))), "{told:?}");
    assert!(told.iter().all(|one| one.0 != 16), "{told:?}");
    assert_eq!(child.young_boost().map(|boost| boost.2), Some(0.2));
    assert_eq!(child.dimensions()[0], 0.49);
}

/// A survival player and a piglin of `data` `south` blocks from them.
fn facing(south: f64, data: &str) -> (Game, i32, i32) {
    let (mut game, player) = ready();
    game.input(player, Input::Loaded).unwrap();
    run(&mut game, "gamemode survival @a");
    let [x, y, z] = game.players[&player].player.position;
    run(
        &mut game,
        &format!("summon piglin {x} {y} {} {}", z + south, staying(data)),
    );
    let piglin = game.mobs().iter().next().unwrap().id;
    (game, player, piglin)
}

/// The health the player has lost after `ticks`.
fn hurt(game: &mut Game, player: i32, ticks: u32) -> f32 {
    for _ in 0..ticks {
        game.tick();
    }
    20.0 - game.players[&player].player.health
}

#[test]
fn a_player_without_gold_is_attacked_and_one_wearing_any_is_spared() {
    let (mut game, player, _) = facing(5.0, GROWN);
    assert!(hurt(&mut game, player, 200) > 0.0);
    for (slot, piece) in [(HEAD, Item::GOLDEN_HELMET), (FEET, Item::GOLDEN_BOOTS)] {
        let (mut game, player, piglin) = facing(5.0, GROWN);
        wear(&mut game, player, slot, piece);
        assert_eq!(hurt(&mut game, player, 200), 0.0, "{slot}");
        assert_eq!(mob(&game, piglin).hunt.target, None);
    }
}

#[test]
fn a_child_and_one_admiring_attack_nobody_nor_is_a_creative_player_attacked() {
    let (mut game, player, _) = facing(2.0, "{PersistenceRequired:1b,IsBaby:1b}");
    assert_eq!(hurt(&mut game, player, 100), 0.0);
    let (mut game, player, piglin) = facing(2.0, GROWN);
    // With gold in its hand, as one which admires has.
    let held = game.entities.store.get_mut::<Mob>(piglin).unwrap();
    held.set_offhand(Some(Stack::plain(Item::GOLD_INGOT, 1).entry()));
    game.entities
        .store
        .get_mut::<Mob>(piglin)
        .unwrap()
        .admire(100);
    assert_eq!(hurt(&mut game, player, 90), 0.0);
    assert!(hurt(&mut game, player, 100) > 0.0);
    let (mut game, player, _) = facing(2.0, GROWN);
    run(&mut game, "gamemode creative @a");
    assert_eq!(hurt(&mut game, player, 100), 0.0);
}

#[test]
fn a_player_is_noticed_from_within_sixteen_blocks() {
    for (south, noticed) in [(15.5, true), (17.0, false)] {
        let (mut game, player, piglin) = facing(south, "{PersistenceRequired:1b,NoGravity:1b}");
        let [x, y, z] = game.players[&player].player.position;
        let mut seen = false;
        for _ in 0..25 {
            let held = game.entities.store.get_mut::<Mob>(piglin).unwrap();
            held.position = [x, y, z + south];
            game.tick();
            seen |= mob(&game, piglin).hunt.target == Some(player);
        }
        assert_eq!(seen, noticed, "{south}");
    }
}

#[test]
fn a_hit_by_a_gilded_player_angers_the_grown_ones_around_for_half_a_minute() {
    let (mut game, player, struck) = facing(3.0, GROWN);
    wear(&mut game, player, HEAD, Item::GOLDEN_HELMET);
    let [x, y, z] = game.players[&player].player.position;
    for (south, data) in [(6.0, GROWN), (18.0, GROWN), (22.0, GROWN)] {
        run(
            &mut game,
            &format!("summon piglin {x} {y} {} {}", z + south, staying(data)),
        );
    }
    let ids: Vec<_> = game.mobs().iter().map(|one| one.id).collect();
    run(
        &mut game,
        "damage @e[type=piglin,limit=1,sort=nearest] 1 minecraft:player_attack by @p",
    );
    assert_eq!(ids[0], struck);
    let angry: Vec<_> = ids
        .iter()
        .map(|&id| mob(&game, id).brain.angry_at.get() == Some(game.players[&player].uuid))
        .collect();
    // Within sixteen blocks of the one struck.
    assert_eq!(angry, [true, true, true, false]);
    game.tick();
    assert_eq!(mob(&game, struck).hunt.target, Some(player));
    for _ in 0..600 {
        game.tick();
        game.players.get_mut(&player).unwrap().player.health = 20.0;
    }
    assert_eq!(mob(&game, struck).brain.angry_at.get(), None);
}

#[test]
fn only_a_grown_ones_gold_ingot_is_paid_for() {
    for (data, item) in [
        (GROWN, "minecraft:diamond_block"),
        (GROWN, "minecraft:golden_apple"),
        ("{PersistenceRequired:1b,IsBaby:1b}", "minecraft:gold_ingot"),
    ] {
        let held = format!(
            "{{equipment:{{offhand:{{id:\"{item}\",count:1}}}},{}",
            &data[1..]
        );
        let (mut game, _, piglin) = met(1, &held);
        for _ in 0..200 {
            game.tick();
        }
        assert!(mob(&game, piglin).holds_in_offhand(), "{item}");
        assert_eq!(thrown(&game), 0, "{item}");
        run(
            &mut game,
            "damage @e[type=piglin,limit=1] 1 minecraft:player_attack by @p",
        );
        let child = data.contains("IsBaby");
        let kept = child || item != "minecraft:gold_ingot";
        assert_eq!(mob(&game, piglin).holds_in_offhand(), kept, "{item}");
    }
}

#[test]
fn nothing_is_thrown_to_a_spectator() {
    let (mut game, player, piglin) = met(3, GROWN);
    let watcher = crate::game::tests::join(&mut game, 7);
    let [x, y, z] = game.players[&player].player.position;
    let them = game.players.get_mut(&watcher).unwrap();
    // Nearer than the one who pays, on the far side of the piglin.
    them.player.position = [x, y, z + 3.0];
    them.player.game_mode = blazerod_world::save::GameType::Spectator;
    give(&mut game, player, piglin);
    for _ in 0..125 {
        game.tick();
    }
    let paid = game.items().iter().next().expect("something for the gold");
    assert!(paid.velocity[2] < 0.0, "{:?}", paid.velocity);
}

#[test]
fn another_item_is_not_taken_and_the_taken_ingot_is_one() {
    let (mut game, player, piglin) = met(3, GROWN);
    let held = &mut game.players.get_mut(&player).unwrap().player;
    held.inventory_mut().slots[0] = Slot::Stack(Stack::plain(Item::IRON_INGOT, 3));
    give(&mut game, player, piglin);
    assert_eq!(gold(&game, player), 3);
    assert!(!mob(&game, piglin).holds_in_offhand());
    let held = &mut game.players.get_mut(&player).unwrap().player;
    held.inventory_mut().slots[0] = Slot::Stack(Stack::plain(Item::GOLD_INGOT, 3));
    give(&mut game, player, piglin);
    let Some(Tag::Compound(worn)) = mob(&game, piglin).tag("equipment") else {
        panic!("nothing held");
    };
    let Some(Tag::Compound(ingot)) = worn.get("offhand") else {
        panic!("nothing in the other hand");
    };
    assert_eq!(ingot.get("count").and_then(Tag::as_int), Some(1));
    // It is seen to throw.
    let mut told = Vec::new();
    for _ in 0..125 {
        game.tick();
        told.extend(crate::game::movement::tests::packets(&mut game, player));
    }
    let swung = format!("{told:?}");
    assert!(swung.contains("SwingAnimation"), "{swung}");
}

#[test]
fn one_hit_by_a_creature_may_admire_again_at_once() {
    let (mut game, _, piglin) = met(1, GROWN);
    let one = game.entities.store.get_mut::<Mob>(piglin).unwrap();
    one.admire(100);
    assert!(!one.may_admire());
    one.stop_admiring(false, 400);
    assert!(one.may_admire());
    one.stop_admiring(true, 400);
    assert!(!one.may_admire());
}

/// A survival player and a brute five blocks from them, made as `/summon` makes a new one.
fn guarded(south: f64) -> (Game, i32, i32) {
    let (mut game, player) = ready();
    game.input(player, Input::Loaded).unwrap();
    run(&mut game, "gamemode survival @a");
    let [x, y, z] = game.players[&player].player.position;
    run(
        &mut game,
        &format!("summon piglin_brute {x} {y} {}", z + south),
    );
    let brute = game.mobs().iter().next().unwrap().id;
    (game, player, brute)
}

#[test]
fn a_brute_attacks_whatever_the_player_wears() {
    let (mut game, player, brute) = guarded(5.0);
    wear(&mut game, player, HEAD, Item::GOLDEN_HELMET);
    wear(&mut game, player, FEET, Item::GOLDEN_BOOTS);
    assert!(hurt(&mut game, player, 200) > 0.0);
    // A gold ingot means nothing to it.
    wear(&mut game, player, 0, Item::GOLD_INGOT);
    game.players.get_mut(&player).unwrap().player.health = 20.0;
    give(&mut game, player, brute);
    assert!(!mob(&game, brute).holds_in_offhand());
    // It sees no farther than twelve blocks.
    let (mut game, player, brute) = guarded(13.5);
    for _ in 0..25 {
        game.tick();
        assert_ne!(mob(&game, brute).hunt.target, Some(player));
    }
}

#[test]
fn a_new_brute_has_its_axe_and_keeps_its_home_when_saved() {
    let (mut game, player, brute) = guarded(30.0);
    let one = mob(&game, brute);
    let home = one.brain.home.expect("a home");
    let Some(Tag::Compound(worn)) = one.tag("equipment") else {
        panic!("empty handed");
    };
    let Some(Tag::Compound(axe)) = worn.get("mainhand") else {
        panic!("no axe");
    };
    assert_eq!(
        axe.get("id"),
        Some(&Tag::String("minecraft:golden_axe".into()))
    );
    assert_eq!((one.health, one.persistent), (50.0, false));
    let back = Mob::load(99, &one.save(), 1).unwrap();
    assert_eq!(back.brain.home, Some(home));
    // A summoned one goes once the players are far.
    let [x, y, z] = game.players[&player].player.position;
    run(&mut game, &format!("tp @a {x} {y} {}", z - 200.0));
    for _ in 0..3 {
        game.tick();
    }
    assert!(game.mobs().get(brute).is_none());
}

#[test]
fn the_dead_are_forgiven() {
    let (mut game, player, piglin) = facing(3.0, GROWN);
    wear(&mut game, player, HEAD, Item::GOLDEN_HELMET);
    run(
        &mut game,
        "damage @e[type=piglin,limit=1] 1 minecraft:player_attack by @p",
    );
    assert!(mob(&game, piglin).brain.angry_at.get().is_some());
    game.players.get_mut(&player).unwrap().player.health = 0.0;
    for _ in 0..3 {
        game.tick();
    }
    assert_eq!(mob(&game, piglin).brain.angry_at.get(), None);
}

#[test]
fn the_anger_is_saved_with_the_one_it_is_at() {
    let (mut game, player, piglin) = facing(3.0, GROWN);
    run(
        &mut game,
        "damage @e[type=piglin,limit=1] 1 minecraft:player_attack by @p",
    );
    let uuid = game.players[&player].uuid;
    let one = mob(&game, piglin);
    let left = one.brain.angry_at.left();
    let back = Mob::load(99, &one.save(), 1).unwrap();
    assert_eq!(back.brain.angry_at.get(), Some(uuid));
    assert_eq!(back.brain.angry_at.left(), left);
    assert!(left.is_some_and(|left| left > 590), "{left:?}");
}

#[test]
fn the_unseen_and_the_sneaking_are_noticed_from_nearer() {
    let noticed = |south: f64, invisible: bool| {
        let (mut game, player, piglin) = facing(south, "{PersistenceRequired:1b,NoGravity:1b}");
        if invisible {
            run(&mut game, "effect give @a minecraft:invisibility infinite");
        }
        let [x, y, z] = game.players[&player].player.position;
        (0..25).any(|_| {
            let held = game.entities.store.get_mut::<Mob>(piglin).unwrap();
            held.position = [x, y, z + south];
            game.tick();
            mob(&game, piglin).hunt.target == Some(player)
        })
    };
    // Seven in a hundred of the range for one invisible without armor: two blocks at least.
    assert!(noticed(8.0, false));
    assert!(!noticed(8.0, true));
    assert!(noticed(1.5, true));
}

#[test]
fn the_nearer_of_two_foes_is_kept() {
    let (mut game, player, struck) = facing(3.0, GROWN);
    wear(&mut game, player, HEAD, Item::GOLDEN_HELMET);
    let far = crate::game::tests::join(&mut game, 7);
    let [x, y, z] = game.players[&player].player.position;
    game.players.get_mut(&far).unwrap().player.position = [x, y, z + 14.0];
    let near_uuid = game.players[&player].uuid;
    game.hurt_piglin(struck, Some(player));
    // One farther than the target by more than four blocks turns nobody.
    game.entities
        .store
        .get_mut::<Mob>(struck)
        .unwrap()
        .hunt
        .target = Some(player);
    game.hurt_piglin(struck, Some(far));
    assert_eq!(mob(&game, struck).brain.angry_at.get(), Some(near_uuid));
    game.entities
        .store
        .get_mut::<Mob>(struck)
        .unwrap()
        .hunt
        .target = None;
    game.hurt_piglin(struck, Some(far));
    let far_uuid = game.players[&far].uuid;
    assert_eq!(mob(&game, struck).brain.angry_at.get(), Some(far_uuid));
}

#[test]
fn leather_is_not_gold_and_a_wall_hides() {
    let (mut game, player, _) = facing(5.0, GROWN);
    wear(&mut game, player, HEAD, Item::LEATHER_HELMET);
    assert!(hurt(&mut game, player, 200) > 0.0);
    let (mut game, player, piglin) = facing(5.0, GROWN);
    let [x, y, z] = game.players[&player]
        .player
        .position
        .map(|c| c.floor() as i32);
    run(
        &mut game,
        &format!(
            "fill {} {y} {} {} {} {} stone",
            x - 20,
            z + 2,
            x + 20,
            y + 3,
            z + 2
        ),
    );
    for _ in 0..60 {
        game.tick();
        assert_eq!(mob(&game, piglin).hunt.target, None);
    }
}

#[test]
fn it_is_heard_to_turn_angry_and_raises_its_arms_and_children_keep_out_of_it() {
    let (mut game, player, piglin) = facing(5.0, GROWN);
    let [x, y, z] = game.players[&player].player.position;
    let child = "{PersistenceRequired:1b,IsBaby:1b}";
    run(
        &mut game,
        &format!("summon piglin {x} {y} {} {child}", z + 7.0),
    );
    let young = game.mobs().iter().last().unwrap().id;
    let mut heard = String::new();
    for _ in 0..40 {
        game.tick();
        heard += &format!(
            "{:?}",
            crate::game::movement::tests::packets(&mut game, player)
        );
    }
    let angry = blazerod_data::SoundEvent::ENTITY_PIGLIN_ANGRY.id();
    assert!(
        heard.contains(&format!("sound: Id({angry}")) || heard.contains(&format!("({angry})")),
        "{heard}"
    );
    assert!(mob(&game, piglin).hunt.aggressive);
    run(
        &mut game,
        "damage @e[type=piglin,limit=1,sort=nearest] 1 minecraft:player_attack by @p",
    );
    assert_eq!(mob(&game, young).brain.angry_at.get(), None);
    // One it is angry at is left alone once they cannot be hurt.
    run(&mut game, "gamemode creative @a");
    for _ in 0..3 {
        game.tick();
    }
    assert_eq!(mob(&game, piglin).hunt.target, None);
}

#[test]
fn a_brute_keeps_its_anger_when_saved_and_is_worth_twenty_and_its_axe() {
    let (mut game, player, brute) = guarded(3.0);
    // What it drops, it no longer holds when its experience is counted.
    run(
        &mut game,
        "data merge entity @e[type=piglin_brute,limit=1] {drop_chances:{mainhand:0.0f}}",
    );
    run(
        &mut game,
        "damage @e[type=piglin_brute,limit=1] 1 minecraft:player_attack by @p",
    );
    let uuid = game.players[&player].uuid;
    let back = Mob::load(99, &mob(&game, brute).save(), 1).unwrap();
    assert_eq!(back.brain.angry_at.get(), Some(uuid));
    run(
        &mut game,
        "damage @e[type=piglin_brute,limit=1] 100 minecraft:player_attack by @p",
    );
    // Two orbs of a value may have joined.
    let worth: i32 = game.orbs().iter().map(|orb| orb.value * orb.count).sum();
    // One to three for what it holds (`Mob.getBaseExperienceReward`), unlike a piglin.
    assert!((21..=23).contains(&worth), "{worth}");
}

/// A piglin 2 blocks south of a player in gold, and `count` of `item` thrown down `south`
/// blocks beyond it.
fn strewn(data: &str, item: &str, count: i32, south: f64) -> (Game, i32, i32) {
    let (mut game, player, piglin) = met(1, data);
    let [x, y, z] = game.players[&player].player.position;
    run(
        &mut game,
        &format!(
            "summon item {x} {y} {} {{Item:{{id:\"{item}\",count:{count}}},PickupDelay:10s}}",
            z + 2.0 + south
        ),
    );
    (game, player, piglin)
}

fn lying(game: &Game) -> i32 {
    game.items().iter().map(|item| item.stack.count).sum()
}

#[test]
fn it_walks_to_gold_takes_one_ingot_and_pays_for_it() {
    let (mut game, _, piglin) = strewn(GROWN, "minecraft:gold_ingot", 3, 5.0);
    let mut took = None;
    for tick in 0..200 {
        game.tick();
        if mob(&game, piglin).holds_currency() {
            took = Some(tick);
            break;
        }
    }
    assert!(took.is_some_and(|tick| tick >= 5), "{took:?}");
    assert_eq!(lying(&game), 2);
    for _ in 0..125 {
        game.tick();
    }
    // Something else lies there now: what it paid.
    let paid = game
        .items()
        .iter()
        .any(|item| item.stack.kind.item != Item::GOLD_INGOT);
    assert!(paid);
}

#[test]
fn what_is_not_wanted_is_left_lying() {
    for (data, item, south, rule) in [
        (
            "{PersistenceRequired:1b,IsBaby:1b}",
            "minecraft:gold_ingot",
            0.0,
            true,
        ),
        (GROWN, "minecraft:iron_ingot", 0.0, true),
        (GROWN, "minecraft:gold_ingot", 12.0, true),
        (GROWN, "minecraft:gold_ingot", 0.0, false),
        (
            "{PersistenceRequired:1b,CanPickUpLoot:0b}",
            "minecraft:gold_ingot",
            0.0,
            true,
        ),
    ] {
        let (mut game, _, piglin) = strewn(data, item, 3, south);
        if !rule {
            run(&mut game, "gamerule mob_griefing false");
        }
        // It would stroll nearer: held where it is.
        let from = mob(&game, piglin).position;
        for _ in 0..100 {
            if south > 1.0 {
                game.entities.store.get_mut::<Mob>(piglin).unwrap().position = from;
            }
            game.tick();
            assert!(
                !mob(&game, piglin).admiring(),
                "{data} {item} {south} {rule}"
            );
        }
        assert!(
            !mob(&game, piglin).holds_in_offhand(),
            "{data} {item} {south} {rule}"
        );
        assert_eq!(lying(&game), 3);
    }
}

#[test]
fn an_ingot_is_taken_once_it_may_be_and_all_are_shown_it() {
    let (mut game, player, piglin) = strewn(GROWN, "minecraft:gold_ingot", 1, 0.0);
    let item = game.items().iter().next().unwrap().id;
    game.entities
        .store
        .get_mut::<ItemEntity>(item)
        .unwrap()
        .pickup_delay = 100;
    for _ in 0..90 {
        game.tick();
    }
    assert!(!mob(&game, piglin).holds_in_offhand());
    received(&mut game, player);
    for _ in 0..60 {
        game.tick();
    }
    assert!(mob(&game, piglin).holds_currency());
    // The last of the pile: nothing is left of it.
    assert_eq!(game.items().iter().count(), 0);
    assert!(
        received(&mut game, player)
            .join("\n")
            .contains("TakeItemEntity")
    );
}

#[test]
fn one_a_player_has_hit_takes_no_gold_for_a_while() {
    let (mut game, player, piglin) = strewn(GROWN, "minecraft:gold_ingot", 1, 0.0);
    let generic = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
    assert!(game.hurt_mob(piglin, generic, 1.0, Some(player)));
    for _ in 0..100 {
        game.tick();
        assert!(!mob(&game, piglin).holds_in_offhand());
    }
}

#[test]
fn one_which_cannot_reach_the_gold_gives_it_up() {
    let (mut game, player, piglin) = strewn(GROWN, "minecraft:gold_ingot", 3, 5.0);
    // Held where it is.
    let [x, y, z] = game.players[&player].player.position;
    let mut admired = 0;
    for _ in 0..300 {
        let held = game.entities.store.get_mut::<Mob>(piglin).unwrap();
        held.position = [x, y, z + 2.0];
        game.tick();
        admired += u32::from(mob(&game, piglin).admiring());
    }
    assert!((150..=205).contains(&admired), "{admired}");
    assert!(!mob(&game, piglin).may_seek());
}

#[test]
fn the_ingot_it_holds_is_left_when_it_dies() {
    for (rule, left) in [("true", 1), ("false", 0)] {
        let (mut game, _, piglin) = met(0, GROWN);
        run(&mut game, &format!("gamerule mob_drops {rule}"));
        let held = game.entities.store.get_mut::<Mob>(piglin).unwrap();
        held.hold_gold(Stack::plain(Item::GOLD_INGOT, 1).entry());
        game.kill_mob(piglin);
        let all = game.items();
        let ingots = all
            .iter()
            .filter(|item| item.stack.kind.item == Item::GOLD_INGOT);
        assert_eq!(ingots.count(), left, "mob_drops {rule}");
    }
}

/// Whether the piglin goes after someone, two ticks on. The player wears gold throughout.
fn after_it(game: &mut Game, piglin: i32) -> bool {
    for _ in 0..2 {
        game.tick();
    }
    mob(game, piglin).hunt.aggressive
}

/// The cell `south` of the player's feet, and the player's.
fn beside(game: &Game, player: i32, east: i32, south: i32) -> BlockPos {
    let at = game.players[&player].player.position;
    let [x, y, z] = at.map(|c| c.floor() as i32);
    BlockPos {
        x: x + east,
        y,
        z: z + south,
    }
}

fn place(game: &mut Game, at: BlockPos, block: Block) {
    let state = block.default_state();
    assert!(
        game.chunks
            .change_block([at.x, at.y, at.z], state, UPDATE_ALL)
    );
}

#[test]
fn mining_what_they_guard_turns_the_near_ones_seen_or_not() {
    for (block, angry) in [
        (Block::GOLD_BLOCK, true),
        (Block::NETHER_GOLD_ORE, true),
        (Block::GILDED_BLACKSTONE, true),
        (Block::STONE, false),
    ] {
        let (mut game, player, piglin) = met(0, GROWN);
        let at = beside(&game, player, -2, 0);
        place(&mut game, at, block);
        // Nothing of the player is to be seen.
        for east in -3..=3 {
            for up in 0..3 {
                let mut wall = beside(&game, player, east, 1);
                wall.y += up;
                place(&mut game, wall, Block::STONE);
            }
        }
        assert!(game.destroy(player, at));
        assert_eq!(after_it(&mut game, piglin), angry, "{block:?}");
    }
}

#[test]
fn a_chest_opened_angers_those_who_see_it_and_a_furnace_none() {
    for (block, walled, angry) in [
        (Block::CHEST, false, true),
        (Block::BARREL, false, true),
        (Block::ENDER_CHEST, false, true),
        (Block::FURNACE, false, false),
        (Block::CHEST, true, false),
    ] {
        let (mut game, player, piglin) = met(0, GROWN);
        let at = beside(&game, player, -2, 0);
        place(&mut game, at, block);
        if walled {
            for east in -3..=3 {
                for up in 0..3 {
                    let mut wall = beside(&game, player, east, 1);
                    wall.y += up;
                    place(&mut game, wall, Block::STONE);
                }
            }
        }
        let state = block.default_state();
        if block == Block::ENDER_CHEST {
            game.open_ender_chest(player, at);
        } else {
            game.open_container(player, at, state);
        }
        assert_eq!(after_it(&mut game, piglin), angry, "{block:?} {walled}");
    }
}

#[test]
fn only_grown_or_young_piglins_near_with_nothing_else_to_do_take_offence() {
    for (south, east, angry) in [(2.0, 0.0, true), (15.0, 0.0, true), (18.0, 0.0, false)] {
        let (mut game, player, piglin) = met(0, GROWN);
        let [x, y, z] = game.players[&player].player.position;
        run(
            &mut game,
            &format!("tp @e[type=piglin] {} {y} {}", x + east, z + south),
        );
        game.anger_piglins(player, false);
        assert_eq!(after_it(&mut game, piglin), angry, "{south}");
    }
    // One which admires its gold does not look up.
    let (mut game, player, piglin) = met(0, GROWN);
    let held = game.entities.store.get_mut::<Mob>(piglin).unwrap();
    held.hold_gold(Stack::plain(Item::GOLD_INGOT, 1).entry());
    held.admire(100);
    game.tick();
    game.anger_piglins(player, false);
    game.entities
        .store
        .get_mut::<Mob>(piglin)
        .unwrap()
        .stop_admiring(false, 0);
    assert!(!after_it(&mut game, piglin));
    // Nor anyone one who cannot be attacked.
    let (mut game, player, piglin) = met(0, GROWN);
    run(&mut game, "gamemode creative @a");
    game.anger_piglins(player, false);
    run(&mut game, "gamemode survival @a");
    assert!(!after_it(&mut game, piglin));
}

#[test]
fn a_chest_boat_opened_or_broken_angers_them_and_a_boat_none() {
    for (kind, broken, angry) in [
        ("oak_chest_boat", false, true),
        ("oak_chest_boat", true, true),
        ("oak_boat", true, false),
    ] {
        let (mut game, player, piglin) = met(0, GROWN);
        let [x, y, z] = game.players[&player].player.position;
        run(&mut game, &format!("summon {kind} {} {y} {z}", x - 2.0));
        game.tick();
        let boat = game.boats().iter().next().unwrap().id;
        if broken {
            // Knocked to the edge of breaking, so that one blow of a hand ends it.
            game.entities
                .store
                .get_mut::<Boat>(boat)
                .unwrap()
                .knock(4.0);
            game.hit_boat(player, boat, None);
            game.tick();
            assert!(game.boats().iter().next().is_none(), "{kind}");
        } else {
            game.open_cargo(player, boat);
        }
        assert_eq!(after_it(&mut game, piglin), angry, "{kind} {broken}");
    }
}
