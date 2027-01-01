//! What a creature leaves of what it holds and wears.

use blazerod_data::Item;
use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_nbt::Tag;

use super::husk_tests::{beside, ready, run, summon};
use super::*;

/// The items on the ground, by kind and wear.
fn dropped(game: &Game) -> Vec<(Item, Option<i32>)> {
    let items = game.items().iter();
    items
        .map(|item| {
            let components = item.stack.entry().get("components").cloned();
            let wear = match components {
                Some(Tag::Compound(components)) => {
                    components.get("minecraft:damage").and_then(Tag::as_int)
                }
                _ => None,
            };
            (item.stack.kind.item, wear)
        })
        .filter(|(item, _)| *item != Item::ROTTEN_FLESH)
        .collect()
}

/// Kills a zombie summoned with `data`, by a player's blow or not, and says what it left.
fn left(data: &str, by_player: bool, set_up: &str) -> Vec<(Item, Option<i32>)> {
    let (mut game, player) = ready("midnight", "creative");
    if !set_up.is_empty() {
        run(&mut game, set_up);
    }
    let there = beside(&game, player, 0, 6);
    let id = summon(&mut game, "zombie", there, data);
    if by_player {
        let kind = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
        game.hurt_mob(id, kind, 1000.0, Some(player));
    } else {
        game.kill_mob(id);
    }
    dropped(&game)
}

const ARMED: &str = "equipment:{mainhand:{id:'minecraft:iron_sword',count:1}}";

#[test]
fn what_is_held_is_kept_whole_or_falls_worn_by_its_chance() {
    // Never, and always with the wear of one not picked up.
    let never = format!("{{{ARMED},drop_chances:{{mainhand:0.0f}}}}");
    assert!(left(&never, true, "").is_empty());
    let always = format!("{{{ARMED},drop_chances:{{mainhand:1.0f}}}}");
    let found = left(&always, true, "");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, Item::IRON_SWORD);
    assert!(
        found[0].1.is_some_and(|wear| (1..=250).contains(&wear)),
        "{found:?}"
    );
    // Without a player nothing falls, unless it is preserved: then as it was.
    assert!(left(&always, false, "").is_empty());
    let preserved = format!("{{{ARMED},drop_chances:{{mainhand:2.0f}}}}");
    assert_eq!(left(&preserved, false, ""), [(Item::IRON_SWORD, None)]);
}

#[test]
fn a_curse_of_vanishing_and_the_game_rule_keep_everything() {
    let cursed = "{equipment:{mainhand:{id:'minecraft:iron_sword',count:1,components:\
                  {'minecraft:enchantments':{'minecraft:vanishing_curse':1}}}},\
                  drop_chances:{mainhand:2.0f}}";
    assert!(left(cursed, true, "").is_empty());
    let preserved = format!("{{{ARMED},drop_chances:{{mainhand:2.0f}}}}");
    assert!(left(&preserved, true, "gamerule mob_drops false").is_empty());
}

/// One kill in twelve leaves a piece as it comes, looting three makes it one in nine.
#[test]
fn by_default_it_falls_now_and_then_and_more_with_looting() {
    let count = |looting: &str| {
        let (mut game, player) = ready("midnight", "creative");
        run(&mut game, &format!("give @a minecraft:iron_axe{looting}"));
        let there = beside(&game, player, 0, 6);
        let kind = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
        for _ in 0..600 {
            let id = summon(&mut game, "zombie", there, &format!("{{{ARMED}}}"));
            game.hurt_mob(id, kind, 1000.0, Some(player));
        }
        let found = dropped(&game);
        let swords = found.iter().filter(|(item, _)| *item == Item::IRON_SWORD);
        swords.count()
    };
    // The 51 expected of 600, and 69 with looting three: wide bounds.
    let plain = count("");
    assert!((25..=85).contains(&plain), "{plain}");
    let looted = count("[enchantments={'minecraft:looting':30}]");
    assert!(looted > 150, "{looted}");
}

#[test]
fn what_stays_on_the_body_is_worth_experience() {
    let points = |chance: &str| {
        let (mut game, player) = ready("midnight", "creative");
        let there = beside(&game, player, 0, 6);
        let worn = "equipment:{mainhand:{id:'minecraft:stick',count:1},\
                    head:{id:'minecraft:iron_helmet',count:1}}";
        let data = format!("{{{worn},drop_chances:{{mainhand:{chance},head:{chance}}}}}");
        let id = summon(&mut game, "zombie", there, &data);
        let kind = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
        game.hurt_mob(id, kind, 1000.0, Some(player));
        let orbs = game.orbs();
        orbs.iter().map(|orb| orb.value * orb.count).sum::<i32>()
    };
    // Five for a zombie, and one to three for each of two pieces which stay.
    assert!((7..=11).contains(&points("0.0f")));
    // What is kept for good falls, and counts for nothing.
    assert_eq!(points("2.0f"), 5);
}

/// What a player's blows of `kind` summoned with `data` leave in experience.
fn worth(kind: &str, data: &str, set_up: &str) -> i32 {
    let (mut game, player) = ready("midnight", "creative");
    if !set_up.is_empty() {
        run(&mut game, set_up);
    }
    let there = beside(&game, player, 0, 6);
    let id = summon(&mut game, kind, there, data);
    let blow = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
    game.hurt_mob(id, blow, 1000.0, Some(player));
    let orbs = game.orbs();
    orbs.iter().map(|orb| orb.value * orb.count).sum()
}

const TWO_PIECES: &str = "equipment:{mainhand:{id:'minecraft:stick',count:1},\
    head:{id:'minecraft:golden_helmet',count:1}},drop_chances:{mainhand:0.5f,head:0.0f}";

#[test]
fn a_piglin_is_worth_no_more_for_what_it_wears() {
    let data = format!("{{{TWO_PIECES}}}");
    // What falls of it no longer counts: nothing is left to chance.
    assert_eq!(worth("piglin", &data, ""), 5);
}

#[test]
fn a_baby_zombie_is_raised_before_what_it_wears_is_added() {
    let data = "{IsBaby:1b,equipment:{mainhand:{id:'minecraft:stick',count:1},\
                head:{id:'minecraft:golden_helmet',count:1}},\
                drop_chances:{mainhand:0.0f,head:0.0f}}";
    for _ in 0..10 {
        // Twelve, then one to three for each of the two.
        let points = worth("zombie", data, "");
        assert!((14..=18).contains(&points), "{points}");
    }
}

#[test]
fn a_young_hoglin_gives_nothing_without_the_rule() {
    assert_eq!(worth("hoglin", "{Age:-1000}", ""), 3);
    assert_eq!(
        worth("hoglin", "{Age:-1000}", "gamerule mob_drops false"),
        0
    );
}

/// What has fallen is off the body, and what stays there for good counts for nothing: a
/// zombie is then worth its five.
#[test]
fn what_falls_and_what_is_kept_for_good_are_not_counted() {
    let fallen = "{equipment:{mainhand:{id:'minecraft:stick',count:1}},\
                  drop_chances:{mainhand:1.0f}}";
    assert_eq!(worth("zombie", fallen, ""), 5);
    // Kept for good and cursed: it stays on the body.
    let kept = "{equipment:{mainhand:{id:'minecraft:stick',count:1,components:\
                {'minecraft:enchantments':{'minecraft:vanishing_curse':1}}}},\
                drop_chances:{mainhand:2.0f}}";
    assert_eq!(worth("zombie", kept, ""), 5);
}
