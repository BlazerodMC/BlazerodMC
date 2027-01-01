use blazerod_data::{Block, BlockState, Item, SoundEvent, properties};
use blazerod_protocol::play::Clientbound;
use blazerod_worldgen::random::LegacyRandom;

use super::tests::{AT, FACINGS, acted, beside, dispenser, events, failed, set, stack};
use crate::collision::BlockView;
use crate::game::Game;
use crate::game::mobs::tests::{only, run};
use crate::game::movement::tests::packets;
use crate::game::tests::unread_component;
use crate::inventory::{Slot, Stack};

const EAST: [i32; 3] = [AT[0] + 1, AT[1], AT[2]];

fn state(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).expect("loaded")
}

fn put(game: &mut Game, at: [i32; 3], block: Block) {
    set(game, at, block.default_state());
}

/// What the dispenser holds, slot by slot.
fn slots(game: &mut Game) -> Vec<(usize, Item, i32)> {
    let slots = game.chunks.container(AT).expect("container");
    let held = slots.iter().enumerate();
    let held = held.filter_map(|(at, slot)| match slot {
        Slot::Stack(stack) => Some((at, stack.kind.item, stack.count)),
        _ => None,
    });
    held.collect()
}

fn thrown(game: &Game) -> Vec<Item> {
    let items = game.items().iter();
    items.map(|item| item.stack.kind.item).collect()
}

/// The sounds heard, by their event.
fn sounds(game: &mut Game, id: i32) -> Vec<i32> {
    let sound = |p: &Clientbound| match p {
        Clientbound::Sound(sound) => sound.sound.registered(),
        _ => None,
    };
    packets(game, id).iter().filter_map(sound).collect()
}

fn sound(event: SoundEvent) -> i32 {
    event.id().into()
}

/// A dispenser facing east with `count` of `item`, `block` in front, after it has acted.
fn after(item: Item, count: i32, block: Block) -> (Game, i32) {
    let (mut game, id) = dispenser("east", Stack::plain(item, count));
    put(&mut game, EAST, block);
    game.take_out(id);
    game.tick_dropper(AT);
    (game, id)
}

#[test]
fn a_bucket_takes_a_source_from_every_side() {
    for towards in FACINGS {
        let (mut game, id) = dispenser(towards, Stack::plain(Item::BUCKET, 1));
        let front = beside(AT, towards);
        put(&mut game, front, Block::WATER);
        game.take_out(id);
        game.tick_dropper(AT);
        assert!(state(&game, front).air(), "{towards}");
        assert_eq!(slots(&mut game), [(4, Item::WATER_BUCKET, 1)]);
        assert_eq!(events(&game.take_out(id)), acted(towards));
    }
}

#[test]
fn lava_and_powder_snow_are_taken_with_their_own_sounds() {
    let (mut game, id) = after(Item::BUCKET, 1, Block::LAVA);
    assert_eq!(slots(&mut game), [(4, Item::LAVA_BUCKET, 1)]);
    assert_eq!(
        sounds(&mut game, id),
        [sound(SoundEvent::ITEM_BUCKET_FILL_LAVA)]
    );
    let (mut game, id) = dispenser("east", Stack::plain(Item::BUCKET, 1));
    put(&mut game, EAST, Block::POWDER_SNOW);
    let snow = state(&game, EAST).id();
    game.take_out(id);
    game.tick_dropper(AT);
    assert_eq!(slots(&mut game), [(4, Item::POWDER_SNOW_BUCKET, 1)]);
    let broken = super::tests::event(2001, EAST, snow.into());
    let [smoke, click] = acted("east");
    assert_eq!(events(&game.take_out(id)), [broken, smoke, click]);
}

#[test]
fn a_bucket_with_nothing_to_take_is_dropped() {
    let (mut game, _) = after(Item::BUCKET, 2, Block::AIR);
    assert_eq!(thrown(&game), [Item::BUCKET]);
    assert_eq!(slots(&mut game), [(4, Item::BUCKET, 1)]);
}

#[test]
fn a_full_bucket_of_a_stack_goes_where_it_fits_or_out() {
    let (mut game, id) = after(Item::BUCKET, 2, Block::WATER);
    assert_eq!(
        slots(&mut game),
        [(0, Item::WATER_BUCKET, 1), (4, Item::BUCKET, 1)]
    );
    assert_eq!(events(&game.take_out(id)), acted("east"));
    assert_eq!(thrown(&game), []);

    let (mut game, id) = dispenser("east", Stack::plain(Item::BUCKET, 2));
    let mut full = vec![Slot::Stack(Stack::plain(Item::STONE, 64)); 9];
    full[4] = Slot::Stack(Stack::plain(Item::BUCKET, 2));
    game.chunks.set_container(AT, &full);
    put(&mut game, EAST, Block::WATER);
    game.take_out(id);
    // A seed with which the bucket is drawn among the stone.
    let drawn = |game: &mut Game, seed| {
        game.entities.random = LegacyRandom::new(seed);
        game.drawn_slot(AT).expect("filled").0
    };
    let seed = (0..)
        .find(|&seed| drawn(&mut game, seed) == 4)
        .expect("one");
    game.entities.random = LegacyRandom::new(seed);
    game.tick_dropper(AT);
    assert_eq!(thrown(&game), [Item::WATER_BUCKET]);
    let [smoke, click] = acted("east");
    let out = events(&game.take_out(id));
    assert_eq!(out, [click.clone(), smoke.clone(), smoke, click]);
}

#[test]
fn a_full_bucket_is_poured() {
    for (item, block, event) in [
        (
            Item::WATER_BUCKET,
            Block::WATER,
            SoundEvent::ITEM_BUCKET_EMPTY,
        ),
        (
            Item::LAVA_BUCKET,
            Block::LAVA,
            SoundEvent::ITEM_BUCKET_EMPTY_LAVA,
        ),
    ] {
        let (mut game, id) = after(item, 1, Block::AIR);
        assert_eq!(state(&game, EAST).block(), block);
        assert_eq!(slots(&mut game), [(4, Item::BUCKET, 1)]);
        assert_eq!(events(&game.take_out(id)), acted("east"));
        let (mut game, id) = after(item, 1, Block::AIR);
        assert_eq!(sounds(&mut game, id), [sound(event)]);
    }
}

#[test]
fn a_bucket_which_may_not_be_poured_is_dropped_and_a_fish_stays() {
    let (game, _) = after(Item::WATER_BUCKET, 1, Block::STONE);
    assert_eq!(thrown(&game), [Item::WATER_BUCKET]);
    assert_eq!(state(&game, EAST).block(), Block::STONE);
    let (mut game, id) = after(Item::COD_BUCKET, 1, Block::AIR);
    assert_eq!(events(&game.take_out(id)), failed("east"));
    assert_eq!(slots(&mut game), [(4, Item::COD_BUCKET, 1)]);
}

#[test]
fn a_bottle_is_filled_from_water() {
    let (mut game, id) = after(Item::GLASS_BOTTLE, 1, Block::WATER);
    assert_eq!(slots(&mut game), [(4, Item::POTION, 1)]);
    let held = game.chunks.container(AT).expect("container")[4].clone();
    let Slot::Stack(bottle) = held else {
        panic!("{held:?}");
    };
    assert!(crate::game::cauldrons::is_water(&bottle));
    // The water stays.
    assert_eq!(state(&game, EAST).block(), Block::WATER);
    let [smoke, _] = acted("east");
    assert_eq!(events(&game.take_out(id)), [smoke]);
    let (mut game, id) = after(Item::GLASS_BOTTLE, 1, Block::WATER);
    assert_eq!(sounds(&mut game, id), [sound(SoundEvent::ITEM_BOTTLE_FILL)]);
    // Heard from the face, not from the middle.
    let (mut game, id) = after(Item::GLASS_BOTTLE, 1, Block::WATER);
    let at = super::tests::heard(&mut game, id)[0].1;
    assert_eq!(at, [40, -460, 36]);

    let (game, _) = after(Item::GLASS_BOTTLE, 1, Block::AIR);
    assert_eq!(thrown(&game), [Item::GLASS_BOTTLE]);
}

/// A hive of this kind holding this much honey.
fn hive(block: Block, level: &str) -> BlockState {
    let state = block.default_state();
    state.with_property("honey_level", level).expect("level")
}

fn honey(game: &Game) -> Option<u8> {
    state(game, EAST).get(properties::HONEY_LEVEL)
}

#[test]
fn a_full_hive_fills_the_bottle_with_honey() {
    let (mut game, id) = dispenser("east", Stack::plain(Item::GLASS_BOTTLE, 1));
    set(&mut game, EAST, hive(Block::BEEHIVE, "5"));
    game.take_out(id);
    game.tick_dropper(AT);
    assert_eq!(slots(&mut game), [(4, Item::HONEY_BOTTLE, 1)]);
    assert_eq!(honey(&game), Some(0));
    let (mut game, id) = dispenser("east", Stack::plain(Item::GLASS_BOTTLE, 1));
    set(&mut game, EAST, hive(Block::BEEHIVE, "4"));
    game.take_out(id);
    game.tick_dropper(AT);
    assert_eq!(thrown(&game), [Item::GLASS_BOTTLE]);
    assert_eq!(honey(&game), Some(4));
}

#[test]
fn shears_harvest_a_full_hive_and_wear() {
    for block in [Block::BEEHIVE, Block::BEE_NEST] {
        let (mut game, id) = dispenser("east", Stack::plain(Item::SHEARS, 1));
        set(&mut game, EAST, hive(block, "5"));
        game.take_out(id);
        game.tick_dropper(AT);
        assert_eq!(honey(&game), Some(0));
        let items: Vec<_> = game.items().iter().collect();
        let [honeycombs] = items[..] else {
            panic!("not one stack");
        };
        assert_eq!(honeycombs.stack.kind.item, Item::HONEYCOMB);
        assert_eq!(honeycombs.stack.count, 3);
        assert_eq!(events(&game.take_out(id)), acted("east"));
        assert_eq!(damage(&mut game), Some(1));
    }
    let (mut game, id) = after(Item::SHEARS, 1, Block::STONE);
    assert_eq!(events(&game.take_out(id)), failed("east"));
    assert_eq!(damage(&mut game), Some(0));
    let (mut game, id) = dispenser("east", Stack::plain(Item::SHEARS, 1));
    set(&mut game, EAST, hive(Block::BEEHIVE, "4"));
    game.take_out(id);
    game.tick_dropper(AT);
    assert_eq!((honey(&game), thrown(&game)), (Some(4), vec![]));
}

#[test]
fn a_harvested_hive_is_heard_and_gives_nothing_without_block_drops() {
    let (mut game, id) = dispenser("east", Stack::plain(Item::SHEARS, 1));
    set(&mut game, EAST, hive(Block::BEEHIVE, "5"));
    game.loot.block_drops = false;
    game.take_out(id);
    game.tick_dropper(AT);
    assert_eq!(
        sounds(&mut game, id),
        [sound(SoundEvent::BLOCK_BEEHIVE_SHEAR)]
    );
    assert_eq!((honey(&game), thrown(&game)), (Some(0), vec![]));
}

/// A dispenser with shears and a creature of `kind` at `x` blocks east of its front cell.
fn before(kind: &str, x: f64, data: &str) -> (Game, i32) {
    let (mut game, id) = dispenser("east", Stack::plain(Item::SHEARS, 1));
    let [ex, y, z] = EAST.map(f64::from);
    run(
        &mut game,
        &format!("summon {kind} {} {y} {} {data}", ex + x, z + 0.5),
    );
    game.take_out(id);
    (game, id)
}

#[test]
fn shears_take_the_wool_of_the_sheep_in_front() {
    // In the cell, and reaching into it from the next one.
    for x in [0.5, 1.3, -0.3] {
        let (mut game, id) = before("sheep", x, "{NoAI:1b,Color:14b}");
        game.tick_dropper(AT);
        assert!(only(&game).shorn(), "{x}");
        assert!(!thrown(&game).is_empty());
        assert!(thrown(&game).iter().all(|&item| item == Item::RED_WOOL));
        assert_eq!(events(&game.take_out(id)), acted("east"));
        assert_eq!(damage(&mut game), Some(1));
    }
    let (mut game, id) = before("sheep", 0.5, "{NoAI:1b}");
    game.tick_dropper(AT);
    let heard = packets(&mut game, id)
        .into_iter()
        .find_map(|packet| match packet {
            Clientbound::SoundEntity(sound) => {
                Some((sound.sound.registered(), sound.source.0, sound.entity_id.0))
            }
            _ => None,
        });
    let shear = sound(SoundEvent::ENTITY_SHEEP_SHEAR);
    assert_eq!(heard, Some((Some(shear), 4, only(&game).id)));
}

#[test]
fn shears_find_no_wool_on_others() {
    for (kind, x, data) in [
        ("sheep", 0.5, "{NoAI:1b,Sheared:1b}"),
        ("sheep", 0.5, "{NoAI:1b,Age:-100}"),
        ("sheep", 2.5, "{NoAI:1b}"),
        ("cow", 0.5, "{NoAI:1b}"),
    ] {
        let (mut game, id) = before(kind, x, data);
        game.tick_dropper(AT);
        assert_eq!(events(&game.take_out(id)), failed("east"), "{kind} {data}");
        assert_eq!(thrown(&game), []);
        assert_eq!(damage(&mut game), Some(0));
    }
}

#[test]
fn a_dying_sheep_keeps_its_wool_for_its_death() {
    let (mut game, id) = before("sheep", 0.5, "{NoAI:1b}");
    run(&mut game, "kill @e[type=sheep]");
    assert!(only(&game).dead());
    let fallen = thrown(&game);
    game.take_out(id);
    game.tick_dropper(AT);
    assert!(!only(&game).shorn());
    assert_eq!(events(&game.take_out(id)), failed("east"));
    assert_eq!(thrown(&game), fallen);
    assert_eq!(damage(&mut game), Some(0));
}

fn shorn(game: &Game) -> usize {
    game.mobs().iter().filter(|mob| mob.shorn()).count()
}

#[test]
fn shears_take_one_fleece_at_a_time_and_pass_the_shorn() {
    let [ex, y, z] = EAST.map(f64::from);
    // Two which are ready, then a ready one beside a shorn one, whichever came first.
    for (first, second, already) in [
        ("{NoAI:1b}", "{NoAI:1b}", 0),
        ("{NoAI:1b,Sheared:1b}", "{NoAI:1b}", 1),
        ("{NoAI:1b}", "{NoAI:1b,Sheared:1b}", 1),
    ] {
        let (mut game, _) = before("sheep", 0.3, first);
        let line = format!("summon sheep {} {y} {} {second}", ex + 0.7, z + 0.5);
        run(&mut game, &line);
        assert_eq!(shorn(&game), already);
        game.tick_dropper(AT);
        assert_eq!(shorn(&game), already + 1, "{first} {second}");
        assert_eq!(damage(&mut game), Some(1));
    }
}

#[test]
fn shears_break_at_their_last_use() {
    let worn = r#"{id:"minecraft:shears",count:1,components:{"minecraft:damage":237}}"#;
    let (mut game, _) = dispenser("east", stack(worn));
    set(&mut game, EAST, hive(Block::BEEHIVE, "5"));
    game.tick_dropper(AT);
    assert_eq!(slots(&mut game), []);
}

fn charges(game: &Game) -> Option<u8> {
    state(game, EAST).get(properties::CHARGES)
}

#[test]
fn glowstone_charges_an_anchor_up_to_four() {
    let (mut game, id) = after(Item::GLOWSTONE, 6, Block::RESPAWN_ANCHOR);
    assert_eq!(charges(&game), Some(1));
    assert_eq!(events(&game.take_out(id)), acted("east"));
    for charged in [2, 3, 4] {
        game.tick_dropper(AT);
        assert_eq!(charges(&game), Some(charged));
    }
    game.take_out(id);
    game.tick_dropper(AT);
    assert_eq!(charges(&game), Some(4));
    assert_eq!(events(&game.take_out(id)), failed("east"));
    assert_eq!(slots(&mut game), [(4, Item::GLOWSTONE, 2)]);
    assert_eq!(thrown(&game), []);
}

#[test]
fn a_charged_anchor_is_heard_and_other_blocks_have_the_glowstone_dropped() {
    let (mut game, id) = after(Item::GLOWSTONE, 1, Block::RESPAWN_ANCHOR);
    assert_eq!(
        sounds(&mut game, id),
        [sound(SoundEvent::BLOCK_RESPAWN_ANCHOR_CHARGE)]
    );
    let (game, _) = after(Item::GLOWSTONE, 1, Block::STONE);
    assert_eq!(thrown(&game), [Item::GLOWSTONE]);
}

const FULL_BOX: &str = r#"{id:"minecraft:red_shulker_box",count:1,components:{"minecraft:container":[{slot:2,item:{id:"minecraft:stone",count:3}}]}}"#;

fn facing_of(game: &Game, at: [i32; 3]) -> Option<&'static str> {
    let mut properties = state(game, at).properties();
    properties.find_map(|(name, value)| (name == "facing").then_some(value))
}

#[test]
fn a_shulker_box_is_placed_with_what_it_holds() {
    for towards in FACINGS {
        let (mut game, id) = dispenser(towards, stack(FULL_BOX));
        let front = beside(AT, towards);
        put(&mut game, front, Block::AIR);
        game.take_out(id);
        game.tick_dropper(AT);
        let placed = state(&game, front).block();
        assert_eq!(placed, Block::RED_SHULKER_BOX, "{towards}");
        assert_eq!(slots(&mut game), []);
        assert_eq!(events(&game.take_out(id)), acted(towards));
        let held = game.chunks.container(front).expect("box");
        assert!(
            matches!(&held[2], Slot::Stack(stack) if stack.count == 3),
            "{held:?}"
        );
    }
}

#[test]
fn a_shulker_box_opens_away_over_nothing_and_up_over_a_block() {
    let (mut game, id) = after(Item::SHULKER_BOX, 1, Block::AIR);
    assert_eq!(facing_of(&game, EAST), Some("east"));
    let placed = Block::SHULKER_BOX.place_sound().expect("sound").event;
    assert_eq!(sounds(&mut game, id), [placed]);
    let (mut game, _) = dispenser("east", Stack::plain(Item::SHULKER_BOX, 1));
    put(&mut game, [EAST[0], EAST[1] - 1, EAST[2]], Block::STONE);
    game.tick_dropper(AT);
    assert_eq!(facing_of(&game, EAST), Some("up"));
}

#[test]
fn a_shulker_box_stays_where_it_may_not_be_placed() {
    let (mut game, id) = after(Item::SHULKER_BOX, 1, Block::STONE);
    assert_eq!(state(&game, EAST).block(), Block::STONE);
    assert_eq!(events(&game.take_out(id)), failed("east"));
    assert_eq!(slots(&mut game), [(4, Item::SHULKER_BOX, 1)]);
    // Not beside it either.
    assert!(state(&game, [EAST[0] + 1, EAST[1], EAST[2]]).air());
    // A creature in the way.
    let (mut game, id) = dispenser("east", Stack::plain(Item::SHULKER_BOX, 1));
    let [x, y, z] = EAST.map(f64::from);
    run(
        &mut game,
        &format!("summon cow {} {y} {} {{NoAI:1b}}", x + 0.5, z + 0.5),
    );
    game.take_out(id);
    game.tick_dropper(AT);
    assert_eq!(events(&game.take_out(id)), failed("east"));
    assert!(state(&game, EAST).air());
    // What cannot all be kept is not placed.
    let component = unread_component();
    let items = format!(r#"[{{id:"minecraft:stick",components:{{"{component}":{{}}}}}}]"#);
    let unread = format!(
        r#"{{id:"minecraft:shulker_box",count:1,components:{{"minecraft:block_entity_data":{{id:"minecraft:shulker_box",Items:{items}}}}}}}"#
    );
    let (mut game, _) = dispenser("east", stack(&unread));
    game.tick_dropper(AT);
    assert!(state(&game, EAST).air());
    assert_eq!(slots(&mut game), [(4, Item::SHULKER_BOX, 1)]);
}

#[test]
fn a_shulker_box_takes_the_place_of_grass() {
    let (game, _) = after(Item::SHULKER_BOX, 1, Block::SHORT_GRASS);
    assert_eq!(state(&game, EAST).block(), Block::SHULKER_BOX);
}

const WATER_BOTTLE: &str = r#"{id:"minecraft:potion",count:1,components:{"minecraft:potion_contents":{potion:"minecraft:water"}}}"#;

#[test]
fn a_bottle_of_water_makes_dirt_mud() {
    let (mut game, id) = dispenser("east", stack(WATER_BOTTLE));
    put(&mut game, EAST, Block::DIRT);
    game.take_out(id);
    packets(&mut game, id);
    game.tick_dropper(AT);
    assert_eq!(state(&game, EAST).block(), Block::MUD);
    assert_eq!(slots(&mut game), [(4, Item::GLASS_BOTTLE, 1)]);
    let found = packets(&mut game, id);
    let splashes: Vec<_> = found
        .iter()
        .filter_map(|packet| match packet {
            Clientbound::LevelParticles(one) => Some([one.x, one.y, one.z]),
            _ => None,
        })
        .collect();
    assert_eq!(splashes.len(), 5);
    for [x, y, z] in splashes {
        assert!((4.0..5.0).contains(&x) && (4.0..5.0).contains(&z));
        assert_eq!(y, f64::from(AT[1] + 1));
    }
    let heard = found.iter().any(|packet| {
        matches!(packet, Clientbound::Sound(one) if one.sound.registered() == Some(sound(SoundEvent::ITEM_BOTTLE_EMPTY)))
    });
    assert!(heard);
}

#[test]
fn another_potion_or_another_block_has_the_bottle_dropped() {
    let (mut game, _) = dispenser("east", stack(WATER_BOTTLE));
    put(&mut game, EAST, Block::STONE);
    game.tick_dropper(AT);
    assert_eq!(thrown(&game), [Item::POTION]);
    assert_eq!(state(&game, EAST).block(), Block::STONE);
    let healing = WATER_BOTTLE.replace("minecraft:water", "minecraft:healing");
    let (mut game, _) = dispenser("east", stack(&healing));
    put(&mut game, EAST, Block::DIRT);
    game.tick_dropper(AT);
    assert_eq!(thrown(&game), [Item::POTION]);
    assert_eq!(state(&game, EAST).block(), Block::DIRT);
}

#[test]
fn bone_meal_grows_what_takes_it() {
    let (mut game, id) = dispenser("east", Stack::plain(Item::BONE_MEAL, 2));
    put(&mut game, [EAST[0], EAST[1] - 1, EAST[2]], Block::FARMLAND);
    put(&mut game, EAST, Block::WHEAT);
    game.take_out(id);
    game.tick_dropper(AT);
    assert_ne!(state(&game, EAST), Block::WHEAT.default_state());
    assert_eq!(slots(&mut game), [(4, Item::BONE_MEAL, 1)]);
    let grown = super::tests::event(1505, EAST, 15);
    let [smoke, click] = acted("east");
    assert_eq!(events(&game.take_out(id)), [grown, smoke, click]);

    let (mut game, id) = after(Item::BONE_MEAL, 1, Block::STONE);
    assert_eq!(events(&game.take_out(id)), failed("east"));
    assert_eq!(slots(&mut game), [(4, Item::BONE_MEAL, 1)]);
}

/// The damage of the flint and steel left in the dispenser.
fn damage(game: &mut Game) -> Option<i32> {
    match &game.chunks.container(AT).expect("container")[4] {
        Slot::Stack(stack) => stack.durability().map(|(damage, _)| damage),
        _ => None,
    }
}

#[test]
fn flint_and_steel_sets_fire_and_wears() {
    let (mut game, id) = dispenser("east", Stack::plain(Item::FLINT_AND_STEEL, 1));
    put(&mut game, [EAST[0], EAST[1] - 1, EAST[2]], Block::STONE);
    game.take_out(id);
    game.tick_dropper(AT);
    assert_eq!(state(&game, EAST).block(), Block::FIRE);
    assert_eq!(damage(&mut game), Some(1));
    let [smoke, _] = acted("east");
    assert_eq!(events(&game.take_out(id)), [smoke]);
    let (mut game, id) = dispenser("east", Stack::plain(Item::FLINT_AND_STEEL, 1));
    put(&mut game, [EAST[0], EAST[1] - 1, EAST[2]], Block::STONE);
    game.take_out(id);
    game.tick_dropper(AT);
    assert_eq!(
        sounds(&mut game, id),
        [sound(SoundEvent::ITEM_FLINTANDSTEEL_USE)]
    );
}

#[test]
fn flint_and_steel_lights_a_campfire_and_breaks_at_its_last_use() {
    let worn = r#"{id:"minecraft:flint_and_steel",count:1,components:{"minecraft:damage":63}}"#;
    let (mut game, _) = dispenser("east", stack(worn));
    let campfire = Block::CAMPFIRE.default_state();
    set(
        &mut game,
        EAST,
        campfire.with_property("lit", "false").expect("lit"),
    );
    game.tick_dropper(AT);
    let lit = state(&game, EAST).get(blazerod_data::properties::LIT);
    assert_eq!(lit, Some(true));
    assert_eq!(slots(&mut game), []);
}

#[test]
fn flint_and_steel_with_nothing_to_light_is_left_whole() {
    let (mut game, id) = after(Item::FLINT_AND_STEEL, 1, Block::STONE);
    assert_eq!(events(&game.take_out(id)), failed("east"));
    assert_eq!(damage(&mut game), Some(0));
}

/// The primed TNT of the world: where each is.
fn primed(game: &Game) -> Vec<[f64; 3]> {
    let lit = game.entities.store.of::<crate::tnt::Tnt>();
    lit.iter().map(|tnt| tnt.position).collect()
}

#[test]
fn tnt_comes_out_lit_in_front_of_every_face() {
    for towards in FACINGS {
        let (mut game, id) = dispenser(towards, Stack::plain(Item::TNT, 3));
        game.take_out(id);
        game.tick_dropper(AT);
        let [x, y, z] = beside(AT, towards).map(f64::from);
        assert_eq!(primed(&game), [[x + 0.5, y, z + 0.5]], "{towards}");
        assert_eq!(slots(&mut game), [(4, Item::TNT, 2)]);
        assert_eq!(state(&game, beside(AT, towards)).block(), Block::AIR);
        let told = game.take_out(id);
        assert_eq!(events(&told), acted(towards), "{towards}");
    }
    let (mut game, id) = dispenser("east", Stack::plain(Item::TNT, 1));
    game.take_out(id);
    game.tick_dropper(AT);
    assert_eq!(
        sounds(&mut game, id),
        [sound(SoundEvent::ENTITY_TNT_PRIMED)]
    );
}

#[test]
fn flint_and_steel_lights_the_tnt_in_front_and_wears() {
    let (mut game, id) = after(Item::FLINT_AND_STEEL, 1, Block::TNT);
    assert_eq!(state(&game, EAST).block(), Block::AIR);
    let [x, y, z] = EAST.map(f64::from);
    assert_eq!(primed(&game), [[x + 0.5, y, z + 0.5]]);
    assert_eq!(damage(&mut game), Some(1));
    let heard = [
        SoundEvent::ENTITY_TNT_PRIMED,
        SoundEvent::ITEM_FLINTANDSTEEL_USE,
    ];
    assert_eq!(sounds(&mut game, id), heard.map(sound));
}

#[test]
fn neither_lights_tnt_where_the_rules_forbid_it() {
    for item in [Item::TNT, Item::FLINT_AND_STEEL] {
        let block = if item == Item::TNT {
            Block::AIR
        } else {
            Block::TNT
        };
        let (mut game, id) = dispenser("east", Stack::plain(item, 1));
        game.chunks.tnt_inert = true;
        put(&mut game, EAST, block);
        game.take_out(id);
        game.tick_dropper(AT);
        assert_eq!(primed(&game), [] as [[f64; 3]; 0]);
        assert_eq!(state(&game, EAST).block(), block);
        assert_eq!(events(&game.take_out(id)), failed("east"));
        assert_eq!(slots(&mut game), [(4, item, 1)]);
    }
}

#[test]
fn tnt_comes_out_lit_into_a_cell_which_is_full() {
    let (mut game, id) = after(Item::TNT, 1, Block::STONE);
    assert_eq!(state(&game, EAST).block(), Block::STONE);
    let [x, y, z] = EAST.map(f64::from);
    assert_eq!(primed(&game), [[x + 0.5, y, z + 0.5]]);
    assert_eq!(slots(&mut game), []);
    assert_eq!(events(&game.take_out(id)), acted("east"));
}

#[test]
fn powder_snow_is_poured_into_air_and_else_its_bucket_is_dropped() {
    let (mut game, id) = after(Item::POWDER_SNOW_BUCKET, 1, Block::AIR);
    assert_eq!(state(&game, EAST).block(), Block::POWDER_SNOW);
    assert_eq!(slots(&mut game), [(4, Item::BUCKET, 1)]);
    assert_eq!(thrown(&game), []);
    assert_eq!(
        sounds(&mut game, id),
        [sound(SoundEvent::ITEM_BUCKET_EMPTY_POWDER_SNOW)]
    );
    for block in [Block::STONE, Block::WATER, Block::SHORT_GRASS] {
        let (game, _) = after(Item::POWDER_SNOW_BUCKET, 1, block);
        assert_eq!(state(&game, EAST).block(), block);
        assert_eq!(thrown(&game), [Item::POWDER_SNOW_BUCKET], "{block:?}");
    }
}
