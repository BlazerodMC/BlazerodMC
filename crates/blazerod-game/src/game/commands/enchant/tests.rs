use blazerod_data::Item;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_text::english_message;
use blazerod_world::save::GameType;

use super::*;
use crate::game::Out;
use crate::game::commands::CommandRules;
use crate::game::movement::tests::{arrive, world};
use crate::inventory::Slot;

fn run(game: &mut Game, line: &str) -> Vec<String> {
    game.run_console(line, true).lines
}

fn said(key: &str, args: &[&str]) -> Vec<String> {
    vec![format!("System chat: {}", english_message(key, args))]
}

fn give(game: &mut Game, id: i32, item: &str) {
    let item = Item::from_name(item).unwrap();
    let player = &mut game.players.get_mut(&id).unwrap().player;
    let slot = usize::from(player.selected_slot);
    player.inventory_mut().slots[slot] = Slot::Stack(crate::crafting::stack(item, 1, None));
}

/// The enchantments of what `id` holds, in order of name.
fn held(game: &Game, id: i32) -> Vec<(String, i32)> {
    let stack = game.players[&id].held_stack().expect("a held item");
    let mut all: Vec<_> = crate::inventory::levels(&stack, "enchantments")
        .into_iter()
        .map(|(name, level)| (name.trim_start_matches("minecraft:").to_owned(), level))
        .collect();
    all.sort();
    all
}

fn armed(item: &str) -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    give(&mut game, id, item);
    (game, id)
}

fn levels(found: &[(&str, i32)]) -> Vec<(String, i32)> {
    let found = found.iter();
    found
        .map(|&(name, level)| (name.to_owned(), level))
        .collect()
}

#[test]
fn an_enchantment_is_put_on_the_held_item() {
    let (mut game, id) = armed("minecraft:diamond_sword");
    assert_eq!(
        run(&mut game, "enchant p1 sharpness"),
        said("commands.enchant.success.single", &["Sharpness I", "p1"])
    );
    assert_eq!(
        run(&mut game, "enchant p1 minecraft:unbreaking 3"),
        said("commands.enchant.success.single", &["Unbreaking III", "p1"])
    );
    assert_eq!(
        held(&game, id),
        levels(&[("sharpness", 1), ("unbreaking", 3)])
    );
    // One level only: its number is not said.
    let (mut game, _) = armed("minecraft:bow");
    assert_eq!(
        run(&mut game, "enchant p1 infinity"),
        said("commands.enchant.success.single", &["Infinity", "p1"])
    );
}

#[test]
fn an_item_which_cannot_take_it_is_named() {
    let incompatible = |name: &str| said("commands.enchant.failed.incompatible", &[name]);
    let (mut game, id) = armed("minecraft:diamond_sword");
    assert_eq!(
        run(&mut game, "enchant p1 efficiency"),
        incompatible("Diamond Sword")
    );
    run(&mut game, "enchant p1 sharpness 2");
    // Itself, and one of the same exclusive set, whichever of the two names the other.
    for line in ["enchant p1 sharpness 5", "enchant p1 smite"] {
        assert_eq!(
            run(&mut game, line),
            incompatible("Diamond Sword"),
            "{line}"
        );
    }
    assert_eq!(held(&game, id), levels(&[("sharpness", 2)]));
    let (mut game, _) = armed("minecraft:bow");
    run(&mut game, "enchant p1 mending");
    assert_eq!(run(&mut game, "enchant p1 infinity"), incompatible("Bow"));
}

#[test]
fn a_level_is_bounded_by_the_enchantment_and_zero_changes_nothing() {
    let (mut game, id) = armed("minecraft:diamond_sword");
    assert_eq!(
        run(&mut game, "enchant p1 sharpness 6"),
        said("commands.enchant.failed.level", &["6", "5"])
    );
    assert_eq!(
        run(&mut game, "enchant p1 sharpness 0"),
        said(
            "commands.enchant.success.single",
            &["Sharpness enchantment.level.0", "p1"]
        )
    );
    assert_eq!(held(&game, id), []);
    run(&mut game, "enchant p1 sharpness 5");
    assert_eq!(held(&game, id), levels(&[("sharpness", 5)]));
}

#[test]
fn who_cannot_take_it_is_only_said_when_alone() {
    let (mut game, id) = world(GameType::Survival, &[]);
    assert_eq!(
        run(&mut game, "enchant p1 sharpness"),
        said("commands.enchant.failed.itemless", &["p1"])
    );
    assert_eq!(
        run(&mut game, "enchant nobody sharpness"),
        said("argument.entity.notfound.entity", &[])
    );
    let other = arrive(&mut game, GameType::Survival, 2);
    assert_eq!(
        run(&mut game, "enchant @a sharpness"),
        said("commands.enchant.failed", &[])
    );
    give(&mut game, other, "minecraft:diamond_axe");
    assert_eq!(
        run(&mut game, "enchant @a sharpness"),
        said("commands.enchant.success.single", &["Sharpness I", "p2"])
    );
    give(&mut game, id, "minecraft:diamond_sword");
    give(&mut game, other, "minecraft:diamond_sword");
    assert_eq!(
        run(&mut game, "enchant @a sharpness"),
        said("commands.enchant.success.multiple", &["Sharpness I", "2"])
    );
}

/// Ticks until `players` have their chunks and see what is around.
fn watch(game: &mut Game, players: &[i32]) {
    for _ in 0..4 {
        for &player in players {
            let input = crate::game::Input::ChunkBatch(64.0);
            game.input(player, input).unwrap();
            let at = [0.5 + f64::from(player) / 100.0, -60.0, 0.5];
            crate::game::movement::tests::go(game, player, at, true);
            game.update_view(player);
        }
        game.tick();
    }
}

/// The packets of the equipment told to `id` after `line`.
fn equipment_told(game: &mut Game, id: i32, line: &str) -> (usize, usize) {
    for _ in 0..3 {
        game.tick();
    }
    game.take_out(id);
    run(game, line);
    for _ in 0..3 {
        game.tick();
    }
    let sent = game.take_out(id);
    let decoded = sent.iter().filter_map(|out| match out {
        Out::Packet(bytes) => Packet::decode(bytes).ok(),
        _ => None,
    });
    decoded.fold((0, 0), |(worn, content), packet| match packet {
        Packet::SetEquipment(_) => (worn + 1, content),
        Packet::ContainerSetContent(_) | Packet::ContainerSetSlot(_) => (worn, content + 1),
        _ => (worn, content),
    })
}

#[test]
fn the_holder_and_those_who_see_them_are_told() {
    let (mut game, id) = armed("minecraft:diamond_sword");
    let other = arrive(&mut game, GameType::Survival, 2);
    game.players.get_mut(&id).unwrap().body.equipment.touch();
    // Until each sees the other.
    watch(&mut game, &[id, other]);
    let (worn, _) = equipment_told(&mut game, other, "enchant p1 sharpness");
    assert_eq!(worn, 1);
    let (_, content) = equipment_told(&mut game, id, "enchant p1 unbreaking");
    assert!(content > 0);
}

#[test]
fn a_creature_is_enchanted_where_its_file_puts_what_it_holds() {
    let (mut game, id) = world(GameType::Survival, &[]);
    run(&mut game, "summon cow 3 -60 3");
    watch(&mut game, &[id]);
    let cow = game.mobs().iter().next().expect("a cow").id;
    assert_eq!(
        run(&mut game, "enchant @e[type=cow] sharpness"),
        said("commands.enchant.failed.itemless", &["Cow"])
    );
    let mut entry = Compound::new();
    entry.insert("id", Tag::String("minecraft:iron_sword".into()));
    entry.insert("count", Tag::Int(1));
    let mut equipment = Compound::new();
    equipment.insert("mainhand", Tag::Compound(entry));
    let mob = game.entities.store.get_mut::<Mob>(cow).unwrap();
    mob.set_tag("equipment", Tag::Compound(equipment));
    let line = "enchant @e[type=cow] sharpness 2";
    let (worn, _) = equipment_told(&mut game, id, line);
    assert_eq!(worn, 1);
    let held = main_hand(game.mobs().get(cow).unwrap()).unwrap();
    assert_eq!(held.kind.item.name(), "minecraft:iron_sword");
    assert_eq!(crate::inventory::levels(&held, "enchantments").len(), 1);
}

#[test]
fn something_without_a_hand_is_refused() {
    let (mut game, _) = world(GameType::Survival, &[]);
    let line = "summon item 3 -60 3 {Item:{id:\"minecraft:stone\",count:1}}";
    run(&mut game, line);
    assert_eq!(
        run(&mut game, "enchant @e[type=item] sharpness"),
        said("commands.enchant.failed.entity", &["Stone"])
    );
}

#[test]
fn level_2_is_needed_and_the_other_operators_are_told() {
    let (mut game, id) = armed("minecraft:diamond_sword");
    let asked = |game: &mut Game, line: &str| {
        let line = crate::game::Input::ChatCommand(line.to_owned());
        game.input(id, line).unwrap();
        game.tick();
    };
    asked(&mut game, "enchant @s sharpness");
    assert_eq!(held(&game, id), []);
    game.set_command_rules(CommandRules {
        operators: [(1, 2)].into_iter().collect(),
        ..CommandRules::default()
    });
    game.take_out(id);
    run(&mut game, "enchant p1 sharpness");
    game.tick();
    let sent = game.take_out(id);
    let told = sent.iter().any(|out| {
        let Out::Packet(bytes) = out else {
            return false;
        };
        let Ok(Packet::SystemChat(chat)) = Packet::decode(bytes) else {
            return false;
        };
        chat.content
            .0
            .windows(15)
            .any(|at| at == b"chat.type.admin")
    });
    assert!(told);
}

#[test]
fn a_stack_without_the_component_gets_nothing() {
    let (mut game, id) = armed("minecraft:diamond_sword");
    let stack = game.players[&id].held_stack().unwrap();
    let mut components = Compound::new();
    components.insert("!minecraft:enchantments", Tag::Compound(Compound::new()));
    let item = stack.kind.item;
    let stripped = crate::crafting::stack(item, 1, Some(&Tag::Compound(components)));
    let player = &mut game.players.get_mut(&id).unwrap().player;
    let slot = usize::from(player.selected_slot);
    player.inventory_mut().slots[slot] = Slot::Stack(stripped);
    run(&mut game, "enchant p1 sharpness");
    assert_eq!(held(&game, id), []);
}

#[test]
fn a_level_above_255_is_not_written() {
    let stack = crate::crafting::stack(Item::from_name("minecraft:stick").unwrap(), 1, None);
    let enchanted = enchanted(&stack, "minecraft:sharpness", 1000).unwrap();
    assert_eq!(
        crate::inventory::levels(&enchanted, "enchantments")[0].1,
        255
    );
}

#[test]
fn neither_itself_again_nor_one_which_excludes_it() {
    let incompatible = said("commands.enchant.failed.incompatible", &["Bow"]);
    let (mut game, _) = armed("minecraft:bow");
    // Unbreaking has no exclusive set.
    run(&mut game, "enchant p1 unbreaking");
    assert_eq!(run(&mut game, "enchant p1 unbreaking 2"), incompatible);
    // Infinity excludes mending, which excludes nothing.
    run(&mut game, "enchant p1 infinity");
    assert_eq!(run(&mut game, "enchant p1 mending"), incompatible);
}

#[test]
fn a_curse_is_named_in_red_and_the_others_in_grey() {
    for (name, colour) in [
        ("minecraft:vanishing_curse", Color::RED),
        ("minecraft:sharpness", Color::GRAY),
    ] {
        let shown = Enchantment::of(name).unwrap().full_name(1);
        assert_eq!(
            shown.style().and_then(|style| style.color),
            Some(colour),
            "{name}"
        );
    }
}

#[test]
fn a_refused_potion_is_named_after_its_potion() {
    let (mut game, id) = armed("minecraft:potion");
    let mut components = Compound::new();
    let swiftness = Tag::String("minecraft:swiftness".into());
    components.insert("minecraft:potion_contents", swiftness);
    let item = Item::from_name("minecraft:potion").unwrap();
    let potion = crate::crafting::stack(item, 1, Some(&Tag::Compound(components)));
    let player = &mut game.players.get_mut(&id).unwrap().player;
    let slot = usize::from(player.selected_slot);
    player.inventory_mut().slots[slot] = Slot::Stack(potion);
    assert_eq!(
        run(&mut game, "enchant p1 sharpness"),
        said(
            "commands.enchant.failed.incompatible",
            &["Potion of Swiftness"]
        )
    );
}
