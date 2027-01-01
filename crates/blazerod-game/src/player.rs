//! A player's state and file, without networking (`ServerPlayer`, `PrepareSpawnTask`).
//!
//! Only the fields that joining the game and walking use are read. The rest of the file (inventory,
//! attributes, fields from other servers) is preserved and rewritten.
//!
//! ```text
//! // Join. An error from `load_player` is returned: connection refused, nothing is written.
//! let data = dir.load_player(uuid)?.value;
//! let player = Player::join(data, &rules, |dimension, around| {
//!     spawn::find_spawn(|pos| store.chunk(dimension, pos), around, game_type, 10, random)
//! })?;
//! // Leave.
//! dir.save_player(uuid, player.save(uuid))?;
//! ```

use crate::respawn::RespawnPoint;
use std::sync::Arc;

use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::GlobalPos;
use blazerod_protocol::play::clientbound::{self, PreviousGameType, SpawnInfo};
use blazerod_protocol::{BlockPos, Identifier, VarInt};
use blazerod_world::flat::FlatSettings;
use blazerod_world::save::{GameType, Spawn};

use crate::advancements::Advancements;
use crate::effect::Effects;
use crate::inventory::{Inventory, OFFHAND, Slot};
use crate::recipe_book::RecipeBook;
use crate::stats::Statistics;
use blazerod_data::Item;

mod attributes;
mod equipped;
mod invalid;

#[cfg(test)]
pub(crate) use attributes::WALKED;
pub(crate) use attributes::{
    ATTRIBUTES, COUNT as ATTRIBUTE_COUNT, MOST_SENT, OPERATIONS, Range, Synced, attribute,
    attribute_with, entry as attribute_entry, every_entry, index_of, set_base, set_modifier,
};
use attributes::{MAX_ABSORPTION, MAX_HEALTH, SAFE_FALL_DISTANCE, SCALE};
pub(crate) use attributes::{effect_modifiers, player_range};
pub(crate) use equipped::{EQUIPMENT, FEET_SLOT, HEAD_SLOT};

/// `getMaxAirSupply`.
pub(crate) const MAX_AIR: i32 = 300;
/// `getTicksRequiredToFreeze`.
pub(crate) const FULLY_FROZEN: i32 = 140;
const OVERWORLD: &str = "minecraft:overworld";
const FALL_DAMAGE_MULTIPLIER: (f64, f64, f64) = (1.0, 0.0, 100.0);
const OXYGEN_BONUS: (f64, f64, f64) = (0.0, 0.0, 1024.0);
const BURNING_TIME: (f64, f64, f64) = (1.0, 0.0, 1024.0);

/// `Abilities`, with its default values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Abilities {
    pub invulnerable: bool,
    pub flying: bool,
    pub may_fly: bool,
    pub instabuild: bool,
    pub may_build: bool,
    pub flying_speed: f32,
    pub walking_speed: f32,
}

impl Default for Abilities {
    fn default() -> Self {
        Self {
            invulnerable: false,
            flying: false,
            may_fly: false,
            instabuild: false,
            may_build: true,
            flying_speed: 0.05,
            walking_speed: 0.1,
        }
    }
}

impl Abilities {
    /// `GameType.updatePlayerAbilities`.
    pub fn apply(&mut self, mode: GameType) {
        let creative = mode == GameType::Creative;
        let spectator = mode == GameType::Spectator;
        self.may_fly = creative || spectator;
        self.instabuild = creative;
        self.invulnerable = creative || spectator;
        // In creative mode, ongoing flight is kept.
        if !creative {
            self.flying = spectator;
        }
        self.may_build = !matches!(mode, GameType::Adventure | GameType::Spectator);
    }
}

/// What the server and the world impose on an arriving player.
#[derive(Debug, Clone, Copy)]
pub struct JoinRules<'a> {
    /// World game mode (`level.dat`).
    pub default_game_mode: GameType,
    /// `server.properties` mode when `force-gamemode` is `true`.
    pub forced_game_mode: Option<GameType>,
    /// Loaded dimensions.
    pub dimensions: &'a [&'a str],
    /// World spawn point.
    pub spawn: &'a Spawn,
    /// Yaw drawn by vanilla in the entity constructor; it is only used if the saved rotation is not
    /// finite.
    pub random_yaw: f32,
}

/// File that vanilla reads then rejects: the connection is refused and nothing is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidPlayer {
    Position,
    SelectedSlot,
}

impl std::fmt::Display for InvalidPlayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Position => "Entity has invalid position",
            Self::SelectedSlot => "Invalid selected slot",
        })
    }
}

impl std::error::Error for InvalidPlayer {}

#[derive(Debug, Clone)]
pub struct Player {
    /// The dimension and the place of their file, when they were set down at the spawn for a
    /// dimension which is not open; it is not written.
    pub set_down_from: Option<Box<(Identifier, [f64; 3])>>,
    /// The dimension and the place which stay in their file while they play elsewhere: their
    /// dimension could not be opened. Gone once they respawn or travel.
    pub kept_place: Option<Box<(Identifier, [f64; 3])>>,
    /// A new player of a dimension whose chunks the file thread does not read: their place
    /// is still to be searched around the world's spawn, where they are until then.
    pub unplaced: bool,
    pub dimension: Identifier,
    pub position: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    /// Where a smash or a burst forgave the fall from (`currentImpulseImpactPos`), and the ticks
    /// of grace left: the game keeps them here for the file.
    pub impulse: Option<[f64; 3]>,
    pub impulse_grace: u32,
    /// `Motion` on arrival: the velocity the others receive with the spawn.
    pub motion: [f64; 3],
    /// The height of the current fall.
    pub fall_distance: f64,
    pub game_mode: GameType,
    pub previous_game_mode: Option<GameType>,
    pub abilities: Abilities,
    pub health: f32,
    /// From the file's attributes, which effects change, like those below.
    pub max_health: f32,
    pub max_absorption: f32,
    /// Hearts which go before the health (`AbsorptionAmount`).
    pub absorption: f32,
    pub safe_fall_distance: f64,
    /// `Attributes.SCALE`, kept beside the attributes like the ones around it.
    pub scale: f32,
    /// `Attributes.MOVEMENT_EFFICIENCY`, read at every movement.
    pub movement_efficiency: f32,
    /// `remainingFireTicks`: burning above 0, the immunity left below.
    pub fire_ticks: i32,
    /// `airSupply`: the breaths left under water.
    pub air: i32,
    /// `ticksFrozen`: how far the powder snow has taken them.
    pub ticks_frozen: i32,
    pub fall_damage_multiplier: f64,
    /// The attributes of those names, read at every tick: see `recompute_attributes`.
    pub(crate) oxygen_bonus: f64,
    pub(crate) burning_time: f64,
    pub effects: Effects,
    /// `deathTime`: the ticks spent dead.
    pub death_time: i16,
    /// The `Invulnerable` flag of the entity, apart from the ability.
    pub invulnerable: bool,
    pub food: i32,
    pub saturation: f32,
    /// What was done since the last point of saturation or food (`foodExhaustionLevel`).
    pub exhaustion: f32,
    /// The ticks towards the next healing or starvation (`foodTickTimer`).
    pub food_timer: i32,
    pub xp_progress: f32,
    pub xp_level: i32,
    pub xp_total: i32,
    /// `XpSeed`, what the offers of an enchanting table are drawn from.
    pub xp_seed: i32,
    /// Action bar slot, from 0 to 8.
    pub selected_slot: u8,
    pub score: i32,
    pub portal_cooldown: i32,
    pub last_death: Option<GlobalPos>,
    /// The point of the last bed used.
    pub respawn: Option<RespawnPoint>,
    /// The head of the bed lain in.
    pub sleeping: Option<BlockPos>,
    /// Where they left the overworld for the Nether (`enteredNetherPosition`).
    pub entered_nether: Option<[f64; 3]>,
    /// `sleepCounter`: ticks asleep, up to 100, then a few after getting up.
    pub sleep_timer: i16,
    /// The file read, empty for a new player. Never modified, hence shared by the copies.
    file: Arc<Compound>,
    /// The inventory, read from the file the first time it changes. Shared likewise, until the next
    /// change: copying a player to write them outside the tick costs almost nothing.
    moved: Option<Arc<Inventory>>,
    /// The recipes known, shared by the copies like the inventory.
    pub book: Arc<RecipeBook>,
    /// The recipe advancements earned: their own file, which who loads the player gives.
    pub advancements: Arc<Advancements>,
    /// The statistics: their own file too.
    pub statistics: Arc<Statistics>,
    /// What the equipment gives to the attributes.
    equipped: equipped::Equipped,
}

impl Player {
    /// The `Tags` of the file.
    pub(crate) fn tags(&self) -> Option<&blazerod_nbt::Tag> {
        self.file.get("Tags")
    }

    pub(crate) fn set_tags(&mut self, tags: blazerod_nbt::Tag) {
        put_tags(Arc::make_mut(&mut self.file), tags);
    }
}

/// `compound` without the entries `dropped`.
fn without(compound: &Compound, dropped: &[&str]) -> Compound {
    let mut kept = Compound::new();
    for (key, value) in compound.iter() {
        if !dropped.iter().any(|d| key.as_bytes() == d.as_bytes()) {
            kept.insert(key.clone(), value.clone());
        }
    }
    kept
}

/// Writes the list of `Tags` of an entity in its file: none at all when it is empty.
pub(crate) fn put_tags(file: &mut Compound, tags: blazerod_nbt::Tag) {
    if matches!(&tags, blazerod_nbt::Tag::List(list) if list.is_empty()) {
        *file = without(file, &["Tags"]);
    } else {
        file.insert("Tags", tags);
    }
}

#[cfg(test)]
impl Player {
    /// Gives the file this list of attributes.
    pub(crate) fn set_file_attributes(&mut self, list: blazerod_nbt::Tag) {
        Arc::make_mut(&mut self.file).insert("attributes", list);
    }
}

impl Player {
    /// `force-gamemode` for a player read before the default mode changed, and not yet placed.
    pub fn force_game_mode(&mut self, mode: GameType) {
        self.game_mode = mode;
        self.abilities.apply(mode);
    }

    /// The player on arrival, read from `data` (`None` for a new player). `find_spawn` receives the
    /// dimension and the world spawn point; it is only called without a saved position.
    ///
    /// A missing or wrongly typed field takes vanilla's value; the latter are logged.
    pub fn join(
        data: Option<Compound>,
        rules: &JoinRules,
        find_spawn: impl FnOnce(&Identifier, [i32; 3]) -> [f64; 3],
    ) -> Result<Self, InvalidPlayer> {
        let file = data.unwrap_or_default();
        let invalid = invalid::fields(&file);
        if !invalid.is_empty() {
            let fields = invalid.join(", ");
            log::warn!("Serialization errors in player data, default values used for: {fields}");
        }
        let tag = |key| file.get(key);
        let int = |key, default| tag(key).and_then(get_int).unwrap_or(default);
        let float = |key, default| tag(key).and_then(get_float).unwrap_or(default);

        // `ServerPlayer.SavedPosition`: each field is read separately.
        let saved_dimension = tag("Dimension").and_then(identifier);
        let dimension = saved_dimension
            .as_ref()
            .map(Identifier::as_str)
            .into_iter()
            .chain([rules.spawn.dimension.as_str()])
            .find(|name| rules.dimensions.contains(name))
            .unwrap_or(OVERWORLD);
        // The names in `dimensions` come from the server: always valid.
        let dimension = Identifier::parse(dimension).unwrap_or_else(|_| overworld());
        let position = match tag("Pos").and_then(vector::<3>) {
            // `Math.clamp` keeps NaN, which `Entity.load` then rejects. An infinity is clamped
            // there, then `snapTo` restores the value read.
            Some(pos) if pos.iter().any(|c| c.is_nan()) => return Err(InvalidPlayer::Position),
            Some(pos) => pos,
            None => find_spawn(&dimension, rules.spawn.pos),
        };
        let angle = tag("Rotation")
            .and_then(vector::<2>)
            .map_or([rules.spawn.yaw, rules.spawn.pitch], |r| {
                r.map(|a| a as f32)
            });
        // `setYRot` and `setXRot` ignore a non-finite value.
        let yaw = Some(angle[0]).filter(|a| a.is_finite());
        let pitch = Some(angle[1]).filter(|a| a.is_finite());

        let initial_mode = rules.forced_game_mode.unwrap_or(rules.default_game_mode);
        let mode = |key| tag(key).and_then(codec_int).map(game_type);
        let game_mode = rules
            .forced_game_mode
            .or_else(|| mode("playerGameType"))
            .unwrap_or(rules.default_game_mode);
        // As in vanilla: the constructor, then the file, then the mode read.
        let mut abilities = Abilities::default();
        abilities.apply(initial_mode);
        if let Some(Tag::Compound(saved)) = tag("abilities") {
            abilities = read_abilities(saved);
        }
        abilities.apply(game_mode);

        let attribute = |name, range| attribute(tag("attributes"), name, range);
        let max_health = attribute("minecraft:max_health", MAX_HEALTH) as f32;
        let health = float("Health", max_health);
        // `Math.clamp` keeps NaN; `-0.0` becomes `0.0`.
        let health = match health {
            h if h <= 0.0 => 0.0,
            h if h > max_health => max_health,
            h => h,
        };

        let slot = int("SelectedItemSlot", 0);
        let selected_slot = u8::try_from(slot)
            .ok()
            .filter(|&s| s < 9)
            .ok_or(InvalidPlayer::SelectedSlot)?;

        let book = Arc::new(RecipeBook::read(tag("recipeBook")));
        Ok(Self {
            set_down_from: None,
            kept_place: None,
            unplaced: false,
            dimension,
            position,
            yaw: yaw.unwrap_or(rules.random_yaw % 360.0),
            pitch: pitch.map_or(0.0, |p| (p % 360.0).clamp(-90.0, 90.0)),
            on_ground: tag("OnGround").and_then(get_bool).unwrap_or(false),
            // `Entity.load`: an axis of more than 10 blocks per tick is zeroed.
            motion: tag("Motion")
                .and_then(vector::<3>)
                .map(|motion| motion.map(|v| if v.abs() > 10.0 { 0.0 } else { v }))
                // `setDeltaMovement`: a velocity which is not finite is not taken.
                .filter(|motion| motion.iter().all(|v| v.is_finite()))
                .unwrap_or_default(),
            fall_distance: tag("fall_distance").and_then(number).unwrap_or(0.0),
            impulse: tag("current_explosion_impact_pos")
                .and_then(vector::<3>)
                .filter(|from| from.iter().all(|v| v.is_finite())),
            impulse_grace: tag("current_impulse_context_reset_grace_time")
                .and_then(codec_int)
                .map_or(0, |ticks| u32::try_from(ticks).unwrap_or(0)),
            game_mode,
            previous_game_mode: mode("previousPlayerGameType"),
            abilities,
            health,
            max_absorption: attribute("minecraft:max_absorption", MAX_ABSORPTION) as f32,
            // Not checked by vanilla: a negative or NaN one holds nothing.
            absorption: float("AbsorptionAmount", 0.0).max(0.0),
            effects: Effects::read(tag("active_effects")),
            fire_ticks: int("Fire", 0),
            air: int("Air", MAX_AIR),
            ticks_frozen: int("TicksFrozen", 0),
            food: int("foodLevel", 20),
            saturation: float("foodSaturationLevel", 5.0),
            exhaustion: float("foodExhaustionLevel", 0.0),
            food_timer: int("foodTickTimer", 0),
            // Vanilla takes what the file says. It tells its client when the total changes, we
            // when any of the three does, and a NaN never equals what was sent.
            // `clamp` keeps a NaN, which `max` then makes 0.
            xp_progress: float("XpP", 0.0).clamp(0.0, 1.0).max(0.0),
            xp_level: int("XpLevel", 0).max(0),
            xp_total: int("XpTotal", 0).max(0),
            xp_seed: int("XpSeed", 0),
            selected_slot,
            score: int("Score", 0),
            portal_cooldown: int("PortalCooldown", 0),
            last_death: tag("LastDeathLocation").and_then(global_pos),
            respawn: tag("respawn").and_then(RespawnPoint::read),
            sleeping: tag("sleeping_pos").and_then(block_pos),
            entered_nether: tag("entered_nether_pos").and_then(vector::<3>),
            sleep_timer: int("SleepTimer", 0) as i16,
            max_health,
            safe_fall_distance: attribute("minecraft:safe_fall_distance", SAFE_FALL_DISTANCE),
            scale: attribute("minecraft:scale", SCALE) as f32,
            movement_efficiency: attribute("minecraft:movement_efficiency", (0.0, 0.0, 1.0)) as f32,
            fall_damage_multiplier: attribute(
                "minecraft:fall_damage_multiplier",
                FALL_DAMAGE_MULTIPLIER,
            ),
            oxygen_bonus: attribute("minecraft:oxygen_bonus", OXYGEN_BONUS),
            burning_time: attribute("minecraft:burning_time", BURNING_TIME),
            death_time: int("DeathTime", 0).try_into().unwrap_or(0),
            invulnerable: tag("Invulnerable").and_then(codec_int).unwrap_or(0) != 0,
            file: Arc::new(file),
            moved: None,
            book,
            advancements: Arc::default(),
            statistics: Arc::default(),
            equipped: Default::default(),
        })
    }

    /// What a respawn leaves behind of the old entity (`ServerPlayer.restoreFrom`): the state
    /// which only the file holds, and the modifiers of the attributes.
    pub(crate) fn reborn(&mut self) {
        const OF_THE_DEAD: [&str; 6] = [
            "AbsorptionAmount",
            "Air",
            "Fire",
            "Invulnerable",
            "TicksFrozen",
            "active_effects",
        ];
        let mut file = without(&self.file, &OF_THE_DEAD);
        if let Some(Tag::List(list)) = file.get("attributes") {
            let base = |entry: &Tag| match entry {
                Tag::Compound(entry) => Tag::Compound(without(entry, &["modifiers"])),
                other => other.clone(),
            };
            let list = list.iter().map(base).collect();
            file.insert("attributes", Tag::List(list));
        }
        let of = |name, range| attribute(file.get("attributes"), name, range);
        self.max_health = of("minecraft:max_health", MAX_HEALTH) as f32;
        self.max_absorption = of("minecraft:max_absorption", MAX_ABSORPTION) as f32;
        self.absorption = 0.0;
        self.safe_fall_distance = of("minecraft:safe_fall_distance", SAFE_FALL_DISTANCE);
        self.scale = of("minecraft:scale", SCALE) as f32;
        self.movement_efficiency = of("minecraft:movement_efficiency", (0.0, 0.0, 1.0)) as f32;
        self.fall_damage_multiplier =
            of("minecraft:fall_damage_multiplier", FALL_DAMAGE_MULTIPLIER);
        self.oxygen_bonus = of("minecraft:oxygen_bonus", OXYGEN_BONUS);
        self.burning_time = of("minecraft:burning_time", BURNING_TIME);
        self.invulnerable = false;
        self.effects.clear();
        self.fire_ticks = 0;
        self.air = MAX_AIR;
        self.ticks_frozen = 0;
        // The new entity has nothing applied: the first tick applies what was kept.
        self.equipped = Default::default();
        self.file = Arc::new(file);
    }

    /// The inventory.
    #[must_use]
    pub fn inventory(&self) -> Inventory {
        let read = || Inventory::read(&self.file);
        self.moved.as_deref().cloned().unwrap_or_else(read)
    }

    /// The items in the main hand and in the other one. Asked at every tick while creatures
    /// live: an inventory which nothing has changed is not read whole.
    pub(crate) fn hands(&self) -> [Item; 2] {
        let selected = usize::from(self.selected_slot);
        match &self.moved {
            Some(inventory) => [selected, OFFHAND].map(|slot| match inventory.slots.get(slot) {
                Some(Slot::Stack(stack)) => stack.kind.item,
                _ => Item::AIR,
            }),
            None => crate::inventory::hands(&self.file, selected),
        }
    }

    /// `getXpNeededForNextLevel`.
    fn experience_for_next_level(&self) -> f32 {
        let level = self.xp_level;
        let needed = match level {
            30.. => (level - 30).saturating_mul(9).saturating_add(112),
            15.. => 37 + (level - 15) * 5,
            _ => 7 + level * 2,
        };
        needed as f32
    }

    /// `giveExperiencePoints`, for `points` gained or, below zero, lost. Returns the first
    /// level gained which is a multiple of five.
    pub(crate) fn give_experience(&mut self, points: i32) -> Option<i32> {
        self.score = self.score.saturating_add(points);
        self.xp_total = self.xp_total.saturating_add(points).max(0);
        self.xp_progress += points as f32 / self.experience_for_next_level();
        while self.xp_progress < 0.0 {
            let short = self.xp_progress * self.experience_for_next_level();
            let had_one = self.xp_level > 0;
            self.give_levels(-1);
            self.xp_progress = match had_one {
                true => 1.0 + short / self.experience_for_next_level(),
                false => 0.0,
            };
        }
        let mut fifth = None;
        while self.xp_progress >= 1.0 {
            let over = (self.xp_progress - 1.0) * self.experience_for_next_level();
            if let Some(level) = self.give_levels(1) {
                fifth.get_or_insert(level);
            }
            self.xp_progress = over / self.experience_for_next_level();
        }
        fifth
    }

    /// `giveExperienceLevels`. Returns the level reached if it is gained and a multiple of
    /// five. Below zero, all experience is gone.
    pub(crate) fn give_levels(&mut self, levels: i32) -> Option<i32> {
        self.xp_level = self.xp_level.saturating_add(levels);
        if self.xp_level < 0 {
            (self.xp_progress, self.xp_level, self.xp_total) = (0.0, 0, 0);
        }
        (levels > 0 && self.xp_level % 5 == 0).then_some(self.xp_level)
    }

    /// `setExperiencePoints`, within the level: `false` for more than the level holds.
    pub(crate) fn set_points(&mut self, points: i32) -> bool {
        let needed = self.experience_for_next_level();
        if points as f32 >= needed {
            return false;
        }
        let most = (needed - 1.0) / needed;
        self.xp_progress = (points as f32 / needed).clamp(0.0, most);
        true
    }

    /// The points gathered towards the next level.
    pub(crate) fn points(&self) -> i32 {
        (self.xp_progress * self.experience_for_next_level()).floor() as i32
    }

    /// The inventory to modify, kept from then on.
    pub fn inventory_mut(&mut self) -> &mut Inventory {
        let file = &self.file;
        let inventory = self
            .moved
            .get_or_insert_with(|| Arc::new(Inventory::read(file)));
        Arc::make_mut(inventory)
    }

    /// The inventory if it may have changed since the file was read.
    pub(crate) fn changed_inventory(&self) -> Option<&Inventory> {
        self.moved.as_deref()
    }

    /// The player was read from a file.
    #[must_use]
    pub fn loaded(&self) -> bool {
        !self.file.is_empty()
    }

    /// The content to give to `WorldDir::save_player`: the file read, with the managed fields
    /// replaced (`Entity.saveWithoutId`, `addAdditionalSaveData`).
    #[must_use]
    pub fn save(&self, uuid: u128) -> Compound {
        self.written(uuid, true)
    }

    /// `saveWithoutId` of who plays, as commands read it: the slots as they are, without
    /// what the window holds, and no `DataVersion`, which the file alone has.
    pub(crate) fn data(&self, uuid: u128) -> Compound {
        let written = self.written(uuid, false);
        crate::block_data::without(&written, &["DataVersion"])
    }

    fn written(&self, uuid: u128, stow: bool) -> Compound {
        let mut data = Compound::new();
        for (key, value) in self.file.iter() {
            // Absent in vanilla when they have no value.
            let absent = (self.previous_game_mode.is_none()
                && key.as_bytes() == b"previousPlayerGameType")
                || (self.last_death.is_none() && key.as_bytes() == b"LastDeathLocation")
                || (self.respawn.is_none() && key.as_bytes() == b"respawn")
                || (self.sleeping.is_none() && key.as_bytes() == b"sleeping_pos")
                || (self.entered_nether.is_none() && key.as_bytes() == b"entered_nether_pos")
                || (self.effects.is_empty() && key.as_bytes() == b"active_effects")
                || (self.ticks_frozen <= 0 && key.as_bytes() == b"TicksFrozen")
                || (self.absorption == 0.0 && key.as_bytes() == b"AbsorptionAmount")
                || (self.impulse.is_none() && key.as_bytes() == b"current_explosion_impact_pos");
            if !absent {
                data.insert(key.clone(), value.clone());
            }
        }
        let mut put = |key: &str, tag| {
            data.insert(key, tag);
        };
        // What the file says while their dimension cannot be opened: where they were there.
        let kept = self.kept_place.as_deref().filter(|_| stow);
        let (dimension, position) = match kept {
            Some((dimension, position)) => (dimension, *position),
            None => (&self.dimension, self.position),
        };
        let (motion, fall) = match kept {
            Some(_) => ([0.0; 3], 0.0),
            None => (self.motion, self.fall_distance),
        };
        put("Pos", Tag::List(position.map(Tag::Double).to_vec()));
        put(
            "Rotation",
            Tag::List(vec![Tag::Float(self.yaw), Tag::Float(self.pitch)]),
        );
        put("OnGround", Tag::Byte(self.on_ground.into()));
        put("Motion", Tag::List(motion.map(Tag::Double).to_vec()));
        put("fall_distance", Tag::Double(fall));
        let grace = i32::try_from(self.impulse_grace).unwrap_or(i32::MAX);
        put("current_impulse_context_reset_grace_time", Tag::Int(grace));
        if let Some(from) = self.impulse {
            let from = from.map(Tag::Double).to_vec();
            put("current_explosion_impact_pos", Tag::List(from));
        }
        put("PortalCooldown", Tag::Int(self.portal_cooldown));
        let words = [96, 64, 32, 0].map(|shift| (uuid >> shift) as i32);
        put("UUID", Tag::IntArray(words.to_vec()));
        put("Health", Tag::Float(self.health));
        // Vanilla writes a zero too, which reads the same as nothing.
        if self.absorption != 0.0 {
            put("AbsorptionAmount", Tag::Float(self.absorption));
        }
        if let Some(effects) = self.effects.write() {
            put("active_effects", effects);
        }
        put("DeathTime", Tag::Short(self.death_time));
        put("Dimension", Tag::String(dimension.as_str().into()));
        put("playerGameType", Tag::Int(self.game_mode as i32));
        if let Some(previous) = self.previous_game_mode {
            put("previousPlayerGameType", Tag::Int(previous as i32));
        }
        let mut abilities = match self.file.get("abilities") {
            Some(Tag::Compound(saved)) => saved.clone(),
            _ => Compound::new(),
        };
        let a = &self.abilities;
        for (key, value) in [
            ("invulnerable", a.invulnerable),
            ("flying", a.flying),
            ("mayfly", a.may_fly),
            ("instabuild", a.instabuild),
            ("mayBuild", a.may_build),
        ] {
            abilities.insert(key, Tag::Byte(value.into()));
        }
        abilities.insert("flySpeed", Tag::Float(a.flying_speed));
        abilities.insert("walkSpeed", Tag::Float(a.walking_speed));
        put("abilities", Tag::Compound(abilities));
        // A short in the file.
        let fire = self.fire_ticks.clamp(i16::MIN.into(), i16::MAX.into()) as i16;
        put("Fire", Tag::Short(fire));
        let air = self.air.clamp(i16::MIN.into(), i16::MAX.into()) as i16;
        put("Air", Tag::Short(air));
        if self.ticks_frozen > 0 {
            put("TicksFrozen", Tag::Int(self.ticks_frozen));
        }
        put("foodLevel", Tag::Int(self.food));
        put("foodSaturationLevel", Tag::Float(self.saturation));
        put("foodExhaustionLevel", Tag::Float(self.exhaustion));
        put("foodTickTimer", Tag::Int(self.food_timer));
        put("XpP", Tag::Float(self.xp_progress));
        put("XpLevel", Tag::Int(self.xp_level));
        put("XpTotal", Tag::Int(self.xp_total));
        put("XpSeed", Tag::Int(self.xp_seed));
        put("SelectedItemSlot", Tag::Int(self.selected_slot.into()));
        put("SleepTimer", Tag::Short(self.sleep_timer));
        if let Some(at) = self.entered_nether {
            put(
                "entered_nether_pos",
                Tag::List(at.map(Tag::Double).to_vec()),
            );
        }
        put("recipeBook", self.book.write());
        if let Some(BlockPos { x, y, z }) = self.sleeping.filter(|_| kept.is_none()) {
            put("sleeping_pos", Tag::IntArray(vec![x, y, z]));
        }
        put("Score", Tag::Int(self.score));
        if let Some(death) = &self.last_death {
            let mut pos = Compound::new();
            pos.insert("dimension", Tag::String(death.dimension.as_str().into()));
            let BlockPos { x, y, z } = death.position;
            pos.insert("pos", Tag::IntArray(vec![x, y, z]));
            put("LastDeathLocation", Tag::Compound(pos));
        }
        if let Some(point) = &self.respawn {
            put("respawn", point.write());
        }
        if let Some(inventory) = &self.moved {
            if !stow || inventory.is_put_away() {
                inventory.write(&mut data);
            } else {
                // Vanilla writes neither the cursor nor the crafting grid. For a save during
                // play, they are written put away, without changing anything for the player in
                // game. A player who leaves has dropped the cursor before.
                let mut closed = Inventory::clone(inventory);
                let selected = self.selected_slot.into();
                closed.stow(selected);
                if !closed.stow_grids(selected).is_empty() {
                    log::debug!("No room to save what the window of {uuid:032x} holds");
                }
                closed.write(&mut data);
            }
        }
        data
    }

    /// `ServerPlayer.createCommonSpawnInfo`; `dimension_type` is the number in the synced
    /// registry, `noise_sea_level` the sea level of noise terrain, `None` in a flat world.
    #[must_use]
    pub fn spawn_info(&self, dimension_type: i32, noise_sea_level: Option<i32>) -> SpawnInfo {
        let wire = |mode| match mode {
            GameType::Survival => clientbound::GameType::Survival,
            GameType::Creative => clientbound::GameType::Creative,
            GameType::Adventure => clientbound::GameType::Adventure,
            GameType::Spectator => clientbound::GameType::Spectator,
        };
        SpawnInfo {
            dimension_type: VarInt(dimension_type),
            dimension: self.dimension.clone(),
            game_type: wire(self.game_mode),
            previous_game_type: PreviousGameType(self.previous_game_mode.map(wire)),
            is_flat: noise_sea_level.is_none(),
            last_death_location: self.last_death.clone(),
            portal_cooldown: VarInt(self.portal_cooldown),
            sea_level: VarInt(noise_sea_level.unwrap_or(FlatSettings::SEA_LEVEL)),
        }
    }
}

fn overworld() -> Identifier {
    // Valid constant.
    Identifier::parse(OVERWORLD).expect("valid identifier")
}

/// `NumericTag.intValue` (`getIntOr`): a float is rounded down.
fn get_int(tag: &Tag) -> Option<i32> {
    match tag {
        Tag::Float(v) => Some(v.floor() as i32),
        Tag::Double(v) => Some(v.floor() as i32),
        _ => codec_int(tag),
    }
}

/// `NumericTag.byteValue() != 0` (`getBooleanOr`): an integer is truncated to its low byte.
pub(crate) fn get_bool(tag: &Tag) -> Option<bool> {
    Some(match tag {
        Tag::Float(v) => (v.floor() as i64).clamp(-128, 127) != 0,
        Tag::Double(v) => (v.floor() as i64).clamp(-128, 127) != 0,
        _ => codec_int(tag)? as i8 != 0,
    })
}

fn get_float(tag: &Tag) -> Option<f32> {
    tag.as_float()
}

/// `Number.intValue`, that of codecs: a float is truncated toward zero.
pub(crate) fn codec_int(tag: &Tag) -> Option<i32> {
    tag.as_int()
}

pub(crate) fn number(tag: &Tag) -> Option<f64> {
    tag.as_double()
}

/// The numbers of a list of `N` (`listOf` then `Util.fixedSize`): unreadable elements are discarded
/// and the excess ignored.
fn vector<const N: usize>(tag: &Tag) -> Option<[f64; N]> {
    let numbers: Vec<f64> = match tag {
        Tag::List(list) => list.iter().filter_map(number).collect(),
        Tag::ByteArray(a) => a.iter().map(|&v| v.into()).collect(),
        Tag::IntArray(a) => a.iter().map(|&v| v.into()).collect(),
        Tag::LongArray(a) => a.iter().map(|&v| v as f64).collect(),
        _ => return None,
    };
    numbers.first_chunk().copied()
}

pub(crate) fn identifier(tag: &Tag) -> Option<Identifier> {
    Identifier::from_nbt(tag)
}

/// `GameType.byId`: survival if out of bounds.
fn game_type(id: i32) -> GameType {
    match id {
        1 => GameType::Creative,
        2 => GameType::Adventure,
        3 => GameType::Spectator,
        _ => GameType::Survival,
    }
}

/// `Abilities.Packed.CODEC`: a missing or unreadable field takes its default value.
fn read_abilities(saved: &Compound) -> Abilities {
    let default = Abilities::default();
    // `NbtOps.getBooleanValue`.
    let flag = |key, or| saved.get(key).and_then(number).map_or(or, |v| v != 0.0);
    let float = |key, or| saved.get(key).and_then(get_float).unwrap_or(or);
    Abilities {
        invulnerable: flag("invulnerable", default.invulnerable),
        flying: flag("flying", default.flying),
        may_fly: flag("mayfly", default.may_fly),
        instabuild: flag("instabuild", default.instabuild),
        may_build: flag("mayBuild", default.may_build),
        flying_speed: float("flySpeed", default.flying_speed),
        walking_speed: float("walkSpeed", default.walking_speed),
    }
}

/// `GlobalPos.CODEC`.
pub(crate) fn global_pos(tag: &Tag) -> Option<GlobalPos> {
    let Tag::Compound(data) = tag else {
        return None;
    };
    Some(GlobalPos {
        dimension: data.get("dimension").and_then(identifier)?,
        position: block_pos(data.get("pos")?)?,
    })
}

/// `BlockPos.CODEC`.
fn block_pos(tag: &Tag) -> Option<BlockPos> {
    // `Codec.INT_STREAM`: unlike the lists of `vector`, a single unreadable element makes the whole
    // thing fail.
    let ints: Vec<i32> = match tag {
        Tag::List(list) => list.iter().map(codec_int).collect::<Option<_>>()?,
        Tag::ByteArray(a) => a.iter().map(|&v| v.into()).collect(),
        Tag::IntArray(a) => a.clone(),
        Tag::LongArray(a) => a.iter().map(|&v| v as i32).collect(),
        _ => return None,
    };
    let &[x, y, z] = ints.first_chunk()?;
    Some(BlockPos { x, y, z })
}

#[cfg(test)]
mod tests;
