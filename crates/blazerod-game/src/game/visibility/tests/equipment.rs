//! What others see in the hand and on the body (`set_equipment`).

use blazerod_data::{DataComponentType as Kind, Item};
use blazerod_nbt::Tag;
use blazerod_protocol::play::entity::{EquipmentSlot, SetEquipment};
use blazerod_protocol::play::item::{Component, ItemStack, UntrustedStack};
use blazerod_protocol::play::serverbound::{ContainerInput, PlayerActionKind};
use blazerod_protocol::{Encode, VarInt};

use crate::inventory::{Creative, Inventory, Refusal, Slot, creative_stack};

use super::*;

fn compound<const N: usize>(entries: [(&str, Tag); N]) -> Compound {
    let mut compound = Compound::new();
    for (key, value) in entries {
        compound.insert(key, value);
    }
    compound
}

fn item(id: &str) -> Compound {
    compound([("id", Tag::String(id.into()))])
}

fn at(slot: i8, mut item: Compound) -> Tag {
    item.insert("Slot", Tag::Byte(slot));
    Tag::Compound(item)
}

fn with(mut item: Compound, components: Compound) -> Compound {
    item.insert("components", Tag::Compound(components));
    item
}

fn file<const N: usize>(hotbar: [Tag; N], worn: Compound) -> Compound {
    compound([
        ("Inventory", Tag::List(hotbar.into())),
        ("equipment", Tag::Compound(worn)),
    ])
}

fn newcomer(game: &mut Game, uuid: u128, file: Compound) -> i32 {
    let id = arrive(game, uuid, GameType::Survival, Some(file));
    game.input(id, Input::Loaded).unwrap();
    let accept = Input::AcceptTeleport {
        id: 1,
        position: SPAWN,
        rotation: [0.0; 2],
    };
    game.input(id, accept).unwrap();
    send_chunks(game, id);
    id
}

fn client_stack(item: Item, count: i32, added: i32, components: &[u8]) -> UntrustedStack<'_> {
    UntrustedStack {
        count,
        item,
        added,
        removed: 0,
        components,
    }
}

fn stack(name: &str) -> ItemStack {
    ItemStack::new(Item::from_name(name).unwrap(), 1)
}

/// The `set_equipment` that `id` receives, and their bodies.
fn equipment(game: &mut Game, id: i32) -> Vec<(SetEquipment, Arc<[u8]>)> {
    let read = |out: Out| {
        let Out::Packet(body) = out else {
            return None;
        };
        match Clientbound::decode(&body).unwrap() {
            Clientbound::SetEquipment(packet) => Some((packet, body.clone())),
            _ => None,
        }
    };
    game.take_out(id).into_iter().filter_map(read).collect()
}

fn slots(packets: &[(SetEquipment, Arc<[u8]>)]) -> Vec<&[(EquipmentSlot, ItemStack)]> {
    packets.iter().map(|(p, _)| p.slots.as_slice()).collect()
}

fn hold(game: &mut Game, id: i32, slot: i16) {
    game.input(id, Input::HeldSlot(slot)).unwrap();
}

/// A sword in slot 0, the same in slot 2, stone in slot 1.
fn carrying() -> Compound {
    let sword = || item("iron_sword");
    let hotbar = [at(0, sword()), at(1, item("stone")), at(2, sword())];
    file(hotbar, compound([]))
}

#[test]
fn equipment_comes_with_the_appearance_both_ways() {
    use EquipmentSlot::{Chest, Head, MainHand, OffHand};
    let mut game = game(2, 100);
    let worn = compound([
        ("head", Tag::Compound(item("iron_helmet"))),
        ("chest", Tag::Compound(item("mod:thing"))),
        ("offhand", Tag::Compound(item("shield"))),
    ]);
    let alice = newcomer(&mut game, 1, file([at(0, item("stone"))], worn));
    let worn = compound([("chest", Tag::Compound(item("elytra")))]);
    let bob = arrive(&mut game, 2, GameType::Survival, Some(file([], worn)));
    // Bob, with only his wings, at Alice's: after the attributes, in the batch.
    let shown = game.take_out(alice);
    let names: Vec<Clientbound> = shown
        .iter()
        .filter_map(|out| match out {
            Out::Packet(body) | Out::Signed(body, _) => Some(Clientbound::decode(body).unwrap()),
            _ => None,
        })
        .collect();
    let index = |wanted: fn(&Clientbound) -> bool| names.iter().position(wanted).unwrap();
    let attributes = index(|p| matches!(p, Clientbound::UpdateAttributes(_)));
    let Clientbound::SetEquipment(packet) = &names[attributes + 1] else {
        panic!("{:?}", names[attributes + 1]);
    };
    assert_eq!(packet.entity_id.0, bob);
    assert_eq!(packet.slots, [(Chest, stack("minecraft:elytra"))]);
    assert!(matches!(
        names[attributes + 2],
        Clientbound::BundleDelimiter(_)
    ));

    // Alice at Bob's, once his chunks are received and she is re-examined.
    game.input(bob, Input::Loaded).unwrap();
    for _ in 0..200 {
        advance(&mut game);
        game.input(bob, Input::ChunkBatch(64.0)).unwrap();
    }
    game.take_out(bob);
    walk(&mut game, alice, [1.5, -60.0, 0.5], true);
    let shown = equipment(&mut game, bob);
    let expected = [
        (MainHand, stack("minecraft:stone")),
        (OffHand, stack("minecraft:shield")),
        (Head, stack("minecraft:iron_helmet")),
    ];
    assert_eq!(slots(&shown), [&expected[..]]);
    assert_eq!(shown[0].0.entity_id.0, alice);
}

#[test]
fn nothing_worn_sends_no_equipment() {
    let mut game = game(2, 100);
    let alice = enter(&mut game, 1, GameType::Survival);
    join(&mut game, 2, GameType::Survival);
    assert!(equipment(&mut game, alice).is_empty());
    hold(&mut game, alice, 3);
    advance(&mut game);
    assert!(
        game.ids()
            .into_iter()
            .all(|id| equipment(&mut game, id).is_empty())
    );
}

#[test]
fn a_burst_of_slot_changes_is_one_shared_packet_a_tick() {
    let mut game = game(2, 100);
    let alice = newcomer(&mut game, 1, carrying());
    let bob = enter(&mut game, 2, GameType::Survival);
    let carol = enter(&mut game, 3, GameType::Survival);
    // The last arrivals see the others on their next movement.
    walk(&mut game, alice, SPAWN, true);
    advance(&mut game);
    for id in game.ids() {
        game.take_out(id);
    }
    for slot in 0..1000 {
        hold(&mut game, alice, slot % 9);
    }
    hold(&mut game, alice, 1);
    assert!(equipment(&mut game, bob).is_empty());
    advance(&mut game);
    let (to_bob, to_carol) = (equipment(&mut game, bob), equipment(&mut game, carol));
    let held = [(EquipmentSlot::MainHand, stack("minecraft:stone"))];
    assert_eq!(slots(&to_bob), [&held[..]]);
    assert!(Arc::ptr_eq(&to_bob[0].1, &to_carol[0].1));
    assert!(equipment(&mut game, alice).is_empty());
    advance(&mut game);
    assert!(equipment(&mut game, bob).is_empty());
}

#[test]
fn a_hand_taken_back_within_the_tick_leaves_nobody_wrong() {
    let mut game = game(2, 100);
    let alice = newcomer(&mut game, 1, carrying());
    let bob = enter(&mut game, 2, GameType::Survival);
    hold(&mut game, alice, 1);
    // Bob starts seeing Alice before the end of the tick.
    walk(&mut game, bob, SPAWN, true);
    let held = [(EquipmentSlot::MainHand, stack("minecraft:iron_sword"))];
    assert_eq!(slots(&equipment(&mut game, bob)), [&held[..]]);
    hold(&mut game, alice, 0);
    advance(&mut game);
    assert!(equipment(&mut game, bob).is_empty());
}

#[test]
fn only_a_different_stack_in_hand_is_sent() {
    let mut game = game(2, 100);
    let alice = newcomer(&mut game, 1, carrying());
    let bob = enter(&mut game, 2, GameType::Survival);
    let sent = |game: &mut Game, slot: &[i16]| {
        for &slot in slot {
            hold(game, alice, slot);
        }
        advance(game);
        equipment(game, bob)
    };
    walk(&mut game, alice, SPAWN, true);
    sent(&mut game, &[]);
    // The same sword; a round trip within the tick; outside the hotbar.
    assert!(sent(&mut game, &[2]).is_empty());
    assert!(sent(&mut game, &[1, 2]).is_empty());
    assert!(sent(&mut game, &[-1, 9, 40, i16::MIN, i16::MAX]).is_empty());
    assert_eq!(game.players[&alice].player.selected_slot, 2);
    // An empty slot is sent.
    let empty = [(EquipmentSlot::MainHand, ItemStack::EMPTY)];
    assert_eq!(slots(&sent(&mut game, &[8])), [&empty[..]]);
}

#[test]
fn the_order_of_the_components_in_the_file_does_not_matter() {
    let mut game = game(2, 100);
    let damage = || ("damage", Tag::Int(1));
    let cost = || ("repair_cost", Tag::Int(2));
    let one = with(item("iron_sword"), compound([damage(), cost()]));
    let other = with(item("iron_sword"), compound([cost(), damage()]));
    let alice = newcomer(&mut game, 1, file([at(0, one), at(1, other)], compound([])));
    let bob = enter(&mut game, 2, GameType::Survival);
    walk(&mut game, alice, SPAWN, true);
    advance(&mut game);
    game.take_out(bob);
    hold(&mut game, alice, 1);
    advance(&mut game);
    assert!(equipment(&mut game, bob).is_empty());
}

#[test]
fn the_held_slot_is_taken_before_the_client_has_loaded() {
    let mut game = game(2, 100);
    let alice = join(&mut game, 1, GameType::Survival);
    hold(&mut game, alice, 4);
    assert_eq!(game.players[&alice].player.selected_slot, 4);
}

#[test]
fn what_others_see_of_a_loaded_stack_is_bounded() {
    let mut game = game(2, 100);
    let alice = enter(&mut game, 1, GameType::Survival);
    let data = Tag::Compound(compound([("a", Tag::ByteArray(vec![1; 1_500_000]))]));
    let components = compound([("custom_data", data), ("damage", Tag::Int(3))]);
    let heavy = || with(item("stone"), components.clone());
    let worn = compound([("head", Tag::Compound(heavy()))]);
    let bob = arrive(
        &mut game,
        2,
        GameType::Survival,
        Some(file([at(0, heavy())], worn)),
    );
    let shown = equipment(&mut game, alice);
    let mut kept = stack("minecraft:stone");
    kept.added = vec![Component::Damage(VarInt(3))];
    let expected = [
        (EquipmentSlot::MainHand, kept.clone()),
        (EquipmentSlot::Head, kept),
    ];
    assert_eq!(slots(&shown), [&expected[..]]);
    // Bob keeps the whole of his own.
    let own = game.players[&bob].player.inventory().menu();
    assert_eq!(own[36].added.len(), 2);
}

#[test]
fn a_loaded_stack_taken_in_hand_in_view_is_bounded() {
    let mut game = game(2, 100);
    let data = Tag::Compound(compound([("a", Tag::ByteArray(vec![1; 9_000]))]));
    let components = compound([("custom_data", data), ("damage", Tag::Int(3))]);
    // In the storage: nothing of it is shown until it is moved.
    let heavy = with(item("stone"), components);
    let alice = newcomer(&mut game, 1, file([at(9, heavy)], compound([])));
    let bob = enter(&mut game, 2, GameType::Survival);
    walk(&mut game, alice, SPAWN, true);
    advance(&mut game);
    game.take_out(bob);
    // Picked up, then put in the held slot.
    click(&mut game, alice, 0, 9);
    click(&mut game, alice, 0, 36);
    advance(&mut game);
    let mut kept = stack("minecraft:stone");
    kept.added = vec![Component::Damage(VarInt(3))];
    let held = [(EquipmentSlot::MainHand, kept)];
    assert_eq!(slots(&equipment(&mut game, bob)), [&held[..]]);
}

fn press(game: &mut Game, id: i32, action: PlayerActionKind) {
    let input = Input::Action {
        action,
        position: blazerod_protocol::BlockPos { x: 0, y: 0, z: 0 },
        face: 0,
        sequence: 0,
    };
    game.input(id, input).unwrap();
}

fn swap(game: &mut Game, id: i32) {
    press(game, id, PlayerActionKind::SwapItemWithOffhand);
}

/// What `id` receives about the inventory and the hands: (state, menu slot, stack) for themselves,
/// and the entity events of the others.
type Slots = Vec<(i32, i16, ItemStack)>;

fn hands(game: &mut Game, id: i32) -> (Slots, Vec<(i32, i8)>, Vec<SetEquipment>) {
    let mut seen: (Slots, Vec<(i32, i8)>, Vec<SetEquipment>) = Default::default();
    for out in game.take_out(id) {
        let Out::Packet(body) = out else {
            continue;
        };
        match Clientbound::decode(&body).unwrap() {
            Clientbound::ContainerSetSlot(p) => {
                assert_eq!(p.container_id.0, 0);
                seen.0.push((p.state_id.0, p.slot, p.item));
            }
            Clientbound::EntityEvent(p) => seen.1.push((p.entity_id, p.event)),
            Clientbound::SetEquipment(p) => seen.2.push(p),
            _ => {}
        }
    }
    seen
}

/// A sword in slot 0, stone in slot 1, a shield on the left.
fn armed() -> Compound {
    let worn = compound([("offhand", Tag::Compound(item("shield")))]);
    file([at(0, item("iron_sword")), at(1, item("stone"))], worn)
}

/// Alice, armed, and Bob who sees her.
fn duel(file: Compound) -> (Game, i32, i32) {
    let mut game = game(2, 100);
    let alice = newcomer(&mut game, 1, file);
    let bob = enter(&mut game, 2, GameType::Survival);
    walk(&mut game, alice, SPAWN, true);
    advance(&mut game);
    for id in game.ids() {
        game.take_out(id);
    }
    (game, alice, bob)
}

#[test]
fn a_swap_is_two_slots_to_oneself_and_one_event_to_the_others() {
    let (mut game, alice, bob) = duel(armed());
    swap(&mut game, alice);
    assert!(game.take_out(alice).is_empty());
    advance(&mut game);
    let sword = stack("minecraft:iron_sword");
    let shield = stack("minecraft:shield");
    let (own, events, equipment) = hands(&mut game, alice);
    assert_eq!(own, [(2, 36, shield.clone()), (3, 45, sword.clone())]);
    assert!(events.is_empty() && equipment.is_empty());
    let (own, events, equipment) = hands(&mut game, bob);
    assert!(own.is_empty() && equipment.is_empty());
    assert_eq!(events, [(alice, 55)]);
    advance(&mut game);
    assert_eq!(hands(&mut game, alice), Default::default());
    assert_eq!(hands(&mut game, bob), Default::default());
    // The menu state keeps counting.
    swap(&mut game, alice);
    advance(&mut game);
    assert_eq!(hands(&mut game, alice).0, [(4, 36, sword), (5, 45, shield)]);
}

#[test]
fn an_empty_hand_swaps_too() {
    let (mut game, alice, bob) = duel(file([at(0, item("iron_sword"))], compound([])));
    swap(&mut game, alice);
    advance(&mut game);
    let sword = stack("minecraft:iron_sword");
    let expected = [(2, 36, ItemStack::EMPTY), (3, 45, sword)];
    assert_eq!(hands(&mut game, alice).0, expected);
    assert_eq!(hands(&mut game, bob).1, [(alice, 55)]);
}

#[test]
fn a_burst_of_swaps_sends_at_most_what_changed() {
    let (mut game, alice, bob) = duel(armed());
    for _ in 0..1000 {
        swap(&mut game, alice);
    }
    advance(&mut game);
    assert_eq!(hands(&mut game, alice), Default::default());
    assert_eq!(hands(&mut game, bob), Default::default());
    for _ in 0..1001 {
        swap(&mut game, alice);
    }
    advance(&mut game);
    assert_eq!(hands(&mut game, alice).0.len(), 2);
    assert_eq!(hands(&mut game, bob).1, [(alice, 55)]);
}

#[test]
fn a_swap_with_a_change_of_slot_says_the_hands() {
    use EquipmentSlot::{MainHand, OffHand};
    let (mut game, alice, bob) = duel(armed());
    swap(&mut game, alice);
    hold(&mut game, alice, 1);
    advance(&mut game);
    let (_, events, equipment) = hands(&mut game, bob);
    assert!(events.is_empty());
    let expected = [
        (MainHand, stack("minecraft:stone")),
        (OffHand, stack("minecraft:iron_sword")),
    ];
    assert_eq!(equipment.len(), 1);
    assert_eq!(equipment[0].slots, expected);
    // Slot 0, which the client did not touch, received the shield.
    let own = hands(&mut game, alice).0;
    assert_eq!(own.iter().map(|o| o.1).collect::<Vec<_>>(), [36, 45]);
}

#[test]
fn one_who_starts_seeing_within_the_tick_gets_the_old_hands_then_the_event() {
    use EquipmentSlot::{MainHand, OffHand};
    let mut game = game(2, 100);
    let alice = newcomer(&mut game, 1, armed());
    let bob = enter(&mut game, 2, GameType::Survival);
    swap(&mut game, alice);
    walk(&mut game, bob, SPAWN, true);
    advance(&mut game);
    let (_, events, equipment) = hands(&mut game, bob);
    let before = [
        (MainHand, stack("minecraft:iron_sword")),
        (OffHand, stack("minecraft:shield")),
    ];
    assert_eq!(equipment.len(), 1);
    assert_eq!(equipment[0].slots, before);
    assert_eq!(events, [(alice, 55)]);
}

#[test]
fn spectators_and_clients_not_loaded_swap_nothing() {
    let (mut game, alice, bob) = duel(armed());
    game.players.get_mut(&alice).unwrap().loading = 5;
    swap(&mut game, alice);
    game.players.get_mut(&alice).unwrap().loading = 0;
    game.players.get_mut(&alice).unwrap().player.game_mode = GameType::Spectator;
    swap(&mut game, alice);
    advance(&mut game);
    assert_eq!(hands(&mut game, alice).0, []);
    assert!(hands(&mut game, bob).1.is_empty());
}

#[test]
fn a_refused_swap_resends_both_slots_as_they_are() {
    let (mut game, alice, bob) = duel(file([at(0, item("mod:thing"))], {
        compound([("offhand", Tag::Compound(item("shield")))])
    }));
    for _ in 0..100 {
        swap(&mut game, alice);
    }
    advance(&mut game);
    let expected = [
        (2, 36, ItemStack::EMPTY),
        (3, 45, stack("minecraft:shield")),
    ];
    assert_eq!(hands(&mut game, alice).0, expected);
    assert_eq!(hands(&mut game, bob), Default::default());
}

#[test]
fn large_stacks_are_resent_less_often() {
    let data = Tag::Compound(compound([("a", Tag::ByteArray(vec![1; 1_000_000]))]));
    let heavy = with(item("stone"), compound([("custom_data", data)]));
    let (mut game, alice, _) = duel(file([at(0, heavy)], compound([])));
    let mut sent = 0;
    for _ in 0..41 {
        swap(&mut game, alice);
        advance(&mut game);
        sent += hands(&mut game, alice).0.len() / 2;
    }
    // About 1 MB per resend, 256 KB per tick: one resend every four ticks at most.
    assert!((5..=11).contains(&sent), "{sent}");
}

#[test]
fn many_large_slots_leave_one_at_a_time_and_all_arrive() {
    let heavy = |id| {
        let data = Tag::Compound(compound([("a", Tag::ByteArray(vec![1; 1_000_000]))]));
        with(item(id), compound([("custom_data", data)]))
    };
    let hotbar = [(0, "stone"), (1, "dirt"), (2, "sand")].map(|(s, id)| at(s, heavy(id)));
    let worn = compound([("offhand", Tag::Compound(heavy("gravel")))]);
    let (mut game, alice, _) = duel(file(hotbar, worn));
    // Three swaps with three slots: all the stacks have moved.
    for slot in 0..3 {
        hold(&mut game, alice, slot);
        swap(&mut game, alice);
    }
    let mut client = [None, None, None, None];
    for _ in 0..40 {
        advance(&mut game);
        let own = hands(&mut game, alice).0;
        assert!(own.len() <= 1, "{}", own.len());
        for (_, slot, item) in own {
            client[usize::try_from((slot - 36).min(3)).unwrap()] = Some(item.item.name());
        }
    }
    // Each stack moved forward by one slot.
    let names = ["gravel", "stone", "dirt", "sand"].map(|n| format!("minecraft:{n}"));
    assert_eq!(client.map(Option::unwrap), names);
}

#[test]
fn no_other_action_swaps_the_hands() {
    use PlayerActionKind as A;
    let (mut game, alice, bob) = duel(armed());
    for action in [
        A::StartDestroyBlock,
        A::ChangeDestroyDirection,
        A::AbortDestroyBlock,
        A::StopDestroyBlock,
        A::ReleaseUseItem,
        A::CancelUseItem,
        A::Stab,
    ] {
        press(&mut game, alice, action);
        advance(&mut game);
        assert_eq!(hands(&mut game, alice), Default::default(), "{action:?}");
        assert_eq!(hands(&mut game, bob), Default::default(), "{action:?}");
    }
}

#[test]
fn a_wait_runs_out_even_with_nothing_to_resend() {
    let data = Tag::Compound(compound([("a", Tag::ByteArray(vec![1; 1_000_000]))]));
    let heavy = with(item("stone"), compound([("custom_data", data)]));
    let (mut game, alice, _) = duel(file([at(0, heavy)], compound([])));
    swap(&mut game, alice);
    advance(&mut game);
    for _ in 0..200 {
        advance(&mut game);
    }
    hands(&mut game, alice);
    swap(&mut game, alice);
    advance(&mut game);
    assert_eq!(hands(&mut game, alice).0.first().map(|s| s.1), Some(36));
}

/// The `container_set_content` that `id` receives: (state, slots, cursor).
fn contents(game: &mut Game, id: i32) -> Vec<(i32, Vec<ItemStack>, ItemStack)> {
    let read = |out: Out| {
        let Out::Packet(body) = out else {
            return None;
        };
        match Clientbound::decode(&body).unwrap() {
            Clientbound::ContainerSetContent(p) => {
                assert_eq!(p.container_id.0, 0);
                Some((p.state_id.0, p.items.0, p.carried))
            }
            _ => None,
        }
    };
    game.take_out(id).into_iter().filter_map(read).collect()
}

/// The slots of the inventory's menu sent alone, and the cursor if it was sent.
fn alone(game: &mut Game, id: i32) -> (Vec<(i16, ItemStack)>, Option<ItemStack>) {
    let mut sent = (Vec::new(), None);
    for out in game.take_out(id) {
        let Out::Packet(body) = out else {
            continue;
        };
        match Clientbound::decode(&body).unwrap() {
            Clientbound::ContainerSetSlot(p) => sent.0.push((p.slot, p.item)),
            Clientbound::SetCursorItem(p) => sent.1 = Some(p.item),
            Clientbound::ContainerSetContent(_) => panic!("the whole content"),
            _ => {}
        }
    }
    sent
}

fn click(game: &mut Game, id: i32, container: i32, slot: i16) {
    let click = Input::Click {
        container,
        slot,
        button: 0,
        input: ContainerInput::Pickup,
        seen: Default::default(),
    };
    game.input(id, click).unwrap();
}

/// [`armed`] in the 46 slots of the menu.
fn armed_menu() -> Vec<ItemStack> {
    let mut menu = vec![ItemStack::EMPTY; 46];
    menu[36] = stack("minecraft:iron_sword");
    menu[37] = stack("minecraft:stone");
    menu[45] = stack("minecraft:shield");
    menu
}

#[test]
fn a_click_brings_back_the_whole_inventory_once_a_tick() {
    let (mut game, alice, bob) = duel(armed());
    for _ in 0..1_000 {
        click(&mut game, alice, 0, 36);
    }
    assert!(contents(&mut game, alice).is_empty());
    game.tick();
    let told = contents(&mut game, alice);
    assert_eq!(told, [(2, armed_menu(), ItemStack::EMPTY)]);
    game.tick();
    assert!(contents(&mut game, alice).is_empty());
    // No separate slot, and nothing for the others.
    assert!(hands(&mut game, bob).1.is_empty());
    click(&mut game, alice, 0, -999);
    game.tick();
    assert_eq!(contents(&mut game, alice)[0].0, 3);
}

#[test]
fn only_a_click_vanilla_answers_is_answered() {
    let (mut game, alice, _) = duel(armed());
    let answered = |game: &mut Game, container, slot| {
        click(game, alice, container, slot);
        game.tick();
        !contents(game, alice).is_empty()
    };
    for slot in [0, 45, -1, -999, -5] {
        assert!(answered(&mut game, 0, slot), "{slot}");
    }
    for (container, slot) in [(0, 46), (0, i16::MAX), (1, 36), (-1, 36)] {
        assert!(!answered(&mut game, container, slot), "{container} {slot}");
    }
    // A spectator, or a dead player, receives everything whatever the slot.
    game.players.get_mut(&alice).unwrap().player.health = 0.0;
    assert!(answered(&mut game, 0, 46));
    let player = &mut game.players.get_mut(&alice).unwrap().player;
    (player.health, player.game_mode) = (20.0, GameType::Spectator);
    assert!(answered(&mut game, 0, 46));
    assert!(!answered(&mut game, 1, 46));
}

#[test]
fn a_creative_stack_is_kept_shown_to_others_and_not_sent_back() {
    let (mut game, alice, bob) = duel(armed());
    let stone = Item::from_name("minecraft:stone").unwrap();
    let asked = || match creative_stack(&client_stack(stone, 1, 0, &[])) {
        Ok(Creative::Set(Some(stack))) => Creative::Set(Some(stack)),
        other => panic!("{other:?}"),
    };
    let send = |game: &mut Game, slot, stack| {
        game.input(alice, Input::CreativeSlot(slot, stack)).unwrap();
        game.tick();
    };
    // Outside creative mode, nothing happens.
    send(&mut game, 36, asked());
    assert!(contents(&mut game, alice).is_empty());
    assert!(equipment(&mut game, bob).is_empty());

    let abilities = &mut game.players.get_mut(&alice).unwrap().player.abilities;
    abilities.instabuild = true;
    send(&mut game, 36, asked());
    // The client has it already.
    assert!(contents(&mut game, alice).is_empty());
    assert!(hands(&mut game, alice).0.is_empty());
    let shown = [(EquipmentSlot::MainHand, ItemStack::new(stone, 1))];
    assert_eq!(slots(&equipment(&mut game, bob)), [&shown[..]]);
    // A later resync counts it.
    click(&mut game, alice, 0, -999);
    game.tick();
    assert_eq!(
        contents(&mut game, alice)[0].1[36],
        ItemStack::new(stone, 1)
    );

    // Thrown, out of the inventory, or too many of them: nothing changes, nothing is answered.
    for (slot, stack) in [
        (-1, asked()),
        (0, asked()),
        (46, asked()),
        (36, Creative::Ignored),
    ] {
        send(&mut game, slot, stack);
        assert!(contents(&mut game, alice).is_empty(), "{slot}");
        assert!(equipment(&mut game, bob).is_empty(), "{slot}");
    }
    // Refused: the client is told the truth. A grid slot is kept, and sent with the result.
    let refused = Creative::Refused(Refusal::TooLarge);
    for (slot, stack, grid) in [
        (36, refused, ItemStack::EMPTY),
        (1, asked(), ItemStack::new(stone, 1)),
    ] {
        send(&mut game, slot, stack);
        let content = contents(&mut game, alice).remove(0).1;
        assert_eq!(content[36], ItemStack::new(stone, 1));
        assert_eq!(content[1], grid);
    }
    // Emptied.
    send(&mut game, 36, Creative::Set(None));
    let empty = [(EquipmentSlot::MainHand, ItemStack::EMPTY)];
    assert_eq!(slots(&equipment(&mut game, bob)), [&empty[..]]);
}

#[test]
fn a_swap_and_a_creative_slot_in_one_tick_keep_the_client_right() {
    let sword = stack("minecraft:iron_sword");
    let stone = stack("minecraft:stone");
    for creative_first in [false, true] {
        let (mut game, alice, _) = duel(armed());
        let player = &mut game.players.get_mut(&alice).unwrap().player;
        player.abilities.instabuild = true;
        let asked = creative_stack(&client_stack(stone.item, 1, 0, &[])).unwrap();
        let creative = |game: &mut Game| {
            game.input(alice, Input::CreativeSlot(36, asked.clone()))
                .unwrap();
        };
        if creative_first {
            creative(&mut game);
            press(&mut game, alice, PlayerActionKind::SwapItemWithOffhand);
        } else {
            press(&mut game, alice, PlayerActionKind::SwapItemWithOffhand);
            creative(&mut game);
        }
        game.tick();
        let sent: Vec<(i16, ItemStack)> = hands(&mut game, alice)
            .0
            .into_iter()
            .map(|(_, slot, stack)| (slot, stack))
            .collect();
        // Written after the swap, slot 36 is what the client wrote.
        let expected = match creative_first {
            true => vec![(36, stack("minecraft:shield")), (45, stone.clone())],
            false => vec![(45, sword.clone())],
        };
        assert_eq!(sent, expected, "{creative_first}");
    }
}

#[test]
fn a_slot_written_by_the_client_and_resent_in_one_tick_is_sent() {
    let (mut game, alice, _) = duel(armed());
    let player = &mut game.players.get_mut(&alice).unwrap().player;
    player.abilities.instabuild = true;
    // Emptied, so that the drop key finds nothing and the slot is resent.
    let item = stack("minecraft:stone").item;
    let asked = creative_stack(&client_stack(item, 0, 0, &[])).unwrap();
    game.input(alice, Input::CreativeSlot(36, asked)).unwrap();
    // The client may have dropped something: the server has not.
    press(&mut game, alice, PlayerActionKind::DropItem);
    game.tick();
    let sent = hands(&mut game, alice).0;
    let sent: Vec<_> = sent.iter().map(|(_, slot, stack)| (*slot, stack)).collect();
    assert_eq!(sent, [(36, &ItemStack::EMPTY)]);
}

#[test]
fn a_copy_of_an_earlier_tick_is_not_upgraded() {
    let renamed = compound([("minecraft:custom_name", Tag::String("x".into()))]);
    let (mut game, alice, _) = duel(file([at(0, with(item("stone"), renamed))], compound([])));
    let player = &mut game.players.get_mut(&alice).unwrap().player;
    player.abilities.instabuild = true;
    let stone = stack("minecraft:stone").item;
    let asked = creative_stack(&client_stack(stone, 1, 0, &[])).unwrap();
    // A plain stone from the menu, then, a client tick later, the renamed one is destroyed.
    game.input(alice, Input::CreativeSlot(40, asked)).unwrap();
    game.input(alice, Input::TickEnd).unwrap();
    let empty = Creative::Set(None);
    game.input(alice, Input::CreativeSlot(36, empty)).unwrap();
    game.tick();
    let inventory = game.players[&alice].player.inventory();
    let Slot::Stack(copy) = &inventory.slots[4] else {
        panic!("no stack");
    };
    assert_eq!(copy.kind.raw.get("components"), None);
}

#[test]
fn a_player_joins_with_a_file_holding_a_string_too_long_to_be_sent() {
    let strings = Tag::List(vec![Tag::String("a".repeat(40_000).as_str().into())]);
    let model = compound([("strings", strings)]);
    let components = compound([("minecraft:custom_model_data", Tag::Compound(model))]);
    let faulty = with(item("stone"), components);
    let held = Tag::List(vec![Tag::Compound(faulty.clone())]);
    let holder = with(
        item("bundle"),
        compound([("minecraft:bundle_contents", held)]),
    );
    let mut game = game(2, 100);
    let id = newcomer(
        &mut game,
        1,
        file([at(0, faulty), at(1, holder)], compound([])),
    );
    let items = contents(&mut game, id).pop();
    let items = items.map_or_else(|| game.players[&id].player.inventory().menu(), |c| c.1);
    assert_eq!(items[36], stack("minecraft:stone"));
    assert_eq!(items[37].item, stack("minecraft:bundle").item);
    assert_eq!(items[37].added.len(), 1);
}

#[test]
fn a_heavy_creative_stack_makes_the_next_ones_wait() {
    let (mut game, alice, _) = duel(armed());
    // A list of 200,000 floats.
    let mut model = vec![Kind::CUSTOM_MODEL_DATA.id() as u8];
    let mut value = Vec::new();
    VarInt(200_000).encode(&mut value).unwrap();
    value.extend(vec![0; 800_000]);
    value.extend([0, 0, 0]);
    VarInt(value.len() as i32).encode(&mut model).unwrap();
    model.extend(value);
    let item = stack("minecraft:stone").item;
    let heavy = creative_stack(&client_stack(item, 1, 1, &model)).unwrap();
    let input = Input::CreativeSlot(36, heavy.clone());
    assert!(!game.must_wait(alice, &input));
    game.input(alice, Input::CreativeSlot(36, heavy)).unwrap();
    assert!(game.must_wait(alice, &input));
    game.tick();
    assert!(!game.must_wait(alice, &input));
}

#[test]
fn a_drop_is_predicted_and_an_empty_one_brings_back_the_slot() {
    use PlayerActionKind::{DropAllItems, DropItem};
    for action in [DropItem, DropAllItems] {
        let (mut game, alice, bob) = duel(armed());
        press(&mut game, alice, action);
        game.tick();
        assert!(hands(&mut game, alice).0.is_empty());
        assert_eq!(game.items().len(), 1);
        assert_eq!(hands(&mut game, bob).2.len(), 1);
        press(&mut game, alice, action);
        game.tick();
        assert_eq!(hands(&mut game, alice).0, [(2, 36, ItemStack::EMPTY)]);
        assert_eq!(game.items().len(), 1);
        game.players.get_mut(&alice).unwrap().player.game_mode = GameType::Spectator;
        press(&mut game, alice, action);
        game.tick();
        assert!(hands(&mut game, alice).0.is_empty());
    }
}

#[test]
fn using_an_item_brings_back_the_inventory_as_it_now_is() {
    let (mut game, alice, _) = duel(armed());
    let used = |game: &mut Game, offhand| {
        game.input(
            alice,
            Input::UseItem {
                sequence: 1,
                offhand,
                rotation: [0.0, 0.0],
            },
        )
        .unwrap();
        game.tick();
        alone(game, alice).0
    };
    // The armor, which the client may have put on, then the hand used.
    let sent = |menu: &[ItemStack], hand: usize| {
        let slots = [5, 6, 7, 8, hand].into_iter();
        let sent = slots.map(|slot| (slot as i16, menu[slot].clone()));
        sent.collect::<Vec<_>>()
    };
    assert_eq!(used(&mut game, false), sent(&armed_menu(), 36));
    // The hands swapped between two resends: the second shows it.
    swap(&mut game, alice);
    game.tick();
    game.take_out(alice);
    let mut swapped = armed_menu();
    swapped.swap(36, 45);
    // The other hand: the shield now in the main one would be raised, which sends nothing.
    assert_eq!(used(&mut game, true), sent(&swapped, 45));
}

#[test]
fn a_heavy_inventory_is_not_sent_again_at_once() {
    let data = Tag::Compound(compound([("a", Tag::ByteArray(vec![1; 1_500_000]))]));
    let heavy = with(item("stone"), compound([("custom_data", data)]));
    let (mut game, alice, _) = duel(file([at(0, heavy)], compound([])));
    click(&mut game, alice, 0, 36);
    game.tick();
    assert_eq!(contents(&mut game, alice).len(), 1);
    let waited = (1..50).find(|_| {
        click(&mut game, alice, 0, 36);
        game.tick();
        !contents(&mut game, alice).is_empty()
    });
    // About 1.5 MB at 256 KB per tick.
    assert!(waited.is_some_and(|ticks| ticks > 3), "{waited:?}");
}

#[test]
fn a_swap_after_a_click_in_the_same_tick_is_still_sent() {
    let (mut game, alice, _) = duel(armed());
    swap(&mut game, alice);
    click(&mut game, alice, 0, 36);
    advance(&mut game);
    game.take_out(alice);
    // The hands go back to what they were before the resend.
    swap(&mut game, alice);
    advance(&mut game);
    assert_eq!(hands(&mut game, alice).0.len(), 2);
}

#[test]
fn placing_a_block_brings_back_the_inventory() {
    let (mut game, alice, _) = duel(armed());
    let input = Input::UseItemOn {
        position: blazerod_protocol::BlockPos { x: 0, y: -61, z: 0 },
        face: blazerod_protocol::play::serverbound::Direction::Up,
        cursor: [0.5, 1.0, 0.5],
        sequence: 1,
        offhand: false,
    };
    game.input(alice, input).unwrap();
    advance(&mut game);
    assert_eq!(alone(&mut game, alice).0, [(36, armed_menu()[36].clone())]);
}

fn action(game: &mut Game, id: i32, slot: i16, button: i8, input: ContainerInput) {
    let click = Input::Click {
        container: 0,
        slot,
        button,
        input,
        seen: Default::default(),
    };
    game.input(id, click).unwrap();
}

#[test]
fn what_is_clicked_onto_the_body_is_shown_to_others() {
    use EquipmentSlot::{Head, MainHand};
    let helmet = || item("iron_helmet");
    let (mut game, alice, bob) = duel(file([at(0, helmet())], compound([])));
    action(&mut game, alice, 36, 0, ContainerInput::QuickMove);
    advance(&mut game);
    let (empty, worn) = (ItemStack::EMPTY, stack("minecraft:iron_helmet"));
    let changed = [(MainHand, empty.clone()), (Head, worn)];
    assert_eq!(slots(&equipment(&mut game, bob)), [&changed[..]]);
    // A newcomer will see it on spawn.
    let appearance = game.players[&alice].body.equipment.appearance(alice);
    let Some(Clientbound::SetEquipment(packet)) = appearance else {
        panic!("nothing worn");
    };
    assert_eq!(packet.slots, [(Head, stack("minecraft:iron_helmet"))]);
    action(&mut game, alice, 5, 0, ContainerInput::Pickup);
    advance(&mut game);
    assert_eq!(slots(&equipment(&mut game, bob)), [&[(Head, empty)][..]]);
}

#[test]
fn a_held_stack_is_sent_returned_on_close_and_dropped_on_leaving() {
    let (mut game, alice, _) = duel(armed());
    let sword = stack("minecraft:iron_sword");
    let pick = |game: &mut Game| {
        action(game, alice, 36, 0, ContainerInput::Pickup);
        game.tick();
        contents(game, alice).remove(0)
    };
    let (_, items, carried) = pick(&mut game);
    assert_eq!((&items[36], &carried), (&ItemStack::EMPTY, &sword));
    // An in-game save writes the stack put away, without taking it back from the mouse.
    let (_, _, copy) = game.save_players().next().unwrap();
    assert_eq!(Inventory::read(&copy.save(1)).menu(), armed_menu());
    assert!(
        game.players[&alice]
            .player
            .changed_inventory()
            .unwrap()
            .cursor
            .is_some()
    );

    game.input(alice, Input::CloseContainer).unwrap();
    game.tick();
    let (slots, cursor) = alone(&mut game, alice);
    assert_eq!(slots, [(36, sword.clone())]);
    assert_eq!(cursor, Some(ItemStack::EMPTY));
    // Closed again, or with nothing on the cursor: nothing to say.
    game.input(alice, Input::CloseContainer).unwrap();
    game.tick();
    assert_eq!(alone(&mut game, alice), (Vec::new(), None));

    pick(&mut game);
    // Leaving drops it, as in vanilla: it is not in the file as well.
    let (_, player) = game.leave(alice).unwrap();
    let mut without = armed_menu();
    without[36] = ItemStack::EMPTY;
    assert_eq!(Inventory::read(&player.save(1)).menu(), without);
    assert_eq!(game.items().len(), 1);
}

#[test]
fn a_spectator_clicks_nothing() {
    let (mut game, alice, _) = duel(armed());
    game.players.get_mut(&alice).unwrap().player.game_mode = GameType::Spectator;
    action(&mut game, alice, 36, 0, ContainerInput::Pickup);
    game.tick();
    let told = contents(&mut game, alice);
    assert_eq!(
        (told[0].1.clone(), told[0].2.clone()),
        (armed_menu(), ItemStack::EMPTY)
    );
}

/// Cost of a tick of 128 clicks, full inventory, with the content resend: `cargo test --release -p
/// blazerod-game -- --ignored --nocapture tick_of_clicks_cost`.
#[test]
#[ignore = "measurement"]
fn tick_of_clicks_cost() {
    let hotbar: [Tag; 36] = std::array::from_fn(|slot| at(slot as i8, item("stone")));
    let (mut game, alice, _) = duel(file(hotbar, compound([])));
    for (name, clicks) in [("without a click", 0), ("128 clicks", 128)] {
        let ticks = 2_000;
        let before = std::time::Instant::now();
        for _ in 0..ticks {
            for _ in 0..clicks {
                action(&mut game, alice, 36, 0, ContainerInput::Pickup);
            }
            advance(&mut game);
            game.take_out(alice);
        }
        println!("{name}: {:?} per tick", before.elapsed() / ticks);
    }
}

#[test]
fn only_a_creative_player_gets_copies() {
    let (mut game, alice, _) = duel(armed());
    let cursor = |game: &mut Game| {
        game.tick();
        contents(game, alice).remove(0)
    };
    // The middle drag: start, two slots, end.
    let drag = |game: &mut Game| {
        for (slot, button) in [(-999, 8), (9, 9), (10, 9), (-999, 10)] {
            action(game, alice, slot, button, ContainerInput::QuickCraft);
        }
    };
    action(&mut game, alice, 36, 2, ContainerInput::Clone);
    let (_, items, held) = cursor(&mut game);
    assert_eq!((items, held), (armed_menu(), ItemStack::EMPTY));
    action(&mut game, alice, 36, 0, ContainerInput::Pickup);
    drag(&mut game);
    let (_, items, held) = cursor(&mut game);
    assert_eq!(held, stack("minecraft:iron_sword"));
    assert_eq!(
        (&items[9], &items[10]),
        (&ItemStack::EMPTY, &ItemStack::EMPTY)
    );
    let abilities = &mut game.players.get_mut(&alice).unwrap().player.abilities;
    abilities.instabuild = true;
    drag(&mut game);
    let (_, items, _) = cursor(&mut game);
    let sword = stack("minecraft:iron_sword");
    assert_eq!((&items[9], &items[10]), (&sword, &sword));
    action(&mut game, alice, 9, 2, ContainerInput::Clone);
    assert_eq!(cursor(&mut game).2, sword);
}

/// The amounts of the armor modifiers last told of `about` to `id`.
fn armor_told(game: &mut Game, id: i32, about: i32) -> Option<Vec<f64>> {
    let armor = |out| {
        let Out::Packet(body) = out else {
            return None;
        };
        let body: &'static [u8] = body.to_vec().leak();
        match Clientbound::decode(body).unwrap() {
            Clientbound::UpdateAttributes(update) if update.entity_id.0 == about => {
                let held = update.attributes.0.into_iter();
                let mut held = held.filter(|a| a.attribute.0.name() == "minecraft:armor");
                Some(held.next()?.modifiers.0.iter().map(|m| m.amount).collect())
            }
            _ => None,
        }
    };
    game.take_out(id).into_iter().filter_map(armor).next_back()
}

#[test]
fn armor_is_told_to_the_wearer_and_to_those_who_see_it() {
    let mut game = game(2, 100);
    let alice = newcomer(&mut game, 1, file([], compound([])));
    let bob = newcomer(&mut game, 2, file([], compound([])));
    walk(&mut game, alice, [1.5, -60.0, 0.5], true);
    let worn = compound([("chest", Tag::Compound(item("iron_chestplate")))]);
    let dressed = Inventory::read(&file([], worn)).slots[38].clone();
    for (slot, told) in [(dressed, vec![6.0]), (Slot::Empty, Vec::new())] {
        game.take_out(alice);
        game.take_out(bob);
        let playing = game.players.get_mut(&alice).unwrap();
        playing.player.inventory_mut().slots[38] = slot;
        playing.body.equipment.touch();
        for _ in 0..3 {
            advance(&mut game);
        }
        assert_eq!(armor_told(&mut game, alice, alice), Some(told.clone()));
        assert_eq!(armor_told(&mut game, bob, alice), Some(told));
    }
}

/// The client takes the particles of a break from the stack it still has.
#[test]
fn a_break_is_told_before_the_slot_is_emptied() {
    let mut game = game(2, 100);
    let alice = newcomer(&mut game, 1, file([], compound([])));
    let bob = newcomer(&mut game, 2, file([], compound([])));
    walk(&mut game, alice, [1.5, -60.0, 0.5], true);
    let mut almost = item("iron_chestplate");
    let damaged = compound([("minecraft:damage", Tag::Int(239))]);
    almost.insert("components", Tag::Compound(damaged));
    let worn = Inventory::read(&file([], compound([("chest", Tag::Compound(almost))])));
    let playing = game.players.get_mut(&alice).unwrap();
    playing.player.inventory_mut().slots[38] = worn.slots[38].clone();
    playing.body.equipment.touch();
    for _ in 0..3 {
        advance(&mut game);
    }
    game.take_out(alice);
    game.take_out(bob);
    assert!(game.hurt(alice, "minecraft:cactus", 10.0));
    for _ in 0..2 {
        advance(&mut game);
    }
    // Where the break event, the owner's slot and the others' equipment come.
    let order = |game: &mut Game, id: i32| {
        let sent = game.take_out(id).into_iter().filter_map(|out| {
            let Out::Packet(body) = out else {
                return None;
            };
            let body: &'static [u8] = body.to_vec().leak();
            match Clientbound::decode(body).unwrap() {
                Clientbound::EntityEvent(e) if e.event == 50 => Some("break"),
                Clientbound::ContainerSetSlot(s) if s.slot == 6 => Some("slot"),
                Clientbound::SetEquipment(_) => Some("shown"),
                _ => None,
            }
        });
        sent.collect::<Vec<_>>()
    };
    assert_eq!(order(&mut game, alice), ["break", "slot"]);
    assert_eq!(order(&mut game, bob), ["break", "shown"]);
}
