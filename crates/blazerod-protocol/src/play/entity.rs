//! Packets that show a player to others: player list, spawn, movement, data, animation, leave and
//! locator bar.

use std::borrow::Cow;

use blazerod_data::{Attribute, EntityType};

use super::clientbound::GameType;
use super::item::ItemStack;
use super::particle::Particle;
use super::types::{Angle, LpVec3, Vec3};
use crate::codec::write_length;
use crate::common::serverbound::MainHand;
use crate::common::{strict, wire_enum};
use crate::packet::packet;
use crate::profile::{PlayerName, Properties};
use crate::types::ByteArray;
use crate::{
    BlockPos, Decode, Encode, Error, Identifier, List, McString, Reader, TextComponentNbt, Uuid,
    VarInt,
};

wire_enum! {
    /// `world/entity/Pose`.
    Pose: zero {
        Standing, FallFlying, Sleeping, Swimming, SpinAttack, Crouching, LongJumping, Dying,
        Croaking, UsingTongue, Sitting, Roaring, Sniffing, Emerging, Digging, Sliding, Shooting,
        Inhaling
    }
}
wire_enum! {
    /// `InteractionHand`.
    Hand: zero { Main, Off }
}
wire_enum! {
    /// `SwingAnimationType`.
    SwingKind: zero { None, Whack, Stab }
}
wire_enum! {
    /// `AttributeModifier.Operation`.
    Operation: zero { AddValue, AddMultipliedBase, AddMultipliedTotal }
}
wire_enum! {
    /// `ClientboundTrackedWaypointPacket.Operation`.
    WaypointOperation: wrap { Track, Untrack, Update }
}

/// Entry of a built-in registry, by its number.
fn registry_entry<T>(id: i32, from_id: impl Fn(u16) -> Option<T>) -> Result<T, Error> {
    u16::try_from(id)
        .ok()
        .and_then(from_id)
        .ok_or(Error::UnknownRegistryId(id))
}

/// Type of an entity, by its number in `entity_type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityKind(pub EntityType);

impl Encode for EntityKind {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        VarInt(self.0.id().into()).encode(out)
    }
}

impl<'a> Decode<'a> for EntityKind {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        registry_entry(reader.var_int()?, EntityType::from_id).map(Self)
    }
}

/// Attribute, by its number in `attribute`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttributeKind(pub Attribute);

impl Encode for AttributeKind {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        VarInt(self.0.id().into()).encode(out)
    }
}

impl<'a> Decode<'a> for AttributeKind {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        registry_entry(reader.var_int()?, Attribute::from_id).map(Self)
    }
}

packet! {
    /// `RemoteChatSession.Data`: a player's chat session, with its profile key.
    pub struct ChatSession<'a> {
        pub session_id: Uuid,
        /// In milliseconds.
        pub expires_at: i64,
        /// X.509 `SubjectPublicKeyInfo`.
        pub public_key: ByteArray<'a, 512>,
        /// The signature of the services over the player, the expiry and the key.
        pub key_signature: ByteArray<'a, 4096>,
    }
}

/// Actions of a `player_info_update`, one bit each.
pub mod player_info {
    pub const ADD_PLAYER: u8 = 1;
    pub const INITIALIZE_CHAT: u8 = 2;
    pub const UPDATE_GAME_MODE: u8 = 4;
    pub const UPDATE_LISTED: u8 = 8;
    pub const UPDATE_LATENCY: u8 = 16;
    pub const UPDATE_DISPLAY_NAME: u8 = 32;
    pub const UPDATE_LIST_ORDER: u8 = 64;
    pub const UPDATE_HAT: u8 = 128;
}

/// A player in the list. Only the fields of the packet's actions are transmitted; the others keep
/// their default value on reading.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerInfo<'a> {
    pub id: Uuid,
    pub name: PlayerName<'a>,
    pub properties: Properties<'a>,
    pub game_mode: GameType,
    pub listed: bool,
    pub latency: i32,
    pub display_name: Option<TextComponentNbt<'a>>,
    pub list_order: i32,
    pub show_hat: bool,
    pub chat_session: Option<ChatSession<'a>>,
}

impl PlayerInfo<'_> {
    pub fn new(id: Uuid) -> Self {
        Self {
            id,
            name: McString(Cow::Borrowed("")),
            properties: Properties::default(),
            game_mode: GameType::Survival,
            listed: false,
            latency: 0,
            display_name: None,
            list_order: 0,
            show_hat: false,
            chat_session: None,
        }
    }
}

/// `ClientboundPlayerInfoUpdatePacket`.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerInfoUpdate<'a> {
    /// Combination of the constants of [`player_info`].
    pub actions: u8,
    pub players: Vec<PlayerInfo<'a>>,
}

impl Encode for PlayerInfoUpdate<'_> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        use player_info::*;
        let has = |action| self.actions & action != 0;
        self.actions.encode(out)?;
        write_length(out, self.players.len(), usize::MAX)?;
        for player in &self.players {
            player.id.encode(out)?;
            if has(ADD_PLAYER) {
                player.name.encode(out)?;
                player.properties.encode(out)?;
            }
            if has(INITIALIZE_CHAT) {
                player.chat_session.encode(out)?;
            }
            if has(UPDATE_GAME_MODE) {
                player.game_mode.encode(out)?;
            }
            if has(UPDATE_LISTED) {
                player.listed.encode(out)?;
            }
            if has(UPDATE_LATENCY) {
                VarInt(player.latency).encode(out)?;
            }
            if has(UPDATE_DISPLAY_NAME) {
                player.display_name.encode(out)?;
            }
            if has(UPDATE_LIST_ORDER) {
                VarInt(player.list_order).encode(out)?;
            }
            if has(UPDATE_HAT) {
                player.show_hat.encode(out)?;
            }
        }
        Ok(())
    }
}

impl<'a> Decode<'a> for PlayerInfoUpdate<'a> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        use player_info::*;
        let actions = u8::decode(reader)?;
        let has = |action| actions & action != 0;
        let count = reader.length(usize::MAX)?;
        // No reservation based on `count`: each entry consumes its UUID.
        let mut players = Vec::new();
        for _ in 0..count {
            let mut player = PlayerInfo::new(Uuid::decode(reader)?);
            if has(ADD_PLAYER) {
                player.name = Decode::decode(reader)?;
                player.properties = Decode::decode(reader)?;
            }
            if has(INITIALIZE_CHAT) {
                player.chat_session = Decode::decode(reader)?;
            }
            if has(UPDATE_GAME_MODE) {
                player.game_mode = Decode::decode(reader)?;
            }
            if has(UPDATE_LISTED) {
                player.listed = Decode::decode(reader)?;
            }
            if has(UPDATE_LATENCY) {
                player.latency = reader.var_int()?;
            }
            if has(UPDATE_DISPLAY_NAME) {
                player.display_name = Decode::decode(reader)?;
            }
            if has(UPDATE_LIST_ORDER) {
                player.list_order = reader.var_int()?;
            }
            if has(UPDATE_HAT) {
                player.show_hat = Decode::decode(reader)?;
            }
            players.push(player);
        }
        Ok(Self { actions, players })
    }
}

packet! {
    /// `ClientboundPlayerInfoRemovePacket`.
    pub struct PlayerInfoRemove {
        pub players: List<Uuid>,
    }
}

packet! {
    /// `ClientboundBundleDelimiterPacket`, with no fields: the packets between two delimiters are
    /// applied in the same client tick.
    pub struct BundleDelimiter {}
}

packet! {
    /// `ClientboundAddEntityPacket`. A player must be in the client's list before appearing.
    pub struct AddEntity {
        pub entity_id: VarInt,
        pub uuid: Uuid,
        pub kind: EntityKind,
        pub position: Vec3,
        pub movement: LpVec3,
        pub x_rot: Angle,
        pub y_rot: Angle,
        pub head_y_rot: Angle,
        pub data: VarInt,
    }
}

/// Value of a synced data item, with only the field types of a player and of an item on the ground. To add a type: a variant, its number
/// (`EntityDataSerializers`) and its two branches.
#[derive(Debug, Clone, PartialEq)]
pub enum EntityValue<'a> {
    Byte(i8),
    Int(i32),
    Float(f32),
    OptionalComponent(Option<TextComponentNbt<'a>>),
    ItemStack(ItemStack),
    Boolean(bool),
    BlockPos(BlockPos),
    OptionalBlockPos(Option<BlockPos>),
    /// Positive or zero integer, 0 on the wire for absence.
    OptionalUnsignedInt(Option<i32>),
    Pose(Pose),
    HumanoidArm(MainHand),
    /// The particles of the effects (`PARTICLES`).
    Particles(Vec<Particle>),
    /// The particle of an area effect cloud.
    Particle(Particle),
    /// The ID of an entry of the `cow_variant` registry.
    CowVariant(i32),
    /// The ID of an entry of the `cow_sound_variant` registry.
    CowSoundVariant(i32),
    /// The ID of a block state.
    BlockState(i32),
    /// A block state, or 0 for none.
    OptionalBlockState(i32),
    /// A way, by its number (`Direction.get3DDataValue`).
    Direction(i32),
    /// `Rotations`: three angles in degrees.
    Rotations([f32; 3]),
    /// The ID of an entry of the `painting_variant` registry.
    PaintingVariant(i32),
    /// `VillagerData`: the IDs of the villager type and profession, and the level.
    VillagerData {
        kind: i32,
        profession: i32,
        level: i32,
    },
    /// The ID of an entry of the `pig_variant` registry.
    PigVariant(i32),
    /// The ID of an entry of the `pig_sound_variant` registry.
    PigSoundVariant(i32),
    /// The ID of an entry of the `chicken_variant` registry.
    ChickenVariant(i32),
    /// The ID of an entry of the `chicken_sound_variant` registry.
    ChickenSoundVariant(i32),
}

impl Encode for EntityValue<'_> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        let serializer = match self {
            Self::Byte(_) => 0,
            Self::Int(_) => 1,
            Self::Float(_) => 3,
            Self::OptionalComponent(_) => 6,
            Self::ItemStack(_) => 7,
            Self::Rotations(_) => 9,
            Self::Boolean(_) => 8,
            Self::Particle(_) => 16,
            Self::Particles(_) => 17,
            Self::BlockPos(_) => 10,
            Self::OptionalBlockPos(_) => 11,
            Self::OptionalUnsignedInt(_) => 19,
            Self::Pose(_) => 20,
            Self::HumanoidArm(_) => 42,
            Self::CowVariant(_) => 23,
            Self::CowSoundVariant(_) => 24,
            Self::BlockState(_) => 14,
            Self::OptionalBlockState(_) => 15,
            Self::Direction(_) => 12,
            Self::PaintingVariant(_) => 34,
            Self::VillagerData { .. } => 18,
            Self::PigVariant(_) => 28,
            Self::PigSoundVariant(_) => 29,
            Self::ChickenVariant(_) => 30,
            Self::ChickenSoundVariant(_) => 31,
        };
        VarInt(serializer).encode(out)?;
        match self {
            Self::Byte(value) => value.encode(out),
            Self::Int(value) => VarInt(*value).encode(out),
            Self::Float(value) => value.encode(out),
            Self::OptionalComponent(value) => value.encode(out),
            Self::ItemStack(value) => value.encode(out),
            Self::Rotations(angles) => angles.iter().try_for_each(|a| a.encode(out)),
            Self::Boolean(value) => value.encode(out),
            Self::BlockPos(value) => value.encode(out),
            Self::OptionalBlockPos(value) => value.encode(out),
            Self::OptionalUnsignedInt(value) => {
                VarInt(value.map_or(0, |v| v.wrapping_add(1))).encode(out)
            }
            Self::Pose(value) => value.encode(out),
            Self::HumanoidArm(value) => value.encode(out),
            Self::CowVariant(id)
            | Self::CowSoundVariant(id)
            | Self::PigVariant(id)
            | Self::PigSoundVariant(id)
            | Self::ChickenVariant(id)
            | Self::ChickenSoundVariant(id)
            | Self::BlockState(id)
            | Self::OptionalBlockState(id)
            | Self::Direction(id) => VarInt(*id).encode(out),
            // A holder: zero announces an entry written in place.
            Self::PaintingVariant(id) => VarInt(id + 1).encode(out),
            Self::VillagerData {
                kind,
                profession,
                level,
            } => {
                VarInt(*kind).encode(out)?;
                VarInt(*profession).encode(out)?;
                VarInt(*level).encode(out)
            }
            Self::Particle(particle) => particle.encode(out),
            Self::Particles(particles) => {
                write_length(out, particles.len(), 128)?;
                particles.iter().try_for_each(|p| p.encode(out))
            }
        }
    }
}

impl<'a> Decode<'a> for EntityValue<'a> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        Ok(match reader.var_int()? {
            0 => Self::Byte(Decode::decode(reader)?),
            1 => Self::Int(reader.var_int()?),
            3 => Self::Float(Decode::decode(reader)?),
            6 => Self::OptionalComponent(Decode::decode(reader)?),
            7 => Self::ItemStack(Decode::decode(reader)?),
            9 => Self::Rotations([
                Decode::decode(reader)?,
                Decode::decode(reader)?,
                Decode::decode(reader)?,
            ]),
            8 => Self::Boolean(Decode::decode(reader)?),
            16 => Self::Particle(Decode::decode(reader)?),
            17 => Self::Particles(List::<Particle, 128>::decode(reader)?.0),
            10 => Self::BlockPos(Decode::decode(reader)?),
            11 => Self::OptionalBlockPos(Decode::decode(reader)?),
            19 => {
                let value = reader.var_int()?;
                Self::OptionalUnsignedInt((value != 0).then(|| value.wrapping_sub(1)))
            }
            20 => Self::Pose(Decode::decode(reader)?),
            12 => Self::Direction(reader.var_int()?),
            34 => Self::PaintingVariant(reader.var_int()?.wrapping_sub(1)),
            14 => Self::BlockState(reader.var_int()?),
            15 => Self::OptionalBlockState(reader.var_int()?),
            18 => Self::VillagerData {
                kind: reader.var_int()?,
                profession: reader.var_int()?,
                level: reader.var_int()?,
            },
            23 => Self::CowVariant(reader.var_int()?),
            24 => Self::CowSoundVariant(reader.var_int()?),
            28 => Self::PigVariant(reader.var_int()?),
            29 => Self::PigSoundVariant(reader.var_int()?),
            30 => Self::ChickenVariant(reader.var_int()?),
            31 => Self::ChickenSoundVariant(reader.var_int()?),
            42 => Self::HumanoidArm(Decode::decode(reader)?),
            id => return Err(Error::UnknownVariant(id)),
        })
    }
}

/// End of the data list, which is therefore not a field number.
const END_OF_DATA: u8 = 255;

/// `ClientboundSetEntityDataPacket`: pairs of field number and value.
#[derive(Debug, Clone, PartialEq)]
pub struct SetEntityData<'a> {
    pub entity_id: i32,
    pub values: Vec<(u8, EntityValue<'a>)>,
}

impl Encode for SetEntityData<'_> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        VarInt(self.entity_id).encode(out)?;
        for value in &self.values {
            if value.0 == END_OF_DATA {
                return Err(Error::UnknownVariant(END_OF_DATA.into()));
            }
            value.encode(out)?;
        }
        END_OF_DATA.encode(out)
    }
}

impl<'a> Decode<'a> for SetEntityData<'a> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let entity_id = reader.var_int()?;
        let mut values = Vec::new();
        loop {
            match u8::decode(reader)? {
                END_OF_DATA => return Ok(Self { entity_id, values }),
                index => values.push((index, Decode::decode(reader)?)),
            }
        }
    }
}

wire_enum! {
    /// `world/entity/EquipmentSlot`.
    EquipmentSlot: strict { MainHand, OffHand, Feet, Legs, Chest, Head, Body, Saddle }
}

/// Bit of the slot number that announces another slot after the stack.
const MORE_SLOTS: u8 = 0x80;

/// `ClientboundSetEquipmentPacket`: at least one slot, each one on a byte then its stack.
#[derive(Debug, Clone, PartialEq)]
pub struct SetEquipment {
    pub entity_id: VarInt,
    pub slots: Vec<(EquipmentSlot, ItemStack)>,
}

impl Encode for SetEquipment {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        self.entity_id.encode(out)?;
        if self.slots.is_empty() {
            // The format has no empty list.
            return Err(Error::UnexpectedEnd);
        }
        let mut slots = self.slots.iter().peekable();
        while let Some((slot, stack)) = slots.next() {
            let more = if slots.peek().is_some() {
                MORE_SLOTS
            } else {
                0
            };
            (*slot as u8 | more).encode(out)?;
            stack.encode(out)?;
        }
        Ok(())
    }
}

impl<'a> Decode<'a> for SetEquipment {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let entity_id = Decode::decode(reader)?;
        let mut slots = Vec::new();
        loop {
            let byte = u8::decode(reader)?;
            let slot = strict(&EquipmentSlot::ALL, (byte & !MORE_SLOTS).into())?;
            slots.push((slot, ItemStack::decode(reader)?));
            if byte & MORE_SLOTS == 0 {
                return Ok(Self { entity_id, slots });
            }
        }
    }
}

impl EquipmentSlot {
    /// In number order.
    pub const ALL: [Self; 8] = [
        Self::MainHand,
        Self::OffHand,
        Self::Feet,
        Self::Legs,
        Self::Chest,
        Self::Head,
        Self::Body,
        Self::Saddle,
    ];
}

packet! {
    /// `AttributeModifier`.
    pub struct Modifier {
        pub id: Identifier,
        pub amount: f64,
        pub operation: Operation,
    }
}

/// Bits of [`UpdateMobEffect::flags`].
pub const EFFECT_AMBIENT: u8 = 1;
pub const EFFECT_VISIBLE: u8 = 2;
pub const EFFECT_ICON: u8 = 4;
/// The client fades the effect in.
pub const EFFECT_BLEND: u8 = 8;

packet! {
    /// `ClientboundUpdateMobEffectPacket`.
    pub struct UpdateMobEffect {
        pub entity_id: VarInt,
        /// Number in the registry `mob_effect`.
        pub effect: VarInt,
        pub amplifier: VarInt,
        pub duration: VarInt,
        pub flags: u8,
    }
}

packet! {
    /// `ClientboundRemoveMobEffectPacket`.
    pub struct RemoveMobEffect {
        pub entity_id: VarInt,
        pub effect: VarInt,
    }
}

packet! {
    /// `ClientboundUpdateAttributesPacket.AttributeSnapshot`.
    pub struct AttributeSnapshot {
        pub attribute: AttributeKind,
        pub base: f64,
        pub modifiers: List<Modifier>,
    }
}

packet! {
    /// `ClientboundUpdateAttributesPacket`.
    pub struct UpdateAttributes {
        pub entity_id: VarInt,
        pub attributes: List<AttributeSnapshot, 128>,
    }
}

/// A step of a trajectory: absolute position and relative tick.
pub type PathStep = (Vec3, VarInt);

/// `PositionPath`.
#[derive(Debug, Clone, PartialEq)]
pub enum PositionPath {
    Linear(Vec3),
    /// Never empty: vanilla takes the last step as the arrival.
    Stepped {
        steps: Vec<PathStep>,
        start_immediately: bool,
    },
}

impl Encode for PositionPath {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        match self {
            Self::Linear(end) => {
                VarInt(0).encode(out)?;
                end.encode(out)
            }
            Self::Stepped {
                steps,
                start_immediately,
            } => {
                if steps.is_empty() {
                    return Err(Error::UnexpectedEnd);
                }
                VarInt(1).encode(out)?;
                write_length(out, steps.len(), usize::MAX)?;
                steps.iter().try_for_each(|step| step.encode(out))?;
                start_immediately.encode(out)
            }
        }
    }
}

impl<'a> Decode<'a> for PositionPath {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        // An unknown number counts as 0.
        if reader.var_int()? != 1 {
            return Vec3::decode(reader).map(Self::Linear);
        }
        let List(steps) = List::<PathStep>::decode(reader)?;
        if steps.is_empty() {
            return Err(Error::UnexpectedEnd);
        }
        Ok(Self::Stepped {
            steps,
            start_immediately: Decode::decode(reader)?,
        })
    }
}

packet! {
    /// `ClientboundEntityPositionSyncPacket`, angles in degrees.
    pub struct EntityPositionSync {
        pub entity_id: VarInt,
        pub path: PositionPath,
        pub y_rot: f32,
        pub x_rot: f32,
        pub head_y_rot: f32,
        pub on_ground: bool,
    }
}

/// Movement in 1/4096 of a block since the last sent position (`VecDeltaCodec`).
pub type Delta = [i16; 3];

/// The difference of the positions rounded like `Math.round`, or `None` if an axis does not fit in
/// 16 bits: `entity_position_sync` is then needed.
pub fn position_delta(base: Vec3, target: Vec3) -> Option<Delta> {
    // `Math.round`: to the nearest, halves up.
    let fixed = |v: f64| {
        let scaled = v * 4096.0;
        let floor = scaled.floor();
        (floor + f64::from(u8::from(scaled - floor >= 0.5))) as i64
    };
    let axis = |from, to| i16::try_from(fixed(to).saturating_sub(fixed(from))).ok();
    Some([
        axis(base.x, target.x)?,
        axis(base.y, target.y)?,
        axis(base.z, target.z)?,
    ])
}

/// A step of a [`VecDelta`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeltaStep {
    pub ticks: i32,
    pub delta: Delta,
}

/// `VecDelta`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VecDelta {
    Linear(Delta),
    /// Never empty: the step count 0 designates [`VecDelta::Linear`].
    Stepped {
        start_immediately: bool,
        steps: Vec<DeltaStep>,
    },
}

/// Bytes of the smallest step: a VarInt and three `short`.
const MIN_STEP_BYTES: usize = 7;

fn encode_delta(delta: Delta, out: &mut Vec<u8>) -> Result<(), Error> {
    delta.iter().try_for_each(|axis| axis.encode(out))
}

fn decode_delta(reader: &mut Reader) -> Result<Delta, Error> {
    Ok([
        i16::decode(reader)?,
        i16::decode(reader)?,
        i16::decode(reader)?,
    ])
}

/// `entityId`, then the properties (on ground, step count), then the movement.
fn encode_movement(
    out: &mut Vec<u8>,
    entity_id: i32,
    on_ground: bool,
    delta: &VecDelta,
) -> Result<(), Error> {
    VarInt(entity_id).encode(out)?;
    let count = match delta {
        VecDelta::Linear(_) => 0,
        VecDelta::Stepped { steps, .. } if steps.is_empty() => return Err(Error::UnexpectedEnd),
        VecDelta::Stepped { steps, .. } => steps.len(),
    };
    let count = i32::try_from(count)
        .ok()
        .filter(|&n| n <= i32::MAX >> 1)
        .ok_or(Error::TooLong {
            len: count,
            max: (i32::MAX >> 1) as usize,
        })?;
    VarInt(count << 1 | i32::from(on_ground)).encode(out)?;
    match delta {
        VecDelta::Linear(delta) => encode_delta(*delta, out),
        VecDelta::Stepped {
            start_immediately,
            steps,
        } => {
            start_immediately.encode(out)?;
            steps.iter().try_for_each(|step| {
                VarInt(step.ticks).encode(out)?;
                encode_delta(step.delta, out)
            })
        }
    }
}

fn decode_movement(reader: &mut Reader) -> Result<(i32, bool, VecDelta), Error> {
    let entity_id = reader.var_int()?;
    let properties = reader.var_int()? as u32;
    let on_ground = properties & 1 != 0;
    let count = (properties >> 1) as usize;
    if count == 0 {
        return Ok((
            entity_id,
            on_ground,
            VecDelta::Linear(decode_delta(reader)?),
        ));
    }
    let start_immediately = bool::decode(reader)?;
    crate::codec::check_length(count, reader.remaining() / MIN_STEP_BYTES)?;
    let steps = (0..count)
        .map(|_| {
            Ok(DeltaStep {
                ticks: reader.var_int()?,
                delta: decode_delta(reader)?,
            })
        })
        .collect::<Result<_, _>>()?;
    let delta = VecDelta::Stepped {
        start_immediately,
        steps,
    };
    Ok((entity_id, on_ground, delta))
}

/// `ClientboundMoveEntityPacket.Pos`.
#[derive(Debug, Clone, PartialEq)]
pub struct MoveEntityPos {
    pub entity_id: i32,
    pub delta: VecDelta,
    pub on_ground: bool,
}

impl Encode for MoveEntityPos {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        encode_movement(out, self.entity_id, self.on_ground, &self.delta)
    }
}

impl<'a> Decode<'a> for MoveEntityPos {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let (entity_id, on_ground, delta) = decode_movement(reader)?;
        Ok(Self {
            entity_id,
            delta,
            on_ground,
        })
    }
}

/// `ClientboundMoveEntityPacket.PosRot`.
#[derive(Debug, Clone, PartialEq)]
pub struct MoveEntityPosRot {
    pub entity_id: i32,
    pub delta: VecDelta,
    pub y_rot: Angle,
    pub x_rot: Angle,
    pub on_ground: bool,
}

impl Encode for MoveEntityPosRot {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        encode_movement(out, self.entity_id, self.on_ground, &self.delta)?;
        self.y_rot.encode(out)?;
        self.x_rot.encode(out)
    }
}

impl<'a> Decode<'a> for MoveEntityPosRot {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let (entity_id, on_ground, delta) = decode_movement(reader)?;
        Ok(Self {
            entity_id,
            delta,
            y_rot: Decode::decode(reader)?,
            x_rot: Decode::decode(reader)?,
            on_ground,
        })
    }
}

packet! {
    /// `ClientboundMoveEntityPacket.Rot`.
    pub struct MoveEntityRot {
        pub entity_id: VarInt,
        pub on_ground: bool,
        pub y_rot: Angle,
        pub x_rot: Angle,
    }
}

packet! {
    /// `ClientboundRotateHeadPacket`.
    pub struct RotateHead {
        pub entity_id: VarInt,
        pub head_y_rot: Angle,
    }
}

packet! {
    /// `ClientboundAddEntityMotionPacket`: a push added to what the client moves with.
    pub struct AddEntityMotion {
        pub entity_id: VarInt,
        pub impulse: LpVec3,
    }
}

packet! {
    /// `ClientboundSetEntityMotionPacket`.
    pub struct SetEntityMotion {
        pub entity_id: VarInt,
        pub movement: LpVec3,
    }
}

packet! {
    /// `ClientboundAnimatePacket`: waking up and critical hits.
    pub struct Animate {
        pub entity_id: VarInt,
        pub action: u8,
    }
}

packet! {
    /// `ClientboundSwingAnimationPacket`.
    pub struct SwingAnimation {
        pub entity_id: VarInt,
        pub hand: Hand,
        pub kind: SwingKind,
        pub duration: VarInt,
    }
}

packet! {
    /// `ClientboundSetPassengersPacket`: all who sit on the vehicle, the first of them first.
    pub struct SetPassengers {
        pub vehicle: VarInt,
        pub passengers: List<VarInt>,
    }
}

packet! {
    /// `ClientboundMoveVehiclePacket`: where a vehicle is, for the client which steers it wrong.
    pub struct MoveVehicle {
        pub x: f64,
        pub y: f64,
        pub z: f64,
        pub y_rot: f32,
        pub x_rot: f32,
    }
}

packet! {
    /// `ClientboundRemoveEntitiesPacket`.
    pub struct RemoveEntities {
        pub entity_ids: List<VarInt>,
    }
}

packet! {
    /// `ClientboundTakeItemEntityPacket`: an item flies to the player who took it.
    pub struct TakeItemEntity {
        pub item_id: VarInt,
        pub player_id: VarInt,
        pub amount: VarInt,
    }
}

/// What the locator bar knows about a player (`TrackedWaypoint.Type`).
#[derive(Debug, Clone, PartialEq)]
pub enum WaypointPosition {
    Empty,
    Block {
        x: i32,
        y: i32,
        z: i32,
    },
    Chunk {
        x: i32,
        z: i32,
    },
    /// Direction in radians.
    Azimuth(f32),
}

impl Encode for WaypointPosition {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        match *self {
            Self::Empty => VarInt(0).encode(out),
            Self::Block { x, y, z } => [1, x, y, z].iter().try_for_each(|&v| VarInt(v).encode(out)),
            Self::Chunk { x, z } => [2, x, z].iter().try_for_each(|&v| VarInt(v).encode(out)),
            Self::Azimuth(angle) => {
                VarInt(3).encode(out)?;
                angle.encode(out)
            }
        }
    }
}

impl<'a> Decode<'a> for WaypointPosition {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        Ok(match reader.var_int()? {
            0 => Self::Empty,
            1 => Self::Block {
                x: reader.var_int()?,
                y: reader.var_int()?,
                z: reader.var_int()?,
            },
            2 => Self::Chunk {
                x: reader.var_int()?,
                z: reader.var_int()?,
            },
            3 => Self::Azimuth(Decode::decode(reader)?),
            id => return Err(Error::UnknownVariant(id)),
        })
    }
}

/// Vanilla's `Either<UUID, String>`: true for a UUID.
#[derive(Debug, Clone, PartialEq)]
pub enum WaypointId<'a> {
    Entity(Uuid),
    Name(McString<'a>),
}

impl Encode for WaypointId<'_> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        match self {
            Self::Entity(id) => {
                true.encode(out)?;
                id.encode(out)
            }
            Self::Name(name) => {
                false.encode(out)?;
                name.encode(out)
            }
        }
    }
}

impl<'a> Decode<'a> for WaypointId<'a> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        Ok(if bool::decode(reader)? {
            Self::Entity(Decode::decode(reader)?)
        } else {
            Self::Name(Decode::decode(reader)?)
        })
    }
}

packet! {
    /// `ClientboundTrackedWaypointPacket`.
    pub struct Waypoint<'a> {
        pub operation: WaypointOperation,
        pub id: WaypointId<'a>,
        /// Icon style, `minecraft:default` unless configured.
        pub style: Identifier,
        /// Red, green, blue.
        pub color: Option<[u8; 3]>,
        pub position: WaypointPosition,
    }
}

#[cfg(test)]
mod value_tests {
    use super::EntityValue;
    use crate::codec::{Decode, Encode, Reader};

    /// Vanilla's numbers and names (`xtask/java/EntitySerializers.java`).
    const SERIALIZERS: &str = include_str!("entity/serializers.txt");
    /// How many of them this enum holds.
    const HELD: usize = 24;

    /// Vanilla's name of the serializer of `value`. A new variant gets its line here.
    fn name(value: &EntityValue) -> &'static str {
        match value {
            EntityValue::Byte(_) => "BYTE",
            EntityValue::Int(_) => "INT",
            EntityValue::Float(_) => "FLOAT",
            EntityValue::OptionalComponent(_) => "OPTIONAL_COMPONENT",
            EntityValue::ItemStack(_) => "ITEM_STACK",
            EntityValue::Rotations(_) => "ROTATIONS",
            EntityValue::Boolean(_) => "BOOLEAN",
            EntityValue::BlockPos(_) => "BLOCK_POS",
            EntityValue::OptionalBlockPos(_) => "OPTIONAL_BLOCK_POS",
            EntityValue::OptionalUnsignedInt(_) => "OPTIONAL_UNSIGNED_INT",
            EntityValue::Pose(_) => "POSE",
            EntityValue::HumanoidArm(_) => "HUMANOID_ARM",
            EntityValue::Particles(_) => "PARTICLES",
            EntityValue::Particle(_) => "PARTICLE",
            EntityValue::CowVariant(_) => "COW_VARIANT",
            EntityValue::CowSoundVariant(_) => "COW_SOUND_VARIANT",
            EntityValue::BlockState(_) => "BLOCK_STATE",
            EntityValue::OptionalBlockState(_) => "OPTIONAL_BLOCK_STATE",
            EntityValue::Direction(_) => "DIRECTION",
            EntityValue::PaintingVariant(_) => "PAINTING_VARIANT",
            EntityValue::VillagerData { .. } => "VILLAGER_DATA",
            EntityValue::PigVariant(_) => "PIG_VARIANT",
            EntityValue::PigSoundVariant(_) => "PIG_SOUND_VARIANT",
            EntityValue::ChickenVariant(_) => "CHICKEN_VARIANT",
            EntityValue::ChickenSoundVariant(_) => "CHICKEN_SOUND_VARIANT",
        }
    }

    #[test]
    fn every_value_goes_by_the_number_vanilla_gives_its_serializer() {
        let mut held = 0;
        for line in SERIALIZERS.lines() {
            let (number, expected) = line.split_once(' ').expect("a number and a name");
            let number: u8 = number.parse().expect("a number");
            // Every value can be read from zeros.
            let mut bytes = vec![number];
            bytes.resize(64, 0);
            let Ok(value) = EntityValue::decode(&mut Reader::new(&bytes)) else {
                continue;
            };
            assert_eq!(name(&value), expected, "read from {number}");
            let mut out = Vec::new();
            value.encode(&mut out).expect("written");
            assert_eq!(out[0], number, "{expected} written");
            held += 1;
        }
        assert_eq!(held, HELD);
    }

    #[test]
    fn a_painting_is_sent_as_a_holder_of_the_registry() {
        let mut out = Vec::new();
        EntityValue::PaintingVariant(3)
            .encode(&mut out)
            .expect("written");
        // One past the entry: nothing announces one written in place.
        assert_eq!(out, [34, 4]);
        let read = EntityValue::decode(&mut Reader::new(&out)).expect("read");
        assert_eq!(read, EntityValue::PaintingVariant(3));
    }
}
