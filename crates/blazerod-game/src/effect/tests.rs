use blazerod_nbt::snbt::parse_argument;

use super::*;

/// From a program calling vanilla's `MobEffectInstance.CODEC`, `update` and `tickClient`.
const VECTORS: &str = include_str!("vectors.txt");

fn snbt(text: &str) -> Tag {
    let units: Vec<u16> = text.encode_utf16().collect();
    parse_argument(&units, 0).expect("SNBT").0
}

/// The effects which a list written by vanilla holds; it writes them in the order of the test.
fn saved(text: &str) -> Effects {
    let tag = snbt(text);
    let effects = Effects::read(Some(&tag));
    let written = effects.write().unwrap_or(Tag::List(Vec::new()));
    assert_eq!(written, tag, "written as read: {text}");
    effects
}

#[test]
fn what_a_file_holds_is_read_and_written_as_vanilla() {
    let mut cases = 0;
    for line in VECTORS.lines() {
        let Some(("load", rest)) = line.split_once('\t') else {
            continue;
        };
        let (input, output) = rest.split_once('\t').expect("two lists");
        assert_eq!(Effects::read(Some(&snbt(input))), saved(output), "{input}");
        cases += 1;
    }
    assert_eq!(cases, 90);
}

#[test]
fn additions_and_ticks_do_as_vanilla() {
    let mut cases = 0;
    for line in VECTORS.lines() {
        let Some(("seq", steps)) = line.split_once('\t') else {
            continue;
        };
        let mut effects = Effects::default();
        let mut steps = steps.split('\t');
        while let Some(step) = steps.next() {
            let result = steps.next().expect("the state after the step");
            let (what, value) = step.split_once(' ').expect("a step");
            let state = if what == "add" {
                let (changed, state) = result.split_once(' ').expect("a result");
                let one = Effects::read(Some(&Tag::List(vec![snbt(value)])));
                let (effect, instance) = one.iter().next().expect("one effect");
                let added = effects.add(effect, instance.clone());
                assert_eq!(added != Added::Unchanged, changed == "true", "{line}");
                state
            } else {
                for _ in 0..value.parse().expect("ticks") {
                    effects.tick();
                }
                result
            };
            assert_eq!(effects, saved(state), "{step} in {line}");
        }
        cases += 1;
    }
    assert_eq!(cases, 31);
}

#[test]
fn a_tick_says_what_ended_and_what_came_back() {
    let mut effects = Effects::default();
    effects.add(MobEffect::SPEED, Instance::new(10, 0));
    effects.add(MobEffect::SPEED, Instance::new(1, 1));
    effects.add(MobEffect::HASTE, Instance::new(1, 0));
    effects.add(MobEffect::LUCK, Instance::new(INFINITE, 0));
    assert_eq!(
        effects.tick(),
        [
            (MobEffect::SPEED, Change::Updated(Instance::new(9, 0))),
            (MobEffect::HASTE, Change::Ended),
        ]
    );
    assert_eq!(effects.get(MobEffect::SPEED), Some(&Instance::new(9, 0)));
    assert!(effects.get(MobEffect::LUCK).is_some());
}
