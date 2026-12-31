//! On the running binary: planks, sticks and a crafting table made in the inventory, the table
//! placed and opened, and a pickaxe made on it.

use std::io::Write;

use blazerod_data::packets::play::clientbound as ids;
use blazerod_data::{Block, BlockState, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::handshake::ClientIntent;
use blazerod_protocol::play::item::ItemStack;
use blazerod_protocol::play::serverbound::{
    AcceptTeleportation, ContainerClick, ContainerClose, ContainerInput, ContainerSlotStateChanged,
    Direction, InteractionHand, PlayerLoaded, SetCarriedItem, UseItemOn,
};
use blazerod_protocol::play::{Clientbound, Serverbound};
use blazerod_protocol::{BlockPos, List, VarInt};
use blazerod_world::save::WorldDir;

use crate::common::Server;
use crate::common::client::{
    Client, assert_registries, assert_start, client_information, finish, known, packs,
};

const NOTCH: u128 = 0xb50a_d385_829d_3141_a216_7e7d_7539_ba7f;
/// The first free cell above the flat floor.
const Y: i32 = -60;

fn compound(entries: Vec<(&str, Tag)>) -> Compound {
    let mut compound = Compound::new();
    for (key, value) in entries {
        compound.insert(key, value);
    }
    compound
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

fn told(client: &mut Client, [x, y, z]: [i32; 3]) -> (BlockState, bool) {
    let mut heard = false;
    loop {
        let body = client.packet();
        match Clientbound::decode(&body) {
            Ok(Clientbound::Sound(_)) => heard = true,
            Ok(Clientbound::BlockUpdate(update)) if update.position == (BlockPos { x, y, z }) => {
                let state = BlockState::from_id(update.state.0.try_into().unwrap()).unwrap();
                return (state, heard);
            }
            _ => {}
        }
    }
}

fn stack(slot: i8, id: &str, count: i32) -> Tag {
    Tag::Compound(compound(vec![
        ("Slot", Tag::Byte(slot)),
        ("id", Tag::String(format!("minecraft:{id}").as_str().into())),
        ("count", Tag::Int(count)),
    ]))
}

fn of(name: &str, count: i32) -> ItemStack {
    ItemStack::new(Item::from_name(name).unwrap(), count)
}

/// The next whole window: its ID and its 46 slots.
fn content(client: &mut Client) -> (i32, Vec<ItemStack>) {
    loop {
        let body = client.packet();
        if i32::from(body[0]) == ids::CONTAINER_SET_CONTENT {
            let Ok(Clientbound::ContainerSetContent(content)) = Clientbound::decode(&body) else {
                panic!("not a content");
            };
            return (content.container_id.0, content.items.0);
        }
    }
}

/// Clicks in the window `window` and gives back its slots afterwards.
fn press(
    client: &mut Client,
    window: i32,
    slot: i16,
    button: i8,
    input: ContainerInput,
) -> Vec<ItemStack> {
    let click = ContainerClick {
        container_id: VarInt(window),
        state_id: VarInt(1),
        slot,
        button,
        input,
        changed: List(Vec::new()),
        carried: None,
    };
    send(client, Serverbound::ContainerClick(click));
    let (of_window, slots) = content(client);
    assert_eq!(of_window, window);
    slots
}

/// Takes the stack of slot `from`, leaves one item of it in each slot of `to`, puts the rest
/// back.
fn spread(client: &mut Client, window: i32, from: i16, to: &[i16]) -> Vec<ItemStack> {
    press(client, window, from, 0, ContainerInput::Pickup);
    for &slot in to {
        press(client, window, slot, 1, ContainerInput::Pickup);
    }
    press(client, window, from, 0, ContainerInput::Pickup)
}

#[test]
fn a_pickaxe_is_made_from_logs() {
    let mut server = Server::start_with("crafting", "online-mode=false", &[], |dir| {
        let world = WorldDir::open(dir.join("world")).unwrap();
        let pos = [0.5, f64::from(Y), 0.5].map(Tag::Double).to_vec();
        let player = compound(vec![
            ("Pos", Tag::List(pos)),
            ("Inventory", Tag::List(vec![stack(0, "oak_log", 3)])),
            ("playerGameType", Tag::Int(0)),
        ]);
        world.save_player(NOTCH, player).unwrap();
    });
    let mut client = enter(&server, "Notch");

    // Planks, shift-clicked: all the logs at once, into the last hotbar slot.
    press(&mut client, 0, 36, 0, ContainerInput::Pickup);
    press(&mut client, 0, 1, 0, ContainerInput::Pickup);
    let slots = press(&mut client, 0, 0, 0, ContainerInput::QuickMove);
    assert_eq!(slots[44], of("minecraft:oak_planks", 12));
    // Sticks, then the table.
    spread(&mut client, 0, 44, &[1, 3]);
    press(&mut client, 0, 0, 0, ContainerInput::Pickup);
    let slots = press(&mut client, 0, 37, 0, ContainerInput::Pickup);
    assert_eq!(slots[37], of("minecraft:stick", 4));
    spread(&mut client, 0, 44, &[1, 2, 3, 4]);
    let slots = press(&mut client, 0, 0, 0, ContainerInput::QuickMove);
    assert_eq!(slots[43], of("minecraft:crafting_table", 1));

    send(
        &mut client,
        Serverbound::SetCarriedItem(SetCarriedItem { slot: 7 }),
    );
    let table = [2, Y, 0];
    click(&mut client, [2, Y - 1, 0], 1);
    assert_eq!(
        told(&mut client, table).0,
        Block::CRAFTING_TABLE.default_state()
    );
    click(&mut client, table, 2);
    let window = loop {
        let body = client.packet();
        if let Ok(Clientbound::OpenScreen(open)) = Clientbound::decode(&body) {
            assert_eq!(open.menu.0, 13);
            break open.container_id.0;
        }
    };
    assert_eq!(window, 1);
    let (of_window, slots) = content(&mut client);
    assert_eq!(of_window, window);
    assert_eq!(slots[45], of("minecraft:oak_planks", 6));

    spread(&mut client, window, 45, &[1, 2, 3]);
    spread(&mut client, window, 38, &[5, 8]);
    let slots = press(&mut client, window, 0, 0, ContainerInput::QuickMove);
    assert_eq!(slots[44], of("minecraft:wooden_pickaxe", 1));
    let close = ContainerClose {
        container_id: VarInt(window),
    };
    send(&mut client, Serverbound::ContainerClose(close));
    let (of_window, slots) = content(&mut client);
    assert_eq!(
        (of_window, slots[43].clone()),
        (0, of("minecraft:wooden_pickaxe", 1))
    );

    drop(client);
    server.stop();
    let world = WorldDir::open(server.dir.join("world")).unwrap();
    let player = world.load_player(NOTCH).unwrap().value.unwrap();
    let Some(Tag::List(saved)) = player.get("Inventory") else {
        panic!("no inventory");
    };
    let mut held: Vec<(Option<&Tag>, Option<&Tag>)> = saved
        .iter()
        .map(|tag| match tag {
            Tag::Compound(stack) => (stack.get("Slot"), stack.get("count")),
            _ => (None, None),
        })
        .collect();
    held.sort_by_key(|entry| match entry.0 {
        Some(&Tag::Byte(slot)) => slot,
        _ => -1,
    });
    // Sticks, the pickaxe, the planks left.
    let entry = |slot, count| (Some(Tag::Byte(slot)), Some(Tag::Int(count)));
    let held: Vec<_> = held
        .into_iter()
        .map(|(slot, count)| (slot.cloned(), count.cloned()))
        .collect();
    assert_eq!(held, [entry(1, 2), entry(7, 1), entry(8, 3)]);
}

/// The next values of a window: which of them, and what each says.
fn values(client: &mut Client, window: i32, count: usize) -> Vec<(i16, i16)> {
    let mut values = Vec::new();
    while values.len() < count {
        let body = client.packet();
        if let Ok(Clientbound::ContainerSetData(data)) = Clientbound::decode(&body) {
            assert_eq!(data.container_id.0, window);
            values.push((data.id, data.value));
        }
    }
    values
}

/// Opens the crafter at `pos`: the ID of the window, its ten values read.
fn open_crafter(client: &mut Client, pos: [i32; 3], sequence: i32) -> i32 {
    click(client, pos, sequence);
    let window = loop {
        let body = client.packet();
        if let Ok(Clientbound::OpenScreen(open)) = Clientbound::decode(&body) {
            assert_eq!(open.menu.0, 7);
            break open.container_id.0;
        }
    };
    let off: Vec<_> = (0..10).map(|id| (id, 0)).collect();
    assert_eq!(values(client, window, 10), off);
    window
}

#[test]
fn a_slot_turned_off_is_told_to_all_who_look() {
    let other = 0xa762_f560_4fce_3236_812a_b80e_fff0_b62b;
    let server = Server::start_with("crafter-slots", "online-mode=false", &[], |dir| {
        let world = WorldDir::open(dir.join("world")).unwrap();
        for (uuid, held) in [(NOTCH, vec![stack(0, "crafter", 1)]), (other, vec![])] {
            let pos = [0.5, f64::from(Y), 0.5].map(Tag::Double).to_vec();
            let player = compound(vec![
                ("Pos", Tag::List(pos)),
                ("Inventory", Tag::List(held)),
                ("playerGameType", Tag::Int(0)),
            ]);
            world.save_player(uuid, player).unwrap();
        }
    });
    let mut first = enter(&server, "Notch");
    let mut second = enter(&server, "jeb_");
    let pos = [2, Y, 0];
    click(&mut first, [2, Y - 1, 0], 1);
    assert_eq!(told(&mut first, pos).0.block(), Block::CRAFTER);
    assert_eq!(told(&mut second, pos).0.block(), Block::CRAFTER);
    let window = open_crafter(&mut first, pos, 2);
    let watched = open_crafter(&mut second, pos, 1);

    let off = ContainerSlotStateChanged {
        slot_id: VarInt(4),
        container_id: VarInt(window),
        enabled: false,
    };
    send(&mut first, Serverbound::ContainerSlotStateChanged(off));
    assert_eq!(values(&mut first, window, 1), [(4, 1)]);
    assert_eq!(values(&mut second, watched, 1), [(4, 1)]);
}
