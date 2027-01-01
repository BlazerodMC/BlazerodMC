//! Brigadier's argument types.

use blazerod_data::recipes::book_index;
use blazerod_data::synced::{
    DAMAGE_TYPE, ENCHANTMENT, TAGS, TIMELINE, WORLD_CLOCK, WORLDGEN_BIOME,
};
use blazerod_data::{
    Attribute, CommandArgumentType, EntityType, MobEffect, POI_KINDS, PoiKind, Registry,
    STRUCTURE_TAGS, WORLDGEN,
};
use blazerod_nbt::write_network;
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_protocol::Identifier;
use blazerod_protocol::commands::{Argument, Bounds, EntityFlags};
use blazerod_protocol::play::particle::Particle;
use blazerod_text::Arg;
use blazerod_text::Text;
use blazerod_world::save::GameType;
use blazerod_worldgen::mth;

use super::block::{self, BlockInput, BlockPredicate};
use super::item::{self, ItemInput, ItemPredicate};
use super::nbt_path::NbtPath;
use super::particle;
use super::reader::{Reader, SyntaxError};
use super::selector::{self, Selector};
use crate::MAX_KEPT_DEPTH;

const MAX_MESSAGE: usize = 256;
const RECIPES: &str = "minecraft:recipe";
const ADVANCEMENTS: &str = "minecraft:advancement";
const MOB_EFFECTS: &str = "minecraft:mob_effect";

/// `TimeArgument.UNITS`: no unit means ticks.
pub(super) const TIME_UNITS: [(&str, i32); 4] = [("d", 24_000), ("s", 20), ("t", 1), ("", 1)];

/// Type of an argument. A missing bound is the type's own; floating point numbers are
/// always finite.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ArgumentType {
    Bool,
    Integer(Bounds<i32>),
    Long(Bounds<i64>),
    Float(Bounds<f32>),
    Double(Bounds<f64>),
    Word,
    /// A `Word` which the server is asked to complete with the tags of the targets.
    TagName,
    QuotedString,
    GreedyString,
    /// The criterion after an advancement: the server suggests those of that one.
    AdvancementCriterion,
    /// `MessageArgument`: the rest of the line, 256 units at most. Selectors in it are not
    /// resolved yet.
    Message,
    /// `GameModeArgument`.
    GameMode,
    /// `EntityArgument`.
    Entity(EntityFlags),
    /// `ItemArgument`.
    Item,
    /// `ItemPredicateArgument`.
    ItemPredicate,
    /// `BlockPosArgument`: whole coordinates, or parts of them after `~` and `^`.
    BlockPos,
    /// `ColumnPosArgument`: the column of a block, read as a [`Value::BlockPos`] on the
    /// ground of the source.
    ColumnPos,
    /// `BlockStateArgument`.
    BlockState,
    /// `BlockPredicateArgument`.
    BlockPredicate,
    /// `ResourceOrTagArgument` of the effects, of which there is no tag.
    Effect,
    /// `TimeArgument`: ticks, from the unit `d`, `s` or `t`, at least the given ones.
    Time(Option<i32>),
    /// The rate of `tick rate`: a float from 1 to 10000, with 20 suggested.
    TickRate,
    /// A `TimeArgument` of a tick at least, with these suggested.
    TickTime(&'static [&'static str]),
    /// `Vec2Argument`: two coordinates of the ground.
    Vec2,
    /// `RotationArgument`: the yaw, then the pitch.
    Rotation,
    /// `Vec3Argument`.
    Vec3,
    /// `ResourceArgument` of the entity types, which suggests those to summon.
    EntityType,
    /// `CompoundTagArgument`.
    Compound,
    /// `EntityAnchorArgument`: `eyes` or `feet`.
    Anchor,
    /// `SwizzleArgument`: some of the axes `x`, `y` and `z`.
    Swizzle,
    /// `OperationArgument`, of `scoreboard players operation`.
    Operation,
    /// `StyleArgument`: a compound of the style fields of a component.
    Style,
    /// `DimensionArgument`: an identifier, checked by the command.
    Dimension,
    /// `ObjectiveArgument`: a word, the command looks for it.
    Objective,
    /// `ObjectiveArgument` of a trigger, completed by the server.
    TriggerObjective(Offer),
    /// `ObjectiveCriteriaArgument`: the criteria of [`crate::game::CRITERIA`] are served.
    Criterion,
    /// `ScoreboardSlotArgument`.
    ScoreboardSlot,
    /// `ScoreHolderArgument`, of one holder or of several: a selector, a name or `*`.
    ScoreHolder {
        multiple: bool,
    },
    /// `ComponentArgument`: a text in SNBT.
    Component,
    /// `ResourceArgument` of the enchantments.
    Enchantment,
    /// `ResourceArgument` of the recipes which can be learned.
    Recipe,
    Advancement,
    /// An attribute of the registry.
    Attribute,
    /// `IdentifierArgument`, as written.
    Identifier,
    /// The same for a modifier, which the server is asked to complete.
    Modifier,
    /// A damage type of the registry.
    DamageType,
    /// `ResourceArgument` of the world clocks and of the timelines.
    Clock,
    Timeline,
    /// `Vec3Argument` without the move to the middle of a block: a distance on each axis.
    Offset,
    /// `ParticleArgument`: the name of a particle, then the data of those which have some.
    Particle,
    /// `IdentifierArgument` of a sound, which the client suggests.
    Sound,
    /// `IdentifierArgument` of a time marker.
    TimeMarker,
    /// `RangeArgument.intRange`: `1..6`, `..6`, `6..` or `6`.
    IntRange,
    /// `IdentifierArgument` of a random sequence.
    Sequence,
    /// `ResourceOrTagArgument` of the biomes.
    Biome,
    Structure,
    /// `ResourceOrTagArgument` of the types of point of interest.
    PointOfInterest,
    /// `GameProfileArgument`: a name or a selector of players.
    GameProfile(Offer),
    /// `NbtPathArgument`.
    NbtPath,
    /// `NbtTagArgument`.
    Nbt,
    /// An id of the command storage, which the server completes.
    Storage,
}

/// What a [`ArgumentType::GameProfile`] completes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// The argument's own suggestions: selectors and who is online.
    Online,
    /// Those a command registers: operators, players online who are not, the whitelist and
    /// players online who are not in it.
    Ops,
    NonOps,
    Listed,
    Unlisted,
    /// Who is banned, and the addresses which are.
    Banned,
    BannedIps,
    /// The random sequences which exist, of [`ArgumentType::Sequence`].
    Sequences,
    /// The triggers which the player who asks may use.
    Triggers,
    /// Every trigger objective: vanilla leaves out those every target has enabled.
    AllTriggers,
    /// The ids of the command storage which hold something.
    Storage,
}

/// The names of `GameType`, in its order.
pub(super) const GAME_MODES: [(&str, GameType); 4] = [
    ("survival", GameType::Survival),
    ("creative", GameType::Creative),
    ("adventure", GameType::Adventure),
    ("spectator", GameType::Spectator),
];

/// `MIN_TICKRATE` and `MAX_TICKRATE`.
const TICK_RATES: Bounds<f32> = Bounds {
    min: Some(1.0),
    max: Some(10000.0),
};

/// Value of an argument.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    Integer(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    String(String),
    GameMode(GameType),
    Selector(Box<Selector>),
    Item(Box<ItemInput>),
    ItemPredicate(ItemPredicate),
    /// The position itself for who runs the command, then the block which holds it.
    BlockPos(Vec3),
    Block(Box<BlockInput>),
    Filter(Box<BlockPredicate>),
    Effect(MobEffect),
    Vec2(Vec2),
    /// The yaw and the pitch, each with whether it is relative.
    Rotation([(bool, f64); 2]),
    Vec3(Vec3),
    EntityType(EntityType),
    Compound(Box<Compound>),
    /// Whether the anchor is the eyes.
    Anchor(bool),
    /// Which of `x`, `y` and `z` are named.
    Axes([bool; 3]),
    /// The fields of a style, as a component writes them.
    Style(Box<Compound>),
    Dimension(String),
    Component(Box<Text>),
    Particle(Box<Particle>),
    /// The rank of an enchantment in its registry.
    Enchantment(usize),
    /// The index of a recipe in `recipes::BOOK`.
    Recipe(u16),
    /// The name of an advancement, which the game looks up in its tree.
    Advancement(String),
    DamageType(usize),
    Attribute(usize),
    /// The bounds of a range, a missing one being open. At least one is there.
    IntRange(Option<i32>, Option<i32>),
    /// The ranks of a world clock and of a timeline in their registries.
    Clock(usize),
    Timeline(usize),
    /// A biome or a tag of biomes: as vanilla writes it, and the biomes it names.
    Biomes {
        asked: String,
        ids: Vec<u16>,
    },
    /// A structure or a tag of structures, as asked.
    Structures {
        asked: String,
        names: Vec<&'static str>,
    },
    /// A type of point of interest or a tag of them, as asked.
    Points {
        asked: String,
        kinds: Vec<&'static PoiKind>,
    },
    NbtPath(Box<NbtPath>),
    Nbt(Box<Tag>),
}

/// What [`ArgumentType::Vec2`] reads, to be placed by who runs the command.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Vec2 {
    /// `x` and `z`, each with whether it is relative (`~`).
    World([(bool, f64); 2]),
    /// `^left ^forwards`.
    Local([f64; 2]),
}

impl Vec2 {
    /// `Vec2Argument.getVec2`: `x` and `z` as floats, for a source at `at` which looks `yaw`
    /// degrees around.
    #[allow(clippy::cast_possible_truncation)]
    #[must_use]
    pub fn place(self, at: [f64; 2], yaw: f32) -> [f32; 2] {
        let placed = match self {
            Self::World(both) => std::array::from_fn(|axis| {
                let (relative, value) = both[axis];
                if relative { value + at[axis] } else { value }
            }),
            Self::Local([left, forwards]) => {
                let turned = (yaw + 90.0) * (std::f32::consts::PI / 180.0);
                let cos = f64::from(mth::cos(turned));
                let sin = f64::from(mth::sin(turned));
                [
                    at[0] + (cos * forwards + sin * left),
                    at[1] + (sin * forwards - cos * left),
                ]
            }
        };
        placed.map(|at: f64| at as f32)
    }
}

/// What [`ArgumentType::Vec3`] reads, to be placed by who runs the command.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Vec3 {
    /// `x`, `y` and `z`, each with whether it is relative.
    World([(bool, f64); 3]),
    /// `^left ^up ^forwards`.
    Local([f64; 3]),
}

impl Vec3 {
    /// `Coordinates.getPosition`, for a source at `at` which looks `pitch` degrees down and
    /// `yaw` degrees around.
    #[must_use]
    pub fn place(self, at: [f64; 3], [pitch, yaw]: [f32; 2]) -> [f64; 3] {
        match self {
            Self::World(all) => std::array::from_fn(|axis| {
                let (relative, value) = all[axis];
                if relative { value + at[axis] } else { value }
            }),
            Self::Local([left, up, forwards]) => {
                let radians = std::f32::consts::PI / 180.0;
                let turned = (yaw + 90.0) * radians;
                let (cos, sin) = (mth::cos(turned), mth::sin(turned));
                let toward = |pitch: f32| {
                    let (flat, high) = (mth::cos(pitch), mth::sin(pitch));
                    [cos * flat, high, sin * flat].map(f64::from)
                };
                let ahead = toward(-pitch * radians);
                let above = toward((-pitch + 90.0) * radians);
                let aside: [f64; 3] = std::array::from_fn(|axis| {
                    let (next, last) = ((axis + 1) % 3, (axis + 2) % 3);
                    -(ahead[next] * above[last] - ahead[last] * above[next])
                });
                std::array::from_fn(|axis| {
                    at[axis] + (ahead[axis] * forwards + above[axis] * up + aside[axis] * left)
                })
            }
        }
    }
}

/// What parsing keeps: a word or the rest of the line is only copied on demand.
#[derive(Debug)]
pub(super) enum Raw {
    Value(Value),
    Slice,
}

impl ArgumentType {
    /// `allow_selectors`: `COMMANDS_ENTITY_SELECTORS`, of level 2.
    pub(super) fn parse(
        self,
        reader: &mut Reader,
        allow_selectors: bool,
    ) -> Result<Raw, SyntaxError> {
        // The reader's messages say `int`, the bound messages say `integer`.
        macro_rules! number {
            ($bounds:ident, $type:ty, $read:literal, $name:literal) => {{
                let start = reader.cursor;
                let found: $type = reader.number(
                    concat!("parsing.", $read, ".expected"),
                    concat!("parsing.", $read, ".invalid"),
                )?;
                let limits = (
                    $bounds.min.unwrap_or(<$type>::MIN),
                    $bounds.max.unwrap_or(<$type>::MAX),
                );
                let keys = (
                    concat!("argument.", $name, ".low"),
                    concat!("argument.", $name, ".big"),
                );
                range(found, limits, keys, start)?;
                found
            }};
        }
        Ok(Raw::Value(match self {
            Self::Bool => Value::Bool(reader.boolean()?),
            Self::Integer(b) => Value::Integer(number!(b, i32, "int", "integer")),
            Self::Long(b) => Value::Long(number!(b, i64, "long", "long")),
            Self::Float(b) => Value::Float(number!(b, f32, "float", "float")),
            Self::TickRate => Value::Float(number!(TICK_RATES, f32, "float", "float")),
            Self::TickTime(_) => Value::Integer(time(reader, Some(1))?),
            Self::Double(b) => Value::Double(number!(b, f64, "double", "double")),
            Self::Word | Self::TagName => {
                reader.unquoted();
                return Ok(Raw::Slice);
            }
            Self::QuotedString => match reader.peek() {
                Some(c) if c == u16::from(b'"') || c == u16::from(b'\'') => {
                    Value::String(reader.string()?)
                }
                _ => {
                    reader.unquoted();
                    return Ok(Raw::Slice);
                }
            },
            Self::GreedyString | Self::AdvancementCriterion => {
                reader.cursor = reader.input.len();
                return Ok(Raw::Slice);
            }
            Self::Message => {
                let length = reader.input.len() - reader.cursor;
                if length > MAX_MESSAGE {
                    let error = SyntaxError::new("argument.message.too_long", reader.cursor);
                    let found = i32::try_from(length).unwrap_or(i32::MAX);
                    let error = error.arg(found).arg(MAX_MESSAGE as i32);
                    return Err(error.without_context());
                }
                reader.cursor = reader.input.len();
                return Ok(Raw::Slice);
            }
            Self::GameMode => {
                let name = String::from_utf16_lossy(reader.unquoted());
                let mode = GAME_MODES.iter().find(|(known, _)| *known == name);
                let Some(&(_, mode)) = mode else {
                    // The error is where the word ends.
                    let error = SyntaxError::new("argument.gamemode.invalid", reader.cursor);
                    return Err(error.arg(name));
                };
                Value::GameMode(mode)
            }
            Self::Entity(flags) => {
                Value::Selector(Box::new(entity(reader, flags, allow_selectors)?))
            }
            Self::Item => Value::Item(Box::new(item::parse(reader)?)),
            Self::BlockPos => Value::BlockPos(block_pos(reader)?),
            Self::ColumnPos => Value::BlockPos(column_pos(reader)?),
            Self::ItemPredicate => Value::ItemPredicate(item::parse_predicate(reader)?),
            Self::BlockState => Value::Block(Box::new(block::parse_state(reader)?)),
            Self::BlockPredicate => Value::Filter(Box::new(block::parse_predicate(reader)?)),
            Self::Effect => Value::Effect(effect(reader)?),
            Self::Vec2 => Value::Vec2(vec2(reader)?),
            Self::Rotation => rotation(reader)?,
            Self::Vec3 => Value::Vec3(vec3(reader, true)?),
            Self::Offset => Value::Vec3(vec3(reader, false)?),
            Self::Particle => Value::Particle(Box::new(particle::parse(reader)?)),
            Self::EntityType => Value::EntityType(entity_type(reader)?),
            // An entity's data: the world keeps it.
            Self::Compound => Value::Compound(Box::new(compound(reader, MAX_KEPT_DEPTH)?)),
            Self::NbtPath => Value::NbtPath(Box::new(NbtPath::parse(reader)?)),
            Self::Nbt => Value::Nbt(Box::new(nbt(reader, MAX_KEPT_DEPTH)?)),
            Self::Anchor => anchor(reader)?,
            Self::Swizzle => axes(reader)?,
            Self::Operation => operation(reader)?,
            Self::Style => Value::Style(Box::new(style(reader)?)),
            Self::Dimension => Value::Dimension(item::identifier(reader)?.as_str().to_owned()),
            Self::Time(min) => Value::Integer(time(reader, min)?),
            Self::Clock => Value::Clock(resource(reader, &WORLD_CLOCK.registry)?),
            Self::Component => Value::Component(Box::new(component(reader)?)),
            Self::Objective | Self::TriggerObjective(_) => {
                Value::String(String::from_utf16_lossy(reader.unquoted()))
            }
            Self::Criterion => criterion(reader)?,
            Self::ScoreboardSlot => scoreboard_slot(reader)?,
            Self::Enchantment => Value::Enchantment(resource(reader, &ENCHANTMENT.registry)?),
            Self::Recipe => Value::Recipe(recipe(reader)?),
            Self::Advancement => Value::Advancement(item::identifier(reader)?.as_str().to_owned()),
            Self::Attribute => Value::Attribute(resource(reader, &Attribute::REGISTRY)?),
            Self::Identifier | Self::Modifier => {
                Value::String(item::identifier(reader)?.as_str().to_owned())
            }
            Self::DamageType => Value::DamageType(resource(reader, &DAMAGE_TYPE.registry)?),
            Self::Timeline => Value::Timeline(resource(reader, &TIMELINE.registry)?),
            Self::Sound | Self::TimeMarker | Self::Sequence | Self::Storage => {
                Value::String(item::identifier(reader)?.as_str().to_owned())
            }
            Self::IntRange => int_range(reader)?,
            Self::Biome => biome(reader)?,
            Self::Structure => structure(reader)?,
            Self::PointOfInterest => point_of_interest(reader)?,
            Self::ScoreHolder { multiple } if reader.peek() == Some(u16::from(b'@')) => {
                let flags = EntityFlags {
                    single: !multiple,
                    players_only: false,
                };
                Value::Selector(Box::new(entity(reader, flags, allow_selectors)?))
            }
            Self::GameProfile(_) if reader.peek() == Some(u16::from(b'@')) => {
                let found = selector::parse(reader, allow_selectors)?;
                if found.includes_entities {
                    let key = "argument.player.entities";
                    return Err(SyntaxError::new(key, reader.cursor));
                }
                Value::Selector(Box::new(found))
            }
            // Up to the next space, whatever it holds.
            Self::GameProfile(_) | Self::ScoreHolder { .. } => {
                let start = reader.cursor;
                while reader.peek().is_some_and(|c| c != u16::from(b' ')) {
                    reader.cursor += 1;
                }
                let name = &reader.input[start..reader.cursor];
                Value::String(String::from_utf16_lossy(name))
            }
        }))
    }

    /// What the server completes from what it holds, if anything.
    pub(super) fn offer(self) -> Option<Offer> {
        match self {
            Self::GameProfile(offer) if offer != Offer::Online => Some(offer),
            Self::Sequence => Some(Offer::Sequences),
            Self::Storage => Some(Offer::Storage),
            Self::TriggerObjective(offer) => Some(offer),
            _ => None,
        }
    }

    /// What the client receives in the `commands` packet.
    pub(super) fn wire(self) -> Argument<'static> {
        match self {
            Self::Bool => Argument::Plain(CommandArgumentType::BOOL),
            Self::Integer(bounds) => Argument::Integer(bounds),
            Self::Long(bounds) => Argument::Long(bounds),
            Self::Float(bounds) => Argument::Float(bounds),
            Self::TickRate => Argument::Float(TICK_RATES),
            Self::TickTime(_) => Argument::Time(Bounds {
                min: Some(1),
                max: None,
            }),
            Self::Double(bounds) => Argument::Double(bounds),
            Self::Word | Self::TagName => Argument::Plain(CommandArgumentType::WORD),
            Self::QuotedString => Argument::Plain(CommandArgumentType::QUOTED_STRING),
            Self::GreedyString | Self::AdvancementCriterion => {
                Argument::Plain(CommandArgumentType::GREEDY_STRING)
            }
            Self::Message => Argument::Plain(CommandArgumentType::MESSAGE),
            Self::GameMode => Argument::Plain(CommandArgumentType::GAMEMODE),
            Self::Entity(flags) => Argument::Entity(flags),
            Self::Item => Argument::Plain(CommandArgumentType::ITEM_STACK),
            Self::BlockPos => Argument::Plain(CommandArgumentType::BLOCK_POS),
            Self::ColumnPos => Argument::Plain(CommandArgumentType::COLUMN_POS),
            Self::ItemPredicate => Argument::Plain(CommandArgumentType::ITEM_PREDICATE),
            Self::BlockState => Argument::Plain(CommandArgumentType::BLOCK_STATE),
            Self::BlockPredicate => Argument::Plain(CommandArgumentType::BLOCK_PREDICATE),
            Self::Effect => Argument::ResourceOrTag(
                Identifier::parse(MOB_EFFECTS).expect("a constant identifier"),
            ),
            Self::Time(min) => Argument::Time(Bounds { min, max: None }),
            Self::Vec2 => Argument::Vec2(true),
            Self::Rotation => Argument::Plain(CommandArgumentType::ROTATION),
            Self::Vec3 => Argument::Vec3(true),
            Self::Offset => Argument::Vec3(false),
            Self::Particle => Argument::Plain(CommandArgumentType::PARTICLE),
            Self::EntityType => Argument::Resource(
                Identifier::parse(blazerod_data::EntityType::REGISTRY.name)
                    .expect("a constant identifier"),
            ),
            Self::Compound => Argument::Plain(CommandArgumentType::NBT_COMPOUND_TAG),
            Self::NbtPath => Argument::Plain(CommandArgumentType::NBT_PATH),
            Self::Nbt => Argument::Plain(CommandArgumentType::NBT_TAG),
            Self::Anchor => Argument::Plain(CommandArgumentType::ENTITY_ANCHOR),
            Self::Swizzle => Argument::Plain(CommandArgumentType::SWIZZLE),
            Self::Operation => Argument::Plain(CommandArgumentType::OPERATION),
            Self::Style => Argument::Plain(CommandArgumentType::STYLE),
            Self::Dimension => Argument::Plain(CommandArgumentType::DIMENSION),
            Self::Clock => Argument::Resource(registry_name(&WORLD_CLOCK.registry)),
            Self::Component => Argument::Plain(CommandArgumentType::COMPONENT),
            Self::Objective | Self::TriggerObjective(_) => {
                Argument::Plain(CommandArgumentType::OBJECTIVE)
            }
            Self::Criterion => Argument::Plain(CommandArgumentType::OBJECTIVE_CRITERIA),
            Self::ScoreboardSlot => Argument::Plain(CommandArgumentType::SCOREBOARD_SLOT),
            Self::ScoreHolder { multiple } => Argument::ScoreHolder(multiple),
            Self::Enchantment => Argument::Resource(registry_name(&ENCHANTMENT.registry)),
            Self::Recipe => {
                Argument::Resource(Identifier::parse(RECIPES).expect("a constant identifier"))
            }
            Self::Advancement => {
                Argument::Resource(Identifier::parse(ADVANCEMENTS).expect("a constant identifier"))
            }
            Self::DamageType => Argument::Resource(registry_name(&DAMAGE_TYPE.registry)),
            Self::Timeline => Argument::Resource(registry_name(&TIMELINE.registry)),
            Self::Attribute => Argument::Resource(registry_name(&Attribute::REGISTRY)),
            Self::Sound
            | Self::TimeMarker
            | Self::Sequence
            | Self::Identifier
            | Self::Modifier
            | Self::Storage => Argument::Plain(CommandArgumentType::RESOURCE_LOCATION),
            Self::IntRange => Argument::Plain(CommandArgumentType::INT_RANGE),
            Self::Biome => Argument::ResourceOrTag(registry_name(&WORLDGEN_BIOME.registry)),
            Self::Structure => Argument::ResourceOrTag(
                Identifier::parse(STRUCTURE).expect("a constant identifier"),
            ),
            Self::PointOfInterest => Argument::ResourceOrTag(
                Identifier::parse(POINT_OF_INTEREST).expect("a constant identifier"),
            ),
            Self::GameProfile(_) => Argument::Plain(CommandArgumentType::GAME_PROFILE),
        }
    }
}

fn registry_name(registry: &'static Registry) -> Identifier {
    Identifier::parse(registry.name).expect("a constant identifier")
}

/// `ResourceArgument.parse`: the rank of the entry named. Its errors are where the name ends.
fn resource(reader: &mut Reader, registry: &'static Registry) -> Result<usize, SyntaxError> {
    let id = item::identifier(reader)?;
    registry.id(id.as_str()).map(usize::from).ok_or_else(|| {
        let error = SyntaxError::new("argument.resource.not_found", reader.cursor);
        error
            .arg(id.as_str().to_owned())
            .arg(registry.name.to_owned())
    })
}

/// `ResourceArgument.getLearnableRecipe`: a special recipe is as unknown as one which does not
/// exist.
fn recipe(reader: &mut Reader) -> Result<u16, SyntaxError> {
    let id = item::identifier(reader)?;
    book_index(id.as_str()).ok_or_else(|| {
        let error = SyntaxError::new("argument.resource.not_found", reader.cursor);
        error.arg(id.as_str().to_owned()).arg(RECIPES.to_owned())
    })
}

/// `ResourceOrTagArgument.parse` of a biome or of `#` and a tag of biomes.
fn biome(reader: &mut Reader) -> Result<Value, SyntaxError> {
    let registry = &WORLDGEN_BIOME.registry;
    if reader.peek() != Some(u16::from(b'#')) {
        let id = resource(reader, registry)?;
        let ids = vec![u16::try_from(id).unwrap_or(u16::MAX)];
        let asked = registry.entries[id].to_owned();
        return Ok(Value::Biomes { asked, ids });
    }
    let start = reader.cursor;
    reader.cursor += 1;
    let tag = item::identifier(reader)?;
    let mut tags = TAGS.iter().filter(|tags| tags.registry == registry.name);
    let found = tags.find_map(|tags| tags.tags.iter().find(|(name, _)| *name == tag.as_str()));
    let Some(&(name, ids)) = found else {
        let error = SyntaxError::new("argument.resource_tag.not_found", reader.cursor);
        reader.cursor = start;
        let error = error.arg(tag.as_str().to_owned());
        return Err(error.arg(registry.name.to_owned()));
    };
    Ok(Value::Biomes {
        asked: format!("#{name}"),
        ids: ids.to_vec(),
    })
}

const STRUCTURE: &str = "minecraft:worldgen/structure";

/// `ResourceOrTagArgument.parse` of a structure or of `#` and a tag of structures, those
/// of the vanilla datapack.
fn structure(reader: &mut Reader) -> Result<Value, SyntaxError> {
    let start = reader.cursor;
    let tagged = reader.peek() == Some(u16::from(b'#'));
    if tagged {
        reader.cursor += 1;
    }
    let id = item::identifier(reader)?;
    let found = if tagged {
        let tag = STRUCTURE_TAGS.iter().find(|(name, _)| *name == id.as_str());
        tag.map(|&(name, names)| (format!("#{name}"), names.to_vec()))
    } else {
        let registry = WORLDGEN
            .iter()
            .find(|(name, _)| *name == "worldgen/structure");
        let mut entries = registry.into_iter().flat_map(|(_, entries)| entries.iter());
        let entry = entries.find(|(name, _)| *name == id.as_str());
        entry.map(|&(name, _)| (name.to_owned(), vec![name]))
    };
    let Some((asked, names)) = found else {
        let key = if tagged {
            "argument.resource_tag.not_found"
        } else {
            "argument.resource.not_found"
        };
        let error = SyntaxError::new(key, reader.cursor);
        reader.cursor = start;
        let error = error.arg(id.as_str().to_owned());
        return Err(error.arg(STRUCTURE.to_owned()));
    };
    Ok(Value::Structures { asked, names })
}

const POINT_OF_INTEREST: &str = "minecraft:point_of_interest_type";

/// `ResourceOrTagArgument.parse` of a type of point of interest or of `#` and a tag of them.
fn point_of_interest(reader: &mut Reader) -> Result<Value, SyntaxError> {
    let start = reader.cursor;
    let tagged = reader.peek() == Some(u16::from(b'#'));
    if tagged {
        reader.cursor += 1;
    }
    let id = item::identifier(reader)?;
    let kinds: Vec<_> = POI_KINDS
        .iter()
        .filter(|kind| match tagged {
            true => kind.is_in(id.as_str()),
            false => kind.name == id.as_str(),
        })
        .collect();
    if kinds.is_empty() {
        let key = if tagged {
            "argument.resource_tag.not_found"
        } else {
            "argument.resource.not_found"
        };
        let error = SyntaxError::new(key, reader.cursor);
        reader.cursor = start;
        let error = error.arg(id.as_str().to_owned());
        return Err(error.arg(POINT_OF_INTEREST.to_owned()));
    }
    let asked = match tagged {
        true => format!("#{}", id.as_str()),
        false => id.as_str().to_owned(),
    };
    Ok(Value::Points { asked, kinds })
}

/// `MinMaxBounds.Ints.fromReader`. Its errors are where the range starts.
fn int_range(reader: &mut Reader) -> Result<Value, SyntaxError> {
    let start = reader.cursor;
    let empty = || SyntaxError::new("argument.range.empty", start);
    // A `.` before another is that of `..`.
    let bound = |reader: &mut Reader| {
        let from = reader.cursor;
        let unit = |at: usize| reader.input.get(at).and_then(|&c| u8::try_from(c).ok());
        while unit(reader.cursor).is_some_and(|c| {
            c.is_ascii_digit() || c == b'-' || c == b'.' && unit(reader.cursor + 1) != Some(b'.')
        }) {
            reader.cursor += 1;
        }
        let text = String::from_utf16_lossy(&reader.input[from..reader.cursor]);
        if text.is_empty() {
            return Ok(None);
        }
        let invalid = |_| SyntaxError::new("parsing.int.invalid", start).arg(text.clone());
        text.parse::<i32>().map(Some).map_err(invalid)
    };
    let min = bound(reader)?;
    let dots = [u16::from(b'.'); 2];
    let max = match reader.input[reader.cursor..].starts_with(&dots) {
        true => {
            reader.cursor += 2;
            bound(reader)?
        }
        false => min,
    };
    match (min, max) {
        (None, None) => Err(empty()),
        (Some(min), Some(max)) if min > max => {
            Err(SyntaxError::new("argument.range.swapped", start))
        }
        _ => Ok(Value::IntRange(min, max)),
    }
}

/// `TimeArgument.parse`: a number and its unit, as ticks. Its errors are where the unit ends.
fn time(reader: &mut Reader, min: Option<i32>) -> Result<i32, SyntaxError> {
    let value: f64 = reader.number("parsing.double.expected", "parsing.double.invalid")?;
    let unit = String::from_utf16_lossy(reader.unquoted());
    let Some(&(_, factor)) = TIME_UNITS.iter().find(|(known, _)| *known == unit) else {
        return Err(SyntaxError::new(
            "argument.time.invalid_unit",
            reader.cursor,
        ));
    };
    // `Math.round`: halves go up.
    let exact = value * f64::from(factor);
    let up = exact - exact.floor() >= 0.5;
    let ticks = (exact.floor() + f64::from(u8::from(up))) as i64;
    let min = min.unwrap_or(i32::MIN);
    let out = |key, limit: i32| {
        let error = SyntaxError::new(key, reader.cursor);
        Err(error.arg(limit).arg(ticks))
    };
    if ticks < i64::from(min) {
        return out("argument.time.tick_count_too_low", min);
    }
    match i32::try_from(ticks) {
        Ok(ticks) => Ok(ticks),
        Err(_) => out("argument.time.tick_count_too_high", i32::MAX),
    }
}

/// `Vec2Argument.parse`. An argument which lacks its second coordinate is wrong where it
/// starts.
fn vec2(reader: &mut Reader) -> Result<Vec2, SyntaxError> {
    let start = reader.cursor;
    let local = reader.peek() == Some(u16::from(b'^'));
    let mut both = [(false, 0.0); 2];
    for (axis, found) in both.iter_mut().enumerate() {
        let parted = match axis {
            0 => reader.peek().is_some(),
            _ => reader.peek() == Some(u16::from(b' ')),
        };
        if !parted {
            reader.cursor = start;
            return Err(SyntaxError::new("argument.pos2d.incomplete", start));
        }
        reader.cursor += axis;
        *found = match local {
            true => (true, local_coordinate(reader, start)?),
            false => world_coordinate(reader, true)?,
        };
    }
    Ok(match local {
        true => Vec2::Local(both.map(|(_, value)| value)),
        false => Vec2::World(both),
    })
}

/// `RotationArgument.parse`.
fn rotation(reader: &mut Reader) -> Result<Value, SyntaxError> {
    let start = reader.cursor;
    let incomplete = || SyntaxError::new("argument.rotation.incomplete", start);
    if reader.peek().is_none() {
        return Err(incomplete());
    }
    let yaw = world_coordinate(reader, false)?;
    if reader.peek() != Some(u16::from(b' ')) {
        reader.cursor = start;
        return Err(incomplete());
    }
    reader.cursor += 1;
    Ok(Value::Rotation([yaw, world_coordinate(reader, false)?]))
}

/// `ResourceArgument.parse` of the entity types.
fn entity_type(reader: &mut Reader) -> Result<EntityType, SyntaxError> {
    let id = item::identifier(reader)?;
    EntityType::from_name(id.as_str()).ok_or_else(|| {
        let error = SyntaxError::new("argument.resource.not_found", reader.cursor);
        error
            .arg(id.as_str().to_owned())
            .arg(EntityType::REGISTRY.name.to_owned())
    })
}

/// `NbtTagArgument.parse`, nested `depth` deep at most.
fn nbt(reader: &mut Reader, depth: usize) -> Result<Tag, SyntaxError> {
    let found = snbt::parse_argument_within(reader.input, reader.cursor, depth);
    let (tag, end) = found.map_err(|error| {
        let found = SyntaxError::new(error.key, error.cursor);
        match error.arg {
            Some(arg) => found.arg(arg.into_owned()),
            None => found,
        }
    })?;
    reader.cursor = end;
    Ok(tag)
}

/// `CompoundTagArgument.parse`, nested `depth` deep at most.
pub(super) fn compound(reader: &mut Reader, depth: usize) -> Result<Compound, SyntaxError> {
    match nbt(reader, depth)? {
        Tag::Compound(compound) => Ok(compound),
        _ => Err(SyntaxError::new(
            "argument.nbt.expected.compound",
            reader.cursor,
        )),
    }
}

/// How deep a component may nest: each level of it is read by a call. Vanilla allows 512.
const MAX_COMPONENT_DEPTH: usize = 64;

/// `ObjectiveCriteriaArgument.parse`: up to the next space.
fn criterion(reader: &mut Reader) -> Result<Value, SyntaxError> {
    let start = reader.cursor;
    let mut name = Vec::new();
    while let Some(c) = reader.peek().filter(|&c| c != u16::from(b' ')) {
        reader.cursor += 1;
        name.push(c);
    }
    let name = String::from_utf16_lossy(&name);
    if crate::game::CRITERIA.contains(&name.as_str()) {
        return Ok(Value::String(name));
    }
    reader.cursor = start;
    Err(SyntaxError::new("argument.criteria.invalid", start).arg(name))
}

fn scoreboard_slot(reader: &mut Reader) -> Result<Value, SyntaxError> {
    let name = String::from_utf16_lossy(reader.unquoted());
    match crate::game::SLOTS.iter().position(|&slot| slot == name) {
        Some(slot) => Ok(Value::Integer(i32::try_from(slot).unwrap_or_default())),
        None => {
            let error = SyntaxError::new("argument.scoreboardDisplaySlot.invalid", reader.cursor);
            Err(error.arg(name))
        }
    }
}

/// `ComponentArgument.parse`. The `selector` and `nbt` contents are not read here, and refused.
fn component(reader: &mut Reader) -> Result<Text, SyntaxError> {
    let start = reader.cursor;
    let found = snbt::parse_argument_within(reader.input, start, MAX_COMPONENT_DEPTH);
    let (tag, end) = found.map_err(|error| {
        let found = SyntaxError::new(error.key, error.cursor);
        match error.arg {
            Some(arg) => found.arg(arg.into_owned()),
            None => found,
        }
    })?;
    // What is read but is no component is shown from where it starts.
    let refused = |why: String| SyntaxError::new("argument.component.invalid", start).arg(why);
    let text = match Text::from_nbt(&tag) {
        (Some(text), None) => text,
        (_, error) => return Err(refused(error.map_or_else(String::new, |e| e.to_string()))),
    };
    // A string of NBT holds 65535 bytes: a longer text could be sent to nobody.
    if write_network(Some(&text.to_nbt()), &mut Vec::new()).is_err() {
        return Err(refused(
            "a string of it is longer than 65535 bytes".to_owned(),
        ));
    }
    reader.cursor = end;
    Ok(text)
}

/// `Vec3Argument.parse`: the middle of the block for a whole `x` or `z`, not for `y`.
fn vec3(reader: &mut Reader, center: bool) -> Result<Vec3, SyntaxError> {
    let start = reader.cursor;
    let local = reader.peek() == Some(u16::from(b'^'));
    let mut all = [(false, 0.0); 3];
    for (axis, found) in all.iter_mut().enumerate() {
        if axis > 0 {
            if reader.peek() != Some(u16::from(b' ')) {
                reader.cursor = start;
                return Err(SyntaxError::new("argument.pos3d.incomplete", start));
            }
            reader.cursor += 1;
        }
        *found = match local {
            true => (true, local_coordinate(reader, start)?),
            false => world_coordinate(reader, center && axis != 1)?,
        };
    }
    Ok(match local {
        true => Vec3::Local(all.map(|(_, value)| value)),
        false => Vec3::World(all),
    })
}

/// `BlockPosArgument.parse`: a coordinate which is not relative is a whole number.
fn block_pos(reader: &mut Reader) -> Result<Vec3, SyntaxError> {
    let start = reader.cursor;
    let local = reader.peek() == Some(u16::from(b'^'));
    let mut all = [(false, 0.0); 3];
    for (axis, found) in all.iter_mut().enumerate() {
        if axis > 0 {
            if reader.peek() != Some(u16::from(b' ')) {
                reader.cursor = start;
                return Err(SyntaxError::new("argument.pos3d.incomplete", start));
            }
            reader.cursor += 1;
        }
        *found = match local {
            true => (true, local_coordinate(reader, start)?),
            false => block_coordinate(reader)?,
        };
    }
    Ok(match local {
        true => Vec3::Local(all.map(|(_, value)| value)),
        false => Vec3::World(all),
    })
}

/// `ColumnPosArgument.parse`: `x` and `z` alone, the height that of the source.
fn column_pos(reader: &mut Reader) -> Result<Vec3, SyntaxError> {
    let start = reader.cursor;
    let local = reader.peek() == Some(u16::from(b'^'));
    let mut both = [(false, 0.0); 2];
    for (axis, found) in both.iter_mut().enumerate() {
        if axis > 0 {
            if reader.peek() != Some(u16::from(b' ')) {
                reader.cursor = start;
                return Err(SyntaxError::new("argument.pos2d.incomplete", start));
            }
            reader.cursor += 1;
        }
        *found = match local {
            true => (true, local_coordinate(reader, start)?),
            false => block_coordinate(reader)?,
        };
    }
    let [x, z] = both;
    Ok(match local {
        true => Vec3::Local([x.1, 0.0, z.1]),
        false => Vec3::World([x, (true, 0.0), z]),
    })
}

/// `WorldCoordinate.parseInt`.
fn block_coordinate(reader: &mut Reader) -> Result<(bool, f64), SyntaxError> {
    match reader.peek() {
        None => {
            let key = "argument.pos.missing.int";
            return Err(SyntaxError::new(key, reader.cursor));
        }
        Some(c) if c == u16::from(b'^') => {
            return Err(SyntaxError::new("argument.pos.mixed", reader.cursor));
        }
        Some(_) => {}
    }
    let relative = reader.peek() == Some(u16::from(b'~'));
    reader.cursor += usize::from(relative);
    let value = match reader.peek() {
        Some(c) if c != u16::from(b' ') && !relative => {
            let whole: i32 = reader.number("parsing.int.expected", "parsing.int.invalid")?;
            f64::from(whole)
        }
        _ => coordinate(reader)?,
    };
    Ok((relative, value))
}

/// `EntityAnchorArgument.parse`.
fn anchor(reader: &mut Reader) -> Result<Value, SyntaxError> {
    let start = reader.cursor;
    let name = String::from_utf16_lossy(reader.unquoted());
    match name.as_str() {
        "eyes" | "feet" => Ok(Value::Anchor(name == "eyes")),
        _ => {
            reader.cursor = start;
            Err(SyntaxError::new("argument.anchor.invalid", start).arg(name))
        }
    }
}

/// `SwizzleArgument.parse`: each axis once, up to the next space.
fn axes(reader: &mut Reader) -> Result<Value, SyntaxError> {
    let mut named = [false; 3];
    while let Some(c) = reader.peek().filter(|&c| c != u16::from(b' ')) {
        reader.cursor += 1;
        let axis = b"xyz".iter().position(|&axis| c == u16::from(axis));
        match axis.filter(|&axis| !named[axis]) {
            Some(axis) => named[axis] = true,
            None => return Err(SyntaxError::new("arguments.swizzle.invalid", reader.cursor)),
        }
    }
    Ok(Value::Axes(named))
}

/// `WorldCoordinate.parseDouble`: with `center`, a whole number which is not relative is the
/// middle of its block.
fn world_coordinate(reader: &mut Reader, center: bool) -> Result<(bool, f64), SyntaxError> {
    match reader.peek() {
        None => {
            let key = "argument.pos.missing.double";
            return Err(SyntaxError::new(key, reader.cursor));
        }
        Some(c) if c == u16::from(b'^') => {
            return Err(SyntaxError::new("argument.pos.mixed", reader.cursor));
        }
        Some(_) => {}
    }
    let relative = reader.peek() == Some(u16::from(b'~'));
    reader.cursor += usize::from(relative);
    let start = reader.cursor;
    let mut value = coordinate(reader)?;
    let number = &reader.input[start..reader.cursor];
    if center && !relative && !number.contains(&u16::from(b'.')) {
        value += 0.5;
    }
    Ok((relative, value))
}

/// `LocalCoordinates.readDouble`, of an argument which starts at `start`.
fn local_coordinate(reader: &mut Reader, start: usize) -> Result<f64, SyntaxError> {
    match reader.peek() {
        None => {
            let key = "argument.pos.missing.double";
            Err(SyntaxError::new(key, reader.cursor))
        }
        Some(c) if c != u16::from(b'^') => {
            reader.cursor = start;
            Err(SyntaxError::new("argument.pos.mixed", start))
        }
        Some(_) => {
            reader.cursor += 1;
            coordinate(reader)
        }
    }
}

/// The number of a coordinate, 0 where the line or its word ends.
fn coordinate(reader: &mut Reader) -> Result<f64, SyntaxError> {
    match reader.peek() {
        Some(c) if c != u16::from(b' ') => {
            reader.number("parsing.double.expected", "parsing.double.invalid")
        }
        _ => Ok(0.0),
    }
}

/// `ResourceOrTagArgument.parse`: its errors are where the name ends.
fn effect(reader: &mut Reader) -> Result<MobEffect, SyntaxError> {
    let tag = reader.peek() == Some(u16::from(b'#'));
    if tag {
        reader.cursor += 1;
    }
    let id = item::identifier(reader)?;
    let found = MobEffect::from_name(id.as_str()).filter(|_| !tag);
    found.ok_or_else(|| {
        let key = match tag {
            true => "argument.resource_tag.not_found",
            false => "argument.resource.not_found",
        };
        let error = SyntaxError::new(key, reader.cursor);
        error
            .arg(id.as_str().to_owned())
            .arg(MOB_EFFECTS.to_owned())
    })
}

/// `EntityArgument.parse`: what the argument takes of what a selector may name.
fn entity(
    reader: &mut Reader,
    flags: EntityFlags,
    allow_selectors: bool,
) -> Result<Selector, SyntaxError> {
    let found = selector::parse(reader, allow_selectors)?;
    let key = if found.max_results > 1 && flags.single {
        match flags.players_only {
            true => "argument.player.toomany",
            false => "argument.entity.toomany",
        }
    } else if found.includes_entities && flags.players_only && !found.current_entity {
        "argument.player.entities"
    } else {
        return Ok(found);
    };
    // Vanilla puts these errors at the start of the line.
    reader.cursor = 0;
    Err(SyntaxError::new(key, 0))
}

fn range<T: PartialOrd + Copy + Into<Arg>>(
    found: T,
    (min, max): (T, T),
    (low, big): (&'static str, &'static str),
    start: usize,
) -> Result<(), SyntaxError> {
    let (key, limit) = if found < min {
        (low, min)
    } else if found > max {
        (big, max)
    } else {
        return Ok(());
    };
    Err(SyntaxError::new(key, start).arg(limit).arg(found))
}

#[cfg(test)]
mod tests;

/// `OperationArgument.parse`: an operator, up to the next space.
fn operation(reader: &mut Reader) -> Result<Value, SyntaxError> {
    let start = reader.cursor;
    while reader.peek().is_some_and(|c| c != u16::from(b' ')) {
        reader.cursor += 1;
    }
    let written = String::from_utf16_lossy(&reader.input[start..reader.cursor]);
    let known = ["=", "+=", "-=", "*=", "/=", "%=", "<", ">", "><"];
    if !known.contains(&written.as_str()) {
        // `getOperation` knows no place for this one.
        let error = SyntaxError::new("arguments.operation.invalid", start);
        return Err(error.without_context());
    }
    Ok(Value::String(written))
}

/// The fields of a component which are its style.
const STYLE_FIELDS: [&str; 11] = [
    "color",
    "shadow_color",
    "bold",
    "italic",
    "underlined",
    "strikethrough",
    "obfuscated",
    "click_event",
    "hover_event",
    "insertion",
    "font",
];

/// The style fields of `compound`.
fn style_fields(compound: &Compound) -> Compound {
    let mut fields = Compound::new();
    for field in STYLE_FIELDS {
        if let Some(tag) = compound.get(field) {
            fields.insert(field, tag.clone());
        }
    }
    fields
}

/// `StyleArgument.parse`: what of the compound written is a style, read and written again.
fn style(reader: &mut Reader) -> Result<Compound, SyntaxError> {
    let start = reader.cursor;
    let found = snbt::parse_argument_within(reader.input, start, MAX_COMPONENT_DEPTH);
    let (tag, end) = found.map_err(|error| {
        let found = SyntaxError::new(error.key, error.cursor);
        match error.arg {
            Some(arg) => found.arg(arg.into_owned()),
            None => found,
        }
    })?;
    let refused = |why: String| SyntaxError::new("argument.style.invalid", start).arg(why);
    let Tag::Compound(written) = tag else {
        return Err(refused(String::new()));
    };
    let mut styled = style_fields(&written);
    styled.insert("text", Tag::String("".into()));
    let text = match Text::from_nbt(&Tag::Compound(styled)) {
        (Some(text), None) => text,
        (_, error) => return Err(refused(error.map_or_else(String::new, |e| e.to_string()))),
    };
    let fields = match text.to_nbt() {
        Tag::Compound(read) => style_fields(&read),
        _ => Compound::new(),
    };
    if write_network(Some(&Tag::Compound(fields.clone())), &mut Vec::new()).is_err() {
        return Err(refused(String::new()));
    }
    reader.cursor = end;
    Ok(fields)
}
