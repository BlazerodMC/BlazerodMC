//! What trades do for a villager: experience, orbs, levels and the offers they bring.

use blazerod_data::MobEffect;
use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::MerchantOffers;

use super::trading_tests::{RESULT, open, shift, shop};
use crate::effect::Instance;
use crate::game::movement::tests::packets;
use crate::game::{Game, Input};
use crate::mob::Mob;
use crate::mob::gossip::Kind;

/// A farmer whose one trade takes a wheat and gives `xp` to the villager.
fn farmer(level: i32, xp: i32, gives: i32, more: &str) -> String {
    format!(
        "{{NoAI:1b,Xp:{xp},VillagerData:{{profession:\"minecraft:farmer\",level:{level}}},\
         Offers:{{Recipes:[{{buy:{{id:\"minecraft:wheat\",count:1}},\
         sell:{{id:\"minecraft:emerald\"}},maxUses:100,xp:{gives}{more}}}]}}}}"
    )
}

/// The villager's level, experience and number of offers.
fn career(game: &Game, villager: i32) -> (i32, i32, usize) {
    let mob = game.mobs().get(villager).unwrap();
    let xp = mob.tag("Xp").and_then(Tag::as_int).unwrap_or(0);
    let Some(Tag::Compound(offers)) = mob.tag("Offers") else {
        panic!("no offers");
    };
    let Some(Tag::List(recipes)) = offers.get("Recipes") else {
        panic!("no recipes");
    };
    (mob.villager_data()[2], xp, recipes.len())
}

fn regenerates(game: &Game, villager: i32) -> Option<i32> {
    let mob = game.entities.store.get::<Mob>(villager).unwrap();
    let effect = mob.effects.get(MobEffect::REGENERATION);
    effect.map(|effect| effect.duration)
}

/// The values of the orbs which lie around.
fn orbs(game: &Game) -> Vec<i32> {
    game.orbs().iter().map(|orb| orb.value).collect()
}

/// Buys once with `wheat` wheat in hand, and what the client is told of the offers.
fn buy(data: &str, wheat: i32) -> (Game, i32, i32, Vec<MerchantOffers>) {
    let (mut game, player, villager) = shop(data, &[(9, "minecraft:wheat", wheat)]);
    open(&mut game, player, villager);
    game.input(player, Input::SelectTrade(0)).unwrap();
    packets(&mut game, player);
    shift(&mut game, player, RESULT);
    let sent = packets(&mut game, player)
        .into_iter()
        .filter_map(|p| match p {
            Clientbound::MerchantOffers(sent) => Some(sent),
            _ => None,
        });
    let sent = sent.collect();
    (game, player, villager, sent)
}

/// Experience up to the next level changes nothing but the number.
#[test]
fn a_trade_gives_experience_and_an_orb() {
    let (game, _, villager, sent) = buy(&farmer(1, 4, 5, ""), 1);
    assert_eq!(career(&game, villager), (1, 9, 1));
    let [told] = &sent[..] else {
        panic!("told once: {sent:?}");
    };
    assert_eq!((told.level.0, told.xp.0, told.offers.0.len()), (1, 9, 1));
    assert_eq!(regenerates(&game, villager), None);
    let [orb] = orbs(&game)[..] else {
        panic!("one orb: {:?}", orbs(&game));
    };
    assert!((3..=6).contains(&orb), "{orb}");
    let at = game.mobs().get(villager).unwrap().position;
    let fell = game.orbs().iter().next().unwrap().position;
    assert_eq!(fell, [at[0], at[1] + 0.5, at[2]]);
}

/// At ten the villager rises to the second level: its offers join the old ones, the window is
/// told, it heals, and the orb is five greater.
#[test]
fn ten_experience_bring_the_second_level_and_its_offers() {
    let (game, _, villager, sent) = buy(&farmer(1, 5, 5, ""), 1);
    assert_eq!(career(&game, villager), (2, 10, 3));
    assert_eq!(regenerates(&game, villager), Some(200));
    let [told] = &sent[..] else {
        panic!("told once: {sent:?}");
    };
    assert_eq!((told.level.0, told.xp.0, told.offers.0.len()), (2, 10, 3));
    assert_eq!(told.offers.0[0].uses, 1);
    let [orb] = orbs(&game)[..] else {
        panic!("one orb");
    };
    assert!((8..=11).contains(&orb), "{orb}");
}

/// Each level at its own threshold, one level a trade, and nothing past the fifth.
#[test]
fn the_levels_are_at_10_70_150_and_250() {
    for (level, xp, after) in [
        (2, 69, 3),
        (2, 68, 2),
        (3, 149, 4),
        (3, 148, 3),
        (4, 249, 5),
        (4, 248, 4),
        (5, 249, 5),
        (1, 1000, 2),
        (6, 1000, 6),
    ] {
        let (game, _, villager, _) = buy(&farmer(level, xp, 1, ""), 1);
        let got = career(&game, villager);
        assert_eq!((got.0, got.1), (after, xp + 1), "{level} {xp}");
    }
}

/// Each trade of a shift click counts by itself; `rewardExp` off drops no orb.
#[test]
fn every_trade_of_a_click_counts() {
    let (game, _, villager, sent) = buy(&farmer(1, 0, 40, ""), 3);
    assert_eq!(career(&game, villager).0, 3);
    assert_eq!(career(&game, villager).1, 120);
    assert_eq!(sent.len(), 1);
    assert_eq!(orbs(&game).len(), 3);

    let (game, _, villager, _) = buy(&farmer(1, 0, 40, ",rewardExp:0b"), 2);
    assert_eq!(career(&game, villager).1, 80);
    assert!(orbs(&game).is_empty());
}

/// The orb is of three to six points, one a trade.
#[test]
fn forty_trades_drop_orbs_of_three_to_six() {
    let (game, _, _, _) = buy(&farmer(5, 0, 1, ""), 40);
    let mut orbs = orbs(&game);
    assert_eq!(orbs.len(), 40);
    orbs.sort_unstable();
    orbs.dedup();
    assert_eq!(orbs, [3, 4, 5, 6]);
}

const ONE: &str = "{NoAI:1b,VillagerData:{profession:\"minecraft:farmer\"},Offers:{Recipes:[\
    {buy:{id:\"minecraft:wheat\",count:20},sell:{id:\"minecraft:emerald\"},maxUses:100,\
    priceMultiplier:0.2f,specialPrice:9}]}}";

/// The special price which the window is told on opening.
fn special(game: &mut Game, player: i32, villager: i32) -> i32 {
    packets(game, player);
    open(game, player, villager);
    let sent = packets(game, player).into_iter().find_map(|p| match p {
        Clientbound::MerchantOffers(sent) => Some(sent.offers.0[0].special_price),
        _ => None,
    });
    game.input(player, Input::CloseContainer).unwrap();
    sent.expect("offers")
}

/// `-floor(reputation × multiplier)`, and for a hero at least one less, 30 % and 6.25 % more a
/// level of the price.
#[test]
fn a_name_and_a_hero_change_the_price() {
    let (mut game, player, villager) = shop(ONE, &[]);
    assert_eq!(special(&mut game, player, villager), 0);
    let uuid = game.players[&player].uuid;
    let mob = game.entities.store.get_mut::<Mob>(villager).unwrap();
    mob.remember(uuid, Kind::TRADING, 14);
    assert_eq!(special(&mut game, player, villager), -2);
    let mob = game.entities.store.get_mut::<Mob>(villager).unwrap();
    mob.remember(uuid, Kind::MINOR_NEGATIVE, 25);
    // -11 × 0.2 is -2.2, whose floor is -3.
    assert_eq!(special(&mut game, player, villager), 3);

    let (mut game, player, villager) = shop(ONE, &[]);
    for (amplifier, less) in [(0, -6), (4, -11)] {
        let playing = game.players.get_mut(&player).unwrap();
        let effects = &mut playing.player.effects;
        effects.add(
            MobEffect::HERO_OF_THE_VILLAGE,
            Instance::new(200, amplifier),
        );
        assert_eq!(special(&mut game, player, villager), less, "{amplifier}");
    }
}

/// A trade is worth two to the name, once a click; a blow costs 25 and an open window shows
/// the new price.
#[test]
fn trading_and_striking_make_a_name() {
    let (mut game, player, villager) = shop(ONE, &[(9, "minecraft:wheat", 40)]);
    open(&mut game, player, villager);
    game.input(player, Input::SelectTrade(0)).unwrap();
    shift(&mut game, player, RESULT);
    let uuid = game.players[&player].uuid;
    assert_eq!(game.mobs().get(villager).unwrap().reputation(uuid), 2);

    packets(&mut game, player);
    let kind = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
    assert!(game.hurt_mob(villager, kind, 1.0, Some(player)));
    assert_eq!(game.mobs().get(villager).unwrap().reputation(uuid), -23);
    let sent = packets(&mut game, player)
        .into_iter()
        .find_map(|p| match p {
            Clientbound::MerchantOffers(sent) => Some(sent.offers.0[0].special_price),
            _ => None,
        });
    assert_eq!(sent, Some(5));
}

/// The tick of the villager fades what it remembers, once for each day of the game time which
/// it sees pass: after days away, once.
#[test]
fn gossip_fades_with_the_ticks_of_the_villager() {
    let (mut game, player, villager) = shop(ONE, &[]);
    let uuid = game.players[&player].uuid;
    let mob = game.entities.store.get_mut::<Mob>(villager).unwrap();
    mob.remember(uuid, Kind::TRADING, 10);
    let Some(&Tag::Long(since)) = mob.tag("LastGossipDecay") else {
        panic!("no tick has counted yet");
    };
    let named = |game: &Game| game.mobs().get(villager).unwrap().reputation(uuid);
    game.time = since + 24_000 - 10;
    game.tick();
    assert_eq!(named(&game), 10);
    for _ in 0..20 {
        game.tick();
    }
    assert_eq!(named(&game), 8);
    game.time += 5 * 24_000;
    game.tick();
    game.tick();
    assert_eq!(named(&game), 6);
}
