//! On the running binary: a player throws stones and leaves, another one with a full inventory
//! takes what fits, then the rest once a slot is free, and both files account for every stone.

use crate::common;
use std::io::Write;
use std::path::Path;

use blazerod_data::packets::play::clientbound as ids;
use blazerod_data::{Block, EntityType, Item};
use blazerod_nbt::{Compound, Tag, read_named};
use blazerod_protocol::handshake::ClientIntent;
use blazerod_protocol::play::Vec3;
use blazerod_protocol::play::item::ItemStack;
use blazerod_protocol::play::serverbound::{
    AcceptTeleportation, ChunkBatchReceived, ClientTickEnd, ContainerClick, ContainerInput,
    Direction, InteractionHand, MovePlayerPos, MovementFlags, PlayerAction, PlayerActionKind,
    PlayerLoaded, SetCarriedItem, UseItemOn,
};
use blazerod_protocol::play::{Clientbound, Serverbound};
use blazerod_protocol::{BlockPos, List, VarInt};
use blazerod_world::ChunkPos;
use blazerod_world::region::RegionStorage;
use blazerod_world::save::WorldDir;

use crate::common::Server;
use crate::common::client::{
    Client, assert_registries, assert_start, client_information, finish, known, packs,
};

const NOTCH: u128 = 0xb50a_d385_829d_3141_a216_7e7d_7539_ba7f;
const JEB: u128 = 0xa762_f560_4fce_3236_812a_b80e_fff0_b62b;

fn compound<const N: usize>(entries: [(&str, Tag); N]) -> Compound {
    let mut compound = Compound::new();
    for (key, value) in entries {
        compound.insert(key, value);
    }
    compound
}

/// A survival player on the flat floor at `z`, looking south, with `inventory`.
fn player(z: f64, inventory: Vec<Tag>) -> Compound {
    let position = [0.5, -60.0, z].map(Tag::Double);
    compound([
        ("Pos", Tag::List(position.into())),
        (
            "Rotation",
            Tag::List(vec![Tag::Float(0.0), Tag::Float(0.0)]),
        ),
        ("playerGameType", Tag::Int(0)),
        ("Inventory", Tag::List(inventory)),
    ])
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

fn send(client: &mut Client, packet: Serverbound) {
    let bytes = client.encode(&packet);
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

fn saved_stacks(world: &WorldDir, uuid: u128) -> Vec<Tag> {
    let player = world.load_player(uuid).unwrap().value.unwrap();
    match player.get("Inventory") {
        Some(Tag::List(list)) => list.clone(),
        _ => Vec::new(),
    }
}

fn stack(slot: i8, id: &str, count: i32) -> Tag {
    Tag::Compound(compound([
        ("Slot", Tag::Byte(slot)),
        ("id", Tag::String(format!("minecraft:{id}").as_str().into())),
        ("count", Tag::Int(count)),
    ]))
}

fn press(client: &mut Client, action: PlayerActionKind) {
    send(
        client,
        Serverbound::PlayerAction(PlayerAction {
            action,
            position: BlockPos { x: 0, y: 0, z: 0 },
            direction: 0,
            sequence: VarInt(0),
        }),
    );
}

/// Reads until the item `thrown` has given stones to the client's slot, or is gone.
fn until_told(client: &mut Client, thrown: i32, gone: bool) -> (Vec<i32>, Vec<(i16, ItemStack)>) {
    let (mut taken, mut slots) = (Vec::new(), Vec::new());
    loop {
        let body = client.packet();
        match Clientbound::decode(&body) {
            Ok(Clientbound::TakeItemEntity(take)) if take.item_id.0 == thrown => {
                taken.push(take.amount.0);
            }
            Ok(Clientbound::ContainerSetSlot(set)) => {
                slots.push((set.slot, set.item));
                if !gone {
                    return (taken, slots);
                }
            }
            Ok(Clientbound::RemoveEntities(remove))
                if remove.entity_ids.0.contains(&VarInt(thrown)) =>
            {
                assert!(gone, "removed with stones left");
                return (taken, slots);
            }
            _ => {}
        }
    }
}

#[test]
fn thrown_stones_are_all_picked_up_after_their_thrower_left() {
    // Dirt everywhere but for 62 stones in slot 9: room for 2 more.
    let full = (0..36).map(|slot| match slot {
        9 => stack(slot, "stone", 62),
        _ => stack(slot, "dirt", 64),
    });
    let mut server = Server::start_with("thrown-item", "online-mode=false", &[], |dir| {
        let world = WorldDir::open(dir.join("world")).unwrap();
        let five = vec![stack(0, "stone", 5)];
        world.save_player(NOTCH, player(0.5, five)).unwrap();
        world.save_player(JEB, player(4.0, full.collect())).unwrap();
    });
    let mut picker = enter(&server, "jeb_");
    expect(&mut picker, ids::CHUNK_BATCH_FINISHED);
    send(&mut picker, Serverbound::PlayerLoaded(PlayerLoaded {}));
    let mut thrower = enter(&server, "Notch");
    expect(&mut thrower, ids::CHUNK_BATCH_FINISHED);
    send(&mut thrower, Serverbound::PlayerLoaded(PlayerLoaded {}));
    press(&mut thrower, PlayerActionKind::DropAllItems);

    let item = EntityType::from_name("minecraft:item").unwrap();
    let thrown = loop {
        let body = expect(&mut picker, ids::ADD_ENTITY);
        let Ok(Clientbound::AddEntity(add)) = Clientbound::decode(&body) else {
            panic!("not an entity");
        };
        if add.kind.0 == item {
            break add.entity_id.0;
        }
    };
    // Gone before anyone can pick it up.
    drop(thrower);

    let stones = |count| ItemStack::new(Item::from_name("minecraft:stone").unwrap(), count);
    let told = until_told(&mut picker, thrown, false);
    // A partial pickup: the slot, and nothing flies.
    assert_eq!(told, (vec![], vec![(9, stones(64))]));
    // The held dirt goes, and the 3 stones still lying take its place.
    press(&mut picker, PlayerActionKind::DropAllItems);
    let told = until_told(&mut picker, thrown, true);
    assert_eq!(told, (vec![3], vec![(36, stones(3))]));

    drop(picker);
    server.stop();
    let world = WorldDir::open(server.dir.join("world")).unwrap();
    assert!(saved_stacks(&world, NOTCH).is_empty());
    let saved = saved_stacks(&world, JEB);
    let count = |slot: i8| {
        let held = saved.iter().find_map(|tag| match tag {
            Tag::Compound(held) if held.get("Slot") == Some(&Tag::Byte(slot)) => Some(held),
            _ => None,
        });
        held.map(|held| (held.get("id").cloned(), held.get("count").cloned()))
    };
    let expected = |id: &str, count| {
        let id = Tag::String(format!("minecraft:{id}").as_str().into());
        Some((Some(id), Some(Tag::Int(count))))
    };
    assert_eq!(saved.len(), 36);
    assert_eq!(count(0), expected("stone", 3));
    assert_eq!(count(9), expected("stone", 64));
    assert!(
        (1..36)
            .filter(|&s| s != 9)
            .all(|s| count(s) == expected("dirt", 64))
    );
}

/// The `z` of the entity of an `add_entity`.
fn added_at(body: &[u8]) -> f64 {
    let Ok(Clientbound::AddEntity(added)) = Clientbound::decode(body) else {
        panic!("not an entity");
    };
    added.position.z
}

/// `entity-broadcast-range-percentage`: a tenth of the 512 blocks of a player leaves out one 60
/// blocks away, within the view of 80.
#[test]
fn the_broadcast_range_percentage_hides_the_players_farther_off() {
    for (percentage, far_is_seen) in [(100, true), (10, false)] {
        let settings = format!(
            "online-mode=false\nview-distance=5\n\
             entity-broadcast-range-percentage={percentage}"
        );
        let name = format!("broadcast-range-{percentage}");
        let server = Server::start_with(&name, &settings, &[], |dir| {
            let world = WorldDir::open(dir.join("world")).unwrap();
            world.save_player(NOTCH, player(0.5, Vec::new())).unwrap();
            world.save_player(JEB, player(60.5, Vec::new())).unwrap();
        });
        let join = |name: &str| {
            let mut client = enter(&server, name);
            expect(&mut client, ids::CHUNK_BATCH_FINISHED);
            send(&mut client, Serverbound::PlayerLoaded(PlayerLoaded {}));
            client
        };
        let mut watcher = enter(&server, "Notch");
        // Up to the chunk of the far player: who arrives from then on is announced at once, if
        // near enough.
        loop {
            let body = watcher.packet();
            match i32::from(body[0]) {
                ids::LEVEL_CHUNK_WITH_LIGHT if body[1..9] == [0, 0, 0, 0, 0, 0, 0, 3] => break,
                ids::CHUNK_BATCH_FINISHED => {
                    let received = ChunkBatchReceived {
                        desired_chunks_per_tick: 64.0,
                    };
                    send(&mut watcher, Serverbound::ChunkBatchReceived(received));
                }
                _ => {}
            }
        }
        let _far = join("jeb_");
        // At the spawn, after: announced after the far player.
        let _near = join("Near");
        let mut seen = vec![added_at(&expect(&mut watcher, ids::ADD_ENTITY))];
        while !seen.iter().any(|&z| z < 30.0) {
            seen.push(added_at(&expect(&mut watcher, ids::ADD_ENTITY)));
        }
        let far = seen.iter().any(|&z| z > 30.0);
        assert_eq!(far, far_is_seen, "{percentage}: {seen:?}");
    }
}

/// A server on the directory of `stopped`, which the two then hold.
fn restart(stopped: &mut Server) -> Server {
    let dir = stopped.dir.clone();
    Server::spawn(common::blazerod(), dir)
}

/// The items that the entity file of the chunk at spawn holds, as (UUID, count, pickup delay).
fn stored_items(dir: &Path) -> Vec<(Tag, i32, i32)> {
    let world = WorldDir::open(dir.join("world")).unwrap();
    let folder = world.dimension_dir("minecraft:overworld").unwrap();
    let mut regions = RegionStorage::read_only(folder.join("entities"));
    let Some(bytes) = regions.read(ChunkPos { x: 0, z: 0 }).unwrap() else {
        return Vec::new();
    };
    let (root, _) = read_named(&bytes, u64::MAX).unwrap();
    let Some(Tag::List(entities)) = root.get("Entities") else {
        panic!("no entities: {root:?}");
    };
    let entities = entities.iter().map(|entity| {
        let Tag::Compound(entity) = entity else {
            panic!("not an entity");
        };
        let Some(Tag::Compound(item)) = entity.get("Item") else {
            panic!("not an item");
        };
        let number = |tag: Option<&Tag>| tag.and_then(Tag::as_int).unwrap();
        let delay = number(entity.get("PickupDelay"));
        (
            entity.get("UUID").unwrap().clone(),
            number(item.get("count")),
            delay,
        )
    });
    entities.collect()
}

/// Looks straight down at the floor at `z`, so that what they drop stays at their feet.
fn looking_down(z: f64, inventory: Vec<Tag>) -> Compound {
    let mut down = player(z, inventory);
    let rotation = vec![Tag::Float(0.0), Tag::Float(90.0)];
    down.insert("Rotation", Tag::List(rotation));
    down
}

/// Enters and waits for the first chunks: the player is then in the game.
fn play(server: &Server, name: &str) -> Client {
    let mut client = enter(server, name);
    expect(&mut client, ids::CHUNK_BATCH_FINISHED);
    send(&mut client, Serverbound::PlayerLoaded(PlayerLoaded {}));
    client
}

/// A click which takes up or puts down the stack of `slot`.
fn click(container: i32, slot: i16) -> Serverbound<'static> {
    Serverbound::ContainerClick(ContainerClick {
        container_id: VarInt(container),
        // Of no content sent: the whole of it answers.
        state_id: VarInt(-1),
        slot,
        button: 0,
        input: ContainerInput::Pickup,
        changed: List(vec![(slot, None)]),
        carried: None,
    })
}

/// Reads until a whole window of the client is one which `found` accepts.
fn until_window(client: &mut Client, who: &str, found: impl Fn(&[ItemStack], &ItemStack) -> bool) {
    loop {
        let body = expect(client, ids::CONTAINER_SET_CONTENT);
        let Ok(Clientbound::ContainerSetContent(content)) = Clientbound::decode(&body) else {
            panic!("{who}: not a content");
        };
        if found(&content.items.0, &content.carried) {
            return;
        }
    }
}

/// Enters and reads until a slot holds `stack`, which it returns. The stack may be picked up at
/// any time from the entry on: it comes alone, or in a whole window. With `alone`, no other slot
/// may be told of before it.
fn enter_and_take(server: &Server, name: &str, stack: &ItemStack, alone: bool) -> (Client, i16) {
    let mut client = enter(server, name);
    loop {
        let body = client.packet();
        if i32::from(body[0]) == ids::CHUNK_BATCH_FINISHED {
            send(&mut client, Serverbound::PlayerLoaded(PlayerLoaded {}));
        }
        match Clientbound::decode(&body) {
            Ok(Clientbound::ContainerSetSlot(set)) => {
                if set.item == *stack {
                    return (client, set.slot);
                }
                assert!(!alone, "{name}: slot {} holds {:?}", set.slot, set.item);
            }
            Ok(Clientbound::ContainerSetContent(content)) => {
                if let Some(slot) = content.items.0.iter().position(|item| item == stack) {
                    return (client, slot.try_into().unwrap());
                }
            }
            _ => {}
        }
    }
}

/// One stop finds four players, four blocks apart, each with stones elsewhere than in a slot: on
/// the ground, under the mouse, in the grid of the inventory and in that of a crafting table. The
/// counts differ, so that each stack is known.
#[test]
fn stacks_out_of_the_slots_at_a_stop_are_found_again_once() {
    // (name, UUID, z, stones): the thrower, then whose stones the stop itself throws.
    const DROPPED: (&str, u128, f64, i32) = ("Notch", NOTCH, 0.5, 5);
    const CURSOR: (&str, u128, f64, i32) =
        ("Cursor", 0x1042_586f_1b08_3570_a4e2_c138_3688_c66d, 4.5, 6);
    const GRID: (&str, u128, f64, i32) =
        ("Grid", 0xa127_8fc4_22ee_3a56_9916_691a_054f_412b, 8.5, 7);
    const TABLE: (&str, u128, f64, i32) =
        ("Table", 0xe349_3d97_1920_30bb_87db_0d0a_e952_285b, 12.5, 8);
    let holders = [DROPPED, CURSOR, GRID, TABLE];
    let stones = |count| ItemStack::new(Item::from_name("minecraft:stone").unwrap(), count);
    let mut server = Server::start_with("saved-stacks", "online-mode=false", &[], |dir| {
        let world = WorldDir::open(dir.join("world")).unwrap();
        for (name, uuid, z, count) in holders {
            let mut inventory = vec![stack(0, "stone", count)];
            if name == TABLE.0 {
                inventory = vec![stack(0, "crafting_table", 1), stack(1, "stone", count)];
            }
            world.save_player(uuid, looking_down(z, inventory)).unwrap();
        }
    });

    let mut cursor = play(&server, CURSOR.0);
    send(&mut cursor, click(0, 36));
    until_window(&mut cursor, CURSOR.0, |_, carried| {
        *carried == stones(CURSOR.3)
    });

    let mut grid = play(&server, GRID.0);
    send(&mut grid, click(0, 36));
    // Into the first cell of the grid.
    send(&mut grid, click(0, 1));
    until_window(&mut grid, GRID.0, |items, _| items[1] == stones(GRID.3));

    let mut table = enter(&server, TABLE.0);
    accept_position(&mut table);
    expect(&mut table, ids::CHUNK_BATCH_FINISHED);
    // The table on the floor two blocks away, then opened.
    for (y, sequence) in [(-61, 1), (-60, 2)] {
        let open = UseItemOn {
            hand: InteractionHand::MainHand,
            position: BlockPos { x: 0, y, z: 14 },
            face: Direction::Up,
            cursor_x: 0.5,
            cursor_y: 1.0,
            cursor_z: 0.5,
            inside: false,
            world_border: false,
            sequence: VarInt(sequence),
        };
        send(&mut table, Serverbound::UseItemOn(open));
    }
    // The second slot of the hotbar, in the window of a table.
    send(&mut table, click(1, 38));
    send(&mut table, click(1, 1));
    until_window(&mut table, TABLE.0, |items, _| {
        items.len() == 46 && items[1] == stones(TABLE.3)
    });

    // The last one, so that the stop comes before the delay of 40 ticks of their stones is over.
    let mut thrower = play(&server, DROPPED.0);
    press(&mut thrower, PlayerActionKind::DropAllItems);
    let item = EntityType::from_name("minecraft:item").unwrap();
    loop {
        let body = expect(&mut thrower, ids::ADD_ENTITY);
        if let Ok(Clientbound::AddEntity(added)) = Clientbound::decode(&body)
            && added.kind.0 == item
        {
            break;
        }
    }
    // The server stops while the mouse and the grids hold the others.
    server.stop();
    drop((thrower, cursor, grid, table));

    let stored = stored_items(&server.dir);
    let mut counts: Vec<i32> = stored.iter().map(|&(_, count, _)| count).collect();
    counts.sort_unstable();
    assert_eq!(
        counts,
        holders.map(|holder| holder.3),
        "on the ground: {stored:?}"
    );
    let delay = stored.iter().find(|item| item.1 == DROPPED.3).unwrap().2;
    assert!(
        (1..=40).contains(&delay),
        "pickup delay of the dropped stones: {delay}"
    );
    let world = WorldDir::open(server.dir.join("world")).unwrap();
    for (name, uuid, ..) in holders {
        let saved = saved_stacks(&world, uuid);
        assert!(
            saved.is_empty(),
            "{name} has them in their file too: {saved:?}"
        );
    }
    drop(world);

    let mut server = restart(&mut server);
    for (name, _, _, count) in holders {
        let (_holder, slot) = enter_and_take(&server, name, &stones(count), name != TABLE.0);
        if name != TABLE.0 {
            assert_eq!(slot, 36, "{name}");
        }
    }
    server.stop();
    let stored = stored_items(&server.dir);
    assert!(
        stored.is_empty(),
        "picked up, yet still on the ground: {stored:?}"
    );
    let world = WorldDir::open(server.dir.join("world")).unwrap();
    for (name, uuid, _, count) in holders {
        let saved = saved_stacks(&world, uuid);
        let [Tag::Compound(held)] = &saved[..] else {
            panic!("{name}: {saved:?}");
        };
        assert_eq!(held.get("count"), Some(&Tag::Int(count)), "{name}");
    }
}

/// Confirms where the server placed `client`, which can then move.
fn accept_position(client: &mut Client) {
    let body = expect(client, ids::PLAYER_POSITION);
    let Ok(Clientbound::PlayerPosition(at)) = Clientbound::decode(&body) else {
        panic!("not a position");
    };
    let accept = AcceptTeleportation {
        teleport_id: at.teleport_id,
        position: at.position,
        y_rot: at.y_rot,
        x_rot: at.x_rot,
    };
    send(client, Serverbound::AcceptTeleportation(accept));
    send(client, Serverbound::PlayerLoaded(PlayerLoaded {}));
}

/// Mines the floor block at `x`: what it gives appears, then the block is seen gone.
fn mine(client: &mut Client, x: i32) {
    let position = BlockPos { x, y: -61, z: 0 };
    for action in [
        PlayerActionKind::StartDestroyBlock,
        PlayerActionKind::StopDestroyBlock,
    ] {
        let packet = PlayerAction {
            action,
            position,
            direction: 1,
            sequence: VarInt(1),
        };
        send(client, Serverbound::PlayerAction(packet));
    }
    expect(client, ids::ADD_ENTITY);
    assert_eq!(update_of(client, position), Block::AIR.default_state().id());
}

/// The state of the next `block_update` of `position`.
fn update_of(client: &mut Client, position: BlockPos) -> u16 {
    loop {
        let body = expect(client, ids::BLOCK_UPDATE);
        let Ok(Clientbound::BlockUpdate(update)) = Clientbound::decode(&body) else {
            panic!("not a block update");
        };
        if update.position == position {
            return update.state.0.try_into().unwrap();
        }
    }
}

fn use_on_top(client: &mut Client, position: BlockPos) {
    let packet = UseItemOn {
        hand: InteractionHand::MainHand,
        position,
        face: Direction::Up,
        cursor_x: 0.5,
        cursor_y: 1.0,
        cursor_z: 0.5,
        inside: false,
        world_border: false,
        sequence: VarInt(2),
    };
    send(client, Serverbound::UseItemOn(packet));
}

#[test]
fn what_is_mined_is_picked_up_placed_and_kept_through_a_restart() {
    let settings = "online-mode=false\nspawn-radius=0\n\
        generator-settings={\"layers\":[{\"block\":\"minecraft:stone\",\"height\":4}],\
        \"biome\":\"minecraft:plains\"}";
    let mut server = Server::start_with("mined-item", settings, &[], |dir| {
        let world = WorldDir::open(dir.join("world")).unwrap();
        let tool = vec![stack(0, "iron_pickaxe", 1)];
        world.save_player(NOTCH, player(0.5, tool)).unwrap();
    });
    let mut miner = enter(&server, "Notch");
    accept_position(&mut miner);
    expect(&mut miner, ids::CHUNK_BATCH_FINISHED);
    mine(&mut miner, 1);
    // Over the hole, then down to what lies in it.
    for y in [-60.0, -61.0] {
        let movement = MovePlayerPos {
            position: Vec3 { x: 1.5, y, z: 0.5 },
            flags: MovementFlags {
                on_ground: true,
                horizontal_collision: false,
            },
        };
        send(&mut miner, Serverbound::MovePlayerPos(movement));
        // One position per client tick.
        send(&mut miner, Serverbound::ClientTickEnd(ClientTickEnd {}));
    }
    let cobblestone = ItemStack::new(Item::from_name("minecraft:cobblestone").unwrap(), 1);
    loop {
        let body = expect(&mut miner, ids::CONTAINER_SET_SLOT);
        if let Ok(Clientbound::ContainerSetSlot(set)) = Clientbound::decode(&body)
            && set.item == cobblestone
        {
            assert_eq!(set.slot, 37);
            break;
        }
    }
    let held = |slot| Serverbound::SetCarriedItem(SetCarriedItem { slot });
    send(&mut miner, held(1));
    let placed = BlockPos { x: 2, y: -60, z: 0 };
    use_on_top(&mut miner, BlockPos { y: -61, ..placed });
    let state = Block::from_name("minecraft:cobblestone").unwrap();
    let state = state.default_state().id();
    assert_eq!(update_of(&mut miner, placed), state);
    // Another one, too far to be picked up.
    send(&mut miner, held(0));
    mine(&mut miner, 5);
    server.stop();
    drop(miner);

    let stored = stored_items(&server.dir);
    assert!(matches!(stored[..], [(_, 1, _)]), "{stored:?}");
    let world = WorldDir::open(server.dir.join("world")).unwrap();
    let saved = saved_stacks(&world, NOTCH);
    let [Tag::Compound(tool)] = &saved[..] else {
        panic!("{saved:?}");
    };
    let worn = compound([("minecraft:damage", Tag::Int(2))]);
    assert_eq!(tool.get("components"), Some(&Tag::Compound(worn)));
    drop(world);

    let server = restart(&mut server);
    let mut miner = enter(&server, "Notch");
    accept_position(&mut miner);
    // The stone left on the ground.
    expect(&mut miner, ids::ADD_ENTITY);
    // Holding the pickaxe, a use only asks for the block.
    use_on_top(&mut miner, placed);
    assert_eq!(update_of(&mut miner, placed), state);
}
