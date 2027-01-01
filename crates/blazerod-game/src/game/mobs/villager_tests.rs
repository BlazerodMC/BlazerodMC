//! Villagers as players meet them.

use blazerod_data::{Item, SoundEvent, VillagerProfession};
use blazerod_nbt::Tag;
use blazerod_protocol::play::entity::EntityValue;

use super::tests::{facing, ready, received, run};
use crate::game::{Game, Input};
use crate::inventory::{Slot, Stack};
use crate::mob::Mob;

/// A game with a villager in front of the player, which stands still.
fn villager(data: &str) -> (Game, i32, i32) {
    let (mut game, player) = ready();
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..20 {
        game.tick();
    }
    let [x, y, z] = game.players[&player].player.position;
    let line = format!("summon villager {x} {y} {} {data}", z + 2.0);
    run(&mut game, line.trim_end());
    let id = game.mobs().iter().next().unwrap().id;
    game.tick();
    game.take_out(player);
    (game, player, id)
}

fn mob(game: &Game, id: i32) -> &Mob {
    game.mobs().get(id).unwrap()
}

fn said(sent: &str, sound: SoundEvent) -> bool {
    sent.contains(&format!("Registered({})", i32::from(sound.id())))
}

fn click(game: &mut Game, player: i32, id: i32, offhand: bool) -> String {
    game.input(
        player,
        Input::Interact {
            target: id,
            offhand,
            location: [0.0; 3],
        },
    )
    .unwrap();
    game.tick();
    received(game, player).join("\n")
}

#[test]
fn a_jobless_one_shakes_its_head_at_the_main_hand_for_two_seconds() {
    let (mut game, player, id) = villager("{NoAI:1b}");
    let sent = click(&mut game, player, id, true);
    assert_eq!(mob(&game, id).unhappy, 0);
    assert!(!said(&sent, SoundEvent::ENTITY_VILLAGER_NO), "{sent}");
    let sent = click(&mut game, player, id, false);
    assert!(said(&sent, SoundEvent::ENTITY_VILLAGER_NO), "{sent}");
    assert!(sent.contains("(18, Int(39))"), "{sent}");
    // Its client has not swung: a grown one only takes the click.
    assert!(!sent.contains("SwingAnimation"), "{sent}");
    for _ in 0..39 {
        game.tick();
    }
    assert_eq!(mob(&game, id).unhappy, 0);
}

#[test]
fn a_full_hand_is_refused_the_same() {
    let (mut game, player, id) = villager("{NoAI:1b}");
    let playing = game.players.get_mut(&player).unwrap();
    let slot = playing.hand_slot(false);
    playing.player.inventory_mut().slots[slot] = Slot::Stack(Stack::plain(Item::WHEAT, 2));
    let sent = click(&mut game, player, id, false);
    assert!(said(&sent, SoundEvent::ENTITY_VILLAGER_NO), "{sent}");
}

#[test]
fn one_with_a_job_keeps_still_and_a_young_one_says_no() {
    let farmer = "{NoAI:1b,VillagerData:{profession:\"minecraft:farmer\"}}";
    let (mut game, player, id) = villager(farmer);
    let sent = click(&mut game, player, id, false);
    assert_eq!(mob(&game, id).unhappy, 0);
    assert!(!said(&sent, SoundEvent::ENTITY_VILLAGER_NO), "{sent}");

    let (mut game, player, id) = villager("{NoAI:1b,Age:-24000}");
    let sent = click(&mut game, player, id, true);
    assert!(said(&sent, SoundEvent::ENTITY_VILLAGER_NO), "{sent}");
    assert!(mob(&game, id).unhappy > 0);
}

/// The `Offers` of the villager, and how many trades they hold.
fn offers(game: &Game, id: i32) -> Option<(Tag, usize)> {
    let offers = mob(game, id).tag("Offers")?;
    let Tag::Compound(held) = offers else {
        panic!("{offers:?}");
    };
    let count = match held.get("Recipes") {
        Some(Tag::List(all)) => all.len(),
        _ => 0,
    };
    Some((offers.clone(), count))
}

/// Either hand makes the two offers of its level, which the next click leaves as they are.
#[test]
fn the_first_click_on_one_with_a_job_draws_its_offers_once() {
    for offhand in [false, true] {
        let data = "{NoAI:1b,VillagerData:{profession:\"minecraft:farmer\",level:2}}";
        let (mut game, player, id) = villager(data);
        assert_eq!(offers(&game, id), None);
        click(&mut game, player, id, offhand);
        let (first, count) = offers(&game, id).expect("offers");
        assert_eq!(count, 2);
        click(&mut game, player, id, !offhand);
        assert_eq!(offers(&game, id).expect("offers").0, first);
    }
}

#[test]
fn a_nitwit_and_one_whose_offers_are_empty_say_no() {
    let nitwit = "{NoAI:1b,VillagerData:{profession:\"minecraft:nitwit\"}}";
    let (mut game, player, id) = villager(nitwit);
    let sent = click(&mut game, player, id, false);
    assert!(said(&sent, SoundEvent::ENTITY_VILLAGER_NO), "{sent}");
    assert_eq!(offers(&game, id), None);

    let sold_out = "{NoAI:1b,VillagerData:{profession:\"minecraft:farmer\"},Offers:{}}";
    let (mut game, player, id) = villager(sold_out);
    let sent = click(&mut game, player, id, false);
    assert!(said(&sent, SoundEvent::ENTITY_VILLAGER_NO), "{sent}");
    assert_eq!(offers(&game, id).expect("kept").1, 0);
}

#[test]
fn a_cow_is_not_refused() {
    let (mut game, player, cow) = facing("{NoAI:1b}");
    click(&mut game, player, cow, false);
    assert_eq!(mob(&game, cow).unhappy, 0);
}

/// Those who see it are told its type, job and level, and that they have been settled.
#[test]
fn its_looks_are_told() {
    let none = i32::from(
        VillagerProfession::from_name("minecraft:none")
            .unwrap()
            .id(),
    );
    let settled = (20, EntityValue::Boolean(true));
    // Summoned without data, it is made as one born there.
    let (game, _, id) = villager("");
    assert!(super::data(mob(&game, id)).contains(&settled));
    // With data but none of its own, nothing is told but what is defined.
    let (game, _, id) = villager("{NoAI:1b}");
    let told = super::data(mob(&game, id));
    assert!(
        told.iter().all(|one| one.0 != 19 && one.0 != 20),
        "{told:?}"
    );
    let (game, _, id) = villager("{NoAI:1b,VillagerData:{level:4}}");
    let told = super::data(mob(&game, id));
    let fourth = EntityValue::VillagerData {
        kind: Mob::UNSETTLED[0],
        profession: none,
        level: 4,
    };
    assert!(told.contains(&(19, fourth)), "{told:?}");
    assert!(told.contains(&settled), "{told:?}");
}

#[test]
fn an_egg_makes_one_of_where_it_is() {
    let (mut game, player) = ready();
    game.input(player, Input::Loaded).unwrap();
    let egg = Item::from_name("minecraft:villager_spawn_egg").unwrap();
    let [x, y, z] = game.players[&player]
        .player
        .position
        .map(|c| c.floor() as i32);
    let stack = Stack::plain(egg, 1);
    assert!(game.spawn_from_egg(&stack, [x + 2, y - 1, z], None));
    let mob = game.mobs().iter().next().unwrap();
    assert_eq!(mob.species.kind.name(), "minecraft:villager");
    assert!(mob.tag("VillagerDataFinalized").is_some());
    assert_eq!(mob.tag("CanPickUpLoot"), Some(&Tag::Byte(1)));
}

#[test]
fn an_egg_on_one_makes_a_young_villager_with_its_data() {
    let (mut game, player, id) =
        villager(r#"{NoAI:1b,VillagerData:{type:"desert",profession:"farmer",level:2}}"#);
    let egg = Item::from_name("minecraft:villager_spawn_egg").unwrap();
    let playing = game.players.get_mut(&player).unwrap();
    let slot = playing.hand_slot(false);
    playing.player.inventory_mut().slots[slot] = Slot::Stack(Stack::plain(egg, 2));
    click(&mut game, player, id, false);
    let young = game.mobs().iter().find(|one| one.id != id).unwrap();
    assert!(young.baby());
    let data = young.villager_data();
    let kinds = [mob(&game, id).villager_data()[0], Mob::UNSETTLED[0]];
    assert!(kinds.contains(&data[0]), "{data:?}");
    assert_eq!(data[1..], [Mob::UNSETTLED[1], 1]);
    let kept = young.save();
    assert!(kept.get("VillagerData").is_some());
    assert_eq!(kept.get("VillagerDataFinalized"), Some(&Tag::Byte(1)));
    assert_eq!(kept.get("CanPickUpLoot"), Some(&Tag::Byte(1)));
    // One summoned reads what the command says, which is nothing.
    assert_eq!(
        mob(&game, id).save().get("CanPickUpLoot"),
        Some(&Tag::Byte(0))
    );
}

/// The test world is of one biome, whose villagers are not those of the plains.
#[test]
fn a_new_one_takes_the_look_of_its_biome() {
    let (game, _, id) = villager("");
    let [kind, ..] = mob(&game, id).villager_data();
    let biome = game.biome_at(mob(&game, id).position.map(|c| c.floor() as i32));
    let mut there = mob(&game, id).clone();
    there.born_in(biome);
    assert_eq!(kind, there.villager_data()[0]);
    assert_ne!(kind, Mob::UNSETTLED[0]);
}
