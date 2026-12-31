//! Packets an official client sends while joining, looking, walking, jumping, sneaking and
//! sprinting.
//!
//! As in vanilla, reading accepts non-finite numbers: rejecting them belongs to the movement check.

use super::Serverbound;
use super::clientbound::SignSide;
use super::entity::ChatSession;
use super::item::{HashedStack, UntrustedStack};
use super::types::{LpVec3, Vec3, bit_flags};
use crate::common::wire_enum;
use crate::packet::{decode_whole, packet};
use crate::{BlockPos, Error, List, McString, VarInt};
use blazerod_data::packets::play::serverbound as id;

packet! {
    /// `ServerboundAcceptTeleportationPacket`: response to `player_position`, with the position
    /// where the client placed itself.
    pub struct AcceptTeleportation {
        pub teleport_id: VarInt,
        pub position: Vec3,
        pub y_rot: f32,
        pub x_rot: f32,
    }
}

packet! {
    /// `ServerboundChatAckPacket`: how far the client moved its "last seen" window.
    pub struct ChatAck {
        pub offset: VarInt,
    }
}

packet! {
    /// `ServerboundChatPacket`.
    pub struct Chat<'a> {
        pub message: McString<'a, 256>,
        pub timestamp: i64,
        pub salt: i64,
        /// Absent without a profile key.
        pub signature: Option<Box<[u8; 256]>>,
        /// `LastSeenMessages.Update`: offset, 20 bits, checksum.
        pub offset: VarInt,
        pub acknowledged: [u8; 3],
        pub checksum: u8,
    }
}

packet! {
    /// `ServerboundChatCommandPacket`: the command without its slash.
    pub struct ChatCommand<'a> {
        pub command: McString<'a>,
    }
}

packet! {
    /// `ArgumentSignatures.Entry`.
    pub struct ArgumentSignature<'a> {
        pub name: McString<'a, 16>,
        pub signature: [u8; 256],
    }
}

packet! {
    /// `ServerboundChatCommandSignedPacket`. Nothing is signed offline, but the client still
    /// sends this one for a command with a message argument.
    pub struct ChatCommandSigned<'a> {
        pub command: McString<'a>,
        pub timestamp: i64,
        pub salt: i64,
        pub signatures: List<ArgumentSignature<'a>, 8>,
        /// `LastSeenMessages.Update`: offset, 20 bits, checksum.
        pub offset: VarInt,
        pub acknowledged: [u8; 3],
        pub checksum: u8,
    }
}

packet! {
    /// `ServerboundCommandSuggestionPacket`: the line as typed, slash included.
    pub struct CommandSuggestion<'a> {
        pub id: VarInt,
        pub command: McString<'a, 32_500>,
    }
}

packet! {
    /// `ServerboundChunkBatchReceivedPacket`.
    pub struct ChunkBatchReceived {
        pub desired_chunks_per_tick: f32,
    }
}

packet! {
    /// `ServerboundClientTickEndPacket`, with no fields.
    pub struct ClientTickEnd {}
}

bit_flags! {
    /// Flags of the `move_player_*` packets.
    MovementFlags { on_ground = 1, horizontal_collision = 2 }
}

packet! {
    /// `ServerboundMovePlayerPacket.Pos`.
    pub struct MovePlayerPos {
        pub position: Vec3,
        pub flags: MovementFlags,
    }
}

packet! {
    /// `ServerboundMovePlayerPacket.PosRot`.
    pub struct MovePlayerPosRot {
        pub position: Vec3,
        pub y_rot: f32,
        pub x_rot: f32,
        pub flags: MovementFlags,
    }
}

packet! {
    /// `ServerboundMovePlayerPacket.Rot`.
    pub struct MovePlayerRot {
        pub y_rot: f32,
        pub x_rot: f32,
        pub flags: MovementFlags,
    }
}

packet! {
    /// `ServerboundMovePlayerPacket.StatusOnly`.
    pub struct MovePlayerStatusOnly {
        pub flags: MovementFlags,
    }
}

bit_flags! {
    /// Flags of `ServerboundPlayerAbilitiesPacket`: only flying is transmitted.
    FlyingFlags { flying = 2 }
}

packet! {
    /// `ServerboundPlayerAbilitiesPacket`.
    pub struct PlayerAbilities {
        pub flags: FlyingFlags,
    }
}

wire_enum! {
    /// `ServerboundPlayerActionPacket.Action`.
    PlayerActionKind: strict {
        StartDestroyBlock, ChangeDestroyDirection, AbortDestroyBlock, StopDestroyBlock,
        DropAllItems, DropItem, ReleaseUseItem, CancelUseItem, SwapItemWithOffhand, Stab
    }
}

packet! {
    /// `ServerboundPlayerActionPacket`.
    pub struct PlayerAction {
        pub action: PlayerActionKind,
        pub position: BlockPos,
        /// A block face; any value is accepted.
        pub direction: u8,
        pub sequence: VarInt,
    }
}

wire_enum! {
    /// `ContainerInput`: an unknown value counts as `Pickup`.
    ContainerInput: zero { Pickup, QuickMove, Swap, Clone, Throw, QuickCraft, PickupAll }
}

packet! {
    /// `ServerboundContainerClickPacket`: a click and what the client predicted from it.
    pub struct ContainerClick {
        pub container_id: VarInt,
        pub state_id: VarInt,
        pub slot: i16,
        pub button: i8,
        pub input: ContainerInput,
        /// (slot, predicted stack).
        pub changed: List<(i16, HashedStack), 128>,
        pub carried: HashedStack,
    }
}

packet! {
    /// `ServerboundSelectTradePacket`: a trade picked in the list of the merchant window.
    pub struct SelectTrade {
        pub item: VarInt,
    }
}

packet! {
    /// `ServerboundContainerButtonClickPacket`: a button of the open window.
    pub struct ContainerButtonClick {
        pub container_id: VarInt,
        pub button_id: VarInt,
    }
}

wire_enum! {
    /// `RecipeBookType`: each kind of station has its own book settings.
    RecipeBookType: strict {
        Crafting, Furnace, BlastFurnace, Smoker
    }
}

packet! {
    /// `ServerboundRecipeBookChangeSettingsPacket`: the book opened or closed, and its filter.
    pub struct RecipeBookChangeSettings {
        pub book: RecipeBookType,
        pub open: bool,
        pub filtering: bool,
    }
}

packet! {
    /// `ServerboundPlaceRecipePacket`: a click on a recipe of the book, with shift for as
    /// many as can be made.
    pub struct PlaceRecipe {
        pub container_id: VarInt,
        pub display: VarInt,
        pub use_max_items: bool,
    }
}

packet! {
    /// `ServerboundRecipeBookSeenRecipePacket`: a new recipe has been looked at.
    pub struct RecipeBookSeenRecipe {
        pub display: VarInt,
    }
}

packet! {
    /// `ServerboundContainerSlotStateChangedPacket`: a slot of the open crafter turned on or off.
    pub struct ContainerSlotStateChanged {
        pub slot_id: VarInt,
        pub container_id: VarInt,
        pub enabled: bool,
    }
}

packet! {
    /// `ServerboundRenameItemPacket`: the name typed at an anvil.
    pub struct RenameItem<'a> {
        pub name: McString<'a>,
    }
}

packet! {
    /// `ServerboundSetBeaconPacket`: the two powers chosen, as `minecraft:mob_effect` ids.
    pub struct SetBeacon {
        pub primary: Option<VarInt>,
        pub secondary: Option<VarInt>,
    }
}

packet! {
    /// `ServerboundSignUpdatePacket`: the four lines of a side, as typed.
    pub struct SignUpdate<'a> {
        pub position: BlockPos,
        pub first: McString<'a, 384>,
        pub second: McString<'a, 384>,
        pub third: McString<'a, 384>,
        pub fourth: McString<'a, 384>,
        pub side: SignSide,
    }
}

packet! {
    /// `ServerboundContainerClosePacket`.
    pub struct ContainerClose {
        pub container_id: VarInt,
    }
}

packet! {
    /// `ServerboundSetCreativeModeSlotPacket`: slot -1 to drop.
    pub struct SetCreativeModeSlot<'a> {
        pub slot: i16,
        pub item: UntrustedStack<'a>,
    }
}

wire_enum! {
    /// `InteractionHand`: an unknown value counts as the main hand.
    InteractionHand: zero { MainHand, OffHand }
}

wire_enum! {
    /// `Direction`: the value is taken modulo 6.
    Direction: wrap { Down, Up, North, South, West, East }
}

packet! {
    /// `ServerboundUseItemOnPacket` with its `BlockHitResult`.
    pub struct UseItemOn {
        pub hand: InteractionHand,
        pub position: BlockPos,
        pub face: Direction,
        /// The targeted point, relative to the corner of the block.
        pub cursor_x: f32,
        pub cursor_y: f32,
        pub cursor_z: f32,
        pub inside: bool,
        pub world_border: bool,
        pub sequence: VarInt,
    }
}

packet! {
    /// `ServerboundUseItemPacket`.
    pub struct UseItem {
        pub hand: InteractionHand,
        pub sequence: VarInt,
        pub y_rot: f32,
        pub x_rot: f32,
    }
}

wire_enum! {
    /// `ServerboundPlayerCommandPacket.Action`. Sneaking goes through `player_input`.
    PlayerCommandAction: strict {
        StopSleeping, StartSprinting, StopSprinting, StartRidingJump, StopRidingJump,
        OpenInventory, StartFallFlying
    }
}

packet! {
    /// `ServerboundSetCarriedItemPacket`: the held hotbar slot, 0 to 8 on an official client.
    pub struct SetCarriedItem {
        pub slot: i16,
    }
}

packet! {
    /// `ServerboundPlayerCommandPacket`.
    pub struct PlayerCommand {
        pub entity_id: VarInt,
        pub action: PlayerCommandAction,
        /// Jump strength of a mount, 0 otherwise.
        pub data: VarInt,
    }
}

bit_flags! {
    /// `world/entity/player/Input`: the pressed keys. `shift` is sneaking.
    Input {
        forward = 1, backward = 2, left = 4, right = 8, jump = 16, shift = 32, sprint = 64
    }
}

packet! {
    /// `ServerboundPlayerInputPacket`.
    pub struct PlayerInput {
        pub input: Input,
    }
}

packet! {
    /// `ServerboundMoveVehiclePacket`: where the client which steers has brought its vehicle.
    pub struct MoveVehicle {
        pub x: f64,
        pub y: f64,
        pub z: f64,
        pub y_rot: f32,
        pub x_rot: f32,
        pub on_ground: bool,
    }
}

packet! {
    /// `ServerboundPaddleBoatPacket`.
    pub struct PaddleBoat {
        pub left: bool,
        pub right: bool,
    }
}

packet! {
    /// `ServerboundPlayerLoadedPacket`, with no fields.
    pub struct PlayerLoaded {}
}

packet! {
    /// `ServerboundClientCommandPacket`: 0 respawns, 1 asks for statistics, 2 for game rules.
    pub struct ClientCommand {
        pub action: VarInt,
    }
}

packet! {
    /// `ServerboundAttackPacket`.
    pub struct Attack {
        pub entity_id: VarInt,
    }
}

packet! {
    /// `ServerboundInteractPacket`: something used on an entity, at `location` on it.
    pub struct Interact {
        pub entity_id: VarInt,
        pub hand: InteractionHand,
        pub location: LpVec3,
        pub using_secondary_action: bool,
    }
}

packet! {
    /// `ServerboundPunchPacket`, with no fields: arm swing at empty air.
    pub struct Punch {}
}

/// Known IDs that the server does not handle yet. Adding one to [`Serverbound`] requires removing
/// it from here (test `every_serverbound_id_is_listed`).
pub const UNHANDLED: &[i32] = &[
    id::BLOCK_ENTITY_TAG_QUERY,
    id::BUNDLE_ITEM_SELECTED,
    id::CHANGE_DIFFICULTY,
    id::CHANGE_GAME_MODE,
    id::CONFIGURATION_ACKNOWLEDGED,
    id::DEBUG_SUBSCRIPTION_REQUEST,
    id::EDIT_BOOK,
    id::ENTITY_TAG_QUERY,
    id::JIGSAW_GENERATE,
    id::LOCK_DIFFICULTY,
    id::PICK_ITEM_FROM_BLOCK,
    id::PICK_ITEM_FROM_ENTITY,
    id::SEEN_ADVANCEMENTS,
    id::SET_COMMAND_BLOCK,
    id::SET_COMMAND_MINECART,
    id::SET_GAME_RULE,
    id::SET_JIGSAW_BLOCK,
    id::SET_STRUCTURE_BLOCK,
    id::SET_TEST_BLOCK,
    id::SPECTATOR_ACTION,
    id::TELEPORT_TO_ENTITY,
    id::TEST_INSTANCE_BLOCK_ACTION,
];

/// A packet received during play.
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming<'a> {
    Handled(Serverbound<'a>),
    /// Packet of [`UNHANDLED`], to be ignored: its name. The body is not read, whereas vanilla
    /// rejects a malformed body.
    Unhandled(&'static str),
}

impl<'a> Incoming<'a> {
    /// Like [`Serverbound::decode`], without rejecting unhandled packets. An ID that vanilla does
    /// not know is still an error.
    pub fn decode(body: &'a [u8]) -> Result<Self, Error> {
        let skipped = decode_whole(body, |packet_id, reader| {
            Ok(UNHANDLED.contains(&packet_id).then(|| {
                reader.rest();
                id::NAMES[packet_id as usize]
            }))
        });
        match skipped {
            Ok(Some(name)) => Ok(Self::Unhandled(name)),
            // Handled packet: `decode_whole` reported remaining bytes, or the body is empty.
            _ => Serverbound::decode(body).map(Self::Handled),
        }
    }
}

packet! {
    /// `ServerboundChatSessionUpdatePacket`.
    pub struct ChatSessionUpdate<'a> {
        pub session: ChatSession<'a>,
    }
}
