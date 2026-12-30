use blazerod_data::packets::play::clientbound as packets;
use blazerod_data::{Block, BlockState, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::item::ItemStack;
use blazerod_protocol::play::serverbound::PlayerActionKind as Kind;
use blazerod_protocol::{BlockPos, Decode, Reader, VarInt};

use super::*;

/// `entity_event` of a broken main hand.
const MAIN_HAND_BROKEN: i8 = 47;
use crate::game::breaking::tests::{AT, Y, dig, hold, mine};
use crate::game::visibility::tests::{enter, game};
use crate::game::{Out, Playing};
use crate::inventory::Slot;
use crate::loot::RandomSequences;
use crate::world_change::{UPDATE_ALL, UPDATE_KNOWN_SHAPE};
use blazerod_world::save::GameType;

/// What appeared since the last call: items by name with their counts.
fn spawned(game: &mut Game) -> Vec<(&'static str, i32)> {
    let drops = std::mem::take(&mut game.loot.spawned);
    let stacks = drops.into_iter().flat_map(|drops| drops.stacks);
    stacks.map(|drop| (drop.item.name(), drop.count)).collect()
}

fn held(playing: &Playing) -> Option<(i32, i32)> {
    match &playing.player.inventory().slots[0] {
        Slot::Stack(stack) => stack.durability(),
        _ => None,
    }
}

/// Starts and waits until the block is gone, as a client that never says it is done.
fn mined(game: &mut Game, miner: i32, pos: BlockPos) {
    dig(game, miner, Kind::StartDestroyBlock, pos, 1);
    dig(game, miner, Kind::StopDestroyBlock, pos, 2);
    for _ in 0..200 {
        game.tick();
    }
    assert_eq!(game.state_at(pos).block(), Block::AIR);
}

fn components(entries: &[(&str, Tag)]) -> Option<Compound> {
    let mut components = Compound::new();
    for (key, value) in entries {
        components.insert(*key, value.clone());
    }
    Some(components)
}

/// Whether a packet says that a main hand broke.
fn is_break(out: Out) -> bool {
    let Out::Packet(body) = out else {
        return false;
    };
    matches!(
        Clientbound::decode(&body),
        Ok(Clientbound::EntityEvent(event)) if event.event == MAIN_HAND_BROKEN
    )
}

/// The stack a `container_set_slot` carries.
fn set_slot(out: &Out) -> Option<ItemStack> {
    let Out::Packet(body) = out else {
        return None;
    };
    match Clientbound::decode(body) {
        Ok(Clientbound::ContainerSetSlot(packet)) => Some(packet.item.clone()),
        _ => None,
    }
}

#[test]
fn a_pickaxe_gets_cobblestone_and_wears() {
    let (mut game, miner, _) = mine(GameType::Survival, Block::STONE);
    hold(&mut game, miner, 0, "minecraft:diamond_pickaxe", None);
    assert!(game.take_random_sequences().is_none());
    mined(&mut game, miner, AT);
    assert_eq!(spawned(&mut game), [("minecraft:cobblestone", 1)]);
    assert_eq!(held(&game.players[&miner]), Some((1, 1561)));
    assert!(game.take_random_sequences().is_some());
    assert!(game.take_random_sequences().is_none());
}

/// The client is told of the wear of what it holds. A damage out of bounds in a file is read
/// within them.
#[test]
fn the_worn_tool_is_sent_to_its_owner() {
    let (mut game, miner, _) = mine(GameType::Survival, Block::STONE);
    let damage = components(&[("minecraft:damage", Tag::Int(-5))]);
    hold(&mut game, miner, 0, "minecraft:diamond_pickaxe", damage);
    game.tick();
    game.take_out(miner);
    mined(&mut game, miner, AT);
    assert_eq!(held(&game.players[&miner]), Some((1, 1561)));
    let told = game.take_out(miner).into_iter().any(|out| {
        let Out::Packet(body) = out else {
            return false;
        };
        let id = VarInt::decode(&mut Reader::new(&body)).unwrap().0;
        id == packets::CONTAINER_SET_SLOT || id == packets::CONTAINER_SET_CONTENT
    });
    assert!(told);
}

#[test]
fn a_bare_hand_gets_nothing_from_stone_and_creative_gets_nothing_at_all() {
    let (mut game, miner, _) = mine(GameType::Survival, Block::STONE);
    mined(&mut game, miner, AT);
    assert_eq!(spawned(&mut game), []);
    let (mut game, miner, _) = mine(GameType::Creative, Block::DIRT);
    hold(&mut game, miner, 0, "minecraft:diamond_pickaxe", None);
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    game.tick();
    assert_eq!(spawned(&mut game), []);
    assert_eq!(held(&game.players[&miner]), Some((0, 1561)));
}

#[test]
fn the_tool_component_of_the_stack_decides_the_drops_and_the_wear() {
    let (mut game, miner, _) = mine(GameType::Survival, Block::STONE);
    let mut rule = Compound::new();
    rule.insert("blocks", Tag::String("minecraft:stone".into()));
    rule.insert("speed", Tag::Float(20.0));
    rule.insert("correct_for_drops", Tag::Byte(1));
    let mut tool = Compound::new();
    tool.insert("rules", Tag::List(vec![Tag::Compound(rule)]));
    tool.insert("damage_per_block", Tag::Int(3));
    let own = components(&[
        ("minecraft:tool", Tag::Compound(tool)),
        ("minecraft:max_damage", Tag::Int(10)),
        ("minecraft:damage", Tag::Int(1)),
    ]);
    hold(&mut game, miner, 0, "minecraft:stick", own);
    mined(&mut game, miner, AT);
    assert_eq!(spawned(&mut game), [("minecraft:cobblestone", 1)]);
    assert_eq!(held(&game.players[&miner]), Some((4, 10)));
}

#[test]
fn a_worn_out_tool_breaks_and_it_is_heard() {
    let mut game = game(2, 100);
    // The one who watches enters first: the newcomer is shown to those already there.
    let watcher = enter(&mut game, 2, GameType::Survival);
    let miner = enter(&mut game, 1, GameType::Survival);
    let stone = Block::STONE.default_state();
    assert!(game.chunks.change_block([AT.x, AT.y, AT.z], stone, 0));
    let worn = components(&[("minecraft:damage", Tag::Int(1560))]);
    hold(&mut game, miner, 0, "minecraft:diamond_pickaxe", worn);
    // The watcher is shown the pickaxe first.
    game.players.get_mut(&miner).unwrap().body.equipment.touch();
    game.tick();
    game.take_out(miner);
    game.take_out(watcher);
    mined(&mut game, miner, AT);
    // The tool still counted for the block that broke it.
    assert_eq!(spawned(&mut game), [("minecraft:cobblestone", 1)]);
    assert_eq!(
        game.players[&miner].player.inventory().slots[0],
        Slot::Empty
    );
    let mut sent = game.take_out(miner);
    let slot = sent.iter().filter_map(set_slot).next_back();
    assert_eq!(slot, Some(ItemStack::EMPTY));
    assert!(sent.drain(..).any(is_break));
    // The others hear it, and see the hand emptied.
    let seen = game.take_out(watcher);
    let emptied = seen.iter().any(|out| {
        let Out::Packet(body) = out else {
            return false;
        };
        let id = VarInt::decode(&mut Reader::new(body)).unwrap().0;
        id == packets::SET_EQUIPMENT
    });
    assert!(emptied);
    assert!(seen.into_iter().any(is_break));
}

#[test]
fn what_takes_no_time_and_what_cannot_wear_do_not_wear() {
    let (mut game, miner, _) = mine(GameType::Survival, Block::TORCH);
    hold(&mut game, miner, 0, "minecraft:diamond_pickaxe", None);
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    assert_eq!(held(&game.players[&miner]), Some((0, 1561)));
    let (mut game, miner, _) = mine(GameType::Survival, Block::STONE);
    let unbreakable = components(&[("minecraft:unbreakable", Tag::Compound(Compound::new()))]);
    hold(
        &mut game,
        miner,
        0,
        "minecraft:diamond_pickaxe",
        unbreakable,
    );
    mined(&mut game, miner, AT);
    assert_eq!(held(&game.players[&miner]), None);
    assert!(matches!(
        game.players[&miner].player.inventory().slots[0],
        Slot::Stack(_)
    ));
}

fn half(block: Block, half: &str) -> BlockState {
    let mut states = block.states();
    let wanted = |s: &BlockState| s.properties().any(|p| p == ("half", half));
    states.find(wanted).unwrap()
}

/// A tall plant at [`AT`], on dirt.
fn plant(block: Block) -> (Game, i32) {
    let (mut game, miner, _) = mine(GameType::Survival, Block::AIR);
    for (y, state) in [
        (Y - 1, Block::DIRT.default_state()),
        (Y, half(block, "lower")),
        (Y + 1, half(block, "upper")),
    ] {
        assert!(game.chunks.change_block([AT.x, y, AT.z], state, 0));
    }
    (game, miner)
}

#[test]
fn a_tall_plant_broken_by_hand_drops_once_from_either_half() {
    let block = |name| Block::from_name(name).unwrap();
    for (tall, piece) in [
        ("minecraft:tall_grass", "minecraft:short_grass"),
        ("minecraft:large_fern", "minecraft:fern"),
    ] {
        for y in [Y, Y + 1] {
            let (mut game, miner) = plant(block(tall));
            hold(&mut game, miner, 0, "minecraft:shears", None);
            let pos = BlockPos { y, ..AT };
            dig(&mut game, miner, Kind::StartDestroyBlock, pos, 1);
            game.tick();
            assert_eq!(spawned(&mut game), [(piece, 2)], "{tall} {y}");
            for y in [Y, Y + 1] {
                assert_eq!(game.state_at(BlockPos { y, ..AT }).block(), Block::AIR);
            }
        }
    }
}

/// Without its support, only the first half to go sees the other one. The counts are those of
/// vanilla's own classes: the same 4,000 falls from a world seed of 1.
#[test]
fn a_tall_plant_that_falls_is_rolled_once() {
    for (name, seeds) in [("minecraft:tall_grass", 529), ("minecraft:large_fern", 494)] {
        let tall = Block::from_name(name).unwrap();
        let (mut game, _) = plant(tall);
        game.set_loot(1, 0, RandomSequences::default());
        for _ in 0..4000 {
            for (y, state) in [
                (Y - 1, Block::DIRT.default_state()),
                (Y, half(tall, "lower")),
                (Y + 1, half(tall, "upper")),
            ] {
                // What is already there is not written again.
                game.chunks.change_block([AT.x, y, AT.z], state, 0);
            }
            let air = Block::AIR.default_state();
            let support = [AT.x, Y - 1, AT.z];
            assert!(game.chunks.change_block(support, air, UPDATE_ALL));
            let fallen = std::mem::take(&mut game.chunks.destroyed);
            assert_eq!(fallen.len(), 2);
            game.drop_destroyed(&fallen);
        }
        let got = spawned(&mut game);
        assert!(got.iter().all(|&drop| drop == ("minecraft:wheat_seeds", 1)));
        assert_eq!(got.len(), seeds, "{name}");
    }
}

/// Every block of two halves in the game, found by its properties: a new one without a rule is
/// seen here. It goes whole from either end, for one drop in survival and none in creative.
#[test]
fn every_block_of_two_halves_goes_whole_with_one_drop() {
    let mut tried = [0; 2];
    for block in (0..).map_while(Block::from_id) {
        let having = |wanted: (&str, &str)| {
            let mut states = block.states();
            states.find(|s| {
                s.properties().any(|p| p == wanted)
                    && s.properties().all(|p| match p.0 {
                        "facing" => p.1 == "south",
                        // Grown: a young pitcher crop is a single block.
                        "age" => p.1 == "4",
                        "waterlogged" => p.1 == "false",
                        _ => true,
                    })
            })
        };
        let (ends, family) = match (having(("half", "upper")), having(("part", "head"))) {
            (Some(upper), _) => ([having(("half", "lower")).unwrap(), upper], 0),
            (_, Some(head)) => ([having(("part", "foot")).unwrap(), head], 1),
            _ => continue,
        };
        tried[family] += 1;
        // The second end is above the first one, or south of it.
        let second = match family {
            0 => BlockPos { y: Y + 1, ..AT },
            _ => BlockPos { z: AT.z + 1, ..AT },
        };
        let positions = [AT, second];
        for (mode, drops) in [(GameType::Survival, 1), (GameType::Creative, 0)] {
            for broken in positions {
                let (mut game, miner, _) = mine(mode, Block::AIR);
                for (pos, state) in positions.into_iter().zip(ends) {
                    // As a structure would: most of these plants cannot live on this floor.
                    let at = [pos.x, pos.y, pos.z];
                    assert!(game.chunks.change_block(at, state, UPDATE_KNOWN_SHAPE));
                }
                hold(&mut game, miner, 0, "minecraft:shears", None);
                dig(&mut game, miner, Kind::StartDestroyBlock, broken, 1);
                dig(&mut game, miner, Kind::StopDestroyBlock, broken, 2);
                for _ in 0..200 {
                    game.tick();
                }
                let name = block.name();
                for pos in positions {
                    assert_ne!(game.state_at(pos).block(), block, "{name} {broken:?}");
                }
                assert_eq!(
                    spawned(&mut game).len(),
                    drops,
                    "{name} {broken:?} {mode:?}"
                );
            }
        }
    }
    let [halves, beds] = tried;
    assert!(halves > 30 && beds == 17, "{halves} {beds}");
}

/// Shears wear on what takes no time, but not on fire.
#[test]
fn shears_wear_on_every_block_but_fire() {
    let grass = Block::from_name("minecraft:short_grass").unwrap();
    let flower = Block::from_name("minecraft:dandelion").unwrap();
    for (block, worn) in [(grass, 1), (flower, 1), (Block::FIRE, 0)] {
        let (mut game, miner, _) = mine(GameType::Survival, block);
        hold(&mut game, miner, 0, "minecraft:shears", None);
        dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
        assert_eq!(game.state_at(AT).block(), Block::AIR);
        let damage = held(&game.players[&miner]).map(|held| held.0);
        assert_eq!(damage, Some(worn), "{}", block.name());
    }
}

#[test]
fn a_vine_drops_itself_to_shears_only() {
    for (tool, dropped) in [
        (Some("minecraft:shears"), vec![("minecraft:vine", 1)]),
        (None, vec![]),
    ] {
        let (mut game, miner, _) = mine(GameType::Survival, Block::VINE);
        if let Some(tool) = tool {
            hold(&mut game, miner, 0, tool, None);
        }
        mined(&mut game, miner, AT);
        assert_eq!(spawned(&mut game), dropped, "{tool:?}");
    }
}

#[test]
fn a_chest_goes_and_gives_itself() {
    let (mut game, miner, _) = mine(GameType::Survival, Block::CHEST);
    mined(&mut game, miner, AT);
    assert_eq!(spawned(&mut game), [("minecraft:chest", 1)]);
}

/// The items on the ground, by name with their counts.
fn lying(game: &Game) -> Vec<(&'static str, i32)> {
    let items = game.items().iter();
    items
        .map(|item| (item.stack.kind.item.name(), item.stack.count))
        .collect()
}

#[test]
fn what_is_mined_appears_in_the_block() {
    let (mut game, miner, _) = mine(GameType::Survival, Block::STONE);
    hold(&mut game, miner, 0, "minecraft:iron_pickaxe", None);
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    dig(&mut game, miner, Kind::StopDestroyBlock, AT, 2);
    for _ in 0..200 {
        game.tick();
        if game.state_at(AT).block() == Block::AIR {
            break;
        }
    }
    assert_eq!(lying(&game), [("minecraft:cobblestone", 1)]);
    let item = game.items().iter().next().unwrap();
    assert_eq!((item.pickup_delay <= 10, item.thrower), (true, None));
    let [x, _, z] = item.position;
    assert_eq!((x.floor() as i32, z.floor() as i32), (AT.x, AT.z));
}

#[test]
fn without_block_drops_nothing_appears_but_the_tool_wears() {
    let (mut game, miner, _) = mine(GameType::Survival, Block::STONE);
    game.set_block_drops(false);
    hold(&mut game, miner, 0, "minecraft:iron_pickaxe", None);
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    dig(&mut game, miner, Kind::StopDestroyBlock, AT, 2);
    // Looked at as the block goes: later, the miner would have picked it up.
    for _ in 0..200 {
        game.tick();
        if game.state_at(AT).block() == Block::AIR {
            break;
        }
    }
    assert_eq!(game.state_at(AT).block(), Block::AIR);
    assert!(game.items().is_empty());
    let slots = &game.players[&miner].player.inventory().slots;
    let held_stacks = slots.iter().filter(|slot| matches!(slot, Slot::Stack(_)));
    assert_eq!(held_stacks.count(), 1);
    assert_eq!(held(&game.players[&miner]).unwrap().0, 1);
}

/// Every door and bed, and the tall flowers, from either end, with a tool that gets them.
#[test]
fn a_survival_player_gets_one_drop_from_either_half() {
    let flowers = [
        "minecraft:sunflower",
        "minecraft:lilac",
        "minecraft:rose_bush",
        "minecraft:peony",
        "minecraft:pitcher_plant",
    ];
    let mut tried = [0; 3];
    for block in (0..).map_while(Block::from_id) {
        let having = |wanted: (&str, &str)| {
            let mut states = block.states();
            states.find(|s| {
                s.properties().any(|p| p == wanted)
                    && s.properties().all(|p| p.0 != "facing" || p.1 == "south")
            })
        };
        let family = match block.shape_update() {
            "DoorBlock" => 0,
            "AbstractBedBlock" => 1,
            _ if flowers.contains(&block.name()) => 2,
            _ => continue,
        };
        let ends = match family {
            1 => [("part", "foot"), ("part", "head")],
            _ => [("half", "lower"), ("half", "upper")],
        };
        let ends = ends.map(|end| having(end).unwrap());
        tried[family] += 1;
        let second = match family {
            1 => BlockPos { z: AT.z + 1, ..AT },
            _ => BlockPos { y: Y + 1, ..AT },
        };
        let positions = [AT, second];
        for broken in positions {
            let (mut game, miner, _) = mine(GameType::Survival, Block::AIR);
            hold(&mut game, miner, 0, "minecraft:netherite_pickaxe", None);
            for (pos, state) in positions.into_iter().zip(ends) {
                let at = [pos.x, pos.y, pos.z];
                assert!(game.chunks.change_block(at, state, UPDATE_KNOWN_SHAPE));
            }
            dig(&mut game, miner, Kind::StartDestroyBlock, broken, 1);
            dig(&mut game, miner, Kind::StopDestroyBlock, broken, 2);
            for _ in 0..600 {
                game.tick();
                if game.state_at(broken).block() == Block::AIR {
                    break;
                }
            }
            let name = block.name();
            assert_eq!(lying(&game), [(name, 1)], "{name} at {broken:?}");
        }
    }
    let [doors, beds, tall] = tried;
    assert!(
        doors > 10 && beds == 17 && tall == 5,
        "{doors} {beds} {tall}"
    );
}

/// How many times `id` heard the eggs break, and how many particle events it got.
fn egg_broke(game: &mut Game, id: i32) -> (usize, usize) {
    let sound = i32::from(SoundEvent::ENTITY_TURTLE_EGG_BREAK.id()) + 1;
    let (mut sounds, mut particles) = (0, 0);
    for out in game.take_out(id) {
        let Out::Packet(body) = out else {
            continue;
        };
        match Clientbound::decode(&body) {
            Ok(Clientbound::Sound(p)) if p.sound.registered() == Some(sound - 1) => sounds += 1,
            Ok(Clientbound::LevelEvent(p)) if p.event == 2001 => particles += 1,
            _ => {}
        }
    }
    (sounds, particles)
}

/// A survival or creative player breaks a block of `eggs` turtle eggs.
fn break_eggs(mode: GameType, eggs: u8, silk: bool) -> (Game, i32, i32) {
    let (mut game, miner, watcher) = mine(mode, Block::TURTLE_EGG);
    let block = Block::TURTLE_EGG.default_state();
    let block = block.with_property("eggs", &eggs.to_string()).unwrap();
    game.chunks
        .change_block([AT.x, AT.y, AT.z], block, UPDATE_ALL);
    if silk {
        let mut levels = Compound::new();
        levels.insert("minecraft:silk_touch", Tag::Int(1));
        let enchanted = components(&[("minecraft:enchantments", Tag::Compound(levels))]);
        hold(&mut game, miner, 0, "minecraft:diamond_pickaxe", enchanted);
    }
    game.tick();
    game.take_out(miner);
    game.take_out(watcher);
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    dig(&mut game, miner, Kind::StopDestroyBlock, AT, 2);
    for _ in 0..40 {
        game.tick();
    }
    (game, miner, watcher)
}

/// `TurtleEggBlock.playerDestroy` and `decreaseEggs`: one egg goes, the others stay, and only
/// silk touch gives the one which went. A creative player takes the whole block.
#[test]
fn a_block_of_turtle_eggs_loses_one_egg_at_a_time() {
    for eggs in 1..=4 {
        for silk in [false, true] {
            let (mut game, miner, watcher) = break_eggs(GameType::Survival, eggs, silk);
            let left = game.state_at(AT);
            let count = left.properties().find(|(name, _)| *name == "eggs");
            let expected = (eggs > 1).then(|| (eggs - 1).to_string());
            assert_eq!(count.map(|(_, value)| value.to_owned()), expected, "{eggs}");
            let dropped: &[_] = match silk {
                true => &[("minecraft:turtle_egg", 1)],
                false => &[],
            };
            assert_eq!(spawned(&mut game), dropped, "{eggs}");
            // The breaker makes the particles of its own break, not those of the egg left.
            let again = usize::from(eggs > 1);
            assert_eq!(egg_broke(&mut game, miner), (1, again), "{eggs}");
            assert_eq!(egg_broke(&mut game, watcher), (1, 1 + again), "{eggs}");
        }
        let (mut game, _, watcher) = break_eggs(GameType::Creative, eggs, false);
        assert_eq!(game.state_at(AT).block(), Block::AIR);
        assert_eq!(spawned(&mut game), []);
        assert_eq!(egg_broke(&mut game, watcher), (0, 1));
    }
}

/// `cargo test --release -p blazerod-game -- --ignored --nocapture a_flood_over_torches`
#[test]
#[ignore = "a measurement"]
fn a_flood_over_torches() {
    use crate::game::movement::tests::{advance, arrive, game_seeing};
    use std::time::Instant;

    let mut game = game_seeing(6);
    arrive(&mut game, GameType::Survival, 1);
    advance(&mut game, &[]);
    for count in [2_000, 8_000, 32_000] {
        let snow = Block::SNOW.default_state();
        let at = |i: i32| [(i & 127) - 64, 10 + (i >> 14), ((i >> 7) & 127) - 64];
        let fallen: Vec<_> = (0..count).map(|i| (at(i), snow)).collect();
        let start = Instant::now();
        game.drop_destroyed(&fallen);
        println!("{count} fallen: {:?}", start.elapsed());
    }
    for torches in [true, false] {
        let mut sources = Vec::new();
        for floor in (8..32).step_by(4) {
            for x in -64..64 {
                for z in -64..64 {
                    let stone = Block::STONE.default_state();
                    game.chunks.change_block([x, floor, z], stone, 0);
                    let under = if torches { Block::TORCH } else { Block::AIR };
                    let under = under.default_state();
                    game.chunks.change_block([x, floor + 1, z], under, 0);
                    sources.push([x, floor + 2, z]);
                }
            }
        }
        for &at in &sources {
            game.chunks
                .change_block(at, Block::WATER.default_state(), 0);
        }
        // Placed, each source asked for a tick 5 ticks from now.
        for _ in 0..4 {
            game.tick();
        }
        game.take_out(1);
        let start = Instant::now();
        game.tick();
        let spent = start.elapsed();
        let washed = game.loot.spawned.len();
        println!("torches {torches}: tick {spent:?}, {washed} dropped");
        game = game_seeing(6);
        arrive(&mut game, GameType::Survival, 1);
        advance(&mut game, &[]);
    }
}

#[test]
fn an_ore_that_gives_experience_leaves_orbs() {
    let (mut game, miner, _) = mine(GameType::Survival, Block::REDSTONE_ORE);
    hold(&mut game, miner, 0, "minecraft:diamond_pickaxe", None);
    mined(&mut game, miner, AT);
    let orbs = game.orbs().iter().map(|orb| orb.value * orb.count);
    // The player may have taken some already.
    let total = orbs.sum::<i32>() + game.players[&miner].player.xp_total;
    assert!((1..=5).contains(&total), "{total}");
}

/// `preRemoveSideEffects`: what a furnace still owes comes out of it, whoever breaks it.
#[test]
fn a_broken_furnace_leaves_the_experience_it_owes() {
    let (mut game, miner, _) = mine(GameType::Creative, Block::STONE);
    let furnace = Block::FURNACE.default_state();
    let at = [AT.x, AT.y, AT.z];
    assert!(game.chunks.change_block(at, furnace, UPDATE_ALL));
    let mut used = Compound::new();
    // 10 ingots at 0.7 each.
    used.insert("minecraft:iron_ingot_from_smelting_raw_iron", Tag::Int(10));
    let mut entity = Compound::new();
    entity.insert("RecipesUsed", Tag::Compound(used));
    game.chunks.fill_container(at, entity);
    dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
    let center = at.map(|c| f64::from(c) + 0.5);
    let orbs: Vec<_> = game.orbs().iter().map(|o| (o.value, o.position)).collect();
    assert_eq!(orbs, [(7, center)]);
}
