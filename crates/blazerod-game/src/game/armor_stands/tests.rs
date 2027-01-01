use blazerod_data::{Block, BlockState, EntityType, Item, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::{EntityValue, EquipmentSlot};
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::save::GameType;

use crate::armor_stand::{ArmorStand, CHEST, FEET, HEAD, LEGS, MAIN_HAND, OFF_HAND, STANDING};
use crate::collision::{BlockView, Collider};
use crate::game::explosion::{Interaction, Source};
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

#[test]
fn a_creative_player_keeps_the_item_and_none_hangs_under_a_block() {
    let (mut game, id) = floor(GameType::Creative, "minecraft:armor_stand");
    let stone = Block::STONE.default_state();
    game.chunks.change_block([2, Y + 3, 0], stone, UPDATE_ALL);
    click_face(&mut game, id, [2, Y + 3, 0], Face::Down);
    assert!(game.armor_stands().is_empty());
    place(&mut game, id);
    assert_eq!(game.armor_stands().len(), 1);
    assert_eq!(held(&game, id), Some((Item::ARMOR_STAND, 3)));
}

#[test]
fn a_bare_hand_below_the_head_does_not_take_the_helmet() {
    let (mut game, id, target) = placed(GameType::Survival, "minecraft:stick");
    empty_hand(&mut game, id);
    dress(&mut game, target, HEAD, Item::IRON_HELMET);
    click(&mut game, id, target, 1.55);
    assert_eq!(worn(&game, HEAD), Some(Item::IRON_HELMET));
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Way {
    OneBlow,
    TwoBlows,
    CreativeBlow,
    Blast,
    CreativeBlast,
    Killed,
    Void,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Case {
    Plain,
    NoBlockDrops,
    Cursed,
    Invulnerable,
}

/// Whether the stand is gone, and whether its item and its helmet fell.
fn fate(way: Way, case: Case) -> (bool, bool, bool) {
    let mode = match way {
        Way::CreativeBlow | Way::CreativeBlast => GameType::Creative,
        _ => GameType::Survival,
    };
    let (mut game, id, target) = placed(mode, "minecraft:stick");
    let mut helmet = Stack::plain(Item::IRON_HELMET, 1);
    if case == Case::Cursed {
        let mut levels = Compound::new();
        levels.insert("minecraft:vanishing_curse", Tag::Int(1));
        helmet = helmet.with_component("enchantments", Some(Tag::Compound(levels)));
    }
    let stand = game.entities.store.get_mut::<ArmorStand>(target).unwrap();
    stand.equipment[HEAD] = Some(helmet);
    if case == Case::Invulnerable {
        let mut saved = stand.save();
        saved.insert("Invulnerable", Tag::Byte(1));
        let mut read = ArmorStand::load(target, &saved, 1).unwrap();
        read.uuid = stand.uuid;
        *stand = read;
    }
    if case == Case::NoBlockDrops {
        game.run_console("gamerule block_drops false", true);
    }
    match way {
        Way::OneBlow | Way::CreativeBlow => punch(&mut game, id, target),
        Way::TwoBlows => {
            punch(&mut game, id, target);
            punch(&mut game, id, target);
        }
        Way::Blast | Way::CreativeBlast => {
            let source = Source {
                owner: (way == Way::CreativeBlast).then_some(id),
                ..Source::default()
            };
            let at = [4.5, f64::from(Y) + 1.0, 0.5];
            game.explode_from(at, 3.0, Interaction::Tnt, &source);
        }
        Way::Killed => {
            game.run_console("kill @e[type=armor_stand]", true);
        }
        Way::Void => {
            let stand = game.entities.store.get_mut::<ArmorStand>(target).unwrap();
            stand.position[1] = -129.0;
            game.tick();
        }
    }
    let fell = lying(&game);
    let has = |item: Item| fell.iter().any(|stack| stack.0 == item);
    (
        game.armor_stands().is_empty(),
        has(Item::ARMOR_STAND),
        has(Item::IRON_HELMET),
    )
}

#[test]
fn each_way_a_stand_goes_drops_what_vanilla_drops() {
    const STAYS: (bool, bool, bool) = (false, false, false);
    const NOTHING: (bool, bool, bool) = (true, false, false);
    const ALL: (bool, bool, bool) = (true, true, true);
    const ITEM: (bool, bool, bool) = (true, true, false);
    const HELMET: (bool, bool, bool) = (true, false, true);
    // Plain, under `block_drops` off, with the curse, invulnerable.
    for (way, fates) in [
        (Way::OneBlow, [STAYS; 4]),
        (Way::TwoBlows, [ALL, NOTHING, ITEM, STAYS]),
        (Way::CreativeBlow, [NOTHING; 4]),
        (Way::Blast, [HELMET, NOTHING, NOTHING, STAYS]),
        (Way::CreativeBlast, [HELMET, NOTHING, NOTHING, HELMET]),
        (Way::Killed, [NOTHING; 4]),
        (Way::Void, [NOTHING; 4]),
    ] {
        let cases = [
            Case::Plain,
            Case::NoBlockDrops,
            Case::Cursed,
            Case::Invulnerable,
        ];
        for (case, expected) in cases.into_iter().zip(fates) {
            assert_eq!(fate(way, case), expected, "{way:?} {case:?}");
        }
    }
}

/// The power of the plate under a stand summoned with `tags`.
fn pressed(plate: Block, summoned: &str) -> bool {
    let (mut game, _) = floor(GameType::Survival, "minecraft:stick");
    game.chunks
        .change_block([2, Y, 0], plate.default_state(), UPDATE_ALL);
    game.run_console(&format!("summon {summoned}"), true);
    // A hair above the floor: the point which a marker is would be inside the plate's box.
    assert_eq!(
        game.armor_stands().len() + game.mobs().len(),
        1,
        "{summoned}"
    );
    for _ in 0..3 {
        game.tick();
    }
    let state = game.chunks.block_state(2, Y, 0).expect("loaded");
    crate::block::redstone::plate_signal(state).is_some_and(|signal| signal > 0)
}

#[test]
fn a_stand_presses_every_plate_and_what_ignores_triggers_presses_none() {
    for plate in [
        Block::STONE_PRESSURE_PLATE,
        Block::POLISHED_BLACKSTONE_PRESSURE_PLATE,
        Block::OAK_PRESSURE_PLATE,
        Block::LIGHT_WEIGHTED_PRESSURE_PLATE,
    ] {
        let at = format!("2.5 {Y} 0.5");
        assert!(pressed(plate, &format!("armor_stand {at}")), "{plate:?}");
        let marker = format!("armor_stand 2.5 {} 0.5 {{Marker:1b}}", f64::from(Y) + 0.1);
        assert!(!pressed(plate, &marker), "{plate:?}");
    }
}

#[test]
fn a_helmet_for_a_disabled_head_goes_to_the_arm() {
    let (mut game, id, target) = placed(GameType::Survival, "minecraft:iron_helmet");
    let stand = game.entities.store.get_mut::<ArmorStand>(target).unwrap();
    (stand.show_arms, stand.disabled) = (true, 1 << 4);
    click(&mut game, id, target, 1.0);
    assert_eq!(worn(&game, HEAD), None);
    assert_eq!(worn(&game, MAIN_HAND), Some(Item::IRON_HELMET));
}

#[test]
fn equipment_which_cannot_be_read_is_written_back() {
    let stand = ArmorStand::new(1, 1, [0.5, 0.0, 0.5]);
    let mut saved = stand.save();
    let mut worn = Compound::new();
    let mut entry = Compound::new();
    entry.insert("id", Tag::String("example:helmet".into()));
    entry.insert("count", Tag::Int(1));
    worn.insert("head", Tag::Compound(entry.clone()));
    saved.insert("equipment", Tag::Compound(worn));
    let read = ArmorStand::load(2, &saved, 1).unwrap();
    assert!(read.equipment[HEAD].is_none());
    let Some(Tag::Compound(written)) = read.save().get("equipment").cloned() else {
        panic!("no equipment");
    };
    assert_eq!(written.get("head"), Some(&Tag::Compound(entry)));
}

/// How many of `stands` are moved through the world in one tick.
fn swept(game: &mut Game) -> usize {
    let mut collider = Collider::default();
    let ids: Vec<i32> = game.armor_stands().iter().map(|stand| stand.id).collect();
    let mut swept = 0;
    for id in ids {
        let mut stand = game.entities.store.get::<ArmorStand>(id).unwrap().clone();
        swept += usize::from(stand.tick(&game.chunks, &mut collider, -64));
        *game.entities.store.get_mut::<ArmorStand>(id).unwrap() = stand;
    }
    swept
}

#[test]
fn five_hundred_stands_at_rest_are_not_moved_through_the_world() {
    let (mut game, _) = floor(GameType::Survival, "minecraft:stick");
    for at in 0..500 {
        let (x, z) = (
            f64::from(at % 25) * 0.25 - 3.0,
            f64::from(at / 25) * 0.3 - 3.0,
        );
        game.add_entity(ArmorStand::new(
            1000 + at,
            1000 + at as u128,
            [x, f64::from(Y), z],
        ));
    }
    assert_eq!(swept(&mut game), 500);
    // Each lands on its first tick and has come to rest on the next at the latest.
    swept(&mut game);
    assert_eq!(swept(&mut game), 0);
}

#[test]
fn one_at_rest_falls_the_tick_its_floor_goes() {
    for under in [Block::STONE, Block::OAK_FENCE] {
        let (mut game, _) = floor(GameType::Survival, "minecraft:stick");
        game.chunks
            .change_block([2, Y - 1, 0], under.default_state(), UPDATE_ALL);
        let top = if under == Block::OAK_FENCE { 0.5 } else { 0.0 };
        let from = f64::from(Y) + top;
        game.add_entity(ArmorStand::new(900, 900, [2.5, from, 0.5]));
        for _ in 0..4 {
            game.tick();
        }
        assert_eq!(swept(&mut game), 0, "{under:?}");
        let air = Block::AIR.default_state();
        game.chunks.change_block([2, Y - 1, 0], air, UPDATE_ALL);
        assert_eq!(swept(&mut game), 1, "{under:?}");
        game.tick();
        assert!(stand(&game).position[1] < from, "{under:?}");
    }
}

#[test]
fn one_which_is_pushed_moves_again() {
    let (mut game, _, target) = placed(GameType::Survival, "minecraft:stick");
    for _ in 0..4 {
        game.tick();
    }
    assert_eq!(swept(&mut game), 0);
    game.entities
        .store
        .get_mut::<ArmorStand>(target)
        .unwrap()
        .velocity[0] = 0.2;
    assert_eq!(swept(&mut game), 1);
}

#[test]
fn running_water_carries_it_and_still_water_slows_its_fall() {
    let (mut game, _, _) = placed(GameType::Survival, "minecraft:stick");
    for _ in 0..4 {
        game.tick();
    }
    // A source to the west runs east over the stand.
    let water = Block::WATER.default_state();
    game.chunks.change_block([1, Y, 0], water, UPDATE_ALL);
    let flowing = water.with_property("level", "2").expect("a level");
    game.chunks.change_block([2, Y, 0], flowing, UPDATE_ALL);
    let before = stand(&game).position[0];
    swept(&mut game);
    swept(&mut game);
    assert!(stand(&game).position[0] > before, "{before}");

    let (mut game, _) = floor(GameType::Survival, "minecraft:stick");
    for y in Y..Y + 4 {
        game.chunks.change_block([2, y, 0], water, UPDATE_ALL);
    }
    game.add_entity(ArmorStand::new(900, 900, [2.5, f64::from(Y + 2), 0.5]));
    for _ in 0..10 {
        swept(&mut game);
    }
    let fell = f64::from(Y + 2) - stand(&game).position[1];
    assert!(fell > 0.0 && fell < 0.5, "{fell}");
}

#[test]
fn none_is_put_down_through_a_block_which_has_no_collision() {
    let (mut game, id) = floor(GameType::Survival, "minecraft:armor_stand");
    let cobweb = Block::COBWEB.default_state();
    game.chunks.change_block([2, Y + 3, 0], cobweb, UPDATE_ALL);
    click_face(&mut game, id, [2, Y + 3, 0], Face::Down);
    assert!(game.armor_stands().is_empty());
}

#[test]
fn one_in_water_never_rests() {
    let (mut game, _, _) = placed(GameType::Survival, "minecraft:stick");
    let water = Block::WATER.default_state();
    game.chunks.change_block([2, Y, 0], water, UPDATE_ALL);
    for _ in 0..4 {
        swept(&mut game);
    }
    assert_eq!(swept(&mut game), 1);
}

/// A placed stand with a helmet, its cell then holding `state`.
fn within(state: BlockState) -> (Game, i32, i32) {
    let (mut game, id, target) = placed(GameType::Survival, "minecraft:stick");
    dress(&mut game, target, HEAD, Item::IRON_HELMET);
    game.chunks.change_block([2, Y, 0], state, UPDATE_ALL);
    packets(&mut game, id);
    (game, id, target)
}

fn run(game: &mut Game, ticks: usize) {
    for _ in 0..ticks {
        game.tick();
    }
}

#[test]
fn a_fire_wears_it_away_and_what_it_wore_falls() {
    let (mut game, id, _) = within(Block::FIRE.default_state());
    game.tick();
    let told = packets(&mut game, id);
    assert!(told.iter().any(|packet| matches!(packet,
        Clientbound::SetEntityData(data) if data.values.contains(&(0, EntityValue::Byte(1))))));
    // The fire sets it back to its 160 ticks each tick, a multiple of 20: it burns every tick,
    // 4.15 of its 20.
    run(&mut game, 2);
    assert_eq!(game.armor_stands().len(), 1);
    run(&mut game, 6);
    assert!(game.armor_stands().is_empty());
    assert_eq!(lying(&game), [(Item::IRON_HELMET, 1)]);
}

#[test]
fn a_campfire_and_lava_set_it_on_fire() {
    let campfire = Block::CAMPFIRE.default_state();
    let out = campfire.with_property("lit", "false").expect("lit");
    for (state, burns) in [
        (campfire, true),
        (out, false),
        (Block::LAVA.default_state(), true),
    ] {
        let (mut game, _, _) = within(state);
        run(&mut game, 2);
        assert_eq!(stand(&game).fire > 0, burns, "{state:?}");
    }
}

#[test]
fn burning_alone_takes_four_a_second_and_water_puts_it_out() {
    let (mut game, id, target) = placed(GameType::Survival, "minecraft:stick");
    game.entities
        .store
        .get_mut::<ArmorStand>(target)
        .unwrap()
        .fire = 100;
    game.entities
        .store
        .get_mut::<ArmorStand>(target)
        .unwrap()
        .dirty = true;
    run(&mut game, 45);
    assert_eq!(stand(&game).health, 20.0 - 3.0 * 4.0);
    let water = Block::WATER.default_state();
    game.chunks.change_block([2, Y, 0], water, UPDATE_ALL);
    packets(&mut game, id);
    game.tick();
    assert_eq!(stand(&game).fire, 0);
    let told = packets(&mut game, id);
    assert!(told.iter().any(|packet| matches!(packet,
        Clientbound::SetEntityData(data) if data.values.contains(&(0, EntityValue::Byte(0))))));
}

#[test]
fn marked_invisible_and_invulnerable_ones_do_not_burn() {
    for tags in ["{Marker:1b}", "{Invisible:1b}", "{Invulnerable:1b}"] {
        let (mut game, _) = floor(GameType::Survival, "minecraft:stick");
        let fire = Block::FIRE.default_state();
        game.chunks.change_block([2, Y, 0], fire, UPDATE_ALL);
        game.run_console(&format!("summon armor_stand 2.5 {Y} 0.5 {tags}"), true);
        run(&mut game, 200);
        assert_eq!(game.armor_stands().len(), 1, "{tags}");
        assert_eq!(stand(&game).health, 20.0, "{tags}");
    }
}

#[test]
fn fire_and_health_are_kept_in_its_file() {
    let mut stand = ArmorStand::new(1, 1, [0.5, 0.0, 0.5]);
    (stand.fire, stand.health) = (77, 4.5);
    let read = ArmorStand::load(2, &stand.save(), 1).unwrap();
    assert_eq!((read.fire, read.health), (77, 4.5));
    let mut saved = stand.save();
    saved.insert("Health", Tag::Float(f32::NAN));
    saved.insert("Fire", Tag::Short(-5));
    let read = ArmorStand::load(2, &saved, 1).unwrap();
    assert_eq!((read.fire, read.health), (0, 20.0));
}

/// A dispenser at `[0, Y, 0]` which faces east, with `count` of `item`.
fn dispensing(item: &str, count: i32) -> Game {
    let (mut game, _) = floor(GameType::Spectator, "minecraft:stick");
    let dispenser = Block::DISPENSER.default_state();
    let dispenser = dispenser.with_property("facing", "east").expect("a way");
    game.chunks.change_block([0, Y, 0], dispenser, UPDATE_ALL);
    let held = format!("{{Items:[{{Slot:0b,id:\"{item}\",count:{count}}}]}}");
    let said = game.run_console(&format!("data merge block 0 {Y} 0 {held}"), true);
    assert_eq!(said.result, Some(1), "{said:?}");
    game
}

fn signal(game: &mut Game) {
    let redstone = Block::REDSTONE_BLOCK.default_state();
    game.chunks.change_block([-1, Y, 0], redstone, UPDATE_ALL);
    run(game, 6);
    let air = Block::AIR.default_state();
    game.chunks.change_block([-1, Y, 0], air, UPDATE_ALL);
    run(game, 6);
}

#[test]
fn a_dispenser_stands_one_up_and_dresses_it() {
    let mut game = dispensing("minecraft:armor_stand", 1);
    signal(&mut game);
    let made = stand(&game);
    assert_eq!(made.position, [1.5, f64::from(Y), 0.5]);
    assert_eq!(made.yaw, -90.0);

    let mut game = dispensing("minecraft:iron_helmet", 2);
    game.run_console(&format!("summon armor_stand 1.5 {Y} 0.5"), true);
    signal(&mut game);
    assert_eq!(worn(&game, HEAD), Some(Item::IRON_HELMET));
    // The second finds the head taken and falls in front.
    signal(&mut game);
    assert_eq!(lying(&game), [(Item::IRON_HELMET, 1)]);
}

#[test]
fn a_dispenser_leaves_a_disabled_place_and_an_armless_hand() {
    for (item, tags, place, dressed) in [
        ("minecraft:iron_helmet", "{DisabledSlots:16}", HEAD, false),
        ("minecraft:shield", "{}", OFF_HAND, false),
        ("minecraft:shield", "{ShowArms:1b}", OFF_HAND, true),
    ] {
        let mut game = dispensing(item, 1);
        game.run_console(&format!("summon armor_stand 1.5 {Y} 0.5 {tags}"), true);
        signal(&mut game);
        assert_eq!(worn(&game, place).is_some(), dressed, "{item} {tags}");
    }
}
