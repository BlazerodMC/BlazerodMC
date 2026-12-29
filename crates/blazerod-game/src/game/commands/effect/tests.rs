use blazerod_data::{Item, MobEffect};
use blazerod_nbt::Compound;
use blazerod_text::english_message;
use blazerod_world::save::GameType;

use super::*;
use crate::game::Input;
use crate::game::commands::CommandRules;
use crate::game::movement::tests::{advance, world};
use crate::game::tests::{game, join};
use crate::inventory::Stack;
use crate::item_entity::ItemEntity;

fn run(game: &mut Game, line: &str) -> Vec<String> {
    let lines = game.run_console(line, true).lines;
    let plain = |line: String| line.trim_start_matches("System chat: ").to_owned();
    lines.into_iter().map(plain).collect()
}

/// A world with `p1` and `p2`.
fn two() -> (Game, i32, i32) {
    let mut game = game();
    let (first, second) = (join(&mut game, 1), join(&mut game, 2));
    (game, first, second)
}

/// `(duration, amplifier, visible, show_icon)` of an effect of `id`.
fn held(game: &Game, id: i32, effect: MobEffect) -> Option<(i32, u8, bool, bool)> {
    let held = game.players[&id].player.effects.get(effect);
    held.map(|i| (i.duration, i.amplifier, i.visible, i.show_icon))
}

#[test]
fn give_computes_the_duration_and_the_particles_of_each_form() {
    let speed = MobEffect::SPEED;
    let instant = MobEffect::INSTANT_HEALTH;
    for (arguments, effect, wanted) in [
        ("speed", speed, (600, 0, true, true)),
        ("minecraft:speed 7", speed, (140, 0, true, true)),
        ("speed 1000000 255", speed, (20_000_000, 255, true, true)),
        ("speed 7 2 true", speed, (140, 2, false, false)),
        ("speed 7 2 false", speed, (140, 2, true, true)),
        ("speed infinite", speed, (-1, 0, true, true)),
        ("speed infinite 3 true", speed, (-1, 3, false, false)),
        ("instant_health", instant, (1, 0, true, true)),
        ("instant_health 7", instant, (7, 0, true, true)),
        ("instant_health infinite", instant, (-1, 0, true, true)),
    ] {
        let (mut game, first, _) = two();
        let lines = run(&mut game, &format!("effect give p1 {arguments}"));
        assert_eq!(
            lines,
            [english_message(
                "commands.effect.give.success.single",
                &["1", "p1"]
            )],
            "{arguments}"
        );
        assert_eq!(held(&game, first, effect), Some(wanted), "{arguments}");
    }
}

#[test]
fn give_and_clear_count_the_targets_they_change() {
    let (mut game, first, second) = two();
    assert_eq!(
        run(&mut game, "effect give @a speed 100 1"),
        [english_message(
            "commands.effect.give.success.multiple",
            &["2", "2"]
        )]
    );
    // The same again changes nothing.
    assert_eq!(
        run(&mut game, "effect give @a speed 100 1"),
        [english_message(
            "commands.effect.give.failed.multiple",
            &["1", "2"]
        )]
    );
    assert_eq!(
        run(&mut game, "effect give p1 speed 50"),
        [english_message(
            "commands.effect.give.failed.single",
            &["1", "p1"]
        )]
    );
    // Of the two, one only changes: it is named.
    run(&mut game, "effect give p1 haste");
    assert_eq!(
        run(&mut game, "effect give @a haste"),
        [english_message(
            "commands.effect.give.success.single",
            &["1", "p2"]
        )]
    );
    assert_eq!(
        run(&mut game, "effect clear @a haste"),
        [english_message(
            "commands.effect.clear.specific.success.multiple",
            &["2", "2"]
        )]
    );
    assert_eq!(
        run(&mut game, "effect clear @a haste"),
        [english_message(
            "commands.effect.clear.specific.failed.multiple",
            &["2"]
        )]
    );
    run(&mut game, "effect give p2 luck");
    assert_eq!(
        run(&mut game, "effect clear @a luck"),
        [english_message(
            "commands.effect.clear.specific.success.single",
            &["1", "p2"]
        )]
    );
    assert_eq!(
        run(&mut game, "effect clear p2 luck"),
        [english_message(
            "commands.effect.clear.specific.failed.single",
            &["p2"]
        )]
    );
    assert!(held(&game, first, MobEffect::SPEED).is_some());
    assert_eq!(
        run(&mut game, "effect clear @a"),
        [english_message(
            "commands.effect.clear.everything.success.multiple",
            &["2"]
        )]
    );
    for id in [first, second] {
        assert!(game.players[&id].player.effects.is_empty());
    }
    assert_eq!(
        run(&mut game, "effect clear @a"),
        [english_message(
            "commands.effect.clear.everything.failed",
            &[]
        )]
    );
    run(&mut game, "effect give p2 luck");
    assert_eq!(
        run(&mut game, "effect clear @a"),
        [english_message(
            "commands.effect.clear.everything.success.single",
            &["p2"]
        )]
    );
}

#[test]
fn a_player_clears_their_own_and_needs_the_level() {
    let (mut game, first, _) = two();
    game.add_effect(first, MobEffect::SPEED, Instance::new(100, 0));
    game.player_command(first, "effect clear", false, None);
    assert!(held(&game, first, MobEffect::SPEED).is_some());
    game.set_command_rules(CommandRules {
        operators: [(1, 2)].into_iter().collect(),
        ..CommandRules::default()
    });
    game.player_command(first, "effect clear", false, None);
    assert_eq!(held(&game, first, MobEffect::SPEED), None);
    assert_eq!(
        run(&mut game, "effect clear"),
        [english_message("permissions.requires.entity", &[])]
    );
}

#[test]
fn an_item_takes_no_effect() {
    let (mut game, _, _) = two();
    let bread = Item::from_name("minecraft:bread").unwrap();
    let stack = Stack::new(bread, 1, Compound::new());
    let uuid = 0x1234;
    let item = ItemEntity::new(1000, uuid, [0.0, 4.0, 0.0], [0.0; 3], stack);
    game.entities.store.insert(item);
    assert_eq!(
        run(&mut game, "effect give @e[type=item] speed"),
        [english_message(
            "commands.effect.give.failed.single",
            &["1", "Bread"]
        )]
    );
    assert_eq!(
        run(&mut game, "effect give @a[name=nobody] speed"),
        [english_message("argument.entity.notfound.entity", &[])]
    );
}

#[test]
fn a_wrong_effect_or_number_is_refused_as_vanilla_says() {
    let (mut game, first, _) = two();
    for (arguments, wanted) in [
        (
            "nothing",
            english_message(
                "argument.resource.not_found",
                &["minecraft:nothing", "minecraft:mob_effect"],
            ),
        ),
        (
            "#speed",
            english_message(
                "argument.resource_tag.not_found",
                &["minecraft:speed", "minecraft:mob_effect"],
            ),
        ),
        (
            "speed 0",
            english_message("argument.integer.low", &["1", "0"]),
        ),
        (
            "speed 1000001",
            english_message("argument.integer.big", &["1000000", "1000001"]),
        ),
        (
            "speed 1 256",
            english_message("argument.integer.big", &["255", "256"]),
        ),
    ] {
        let lines = run(&mut game, &format!("effect give p1 {arguments}"));
        assert_eq!(lines[0], wanted);
    }
    assert!(game.players[&first].player.effects.is_empty());
}

/// The second line shows where the error is: after a name, and before a number.
#[test]
fn an_effect_error_points_where_vanilla_does() {
    let (mut game, ..) = two();
    for (arguments, context) in [
        ("nothing", "...p1 nothing<--[HERE]"),
        ("speed 1 256", "...1 speed 1 256<--[HERE]"),
    ] {
        let lines = run(&mut game, &format!("effect give p1 {arguments}"));
        assert_eq!(lines[1], context, "{arguments}");
    }
}

/// `sendSuccess(..., true)`: an effect given or cleared is told to the operators.
#[test]
fn operators_are_told_of_an_effect() {
    let (mut game, _, second) = two();
    game.set_command_rules(CommandRules {
        operators: [(2, 4)].into(),
        ..CommandRules::default()
    });
    for line in ["effect give p1 speed", "effect clear p1"] {
        game.take_out(second);
        run(&mut game, line);
        let told = game.take_out(second).iter().any(|out| match out {
            crate::game::Out::Packet(body) => body.windows(15).any(|at| at == b"chat.type.admin"),
            _ => false,
        });
        assert!(told, "{line}");
    }
}

#[test]
fn effects_given_to_a_body_that_left_do_not_return_with_the_player() {
    let (mut game, id) = world(GameType::Survival, &[]);
    run(&mut game, "kill @a");
    for _ in 0..25 {
        advance(&mut game, &[]);
    }
    assert!(game.players[&id].death.buried);
    run(&mut game, "effect give @a speed infinite");
    assert!(held(&game, id, MobEffect::SPEED).is_some());
    game.input(id, Input::ClientCommand(0)).unwrap();
    for _ in 0..3 {
        advance(&mut game, &[]);
    }
    assert_eq!(game.players[&id].player.health, 20.0);
    assert_eq!(held(&game, id, MobEffect::SPEED), None);
}

#[test]
fn the_effects_and_the_words_after_them_are_suggested() {
    let mut tree = Tree::default();
    register(&mut tree, Tree::<Action>::ROOT);
    let offered = |line: &str| {
        let parsed = tree.parse(line, 0, 2);
        parsed.suggestions(line.len()).values
    };
    assert_eq!(offered("effect "), ["clear", "give"]);
    assert_eq!(
        offered("effect give @s slow"),
        ["minecraft:slow_falling", "minecraft:slowness"]
    );
    assert_eq!(offered("effect give @s speed "), ["infinite"]);
    assert_eq!(offered("effect give @s speed 1 0 "), ["false", "true"]);
}
