use super::*;
use crate::mob::species::VILLAGER;

const ALICE: u128 = 0x0000_0001_0000_0002_0000_0003_8000_0004;
const BOB: u128 = 7;

fn villager() -> Mob {
    Mob::new(&VILLAGER, 1, 2, [0.5, 0.0, 0.5])
}

#[test]
fn a_uuid_is_four_ints() {
    assert_eq!(target(ALICE), [1, 2, 3, i32::MIN + 4]);
}

/// The weights: a trade is worth one, a blow costs one, and what is about another is not
/// counted.
#[test]
fn reputation_is_the_weighted_sum() {
    let mut mob = villager();
    assert_eq!(mob.reputation(ALICE), 0);
    mob.remember(ALICE, Kind::TRADING, 2);
    mob.remember(ALICE, Kind::MAJOR_POSITIVE, 3);
    mob.remember(ALICE, Kind::MAJOR_NEGATIVE, 4);
    mob.remember(ALICE, Kind::MINOR_NEGATIVE, 25);
    mob.remember(ALICE, Kind::MINOR_POSITIVE, 6);
    mob.remember(BOB, Kind::TRADING, 9);
    assert_eq!(mob.reputation(ALICE), 2 + 15 - 20 - 25 + 6);
    assert_eq!(mob.reputation(BOB), 9);
}

#[test]
fn a_kind_holds_no_more_than_its_most_and_nothing_under_two() {
    let mut mob = villager();
    mob.remember(ALICE, Kind::TRADING, 1);
    assert_eq!(mob.reputation(ALICE), 0);
    for _ in 0..20 {
        mob.remember(ALICE, Kind::TRADING, 2);
    }
    assert_eq!(mob.reputation(ALICE), 25);
    assert_eq!(entries(&mob).len(), 1);
    mob.remember(ALICE, Kind::TRADING, -24);
    assert_eq!(entries(&mob).len(), 0);
}

/// A day takes 2 of trading and 20 of a blow; the first tick only starts the count.
#[test]
fn gossip_fades_once_a_day() {
    let mut mob = villager();
    mob.remember(ALICE, Kind::TRADING, 5);
    mob.remember(ALICE, Kind::MINOR_NEGATIVE, 25);
    mob.fade_gossip(100);
    assert_eq!(mob.reputation(ALICE), -20);
    mob.fade_gossip(24_099);
    assert_eq!(mob.reputation(ALICE), -20);
    mob.fade_gossip(24_100);
    assert_eq!(mob.reputation(ALICE), 3 - 5);
    mob.fade_gossip(48_099);
    assert_eq!(mob.reputation(ALICE), -2);
    mob.fade_gossip(48_100);
    assert_eq!(mob.reputation(ALICE), 0);
    assert_eq!(entries(&mob).len(), 0);
}
