//! Breaking a block on the running binary, over a local connection: the player, someone watching,
//! and the world after a restart.

use crate::common;
use blazerod_text::english_message;
use std::io::Write;

use blazerod_data::Block;
use blazerod_data::packets::play::clientbound as ids;
use blazerod_nbt::Tag;
use blazerod_protocol::handshake::ClientIntent;
use blazerod_protocol::play::serverbound::{
    AcceptTeleportation, Direction, InteractionHand, MovePlayerStatusOnly, MovementFlags,
    PlayerAction, PlayerActionKind, PlayerLoaded, UseItemOn,
};
use blazerod_protocol::play::{Clientbound, Serverbound};
use blazerod_protocol::{BlockPos, Decode, Reader, VarInt};

use crate::common::Server;
use crate::common::client::{
    Client, assert_registries, assert_start, client_information, finish, known, packs,
};
use blazerod_world::save::WorldDir;

pub(crate) const SETTINGS: &str = "online-mode=false\nview-distance=2\nspawn-radius=0\n\
    generator-settings={\"layers\":[{\"block\":\"minecraft:stone\",\"height\":4}],\
    \"biome\":\"minecraft:plains\"}";

fn play(client: &mut Client, packet: Serverbound) {
    let bytes = client.encode(&packet);
    client.stream.write_all(&bytes).unwrap();
}

/// Reads up to a packet of this id.
pub(crate) fn until(client: &mut Client, id: i32) -> Vec<u8> {
    loop {
        let body = client.packet();
        if VarInt::decode(&mut Reader::new(&body)).unwrap().0 == id {
            return body;
        }
    }
}

/// Enters and stands on the ground; returns the block of the floor next to the player.
pub(crate) fn settle(server: &Server, name: &str) -> (Client, BlockPos) {
    let mut client = Client::join_as(server, name, Some(256), ClientIntent::Login);
    client.send(client_information("en_us"));
    assert_start(&mut client);
    client.send(packs(known()));
    assert_registries(&mut client, true);
    client.send(finish());
    let position = until(&mut client, ids::PLAYER_POSITION);
    let Ok(Clientbound::PlayerPosition(position)) = Clientbound::decode(&position) else {
        panic!("not a position");
    };
    let at = position.position;
    let accept = AcceptTeleportation {
        teleport_id: position.teleport_id,
        position: at,
        y_rot: position.y_rot,
        x_rot: position.x_rot,
    };
    play(&mut client, Serverbound::AcceptTeleportation(accept));
    play(&mut client, Serverbound::PlayerLoaded(PlayerLoaded {}));
    let flags = MovementFlags {
        on_ground: true,
        horizontal_collision: false,
    };
    let status = MovePlayerStatusOnly { flags };
    play(&mut client, Serverbound::MovePlayerStatusOnly(status));
    // The chunk of the floor is there.
    until(&mut client, ids::CHUNK_BATCH_FINISHED);
    let floor = BlockPos {
        x: at.x.floor() as i32 + 1,
        y: at.y.floor() as i32 - 1,
        z: at.z.floor() as i32,
    };
    (client, floor)
}

fn action(client: &mut Client, action: PlayerActionKind, position: BlockPos, sequence: i32) {
    let packet = PlayerAction {
        action,
        position,
        direction: 1,
        sequence: VarInt(sequence),
    };
    play(client, Serverbound::PlayerAction(packet));
}

/// The state of the next `block_update` of `position`.
fn update_of(client: &mut Client, position: BlockPos) -> u16 {
    loop {
        let body = until(client, ids::BLOCK_UPDATE);
        let Ok(Clientbound::BlockUpdate(update)) = Clientbound::decode(&body) else {
            panic!("not a block update");
        };
        if update.position == position {
            return update.state.0.try_into().unwrap();
        }
    }
}

fn event(client: &mut Client) -> (i32, i32) {
    let body = until(client, ids::LEVEL_EVENT);
    let Ok(Clientbound::LevelEvent(event)) = Clientbound::decode(&body) else {
        panic!("not a level event");
    };
    (event.event, event.data)
}

/// Asks the server for the block at `position`: a use on it gets it back.
fn state_at(client: &mut Client, position: BlockPos) -> u16 {
    let packet = UseItemOn {
        hand: InteractionHand::MainHand,
        position,
        face: Direction::Up,
        cursor_x: 0.5,
        cursor_y: 0.5,
        cursor_z: 0.5,
        inside: false,
        world_border: false,
        sequence: VarInt(9),
    };
    play(client, Serverbound::UseItemOn(packet));
    update_of(client, position)
}

/// A player breaks a stone, someone sees it, and it is still gone after a restart.
fn a_stone_is_broken_for_good(mode: &str, actions: &[PlayerActionKind]) {
    let settings = format!("{SETTINGS}\ngamemode={mode}");
    let mut server = Server::start(&format!("break-{mode}"), &settings);
    let (mut watcher, _) = settle(&server, "Watcher");
    let (mut miner, stone) = settle(&server, "Miner");
    let air = Block::AIR.default_state().id();
    let stone_state = Block::STONE.default_state().id();
    assert_eq!(state_at(&mut miner, stone), stone_state);
    for &kind in actions {
        action(&mut miner, kind, stone, 1);
    }
    assert_eq!(update_of(&mut miner, stone), air);
    let gone = (2001, stone_state.into());
    if mode == "survival" {
        until(&mut watcher, ids::BLOCK_DESTRUCTION);
        // The hits, then the particles.
        while event(&mut watcher) != gone {}
    } else {
        assert_eq!(event(&mut watcher), gone);
    }
    assert_eq!(update_of(&mut watcher, stone), air);
    server.stop();

    let command = common::blazerod();
    // The same folder: `server` is kept so that it is not removed yet.
    let again = Server::spawn(command, server.dir.clone());
    let (mut miner, _) = settle(&again, "Miner");
    assert_eq!(state_at(&mut miner, stone), air);
}

#[test]
fn in_creative() {
    a_stone_is_broken_for_good("creative", &[PlayerActionKind::StartDestroyBlock]);
}

/// The client says it is done at once: the server breaks the block when it is done itself, 150
/// ticks bare handed.
#[test]
fn in_survival() {
    use PlayerActionKind::{StartDestroyBlock, StopDestroyBlock};
    a_stone_is_broken_for_good("survival", &[StartDestroyBlock, StopDestroyBlock]);
}

/// The state of the sequence of `table` as the world saved it.
fn sequence(server: &Server, table: &str) -> Vec<i64> {
    let world = WorldDir::open(server.dir.join("world")).unwrap();
    let data = world.load_saved_data(None, "minecraft:random_sequences");
    let Some(Tag::Compound(data)) = data.unwrap() else {
        panic!("no sequences");
    };
    let Some(Tag::Compound(sequences)) = data.get("sequences") else {
        panic!("no sequences");
    };
    let Some(Tag::Compound(sequence)) = sequences.get(table) else {
        panic!("no sequence for {table}");
    };
    match sequence.get("source") {
        Some(Tag::LongArray(words)) => words.clone(),
        other => panic!("{other:?}"),
    }
}

/// Gravel broken by hand draws from its sequence, which is saved and goes on after a restart.
#[test]
fn the_sequences_of_the_drops_are_saved() {
    use PlayerActionKind::{StartDestroyBlock, StopDestroyBlock};
    let settings = SETTINGS.replace("minecraft:stone", "minecraft:gravel") + "\ngamemode=survival";
    let mut server = Server::start("break-sequences", &settings);
    // The player comes back where it was: another block of the floor the second time.
    let dig = |server: &Server, along: i32| {
        let (mut miner, mut floor) = settle(server, "Miner");
        floor.z += along;
        assert_eq!(
            state_at(&mut miner, floor),
            Block::GRAVEL.default_state().id()
        );
        action(&mut miner, StartDestroyBlock, floor, 1);
        action(&mut miner, StopDestroyBlock, floor, 2);
        assert_eq!(
            update_of(&mut miner, floor),
            Block::AIR.default_state().id()
        );
    };
    dig(&server, 0);
    server.stop();
    let first = sequence(&server, "minecraft:blocks/gravel");
    let command = common::blazerod();
    // The same folder: `server` is kept so that it is not removed yet.
    let mut again = Server::spawn(command, server.dir.clone());
    dig(&again, 1);
    again.stop();
    assert_ne!(sequence(&again, "minecraft:blocks/gravel"), first);
}

/// `max-chained-neighbor-updates`: three carpets on each other, whose lowest is broken.
#[test]
fn the_neighbour_updates_stop_at_the_configured_number() {
    let carpet = Block::from_name("minecraft:white_carpet")
        .expect("block")
        .default_state()
        .id();
    let air = Block::AIR.default_state().id();
    let layers = SETTINGS.replace(
        "\"height\":4}",
        "\"height\":4},{\"block\":\"minecraft:white_carpet\",\"height\":3}",
    );
    // Left of the two carpets above the broken one.
    for (limit, above) in [("", air), ("max-chained-neighbor-updates=0", carpet)] {
        let settings = format!("{layers}\ngamemode=creative\n{limit}");
        let server = Server::start(&format!("chained-{}", limit.len()), &settings);
        let (mut miner, mut block) = settle(&server, "Miner");
        // `settle` names the floor the player stands on: the highest carpet.
        block.y -= 2;
        assert_eq!(state_at(&mut miner, block), carpet);
        action(&mut miner, PlayerActionKind::StartDestroyBlock, block, 1);
        // Asked for block by block: several changes at once come in one section update.
        for expected in [air, above, above] {
            assert_eq!(state_at(&mut miner, block), expected, "{limit} {}", block.y);
            block.y += 1;
        }
    }
}

/// `spawn-protection`: once there is an operator, the others break nothing within that many
/// blocks of the world spawn. 16 unless another number is written.
#[test]
fn spawn_protection_is_that_of_the_setting() {
    // The offline UUID of `Notch`.
    const NOTCH: &str = "b50ad385-829d-3141-a216-7e7d7539ba7f";
    const SOMEONE: &str = "00000000-0000-0000-0000-000000000001";
    let stone = Block::STONE.default_state().id();
    let air = Block::AIR.default_state().id();
    // A new player of an adventure server stands at the world spawn, and comes back there.
    let settings = format!("{SETTINGS}\ngamemode=adventure");
    let mut server = Server::start("protected", &settings);
    let (client, _) = settle(&server, "Notch");
    drop(client);
    server
        .read_until(|line| line.contains(&english_message("multiplayer.player.left", &["Notch"])));
    let mut stopped = Vec::new();
    // The setting, who is an operator, the block from the floor one east of the spawn, and
    // whether it holds. What holds comes first: a broken block stays so.
    for (setting, operator, [east, south], held) in [
        ("", Some(SOMEONE), [0, 0], true),
        ("spawn-protection=many", Some(SOMEONE), [0, 0], true),
        ("spawn-protection=1", Some(SOMEONE), [0, 0], true),
        ("spawn-protection=1", Some(SOMEONE), [1, 0], false),
        ("spawn-protection=0", Some(SOMEONE), [0, 0], false),
        ("spawn-protection=-16", Some(SOMEONE), [0, 1], false),
        ("", Some(NOTCH), [0, -1], false),
        ("", None, [-2, 0], false),
    ] {
        let case = format!("{setting} {operator:?} {east} {south}");
        server.stop();
        let settings = format!(
            "server-ip=127.0.0.1\nserver-port=0\nlevel-type=flat\nwhite-list=false\n\
             {SETTINGS}\ngamemode=creative\nforce-gamemode=true\n{setting}"
        );
        std::fs::write(server.dir.join("server.properties"), settings).unwrap();
        let ops = operator.map_or("[]".to_owned(), |uuid| {
            format!(r#"[{{"uuid":"{uuid}","name":"Op","level":4}}]"#)
        });
        std::fs::write(server.dir.join("ops.json"), ops).unwrap();
        let next = Server::spawn(common::blazerod(), server.dir.clone());
        // Kept to the end: dropping a server removes its directory.
        stopped.push(std::mem::replace(&mut server, next));
        let (mut client, mut block) = settle(&server, "Notch");
        block.x += east;
        block.z += south;
        action(&mut client, PlayerActionKind::StartDestroyBlock, block, 1);
        if held {
            let mut said = Vec::new();
            while !String::from_utf8_lossy(&said).contains("build.spawn_protection") {
                said = until(&mut client, ids::SYSTEM_CHAT);
            }
        }
        let expected = if held { stone } else { air };
        assert_eq!(state_at(&mut client, block), expected, "{case}");
        drop(client);
        server.read_until(|line| {
            line.contains(&english_message("multiplayer.player.left", &["Notch"]))
        });
    }
}
