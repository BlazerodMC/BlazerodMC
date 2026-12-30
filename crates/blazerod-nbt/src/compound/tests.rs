use super::*;
use crate::{write_named, write_network};

/// Small or indexed, with a compound inside.
fn filled(entries: i32) -> Compound {
    let mut inner = Compound::new();
    inner.insert("deep", Tag::Int(1));
    let mut data = Compound::new();
    data.insert("inner", Tag::Compound(inner));
    for i in 0..entries {
        data.insert(format!("k{i}").as_str(), Tag::Int(i));
    }
    data
}

fn shared(entries: i32) -> Compound {
    let mut data = filled(entries);
    data.share();
    data
}

#[test]
fn a_change_to_one_holder_does_not_show_in_the_other() {
    for entries in [3, 100] {
        let first = shared(entries);
        let change: [fn(&mut Compound); 4] = [
            |data| drop(data.insert("k0", Tag::Int(-1))),
            |data| drop(data.insert("new", Tag::Int(-1))),
            |data| {
                if let Some(Tag::Compound(inner)) = data.get_mut("inner") {
                    inner.insert("deep", Tag::Int(2));
                }
            },
            |data| data.values_mut().for_each(|value| *value = Tag::Int(7)),
        ];
        for change in change {
            let mut second = first.clone();
            assert!(second.shares_with(&first));
            change(&mut second);
            assert!(!second.shares_with(&first) && second != first);
            assert_eq!(first, filled(entries));
        }
    }
}

/// Sharing changes neither what is equal, nor what is read, nor one byte of what is written.
#[test]
fn a_shared_compound_reads_and_writes_as_it_did() {
    for entries in [3, 100] {
        let (plain, mut shared) = (filled(entries), shared(entries));
        // Once shared, not again: there is never one share inside another.
        let copy = shared.clone();
        shared.share();
        assert!(shared.shares_with(&copy) && !shared.shares_with(&plain));
        assert_eq!((&shared, &plain), (&plain, &shared));
        assert_eq!(shared.len(), plain.len());
        assert!(shared.iter().eq(plain.iter()));
        assert_eq!(shared.get("inner"), plain.get("inner"));
        let written = |data: &Compound| {
            let (mut network, mut named) = (Vec::new(), Vec::new());
            write_network(Some(&Tag::Compound(data.clone())), &mut network).unwrap();
            write_named(data, &mut named);
            (network, named)
        };
        assert_eq!(written(&shared), written(&plain));
    }
}

#[test]
fn what_is_worked_out_once_is_kept_by_the_shared_alone() {
    let worked = std::cell::Cell::new(0);
    let memo = |data: &Compound| {
        data.memo(|data| {
            worked.set(worked.get() + 1);
            [data.len() as u64, 0, 0]
        })
    };
    let mut plain = filled(3);
    assert_eq!((memo(&plain), memo(&plain)), ([4, 0, 0], [4, 0, 0]));
    assert_eq!(worked.get(), 2);
    plain.share();
    let copy = plain.clone();
    assert_eq!((memo(&plain), memo(&copy)), ([4, 0, 0], [4, 0, 0]));
    assert_eq!(worked.get(), 3);
    // A change, through a copy or on the only holder, has it worked out anew.
    let mut changed = copy.clone();
    changed.insert("new", Tag::Int(1));
    assert_eq!(memo(&changed), [5, 0, 0]);
    changed.insert("newer", Tag::Int(1));
    assert_eq!((memo(&changed), memo(&copy)), ([6, 0, 0], [4, 0, 0]));
    assert_eq!(worked.get(), 5);
}
