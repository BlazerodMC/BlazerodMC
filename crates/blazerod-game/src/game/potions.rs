//! What the components of a stack give once it is consumed (`ConsumableListener`): potions,
//! suspicious stew and the ominous bottle.

use blazerod_data::{MobEffect, Potion};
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

/// `PotionContents.forEachEffect`: those of the potion then the custom ones, their durations
/// scaled by `potion_duration_scale`.
fn contents(stack: &Stack) -> Given {
    let Some(Some(tag)) = stack.patch("potion_contents") else {
        return Vec::new();
    };
    let of = |name: &Tag| Potion::from_name(identifier(name)?.as_str());
    let (potion, custom) = match tag {
        Tag::Compound(contents) => (
            contents.get("potion").and_then(of),
            contents.get("custom_effects"),
        ),
        // A potion alone.
        name => (of(name), None),
    };
    let mut given: Given = potion.map_or_else(Vec::new, |potion| {
        potion.effects().iter().map(applied).collect()
    });
    if let Some(Tag::List(custom)) = custom {
        given.extend(custom.iter().take(MOST).filter_map(effect::entry));
    }
    let scale = amount(stack, "potion_duration_scale").map_or(1.0, |scale| scale as f32);
    for (_, instance) in &mut given {
        if instance.duration != INFINITE && instance.duration != 0 {
            // `withScaledDuration`.
            instance.duration = ((instance.duration as f32 * scale).floor() as i32).max(1);
        }
    }
    given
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
