//! On the running binary: two players sleep through a night, and one who died far away comes back
//! beside their bed.

use std::io::Write;

use blazerod_data::packets::play::clientbound as ids;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::handshake::ClientIntent;
use blazerod_protocol::play::serverbound::{
    AcceptTeleportation, ClientCommand, Direction, InteractionHand, PlayerLoaded, UseItemOn,
};
use blazerod_protocol::play::{Clientbound, Serverbound};
use blazerod_protocol::{BlockPos, Encode, VarInt};
use blazerod_world::save::WorldDir;

use crate::common::Server;
use crate::common::client::{
    Client, assert_registries, assert_start, client_information, finish, known, packs,
};

const NOTCH: u128 = 0xb50a_d385_829d_3141_a216_7e7d_7539_ba7f;
/// The offline UUID of `jeb_`.
const JEB: u128 = 0xa762_f560_4fce_3236_812a_b80e_fff0_b62b;
/// Peaceful: it is midnight, and a zombie which comes keeps the players awake or kills them.
const SETTINGS: &str = "online-mode=false\nview-distance=2\ndifficulty=peaceful";
/// The first free cell above the flat floor.
const Y: i32 = -60;
/// Where the beds are: far from the world spawn, so that nobody comes back there by chance.
const X: i32 = 100;

fn compound(entries: Vec<(&str, Tag)>) -> Compound {
    let mut compound = Compound::new();
    for (key, value) in entries {
        compound.insert(key, value);
    }
    compound
}

/// A player in survival at `z`, looking east, with a bed in hand.
fn sleeper(z: f64) -> Compound {
    let pos = [f64::from(X) + 0.5, f64::from(Y), z]
        .map(Tag::Double)
        .to_vec();
    let bed = compound(vec![
        ("Slot", Tag::Byte(0)),
        ("id", Tag::String("minecraft:red_bed".into())),
        ("count", Tag::Int(1)),
    ]);
    compound(vec![
        ("Pos", Tag::List(pos)),
        (
            "Rotation",
            Tag::List(vec![Tag::Float(-90.0), Tag::Float(0.0)]),
        ),
        ("playerGameType", Tag::Int(0)),
        ("Inventory", Tag::List(vec![Tag::Compound(bed)])),
    ])
}

fn send(client: &mut Client, packet: Serverbound) {
    let bytes = client.encode(&packet);
    client.stream.write_all(&bytes).unwrap();
}

/// Reads until `found` answers.
fn until<T>(client: &mut Client, mut found: impl FnMut(&Clientbound) -> Option<T>) -> T {
    loop {
        let body = client.packet();
        if let Ok(packet) = Clientbound::decode(&body)
            && let Some(found) = found(&packet)
        {
            return found;
        }
    }
}

/// Joins up to the first teleport, accepted.
fn join(server: &Server, name: &str) -> Client {
    let mut client = Client::join_as(server, name, Some(256), ClientIntent::Login);
    client.send(client_information("en_us"));
    assert_start(&mut client);
    client.send(packs(known()));
    assert_registries(&mut client, true);
    client.send(finish());
    teleported(&mut client);
    client
}

/// The next position the client is put at, which it accepts.
fn teleported(client: &mut Client) -> [f64; 3] {
    let (teleport_id, position, y_rot, x_rot) = until(client, |packet| match packet {
        Clientbound::PlayerPosition(to) => Some((to.teleport_id, to.position, to.y_rot, to.x_rot)),
        _ => None,
    });
    let at = [position.x, position.y, position.z];
    let accept = AcceptTeleportation {
        teleport_id,
        position,
        y_rot,
        x_rot,
    };
    send(client, Serverbound::AcceptTeleportation(accept));
    at
}

/// Right click on the top of the block at `pos`.
fn click(client: &mut Client, [x, y, z]: [i32; 3]) {
    let click = UseItemOn {
        hand: InteractionHand::MainHand,
        position: BlockPos { x, y, z },
        face: Direction::Up,
        cursor_x: 0.5,
        cursor_y: 1.0,
        cursor_z: 0.5,
        inside: false,
        world_border: false,
        sequence: VarInt(1),
    };
    send(client, Serverbound::UseItemOn(click));
}

/// Waits for the message of this translation key.
fn told(client: &mut Client, key: &str) {
    until(client, |packet| {
        let Clientbound::SystemChat(chat) = packet else {
            return None;
        };
        let mut content = Vec::new();
        chat.content.encode(&mut content).unwrap();
        let named = content.windows(key.len()).any(|w| w == key.as_bytes());
        named.then_some(())
    });
}

#[test]
fn two_sleep_through_a_night_and_the_dead_come_back_beside_their_bed() {
    let mut server = Server::start_with("sleep", SETTINGS, &[], |dir| {
        let world = WorldDir::open(dir.join("world")).unwrap();
        world.save_player(NOTCH, sleeper(100.5)).unwrap();
        world.save_player(JEB, sleeper(97.5)).unwrap();
        // Midnight.
        let clock = compound(vec![("total_ticks", Tag::Long(18_000))]);
        let clocks = compound(vec![("minecraft:overworld", Tag::Compound(clock))]);
        world
            .save_saved_data(None, "minecraft:world_clocks", Tag::Compound(clocks))
            .unwrap();
    });
    let mut notch = join(&server, "Notch");
    let mut jeb = join(&server, "jeb_");
    let beds = [(&mut notch, 100), (&mut jeb, 97)];
    for (client, z) in beds {
        until(client, |packet| {
            matches!(packet, Clientbound::ChunkBatchFinished(_)).then_some(())
        });
        send(client, Serverbound::PlayerLoaded(PlayerLoaded {}));
        click(client, [X + 2, Y - 1, z]);
    }
    click(&mut notch, [X + 2, Y, 100]);
    let lying = teleported(&mut notch);
    assert_eq!(lying, [f64::from(X) + 3.5, f64::from(Y) + 0.6875, 100.5]);
    told(&mut notch, "sleep.players_sleeping");
    click(&mut jeb, [X + 2, Y, 97]);
    told(&mut notch, "sleep.skipping_night");
    // The clock is moved to the morning, then the sleeper is woken and put beside the bed.
    let morning = until(&mut notch, |packet| match packet {
        Clientbound::SetTime(time) => time.clocks.0.first().map(|clock| clock.1.total_ticks.0),
        _ => None,
    });
    assert_eq!(morning, 24_000);
    until(&mut notch, |packet| {
        matches!(packet, Clientbound::Animate(animate) if animate.action == 0).then_some(())
    });
    assert_eq!(teleported(&mut notch)[1], f64::from(Y));
    drop((notch, jeb));
    server.stop();

    let world = WorldDir::open(server.dir.join("world")).unwrap();
    let clocks = world.load_saved_data(None, "minecraft:world_clocks");
    let Some(Tag::Compound(clocks)) = clocks.unwrap() else {
        panic!("no clocks");
    };
    let Some(Tag::Compound(clock)) = clocks.get("minecraft:overworld") else {
        panic!("no overworld clock");
    };
    assert!(matches!(clock.get("total_ticks"), Some(&Tag::Long(t)) if t >= 24_000));
    // Dead, far from the bed.
    let mut dead = world.load_player(NOTCH).unwrap().value.unwrap();
    let far = [-200.5, f64::from(Y), -200.5].map(Tag::Double).to_vec();
    dead.insert("Pos", Tag::List(far));
    dead.insert("Health", Tag::Float(0.0));
    world.save_player(NOTCH, dead).unwrap();
    drop(world);

    let mut again = Server::spawn(crate::common::blazerod(), server.dir.clone());
    let mut notch = join(&again, "Notch");
    let respawn = Serverbound::ClientCommand(ClientCommand { action: VarInt(0) });
    send(&mut notch, respawn);
    loop {
        let body = notch.packet();
        if i32::from(body[0]) == ids::RESPAWN {
            break;
        }
    }
    let [x, y, z] = teleported(&mut notch);
    let beside = (x - 103.5).abs() <= 2.0 && (z - 100.5).abs() <= 2.0;
    assert!(beside && y == f64::from(Y), "{x} {y} {z}");
    drop(notch);
    again.stop();
}
