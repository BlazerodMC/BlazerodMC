//! Rain and thunder (`ServerLevel.advanceWeatherCycle`, `WeatherData`): timers decide when they
//! start and end, and their levels move towards that a step per tick. The players are in the
//! overworld, which has weather. Where it rains is `Level.precipitationAt`.

use std::sync::LazyLock;

use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_nbt::{Compound, Tag, read_network};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{GameEvent, GameEventKind};
use blazerod_world::ChunkPos;
use blazerod_world::heightmap::HeightmapType;
use blazerod_worldgen::climate::Climate;
use blazerod_worldgen::random::RandomSource;

use super::{Game, Playing, encoded};
use crate::loaded_chunks::{LoadedChunk, LoadedChunks};

/// `ServerLevel.RAIN_DELAY`, `RAIN_DURATION`, `THUNDER_DELAY` and `THUNDER_DURATION`, drawn
/// uniformly between their two ends.
pub(super) const RAIN_DELAY: (i32, i32) = (12_000, 180_000);
pub(super) const RAIN_DURATION: (i32, i32) = (12_000, 24_000);
const THUNDER_DELAY: (i32, i32) = (12_000, 180_000);
pub(super) const THUNDER_DURATION: (i32, i32) = (3_600, 15_600);

/// How far a level moves in a tick.
const STEP: f32 = 0.01;

/// `FlatLevelSource.getSeaLevel`.
const FLAT_SEA_LEVEL: i32 = -63;

/// Below it, what falls is snow.
const RAIN_TEMPERATURE: f32 = 0.15;

static CLIMATE: LazyLock<Climate> = LazyLock::new(Climate::new);

/// What a biome says of its climate.
#[derive(Debug, Clone, Copy)]
pub(super) struct BiomeClimate {
    temperature: f32,
    /// The temperature is modified as `frozen`.
    frozen: bool,
    /// `has_precipitation`.
    falls: bool,
}

impl BiomeClimate {
    /// That of the biome `biome`.
    fn of(biome: u16) -> Option<Self> {
        *BIOMES.get(usize::from(biome))?
    }

    /// `Biome.warmEnoughToRain` at `pos`.
    pub(super) fn warm_enough_to_rain(self, pos: [i32; 3], sea: i32) -> bool {
        CLIMATE.temperature(self.temperature, self.frozen, pos, sea) >= RAIN_TEMPERATURE
    }

    /// `Biome.getPrecipitationAt`: what this biome lets fall at `pos`.
    pub(super) fn falling(self, pos: [i32; 3], sea: i32) -> Option<Precipitation> {
        self.falls
            .then(|| match self.warm_enough_to_rain(pos, sea) {
                true => Precipitation::Rain,
                false => Precipitation::Snow,
            })
    }
}

/// By biome. `None`: the registry does not say.
static BIOMES: LazyLock<Vec<Option<BiomeClimate>>> = LazyLock::new(|| {
    let climate = |nbt| {
        let Ok((Some(Tag::Compound(biome)), _)) = read_network(nbt, u64::MAX) else {
            return None;
        };
        let falls = matches!(biome.get("has_precipitation"), Some(&Tag::Byte(1)));
        let Some(&Tag::Float(temperature)) = biome.get("temperature") else {
            return None;
        };
        let frozen = match biome.get("temperature_modifier") {
            Some(Tag::String(modifier)) => modifier.to_string_lossy() == "frozen",
            _ => false,
        };
        Some(BiomeClimate {
            temperature,
            frozen,
            falls,
        })
    };
    let biomes = WORLDGEN_BIOME.values.iter();
    biomes.map(|entry| climate(entry.nbt)).collect()
});

/// What falls somewhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Precipitation {
    Rain,
    Snow,
}

/// What `weather.dat` holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct WeatherData {
    pub(super) clear_weather_time: i32,
    pub(super) rain_time: i32,
    pub(super) thunder_time: i32,
    pub(super) raining: bool,
    pub(super) thundering: bool,
}

#[derive(Debug)]
pub(super) struct Weather {
    pub(super) data: WeatherData,
    /// The `advance_weather` game rule.
    pub(super) advance: bool,
    pub(super) rain_level: f32,
    pub(super) thunder_level: f32,
}

impl Default for Weather {
    fn default() -> Self {
        Self {
            data: WeatherData::default(),
            advance: true,
            rain_level: 0.0,
            thunder_level: 0.0,
        }
    }
}

impl Weather {
    /// Exchanges the levels of rain and thunder of a dimension ([`Game::swap_level`]); the
    /// timers are the server's.
    pub(super) fn swap_level(&mut self, levels: &mut [f32; 2]) {
        let Self {
            rain_level,
            thunder_level,
            data: _,
            advance: _,
        } = self;
        std::mem::swap(rain_level, &mut levels[0]);
        std::mem::swap(thunder_level, &mut levels[1]);
    }
}

impl Game {
    pub fn set_weather_rule(&mut self, advance_weather: bool) {
        self.weather.advance = advance_weather;
    }

    /// The data of `weather.dat`, with the levels at what it says (`prepareWeather`). False,
    /// and nothing taken, if vanilla would not read it.
    #[must_use]
    pub fn load_weather(&mut self, data: &Tag) -> bool {
        let Some(data) = read(data) else {
            return false;
        };
        let weather = &mut self.weather;
        weather.data = data;
        if data.raining {
            weather.rain_level = 1.0;
            if data.thundering {
                weather.thunder_level = 1.0;
            }
        }
        true
    }

    /// What `weather.dat` must hold now.
    #[must_use]
    pub fn weather(&self) -> Tag {
        let data = self.weather.data;
        let mut saved = Compound::new();
        saved.insert("clear_weather_time", Tag::Int(data.clear_weather_time));
        saved.insert("rain_time", Tag::Int(data.rain_time));
        saved.insert("thunder_time", Tag::Int(data.thunder_time));
        saved.insert("raining", Tag::Byte(data.raining.into()));
        saved.insert("thundering", Tag::Byte(data.thundering.into()));
        Tag::Compound(saved)
    }

    /// `Level.isRaining`: by the level, not by what the timers aim at.
    pub(super) fn is_raining(&self) -> bool {
        // Vanilla compares with a `double`.
        f64::from(self.weather.rain_level) > 0.2
    }

    /// `Level.isThundering`.
    pub(super) fn is_thundering(&self) -> bool {
        f64::from(self.weather.thunder_level * self.weather.rain_level) > 0.9
    }

    /// `WeatherAttributes` on `sky_light_level`: rain, then thunder, each pull it towards 4.
    pub(super) fn under_weather(&self, mut level: f32) -> f32 {
        let thunder = self.weather.thunder_level * self.weather.rain_level;
        let rain = self.weather.rain_level - thunder;
        for (share, alpha) in [(rain, 0.3125), (thunder, 0.527_343_75)] {
            if share > 0.0 {
                let full = level + alpha * (4.0 - level);
                level += share * (full - level);
            }
        }
        level
    }

    /// `Level.isRainingAt`.
    pub(super) fn is_raining_at(&self, pos: [i32; 3]) -> bool {
        self.precipitation_at(pos) == Some(Precipitation::Rain)
    }

    /// `Level.precipitationAt`: what falls on `pos`. `None` while it does not rain.
    pub(super) fn precipitation_at(&self, pos: [i32; 3]) -> Option<Precipitation> {
        let falling = self.is_raining();
        falling.then(|| falls_at(&self.chunks, self.sea_level(), pos))?
    }

    /// The climate of the biome of `pos`. `None` in a chunk which is not loaded.
    pub(super) fn climate_at(&self, [x, y, z]: [i32; 3]) -> Option<BiomeClimate> {
        let chunk = self.chunks.get(ChunkPos {
            x: x >> 4,
            z: z >> 4,
        })?;
        BiomeClimate::of(chunk.chunk.biome(x, y, z))
    }

    pub(super) fn sea_level(&self) -> i32 {
        self.noise_sea_level.unwrap_or(FLAT_SEA_LEVEL)
    }

    /// A number of ticks drawn from `range`.
    pub(super) fn draw(&mut self, range: (i32, i32)) -> i32 {
        self.loot.level.next_int_between(range.0, range.1)
    }

    /// `MinecraftServer.setWeatherParameters`.
    pub(super) fn set_weather(&mut self, clear: i32, rain: i32, raining: bool, thundering: bool) {
        self.weather.data = WeatherData {
            clear_weather_time: clear,
            rain_time: rain,
            thunder_time: rain,
            raining,
            thundering,
        };
    }

    /// `resetWeatherCycle`.
    pub(super) fn reset_weather_cycle(&mut self) {
        let data = &mut self.weather.data;
        (data.rain_time, data.raining) = (0, false);
        (data.thunder_time, data.thundering) = (0, false);
    }

    /// `advanceWeatherCycle`.
    pub(super) fn tick_weather(&mut self) {
        let was_raining = self.is_raining();
        if self.weather.advance {
            self.advance_weather_timers();
        }
        let weather = &mut self.weather;
        let step = |level: f32, on: bool| {
            let step = if on { STEP } else { -STEP };
            (level + step).clamp(0.0, 1.0)
        };
        let (rain, thunder) = (weather.rain_level, weather.thunder_level);
        weather.thunder_level = step(thunder, weather.data.thundering);
        weather.rain_level = step(rain, weather.data.raining);
        let (new_rain, new_thunder) = (weather.rain_level, weather.thunder_level);
        if rain != new_rain {
            self.game_event(GameEventKind::RainLevelChange, new_rain);
        }
        if thunder != new_thunder {
            self.game_event(GameEventKind::ThunderLevelChange, new_thunder);
        }
        if was_raining != self.is_raining() {
            let event = if was_raining {
                GameEventKind::StopRaining
            } else {
                GameEventKind::StartRaining
            };
            self.game_event(event, 0.0);
            self.game_event(GameEventKind::RainLevelChange, new_rain);
            self.game_event(GameEventKind::ThunderLevelChange, new_thunder);
        }
    }

    /// A tick of the two timers, the thunder first: they draw from the same random.
    fn advance_weather_timers(&mut self) {
        let mut data = self.weather.data;
        let clear = data.clear_weather_time > 0;
        if clear {
            data.clear_weather_time -= 1;
        }
        let timers = [
            (
                &mut data.thunder_time,
                &mut data.thundering,
                THUNDER_DURATION,
                THUNDER_DELAY,
            ),
            (
                &mut data.rain_time,
                &mut data.raining,
                RAIN_DURATION,
                RAIN_DELAY,
            ),
        ];
        for (time, on, lasting, delay) in timers {
            if clear {
                // Off, and one tick before a new draw; what was on is left at none.
                *time = i32::from(!*on);
                *on = false;
            } else {
                self.run_timer(time, on, lasting, delay);
            }
        }
        self.weather.data = data;
    }

    /// Counts down the time left before the rain or the thunder turns, and turns it at zero. A
    /// timer which has run out is drawn anew, from `lasting` while it is on and `delay` while off.
    fn run_timer(&mut self, time: &mut i32, on: &mut bool, lasting: (i32, i32), delay: (i32, i32)) {
        if *time > 0 {
            *time -= 1;
            *on ^= *time == 0;
        } else {
            *time = self.draw(if *on { lasting } else { delay });
        }
    }

    fn game_event(&mut self, event: GameEventKind, param: f32) {
        if let Ok(packet) = encoded(&packet(event, param)) {
            self.broadcast_level(&packet);
        }
    }

    /// What one who enters the world is told of the weather (`PlayerList.sendLevelInfo`).
    pub(super) fn send_weather(&self, playing: &mut Playing) {
        if !self.is_raining() {
            return;
        }
        let weather = &self.weather;
        playing.send(&packet(GameEventKind::StartRaining, 0.0));
        playing.send(&packet(GameEventKind::RainLevelChange, weather.rain_level));
        // `getThunderLevel`: there is no thunder without rain.
        let thunder = weather.thunder_level * weather.rain_level;
        playing.send(&packet(GameEventKind::ThunderLevelChange, thunder));
    }
}

fn packet(event: GameEventKind, param: f32) -> Clientbound<'static> {
    Clientbound::GameEvent(GameEvent { event, param })
}

/// The codec of `WeatherData`: every field is required, and read from a number of any type
/// (`NbtOps.getNumberValue` and `getBooleanValue`).
fn read(data: &Tag) -> Option<WeatherData> {
    let Tag::Compound(data) = data else {
        return None;
    };
    let int = |name| data.get(name).and_then(Tag::as_int);
    let flag = |name| Some(data.get(name).and_then(Tag::as_double)? != 0.0);
    Some(WeatherData {
        clear_weather_time: int("clear_weather_time")?,
        rain_time: int("rain_time")?,
        thunder_time: int("thunder_time")?,
        raining: flag("raining")?,
        thundering: flag("thundering")?,
    })
}

/// `canSeeSky`: the full light of the sky, at a position of `chunk`, which is one of `chunks`.
pub(super) fn sees_sky(chunks: &LoadedChunks, chunk: &LoadedChunk, [x, y, z]: [i32; 3]) -> bool {
    if chunks.no_sky {
        return false;
    }
    let section = usize::try_from(((y - chunk.chunk.min_y()) >> 4) + 1);
    let cell = ((y & 15) << 8 | (z & 15) << 4 | (x & 15)) as usize;
    !section.is_ok_and(|section| chunk.light.sky_brightness(section, cell) < 15)
}

/// What falls on `pos` while it rains: it must see the sky with nothing that stops movement
/// or holds a fluid at or above it. The biome is the one the chunk stores for the block
/// (`LevelReader.getBiome`). `None` in a chunk which is not loaded.
pub(super) fn falls_at(
    chunks: &LoadedChunks,
    sea: i32,
    pos @ [x, y, z]: [i32; 3],
) -> Option<Precipitation> {
    let chunk = chunks.get(ChunkPos {
        x: x >> 4,
        z: z >> 4,
    })?;
    let min_y = chunk.chunk.min_y();
    if !sees_sky(chunks, chunk, pos) {
        return None;
    }
    // `MOTION_BLOCKING`: the height above the highest such block.
    let heights = chunk.chunk.heightmap(HeightmapType::MotionBlocking);
    let above = min_y + heights.get((x & 15) as usize, (z & 15) as usize) as i32;
    if above > y {
        return None;
    }
    BiomeClimate::of(chunk.chunk.biome(x, y, z))?.falling(pos, sea)
}

#[cfg(test)]
pub(crate) mod tests;
