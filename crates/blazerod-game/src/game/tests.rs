use blazerod_data::Block;
use blazerod_protocol::common::serverbound::{ChatVisibility, MainHand, ParticleStatus};
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_protocol::play::item::Component;
use blazerod_world::flat::{FlatGenerator, FlatSettings, Layer};
use blazerod_world::save::GameType;
use blazerod_world::saved_chunk::SavedChunk;
use blazerod_world::ticks::SavedTick;

use super::*;
use crate::chunk_levels::BLOCK_TICKING_LEVEL;
use crate::player::JoinRules;

thread_local! {
    /// Where the next entry is to panic.
    static FAULT: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

/// Called by `Game::join`, in tests only.
pub(super) fn fault_point(at: &str) {
    if FAULT.get() == Some(at) {
        FAULT.set(None);
        panic!("fault at {at}");
    }
}

fn flat() -> FlatGenerator {
    let layers = vec![Layer {
        height: 4,
        block: Block::STONE,
    }];
    FlatSettings { layers, biome: 0 }.generator(-64, 384, 1)
}

/// Returns the requested chunks, as the loading threads would, then runs a tick.
pub(super) fn advance(game: &mut Game) {
    let generator = flat();
    let light = Arc::new(generator.light(true));
    for (pos, wanted) in game.take_chunk_requests() {
        if wanted {
            let chunk = LoadedChunk::new(generator.generate(pos), light.clone());
            game.chunk_loaded(pos, Ok(Arc::new(chunk)));
        }
    }
    game.tick();
}

/// A creature of vanilla which the server does not have yet: the first with a spawn egg and
/// no species.
pub(super) fn lacked_creature() -> &'static str {
    (0..)
        .map_while(blazerod_data::EntityType::from_id)
        .map(blazerod_data::EntityType::name)
        .find(|name| {
            blazerod_data::Item::from_name(&format!("{name}_spawn_egg")).is_some()
                && crate::mob::SPECIES
                    .iter()
                    .all(|one| one.kind.name() != *name)
        })
        .expect("a creature still to do")
}

pub(super) fn game() -> Game {
    game_with(|_| {})
}

/// [`game`] with rules changed. No creature comes by itself in it: see [`wild`].
pub(super) fn game_with(change: impl FnOnce(&mut Rules)) -> Game {
    let mut rules = Rules {
        hardcore: false,
        difficulty: Difficulty::Easy,
        difficulty_locked: false,
        online_mode: false,
        max_players: 20,
        view_distance: 2,
        simulation_distance: 10,
        entity_broadcast_range_percentage: 100,
        spawn: Spawn::default(),
        allow_flight: false,
        player_idle_timeout: 0,
        max_world_size: 29_999_984,
        max_chained_neighbor_updates: 1_000_000,
        spawn_protection: 16,
        game_mode: GameType::Survival,
        keep_inventory: false,
        server_data: None,
    };
    change(&mut rules);
    tame(Game::new(rules, 100))
}

/// No creature comes by itself, so that a test has those it makes and a new species changes
/// none of its draws; [`wild`] for one which wants them.
pub(super) fn tame(mut game: Game) -> Game {
    game.natural_strikes = false;
    let rules = &mut game.game_rules.values;
    (rules.spawn_mobs, rules.spawn_monsters) = (false, false);
    game
}

/// Natural spawning on, as in a new world.
pub(super) fn wild(game: &mut Game) {
    let rules = &mut game.game_rules.values;
    (rules.spawn_mobs, rules.spawn_monsters) = (true, true);
}

pub(super) fn client(model_customisation: u8) -> ClientInformation<'static> {
    ClientInformation {
        language: McString("en_us".into()),
        view_distance: 2,
        chat_visibility: ChatVisibility::Full,
        chat_colors: true,
        model_customisation,
        main_hand: MainHand::Right,
        text_filtering: false,
        allows_listing: true,
        particle_status: ParticleStatus::All,
    }
}

pub(super) fn join(game: &mut Game, uuid: u128) -> i32 {
    let rules = JoinRules {
        default_game_mode: GameType::Creative,
        forced_game_mode: None,
        dimensions: &[],
        spawn: &Spawn::default(),
        random_yaw: 0.0,
    };
    let player = Player::join(None, &rules, |_, _| [0.5, -60.0, 0.5]).unwrap();
    let arrival = Arrival {
        player: Box::new(player),
        uuid,
        name: format!("p{uuid}"),
        properties: Default::default(),
        client: client(0),
        latency: 7,
        transferred: false,
    };
    game.join(arrival).unwrap()
}

/// The packets waiting, chunks named apart.
fn names(out: &[Out]) -> Vec<String> {
    out.iter()
        .map(|out| match out {
            Out::Chunk(_) => "Chunk".to_owned(),
            Out::Packet(body) | Out::Signed(body, _) => {
                let packet = format!("{:?}", Packet::decode(body).unwrap());
                let end = packet.find(['(', ' ']).unwrap_or(packet.len());
                packet[..end].to_owned()
            }
        })
        .collect()
}

pub(crate) fn packets(game: &mut Game, id: i32) -> Vec<String> {
    names(&game.take_out(id))
}

/// A player in the world, loaded, its first teleport accepted.
fn ready(game: &mut Game) -> i32 {
    let id = join(game, 1);
    let accept = Input::AcceptTeleport {
        id: 1,
        position: [0.5, -60.0, 0.5],
        rotation: [0.0, 0.0],
    };
    game.input(id, accept).unwrap();
    game.input(id, Input::Loaded).unwrap();
    game.take_out(id);
    id
}

fn step(position: [f64; 3]) -> Input {
    Input::Move {
        position: Some(position),
        rotation: None,
        on_ground: true,
    }
}

fn position(game: &Game, id: i32) -> [f64; 3] {
    game.players[&id].player.position
}

/// The order of `placeNewPlayer`, then of the first tick.
#[test]
fn the_entry_is_in_vanilla_order() {
    let mut game = game();
    let id = join(&mut game, 1);
    assert_eq!(id, 1);
    let entry = [
        "Login",
        "ChangeDifficulty",
        "PlayerAbilities",
        "SetHeldSlot",
        "UpdateRecipes",
        "EntityEvent",
        "Commands",
        "RecipeBookSettings",
        "RecipeBookAdd",
        "PlayerPosition",
        "PlayerInfoUpdate",
        "PlayerInfoUpdate",
        "InitializeBorder",
        "SetTime",
        "SetDefaultSpawnPosition",
        "GameEvent",
        "TickingState",
        "TickingStep",
        "SetChunkCacheCenter",
        "PostEffects",
        "ContainerSetContent",
    ];
    assert_eq!(packets(&mut game, id), entry);
    advance(&mut game);
    let first = packets(&mut game, id);
    // What the first tick teaches (`ServerPlayer.tick`: the crafting table), as a trace of
    // vanilla has it after the content of the inventory; then their own tracking
    // (`sendChanges`, to themselves too), then their first `doTick`.
    assert_eq!(
        first[..7],
        [
            "RecipeBookAdd",
            "UpdateAdvancements",
            "SetEntityData",
            "UpdateAttributes",
            "SetHealth",
            "SetExperience",
            "ChunkBatchStart"
        ]
    );
    assert_eq!(first.last().unwrap(), "ChunkBatchFinished");
    // 9 chunks a tick until the client says more.
    assert_eq!(first.iter().filter(|name| *name == "Chunk").count(), 9);
    // One batch until it is acknowledged.
    advance(&mut game);
    assert!(packets(&mut game, id).is_empty());
    game.input(id, Input::ChunkBatch(64.0)).unwrap();
    advance(&mut game);
    let rest = packets(&mut game, id);
    // A view distance of 2: 49 chunks.
    assert_eq!(rest.iter().filter(|name| *name == "Chunk").count(), 40);
}

fn message(out: &Out) -> Vec<u8> {
    let Out::Packet(body) = out else {
        panic!("not a packet");
    };
    let Ok(Packet::SystemChat(chat)) = Packet::decode(body) else {
        panic!("not a system message");
    };
    assert!(!chat.overlay);
    chat.content.0.to_vec()
}

/// The network NBT of the component `broadcastSystemMessage` builds, written as JSON by
/// hand from `PlayerList.placeNewPlayer` and `Player.decorateDisplayNameComponent`.
fn announced(key: &str, uuid: u128) -> Vec<u8> {
    let name = format!("p{uuid}");
    let mut shown = Text::literal(name.clone());
    let style = shown.style_mut();
    style.click = Some(ClickEvent::SuggestCommand(format!("/tell {name} ")));
    style.hover = Some(HoverEvent::ShowEntity(Box::new(Entity {
        id: "minecraft:player".to_owned(),
        uuid,
        name: Some(Text::literal(name.clone())),
    })));
    style.insertion = Some(name.clone());
    let json = format!(
        concat!(
            r#"{{"translate":"{key}","with":[{{"text":"{name}","click_event":"#,
            r#"{{"command":"/tell {name} ","action":"suggest_command"}},"hover_event":"#,
            r#"{{"id":"minecraft:player","uuid":[0,0,0,{uuid}],"name":"{name}","#,
            r#""action":"show_entity"}},"insertion":"{name}"}}],"color":"yellow"}}"#
        ),
        key = key,
        name = name,
        uuid = uuid,
    );
    let text = Text::translatable(key.to_owned())
        .arg(shown)
        .color(Color::YELLOW);
    assert_eq!(text.to_json(), json);
    let mut nbt = Vec::new();
    blazerod_nbt::write_network(Some(&text.to_nbt()), &mut nbt).unwrap();
    nbt
}

#[test]
fn the_others_learn_who_comes_and_goes() {
    let mut game = game();
    let first = join(&mut game, 1);
    game.take_out(first);
    let second = join(&mut game, 2);
    assert_eq!(second, 2);
    let joined = game.take_out(first);
    assert_eq!(names(&joined), ["SystemChat", "PlayerInfoUpdate"]);
    assert_eq!(
        message(&joined[0]),
        announced("multiplayer.player.joined", 2)
    );
    // The newcomer does not read its own arrival.
    assert!(!packets(&mut game, second).contains(&"SystemChat".to_owned()));
    game.input(second, Input::ClientInformation(client(0x40)))
        .unwrap();
    assert_eq!(packets(&mut game, first), ["PlayerInfoUpdate"]);
    advance(&mut game);
    game.take_out(first);
    game.take_out(second);
    let loaded = game.chunks.len();
    let (uuid, _) = game.leave(second).unwrap();
    assert_eq!(uuid, 2);
    let left = game.take_out(first);
    assert_eq!(names(&left), ["SystemChat", "PlayerInfoRemove"]);
    assert_eq!(message(&left[0]), announced("multiplayer.player.left", 2));
    assert_eq!(game.len(), 1);
    game.leave(first).unwrap();
    advance(&mut game);
    assert!(loaded > 0 && game.chunks.is_empty());
}

/// A panic in the middle of an entry, then what `Players::place` does about it: nothing is
/// left to the others, the chunks are given back, and the player can come again.
#[test]
fn an_entry_cut_short_is_wholly_taken_back() {
    for at in ["placed", "announced", "shown"] {
        let mut game = game();
        let first = join(&mut game, 1);
        advance(&mut game);
        game.take_out(first);
        let held = game.chunk_centers();
        FAULT.set(Some(at));
        let entry = std::panic::AssertUnwindSafe(|| join(&mut game, 2));
        assert!(std::panic::catch_unwind(entry).is_err(), "{at}");
        let id = game.entity_id(2).expect(at);
        game.leave(id).unwrap();
        assert_eq!(game.len(), 1, "{at}");
        // Only its own ticket was given back.
        assert_eq!(game.chunk_centers(), held, "{at}");
        // Whatever the others were told of it is taken back.
        let told = packets(&mut game, first);
        assert_eq!(told.last().map(String::as_str), Some("PlayerInfoRemove"));
        let count = |name: &str| told.iter().filter(|told| *told == name).count();
        assert_eq!(
            count("AddEntity"),
            count("RemoveEntities"),
            "{at}: {told:?}"
        );
        assert_eq!(count("AddEntity"), usize::from(at == "shown"), "{at}");

        let again = join(&mut game, 2);
        let told = packets(&mut game, first);
        assert_eq!(told[..2], ["SystemChat", "PlayerInfoUpdate"], "{at}");
        game.leave(again).unwrap();
        game.leave(first).unwrap();
        advance(&mut game);
        assert!(game.chunk_centers().is_empty(), "{at}");
        assert!(game.chunks.is_empty(), "{at}");
    }
}

#[test]
fn the_time_is_sent_every_second_and_the_latency_every_30() {
    let mut game = game();
    let id = ready(&mut game);
    let mut seen = Vec::new();
    for tick in 1..=601 {
        advance(&mut game);
        for name in packets(&mut game, id) {
            if name == "SetTime" || name == "PlayerInfoUpdate" {
                seen.push((tick, name));
            }
        }
    }
    let times = seen.iter().filter(|(_, name)| name == "SetTime").count();
    assert_eq!(times, 30);
    assert_eq!(seen.last().unwrap(), &(601, "PlayerInfoUpdate".to_owned()));
    assert_eq!(game.time, 701);
}

#[test]
fn a_move_is_taken_within_the_bounds() {
    let mut game = game();
    let id = ready(&mut game);
    let near = [3.0e7 - 1.0, -2.0e7 + 1.0, 3.0e7 - 1.0];
    game.players.get_mut(&id).unwrap().place(near);
    let turn = Input::Move {
        position: Some([1e30, -1e30, f64::INFINITY]),
        rotation: Some([540.0, -190.0]),
        on_ground: true,
    };
    game.input(id, turn).unwrap();
    assert_eq!(position(&game, id), [3.0e7, -2.0e7, 3.0e7]);
    let player = &game.players[&id].player;
    assert_eq!(
        (player.yaw, player.pitch, player.on_ground),
        (-180.0, 90.0, true)
    );
}

#[test]
fn a_move_to_another_chunk_is_followed() {
    let mut game = game();
    let id = ready(&mut game);
    // Only what was sent is to be forgotten.
    advance(&mut game);
    game.take_out(id);
    let far = [200.0, -60.0, 0.5];
    game.players.get_mut(&id).unwrap().place(far);
    game.input(id, step(far)).unwrap();
    game.update_view(id);
    let sent = packets(&mut game, id);
    assert_eq!(sent[0], "SetChunkCacheCenter");
    assert!(sent.contains(&"ForgetLevelChunk".to_owned()));
}

#[test]
fn what_is_not_a_movement_is_refused() {
    let rotation = |rotation| Input::Move {
        position: None,
        rotation: Some(rotation),
        on_ground: false,
    };
    for invalid in [
        step([f64::NAN, 0.0, 0.0]),
        step([0.0, f64::NAN, 0.0]),
        step([0.0, 0.0, f64::NAN]),
        rotation([f32::INFINITY, 0.0]),
        rotation([0.0, f32::NAN]),
    ] {
        let mut game = game();
        let id = ready(&mut game);
        assert_eq!(game.input(id, invalid), Err(InvalidMovement));
    }
    // One position between two ticks of the client.
    let mut game = game();
    let id = ready(&mut game);
    game.input(id, step([1.0, -60.0, 1.0])).unwrap();
    game.input(id, Input::TickEnd).unwrap();
    game.input(id, step([1.0, -60.0, 1.0])).unwrap();
    assert_eq!(
        game.input(id, step([1.0, -60.0, 1.0])),
        Err(InvalidMovement)
    );
}

#[test]
fn a_position_is_not_taken_before_the_client_is_there() {
    let mut game = game();
    let id = join(&mut game, 1);
    game.take_out(id);
    let spawn = position(&game, id);
    let go = |game: &mut Game| {
        game.input(id, Input::TickEnd).unwrap();
        game.input(id, step([9.0, -60.0, 9.0])).unwrap();
    };
    // Not loaded.
    go(&mut game);
    assert_eq!(position(&game, id), spawn);
    for _ in 0..60 {
        advance(&mut game);
    }
    game.take_out(id);
    // Loaded by the timer, but the teleport is not accepted: sent again after a second.
    go(&mut game);
    assert_eq!(position(&game, id), spawn);
    assert_eq!(packets(&mut game, id), ["PlayerPosition"]);
    // The old one is not it any more.
    let accept = |id| Input::AcceptTeleport {
        id,
        position: [0.5, -60.0, 0.5],
        rotation: [0.0, 0.0],
    };
    game.input(id, accept(1)).unwrap();
    go(&mut game);
    assert_eq!(position(&game, id), spawn);
    game.input(id, accept(2)).unwrap();
    go(&mut game);
    assert_eq!(position(&game, id), [9.0, -60.0, 9.0]);
    // Accepted twice.
    assert_eq!(game.input(id, accept(2)), Err(InvalidMovement));
}

#[test]
fn flying_needs_the_ability() {
    let mut game = game();
    let id = ready(&mut game);
    game.input(id, Input::Flying(true)).unwrap();
    assert!(game.players[&id].player.abilities.flying);
    game.players.get_mut(&id).unwrap().player.abilities.may_fly = false;
    game.input(id, Input::Flying(true)).unwrap();
    assert!(!game.players[&id].player.abilities.flying);
}

/// Entry waits for the 49 chunks; a chunk that cannot be loaded is reported, then requested again
/// by the next connection. The ticket falls 20 ticks after the last reminder.
#[test]
fn an_entry_waits_for_its_chunks_and_learns_of_a_failed_one() {
    let mut game = game();
    let center = ChunkPos { x: 5, z: -3 };
    game.hold_spawn(center);
    let requests = game.take_chunk_requests();
    assert!(requests.iter().all(|&(_, wanted)| wanted));
    assert_eq!(requests.len(), 49);
    assert_eq!(game.chunk_centers(), [center]);
    // As long as the ticket's chunk is not there, it does not expire.
    for _ in 0..30 {
        game.tick();
    }
    assert!(game.take_chunk_requests().is_empty());
    let flat = flat();
    let light = Arc::new(flat.light(true));
    let chunk = |pos| {
        Ok(Arc::new(LoadedChunk::new(
            flat.generate(pos),
            light.clone(),
        )))
    };
    let (bad, good) = requests.split_first().unwrap();
    for &(pos, _) in good {
        game.chunk_loaded(pos, chunk(pos));
    }
    assert_eq!(game.spawn_ready(center), None);
    game.chunk_loaded(bad.0, Err("unreadable".into()));
    assert_eq!(game.spawn_ready(center), Some(Err("unreadable".into())));
    game.retry_spawn(center);
    assert_eq!(game.take_chunk_requests(), [*bad]);
    game.chunk_loaded(bad.0, chunk(bad.0));
    assert_eq!(game.spawn_ready(center), Some(Ok(())));
    for _ in 0..20 {
        game.tick();
    }
    assert!(game.take_chunk_requests().is_empty());
    game.hold_spawn(center);
    for _ in 0..21 {
        game.tick();
    }
    game.take_chunk_requests();
    assert!(game.chunks.is_empty() && game.chunk_centers().is_empty());
}

#[test]
fn the_border_announces_max_world_size() {
    let mut game = game();
    game.border.absolute_max = 1000;
    let id = join(&mut game, 1);
    let sizes: Vec<_> = (game.take_out(id).iter())
        .filter_map(|out| match out {
            Out::Packet(body) | Out::Signed(body, _) => match Packet::decode(body) {
                Ok(Packet::InitializeBorder(p)) => Some((p.absolute_max_size.0, p.new_size)),
                _ => None,
            },
            Out::Chunk(_) => None,
        })
        .collect();
    assert_eq!(sizes, [(1000, 59_999_968.0)]);
}

#[test]
fn a_block_tick_runs_once_due_and_only_where_blocks_tick() {
    let mut game = game_with(|rules| {
        rules.view_distance = 5;
        rules.simulation_distance = 2;
    });
    ready(&mut game);
    advance(&mut game);
    let near = ChunkPos { x: 0, z: 0 };
    let far = (0..)
        .map(|x| ChunkPos { x, z: 0 })
        .find(|&at| game.tickets.levels(at).simulation > BLOCK_TICKING_LEVEL)
        .unwrap();
    assert!(game.chunks.get(far).is_some());
    let there = [far.x * 16, -61, 0];
    for (pos, block) in [
        ([0, -61, 0], Block::STONE),
        // Not the block there: nothing is left of it.
        ([1, -61, 0], Block::CACTUS),
        (there, Block::STONE),
    ] {
        game.chunks.schedule_tick(pos, block, 2, 0);
    }
    let delays = |game: &Game, at| {
        let saved = game.chunks.ticks.saved(at);
        saved.iter().map(|tick| tick.delay).collect::<Vec<_>>()
    };
    game.tick();
    assert_eq!(delays(&game, near), [1, 1]);
    game.tick();
    game.tick();
    // Run: the one whose block is there is only kept for the file.
    assert_eq!(delays(&game, near), [-1]);
    assert_eq!(delays(&game, far), [-1]);
    let due = game.chunks.due_ticks(200, |_| true, |_| true);
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].1.pos, there);
}

/// The ticks a lake leaves on the air it has dug: they run once, and no file keeps them.
#[test]
fn the_ticks_of_air_in_a_file_are_dropped_once_run() {
    let mut game = game_with(|_| {});
    ready(&mut game);
    let generator = flat();
    let light = Arc::new(generator.light(true));
    let airs = [Block::AIR, Block::CAVE_AIR, Block::VOID_AIR];
    let near = ChunkPos { x: 0, z: 0 };
    for (pos, wanted) in game.take_chunk_requests() {
        if wanted {
            let mut saved = SavedChunk::new(generator.generate(pos), (*light).clone());
            if pos == near {
                let ticks = airs.iter().enumerate().map(|(x, &kind)| SavedTick {
                    kind,
                    pos: [x as i32, -55, 0],
                    delay: 0,
                    priority: 0,
                });
                saved.set_block_ticks(ticks.collect());
            }
            let chunk = LoadedChunk::stored(saved, light.clone());
            game.chunk_loaded(pos, Ok(Arc::new(chunk)));
        }
    }
    for (x, block) in airs.into_iter().enumerate() {
        let pos = [x as i32, -55, 0];
        game.chunks.change_block(pos, block.default_state(), 2);
    }
    assert_eq!(game.chunks.ticks.saved(near).len(), 3);
    for _ in 0..5 {
        advance(&mut game);
        game.tick();
    }
    assert_eq!(game.chunks.ticks.saved(near).len(), 0);
}

/// Vanilla counts the delay of a file from when the chunk gets the status of a block ticking one,
/// by its loading level, whether it is simulated or not.
#[test]
fn a_tick_of_a_file_waits_in_a_chunk_which_is_loaded_and_no_more() {
    let mut game = game_with(|rules| {
        rules.view_distance = 5;
        rules.simulation_distance = 2;
    });
    ready(&mut game);
    let generator = flat();
    let light = Arc::new(generator.light(true));
    let mut listed = Vec::new();
    for (pos, wanted) in game.take_chunk_requests() {
        if wanted {
            let tick = SavedTick {
                kind: Block::STONE,
                pos: [pos.x * 16, -61, pos.z * 16],
                delay: 100,
                priority: 0,
            };
            let mut saved = SavedChunk::new(generator.generate(pos), (*light).clone());
            saved.set_block_ticks(Arc::new([tick]));
            let chunk = LoadedChunk::stored(saved, light.clone());
            game.chunk_loaded(pos, Ok(Arc::new(chunk)));
            listed.push(pos);
        }
    }
    for _ in 0..30 {
        game.tick();
    }
    let delay = |at| game.chunks.ticks.saved(at)[0].delay;
    let level = |at| game.tickets.levels(at);
    let mut kinds = [0; 2];
    for &at in &listed {
        if level(at).loading > BLOCK_TICKING_LEVEL {
            assert_eq!(delay(at), 100, "{at:?}");
            kinds[0] += 1;
        } else if level(at).simulation > BLOCK_TICKING_LEVEL {
            assert_eq!(delay(at), 70, "{at:?}");
            kinds[1] += 1;
        }
    }
    assert!(kinds[0] > 0 && kinds[1] > 0, "{kinds:?}");
}

/// The name of a component of files which is not read yet, for the tests of what is refused:
/// one still missing by `Component::readable`, whichever that is.
pub(crate) fn unread_component() -> &'static str {
    use blazerod_data::DataComponentType as Kind;
    // The transient ones have no form in a file at all.
    let transient = [
        Kind::CREATIVE_SLOT_LOCK,
        Kind::ADDITIONAL_TRADE_COST,
        Kind::MAP_POST_PROCESSING,
    ];
    (0..)
        .map_while(Kind::from_id)
        .find(|&kind| !transient.contains(&kind) && !Component::readable(kind))
        .expect("every component is read: these tests need another way")
        .name()
}
