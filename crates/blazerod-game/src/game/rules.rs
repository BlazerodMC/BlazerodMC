//! The game rules which have an effect, with the types, bounds and defaults of vanilla's
//! `GameRules`, and their place in `game_rules.dat`.

use std::ops::RangeInclusive;

use blazerod_nbt::{Compound, Tag};

use super::Game;

/// The rules with an effect (the others are #217 to #219).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct GameRules {
    pub(super) advance_time: bool,
    pub(super) allow_entering_nether_using_portals: bool,
    pub(super) advance_weather: bool,
    pub(super) block_explosion_drop_decay: bool,
    pub(super) block_drops: bool,
    pub(super) drowning_damage: bool,
    pub(super) ender_pearls_vanish_on_death: bool,
    pub(super) entity_drops: bool,
    pub(super) tnt_explodes: bool,
    pub(super) fall_damage: bool,
    pub(super) fire_damage: bool,
    pub(super) fire_spread_radius_around_player: i32,
    pub(super) freeze_damage: bool,
    pub(super) global_sound_events: bool,
    pub(super) lava_source_conversion: bool,
    pub(super) max_block_modifications: i32,
    pub(super) max_snow_accumulation_height: i32,
    pub(super) mob_explosion_drop_decay: bool,
    pub(super) mob_griefing: bool,
    pub(super) projectiles_can_break_blocks: bool,
    pub(super) natural_health_regeneration: bool,
    pub(super) player_movement_check: bool,
    pub(super) players_nether_portal_creative_delay: i32,
    pub(super) players_nether_portal_default_delay: i32,
    pub(super) players_sleeping_percentage: i32,
    pub(super) pvp: bool,
    pub(super) random_tick_speed: i32,
    pub(super) max_entity_cramming: i32,
    pub(super) mob_drops: bool,
    pub(super) show_advancement_messages: bool,
    pub(super) spawn_mobs: bool,
    pub(super) spawn_monsters: bool,
    pub(super) spawner_blocks_work: bool,
    pub(super) spread_vines: bool,
    pub(super) tnt_explosion_drop_decay: bool,
    pub(super) water_source_conversion: bool,
}

impl Default for GameRules {
    fn default() -> Self {
        Self {
            advance_time: true,
            allow_entering_nether_using_portals: true,
            advance_weather: true,
            block_explosion_drop_decay: true,
            block_drops: true,
            drowning_damage: true,
            ender_pearls_vanish_on_death: true,
            entity_drops: true,
            tnt_explodes: true,
            fall_damage: true,
            fire_damage: true,
            fire_spread_radius_around_player: 128,
            freeze_damage: true,
            global_sound_events: true,
            lava_source_conversion: false,
            max_block_modifications: 32_768,
            max_snow_accumulation_height: 1,
            mob_explosion_drop_decay: true,
            mob_griefing: true,
            projectiles_can_break_blocks: true,
            natural_health_regeneration: true,
            player_movement_check: true,
            players_nether_portal_creative_delay: 0,
            players_nether_portal_default_delay: 80,
            players_sleeping_percentage: 100,
            pvp: true,
            random_tick_speed: 3,
            max_entity_cramming: 24,
            mob_drops: true,
            show_advancement_messages: true,
            spawn_mobs: true,
            spawn_monsters: true,
            spawner_blocks_work: true,
            spread_vines: true,
            tnt_explosion_drop_decay: false,
            water_source_conversion: true,
        }
    }
}

/// The value of a rule, with what its type allows.
pub(super) enum Rule<'a> {
    Boolean(&'a mut bool),
    Integer(&'a mut i32, RangeInclusive<i32>),
}

impl GameRules {
    /// Every rule under its name.
    pub(super) fn each(&mut self, mut visit: impl FnMut(&'static str, Rule<'_>)) {
        use Rule::{Boolean, Integer};
        const ANY: i32 = i32::MAX;
        visit("minecraft:advance_time", Boolean(&mut self.advance_time));
        visit(
            "minecraft:allow_entering_nether_using_portals",
            Boolean(&mut self.allow_entering_nether_using_portals),
        );
        visit(
            "minecraft:advance_weather",
            Boolean(&mut self.advance_weather),
        );
        visit(
            "minecraft:block_explosion_drop_decay",
            Boolean(&mut self.block_explosion_drop_decay),
        );
        visit("minecraft:block_drops", Boolean(&mut self.block_drops));
        visit(
            "minecraft:drowning_damage",
            Boolean(&mut self.drowning_damage),
        );
        visit(
            "minecraft:ender_pearls_vanish_on_death",
            Boolean(&mut self.ender_pearls_vanish_on_death),
        );
        visit("minecraft:entity_drops", Boolean(&mut self.entity_drops));
        visit("minecraft:fall_damage", Boolean(&mut self.fall_damage));
        visit("minecraft:fire_damage", Boolean(&mut self.fire_damage));
        visit(
            "minecraft:fire_spread_radius_around_player",
            Integer(&mut self.fire_spread_radius_around_player, -1..=ANY),
        );
        visit("minecraft:freeze_damage", Boolean(&mut self.freeze_damage));
        visit(
            "minecraft:global_sound_events",
            Boolean(&mut self.global_sound_events),
        );
        visit(
            "minecraft:lava_source_conversion",
            Boolean(&mut self.lava_source_conversion),
        );
        visit(
            "minecraft:max_block_modifications",
            Integer(&mut self.max_block_modifications, 1..=ANY),
        );
        visit(
            "minecraft:max_snow_accumulation_height",
            Integer(&mut self.max_snow_accumulation_height, 0..=8),
        );
        visit(
            "minecraft:mob_explosion_drop_decay",
            Boolean(&mut self.mob_explosion_drop_decay),
        );
        visit("minecraft:mob_griefing", Boolean(&mut self.mob_griefing));
        visit(
            "minecraft:natural_health_regeneration",
            Boolean(&mut self.natural_health_regeneration),
        );
        visit(
            "minecraft:player_movement_check",
            Boolean(&mut self.player_movement_check),
        );
        visit(
            "minecraft:players_nether_portal_creative_delay",
            Integer(&mut self.players_nether_portal_creative_delay, 0..=ANY),
        );
        visit(
            "minecraft:players_nether_portal_default_delay",
            Integer(&mut self.players_nether_portal_default_delay, 0..=ANY),
        );
        visit(
            "minecraft:players_sleeping_percentage",
            Integer(&mut self.players_sleeping_percentage, 0..=ANY),
        );
        visit(
            "minecraft:projectiles_can_break_blocks",
            Boolean(&mut self.projectiles_can_break_blocks),
        );
        visit("minecraft:pvp", Boolean(&mut self.pvp));
        visit(
            "minecraft:random_tick_speed",
            Integer(&mut self.random_tick_speed, 0..=ANY),
        );
        visit(
            "minecraft:max_entity_cramming",
            Integer(&mut self.max_entity_cramming, 0..=ANY),
        );
        visit("minecraft:mob_drops", Boolean(&mut self.mob_drops));
        visit(
            "minecraft:show_advancement_messages",
            Boolean(&mut self.show_advancement_messages),
        );
        visit("minecraft:spawn_mobs", Boolean(&mut self.spawn_mobs));
        visit(
            "minecraft:spawn_monsters",
            Boolean(&mut self.spawn_monsters),
        );
        visit(
            "minecraft:spawner_blocks_work",
            Boolean(&mut self.spawner_blocks_work),
        );
        visit("minecraft:spread_vines", Boolean(&mut self.spread_vines));
        visit(
            "minecraft:tnt_explosion_drop_decay",
            Boolean(&mut self.tnt_explosion_drop_decay),
        );
        visit("minecraft:tnt_explodes", Boolean(&mut self.tnt_explodes));
        visit(
            "minecraft:water_source_conversion",
            Boolean(&mut self.water_source_conversion),
        );
    }

    /// A rule which `saved` does not say, or says out of its bounds, has its default.
    /// `Codec.BOOL` and `Codec.INT` take a number of any type.
    fn read(saved: &Compound) -> Self {
        let mut rules = Self::default();
        rules.each(|name, rule| {
            let Some(tag) = saved.get(name) else {
                return;
            };
            match rule {
                Rule::Boolean(value) => {
                    if let Some(said) = tag.as_double() {
                        *value = said != 0.0;
                    }
                }
                Rule::Integer(value, bounds) => {
                    if let Some(said) = tag.as_int().filter(|said| bounds.contains(said)) {
                        *value = said;
                    }
                }
            }
        });
        rules
    }

    /// `saved` with the values of these rules: what else it holds is kept.
    fn write(mut self, mut saved: Compound) -> Compound {
        self.each(|name, rule| {
            let tag = match rule {
                Rule::Boolean(value) => Tag::Byte((*value).into()),
                Rule::Integer(value, _) => Tag::Int(*value),
            };
            saved.insert(name, tag);
        });
        saved
    }
}

/// The rules of a game.
#[derive(Debug, Default)]
pub(super) struct Rules {
    pub(super) values: GameRules,
    /// What the file held, rules which have no effect among it.
    saved: Compound,
    changed: bool,
}

impl Game {
    /// The data of `game_rules.dat`. False, and nothing taken, if vanilla would not read it.
    #[must_use]
    pub fn load_game_rules(&mut self, data: &Tag) -> bool {
        let Tag::Compound(saved) = data else {
            return false;
        };
        self.game_rules.values = GameRules::read(saved);
        self.game_rules.saved = saved.clone();
        self.apply_game_rules();
        true
    }

    /// What `game_rules.dat` must hold, if a rule changed since it was last taken.
    pub fn take_game_rules(&mut self) -> Option<Tag> {
        let rules = &mut self.game_rules;
        std::mem::take(&mut rules.changed)
            .then(|| Tag::Compound(rules.values.write(rules.saved.clone())))
    }

    /// Changes the rules of a running game (`MinecraftServer.onGameRuleChanged`).
    pub(super) fn set_game_rules(&mut self, values: GameRules) {
        let clocks = values.advance_time != self.game_rules.values.advance_time;
        self.game_rules.values = values;
        self.game_rules.changed = true;
        self.apply_game_rules();
        if clocks {
            self.tell_clocks();
        }
    }

    /// Hands them to what they rule.
    fn apply_game_rules(&mut self) {
        let rules = self.game_rules.values;
        self.set_block_drops(rules.block_drops);
        self.set_damage_rules(
            rules.fire_damage,
            rules.fall_damage,
            rules.drowning_damage,
            rules.freeze_damage,
        );
        self.chunks.tnt_inert = !rules.tnt_explodes;
        // The rules of a dimension's chunks are the server's (`getGameRules`).
        for level in &mut self.others {
            level.chunks.tnt_inert = !rules.tnt_explodes;
            level.chunks.fluid_rules.water_sources = rules.water_source_conversion;
            level.chunks.fluid_rules.lava_sources = rules.lava_source_conversion;
        }
        self.set_fire_spread_radius(rules.fire_spread_radius_around_player);
        self.set_max_snow_height(u8::try_from(rules.max_snow_accumulation_height).unwrap_or(0));
        self.set_movement_check(rules.player_movement_check);
        self.set_natural_regeneration(rules.natural_health_regeneration);
        self.set_night_rules(rules.players_sleeping_percentage, rules.advance_time);
        self.set_random_tick_speed(rules.random_tick_speed.unsigned_abs());
        self.set_source_conversion(rules.water_source_conversion, rules.lava_source_conversion);
        self.set_vine_spread(rules.spread_vines);
        self.set_weather_rule(rules.advance_weather);
    }
}

#[cfg(test)]
mod tests;
