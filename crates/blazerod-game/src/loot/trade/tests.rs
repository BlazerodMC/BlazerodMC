use blazerod_data::VillagerProfession;
use blazerod_nbt::snbt;
use blazerod_worldgen::random::XoroshiroRandom;

use super::*;
use crate::loot::RandomSequences;

const PLAINS: &str = "minecraft:plains";
/// What vanilla draws for each level of each profession, from four seeds: the program is
/// `xtask/java/TradeOffers.java`.
const VECTORS: &str = include_str!("vectors.txt");

/// The offers of a set from each of a few hundred seeds.
fn drawn(profession: &str, level: i32, variant: &str) -> impl Iterator<Item = Vec<Offer>> {
    let set = trade_set(profession, level).expect("a set");
    (0..400).map(move |seed| set.offers(variant, &mut XoroshiroRandom::new(seed)))
}

fn component<'a>(offer: &'a Offer, name: &str) -> Option<&'a Tag> {
    offer.sell.component(name)
}

/// Thirteen professions have trades, of five levels each, all read.
#[test]
fn every_set_of_every_profession_is_read() {
    let jobs = &VillagerProfession::REGISTRY.entries;
    let sets = jobs
        .iter()
        .flat_map(|job| (1..=5).filter_map(|level| trade_set(job, level)));
    assert_eq!(sets.count(), 65);
    assert_eq!(SETS.len(), 65);
    assert!(SETS.values().all(|set| !set.trades.is_empty()));
    for none in ["minecraft:none", "minecraft:nitwit"] {
        assert!(trade_set(none, 1).is_none(), "{none}");
    }
    assert!(trade_set("minecraft:farmer", 6).is_none());
    let farmer = trade_set("minecraft:farmer", 1).unwrap();
    assert_eq!(farmer.sequence, "minecraft:trade_set/farmer/level_1");
}

#[test]
fn a_level_gives_two_trades_which_differ() {
    let mut seen = std::collections::BTreeSet::new();
    for offers in drawn("minecraft:farmer", 1, PLAINS) {
        assert_eq!(offers.len(), 2);
        let both: Vec<String> = offers
            .iter()
            .map(|one| format!("{:?}", one.save()))
            .collect();
        assert_ne!(both[0], both[1]);
        seen.extend(both);
    }
    assert_eq!(seen.len(), 5);
}

/// What has its default is left out, as the codec of vanilla does.
#[test]
fn an_offer_is_saved_as_vanilla_saves_it() {
    let paid = |item, count| Cost {
        item,
        count,
        components: None,
    };
    let mut offer = Offer {
        buy: paid(Item::EMERALD, 3),
        buy_b: None,
        sell: Stack::plain(Item::BREAD, 6),
        max_uses: 4,
        xp: 1,
        price_multiplier: 0.0,
    };
    let keys = |offer: &Offer| match offer.save() {
        Tag::Compound(saved) => saved.iter().map(|one| one.0.to_string_lossy()).collect(),
        _ => Vec::new(),
    };
    assert_eq!(keys(&offer), ["buy", "sell"]);
    offer.buy_b = Some(paid(Item::BOOK, 1));
    (offer.max_uses, offer.xp, offer.price_multiplier) = (16, 2, 0.05);
    let all = ["buy", "buyB", "sell", "maxUses", "priceMultiplier", "xp"];
    assert_eq!(keys(&offer), all);
}

#[test]
fn a_price_never_exceeds_a_stack_and_is_at_least_one() {
    let cost = |item, count| Cost {
        item,
        count,
        components: None,
    };
    let count = |cost: Cost, more| cost.priced(more).map(|cost| cost.count);
    assert_eq!(count(cost(Item::EMERALD, 60), 30), Some(64));
    assert_eq!(count(cost(Item::EMERALD, 0), 1), Some(1));
    assert_eq!(count(cost(Item::EMERALD, 0), 0), None);
    assert_eq!(count(cost(Item::POTION, 3), 0), Some(1));
}

/// A librarian's book costs more the higher its enchantment, twice that for a treasure, and a
/// book besides.
#[test]
fn an_enchanted_book_is_priced_by_its_enchantment() {
    let (mut treasures, mut others) = (0, 0);
    for offer in drawn("minecraft:librarian", 1, PLAINS).flatten() {
        if offer.sell.kind.item != Item::ENCHANTED_BOOK {
            continue;
        }
        let Some(Tag::Compound(held)) = component(&offer, "stored_enchantments") else {
            panic!("no enchantment");
        };
        let (name, level) = held.iter().next().expect("one");
        let level = level.as_int().expect("a level");
        let name = name.to_string_lossy();
        let treasure = [
            "minecraft:mending",
            "minecraft:frost_walker",
            "minecraft:binding_curse",
            "minecraft:vanishing_curse",
            "minecraft:swift_sneak",
            "minecraft:soul_speed",
            "minecraft:wind_burst",
        ];
        let times = if treasure.contains(&&*name) { 2 } else { 1 };
        let least = ((2 + 3 * level) * times).min(64);
        let most = ((6 + 13 * level) * times).min(64);
        assert!((least..=most).contains(&offer.buy.count), "{name} {level}");
        assert_eq!(offer.buy_b.as_ref().map(|b| b.item), Some(Item::BOOK));
        *(if times == 2 {
            &mut treasures
        } else {
            &mut others
        }) += 1;
    }
    assert!(treasures > 0 && others > 0, "{treasures} {others}");
}

#[test]
fn enchanted_gear_costs_its_level_more() {
    let mut boots = 0;
    for offer in drawn("minecraft:armorer", 4, PLAINS).flatten() {
        if offer.sell.kind.item == Item::DIAMOND_BOOTS {
            assert!(component(&offer, "enchantments").is_some());
            assert!((13..=27).contains(&offer.buy.count), "{}", offer.buy.count);
            boots += 1;
        }
    }
    assert!(boots > 0);
}

#[test]
fn leather_comes_dyed_arrows_tipped_and_stew_with_an_effect() {
    let has = |profession, level, item, name| {
        let mut found = 0;
        for offer in drawn(profession, level, PLAINS).flatten() {
            if offer.sell.kind.item == item {
                assert!(component(&offer, name).is_some(), "{name}");
                found += 1;
            }
        }
        assert!(found > 0, "{name}");
    };
    let worker = "minecraft:leatherworker";
    has(worker, 1, Item::LEATHER_CHESTPLATE, "dyed_color");
    has(
        "minecraft:fletcher",
        5,
        Item::TIPPED_ARROW,
        "potion_contents",
    );
    has(
        "minecraft:farmer",
        4,
        Item::SUSPICIOUS_STEW,
        "suspicious_stew_effects",
    );
}

/// A master fisherman buys the boat of his own land, and no other.
#[test]
fn what_is_of_another_variant_is_not_offered() {
    for offers in drawn("minecraft:fisherman", 5, "minecraft:swamp") {
        assert_eq!(offers.len(), 2);
        let boats = offers.iter().map(|one| one.buy.item);
        let mut others = boats.filter(|&item| item != Item::PUFFERFISH);
        assert!(others.all(|item| item == Item::DARK_OAK_BOAT));
    }
}

/// Explorer maps search for nothing yet: their trade is left out, and another taken.
#[test]
fn a_cartographer_offers_no_explorer_map() {
    for level in 1..=5 {
        for offer in drawn("minecraft:cartographer", level, "minecraft:desert").flatten() {
            let item = offer.sell.kind.item;
            assert!(
                !item.name().ends_with("_map") || item == Item::MAP,
                "{item:?}"
            );
        }
    }
}

/// Every offer of vanilla, from the same seed: which trades, in which order, their prices,
/// what is sold with its components, how often, and for how much experience.
#[test]
fn the_offers_of_a_seed_are_those_of_vanilla() {
    let mut sets = std::collections::BTreeSet::new();
    for line in VECTORS.lines() {
        let mut parts = line.splitn(5, ' ');
        let [job, level, variant, seed, saved] =
            std::array::from_fn(|_| parts.next().expect("five parts"));
        let level: i32 = level.parse().unwrap();
        let set = trade_set(job, level).expect("a set");
        let mut sequences = RandomSequences::default();
        let random = sequences.get(&set.sequence, seed.parse().unwrap());
        let drawn = set.offers(&format!("minecraft:{variant}"), random);
        let mut ours = Compound::new();
        if !drawn.is_empty() {
            let drawn = drawn.iter().map(Offer::save).collect();
            ours.insert("Recipes", Tag::List(drawn));
        }
        let text: Vec<u16> = saved.encode_utf16().collect();
        let (vanilla, _) = snbt::parse_argument(&text, 0).expect("SNBT");
        assert_eq!(
            Tag::Compound(ours),
            vanilla,
            "{job} {level} {variant} {seed}"
        );
        sets.insert((job, level));
    }
    assert_eq!(sets.len(), 65);
}

/// Without maps, three levels of a cartographer have one trade to give where vanilla has two.
#[test]
fn a_cartographer_without_maps_has_levels_of_one_offer() {
    for (level, count) in [(1, 2), (2, 1), (3, 1), (4, 2), (5, 1)] {
        for offers in drawn("minecraft:cartographer", level, PLAINS).take(20) {
            assert_eq!(offers.len(), count, "level {level}");
        }
    }
}
