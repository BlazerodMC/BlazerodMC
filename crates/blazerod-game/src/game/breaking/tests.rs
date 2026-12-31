use blazerod_protocol::Decode;
use blazerod_protocol::Reader;
use blazerod_protocol::play::serverbound::PlayerActionKind as Kind;

use blazerod_data::{MobEffect, properties};

use super::*;
use crate::effect::Instance;
use crate::game::movement::tests::{FLOOR, arrive, world};
use crate::game::{Input, Out};
use crate::inventory::Inventory;
use crate::tnt::Tnt;
use crate::world_change::UPDATE_ALL;

pub(in crate::game) const Y: i32 = FLOOR as i32;
/// The block next to the player, who stands at (0.5, -60, 0.5).
pub(in crate::game) const AT: BlockPos = BlockPos { x: 1, y: Y, z: 0 };

#[derive(Debug, PartialEq)]
pub(in crate::game) enum Told {
    Crack(u8),
    Event(i32),
    Block(u16),
    Ack(i32),
}

/// What `id` learns of the mining, in order.
pub(in crate::game) fn told(game: &mut Game, id: i32) -> Vec<Told> {
    use blazerod_data::packets::play::clientbound as ids;
    let read = |out: Out| {
        let Out::Packet(body) = out else {
            return None;
        };
        let kind = VarInt::decode(&mut Reader::new(&body)).unwrap().0;
        let wanted = [
            ids::BLOCK_DESTRUCTION,
            ids::LEVEL_EVENT,
            ids::BLOCK_UPDATE,
            ids::BLOCK_CHANGED_ACK,
        ];
        if !wanted.contains(&kind) {
            return None;
        }
        Some(match Clientbound::decode(&body).unwrap() {
            Clientbound::BlockDestruction(p) => Told::Crack(p.progress),
            Clientbound::LevelEvent(p) => Told::Event(p.event),
            Clientbound::BlockUpdate(p) => Told::Block(p.state.0.try_into().unwrap()),
            Clientbound::BlockChangedAck(p) => Told::Ack(p.sequence.0),
            _ => return None,
        })
    };
    game.take_out(id).into_iter().filter_map(read).collect()
}

fn air() -> Told {
    Told::Block(Block::AIR.default_state().id())
}

fn kept(block: Block) -> Told {
    Told::Block(block.default_state().id())
}

/// A miner and someone watching, with `block` at [`AT`].
pub(in crate::game) fn mine(mode: GameType, block: Block) -> (Game, i32, i32) {
    let (mut game, miner) = world(mode, &[([AT.x, AT.y, AT.z], block)]);
    let watcher = arrive(&mut game, GameType::Creative, 2);
    game.tick();
    game.take_out(miner);
    game.take_out(watcher);
    game.players.get_mut(&miner).unwrap().player.on_ground = true;
    (game, miner, watcher)
}

pub(in crate::game) fn hold(
    game: &mut Game,
    id: i32,
    slot: i8,
    item: &str,
    components: Option<Compound>,
) {
    let mut entry = Compound::new();
    entry.insert("Slot", Tag::Byte(slot));
    entry.insert("id", Tag::String(item.into()));
    if let Some(components) = components {
        entry.insert("components", Tag::Compound(components));
    }
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(vec![Tag::Compound(entry)]));
    let player = &mut game.players.get_mut(&id).unwrap().player;
    *player.inventory_mut() = Inventory::read(&file);
}

pub(in crate::game) fn dig(
    game: &mut Game,
    id: i32,
    action: Kind,
    position: BlockPos,
    sequence: i32,
) {
    let input = Input::Action {
        action,
        position,
        face: 1,
        sequence,
    };
    game.input(id, input).unwrap();
}

pub(in crate::game) fn block(game: &Game) -> Block {
    game.state_at(AT).block()
}

#[test]
fn a_creative_player_breaks_at_once_and_only_others_get_the_particles() {
    let (mut game, miner, watcher) = mine(GameType::Creative, Block::STONE);
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    assert_eq!(block(&game), Block::AIR);
    game.tick();
    assert_eq!(told(&mut game, miner), [air(), Told::Ack(1)]);
    assert_eq!(told(&mut game, watcher), [Told::Event(2001), air()]);
}

/// Stone under a diamond pickaxe: 8 / 1.5 / 30 per tick, so 0.7 is reached on the fourth tick.
#[test]
fn a_stop_is_accepted_from_seventy_percent_and_the_cracks_are_shown() {
    let (mut game, miner, watcher) = mine(GameType::Survival, Block::STONE);
    hold(&mut game, miner, 0, "minecraft:diamond_pickaxe", None);
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    assert_eq!(told(&mut game, watcher), [Told::Crack(1)]);
    for _ in 0..3 {
        game.tick();
    }
    let cracking = [
        Told::Crack(3),
        Told::Event(2019),
        Told::Crack(5),
        Told::Event(2019),
        Told::Crack(7),
        Told::Event(2019),
    ];
    assert_eq!(told(&mut game, watcher), cracking);
    // Every fourth tick the hit has a sound.
    let (mut slow, miner_of_slow, watching) = mine(GameType::Survival, Block::OBSIDIAN);
    dig(&mut slow, miner_of_slow, Kind::StartDestroyBlock, AT, 1);
    slow.take_out(watching);
    for _ in 0..4 {
        slow.tick();
    }
    let hits = [2019, 2019, 2019, 2020].map(Told::Event);
    assert_eq!(told(&mut slow, watching), hits);
    game.take_out(miner);
    dig(&mut game, miner, Kind::StopDestroyBlock, AT, 2);
    assert_eq!(block(&game), Block::AIR);
    game.tick();
    assert_eq!(told(&mut game, miner), [air(), Told::Ack(2)]);
    let gone = [Told::Crack(255), Told::Event(2001), air()];
    assert_eq!(told(&mut game, watcher), gone);
}

#[test]
fn a_stop_too_early_breaks_the_block_when_the_server_is_done() {
    let (mut game, miner, watcher) = mine(GameType::Survival, Block::STONE);
    hold(&mut game, miner, 0, "minecraft:diamond_pickaxe", None);
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    game.tick();
    game.tick();
    dig(&mut game, miner, Kind::StopDestroyBlock, AT, 2);
    assert_eq!(block(&game), Block::STONE);
    // Progress 1.0 is passed on the fifth tick after the start.
    game.tick();
    game.tick();
    assert_eq!(block(&game), Block::STONE);
    game.tick();
    assert_eq!(block(&game), Block::AIR);
    let seen = told(&mut game, watcher);
    assert_eq!(seen.last(), Some(&air()), "{seen:?}");
}

#[test]
fn an_abort_clears_the_cracks_and_nothing_breaks() {
    let (mut game, miner, watcher) = mine(GameType::Survival, Block::STONE);
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    dig(&mut game, miner, Kind::AbortDestroyBlock, AT, 2);
    for _ in 0..200 {
        game.tick();
    }
    assert_eq!(block(&game), Block::STONE);
    assert_eq!(told(&mut game, watcher), [Told::Crack(0), Told::Crack(255)]);
}

#[test]
fn an_instant_block_breaks_on_the_start() {
    let (mut game, miner, _) = mine(GameType::Survival, Block::TORCH);
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    assert_eq!(block(&game), Block::AIR);
}

/// Refused: the block stays and is sent back before the acknowledgment.
fn refused(mode: GameType, target: Block, item: Option<(&str, Option<Compound>)>) {
    let (mut game, miner, _) = mine(mode, target);
    if let Some((item, components)) = item {
        hold(&mut game, miner, 0, item, components);
    }
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    game.tick();
    assert_eq!(block(&game), target);
    assert_eq!(told(&mut game, miner), [kept(target), Told::Ack(1)]);
}

pub(in crate::game) fn only(blocks: &str) -> Option<Compound> {
    let mut predicate = Compound::new();
    predicate.insert("blocks", Tag::String(blocks.into()));
    let mut components = Compound::new();
    components.insert("minecraft:can_break", Tag::Compound(predicate));
    Some(components)
}

#[test]
fn what_may_not_be_broken_is_sent_back() {
    let sword = Some(("minecraft:diamond_sword", None));
    refused(GameType::Creative, Block::STONE, sword);
    refused(GameType::Creative, Block::COMMAND_BLOCK, None);
    let debug_stick = Some(("minecraft:debug_stick", None));
    refused(GameType::Creative, Block::STONE, debug_stick);
    refused(GameType::Adventure, Block::STONE, None);
    let dirt_only = Some(("minecraft:stick", only("minecraft:dirt")));
    refused(GameType::Adventure, Block::STONE, dirt_only);
    refused(GameType::Spectator, Block::STONE, None);
}

#[test]
fn a_command_block_is_broken_by_a_creative_operator_of_level_2() {
    for (level, left) in [(1, Block::COMMAND_BLOCK), (2, Block::AIR)] {
        let (mut game, miner, _) = mine(GameType::Creative, Block::COMMAND_BLOCK);
        let uuid = game.players[&miner].uuid;
        game.commands.operators.insert(uuid, level);
        dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
        assert_eq!(block(&game), left, "{level}");
    }
}

#[test]
fn adventure_mode_breaks_what_can_break_names() {
    let (mut game, miner, _) = mine(GameType::Adventure, Block::TORCH);
    let components = only("minecraft:torch");
    hold(&mut game, miner, 0, "minecraft:stick", components);
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    assert_eq!(block(&game), Block::AIR);
}

#[test]
fn a_block_out_of_reach_is_left_alone() {
    let (mut game, miner, _) = mine(GameType::Creative, Block::STONE);
    let far = BlockPos { x: 9, ..AT };
    assert!(
        game.chunks
            .change_block([9, Y, 0], Block::STONE.default_state(), 0)
    );
    dig(&mut game, miner, Kind::StartDestroyBlock, far, 1);
    game.tick();
    assert_eq!(game.state_at(far).block(), Block::STONE);
    assert_eq!(told(&mut game, miner), [Told::Ack(1)]);
}

#[test]
fn a_waterlogged_block_leaves_its_water() {
    let (mut game, miner, _) = mine(GameType::Creative, Block::SEAGRASS);
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    assert_eq!(block(&game), Block::WATER);
}

/// The factors of `Player.getDestroySpeed`, on stone with an iron pickaxe: 6 / 1.5 / 30.
#[test]
fn the_speed_follows_the_enchantments_the_water_and_the_ground() {
    let stone = Block::STONE.default_state();
    let iron = tool::of_item(
        Item::from_name("minecraft:iron_pickaxe").unwrap(),
        Block::STONE,
    );
    assert_eq!((iron.speed, iron.correct), (6.0, true));
    let ground = Miner {
        on_ground: true,
        ..Miner::default()
    };
    let per = |miner| progress(stone, iron, miner);
    let speed = |speed: f32| speed / 1.5 / 30.0;
    assert_eq!(per(ground), speed(6.0));
    let efficient = Miner {
        efficiency: 5,
        ..ground
    };
    assert_eq!(per(efficient), speed(32.0));
    let wet = Miner {
        eyes_in_water: true,
        ..ground
    };
    assert_eq!(per(wet), speed(6.0 * 0.2));
    let aqua = Miner {
        aqua_affinity: 1,
        ..wet
    };
    assert_eq!(per(aqua), speed(6.0));
    assert_eq!(per(Miner::default()), speed(6.0 / 5.0));
    // The attributes stop at 1,024 and 20.
    let too_efficient = Miner {
        efficiency: 255,
        ..ground
    };
    assert_eq!(per(too_efficient), speed(1030.0));
    let too_fast = Miner {
        aqua_affinity: 255,
        ..wet
    };
    assert_eq!(per(too_fast), speed(120.0));
    // Bare handed: not the correct tool, and efficiency does not count at speed 1.
    let bare = tool::of_item(Item::AIR, Block::STONE);
    assert_eq!(progress(stone, bare, efficient), 1.0 / 1.5 / 100.0);
    let bedrock = Block::BEDROCK.default_state();
    assert_eq!(progress(bedrock, iron, ground), 0.0);
}

/// Iron on stone: 0.133 per tick, so two thirds on the fifth tick.
#[test]
fn a_stop_under_seventy_percent_does_not_break() {
    let (mut game, miner, _) = mine(GameType::Survival, Block::STONE);
    hold(&mut game, miner, 0, "minecraft:iron_pickaxe", None);
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    for _ in 0..4 {
        game.tick();
    }
    dig(&mut game, miner, Kind::StopDestroyBlock, AT, 2);
    assert_eq!(block(&game), Block::STONE);
}

#[test]
fn a_stop_for_another_block_is_ignored() {
    let (mut game, miner, _) = mine(GameType::Survival, Block::STONE);
    hold(&mut game, miner, 0, "minecraft:diamond_pickaxe", None);
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    for _ in 0..3 {
        game.tick();
    }
    let below = BlockPos { y: Y - 1, ..AT };
    dig(&mut game, miner, Kind::StopDestroyBlock, below, 2);
    assert_eq!(block(&game), Block::STONE);
    assert_eq!(game.state_at(below).block(), Block::STONE);
}

#[test]
fn lava_stays_lava() {
    let (mut game, miner, _) = mine(GameType::Creative, Block::LAVA);
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    assert_eq!(block(&game), Block::LAVA);
}

/// Only a modified client aims at it: its level stays, except that a falling fluid is full.
#[test]
fn a_flowing_fluid_keeps_its_level() {
    for (level, left) in [(1, 1), (6, 6), (8, 8), (12, 8)] {
        for fluid in [Block::WATER, Block::LAVA] {
            let at = |level| fluid.default_state().set(properties::LEVEL, level).unwrap();
            let (mut game, miner, _) = mine(GameType::Creative, Block::AIR);
            put(&mut game, AT, at(level));
            dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
            assert_eq!(game.state_at(AT), at(left), "{level}");
        }
    }
}

/// Writes a state as a structure would, without a look at its neighbours.
fn put(game: &mut Game, at: BlockPos, state: BlockState) {
    let flags = crate::world_change::UPDATE_KNOWN_SHAPE;
    assert!(game.chunks.change_block([at.x, at.y, at.z], state, flags));
}

#[test]
fn half_a_bed_goes_with_the_other_and_only_with_it() {
    use properties::{Facing, Part};
    let bed = |part| {
        let bed = Block::RED_BED.default_state();
        let bed = bed.set(properties::FACING, Facing::East).unwrap();
        bed.set(properties::PART, part).unwrap()
    };
    let head = BlockPos { x: 2, ..AT };
    let beside = BlockPos { z: 1, ..AT };
    for mined in [AT, head] {
        let (mut game, miner, _) = mine(GameType::Creative, Block::AIR);
        put(&mut game, AT, bed(Part::Foot));
        put(&mut game, head, bed(Part::Head));
        // Another bed, whose foot touches the first one by its side.
        put(&mut game, beside, bed(Part::Foot));
        put(&mut game, BlockPos { x: 2, ..beside }, bed(Part::Head));
        dig(&mut game, miner, Kind::StartDestroyBlock, mined, 1);
        for at in [AT, head] {
            assert_eq!(game.state_at(at).block(), Block::AIR, "{mined:?}");
        }
        assert_eq!(game.state_at(beside), bed(Part::Foot));
    }
    // Two feet, or two heads, one behind the other are not one bed.
    for part in [Part::Foot, Part::Head] {
        let (mut game, _, _) = mine(GameType::Creative, Block::AIR);
        put(&mut game, AT, bed(part));
        let next = match part {
            Part::Foot => head,
            Part::Head => BlockPos { x: 0, ..AT },
        };
        assert!(
            game.chunks
                .change_block([next.x, Y, 0], bed(part), UPDATE_ALL)
        );
        assert_eq!(game.state_at(AT).block(), Block::AIR, "{part:?}");
    }
    // Someone in one half is in the whole bed.
    let (mut game, _, _) = mine(GameType::Creative, Block::AIR);
    put(&mut game, AT, bed(Part::Foot));
    put(&mut game, head, bed(Part::Head));
    let slept = bed(Part::Head).set(properties::OCCUPIED, true).unwrap();
    assert!(game.chunks.change_block([2, Y, 0], slept, UPDATE_ALL));
    assert_eq!(game.state_at(AT).get(properties::OCCUPIED), Some(true));
    // Another color is not its other half.
    let mut blue = Block::BLUE_BED.default_state();
    blue = blue.set(properties::FACING, Facing::East).unwrap();
    blue = blue.set(properties::PART, Part::Head).unwrap();
    game.chunks.change_block([2, Y, 0], blue, UPDATE_ALL);
    assert_eq!(game.state_at(AT).block(), Block::AIR);
}

#[test]
fn starting_another_block_sends_the_first_back() {
    let (mut game, miner, watcher) = mine(GameType::Survival, Block::STONE);
    let below = BlockPos { y: Y - 1, ..AT };
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    dig(&mut game, miner, Kind::StartDestroyBlock, below, 2);
    game.tick();
    // The miner hears its own hits.
    let back = [Told::Event(2019), kept(Block::STONE), Told::Ack(2)];
    assert_eq!(told(&mut game, miner), back);
    // Aborting somewhere else clears both.
    game.take_out(watcher);
    dig(&mut game, miner, Kind::AbortDestroyBlock, AT, 3);
    let cleared = [Told::Crack(255), Told::Crack(255)];
    assert_eq!(told(&mut game, watcher), cleared);
}

#[test]
fn the_face_of_the_hits_follows_the_client() {
    let (mut game, miner, watcher) = mine(GameType::Survival, Block::STONE);
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    let input = Input::Action {
        action: Kind::ChangeDestroyDirection,
        position: AT,
        face: 4,
        sequence: 2,
    };
    game.input(miner, input).unwrap();
    game.take_out(watcher);
    game.tick();
    let face = game.take_out(watcher).into_iter().find_map(|out| {
        let Out::Packet(body) = out else {
            return None;
        };
        match Clientbound::decode(&body) {
            Ok(Clientbound::LevelEvent(event)) => Some(event.data),
            _ => None,
        }
    });
    assert_eq!(face, Some(4));
}

/// Something else takes the block away: the mining of it is over.
#[test]
fn a_block_that_goes_ends_its_mining() {
    let air_state = Block::AIR.default_state();
    let stone = Block::STONE.default_state();
    for stopped in [false, true] {
        let (mut game, miner, watcher) = mine(GameType::Survival, Block::STONE);
        dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
        if stopped {
            dig(&mut game, miner, Kind::StopDestroyBlock, AT, 2);
        }
        game.take_out(watcher);
        assert!(game.chunks.change_block([AT.x, AT.y, AT.z], air_state, 0));
        game.tick();
        let seen = told(&mut game, watcher);
        let cleared = seen.contains(&Told::Crack(255));
        assert_eq!(cleared, !stopped, "{seen:?}");
        // A block put back is not the one that was mined.
        assert!(game.chunks.change_block([AT.x, AT.y, AT.z], stone, 0));
        for _ in 0..200 {
            game.tick();
        }
        assert_eq!(block(&game), Block::STONE);
    }
}

#[test]
fn what_is_forbidden_meanwhile_is_not_broken() {
    let (mut game, miner, _) = mine(GameType::Survival, Block::STONE);
    hold(&mut game, miner, 0, "minecraft:diamond_pickaxe", None);
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    for _ in 0..3 {
        game.tick();
    }
    let player = &mut game.players.get_mut(&miner).unwrap().player;
    player.game_mode = GameType::Spectator;
    dig(&mut game, miner, Kind::StopDestroyBlock, AT, 2);
    assert_eq!(block(&game), Block::STONE);
}

#[test]
fn nothing_breaks_past_the_world_border() {
    let (mut game, miner, _) = mine(GameType::Creative, Block::STONE);
    game.border.absolute_max = AT.x;
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    assert_eq!(block(&game), Block::STONE);
    game.border.absolute_max = AT.x + 1;
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 2);
    assert_eq!(block(&game), Block::AIR);
}

#[test]
fn can_break_reads_the_state_and_refuses_data_predicates() {
    let lit = Block::REDSTONE_ORE.default_state();
    let test = |entries: &[(&str, Tag)]| {
        let mut predicate = Compound::new();
        for (key, value) in entries {
            predicate.insert(*key, value.clone());
        }
        let mut components = Compound::new();
        components.insert("minecraft:can_break", Tag::Compound(predicate));
        can_break(Some(&components), lit)
    };
    let state = |value: &str| {
        let mut state = Compound::new();
        state.insert("lit", Tag::String(value.into()));
        ("state", Tag::Compound(state))
    };
    assert!(test(&[state("false")]));
    assert!(!test(&[state("true")]));
    assert!(!test(&[("nbt", Tag::String("{}".into()))]));
    assert!(!can_break(None, lit));
}

#[test]
fn spawn_protection_keeps_the_block_and_says_so() {
    let (mut game, miner, _) = mine(GameType::Creative, Block::STONE);
    game.rules.spawn_protection = 16;
    game.rules.spawn.pos = [AT.x, AT.y, AT.z];
    game.commands.operators.insert(1234, 4);
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    assert_eq!(block(&game), Block::STONE);
    let said = game.take_out(miner).into_iter().any(|out| {
        let Out::Packet(body) = out else {
            return false;
        };
        let id = VarInt::decode(&mut Reader::new(&body)).unwrap().0;
        id == blazerod_data::packets::play::clientbound::SYSTEM_CHAT
    });
    assert!(said);
}

#[test]
fn haste_conduit_power_and_mining_fatigue_change_the_speed() {
    let stone = Block::STONE.default_state();
    let (mut game, id) = world(GameType::Survival, &[]);
    let held = |game: &Game| per_tick(&game.players[&id], stone);
    // Bare handed on the ground.
    game.players.get_mut(&id).unwrap().player.on_ground = true;
    let bare = |speed: f32| speed / 1.5 / 100.0;
    assert_eq!(held(&game), bare(1.0));
    game.add_effect(id, MobEffect::HASTE, Instance::new(100, 1));
    assert_eq!(held(&game), bare(1.4));
    game.add_effect(id, MobEffect::CONDUIT_POWER, Instance::new(100, 2));
    assert_eq!(held(&game), bare(1.6));
    game.add_effect(id, MobEffect::MINING_FATIGUE, Instance::new(100, 1));
    assert_eq!(held(&game), bare(1.6 * 0.09));
    game.clear_effects(id);
    game.add_effect(id, MobEffect::MINING_FATIGUE, Instance::new(100, 255));
    assert_eq!(held(&game), 0.0);
}

/// Ice on `below` broken in survival with `tool`, or in creative: what is left of it.
fn broken_ice(
    mode: GameType,
    ice: Block,
    below: Block,
    tool: Option<Compound>,
    evaporates: bool,
) -> Block {
    let (mut game, miner, _) = mine(mode, ice);
    game.chunks.fluid_rules.water_evaporates = evaporates;
    let under = [AT.x, AT.y - 1, AT.z];
    let quiet = crate::world_change::UPDATE_CLIENTS | crate::world_change::UPDATE_KNOWN_SHAPE;
    game.chunks
        .change_block(under, below.default_state(), quiet);
    hold(&mut game, miner, 0, "minecraft:iron_pickaxe", tool);
    game.players.get_mut(&miner).unwrap().player.selected_slot = 0;
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    for _ in 0..40 {
        game.tick();
    }
    dig(&mut game, miner, Kind::StopDestroyBlock, AT, 2);
    game.tick();
    block(&game)
}

#[test]
fn ice_broken_over_something_leaves_water() {
    for (ice, below, left) in [
        (Block::ICE, Block::STONE, Block::WATER),
        (Block::FROSTED_ICE, Block::STONE, Block::WATER),
        (Block::ICE, Block::WATER, Block::WATER),
        (Block::ICE, Block::LAVA, Block::WATER),
        (Block::ICE, Block::AIR, Block::AIR),
        (Block::ICE, Block::TORCH, Block::AIR),
        (Block::PACKED_ICE, Block::STONE, Block::AIR),
        (Block::BLUE_ICE, Block::STONE, Block::AIR),
    ] {
        let now = broken_ice(GameType::Survival, ice, below, None, false);
        assert_eq!(now, left, "{ice:?} over {below:?}");
    }
}

#[test]
fn silk_touch_creative_and_the_nether_leave_no_water() {
    let mut levels = Compound::new();
    levels.insert("minecraft:silk_touch", Tag::Int(1));
    let mut silk = Compound::new();
    silk.insert("minecraft:enchantments", Tag::Compound(levels));
    let stone = Block::STONE;
    for (mode, tool, evaporates) in [
        (GameType::Survival, Some(silk), false),
        (GameType::Creative, None, false),
        (GameType::Survival, None, true),
    ] {
        let now = broken_ice(mode, Block::ICE, stone, tool, evaporates);
        assert_eq!(now, Block::AIR, "{mode:?} {evaporates}");
    }
}

/// `TntBlock.playerWillDestroy`: by any player but a creative one, unless the rule forbids.
#[test]
fn an_unstable_tnt_is_lit_by_who_breaks_it() {
    for (mode, value, rule, lit, dropped) in [
        (GameType::Survival, "true", true, 1, 0),
        (GameType::Survival, "true", false, 0, 0),
        (GameType::Creative, "true", true, 0, 0),
        (GameType::Survival, "false", true, 0, 1),
    ] {
        let (mut game, miner, _) = mine(mode, Block::TNT);
        let state = Block::TNT.default_state().with_property("unstable", value);
        let state = state.expect("a property of TNT");
        let at = [AT.x, AT.y, AT.z];
        game.chunks.change_block(at, state, UPDATE_ALL);
        game.game_rules.values.tnt_explodes = rule;
        dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
        assert_eq!(block(&game), Block::AIR, "{mode:?} {rule}");
        let tnt: Vec<_> = game.entities.store.of::<Tnt>().iter().collect();
        assert_eq!(tnt.len(), lit, "{mode:?} {rule}");
        assert!(tnt.iter().all(|one| one.owner.is_none()));
        assert_eq!(game.loot.spawned.len(), dropped, "{mode:?} {rule}");
    }
}
