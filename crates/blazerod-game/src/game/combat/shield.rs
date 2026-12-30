//! Blocking with an item held up (`BlocksAttacks`, `LivingEntity.applyItemBlocking`): what it
//! stops, what it costs the item, and the axe which brings it down.

use blazerod_data::synced::{DAMAGE_TYPE, TAGS};
use blazerod_data::{BlocksAttacks, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::random::RandomSource;

use super::PLAYERS_SOURCE;
use crate::game::{Game, Playing};
use crate::inventory::Stack;
use crate::player::{identifier, number};

/// The knockback an attacker gives through a block which did not stop everything.
const THROUGH_BLOCK: f64 = 0.5;
/// The most entries read from all the lists of a component, at each hit: one with more, which
/// only a creative client or a written file can make, is read as that of the item.
const MOST_ENTRIES: usize = 64;

/// What a block did to a hit.
pub(in crate::game) struct Blocked {
    /// The damage stopped.
    pub(in crate::game) stopped: f32,
    /// Whether the item outlived it; else the hit is shown as any other.
    pub(in crate::game) kept: bool,
    pub(in crate::game) sound: Option<SoundEvent>,
}

/// What `blocks_attacks` says, from the item or from the stack.
pub(in crate::game) struct Shield {
    delay_seconds: f32,
    disable_cooldown_scale: f32,
    reductions: Vec<Reduction>,
    /// `threshold`, `base` and `factor`.
    item_damage: [f32; 3],
    bypassed_by: Vec<String>,
    block_sound: Option<SoundEvent>,
    disabled_sound: Option<SoundEvent>,
}

struct Reduction {
    angle: f32,
    types: Option<Vec<String>>,
    base: f32,
    factor: f32,
}

/// A number of `written`, `default` without; `None` for one which is not finite or under
/// `least`, which vanilla's codec refuses.
fn field(written: Option<&Compound>, name: &str, default: f32, least: f32) -> Option<f32> {
    let value = match written.and_then(|written| written.get(name)) {
        Some(value) => number(value)? as f32,
        None => default,
    };
    (value.is_finite() && value >= least).then_some(value)
}

/// How many entries the lists of a `blocks_attacks` have in all.
fn entries(written: &Compound) -> usize {
    let len = |set: Option<&Tag>| match set {
        Some(Tag::List(all)) => all.len(),
        _ => 0,
    };
    let typed = match written.get("damage_reductions") {
        // Too many already: not even walked.
        Some(Tag::List(all)) if all.len() <= MOST_ENTRIES => {
            let types = all.iter().map(|one| match one {
                Tag::Compound(one) => len(one.get("type")),
                _ => 0,
            });
            types.sum()
        }
        _ => 0,
    };
    len(written.get("damage_reductions")) + len(written.get("bypassed_by")) + typed
}

/// A set of damage types: a tag, a type, or a list.
fn names(written: &Tag) -> Vec<String> {
    let name = |tag: &Tag| match tag {
        Tag::String(name) => Some(name.to_string_lossy()),
        _ => None,
    };
    match written {
        Tag::List(all) => all.iter().filter_map(name).collect(),
        one => name(one).into_iter().collect(),
    }
}

/// Whether the damage type `kind` is one of `set`.
fn holds(set: &[String], kind: u16) -> bool {
    let tagged = |tag: &str| {
        TAGS.iter()
            .filter(|registry| registry.registry == DAMAGE_TYPE.registry.name)
            .flat_map(|registry| registry.tags)
            .any(|(name, ids)| *name == tag && ids.contains(&kind))
    };
    set.iter().any(|one| match one.strip_prefix('#') {
        Some(tag) => tagged(tag),
        None => DAMAGE_TYPE.registry.id(one) == Some(kind),
    })
}

impl Shield {
    /// What `stack` blocks with. A component of a player file which vanilla's codec would refuse
    /// leaves that of the item.
    pub(in crate::game) fn of(stack: &Stack) -> Option<Self> {
        let own = || stack.kind.item.defaults().blocks_attacks.map(Self::from);
        match stack.patch("blocks_attacks") {
            None => own(),
            Some(Some(Tag::Compound(written))) => Self::read(written).or_else(own),
            Some(Some(_)) => own(),
            Some(None) => None,
        }
    }

    fn read(written: &Compound) -> Option<Self> {
        // Counted before anything is read: this happens at each hit.
        if entries(written) > MOST_ENTRIES {
            return None;
        }
        let sound = |name| {
            let id = written.get(name).and_then(identifier)?;
            SoundEvent::from_name(id.as_str())
        };
        // `Codec.FLOAT` takes any number; one which is not finite would spoil the health.
        let any = f32::MIN;
        let reduction = |written: Option<&Compound>| {
            Some(Reduction {
                angle: field(
                    written,
                    "horizontal_blocking_angle",
                    90.0,
                    f32::MIN_POSITIVE,
                )?,
                types: written.and_then(|written| written.get("type")).map(names),
                base: field(written, "base", 0.0, any)?,
                factor: field(written, "factor", 1.0, any)?,
            })
        };
        let reductions = match written.get("damage_reductions") {
            Some(Tag::List(all)) => all
                .iter()
                .map(|one| match one {
                    Tag::Compound(one) => reduction(Some(one)),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?,
            _ => vec![reduction(None)?],
        };
        let wear = match written.get("item_damage") {
            Some(Tag::Compound(wear)) => Some(wear),
            _ => None,
        };
        let top = Some(written);
        Some(Self {
            delay_seconds: field(top, "block_delay_seconds", 0.0, 0.0)?,
            disable_cooldown_scale: field(top, "disable_cooldown_scale", 1.0, 0.0)?,
            reductions,
            item_damage: [
                field(wear, "threshold", 1.0, 0.0)?,
                field(wear, "base", 0.0, any)?,
                field(wear, "factor", 1.0, any)?,
            ],
            bypassed_by: written.get("bypassed_by").map(names).unwrap_or_default(),
            block_sound: sound("block_sound"),
            disabled_sound: sound("disabled_sound"),
        })
    }

    /// `blockDelayTicks`.
    pub(in crate::game) fn delay_ticks(&self) -> i32 {
        (self.delay_seconds * 20.0).round() as i32
    }

    /// What is stopped of `damage` of the type `kind` coming `angle` radians aside from where
    /// the holder looks (`resolveBlockedDamage`).
    fn stops(&self, kind: u16, damage: f32, angle: f64) -> f32 {
        let turn = std::f32::consts::PI / 180.0;
        let stopped: f32 = self
            .reductions
            .iter()
            .filter(|one| angle <= f64::from(turn * one.angle))
            .filter(|one| one.types.as_ref().is_none_or(|types| holds(types, kind)))
            .map(|one| (one.base + one.factor * damage).clamp(0.0, damage))
            .sum();
        stopped.min(damage)
    }

    /// The durability taken by having stopped `damage` (`ItemDamageFunction.apply`).
    fn wear(&self, damage: f32) -> i32 {
        let [threshold, base, factor] = self.item_damage;
        if damage < threshold {
            0
        } else {
            (base + factor * damage).floor() as i32
        }
    }
}

impl From<BlocksAttacks> for Shield {
    fn from(own: BlocksAttacks) -> Self {
        let owned = |names: &[&str]| names.iter().map(|&name| name.to_owned()).collect();
        Self {
            delay_seconds: own.delay_seconds,
            disable_cooldown_scale: own.disable_cooldown_scale,
            reductions: own
                .reductions
                .iter()
                .map(|one| Reduction {
                    angle: one.angle,
                    types: one.types.map(owned),
                    base: one.base,
                    factor: one.factor,
                })
                .collect(),
            item_damage: own.item_damage,
            bypassed_by: owned(own.bypassed_by),
            block_sound: own.block_sound.and_then(SoundEvent::from_name),
            disabled_sound: own.disabled_sound.and_then(SoundEvent::from_name),
        }
    }
}

/// The angle on the ground between where a player at `at` with this `yaw` looks and `source`.
fn angle_to(at: [f64; 3], yaw: f32, source: [f64; 3]) -> f64 {
    let turn = -yaw * (std::f32::consts::PI / 180.0);
    let look = [
        f64::from(blazerod_worldgen::mth::sin(turn)),
        f64::from(blazerod_worldgen::mth::cos(turn)),
    ];
    let [x, z] = [source[0] - at[0], source[2] - at[2]];
    let length = (x * x + z * z).sqrt();
    // As `Vec3.normalize`, which gives nothing for what is too short.
    let [x, z] = if length < f64::from(1.0e-5_f32) {
        [0.0; 2]
    } else {
        [x / length, z / length]
    };
    (x * look[0] + z * look[1]).clamp(-1.0, 1.0).acos()
}

impl Playing {
    /// `getSecondsToDisableBlocking`: of what the main hand holds, unless the other hand has an
    /// item in use.
    fn disabling_seconds(&self) -> f32 {
        if self.uses_off_hand() {
            return 0.0;
        }
        self.held_stack().map_or(0.0, |stack| {
            let own = stack.kind.item.defaults().disable_blocking_seconds;
            match stack.patch("weapon") {
                None => own,
                Some(Some(Tag::Compound(written))) => {
                    let seconds = field(Some(written), "disable_blocking_for_seconds", 0.0, 0.0);
                    seconds.unwrap_or(own)
                }
                Some(_) => 0.0,
            }
        })
    }
}

impl Game {
    /// `applyItemBlocking` for the player `id`, `None` when nothing of the hit is stopped. The
    /// item wears, the holder is pushed by what gets through, and the block may be brought down.
    pub(in crate::game) fn block(
        &mut self,
        id: i32,
        kind: u16,
        damage: f32,
        attacker: Option<i32>,
        source: Option<[f64; 3]>,
    ) -> Option<Blocked> {
        let playing = self.players.get_mut(&id)?;
        let (stack, offhand, shield) = playing.blocking_with()?;
        if holds(&shield.bypassed_by, kind) {
            return None;
        }
        let at = playing.player.position;
        let angle = source.map_or(std::f64::consts::PI, |source| {
            angle_to(at, playing.player.yaw, source)
        });
        let stopped = shield.stops(kind, damage, angle);
        let wear = shield.wear(stopped);
        let slot = playing.hand_slot(offhand);
        if wear > 0 {
            self.damage_item(id, slot, wear);
        }
        // A shield which broke under the hit disables nothing and sounds no block.
        let kept = self.players.get_mut(&id)?.blocking_with().is_some();
        if stopped <= 0.0 {
            return None;
        }
        // `blockUsingItem`: a partial block leaves a push, then the weapon may disable.
        if let Some(by) = attacker.filter(|&by| by != id) {
            let them = self.players.get(&by)?;
            let from = them.player.position;
            let seconds = them.disabling_seconds();
            if stopped < damage {
                self.knockback(id, THROUGH_BLOCK, [at[0] - from[0], at[2] - from[2]]);
            }
            if kept {
                self.disable_block(id, &stack, &shield, seconds);
            }
        }
        Some(Blocked {
            stopped,
            kept,
            sound: shield.block_sound,
        })
    }

    /// `BlocksAttacks.disable`: down, and not up again before the cooldown ends.
    fn disable_block(&mut self, id: i32, stack: &Stack, shield: &Shield, seconds: f32) {
        let ticks = seconds * shield.disable_cooldown_scale * 20.0;
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if ticks <= 0.0 {
            return;
        }
        playing.add_cooldown(stack, ticks.round() as u32);
        playing.stop_using();
        self.shield_sound(id, shield.disabled_sound, 0.8);
    }

    /// The sound of a block (`onBlocked`).
    pub(in crate::game) fn block_sound_of(&mut self, id: i32, sound: Option<SoundEvent>) {
        self.shield_sound(id, sound, 1.0);
    }

    fn shield_sound(&mut self, id: i32, sound: Option<SoundEvent>, volume: f32) {
        let (Some(sound), Some(playing)) = (sound, self.players.get(&id)) else {
            return;
        };
        let at = playing.player.position;
        let pitch = 0.8 + self.entities.random.next_float() * 0.4;
        let event = i32::from(sound.id());
        self.play_sound(None, at, event, PLAYERS_SOURCE, volume, pitch);
    }
}
