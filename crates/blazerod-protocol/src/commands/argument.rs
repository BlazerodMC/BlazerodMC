//! Argument types and their properties (`SerializableArgumentTypes`), and custom suggestions
//! (`SerializableSuggestionTypes`).

use blazerod_data::{CommandArgumentType, CommandSuggestionType, ContextKeySet};

use crate::{Decode, Encode, Error, Identifier, List, McString, Reader, TextComponentNbt, VarInt};

/// `MinMaxBounds.Bounds`. The order of the bounds is not checked on the network.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Bounds<T> {
    pub min: Option<T>,
    pub max: Option<T>,
}

impl<T: Encode> Encode for Bounds<T> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        out.push(u8::from(self.min.is_some()) | u8::from(self.max.is_some()) << 1);
        self.min
            .iter()
            .chain(&self.max)
            .try_for_each(|v| v.encode(out))
    }
}

impl<'a, T: Decode<'a>> Decode<'a> for Bounds<T> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let flags = u8::decode(reader)?;
        Ok(Self {
            min: (flags & 1 != 0).then(|| T::decode(reader)).transpose()?,
            max: (flags & 2 != 0).then(|| T::decode(reader)).transpose()?,
        })
    }
}

/// Properties of `EntityArgument`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EntityFlags {
    pub single: bool,
    pub players_only: bool,
}

impl Encode for EntityFlags {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        out.push(u8::from(self.single) | u8::from(self.players_only) << 1);
        Ok(())
    }
}

impl<'a> Decode<'a> for EntityFlags {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let flags = u8::decode(reader)?;
        Ok(Self {
            single: flags & 1 != 0,
            players_only: flags & 2 != 0,
        })
    }
}

/// Properties of `PatternStringArgument`. Vanilla also rejects an expression that `java.util.regex`
/// does not compile, which is not checked here.
#[derive(Debug, Clone, PartialEq)]
pub struct Pattern<'a> {
    pub pattern: McString<'a>,
    pub error_message: Option<TextComponentNbt<'a>>,
}

impl Encode for Pattern<'_> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        self.pattern.encode(out)?;
        self.error_message.encode(out)
    }
}

impl<'a> Decode<'a> for Pattern<'a> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        Ok(Self {
            pattern: Decode::decode(reader)?,
            error_message: Decode::decode(reader)?,
        })
    }
}

/// VarInt number of a built-in registry entry, rejected if unknown.
macro_rules! registry_id {
    ($($registry:ident),+) => {$(
        impl Encode for $registry {
            fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
                VarInt(self.id().into()).encode(out)
            }
        }

        impl<'a> Decode<'a> for $registry {
            fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
                let id = reader.var_int()?;
                let entry = u16::try_from(id).ok().and_then(Self::from_id);
                entry.ok_or(Error::UnknownRegistryId(id))
            }
        }
    )+};
}

registry_id!(CommandArgumentType, CommandSuggestionType, ContextKeySet);

macro_rules! arguments {
    ($($(#[$meta:meta])* $variant:ident($properties:ty) = $constant:ident),+ $(,)?) => {
        /// Type of an argument, with its properties.
        #[derive(Debug, Clone, PartialEq)]
        pub enum Argument<'a> {
            /// A type without properties. Encoding rejects those that have some.
            Plain(CommandArgumentType),
            $($(#[$meta])* $variant($properties)),+
        }

        const WITH_PROPERTIES: &[CommandArgumentType] =
            &[$(CommandArgumentType::$constant),+];

        impl Encode for Argument<'_> {
            fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
                match self {
                    Self::Plain(kind) if WITH_PROPERTIES.contains(kind) => {
                        Err(Error::UnknownRegistryId(kind.id().into()))
                    }
                    Self::Plain(kind) => kind.encode(out),
                    $(Self::$variant(properties) => {
                        CommandArgumentType::$constant.encode(out)?;
                        properties.encode(out)
                    })+
                }
            }
        }

        impl<'a> Decode<'a> for Argument<'a> {
            fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
                Ok(match CommandArgumentType::decode(reader)? {
                    $(CommandArgumentType::$constant => {
                        Self::$variant(Decode::decode(reader)?)
                    })+
                    kind => Self::Plain(kind),
                })
            }
        }
    };
}

arguments! {
    Float(Bounds<f32>) = FLOAT,
    Double(Bounds<f64>) = DOUBLE,
    Integer(Bounds<i32>) = INTEGER,
    Long(Bounds<i64>) = LONG,
    Time(Bounds<i32>) = TIME,
    Entity(EntityFlags) = ENTITY,
    /// `multiple`
    ScoreHolder(bool) = SCORE_HOLDER,
    /// `centerCorrect`
    Vec2(bool) = VEC2,
    /// `centerCorrect`
    Vec3(bool) = VEC3,
    Pattern(Pattern<'a>) = PATTERN,
    Resource(Identifier) = RESOURCE,
    ResourceOrTag(Identifier) = RESOURCE_OR_TAG,
    ResourceSelector(Identifier) = RESOURCE_SELECTOR,
    ContextIntProvider(ContextKeySet) = CONTEXT_INT_PROVIDER,
    ContextFloatProvider(ContextKeySet) = CONTEXT_FLOAT_PROVIDER,
    LootTable(ContextKeySet) = LOOT_TABLE,
    LootModifier(ContextKeySet) = LOOT_MODIFIER,
    LootPredicate(ContextKeySet) = LOOT_PREDICATE,
    SlotSource(ContextKeySet) = SLOT_SOURCE,
}

/// Suggestion source of an argument.
#[derive(Debug, Clone, PartialEq)]
pub enum Suggestions<'a> {
    AskServer,
    AvailableSounds,
    SummonableEntities,
    PostEffects,
    Literal(List<McString<'a>>),
}

impl Encode for Suggestions<'_> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        match self {
            Self::AskServer => CommandSuggestionType::ASK_SERVER.encode(out),
            Self::AvailableSounds => CommandSuggestionType::AVAILABLE_SOUNDS.encode(out),
            Self::SummonableEntities => CommandSuggestionType::SUMMONABLE_ENTITIES.encode(out),
            Self::PostEffects => CommandSuggestionType::POST_EFFECTS.encode(out),
            Self::Literal(values) => {
                CommandSuggestionType::LITERAL.encode(out)?;
                values.encode(out)
            }
        }
    }
}

impl<'a> Decode<'a> for Suggestions<'a> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let kind = CommandSuggestionType::decode(reader)?;
        Ok(match kind {
            CommandSuggestionType::ASK_SERVER => Self::AskServer,
            CommandSuggestionType::AVAILABLE_SOUNDS => Self::AvailableSounds,
            CommandSuggestionType::SUMMONABLE_ENTITIES => Self::SummonableEntities,
            CommandSuggestionType::POST_EFFECTS => Self::PostEffects,
            CommandSuggestionType::LITERAL => Self::Literal(Decode::decode(reader)?),
            // A registry entry that this code does not know yet.
            other => return Err(Error::UnknownRegistryId(other.id().into())),
        })
    }
}
