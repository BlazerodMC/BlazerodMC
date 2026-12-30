//! What the components of a stack give once it is consumed (`ConsumableListener`): potions,
//! suspicious stew and the ominous bottle.

use blazerod_data::synced::TAGS;
use blazerod_data::{EntityType, MobEffect, Potion};
use blazerod_nbt::Tag;

use super::Game;
use super::eating::{MOST, applied};
use crate::effect::{self, INFINITE, Instance};
use crate::inventory::Stack;
use crate::player::{codec_int, identifier, number};

/// `SuspiciousStewEffects.DEFAULT_DURATION`.
const STEW_DURATION: i32 = 160;
/// How long the omen of an ominous bottle lasts (`OminousBottleAmplifier.EFFECT_DURATION`).
const OMEN_DURATION: i32 = 120_000;

type Given = Vec<(MobEffect, Instance)>;

/// A component which is a number: what the stack sets, else what its item has.
fn amount(stack: &Stack, name: &str) -> Option<f64> {
    if let Some(set) = stack.patch(name) {
        return set.and_then(number);
    }
    let defaults = stack.kind.item.defaults().plain.iter();
    let mut named = defaults.filter(|(kind, _)| kind.name().ends_with(name));
    named.next().and_then(|(_, value)| value.parse().ok())
}

/// The `potion_contents` of a stack.
#[derive(Default)]
pub(crate) struct PotionContents {
    pub(super) potion: Option<Potion>,
    custom_color: Option<i32>,
    /// Those of the potion then the custom ones, their durations as written.
    pub(crate) effects: Given,
}

pub(super) fn potion_contents(stack: &Stack) -> PotionContents {
    contents_of(stack.patch("potion_contents").flatten())
}

/// What a `potion_contents` holds.
pub(crate) fn contents_of(tag: Option<&Tag>) -> PotionContents {
    let Some(tag) = tag else {
        return PotionContents::default();
    };
    let of = |name: &Tag| Potion::from_name(identifier(name)?.as_str());
    let (potion, color, custom) = match tag {
        Tag::Compound(contents) => (
            contents.get("potion").and_then(of),
            contents.get("custom_color").and_then(codec_int),
            contents.get("custom_effects"),
        ),
        // A potion alone.
        name => (of(name), None, None),
    };
    let mut effects: Given = potion.map_or_else(Vec::new, |potion| {
        potion.effects().iter().map(applied).collect()
    });
    if let Some(Tag::List(custom)) = custom {
        effects.extend(custom.iter().take(MOST).filter_map(effect::entry));
    }
    PotionContents {
        potion,
        custom_color: color,
        effects,
    }
}

impl PotionContents {
    /// Whether the potion, not its custom effects, is in the potion tag `tag`.
    pub(super) fn is(&self, tag: &str) -> bool {
        let potions = TAGS.iter().find(|t| t.registry == "minecraft:potion");
        let ids = potions.and_then(|t| t.tags.iter().find(|t| t.0 == tag));
        let id = self.potion.map(Potion::id);
        ids.zip(id).is_some_and(|(ids, id)| ids.1.contains(&id))
    }

    /// `getColor`: the custom one, else those of the effects which show, each weighed by its
    /// level.
    pub(crate) fn color(&self) -> i32 {
        /// `PotionContents.BASE_POTION_COLOR`.
        const PLAIN: i32 = -13_083_194;
        if let Some(color) = self.custom_color {
            return color;
        }
        let mut sum = [0_u32; 3];
        let mut weights = 0;
        for (effect, instance) in self.effects.iter().filter(|(_, one)| one.visible) {
            let weight = u32::from(instance.amplifier) + 1;
            let color = effect.data().color;
            for (total, shift) in sum.iter_mut().zip([16, 8, 0]) {
                *total += weight * (color >> shift & 0xFF);
            }
            weights += weight;
        }
        if weights == 0 {
            return PLAIN;
        }
        let [red, green, blue] = sum.map(|total| total / weights);
        (0xFF00_0000 | red << 16 | green << 8 | blue) as i32
    }
}

/// The colour of an arrow which holds no potion.
pub(crate) const NO_COLOR: i32 = -1;

/// What an arrow of this item tells of its potion (`Arrow.updateColor`): -1 without one.
pub(crate) fn arrow_color(stack: &Stack) -> i32 {
    if stack.patch("potion_contents").is_none() {
        return NO_COLOR;
    }
    let held = potion_contents(stack);
    match held.potion.is_none() && held.custom_color.is_none() && held.effects.is_empty() {
        true => NO_COLOR,
        false => held.color(),
    }
}

/// `potion_duration_scale`.
pub(super) fn duration_scale(stack: &Stack) -> f32 {
    amount(stack, "potion_duration_scale").map_or(1.0, |scale| scale as f32)
}

/// `PotionContents.forEachEffect`: the effects with their durations scaled.
fn contents(stack: &Stack) -> Given {
    scaled(potion_contents(stack).effects, duration_scale(stack))
}

pub(super) fn scaled(mut given: Given, scale: f32) -> Given {
    for (_, instance) in &mut given {
        if instance.duration != INFINITE && instance.duration != 0 {
            // `withScaledDuration`.
            instance.duration = ((instance.duration as f32 * scale).floor() as i32).max(1);
        }
    }
    given
}

/// What an arrow gives to who it hurts (`doPostHurtEffects`): a spectral one makes glow, another
/// gives what its stack holds.
pub(super) fn on_arrow(kind: EntityType, stack: &Stack, glow: i32) -> Given {
    if kind == EntityType::SPECTRAL_ARROW {
        return vec![(MobEffect::GLOWING, Instance::new(glow, 0))];
    }
    contents(stack)
}

/// Those which are added as they are: suspicious stew, then the omen of an ominous bottle.
fn added(stack: &Stack) -> Given {
    let mut given = Given::new();
    if let Some(Some(Tag::List(stew))) = stack.patch("suspicious_stew_effects") {
        let one = |tag: &Tag| {
            let Tag::Compound(entry) = tag else {
                return None;
            };
            let effect = MobEffect::from_name(identifier(entry.get("id")?)?.as_str())?;
            let duration = entry.get("duration").and_then(codec_int);
            Some((effect, Instance::new(duration.unwrap_or(STEW_DURATION), 0)))
        };
        given.extend(stew.iter().take(MOST).filter_map(one));
    }
    let omen = amount(stack, "ominous_bottle_amplifier");
    if let Some(amplifier) = omen.filter(|a| (0.0..=4.0).contains(a)) {
        let omen = Instance {
            visible: false,
            ..Instance::new(OMEN_DURATION, amplifier as u8)
        };
        given.push((MobEffect::BAD_OMEN, omen));
    }
    given
}

impl Game {
    /// Each `onConsume` of the components but the food, within the `budget` of the consumption.
    pub(super) fn apply_listeners(&mut self, id: i32, stack: &Stack, budget: &mut usize) {
        for (effect, instance) in contents(stack) {
            if !spend(budget, 1) {
                return;
            }
            if !effect.data().instantaneous {
                self.add_effect(id, effect, instance);
            } else if effect == MobEffect::INSTANT_DAMAGE {
                // `applyInstantaneousEffect`, the drinker being the source. Java's shift takes
                // the amplifier modulo 32.
                let damage = 6_i32.wrapping_shl(instance.amplifier.into());
                self.hurt_by_self(id, "minecraft:indirect_magic", damage as f32);
            } else {
                self.apply_effect(id, effect, instance.amplifier);
            }
        }
        for (effect, instance) in added(stack) {
            if !spend(budget, 1) {
                return;
            }
            self.add_effect(id, effect, instance);
        }
    }
}

/// Takes `cost` out of the `budget`, if it is there.
pub(super) fn spend(budget: &mut usize, cost: usize) -> bool {
    let left = budget.checked_sub(cost);
    *budget = left.unwrap_or(0);
    left.is_some()
}
