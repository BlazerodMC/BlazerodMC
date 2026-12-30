//! A block placed on the running binary: seen by another player, and still there after a restart.

use crate::common;
use std::io::Write;

use blazerod_data::{Block, BlockState, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::handshake::ClientIntent;
use blazerod_protocol::play::serverbound::{
    AcceptTeleportation, Direction, InteractionHand, PlayerLoaded, SetCarriedItem, UseItemOn,
};
use blazerod_protocol::play::{Clientbound, Serverbound};
use blazerod_protocol::{BlockPos, VarInt};
use blazerod_world::save::WorldDir;

use crate::common::Server;
use crate::common::client::{
    Client, assert_registries, assert_start, client_information, finish, known, packs,
};

const NOTCH: u128 = 0xb50a_d385_829d_3141_a216_7e7d_7539_ba7f;
/// The offline UUID of `jeb_`, who watches.
const JEB: u128 = 0xa762_f560_4fce_3236_812a_b80e_fff0_b62b;
const SETTINGS: &str = "online-mode=false";
/// The first free cell above the flat floor.
const Y: i32 = -60;

fn compound(entries: Vec<(&str, Tag)>) -> Compound {
    let mut compound = Compound::new();
    for (key, value) in entries {
        compound.insert(key, value);
    }
    compound
}

/// A player in survival at `x`, `z`.
fn standing([x, z]: [f64; 2]) -> Vec<(&'static str, Tag)> {
    let pos = [x, f64::from(Y), z].map(Tag::Double).to_vec();
    vec![("Pos", Tag::List(pos)), ("playerGameType", Tag::Int(0))]
}

/// Saves who places and who watches. Left to the draw of the spawn, the viewer may stand in
/// the clicked cell, where nothing can then be placed.
fn save_players(dir: &std::path::Path, item: &str) {
    let world = WorldDir::open(dir.join("world")).unwrap();
    world.save_player(NOTCH, builder(item)).unwrap();
    // Out of every cell the tests build in.
    world
        .save_player(JEB, compound(standing([0.5, -2.5])))
        .unwrap();
}

/// A player in survival at the origin with 5 of `item` in the first slot of the hotbar.
fn builder(item: &str) -> Compound {
    let stack = compound(vec![
        ("Slot", Tag::Byte(0)),
        ("id", Tag::String(item.into())),
        ("count", Tag::Int(5)),
    ]);
    let mut entries = standing([0.5, 0.5]);
    entries.push(("Inventory", Tag::List(vec![Tag::Compound(stack)])));
    entries.push(("SelectedItemSlot", Tag::Int(0)));
    compound(entries)
}

fn send(client: &mut Client, packet: Serverbound) {
    let bytes = client.encode(&packet);
    client.stream.write_all(&bytes).unwrap();
}

/// Joins and reads up to the chunks, the client loaded.
fn enter(server: &Server, name: &str) -> Client {
    let mut client = Client::join_as(server, name, Some(256), ClientIntent::Login);
    client.send(client_information("en_us"));
    assert_start(&mut client);
    client.send(packs(known()));
    assert_registries(&mut client, true);
    client.send(finish());
    let teleport = loop {
        let body = client.packet();
        if let Ok(Clientbound::PlayerPosition(packet)) = Clientbound::decode(&body) {
            break packet;
        }
    };
    send(
        &mut client,
        Serverbound::AcceptTeleportation(AcceptTeleportation {
            teleport_id: teleport.teleport_id,
            position: teleport.position,
            y_rot: teleport.y_rot,
            x_rot: teleport.x_rot,
        }),
    );
    loop {
        let body = client.packet();
        if let Ok(Clientbound::ChunkBatchFinished(_)) = Clientbound::decode(&body) {
            break;
        }
    }
    send(&mut client, Serverbound::PlayerLoaded(PlayerLoaded {}));
    client
}

/// Right click on the top of the block at `pos`.
fn click(client: &mut Client, [x, y, z]: [i32; 3], sequence: i32) {
    let click = UseItemOn {
        hand: InteractionHand::MainHand,
        position: BlockPos { x, y, z },
        face: Direction::Up,
        cursor_x: 0.5,
        cursor_y: 1.0,
        cursor_z: 0.5,
        inside: false,
        world_border: false,
        sequence: VarInt(sequence),
    };
    send(client, Serverbound::UseItemOn(click));
}

/// The state the client is next told for the block at `pos`, and whether a sound came first.
/// It comes alone, or with the others of its section if several changed in the tick: a random
/// tick may always be one of them.
fn told(client: &mut Client, [x, y, z]: [i32; 3]) -> (BlockState, bool) {
    // `SectionPos.asLong`, and the position within the section.
    let at = |c: i32| i64::from(c >> 4);
    let section = (at(x) & 0x3f_ffff) << 42 | (at(z) & 0x3f_ffff) << 20 | (at(y) & 0xf_ffff);
    let cell = i64::from((x & 15) << 8 | (z & 15) << 4 | (y & 15));
    let state = |id: i64| BlockState::from_id(id.try_into().unwrap()).unwrap();
    let mut heard = false;
    loop {
        let body = client.packet();
        match Clientbound::decode(&body) {
            Ok(Clientbound::Sound(_)) => heard = true,
            Ok(Clientbound::BlockUpdate(update)) if update.position == (BlockPos { x, y, z }) => {
                return (state(update.state.0.into()), heard);
            }
            Ok(Clientbound::SectionBlocksUpdate(update)) if update.section == section => {
                let changes = update.changes.0.iter().map(|change| change.0);
                if let Some(change) = changes.into_iter().find(|change| change & 0xfff == cell) {
                    return (state(change >> 12), heard);
                }
            }
            _ => {}
        }
    }
}

/// Places `item` on the floor at `x`, `z`: another player hears and sees it, and it is there
/// after the server has stopped and started again.
fn placed_seen_and_kept(name: &str, item: &str, [x, z]: [i32; 2], expected: BlockState) {
    let mut server = Server::start_with(name, SETTINGS, &[], |dir| {
        save_players(dir, item);
    });
    let mut viewer = enter(&server, "jeb_");
    let mut builder = enter(&server, "Notch");
    let cell = [x, Y, z];
    click(&mut builder, [x, Y - 1, z], 1);
    assert_eq!(told(&mut builder, cell).0, expected);
    assert_eq!(
        told(&mut viewer, cell),
        (expected, true),
        "heard, then seen"
    );
    drop((viewer, builder));
    server.stop();

    let command = common::blazerod();
    // The same folder: `server` is kept so that it is not removed yet.
    let mut again = Server::spawn(command, server.dir.clone());
    let mut builder = enter(&again, "Notch");
    // With an empty hand, a click places nothing: the server answers with what is there.
    send(
        &mut builder,
        Serverbound::SetCarriedItem(SetCarriedItem { slot: 8 }),
    );
    click(&mut builder, cell, 2);
    assert_eq!(told(&mut builder, cell).0, expected);
    drop(builder);
    again.stop();
    drop(again);
}

#[test]
fn a_stone_is_placed_seen_and_kept() {
    let stone = Block::STONE.default_state();
    placed_seen_and_kept("place-stone", "minecraft:stone", [2, 0], stone);
}

#[test]
fn a_stair_is_placed_seen_and_kept() {
    let stairs = Block::from_name("minecraft:oak_stairs").unwrap();
    // The player looks south.
    let state = stairs
        .default_state()
        .set(properties::FACING, properties::Facing::South)
        .unwrap();
    placed_seen_and_kept("place-stair", "minecraft:oak_stairs", [0, 2], state);
}

#[test]
fn a_fence_is_placed_seen_and_kept() {
    let fence = Block::OAK_FENCE.default_state();
    placed_seen_and_kept("place-fence", "minecraft:oak_fence", [-2, 0], fence);
}

/// The two states, lower then upper, of the next section update, and whether a sound came first.
fn halves_told(client: &mut Client) -> ([BlockState; 2], bool) {
    let mut heard = false;
    loop {
        let body = client.packet();
        match Clientbound::decode(&body) {
            Ok(Clientbound::Sound(_)) => heard = true,
            Ok(Clientbound::SectionBlocksUpdate(update)) => {
                let mut changes: Vec<i64> =
                    update.changes.0.iter().map(|change| change.0).collect();
                // By height, in the low bits.
                changes.sort_by_key(|change| change & 15);
                let states = changes
                    .iter()
                    .map(|change| BlockState::from_id((change >> 12).try_into().unwrap()).unwrap());
                return (states.collect::<Vec<_>>().try_into().unwrap(), heard);
            }
            _ => {}
        }
    }
}

/// A door changes two blocks of a section in one tick.
#[test]
fn a_block_changed_with_another_of_its_section_is_told() {
    let mut server = Server::start_with("told-door", SETTINGS, &[], |dir| {
        save_players(dir, "minecraft:oak_door");
    });
    let mut viewer = enter(&server, "jeb_");
    let mut builder = enter(&server, "Notch");
    click(&mut builder, [2, Y - 1, 0], 1);
    let (upper, _) = told(&mut viewer, [2, Y + 1, 0]);
    assert_eq!(upper.block(), Block::OAK_DOOR);
    drop((viewer, builder));
    server.stop();
}

#[test]
fn a_door_is_opened_seen_and_heard() {
    let mut server = Server::start_with("open-door", SETTINGS, &[], |dir| {
        save_players(dir, "minecraft:oak_door");
    });
    let mut viewer = enter(&server, "jeb_");
    let mut opener = enter(&server, "Notch");
    let cell = [2, Y, 0];
    click(&mut opener, [2, Y - 1, 0], 1);
    let (closed, _) = halves_told(&mut viewer);
    assert_eq!(
        closed.map(|half| half.get(properties::OPEN)),
        [Some(false); 2]
    );
    // Still holding doors: the door answers first.
    click(&mut opener, cell, 2);
    let (open, heard) = halves_told(&mut viewer);
    let expected = closed.map(|half| half.set(properties::OPEN, true).unwrap());
    assert_eq!((open, heard), (expected, true));
    drop((viewer, opener));
    server.stop();
}
