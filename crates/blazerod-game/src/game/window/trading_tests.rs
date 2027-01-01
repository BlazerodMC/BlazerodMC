//! Trading with a villager: the window and its packets, what a trade takes and counts, what
//! closes the window, and that nothing is made or lost in it.

use std::collections::BTreeMap;

use blazerod_data::{Block, DataComponentType, Item, SoundEvent, properties};
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::ContainerInput;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::{RandomSource, XoroshiroRandom};

use super::tests::{inventory, told};
use crate::collision::BlockView;
use crate::game::mobs::tests::{ready, run};
use crate::game::movement::tests::{FLOOR, packets};
use crate::game::sleeping::tests::{bedroom, click as click_bed};
use crate::game::tests::join;
use crate::game::{Game, Input};
use crate::inventory::{Slot, Stack};
use crate::mob::Mob;

/// A farmer of level 2 with three trades: wheat for an emerald, an emerald and a book for
/// bread, and one which is sold out.
const FARMER: &str = "{NoAI:1b,VillagerData:{profession:\"minecraft:farmer\",level:2},Offers:{\
    Recipes:[\
    {buy:{id:\"minecraft:wheat\",count:20},sell:{id:\"minecraft:emerald\"},maxUses:1000},\
    {buy:{id:\"minecraft:emerald\",count:1},buyB:{id:\"minecraft:book\",count:1},\
    sell:{id:\"minecraft:bread\",count:6},uses:1,maxUses:1000},\
    {buy:{id:\"minecraft:stick\",count:2},sell:{id:\"minecraft:apple\"},uses:4,maxUses:4}]}}";

/// Menu slots.
pub(super) const RESULT: i16 = 2;
const STORAGE: i16 = 3;

/// A player with these stacks, in front of a villager.
pub(super) fn shop(data: &str, stacks: &[(i8, &str, i32)]) -> (Game, i32, i32) {
    let (mut game, player) = ready();
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..20 {
        game.tick();
    }
    let playing = game.players.get_mut(&player).unwrap();
    playing.player.game_mode = GameType::Survival;
    *playing.player.inventory_mut() = inventory(stacks);
    let [x, y, z] = playing.player.position;
    run(
        &mut game,
        &format!("summon villager {x} {y} {} {data}", z + 2.0),
    );
    let villager = game.mobs().iter().next().unwrap().id;
    game.tick();
    game.take_out(player);
    (game, player, villager)
}

pub(super) fn open(game: &mut Game, player: i32, villager: i32) {
    let input = Input::Interact {
        target: villager,
        offhand: false,
        location: [0.0; 3],
    };
    game.input(player, input).unwrap();
}

fn click(game: &mut Game, player: i32, slot: i16, button: i8, input: ContainerInput) {
    let container = game.players[&player].window_id();
    let input = Input::Click {
        container,
        slot,
        button,
        input,
        seen: Default::default(),
    };
    game.input(player, input).unwrap();
}

fn left(game: &mut Game, player: i32, slot: i16) {
    click(game, player, slot, 0, ContainerInput::Pickup);
}

pub(super) fn shift(game: &mut Game, player: i32, slot: i16) {
    click(game, player, slot, 0, ContainerInput::QuickMove);
}

fn pick(game: &mut Game, player: i32, trade: i32) {
    game.input(player, Input::SelectTrade(trade)).unwrap();
}

/// The menu slot `slot` of the open window.
fn shown(game: &Game, player: i32, slot: i16) -> Option<(&'static str, i32)> {
    let item = &game.players[&player].player.inventory().menu()[slot as usize];
    (item.count > 0).then(|| (item.item.name(), item.count))
}

/// The `uses` of each entry of the villager's `Recipes`.
fn uses(game: &Game, villager: i32) -> Vec<i32> {
    let mob = game.mobs().get(villager).unwrap();
    // One which has lost its job counts none.
    let Some(Tag::Compound(offers)) = mob.tag("Offers") else {
        return Vec::new();
    };
    let Some(Tag::List(recipes)) = offers.get("Recipes") else {
        panic!("no recipes");
    };
    let used = |one: &Tag| match one {
        Tag::Compound(one) => one.get("uses").and_then(Tag::as_int).unwrap_or(0),
        _ => 0,
    };
    recipes.iter().map(used).collect()
}

/// How many of `item` the player holds, the cursor and the window included, and what lies on
/// the ground.
fn count(game: &Game, player: i32, item: Item) -> i32 {
    let inventory = game.players[&player].player.inventory();
    let cells = (0..41).chain(79..81);
    let held: i32 = cells
        .filter_map(|slot| match &inventory.slots[slot] {
            Slot::Stack(stack) if stack.kind.item == item => Some(stack.count),
            _ => None,
        })
        .sum();
    let carried = inventory.cursor.as_ref();
    let carried = carried.filter(|stack| stack.kind.item == item);
    let ground = game
        .items()
        .iter()
        .filter(|one| one.stack.kind.item == item);
    let ground: i32 = ground.map(|one| one.stack.count).sum();
    held + carried.map_or(0, |stack| stack.count) + ground
}

/// The window, then the offers as the villager holds them.
#[test]
fn a_click_opens_the_window_and_sends_the_offers() {
    let (mut game, player, villager) = shop(FARMER, &[]);
    packets(&mut game, player);
    open(&mut game, player, villager);
    let all = packets(&mut game, player);
    let opened = all.iter().position(|p| match p {
        Clientbound::OpenScreen(open) => {
            let title = String::from_utf8_lossy(open.title.0);
            assert!(
                title.contains("entity.minecraft.villager.farmer"),
                "{title}"
            );
            open.menu.0 == 20 && open.container_id.0 == 1
        }
        _ => false,
    });
    let offered = all
        .iter()
        .position(|p| matches!(p, Clientbound::MerchantOffers(_)));
    assert!(opened.expect("opened") < offered.expect("offered"));
    let Clientbound::MerchantOffers(sent) = &all[offered.unwrap()] else {
        unreachable!();
    };
    assert_eq!((sent.container_id.0, sent.level.0, sent.xp.0), (1, 2, 0));
    assert!(sent.show_progress && sent.can_restock);
    let [wheat, bread, apple] = &sent.offers.0[..] else {
        panic!("{sent:?}");
    };
    let id = |item: Item| i32::from(item.id());
    assert_eq!((wheat.buy.item.0, wheat.buy.count.0), (id(Item::WHEAT), 20));
    assert!(wheat.buy_b.is_none() && !wheat.out_of_stock);
    assert_eq!((wheat.uses, wheat.max_uses, wheat.xp), (0, 1000, 1));
    let second = bread.buy_b.as_ref().expect("a second price");
    assert_eq!((second.item.0, second.count.0), (id(Item::BOOK), 1));
    assert_eq!((bread.sell.item, bread.sell.count), (Item::BREAD, 6));
    assert_eq!(bread.uses, 1);
    assert!(apple.out_of_stock);
}

/// Wheat for emeralds by shift click: as often as the price is there, each time counted.
#[test]
fn a_shift_click_trades_while_the_price_is_paid() {
    let (mut game, player, villager) = shop(FARMER, &[(9, "minecraft:wheat", 64)]);
    open(&mut game, player, villager);
    left(&mut game, player, STORAGE);
    left(&mut game, player, 0);
    assert_eq!(shown(&game, player, RESULT), Some(("minecraft:emerald", 1)));
    packets(&mut game, player);
    shift(&mut game, player, RESULT);
    assert_eq!(shown(&game, player, 0), Some(("minecraft:wheat", 4)));
    assert_eq!(shown(&game, player, RESULT), None);
    let pleased = packets(&mut game, player).into_iter().filter(
        |p| matches!(p, Clientbound::EntityEvent(e) if e.entity_id == villager && e.event == 14),
    );
    // Once for the click, whatever it has bought.
    assert_eq!(pleased.count(), 1);
    // A result fills from the end of the hotbar.
    assert_eq!(shown(&game, player, 38), Some(("minecraft:emerald", 3)));
    assert_eq!(uses(&game, villager), [3, 1, 4]);
}

/// The two prices in either order; the one picked in the list alone; its price brought.
#[test]
fn a_picked_trade_brings_its_price_and_takes_it_in_either_order() {
    let stacks = [
        (9, "minecraft:emerald", 5),
        (10, "minecraft:book", 3),
        (11, "minecraft:wheat", 40),
        (12, "minecraft:wheat", 40),
    ];
    let (mut game, player, villager) = shop(FARMER, &stacks);
    open(&mut game, player, villager);
    pick(&mut game, player, 1);
    assert_eq!(shown(&game, player, 0), Some(("minecraft:emerald", 5)));
    assert_eq!(shown(&game, player, 1), Some(("minecraft:book", 3)));
    assert_eq!(shown(&game, player, RESULT), Some(("minecraft:bread", 6)));
    // Another pick sends these back and fills the slot with what is alike, up to a stack.
    pick(&mut game, player, 0);
    assert_eq!(shown(&game, player, 0), Some(("minecraft:wheat", 64)));
    assert_eq!(shown(&game, player, 1), None);
    assert_eq!(count(&game, player, Item::EMERALD), 5);
    assert_eq!(count(&game, player, Item::WHEAT), 80);
    // Sold out: the price comes, nothing is offered.
    pick(&mut game, player, 2);
    assert_eq!(shown(&game, player, RESULT), None);
    // The first of the list takes the book too.
    pick(&mut game, player, 1);
    left(&mut game, player, 0);
    left(&mut game, player, STORAGE + 20);
    left(&mut game, player, 1);
    left(&mut game, player, 0);
    left(&mut game, player, STORAGE + 20);
    left(&mut game, player, 1);
    assert_eq!(shown(&game, player, 0), Some(("minecraft:book", 3)));
    assert_eq!(shown(&game, player, 1), Some(("minecraft:emerald", 5)));
    assert_eq!(shown(&game, player, RESULT), Some(("minecraft:bread", 6)));
    left(&mut game, player, RESULT);
    assert_eq!(shown(&game, player, 0), Some(("minecraft:book", 2)));
    assert_eq!(shown(&game, player, 1), Some(("minecraft:emerald", 4)));
    assert_eq!(uses(&game, villager), [0, 2, 4]);
    // A pick past the list is for none: what is paid stays.
    pick(&mut game, player, 9);
    assert_eq!(shown(&game, player, 0), Some(("minecraft:book", 2)));
}

/// An entry which cannot be read is kept, and the uses go to the one traded.
#[test]
fn an_unreadable_entry_does_not_move_the_count_of_uses() {
    let data = "{NoAI:1b,VillagerData:{profession:\"minecraft:farmer\"},Offers:{Recipes:[\
        {sell:{id:\"minecraft:no_such_item\"}},\
        {buy:{id:\"minecraft:wheat\",count:1},sell:{id:\"minecraft:emerald\"}}]}}";
    let (mut game, player, villager) = shop(data, &[(9, "minecraft:wheat", 2)]);
    open(&mut game, player, villager);
    pick(&mut game, player, 0);
    shift(&mut game, player, RESULT);
    assert_eq!(uses(&game, villager), [0, 2]);
}

#[test]
fn a_villager_serves_one_at_a_time() {
    let (mut game, player, villager) = shop(FARMER, &[]);
    open(&mut game, player, villager);
    let other = join(&mut game, 2);
    game.input(other, Input::Loaded).unwrap();
    for _ in 0..20 {
        game.tick();
    }
    let at = game.players[&player].player.position;
    game.players.get_mut(&other).unwrap().player.position = at;
    open(&mut game, other, villager);
    assert_eq!(game.players[&other].window_id(), 0);
    game.input(player, Input::CloseContainer).unwrap();
    open(&mut game, other, villager);
    assert_ne!(game.players[&other].window_id(), 0);
}

/// Dead or out of reach: the window closes and the price comes back.
#[test]
fn the_window_closes_when_the_villager_dies_or_is_left() {
    for death in [false, true] {
        let (mut game, player, villager) = shop(FARMER, &[(9, "minecraft:wheat", 30)]);
        open(&mut game, player, villager);
        pick(&mut game, player, 0);
        if death {
            run(&mut game, "kill @e[type=villager]");
        } else {
            let mob = game.entities.store.get::<Mob>(villager).unwrap();
            let edge = mob.body.bounds();
            let far = edge.min[2];
            let playing = game.players.get_mut(&player).unwrap();
            // Its reach to use, 3 blocks in survival, and 4 more from the eyes.
            playing.player.position[2] = far - 6.9;
            game.tick();
            assert_ne!(game.players[&player].window_id(), 0);
            let playing = game.players.get_mut(&player).unwrap();
            playing.player.position[2] = far - 7.1;
        }
        packets(&mut game, player);
        // A click before the tick finds it gone already.
        shift(&mut game, player, RESULT);
        assert_eq!(game.players[&player].window_id(), 0, "{death}");
        assert_eq!(told(&mut game, player)[0], "close 1");
        assert_eq!(count(&game, player, Item::WHEAT), 30);
        assert_eq!(count(&game, player, Item::EMERALD), 0);

        // The tick closes it without a click.
        let (mut game, player, _) = shop(FARMER, &[(9, "minecraft:wheat", 30)]);
        let villager = game.mobs().iter().next().unwrap().id;
        open(&mut game, player, villager);
        run(&mut game, "kill @e[type=villager]");
        packets(&mut game, player);
        game.tick();
        assert_eq!(game.players[&player].window_id(), 0);
    }
}

/// `VILLAGER_YES` for a price which is right and `VILLAGER_NO` for another, once in 20 ticks.
#[test]
fn a_villager_speaks_of_the_price_at_most_once_in_twenty_ticks() {
    let (mut game, player, villager) = shop(FARMER, &[(9, "minecraft:wheat", 30)]);
    open(&mut game, player, villager);
    let quiet = |game: &mut Game, time| {
        let mob = game.entities.store.get_mut::<Mob>(villager).unwrap();
        mob.ambient_time = time;
        game.take_out(player);
    };
    let heard = |game: &mut Game| {
        let said = packets(game, player);
        let said = format!("{said:?}");
        [
            SoundEvent::ENTITY_VILLAGER_YES,
            SoundEvent::ENTITY_VILLAGER_NO,
        ]
        .map(|sound| said.contains(&format!("Registered({})", i32::from(sound.id()))))
    };
    quiet(&mut game, -59);
    pick(&mut game, player, 0);
    assert_eq!(heard(&mut game), [true, false]);
    assert_eq!(game.mobs().get(villager).unwrap().ambient_time, -80);
    quiet(&mut game, -60);
    left(&mut game, player, 0);
    assert_eq!(heard(&mut game), [false, false]);
    quiet(&mut game, 0);
    left(&mut game, player, STORAGE);
    left(&mut game, player, STORAGE);
    left(&mut game, player, 0);
    assert_eq!(heard(&mut game), [true, false]);
    // Nothing is said of a price taken out, and no to one which is too small.
    quiet(&mut game, 0);
    left(&mut game, player, 0);
    assert_eq!(heard(&mut game), [false, false]);
    click(&mut game, player, 0, 1, ContainerInput::Pickup);
    assert_eq!(heard(&mut game), [false, true]);
    // A trade silences the villager, so the empty result which follows is not spoken of.
    left(&mut game, player, 0);
    quiet(&mut game, 0);
    shift(&mut game, player, RESULT);
    assert_eq!(heard(&mut game), [false, false]);
}

/// Clicks of every kind, picks and closings, by the thousand, with a villager who rises two
/// levels among them: what leaves is what the trades which were counted took.
#[test]
fn random_clicks_make_and_lose_nothing() {
    click_at_random(None);
}

/// The same while the villager loses its job with the window open: nothing is sold after.
#[test]
fn random_clicks_around_the_loss_of_a_job_make_and_lose_nothing() {
    click_at_random(Some(1500));
}

fn click_at_random(jobless_at: Option<i32>) {
    let stacks = [
        (0, "minecraft:wheat", 64),
        (1, "minecraft:emerald", 40),
        (9, "minecraft:book", 64),
        (10, "minecraft:wheat", 64),
        (11, "minecraft:wheat", 64),
        (12, "minecraft:wheat", 64),
        (13, "minecraft:stick", 8),
        (14, "minecraft:bread", 60),
    ];
    // Two points short of the third level, with trades worth enough to reach the fourth.
    let data = FARMER
        .replace("NoAI:1b,", "NoAI:1b,Xp:68,")
        .replacen("maxUses:1000}", "maxUses:1000,xp:10}", 1)
        .replacen("uses:1,maxUses:1000}", "uses:1,maxUses:1000,xp:3}", 1);
    let (mut game, player, villager) = shop(&data, &stacks);
    // Every kind of item which a trade of the villager may take or give.
    let mut had = BTreeMap::new();
    for slot in game.players[&player].player.inventory().slots.clone() {
        if let Slot::Stack(stack) = slot {
            *had.entry(stack.kind.item.name()).or_insert(0) += stack.count;
        }
    }
    let mut random = XoroshiroRandom::new(103);
    let mut under = |bound: i32| random.next_int_bounded(bound);
    open(&mut game, player, villager);
    let mut sold = None;
    for step in 0..6000 {
        if jobless_at == Some(step) {
            if game.players[&player].window_id() == 0 {
                open(&mut game, player, villager);
            }
            sold = Some(uses(&game, villager));
            let mob = game.entities.store.get_mut::<Mob>(villager).unwrap();
            mob.set_profession("minecraft:none");
        }
        if game.players[&player].window_id() == 0 {
            // The jobless one opens no more, and the inventory is no part of this.
            if sold.is_some() {
                break;
            }
            open(&mut game, player, villager);
        }
        // What the window asks for, before it may change.
        let offers = game.players[&player]
            .player
            .inventory()
            .trading
            .offers
            .clone();
        let before = uses(&game, villager);
        let slot = match under(3) {
            0 => under(3) as i16,
            _ => under(39) as i16,
        };
        match under(20) {
            0 => pick(&mut game, player, under(4)),
            1 => game.input(player, Input::CloseContainer).unwrap(),
            2 => click(
                &mut game,
                player,
                -999,
                under(2) as i8,
                ContainerInput::Pickup,
            ),
            3 => click(
                &mut game,
                player,
                slot,
                under(2) as i8,
                ContainerInput::Throw,
            ),
            4 => click(
                &mut game,
                player,
                slot,
                under(9) as i8,
                ContainerInput::Swap,
            ),
            5 => click(&mut game, player, slot, 0, ContainerInput::PickupAll),
            6..10 => shift(&mut game, player, slot),
            10..13 => click(&mut game, player, slot, 1, ContainerInput::Pickup),
            _ => left(&mut game, player, slot),
        }
        for (offer, (now, was)) in offers.iter().zip(uses(&game, villager).iter().zip(before)) {
            let made = now - was;
            *had.entry(offer.buy.item.name()).or_insert(0) -= made * offer.cost();
            if let Some(more) = &offer.buy_b {
                *had.entry(more.item.name()).or_insert(0) -= made * more.count;
            }
            *had.entry(offer.sell.kind.item.name()).or_insert(0) += made * offer.sell.count;
        }
        for (&name, &due) in &had {
            let item = Item::from_name(name).unwrap();
            assert_eq!(count(&game, player, item), due, "{name}");
        }
    }
    if let Some(sold) = sold {
        assert!(sold.iter().sum::<i32>() > 10, "{sold:?}");
        assert_eq!(game.players[&player].trading(), None);
        return;
    }
    let used = uses(&game, villager);
    assert!(used[0] > 3 && used[1] > 30, "{used:?}");
    assert_eq!(used[2], 4);
    let level = game.mobs().get(villager).unwrap().villager_data()[2];
    assert!(level >= 4, "{level}");
}

/// The price goes back to the storage, not the hotbar, and stays where there is no room for it.
#[test]
fn the_price_goes_back_to_the_storage_or_stays() {
    let (mut game, player, villager) = shop(FARMER, &[(0, "minecraft:wheat", 30)]);
    open(&mut game, player, villager);
    left(&mut game, player, 30);
    left(&mut game, player, 0);
    shift(&mut game, player, 0);
    assert_eq!(shown(&game, player, STORAGE), Some(("minecraft:wheat", 30)));

    pick(&mut game, player, 0);
    let playing = game.players.get_mut(&player).unwrap();
    for slot in 0..36 {
        let stone = Stack::plain(Item::STONE, 64);
        playing.player.inventory_mut().slots[slot] = Slot::Stack(stone);
    }
    pick(&mut game, player, 1);
    assert_eq!(shown(&game, player, 0), Some(("minecraft:wheat", 30)));
}

/// What a villager holds of a price is sent as it is, its components too.
#[test]
fn the_packet_carries_demand_special_price_and_components() {
    let data = "{NoAI:1b,VillagerData:{profession:\"minecraft:cleric\",level:3},Xp:70,Offers:{Recipes:[\
        {buy:{id:\"minecraft:potion\",components:\
        {\"minecraft:potion_contents\":{potion:\"minecraft:water\"}}},\
        sell:{id:\"minecraft:emerald\"},demand:7,specialPrice:-2,priceMultiplier:0.2f,xp:9}]}}";
    let (mut game, player, villager) = shop(data, &[]);
    packets(&mut game, player);
    open(&mut game, player, villager);
    let all = packets(&mut game, player);
    let sent = all.iter().find_map(|p| match p {
        Clientbound::MerchantOffers(sent) => Some(sent),
        _ => None,
    });
    let sent = sent.expect("offers");
    assert_eq!((sent.level.0, sent.xp.0), (3, 70));
    let one = &sent.offers.0[0];
    // The special price of a file is forgotten when somebody comes to trade.
    assert_eq!((one.demand, one.special_price, one.xp), (7, 0, 9));
    assert_eq!(one.price_multiplier, 0.2);
    let kinds: Vec<_> = one.buy.components.0.iter().map(|c| c.kind()).collect();
    assert_eq!(kinds, [DataComponentType::POTION_CONTENTS]);
}

/// A sold out trade offers nothing though its price is paid; with no trade picked, the first
/// of the list which the price pays is found; a double click gathers from no slot.
#[test]
fn sold_out_unpicked_and_a_double_click() {
    let stacks = [
        (9, "minecraft:stick", 8),
        (10, "minecraft:emerald", 3),
        (11, "minecraft:book", 1),
        (12, "minecraft:emerald", 4),
    ];
    let (mut game, player, villager) = shop(FARMER, &stacks);
    open(&mut game, player, villager);
    left(&mut game, player, STORAGE);
    left(&mut game, player, 0);
    assert_eq!(shown(&game, player, 0), Some(("minecraft:stick", 8)));
    assert_eq!(shown(&game, player, RESULT), None);
    shift(&mut game, player, 0);

    left(&mut game, player, STORAGE + 1);
    left(&mut game, player, 0);
    left(&mut game, player, STORAGE + 2);
    left(&mut game, player, 1);
    assert_eq!(shown(&game, player, RESULT), Some(("minecraft:bread", 6)));

    left(&mut game, player, STORAGE + 3);
    click(&mut game, player, STORAGE + 3, 0, ContainerInput::PickupAll);
    assert_eq!(shown(&game, player, 0), Some(("minecraft:emerald", 3)));
    let inventory = game.players[&player].player.inventory();
    let carried = inventory.cursor.as_ref().map(|stack| stack.count);
    assert_eq!(carried, Some(4));
}

/// `tryMoveItems` stops at a price which cannot go back: what is beside it stays too.
#[test]
fn nothing_of_the_price_moves_past_what_cannot_go_back() {
    let stacks = [(9, "minecraft:wheat", 30), (10, "minecraft:book", 1)];
    let (mut game, player, villager) = shop(FARMER, &stacks);
    open(&mut game, player, villager);
    left(&mut game, player, STORAGE);
    left(&mut game, player, 0);
    left(&mut game, player, STORAGE + 1);
    left(&mut game, player, 1);
    let playing = game.players.get_mut(&player).unwrap();
    for slot in 0..36 {
        let stone = Stack::plain(Item::STONE, 64);
        playing.player.inventory_mut().slots[slot] = Slot::Stack(stone);
    }
    // Room for the book, none for the wheat.
    let book = Stack::plain(Item::BOOK, 1);
    playing.player.inventory_mut().slots[20] = Slot::Stack(book);
    pick(&mut game, player, 0);
    assert_eq!(shown(&game, player, 0), Some(("minecraft:wheat", 30)));
    assert_eq!(shown(&game, player, 1), Some(("minecraft:book", 1)));
}

#[test]
fn a_sleeper_is_not_traded_with_until_turned_out_of_its_bed() {
    // A red bed beside the player, at night: its foot at `x` 2, its head at 3.
    let (mut game, player) = bedroom(Block::RED_BED);
    let y = FLOOR as i32;
    let head = [3, y, 0];
    let state = game.chunks.block_state(3, y, 0).unwrap();
    let taken = state.set(properties::OCCUPIED, true).unwrap();
    assert!(game.chunks.change_block(head, taken, 0));
    let data = FARMER.replacen('{', &format!("{{sleeping_pos:[I;3,{y},0],"), 1);
    let up = FLOOR + 0.6875;
    run(&mut game, &format!("summon villager 3.5 {up} 0.5 {data}"));
    let villager = game.mobs().iter().next().unwrap().id;
    game.tick();
    game.take_out(player);
    assert!(game.mobs().get(villager).unwrap().asleep.is_some());
    open(&mut game, player, villager);
    assert_eq!(game.players[&player].trading(), None);
    click_bed(&mut game, player);
    assert!(game.mobs().get(villager).unwrap().asleep.is_none());
    let state = game.chunks.block_state(3, y, 0).unwrap();
    assert_eq!(state.get(properties::OCCUPIED), Some(false));
    let told = format!("{:?}", packets(&mut game, player));
    assert!(!told.contains("bed.occupied"), "{told}");
    open(&mut game, player, villager);
    assert_eq!(game.players[&player].trading(), Some(villager));
}

#[test]
fn offers_which_a_command_takes_away_are_sold_no_more() {
    let (mut game, player, villager) = shop(FARMER, &[(0, "minecraft:wheat", 40)]);
    open(&mut game, player, villager);
    pick(&mut game, player, 0);
    assert_eq!(shown(&game, player, RESULT), Some(("minecraft:emerald", 1)));
    run(
        &mut game,
        "data modify entity @e[type=villager,limit=1] Offers.Recipes set value []",
    );
    assert_eq!(shown(&game, player, RESULT), None);
    left(&mut game, player, RESULT);
    assert!(game.players[&player].player.inventory().cursor.is_none());
}

#[test]
fn a_villager_stays_by_its_customer_and_the_window_stays_open() {
    let awake = FARMER.replacen("NoAI:1b", "PersistenceRequired:1b", 1);
    let (mut game, player, villager) = shop(&awake, &[]);
    // Another beside them is no part of it.
    let [x, y, z] = game.players[&player].player.position;
    run(
        &mut game,
        &format!("summon villager {x} {y} {} {awake}", z - 2.0),
    );
    let other = game.mobs().iter().last().unwrap().id;
    open(&mut game, player, villager);
    let mut far: f64 = 0.0;
    for _ in 0..600 {
        game.tick();
        game.take_out(player);
        let [x, _, z] = game.mobs().get(villager).unwrap().position;
        let [a, _, b] = game.players[&player].player.position;
        far = far.max((x - a).hypot(z - b));
    }
    assert_eq!(game.players[&player].trading(), Some(villager));
    assert_eq!(game.mobs().get(villager).unwrap().customer, Some(player));
    assert_eq!(game.mobs().get(other).unwrap().customer, None);
    assert!(far < 3.0, "{far}");
}

#[test]
fn the_window_closes_when_the_block_of_the_job_is_broken() {
    let (mut game, player, _) = shop("{NoAI:1b}", &[]);
    let [x, y, z] = game.players[&player]
        .player
        .position
        .map(|c| c.floor() as i32);
    let site = [x + 2, y, z + 2];
    run(
        &mut game,
        &format!("setblock {} {y} {} composter", site[0], site[2]),
    );
    let data = format!(
        "{{PersistenceRequired:1b,VillagerData:{{profession:\"minecraft:farmer\",level:1}},\
         Brain:{{memories:{{\"minecraft:job_site\":{{value:{{dimension:\"minecraft:overworld\",\
         pos:[I;{},{y},{}]}}}}}}}}}}",
        site[0], site[2]
    );
    run(
        &mut game,
        &format!("summon villager {x} {y} {} {data}", z + 2),
    );
    let villager = game.mobs().iter().last().unwrap().id;
    game.tick();
    open(&mut game, player, villager);
    for _ in 0..5 {
        game.tick();
    }
    assert_eq!(game.players[&player].trading(), Some(villager));
    run(
        &mut game,
        &format!("setblock {} {y} {} air", site[0], site[2]),
    );
    for _ in 0..3 {
        game.tick();
    }
    assert_eq!(game.mobs().get(villager).unwrap().profession(), "none");
    assert_eq!(game.players[&player].trading(), None);
}
