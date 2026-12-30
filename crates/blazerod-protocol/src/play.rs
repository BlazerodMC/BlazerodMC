//! `play` state (`network/protocol/game`): entering the world, chunks and keeping the connection
//! alive, player movement and visibility of others. The packets also used in configuration are in
//! [`crate::common`] and [`crate::cookie`].

mod chunk;
pub mod clientbound;
pub mod entity;
pub mod item;
pub mod particle;
pub mod serverbound;
mod types;

pub use chunk::{
    BlockEntityData, BlockEntityInfo, ChunkData, LIGHT_ARRAY_LEN, LevelChunkWithLight, LightArray,
    LightData, LightUpdate, MAX_CHUNK_DATA, SectionBytes,
};
pub use serverbound::Incoming;
pub use types::{Angle, GlobalPos, LpVec3, Vec3};

use crate::commands::Commands;
use crate::common::clientbound as common_out;
use crate::common::serverbound as common_in;
use crate::cookie::{CookieRequest, CookieResponse};
use crate::packet::packet_set;
use crate::ping::{PingRequest, PongResponse};
use clientbound::{
    BlockChangedAck, BlockDestruction, BlockEvent, BlockUpdate, ChangeDifficulty,
    ChunkBatchFinished, ChunkBatchStart, ClearTitles, CommandSuggestions, ContainerSetContent,
    ContainerSetData, ContainerSetSlot, Cooldown, DamageEvent, DisguisedChat, EntityEvent,
    ForgetLevelChunk, GameEvent, HurtAnimation, InitializeBorder, LevelEvent, LevelParticles,
    Login, LowDiskSpaceWarning, MapItemData, OpenScreen, OpenSignEditor, PlayerAbilities,
    PlayerChat, PlayerCombatKill, PlayerLookAt, PlayerPosition, PlayerRotation, RecipeBookAdd,
    RecipeBookRemove, RecipeBookSettings, Respawn, SectionBlocksUpdate, ServerData,
    SetActionBarText, SetBorderCenter, SetBorderLerpSize, SetBorderSize, SetBorderWarningDelay,
    SetBorderWarningDistance, SetChunkCacheCenter, SetDefaultSpawnPosition, SetExperience,
    SetHealth, SetHeldSlot, SetSubtitleText, SetTime, SetTitleText, SetTitlesAnimation, Sound,
    StopSound, SystemChat, TickingState, TickingStep, UpdateRecipes,
};
use entity::{
    AddEntity, Animate, BundleDelimiter, EntityPositionSync, MoveEntityPos, MoveEntityPosRot,
    MoveEntityRot, PlayerInfoRemove, PlayerInfoUpdate, RemoveEntities, RemoveMobEffect, RotateHead,
    SetEntityData, SetEntityMotion, SetEquipment, SwingAnimation, TakeItemEntity, UpdateAttributes,
    UpdateMobEffect, Waypoint,
};

use serverbound::{
    AcceptTeleportation, Attack, Chat, ChatAck, ChatCommand, ChatCommandSigned, ChatSessionUpdate,
    ChunkBatchReceived, ClientCommand, ClientTickEnd, CommandSuggestion, ContainerButtonClick,
    ContainerClick, ContainerClose, Interact, MovePlayerPos, MovePlayerPosRot, MovePlayerRot,
    MovePlayerStatusOnly, PlayerAction, PlayerCommand, PlayerInput, PlayerLoaded, Punch,
    RecipeBookChangeSettings, RecipeBookSeenRecipe, RenameItem, SetCarriedItem,
    SetCreativeModeSlot, SignUpdate, UseItem, UseItemOn,
};

packet_set! {
    pub enum Serverbound<'a> in play::serverbound {
        ACCEPT_TELEPORTATION => AcceptTeleportation(AcceptTeleportation),
        ATTACK => Attack(Attack),
        INTERACT => Interact(Interact),
        CHAT => Chat(Chat<'a>),
        CHAT_ACK => ChatAck(ChatAck),
        CLIENT_COMMAND => ClientCommand(ClientCommand),
        CHAT_COMMAND => ChatCommand(ChatCommand<'a>),
        CHAT_COMMAND_SIGNED => ChatCommandSigned(ChatCommandSigned<'a>),
        CHAT_SESSION_UPDATE => ChatSessionUpdate(ChatSessionUpdate<'a>),
        COMMAND_SUGGESTION => CommandSuggestion(CommandSuggestion<'a>),
        CHUNK_BATCH_RECEIVED => ChunkBatchReceived(ChunkBatchReceived),
        CLIENT_TICK_END => ClientTickEnd(ClientTickEnd),
        CLIENT_INFORMATION => ClientInformation(common_in::ClientInformation<'a>),
        CONTAINER_CLICK => ContainerClick(ContainerClick),
        CONTAINER_BUTTON_CLICK => ContainerButtonClick(ContainerButtonClick),
        CONTAINER_CLOSE => ContainerClose(ContainerClose),
        SET_CREATIVE_MODE_SLOT => SetCreativeModeSlot(SetCreativeModeSlot<'a>),
        USE_ITEM_ON => UseItemOn(UseItemOn),
        USE_ITEM => UseItem(UseItem),
        COOKIE_RESPONSE => CookieResponse(CookieResponse<'a>),
        CUSTOM_PAYLOAD => CustomPayload(common_in::CustomPayload<'a>),
        KEEP_ALIVE => KeepAlive(common_in::KeepAlive),
        MOVE_PLAYER_POS => MovePlayerPos(MovePlayerPos),
        MOVE_PLAYER_POS_ROT => MovePlayerPosRot(MovePlayerPosRot),
        MOVE_PLAYER_ROT => MovePlayerRot(MovePlayerRot),
        MOVE_PLAYER_STATUS_ONLY => MovePlayerStatusOnly(MovePlayerStatusOnly),
        PING_REQUEST => PingRequest(PingRequest),
        PLAYER_ABILITIES => PlayerAbilities(serverbound::PlayerAbilities),
        PLAYER_ACTION => PlayerAction(PlayerAction),
        PLAYER_COMMAND => PlayerCommand(PlayerCommand),
        PLAYER_INPUT => PlayerInput(PlayerInput),
        PLAYER_LOADED => PlayerLoaded(PlayerLoaded),
        PONG => Pong(common_in::Pong),
        PUNCH => Punch(Punch),
        RECIPE_BOOK_CHANGE_SETTINGS => RecipeBookChangeSettings(RecipeBookChangeSettings),
        RECIPE_BOOK_SEEN_RECIPE => RecipeBookSeenRecipe(RecipeBookSeenRecipe),
        RENAME_ITEM => RenameItem(RenameItem<'a>),
        SIGN_UPDATE => SignUpdate(SignUpdate<'a>),
        SET_CARRIED_ITEM => SetCarriedItem(SetCarriedItem),
        RESOURCE_PACK => ResourcePack(common_in::ResourcePack),
        CUSTOM_CLICK_ACTION => CustomClickAction(common_in::CustomClickAction<'a>),
    }
}

packet_set! {
    pub enum Clientbound<'a> in play::clientbound {
        BUNDLE_DELIMITER => BundleDelimiter(BundleDelimiter),
        ADD_ENTITY => AddEntity(AddEntity),
        ENTITY_POSITION_SYNC => EntityPositionSync(EntityPositionSync),
        MOVE_ENTITY_POS => MoveEntityPos(MoveEntityPos),
        MOVE_ENTITY_POS_ROT => MoveEntityPosRot(MoveEntityPosRot),
        MOVE_ENTITY_ROT => MoveEntityRot(MoveEntityRot),
        PLAYER_INFO_REMOVE => PlayerInfoRemove(PlayerInfoRemove),
        PLAYER_INFO_UPDATE => PlayerInfoUpdate(PlayerInfoUpdate<'a>),
        REMOVE_ENTITIES => RemoveEntities(RemoveEntities),
        ROTATE_HEAD => RotateHead(RotateHead),
        SET_ENTITY_DATA => SetEntityData(SetEntityData<'a>),
        SET_ENTITY_MOTION => SetEntityMotion(SetEntityMotion),
        SET_EQUIPMENT => SetEquipment(SetEquipment),
        ANIMATE => Animate(Animate),
        SWING_ANIMATION => SwingAnimation(SwingAnimation),
        TAKE_ITEM_ENTITY => TakeItemEntity(TakeItemEntity),
        UPDATE_ATTRIBUTES => UpdateAttributes(UpdateAttributes),
        WAYPOINT => Waypoint(Waypoint<'a>),
        CHANGE_DIFFICULTY => ChangeDifficulty(ChangeDifficulty),
        CHUNK_BATCH_FINISHED => ChunkBatchFinished(ChunkBatchFinished),
        CHUNK_BATCH_START => ChunkBatchStart(ChunkBatchStart),
        COMMANDS => Commands(Commands<'a>),
        COMMAND_SUGGESTIONS => CommandSuggestions(CommandSuggestions<'a>),
        CONTAINER_CLOSE => ContainerClose(clientbound::ContainerClose),
        CONTAINER_SET_CONTENT => ContainerSetContent(ContainerSetContent),
        CONTAINER_SET_DATA => ContainerSetData(ContainerSetData),
        CONTAINER_SET_SLOT => ContainerSetSlot(ContainerSetSlot),
        COOKIE_REQUEST => CookieRequest(CookieRequest),
        OPEN_SCREEN => OpenScreen(OpenScreen<'a>),
        CUSTOM_PAYLOAD => CustomPayload(common_out::CustomPayload<'a>),
        DISCONNECT => Disconnect(common_out::Disconnect<'a>),
        DISGUISED_CHAT => DisguisedChat(DisguisedChat<'a>),
        PLAYER_CHAT => PlayerChat(PlayerChat<'a>),
        ENTITY_EVENT => EntityEvent(EntityEvent),
        DAMAGE_EVENT => DamageEvent(DamageEvent),
        HURT_ANIMATION => HurtAnimation(HurtAnimation),
        PLAYER_COMBAT_KILL => PlayerCombatKill(PlayerCombatKill<'a>),
        RESPAWN => Respawn(Respawn),
        FORGET_LEVEL_CHUNK => ForgetLevelChunk(ForgetLevelChunk),
        BLOCK_CHANGED_ACK => BlockChangedAck(BlockChangedAck),
        BLOCK_DESTRUCTION => BlockDestruction(BlockDestruction),
        BLOCK_EVENT => BlockEvent(BlockEvent),
        BLOCK_UPDATE => BlockUpdate(BlockUpdate),
        SECTION_BLOCKS_UPDATE => SectionBlocksUpdate(SectionBlocksUpdate),
        LEVEL_EVENT => LevelEvent(LevelEvent),
        BLOCK_ENTITY_DATA => BlockEntityData(BlockEntityData),
        OPEN_SIGN_EDITOR => OpenSignEditor(OpenSignEditor),
        LEVEL_PARTICLES => LevelParticles(LevelParticles),
        GAME_EVENT => GameEvent(GameEvent),
        INITIALIZE_BORDER => InitializeBorder(InitializeBorder),
        SET_BORDER_CENTER => SetBorderCenter(SetBorderCenter),
        SET_BORDER_LERP_SIZE => SetBorderLerpSize(SetBorderLerpSize),
        SET_BORDER_SIZE => SetBorderSize(SetBorderSize),
        SET_BORDER_WARNING_DELAY => SetBorderWarningDelay(SetBorderWarningDelay),
        SET_BORDER_WARNING_DISTANCE => SetBorderWarningDistance(SetBorderWarningDistance),
        KEEP_ALIVE => KeepAlive(common_out::KeepAlive),
        LEVEL_CHUNK_WITH_LIGHT => LevelChunkWithLight(LevelChunkWithLight<'a>),
        LIGHT_UPDATE => LightUpdate(LightUpdate<'a>),
        LOGIN => Login(Login),
        LOW_DISK_SPACE_WARNING => LowDiskSpaceWarning(LowDiskSpaceWarning),
        PING => Ping(common_out::Ping),
        PONG_RESPONSE => PongResponse(PongResponse),
        PLAYER_ABILITIES => PlayerAbilities(PlayerAbilities),
        PLAYER_LOOK_AT => PlayerLookAt(PlayerLookAt),
        PLAYER_POSITION => PlayerPosition(PlayerPosition),
        PLAYER_ROTATION => PlayerRotation(PlayerRotation),
        RECIPE_BOOK_ADD => RecipeBookAdd(RecipeBookAdd),
        RECIPE_BOOK_REMOVE => RecipeBookRemove(RecipeBookRemove),
        RECIPE_BOOK_SETTINGS => RecipeBookSettings(RecipeBookSettings),
        RESOURCE_PACK_POP => ResourcePackPop(common_out::ResourcePackPop),
        RESOURCE_PACK_PUSH => ResourcePackPush(common_out::ResourcePackPush<'a>),
        POST_EFFECTS => PostEffects(common_out::PostEffects),
        SERVER_DATA => ServerData(ServerData<'a>),
        SET_CHUNK_CACHE_CENTER => SetChunkCacheCenter(SetChunkCacheCenter),
        SET_DEFAULT_SPAWN_POSITION => SetDefaultSpawnPosition(SetDefaultSpawnPosition),
        SET_EXPERIENCE => SetExperience(SetExperience),
        REMOVE_MOB_EFFECT => RemoveMobEffect(RemoveMobEffect),
        UPDATE_MOB_EFFECT => UpdateMobEffect(UpdateMobEffect),
        COOLDOWN => Cooldown(Cooldown),
        SET_HEALTH => SetHealth(SetHealth),
        SET_HELD_SLOT => SetHeldSlot(SetHeldSlot),
        MAP_ITEM_DATA => MapItemData(MapItemData<'a>),
        SET_TIME => SetTime(SetTime),
        CLEAR_TITLES => ClearTitles(ClearTitles),
        SET_ACTION_BAR_TEXT => SetActionBarText(SetActionBarText<'a>),
        SET_SUBTITLE_TEXT => SetSubtitleText(SetSubtitleText<'a>),
        SET_TITLE_TEXT => SetTitleText(SetTitleText<'a>),
        SET_TITLES_ANIMATION => SetTitlesAnimation(SetTitlesAnimation),
        STORE_COOKIE => StoreCookie(common_out::StoreCookie<'a>),
        SYSTEM_CHAT => SystemChat(SystemChat<'a>),
        SOUND => Sound(Sound),
        STOP_SOUND => StopSound(StopSound),
        TICKING_STATE => TickingState(TickingState),
        TICKING_STEP => TickingStep(TickingStep),
        TRANSFER => Transfer(common_out::Transfer<'a>),
        UPDATE_RECIPES => UpdateRecipes(UpdateRecipes),
        UPDATE_TAGS => UpdateTags(common_out::UpdateTags),
        CUSTOM_REPORT_DETAILS => CustomReportDetails(common_out::CustomReportDetails<'a>),
        SERVER_LINKS => ServerLinks(common_out::ServerLinks<'a>),
        CLEAR_DIALOG => ClearDialog(common_out::ClearDialog),
    }
}
