//! The inventory of a saved player on the running binary: received on entry, and left in the
//! file as it was. What the player holds is shown to another one.

use blazerod_text::english_message;
use std::io::Write;

use blazerod_data::Item;
use blazerod_data::packets::play::clientbound as ids;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::handshake::ClientIntent;
use blazerod_protocol::play::entity::EquipmentSlot;
use blazerod_protocol::play::item::{Component, ItemStack, UntrustedStack};
use blazerod_protocol::play::serverbound::{
    AcceptTeleportation, ChunkBatchReceived, ContainerClick, ContainerClose, ContainerInput,
    Direction, InteractionHand, MovePlayerPos, MovementFlags, PlayerAction, PlayerActionKind,
    SetCreativeModeSlot, UseItemOn,
};
use blazerod_protocol::play::{Clientbound, Serverbound};
use blazerod_protocol::{
    List, VarInt, play::serverbound::PlayerLoaded, play::serverbound::SetCarriedItem,
};
use blazerod_world::save::WorldDir;

use crate::common::Server;
use crate::common::client::{
    Client, assert_registries, assert_start, client_information, finish, known, packs,
};

const NOTCH: u128 = 0xb50a_d385_829d_3141_a216_7e7d_7539_ba7f;

fn compound<const N: usize>(entries: [(&str, Tag); N]) -> Compound {
    let mut compound = Compound::new();
    for (key, value) in entries {
        compound.insert(key, value);
    }
    compound
}

fn stack(slot: i8, id: &str, count: i32, components: Compound) -> Tag {
    Tag::Compound(compound([
        ("Slot", Tag::Byte(slot)),
        ("id", Tag::String(id.into())),
        ("count", Tag::Int(count)),
        ("components", Tag::Compound(components)),
    ]))
}

/// What a client is shown of the sword of [`saved`]: its damage and its name, the string `x`.
fn shown() -> [Component; 2] {
    [
        Component::Damage(VarInt(5)),
        Component::CustomName(vec![8, 0, 1, b'x']),
    ]
}

/// What this server does not understand, and what vanilla would drop or change.
fn saved() -> Compound {
    let components = compound([
        ("minecraft:damage", Tag::Int(5)),
        ("mod:charm", Tag::Compound(compound([("a", Tag::Long(1))]))),
        ("minecraft:custom_name", Tag::String("x".into())),
        ("minecraft:repair_cost", Tag::Int(-3)),
    ]);
    let list = vec![
        stack(0, "minecraft:diamond_sword", 1, components),
        stack(1, "mod:thing", 7, Compound::new()),
        stack(2, "minecraft:stone", 1000, Compound::new()),
        stack(100, "minecraft:dirt", 1, Compound::new()),
    ];
    let head = stack(0, "mod:hat", 1, Compound::new());
    compound([
        ("Inventory", Tag::List(list)),
        (
            "equipment",
            Tag::Compound(compound([("head", head), ("wat", Tag::Int(1))])),
        ),
        ("SelectedItemSlot", Tag::Int(2)),
    ])
}

/// The NBT bytes of the fields holding items.
fn items_of(player: &Compound) -> Vec<u8> {
    let mut bytes = Vec::new();
    for key in ["Inventory", "equipment"] {
        blazerod_nbt::write_network(player.get(key), &mut bytes).unwrap();
    }
    bytes
}

fn enter(server: &Server, name: &str) -> Client {
    let mut client = Client::join_as(server, name, Some(256), ClientIntent::Login);
    client.send(client_information("en_us"));
    assert_start(&mut client);
    client.send(packs(known()));
    assert_registries(&mut client, true);
    client.send(finish());
    client
}

#[test]
fn a_saved_inventory_is_shown_and_left_as_it_was() {
    let mut server = Server::start_with("inventory", "online-mode=false", &[], |dir| {
        let world = WorldDir::open(dir.join("world")).unwrap();
        world.save_player(NOTCH, saved()).unwrap();
    });
    let mut client = enter(&server, "Notch");
    let content = loop {
        let body = client.packet();
        if i32::from(body[0]) == ids::CONTAINER_SET_CONTENT {
            break body;
        }
    };
    let Ok(Clientbound::ContainerSetContent(content)) = Clientbound::decode(&content) else {
        panic!("not the content");
    };
    let items = content.items.0;
    assert_eq!(items.len(), 46);
    let mut sword = ItemStack::new(Item::from_name("minecraft:diamond_sword").unwrap(), 1);
    sword.added.extend(shown());
    assert_eq!(items[36], sword);
    assert_eq!(items[37], ItemStack::EMPTY);
    let stone = Item::from_name("minecraft:stone").unwrap();
    assert_eq!(items[38], ItemStack::new(stone, 1));
    assert_eq!(items.iter().filter(|stack| stack.count > 0).count(), 2);

    let bytes = client.encode(&Serverbound::PlayerLoaded(PlayerLoaded {}));
    client.stream.write_all(&bytes).unwrap();
    drop(client);
    server.stop();
    let world = WorldDir::open(server.dir.join("world")).unwrap();
    let after = world.load_player(NOTCH).unwrap().value.unwrap();
    // Saved again: the position is one the server wrote.
    assert!(after.get("Pos").is_some());
    assert_eq!(items_of(&after), items_of(&saved()));
}

fn send(client: &mut Client, packet: Serverbound) {
    let bytes = client.encode(&packet);
    client.stream.write_all(&bytes).unwrap();
}

fn hold(client: &mut Client, slot: i16) {
    let bytes = client.encode(&Serverbound::SetCarriedItem(SetCarriedItem { slot }));
    client.stream.write_all(&bytes).unwrap();
}

/// The next packet with this id.
fn expect(client: &mut Client, id: i32) -> Vec<u8> {
    loop {
        let body = client.packet();
        if i32::from(body[0]) == id {
            return body;
        }
    }
}

fn worn(client: &mut Client) -> Vec<(EquipmentSlot, ItemStack)> {
    let body = expect(client, ids::SET_EQUIPMENT);
    let Ok(Clientbound::SetEquipment(packet)) = Clientbound::decode(&body) else {
        panic!("not the equipment");
    };
    packet.slots
}

#[test]
fn another_player_sees_what_is_held() {
    let server = Server::start_with("held-item", "online-mode=false", &[], |dir| {
        let world = WorldDir::open(dir.join("world")).unwrap();
        world.save_player(NOTCH, saved()).unwrap();
    });
    let mut viewer = enter(&server, "jeb_");
    expect(&mut viewer, ids::CHUNK_BATCH_FINISHED);
    let mut holder = enter(&server, "Notch");
    let stone = ItemStack::new(Item::from_name("minecraft:stone").unwrap(), 1);
    assert_eq!(worn(&mut viewer), [(EquipmentSlot::MainHand, stone)]);
    // Out of the hotbar: ignored, and the connection stays.
    for slot in [9, -1, 1] {
        hold(&mut holder, slot);
    }
    let empty = [(EquipmentSlot::MainHand, ItemStack::EMPTY)];
    assert_eq!(worn(&mut viewer), empty);
    hold(&mut holder, 0);
    let held = worn(&mut viewer);
    assert_eq!(held[0].1.item.name(), "minecraft:diamond_sword");
    assert_eq!(held[0].1.added, shown());
}

fn press_swap(client: &mut Client) {
    let bytes = client.encode(&Serverbound::PlayerAction(PlayerAction {
        action: PlayerActionKind::SwapItemWithOffhand,
        position: BlockPos { x: 0, y: 0, z: 0 },
        direction: 0,
        sequence: VarInt(0),
    }));
    client.stream.write_all(&bytes).unwrap();
}

fn load(client: &mut Client) {
    let bytes = client.encode(&Serverbound::PlayerLoaded(PlayerLoaded {}));
    client.stream.write_all(&bytes).unwrap();
}

fn slot(client: &mut Client) -> (i16, ItemStack) {
    let body = expect(client, ids::CONTAINER_SET_SLOT);
    let Ok(Clientbound::ContainerSetSlot(packet)) = Clientbound::decode(&body) else {
        panic!("not a slot");
    };
    (packet.slot, packet.item)
}

/// The stacks of the menu a client receives on entry.
fn menu(client: &mut Client) -> Vec<ItemStack> {
    let body = expect(client, ids::CONTAINER_SET_CONTENT);
    let Ok(Clientbound::ContainerSetContent(content)) = Clientbound::decode(&body) else {
        panic!("not the content");
    };
    content.items.0
}

#[test]
fn swapped_hands_are_seen_saved_and_found_again() {
    let mut server = Server::start_with("swap-hands", "online-mode=false", &[], |dir| {
        let world = WorldDir::open(dir.join("world")).unwrap();
        world.save_player(NOTCH, saved()).unwrap();
    });
    let mut viewer = enter(&server, "jeb_");
    expect(&mut viewer, ids::CHUNK_BATCH_FINISHED);
    let mut holder = enter(&server, "Notch");
    let before = menu(&mut holder);
    load(&mut holder);
    // The held slot is the third, which holds stone; the left hand is empty.
    press_swap(&mut holder);
    let stone = before[38].clone();
    assert_eq!(slot(&mut holder), (38, ItemStack::EMPTY));
    assert_eq!(slot(&mut holder), (45, stone.clone()));
    let event = loop {
        let body = expect(&mut viewer, ids::ENTITY_EVENT);
        match Clientbound::decode(&body) {
            Ok(Clientbound::EntityEvent(event)) if event.event == 55 => break event,
            _ => {}
        }
    };
    assert!(event.entity_id > 0);
    drop(holder);
    drop(viewer);

    // Gone and back, on the same server.
    server
        .read_until(|line| line.contains(&english_message("multiplayer.player.left", &["Notch"])));
    let mut holder = enter(&server, "Notch");
    let after = menu(&mut holder);
    assert_eq!(
        (after[38].clone(), after[45].clone()),
        (ItemStack::EMPTY, stone)
    );
    load(&mut holder);
    press_swap(&mut holder);
    assert_eq!(slot(&mut holder), (38, before[38].clone()));
    drop(holder);
    server.stop();
    let world = WorldDir::open(server.dir.join("world")).unwrap();
    let player = world.load_player(NOTCH).unwrap().value.unwrap();
    // What the server does not understand is still there.
    let Some(Tag::List(list)) = player.get("Inventory") else {
        panic!("no inventory");
    };
    assert_eq!(list.len(), 4);
    assert_eq!(player.get("equipment"), saved().get("equipment"));
}

/// A click whose prediction says nothing true.
fn click(slot: i16, button: i8, input: ContainerInput) -> Serverbound<'static> {
    Serverbound::ContainerClick(ContainerClick {
        container_id: VarInt(0),
        // Of no content sent: the whole of it answers.
        state_id: VarInt(-1),
        slot,
        button,
        input,
        changed: List(vec![(slot, None)]),
        carried: None,
    })
}

/// The menu and the stack held by the mouse.
fn content(client: &mut Client) -> (Vec<ItemStack>, ItemStack) {
    let body = expect(client, ids::CONTAINER_SET_CONTENT);
    let Ok(Clientbound::ContainerSetContent(content)) = Clientbound::decode(&body) else {
        panic!("not the content");
    };
    (content.items.0, content.carried)
}

#[test]
fn clicked_stacks_move_and_the_one_on_the_mouse_drops_on_leaving() {
    let mut server = Server::start_with("clicks", "online-mode=false", &[], |dir| {
        let world = WorldDir::open(dir.join("world")).unwrap();
        world.save_player(NOTCH, saved()).unwrap();
    });
    let mut client = enter(&server, "Notch");
    let before = menu(&mut client);
    // The stone is picked up, and put back by closing the window.
    send(&mut client, click(38, 0, ContainerInput::Pickup));
    let (items, carried) = content(&mut client);
    assert_eq!((&items[38], &carried), (&ItemStack::EMPTY, &before[38]));
    send(
        &mut client,
        Serverbound::ContainerClose(ContainerClose {
            container_id: VarInt(0),
        }),
    );
    // The second slot of the hotbar is unknown: the first free one is where it came from.
    // It comes back alone, then the empty cursor.
    assert_eq!(slot(&mut client), (38, before[38].clone()));
    let body = expect(&mut client, ids::SET_CURSOR_ITEM);
    let Ok(Clientbound::SetCursorItem(cursor)) = Clientbound::decode(&body) else {
        panic!("not the cursor");
    };
    assert_eq!(cursor.item, ItemStack::EMPTY);
    // The sword is put in the bag, then the player leaves with the stone on the mouse.
    send(&mut client, click(36, 0, ContainerInput::QuickMove));
    let (items, _) = content(&mut client);
    assert_eq!((&items[36], &items[9]), (&ItemStack::EMPTY, &before[36]));
    send(&mut client, click(38, 0, ContainerInput::Pickup));
    assert_eq!(content(&mut client).1, before[38]);
    drop(client);

    server
        .read_until(|line| line.contains(&english_message("multiplayer.player.left", &["Notch"])));
    let mut client = enter(&server, "Notch");
    let (items, carried) = content(&mut client);
    assert_eq!(carried, ItemStack::EMPTY);
    assert_eq!(items[9], before[36]);
    // The stone is on the ground, not in the inventory as well.
    assert_eq!(items[36], ItemStack::EMPTY);
    assert_eq!(items.iter().filter(|stack| stack.count > 0).count(), 1);
    drop(client);
    server.stop();
    let world = WorldDir::open(server.dir.join("world")).unwrap();
    let after = world.load_player(NOTCH).unwrap().value.unwrap();
    // The moved sword keeps every component the server does not understand.
    let components = |player: &Compound, slot: i8| {
        let Some(Tag::List(list)) = player.get("Inventory") else {
            panic!("no inventory");
        };
        let found = list.iter().find_map(|entry| match entry {
            Tag::Compound(data) if data.get("Slot") == Some(&Tag::Byte(slot)) => Some(data),
            _ => None,
        });
        found.unwrap().get("components").cloned()
    };
    assert_eq!(components(&after, 9), components(&saved(), 0));
}

#[test]
fn what_a_client_predicted_is_taken_back() {
    let server = Server::start_with("predictions", "online-mode=false", &[], |dir| {
        let world = WorldDir::open(dir.join("world")).unwrap();
        let mut player = saved();
        let position = [0.5, -60.0, 0.5].map(Tag::Double);
        player.insert("Pos", Tag::List(position.into()));
        world.save_player(NOTCH, player).unwrap();
    });
    let mut client = enter(&server, "Notch");
    let before = menu(&mut client);
    load(&mut client);
    expect(&mut client, ids::CHUNK_BATCH_FINISHED);

    // A click that does nothing, on a crafting slot: the true stacks come back.
    send(&mut client, click(1, 0, ContainerInput::Pickup));
    assert_eq!(menu(&mut client), before);

    // A block placed on the ground: both blocks, then the sequence.
    let position = BlockPos { x: 0, y: -61, z: 0 };
    send(
        &mut client,
        Serverbound::UseItemOn(UseItemOn {
            hand: InteractionHand::MainHand,
            position,
            face: Direction::Up,
            cursor_x: 0.5,
            cursor_y: 1.0,
            cursor_z: 0.5,
            inside: false,
            world_border: false,
            sequence: VarInt(3),
        }),
    );
    let mut blocks = Vec::new();
    let sequence = loop {
        let body = client.packet();
        if i32::from(body[0]) == ids::BLOCK_UPDATE || i32::from(body[0]) == ids::BLOCK_CHANGED_ACK {
            match Clientbound::decode(&body) {
                Ok(Clientbound::BlockUpdate(update)) => blocks.push(update.position),
                Ok(Clientbound::BlockChangedAck(ack)) => break ack.sequence.0,
                _ => panic!("unreadable"),
            }
        }
    };
    assert_eq!(sequence, 3);
    assert_eq!(blocks, [position, BlockPos { x: 0, y: -60, z: 0 }]);
}

/// Also the empty hand of a newcomer, whose game mode the server settings give.
#[test]
fn a_stack_taken_in_creative_is_found_again() {
    let settings = "online-mode=false\ngamemode=creative";
    let mut server = Server::start_with("creative", settings, &[], |_| {});
    let mut client = enter(&server, "Notch");
    expect(&mut client, ids::CHUNK_BATCH_FINISHED);
    load(&mut client);
    let stone = Item::from_name("minecraft:stone").unwrap();
    send(
        &mut client,
        Serverbound::SetCreativeModeSlot(SetCreativeModeSlot {
            slot: 36,
            item: UntrustedStack {
                count: 1,
                item: stone,
                added: 0,
                removed: 0,
                components: &[],
            },
        }),
    );
    // The game answers a click once it has handled the packet before it.
    send(&mut client, click(-999, 0, ContainerInput::Pickup));
    assert_eq!(content(&mut client).0[36], ItemStack::new(stone, 1));
    drop(client);

    server
        .read_until(|line| line.contains(&english_message("multiplayer.player.left", &["Notch"])));
    let mut client = enter(&server, "Notch");
    assert_eq!(menu(&mut client)[36], ItemStack::new(stone, 1));
    drop(client);
    server.stop();
}

/// The offline UUIDs of `Heavy1` to `Heavy5`.
const HEAVY: [u128; 5] = [
    0xca66_c5ad_69ac_3cb3_b4f9_36df_34a0_7658,
    0x6859_7cbd_d909_3f23_9301_12c4_6562_065b,
    0x2205_a6ee_c726_3858_abdc_995d_ea20_6fd0,
    0xd591_4924_56eb_3b7e_96d0_25e1_6a33_576d,
    0xe8a8_d039_c624_3d13_b89a_6c8c_1428_a050,
];

/// 1.9 MB of `custom_data` in hand, under what one frame and one NBT may hold.
#[test]
fn heavily_loaded_neighbours_do_not_disconnect_a_newcomer() {
    let data = Tag::Compound(compound([("a", Tag::ByteArray(vec![1; 1_900_000]))]));
    let components = compound([("minecraft:custom_data", data)]);
    let heavy = compound([(
        "Inventory",
        Tag::List(vec![stack(0, "minecraft:stone", 1, components)]),
    )]);
    let server = Server::start_with("heavy-neighbours", "online-mode=false", &[], |dir| {
        let world = WorldDir::open(dir.join("world")).unwrap();
        for uuid in HEAVY {
            world.save_player(uuid, heavy.clone()).unwrap();
        }
    });
    for number in 1..=HEAVY.len() {
        let mut holder = enter(&server, &format!("Heavy{number}"));
        expect(&mut holder, ids::CHUNK_BATCH_FINISHED);
        // Read on, so that only the newcomer is put to the test. Ends with the server.
        let mut stream = holder.stream.try_clone().unwrap();
        std::thread::spawn(move || std::io::copy(&mut stream, &mut std::io::sink()));
    }
    let mut newcomer = enter(&server, "Notch");
    let stone = ItemStack::new(Item::from_name("minecraft:stone").unwrap(), 1);
    let (mut spawn, mut seen) = (None, 0);
    while seen < HEAVY.len() {
        let body = newcomer.packet();
        let id = i32::from(body[0]);
        if id == ids::PLAYER_POSITION {
            let Ok(Clientbound::PlayerPosition(packet)) = Clientbound::decode(&body) else {
                panic!("not a position");
            };
            spawn = Some(packet.position);
            let accept = Serverbound::AcceptTeleportation(AcceptTeleportation {
                teleport_id: packet.teleport_id,
                position: packet.position,
                y_rot: 0.0,
                x_rot: 0.0,
            });
            send(&mut newcomer, accept);
            load(&mut newcomer);
        } else if id == ids::CHUNK_BATCH_FINISHED {
            let ack = ChunkBatchReceived {
                desired_chunks_per_tick: 64.0,
            };
            send(&mut newcomer, Serverbound::ChunkBatchReceived(ack));
            // Others are looked for when the player moves, even on the spot.
            let movement = MovePlayerPos {
                position: spawn.expect("placed"),
                flags: MovementFlags {
                    on_ground: true,
                    horizontal_collision: false,
                },
            };
            send(&mut newcomer, Serverbound::MovePlayerPos(movement));
        } else if id == ids::SET_EQUIPMENT {
            let Ok(Clientbound::SetEquipment(packet)) = Clientbound::decode(&body) else {
                panic!("not the equipment");
            };
            assert_eq!(packet.slots, [(EquipmentSlot::MainHand, stone.clone())]);
            seen += 1;
        }
    }
}
