//! On the running binary: a player saved dead joins, asks to respawn and is alive again, in their
//! file too.

use std::io::Write;

use blazerod_data::packets::play::clientbound as ids;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::VarInt;
use blazerod_protocol::handshake::ClientIntent;
use blazerod_protocol::play::serverbound::ClientCommand;
use blazerod_protocol::play::{Clientbound, Serverbound};
use blazerod_world::save::WorldDir;

use crate::common::Server;
use crate::common::client::{
    Client, assert_registries, assert_start, client_information, finish, known, packs,
};

const NOTCH: u128 = 0xb50a_d385_829d_3141_a216_7e7d_7539_ba7f;

/// The health of the next `set_health`.
fn health(client: &mut Client) -> f32 {
    loop {
        let body = client.packet();
        if let Ok(Clientbound::SetHealth(sent)) = Clientbound::decode(&body) {
            return sent.health;
        }
    }
}

#[test]
fn a_dead_player_respawns_when_asked() {
    let mut server = Server::start_with("respawn", "online-mode=false", &[], |dir| {
        let mut data = Compound::new();
        data.insert("Health", Tag::Float(0.0));
        data.insert("playerGameType", Tag::Int(0));
        let world = WorldDir::open(dir.join("world")).unwrap();
        world.save_player(NOTCH, data).unwrap();
    });
    let mut client = Client::join_as(&server, "Notch", Some(256), ClientIntent::Login);
    client.send(client_information("en_us"));
    assert_start(&mut client);
    client.send(packs(known()));
    assert_registries(&mut client, true);
    client.send(finish());
    assert_eq!(health(&mut client), 0.0);
    let respawn = Serverbound::ClientCommand(ClientCommand { action: VarInt(0) });
    let bytes = client.encode(&respawn);
    client.stream.write_all(&bytes).unwrap();
    loop {
        let body = client.packet();
        if i32::from(body[0]) == ids::RESPAWN {
            break;
        }
    }
    assert_eq!(health(&mut client), 20.0);
    drop(client);
    server.stop();
    let world = WorldDir::open(server.dir.join("world")).unwrap();
    let player = world.load_player(NOTCH).unwrap().value.unwrap();
    assert_eq!(player.get("Health"), Some(&Tag::Float(20.0)));
    assert_eq!(player.get("DeathTime"), Some(&Tag::Short(0)));
}
