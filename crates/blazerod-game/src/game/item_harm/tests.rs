use blazerod_data::{Block, Item, SoundEvent};
use blazerod_nbt::Tag;

use crate::game::Game;
use crate::game::mobs::tests::{ready, received, run};
use crate::world_change::UPDATE_ALL;

/// A game with `item` lying in the cell 4 4, in which `block` is, and `under` below it.
fn lying(item: &str, block: Block, under: Block, data: &str) -> (Game, i32, i32) {
    let (mut game, player) = ready();
    let [_, floor, _] = game.players[&player].player.position;
    let floor = floor.floor() as i32;
    for (y, block) in [(floor - 1, under), (floor, block)] {
        let at = [4, y, 4];
        game.chunks
            .change_block(at, block.default_state(), UPDATE_ALL);
    }
    let line = format!(
        "summon item 4.5 {floor} 4.5 {{Item:{{id:\"minecraft:{item}\",count:1}},PickupDelay:999{data}}}"
    );
    run(&mut game, &line);
    (game, player, floor)
}

fn left(game: &Game) -> Vec<Item> {
    let items = game.items();
    let there = items.iter().filter(|one| !one.removed);
    there.map(|one| one.stack.kind.item).collect()
}

/// The ticks the item lasts, up to 200.
fn lasts(item: &str, block: Block, under: Block, data: &str) -> usize {
    let (mut game, _, _) = lying(item, block, under, data);
    (1..200)
        .find(|_| {
            game.tick();
            left(&game).is_empty()
        })
        .unwrap_or(200)
}

#[test]
fn lava_fire_and_cactus_wear_an_item_out() {
    let stone = Block::STONE;
    assert_eq!(lasts("stone", Block::LAVA, stone, ""), 2);
    assert_eq!(lasts("stone", Block::LAVA_CAULDRON, stone, ""), 2);
    assert_eq!(lasts("stone", Block::FIRE, Block::NETHERRACK, ""), 3);
    assert_eq!(lasts("stone", Block::SOUL_FIRE, Block::SOUL_SAND, ""), 2);
    // It lies on the cactus, a sixteenth lower than a whole block.
    assert!(lasts("stone", Block::AIR, Block::CACTUS, "") <= 12);
    assert_eq!(lasts("stone", Block::AIR, stone, ""), 200);
    assert_eq!(lasts("stone", Block::LAVA, stone, ",Invulnerable:1b"), 200);
}

#[test]
fn netherite_does_not_burn_and_a_nether_star_does() {
    let stone = Block::STONE;
    assert_eq!(lasts("netherite_ingot", Block::LAVA, stone, ""), 200);
    let netherrack = Block::NETHERRACK;
    assert_eq!(lasts("netherite_sword", Block::FIRE, netherrack, ""), 200);
    assert_eq!(
        lasts("netherite_ingot", Block::AIR, stone, ",Fire:300s"),
        200
    );
    assert_eq!(lasts("nether_star", Block::LAVA, stone, ""), 2);
    // A cactus is no fire.
    assert!(lasts("netherite_ingot", Block::AIR, Block::CACTUS, "") <= 12);
}

#[test]
fn an_item_in_lava_hisses() {
    let (mut game, player, _) = lying("stone", Block::LAVA, Block::STONE, "");
    received(&mut game, player);
    for _ in 0..3 {
        game.tick();
    }
    let packets = received(&mut game, player).join("\n");
    let hiss = format!("Registered({})", SoundEvent::ENTITY_GENERIC_BURN.id());
    assert!(packets.contains(&hiss), "{packets}");
}

/// Alight, it goes on burning outside the fire: a point each second, until water.
#[test]
fn an_item_which_burns_goes_on_burning_until_water_and_shows_it() {
    let stone = Block::STONE;
    // Five points, one at each twentieth tick.
    let ticks = lasts("stone", Block::AIR, stone, ",Fire:300s");
    assert_eq!(ticks, 81);
    assert_eq!(lasts("stone", Block::WATER, stone, ",Fire:300s"), 200);
    let (mut game, _, floor) = lying("stone", Block::AIR, stone, ",Fire:300s");
    game.tick();
    let shown = |game: &Game| {
        let item = game.items().iter().next().unwrap();
        let data = crate::game::items::data(item);
        (item.fire, format!("{:?}", data.first()))
    };
    let (fire, flags) = shown(&game);
    assert!(fire == 299 && flags.contains("Byte(1)"), "{fire} {flags}");
    let at = [4, floor, 4];
    let water = Block::WATER.default_state();
    game.chunks.change_block(at, water, UPDATE_ALL);
    game.tick();
    let (fire, flags) = shown(&game);
    assert!(fire == -1 && flags.contains("Byte(0)"), "{fire} {flags}");
    let saved = game.items().iter().next().unwrap().save();
    assert_eq!(saved.get("Fire").and_then(Tag::as_int), Some(-1));
}

#[test]
fn a_shulker_box_lets_its_stacks_out_when_it_burns_up() {
    let item = "shulker_box\",components:{\"minecraft:container\":[{slot:0,item:\
        {id:\"minecraft:netherite_ingot\",count:1}}]},x:\"";
    let (mut game, _, _) = lying(item, Block::LAVA, Block::STONE, "");
    for _ in 0..5 {
        game.tick();
    }
    assert_eq!(left(&game), [Item::NETHERITE_INGOT]);
}
