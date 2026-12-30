//! `WeatherCommand`: `/weather clear|rain|thunder [duration]`.

use blazerod_text::Text;

use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, NodeId, Tree, Value};
use crate::game::Game;
use crate::game::weather::{RAIN_DELAY, RAIN_DURATION, THUNDER_DURATION};

#[derive(Debug, Clone, Copy)]
pub(super) enum Weather {
    Clear,
    Rain,
    Thunder,
}

pub(super) fn register(tree: &mut Tree<Action>, root: NodeId) {
    let weather = tree.literal(root, "weather");
    tree.require(weather, 2);
    for (name, kind) in [
        ("clear", Weather::Clear),
        ("rain", Weather::Rain),
        ("thunder", Weather::Thunder),
    ] {
        let literal = tree.literal(weather, name);
        tree.executes(literal, Action::Weather(kind));
        let duration = tree.argument(literal, "duration", ArgumentType::Time(Some(1)));
        tree.executes(duration, Action::Weather(kind));
    }
}

impl Game {
    pub(super) fn weather_command(
        &mut self,
        source: &Source,
        what: Weather,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let duration = arguments.iter().find_map(|(_, value)| match value {
            &Value::Integer(ticks) => Some(ticks),
            _ => None,
        });
        // Without one, a duration of the natural cycle: of a clear weather, the time until it
        // rains.
        let range = match what {
            Weather::Clear => RAIN_DELAY,
            Weather::Rain => RAIN_DURATION,
            Weather::Thunder => THUNDER_DURATION,
        };
        // The number given back is what was asked, not what was drawn.
        let asked = duration.unwrap_or(-1);
        let duration = duration.unwrap_or_else(|| self.draw(range));
        let key = match what {
            Weather::Clear => {
                self.set_weather(duration, 0, false, false);
                "commands.weather.set.clear"
            }
            Weather::Rain => {
                self.set_weather(0, duration, true, false);
                "commands.weather.set.rain"
            }
            Weather::Thunder => {
                self.set_weather(0, duration, true, true);
                "commands.weather.set.thunder"
            }
        };
        self.succeed(source, Text::translatable(key), true, asked, output);
    }
}

#[cfg(test)]
mod tests;
