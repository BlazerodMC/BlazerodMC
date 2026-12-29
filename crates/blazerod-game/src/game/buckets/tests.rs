use blazerod_data::packets::play::clientbound as ids;
use blazerod_data::{Block, BlockState, Item, properties};
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::movement::tests::{FLOOR, world};
use crate::game::{Game, Input, Out};
use crate::inventory::{OFFHAND, Slot, Stack};
use crate::world_change::UPDATE_ALL;

const Y: i32 = FLOOR as i32;
/// The block the player of these tests points at, on the floor beside him.
const AT: [i32; 3] = [2, Y, 0];

fn item(name: &str) -> Item {
    Item::from_name(name).expect("item")
}

/// A player with `count` of `held` in the first slot, which is selected.
fn holding(mode: GameType, held: &str, count: i32) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
    inventory.slots[0] = Slot::Stack(Stack::plain(item(held), count));
    game.take_out(id);
    (game, id)
}

fn put(game: &mut Game, at: [i32; 3], state: BlockState) {
    assert!(game.chunks.change_block(at, state, UPDATE_ALL));
}

fn state_at(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).expect("chunk")
}

/// Uses the bucket while looking at `point`.
fn use_towards(game: &mut Game, id: i32, point: [f64; 3]) {
    let [x, y, z] = game.players[&id].player.position;
    let [dx, dy, dz] = [point[0] - x, point[1] - (y + 1.62), point[2] - z];
    let yaw = (-dx).atan2(dz).to_degrees() as f32;
    let pitch = -dy.atan2(dx.hypot(dz)).to_degrees() as f32;
    let used = Input::UseItem {
        offhand: false,
        sequence: 1,
        rotation: [yaw, pitch],
    };
    game.input(id, used).unwrap();
}

/// Looking at the middle of the floor under `AT`.
fn use_on_floor(game: &mut Game, id: i32) {
    let floor = [f64::from(AT[0]) + 0.5, f64::from(Y), f64::from(AT[2]) + 0.5];
    use_towards(game, id, floor);
}

/// The names and counts of the stacks the player has.
fn held(game: &Game, id: i32) -> Vec<(usize, &'static str, i32)> {
    let inventory = game.players[&id].player.inventory();
    let slots = inventory.slots.iter().enumerate();
    slots
        .filter_map(|(at, slot)| match slot {
            Slot::Stack(stack) => Some((at, stack.kind.item.name(), stack.count)),
            _ => None,
        })
        .collect()
}

fn sounds(game: &mut Game, id: i32) -> usize {
    let sound = |out: &Out| matches!(out, Out::Packet(body) if i32::from(body[0]) == ids::SOUND);
    game.take_out(id).iter().filter(|out| sound(out)).count()
}

#[test]
fn a_water_bucket_is_poured_against_the_face_and_filled_again() {
    let (mut game, id) = holding(GameType::Survival, "minecraft:water_bucket", 1);
    use_on_floor(&mut game, id);
    assert_eq!(state_at(&game, AT), Block::WATER.default_state());
    assert_eq!(held(&game, id), [(0, "minecraft:bucket", 1)]);
    // Its own client plays it for itself.
    assert_eq!(sounds(&mut game, id), 0);
    use_on_floor(&mut game, id);
    assert!(state_at(&game, AT).air());
    assert_eq!(held(&game, id), [(0, "minecraft:water_bucket", 1)]);
}

#[test]
fn one_bucket_of_a_stack_is_filled_and_goes_elsewhere() {
    let (mut game, id) = holding(GameType::Survival, "minecraft:bucket", 16);
    put(&mut game, AT, Block::LAVA.default_state());
    use_towards(&mut game, id, [2.5, f64::from(Y) + 0.5, 0.5]);
    assert!(state_at(&game, AT).air());
    let all = [(0, "minecraft:bucket", 15), (1, "minecraft:lava_bucket", 1)];
    assert_eq!(held(&game, id), all);

    // With no room for the full one, it is thrown.
    let stone = Slot::Stack(Stack::plain(item("minecraft:stone"), 64));
    let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
    inventory.slots[1..36].fill(stone.clone());
    inventory.slots[OFFHAND] = stone;
    put(&mut game, AT, Block::WATER.default_state());
    use_towards(&mut game, id, [2.5, f64::from(Y) + 0.5, 0.5]);
    assert!(state_at(&game, AT).air());
    assert_eq!(held(&game, id)[0], (0, "minecraft:bucket", 14));
    let thrown: Vec<_> = game
        .items()
        .iter()
        .map(|e| e.stack.kind.item.name())
        .collect();
    assert_eq!(thrown, ["minecraft:water_bucket"]);
}

#[test]
fn a_creative_player_keeps_his_bucket_and_gets_a_full_one_once() {
    let (mut game, id) = holding(GameType::Creative, "minecraft:bucket", 1);
    for _ in 0..2 {
        put(&mut game, AT, Block::WATER.default_state());
        use_towards(&mut game, id, [2.5, f64::from(Y) + 0.5, 0.5]);
        assert!(state_at(&game, AT).air());
    }
    let all = [(0, "minecraft:bucket", 1), (1, "minecraft:water_bucket", 1)];
    assert_eq!(held(&game, id), all);
}

#[test]
fn a_creative_player_pours_without_emptying_his_bucket() {
    let (mut game, id) = holding(GameType::Creative, "minecraft:water_bucket", 1);
    use_on_floor(&mut game, id);
    assert_eq!(state_at(&game, AT), Block::WATER.default_state());
    assert_eq!(held(&game, id), [(0, "minecraft:water_bucket", 1)]);
}

#[test]
fn a_slab_takes_the_water_and_gives_it_back() {
    let (mut game, id) = holding(GameType::Survival, "minecraft:water_bucket", 1);
    let slab = Block::OAK_SLAB.default_state();
    put(&mut game, AT, slab);
    let on_it = [2.5, f64::from(Y) + 0.5, 0.5];
    use_towards(&mut game, id, on_it);
    let wet = state_at(&game, AT);
    assert_eq!(wet.get(properties::WATERLOGGED), Some(true));
    use_towards(&mut game, id, on_it);
    assert_eq!(state_at(&game, AT), slab);
    assert_eq!(held(&game, id), [(0, "minecraft:water_bucket", 1)]);
}

#[test]
fn a_sneaking_player_pours_beside_the_block_rather_than_into_it() {
    let (mut game, id) = holding(GameType::Survival, "minecraft:water_bucket", 1);
    let slab = Block::OAK_SLAB.default_state();
    put(&mut game, AT, slab);
    game.input(id, Input::Sneak(true)).unwrap();
    game.tick();
    // His eye is 0.35 lower than the point is computed from.
    use_towards(&mut game, id, [2.5, f64::from(Y) + 0.85, 0.5]);
    assert_eq!(state_at(&game, AT), slab);
    let above = [AT[0], AT[1] + 1, AT[2]];
    assert_eq!(state_at(&game, above), Block::WATER.default_state());
}

#[test]
fn a_creative_player_alone_takes_the_water_of_a_barrier() {
    let wet = Block::BARRIER.default_state();
    let wet = wet.set(properties::WATERLOGGED, true).unwrap();
    for (mode, taken) in [(GameType::Survival, false), (GameType::Creative, true)] {
        let (mut game, id) = holding(mode, "minecraft:bucket", 1);
        put(&mut game, AT, wet);
        use_towards(&mut game, id, [2.5, f64::from(Y) + 0.5, 0.5]);
        let left = state_at(&game, AT).get(properties::WATERLOGGED);
        assert_eq!(left, Some(!taken), "{mode:?}");
    }
}

/// A bubble column is a liquid: nothing of it breaks, so no event says it did.
#[test]
fn a_bucket_poured_onto_a_bubble_column_breaks_nothing() {
    let (mut game, id) = holding(GameType::Survival, "minecraft:water_bucket", 1);
    put(&mut game, AT, Block::BUBBLE_COLUMN.default_state());
    game.take_out(id);
    use_on_floor(&mut game, id);
    assert_eq!(state_at(&game, AT), Block::WATER.default_state());
    // What broke is told at the end of the tick.
    game.tick();
    let broke = |out: &Out| {
        matches!(out, Out::Packet(body)
            if i32::from(body[0]) == ids::LEVEL_EVENT && body[1..5] == 2001_i32.to_be_bytes())
    };
    assert!(!game.take_out(id).iter().any(broke));
}

#[test]
fn powder_snow_fills_a_bucket() {
    let (mut game, id) = holding(GameType::Survival, "minecraft:bucket", 1);
    put(&mut game, AT, Block::POWDER_SNOW.default_state());
    game.take_out(id);
    use_towards(&mut game, id, [2.5, f64::from(Y) + 0.5, 0.5]);
    // Its id, then `LevelEvent.PARTICLES_DESTROY_BLOCK`.
    let broke = |out: &Out| {
        matches!(out, Out::Packet(body)
            if i32::from(body[0]) == ids::LEVEL_EVENT && body[1..5] == 2001_i32.to_be_bytes())
    };
    assert!(game.take_out(id).iter().any(broke));
    assert!(state_at(&game, AT).air());
    assert_eq!(held(&game, id), [(0, "minecraft:powder_snow_bucket", 1)]);
}

#[test]
fn a_bucket_is_refused_where_the_player_may_not_build() {
    let kept = [(0, "minecraft:water_bucket", 1)];
    let (mut game, id) = holding(GameType::Adventure, "minecraft:water_bucket", 1);
    use_on_floor(&mut game, id);
    assert!(state_at(&game, AT).air());
    assert_eq!(held(&game, id), kept);

    let (mut game, id) = holding(GameType::Survival, "minecraft:water_bucket", 1);
    game.rules.spawn_protection = 16;
    game.commands.operators.insert(99, 4);
    use_on_floor(&mut game, id);
    assert!(state_at(&game, AT).air());
    assert_eq!(held(&game, id), kept);
}

#[test]
fn a_bucket_stays_still_past_the_border_and_in_spectator_mode() {
    let kept = [(0, "minecraft:water_bucket", 1)];
    let (mut game, id) = holding(GameType::Survival, "minecraft:water_bucket", 1);
    game.border.absolute_max = 2;
    use_on_floor(&mut game, id);
    assert!(state_at(&game, AT).air());
    assert_eq!(held(&game, id), kept);

    let (mut game, id) = holding(GameType::Spectator, "minecraft:water_bucket", 1);
    use_on_floor(&mut game, id);
    assert!(state_at(&game, AT).air());
    assert_eq!(held(&game, id), kept);
}

#[test]
fn water_evaporates_where_the_dimension_says() {
    let (mut game, id) = holding(GameType::Survival, "minecraft:water_bucket", 1);
    game.chunks.fluid_rules.water_evaporates = true;
    use_on_floor(&mut game, id);
    assert!(state_at(&game, AT).air());
    assert_eq!(held(&game, id), [(0, "minecraft:bucket", 1)]);
}
