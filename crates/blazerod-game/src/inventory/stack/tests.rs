use std::cell::Cell;
use std::collections::BTreeMap;

use blazerod_data::Item;
use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::Stack;

thread_local! {
    /// The heavy components hashed by this test.
    pub(super) static HASHED_APART: Cell<usize> = const { Cell::new(0) };
}

fn compound(entries: &BTreeMap<String, Tag>) -> Compound {
    let mut data = Compound::new();
    for (key, value) in entries {
        data.insert(key.as_str(), value.clone());
    }
    data
}

fn chestplate(data: Compound) -> Stack {
    Stack::plain(Item::DIAMOND_CHESTPLATE, 1)
        .with_component("custom_data", Some(Tag::Compound(data)))
}

fn custom_data(stack: &Stack) -> Compound {
    match stack.component("custom_data") {
        Some(Tag::Compound(data)) => data.clone(),
        other => panic!("{other:?}"),
    }
}

/// A component changed again and again, from what the stack holds of it, goes from light to heavy
/// and back: the stack is each time the one built apart from the same values.
#[test]
fn a_changed_component_is_as_one_built_anew() {
    let mut random = LegacyRandom::new(819);
    let mut model = BTreeMap::new();
    let mut stack = chestplate(Compound::new());
    let (mut heavy, mut light) = (0, 0);
    for step in 0..600 {
        let mut data = custom_data(&stack);
        let key = format!("k{}", random.next_int_bounded(48));
        let value = match random.next_int_bounded(40) {
            // All but one go, what is left being held as it was.
            0 => {
                model.clear();
                data = Compound::new();
                Tag::Int(step)
            }
            1..5 => Tag::String("x".repeat(300).as_str().into()),
            5..12 => Tag::String("short".into()),
            _ => Tag::Int(step),
        };
        data.insert(key.as_str(), value.clone());
        model.insert(key, value);
        // Now and then, the long strings are taken away where they are.
        if random.next_int_bounded(8) == 0 {
            for value in data.values_mut() {
                if matches!(value, Tag::String(_)) {
                    *value = Tag::Int(0);
                }
            }
            for value in model.values_mut() {
                if matches!(value, Tag::String(_)) {
                    *value = Tag::Int(0);
                }
            }
        }
        stack = stack.with_component("custom_data", Some(Tag::Compound(data)));
        let fresh = chestplate(compound(&model));
        assert_eq!(stack.kind.hash, fresh.kind.hash, "step {step}");
        assert_eq!(stack.kind.weight, fresh.kind.weight, "step {step}");
        assert_eq!(stack.kind.bytes, fresh.kind.bytes, "step {step}");
        assert_eq!(stack, fresh, "step {step}");
        if stack.kind.weight > super::SHARED_FROM {
            heavy += 1;
        } else {
            light += 1;
        }
    }
    assert!(heavy > 50 && light > 50, "{heavy} heavy, {light} light");
}

/// What the review found: a heavy component made light was not equal to the same built anew.
#[test]
fn a_heavy_component_made_light_is_still_equal() {
    let mut data = Compound::new();
    data.insert("all", Tag::String("x".repeat(300).as_str().into()));
    let heavy = chestplate(data);
    let mut light = custom_data(&heavy);
    assert!(light.is_shared());
    light.insert("all", Tag::Int(1));
    let mut anew = Compound::new();
    anew.insert("all", Tag::Int(1));
    let changed = heavy.with_component("custom_data", Some(Tag::Compound(light)));
    assert_eq!(changed, chestplate(anew));
}

/// A heavy component is hashed when it arrives, and never again for the stacks which hold it.
#[test]
fn a_heavy_component_is_hashed_once() {
    let hashed = || HASHED_APART.with(Cell::get);
    let mut data = Compound::new();
    data.insert("all", Tag::Int(1));
    chestplate(data).damaged(3);
    assert_eq!(hashed(), 0);
    let mut data = Compound::new();
    data.insert("all", Tag::String("x".repeat(300).as_str().into()));
    let first = chestplate(data);
    assert_eq!(hashed(), 1);
    let worn = first.damaged(3).damaged(4).with_count(2);
    assert_eq!(worn.damaged(5).kind.weight, first.damaged(5).kind.weight);
    assert_eq!(hashed(), 1);
}
