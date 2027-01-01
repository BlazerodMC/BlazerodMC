//! Packets sent by the server when joining the game and while sending chunks.
//!
//! The data of a missing system (command tree) only has its empty form: content is rejected, on
//! encoding as on reading.

use super::item::{Component, ItemStack, ItemTemplate, decode_item};
use super::types::{GlobalPos, Vec3, bit_flags};
use crate::BlockPos;
use crate::Rest;
use crate::common::wire_enum;
use crate::packet::packet;
use crate::play::particle::Particle;
use crate::{
    ByteArray, Decode, Encode, Error, Identifier, List, Reader, TextComponentNbt, VarInt, VarLong,
};
use crate::{McString, Uuid};
use blazerod_data::Item;

wire_enum! {
    /// `world/Difficulty`.
    Difficulty: wrap { Peaceful, Easy, Normal, Hard }
}
wire_enum! {
    /// `world/level/GameType`.
    GameType: zero { Survival, Creative, Adventure, Spectator }
}

/// Previous game mode: 0 for none, otherwise the mode number plus one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreviousGameType(pub Option<GameType>);

impl Encode for PreviousGameType {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        VarInt(self.0.map_or(0, |mode| mode as i32 + 1)).encode(out)
    }
}

impl<'a> Decode<'a> for PreviousGameType {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let id = reader.var_int()?;
        let mode = |id: i32| crate::common::zero(&GAME_TYPES, id.wrapping_sub(1));
        Ok(Self((id != 0).then(|| mode(id)).transpose()?))
    }
}

const GAME_TYPES: [GameType; 4] = [
    GameType::Survival,
    GameType::Creative,
    GameType::Adventure,
    GameType::Spectator,
];

/// The VarInt 0: an empty collection.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Nothing;

impl Encode for Nothing {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        VarInt(0).encode(out)
    }
}

impl<'a> Decode<'a> for Nothing {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        reader.length(0)?;
        Ok(Self)
    }
}

packet! {
    /// `CommonPlayerSpawnInfo`.
    pub struct SpawnInfo {
        /// Number in the synced `dimension_type` registry.
        pub dimension_type: VarInt,
        pub dimension: Identifier,
        pub game_type: GameType,
        pub previous_game_type: PreviousGameType,
        pub is_flat: bool,
        pub last_death_location: Option<GlobalPos>,
        pub portal_cooldown: VarInt,
        pub sea_level: VarInt,
    }
}

packet! {
    /// `ClientboundLoginPacket`.
    pub struct Login {
        pub entity_id: i32,
        pub hardcore: bool,
        pub levels: List<Identifier>,
        pub max_players: VarInt,
        pub chunk_radius: VarInt,
        pub simulation_distance: VarInt,
        pub reduced_debug_info: bool,
        pub show_death_screen: bool,
        pub limited_crafting: bool,
        pub spawn: SpawnInfo,
        pub online_mode: bool,
        pub enforces_secure_chat: bool,
    }
}

packet! {
    /// `ClientboundChangeDifficultyPacket`.
    pub struct ChangeDifficulty {
        pub difficulty: Difficulty,
        pub locked: bool,
    }
}

bit_flags! {
    /// Flags of `ClientboundPlayerAbilitiesPacket`.
    Abilities { invulnerable = 1, flying = 2, can_fly = 4, instabuild = 8 }
}

packet! {
    /// `ClientboundPlayerAbilitiesPacket`.
    pub struct PlayerAbilities {
        pub flags: Abilities,
        pub flying_speed: f32,
        pub walking_speed: f32,
    }
}

packet! {
    /// `ClientboundContainerSetSlotPacket`.
    pub struct ContainerSetSlot {
        pub container_id: VarInt,
        pub state_id: VarInt,
        pub slot: i16,
        pub item: ItemStack,
    }
}

packet! {
    /// `ClientboundSetCursorItemPacket`: what the pointer holds, whatever the window.
    pub struct SetCursorItem {
        pub item: ItemStack,
    }
}

packet! {
    /// `ClientboundContainerSetDataPacket`: one value of the menu, such as the progress of a
    /// furnace.
    pub struct ContainerSetData {
        pub container_id: VarInt,
        pub id: i16,
        pub value: i16,
    }
}

/// An icon of a map (`MapDecoration`).
#[derive(Debug, Clone, PartialEq)]
pub struct MapIcon<'a> {
    /// In the `map_decoration_type` registry.
    pub kind: VarInt,
    pub x: u8,
    pub y: u8,
    /// Sixteenths of a turn.
    pub turn: u8,
    pub name: Option<TextComponentNbt<'a>>,
}

impl Encode for MapIcon<'_> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        self.kind.encode(out)?;
        out.extend([self.x, self.y, self.turn]);
        self.name.encode(out)
    }
}

impl<'a> Decode<'a> for MapIcon<'a> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        Ok(Self {
            kind: Decode::decode(reader)?,
            x: Decode::decode(reader)?,
            y: Decode::decode(reader)?,
            turn: Decode::decode(reader)?,
            name: Decode::decode(reader)?,
        })
    }
}

/// A rectangle of the colours of a map (`MapItemSavedData.MapPatch`), row after row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapPatch {
    pub width: u8,
    pub height: u8,
    pub x: u8,
    pub y: u8,
    pub colors: Vec<u8>,
}

/// `ClientboundMapItemDataPacket`.
#[derive(Debug, Clone, PartialEq)]
pub struct MapItemData<'a> {
    pub map: VarInt,
    pub scale: u8,
    pub locked: bool,
    /// All the icons, when they changed.
    pub icons: Option<List<MapIcon<'a>>>,
    /// The colours which changed. A width of 0 stands for none, so `None` has no other form.
    pub patch: Option<MapPatch>,
}

impl Encode for MapItemData<'_> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        self.map.encode(out)?;
        self.scale.encode(out)?;
        self.locked.encode(out)?;
        self.icons.encode(out)?;
        let Some(patch) = &self.patch else {
            out.push(0);
            return Ok(());
        };
        out.extend([patch.width, patch.height, patch.x, patch.y]);
        VarInt(patch.colors.len() as i32).encode(out)?;
        out.extend_from_slice(&patch.colors);
        Ok(())
    }
}

impl<'a> Decode<'a> for MapItemData<'a> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let map = Decode::decode(reader)?;
        let scale = Decode::decode(reader)?;
        let locked = Decode::decode(reader)?;
        let icons = Decode::decode(reader)?;
        let width = u8::decode(reader)?;
        let patch = if width == 0 {
            None
        } else {
            let [height, x, y] = [
                u8::decode(reader)?,
                u8::decode(reader)?,
                u8::decode(reader)?,
            ];
            let colors = List::<u8, 16384>::decode(reader)?.0;
            Some(MapPatch {
                width,
                height,
                x,
                y,
                colors,
            })
        };
        Ok(Self {
            map,
            scale,
            locked,
            icons,
            patch,
        })
    }
}

packet! {
    /// `ClientboundSetHeldSlotPacket`.
    pub struct SetHeldSlot {
        pub slot: VarInt,
    }
}

packet! {
    /// `ClientboundUpdateRecipesPacket`.
    pub struct UpdateRecipes {
        /// The items each `recipe_property_set` accepts, by item id: those of the smithing table
        /// only so far.
        pub item_sets: List<(Identifier, List<VarInt>)>,
        /// In the order of the buttons of the stonecutter.
        pub stonecutter_recipes: List<StonecutterRecipe>,
    }
}

/// `item_stack` in the `minecraft:slot_display` registry (`reports/registries.json`).
const ITEM_STACK_DISPLAY: i32 = 5;

/// One recipe of `SelectableRecipe.SingleInputSet`: what goes in, then the `SlotDisplay` of its
/// button, which shows the result.
#[derive(Debug, Clone, PartialEq)]
pub struct StonecutterRecipe {
    pub ingredient: Vec<Item>,
    pub result: ItemStack,
}

impl Encode for StonecutterRecipe {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        // `ByteBufCodecs.holderSet` of items listed one by one: their number plus one, 0 being a
        // tag.
        VarInt(self.ingredient.len() as i32 + 1).encode(out)?;
        for item in &self.ingredient {
            VarInt(item.id().into()).encode(out)?;
        }
        VarInt(ITEM_STACK_DISPLAY).encode(out)?;
        self.result.encode_template(out)
    }
}

impl<'a> Decode<'a> for StonecutterRecipe {
    /// Only what [`Encode`] writes: a tag or another display is refused.
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let count = reader.length(reader.remaining())?;
        let count = count.checked_sub(1).ok_or(Error::UnknownVariant(0))?;
        let mut ingredient = Vec::new();
        for _ in 0..count {
            ingredient.push(decode_item(reader)?);
        }
        let display = reader.var_int()?;
        if display != ITEM_STACK_DISPLAY {
            return Err(Error::UnknownVariant(display));
        }
        let result = ItemStack::read_template(reader)?;
        Ok(Self { ingredient, result })
    }
}

packet! {
    /// `ClientboundEntityEventPacket`. The entity ID is an `int`, not a VarInt. 24 to 28 give
    /// permission level 0 to 4.
    pub struct EntityEvent {
        pub entity_id: i32,
        pub event: i8,
    }
}

packet! {
    /// `RecipeBookSettings.TypeSettings`.
    pub struct BookSettings {
        pub open: bool,
        pub filtering: bool,
    }
}

packet! {
    /// `ClientboundRecipeBookSettingsPacket`.
    pub struct RecipeBookSettings {
        pub crafting: BookSettings,
        pub furnace: BookSettings,
        pub blast_furnace: BookSettings,
        pub smoker: BookSettings,
    }
}

packet! {
    /// `ClientboundRecipeBookAddPacket`.
    pub struct RecipeBookAdd {
        pub entries: RecipeEntries,
        pub replace: bool,
    }
}

/// The entries of [`RecipeBookAdd`], already written: the server only copies what
/// `cargo xtask vanilla` encoded of each `RecipeDisplayEntry`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RecipeEntries {
    pub count: i32,
    pub bytes: Vec<u8>,
}

impl RecipeEntries {
    /// `FLAG_NOTIFICATION`: a toast says that the recipe is new.
    pub const NOTIFICATION: u8 = 1;
    /// `FLAG_HIGHLIGHT`: the book shows it as new.
    pub const HIGHLIGHT: u8 = 2;

    /// Appends the entry of the display `id`: `body` is all that lies between it and the flags.
    pub fn push(&mut self, id: u16, body: &[u8], flags: u8) {
        self.count += 1;
        // A `VarInt` always fits.
        let _ = VarInt(id.into()).encode(&mut self.bytes);
        self.bytes.extend_from_slice(body);
        self.bytes.push(flags);
    }
}

impl Encode for RecipeEntries {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        VarInt(self.count).encode(out)?;
        out.extend_from_slice(&self.bytes);
        Ok(())
    }
}

impl<'a> Decode<'a> for RecipeEntries {
    /// The entries are not read one by one: they are all but the last byte of the packet,
    /// `replace`.
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        // No more entries than the bytes between the count and `replace`.
        let count = reader.length(reader.remaining().saturating_sub(2))?;
        let length = reader.remaining().saturating_sub(1);
        let bytes = reader.take(length)?.to_vec();
        Ok(Self {
            count: count as i32,
            bytes,
        })
    }
}

packet! {
    /// `ClientboundPlaceGhostRecipePacket`: the recipe to show in the grid of the window, as
    /// a `RecipeDisplay`, when items are missing.
    pub struct PlaceGhostRecipe<'a> {
        pub container_id: VarInt,
        pub display: Rest<'a, 1_048_576>,
    }
}

packet! {
    /// `ClientboundRecipeBookRemovePacket`: the displays which leave the book.
    pub struct RecipeBookRemove {
        pub recipes: List<VarInt>,
    }
}

packet! {
    /// `ClientboundCommandSuggestionsPacket.Entry`.
    pub struct Suggestion<'a> {
        pub text: McString<'a>,
        pub tooltip: Option<TextComponentNbt<'a>>,
    }
}

packet! {
    /// `ClientboundCommandSuggestionsPacket`: `length` units from `start` are replaced.
    pub struct CommandSuggestions<'a> {
        pub id: VarInt,
        pub start: VarInt,
        pub length: VarInt,
        pub suggestions: List<Suggestion<'a>>,
    }
}

packet! {
    /// `ClientboundDisguisedChatPacket`: a chat message no player signed.
    pub struct DisguisedChat<'a> {
        pub content: TextComponentNbt<'a>,
        /// Rank of the `chat_type` entry, plus one: 0 announces an inline one.
        pub chat_type: VarInt,
        pub name: TextComponentNbt<'a>,
        pub target_name: Option<TextComponentNbt<'a>>,
    }
}

/// `MessageSignature.Packed`: 0 then the signature, or its id in the client's cache plus
/// one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackedSignature {
    Full(Box<[u8; 256]>),
    Cached(u8),
}

impl Encode for PackedSignature {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        match self {
            Self::Full(signature) => {
                VarInt(0).encode(out)?;
                signature.encode(out)
            }
            Self::Cached(id) => VarInt(i32::from(*id) + 1).encode(out),
        }
    }
}

impl<'a> Decode<'a> for PackedSignature {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let id = reader.var_int()?;
        if id == 0 {
            return Ok(Self::Full(Box::new(Decode::decode(reader)?)));
        }
        let cached = u8::try_from(id.wrapping_sub(1));
        cached
            .map(Self::Cached)
            .map_err(|_| Error::UnknownVariant(id))
    }
}

packet! {
    /// `ClientboundPlayerChatPacket`: what a player said.
    pub struct PlayerChat<'a> {
        /// Counts the messages sent to this client.
        pub global_index: VarInt,
        pub sender: Uuid,
        /// Rank in the sender's signature chain, 0 when unsigned.
        pub index: VarInt,
        pub signature: Option<[u8; 256]>,
        pub content: McString<'a, 256>,
        pub timestamp: i64,
        pub salt: i64,
        /// The signatures the sender had seen: none without signatures.
        pub last_seen: List<PackedSignature, 20>,
        pub unsigned_content: Option<TextComponentNbt<'a>>,
        /// `FilterMask.Type`: 0 is pass through, the only one without text filtering.
        pub filter_mask: VarInt,
        /// Rank of the `chat_type` entry, plus one.
        pub chat_type: VarInt,
        pub name: TextComponentNbt<'a>,
        pub target_name: Option<TextComponentNbt<'a>>,
    }
}

packet! {
    /// `ClientboundSystemChatPacket`.
    pub struct SystemChat<'a> {
        pub content: TextComponentNbt<'a>,
        /// Shown above the action bar rather than in chat.
        pub overlay: bool,
    }
}

/// `world/entity/Relative`: one bit per relative component, x, y, z, yaw, pitch, velocity x, y, z,
/// velocity rotation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Relatives(pub u16);

impl Relatives {
    const MASK: u16 = 0x1ff;
}

impl Encode for Relatives {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        i32::from(self.0 & Self::MASK).encode(out)
    }
}

impl<'a> Decode<'a> for Relatives {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        // Vanilla ignores unknown bits.
        Ok(Self(i32::decode(reader)? as u16 & Self::MASK))
    }
}

packet! {
    /// `ClientboundPlayerPositionPacket` (`PositionMoveRotation`): the client answers with
    /// `accept_teleportation`.
    pub struct PlayerPosition {
        pub teleport_id: VarInt,
        pub position: Vec3,
        pub delta_movement: Vec3,
        pub y_rot: f32,
        pub x_rot: f32,
        pub relatives: Relatives,
    }
}

packet! {
    /// `ClientboundPlayerRotationPacket`: turns the player, who answers with a movement.
    pub struct PlayerRotation {
        pub y_rot: f32,
        pub relative_y: bool,
        pub x_rot: f32,
        pub relative_x: bool,
    }
}

packet! {
    /// The entity of [`PlayerLookAt`], and which of its anchors.
    pub struct LookedAt {
        pub entity_id: VarInt,
        pub anchor: VarInt,
    }
}

packet! {
    /// `ClientboundPlayerLookAtPacket`: has the player look at a point from one of its
    /// anchors, 0 for its feet and 1 for its eyes.
    pub struct PlayerLookAt {
        pub from: VarInt,
        pub position: Vec3,
        /// The client looks at this entity rather than at the point, if it has it.
        pub entity: Option<LookedAt>,
    }
}

packet! {
    /// `ClientboundBlockChangedAckPacket`: predictions up to this sequence are to be dropped.
    pub struct BlockChangedAck {
        pub sequence: VarInt,
    }
}

packet! {
    /// `ClientboundAwardStatsPacket`: the statistics which changed since the client last asked.
    pub struct AwardStats {
        pub stats: List<StatCount>,
    }
}

packet! {
    pub struct StatCount {
        /// Id in the `stat_type` registry.
        pub kind: VarInt,
        /// Id in the registry which the type counts.
        pub value: VarInt,
        pub count: VarInt,
    }
}

packet! {
    /// `ClientboundBlockDestructionPacket`: the cracks a player makes on a block.
    pub struct BlockDestruction {
        pub entity_id: VarInt,
        pub position: BlockPos,
        /// The stage, 0 to 9; anything else clears them.
        pub progress: u8,
    }
}

packet! {
    /// `ClientboundBlockEventPacket`: an event of a block, such as the lid of a chest.
    pub struct BlockEvent {
        pub position: BlockPos,
        pub action: u8,
        pub parameter: u8,
        /// The id in the block registry.
        pub block: VarInt,
    }
}

packet! {
    /// `ClientboundBlockUpdatePacket`: the state of a block.
    pub struct BlockUpdate {
        pub position: BlockPos,
        pub state: VarInt,
    }
}

packet! {
    /// `ClientboundSectionBlocksUpdatePacket`: several blocks of one section.
    pub struct SectionBlocksUpdate {
        /// `SectionPos.asLong`.
        pub section: i64,
        /// Each is the state shifted by 12, then `x << 8 | z << 4 | y` within the section.
        pub changes: List<VarLong>,
    }
}

wire_enum! {
    /// `SignTextSlot`: the side of a sign.
    SignSide: zero { Back, Front }
}

packet! {
    /// `ClientboundOpenBookPacket`: the book of the hand opens.
    pub struct OpenBook {
        pub hand: VarInt,
    }
}

packet! {
    /// `ClientboundOpenSignEditorPacket`.
    pub struct OpenSignEditor {
        pub position: BlockPos,
        pub side: SignSide,
    }
}

packet! {
    /// `ClientboundLevelEventPacket`: a sound or particle effect named by a number.
    pub struct LevelEvent {
        pub event: i32,
        pub position: BlockPos,
        pub data: i32,
        pub global: bool,
    }
}

packet! {
    /// `ClientboundSoundPacket`: a sound at a point.
    pub struct Sound {
        pub sound: SoundHolder,
        /// `SoundSource`.
        pub source: VarInt,
        /// The point, in eighths of a block.
        pub x: i32,
        pub y: i32,
        pub z: i32,
        pub volume: f32,
        pub pitch: f32,
        pub seed: i64,
    }
}

packet! {
    /// `ClientboundSoundEntityPacket`: a sound which goes with an entity.
    pub struct SoundEntity {
        pub sound: SoundHolder,
        /// `SoundSource`.
        pub source: VarInt,
        pub entity_id: VarInt,
        pub volume: f32,
        pub pitch: f32,
        pub seed: i64,
    }
}

packet! {
    /// `ClientboundDamageEventPacket`. The causes are entity ids plus one, 0 for none.
    pub struct DamageEvent {
        pub entity_id: VarInt,
        /// Number in the synced `damage_type` registry.
        pub source_type: VarInt,
        pub source_cause: VarInt,
        pub source_direct: VarInt,
        pub source_position: Option<Vec3>,
    }
}

packet! {
    /// `ClientboundLevelParticlesPacket`.
    pub struct LevelParticles {
        pub particle: Particle,
        pub override_limiter: bool,
        pub always_show: bool,
        pub x: f64,
        pub y: f64,
        pub z: f64,
        pub x_dist: f32,
        pub y_dist: f32,
        pub z_dist: f32,
        pub x_speed: f32,
        pub y_speed: f32,
        pub z_speed: f32,
        pub count: VarInt,
        /// 0 by default.
        pub randomization: VarInt,
    }
}

packet! {
    /// `ClientboundExplodePacket`.
    pub struct Explode {
        pub center: Vec3,
        pub radius: f32,
        pub block_count: i32,
        pub particle: Option<Particle>,
        pub sound: Option<SoundHolder>,
        pub block_particles: List<BlockParticle>,
    }
}

packet! {
    /// One of the particles thrown up where the blocks were, drawn as often as its weight.
    pub struct BlockParticle {
        pub particle: Particle,
        pub scaling: f32,
        pub speed: f32,
        pub weight: VarInt,
    }
}

packet! {
    /// `ClientboundHurtAnimationPacket`: the direction a hit comes from, in degrees from where
    /// the player hurt looks.
    pub struct HurtAnimation {
        pub entity_id: VarInt,
        pub yaw: f32,
    }
}

packet! {
    /// `ClientboundPlayerCombatKillPacket`: the death screen and its message.
    pub struct PlayerCombatKill<'a> {
        pub player_id: VarInt,
        pub message: TextComponentNbt<'a>,
    }
}

packet! {
    /// `ClientboundRespawnPacket`.
    pub struct Respawn {
        pub spawn: SpawnInfo,
        /// 1 keeps the attribute modifiers, 2 the entity data.
        pub data_to_keep: u8,
    }
}

packet! {
    /// `ClientboundServerDataPacket`.
    pub struct ServerData<'a> {
        pub motd: TextComponentNbt<'a>,
        pub icon: Option<ByteArray<'a>>,
    }
}

packet! {
    /// `ClientboundSetBorderCenterPacket`.
    pub struct SetBorderCenter {
        pub center_x: f64,
        pub center_z: f64,
    }
}

packet! {
    /// `ClientboundSetBorderLerpSizePacket`.
    pub struct SetBorderLerpSize {
        pub old_size: f64,
        pub new_size: f64,
        /// The ticks left.
        pub lerp_time: VarLong,
    }
}

packet! {
    /// `ClientboundSetBorderSizePacket`.
    pub struct SetBorderSize {
        pub size: f64,
    }
}

packet! {
    /// `ClientboundSetBorderWarningDelayPacket`.
    pub struct SetBorderWarningDelay {
        /// In ticks.
        pub warning_delay: VarInt,
    }
}

packet! {
    /// `ClientboundSetBorderWarningDistancePacket`.
    pub struct SetBorderWarningDistance {
        pub warning_blocks: VarInt,
    }
}

packet! {
    /// `ClientboundInitializeBorderPacket`.
    pub struct InitializeBorder {
        pub center_x: f64,
        pub center_z: f64,
        pub old_size: f64,
        pub new_size: f64,
        pub lerp_time: VarLong,
        pub absolute_max_size: VarInt,
        pub warning_blocks: VarInt,
        pub warning_time: VarInt,
    }
}

packet! {
    /// `ClockNetworkState`.
    pub struct ClockState {
        pub total_ticks: VarLong,
        pub partial_tick: f32,
        pub rate: f32,
    }
}

packet! {
    /// `ClientboundSetTimePacket`.
    pub struct SetTime {
        pub game_time: i64,
        /// By number in the synced `world_clock` registry.
        pub clocks: List<(VarInt, ClockState)>,
    }
}

packet! {
    /// `ClientboundSetDefaultSpawnPositionPacket` (`LevelData.RespawnData`).
    pub struct SetDefaultSpawnPosition {
        pub position: GlobalPos,
        pub yaw: f32,
        pub pitch: f32,
    }
}

/// `ClientboundGameEventPacket.Type`, transmitted on one byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameEventKind {
    NoRespawnBlockAvailable,
    StartRaining,
    StopRaining,
    ChangeGameMode,
    WinGame,
    DemoEvent,
    PlayArrowHitSound,
    RainLevelChange,
    ThunderLevelChange,
    PufferFishSting,
    GuardianElderEffect,
    ImmediateRespawn,
    LimitedCrafting,
    LevelChunksLoadStart,
}

const GAME_EVENTS: [GameEventKind; 14] = {
    use GameEventKind::*;
    [
        NoRespawnBlockAvailable,
        StartRaining,
        StopRaining,
        ChangeGameMode,
        WinGame,
        DemoEvent,
        PlayArrowHitSound,
        RainLevelChange,
        ThunderLevelChange,
        PufferFishSting,
        GuardianElderEffect,
        ImmediateRespawn,
        LimitedCrafting,
        LevelChunksLoadStart,
    ]
};

impl Encode for GameEventKind {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        (*self as u8).encode(out)
    }
}

impl<'a> Decode<'a> for GameEventKind {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        crate::common::strict(&GAME_EVENTS, u8::decode(reader)?.into())
    }
}

packet! {
    /// `ClientboundGameEventPacket`.
    pub struct GameEvent {
        pub event: GameEventKind,
        pub param: f32,
    }
}

packet! {
    /// `ClientboundTickingStatePacket`.
    pub struct TickingState {
        pub tick_rate: f32,
        pub frozen: bool,
    }
}

packet! {
    /// `ClientboundTickingStepPacket`.
    pub struct TickingStep {
        pub steps: VarInt,
    }
}

packet! {
    /// `ClientboundLowDiskSpaceWarningPacket`, with no fields.
    pub struct LowDiskSpaceWarning {}
}

packet! {
    /// `ClientboundSetChunkCacheCenterPacket`.
    pub struct SetChunkCacheCenter {
        pub x: VarInt,
        pub z: VarInt,
    }
}

packet! {
    /// `ClientboundChunkBatchStartPacket`, with no fields.
    pub struct ChunkBatchStart {}
}

packet! {
    /// `ClientboundChunkBatchFinishedPacket`.
    pub struct ChunkBatchFinished {
        pub batch_size: VarInt,
    }
}

packet! {
    /// `ClientboundForgetLevelChunkPacket`. `ChunkPos.pack` on a `long`: `z` goes first.
    pub struct ForgetLevelChunk {
        pub z: i32,
        pub x: i32,
    }
}

packet! {
    /// `ClientboundContainerClosePacket`.
    pub struct ContainerClose {
        pub container_id: VarInt,
    }
}

packet! {
    /// `ClientboundOpenScreenPacket`: the window, its menu type and its title.
    pub struct OpenScreen<'a> {
        pub container_id: VarInt,
        pub menu: VarInt,
        pub title: TextComponentNbt<'a>,
    }
}

/// `DisplayInfo`: what the screen shows of an advancement.
#[derive(Debug, Clone, PartialEq)]
pub struct AdvancementDisplay<'a> {
    pub title: TextComponentNbt<'a>,
    pub description: TextComponentNbt<'a>,
    pub icon: ItemTemplate,
    /// `AdvancementType`: task, challenge or goal.
    pub frame: VarInt,
    /// Whether a toast tells of it, and whether it stays unseen until it is done.
    pub toast: bool,
    pub hidden: bool,
    /// The texture behind the tab which it roots.
    pub background: Option<Identifier>,
}

/// The bits of the flags of [`AdvancementDisplay`].
const BACKGROUND: i32 = 1;
const TOAST: i32 = 2;
const HIDDEN: i32 = 4;

impl Encode for AdvancementDisplay<'_> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        self.title.encode(out)?;
        self.description.encode(out)?;
        self.icon.encode(out)?;
        self.frame.encode(out)?;
        let flag = |set: bool, bit| if set { bit } else { 0 };
        let flags = flag(self.background.is_some(), BACKGROUND)
            | flag(self.toast, TOAST)
            | flag(self.hidden, HIDDEN);
        flags.encode(out)?;
        match &self.background {
            Some(texture) => texture.encode(out),
            None => Ok(()),
        }
    }
}

impl<'a> Decode<'a> for AdvancementDisplay<'a> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let title = Decode::decode(reader)?;
        let description = Decode::decode(reader)?;
        let icon = Decode::decode(reader)?;
        let frame = Decode::decode(reader)?;
        let flags = i32::decode(reader)?;
        let background = (flags & BACKGROUND != 0)
            .then(|| Identifier::decode(reader))
            .transpose()?;
        Ok(Self {
            title,
            description,
            icon,
            frame,
            toast: flags & TOAST != 0,
            hidden: flags & HIDDEN != 0,
            background,
        })
    }
}

packet! {
    /// An advancement, and where it stands on the screen of its tab
    /// (`PositionedAdvancement`).
    pub struct AdvancementEntry<'a> {
        pub id: Identifier,
        pub parent: Option<Identifier>,
        pub display: Option<AdvancementDisplay<'a>>,
        /// Done when one criterion of each group is.
        pub requirements: List<List<McString<'a>>>,
        pub telemetry: bool,
        pub x: f32,
        pub y: f32,
    }
}

packet! {
    /// Each criterion of an advancement, with when it was met, in milliseconds.
    pub struct AdvancementProgress<'a> {
        pub id: Identifier,
        pub criteria: List<(McString<'a>, Option<i64>)>,
    }
}

packet! {
    /// `ClientboundUpdateAdvancementsPacket`: what the screen gains and loses.
    pub struct UpdateAdvancements<'a> {
        /// The screen forgets all it has first.
        pub reset: bool,
        pub added: List<AdvancementEntry<'a>>,
        pub removed: List<Identifier>,
        pub progress: List<AdvancementProgress<'a>>,
        /// `showAdvancements`.
        pub show: bool,
    }
}

packet! {
    /// `ItemCost`: an item of a price, and the components it must have.
    pub struct ItemCost {
        pub item: VarInt,
        pub count: VarInt,
        pub components: List<Component>,
    }
}

packet! {
    /// A `MerchantOffer` (`MerchantOffer.writeToStream`).
    pub struct MerchantOffer {
        pub buy: ItemCost,
        pub sell: ItemStack,
        pub buy_b: Option<ItemCost>,
        pub out_of_stock: bool,
        pub uses: i32,
        pub max_uses: i32,
        pub xp: i32,
        pub special_price: i32,
        pub price_multiplier: f32,
        pub demand: i32,
    }
}

packet! {
    /// `ClientboundMerchantOffersPacket`: the trades of the open merchant window.
    pub struct MerchantOffers {
        pub container_id: VarInt,
        pub offers: List<MerchantOffer>,
        pub level: VarInt,
        pub xp: VarInt,
        pub show_progress: bool,
        pub can_restock: bool,
    }
}

packet! {
    /// `ClientboundContainerSetContentPacket`.
    pub struct ContainerSetContent {
        pub container_id: VarInt,
        pub state_id: VarInt,
        pub items: List<ItemStack>,
        pub carried: ItemStack,
    }
}

packet! {
    /// `ClientboundSetHealthPacket`.
    pub struct SetHealth {
        pub health: f32,
        pub food: VarInt,
        pub saturation: f32,
    }
}

packet! {
    /// `ClientboundCooldownPacket`: the items of `group` cannot be used for `duration` ticks.
    pub struct Cooldown {
        pub group: Identifier,
        pub duration: VarInt,
    }
}

packet! {
    /// `ClientboundSetExperiencePacket`.
    pub struct SetExperience {
        pub progress: f32,
        pub level: VarInt,
        pub total: VarInt,
    }
}

packet! {
    /// `ClientboundSetTitleTextPacket`.
    pub struct SetTitleText<'a> {
        pub text: TextComponentNbt<'a>,
    }
}

packet! {
    /// `ClientboundSetSubtitleTextPacket`.
    pub struct SetSubtitleText<'a> {
        pub text: TextComponentNbt<'a>,
    }
}

packet! {
    /// `ClientboundSetActionBarTextPacket`.
    pub struct SetActionBarText<'a> {
        pub text: TextComponentNbt<'a>,
    }
}

packet! {
    /// `ClientboundClearTitlesPacket`.
    pub struct ClearTitles {
        /// The durations go back to those of the client.
        pub reset_times: bool,
    }
}

packet! {
    /// `ClientboundSetTitlesAnimationPacket`: in ticks.
    pub struct SetTitlesAnimation {
        pub fade_in: i32,
        pub stay: i32,
        pub fade_out: i32,
    }
}

/// `Holder<SoundEvent>`: a sound of the registry, or one given by its name.
#[derive(Debug, Clone, PartialEq)]
pub enum SoundHolder {
    /// Its id in the sound registry.
    Registered(i32),
    /// With the range it is heard from, `None` for one which grows with the volume.
    Named(Identifier, Option<f32>),
}

impl SoundHolder {
    /// The id in the sound registry, `None` for a sound given by its name.
    #[must_use]
    pub fn registered(&self) -> Option<i32> {
        match self {
            Self::Registered(id) => Some(*id),
            Self::Named(..) => None,
        }
    }
}

impl Encode for SoundHolder {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        match self {
            // The id plus one: 0 announces a name.
            Self::Registered(id) => VarInt(id.saturating_add(1)).encode(out),
            Self::Named(name, range) => {
                VarInt(0).encode(out)?;
                name.encode(out)?;
                range.encode(out)
            }
        }
    }
}

impl<'a> Decode<'a> for SoundHolder {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        match VarInt::decode(reader)?.0 {
            0 => Ok(Self::Named(
                Decode::decode(reader)?,
                Decode::decode(reader)?,
            )),
            id => Ok(Self::Registered(id.saturating_sub(1))),
        }
    }
}

/// `ClientboundStopSoundPacket`: the sounds to stop, of one source, of one name, both or all.
#[derive(Debug, Clone, PartialEq)]
pub struct StopSound {
    /// `SoundSource`.
    pub source: Option<VarInt>,
    pub name: Option<Identifier>,
}

impl Encode for StopSound {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        let flags = u8::from(self.source.is_some()) | u8::from(self.name.is_some()) << 1;
        flags.encode(out)?;
        if let Some(source) = self.source {
            source.encode(out)?;
        }
        match &self.name {
            Some(name) => name.encode(out),
            None => Ok(()),
        }
    }
}

impl<'a> Decode<'a> for StopSound {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let flags = u8::decode(reader)?;
        let source = (flags & 1 != 0).then(|| VarInt::decode(reader));
        let source = source.transpose()?;
        let name = (flags & 2 != 0).then(|| Identifier::decode(reader));
        Ok(Self {
            source,
            name: name.transpose()?,
        })
    }
}

packet! {
    /// What an objective looks like, in `ClientboundSetObjectivePacket`.
    pub struct ShownObjective<'a> {
        pub display: TextComponentNbt<'a>,
        /// `RenderType`: integers or hearts.
        pub render: VarInt,
        pub format: Option<ShownNumberFormat<'a>>,
    }
}

/// `NumberFormat`: blank (0) with nothing after, styled (1) with a style or fixed (2) with a
/// component.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShownNumberFormat<'a> {
    pub kind: VarInt,
    pub content: Option<TextComponentNbt<'a>>,
}

impl Encode for ShownNumberFormat<'_> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        self.kind.encode(out)?;
        match &self.content {
            Some(content) => content.encode(out),
            None => Ok(()),
        }
    }
}

impl<'a> Decode<'a> for ShownNumberFormat<'a> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let kind = VarInt::decode(reader)?;
        let content = (kind.0 != 0).then(|| TextComponentNbt::decode(reader));
        Ok(Self {
            kind,
            content: content.transpose()?,
        })
    }
}

/// `ClientboundSetObjectivePacket`.
#[derive(Debug, Clone, PartialEq)]
pub struct SetObjective<'a> {
    pub name: McString<'a>,
    /// Added (0), removed (1) or changed (2).
    pub change: u8,
    /// Absent when removed.
    pub shown: Option<ShownObjective<'a>>,
}

impl Encode for SetObjective<'_> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        self.name.encode(out)?;
        self.change.encode(out)?;
        match &self.shown {
            Some(shown) => shown.encode(out),
            None => Ok(()),
        }
    }
}

impl<'a> Decode<'a> for SetObjective<'a> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let name = McString::decode(reader)?;
        let change = u8::decode(reader)?;
        let shown = matches!(change, 0 | 2).then(|| ShownObjective::decode(reader));
        Ok(Self {
            name,
            change,
            shown: shown.transpose()?,
        })
    }
}

packet! {
    /// `ClientboundSetDisplayObjectivePacket`.
    pub struct SetDisplayObjective<'a> {
        /// `DisplaySlot`.
        pub slot: VarInt,
        /// Empty to show nothing.
        pub objective: McString<'a>,
    }
}

packet! {
    /// `ClientboundSetScorePacket`.
    pub struct SetScore<'a> {
        /// A player name, an entity's UUID or any name.
        pub owner: McString<'a>,
        pub objective: McString<'a>,
        pub score: VarInt,
        pub display: Option<TextComponentNbt<'a>>,
        pub format: Option<ShownNumberFormat<'a>>,
    }
}

packet! {
    /// `ClientboundResetScorePacket`.
    pub struct ResetScore<'a> {
        pub owner: McString<'a>,
        /// Absent for every objective.
        pub objective: Option<McString<'a>>,
    }
}

/// `ClientboundBossEventPacket`: the bar of a boss, by the id of the bar.
#[derive(Debug, Clone, PartialEq)]
pub struct BossEvent<'a> {
    pub id: Uuid,
    pub action: BossAction<'a>,
}

/// What [`BossEvent`] does, in the order of vanilla's `OperationType`.
#[derive(Debug, Clone, PartialEq)]
pub enum BossAction<'a> {
    Add {
        name: TextComponentNbt<'a>,
        progress: f32,
        /// `BossBarColor`.
        color: VarInt,
        /// `BossBarOverlay`.
        overlay: VarInt,
        /// 1 darkens the screen, 2 plays the music of a boss, 4 makes fog.
        flags: u8,
    },
    Remove,
    Progress(f32),
    Name(TextComponentNbt<'a>),
    Style {
        color: VarInt,
        overlay: VarInt,
    },
    Flags(u8),
}

impl Encode for BossEvent<'_> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        self.id.encode(out)?;
        match &self.action {
            BossAction::Add {
                name,
                progress,
                color,
                overlay,
                flags,
            } => {
                VarInt(0).encode(out)?;
                name.encode(out)?;
                progress.encode(out)?;
                color.encode(out)?;
                overlay.encode(out)?;
                flags.encode(out)
            }
            BossAction::Remove => VarInt(1).encode(out),
            BossAction::Progress(progress) => {
                VarInt(2).encode(out)?;
                progress.encode(out)
            }
            BossAction::Name(name) => {
                VarInt(3).encode(out)?;
                name.encode(out)
            }
            BossAction::Style { color, overlay } => {
                VarInt(4).encode(out)?;
                color.encode(out)?;
                overlay.encode(out)
            }
            BossAction::Flags(flags) => {
                VarInt(5).encode(out)?;
                flags.encode(out)
            }
        }
    }
}

impl<'a> Decode<'a> for BossEvent<'a> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let id = Uuid::decode(reader)?;
        let action = match reader.var_int()? {
            0 => BossAction::Add {
                name: Decode::decode(reader)?,
                progress: Decode::decode(reader)?,
                color: Decode::decode(reader)?,
                overlay: Decode::decode(reader)?,
                flags: Decode::decode(reader)?,
            },
            1 => BossAction::Remove,
            2 => BossAction::Progress(Decode::decode(reader)?),
            3 => BossAction::Name(Decode::decode(reader)?),
            4 => BossAction::Style {
                color: Decode::decode(reader)?,
                overlay: Decode::decode(reader)?,
            },
            5 => BossAction::Flags(Decode::decode(reader)?),
            other => return Err(Error::UnknownVariant(other)),
        };
        Ok(Self { id, action })
    }
}
