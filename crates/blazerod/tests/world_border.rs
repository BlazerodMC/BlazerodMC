//! On the running binary: `/worldborder` typed in the console. Who it leaves outside is hurt,
//! who watches sees the border move, and it is still there after the stop.

use std::io::Write;

use blazerod_data::packets::play::clientbound as ids;
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_world::save::WorldDir;

use crate::breaking::{SETTINGS, settle, until};
use crate::common::Server;
use crate::common::client::Client;

fn console(server: &mut Server, command: &str) {
    let stdin = server.child.stdin.as_mut().unwrap();
    writeln!(stdin, "{command}").unwrap();
}

/// The next packet of this id, as it is shown.
fn next_of(client: &mut Client, id: i32) -> String {
    let body = until(client, id);
    format!("{:?}", Clientbound::decode(&body).expect("a packet"))
}

#[test]
fn who_is_left_outside_is_hurt_and_who_watches_sees_the_border_move() {
    let mut server = Server::start("worldborder", SETTINGS);
    let (mut watcher, _) = settle(&server, "Watcher");
    console(&mut server, "gamemode creative Watcher");
    let (mut walker, _) = settle(&server, "Walker");
    // One point of damage at a time: far out, a new border kills at once.
    console(&mut server, "worldborder damage amount 0.001");
    console(&mut server, "worldborder center 100.0 100.0");
    console(&mut server, "worldborder set 10");

    let shown = next_of(&mut watcher, ids::SET_BORDER_CENTER);
    assert_eq!(
        shown,
        "SetBorderCenter(SetBorderCenter { center_x: 100.0, center_z: 100.0 })"
    );
    let shown = next_of(&mut watcher, ids::SET_BORDER_SIZE);
    assert_eq!(shown, "SetBorderSize(SetBorderSize { size: 10.0 })");
    let health = loop {
        let body = until(&mut walker, ids::SET_HEALTH);
        let Ok(Clientbound::SetHealth(sent)) = Clientbound::decode(&body) else {
            panic!("not a health");
        };
        if sent.health < 20.0 {
            break sent.health;
        }
    };
    assert_eq!(health, 19.0);

    console(&mut server, "worldborder set 30 5s");
    let shown = next_of(&mut watcher, ids::SET_BORDER_LERP_SIZE);
    assert_eq!(
        shown,
        "SetBorderLerpSize(SetBorderLerpSize { old_size: 10.0, new_size: 30.0, \
         lerp_time: VarLong(100) })"
    );
    server.stop();
    let world = WorldDir::open(server.dir.join("world")).unwrap();
    let saved = world.load_saved_data(Some("minecraft:overworld"), "minecraft:world_border");
    let Ok(Some(Tag::Compound(data))) = saved else {
        panic!("no border: {saved:?}");
    };
    assert_eq!(data.get("center_x"), Some(&Tag::Double(100.0)));
    assert_eq!(data.get("lerp_target"), Some(&Tag::Double(30.0)));
}
