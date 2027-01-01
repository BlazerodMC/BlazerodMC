use blazerod_data::{Block, EntityType, Item, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::{EntityValue, EquipmentSlot};
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::save::GameType;

use crate::armor_stand::{ArmorStand, CHEST, FEET, HEAD, LEGS, MAIN_HAND, OFF_HAND, STANDING};
use crate::game::explosion::Interaction;
use crate::game::movement::tests::{FLOOR, packets};
use crate::game::place::tests::{builder, click_face, give};
use crate::game::{Game, Input};
use crate::inventory::{Slot, Stack};
use crate::world_change::UPDATE_ALL;

const Y: i32 = FLOOR as i32;

/// A player with 3 of `item` on a floor of stone, looking south.
fn floor(mode: GameType, item: &str) -> (Game, i32) {
    let (mut game, id) = builder(mode, item, &[]);
    for x in -4..=4 {
        for z in -4..=4 {
            let stone = Block::STONE.default_state();
            game.chunks.change_block([x, Y - 1, z], stone, UPDATE_ALL);
        }
    }
    packets(&mut game, id);
    (game, id)
}

/// Puts one down at the middle of the cell 2, `Y`, 0.
fn place(game: &mut Game, id: i32) {
    click_face(game, id, [2, Y - 1, 0], Face::Up);
}

fn stand(game: &Game) -> &ArmorStand {
    let stands = game.armor_stands();
    assert_eq!(stands.len(), 1);
    stands.iter().next().unwrap()
}

/// One placed, with the player then holding `item`.
fn placed(mode: GameType, item: &str) -> (Game, i32, i32) {
    let (mut game, id) = floor(mode, "minecraft:armor_stand");
    place(&mut game, id);
    let target = stand(&game).id;
    let slot = i8::try_from(game.players[&id].player.selected_slot).unwrap();
    give(&mut game, id, slot, item, 3, Vec::new());
    packets(&mut game, id);
    (game, id, target)
}

fn click(game: &mut Game, id: i32, target: i32, height: f64) {
    let input = Input::Interact {
        target,
        offhand: false,
        location: [0.0, height, 0.25],
    };
    game.input(id, input).unwrap();
}

fn punch(game: &mut Game, id: i32, target: i32) {
    game.input(id, Input::Attack(target)).unwrap();
}

fn held(game: &Game, id: i32) -> Option<(Item, i32)> {
    let player = &game.players[&id].player;
    match &player.inventory().slots[usize::from(player.selected_slot)] {
        Slot::Stack(stack) => Some((stack.kind.item, stack.count)),
        _ => None,
    }
}

fn empty_hand(game: &mut Game, id: i32) {
    let slot = usize::from(game.players[&id].player.selected_slot);
    let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
    inventory.slots[slot] = Slot::Empty;
}

fn worn(game: &Game, place: usize) -> Option<Item> {
    stand(game).equipment[place].as_ref().map(|s| s.kind.item)
}

fn dress(game: &mut Game, target: i32, place: usize, item: Item) {
    let stand = game.entities.store.get_mut::<ArmorStand>(target).unwrap();
    stand.equipment[place] = Some(Stack::plain(item, 1));
}

fn lying(game: &Game) -> Vec<(Item, i32)> {
    let items = game.items();
    let mut lying: Vec<_> = items
        .iter()
        .map(|i| (i.stack.kind.item, i.stack.count))
        .collect();
    lying.sort_by_key(|stack| stack.0.id());
    lying
}

fn sound(event: SoundEvent) -> i32 {
    event.id().into()
}

fn heard(packets: &[Clientbound]) -> Vec<i32> {
    let sound = |packet: &Clientbound| match packet {
        Clientbound::Sound(sound) => sound.sound.registered(),
        _ => None,
    };
    packets.iter().filter_map(sound).collect()
}

#[test]
fn one_is_put_down_facing_back_by_eighths_and_announced() {
    for (looks, faces) in [(0.0, -180.0), (90.0, -90.0), (113.0, -45.0), (-90.0, 90.0)] {
        let (mut game, id) = floor(GameType::Survival, "minecraft:armor_stand");
        game.players.get_mut(&id).unwrap().player.yaw = looks;
        place(&mut game, id);
        let stand = stand(&game);
        assert_eq!(stand.position, [2.5, f64::from(Y), 0.5]);
        assert_eq!(stand.yaw, faces, "{looks}");
        assert_eq!(held(&game, id), Some((Item::ARMOR_STAND, 2)));
        game.tick();
        let told = packets(&mut game, id);
        assert!(heard(&told).contains(&sound(SoundEvent::ENTITY_ARMOR_STAND_PLACE)));
        assert!(told.iter().any(|packet| matches!(packet,
            Clientbound::AddEntity(add) if add.kind.0 == EntityType::ARMOR_STAND)));
    }
}

#[test]
fn none_is_put_under_a_block_in_a_block_or_in_another() {
    let (mut game, id) = floor(GameType::Survival, "minecraft:armor_stand");
    click_face(&mut game, id, [2, Y - 1, 0], Face::Down);
    assert!(game.armor_stands().is_empty());
    let stone = Block::STONE.default_state();
    game.chunks.change_block([2, Y + 1, 0], stone, UPDATE_ALL);
    place(&mut game, id);
    assert!(game.armor_stands().is_empty());
    assert_eq!(held(&game, id), Some((Item::ARMOR_STAND, 3)));
    let air = Block::AIR.default_state();
    game.chunks.change_block([2, Y + 1, 0], air, UPDATE_ALL);
    place(&mut game, id);
    place(&mut game, id);
    assert_eq!(game.armor_stands().len(), 1);
    assert_eq!(held(&game, id), Some((Item::ARMOR_STAND, 2)));
}

#[test]
fn what_is_held_goes_where_it_is_made_for_and_the_others_see_it() {
    for (item, place) in [
        ("minecraft:iron_helmet", HEAD),
        ("minecraft:iron_chestplate", CHEST),
        ("minecraft:iron_leggings", LEGS),
        ("minecraft:iron_boots", FEET),
        ("minecraft:carved_pumpkin", HEAD),
    ] {
        let (mut game, id, target) = placed(GameType::Survival, item);
        click(&mut game, id, target, 1.0);
        assert!(worn(&game, place).is_some(), "{item}");
        // One of the three.
        assert_eq!(held(&game, id).map(|held| held.1), Some(2), "{item}");
        game.tick();
        let told = packets(&mut game, id);
        let shown = told.iter().find_map(|packet| match packet {
            Clientbound::SetEquipment(set) => Some(set.slots.len()),
            _ => None,
        });
        assert_eq!(shown, Some(1), "{item}");
        // No second one over it from a pile.
        click(&mut game, id, target, 1.0);
        assert_eq!(held(&game, id).map(|held| held.1), Some(2), "{item}");
    }
}

#[test]
fn hands_take_nothing_without_arms() {
    for (arms, takes) in [(false, false), (true, true)] {
        let (mut game, id, target) = placed(GameType::Survival, "minecraft:stick");
        game.entities
            .store
            .get_mut::<ArmorStand>(target)
            .unwrap()
            .show_arms = arms;
        click(&mut game, id, target, 1.0);
        assert_eq!(worn(&game, MAIN_HAND).is_some(), takes);
        assert_eq!(
            held(&game, id).map(|held| held.1),
            Some(if takes { 2 } else { 3 })
        );
    }
}

#[test]
fn a_bare_hand_takes_what_is_at_the_height_it_clicks() {
    for (small, height, place) in [
        (false, 0.1, FEET),
        (false, 0.54, FEET),
        (false, 0.55, LEGS),
        (false, 0.9, CHEST),
        (false, 1.59, CHEST),
        (false, 1.6, HEAD),
        (true, 0.44, FEET),
        (true, 0.46, LEGS),
        (true, 0.62, CHEST),
        (true, 0.94, CHEST),
        (true, 0.95, HEAD),
    ] {
        let (mut game, id, target) = placed(GameType::Survival, "minecraft:stick");
        empty_hand(&mut game, id);
        game.entities
            .store
            .get_mut::<ArmorStand>(target)
            .unwrap()
            .small = small;
        for (place, item) in [
            (HEAD, Item::IRON_HELMET),
            (CHEST, Item::IRON_CHESTPLATE),
            (LEGS, Item::IRON_LEGGINGS),
            (FEET, Item::IRON_BOOTS),
        ] {
            dress(&mut game, target, place, item);
        }
        click(&mut game, id, target, height);
        assert_eq!(worn(&game, place), None, "{small} {height}");
        assert!(held(&game, id).is_some());
    }
}

#[test]
fn a_full_hand_of_one_swaps_and_a_bare_hand_falls_back_on_the_off_hand() {
    let (mut game, id, target) = placed(GameType::Survival, "minecraft:iron_helmet");
    dress(&mut game, target, HEAD, Item::GOLDEN_HELMET);
    let slot = i8::try_from(game.players[&id].player.selected_slot).unwrap();
    give(&mut game, id, slot, "minecraft:iron_helmet", 1, Vec::new());
    click(&mut game, id, target, 1.0);
    assert_eq!(worn(&game, HEAD), Some(Item::IRON_HELMET));
    assert_eq!(held(&game, id), Some((Item::GOLDEN_HELMET, 1)));

    let (mut game, id, target) = placed(GameType::Survival, "minecraft:stick");
    empty_hand(&mut game, id);
    game.entities
        .store
        .get_mut::<ArmorStand>(target)
        .unwrap()
        .show_arms = true;
    dress(&mut game, target, OFF_HAND, Item::SHIELD);
    click(&mut game, id, target, 1.0);
    assert_eq!(held(&game, id), Some((Item::SHIELD, 1)));
}

#[test]
fn a_creative_player_dresses_it_and_keeps_the_stack() {
    let (mut game, id, target) = placed(GameType::Creative, "minecraft:iron_helmet");
    click(&mut game, id, target, 1.0);
    assert_eq!(worn(&game, HEAD), Some(Item::IRON_HELMET));
    assert_eq!(held(&game, id), Some((Item::IRON_HELMET, 3)));
}

#[test]
fn disabled_slots_are_obeyed() {
    // The head: bit 4, no change 12, no putting 20.
    for (disabled, before, takes) in [
        (1 << 4, false, false),
        (1 << 20, false, false),
        (1 << 12, false, true),
        (1 << 12, true, false),
        (1 << 20, true, true),
    ] {
        let (mut game, id, target) = placed(GameType::Survival, "minecraft:iron_helmet");
        let slot = i8::try_from(game.players[&id].player.selected_slot).unwrap();
        give(&mut game, id, slot, "minecraft:iron_helmet", 1, Vec::new());
        game.entities
            .store
            .get_mut::<ArmorStand>(target)
            .unwrap()
            .disabled = disabled;
        if before {
            dress(&mut game, target, HEAD, Item::GOLDEN_HELMET);
        }
        click(&mut game, id, target, 1.0);
        let now = worn(&game, HEAD) == Some(Item::IRON_HELMET);
        assert_eq!(now, takes, "{disabled} {before}");
    }
}

#[test]
fn a_spectator_and_a_marker_are_left_alone() {
    let (mut game, id, target) = placed(GameType::Survival, "minecraft:iron_helmet");
    game.players.get_mut(&id).unwrap().player.game_mode = GameType::Spectator;
    click(&mut game, id, target, 1.0);
    assert_eq!(worn(&game, HEAD), None);

    let (mut game, id, target) = placed(GameType::Survival, "minecraft:iron_helmet");
    game.entities
        .store
        .get_mut::<ArmorStand>(target)
        .unwrap()
        .marker = true;
    click(&mut game, id, target, 1.0);
    punch(&mut game, id, target);
    assert_eq!(worn(&game, HEAD), None);
    assert_eq!(game.armor_stands().len(), 1);
}

#[test]
fn two_blows_close_together_break_it_and_all_it_wore_falls() {
    let (mut game, id, target) = placed(GameType::Survival, "minecraft:stick");
    dress(&mut game, target, HEAD, Item::IRON_HELMET);
    punch(&mut game, id, target);
    let told = packets(&mut game, id);
    assert!(told.iter().any(|packet| matches!(packet,
        Clientbound::EntityEvent(event) if event.event == 32)));
    // Too late a second blow starts over.
    for _ in 0..6 {
        game.tick();
    }
    punch(&mut game, id, target);
    assert_eq!(game.armor_stands().len(), 1);
    for _ in 0..5 {
        game.tick();
    }
    packets(&mut game, id);
    punch(&mut game, id, target);
    assert!(game.armor_stands().is_empty());
    assert_eq!(lying(&game), {
        let mut both = vec![(Item::ARMOR_STAND, 1), (Item::IRON_HELMET, 1)];
        both.sort_by_key(|stack| stack.0.id());
        both
    });
    let told = packets(&mut game, id);
    assert!(heard(&told).contains(&sound(SoundEvent::ENTITY_ARMOR_STAND_BREAK)));
    assert!(told.iter().any(|packet| matches!(packet,
        Clientbound::LevelParticles(particles) if particles.count.0 == 10)));
}

#[test]
fn a_creative_blow_breaks_it_at_once_and_nothing_falls() {
    let (mut game, id, target) = placed(GameType::Creative, "minecraft:stick");
    dress(&mut game, target, HEAD, Item::IRON_HELMET);
    punch(&mut game, id, target);
    assert!(game.armor_stands().is_empty());
    assert!(lying(&game).is_empty());
}

#[test]
fn an_invisible_or_invulnerable_one_stays() {
    let (mut game, id, target) = placed(GameType::Survival, "minecraft:stick");
    game.entities
        .store
        .get_mut::<ArmorStand>(target)
        .unwrap()
        .invisible = true;
    punch(&mut game, id, target);
    punch(&mut game, id, target);
    assert_eq!(game.armor_stands().len(), 1);

    let (mut game, id, target) = placed(GameType::Survival, "minecraft:stick");
    let mut saved = stand(&game).save();
    saved.insert("Invulnerable", Tag::Byte(1));
    let read = ArmorStand::load(target, &saved, 1).unwrap();
    *game.entities.store.get_mut::<ArmorStand>(target).unwrap() = read;
    punch(&mut game, id, target);
    punch(&mut game, id, target);
    assert_eq!(game.armor_stands().len(), 1);
}

#[test]
fn it_falls_when_the_floor_goes_and_a_marker_does_not() {
    for (marker, falls) in [(false, true), (true, false)] {
        let (mut game, _, target) = placed(GameType::Survival, "minecraft:stick");
        game.entities
            .store
            .get_mut::<ArmorStand>(target)
            .unwrap()
            .marker = marker;
        let air = Block::AIR.default_state();
        game.chunks.change_block([2, Y - 1, 0], air, UPDATE_ALL);
        for _ in 0..5 {
            game.tick();
        }
        assert_eq!(stand(&game).position[1] < f64::from(Y), falls, "{marker}");
    }
}

#[test]
fn a_summoned_one_has_all_it_was_given() {
    let (mut game, id) = floor(GameType::Survival, "minecraft:stick");
    let line = "summon armor_stand 2.5 -58 0.5 {Small:1b,ShowArms:1b,NoBasePlate:1b,\
                Invisible:1b,NoGravity:1b,DisabledSlots:7,Rotation:[90f,0f],\
                Pose:{Head:[10f,370f,0f]},equipment:{head:{id:\"minecraft:iron_helmet\",count:1}}}";
    game.run_console(line, true);
    let summoned = stand(&game);
    assert!(summoned.small && summoned.show_arms && summoned.no_base_plate);
    assert!(summoned.invisible && summoned.no_gravity && !summoned.marker);
    assert_eq!((summoned.disabled, summoned.yaw), (7, 90.0));
    assert_eq!(summoned.pose[0], [10.0, 10.0, 0.0]);
    assert_eq!(summoned.pose[2], STANDING[2]);
    assert_eq!(worn(&game, HEAD), Some(Item::IRON_HELMET));
    let saved = summoned.save();
    let read = ArmorStand::load(9, &saved, 1).unwrap();
    assert_eq!(read.save(), saved);
    assert_eq!((read.disabled, read.small), (7, true));

    game.tick();
    let told = packets(&mut game, id);
    let data = told.iter().find_map(|packet| match packet {
        Clientbound::SetEntityData(data) => Some(data.values.clone()),
        _ => None,
    });
    let data = data.expect("data");
    assert!(data.contains(&(0, EntityValue::Byte(0x20))));
    assert!(data.contains(&(15, EntityValue::Byte(1 | 4 | 8))));
    assert!(data.contains(&(16, EntityValue::Rotations([10.0, 10.0, 0.0]))));
    assert!(!data.iter().any(|value| value.0 == 17));
    assert!(told.iter().any(|packet| matches!(packet,
        Clientbound::SetEquipment(set) if set.slots[0].0 == EquipmentSlot::Head)));
}

#[test]
fn a_name_tag_dresses_nothing() {
    let (mut game, id, target) = placed(GameType::Survival, "minecraft:name_tag");
    let stand = game.entities.store.get_mut::<ArmorStand>(target).unwrap();
    stand.show_arms = true;
    click(&mut game, id, target, 1.0);
    assert_eq!(worn(&game, MAIN_HAND), None);
}

#[test]
fn a_blast_breaks_it_and_drops_what_it_wore_but_not_itself() {
    for (invisible, interaction, left) in [
        (false, Interaction::Tnt, 0),
        (true, Interaction::Tnt, 1),
        (false, Interaction::None, 0),
    ] {
        let (mut game, _, target) = placed(GameType::Survival, "minecraft:stick");
        dress(&mut game, target, HEAD, Item::IRON_HELMET);
        game.entities
            .store
            .get_mut::<ArmorStand>(target)
            .unwrap()
            .invisible = invisible;
        game.explode([4.5, f64::from(Y) + 1.0, 0.5], 3.0, interaction);
        assert_eq!(
            game.armor_stands().len(),
            left,
            "{invisible} {interaction:?}"
        );
        let fell = lying(&game);
        assert!(!fell.iter().any(|stack| stack.0 == Item::ARMOR_STAND));
        let helmet = fell.iter().any(|stack| stack.0 == Item::IRON_HELMET);
        assert_eq!(helmet, left == 0);
    }
}

#[test]
fn a_blast_which_leaves_blocks_alone_leaves_it_without_mob_griefing() {
    let (mut game, _, _) = placed(GameType::Survival, "minecraft:stick");
    game.game_rules.values.mob_griefing = false;
    game.explode([4.5, f64::from(Y) + 1.0, 0.5], 3.0, Interaction::Mob);
    assert_eq!(game.armor_stands().len(), 1);
}
