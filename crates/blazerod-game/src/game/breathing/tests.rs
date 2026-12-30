use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;

use blazerod_protocol::play::entity::Pose;

use super::*;
use crate::effect::Instance;
use crate::game::movement::tests::{advance, packets, put, world};
use crate::inventory::Inventory;
use crate::player::WALKED;
use crate::world_change::UPDATE_ALL;

/// The cells of the feet and of the eyes at the spawn.
const FEET: [i32; 3] = [0, -60, 0];
const EYES: [i32; 3] = [0, -59, 0];

fn set(game: &mut Game, at: [i32; 3], block: Block) {
    assert!(
        game.chunks
            .change_block(at, block.default_state(), UPDATE_ALL)
    );
}

fn player(mode: GameType) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    game.set_natural_regeneration(false);
    ticks(&mut game, 30);
    packets(&mut game, id);
    (game, id)
}

fn under_water(mode: GameType) -> (Game, i32) {
    let (mut game, id) = player(mode);
    set(&mut game, FEET, Block::WATER);
    set(&mut game, EYES, Block::WATER);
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

fn air(game: &Game, id: i32) -> i32 {
    game.players[&id].player.air
}

fn give(game: &mut Game, id: i32, effect: MobEffect) {
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.effects.add(effect, Instance::new(10_000, 0));
}

#[test]
fn the_air_runs_out_then_the_player_drowns_each_second() {
    let (mut game, id) = under_water(GameType::Survival);
    ticks(&mut game, 100);
    assert_eq!(air(&game, id), 200);
    // The client is told, one tick behind as for the rest of the synced data.
    let told = |p: &Clientbound| matches!(p, Clientbound::SetEntityData(data) if data.values.iter().any(|v| v.0 == AIR));
    assert!(packets(&mut game, id).iter().any(told));
    ticks(&mut game, 219);
    assert_eq!((air(&game, id), health(&game, id)), (-19, 20.0));
    packets(&mut game, id);
    ticks(&mut game, 1);
    assert_eq!((air(&game, id), health(&game, id)), (0, 18.0));
    let bubbles = |p: &Clientbound| matches!(p, Clientbound::EntityEvent(e) if e.event == DROWN_EVENT && e.entity_id == id);
    assert!(packets(&mut game, id).iter().any(bubbles));
    ticks(&mut game, 20);
    assert_eq!(health(&game, id), 16.0);
}

#[test]
fn out_of_water_and_in_a_bubble_column_the_air_comes_back() {
    for block in [Block::AIR, Block::BUBBLE_COLUMN] {
        let (mut game, id) = under_water(GameType::Survival);
        ticks(&mut game, 100);
        set(&mut game, EYES, block);
        ticks(&mut game, 1);
        assert_eq!(air(&game, id), 204, "{block:?}");
        ticks(&mut game, 100);
        assert_eq!(air(&game, id), MAX_AIR);
    }
}

#[test]
fn effects_creative_and_the_game_rule_spare_from_drowning() {
    for effect in [MobEffect::WATER_BREATHING, MobEffect::CONDUIT_POWER] {
        let (mut game, id) = under_water(GameType::Survival);
        ticks(&mut game, 100);
        give(&mut game, id, effect);
        ticks(&mut game, 10);
        assert_eq!(air(&game, id), 240);
    }
    // The breath of the nautilus keeps the air there is.
    let (mut game, id) = under_water(GameType::Survival);
    ticks(&mut game, 100);
    give(&mut game, id, MobEffect::BREATH_OF_THE_NAUTILUS);
    ticks(&mut game, 100);
    assert_eq!(air(&game, id), 200);

    let (mut game, id) = under_water(GameType::Creative);
    ticks(&mut game, 400);
    assert_eq!(air(&game, id), MAX_AIR);

    let (mut game, id) = under_water(GameType::Survival);
    game.set_damage_rules(true, true, false, true);
    ticks(&mut game, 400);
    assert_eq!(health(&game, id), 20.0);
}

#[test]
fn respiration_spares_breaths() {
    let (mut game, id) = under_water(GameType::Survival);
    let mut levels = Compound::new();
    levels.insert("minecraft:respiration", Tag::Int(3));
    let mut components = Compound::new();
    components.insert("minecraft:enchantments", Tag::Compound(levels));
    let mut entry = Compound::new();
    entry.insert("Slot", Tag::Byte(0));
    entry.insert("id", Tag::String("minecraft:iron_helmet".into()));
    entry.insert("count", Tag::Int(1));
    entry.insert("components", Tag::Compound(components));
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(vec![Tag::Compound(entry)]));
    let helmet = Inventory::read(&file).slots[0].clone();
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.inventory_mut().slots[39] = helmet;
    player.refresh_equipment();
    ticks(&mut game, 200);
    // One breath in four is taken.
    let taken = MAX_AIR - air(&game, id);
    assert!((25..=80).contains(&taken), "{taken}");
}

#[test]
fn a_block_over_the_eyes_suffocates_but_not_glass_or_a_spectator() {
    for (mode, block, left) in [
        (GameType::Survival, Block::STONE, 19.0),
        (GameType::Survival, Block::GLASS, 20.0),
        (GameType::Spectator, Block::STONE, 20.0),
        (GameType::Creative, Block::STONE, 20.0),
    ] {
        let (mut game, id) = player(mode);
        // Feet too: else the player lies down, the eyes under the block.
        set(&mut game, FEET, block);
        set(&mut game, EYES, block);
        ticks(&mut game, 1);
        assert_eq!(health(&game, id), left, "{block:?}");
    }
    // Beside the eyes, closer than the body is wide.
    let (mut game, id) = player(GameType::Survival);
    put(&mut game, id, [0.75, -60.0, 0.5]);
    set(&mut game, [1, -59, 0], Block::STONE);
    game.breathe(id);
    assert_eq!(health(&game, id), 20.0);
    put(&mut game, id, [0.77, -60.0, 0.5]);
    game.breathe(id);
    assert_eq!(health(&game, id), 19.0);
}

#[test]
fn past_the_safe_zone_of_the_border_the_damage_grows() {
    for (x, damage) in [(104.9, 0.0), (106.0, 1.0), (120.0, 3.0)] {
        let (mut game, id) = player(GameType::Survival);
        game.border.absolute_max = 100;
        put(&mut game, id, [x, -60.0, 0.5]);
        game.breathe(id);
        assert_eq!(20.0 - health(&game, id), damage, "{x}");
    }
}

/// The border of `world_border.dat`, 40 wide and shrinking by one block each tick.
#[test]
fn a_shrinking_border_of_the_file_hurts_the_player_it_passes() {
    let (mut game, id) = player(GameType::Survival);
    let mut data = Compound::new();
    for (name, value) in [
        ("center_x", 0.0),
        ("center_z", 0.0),
        ("size", 40.0),
        ("lerp_target", 2.0),
        ("damage_per_block", 1.0),
        ("safe_zone", 0.0),
    ] {
        data.insert(name, Tag::Double(value));
    }
    data.insert("lerp_time", Tag::Long(38));
    data.insert("warning_blocks", Tag::Int(5));
    data.insert("warning_time", Tag::Int(300));
    assert!(game.load_border(&Tag::Compound(data)));
    put(&mut game, id, [7.5, -60.0, 0.5]);

    ticks(&mut game, 20);
    assert_eq!(health(&game, id), 20.0);
    let Some(Tag::Compound(saved)) = game.take_border() else {
        panic!("a moving border is to be saved");
    };
    assert_eq!(saved.get("size"), Some(&Tag::Double(20.0)));
    assert_eq!(saved.get("lerp_time"), Some(&Tag::Long(18)));

    ticks(&mut game, 30);
    assert!(health(&game, id) < 20.0);
    assert!(game.take_border().is_some());
    ticks(&mut game, 1);
    assert_eq!(game.take_border(), None, "a still border is left alone");
}

/// Under a safe zone of less than nothing, the side of the box past the edge is what counts.
#[test]
fn the_width_of_the_player_counts_at_the_border() {
    for (x, pose, damage) in [
        (99.5, Pose::Standing, 0.0),
        (99.9, Pose::Standing, 1.0),
        (99.85, Pose::Standing, 1.0),
        (99.85, Pose::Sleeping, 0.0),
    ] {
        let (mut game, id) = player(GameType::Survival);
        game.players.get_mut(&id).unwrap().body.pose = pose;
        game.border.absolute_max = 100;
        game.border.safe_zone = -3.0;
        put(&mut game, id, [x, -60.0, 0.5]);
        game.breathe(id);
        assert_eq!(20.0 - health(&game, id), damage, "{x}");
    }
}

#[test]
fn the_game_rule_of_falls_spares_from_a_fall_and_nothing_else() {
    let (mut game, id) = player(GameType::Survival);
    game.set_damage_rules(true, false, true, true);
    assert!(!game.hurt(id, "minecraft:fall", 5.0));
    assert_eq!(health(&game, id), 20.0);
    assert!(game.hurt(id, "minecraft:cactus", 5.0));
}

#[test]
fn the_void_hurts_everyone() {
    for mode in [GameType::Survival, GameType::Creative, GameType::Spectator] {
        let (mut game, id) = player(mode);
        put(&mut game, id, [0.5, -128.1, 0.5]);
        game.fall_out_of_world(id);
        assert_eq!(health(&game, id), 16.0, "{mode:?}");
        let (mut game, id) = player(mode);
        put(&mut game, id, [0.5, -127.9, 0.5]);
        game.fall_out_of_world(id);
        assert_eq!(health(&game, id), 20.0);
    }
}

#[test]
fn the_air_is_kept_in_the_player_file() {
    let (mut game, id) = under_water(GameType::Survival);
    ticks(&mut game, 10);
    let saved = game.players[&id].player.save(1);
    assert_eq!(saved.get("Air"), Some(&Tag::Short(290)));
}

#[test]
fn magma_burns_who_stands_on_its_edge() {
    let (mut game, id) = player(GameType::Survival);
    set(&mut game, [1, -61, 0], Block::MAGMA_BLOCK);
    set(&mut game, [0, -61, 0], Block::AIR);
    // The centre is over the hole, the box still on the magma.
    put(&mut game, id, [0.9, -60.0, 0.5]);
    ticks(&mut game, 1);
    assert_eq!(health(&game, id), 19.0);
}

#[test]
fn a_sleeper_is_not_in_a_wall() {
    let (mut game, id) = player(GameType::Survival);
    set(&mut game, FEET, Block::STONE);
    game.players.get_mut(&id).unwrap().body.pose = Pose::Sleeping;
    assert!(!game.in_wall(id));
    game.players.get_mut(&id).unwrap().body.pose = Pose::Swimming;
    assert!(game.in_wall(id));
}

#[test]
fn lava_takes_no_air() {
    let (mut game, id) = player(GameType::Survival);
    set(&mut game, FEET, Block::LAVA);
    set(&mut game, EYES, Block::LAVA);
    ticks(&mut game, 5);
    assert_eq!(air(&game, id), MAX_AIR);
}

#[test]
fn a_wall_is_judged_before_the_border() {
    let (mut game, id) = player(GameType::Survival);
    game.rules.max_world_size = 1;
    put(&mut game, id, [20.5, -60.0, 0.5]);
    set(&mut game, [20, -59, 0], Block::STONE);
    game.breathe(id);
    // 1 of the wall, not 2 of the border.
    assert_eq!(health(&game, id), 19.0);
}

#[test]
fn a_turtle_helmet_gives_ten_seconds_of_breath() {
    let (mut game, id) = player(GameType::Survival);
    wear(&mut game, id, 39, "minecraft:turtle_helmet");
    ticks(&mut game, 1);
    let breathing = |game: &Game| {
        let effects = &game.players[&id].player.effects;
        effects.get(MobEffect::WATER_BREATHING).map(|i| i.duration)
    };
    // Given after the air is judged, and ticked once with the other effects.
    assert_eq!(breathing(&game), Some(199));
    set(&mut game, FEET, Block::WATER);
    set(&mut game, EYES, Block::WATER);
    ticks(&mut game, 150);
    assert_eq!(air(&game, id), MAX_AIR);
    ticks(&mut game, 100);
    assert!(air(&game, id) < MAX_AIR);
}

fn wear(game: &mut Game, id: i32, slot: usize, item: &str) {
    let mut entry = Compound::new();
    entry.insert("Slot", Tag::Byte(0));
    entry.insert("id", Tag::String(item.into()));
    entry.insert("count", Tag::Int(1));
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(vec![Tag::Compound(entry)]));
    let read = Inventory::read(&file).slots[0].clone();
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.inventory_mut().slots[slot] = read;
    player.refresh_equipment();
}

/// What a tick reads of the attributes is kept: under water and in lava, no tick walks the list
/// of the file, however long (#805).
#[test]
fn a_tick_does_not_walk_the_list_of_the_file() {
    for block in [Block::WATER, Block::LAVA] {
        let (mut game, id) = player(GameType::Survival);
        set(&mut game, FEET, block);
        set(&mut game, EYES, block);
        let mut entry = Compound::new();
        entry.insert("id", Tag::String("minecraft:oxygen_bonus".into()));
        let list = Tag::List(vec![Tag::Compound(entry)]);
        let held = &mut game.players.get_mut(&id).unwrap().player;
        held.set_file_attributes(list);
        // No damage, whose armor is read at each hit, not at each tick.
        held.abilities.invulnerable = true;
        ticks(&mut game, 1);
        WALKED.with(|walked| walked.set(0));
        ticks(&mut game, 40);
        assert_eq!(WALKED.with(std::cell::Cell::get), 0, "{block:?}");
        let burns = game.players[&id].player.fire_ticks > 0;
        assert_eq!(burns, block == Block::LAVA);
    }
}
