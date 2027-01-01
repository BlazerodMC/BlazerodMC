//! `Zombie`: what it is, and what `finalizeSpawn` and `handleAttributes` draw for a new one.

use blazerod_data::{EntityType, Item, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::{Category, Pack, SpawnRule, Species, Voice};
use crate::mob::Mob;
use crate::mob::goals::Goal;

/// The base chance of calling for help is drawn under this.
const REINFORCEMENT: f32 = 0.1;
/// The most resistance to knockback which is drawn.
const RESISTANCE: f32 = 0.05;

/// What a husk has too.
pub(super) const BASE: Species = Species {
    kind: EntityType::ZOMBIE,
    name: "entity.minecraft.zombie",
    category: Category::Monster,
    peaceful: false,
    despawns_far: true,
    spawn_rule: Some(SpawnRule::Monster),
    size: [[0.6, 1.95, 1.74], [0.49, 0.98, 0.775]],
    max_health: 20.0,
    speed: 0.23_f32 as f64,
    follow_range: 35.0,
    attack_damage: 3.0,
    armor: 2.0,
    variants: None,
    volume: 1.0,
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_ZOMBIE_HURT,
            death: SoundEvent::ENTITY_ZOMBIE_DEATH,
            ambient: Some(SoundEvent::ENTITY_ZOMBIE_AMBIENT),
            step: Some(SoundEvent::ENTITY_ZOMBIE_STEP),
            eat: None,
        },
    )],
    young_voice: None,
    loot: "minecraft:entities/zombie",
    young_flag: true,
    burns_in_day: true,
    spawn: Some(spawn),
    food: None,
    lure: None,
    lays: None,
    wool: false,
    goals: &[
        (3, Goal::Attack(1.0)),
        (7, Goal::Stroll(1.0)),
        (8, Goal::LookAtPlayer(8.0)),
        (8, Goal::LookAround),
    ],
};

pub static ZOMBIE: Species = BASE;

/// What a new zombie draws after what every creature does. `special` is the multiplier of the
/// difficulty where it is. Vanilla's chicken jockeys, pumpkin heads of Halloween and equipment
/// are not there.
pub(super) fn spawn(mob: &mut Mob, random: &mut LegacyRandom, special: f32, pack: &mut Pack) {
    let pack_is_hard = pack.hard;
    spawn_armed(mob, random, special, pack, |mob, random| {
        // Armour, then now and then a sword, a spear or a shovel.
        let hard = pack_is_hard;
        mob.armor_up(random, special, hard);
        let chance = if hard { 0.05 } else { 0.01 };
        if random.next_float() < chance {
            let item = match random.next_int_bounded(6) {
                0 => Item::IRON_SWORD,
                1 => Item::IRON_SPEAR,
                _ => Item::IRON_SHOVEL,
            };
            mob.equip("mainhand", item);
        }
    });
}

/// [`spawn`], with what a kind of zombie takes in its hands at its place among the draws.
pub(super) fn spawn_armed(
    mob: &mut Mob,
    random: &mut LegacyRandom,
    special: f32,
    pack: &mut Pack,
    arm: impl FnOnce(&mut Mob, &mut LegacyRandom),
) {
    let picks_up = random.next_float() < 0.55 * special;
    mob.set_tag("CanPickUpLoot", Tag::Byte(picks_up.into()));
    // `ZombieGroupData`: drawn by the first of a pack for all of it.
    if *pack.young.get_or_insert_with(|| random.next_float() < 0.05) {
        mob.set_age(-1);
        // The two draws of a jockey.
        if random.next_float() >= 0.05 {
            random.next_float();
        }
    }
    let doors = random.next_float() < special * 0.1;
    mob.set_tag("CanBreakDoors", Tag::Byte(doors.into()));
    arm(mob, random);
    mob.enchant_equipment(random, special);
    // A new leader has all its health.
    if handle_attributes(mob, random, special) {
        mob.set_health(mob.max_health());
    }
}

/// `handleAttributes`: also drawn for the zombie which a conversion makes. Whether it is a
/// leader, whose health stays what it was.
pub(crate) fn handle_attributes(mob: &mut Mob, random: &mut LegacyRandom, special: f32) -> bool {
    // A zombified piglin draws none and calls none (`randomizeReinforcementsChance`).
    let base = match mob.neutral() {
        true => 0.0,
        false => random.next_double() * f64::from(REINFORCEMENT),
    };
    mob.set_base("minecraft:spawn_reinforcements", base);
    let resistance = random.next_double() * f64::from(RESISTANCE);
    mob.add_modifier(
        ("minecraft:knockback_resistance", 0.0),
        "minecraft:random_spawn_bonus",
        resistance,
        "add_value",
    );
    let follow = random.next_double() * 1.5 * f64::from(special);
    if follow > 1.0 {
        mob.add_modifier(
            ("minecraft:follow_range", ZOMBIE.follow_range),
            "minecraft:zombie_random_spawn_bonus",
            follow,
            "add_multiplied_total",
        );
    }
    // A leader.
    let leader = random.next_float() < special * 0.05;
    if leader {
        let help = random.next_double() * 0.25 + 0.5;
        mob.add_modifier(
            ("minecraft:spawn_reinforcements", base),
            "minecraft:leader_zombie_bonus",
            help,
            "add_value",
        );
        let health = random.next_double() * 3.0 + 1.0;
        mob.add_modifier(
            ("minecraft:max_health", ZOMBIE.max_health),
            "minecraft:leader_zombie_bonus",
            health,
            "add_multiplied_total",
        );
        mob.set_tag("CanBreakDoors", Tag::Byte(1));
    }
    leader
}
