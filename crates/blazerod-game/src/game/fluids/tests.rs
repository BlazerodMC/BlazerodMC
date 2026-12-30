use blazerod_data::packets::play::clientbound as ids;
use blazerod_data::{Block, BlockState, Fluid, SoundEvent, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::Direction;
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::movement::tests::{FLOOR, world, world_of};
use crate::game::{Game, Input, Out};
use crate::world_change::UPDATE_ALL;

const Y: i32 = FLOOR as i32;

fn state_at(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).expect("chunk")
}

fn ticks(game: &mut Game, count: usize) {
    for _ in 0..count {
        game.tick();
    }
}

fn place(game: &mut Game, at: [i32; 3], block: Block) {
    assert!(
        game.chunks
            .change_block(at, block.default_state(), UPDATE_ALL)
    );
}

/// The bodies of the packets `id` has received with this packet id.
fn told(game: &mut Game, id: i32, packet: i32) -> Vec<Vec<u8>> {
    let body = |out: Out| match out {
        Out::Packet(body) if i32::from(body[0]) == packet => Some(body.to_vec()),
        _ => None,
    };
    game.take_out(id).into_iter().filter_map(body).collect()
}

#[test]
fn water_flows_one_block_every_five_ticks_and_dries_without_its_source() {
    let (mut game, id) = world(GameType::Survival, &[]);
    place(&mut game, [3, Y, 3], Block::WATER);
    let water = |game: &Game, x| {
        let state = state_at(game, [x, Y, 3]);
        (state.block() == Block::WATER).then(|| state.get(properties::LEVEL).unwrap())
    };
    for distance in 1..=3 {
        ticks(&mut game, 4);
        assert_eq!(water(&game, 3 + distance), None, "{distance}");
        game.take_out(id);
        ticks(&mut game, 1);
        assert_eq!(water(&game, 3 + distance), Some(distance as u8));
        assert!(!told(&mut game, id, ids::SECTION_BLOCKS_UPDATE).is_empty());
    }
    ticks(&mut game, 100);
    assert_eq!([water(&game, 10), water(&game, 11)], [Some(7), None]);
    place(&mut game, [3, Y, 3], Block::AIR);
    ticks(&mut game, 200);
    assert!((-4..=10).all(|x| water(&game, x).is_none()));
}

#[test]
fn what_water_washes_away_drops_and_lava_hisses() {
    let (mut game, _) = world(GameType::Survival, &[([4, Y, 3], Block::TORCH)]);
    game.loot.spawned.clear();
    place(&mut game, [3, Y, 3], Block::WATER);
    ticks(&mut game, 5);
    assert_eq!(state_at(&game, [4, Y, 3]).block(), Block::WATER);
    let drops = std::mem::take(&mut game.loot.spawned);
    let names: Vec<_> = drops
        .iter()
        .flat_map(|drops| &drops.stacks)
        .map(|stack| stack.item.name())
        .collect();
    assert_eq!(names, ["minecraft:torch"]);

    let (mut game, id) = world(GameType::Survival, &[([4, Y, 3], Block::TORCH)]);
    place(&mut game, [3, Y, 3], Block::LAVA);
    ticks(&mut game, 29);
    assert_eq!(state_at(&game, [4, Y, 3]).block(), Block::TORCH);
    game.take_out(id);
    ticks(&mut game, 1);
    assert_eq!(state_at(&game, [4, Y, 3]).block(), Block::LAVA);
    let events = told(&mut game, id, ids::LEVEL_EVENT);
    let fizz = |body: &Vec<u8>| body[1..5] == 1501_i32.to_be_bytes();
    assert_eq!(events.iter().filter(|body| fizz(body)).count(), 1);
}

#[test]
fn a_head_washed_away_keeps_whose_it_is() {
    let head = [4, Y, 3];
    let (mut game, _) = world(GameType::Survival, &[(head, Block::PLAYER_HEAD)]);
    let mut entity = Compound::new();
    for (key, value) in [("x", 4), ("y", Y), ("z", 3)] {
        entity.insert(key, Tag::Int(value));
    }
    entity.insert("custom_name", Tag::String("Kept".into()));
    game.chunks.keep_block_entity(head, entity);
    place(&mut game, [3, Y, 3], Block::WATER);
    game.loot.spawned.clear();
    ticks(&mut game, 5);
    assert_eq!(state_at(&game, head).block(), Block::WATER);
    let mut items = game.items().iter();
    let item = items.next().expect("the head").stack.clone();
    let Some(Tag::Compound(components)) = item.kind.raw.get("components") else {
        panic!("no components");
    };
    let name = components.get("minecraft:custom_name");
    assert_eq!(name, Some(&Tag::String("Kept".into())));
}

/// The torch goes with its support: the water beside it, which is not beside what the player
/// wrote, asks for its tick.
#[test]
fn a_liquid_beside_a_block_which_lost_its_support_looks_again() {
    let (mut game, _) = world(GameType::Survival, &[]);
    place(&mut game, [3, Y, 3], Block::STONE);
    place(&mut game, [3, Y + 1, 3], Block::TORCH);
    let at = [4, Y + 1, 3];
    let flowing = Block::WATER.default_state();
    let flowing = flowing.set(properties::LEVEL, 3).unwrap();
    assert!(game.chunks.change_block(at, flowing, 0));
    // The tick that placing it asked for is taken out: it would dry this water.
    game.chunks.set_tick_time(1_000);
    assert_eq!(game.chunks.due_fluid_ticks(|_| true).len(), 1);
    let chunk = at_chunk(at);
    let asked = |game: &Game| {
        let saved = game.chunks.fluid_ticks.saved(chunk);
        saved.iter().any(|tick| tick.pos == at)
    };
    assert!(!asked(&game));
    place(&mut game, [3, Y, 3], Block::AIR);
    assert_eq!(state_at(&game, [3, Y + 1, 3]).block(), Block::AIR);
    assert!(asked(&game));
}

/// The loot tables are vanilla's. These stand without a support.
#[test]
fn what_water_washes_away_gives_what_its_table_says() {
    for (block, item) in [
        (Block::POPPY, "minecraft:poppy"),
        (Block::REDSTONE_WIRE, "minecraft:redstone"),
        (Block::COBWEB, "minecraft:string"),
    ] {
        let at = [4, Y, 3];
        let (mut game, _) = world(GameType::Survival, &[(at, block)]);
        game.loot.spawned.clear();
        place(&mut game, [3, Y, 3], Block::WATER);
        ticks(&mut game, 5);
        assert_eq!(
            state_at(&game, at).block(),
            Block::WATER,
            "{}",
            block.name()
        );
        let drops = std::mem::take(&mut game.loot.spawned);
        let stacks = drops.iter().flat_map(|drops| &drops.stacks);
        let names: Vec<_> = stacks.map(|stack| stack.item.name()).collect();
        assert_eq!(names, [item], "{}", block.name());
    }
}

#[test]
fn water_puts_out_a_candle_and_fills_a_slab() {
    let candle = Block::CANDLE.default_state();
    let candle = candle.set(properties::LIT, true).unwrap();
    let slab = Block::OAK_SLAB.default_state();
    // Water only fills a block with a source: two sources beside each.
    let (mut game, id) = world_of(
        GameType::Survival,
        &[([4, Y, 3], candle), ([8, Y, 3], slab)],
    );
    for x in [3, 5, 7, 9] {
        place(&mut game, [x, Y, 3], Block::WATER);
    }
    game.take_out(id);
    ticks(&mut game, 5);
    for at in [[4, Y, 3], [8, Y, 3]] {
        assert_eq!(state_at(&game, at).get(properties::WATERLOGGED), Some(true));
    }
    assert_eq!(state_at(&game, [4, Y, 3]).get(properties::LIT), Some(false));
    let sounds = told(&mut game, id, ids::SOUND);
    assert_eq!(sounds.len(), 1);
    // The sound is its id plus one, a VarInt of two bytes.
    let sound = u16::from(sounds[0][1] & 127) | u16::from(sounds[0][2]) << 7;
    assert_eq!(sound, SoundEvent::BLOCK_CANDLE_EXTINGUISH.id() + 1);
}

#[test]
fn an_opened_waterlogged_trapdoor_lets_its_water_out() {
    // A copper one is a `TrapDoorBlock` of another class.
    for block in [Block::OAK_TRAPDOOR, Block::COPPER_TRAPDOOR] {
        an_opened_trapdoor(block);
    }
}

fn an_opened_trapdoor(block: Block) {
    let trapdoor = block.default_state();
    let trapdoor = trapdoor.set(properties::WATERLOGGED, true).unwrap();
    let at = [2, Y, 0];
    let (mut game, id) = world_of(GameType::Survival, &[(at, trapdoor)]);
    ticks(&mut game, 20);
    assert_eq!(state_at(&game, [3, Y, 0]).block(), Block::AIR);
    let [x, y, z] = at;
    let click = Input::UseItemOn {
        position: BlockPos { x, y, z },
        face: Direction::Up,
        cursor: [0.5, 0.2, 0.5],
        sequence: 1,
        offhand: false,
    };
    game.input(id, click).unwrap();
    assert_eq!(state_at(&game, at).get(properties::OPEN), Some(true));
    assert_eq!(game.chunks.fluid_ticks.saved(at_chunk(at)).len(), 1);
    ticks(&mut game, 5);
    assert_eq!(state_at(&game, [3, Y, 0]).block(), Block::WATER);
}

fn at_chunk([x, _, z]: [i32; 3]) -> blazerod_world::ChunkPos {
    blazerod_world::ChunkPos {
        x: x >> 4,
        z: z >> 4,
    }
}

#[test]
fn a_game_tick_takes_at_most_65536_fluid_ticks() {
    let (mut game, _) = world(GameType::Survival, &[]);
    let origin = at_chunk([0, 0, 0]);
    for i in 0..65_537 {
        let pos = [i & 15, Y + (i >> 8), (i >> 4) & 15];
        game.chunks.schedule_fluid_tick(pos, Fluid::WATER, 0);
    }
    game.tick();
    assert_eq!(game.chunks.fluid_ticks.saved(origin).len(), 1);
}

#[test]
fn a_sponge_tears_up_water_plants_and_dries_where_water_evaporates() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let at = [6, Y, 3];
    // The plants stand in their own water, and drop without the particles of a broken block.
    let kelp = [7, Y, 3];
    let seagrass = [5, Y, 3];
    for (pos, block) in [(kelp, Block::KELP), (seagrass, Block::SEAGRASS)] {
        assert!(game.chunks.change_block(pos, block.default_state(), 0));
    }
    game.take_out(id);
    game.loot.spawned.clear();
    place(&mut game, at, Block::SPONGE);
    ticks(&mut game, 1);
    assert_eq!(state_at(&game, at).block(), Block::WET_SPONGE);
    assert!(state_at(&game, kelp).air() && state_at(&game, seagrass).air());
    let drops = std::mem::take(&mut game.loot.spawned);
    let stacks = drops.iter().flat_map(|drops| &drops.stacks);
    let names: Vec<_> = stacks.map(|stack| stack.item.name()).collect();
    assert_eq!(names, ["minecraft:kelp"]);
    assert!(told(&mut game, id, ids::LEVEL_EVENT).is_empty());

    // Placed where water evaporates, a wet sponge dries at once.
    game.chunks.fluid_rules.water_evaporates = true;
    let other = [2, Y, 0];
    place(&mut game, other, Block::WET_SPONGE);
    ticks(&mut game, 1);
    assert_eq!(state_at(&game, other).block(), Block::SPONGE);
    let events = told(&mut game, id, ids::LEVEL_EVENT);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0][1..5], 2009_i32.to_be_bytes());
}

/// `max-chained-neighbor-updates` counts what a sponge asks for too.
#[test]
fn a_sponge_reached_by_water_respects_the_limit_of_chained_updates() {
    let (mut game, _) = world(GameType::Survival, &[]);
    place(&mut game, [3, Y, 3], Block::SPONGE);
    game.chunks.max_chained = Some(0);
    place(&mut game, [4, Y, 3], Block::WATER);
    assert_eq!(state_at(&game, [3, Y, 3]).block(), Block::SPONGE);
    game.chunks.max_chained = Some(100);
    place(&mut game, [3, Y, 4], Block::WATER);
    assert_eq!(state_at(&game, [3, Y, 3]).block(), Block::WET_SPONGE);
    assert!(state_at(&game, [4, Y, 3]).air());
}

/// With room for one update only, all that the sponge asks for is left out, and nothing after
/// it: the cut is said all the same.
#[test]
fn a_chain_cut_among_the_writes_of_a_sponge_is_logged() {
    let (mut game, _) = world(GameType::Survival, &[]);
    place(&mut game, [3, Y, 3], Block::SPONGE);
    game.chunks.max_chained = Some(1);
    crate::logged::install();
    place(&mut game, [4, Y, 3], Block::WATER);
    assert_eq!(state_at(&game, [3, Y, 3]).block(), Block::WET_SPONGE);
    crate::logged::assert_logged(log::Level::Error, "too many chained neighbour updates");
}

#[test]
fn dust_whose_block_goes_is_dropped() {
    let at = [4, Y, 3];
    let (mut game, _) = world(GameType::Survival, &[(at, Block::REDSTONE_WIRE)]);
    game.loot.spawned.clear();
    place(&mut game, [4, Y - 1, 3], Block::AIR);
    ticks(&mut game, 1);
    assert_eq!(state_at(&game, at).block(), Block::AIR);
    let drops = std::mem::take(&mut game.loot.spawned);
    let stacks = drops.iter().flat_map(|drops| &drops.stacks);
    let names: Vec<_> = stacks.map(|stack| stack.item.name()).collect();
    assert_eq!(names, ["minecraft:redstone"]);
}

#[test]
fn a_redstone_torch_whose_block_goes_is_dropped() {
    for (torch, support) in [
        (Block::REDSTONE_TORCH, [4, Y - 1, 3]),
        // It looks north, so it hangs on the block to the south.
        (Block::REDSTONE_WALL_TORCH, [4, Y, 4]),
    ] {
        let at = [4, Y, 3];
        let edits = [(support, Block::STONE), (at, torch)];
        let (mut game, _) = world(GameType::Survival, &edits);
        game.loot.spawned.clear();
        place(&mut game, support, Block::AIR);
        ticks(&mut game, 1);
        assert_eq!(state_at(&game, at).block(), Block::AIR, "{torch:?}");
        let drops = std::mem::take(&mut game.loot.spawned);
        let stacks = drops.iter().flat_map(|drops| &drops.stacks);
        let names: Vec<_> = stacks.map(|stack| stack.item.name()).collect();
        assert_eq!(names, ["minecraft:redstone_torch"], "{torch:?}");
    }
}

#[test]
fn a_game_tick_processes_the_chunks_which_tick() {
    let (mut game, _) = crate::game::movement::tests::world(GameType::Creative, &[]);
    let pos = ChunkPos { x: 0, z: 0 };
    game.chunks.want(pos, false);
    game.chunks.want(pos, true);
    game.chunk_loaded(pos, Ok(crate::post_processing::tests::generated(pos)));
    crate::game::movement::tests::advance(&mut game, &[]);
    // The water over magma which its generation marked.
    let above = game.chunks.block_state(0, -59, 0).expect("loaded");
    assert_eq!(above.block(), Block::BUBBLE_COLUMN);
}

/// A chunk which is full and no more does not tick blocks, whatever is around it.
#[test]
fn a_chunk_which_does_not_tick_blocks_keeps_its_marks() {
    let (mut game, _) = crate::game::movement::tests::world(GameType::Creative, &[]);
    let level = |game: &Game, x| game.tickets.levels(ChunkPos { x, z: 0 }).loading;
    let x = (0..64)
        .find(|&x| level(&game, x) == crate::chunk_levels::FULL_LEVEL)
        .expect("a chunk at the edge");
    let pos = ChunkPos { x, z: 0 };
    // Past it, nothing is asked for: these are given by hand.
    for z in -1..=1 {
        let beyond = ChunkPos { x: x + 1, z };
        game.chunks.want(beyond, true);
        game.chunk_loaded(beyond, Ok(crate::post_processing::tests::generated(beyond)));
    }
    game.chunks.want(pos, false);
    game.chunks.want(pos, true);
    game.chunk_loaded(pos, Ok(crate::post_processing::tests::generated(pos)));
    assert!(game.chunks.is_surrounded(pos));
    crate::game::movement::tests::advance(&mut game, &[]);
    let above = game.chunks.block_state(x * 16, -59, 0).expect("loaded");
    assert_eq!(above.block(), Block::WATER);
}

/// What a tick does not get to is done in the next one, the chunk under the player first,
/// and the player is told.
#[test]
fn a_game_tick_does_so_many_marks_and_leaves_the_rest_to_the_next() {
    let (mut game, id) = crate::game::movement::tests::world(GameType::Creative, &[]);
    let fence = Block::OAK_FENCE.default_state();
    let mut marks = vec![[1, -59, 1]; crate::post_processing::MARKS_A_TICK];
    marks.push([5, -59, 5]);
    let blocks = [([5, -59, 5], fence), ([6, -59, 5], fence)];
    let under = ChunkPos { x: 0, z: 0 };
    let far = ChunkPos { x: 3, z: 0 };
    // The far one comes first.
    for (pos, chunk) in [
        (far, crate::post_processing::tests::generated(far)),
        (
            under,
            crate::post_processing::tests::with_marks(under, &blocks, &marks),
        ),
    ] {
        game.chunks.want(pos, false);
        game.chunks.want(pos, true);
        game.chunk_loaded(pos, Ok(chunk));
    }
    let block = |game: &Game, x, y, z| game.chunks.block_state(x, y, z).expect("loaded");
    crate::game::movement::tests::advance(&mut game, &[]);
    assert_eq!(block(&game, 5, -59, 5), fence);
    assert_eq!(block(&game, 48, -59, 0).block(), Block::WATER);
    game.take_out(id);

    crate::game::movement::tests::advance(&mut game, &[]);
    assert_ne!(block(&game, 5, -59, 5), fence);
    assert_eq!(block(&game, 48, -59, 0).block(), Block::BUBBLE_COLUMN);
    let told = crate::game::movement::tests::packets(&mut game, id)
        .into_iter()
        .any(|packet| {
            matches!(packet, Clientbound::BlockUpdate(update)
                if (update.position.x, update.position.y, update.position.z) == (5, -59, 5))
        });
    assert!(told);
}

/// Sand which generation left hanging and marked falls by itself.
#[test]
fn marked_sand_which_hangs_falls_when_its_chunk_is_finished() {
    let (mut game, _) = crate::game::movement::tests::world(GameType::Creative, &[]);
    let pos = ChunkPos { x: 0, z: 0 };
    let sand = Block::SAND.default_state();
    let blocks = [
        ([3, -61, 3], Block::STONE.default_state()),
        ([3, -55, 3], sand),
    ];
    let chunk = crate::post_processing::tests::with_marks(pos, &blocks, &[[3, -55, 3]]);
    game.chunks.want(pos, false);
    game.chunks.want(pos, true);
    game.chunk_loaded(pos, Ok(chunk));
    for _ in 0..60 {
        crate::game::movement::tests::advance(&mut game, &[]);
    }
    let at = |y| game.chunks.block_state(3, y, 3).expect("loaded");
    assert_eq!(at(-55), Block::AIR.default_state());
    assert_eq!(at(-60), sand);
}
