//! What potions, suspicious stew and the ominous bottle give, from `game/potions.rs`.

use super::*;

fn text(value: &str) -> Tag {
    Tag::String(value.into())
}

/// The `potion_contents` of a potion, with the effects of its own.
fn contents(potion: &str, custom: Vec<Tag>) -> Option<Compound> {
    component(
        "minecraft:potion_contents",
        &[
            ("potion", text(potion)),
            ("custom_effects", Tag::List(custom)),
        ],
    )
}

fn set(name: &str, value: Tag) -> Option<Compound> {
    let mut components = Compound::new();
    components.insert(name, value);
    Some(components)
}

/// What the player holds once `item` with `components` is consumed.
fn after_drinking(item: &str, components: Option<Compound>) -> (Game, i32) {
    let (mut game, eater, _) = table(item, components);
    begin(&mut game, eater, false);
    // Until the drink ends; effects given then have not ticked yet.
    while game.players[&eater].using.is_some() {
        advance(&mut game, &[]);
    }
    (game, eater)
}

fn sorted(game: &Game, id: i32) -> Vec<(MobEffect, i32, u8)> {
    let mut held = effects(game, id);
    held.sort_by_key(|e| e.0);
    held
}

#[test]
fn a_potion_gives_its_effects_and_leaves_its_bottle() {
    // The values of `Potions`.
    for (potion, wanted) in [
        ("swiftness", vec![(MobEffect::SPEED, 3600, 0)]),
        ("strong_poison", vec![(MobEffect::POISON, 432, 1)]),
        (
            "turtle_master",
            vec![
                (MobEffect::SLOWNESS, 400, 3),
                (MobEffect::RESISTANCE, 400, 2),
            ],
        ),
        ("water", vec![]),
    ] {
        let name = format!("minecraft:{potion}");
        // The record, and the potion alone.
        for components in [
            contents(&name, Vec::new()),
            set("minecraft:potion_contents", text(&name)),
        ] {
            let (mut game, eater) = after_drinking("minecraft:potion", components);
            let mut wanted = wanted.clone();
            wanted.sort_by_key(|e| e.0);
            assert_eq!(sorted(&game, eater), wanted, "{potion}");
            let left = slot(&mut game, eater, 0);
            assert_eq!(left, Some(("minecraft:glass_bottle", 1)), "{potion}");
            assert_eq!(food_of(&game, eater), (10, 1.0));
        }
    }
    // `/give @s potion` gives no effect at all.
    let (game, eater) = after_drinking("minecraft:potion", None);
    assert_eq!(effects(&game, eater), []);
}

#[test]
fn custom_effects_follow_those_of_the_potion_and_durations_are_scaled() {
    let custom = vec![
        given("minecraft:luck", 101),
        given("minecraft:glowing", -1),
        given("minecraft:haste", 1),
    ];
    let mut components = contents("minecraft:swiftness", custom.clone()).unwrap();
    components.insert("minecraft:potion_duration_scale", Tag::Float(0.5));
    let (game, eater) = after_drinking("minecraft:potion", Some(components));
    let mut wanted = [
        (MobEffect::SPEED, 1800, 0),
        (MobEffect::LUCK, 50, 0),
        (MobEffect::GLOWING, -1, 0),
        (MobEffect::HASTE, 1, 0),
    ];
    wanted.sort_by_key(|e| e.0);
    assert_eq!(sorted(&game, eater), wanted);
    // A tipped arrow made drinkable keeps the scale of its item. A lingering potion is thrown
    // whatever it can be consumed as (`ThrowablePotionItem.use`).
    let mut components = contents("minecraft:swiftness", Vec::new()).unwrap();
    components.insert("minecraft:consumable", Tag::Compound(Compound::new()));
    let (game, eater) = after_drinking("minecraft:tipped_arrow", Some(components));
    assert_eq!(effects(&game, eater), [(MobEffect::SPEED, 450, 0)]);
}

#[test]
fn instant_effects_act_at_once() {
    for (potion, health) in [
        ("healing", 14.0),
        ("strong_healing", 18.0),
        ("harming", 4.0),
    ] {
        let components = contents(&format!("minecraft:{potion}"), Vec::new());
        let (mut game, eater, _) = table("minecraft:potion", components);
        game.players.get_mut(&eater).unwrap().player.health = 10.0;
        consume(&mut game, eater);
        assert_eq!(game.players[&eater].player.health, health, "{potion}");
        assert_eq!(effects(&game, eater), []);
    }
}

#[test]
fn the_drinker_is_the_source_of_their_harming_potion() {
    let components = contents("minecraft:harming", Vec::new());
    let (mut game, eater, _) = table("minecraft:potion", components);
    game.players.get_mut(&eater).unwrap().player.health = 5.0;
    consume(&mut game, eater);
    let own = packets(&mut game, eater);
    let sources: Vec<_> = own
        .iter()
        .filter_map(|packet| match packet {
            Clientbound::DamageEvent(hit) => Some((hit.source_cause.0, hit.source_direct.0)),
            _ => None,
        })
        .collect();
    assert_eq!(sources, [(eater + 1, eater + 1)]);
    let message = own.iter().find_map(|packet| match packet {
        Clientbound::PlayerCombatKill(kill) => {
            let mut bytes = Vec::new();
            blazerod_protocol::Encode::encode(&kill.message, &mut bytes).unwrap();
            blazerod_nbt::read_network(&bytes, u64::MAX).unwrap().0
        }
        _ => None,
    });
    let Some(Tag::Compound(message)) = message else {
        panic!("no death message");
    };
    let key = text("death.attack.indirectMagic");
    assert_eq!(message.get("translate"), Some(&key));
    let Some(Tag::List(names)) = message.get("with") else {
        panic!("no arguments");
    };
    assert_eq!(names.len(), 2);
    assert_eq!(names.first(), names.last());
    // The bottle goes into the inventory of the dead, as vanilla puts it.
    assert_eq!(
        slot(&mut game, eater, 0),
        Some(("minecraft:glass_bottle", 1))
    );
}

#[test]
fn creative_drinks_and_keeps_the_potion() {
    let components = contents(
        "minecraft:swiftness",
        vec![given("minecraft:instant_damage", 1)],
    );
    let (mut game, eater, _) = table("minecraft:potion", components);
    let player = &mut game.players.get_mut(&eater).unwrap().player;
    player.game_mode = GameType::Creative;
    player.abilities.apply(GameType::Creative);
    consume(&mut game, eater);
    assert_eq!(effects(&game, eater)[0].0, MobEffect::SPEED);
    assert_eq!(game.players[&eater].player.health, 20.0);
    assert_eq!(slot(&mut game, eater, 0), Some(("minecraft:potion", 1)));
}

#[test]
fn a_suspicious_stew_gives_its_effects() {
    let mut blind = Compound::new();
    blind.insert("id", text("minecraft:blindness"));
    let stew = Tag::List(vec![
        Tag::Compound(blind),
        given("minecraft:saturation", 7),
        Tag::Int(3),
    ]);
    let components = set("minecraft:suspicious_stew_effects", stew);
    let (mut game, eater) = after_drinking("minecraft:suspicious_stew", components);
    let mut wanted = [
        (MobEffect::BLINDNESS, 160, 0),
        (MobEffect::SATURATION, 7, 0),
    ];
    wanted.sort_by_key(|e| e.0);
    assert_eq!(sorted(&game, eater), wanted);
    assert_eq!(slot(&mut game, eater, 0), Some(("minecraft:bowl", 1)));
}

#[test]
fn an_ominous_bottle_gives_bad_omen() {
    for (amplifier, wanted) in [
        (None, Some(0)),
        (Some(3), Some(3)),
        (Some(5), None),
        (Some(-1), None),
    ] {
        let components =
            amplifier.and_then(|a| set("minecraft:ominous_bottle_amplifier", Tag::Int(a)));
        let (mut game, eater) = after_drinking("minecraft:ominous_bottle", components);
        let held = game.players[&eater].player.effects.get(MobEffect::BAD_OMEN);
        assert_eq!(
            held.map(|i| (i.duration, i.amplifier)),
            wanted.map(|a| (120_000, a))
        );
        let flags = held.map(|i| (i.ambient, i.visible, i.show_icon));
        assert_eq!(flags, wanted.map(|_| (false, false, true)));
        assert_eq!(slot(&mut game, eater, 0), None);
    }
}

/// `count` times the same effect.
fn many(effect: &str, count: usize) -> Vec<Tag> {
    vec![given(effect, 500); count]
}

fn names(game: &Game, id: i32) -> Vec<MobEffect> {
    effects(game, id).iter().map(|e| e.0).collect()
}

#[test]
fn one_consumption_costs_a_bounded_number_of_effects() {
    let steps = |last: usize| {
        after(vec![
            apply(1.0, many("minecraft:speed", 64)),
            apply(1.0, many("minecraft:speed", last)),
            apply(1.0, vec![given("minecraft:luck", 500)]),
            apply(1.0, vec![given("minecraft:glowing", 500)]),
        ])
    };
    // The 128th is given, the 129th is not.
    let (game, eater) = after_drinking("minecraft:bread", steps(63));
    assert_eq!(names(&game, eater), [MobEffect::SPEED, MobEffect::LUCK]);
    // A clear costs what it takes away, and a potion shares the budget of its steps.
    let mut components = contents("minecraft:water", many("minecraft:haste", 64)).unwrap();
    let clear = step("minecraft:clear_all_effects", []);
    let consumable = after(vec![
        apply(1.0, many("minecraft:speed", 62)),
        apply(1.0, vec![given("minecraft:luck", 500)]),
        clear.clone(),
        apply(1.0, vec![given("minecraft:glowing", 500)]),
    ]);
    for (key, value) in consumable.unwrap().iter() {
        components.insert(key.clone(), value.clone());
    }
    let (game, eater) = after_drinking("minecraft:potion", Some(components));
    let held = [MobEffect::SPEED, MobEffect::HASTE, MobEffect::LUCK];
    let mut held = held.to_vec();
    held.sort();
    assert_eq!(names(&game, eater), held);
    // The forged stack of the review: no more than the budget is sent.
    let remove = |effect| step("minecraft:remove_effects", [("effects", text(effect))]);
    let forged: Vec<_> = (0..32)
        .flat_map(|_| {
            [
                apply(1.0, many("minecraft:speed", 1)),
                clear.clone(),
                apply(1.0, many("minecraft:luck", 64)),
                remove("minecraft:luck"),
            ]
        })
        .collect();
    let (mut game, eater) = after_drinking("minecraft:bread", after(forged));
    let sent = packets(&mut game, eater);
    let changes = sent.iter().filter(|p| {
        matches!(
            p,
            Clientbound::UpdateMobEffect(_) | Clientbound::RemoveMobEffect(_)
        )
    });
    assert!(changes.count() <= BUDGET);
}

#[test]
fn a_removed_effect_costs_one_held_or_not() {
    let remove = |effect: &str, count: usize| {
        let effects = Tag::List(vec![text(effect); count]);
        step("minecraft:remove_effects", [("effects", effects)])
    };
    // 65 given, then removals up to the 127th or the 128th: one is left for the speed, or none.
    for (absent, left) in [(62, vec![]), (63, vec![MobEffect::SPEED])] {
        let steps = vec![
            apply(1.0, vec![given("minecraft:luck", 500)]),
            apply(1.0, many("minecraft:speed", 64)),
            remove("minecraft:luck", absent),
            remove("minecraft:speed", 1),
        ];
        let (game, eater) = after_drinking("minecraft:bread", after(steps));
        let mut held = names(&game, eater);
        held.retain(|&effect| effect == MobEffect::SPEED);
        assert_eq!(held, left, "{absent}");
    }
}

#[test]
fn give_writes_the_effects_of_a_stew() {
    let (mut game, eater) = world(GameType::Survival, &[]);
    let stew =
        "suspicious_stew[suspicious_stew_effects=[{id:\"minecraft:blindness\",duration:50}]]";
    game.run_console(&format!("give @a {stew}"), true);
    advance(&mut game, &[]);
    game.players.get_mut(&eater).unwrap().player.food = 10;
    consume(&mut game, eater);
    let held = game.players[&eater]
        .player
        .effects
        .get(MobEffect::BLINDNESS);
    assert!(held.is_some_and(|i| i.duration > 0 && i.duration <= 50));
    // An effect which does not exist is refused.
    let wrong = "suspicious_stew[suspicious_stew_effects=[{id:\"minecraft:nothing\"}]]";
    let refused = game.run_console(&format!("give @a {wrong}"), true).lines;
    assert!(refused[0].contains("minecraft:nothing"), "{refused:?}");
    assert!(!refused[0].contains("Gave"), "{refused:?}");
}
