//! Each click action, the rejections, then long random sequences.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use blazerod_nbt::{Compound, JavaString, Tag};
use blazerod_protocol::play::serverbound::ContainerInput::{
    self, Clone as Middle, Pickup, PickupAll, QuickCraft, QuickMove, Swap, Throw,
};

use super::*;
use crate::crafting::craft;
use crate::inventory::Kind;

/// Menu slots: main storage, hotbar, off hand.
const BAG: i16 = 9;
const BAR: i16 = 36;
const OFF: i16 = 45;
/// Armor menu slots, from head to feet.
const HEAD: i16 = 5;
const CHEST: i16 = 6;

fn compound<const N: usize>(entries: [(&str, Tag); N]) -> Compound {
    let mut compound = Compound::new();
    for (key, value) in entries {
        compound.insert(key, value);
    }
    compound
}

fn item(id: &str, count: i32) -> Compound {
    compound([("id", Tag::String(id.into())), ("count", Tag::Int(count))])
}

fn with(mut entry: Compound, component: &str, value: Tag) -> Compound {
    let mut components = match entry.get("components") {
        Some(Tag::Compound(components)) => components.clone(),
        _ => Compound::new(),
    };
    components.insert(component, value);
    entry.insert("components", Tag::Compound(components));
    entry
}

/// A file that has these stacks in these menu slots.
fn file(stacks: &[(i16, Compound)]) -> Compound {
    let mut list = Vec::new();
    let mut equipment = Compound::new();
    for (menu, entry) in stacks {
        let slot = index(*menu as usize).unwrap();
        if slot < 36 {
            let mut entry = entry.clone();
            entry.insert("Slot", Tag::Byte(slot as i8));
            list.push(Tag::Compound(entry));
        } else {
            let key = ["feet", "legs", "chest", "head", "offhand"][slot - 36];
            equipment.insert(key, Tag::Compound(entry.clone()));
        }
    }
    let mut file = compound([("Inventory", Tag::List(list))]);
    if !equipment.is_empty() {
        file.insert("equipment", Tag::Compound(equipment));
    }
    file
}

fn inventory(stacks: &[(i16, Compound)]) -> Inventory {
    Inventory::read(&file(stacks))
}

const SURVIVAL: Clicker = Clicker {
    selected: 0,
    creative: false,
    infinite: false,
};
const CREATIVE: Clicker = Clicker {
    selected: 0,
    creative: true,
    infinite: true,
};

fn click(inventory: &mut Inventory, slot: i16, button: i8, input: ContainerInput) {
    inventory.click(slot, button, input, SURVIVAL);
}

fn left(inventory: &mut Inventory, slot: i16) {
    click(inventory, slot, 0, Pickup);
}

fn right(inventory: &mut Inventory, slot: i16) {
    click(inventory, slot, 1, Pickup);
}

fn shift(inventory: &mut Inventory, slot: i16) {
    click(inventory, slot, 0, QuickMove);
}

fn shown(stack: &Stack) -> (&'static str, i32) {
    let name = stack.kind.item.name();
    (name.strip_prefix("minecraft:").unwrap(), stack.count)
}

fn at(inventory: &Inventory, menu: i16) -> Option<(&'static str, i32)> {
    match &inventory.slots[index(menu as usize).unwrap()] {
        Slot::Stack(stack) => Some(shown(stack)),
        _ => None,
    }
}

fn cursor(inventory: &Inventory) -> Option<(&'static str, i32)> {
    inventory.cursor.as_ref().map(shown)
}

#[test]
fn left_and_right_clicks_take_and_put() {
    let mut inv = inventory(&[(BAG, item("stone", 33))]);
    right(&mut inv, BAG);
    // Half, rounded up.
    assert_eq!(
        (cursor(&inv), at(&inv, BAG)),
        (Some(("stone", 17)), Some(("stone", 16)))
    );
    right(&mut inv, BAG + 1);
    assert_eq!(
        (cursor(&inv), at(&inv, BAG + 1)),
        (Some(("stone", 16)), Some(("stone", 1)))
    );
    left(&mut inv, BAG);
    assert_eq!((cursor(&inv), at(&inv, BAG)), (None, Some(("stone", 32))));
    left(&mut inv, BAG);
    left(&mut inv, BAR);
    assert_eq!((cursor(&inv), at(&inv, BAR)), (None, Some(("stone", 32))));
    // On another stack: swap.
    let mut inv = inventory(&[(BAG, item("stone", 3)), (BAR, item("dirt", 4))]);
    left(&mut inv, BAG);
    right(&mut inv, BAR);
    assert_eq!(
        (cursor(&inv), at(&inv, BAR)),
        (Some(("dirt", 4)), Some(("stone", 3)))
    );
}

#[test]
fn stacks_stop_at_their_size() {
    let pearls = |n| item("ender_pearl", n);
    let mut inv = inventory(&[(BAG, pearls(10)), (BAR, pearls(12))]);
    left(&mut inv, BAG);
    left(&mut inv, BAR);
    assert_eq!(
        (cursor(&inv), at(&inv, BAR)),
        (Some(("ender_pearl", 6)), Some(("ender_pearl", 16)))
    );
    // `max_stack_size` of the stack, and its removal.
    let five = |n| with(item("stone", n), "minecraft:max_stack_size", Tag::Int(5));
    let mut inv = inventory(&[(BAG, five(4)), (BAR, five(4))]);
    left(&mut inv, BAG);
    left(&mut inv, BAR);
    assert_eq!(
        (cursor(&inv), at(&inv, BAR)),
        (Some(("stone", 3)), Some(("stone", 5)))
    );
    let single = || {
        with(
            item("stone", 1),
            "!minecraft:max_stack_size",
            Tag::Compound(Compound::new()),
        )
    };
    let mut inv = inventory(&[(BAG, single()), (BAR, single())]);
    left(&mut inv, BAG);
    left(&mut inv, BAR);
    assert_eq!(
        (cursor(&inv), at(&inv, BAR)),
        (Some(("stone", 1)), Some(("stone", 1)))
    );
}

#[test]
fn only_identical_stacks_merge() {
    let data = |key: &str, value| {
        with(
            item("stone", 1),
            "minecraft:custom_data",
            Tag::Compound(compound([(key, value)])),
        )
    };
    for (a, b) in [
        (data("a", Tag::Int(1)), data("a", Tag::Int(2))),
        (data("a", Tag::Int(1)), data("a", Tag::Byte(1))),
        (data("a", Tag::Float(0.0)), data("a", Tag::Float(-0.0))),
        (data("a", Tag::Int(1)), item("stone", 1)),
        (
            with(item("stone", 1), "mod:x", Tag::Int(1)),
            item("stone", 1),
        ),
    ] {
        let mut inv = inventory(&[(BAG, a.clone()), (BAR, b.clone())]);
        left(&mut inv, BAG);
        left(&mut inv, BAR);
        // Swapped, not merged.
        assert_eq!(cursor(&inv), Some(("stone", 1)), "{a:?} {b:?}");
    }
    // A key with a lone surrogate is not U+FFFD, and two identical ones merge.
    let lone = || {
        let mut data = Compound::new();
        data.insert(JavaString::from_units([0xD800]), Tag::Int(1));
        with(
            item("stone", 1),
            "minecraft:custom_data",
            Tag::Compound(data),
        )
    };
    for (other, merged) in [(data("\u{FFFD}", Tag::Int(1)), false), (lone(), true)] {
        let mut inv = inventory(&[(BAG, lone()), (BAR, other)]);
        left(&mut inv, BAG);
        left(&mut inv, BAR);
        assert_eq!(cursor(&inv).is_none(), merged);
    }
    // Key order and the way the count is written do not matter.
    let two = |first: &str, second: &str| {
        let data = compound([(first, Tag::Int(1)), (second, Tag::Int(1))]);
        with(
            item("stone", 1),
            "minecraft:custom_data",
            Tag::Compound(data),
        )
    };
    let mut inv = inventory(&[(BAG, two("a", "b")), (BAR, two("b", "a"))]);
    left(&mut inv, BAG);
    left(&mut inv, BAR);
    assert_eq!((cursor(&inv), at(&inv, BAR)), (None, Some(("stone", 2))));
}

#[test]
fn only_what_can_be_worn_goes_in_the_armor_slots() {
    let mut inv = inventory(&[
        (BAG, item("stone", 2)),
        (BAG + 1, item("iron_chestplate", 1)),
    ]);
    left(&mut inv, BAG);
    left(&mut inv, HEAD);
    assert_eq!((cursor(&inv), at(&inv, HEAD)), (Some(("stone", 2)), None));
    left(&mut inv, BAG);
    left(&mut inv, BAG + 1);
    left(&mut inv, HEAD);
    assert_eq!(at(&inv, HEAD), None);
    left(&mut inv, CHEST);
    assert_eq!(at(&inv, CHEST), Some(("iron_chestplate", 1)));
    // Only one at a time; a larger stack is not swapped.
    let pumpkins = |n| item("carved_pumpkin", n);
    let mut inv = inventory(&[(BAG, pumpkins(5))]);
    left(&mut inv, BAG);
    left(&mut inv, HEAD);
    assert_eq!(
        (cursor(&inv), at(&inv, HEAD)),
        (Some(("carved_pumpkin", 4)), Some(("carved_pumpkin", 1)))
    );
    // `equippable` of the stack.
    let hat = |slot: &str| Tag::Compound(compound([("slot", Tag::String(slot.into()))]));
    let worn = with(item("stone", 1), "minecraft:equippable", hat("head"));
    let none = with(
        item("iron_helmet", 1),
        "!minecraft:equippable",
        Tag::Compound(Compound::new()),
    );
    let mut inv = inventory(&[(BAG, worn), (BAG + 1, none)]);
    left(&mut inv, BAG + 1);
    left(&mut inv, HEAD);
    assert_eq!(at(&inv, HEAD), None);
    left(&mut inv, BAG + 1);
    shift(&mut inv, BAG);
    assert_eq!(at(&inv, HEAD), Some(("stone", 1)));
}

#[test]
fn a_binding_curse_holds_the_armor_outside_creative() {
    let levels = compound([("minecraft:binding_curse", Tag::Int(1))]);
    let cursed = with(
        item("iron_helmet", 1),
        "minecraft:enchantments",
        Tag::Compound(levels),
    );
    let mut inv = inventory(&[(HEAD, cursed)]);
    for (button, input) in [(0, Pickup), (1, Pickup), (0, QuickMove), (0, Swap)] {
        click(&mut inv, HEAD, button, input);
        assert_eq!(at(&inv, HEAD), Some(("iron_helmet", 1)), "{input:?}");
    }
    // A key press does not swap it either for what its slot holds.
    let spare = inventory(&[(BAR, item("iron_helmet", 1))]).slots[0].clone();
    inv.slots[0] = spare;
    let held = inv.clone();
    click(&mut inv, HEAD, 0, Swap);
    assert_eq!(inv, held);
    inv.click(HEAD, 0, Pickup, CREATIVE);
    assert_eq!(cursor(&inv), Some(("iron_helmet", 1)));
}

#[test]
fn shift_click_follows_vanilla_destinations() {
    let mut inv = inventory(&[
        (BAG, item("iron_helmet", 1)),
        (BAG + 1, item("shield", 1)),
        (BAG + 2, item("stone", 40)),
        (BAR, item("stone", 40)),
        (BAR + 1, item("dirt", 1)),
    ]);
    shift(&mut inv, BAG);
    shift(&mut inv, BAG + 1);
    assert_eq!(at(&inv, HEAD), Some(("iron_helmet", 1)));
    assert_eq!(at(&inv, OFF), Some(("shield", 1)));
    // From main storage to the hotbar: first onto equal stacks, then an empty slot.
    shift(&mut inv, BAG + 2);
    assert_eq!(
        (at(&inv, BAG + 2), at(&inv, BAR)),
        (None, Some(("stone", 64)))
    );
    assert_eq!(at(&inv, BAR + 2), Some(("stone", 16)));
    // From the hotbar to main storage.
    shift(&mut inv, BAR + 1);
    assert_eq!(
        (at(&inv, BAR + 1), at(&inv, BAG)),
        (None, Some(("dirt", 1)))
    );
    // From the armor and the off hand to main storage.
    shift(&mut inv, HEAD);
    shift(&mut inv, OFF);
    assert_eq!(at(&inv, BAG + 1), Some(("iron_helmet", 1)));
    assert_eq!(at(&inv, BAG + 2), Some(("shield", 1)));
    // The helmet goes on the head, the rest of the stack elsewhere.
    let mut inv = inventory(&[(BAG, item("carved_pumpkin", 3))]);
    shift(&mut inv, BAG);
    assert_eq!(at(&inv, HEAD), Some(("carved_pumpkin", 1)));
    assert_eq!(
        (at(&inv, BAG), at(&inv, BAR)),
        (None, Some(("carved_pumpkin", 2)))
    );
}

#[test]
fn number_keys_and_the_offhand_key_swap_a_slot() {
    let mut inv = inventory(&[(BAG, item("stone", 3)), (BAR + 4, item("dirt", 2))]);
    click(&mut inv, BAG, 4, Swap);
    assert_eq!(
        (at(&inv, BAG), at(&inv, BAR + 4)),
        (Some(("dirt", 2)), Some(("stone", 3)))
    );
    click(&mut inv, BAG, 40, Swap);
    assert_eq!((at(&inv, BAG), at(&inv, OFF)), (None, Some(("dirt", 2))));
    click(&mut inv, BAG + 1, 4, Swap);
    assert_eq!(
        (at(&inv, BAG + 1), at(&inv, BAR + 4)),
        (Some(("stone", 3)), None)
    );
    // Toward the armor: only what can be worn there, and one at a time.
    let mut inv = inventory(&[
        (BAR, item("carved_pumpkin", 3)),
        (HEAD, item("iron_helmet", 1)),
    ]);
    click(&mut inv, CHEST, 0, Swap);
    assert_eq!(at(&inv, CHEST), None);
    click(&mut inv, HEAD, 0, Swap);
    assert_eq!(at(&inv, HEAD), Some(("carved_pumpkin", 1)));
    assert_eq!(at(&inv, BAR), Some(("carved_pumpkin", 2)));
    // What the head was holding is put away.
    assert_eq!(at(&inv, BAR + 1), Some(("iron_helmet", 1)));
    // A slot to the other, onto itself: nothing.
    click(&mut inv, BAR, 0, Swap);
    assert_eq!(at(&inv, BAR), Some(("carved_pumpkin", 2)));
}

#[test]
fn a_double_click_gathers_the_incomplete_stacks_first() {
    let mut inv = inventory(&[
        (BAG, item("stone", 1)),
        (BAG + 1, item("stone", 64)),
        (BAR, item("stone", 10)),
        (OFF, item("stone", 5)),
        (BAG + 2, item("dirt", 1)),
    ]);
    left(&mut inv, BAG);
    click(&mut inv, BAG, 0, PickupAll);
    assert_eq!(cursor(&inv), Some(("stone", 64)));
    // The incomplete ones (10 and 5), then 48 from the full stack.
    assert_eq!(at(&inv, BAG + 1), Some(("stone", 16)));
    assert_eq!((at(&inv, BAR), at(&inv, OFF)), (None, None));
}

fn drag(inventory: &mut Inventory, kind: i8, slots: &[i16], who: Clicker) {
    let mask = |header: i8| header | kind << 2;
    inventory.click(-999, mask(0), QuickCraft, who);
    for &slot in slots {
        inventory.click(slot, mask(1), QuickCraft, who);
    }
    inventory.click(-999, mask(2), QuickCraft, who);
}

#[test]
fn drags_share_the_cursor() {
    let slots = [BAG, BAG + 1, BAG + 2];
    let start = || {
        let mut inv = inventory(&[(BAG, item("stone", 2)), (BAR, item("stone", 20))]);
        left(&mut inv, BAR);
        inv
    };
    let counts = |inv: &Inventory| slots.map(|slot| at(inv, slot).map_or(0, |s| s.1));
    let mut inv = start();
    drag(&mut inv, 0, &slots, SURVIVAL);
    assert_eq!(
        (counts(&inv), cursor(&inv)),
        ([8, 6, 6], Some(("stone", 2)))
    );
    let mut inv = start();
    drag(&mut inv, 1, &slots, SURVIVAL);
    assert_eq!(
        (counts(&inv), cursor(&inv)),
        ([3, 1, 1], Some(("stone", 17)))
    );
    // The middle one, in creative only: one stack per slot.
    let mut inv = start();
    drag(&mut inv, 2, &slots, SURVIVAL);
    assert_eq!(
        (counts(&inv), cursor(&inv)),
        ([2, 0, 0], Some(("stone", 20)))
    );
    let mut inv = start();
    drag(&mut inv, 2, &slots, CREATIVE);
    assert_eq!(counts(&inv), [64, 64, 64]);
    // A single slot counts as a click; a slot out of the menu cancels everything.
    let mut inv = start();
    drag(&mut inv, 1, &[BAG + 1], SURVIVAL);
    assert_eq!(
        (counts(&inv), cursor(&inv)),
        ([2, 1, 0], Some(("stone", 19)))
    );
    let mut inv = start();
    drag(&mut inv, 0, &[BAG, 46, BAG + 1], SURVIVAL);
    assert_eq!(
        (counts(&inv), cursor(&inv)),
        ([2, 0, 0], Some(("stone", 20)))
    );
}

/// A chosen slot changes before the end of the drag: it is checked again.
#[test]
fn a_drag_checks_its_slots_again_at_the_end() {
    let mut inv = inventory(&[(BAG, item("stone", 10)), (OFF, item("shield", 1))]);
    left(&mut inv, BAG);
    click(&mut inv, -999, 0, QuickCraft);
    click(&mut inv, BAR, 1, QuickCraft);
    click(&mut inv, BAR + 1, 1, QuickCraft);
    // F: the shield arrives in the first chosen slot.
    assert!(inv.swap_hands(0));
    click(&mut inv, -999, 2, QuickCraft);
    assert_eq!(at(&inv, BAR), Some(("shield", 1)));
    assert_eq!(at(&inv, BAR + 1), Some(("stone", 5)));
    assert_eq!(cursor(&inv), Some(("stone", 5)));
}

/// The button of a drag step: 0 starts, 1 adds a slot, 2 ends; `kind` above it.
fn step(inventory: &mut Inventory, slot: i16, header: i8, kind: i8, who: Clicker) {
    inventory.click(slot, header | kind << 2, QuickCraft, who);
}

/// Stone on the cursor, and `stacks` around it.
fn holding(count: i32, stacks: &[(i16, Compound)]) -> Inventory {
    let mut all = stacks.to_vec();
    all.push((BAR + 8, item("stone", count)));
    let mut inv = inventory(&all);
    left(&mut inv, BAR + 8);
    inv
}

#[test]
fn a_wrong_step_leaves_no_drag() {
    let mut start = holding(20, &[]);
    // With no drag under way: nothing starts, and the next click is an ordinary one.
    for (header, kind) in [(1, 0), (2, 0), (3, 0), (0, 2), (0, 3)] {
        let mut inv = start.clone();
        step(&mut inv, BAG, header, kind, SURVIVAL);
        assert_eq!(inv, start, "{header} {kind}");
        left(&mut inv, BAG);
        assert_eq!(at(&inv, BAG), Some(("stone", 20)), "{header} {kind}");
    }
    // During one: it is abandoned, a second start included.
    step(&mut start, -999, 0, 0, SURVIVAL);
    step(&mut start, BAG, 1, 0, SURVIVAL);
    let mut under_way = start.clone();
    left(&mut under_way, BAG + 3);
    assert_eq!(at(&under_way, BAG + 3), None, "consumed");
    for (slot, button) in [
        (-999, 0),
        (-999, 3),
        (-999, -1),
        (-999, 1),
        (-1, 1),
        (46, 1),
    ] {
        let mut inv = start.clone();
        click(&mut inv, slot, button, QuickCraft);
        let mut next = inv.clone();
        left(&mut next, BAG + 3);
        assert_eq!(at(&next, BAG + 3), Some(("stone", 20)), "{slot} {button}");
        step(&mut inv, BAG + 1, 1, 0, SURVIVAL);
        step(&mut inv, -999, 2, 0, SURVIVAL);
        assert_eq!((at(&inv, BAG), at(&inv, BAG + 1)), (None, None));
        assert_eq!(cursor(&inv), Some(("stone", 20)), "{slot} {button}");
    }
    // The click that abandoned it: the one after acts.
    left(&mut under_way, BAG + 3);
    assert_eq!(at(&under_way, BAG + 3), Some(("stone", 20)));
}

#[test]
fn a_drag_needs_a_cursor_stack() {
    let empty = inventory(&[(BAG, item("stone", 4))]);
    let mut inv = empty.clone();
    step(&mut inv, -999, 0, 0, SURVIVAL);
    assert_eq!(inv, empty);
    // Had it started, this click would be consumed.
    left(&mut inv, BAG);
    assert_eq!(cursor(&inv), Some(("stone", 4)));
    // The stack goes away during a drag.
    step(&mut inv, -999, 0, 0, SURVIVAL);
    let carried = inv.cursor.take();
    step(&mut inv, BAG + 1, 1, 0, SURVIVAL);
    inv.cursor = carried;
    left(&mut inv, BAG + 1);
    assert_eq!(at(&inv, BAG + 1), Some(("stone", 4)));
}

#[test]
fn only_the_start_gives_a_drag_its_kind() {
    let mut inv = holding(20, &[]);
    step(&mut inv, -999, 0, 0, SURVIVAL);
    step(&mut inv, BAG, 1, 2, SURVIVAL);
    step(&mut inv, BAG + 1, 1, 1, SURVIVAL);
    step(&mut inv, -999, 2, 1, SURVIVAL);
    assert_eq!(
        (at(&inv, BAG), at(&inv, BAG + 1), cursor(&inv)),
        (Some(("stone", 10)), Some(("stone", 10)), None)
    );
}

#[test]
fn a_drag_passes_over_what_refuses_it() {
    let stacks = [
        (BAG, item("dirt", 1)),
        (BAG + 1, item("stone", 63)),
        (BAG + 2, item("stone", 64)),
    ];
    // Armor, crafting result, another item, then one stack short of full, a full one, and two
    // empty slots, the first one named twice.
    let slots = [HEAD, 0, BAG, BAG + 1, BAG + 2, BAG + 3, BAG + 3, BAG + 4];
    for (kind, who, empty, left_over) in [
        (0, SURVIVAL, 5, Some(9)),
        (1, SURVIVAL, 1, Some(17)),
        (2, CREATIVE, 64, None),
    ] {
        let mut inv = holding(20, &stacks);
        drag(&mut inv, kind, &slots, who);
        let shown = [HEAD, 0, BAG, BAG + 1, BAG + 2, BAG + 3, BAG + 4]
            .map(|slot| at(&inv, slot).map_or(0, |stack| stack.1));
        assert_eq!(shown, [0, 0, 1, 64, 64, empty, empty], "{kind}");
        assert_eq!(cursor(&inv), left_over.map(|n| ("stone", n)), "{kind}");
    }
}

#[test]
fn a_drag_takes_no_more_slots_than_it_holds_items() {
    let slots = [HEAD, BAG, BAG + 1, BAG + 2, BAG + 3];
    for (kind, who, expected) in [
        (0, SURVIVAL, [1, 1, 0, 0]),
        (1, SURVIVAL, [1, 1, 0, 0]),
        (2, CREATIVE, [64, 64, 64, 64]),
    ] {
        let mut inv = holding(2, &[]);
        drag(&mut inv, kind, &slots, who);
        let shown = [0, 1, 2, 3].map(|n| at(&inv, BAG + n).map_or(0, |stack| stack.1));
        assert_eq!(shown, expected, "{kind}");
        assert_eq!(cursor(&inv), None, "{kind}");
    }
    // Fewer at the end than the slots chosen: none of them.
    for kind in [0, 1] {
        let mut inv = holding(20, &[]);
        step(&mut inv, -999, 0, kind, SURVIVAL);
        for slot in [BAG, BAG + 1, BAG + 2] {
            step(&mut inv, slot, 1, kind, SURVIVAL);
        }
        inv.cursor.as_mut().unwrap().count = 2;
        step(&mut inv, -999, 2, kind, SURVIVAL);
        assert_eq!((at(&inv, BAG), cursor(&inv)), (None, Some(("stone", 2))));
    }
}

/// A slot holding more than it takes keeps what it takes: the rest comes to the cursor.
#[test]
fn a_drag_takes_back_what_a_slot_holds_too_much_of() {
    let pumpkins = |n| item("carved_pumpkin", n);
    let mut inv = inventory(&[(BAG, pumpkins(5)), (HEAD, pumpkins(3))]);
    left(&mut inv, BAG);
    drag(&mut inv, 0, &[HEAD, BAG + 1], SURVIVAL);
    assert_eq!(
        (at(&inv, HEAD), at(&inv, BAG + 1), cursor(&inv)),
        (
            Some(("carved_pumpkin", 1)),
            Some(("carved_pumpkin", 2)),
            Some(("carved_pumpkin", 5))
        )
    );
}

#[test]
fn a_drag_over_one_slot_or_none_is_a_click_or_nothing() {
    let start = holding(10, &[(OFF, item("shield", 1))]);
    let mut inv = start.clone();
    drag(&mut inv, 0, &[], SURVIVAL);
    drag(&mut inv, 0, &[HEAD], SURVIVAL);
    drag(&mut inv, 2, &[BAR], CREATIVE);
    assert_eq!(inv, start);
    drag(&mut inv, 0, &[BAR], SURVIVAL);
    assert_eq!((at(&inv, BAR), cursor(&inv)), (Some(("stone", 10)), None));
    // As a click, without checking the slot again: what has come there is swapped.
    let mut inv = start;
    step(&mut inv, -999, 0, 0, SURVIVAL);
    step(&mut inv, BAR, 1, 0, SURVIVAL);
    assert!(inv.swap_hands(0));
    step(&mut inv, -999, 2, 0, SURVIVAL);
    assert_eq!(
        (at(&inv, BAR), cursor(&inv)),
        (Some(("stone", 10)), Some(("shield", 1)))
    );
}

#[test]
fn a_bundle_click_that_would_fill_or_empty_it_does_nothing() {
    let start = inventory(&[(BAG, item("bundle", 1)), (BAR, item("dirt", 2))]);
    let mut held = start.clone();
    left(&mut held, BAG);
    // On the cursor: the left click puts it down, the right one swaps it for a stack.
    let mut inv = held.clone();
    right(&mut inv, BAG + 1);
    assert_eq!(inv, held);
    right(&mut inv, BAR);
    assert_eq!(
        (cursor(&inv), at(&inv, BAR)),
        (Some(("dirt", 2)), Some(("bundle", 1)))
    );
    // In a slot: the left click takes it, the right one swaps it for a stack.
    let mut inv = start;
    left(&mut inv, BAR);
    right(&mut inv, BAG);
    assert_eq!(
        (cursor(&inv), at(&inv, BAG)),
        (Some(("bundle", 1)), Some(("dirt", 2)))
    );
}

#[test]
fn a_click_that_fits_nowhere_does_nothing() {
    // More than the slot takes of another item.
    let mut inv = inventory(&[
        (BAG, item("carved_pumpkin", 5)),
        (HEAD, item("iron_helmet", 1)),
    ]);
    let empty = inv.clone();
    left(&mut inv, BAG + 1);
    right(&mut inv, BAG + 1);
    assert_eq!(inv, empty);
    left(&mut inv, BAG);
    let held = inv.clone();
    left(&mut inv, HEAD);
    assert_eq!(inv, held);
    right(&mut inv, HEAD);
    assert_eq!(inv, held);
}

/// A stack in a slot which would not take it, as a file can give: the cursor gathers it, whole or
/// not at all.
#[test]
fn what_cannot_be_put_back_is_taken_whole() {
    let start = |held: Compound| {
        let mut inv = inventory(&[(BAG, held), (HEAD, item("stone", 10))]);
        left(&mut inv, BAG);
        inv
    };
    for held in [item("stone", 60), item("stone", 64), item("dirt", 1)] {
        let mut inv = start(held);
        let before = inv.clone();
        left(&mut inv, HEAD);
        right(&mut inv, HEAD);
        assert_eq!(inv, before);
    }
    for right_click in [false, true] {
        let mut inv = start(item("stone", 20));
        click(&mut inv, HEAD, i8::from(right_click), Pickup);
        assert_eq!((cursor(&inv), at(&inv, HEAD)), (Some(("stone", 30)), None));
    }
}

#[test]
fn a_middle_click_copies_in_creative_only() {
    let mut inv = inventory(&[(BAG, item("ender_pearl", 3))]);
    click(&mut inv, BAG, 2, Middle);
    assert_eq!(cursor(&inv), None);
    inv.click(BAG, 2, Middle, CREATIVE);
    assert_eq!(
        (cursor(&inv), at(&inv, BAG)),
        (Some(("ender_pearl", 16)), Some(("ender_pearl", 3)))
    );
}

#[test]
fn what_is_out_of_scope_changes_nothing() {
    let start = inventory(&[(BAG, item("stone", 3)), (BAR, item("dirt", 2))]);
    for (slot, button, input) in [
        (BAG, 2, Pickup),
        (BAG, -1, QuickMove),
        (BAG, 9, Swap),
        (-1, 0, Pickup),
        (-5, 0, Swap),
        (i16::MIN, 0, PickupAll),
        (-999, 0, Pickup),
    ] {
        let mut inv = start.clone();
        click(&mut inv, slot, button, input);
        assert_eq!(inv, start, "{slot} {button} {input:?}");
    }
    // The cursor stack: not placed in the crafting result, and the drop key does nothing while it
    // is held.
    let mut inv = start.clone();
    left(&mut inv, BAG);
    let held = inv.clone();
    for (slot, button, input) in [(BAG + 1, 0, Throw), (0, 0, Pickup)] {
        click(&mut inv, slot, button, input);
        assert_eq!(inv, held, "{slot} {button} {input:?}");
    }
    // A bundle that would swallow or give back a stack.
    let start = inventory(&[(BAG, item("bundle", 1)), (BAR, item("dirt", 2))]);
    let mut inv = start.clone();
    right(&mut inv, BAG);
    assert_eq!(inv, start);
    left(&mut inv, BAG);
    let held = inv.clone();
    left(&mut inv, BAR);
    assert_eq!(inv, held);
    // It moves like any other.
    left(&mut inv, BAG + 1);
    assert_eq!(at(&inv, BAG + 1), Some(("bundle", 1)));
    left(&mut inv, BAR);
    left(&mut inv, BAG + 1);
    assert_eq!(cursor(&inv), Some(("dirt", 2)));
}

#[test]
fn an_unreadable_slot_never_moves() {
    let start = inventory(&[
        (BAG, item("mod:thing", 3)),
        (BAR, item("stone", 2)),
        (HEAD, item("mod:hat", 1)),
    ]);
    let mut inv = start.clone();
    for slot in [BAG, HEAD] {
        for (button, input) in [
            (0, Pickup),
            (1, Pickup),
            (0, QuickMove),
            (0, Swap),
            (40, Swap),
        ] {
            click(&mut inv, slot, button, input);
        }
    }
    click(&mut inv, BAR + 8, 8, Swap);
    assert_eq!(inv, start);
    left(&mut inv, BAR);
    left(&mut inv, BAG);
    left(&mut inv, HEAD);
    drag(&mut inv, 1, &[BAG, HEAD], SURVIVAL);
    click(&mut inv, BAG, 0, PickupAll);
    assert_eq!(inv.slots[9], start.slots[9]);
    assert_eq!(inv.slots[39], start.slots[39]);
}

/// The whole hotbar, main storage and off hand full of dirt, except `stacks`.
fn full(stacks: &[(i16, Compound)]) -> Inventory {
    let mut all: Vec<_> = (BAG..=OFF)
        .filter(|slot| stacks.iter().all(|(taken, _)| taken != slot))
        .map(|slot| (slot, item("dirt", 64)))
        .collect();
    all.extend_from_slice(stacks);
    inventory(&all)
}

fn dropped(inventory: &mut Inventory, slot: i16, button: i8, input: ContainerInput) -> Vec<i32> {
    let dropped = inventory.click(slot, button, input, SURVIVAL);
    dropped.iter().map(|stack| stack.count).collect()
}

#[test]
fn a_click_outside_drops_the_cursor_stack_or_one_of_it() {
    let mut inv = inventory(&[(BAG, item("stone", 3))]);
    left(&mut inv, BAG);
    assert_eq!(dropped(&mut inv, -999, 1, Pickup), [1]);
    assert_eq!(cursor(&inv), Some(("stone", 2)));
    assert_eq!(dropped(&mut inv, -999, 0, QuickMove), [2]);
    assert_eq!(cursor(&inv), None);
    assert!(dropped(&mut inv, -999, 0, Pickup).is_empty());
}

#[test]
fn the_drop_key_over_a_slot_drops_one_or_the_stack() {
    let mut inv = inventory(&[(BAG, item("stone", 3))]);
    assert_eq!(dropped(&mut inv, BAG, 0, Throw), [1]);
    assert_eq!(dropped(&mut inv, BAG, 1, Throw), [2]);
    assert_eq!(at(&inv, BAG), None);
    assert!(dropped(&mut inv, BAG, 0, Throw).is_empty());
}

#[test]
fn a_cursor_stack_with_no_place_is_left_to_be_dropped() {
    let mut inv = full(&[(HEAD, item("iron_helmet", 1))]);
    left(&mut inv, HEAD);
    left(&mut inv, BAG);
    assert_eq!(cursor(&inv), Some(("dirt", 64)));
    // The swap left the helmet in the bag: the dirt has no room but the head, which refuses it.
    assert_eq!(inv.put_back(0).map(|stack| stack.count), Some(64));
    assert_eq!(inv.cursor, None);
}

#[test]
fn adding_fills_equal_stacks_then_free_slots() {
    let mut inv = inventory(&[(BAR, item("stone", 60)), (BAG, item("stone", 63))]);
    let Slot::Stack(mut stack) = inventory(&[(BAG, item("stone", 10))]).slots[9].clone() else {
        panic!("no stack");
    };
    inv.adopt(&mut stack);
    // The held slot, then the bag, then the first free slot.
    assert_eq!(inv.add(&mut stack, 0, false), Some(vec![0, 9, 1]));
    assert_eq!(
        (at(&inv, BAR), at(&inv, BAG)),
        (Some(("stone", 64)), Some(("stone", 64)))
    );
    assert_eq!((at(&inv, BAR + 1), stack.count), (Some(("stone", 5)), 0));
}

#[test]
fn what_does_not_fit_stays_unless_materials_are_infinite() {
    let mut inv = full(&[(BAG, item("stone", 62))]);
    let Slot::Stack(mut stack) = inventory(&[(BAG, item("stone", 5))]).slots[9].clone() else {
        panic!("no stack");
    };
    inv.adopt(&mut stack);
    let mut creative = (inv.clone(), stack.clone());
    assert_eq!(inv.add(&mut stack, 0, false), Some(vec![9]));
    assert_eq!(stack.count, 3);
    assert_eq!(inv.add(&mut stack, 0, false), None);
    assert_eq!(stack.count, 3);
    // Vanilla consumes the rest in creative.
    assert_eq!(creative.0.add(&mut creative.1, 0, true), Some(vec![9]));
    assert_eq!(creative.1.count, 0);
}

/// The counts per `Kind` of what is held, the cursor and what was thrown included, without the
/// crafting result, and the NBT of each stack.
fn totals(inventory: &Inventory) -> BTreeMap<String, i64> {
    let mut totals = BTreeMap::new();
    let held = inventory
        .slots
        .iter()
        .enumerate()
        .filter_map(|(at, slot)| match slot {
            Slot::Stack(stack) if at != index(0).unwrap() => Some(stack),
            _ => None,
        });
    for stack in held.chain(&inventory.cursor).chain(&inventory.thrown) {
        assert!(stack.count > 0);
        *totals.entry(format!("{:?}", stack.kind.raw)).or_default() += i64::from(stack.count);
    }
    totals
}

fn with_gone(
    mut totals: BTreeMap<String, i64>,
    gone: &BTreeMap<String, i64>,
) -> BTreeMap<String, i64> {
    for (kind, count) in gone {
        *totals.entry(kind.clone()).or_default() += count;
    }
    totals
}

/// A congruential generator: the sequence is the same on every run.
struct Random(u64);

impl Random {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) % n
    }
}

fn mixed(random: &mut Random) -> Vec<(i16, Compound)> {
    let levels = compound([("minecraft:binding_curse", Tag::Int(1))]);
    let kinds = [
        item("stone", 1),
        with(item("stone", 1), "mod:x", Tag::Long(3)),
        item("ender_pearl", 1),
        item("iron_helmet", 1),
        with(
            item("iron_boots", 1),
            "minecraft:enchantments",
            Tag::Compound(levels),
        ),
        item("carved_pumpkin", 1),
        item("shield", 1),
        item("bundle", 1),
        item("mod:thing", 1),
    ];
    let fill = [3, 12, 40][random.below(3) as usize];
    (HEAD..=OFF)
        .filter_map(|slot| {
            if random.below(40) >= fill {
                return None;
            }
            let mut entry = kinds[random.below(kinds.len() as u64) as usize].clone();
            entry.insert("count", Tag::Int(1 + random.below(20) as i32));
            Some((slot, entry))
        })
        .collect()
}

#[test]
fn random_clicks_neither_create_nor_destroy() {
    let inputs = [
        Pickup, QuickMove, Swap, Middle, Throw, QuickCraft, PickupAll,
    ];
    let buttons = [0, 1, 2, 3, 4, 5, 6, 8, 9, 10, 40, -1];
    let mut random = Random(7);
    let mut moved = 0;
    for _ in 0..400 {
        let file = file(&mixed(&mut random));
        let mut inventory = Inventory::read(&file);
        let start = inventory.clone();
        let expected = totals(&inventory);
        // What was dropped leaves the inventory.
        let mut gone = BTreeMap::new();
        for _ in 0..500 {
            let slot = match random.below(20) {
                0 => -999,
                1 => -1,
                // Not the result: taking it creates items.
                _ => 1 + random.below(45) as i16,
            };
            let selected = random.below(9) as usize;
            let who = Clicker {
                selected,
                ..SURVIVAL
            };
            match random.below(12) {
                0 => {
                    inventory.swap_hands(selected);
                }
                1 => {
                    let slots: Vec<i16> = (0..random.below(5) + 1)
                        .map(|_| random.below(46) as i16)
                        .collect();
                    drag(&mut inventory, random.below(3) as i8, &slots, who);
                }
                _ => {
                    let input = inputs[random.below(inputs.len() as u64) as usize];
                    let button = buttons[random.below(buttons.len() as u64) as usize];
                    for stack in inventory.click(slot, button, input, who) {
                        assert!(stack.count > 0);
                        let kind = format!("{:?}", stack.kind.raw);
                        *gone.entry(kind).or_insert(0) += i64::from(stack.count);
                    }
                }
            }
            assert_eq!(with_gone(totals(&inventory), &gone), expected);
        }
        moved += usize::from(inventory != start);
        // Written then read back: the same stacks, the cursor and the grid put back or dropped.
        let mut closed = inventory.clone();
        for stack in closed.put_away(0) {
            let kind = format!("{:?}", stack.kind.raw);
            *gone.entry(kind).or_insert(0) += i64::from(stack.count);
        }
        let mut saved = file.clone();
        closed.write(&mut saved);
        let back = Inventory::read(&saved);
        assert_eq!(back.slots, closed.slots);
        assert_eq!(with_gone(totals(&back), &gone), expected);
    }
    assert!(moved > 300, "{moved}");
}

/// Clicks in creative: copies allowed, but no new or modified NBT.
#[test]
fn random_creative_clicks_keep_the_nbt() {
    let inputs = [Pickup, QuickMove, Swap, Middle, QuickCraft, PickupAll];
    let mut random = Random(11);
    for _ in 0..200 {
        let mut inventory = inventory(&mixed(&mut random));
        let expected = totals(&inventory);
        for _ in 0..300 {
            let slot = 1 + random.below(45) as i16;
            if random.below(10) == 0 {
                drag(&mut inventory, 2, &[slot, (slot + 1) % 46], CREATIVE);
            } else {
                let input = inputs[random.below(inputs.len() as u64) as usize];
                inventory.click(slot, random.below(11) as i8, input, CREATIVE);
            }
            let now = totals(&inventory);
            assert!(now.keys().all(|kind| expected.contains_key(kind)));
        }
    }
}

/// `vectors.txt` comes from vanilla 26.4.1's `InventoryMenu.clicked`, called on a player without a
/// world or server by a small Java program outside the repository: `K` an entry in network NBT, `S
/// <creative> <held slot> <slot>:<entry>:<count>...` the starting state, `O <slot> <button>
/// <type>` a click then the menu slots it changes (`c`: the cursor). The actions this server
/// rejects are not in it.
///
/// `BLAZEROD_CLICK_VECTORS` replays another file of the same format.
#[test]
fn random_clicks_match_vanilla() {
    let count = replay("BLAZEROD_CLICK_VECTORS", include_str!("vectors.txt"));
    assert!(count >= 9_000, "{count}");
}

/// The same with the crafting slots, from another such program: `X` is `removed` (the window is
/// closed) and `t:<kind>:<count>` a stack that a line makes the player drop.
/// `BLAZEROD_CRAFTING_VECTORS` replays another file.
#[test]
fn crafting_clicks_match_vanilla() {
    let count = replay(
        "BLAZEROD_CRAFTING_VECTORS",
        include_str!("crafting_vectors.txt"),
    );
    assert!(count >= 3_000, "{count}");
}

/// The same for `CraftingMenu`, with 3 × 3 recipes and their remainders.
#[test]
fn crafting_table_clicks_match_vanilla() {
    let count = replay(
        "BLAZEROD_TABLE_VECTORS",
        include_str!("crafting_table_vectors.txt"),
    );
    assert!(count >= 3000, "{count}");
}

/// An inventory with a chest of `len` slots open, `stacks` being in these slots of its menu.
fn in_chest(len: usize, stacks: &[(i16, Compound)]) -> Inventory {
    // Numbered as in the inventory, from 9 for the storage.
    let own = |menu: usize| (menu - len + 9) as i16;
    let player: Vec<_> = stacks
        .iter()
        .filter(|(menu, _)| *menu as usize >= len)
        .map(|(menu, entry)| (own(*menu as usize), entry.clone()))
        .collect();
    let mut held = vec![Slot::Empty; len];
    for (menu, entry) in stacks {
        if let Some(slot) = held.get_mut(*menu as usize) {
            let read = inventory(&[(BAG, entry.clone())]);
            *slot = read.slots[9].clone();
        }
    }
    let mut inventory = inventory(&player);
    inventory.show_container(&mut held);
    inventory
}

/// The same for `ChestMenu`, of three rows then six. `BLAZEROD_CHEST_VECTORS` and
/// `BLAZEROD_DOUBLE_CHEST_VECTORS` replay other files.
#[test]
fn chest_clicks_match_vanilla() {
    let single = replay("BLAZEROD_CHEST_VECTORS", include_str!("chest3_vectors.txt"));
    let double = replay(
        "BLAZEROD_DOUBLE_CHEST_VECTORS",
        include_str!("chest6_vectors.txt"),
    );
    assert!(single >= 2_500 && double >= 2_500, "{single} {double}");
}

/// The same for `CartographyTableMenu`: `M <id> <scale> <locked>` a map which a sequence starts
/// with, `N <id>` that of its first new map, `R <stack>` what the result shows before any click.
/// `BLAZEROD_CARTOGRAPHY_VECTORS` replays another file.
#[test]
fn cartography_clicks_match_vanilla() {
    let count = replay(
        "BLAZEROD_CARTOGRAPHY_VECTORS",
        include_str!("cartography_vectors.txt"),
    );
    assert!(count >= 4_000, "{count}");
}

/// An inventory with a cartography table open, `stacks` being in these slots of its menu.
fn at_table(stacks: &[(i16, Compound)], maps: &[MapFacts], free: i32) -> Inventory {
    // The storage and the hotbar are numbered six further in the inventory's own menu.
    let own: Vec<_> = stacks
        .iter()
        .filter(|(menu, _)| *menu >= 3)
        .map(|(menu, entry)| (menu + 6, entry.clone()))
        .collect();
    let mut inventory = inventory(&own);
    inventory.bench = Some(Bench::Cartography);
    inventory.charts.maps = maps.to_vec();
    inventory.charts.free = free;
    for (menu, entry) in stacks.iter().filter(|(menu, _)| *menu < 2) {
        let read = self::inventory(&[(BAG, entry.clone())]);
        let slot = inventory.slot_at(*menu as usize).unwrap();
        let mut there = read.slots[9].clone();
        // Equal stacks of an inventory share their kind, as those of the storage do here.
        if let Slot::Stack(stack) = &mut there {
            inventory.adopt(stack);
        }
        inventory.slots[slot] = there;
    }
    inventory.refresh_cartography();
    inventory
}

/// Replays a file of clicks, comparing what each one changes. The number of lines replayed.
fn replay(variable: &str, vectors: &str) -> usize {
    let text = match std::env::var(variable).ok() {
        Some(path) => std::fs::read_to_string(path).unwrap(),
        None => vectors.to_owned(),
    };
    let mut kinds: Vec<Compound> = Vec::new();
    let mut state: Option<(Inventory, Clicker, Vec<Arc<Kind>>)> = None;
    let mut count = 0;
    // The menu of a crafting table rather than that of the inventory, or of a chest of so many
    // slots.
    let mut table = false;
    let mut chest = 0;
    // The maps of a cartography table, and the id of the first new one.
    let (mut start_maps, mut first_free) = (Vec::new(), 0);
    let mut maps = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("T") => table = true,
            Some("M") => {
                let [id, scale, locked] =
                    [(); 3].map(|()| words.next().unwrap().parse::<i32>().unwrap());
                start_maps.push(MapFacts {
                    id,
                    scale: scale as u8,
                    locked: locked == 1,
                });
            }
            Some("N") => first_free = words.next().unwrap().parse().unwrap(),
            Some("R") => {
                let (inventory, _, all) = state.as_mut().unwrap();
                let result = match &inventory.slots[inventory.slot_at(2).unwrap()] {
                    Slot::Stack(stack) => {
                        let kind = all.iter().position(|kind| *kind == stack.kind);
                        format!("{}:{}", kind.unwrap(), stack.count)
                    }
                    _ => "-".to_owned(),
                };
                assert_eq!(Some(result.as_str()), words.next(), "line {count}");
            }
            Some("C") => chest = 9 * words.next().unwrap().parse::<usize>().unwrap(),
            Some("K") => {
                let hex = words.next().unwrap();
                let bytes: Vec<u8> = (0..hex.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                    .collect();
                let tag = blazerod_nbt::read_network(&bytes, u64::MAX).unwrap().0;
                let Some(Tag::Compound(entry)) = tag else {
                    panic!("not an entry");
                };
                kinds.push(entry);
            }
            Some("S") => {
                let creative = words.next() == Some("1");
                let selected = words.next().unwrap().parse().unwrap();
                let stacks: Vec<(i16, Compound)> = words
                    .map(|word| {
                        let mut parts = word.split(':').map(|part| part.parse().unwrap());
                        let [slot, kind, count] = [(); 3].map(|()| parts.next().unwrap());
                        let mut entry = kinds[kind as usize].clone();
                        entry.insert("count", Tag::Int(count));
                        // Storage and hotbar are numbered one further at a table.
                        ((slot - i32::from(table)) as i16, entry)
                    })
                    .collect();
                // The `Kind` of each entry, to recognize a stack.
                let all = kinds.iter().map(|entry| {
                    let inventory = self::inventory(&[(BAG, entry.clone())]);
                    let Slot::Stack(stack) = &inventory.slots[9] else {
                        panic!("unknown item");
                    };
                    stack.kind.clone()
                });
                let who = Clicker {
                    selected,
                    creative,
                    infinite: creative,
                };
                maps = start_maps.clone();
                let mut inventory = if !start_maps.is_empty() {
                    at_table(&stacks, &maps, first_free)
                } else if chest == 0 {
                    inventory(&stacks)
                } else {
                    in_chest(chest, &stacks)
                };
                if start_maps.is_empty() {
                    inventory.bench = table.then_some(Bench::Table);
                }
                state = Some((inventory, who, all.collect()));
            }
            Some(step @ ("O" | "X")) => {
                let (inventory, who, all) = state.as_mut().unwrap();
                let one = |stack: Option<&Stack>| {
                    stack.map_or_else(
                        || "-".to_owned(),
                        |stack| {
                            let kind = all.iter().position(|kind| *kind == stack.kind);
                            format!("{}:{}", kind.unwrap(), stack.count)
                        },
                    )
                };
                let show = |inventory: &Inventory| {
                    let slots = (0..inventory.menu_len()).map(|menu| {
                        match inventory.slot_at(menu).map(|i| &inventory.slots[i]) {
                            Some(Slot::Stack(stack)) => one(Some(stack)),
                            _ => one(None),
                        }
                    });
                    slots
                        .chain([one(inventory.cursor.as_ref())])
                        .collect::<Vec<_>>()
                };
                let before = show(inventory);
                let dropped = if step == "X" {
                    let dropped = inventory.put_away(who.selected);
                    // The vectors go on with the same menu.
                    inventory.bench = table.then_some(Bench::Table);
                    dropped
                } else {
                    let mut number = || words.next().unwrap().parse::<i16>().unwrap();
                    let (slot, button, kind) = (number(), number(), number());
                    let input = [
                        Pickup, QuickMove, Swap, Middle, Throw, QuickCraft, PickupAll,
                    ];
                    inventory.click(slot, button as i8, input[kind as usize], *who)
                };
                // As the game does: the maps taken exist from the next click on.
                let (made, _) = inventory.take_charted();
                for (source, post) in made {
                    let old: MapFacts = *maps.iter().find(|map| map.id == source).unwrap();
                    maps.push(MapFacts {
                        id: inventory.charts.free,
                        scale: old.scale + u8::from(post == Post::Scale),
                        locked: post == Post::Lock,
                    });
                    inventory.charts.free += 1;
                }
                inventory.charts.maps.clone_from(&maps);
                let cursor = inventory.menu_len();
                let mut changes: Vec<String> = show(inventory)
                    .iter()
                    .zip(&before)
                    .enumerate()
                    .filter(|(_, (now, was))| now != was)
                    .map(|(menu, (now, _))| match menu {
                        menu if menu == cursor => format!("c:{now}"),
                        _ => format!("{menu}:{now}"),
                    })
                    .collect();
                changes.extend(
                    dropped
                        .iter()
                        .chain(&std::mem::take(&mut inventory.thrown))
                        .map(|stack| format!("t:{}", one(Some(stack)))),
                );
                let expected: Vec<&str> = words.collect();
                assert_eq!(changes, expected, "line {count}: {line}");
                count += 1;
            }
            _ => {}
        }
    }
    count
}

/// Cost of one click and of 128 clicks: `cargo test --release -p blazerod-game -- --ignored
/// --nocapture click_cost`.
#[test]
#[ignore = "measurement"]
fn click_cost() {
    use std::hint::black_box;
    use std::time::Instant;

    let heavy = || {
        let text = Tag::String("a".repeat(1000).as_str().into());
        let data = compound([("list", Tag::List(vec![text; 500]))]);
        with(
            item("stone", 1),
            "minecraft:custom_data",
            Tag::Compound(data),
        )
    };
    let stacks =
        |make: &dyn Fn() -> Compound| (BAG..OFF).map(|slot| (slot, make())).collect::<Vec<_>>();
    for (name, start) in [
        ("simple stacks", inventory(&stacks(&|| item("stone", 1)))),
        ("36 equal 500 KB stacks", inventory(&stacks(&heavy))),
    ] {
        for (action, clicks) in [
            ("pick up and put down", [(BAG, 0, Pickup), (BAG, 0, Pickup)]),
            ("Shift-click", [(BAG, 0, QuickMove), (BAR, 0, QuickMove)]),
            ("double-click", [(BAG, 0, Pickup), (BAG, 0, PickupAll)]),
        ] {
            let mut inventory = start.clone();
            let rounds = 1_000;
            let before = Instant::now();
            for round in 0..rounds * 128 {
                let (slot, button, input) = clicks[round % 2];
                inventory.click(black_box(slot), button, input, SURVIVAL);
            }
            let tick = before.elapsed() / rounds as u32;
            println!(
                "{name}, {action}: {:?} per click, {tick:?} for 128",
                tick / 128
            );
            black_box(inventory);
        }
    }
}

/// Cost of clicks which change the grid of a heavy transmutation: `cargo test --release -p
/// blazerod-game -- --ignored --nocapture crafting_cost`.
#[test]
#[ignore = "measurement"]
fn crafting_cost() {
    use std::time::Instant;

    let shulker = |name: &str| {
        let tags = (0..100_000).map(|_| Tag::Byte(1)).collect::<Vec<_>>();
        let data = compound([("list", Tag::List(tags))]);
        with(item(name, 1), "minecraft:custom_data", Tag::Compound(data))
    };
    let start = inventory(&[
        (BAG, shulker("shulker_box")),
        (BAG + 1, shulker("black_shulker_box")),
        (BAG + 2, item("white_dye", 64)),
        (BAG + 3, item("red_dye", 64)),
    ]);
    // Each step is two clicks which leave things as they were, the grid having changed twice.
    let cases: [(&str, &[i16], &[i16]); 4] = [
        ("box in and out, no dye", &[], &[BAG]),
        ("box in and out, one dye", &[BAG + 2], &[BAG]),
        ("two boxes in turn", &[BAG + 2], &[BAG, BAG + 1]),
        ("two dyes in turn", &[BAG], &[BAG + 2, BAG + 3]),
    ];
    for (name, stay, turns) in cases {
        let mut inventory = start.clone();
        for (cell, &from) in stay.iter().enumerate() {
            left(&mut inventory, from);
            left(&mut inventory, 1 + cell as i16);
        }
        let rounds = 64;
        let before = Instant::now();
        for round in 0..rounds {
            let from = turns[round % turns.len()];
            left(&mut inventory, from);
            left(&mut inventory, 3);
            left(&mut inventory, 3);
            left(&mut inventory, from);
        }
        let each = before.elapsed() / (rounds as u32 * 4);
        println!("{name}: {each:?} per click");
    }
}

#[test]
fn a_transmutation_is_built_once_for_each_input_and_dye() {
    // Each box holds its own.
    let shulker = |name: &str| {
        let text = Tag::String(name.repeat(10).as_str().into());
        with(
            item(name, 1),
            "minecraft:custom_data",
            Tag::Compound(compound([("t", text)])),
        )
    };
    let mut inv = inventory(&[
        (BAG, shulker("shulker_box")),
        (BAG + 1, shulker("black_shulker_box")),
        (BAG + 2, item("white_dye", 64)),
        (BAG + 3, item("red_dye", 64)),
    ]);
    // The result, which is that of a fresh search of the recipes: cache or not.
    let result = |inv: &Inventory| {
        let Slot::Stack(stack) = &inv.slots[index(0).unwrap()] else {
            panic!("no result");
        };
        let fresh = craft(2, &inv.slots[crafting::GRIDS[0].cells.clone()])
            .unwrap()
            .result();
        assert_eq!(*stack, fresh);
        stack.kind.clone()
    };
    left(&mut inv, BAG + 2);
    left(&mut inv, 1);
    left(&mut inv, BAG);
    left(&mut inv, 3);
    let first = result(&inv);
    let weight = inv.built;
    assert!(weight > 100, "{weight}");
    // The box taken back and put again, then another one, then the first.
    left(&mut inv, 3);
    left(&mut inv, 3);
    assert!(Arc::ptr_eq(&result(&inv), &first));
    assert_eq!(inv.built, weight);
    for _ in 0..3 {
        for from in [BAG, BAG + 1] {
            left(&mut inv, 3);
            left(&mut inv, from);
            left(&mut inv, BAG + if from == BAG { 1 } else { 0 });
            left(&mut inv, 3);
            result(&inv);
        }
    }
    let built = inv.built;
    assert!(built <= 2 * weight + 100, "{built} for {weight}");
    // The dyes changed in turn.
    left(&mut inv, 1);
    left(&mut inv, BAG + 2);
    for _ in 0..3 {
        for dye in [BAG + 3, BAG + 2] {
            left(&mut inv, dye);
            left(&mut inv, 1);
            result(&inv);
            left(&mut inv, 1);
            left(&mut inv, dye);
        }
    }
    assert!(
        inv.built <= built + weight + 100,
        "{} for {weight}",
        inv.built
    );
}

#[test]
fn a_cancelled_click_throws_nothing() {
    let mut inv = inventory(&[(BAG, item("stone", 1))]);
    let done = inv.transaction(|inventory| {
        let Slot::Stack(stack) = &inventory.slots[9] else {
            panic!("no stack");
        };
        let stack = stack.clone();
        inventory.thrown.push(stack);
        false
    });
    assert!(!done && inv.thrown.is_empty());
}

#[test]
fn a_drag_takes_a_slot_holding_the_equal_of_a_crafted_stack() {
    let mut inv = inventory(&[
        (BAG, item("minecraft:flint_and_steel", 1)),
        (BAG + 1, item("iron_ingot", 1)),
        (BAG + 2, item("flint", 1)),
    ]);
    for (from, cell) in [(BAG + 1, 1), (BAG + 2, 2)] {
        left(&mut inv, from);
        left(&mut inv, cell);
    }
    left(&mut inv, 0);
    let held = Arc::new(AtomicUsize::new(0));
    let Slot::Stack(there) = &inv.slots[BAG as usize] else {
        panic!("the slot is empty");
    };
    assert!(there.kind.charge(&held, usize::MAX));
    let weight = there.kind.weight;
    // One item for two slots: the first alone takes part, and the drag ends as a click on it.
    drag(&mut inv, 0, &[BAG, BAG + 3], SURVIVAL);
    assert_eq!(at(&inv, BAG + 3), None);
    assert_eq!(at(&inv, BAG), Some(("flint_and_steel", 1)));
    assert_eq!(cursor(&inv), Some(("flint_and_steel", 1)));
    // They now share what they are: the next drag does not read them in full again.
    let Slot::Stack(there) = &inv.slots[BAG as usize] else {
        panic!("the slot is empty");
    };
    assert!(there.same(inv.cursor.as_ref().unwrap()));
    // It is still counted for its player, and reading them has cost its weight, once.
    assert_ne!(held.load(Ordering::Relaxed), 0);
    assert_eq!(inv.built, weight);
    drag(&mut inv, 0, &[BAG, BAG + 3], SURVIVAL);
    assert_eq!(inv.built, weight);
}
