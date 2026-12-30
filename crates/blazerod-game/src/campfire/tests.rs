use blazerod_data::{Block, Item};
use blazerod_nbt::{Compound, Tag};

use super::{Campfire, SLOTS, is_campfire, recipe};
use crate::inventory::{Slot, Stack};

fn stack(item: Item) -> Stack {
    Stack::plain(item, 3)
}

fn one(item: Item) -> Slot {
    Slot::Stack(Stack::plain(item, 1))
}

#[test]
fn the_two_campfires_and_nothing_else() {
    assert!(is_campfire(Block::CAMPFIRE) && is_campfire(Block::SOUL_CAMPFIRE));
    assert!(!is_campfire(Block::FURNACE));
    assert!(recipe(&one(Item::BEEF)).is_some() && recipe(&one(Item::DIRT)).is_none());
    assert!(recipe(&Slot::Empty).is_none());
}

#[test]
fn food_takes_the_first_free_of_four_places() {
    let mut fire = Campfire::default();
    let mut slots = vec![Slot::Empty; SLOTS];
    fire.progress = [7; SLOTS];
    assert!(!fire.place(&mut slots, &stack(Item::DIRT)));
    assert_eq!(slots, [Slot::Empty, Slot::Empty, Slot::Empty, Slot::Empty]);
    for place in 0..SLOTS {
        assert!(fire.place(&mut slots, &stack(Item::BEEF)));
        assert_eq!(slots[place], one(Item::BEEF));
        assert_eq!((fire.progress[place], fire.total[place]), (0, 600));
        assert_eq!(
            slots.iter().filter(|&s| *s != Slot::Empty).count(),
            place + 1
        );
    }
    assert!(!fire.place(&mut slots, &stack(Item::BEEF)));
    slots[2] = Slot::Empty;
    assert!(fire.place(&mut slots, &stack(Item::COD)));
    assert_eq!(slots[2], one(Item::COD));
}

#[test]
fn each_place_cooks_for_its_own_time() {
    let mut fire = Campfire {
        progress: [0, 0, 0, 0],
        total: [2, 4, 1, 3],
    };
    let mut slots = vec![
        one(Item::BEEF),
        one(Item::COD),
        Slot::Empty,
        one(Item::DIRT),
    ];
    assert_eq!(fire.cook(&mut slots), (true, vec![]));
    assert_eq!(
        fire.cook(&mut slots),
        (true, vec![Stack::plain(Item::COOKED_BEEF, 1)])
    );
    assert_eq!(slots[0], Slot::Empty);
    // What no recipe takes comes off as it is.
    assert_eq!(
        fire.cook(&mut slots),
        (true, vec![Stack::plain(Item::DIRT, 1)])
    );
    assert_eq!(
        fire.cook(&mut slots),
        (true, vec![Stack::plain(Item::COOKED_COD, 1)])
    );
    assert_eq!(fire.cook(&mut slots), (false, vec![]));
    assert_eq!(fire.progress, [2, 4, 0, 3]);
}

#[test]
fn an_unlit_one_loses_two_ticks_at_a_time() {
    let mut fire = Campfire {
        progress: [5, 1, 0, 900],
        total: [600, 600, 600, 600],
    };
    assert!(fire.cool());
    assert_eq!(fire.progress, [3, 0, 0, 600]);
    let mut fire = Campfire {
        progress: [9, -4, 0, 0],
        total: [-1, 600, 600, 600],
    };
    assert!(fire.cool());
    assert_eq!(fire.progress, [0, -4, 0, 0]);
    assert!(!fire.cool());
}

#[test]
fn the_times_are_saved_and_read_back() {
    let fire = Campfire {
        progress: [1, 2, 3, 4],
        total: [5, 6, 7, 8],
    };
    let mut entity = Compound::new();
    fire.write(&mut entity);
    assert_eq!(
        entity.get("CookingTimes"),
        Some(&Tag::IntArray(vec![1, 2, 3, 4]))
    );
    assert_eq!(
        entity.get("CookingTotalTimes"),
        Some(&Tag::IntArray(vec![5, 6, 7, 8]))
    );
    assert_eq!(Campfire::read(&entity), fire);
    entity.insert("CookingTimes", Tag::IntArray(vec![9]));
    entity.insert("CookingTotalTimes", Tag::IntArray(vec![9, 8, 7, 6, 5]));
    let read = Campfire::read(&entity);
    assert_eq!((read.progress, read.total), ([9, 0, 0, 0], [9, 8, 7, 6]));
    entity.insert("CookingTimes", Tag::Int(3));
    assert_eq!(Campfire::read(&entity).progress, [0; SLOTS]);
    assert_eq!(Campfire::read(&Compound::new()), Campfire::default());
}

/// The times of a file may be anything.
#[test]
fn times_at_the_ends_do_not_stop_the_server() {
    let mut fire = Campfire {
        progress: [i32::MAX, i32::MIN, 0, 0],
        total: [i32::MAX, i32::MAX, 0, 0],
    };
    let mut slots = vec![one(Item::BEEF), one(Item::BEEF), Slot::Empty, Slot::Empty];
    let (_, done) = fire.cook(&mut slots);
    assert!(done.is_empty());
    fire.cool();
}
