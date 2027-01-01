//! The shape of every `DataComponents` entry that [`super::value`] can read and write,
//! stated once for all three directions: file NBT, network, rewritten NBT.

use blazerod_data::{
    Block, ConsumeEffectType, DataComponentType as Kind, EntityType, Item, MobEffect, Potion,
    Registry, SoundEvent, VillagerType, synced,
};

use super::value::Value;

pub(super) enum Schema {
    /// A bounded `Codec.INT`, a `VarInt` on the network.
    VarInt(i32, i32),
    /// `ExtraCodecs.UNSIGNED_BYTE`: a byte of a file read as 0 to 255, a `VarInt` on the network.
    UnsignedByte,
    /// A list which holds no more than this many (`sizeLimitedListOf`).
    ListOfAtMost(usize, &'static Schema),
    /// A strictly positive integer, which the vanilla constructor also checks when reading it
    /// from the network (`Enchantable`).
    CheckedPositive,
    /// `Codec.INT` written as 4 bytes on the network.
    Int,
    /// `MobEffectInstance`: the effect, then itself and the effects it hides, outermost first.
    /// `false`: the hidden ones are read and forgotten.
    Effect(bool),
    /// `PotionContents`: its record, or only the name of a potion in a file.
    Potion(&'static Schema),
    /// A record chosen by the `type` of its entry in the registry, whose ids index the list.
    Dispatch(&'static Registry, &'static [Schema]),
    /// `ExtraCodecs.RGB_COLOR_CODEC`: an integer or three floats, 4 bytes on the network.
    Rgb,
    Float(Range),
    Bool,
    Text,
    Id,
    /// An enum: its names, and what the network does with an unknown id.
    Enum(&'static [&'static str], Ids),
    /// An entry of a registry.
    Holder(&'static Registry),
    /// An entry of a registry which may also be defined inline (`ByteBufCodecs.holder`): its id
    /// plus one on the network. An inline definition is not understood.
    HolderOrDirect(&'static Registry),
    /// `SoundEvent.CODEC`: a registry entry or a sound defined inline.
    Sound,
    /// A tag of the registry, or a list of entries.
    HolderSet(&'static Registry),
    /// `hidden_components`: component types, without duplicates.
    Components,
    List(&'static Schema),
    /// The fields, in network order. None: `Unit`.
    Record(&'static [Field]),
    /// `ItemContainerContents`: the stacks by slot, up to [`CONTAINER_SLOTS`].
    Container,
    /// A list of stacks, up to this many.
    Stacks(usize),
    /// One `ItemStackTemplate`.
    Template,
    /// A component without a network codec, sent as its NBT (`fromCodecWithRegistries`).
    NbtUnit,
    /// `BlockPos.CODEC`: three integers in a file, packed on the network.
    BlockPos,
}

#[derive(Clone, Copy)]
pub(super) enum Range {
    Any,
    /// Bounds included.
    Closed(f32, f32),
    /// `ExtraCodecs.POSITIVE_FLOAT`.
    Positive,
}

#[derive(Clone, Copy)]
pub(super) enum Ids {
    /// Ids are the ranks of the names; an unknown one means the first.
    Zero,
    /// Ranks; an unknown id is clamped to the first or the last.
    Clamp,
    /// Ranks; an unknown id is taken modulo their number.
    Wrap,
    /// Ids with gaps; an unknown one becomes the last number given.
    Sparse(&'static [i32], i32),
}

pub(super) struct Field {
    pub name: &'static str,
    pub schema: Schema,
    pub presence: Presence,
}

pub(super) enum Presence {
    Required,
    /// Left out of both file and network when there is none.
    Optional,
    /// Always on the network; left out of the file when equal to this.
    Default(Value),
    /// The same, for a default that cannot be a constant.
    Built(fn() -> Value),
}

const fn required(name: &'static str, schema: Schema) -> Field {
    let presence = Presence::Required;
    Field {
        name,
        schema,
        presence,
    }
}

const fn optional(name: &'static str, schema: Schema) -> Field {
    let presence = Presence::Optional;
    Field {
        name,
        schema,
        presence,
    }
}

const fn or(name: &'static str, schema: Schema, value: Value) -> Field {
    let presence = Presence::Default(value);
    Field {
        name,
        schema,
        presence,
    }
}

const fn flag(name: &'static str, default: bool) -> Field {
    or(name, Schema::Bool, Value::Bool(default))
}

use Schema::{Bool, Float, Holder, HolderSet, Id, List, Record, VarInt};

/// `ItemContainerContents.MAX_SIZE`.
pub(super) const CONTAINER_SLOTS: usize = 256;

const NON_NEGATIVE: Schema = VarInt(0, i32::MAX);
const POSITIVE: Schema = VarInt(1, i32::MAX);
const ANY_FLOAT: Schema = Float(Range::Any);
const NON_NEGATIVE_FLOAT: Schema = Float(Range::Closed(0.0, f32::MAX));
const REACH: Schema = Float(Range::Closed(0.0, 64.0));
const NO_ITEMS: Value = Value::List(Vec::new());

static UNIT: Schema = Record(&[]);
static GLOBAL_POS_FIELDS: [Field; 2] =
    [required("dimension", Id), required("pos", Schema::BlockPos)];
static LODESTONE_TRACKER: Schema = Record(&[
    optional("target", Record(&GLOBAL_POS_FIELDS)),
    flag("tracked", true),
]);
const DYE: Schema = Schema::Enum(
    &[
        "white",
        "orange",
        "magenta",
        "light_blue",
        "yellow",
        "lime",
        "pink",
        "gray",
        "light_gray",
        "cyan",
        "purple",
        "blue",
        "brown",
        "green",
        "red",
        "black",
    ],
    Ids::Zero,
);

const fn zero(names: &'static [&'static str]) -> Schema {
    Schema::Enum(names, Ids::Zero)
}

const fn clamp(names: &'static [&'static str]) -> Schema {
    Schema::Enum(names, Ids::Clamp)
}

static RARITY: Schema = zero(&["common", "uncommon", "rare", "epic"]);
static FOX: Schema = zero(&["red", "snow"]);
static SALMON: Schema = clamp(&["small", "medium", "large"]);
static PARROT: Schema = clamp(&["red_blue", "blue", "green", "yellow_blue", "gray"]);
static MOOSHROOM: Schema = clamp(&["red", "brown"]);
static LLAMA: Schema = clamp(&["creamy", "white", "brown", "gray"]);
static AXOLOTL: Schema = zero(&["lucy", "wild", "gold", "cyan", "blue"]);
static HORSE: Schema = Schema::Enum(
    &[
        "white",
        "creamy",
        "chestnut",
        "brown",
        "black",
        "gray",
        "dark_brown",
    ],
    Ids::Wrap,
);
static RABBIT: Schema = Schema::Enum(
    &[
        "brown",
        "white",
        "black",
        "white_splotched",
        "gold",
        "salt",
        "evil",
    ],
    Ids::Sparse(&[0, 1, 2, 3, 4, 5, 99], 0),
);
/// `packedId`: the size (0 or 1), then the rank within that size, 8 bits higher.
static TROPICAL_FISH: Schema = Schema::Enum(
    &[
        "kob",
        "sunstreak",
        "snooper",
        "dasher",
        "brinely",
        "spotty",
        "flopper",
        "stripey",
        "glitter",
        "blockfish",
        "betty",
        "clayfish",
    ],
    Ids::Sparse(
        &[0, 256, 512, 768, 1024, 1280, 1, 257, 513, 769, 1025, 1281],
        0,
    ),
);

static SWING: Schema = Record(&[
    or("type", zero(&["none", "whack", "stab"]), Value::Int(1)),
    or("duration", NON_NEGATIVE, Value::Int(6)),
]);

static USE_EFFECTS: Schema = Record(&[
    flag("can_sprint", false),
    flag("interact_vibrations", true),
    or(
        "speed_multiplier",
        Float(Range::Closed(0.0, 1.0)),
        Value::Float(0.2),
    ),
]);

static CUSTOM_MODEL_DATA: Schema = Record(&[
    or("floats", List(&ANY_FLOAT), NO_ITEMS),
    or("flags", List(&Bool), NO_ITEMS),
    or("strings", List(&Schema::Text), NO_ITEMS),
    or("colors", List(&Schema::Rgb), NO_ITEMS),
]);

static TOOLTIP_DISPLAY: Schema = Record(&[
    flag("split_lines", true),
    flag("hide_tooltip", false),
    or("hidden_components", Schema::Components, NO_ITEMS),
]);

static FOOD: Schema = Record(&[
    required("nutrition", NON_NEGATIVE),
    required("saturation", ANY_FLOAT),
    flag("can_always_eat", false),
]);

static USE_COOLDOWN: Schema = Record(&[
    required("seconds", Float(Range::Positive)),
    optional("cooldown_group", Id),
]);

static TOOL_RULE: Schema = Record(&[
    required("blocks", HolderSet(&Block::REGISTRY)),
    optional("speed", Float(Range::Positive)),
    optional("correct_for_drops", Bool),
]);

static TOOL: Schema = Record(&[
    required("rules", List(&TOOL_RULE)),
    or("default_mining_speed", ANY_FLOAT, Value::Float(1.0)),
    or("damage_per_block", NON_NEGATIVE, Value::Int(1)),
    flag("can_destroy_blocks_in_creative", true),
]);

static WEAPON: Schema = Record(&[
    or("item_damage_per_attack", NON_NEGATIVE, Value::Int(1)),
    or(
        "disable_blocking_for_seconds",
        NON_NEGATIVE_FLOAT,
        Value::Float(0.0),
    ),
]);

static ATTACK_RANGE: Schema = Record(&[
    or("min_reach", REACH, Value::Float(0.0)),
    or("max_reach", REACH, Value::Float(3.0)),
    or("min_creative_reach", REACH, Value::Float(0.0)),
    or("max_creative_reach", REACH, Value::Float(5.0)),
    or(
        "hitbox_margin",
        Float(Range::Closed(0.0, 1.0)),
        Value::Float(0.3),
    ),
    or(
        "mob_factor",
        Float(Range::Closed(0.0, 2.0)),
        Value::Float(1.0),
    ),
]);

static EQUIPPABLE: Schema = Record(&[
    required(
        "slot",
        // In `EquipmentSlot` id order.
        zero(&[
            "mainhand", "feet", "legs", "chest", "head", "offhand", "body", "saddle",
        ]),
    ),
    optional("equip_sound", Schema::Sound),
    optional("asset_id", Id),
    optional("camera_overlay", Id),
    optional("allowed_entities", HolderSet(&EntityType::REGISTRY)),
    flag("dispensable", true),
    flag("swappable", true),
    flag("damage_on_hurt", true),
    flag("equip_on_interact", false),
    flag("can_be_sheared", false),
    optional("shearing_sound", Schema::Sound),
]);

static ENCHANTABLE: Schema = Record(&[required("value", Schema::CheckedPositive)]);
static REPAIRABLE: Schema = Record(&[required("items", HolderSet(&Item::REGISTRY))]);
static VILLAGER_FOOD: Schema = Record(&[required("nutrition", POSITIVE)]);
static DAMAGE_RESISTANT: Schema =
    Record(&[required("types", HolderSet(&synced::DAMAGE_TYPE.registry))]);
static MOB_VISIBILITY: Schema = Record(&[
    required("targeting_entity_types", HolderSet(&EntityType::REGISTRY)),
    required("visibility", Float(Range::Closed(0.0, 10.0))),
]);

static EFFECT: Schema = Schema::Effect(true);
/// `PotionContents.customEffects()` hands out copies, which leave out the hidden effects:
/// vanilla writes none, to a file or to the network.
static POTION_EFFECT: Schema = Schema::Effect(false);

/// In `consume_effect_type` id order.
static CONSUME_EFFECT: Schema = Schema::Dispatch(
    &ConsumeEffectType::REGISTRY,
    &[
        // apply_effects
        Record(&[
            required("effects", List(&EFFECT)),
            or(
                "probability",
                Float(Range::Closed(0.0, 1.0)),
                Value::Float(1.0),
            ),
        ]),
        // remove_effects
        Record(&[required("effects", HolderSet(&MobEffect::REGISTRY))]),
        // clear_all_effects
        Record(&[]),
        // teleport_randomly
        Record(&[
            or("diameter", Float(Range::Positive), Value::Float(16.0)),
            flag("directional_particles", true),
        ]),
        // play_sound
        Record(&[required("sound", Schema::Sound)]),
    ],
);

static CONSUMABLE: Schema = Record(&[
    or("consume_seconds", NON_NEGATIVE_FLOAT, Value::Float(1.6)),
    or(
        "animation",
        // In `ItemUseAnimation` id order.
        zero(&[
            "none",
            "eat",
            "drink",
            "block",
            "bow",
            "trident",
            "crossbow",
            "spyglass",
            "toot_horn",
            "brush",
            "bundle",
            "spear",
        ]),
        Value::Int(1),
    ),
    optional("sound", Schema::Sound),
    flag("has_consume_particles", true),
    or("on_consume_effects", List(&CONSUME_EFFECT), NO_ITEMS),
]);

static DEATH_PROTECTION: Schema = Record(&[or("death_effects", List(&CONSUME_EFFECT), NO_ITEMS)]);

static STEW_EFFECT: Schema = Record(&[
    required("id", Holder(&MobEffect::REGISTRY)),
    or("duration", VarInt(i32::MIN, i32::MAX), Value::Int(160)),
]);

static POTION_RECORD: Schema = Record(&[
    optional("potion", Holder(&Potion::REGISTRY)),
    optional("custom_color", Schema::Int),
    or("custom_effects", List(&POTION_EFFECT), NO_ITEMS),
    optional("custom_name", Schema::Text),
]);
static POTION_CONTENTS: Schema = Schema::Potion(&POTION_RECORD);

static DAMAGE_REDUCTION: Schema = Record(&[
    or(
        "horizontal_blocking_angle",
        Float(Range::Positive),
        Value::Float(90.0),
    ),
    optional("type", HolderSet(&synced::DAMAGE_TYPE.registry)),
    required("base", ANY_FLOAT),
    required("factor", ANY_FLOAT),
]);

fn floats(values: &[f32]) -> impl Iterator<Item = Option<Value>> {
    values.iter().map(|&v| Some(Value::Float(v)))
}

/// One reduction of 100% of the damage (`base` 0, `factor` 1) within 90 degrees.
fn default_reductions() -> Value {
    let mut reduction: Vec<_> = floats(&[90.0]).collect();
    reduction.push(None);
    reduction.extend(floats(&[0.0, 1.0]));
    Value::List(vec![Value::Record(reduction)])
}

fn default_item_damage() -> Value {
    Value::Record(floats(&[1.0, 0.0, 1.0]).collect())
}

const fn built(name: &'static str, schema: Schema, value: fn() -> Value) -> Field {
    let presence = Presence::Built(value);
    Field {
        name,
        schema,
        presence,
    }
}

static ITEM_DAMAGE: [Field; 3] = [
    required("threshold", NON_NEGATIVE_FLOAT),
    required("base", ANY_FLOAT),
    required("factor", ANY_FLOAT),
];

static BLOCKS_ATTACKS: Schema = Record(&[
    or("block_delay_seconds", NON_NEGATIVE_FLOAT, Value::Float(0.0)),
    or(
        "disable_cooldown_scale",
        NON_NEGATIVE_FLOAT,
        Value::Float(1.0),
    ),
    built(
        "damage_reductions",
        List(&DAMAGE_REDUCTION),
        default_reductions,
    ),
    built("item_damage", Record(&ITEM_DAMAGE), default_item_damage),
    optional("bypassed_by", HolderSet(&synced::DAMAGE_TYPE.registry)),
    optional("block_sound", Schema::Sound),
    optional("disabled_sound", Schema::Sound),
]);

static TRIM: Schema = Record(&[
    required(
        "material",
        Schema::HolderOrDirect(&synced::TRIM_MATERIAL.registry),
    ),
    required(
        "pattern",
        Schema::HolderOrDirect(&synced::TRIM_PATTERN.registry),
    ),
]);

/// `PotDecorations`: what each side was made of.
static POT_DECORATIONS: Schema = Record(&[
    optional("back", Schema::Template),
    optional("left", Schema::Template),
    optional("right", Schema::Template),
    optional("front", Schema::Template),
]);
static BANNER_PATTERNS: Schema = List(&Record(&[
    required(
        "pattern",
        Schema::HolderOrDirect(&synced::BANNER_PATTERN.registry),
    ),
    required("color", DYE),
]));

static PIERCING_WEAPON: Schema = Record(&[
    flag("deals_knockback", true),
    flag("dismounts", false),
    optional("sound", Schema::Sound),
    optional("hit_sound", Schema::Sound),
]);

static CONDITION: [Field; 3] = [
    required("max_duration_ticks", NON_NEGATIVE),
    or("min_speed", ANY_FLOAT, Value::Float(0.0)),
    or("min_relative_speed", ANY_FLOAT, Value::Float(0.0)),
];

const fn condition(name: &'static str) -> Field {
    optional(name, Record(&CONDITION))
}

static KINETIC_WEAPON: Schema = Record(&[
    or("contact_cooldown_ticks", NON_NEGATIVE, Value::Int(10)),
    or("delay_ticks", NON_NEGATIVE, Value::Int(0)),
    condition("dismount_conditions"),
    condition("knockback_conditions"),
    condition("damage_conditions"),
    or("forward_movement", ANY_FLOAT, Value::Float(0.0)),
    or("damage_multiplier", ANY_FLOAT, Value::Float(1.0)),
    optional("sound", Schema::Sound),
    optional("hit_sound", Schema::Sound),
]);

static FIREWORK_EXPLOSION: Schema = Record(&[
    required(
        "shape",
        Schema::Enum(
            &["small_ball", "large_ball", "star", "creeper", "burst"],
            Ids::Zero,
        ),
    ),
    built("colors", List(&Schema::Int), no_entries),
    built("fade_colors", List(&Schema::Int), no_entries),
    flag("has_trail", false),
    flag("has_twinkle", false),
]);

static FIREWORKS: Schema = Record(&[
    or("flight_duration", Schema::UnsignedByte, Value::Int(0)),
    built(
        "explosions",
        Schema::ListOfAtMost(256, &FIREWORK_EXPLOSION),
        no_entries,
    ),
]);

fn no_entries() -> Value {
    Value::List(Vec::new())
}

/// The shape of a component described here; `None` for the others.
pub(super) fn schema(kind: Kind) -> Option<&'static Schema> {
    macro_rules! holder {
        ($registry:expr) => {
            &const { Holder($registry) }
        };
    }
    Some(match kind {
        Kind::CONTAINER => &Schema::Container,
        Kind::TRIM => &TRIM,
        Kind::FIREWORKS => &FIREWORKS,
        Kind::FIREWORK_EXPLOSION => &FIREWORK_EXPLOSION,
        Kind::BANNER_PATTERNS => &BANNER_PATTERNS,
        Kind::POT_DECORATIONS => &POT_DECORATIONS,
        Kind::BUNDLE_CONTENTS => &const { Schema::Stacks(usize::MAX) },
        Kind::CHARGED_PROJECTILES => &const { Schema::Stacks(1024) },
        Kind::USE_EFFECTS => &USE_EFFECTS,
        Kind::CONSUMABLE => &CONSUMABLE,
        Kind::DEATH_PROTECTION => &DEATH_PROTECTION,
        Kind::SUSPICIOUS_STEW_EFFECTS => &const { List(&STEW_EFFECT) },
        Kind::POTION_CONTENTS => &POTION_CONTENTS,
        Kind::BLOCKS_ATTACKS => &BLOCKS_ATTACKS,
        Kind::PIERCING_WEAPON => &PIERCING_WEAPON,
        Kind::KINETIC_WEAPON => &KINETIC_WEAPON,
        Kind::MINIMUM_ATTACK_CHARGE => &const { Float(Range::Closed(0.0, 1.0)) },
        Kind::DAMAGE_TYPE => holder!(&synced::DAMAGE_TYPE.registry),
        Kind::RARITY => &RARITY,
        Kind::CUSTOM_MODEL_DATA => &CUSTOM_MODEL_DATA,
        Kind::TOOLTIP_DISPLAY => &TOOLTIP_DISPLAY,
        Kind::INTANGIBLE_PROJECTILE => &Schema::NbtUnit,
        Kind::FOOD => &FOOD,
        Kind::USE_COOLDOWN => &USE_COOLDOWN,
        Kind::DAMAGE_RESISTANT => &DAMAGE_RESISTANT,
        Kind::TOOL => &TOOL,
        Kind::WEAPON => &WEAPON,
        Kind::ATTACK_RANGE => &ATTACK_RANGE,
        Kind::ENCHANTABLE => &ENCHANTABLE,
        Kind::EQUIPPABLE => &EQUIPPABLE,
        Kind::REPAIRABLE => &REPAIRABLE,
        Kind::GLIDER | Kind::WAXED => &UNIT,
        Kind::TOOLTIP_STYLE | Kind::NOTE_BLOCK_SOUND => &Id,
        Kind::ATTACK_ANIMATION | Kind::INTERACT_ANIMATION => &SWING,
        Kind::VILLAGER_FOOD => &VILLAGER_FOOD,
        Kind::DYE
        | Kind::BASE_COLOR
        | Kind::WOLF_COLLAR
        | Kind::CAT_COLLAR
        | Kind::SHEEP_COLOR
        | Kind::SHULKER_COLOR
        | Kind::CUSHION_COLOR
        | Kind::TROPICAL_FISH_BASE_COLOR
        | Kind::TROPICAL_FISH_PATTERN_COLOR => &DYE,
        Kind::DYED_COLOR => &Schema::Rgb,
        Kind::MAP_ID => &const { VarInt(i32::MIN, i32::MAX) },
        Kind::LODESTONE_TRACKER => &LODESTONE_TRACKER,
        Kind::POTION_DURATION_SCALE => &NON_NEGATIVE_FLOAT,
        Kind::OMINOUS_BOTTLE_AMPLIFIER => &const { VarInt(0, 4) },
        Kind::BREAK_SOUND => &Schema::Sound,
        Kind::MOB_VISIBILITY => &MOB_VISIBILITY,
        Kind::PROVIDES_BANNER_PATTERNS => &const { HolderSet(&synced::BANNER_PATTERN.registry) },
        Kind::FOX_VARIANT => &FOX,
        Kind::SALMON_SIZE => &SALMON,
        Kind::PARROT_VARIANT => &PARROT,
        Kind::TROPICAL_FISH_PATTERN => &TROPICAL_FISH,
        Kind::MOOSHROOM_VARIANT => &MOOSHROOM,
        Kind::RABBIT_VARIANT => &RABBIT,
        Kind::HORSE_VARIANT => &HORSE,
        Kind::LLAMA_VARIANT => &LLAMA,
        Kind::AXOLOTL_VARIANT => &AXOLOTL,
        Kind::VILLAGER_VARIANT => holder!(&VillagerType::REGISTRY),
        Kind::WOLF_VARIANT => holder!(&synced::WOLF_VARIANT.registry),
        Kind::WOLF_SOUND_VARIANT => holder!(&synced::WOLF_SOUND_VARIANT.registry),
        Kind::PIG_VARIANT => holder!(&synced::PIG_VARIANT.registry),
        Kind::PIG_SOUND_VARIANT => holder!(&synced::PIG_SOUND_VARIANT.registry),
        Kind::COW_VARIANT => holder!(&synced::COW_VARIANT.registry),
        Kind::COW_SOUND_VARIANT => holder!(&synced::COW_SOUND_VARIANT.registry),
        Kind::CHICKEN_VARIANT => holder!(&synced::CHICKEN_VARIANT.registry),
        Kind::CHICKEN_SOUND_VARIANT => holder!(&synced::CHICKEN_SOUND_VARIANT.registry),
        Kind::ZOMBIE_NAUTILUS_VARIANT => holder!(&synced::ZOMBIE_NAUTILUS_VARIANT.registry),
        Kind::FROG_VARIANT => holder!(&synced::FROG_VARIANT.registry),
        Kind::CAT_VARIANT => holder!(&synced::CAT_VARIANT.registry),
        Kind::CAT_SOUND_VARIANT => holder!(&synced::CAT_SOUND_VARIANT.registry),
        Kind::PROVIDES_POTTERY_PATTERN => holder!(&synced::DECORATED_POT_PATTERN.registry),
        _ => return None,
    })
}

/// The `SoundEvent` registry.
pub(super) static SOUNDS: &Registry = &SoundEvent::REGISTRY;
