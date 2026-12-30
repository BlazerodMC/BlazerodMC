use blazerod_protocol::play::Clientbound;

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_nbt::{Compound, Tag};

use super::*;
use crate::collision::{Bounds, Collider};
use crate::entity_data::SHIFT;
use crate::game::movement::tests::{advance, go, packets, put, world};
use crate::game::movement::{MOVEMENTS, Movement};
use crate::inventory::Inventory;
use crate::world_change::UPDATE_ALL;

/// The cell of the feet at the spawn.
const FEET: [i32; 3] = [0, -60, 0];

fn set(game: &mut Game, at: [i32; 3], block: Block) {
    let state = block.default_state();
    assert!(game.chunks.change_block(at, state, UPDATE_ALL));
}

/// A player of `mode` who has been in the world long enough to be hurt.
fn player(mode: GameType) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    ticks(&mut game, 30);
    packets(&mut game, id);
    (game, id)
}

fn ticks(game: &mut Game, count: usize) {
    for _ in 0..count {
        advance(game, &[]);
    }
}

fn health(game: &Game, id: i32) -> f32 {
    game.players[&id].player.health
}

fn fire(game: &Game, id: i32) -> i32 {
    game.players[&id].player.fire_ticks
}

fn shown_burning(game: &Game, id: i32) -> bool {
    game.players[&id].body.data.flag(ON_FIRE)
}

/// The health one tick in the block, or on it, takes away.
fn one_tick(at: [i32; 3], block: Block) -> f32 {
    let (mut game, id) = player(GameType::Survival);
    set(&mut game, at, block);
    ticks(&mut game, 1);
    20.0 - health(&game, id)
}

#[test]
fn contact_with_a_block_hurts_by_its_damage() {
    assert_eq!(one_tick(FEET, Block::CACTUS), 1.0);
    assert_eq!(one_tick(FEET, Block::CAMPFIRE), 1.0);
    assert_eq!(one_tick(FEET, Block::SOUL_CAMPFIRE), 2.0);
    assert_eq!(one_tick([0, -61, 0], Block::MAGMA_BLOCK), 1.0);
    assert_eq!(one_tick(FEET, Block::LAVA), 4.0);
    assert_eq!(one_tick(FEET, Block::LAVA_CAULDRON), 4.0);
    // Out of the box.
    assert_eq!(one_tick([1, -60, 0], Block::CACTUS), 0.0);
}

#[test]
fn a_sweet_berry_bush_hurts_who_walks_through_it() {
    let (mut game, id) = player(GameType::Survival);
    let bush = Block::SWEET_BERRY_BUSH.default_state();
    let grown = bush.with_property("age", "3").unwrap();
    assert!(game.chunks.change_block(FEET, grown, UPDATE_ALL));
    ticks(&mut game, 1);
    assert_eq!(health(&game, id), 20.0);
    put(&mut game, id, [0.6, -60.0, 0.5]);
    ticks(&mut game, 1);
    assert_eq!(health(&game, id), 19.0);
}

#[test]
fn magma_spares_who_sneaks() {
    let (mut game, id) = player(GameType::Survival);
    set(&mut game, [0, -61, 0], Block::MAGMA_BLOCK);
    let playing = game.players.get_mut(&id).unwrap();
    playing.body.data.set_flag(SHIFT, true);
    ticks(&mut game, 20);
    assert_eq!(health(&game, id), 20.0);
}

#[test]
fn fire_catches_after_a_second_burns_after_and_water_puts_it_out() {
    let (mut game, id) = player(GameType::Survival);
    assert_eq!(fire(&game, id), -IMMUNE_TICKS);
    set(&mut game, FEET, Block::FIRE);
    ticks(&mut game, 1);
    // Hurt at once, but not yet burning.
    assert_eq!(health(&game, id), 19.0);
    assert!(!shown_burning(&game, id));
    ticks(&mut game, IMMUNE_TICKS as usize - 1);
    assert_eq!(fire(&game, id), FIRE_IGNITES);
    assert!(shown_burning(&game, id));
    set(&mut game, FEET, Block::AIR);
    game.set_natural_regeneration(false);
    let before = health(&game, id);
    ticks(&mut game, FIRE_IGNITES as usize);
    // 1 point each second, while the fire lasts.
    assert_eq!(before - health(&game, id), 8.0);
    assert!(!shown_burning(&game, id));

    game.players.get_mut(&id).unwrap().player.fire_ticks = 100;
    packets(&mut game, id);
    set(&mut game, FEET, Block::WATER);
    ticks(&mut game, 1);
    assert_eq!(fire(&game, id), -IMMUNE_TICKS);
    let hiss = i32::from(SoundEvent::ENTITY_GENERIC_EXTINGUISH_FIRE.id());
    let heard = packets(&mut game, id);
    let hissed = |p: &Clientbound| matches!(p, Clientbound::Sound(s) if s.sound.registered().unwrap() == hiss);
    assert!(heard.iter().any(hissed));
}

#[test]
fn lava_sets_on_fire_and_the_game_rule_of_fire_spares() {
    let (mut game, id) = player(GameType::Survival);
    set(&mut game, FEET, Block::LAVA);
    ticks(&mut game, 1);
    assert_eq!(fire(&game, id), LAVA_IGNITES);
    assert!(shown_burning(&game, id));
    let (mut game, id) = player(GameType::Survival);
    game.set_damage_rules(false, true, true, true);
    set(&mut game, FEET, Block::LAVA);
    ticks(&mut game, 30);
    assert_eq!(health(&game, id), 20.0);
}

#[test]
fn creative_players_and_spectators_are_not_hurt() {
    for mode in [GameType::Creative, GameType::Spectator] {
        let (mut game, id) = player(mode);
        set(&mut game, FEET, Block::LAVA);
        ticks(&mut game, 30);
        assert_eq!(health(&game, id), 20.0);
        assert!(fire(&game, id) <= 1);
    }
}

#[test]
fn the_fire_is_kept_in_the_player_file() {
    let (mut game, id) = player(GameType::Survival);
    set(&mut game, FEET, Block::LAVA);
    ticks(&mut game, 1);
    let saved = game.players[&id].player.save(1);
    assert_eq!(saved.get("Fire"), Some(&blazerod_nbt::Tag::Short(300)));
}

/// Puts on the armor piece of the `Inventory` slot `slot`, with one enchantment.
fn wear(game: &mut Game, id: i32, slot: usize, item: &str, name: &str, level: i32) {
    let mut levels = Compound::new();
    levels.insert(name, Tag::Int(level));
    let mut components = Compound::new();
    components.insert("minecraft:enchantments", Tag::Compound(levels));
    let mut entry = Compound::new();
    entry.insert("Slot", Tag::Byte(0));
    entry.insert("id", Tag::String(item.into()));
    entry.insert("count", Tag::Int(1));
    entry.insert("components", Tag::Compound(components));
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(vec![Tag::Compound(entry)]));
    let read = Inventory::read(&file).slots[0].clone();
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.inventory_mut().slots[slot] = read;
    player.refresh_equipment();
}

#[test]
fn fire_protection_shortens_the_burning() {
    let (mut game, id) = player(GameType::Survival);
    let boots = "minecraft:iron_boots";
    wear(&mut game, id, 36, boots, "minecraft:fire_protection", 4);
    set(&mut game, FEET, Block::LAVA);
    ticks(&mut game, 1);
    // 4 levels of 0.15 less each.
    assert_eq!(fire(&game, id), 120);
}

#[test]
fn frost_walker_spares_from_magma_and_campfires_but_not_from_fire() {
    for (at, block, left) in [
        ([0, -61, 0], Block::MAGMA_BLOCK, 20.0),
        (FEET, Block::CAMPFIRE, 20.0),
        (FEET, Block::FIRE, 19.0),
    ] {
        let (mut game, id) = player(GameType::Survival);
        let boots = "minecraft:iron_boots";
        wear(&mut game, id, 36, boots, "minecraft:frost_walker", 1);
        set(&mut game, at, block);
        ticks(&mut game, 1);
        // Fire is 1, less the protection of the boots.
        assert_eq!(health(&game, id) == 20.0, left == 20.0, "{block:?}");
    }
}

#[test]
fn cauldrons_and_powder_snow_put_fire_out_and_are_spent() {
    let level = |block: Block, level| block.default_state().with_property("level", level).unwrap();
    for (before, after) in [
        (
            level(Block::WATER_CAULDRON, "3"),
            level(Block::WATER_CAULDRON, "2"),
        ),
        (
            level(Block::WATER_CAULDRON, "1"),
            Block::CAULDRON.default_state(),
        ),
        (
            level(Block::POWDER_SNOW_CAULDRON, "3"),
            level(Block::WATER_CAULDRON, "2"),
        ),
        (
            Block::POWDER_SNOW.default_state(),
            Block::AIR.default_state(),
        ),
    ] {
        for burning in [true, false] {
            let (mut game, id) = player(GameType::Survival);
            if burning {
                game.players.get_mut(&id).unwrap().player.fire_ticks = 100;
            }
            assert!(game.chunks.change_block(FEET, before, UPDATE_ALL));
            ticks(&mut game, 1);
            assert!(fire(&game, id) <= 0);
            let now = View::new(&game.chunks).state(FEET);
            assert_eq!(
                now,
                if burning { after } else { before },
                "{before:?} {burning}"
            );
        }
    }
}

#[test]
fn a_spectator_burns_out() {
    let (mut game, id) = player(GameType::Spectator);
    game.players.get_mut(&id).unwrap().player.fire_ticks = 100;
    ticks(&mut game, 2);
    assert_eq!(fire(&game, id), 0);
    assert!(!shown_burning(&game, id));
}

#[test]
fn a_teleport_goes_through_nothing() {
    let (mut game, id) = player(GameType::Survival);
    set(&mut game, [1, -60, 0], Block::LAVA);
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.position = [3.5, -60.0, 0.5];
    playing.teleport();
    ticks(&mut game, 1);
    assert_eq!(health(&game, id), 20.0);
    assert_eq!(fire(&game, id), -IMMUNE_TICKS);
}

fn set_state(game: &mut Game, at: [i32; 3], block: Block, name: &str, value: &'static str) {
    let state = block.default_state().with_property(name, value).unwrap();
    assert!(game.chunks.change_block(at, state, UPDATE_ALL));
}

#[test]
fn death_puts_the_fire_out() {
    for (block, health_left) in [(Block::LAVA, 1.0), (Block::FIRE, 0.5), (Block::AIR, 1.0)] {
        let (mut game, id) = player(GameType::Survival);
        let playing = game.players.get_mut(&id).unwrap();
        playing.player.health = health_left;
        playing.player.fire_ticks = 300;
        // In the air it is the burning which kills.
        if block != Block::AIR {
            set(&mut game, FEET, block);
        }
        ticks(&mut game, 1);
        assert_eq!(health(&game, id), 0.0, "{block:?}");
        assert!(fire(&game, id) <= 0, "{block:?}");
        assert!(!shown_burning(&game, id), "{block:?}");
        ticks(&mut game, 1);
        assert!(!shown_burning(&game, id), "{block:?}");
    }
}

#[test]
fn what_is_passed_through_between_two_ticks_acts() {
    let (mut game, id) = player(GameType::Survival);
    set(&mut game, [1, -60, 0], Block::LAVA);
    go(&mut game, id, [2.5, -60.0, 0.5], true);
    ticks(&mut game, 1);
    assert_eq!(health(&game, id), 16.0);
}

#[test]
fn a_young_berry_bush_does_not_hurt() {
    let (mut game, id) = player(GameType::Survival);
    set(&mut game, FEET, Block::SWEET_BERRY_BUSH);
    ticks(&mut game, 1);
    put(&mut game, id, [0.6, -60.0, 0.5]);
    ticks(&mut game, 1);
    assert_eq!(health(&game, id), 20.0);
}

#[test]
fn lava_stops_the_damage_of_burning_but_its_cauldron_does_not() {
    let kind = DAMAGE_TYPE.registry.id("minecraft:on_fire").unwrap();
    for (block, burns) in [(Block::LAVA, false), (Block::LAVA_CAULDRON, true)] {
        let (mut game, id) = player(GameType::Survival);
        game.players.get_mut(&id).unwrap().player.fire_ticks = 300;
        set(&mut game, FEET, block);
        ticks(&mut game, 1);
        let on_fire = |p: &Clientbound| matches!(p, Clientbound::DamageEvent(e) if e.source_type.0 == i32::from(kind));
        assert_eq!(
            packets(&mut game, id).iter().any(on_fire),
            burns,
            "{block:?}"
        );
    }
}

#[test]
fn the_hiss_is_heard_once_a_second_at_most() {
    let (mut game, id) = player(GameType::Survival);
    set(&mut game, FEET, Block::WATER);
    let hiss = i32::from(SoundEvent::ENTITY_GENERIC_EXTINGUISH_FIRE.id());
    let hisses = |game: &mut Game| {
        game.players.get_mut(&id).unwrap().player.fire_ticks = 100;
        ticks(game, 1);
        let sent = packets(game, id);
        let hissed = |p: &&Clientbound| matches!(p, Clientbound::Sound(s) if s.sound.registered().unwrap() == hiss);
        sent.iter().filter(hissed).count()
    };
    assert_eq!(hisses(&mut game), 1);
    assert_eq!(hisses(&mut game), 0);
    ticks(&mut game, IMMUNE_TICKS as usize);
    assert_eq!(hisses(&mut game), 1);
}

#[test]
fn shallow_lava_is_only_where_it_reaches() {
    for (y, left) in [(-60.0, 16.0), (-59.5, 20.0)] {
        let (mut game, id) = player(GameType::Survival);
        put(&mut game, id, [0.5, y, 0.5]);
        ticks(&mut game, 1);
        set_state(&mut game, FEET, Block::LAVA, "level", "7");
        ticks(&mut game, 1);
        assert_eq!(health(&game, id), left, "{y}");
    }
}

#[test]
fn whatever_kills_a_burning_player_puts_them_out() {
    let (mut game, id) = player(GameType::Survival);
    set(&mut game, FEET, Block::LAVA);
    ticks(&mut game, 1);
    assert!(shown_burning(&game, id));
    assert!(game.hurt(id, "minecraft:generic_kill", f32::MAX));
    assert!(fire(&game, id) <= 0);
    assert!(!shown_burning(&game, id));
    let saved = game.players[&id].player.save(1);
    assert_eq!(saved.get("Fire"), Some(&blazerod_nbt::Tag::Short(0)));
}

#[test]
fn spawn_protection_keeps_cauldron_and_powder_snow_but_the_fire_goes_out() {
    let water = Block::WATER_CAULDRON.default_state();
    for block in [water, Block::POWDER_SNOW.default_state()] {
        let (mut game, id) = player(GameType::Survival);
        game.rules.spawn_protection = 16;
        game.rules.spawn.pos = FEET;
        game.commands.operators.insert(1234, 4);
        game.players.get_mut(&id).unwrap().player.fire_ticks = 100;
        assert!(game.chunks.change_block(FEET, block, UPDATE_ALL));
        ticks(&mut game, 1);
        assert!(fire(&game, id) <= 0);
        assert_eq!(View::new(&game.chunks).state(FEET), block);
    }
}

#[test]
fn what_is_met_last_on_the_way_decides_of_the_fire() {
    for (first, then, burns) in [
        (Block::WATER, Block::LAVA, true),
        (Block::LAVA, Block::WATER, false),
    ] {
        let (mut game, id) = player(GameType::Survival);
        set(&mut game, [1, -60, 0], first);
        // Apart, lest they turn each other to stone.
        set(&mut game, [3, -60, 0], then);
        go(&mut game, id, [3.5, -60.0, 0.5], true);
        ticks(&mut game, 1);
        assert_eq!(fire(&game, id) > 0, burns, "{first:?} then {then:?}");
    }
}

#[test]
fn a_diagonal_goes_axis_by_axis() {
    // Along x first, the longer: the fire beside the start along z is not met.
    for (at, left) in [([1, -60, 0], 19.0), ([0, -60, 1], 20.0)] {
        let (mut game, id) = player(GameType::Survival);
        set(&mut game, at, Block::SOUL_FIRE);
        go(&mut game, id, [2.5, -60.0, 1.5], true);
        ticks(&mut game, 1);
        assert_eq!(health(&game, id) < 20.0, left < 20.0, "{at:?}");
    }
}

#[test]
fn leather_boots_stand_on_powder_snow() {
    let (mut game, id) = player(GameType::Survival);
    set(&mut game, [0, -61, 0], Block::POWDER_SNOW);
    let snow = [0, -61, 0];
    let stands = |game: &Game| {
        let playing = &game.players[&id];
        let view = View::new(&game.chunks);
        let under = Bounds {
            min: [0.2, -60.5, 0.2],
            max: [0.8, -60.1, 0.8],
        };
        assert_eq!(view.state(snow).block(), Block::POWDER_SNOW);
        Collider::default().touches(&view, playing.mover(), under)
    };
    assert!(!stands(&game));
    wear(
        &mut game,
        id,
        36,
        "minecraft:iron_boots",
        "minecraft:unbreaking",
        1,
    );
    assert!(!stands(&game));
    wear(
        &mut game,
        id,
        36,
        "minecraft:leather_boots",
        "minecraft:unbreaking",
        1,
    );
    assert!(stands(&game));
    // Sneaking goes through them.
    let playing = game.players.get_mut(&id).unwrap();
    playing.body.data.set_flag(SHIFT, true);
    assert!(!stands(&game));
}

#[test]
fn every_movement_of_the_tick_is_traversed() {
    let (mut game, id) = player(GameType::Survival);
    // In the corner of two movements, off the straight line from start to end.
    set(&mut game, [0, -60, 3], Block::SOUL_FIRE);
    go(&mut game, id, [0.5, -60.0, 3.5], true);
    go(&mut game, id, [3.5, -60.0, 3.5], true);
    ticks(&mut game, 1);
    assert_eq!(health(&game, id), 18.0);
}

/// Whether a player going along `movements` through a row of blocks reaches the soul fire put
/// at `at`.
fn reaches(at: [i32; 3], movements: &[Movement]) -> bool {
    let (mut game, _) = player(GameType::Survival);
    set(&mut game, at, Block::SOUL_FIRE);
    let view = View::new(&game.chunks);
    touched(
        &view,
        movements,
        crate::game::posture::size(blazerod_protocol::play::entity::Pose::Standing, 1.0),
    )
    .fire
    .is_some()
}

#[test]
fn a_movement_is_followed_for_sixteen_steps() {
    let feet = |x: f64, z: f64| [x, -60.0, z];
    let far = [Movement::straight(feet(0.5, 0.5), feet(30.5, 0.5))];
    assert!(reaches([15, -60, 0], &far));
    assert!(!reaches([16, -60, 0], &far));
    // What is at the end is looked at all the same.
    assert!(!reaches([29, -60, 0], &far));
    assert!(reaches([30, -60, 0], &far));
    // Each movement has its sixteen.
    let two = [
        Movement::straight(feet(0.5, 0.5), feet(10.5, 0.5)),
        Movement::straight(feet(10.5, 0.5), feet(25.5, 0.5)),
    ];
    assert!(reaches([25, -60, 0], &two));
    // The axes of one share them: ten cells along x leave five steps for z.
    let turning = [Movement {
        from: feet(0.5, 0.5),
        to: feet(10.5, 10.5),
        order: Some([1, 0, 2]),
    }];
    assert!(reaches([10, -60, 4], &turning));
    assert!(!reaches([10, -60, 5], &turning));
    assert!(reaches([10, -60, 10], &turning));
}

/// Water and fire reached at the same step: water wins, whatever their order.
#[test]
fn water_met_along_with_fire_puts_it_out() {
    let (mut game, id) = player(GameType::Survival);
    set(&mut game, [0, -60, 0], Block::WATER);
    set(&mut game, [1, -60, 0], Block::SOUL_FIRE);
    put(&mut game, id, [1.0, -60.0, 0.5]);
    let playing = game.players.get_mut(&id).unwrap();
    (playing.damage.last_at, playing.player.fire_ticks) = (None, 100);
    game.tick_hazards();
    assert!(fire(&game, id) <= 0, "{}", fire(&game, id));
}

#[test]
fn a_teleport_forgets_the_movements_of_the_tick() {
    let (mut game, id) = player(GameType::Survival);
    set(&mut game, [0, -60, 3], Block::SOUL_FIRE);
    go(&mut game, id, [0.5, -60.0, 5.5], true);
    game.players.get_mut(&id).unwrap().teleport();
    ticks(&mut game, 1);
    assert_eq!(health(&game, id), 20.0);
}

#[test]
fn the_oldest_two_movements_are_joined_when_there_are_too_many() {
    let (mut game, id) = player(GameType::Survival);
    let travel = &mut game.players.get_mut(&id).unwrap().travel;
    travel.paths.clear();
    for i in 0..=MOVEMENTS {
        let x = f64::from(u32::try_from(i).unwrap());
        travel.record(Movement {
            from: [x, 0.0, 0.0],
            to: [x + 1.0, 0.0, 0.0],
            order: Some([1, 0, 2]),
        });
    }
    assert_eq!(travel.paths.len(), MOVEMENTS);
    let joined = Movement::straight([0.0; 3], [2.0, 0.0, 0.0]);
    assert_eq!(travel.paths[0], joined);
    assert_eq!(travel.paths[1].from, [2.0, 0.0, 0.0]);
}

/// The position is the client's, a little aside of where the movements of the server ended.
#[test]
fn what_lies_between_the_movements_and_the_position_acts() {
    let (mut game, id) = player(GameType::Survival);
    set(&mut game, [1, -60, 0], Block::SOUL_FIRE);
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.position = [0.75, -60.0, 0.5];
    let still = [0.5, -60.0, 0.5];
    playing.travel.paths = vec![Movement::straight(still, still)];
    game.tick_hazards();
    assert_eq!(health(&game, id), 18.0);
}

#[test]
fn a_cell_met_in_an_earlier_movement_is_passed_over() {
    let (mut game, id) = player(GameType::Survival);
    set(&mut game, [1, -60, 0], Block::SOUL_FIRE);
    set(&mut game, [3, -60, 0], Block::WATER);
    // Through the fire to the water, and back: the fire is not met anew, the water stays
    // the last thing met.
    go(&mut game, id, [3.5, -60.0, 0.5], true);
    go(&mut game, id, [1.5, -60.0, 0.5], true);
    // Burning already, past the ticks a player is spared.
    let playing = game.players.get_mut(&id).unwrap();
    (playing.damage.last_at, playing.player.fire_ticks) = (None, 100);
    game.tick_hazards();
    assert!(fire(&game, id) <= 0, "{}", fire(&game, id));
}
