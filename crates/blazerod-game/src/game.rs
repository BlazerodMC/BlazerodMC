//! The players in the world (`PlayerList`, `ServerGamePacketListenerImpl`, `ChunkMap`), without
//! networking: each player has an output queue that the caller drains after the tick.
//!
//! Movements are validated in [`movement`], kicks are decided in `expel`.

use std::collections::{BTreeMap, VecDeque};
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Instant;

use blazerod_data::synced::WORLD_CLOCK;
use blazerod_protocol::common::clientbound::PostEffects;
use blazerod_protocol::common::serverbound::ClientInformation;
use blazerod_protocol::play::clientbound::{self as packets, ClockState, GameEventKind};
use blazerod_protocol::play::entity::{
    PlayerInfo, PlayerInfoRemove, PlayerInfoUpdate, player_info,
};
use blazerod_protocol::play::item::HashedStack;
use blazerod_protocol::play::serverbound::{
    ContainerInput, Direction, Input as PlayerKeys, PlayerActionKind, PlayerCommandAction,
    RecipeBookType,
};
use blazerod_protocol::play::{Clientbound, GlobalPos};
use blazerod_protocol::profile::Properties;
use blazerod_protocol::signed_chat::Signature;
use blazerod_protocol::{
    BlockPos, Encode, Error, Identifier, List, McString, RawNbt, Uuid, VarInt, VarLong,
};
use blazerod_text::{ClickEvent, Color, Entity, HoverEvent, Text};
use blazerod_world::ChunkPos;
use blazerod_world::light::ChangedSections;
use blazerod_world::save::{Difficulty, GameType, Spawn};

use crate::chunk_tickets::ChunkTickets;
use crate::collision::Collider;
use crate::entity_data::SHIFT;
use crate::inventory::{Creative, Originals, property_sets, recipes_sent};
use crate::loaded_chunks::{LoadedChunk, LoadedChunks, Loading};
use crate::player::Player;
use crate::player_chunks::PlayerChunks;
use crate::tracker::Tracker;

pub mod access;
mod advancement_screen;
mod command_storage;
mod scoreboard;
pub(crate) use scoreboard::{CRITERIA, SLOTS};
mod anchors;
mod armor_stands;
mod arrows;
pub(crate) mod beacons;
mod beds;
mod block_events;
mod blocks;
mod boats;
mod bolts;
mod bone_meal;
mod bookshelves;
pub(crate) mod border;
mod breaking;
mod breathing;
mod brushing;
#[cfg(test)]
mod bubble_tests;
mod buckets;
mod campfires;
mod carts;
mod cauldrons;
mod chat;
mod clock;
mod cloud;
#[cfg(test)]
mod column_tests;
mod combat;
mod commands;
mod composters;
#[cfg(test)]
mod cow_bench;
mod crafters;
pub(crate) mod crossbow;
mod damage;
mod daylight;
mod death;
mod dispensers;
mod drop;
mod droppers;
mod drops;
mod eating;
pub(crate) mod effects;
mod end_crystals;
mod end_frame;
mod entities;
#[cfg(test)]
mod entity_bench;
mod entity_files;
mod equipment;
mod equipping;
mod expel;
mod explosion;
mod fishing;
mod gliding;
#[cfg(test)]
mod item_float_tests;
mod lectern;
mod level;
mod lodestone;
pub use border::border_is_read;
pub use commands::forceload::chunk_tickets_are_read;
pub use level::{Opened, Opener};
mod sitters;
pub use explosion::Interaction;
mod experience;
mod falling;
mod fire;
mod floating;
mod flower_pots;
mod fluids;
mod frames;
mod freezing;
mod furnaces;
mod hazards;
mod hives;
mod hoppers;
mod hunger;
mod ignite;
mod item_harm;
mod items;
mod jukebox;
mod maps;
mod storms;
mod tilting;
mod tnt;
mod transform;
mod travel;
mod treasure;
pub(crate) use treasure::is_map;
#[cfg(test)]
mod broken_tests;
mod buttons;
pub(crate) mod mobs;
mod movement;
#[cfg(test)]
mod nether_frame_tests;
mod nether_growth;
#[cfg(test)]
mod nether_rules_tests;
mod night;
mod orbs;
#[cfg(test)]
mod piston_tests;
mod pistons;
mod place;
mod plates;
mod portal_entities;
mod portal_exit;
mod portal_records;
mod portals;
mod posture;
pub(crate) mod potions;
mod pots;
mod precipitation;
mod prediction;
mod random_ticks;
mod recipes;
mod riding;
mod rockets;
mod rules;
mod saplings;
mod shelves;
mod signs;
mod sleeping;
mod snacks;
mod soul_speed;
mod sound_blocks;
mod spawn_eggs;
mod spawners;
mod spawning;
mod statistics;
mod thrown;
mod traversal;
mod trials;
mod vaults;

mod fireballs;
mod visibility;
pub(crate) mod wear;
mod weather;
mod wind;
mod window;
mod wither;

pub use chat::{ChatKey, SignedChat};
pub use commands::{
    Answer, CommandRules, ConsoleOutput, LocateJob, SaveAsked, Wanted, signable_argument,
};
pub(crate) use damage::after_armor;
pub(crate) use entities::Tracked;
pub use entity_files::EntityJob;
use expel::Watch;
pub use expel::is_action;
pub(crate) use movement::{CLIMBABLE, DOORS, FENCES, WALLS_AND_GATES, tagged as block_tagged};
use movement::{Terrain, Travel, creative_price};
pub use portal_records::PortalSearch;
use prediction::Predictions;
use visibility::Body;

pub const OVERWORLD: &str = "minecraft:overworld";
/// `LevelStem`, in registry order: what `login` announces, and the dimensions of a vanilla world.
/// Only the Overworld has chunks for now.
pub const LEVELS: [&str; 3] = [OVERWORLD, "minecraft:the_nether", "minecraft:the_end"];
/// `ServerGamePacketListenerImpl.restartClientLoadTimerAfterRespawn`.
const CLIENT_LOAD_TIMEOUT: u32 = 60;
/// `PlayerList.SEND_PLAYER_INFO_INTERVAL`.
const LATENCY_INTERVAL: u32 = 600;
/// `EntityEvent` for permission level 0; the four levels above follow it.
const PERMISSION_EVENT: i8 = 24;
/// `PlayerModelPart.HAT`.
const HAT: u8 = 1 << 6;
/// The radius of the `player_spawn` ticket of `PrepareSpawnTask`.
const SPAWN_RADIUS: u8 = 3;

/// What the server and the world impose on all players.
#[derive(Debug)]
pub struct Rules {
    pub hardcore: bool,
    pub difficulty: Difficulty,
    pub difficulty_locked: bool,
    pub online_mode: bool,
    pub max_players: i32,
    /// `view-distance` and `simulation-distance`, as written in `server.properties`.
    pub view_distance: i32,
    pub simulation_distance: i32,
    pub entity_broadcast_range_percentage: i32,
    pub spawn: Spawn,
    pub allow_flight: bool,
    /// In minutes, 0 or less for no limit.
    pub player_idle_timeout: i32,
    /// `max-world-size`, the radius that the border does not exceed.
    pub max_world_size: i32,
    /// `max-chained-neighbor-updates`, negative for no limit.
    pub max_chained_neighbor_updates: i32,
    /// `spawn-protection`, the radius around the spawn that only operators build in.
    pub spawn_protection: i32,
    /// The game mode of the world, which the search of a spawn position follows.
    pub game_mode: GameType,
    /// The `keep_inventory` game rule. Its stored value is not read yet (#217).
    pub keep_inventory: bool,
    /// The body of `server_data`, absent until the status is built.
    pub server_data: Option<Arc<[u8]>>,
}

/// A configured player who is joining.
#[derive(Debug)]
pub struct Arrival {
    pub player: Box<Player>,
    pub uuid: u128,
    pub name: String,
    /// The properties of the verified profile (`textures`), empty in offline mode.
    pub properties: Properties<'static>,
    pub client: ClientInformation<'static>,
    /// In milliseconds.
    pub latency: i32,
    pub transferred: bool,
}

/// What the client said it saw and has when it clicked. The default is of no menu sent: the
/// whole content answers it.
#[derive(Debug, Default, PartialEq)]
pub struct Seen {
    pub state_id: i32,
    pub changed: Vec<(i16, HashedStack)>,
    pub carried: HashedStack,
}

/// What a player does, taken from a packet.
#[derive(Debug)]
pub enum Input {
    Move {
        position: Option<[f64; 3]>,
        /// Yaw and pitch.
        rotation: Option<[f32; 2]>,
        on_ground: bool,
    },
    /// The one who steers has moved their vehicle: yaw and pitch.
    MoveVehicle {
        position: [f64; 3],
        rotation: [f32; 2],
        on_ground: bool,
    },
    /// Which of the two oars of their boat they pull.
    Paddle([bool; 2]),
    AcceptTeleport {
        id: i32,
        position: [f64; 3],
        rotation: [f32; 2],
    },
    Flying(bool),
    /// The sneak key of `player_input`.
    Sneak(bool),
    /// `player_input`: every key held.
    Keys(PlayerKeys),
    Command(PlayerCommandAction),
    /// Arm swing at empty air.
    Punch,
    /// `attack`: the number of the entity hit, as the client writes it.
    Attack(i32),
    /// `interact`: what is used on an entity.
    Interact {
        target: i32,
        offhand: bool,
        /// Where on it, from its feet.
        location: [f64; 3],
    },
    /// The selected hotbar slot, as the client writes it.
    HeldSlot(i16),
    /// `player_action`.
    Action {
        action: PlayerActionKind,
        position: BlockPos,
        /// The face, as the client writes it.
        face: u8,
        sequence: i32,
    },
    /// `container_click`.
    Click {
        container: i32,
        slot: i16,
        button: i8,
        input: ContainerInput,
        seen: Box<Seen>,
    },
    /// A click on a recipe of the book of the window `container`.
    PlaceRecipe {
        container: i32,
        display: i32,
        most: bool,
    },
    /// `container_button_click`: a button of the window `container`.
    /// `ServerboundSelectTradePacket`.
    SelectTrade(i32),
    ContainerButton {
        container: i32,
        button: i32,
    },
    /// `container_slot_state_changed`: a slot of a crafter turned on or off.
    SlotState {
        container: i32,
        slot: i32,
        enabled: bool,
    },
    /// `recipe_book_seen_recipe`: the display of a new recipe which has been looked at.
    RecipeSeen(i32),
    /// `recipe_book_change_settings`: a book opened, closed or filtered.
    BookSettings {
        book: RecipeBookType,
        open: bool,
        filtering: bool,
    },
    /// `rename_item`: the name typed at an anvil.
    RenameItem(String),
    /// The powers chosen at a beacon, as `minecraft:mob_effect` ids.
    SetBeacon(Option<i32>, Option<i32>),
    /// `sign_update`: the four lines typed in the editor of a sign, for one side.
    SignUpdate {
        position: BlockPos,
        lines: Box<[String; 4]>,
        front: bool,
    },
    /// `container_close`.
    CloseContainer,
    /// `set_creative_mode_slot`: the slot, negative to drop, and the stack as read.
    CreativeSlot(i16, Creative),
    UseItemOn {
        position: BlockPos,
        face: Direction,
        /// The targeted point, relative to the corner of the block.
        cursor: [f32; 3],
        sequence: i32,
        offhand: bool,
    },
    UseItem {
        offhand: bool,
        sequence: i32,
        /// Where the client looks, yaw then pitch.
        rotation: [f32; 2],
    },
    ChunkBatch(f32),
    ClientInformation(ClientInformation<'static>),
    Loaded,
    /// The client of a dead player asks to respawn.
    ClientCommand(i32),
    TickEnd,
    Latency(i32),
    /// `chat_command` and `chat_command_signed`, without their slash.
    ChatCommand(String),
    /// `chat_command_signed` of a player without a chat session.
    SignedCommand(String),
    /// `chat_command_signed` whose signature the connection has verified.
    VerifiedCommand(String, Box<SignedChat>),
    /// `chat` of a player without a chat session, once its "last seen" update is checked.
    Chat(String),
    /// `chat` whose signature the connection has verified.
    VerifiedChat(String, Box<SignedChat>),
    /// A chat message or a signed command the chain refused, with the translation key of
    /// the reason.
    RefusedChat(&'static str),
    RefusedCommand(&'static str),
    /// `command_suggestion`.
    Suggest {
        id: i32,
        command: String,
    },
    /// A packet that nothing else reads yet: see [`is_action`].
    Unread(&'static str),
    /// A new chat session, whose profile key is verified.
    ChatSession(Box<chat::ChatKey>),
}

/// What a player must receive.
#[derive(Debug, Clone)]
pub enum Out {
    /// The body of a packet, ID included.
    Packet(Arc<[u8]>),
    /// The body of a signed message, which the client may then acknowledge.
    Signed(Arc<[u8]>, Box<Signature>),
    /// A chunk, to be encoded outside the tick.
    Chunk(Arc<LoadedChunk>),
}

/// `multiplayer.disconnect.invalid_player_movement`, for a packet that cannot come from an honest
/// client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidMovement;

#[derive(Debug)]
struct Playing {
    /// Their way through a portal.
    portal: portals::InPortal,
    /// The advancements which the client's screen has (`PlayerAdvancements.visible`).
    advancements_shown: Vec<bool>,
    /// Those whose progress has changed since the screen was last told (`progressChanged`).
    advancements_changed: Vec<usize>,
    uuid: u128,
    name: String,
    properties: Properties<'static>,
    player: Box<Player>,
    chunks: PlayerChunks,
    /// The chunk where its tickets are placed.
    ticket: ChunkPos,
    client: ClientInformation<'static>,
    latency: i32,
    travel: Travel,
    /// The items last seen in the inventory, for what they unlock. None before the first look.
    looked: Option<Box<[u16; recipes::CARRIED]>>,
    /// Ticks before considering the client loaded without its `player_loaded`.
    loading: u32,
    ticks: u32,
    /// `receivedPositionThisTick`: one position per client tick.
    moved_this_tick: bool,
    /// What they sit in ([`Playing::riding`]).
    vehicle: Option<i32>,
    /// The keys held (`lastClientInput`).
    keys: PlayerKeys,
    /// `lastKnownClientMovement`: how far the latest accepted movement went, nothing after a tick
    /// without one.
    known_movement: [f64; 3],
    soul: soul_speed::Soul,
    using: Option<eating::Using>,
    /// The hand of a use which takes no time, for [`Game::eat_at_once`].
    eats_at_once: Option<bool>,
    /// The sound of a spear just raised, for [`Game::eat_at_once`] to play.
    raised: Option<blazerod_data::SoundEvent>,
    /// Who the charge of a spear has met, and after how many ticks of it.
    stabbed: std::collections::HashMap<i32, i32>,
    /// The hand and the ticks drawn of a bow just let go, for [`Game::loose_arrow`].
    looses: Option<(bool, i32)>,
    /// What the scoreboard last counted of the player.
    counted: scoreboard::Counted,
    /// In water or in the rain at the last tick, which Riptide asks for.
    drenched: bool,
    /// The spin attack of Riptide under way.
    spin: Option<arrows::Spin>,
    /// The ticks spent gliding, and what a wall did during this one.
    glide_ticks: i32,
    crashed: Option<f32>,
    /// The hand of a loaded crossbow just used, for [`Game::shoot_crossbow`].
    shoots: Option<bool>,
    /// The hand of a snowball or an egg just thrown, for [`Game::throw_item`].
    throws: Option<bool>,
    /// The hand of an empty map just used, for [`Game::use_empty_map`].
    unfolds: Option<bool>,
    cooldowns: eating::Cooldowns,
    /// What the last input dropped, to be put in the world.
    tosses: Vec<drop::Toss>,
    /// The sounds of what was put on, to play once the input is applied.
    equip_sounds: Vec<i32>,
    /// The health, food and empty saturation of the latest `set_health`.
    vitals: Option<(f32, i32, bool)>,
    /// The progress, level and total of the latest `set_experience` of a tick.
    experience_sent: Option<(f32, i32, i32)>,
    /// Ticks before another orb can be taken.
    take_xp_delay: u8,
    /// The tick of the latest sound of a level gained.
    level_up_at: u32,
    damage: damage::Damage,
    charge: combat::Charge,
    death: death::Death,
    /// `commandSpamThrottler`.
    command_spam: u32,
    /// `chatSpamThrottler`.
    chat_spam: u32,
    /// `dropSpamThrottler`.
    drop_spam: u32,
    /// `nextChatIndex`: the player messages sent to this client.
    chat_index: i32,
    chat_session: Option<Box<ChatKey>>,
    /// The latest `command_suggestion`, answered once a tick.
    suggestion: Option<(i32, String)>,
    /// What others see of the player.
    body: Body,
    watch: Watch,
    predictions: Predictions,
    originals: Originals,
    window: window::Window,
    mining: breaking::Mining,
    out: Vec<Out>,
}

/// The players, in join order, and the chunks requested for them.
#[derive(Debug)]
pub struct Game {
    loot: drops::Loot,
    /// The advancements which this game has, with their places on the screen.
    advancement_tree: Arc<Vec<crate::advancements::tree::Node>>,
    maps: maps::Maps,
    hunts: treasure::Hunts,
    random_ticks: random_ticks::RandomTicks,
    trees: saplings::Trees,
    fire_spread_radius: i32,
    /// The game rule `natural_health_regeneration`.
    natural_regeneration: bool,
    damage_rules: hazards::DamageRules,
    /// The game rule `player_movement_check`.
    movement_check: bool,
    /// The sea level of an overworld of noise terrain; `None` in a flat world.
    noise_sea_level: Option<i32>,
    commands: CommandRules,
    locating: commands::Locating,
    portal_searches: portal_records::PortalSearches,
    /// A player ran `/stop`.
    stop_requested: bool,
    pub rules: Rules,
    chunks: LoadedChunks,
    tickets: ChunkTickets,
    /// The rank in [`LEVELS`] of the dimension whose things are in the fields of the game, and
    /// the others which are open (see [`level`]).
    dimension: usize,
    others: Vec<level::Level>,
    /// The dimensions the server can open once one is needed.
    openable: Vec<level::Openable>,
    /// The changes of dimension asked for and not made yet.
    travels: Vec<travel::Travel>,
    /// Those of the dimension.
    players: BTreeMap<i32, Playing>,
    /// Whether storms strike of their own: a test which does not ask for it has no bolt it
    /// did not make.
    natural_strikes: bool,
    spawning: spawning::Spawning,
    /// Their IDs in the order of `PlayerList.players` and of the players of the level: by
    /// joining, a respawn moving to the end.
    listed: Vec<i32>,
    tracker: Tracker,
    collider: Collider,
    entities: entities::Entities,
    block_events: block_events::BlockEvents,
    /// What each beacon has measured.
    beacons: std::collections::HashMap<[i32; 3], beacons::Beacon>,
    /// See [`Terrain::load`].
    load: u64,
    /// Those waiting for a large movement, oldest to newest, and the one among them that goes
    /// through on this tick.
    queue: VecDeque<i32>,
    turn: Option<i32>,
    /// `gameTime`.
    time: i64,
    clocks: clock::Clocks,
    border: border::WorldBorder,
    scoreboard: scoreboard::Scoreboard,
    command_storage: command_storage::CommandStorage,
    night: night::Night,
    weather: weather::Weather,
    game_rules: rules::Rules,
    tick_count: u32,
    latency_ticks: u32,
    last_entity_id: i32,
    expelled: Vec<(i32, &'static str)>,
    /// Who a command puts out, with what they are told.
    dismissed: Vec<(i32, Text)>,
    /// `save-all`, to be done by the server; `true` to wait for the disk.
    saves_asked: Vec<SaveAsked>,
    /// `save-off` was run, and `save-on` not since.
    saving_off: bool,
    /// What `defaultgamemode` set, for the server.
    default_mode_set: Option<GameType>,
    /// `setworldspawn` has moved the world spawn since the server last asked.
    world_spawn_moved: bool,
    /// The lists of players, which the server holds.
    access: Option<Box<dyn access::Access>>,
}

/// The body of a packet, shared among its recipients.
pub(crate) fn encoded(packet: &Clientbound) -> Result<Out, Error> {
    let mut body = Vec::new();
    packet.encode(&mut body)?;
    Ok(Out::Packet(body.into()))
}

/// The name as `Player.getDisplayName` decorates it.
fn decorated_name(playing: &Playing) -> Text {
    let name = &playing.name;
    let mut shown = Text::literal(name.clone());
    let style = shown.style_mut();
    style.click = Some(ClickEvent::SuggestCommand(format!("/tell {name} ")));
    style.hover = Some(HoverEvent::ShowEntity(Box::new(Entity {
        id: "minecraft:player".to_owned(),
        uuid: playing.uuid,
        name: Some(Text::literal(name.clone())),
    })));
    style.insertion = Some(name.clone());
    shown
}

fn system_chat(message: &Text) -> Result<Out, Error> {
    system_message(message, false)
}

/// A message shown above the action bar.
fn system_overlay(message: &Text) -> Result<Out, Error> {
    system_message(message, true)
}

fn system_message(message: &Text, overlay: bool) -> Result<Out, Error> {
    let mut nbt = Vec::new();
    blazerod_nbt::write_network(Some(&message.to_nbt()), &mut nbt)
        .map_err(|_| Error::UnexpectedEnd)?;
    encoded(&Clientbound::SystemChat(packets::SystemChat {
        content: RawNbt(&nbt),
        overlay,
    }))
}

/// The join or leave message, in yellow.
fn announcement(key: &'static str, playing: &Playing) -> Result<Out, Error> {
    let message = Text::translatable(key).arg(decorated_name(playing));
    system_chat(&message.color(Color::YELLOW))
}

impl Playing {
    /// `hasClientLoaded`.
    fn client_loaded(&self) -> bool {
        self.loading == 0 && !self.death.waiting
    }

    /// For the packets the server builds on its own, within the protocol limits.
    fn send(&mut self, packet: &Clientbound) {
        if let Ok(out) = encoded(packet) {
            self.out.push(out);
        }
    }

    fn chunk_pos(&self) -> ChunkPos {
        chunk_of(self.player.position)
    }

    /// `ClientboundPlayerAbilitiesPacket` (`onUpdateAbilities`).
    fn send_abilities(&mut self) {
        let abilities = &self.player.abilities;
        let flags = packets::Abilities {
            invulnerable: abilities.invulnerable,
            flying: abilities.flying,
            can_fly: abilities.may_fly,
            instabuild: abilities.instabuild,
        };
        let (flying_speed, walking_speed) = (abilities.flying_speed, abilities.walking_speed);
        self.send(&Clientbound::PlayerAbilities(packets::PlayerAbilities {
            flags,
            flying_speed,
            walking_speed,
        }));
    }

    /// The player list entry (`createPlayerInitializing`).
    fn info(&self) -> PlayerInfo<'_> {
        let mut info = PlayerInfo::new(Uuid(self.uuid));
        info.name = McString(self.name.as_str().into());
        info.properties = self.properties.clone();
        info.game_mode = self.player.spawn_info(0, None).game_type;
        info.listed = true;
        info.latency = self.latency;
        info.show_hat = self.client.model_customisation & HAT != 0;
        info.chat_session = self.chat_session.as_deref().and_then(ChatKey::shown);
        info
    }

    fn input(&mut self, input: Input, terrain: Terrain) -> Result<(), InvalidMovement> {
        self.watch.heard = true;
        // The connection is to be cut: nothing acts anymore.
        if self.predictions.broken {
            return Ok(());
        }
        match input {
            Input::Move {
                position,
                rotation,
                on_ground,
            } => self.move_packet(terrain, position, rotation, on_ground)?,
            Input::AcceptTeleport {
                id,
                position,
                rotation,
            } => self.accept_teleport(terrain, id, position, rotation)?,
            Input::Flying(flying) => {
                self.player.abilities.flying = flying && self.player.abilities.may_fly;
            }
            Input::Keys(keys) => {
                // Held whether or not the client is loaded (`setLastClientInput`).
                self.keys = keys;
                if self.client_loaded() {
                    self.body.data.set_flag(SHIFT, keys.shift);
                    self.acted();
                }
            }
            Input::Sneak(shift) => {
                if self.client_loaded() {
                    self.body.data.set_flag(SHIFT, shift);
                    self.acted();
                }
            }
            Input::Command(command) => {
                if self.client_loaded() {
                    if command == PlayerCommandAction::StartFallFlying {
                        self.start_gliding();
                    } else {
                        self.body.command(command);
                    }
                    self.acted();
                }
            }
            Input::Punch => {
                self.charge.reset();
                self.swing_weapon();
                self.acted();
            }
            // `handleSetCarriedItem`, which does not wait for the client to be loaded: only a
            // hotbar slot counts as an action.
            Input::HeldSlot(slot) => match u8::try_from(slot).ok().filter(|&slot| slot < 9) {
                Some(slot) => {
                    self.change_slot(slot);
                    self.player.selected_slot = slot;
                    self.acted();
                }
                None => log::warn!("{} tried to set an invalid carried item", self.name),
            },
            Input::Action {
                action,
                position,
                face,
                sequence,
            } => {
                if self.client_loaded() {
                    self.player_action(action, position, face, sequence);
                }
            }
            Input::Click {
                container,
                slot,
                button,
                input,
                seen,
            } => {
                let built = self.built();
                self.container_click(terrain.chunks, container, slot, button, input, *seen);
                self.charge_builds(built, terrain.load);
            }
            Input::PlaceRecipe {
                container,
                display,
                most,
            } => {
                let built = self.built();
                self.place_recipe(terrain.chunks, container, display, most);
                self.charge_builds(built, terrain.load);
            }
            Input::ContainerButton { container, button } => {
                let built = self.built();
                self.container_button(terrain.chunks, container, button);
                self.charge_builds(built, terrain.load);
            }
            Input::SelectTrade(item) => {
                self.select_trade(item);
            }
            Input::RenameItem(name) => {
                let built = self.built();
                self.rename_item(terrain.chunks, &name);
                self.charge_builds(built, terrain.load);
            }
            Input::CloseContainer => self.close_container(),
            Input::RecipeSeen(display) => self.recipe_seen(display),
            Input::BookSettings {
                book,
                open,
                filtering,
            } => self.book_settings(book, open, filtering),
            Input::CreativeSlot(slot, stack) => {
                let price = creative_price(&stack);
                self.travel.spent += price;
                *terrain.load += price;
                let built = self.built();
                self.creative_slot(slot, stack);
                self.charge_builds(built, terrain.load);
            }
            Input::UseItemOn {
                position,
                face,
                cursor,
                sequence,
                offhand,
            } => {
                if self.client_loaded() {
                    let click = place::Click {
                        pos: position,
                        face,
                        cursor,
                        offhand,
                    };
                    self.use_item_on(terrain.chunks, click, sequence);
                }
            }
            Input::UseItem {
                sequence,
                offhand,
                rotation,
            } => {
                if self.client_loaded() {
                    self.use_item(sequence, offhand, rotation);
                }
            }
            // Run by `Game::input`.
            Input::ChatCommand(_) | Input::SignedCommand(_) | Input::Chat(_) => {}
            // Handled by the game.
            Input::Attack(_) | Input::SignUpdate { .. } | Input::Interact { .. } => {}
            Input::MoveVehicle { .. } | Input::Paddle(_) => {}
            // The last is handled before, where the game is at hand.
            Input::SlotState { .. } | Input::SetBeacon(..) => {}
            Input::VerifiedCommand(..) | Input::VerifiedChat(..) => {}
            Input::RefusedChat(_) | Input::RefusedCommand(_) | Input::ChatSession(_) => {}
            Input::Suggest { id, command } => self.suggestion = Some((id, command)),
            Input::Unread(name) => self.unread(name),
            Input::ChunkBatch(rate) => self.chunks.batch_received(rate),
            Input::ClientInformation(client) => {
                self.body.options(&client);
                self.client = client;
            }
            Input::Loaded => self.loading = 0,
            // `PERFORM_RESPAWN`, ignored from a living player.
            Input::ClientCommand(action) => {
                self.acted();
                self.death.requested |= action == 0 && self.player.health <= 0.0;
                // `REQUEST_STATS`.
                if action == 1 {
                    self.send_statistics();
                }
            }
            Input::TickEnd => {
                if !std::mem::take(&mut self.moved_this_tick) {
                    self.known_movement = [0.0; 3];
                }
                self.originals.end_tick();
            }
            Input::Latency(latency) => self.latency = latency,
        }
        Ok(())
    }
}

/// `ChunkPyramid.MAX_CHUNK_COORDINATE_VALUE`: no chunk is asked further out.
const MAX_CHUNK: i32 = 2_097_061;

/// The chunk of a position: `BlockPos.containing`, then `>> 4`, kept within [`MAX_CHUNK`]: the
/// position of a player file may be anything.
#[must_use]
pub fn chunk_of([x, _, z]: [f64; 3]) -> ChunkPos {
    let chunk = |c: f64| ((c.floor() as i32) >> 4).clamp(-MAX_CHUNK, MAX_CHUNK);
    ChunkPos {
        x: chunk(x),
        z: chunk(z),
    }
}

/// The chunks of the `player_spawn` ticket placed at `center`.
fn around_spawn(center: ChunkPos) -> impl Iterator<Item = ChunkPos> {
    let radius = i32::from(SPAWN_RADIUS);
    (-radius..=radius).flat_map(move |dx| {
        (-radius..=radius).map(move |dz| ChunkPos {
            x: center.x.wrapping_add(dx),
            z: center.z.wrapping_add(dz),
        })
    })
}

/// `Mth.wrapDegrees`.
pub(crate) fn wrap_degrees(angle: f32) -> f32 {
    let angle = angle % 360.0;
    if angle >= 180.0 {
        angle - 360.0
    } else if angle < -180.0 {
        angle + 360.0
    } else {
        angle
    }
}

/// `ChunkMap.move` and `updateChunkTracking`: the tickets, then the center and the forgets. `limit`
/// is the server view distance.
fn track(playing: &mut Playing, limit: i32, tickets: &mut ChunkTickets) {
    // A removed body follows nothing until the respawn.
    if playing.death.buried {
        return;
    }
    let at = playing.chunk_pos();
    tickets.move_player(std::mem::replace(&mut playing.ticket, at), at);
    let change = playing
        .chunks
        .track(at, playing.client.view_distance.into(), limit, true);
    if let Some(center) = change.center {
        playing.send(&Clientbound::SetChunkCacheCenter(
            packets::SetChunkCacheCenter {
                x: VarInt(center.x),
                z: VarInt(center.z),
            },
        ));
    }
    for pos in change.forget {
        playing.send(&Clientbound::ForgetLevelChunk(packets::ForgetLevelChunk {
            x: pos.x,
            z: pos.z,
        }));
    }
}

impl Game {
    #[must_use]
    pub fn new(rules: Rules, time: i64) -> Self {
        saplings::load_trees();
        transform::load();
        let tickets = ChunkTickets::new(rules.view_distance, rules.simulation_distance);
        let mut chunks = LoadedChunks::default();
        chunks.max_chained = Some(rules.max_chained_neighbor_updates);
        chunks.set_tick_time(time);
        let max_world_size = rules.max_world_size;
        Self {
            loot: drops::Loot::default(),
            advancement_tree: crate::advancements::tree::VANILLA.clone(),
            maps: maps::Maps::default(),
            hunts: treasure::Hunts::default(),
            random_ticks: random_ticks::RandomTicks::new(0),
            trees: saplings::Trees::default(),
            fire_spread_radius: fire::SPREAD_RADIUS,
            natural_regeneration: true,
            damage_rules: Default::default(),
            movement_check: true,
            noise_sea_level: None,
            rules,
            chunks,
            tickets,
            dimension: 0,
            others: Vec::new(),
            openable: Vec::new(),
            travels: Vec::new(),
            players: BTreeMap::new(),
            natural_strikes: true,
            spawning: spawning::Spawning::default(),
            listed: Vec::new(),
            commands: CommandRules::default(),
            locating: commands::Locating::default(),
            portal_searches: Default::default(),
            stop_requested: false,
            tracker: Tracker::default(),
            collider: Collider::default(),
            entities: entities::Entities::default(),
            block_events: Default::default(),
            beacons: Default::default(),
            load: 0,
            queue: VecDeque::new(),
            turn: None,
            time,
            clocks: clock::Clocks::new(time),
            border: border::WorldBorder::new(max_world_size),
            scoreboard: scoreboard::Scoreboard::default(),
            command_storage: command_storage::CommandStorage::default(),
            night: night::Night::default(),
            weather: weather::Weather::default(),
            game_rules: rules::Rules::default(),
            tick_count: 0,
            latency_ticks: 0,
            last_entity_id: 0,
            expelled: Vec::new(),
            access: None,
            dismissed: Vec::new(),
            saves_asked: Vec::new(),
            saving_off: false,
            default_mode_set: None,
            world_spawn_moved: false,
        }
    }

    /// The chunks to load or abandon since the last call, according to the tickets.
    pub fn take_chunk_requests(&mut self) -> Vec<(ChunkPos, bool)> {
        self.chunks.follow(&self.tickets.update());
        let requests = self.chunks.take_requests();
        self.follow_entities(&requests);
        self.forget_hunts(&requests);
        requests
    }

    /// The released chunks that are not as generated ([`LoadedChunks::take_unloaded`]), with the
    /// world time to record in those to write.
    pub fn take_released_chunks(&mut self) -> (Vec<Arc<LoadedChunk>>, i64) {
        (self.chunks.take_unloaded(), self.time)
    }

    /// `ChunkMap.saveChunksEagerly`: the changed chunks to write during play, at most `max`, with
    /// the world time. They stay loaded.
    pub fn take_due_chunks(&mut self, now: Instant, max: usize) -> (Vec<Arc<LoadedChunk>>, i64) {
        (self.chunks.take_due(now, max), self.time)
    }

    /// The same, all of them, for a full save.
    pub fn take_changed_chunks(&mut self, now: Instant) -> (Vec<Arc<LoadedChunk>>, i64) {
        (self.chunks.take_changed(now), self.time)
    }

    /// [`Self::take_changed_chunks`] at the stop, before the light which is on its way: also the
    /// files which would keep saying that a light which is behind is right.
    pub fn take_chunks_before_light(&mut self, now: Instant) -> (Vec<Arc<LoadedChunk>>, i64) {
        self.chunks.change_lit_behind();
        self.take_changed_chunks(now)
    }

    /// The world time (`Time` in `level.dat`).
    #[must_use]
    pub fn time(&self) -> i64 {
        self.time
    }

    /// A copy of each player in the world (`PlayerList.saveAll`), with their UUID and name, to
    /// write it outside the tick ([`Player::save`]).
    pub fn save_players(&mut self) -> impl Iterator<Item = (u128, String, Box<Player>)> {
        let mut copies = Vec::new();
        self.each_level(|game| copies.extend(game.players_here()));
        copies.into_iter()
    }

    /// [`Self::save_players`] for those of the dimension in the fields.
    fn players_here(&mut self) -> Vec<(u128, String, Box<Player>)> {
        let ashore: BTreeMap<i32, [f64; 3]> = self
            .players
            .keys()
            .filter_map(|&id| Some((id, self.ashore(id)?)))
            .collect();
        self.players
            .iter_mut()
            .map(move |(id, playing)| {
                playing.settle_for_file();
                let mut player = playing.player.clone();
                if let Some(&at) = ashore.get(id) {
                    player.position = at;
                }
                (playing.uuid, playing.name.clone(), player)
            })
            .collect()
    }

    /// Places a block in a loaded chunk, for tests: nothing in game does it yet.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_block(
        &mut self,
        pos: ChunkPos,
        at: (i32, i32, i32),
        state: blazerod_data::BlockState,
    ) -> Option<blazerod_data::BlockState> {
        self.chunks.set_block(pos, at, state)
    }

    /// Puts a chest of the loot table `table` in a loaded chunk, for tests: no command
    /// writes the data of a block yet.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_loot_chest(&mut self, at: [i32; 3], table: &str) {
        let [x, y, z] = at;
        let chunk = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        let state = blazerod_data::Block::CHEST.default_state();
        self.set_block(chunk, (x & 15, y, z & 15), state);
        let kind = crate::container::kind(blazerod_data::Block::CHEST);
        if let Some(kind) = kind {
            let mut entity = crate::container::entity(kind, at);
            entity.insert("LootTable", blazerod_nbt::Tag::String(table.into()));
            self.chunks.keep_block_entity(at, entity);
        }
    }

    /// On shutdown: releases all chunks, for [`Self::take_unsaved_chunks`].
    pub fn unload_chunks(&mut self) {
        self.chunks.unload_all();
    }

    /// The chunks whose closest ones must be loaded first, sorted.
    #[must_use]
    pub fn chunk_centers(&self) -> Vec<ChunkPos> {
        let mut centers: Vec<_> = self.tickets.centers().collect();
        centers.sort_unstable_by_key(|pos| (pos.x, pos.z));
        centers.dedup();
        centers
    }

    /// The result of a load request.
    pub fn chunk_loaded(&mut self, pos: ChunkPos, loading: Loading) {
        self.chunks.insert(pos, loading);
        self.hunt_in(pos);
    }

    /// What the light thread says of a requested chunk ([`LoadedChunks::lit`]).
    pub fn chunk_lit(&mut self, pos: ChunkPos, loading: Loading, sendable: bool, whole: bool) {
        self.chunks.lit(pos, loading, sendable, whole);
        self.hunt_in(pos);
    }

    /// The light of a chunk changed after block changes ([`LoadedChunks::relit`]).
    pub fn chunk_relit(&mut self, pos: ChunkPos, changed: &ChangedSections) {
        self.chunks.relit(pos, changed);
    }

    /// The blocks written since the last call, for the light thread.
    pub fn take_written_blocks(&mut self) -> Vec<([i32; 3], blazerod_data::BlockState)> {
        self.chunks.take_written()
    }

    /// The light of the first `batches` of [`Self::take_written_blocks`] has arrived
    /// ([`LoadedChunks::applied`]).
    pub fn light_applied(&mut self, batches: u64) {
        self.chunks.applied(batches);
    }

    /// Whether the chunk at `pos` has arrived and can be read; one only asked for has not.
    #[must_use]
    pub fn has_chunk(&self, pos: ChunkPos) -> bool {
        self.chunks.get(pos).is_some()
    }

    /// The `player_spawn` ticket of an entry being prepared, to be refreshed on every tick while it
    /// lasts (`PrepareSpawnTask.Ready.keepAlive`).
    pub fn hold_spawn(&mut self, center: ChunkPos) {
        self.tickets.add_with_radius(
            blazerod_data::TicketType::PLAYER_SPAWN,
            center,
            SPAWN_RADIUS,
        );
    }

    /// Requests again those of the chunks of an entry at `center` that could not be loaded, or not
    /// yet.
    pub fn retry_spawn(&mut self, center: ChunkPos) {
        for pos in around_spawn(center) {
            self.chunks.retry(pos);
        }
    }

    /// Whether the chunks an entry at `center` is waiting for are there: `None` while some are
    /// missing, a reason if one of them cannot be loaded.
    #[must_use]
    pub fn spawn_ready(&self, center: ChunkPos) -> Option<Result<(), Arc<str>>> {
        let mut missing = false;
        for pos in around_spawn(center) {
            if let Some(reason) = self.chunks.failure(pos) {
                return Some(Err(reason.clone()));
            }
            missing |= self.chunks.get(pos).is_none();
        }
        (!missing).then_some(Ok(()))
    }

    /// The number of players in the world.
    #[must_use]
    pub fn len(&self) -> usize {
        let others = self.others.iter().map(|level| level.players.len());
        self.players.len() + others.sum::<usize>()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The players where vanilla reads its list of them.
    fn listed(&self) -> impl Iterator<Item = (i32, &Playing)> {
        let ids = self.listed.iter();
        ids.filter_map(|&id| self.players.get(&id).map(|playing| (id, playing)))
    }

    /// The player IDs, in join order.
    #[must_use]
    pub fn ids(&self) -> Vec<i32> {
        self.everyone().map(|(id, _)| id).collect()
    }

    /// The UUID and name of each player, and whether they accept being listed, in the order of
    /// `PlayerList.players`.
    pub fn players(&self) -> impl Iterator<Item = (u128, &str, bool)> {
        self.everyone()
            .map(|(_, p)| (p.uuid, p.name.as_str(), p.client.allows_listing))
    }

    /// The entity ID of the player `uuid`, if in the world.
    #[must_use]
    pub fn entity_id(&self, uuid: u128) -> Option<i32> {
        let mut found = self.everyone();
        found
            .find(|(_, playing)| playing.uuid == uuid)
            .map(|(id, _)| id)
    }

    /// `PlayerList.placeNewPlayer`, as a single block; returns the entity ID.
    ///
    /// # Errors
    ///
    /// If a value of the player does not fit in a packet: the player has then not joined.
    pub fn join(&mut self, mut arrival: Arrival) -> Result<i32, Error> {
        // One who was saved in another dimension enters it.
        let there = self.reach_rank(arrival.player.dimension.as_str());
        let back = self.rank();
        if let Some(there) = there.filter(|&there| there != back)
            && self.bring(there).is_some()
        {
            let joined = self.join(arrival);
            // It is among the others since the first exchange.
            let _ = self.bring(back);
            return joined;
        }
        // `ServerPlayer.readAdditionalSaveData`: nobody comes back asleep.
        let player = &mut arrival.player;
        if let Some(bed) = player.sleeping.take() {
            player.sleep_timer = 0;
            if let Some((position, yaw)) = self.leave_bed(bed, player.yaw) {
                (player.position, player.yaw, player.pitch) = (position, yaw, 0.0);
            }
        }
        let id = self.last_entity_id + 1;
        let inventory = arrival.player.inventory();
        let body = Body::new(id, &arrival.player, &arrival.client, &inventory);
        let travel = Travel::new(arrival.player.position);
        let damage = damage::Damage::kept(&arrival.player);
        let mut playing = Playing {
            portal: Default::default(),
            advancements_shown: Vec::new(),
            advancements_changed: Vec::new(),
            uuid: arrival.uuid,
            name: arrival.name,
            properties: arrival.properties,
            player: arrival.player,
            chunks: PlayerChunks::default(),
            ticket: ChunkPos { x: 0, z: 0 },
            client: arrival.client,
            latency: arrival.latency,
            travel,
            loading: CLIENT_LOAD_TIMEOUT,
            ticks: 0,
            using: None,
            eats_at_once: None,
            raised: None,
            stabbed: Default::default(),
            looses: None,
            drenched: false,
            spin: None,
            glide_ticks: 0,
            crashed: None,
            shoots: None,
            throws: None,
            unfolds: None,
            cooldowns: eating::Cooldowns::new(),
            moved_this_tick: false,
            vehicle: None,
            keys: PlayerKeys::default(),
            known_movement: [0.0; 3],
            soul: soul_speed::Soul::default(),
            tosses: Vec::new(),
            equip_sounds: Vec::new(),
            vitals: None,
            experience_sent: None,
            take_xp_delay: 0,
            level_up_at: 0,
            damage,
            looked: None,
            counted: Default::default(),
            charge: combat::Charge::default(),
            death: death::Death::default(),
            command_spam: 0,
            chat_spam: 0,
            drop_spam: 0,
            chat_index: 0,
            chat_session: None,
            suggestion: None,
            body,
            watch: Watch::new(),
            predictions: Predictions::default(),
            originals: Originals::default(),
            window: window::Window::default(),
            mining: breaking::Mining::default(),
            out: Vec::new(),
        };
        // The only packets that carry data from a file: a failure leaves nothing behind.
        let login = encoded(&self.login(id, &playing)?)?;
        let joined = encoded(&Clientbound::PlayerInfoUpdate(PlayerInfoUpdate {
            actions: u8::MAX,
            players: vec![playing.info()],
        }))?;
        let (inventory, stripped) = inventory.content()?;
        playing.body.equipment.sent(stripped);
        playing.out.push(login);
        self.entry(id, &mut playing, arrival.transferred);
        let arrived = announcement("multiplayer.player.joined", &playing);
        playing.out.push(joined.clone());
        self.level_info(&mut playing);
        // Set before any announcement, ticket and player together: after a panic, `leave` undoes
        // everything.
        playing.ticket = playing.chunk_pos();
        self.tickets.add_player(playing.ticket);
        self.last_entity_id = id;
        self.players.insert(id, playing);
        self.listed.push(id);
        #[cfg(test)]
        tests::fault_point("placed");
        if let Ok(message) = arrived {
            self.tell_others(id, &message);
        }
        #[cfg(test)]
        tests::fault_point("announced");
        self.tell_others(id, &joined);
        if let Some(playing) = self.players.get_mut(&id) {
            track(playing, self.rules.view_distance, &mut self.tickets);
            playing.send(&Clientbound::PostEffects(PostEffects {
                post_effects: List(Vec::new()),
            }));
            playing.out.push(inventory);
        }
        self.send_effects(id);
        self.show_newcomer(id);
        #[cfg(test)]
        tests::fault_point("shown");
        Ok(id)
    }

    /// To players other than `id`: the newcomer does not read their own arrival.
    fn tell_others(&mut self, id: i32, out: &Out) {
        let all = travel::everyone_mut(&mut self.players, &mut self.others);
        for (_, playing) in all.filter(|&(other, _)| other != id) {
            playing.out.push(out.clone());
        }
    }

    fn login(&self, id: i32, playing: &Playing) -> Result<Clientbound<'static>, Error> {
        let rules = &self.rules;
        let levels = LEVELS.into_iter().map(Identifier::parse);
        let dimension_type = self.dimension_type();
        Ok(Clientbound::Login(packets::Login {
            entity_id: id,
            hardcore: rules.hardcore,
            levels: List(levels.collect::<Result<_, _>>()?),
            max_players: VarInt(rules.max_players),
            chunk_radius: VarInt(rules.view_distance),
            simulation_distance: VarInt(rules.simulation_distance),
            reduced_debug_info: false,
            show_death_screen: true,
            limited_crafting: false,
            spawn: playing
                .player
                .spawn_info(dimension_type, self.noise_sea_level),
            online_mode: rules.online_mode,
            enforces_secure_chat: self.enforces_secure_profile(),
        }))
    }

    /// `set_health` to each player whose health, food or emptiness of saturation changed, and
    /// `set_experience` to each whose experience did.
    fn send_vitals(&mut self) {
        for playing in self.players.values_mut() {
            let player = &playing.player;
            let vitals = (player.health, player.food, player.saturation == 0.0);
            let experience = (player.xp_progress, player.xp_level, player.xp_total);
            if playing.vitals != Some(vitals) {
                let health = packets::SetHealth {
                    health: player.health,
                    food: VarInt(player.food),
                    saturation: player.saturation,
                };
                playing.send(&Clientbound::SetHealth(health));
                playing.vitals = Some(vitals);
            }
            if playing.experience_sent != Some(experience) {
                let (progress, level, total) = experience;
                playing.send(&Clientbound::SetExperience(packets::SetExperience {
                    progress,
                    level: VarInt(level),
                    total: VarInt(total),
                }));
                playing.experience_sent = Some(experience);
            }
        }
    }

    fn send_difficulty(&self, playing: &mut Playing) {
        playing.send(&Clientbound::ChangeDifficulty(packets::ChangeDifficulty {
            difficulty: difficulty(self.rules.difficulty),
            locked: self.rules.difficulty_locked,
        }));
    }

    /// The players commands put out since the last call.
    pub fn take_dismissed(&mut self) -> Vec<(i32, Text)> {
        std::mem::take(&mut self.dismissed)
    }

    pub fn set_access(&mut self, access: Box<dyn access::Access>) {
        self.access = Some(access);
    }

    /// A player entered the world.
    pub fn joined(&mut self, uuid: u128, name: &str, ip: IpAddr) {
        if let Some(access) = &mut self.access {
            access.joined(uuid, name, ip);
        }
    }

    /// Why `uuid` cannot enter from `ip`. Without the lists, nobody can.
    pub fn refusal(&self, uuid: u128, ip: IpAddr, online: usize) -> Option<Text> {
        match &self.access {
            Some(access) => access.refusal(uuid, ip, online),
            None => Some(Text::translatable("multiplayer.disconnect.not_whitelisted")),
        }
    }

    /// `sendPlayerPermissionLevel` of the player `uuid`, if it is in the world.
    fn resend_permissions(&mut self, uuid: u128) {
        let level = self.commands.level(uuid);
        let mut all = travel::everyone_mut(&mut self.players, &mut self.others);
        if let Some((id, playing)) = all.find(|(_, p)| p.uuid == uuid) {
            playing.send(&Clientbound::EntityEvent(packets::EntityEvent {
                entity_id: id,
                event: PERMISSION_EVENT + level as i8,
            }));
            playing.send(&Clientbound::Commands(commands::tree_packet(level)));
        }
    }

    /// `sendPlayerPermissionLevel`.
    fn send_permissions(&self, id: i32, playing: &mut Playing) {
        let level = self.commands.level(playing.uuid);
        playing.send(&Clientbound::EntityEvent(packets::EntityEvent {
            entity_id: id,
            event: PERMISSION_EVENT + level as i8,
        }));
        playing.send(&Clientbound::Commands(commands::tree_packet(level)));
    }

    /// Where the world begins, which `setworldspawn` changes.
    pub fn world_spawn(&self) -> &Spawn {
        &self.rules.spawn
    }

    /// The world spawn, if `setworldspawn` has moved it since the last call, which the server
    /// gives to who arrives.
    pub fn take_world_spawn(&mut self) -> Option<Spawn> {
        std::mem::take(&mut self.world_spawn_moved).then(|| self.rules.spawn.clone())
    }

    fn send_spawn_position(spawn: &Spawn, playing: &mut Playing) {
        let [x, y, z] = spawn.pos;
        if let Ok(dimension) = Identifier::parse(&spawn.dimension) {
            playing.send(&Clientbound::SetDefaultSpawnPosition(
                packets::SetDefaultSpawnPosition {
                    position: GlobalPos {
                        dimension,
                        position: BlockPos { x, y, z },
                    },
                    yaw: spawn.yaw,
                    pitch: spawn.pitch,
                },
            ));
        }
    }

    /// From `change_difficulty` to `player_info_update` of the present players.
    fn entry(&mut self, id: i32, playing: &mut Playing, transferred: bool) {
        self.send_difficulty(playing);
        playing.send_abilities();
        playing.send(&Clientbound::SetHeldSlot(packets::SetHeldSlot {
            slot: VarInt(playing.player.selected_slot.into()),
        }));
        playing.send(&Clientbound::UpdateRecipes(packets::UpdateRecipes {
            item_sets: property_sets(),
            stonecutter_recipes: recipes_sent(),
        }));
        self.send_permissions(id, playing);
        // `markAllDirty`: whatever was sent in an earlier session.
        Arc::make_mut(&mut playing.player.statistics).mark_all_changed();
        let (settings, entries) = playing.player.book.initial();
        playing.send(&Clientbound::RecipeBookSettings(settings));
        playing.send(&Clientbound::RecipeBookAdd(packets::RecipeBookAdd {
            entries,
            replace: true,
        }));
        self.send_scoreboard(playing);
        playing.teleport();
        if let Some(data) = self.rules.server_data.as_ref().filter(|_| !transferred) {
            playing.out.push(Out::Packet(data.clone()));
        }
        let present = self.everyone().map(|(_, p)| p.info()).collect();
        playing.send(&Clientbound::PlayerInfoUpdate(PlayerInfoUpdate {
            actions: u8::MAX,
            players: present,
        }));
    }

    /// `PlayerList.sendLevelInfo`, then `updateJoiningPlayer`.
    fn level_info(&self, playing: &mut Playing) {
        playing.send(&Clientbound::InitializeBorder(self.border.packet()));
        let ids = 0..WORLD_CLOCK.registry.entries.len();
        let clocks = ids.map(|id| self.clock_state(id)).collect();
        playing.send(&self.set_time(clocks));
        Self::send_spawn_position(&self.rules.spawn, playing);
        self.send_weather(playing);
        playing.send(&Clientbound::GameEvent(packets::GameEvent {
            event: GameEventKind::LevelChunksLoadStart,
            param: 0.0,
        }));
        playing.send(&Clientbound::TickingState(packets::TickingState {
            tick_rate: 20.0,
            frozen: false,
        }));
        playing.send(&Clientbound::TickingStep(packets::TickingStep {
            steps: VarInt(0),
        }));
    }

    fn set_time(&self, clocks: Vec<(VarInt, ClockState)>) -> Clientbound<'static> {
        Clientbound::SetTime(packets::SetTime {
            game_time: self.time,
            clocks: List(clocks),
        })
    }

    fn broadcast(&mut self, out: &Out) {
        for (_, playing) in travel::everyone_mut(&mut self.players, &mut self.others) {
            playing.out.push(out.clone());
        }
    }

    /// To those of the dimension in the fields (`broadcastAll` with a dimension).
    fn broadcast_level(&mut self, out: &Out) {
        for playing in self.players.values_mut() {
            playing.out.push(out.clone());
        }
    }

    /// A packet from the player `id`, processed at the start of the tick.
    ///
    /// # Errors
    ///
    /// The player must be kicked and then removed.
    pub fn input(&mut self, id: i32, input: Input) -> Result<(), InvalidMovement> {
        if let Some(there) = self.elsewhere(id) {
            let done = self.in_level(there, |game| game.input(id, input));
            return done.unwrap_or(Ok(()));
        }
        let result = self.input_here(id, input);
        self.apply_travels();
        result
    }

    /// [`Self::input`] of a player of the dimension in the fields.
    fn input_here(&mut self, id: i32, input: Input) -> Result<(), InvalidMovement> {
        // A command acts on the whole game.
        match &input {
            Input::ChatCommand(command) => self.player_command(id, command, false, None),
            Input::SignedCommand(command) => self.player_command(id, command, true, None),
            Input::VerifiedCommand(command, chat) => {
                self.player_command(id, command, true, Some(chat));
            }
            Input::SignUpdate {
                position,
                lines,
                front,
            } => self.sign_update(id, *position, lines, *front),
            &Input::SlotState {
                container,
                slot,
                enabled,
            } => self.change_slot_state(id, container, slot, enabled),
            Input::Chat(message) => self.player_chat(id, message, None),
            Input::VerifiedChat(message, chat) => self.player_chat(id, message, Some(chat)),
            Input::RefusedChat(reason) => self.refused_chat(id, reason),
            Input::RefusedCommand(reason) => self.refused_command(id, reason),
            Input::ChatSession(session) => self.set_chat_session(id, session),
            Input::Command(PlayerCommandAction::StopSleeping) => self.wake(id, false),
            Input::Command(PlayerCommandAction::OpenInventory) => self.open_ridden_cargo(id),
            Input::Attack(target) => self.attack_packet(id, *target),
            Input::Interact {
                target,
                offhand,
                location,
            } => self.interact_packet(id, *target, *offhand, location[1]),
            Input::Paddle(paddles) => self.paddle(id, *paddles),
            &Input::MoveVehicle {
                position,
                rotation,
                on_ground,
            } => return self.move_vehicle(id, position, rotation, on_ground),
            Input::Action {
                action: PlayerActionKind::Stab,
                ..
            } => self.stab_packet(id),
            &Input::UseItem { offhand, .. } => {
                let heard = self.player_input(id, input);
                self.urge_on(id, offhand);
                return heard;
            }
            _ => return self.player_input(id, input),
        }
        Ok(())
    }

    /// What acts on the player alone.
    fn player_input(&mut self, id: i32, input: Input) -> Result<(), InvalidMovement> {
        let Some(playing) = self.players.get_mut(&id) else {
            return Ok(());
        };
        let hat = |p: &Playing| p.client.model_customisation & HAT;
        let before = hat(playing);
        let click = matches!(
            input,
            Input::Click { .. } | Input::ContainerButton { .. } | Input::PlaceRecipe { .. }
        );
        // The buttons of a lectern act on the world: only while its window is valid, and never
        // for a spectator.
        if let Input::ContainerButton { container, button } = input
            && let Some((window, pos)) = playing.reading()
            && window == container
        {
            playing.acted();
            if playing.player.game_mode != GameType::Spectator && playing.window_valid(&self.chunks)
            {
                self.lectern_button(id, pos, button);
            }
            return Ok(());
        }
        if let Input::SetBeacon(primary, secondary) = input {
            playing.acted();
            self.set_beacon(id, primary, secondary);
            return Ok(());
        }
        // A recipe placed takes a result out of a furnace without paying for it.
        let taking = !matches!(input, Input::PlaceRecipe { .. });
        let trade = click || matches!(input, Input::SelectTrade(_));
        if trade {
            self.close_if_trader_gone(id);
        }
        if click {
            self.show_containers(id);
            self.seat_maps(id);
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return Ok(());
        };
        let terrain = Terrain {
            chunks: &self.chunks,
            collider: &mut self.collider,
            load: &mut self.load,
            check_movement: self.movement_check,
        };
        playing.input(input, terrain)?;
        if click {
            self.keep_containers(id, taking);
            self.sound_of_taking(id);
        }
        if trade {
            self.after_trading(id);
        }
        self.settle_openers(id);
        self.land(id);
        let Some(playing) = self.players.get_mut(&id) else {
            return Ok(());
        };
        if let Some((action, position, face)) = playing.mining.request.take() {
            self.block_action(id, action, position, face);
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return Ok(());
        };
        playing.body.appearance = None;
        let changed_hat = hat(playing) != before;
        let click = playing.predictions.click.take();
        let aimed = playing.predictions.aimed.take();
        let egg = playing.predictions.egg.take();
        self.swing_accepted(id);
        self.eat_at_once(id);
        self.loose_arrow(id);
        self.shoot_crossbow(id);
        self.throw_item(id);
        self.use_empty_map(id);
        if let Some(offhand) = aimed {
            let built = self.players.get(&id).map_or(0, Playing::built);
            // Each leaves the other's items alone.
            self.use_bucket(id, offhand);
            self.lay_on_water(id, offhand);
            self.place_boat(id, offhand);
            if let Some(playing) = self.players.get_mut(&id) {
                playing.charge_builds(built, &mut self.load);
            }
        }
        if let Some(offhand) = egg {
            self.use_egg(id, offhand);
        }
        self.spawn_tosses(id);
        self.play_equip_sounds(id);
        if let Some(click) = click {
            let built = self.players.get(&id).map_or(0, Playing::built);
            self.place(id, click);
            if let Some(playing) = self.players.get_mut(&id) {
                playing.charge_builds(built, &mut self.load);
            }
        }
        if changed_hat {
            let Some(playing) = self.players.get(&id) else {
                return Ok(());
            };
            let update = encoded(&Clientbound::PlayerInfoUpdate(PlayerInfoUpdate {
                actions: player_info::UPDATE_HAT,
                players: vec![playing.info()],
            }));
            if let Ok(update) = update {
                self.broadcast(&update);
            }
        }
        Ok(())
    }

    /// Follows the player `id` if they changed chunk or distance. Once per tick is enough: vanilla
    /// does it on every packet, which only differs for a lagging client.
    pub fn update_view(&mut self, id: i32) {
        if let Some(there) = self.elsewhere(id) {
            self.in_level(there, |game| game.update_view(id));
            return;
        }
        // Vanilla re-examines who sees whom before making the view follow the movement.
        if self
            .players
            .get_mut(&id)
            .is_some_and(|p| std::mem::take(&mut p.body.moved))
        {
            self.reconsider(id);
            self.reconsider_entities(id);
        }
        if let Some(playing) = self.players.get_mut(&id) {
            track(playing, self.rules.view_distance, &mut self.tickets);
        }
    }

    /// One game tick, after packet processing: time, players, latency, then chunk batches
    /// (`MinecraftServer.tickChildren`).
    pub fn tick(&mut self) {
        self.tick_count = self.tick_count.wrapping_add(1);
        // `tickChildren`: the clocks first, then the levels.
        self.tick_clocks();
        if self.tick_count % 20 == 0
            && let Ok(time) = encoded(&self.set_time(Vec::new()))
        {
            self.broadcast(&time);
        }
        // The dimensions one after the other, in vanilla's order: the overworld is in the fields
        // between ticks.
        self.each_level(Game::tick_level);
        self.apply_travels();
        // The queue of large movements is the server's.
        self.next_turn();
        self.load = 0;
        self.latency_ticks += 1;
        if self.latency_ticks > LATENCY_INTERVAL {
            self.latency_ticks = 0;
            let update = encoded(&Clientbound::PlayerInfoUpdate(PlayerInfoUpdate {
                actions: player_info::UPDATE_LATENCY,
                players: self.everyone().map(|(_, p)| p.info()).collect(),
            }));
            if let Ok(update) = update {
                self.broadcast(&update);
            }
        }
        self.each_level(Game::settle_players);
    }

    /// Who is put out, and the chunks each player of the dimension is sent.
    fn settle_players(&mut self) {
        self.judge_players();
        for playing in self.players.values_mut() {
            let batch = playing.chunks.next_batch(playing.chunk_pos(), &self.chunks);
            if batch.is_empty() {
                continue;
            }
            playing.send(&Clientbound::ChunkBatchStart(packets::ChunkBatchStart {}));
            let size = VarInt(batch.len() as i32);
            playing.out.extend(batch.into_iter().map(Out::Chunk));
            playing.send(&Clientbound::ChunkBatchFinished(
                packets::ChunkBatchFinished { batch_size: size },
            ));
        }
    }

    /// `ServerLevel.tick`, and what the players of the dimension do in a tick.
    fn tick_level(&mut self) {
        // The tickets of a chunk that has not arrived yet wait (`purgeStaleTickets`).
        self.tickets
            .purge_expired(|pos| !self.chunks.is_pending(pos));
        // The border, the weather, then the night, before the game time moves. The weather and
        // the time are the overworld's to move (`canHaveWeather`, `tickTime`).
        self.border.tick();
        if self.dimension == 0 {
            self.tick_weather();
        }
        self.tick_night();
        if self.dimension == 0 {
            self.time += 1;
        }
        self.post_process_chunks();
        self.chunks.time = self.time;
        self.chunks.border = Some(self.border.edges());
        self.chunks.handling_tick = true;
        self.tick_blocks();
        self.tick_fluids();
        // `chunkSource.tick`: the distance manager first, then the random ticks.
        self.follow_ticking_chunks();
        self.populate_chunks();
        self.live_in_chunks();
        self.tick_thunder();
        self.spawn_naturally();
        self.tick_random();
        self.tick_mining();
        // Light first, as `ChunkHolder.broadcastChanges`.
        self.send_light_changes();
        // Before the acknowledgments, which drop what the client predicted.
        self.send_block_changes();
        self.run_block_events();
        self.chunks.handling_tick = false;
        self.answer_suggestions();
        for playing in self.players.values_mut() {
            playing
                .body
                .attributes
                .tick(playing.player.game_mode == GameType::Creative);
        }
        self.tend_bobbers();
        // Before the entities are announced, with who sits in them.
        self.seat_riders();
        self.seat_creatures();
        self.tick_entities();
        self.tick_portals();
        self.tick_portal_entities();
        self.press_plates();
        self.press_buttons();
        self.tilt_leaves();
        self.tick_block_entities();
        self.tick_sign_editors();
        for playing in self.players.values_mut() {
            let held = playing.player.changed_inventory();
            if held.is_some_and(|inventory| inventory.built > 0) {
                playing.player.inventory_mut().built = 0;
            }
        }
        self.close_invalid_windows();
        self.announce_all();
        self.pick_up_items();
        self.pick_up_orbs();
        self.pick_up_arrows();
        self.tick_gliding();
        let turn = self.turn;
        for (&id, playing) in &mut self.players {
            // `doTick`, then `updatePlayerPose`.
            let terrain = Terrain {
                chunks: &self.chunks,
                collider: &mut self.collider,
                load: &mut self.load,
                check_movement: self.movement_check,
            };
            playing.settle_travel(terrain, turn == Some(id));
            // The restored drift queues up like a packet.
            if playing.travel.waits() && !self.queue.contains(&id) {
                self.queue.push_back(id);
            }
            playing.settle_appearance();
            playing.settle_predictions(&self.chunks);
            playing.loading = playing.loading.saturating_sub(1);
            playing.ticks += 1;
            playing.take_xp_delay = playing.take_xp_delay.saturating_sub(1);
            playing.damage.tick();
            playing.count_time();
            playing.show_stuck_arrows();
            playing.charge_tick();
        }
        self.crash_gliders();
        self.tick_sleepers();
        self.tick_hazards();
        self.tick_soul_speed();
        self.tick_effects();
        self.tick_eating();
        self.tick_hunger();
        self.send_vitals();
        self.count_vitals();
        self.tick_maps();
        self.tick_compasses();
        // After all that may destroy one.
        self.remove_marked();
        self.tick_deaths();
    }

    /// What the player `id` must receive since the last call.
    pub fn take_out(&mut self, id: i32) -> Vec<Out> {
        if let Some(there) = self.elsewhere(id) {
            let taken = self.in_level(there, |game| game.take_out(id));
            return taken.unwrap_or_default();
        }
        let playing = self.players.get_mut(&id);
        playing.map_or_else(Vec::new, |p| std::mem::take(&mut p.out))
    }

    /// The player `id` leaves the world (`PlayerList.remove`): their chunks are released, the
    /// others forget them, and their state is returned to be saved.
    pub fn leave(&mut self, id: i32) -> Option<(u128, Box<Player>)> {
        if let Some(there) = self.elsewhere(id) {
            return self.in_level(there, |game| game.leave(id)).flatten();
        }
        // `ServerPlayer.disconnect`.
        self.wake(id, true);
        let ashore = self.ashore(id);
        self.get_off(id);
        let mut playing = self.players.remove(&id)?;
        if let Some(at) = ashore {
            playing.player.position = at;
        }
        self.listed.retain(|&other| other != id);
        playing.chunks.leave();
        if !playing.death.buried {
            self.tickets.remove_player(playing.ticket);
        }
        if let Ok(message) = announcement("multiplayer.player.left", &playing) {
            self.broadcast(&message);
        }
        self.hide(id);
        self.forget_viewer(id);
        self.drop_carried(&mut playing);
        self.leave_containers(&mut playing);
        playing.count(blazerod_data::CustomStat::LEAVE_GAME, 1);
        playing.settle_for_file();
        let removed = encoded(&Clientbound::PlayerInfoRemove(PlayerInfoRemove {
            players: List(vec![Uuid(playing.uuid)]),
        }));
        if let Ok(removed) = removed {
            self.broadcast(&removed);
        }
        Some((playing.uuid, playing.player))
    }
}

fn difficulty(difficulty: Difficulty) -> packets::Difficulty {
    match difficulty {
        Difficulty::Peaceful => packets::Difficulty::Peaceful,
        Difficulty::Easy => packets::Difficulty::Easy,
        Difficulty::Normal => packets::Difficulty::Normal,
        Difficulty::Hard => packets::Difficulty::Hard,
    }
}

#[cfg(test)]
mod container_tests;
#[cfg(test)]
mod crafting_tests;
#[cfg(test)]
mod despawn_tests;
#[cfg(test)]
mod names_tests;
#[cfg(test)]
mod removal_tests;
#[cfg(test)]
mod tests;
