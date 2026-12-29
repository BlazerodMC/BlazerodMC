use blazerod_protocol::play::serverbound::PlayerActionKind as Kind;

use super::*;
use crate::block::cases;
use crate::game::breaking::tests::{AT, dig, hold};
use crate::game::movement::tests::{FLOOR, advance, arrive, go, packets, world};
use crate::game::{CommandRules, Input};
use crate::inventory::{BUILD_BUDGET, Inventory};

/// An eater in survival at 10 food and 1.0 saturation, and another player beside them.
fn table(item: &str, components: Option<Compound>) -> (Game, i32, i32) {
    let (mut game, eater) = world(GameType::Survival, &[]);
    let watcher = arrive(&mut game, GameType::Creative, 2);
    advance(&mut game, &[]);
    advance(&mut game, &[]);
    hold(&mut game, eater, 0, item, components);
    let player = &mut game.players.get_mut(&eater).unwrap().player;
    (player.food, player.saturation) = (10, 1.0);
    packets(&mut game, eater);
    packets(&mut game, watcher);
    (game, eater, watcher)
}

fn begin(game: &mut Game, id: i32, offhand: bool) {
    let input = Input::UseItem {
        sequence: 1,
        offhand,
        rotation: [0.0, 0.0],
    };
    game.input(id, input).unwrap();
}

fn run(game: &mut Game, ticks: usize) {
    for _ in 0..ticks {
        advance(game, &[]);
    }
}

fn food_of(game: &Game, id: i32) -> (i32, f32) {
    let player = &game.players[&id].player;
    (player.food, player.saturation)
}

/// The item and count of the `Inventory` slot.
fn slot(game: &mut Game, id: i32, slot: usize) -> Option<(&'static str, i32)> {
    let player = &mut game.players.get_mut(&id).unwrap().player;
    match &player.inventory_mut().slots[slot] {
        Slot::Stack(stack) => Some((stack.kind.item.name(), stack.count)),
        _ => None,
    }
}

fn give(game: &mut Game, id: i32, entries: &[(i8, &str, i32)]) {
    let list = entries.iter().map(|&(slot, item, count)| {
        let mut entry = Compound::new();
        entry.insert("Slot", Tag::Byte(slot));
        entry.insert("id", Tag::String(item.into()));
        entry.insert("count", Tag::Int(count));
        Tag::Compound(entry)
    });
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(list.collect()));
    let player = &mut game.players.get_mut(&id).unwrap().player;
    *player.inventory_mut() = Inventory::read(&file);
}

/// Puts bread in the other hand.
fn in_off_hand(game: &mut Game, id: i32, count: i32) {
    let bread = Item::from_name("minecraft:bread").unwrap();
    let mut entry = Compound::new();
    entry.insert("id", Tag::String("minecraft:bread".into()));
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player
        .inventory_mut()
        .fill(40, Stack::new(bread, count, entry));
}

fn component(name: &str, fields: &[(&str, Tag)]) -> Option<Compound> {
    let mut value = Compound::new();
    for (key, tag) in fields {
        value.insert(*key, tag.clone());
    }
    let mut components = Compound::new();
    components.insert(name, Tag::Compound(value));
    Some(components)
}

fn sounds(packets: &[Clientbound<'static>]) -> usize {
    let is_sound = |p: &&Clientbound| matches!(p, Clientbound::Sound(_));
    packets.iter().filter(is_sound).count()
}

fn flags(game: &Game, id: i32) -> u8 {
    let data = &game.players[&id].body.data;
    data.byte(LIVING_FLAGS)
}

fn consumable_drinks(item: &str) -> bool {
    let item = blazerod_data::Item::from_name(item).unwrap();
    item.defaults().consumable.is_some_and(|one| one.drinks)
}

/// What a player at 10 food and 1.0 saturation sees of each item with a `consumable`, as vanilla
/// 26.4.1 had it, pinned by the digests of one line an item: its duration, the remaining ticks at
/// which it is heard, the food and saturation once eaten, whether it can always be eaten, what
/// stays in the hand, the cooldown (`-` for none) and whether it is drunk.
#[test]
fn each_consumable_is_eaten_as_vanilla_does() {
    let mut lines = Vec::new();
    for item in (0..).map_while(blazerod_data::Item::from_id) {
        let defaults = item.defaults();
        if defaults.consumable.is_none() {
            continue;
        }
        let item = item.name();
        let (mut game, eater, watcher) = table(item, None);
        // Those which can only be eaten when hungry are.
        begin(&mut game, eater, false);
        let mut heard = Vec::new();
        let mut last = Vec::new();
        let mut ticks = 0;
        while flags(&game, eater) == USING {
            assert!(ticks < 1000, "{item}");
            ticks += 1;
            advance(&mut game, &[]);
            last = packets(&mut game, watcher);
            if flags(&game, eater) == USING && sounds(&last) > 0 {
                heard.push(ticks);
            }
        }
        assert_eq!(flags(&game, eater), 0, "{item}");
        let heard = heard.iter().map(|at| (ticks - at + 1).to_string());
        let heard = listed(heard.collect());
        let (food, saturation) = food_of(&game, eater);
        let always = defaults.food.is_some_and(|food| food.always);
        let rest = slot(&mut game, eater, 0).map_or("-", |(rest, count)| {
            assert_eq!(count, 1, "{item}");
            rest
        });
        let cooled = packets(&mut game, eater);
        let cooled = cooled.iter().filter_map(|p| match p {
            Clientbound::Cooldown(c) => Some(c.duration.0.to_string()),
            _ => None,
        });
        let cooled = listed(cooled.collect());
        // The end: the consuming sound, and with food the sound again and the burp. The ominous
        // bottle also has a sound of its own to play once drunk, and so has the bad omen it gives.
        let wanted = match item {
            _ if defaults.food.is_some() => 3,
            "minecraft:ominous_bottle" => 3,
            _ => 1,
        };
        assert_eq!(sounds(&last), wanted, "{item}");
        let drinks = consumable_drinks(item);
        lines.push(format!(
            "{item} {ticks} {heard} {food} {saturation:?} {always} {rest} {cooled} {drinks}"
        ));
    }
    let every = "24,20,16,12,8,4";
    for (item, ticks, heard, after) in [
        ("apple", 32, every, "14 3.4 false - - false"),
        (
            "mushroom_stew",
            32,
            every,
            "16 8.200001 false minecraft:bowl - false",
        ),
        ("golden_apple", 32, every, "14 10.6 true - - false"),
        (
            "milk_bucket",
            32,
            every,
            "10 1.0 false minecraft:bucket - true",
        ),
        ("dried_kelp", 16, "12,8,4", "11 1.6 false - - false"),
        ("rotten_flesh", 32, every, "14 1.8 false - - false"),
        (
            "potion",
            32,
            every,
            "10 1.0 false minecraft:glass_bottle - true",
        ),
        ("chorus_fruit", 32, every, "14 3.4 true - 20 false"),
        (
            "honey_bottle",
            40,
            "28,24,20,16,12,8,4",
            "16 2.2 true minecraft:glass_bottle - true",
        ),
        ("ominous_bottle", 32, every, "10 1.0 false - - true"),
    ] {
        let shown = format!("minecraft:{item} {ticks} {heard} {after}");
        assert!(lines.contains(&shown), "{shown}: {lines:#?}");
    }
    cases::check(
        "eating",
        &lines,
        10,
        &[
            0xaf2a209bfc109f8b,
            0x9b4246d0416f9b0c,
            0x9916b3dc7cc5c97d,
            0xd9d9b07f30f36eb3,
            0xdfbba2edab0649cc,
        ],
    );
}

/// The values with commas between them, `-` for none.
fn listed(values: Vec<String>) -> String {
    match values.join(",") {
        none if none.is_empty() => "-".to_owned(),
        values => values,
    }
}

#[test]
fn the_eater_is_told_the_end_and_hears_nothing_of_their_own() {
    let (mut game, eater, _) = table("minecraft:apple", None);
    // Another who has the chunk of the eater, and so sees them.
    let other = crate::game::visibility::tests::enter(&mut game, 3, GameType::Creative);
    go(&mut game, other, [1.0, FLOOR, 0.5], true);
    game.update_view(other);
    run(&mut game, 2);
    packets(&mut game, eater);
    packets(&mut game, other);
    begin(&mut game, eater, false);
    let mut own = Vec::new();
    let mut seen = Vec::new();
    for _ in 0..33 {
        advance(&mut game, &[]);
        own.extend(packets(&mut game, eater));
        seen.extend(packets(&mut game, other));
    }
    let done = |p: &Clientbound| matches!(p, Clientbound::EntityEvent(e) if e.event == 9);
    assert_eq!(own.iter().filter(|p| done(p)).count(), 1);
    assert_eq!(seen.iter().filter(|p| done(p)).count(), 0);
    assert_eq!(sounds(&own), 0);
    // Six while eating, then three.
    assert_eq!(sounds(&seen), 9);
    // Both see the flags rise and fall.
    for packets in [own, seen] {
        let told: Vec<i8> = packets
            .iter()
            .filter_map(|p| match p {
                Clientbound::SetEntityData(data) if data.entity_id == eater => Some(data),
                _ => None,
            })
            .flat_map(|data| data.values.iter())
            .filter_map(|value| match value {
                (LIVING_FLAGS, blazerod_protocol::play::entity::EntityValue::Byte(f)) => Some(*f),
                _ => None,
            })
            .collect();
        assert_eq!(told, [1, 0]);
    }
}

#[test]
fn a_full_player_eats_only_what_can_always_be() {
    for (item, mode, starts) in [
        ("minecraft:apple", GameType::Survival, false),
        ("minecraft:golden_apple", GameType::Survival, true),
        ("minecraft:milk_bucket", GameType::Survival, true),
        ("minecraft:apple", GameType::Creative, true),
        ("minecraft:golden_apple", GameType::Spectator, false),
        ("minecraft:stone", GameType::Survival, false),
    ] {
        let (mut game, id) = world(mode, &[]);
        hold(&mut game, id, 0, item, None);
        begin(&mut game, id, false);
        assert_eq!(flags(&game, id) & USING != 0, starts, "{item} {mode:?}");
    }
}

#[test]
fn creative_eats_and_keeps_the_stack() {
    let (mut game, id) = world(GameType::Creative, &[]);
    hold(&mut game, id, 0, "minecraft:mushroom_stew", None);
    game.players.get_mut(&id).unwrap().player.food = 3;
    begin(&mut game, id, false);
    run(&mut game, 32);
    assert_eq!(food_of(&game, id).0, 9);
    assert_eq!(slot(&mut game, id, 0), Some(("minecraft:mushroom_stew", 1)));
}

#[test]
fn the_off_hand_eats_and_a_hotbar_change_does_not_stop_it() {
    let (mut game, eater, _) = table("minecraft:stone", None);
    in_off_hand(&mut game, eater, 2);
    begin(&mut game, eater, true);
    assert_eq!(flags(&game, eater), USING | OFF_HAND);
    game.input(eater, Input::HeldSlot(3)).unwrap();
    run(&mut game, 32);
    assert_eq!(food_of(&game, eater).0, 15);
    assert_eq!(slot(&mut game, eater, 40), Some(("minecraft:bread", 1)));
    // Vanilla leaves the hand in the flags.
    assert_eq!(flags(&game, eater), OFF_HAND);
}

#[test]
fn what_ends_a_use_leaves_the_food_whole() {
    type End = fn(&mut Game, i32);
    let ends: [(&str, End); 8] = [
        ("release", |g, id| dig(g, id, Kind::ReleaseUseItem, AT, 0)),
        ("cancel", |g, id| dig(g, id, Kind::CancelUseItem, AT, 0)),
        ("swap", |g, id| dig(g, id, Kind::SwapItemWithOffhand, AT, 0)),
        ("slot", |g, id| g.input(id, Input::HeldSlot(1)).unwrap()),
        ("drop", |g, id| dig(g, id, Kind::DropAllItems, AT, 0)),
        ("spectator", |g, id| {
            g.set_command_rules(CommandRules {
                operators: [(1, 2)].into_iter().collect(),
                ..CommandRules::default()
            });
            let command = Input::ChatCommand("gamemode spectator".to_owned());
            g.input(id, command).unwrap();
        }),
        ("other stack", |g, id| {
            give(g, id, &[(0, "minecraft:apple", 4)])
        }),
        ("death", |g, id| {
            assert!(g.hurt(id, "minecraft:generic_kill", 1000.0));
        }),
    ];
    for (name, end) in ends {
        let (mut game, eater, _) = table("minecraft:stone", None);
        // The same food in the next slot and the other hand: what ends the use is what was done,
        // not another item in the hand.
        give(
            &mut game,
            eater,
            &[(0, "minecraft:bread", 4), (1, "minecraft:bread", 4)],
        );
        in_off_hand(&mut game, eater, 4);
        game.rules.keep_inventory = true;
        begin(&mut game, eater, false);
        run(&mut game, 20);
        end(&mut game, eater);
        run(&mut game, 20);
        assert_eq!(flags(&game, eater) & USING, 0, "{name}");
        assert_eq!(food_of(&game, eater).0, 10, "{name}");
    }
}

#[test]
fn being_hurt_or_getting_more_of_the_same_does_not_end_a_use() {
    let (mut game, eater, _) = table("minecraft:bread", None);
    begin(&mut game, eater, false);
    run(&mut game, 10);
    assert!(game.hurt(eater, "minecraft:cactus", 1.0));
    give(&mut game, eater, &[(0, "minecraft:bread", 5)]);
    // Nor the slot already held, chosen again.
    game.input(eater, Input::HeldSlot(0)).unwrap();
    // A second start changes nothing.
    begin(&mut game, eater, false);
    run(&mut game, 22);
    assert_eq!(slot(&mut game, eater, 0), Some(("minecraft:bread", 4)));
}

#[test]
fn the_remainder_of_one_of_a_stack_goes_elsewhere_or_falls() {
    let (mut game, eater, _) = table("minecraft:stone", None);
    give(&mut game, eater, &[(0, "minecraft:mushroom_stew", 2)]);
    begin(&mut game, eater, false);
    run(&mut game, 32);
    assert_eq!(
        slot(&mut game, eater, 0),
        Some(("minecraft:mushroom_stew", 1))
    );
    assert_eq!(slot(&mut game, eater, 1), Some(("minecraft:bowl", 1)));
    let mut full: Vec<(i8, &str, i32)> = (1..36).map(|at| (at, "minecraft:stone", 64)).collect();
    full.push((-106, "minecraft:stone", 64));
    full.push((0, "minecraft:mushroom_stew", 2));
    let (mut game, eater, _) = table("minecraft:stone", None);
    give(&mut game, eater, &full);
    begin(&mut game, eater, false);
    let before = game.items().len();
    run(&mut game, 32);
    assert_eq!(game.items().len(), before + 1);
}

#[test]
fn a_cooldown_refuses_until_it_ends_and_says_so() {
    let (mut game, eater, _) = table("minecraft:stone", None);
    give(&mut game, eater, &[(0, "minecraft:chorus_fruit", 4)]);
    begin(&mut game, eater, false);
    run(&mut game, 32);
    packets(&mut game, eater);
    begin(&mut game, eater, false);
    assert_eq!(flags(&game, eater) & USING, 0);
    // The tick of the meal is the first of the twenty.
    run(&mut game, 18);
    begin(&mut game, eater, false);
    assert_eq!(flags(&game, eater) & USING, 0);
    let told = |game: &mut Game| {
        let told = packets(game, eater).into_iter().filter_map(|p| match p {
            Clientbound::Cooldown(c) => Some((c.group.as_str().to_owned(), c.duration.0)),
            _ => None,
        });
        told.collect::<Vec<_>>()
    };
    assert_eq!(told(&mut game), []);
    run(&mut game, 1);
    assert_eq!(told(&mut game), [("minecraft:chorus_fruit".to_owned(), 0)]);
    begin(&mut game, eater, false);
    assert_eq!(flags(&game, eater) & USING, USING);
}

#[test]
fn a_respawn_forgets_the_cooldowns() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let playing = game.players.get_mut(&id).unwrap();
    playing
        .cooldowns
        .insert("minecraft:chorus_fruit".to_owned(), u32::MAX);
    assert!(game.hurt(id, "minecraft:generic_kill", 1000.0));
    game.input(id, Input::ClientCommand(0)).unwrap();
    run(&mut game, 2);
    assert!(game.players[&id].cooldowns.is_empty());
}

#[test]
fn the_components_of_a_stack_replace_those_of_its_item() {
    // No time at all: eaten at once, whatever comes after in the same tick.
    let quick = component(
        "minecraft:consumable",
        &[("consume_seconds", Tag::Float(0.0))],
    );
    let (mut game, eater, _) = table("minecraft:bread", quick);
    begin(&mut game, eater, false);
    assert_eq!(food_of(&game, eater).0, 15);
    assert_eq!((flags(&game, eater), slot(&mut game, eater, 0)), (0, None));
    // A food of its own, on an item which is none.
    let mut edible = component("minecraft:consumable", &[]).unwrap();
    let meal = component(
        "minecraft:food",
        &[("nutrition", Tag::Int(3)), ("saturation", Tag::Float(2.0))],
    );
    for (key, value) in meal.unwrap().iter() {
        edible.insert(key.clone(), value.clone());
    }
    let (mut game, eater, _) = table("minecraft:stick", Some(edible));
    begin(&mut game, eater, false);
    run(&mut game, 32);
    assert_eq!(food_of(&game, eater), (13, 3.0));
    // Removed: the bread is no longer eaten.
    let mut gone = Compound::new();
    gone.insert("!minecraft:consumable", Tag::Compound(Compound::new()));
    let (mut game, eater, _) = table("minecraft:bread", Some(gone));
    begin(&mut game, eater, false);
    assert_eq!(flags(&game, eater), 0);
}

/// `Consumable.startConsuming` without a duration: no flags, no event, and what the other hand
/// does goes on. A copied remainder makes the next one wait.
#[test]
fn a_meal_of_no_time_is_over_with_its_packet() {
    let mut quick = component(
        "minecraft:consumable",
        &[("consume_seconds", Tag::Float(0.0))],
    )
    .unwrap();
    let mut data = Compound::new();
    data.insert("a", Tag::List(vec![Tag::Int(1); BUILD_BUDGET]));
    let mut components = Compound::new();
    components.insert("minecraft:custom_data", Tag::Compound(data));
    let left = component(
        "minecraft:use_remainder",
        &[
            ("id", Tag::String("minecraft:bowl".into())),
            ("components", Tag::Compound(components)),
        ],
    );
    for (key, value) in left.unwrap().iter() {
        quick.insert(key.clone(), value.clone());
    }
    let (mut game, eater, _) = table("minecraft:bread", Some(quick));
    in_off_hand(&mut game, eater, 1);
    begin(&mut game, eater, true);
    let again = Input::UseItem {
        sequence: 2,
        offhand: false,
        rotation: [0.0, 0.0],
    };
    assert!(!game.must_wait(eater, &again));
    begin(&mut game, eater, false);
    assert_eq!(food_of(&game, eater).0, 15);
    assert_eq!(slot(&mut game, eater, 0), Some(("minecraft:bowl", 1)));
    assert_eq!(flags(&game, eater), USING | OFF_HAND);
    let ended = |p: &Clientbound| matches!(p, Clientbound::EntityEvent(_));
    assert!(!packets(&mut game, eater).iter().any(ended));
    assert!(game.must_wait(eater, &again));
    run(&mut game, 32);
    assert!(!game.must_wait(eater, &again));
    assert_eq!(food_of(&game, eater).0, 20);
}

#[test]
fn hostile_components_do_no_harm() {
    for seconds in [f32::NAN, -1.0, f32::INFINITY, f32::MAX] {
        for name in ["minecraft:consumable", "minecraft:use_cooldown"] {
            let odd = component(
                name,
                &[
                    ("consume_seconds", Tag::Float(seconds)),
                    ("seconds", Tag::Float(seconds)),
                    ("cooldown_group", Tag::String("not a name!".into())),
                ],
            );
            let (mut game, eater, _) = table("minecraft:bread", odd);
            begin(&mut game, eater, false);
            run(&mut game, 40);
        }
    }
    let odd = component("minecraft:use_remainder", &[("id", Tag::Int(4))]);
    let (mut game, eater, _) = table("minecraft:bread", odd);
    begin(&mut game, eater, false);
    run(&mut game, 32);
    assert_eq!(slot(&mut game, eater, 0), None);
}

#[test]
fn the_dead_eat_nothing_and_a_patched_food_may_always_be_eaten() {
    let (mut game, id) = world(GameType::Survival, &[]);
    assert!(game.hurt(id, "minecraft:generic_kill", 1000.0));
    hold(&mut game, id, 0, "minecraft:golden_apple", None);
    begin(&mut game, id, false);
    assert_eq!(flags(&game, id), 0);
    let meal = component(
        "minecraft:food",
        &[
            ("nutrition", Tag::Int(3)),
            ("saturation", Tag::Float(2.0)),
            ("can_always_eat", Tag::Byte(1)),
        ],
    );
    let (mut game, id) = world(GameType::Survival, &[]);
    hold(&mut game, id, 0, "minecraft:bread", meal);
    begin(&mut game, id, false);
    assert_eq!(flags(&game, id), USING);
}

/// Eats or drinks what is in hand, to the end.
fn consume(game: &mut Game, id: i32) {
    begin(game, id, false);
    run(game, 41);
}

/// `(effect, duration, amplifier)` of those of the player.
fn effects(game: &Game, id: i32) -> Vec<(MobEffect, i32, u8)> {
    let held = game.players[&id].player.effects.iter();
    held.map(|(effect, i)| (effect, i.duration, i.amplifier))
        .collect()
}

#[test]
fn food_and_drinks_give_their_effects() {
    let golden: &[_] = &[
        (MobEffect::REGENERATION, 100, 1),
        (MobEffect::ABSORPTION, 2400, 0),
    ];
    let enchanted: &[_] = &[
        (MobEffect::REGENERATION, 400, 1),
        (MobEffect::RESISTANCE, 6000, 0),
        (MobEffect::FIRE_RESISTANCE, 6000, 0),
        (MobEffect::ABSORPTION, 2400, 3),
    ];
    let pufferfish: &[_] = &[
        (MobEffect::HUNGER, 300, 2),
        (MobEffect::NAUSEA, 300, 0),
        (MobEffect::POISON, 1200, 1),
    ];
    for (item, wanted) in [
        ("minecraft:golden_apple", golden),
        ("minecraft:enchanted_golden_apple", enchanted),
        ("minecraft:pufferfish", pufferfish),
        ("minecraft:spider_eye", &[(MobEffect::POISON, 100, 0)][..]),
        ("minecraft:bread", &[][..]),
    ] {
        let (mut game, eater, _) = table(item, None);
        begin(&mut game, eater, false);
        // Until the meal ends; effects given then have not ticked yet.
        while game.players[&eater].using.is_some() {
            advance(&mut game, &[]);
        }
        let mut held = effects(&game, eater);
        held.sort_by_key(|e| e.0);
        let mut wanted = wanted.to_vec();
        wanted.sort_by_key(|e| e.0);
        assert_eq!(held, wanted, "{item}");
        // As any effect given in play: with its particles and its icon.
        let shown = game.players[&eater].player.effects.iter();
        for (effect, i) in shown {
            let flags = (i.ambient, i.visible, i.show_icon);
            assert_eq!(flags, (false, true, true), "{item} {}", effect.name());
        }
    }
}

#[test]
fn milk_clears_every_effect_and_honey_only_poison() {
    for (item, left, remainder) in [
        ("minecraft:milk_bucket", vec![], "minecraft:bucket"),
        (
            "minecraft:honey_bottle",
            vec![MobEffect::SPEED],
            "minecraft:glass_bottle",
        ),
    ] {
        let (mut game, eater, _) = table(item, None);
        game.add_effect(eater, MobEffect::POISON, Instance::new(1000, 0));
        game.add_effect(eater, MobEffect::SPEED, Instance::new(1000, 0));
        consume(&mut game, eater);
        let held: Vec<_> = effects(&game, eater).iter().map(|e| e.0).collect();
        assert_eq!(held, left, "{item}");
        assert_eq!(slot(&mut game, eater, 0), Some((remainder, 1)), "{item}");
    }
}

fn after(steps: Vec<Tag>) -> Option<Compound> {
    component(
        "minecraft:consumable",
        &[("on_consume_effects", Tag::List(steps))],
    )
}

fn step<const N: usize>(kind: &str, fields: [(&str, Tag); N]) -> Tag {
    let mut step = Compound::new();
    step.insert("type", Tag::String(kind.into()));
    for (key, value) in fields {
        step.insert(key, value);
    }
    Tag::Compound(step)
}

fn given(effect: &str, duration: i32) -> Tag {
    let mut tag = Compound::new();
    tag.insert("id", Tag::String(effect.into()));
    tag.insert("duration", Tag::Int(duration));
    Tag::Compound(tag)
}

fn apply(probability: f32, effects: Vec<Tag>) -> Tag {
    step(
        "minecraft:apply_effects",
        [
            ("probability", Tag::Float(probability)),
            ("effects", Tag::List(effects)),
        ],
    )
}

#[test]
fn the_steps_of_a_stack_run_in_order() {
    let text = |value: &str| Tag::String(value.into());
    let both = vec![given("minecraft:speed", 500), given("minecraft:luck", 500)];
    let remove = |effects| step("minecraft:remove_effects", [("effects", effects)]);
    for (steps, left) in [
        (
            vec![apply(1.0, both.clone())],
            vec![MobEffect::SPEED, MobEffect::LUCK],
        ),
        // Never, for a chance of none.
        (vec![apply(0.0, both.clone())], vec![]),
        (
            vec![apply(1.0, both.clone()), remove(text("minecraft:speed"))],
            vec![MobEffect::LUCK],
        ),
        (
            vec![
                apply(1.0, both.clone()),
                remove(Tag::List(vec![
                    text("minecraft:speed"),
                    text("minecraft:luck"),
                ])),
            ],
            vec![],
        ),
        (
            vec![
                apply(1.0, both.clone()),
                step("minecraft:clear_all_effects", []),
                apply(1.0, vec![given("minecraft:glowing", 500)]),
            ],
            vec![MobEffect::GLOWING],
        ),
    ] {
        let (mut game, eater, _) = table("minecraft:bread", after(steps));
        consume(&mut game, eater);
        let held: Vec<_> = effects(&game, eater).iter().map(|e| e.0).collect();
        assert_eq!(held, left);
    }
}

#[test]
fn a_sound_step_is_heard_by_the_eater_too() {
    let sound = Tag::String("minecraft:item.ominous_bottle.dispose".into());
    let steps = vec![step("minecraft:play_sound", [("sound", sound)])];
    let (mut game, eater, _) = table("minecraft:bread", after(steps));
    begin(&mut game, eater, false);
    run(&mut game, 32);
    assert_eq!(sounds(&packets(&mut game, eater)), 1);
}

#[test]
fn hostile_steps_do_no_harm_and_are_bounded() {
    let many = vec![given("minecraft:speed", 500); 100_000];
    let odd = vec![
        Tag::Int(1),
        step("minecraft:apply_effects", [("effects", Tag::Int(2))]),
        step("minecraft:remove_effects", []),
        step("minecraft:teleport_randomly", []),
        step("not a name!", []),
        apply(f32::NAN, many),
    ];
    let (mut game, eater, _) = table("minecraft:bread", after(odd));
    consume(&mut game, eater);
    assert_eq!(effects(&game, eater).len(), 1);
    let mut late = vec![step("minecraft:clear_all_effects", []); MOST];
    late.push(apply(1.0, vec![given("minecraft:speed", 500)]));
    let (mut game, eater, _) = table("minecraft:bread", after(late));
    consume(&mut game, eater);
    assert_eq!(effects(&game, eater), []);
}

mod potions;
