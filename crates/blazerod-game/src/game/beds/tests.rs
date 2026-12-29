use blazerod_data::{Block, BlockState, properties};
use blazerod_nbt::Tag;
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::GameEventKind;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::tests::advance;
use crate::game::{Game, Input};
use crate::inventory::{Slot, Stack};

const Y: i32 = FLOOR as i32;
const FOOT: [i32; 3] = [2, Y, 0];
const HEAD: [i32; 3] = [3, Y, 0];

fn part(head: bool) -> BlockState {
    let bed = Block::RED_BED.default_state();
    let bed = bed.set(properties::FACING, properties::Facing::East);
    let part = match head {
        true => properties::Part::Head,
        false => properties::Part::Foot,
    };
    bed.and_then(|bed| bed.set(properties::PART, part)).unwrap()
}

/// A world with a bed beside the player, its head to the east.
fn bedroom() -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    assert!(game.chunks.change_block(FOOT, part(false), 0));
    assert!(game.chunks.change_block(HEAD, part(true), 0));
    packets(&mut game, id);
    (game, id)
}

fn click(game: &mut Game, id: i32, [x, y, z]: [i32; 3]) {
    let input = Input::UseItemOn {
        position: BlockPos { x, y, z },
        face: Face::Up,
        cursor: [0.5, 0.5, 0.5],
        sequence: 1,
        offhand: false,
    };
    game.input(id, input).unwrap();
}

/// The translation keys of the messages told, the overlay ones starred.
fn told(packets: &[Clientbound]) -> Vec<String> {
    let chats = packets.iter().filter_map(|packet| match packet {
        Clientbound::SystemChat(chat) => Some(chat),
        _ => None,
    });
    chats
        .map(|chat| {
            let mut bytes = Vec::new();
            blazerod_protocol::Encode::encode(&chat.content, &mut bytes).unwrap();
            let (tag, _) = blazerod_nbt::read_network(&bytes, u64::MAX).unwrap();
            let Some(Tag::Compound(text)) = tag else {
                panic!("not a compound");
            };
            let Some(Tag::String(key)) = text.get("translate") else {
                panic!("no key");
            };
            let key = key.to_string_lossy();
            let star = if chat.overlay { "*" } else { "" };
            format!("{star}{key}")
        })
        .collect()
}

fn point(game: &Game, id: i32) -> Option<[i32; 3]> {
    let respawn = game.players[&id].player.respawn.as_ref();
    respawn.map(|r| [r.position.x, r.position.y, r.position.z])
}

#[test]
fn a_bed_refuses_or_sets_the_respawn_point() {
    let (mut game, id) = bedroom();
    let stone = Block::STONE.default_state();
    let refused = |game: &mut Game, key: &str| {
        click(game, id, FOOT);
        assert_eq!(
            told(&packets(game, id)),
            [format!("*block.minecraft.bed.{key}")]
        );
        assert_eq!(point(game, id), None, "{key}");
    };
    let place = |game: &mut Game, at: [f64; 3]| {
        game.players.get_mut(&id).unwrap().player.position = at;
    };
    let home = game.players[&id].player.position;
    place(&mut game, [-1.5, f64::from(Y), 0.5]);
    refused(&mut game, "too_far_away");
    place(&mut game, home);
    for above in [[2, Y + 1, 0], [3, Y + 1, 0]] {
        game.chunks.change_block(above, stone, 0);
        refused(&mut game, "obstructed");
        game.chunks
            .change_block(above, Block::AIR.default_state(), 0);
    }
    let taken = part(true).set(properties::OCCUPIED, true).unwrap();
    game.chunks.change_block(HEAD, taken, 0);
    refused(&mut game, "occupied");
    game.chunks.change_block(HEAD, part(true), 0);

    // From either half, told once; the point is the head's.
    // By day the point is set, told once, before the sleep is refused.
    let no_sleep = "*block.minecraft.bed.no_sleep";
    click(&mut game, id, FOOT);
    let first = told(&packets(&mut game, id));
    assert_eq!(first, ["block.minecraft.set_spawn", no_sleep]);
    assert_eq!(point(&game, id), Some(HEAD));
    click(&mut game, id, HEAD);
    assert_eq!(told(&packets(&mut game, id)), [no_sleep]);
}

#[test]
fn the_dead_come_back_beside_their_bed_or_are_told_it_is_gone() {
    for gone in [false, true] {
        let (mut game, id) = bedroom();
        click(&mut game, id, HEAD);
        game.players.get_mut(&id).unwrap().player.position = [100.5, f64::from(Y), 100.5];
        if gone {
            game.chunks
                .change_block(HEAD, Block::AIR.default_state(), 0);
        }
        assert!(game.hurt(id, "minecraft:generic_kill", 1000.0));
        packets(&mut game, id);
        game.input(id, Input::ClientCommand(0)).unwrap();
        for _ in 0..3 {
            advance(&mut game);
        }
        let told = packets(&mut game, id);
        let missing = told.iter().any(|packet| {
            matches!(packet, Clientbound::GameEvent(event)
                if matches!(event.event, GameEventKind::NoRespawnBlockAvailable))
        });
        assert_eq!(missing, gone);
        let [x, y, z] = game.players[&id].player.position;
        let beside = (x - 3.0).abs() < 3.0 && z.abs() < 3.0 && y == f64::from(Y);
        assert_eq!(point(&game, id).is_some(), !gone);
        if !gone {
            assert!(beside, "{x} {y} {z}");
            // Beside the bed, not in it.
            let cell = [x.floor() as i32, z.floor() as i32];
            assert!(cell != [2, 0] && cell != [3, 0], "{cell:?}");
            assert!(game.chunks.block_state(2, Y, 0).is_some());
        }
    }
}

#[test]
fn a_bed_is_placed_with_its_head_beyond_its_foot() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let item = blazerod_data::Item::from_name("minecraft:red_bed").unwrap();
    let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
    inventory.slots[0] = Slot::Stack(Stack::plain(item, 1));
    // He looks south: the head goes to the south of the foot.
    game.chunks
        .change_block([2, Y, 3], Block::STONE.default_state(), 0);
    let at = |game: &Game, z| game.chunks.block_state(2, Y, z).unwrap();
    click(&mut game, id, [2, Y - 1, 2]);
    assert!(at(&game, 2).air(), "no room for the head");
    click(&mut game, id, [2, Y - 1, 1]);
    let south = |part_| {
        let bed = Block::RED_BED.default_state();
        let bed = bed.set(properties::FACING, properties::Facing::South);
        bed.and_then(|bed| bed.set(properties::PART, part_))
            .unwrap()
    };
    assert_eq!(at(&game, 1), south(properties::Part::Foot));
    assert_eq!(at(&game, 2), south(properties::Part::Head));
    assert_eq!(game.players[&id].player.inventory().slots[0], Slot::Empty);
}

/// `vectors.txt`: what vanilla's `bedInRange` and `bedBlocked` answer for a bed whose head is at
/// 0, 64, 0: its facing, the position of the player, the blocks above the head and above the foot.
#[test]
fn a_bed_is_out_of_reach_or_obstructed_where_vanilla_says() {
    let mut cases = 0;
    for line in include_str!("vectors.txt").lines() {
        let mut words = line.split(' ');
        let mut word = || words.next().expect("word");
        let facing = match word() {
            "north" => crate::block::Direction::North,
            "south" => crate::block::Direction::South,
            "west" => crate::block::Direction::West,
            _ => crate::block::Direction::East,
        };
        let position = [(); 3].map(|()| word().parse::<f64>().expect("axis"));
        let above = [(); 2].map(|()| BlockState::from_id(word().parse().expect("id")));
        let head = [0, 64, 0];
        let cells = [head, facing.opposite().from(head)].map(|[x, y, z]| [x, y + 1, z]);
        let world = Cells(
            cells
                .into_iter()
                .zip(above.map(|state| state.expect("state"))),
        );
        let expected = match word() {
            "-" => None,
            key => Some(format!("block.minecraft.bed.{key}")),
        };
        let found = super::unreachable(&world, position, head, facing);
        assert_eq!(found.map(str::to_owned), expected, "{line}");
        cases += 1;
    }
    assert!(cases > 300, "{cases}");
}

struct Cells<I>(I);

impl<I: Iterator<Item = ([i32; 3], BlockState)> + Clone> BlockView for Cells<I> {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        let found = self.0.clone().find(|(at, _)| *at == [x, y, z]);
        Some(found.map_or(Block::AIR.default_state(), |(_, state)| state))
    }
}

fn set_point(game: &mut Game, id: i32, dimension: &str, pos: [i32; 3], forced: bool) {
    let [x, y, z] = pos;
    let point = crate::respawn::RespawnPoint {
        dimension: blazerod_protocol::Identifier::parse(dimension).unwrap(),
        position: BlockPos { x, y, z },
        yaw: 45.0,
        pitch: 5.0,
        forced,
    };
    game.players.get_mut(&id).unwrap().player.respawn = Some(point);
}

/// Dies, asks to respawn, and says whether the point was told to be missing.
fn die_and_respawn(game: &mut Game, id: i32) -> bool {
    assert!(game.hurt(id, "minecraft:generic_kill", 1000.0));
    packets(game, id);
    game.input(id, Input::ClientCommand(0)).unwrap();
    for _ in 0..3 {
        advance(game);
    }
    assert!(game.players[&id].player.health > 0.0);
    packets(game, id).iter().any(|packet| {
        matches!(packet, Clientbound::GameEvent(event)
            if matches!(event.event, GameEventKind::NoRespawnBlockAvailable))
    })
}

#[test]
fn a_forced_point_holds_in_what_one_can_respawn_in() {
    const AT: [i32; 3] = [10, Y, 0];
    let cases = [
        ("air", true),
        ("oak_sign", true),
        ("oak_wall_sign", true),
        ("oak_hanging_sign", true),
        ("oak_pressure_plate", true),
        ("heavy_weighted_pressure_plate", true),
        ("white_banner", true),
        ("stone", false),
        ("water", false),
    ];
    for (name, holds) in cases {
        let (mut game, id) = bedroom();
        let block = Block::from_name(&format!("minecraft:{name}")).unwrap();
        game.chunks.change_block(AT, block.default_state(), 0);
        set_point(&mut game, id, "minecraft:overworld", AT, true);
        assert_eq!(die_and_respawn(&mut game, id), !holds, "{name}");
        let player = &game.players[&id].player;
        assert_eq!(player.respawn.is_some(), holds, "{name}");
        if holds {
            let at = [10.5, f64::from(Y) + 0.1, 0.5];
            assert_eq!(player.position, at, "{name}");
            assert_eq!((player.yaw, player.pitch), (45.0, 5.0), "{name}");
        }
    }
    // Without `forced`, only a bed holds it.
    let (mut game, id) = bedroom();
    set_point(&mut game, id, "minecraft:overworld", AT, false);
    assert!(die_and_respawn(&mut game, id));
}

#[test]
fn a_point_of_another_dimension_is_kept() {
    for dimension in ["minecraft:the_nether", "minecraft:the_end", "mod:gone"] {
        let (mut game, id) = bedroom();
        set_point(&mut game, id, dimension, HEAD, false);
        let kept = game.players[&id].player.respawn.clone();
        assert_eq!(game.respawn_chunk(id), None);
        assert!(!die_and_respawn(&mut game, id), "{dimension}");
        assert_eq!(game.players[&id].player.respawn, kept, "{dimension}");
    }
}

#[test]
fn a_player_file_cannot_ask_for_chunks_out_of_the_world() {
    let (mut game, id) = bedroom();
    for x in [i32::MAX, i32::MIN, 33_600_000] {
        set_point(&mut game, id, "minecraft:overworld", [x, Y, 0], true);
        assert_eq!(game.respawn_chunk(id), None, "{x}");
    }
    assert!(die_and_respawn(&mut game, id));
    let far = crate::game::chunk_of([1.0e300, 0.0, -1.0e300]);
    assert_eq!((far.x, far.z), (2_097_061, -2_097_061));
}

#[test]
fn a_point_at_the_ends_of_the_numbers_is_no_harm() {
    for y in [i32::MAX, i32::MAX - 1, i32::MIN, i32::MIN + 1] {
        for forced in [true, false] {
            let (mut game, id) = bedroom();
            set_point(&mut game, id, "minecraft:overworld", [10, y, 0], forced);
            // Out of the world there is air, which only a forced point holds in.
            assert_eq!(die_and_respawn(&mut game, id), !forced, "{y}");
            if forced {
                let at = [10.5, f64::from(y) + 0.1, 0.5];
                assert_eq!(game.players[&id].player.position, at, "{y}");
            }
        }
    }
    for x in [i32::MAX, i32::MIN] {
        let (mut game, id) = bedroom();
        set_point(&mut game, id, "minecraft:overworld", [x, i32::MAX, x], true);
        assert!(die_and_respawn(&mut game, id), "{x}");
    }
}

#[test]
fn a_respawn_waits_for_the_chunk_of_the_point() {
    let (mut game, id) = bedroom();
    let at = [5000, Y, 5000];
    set_point(&mut game, id, "minecraft:overworld", at, true);
    assert!(game.hurt(id, "minecraft:generic_kill", 1000.0));
    game.input(id, Input::ClientCommand(0)).unwrap();
    // The chunks of the world spawn are there, that of the point does not arrive.
    for _ in 0..5 {
        game.take_chunk_requests();
        game.tick();
    }
    assert!(game.players[&id].player.health <= 0.0);
    let (mut game, id) = bedroom();
    set_point(&mut game, id, "minecraft:overworld", at, true);
    assert!(!die_and_respawn(&mut game, id));
    let position = game.players[&id].player.position;
    assert_eq!(position, [5000.5, f64::from(Y) + 0.1, 5000.5]);
}

#[test]
fn a_bed_is_not_placed_with_its_head_past_the_border() {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.border.absolute_max = 3;
    let item = blazerod_data::Item::from_name("minecraft:red_bed").unwrap();
    let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
    inventory.slots[0] = Slot::Stack(Stack::plain(item, 1));
    click(&mut game, id, [0, Y - 1, 2]);
    assert!(game.chunks.block_state(0, Y, 2).unwrap().air());
    click(&mut game, id, [0, Y - 1, 1]);
    assert!(!game.chunks.block_state(0, Y, 1).unwrap().air());
}
