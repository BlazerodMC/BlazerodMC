//! `LocateCommand`, of biomes. The search, which vanilla makes on its tick thread, is the
//! server's to make elsewhere: the command leaves a [`LocateJob`] and answers once it is done.

use std::collections::BTreeMap;

use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_text::{ClickEvent, Color, HoverEvent, Text};

use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, Tree, Value};
use crate::game::Game;

/// How many searches may wait: a command costs seconds of a core.
const WAITING: usize = 8;

/// A search for the biome closest to a block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocateJob {
    /// To give back to [`Game::located`].
    pub request: u64,
    pub origin: [i32; 3],
    /// Indices in the biome registry.
    pub biomes: Vec<u16>,
}

#[derive(Debug)]
struct Waiting {
    source: Source,
    origin: [i32; 3],
    asked: String,
    rcon: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Locating {
    jobs: Vec<LocateJob>,
    waiting: BTreeMap<u64, Waiting>,
    requests: u64,
}

pub(super) fn register(tree: &mut Tree<Action>, root: usize) {
    let locate = tree.literal(root, "locate");
    tree.require(locate, 2);
    let biome = tree.literal(locate, "biome");
    let biome = tree.argument(biome, "biome", ArgumentType::Biome);
    tree.executes(biome, Action::Locate);
}

/// `ComponentUtils.wrapInSquareBrackets` of the coordinates, which a click writes as a
/// `tp` command.
fn coordinates([x, y, z]: [i32; 3]) -> Text {
    let inside = Text::translatable("chat.coordinates").arg(x).arg(y).arg(z);
    let mut shown = Text::translatable("chat.square_brackets")
        .arg(inside)
        .color(Color::GREEN);
    let style = shown.style_mut();
    style.click = Some(ClickEvent::SuggestCommand(format!("/tp @s {x} {y} {z}")));
    let tooltip = Text::translatable("chat.coordinates.tooltip");
    style.hover = Some(HoverEvent::ShowText(Box::new(tooltip)));
    shown
}

impl Game {
    pub(super) fn locate_command(
        &mut self,
        source: &Source,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let Some((_, Value::Biomes { asked, ids })) = arguments.last() else {
            return;
        };
        if self.locating.waiting.len() >= WAITING {
            let message = Text::translatable("command.failed");
            return self.fail(source, message, output);
        }
        let (at, _) = self.stance(source);
        // `BlockPos.containing`.
        #[allow(clippy::cast_possible_truncation)]
        let origin = at.map(|c| c.floor() as i32);
        self.locating.requests += 1;
        let request = self.locating.requests;
        let waiting = Waiting {
            source: source.clone(),
            origin,
            asked: asked.clone(),
            rcon: output.reply.is_some(),
        };
        self.locating.waiting.insert(request, waiting);
        self.locating.jobs.push(LocateJob {
            request,
            origin,
            biomes: ids.clone(),
        });
        if source.player.is_none() {
            output.later = Some(request);
        }
    }

    /// The searches to make.
    pub fn take_locate_jobs(&mut self) -> Vec<LocateJob> {
        std::mem::take(&mut self.locating.jobs)
    }

    /// The answer of a search which broke, as vanilla answers a command which throws.
    pub fn locate_broke(&mut self, request: u64) -> ConsoleOutput {
        let Some((source, mut output)) = self.end_search(request).map(|(w, o)| (w.source, o))
        else {
            return ConsoleOutput::default();
        };
        let message = Text::translatable("command.failed");
        self.fail(&source, message, &mut output);
        output
    }

    /// What waits for the search `request`, and the start of its answer.
    fn end_search(&mut self, request: u64) -> Option<(Waiting, ConsoleOutput)> {
        let waiting = self.locating.waiting.remove(&request)?;
        let output = ConsoleOutput {
            reply: waiting.rcon.then(String::new),
            later: waiting.source.player.is_none().then_some(request),
            ..ConsoleOutput::default()
        };
        Some((waiting, output))
    }

    /// `showLocateResult`: what the search `request` found, a block and its biome. For the
    /// console and RCON, what the answer leaves to the server.
    pub fn located(&mut self, request: u64, found: Option<([i32; 3], u16)>) -> ConsoleOutput {
        let Some((waiting, mut output)) = self.end_search(request) else {
            return ConsoleOutput::default();
        };
        let Waiting {
            source,
            origin,
            asked,
            ..
        } = waiting;
        let Some((position, biome)) = found else {
            let message = Text::translatable("commands.locate.biome.not_found").arg(asked);
            self.fail(&source, message, &mut output);
            return output;
        };
        let name = if asked.starts_with('#') {
            let biome = WORLDGEN_BIOME.registry.entries.get(usize::from(biome));
            format!("{asked} ({})", biome.copied().unwrap_or_default())
        } else {
            asked
        };
        let squared: f64 = (0..3)
            .map(|axis| f64::from(position[axis]) - f64::from(origin[axis]))
            .map(|d| d * d)
            .sum();
        // `Mth.floor(Mth.sqrt((float) distSqr))`.
        #[allow(clippy::cast_possible_truncation)]
        let distance = (squared as f32).sqrt().floor() as i32;
        let message = Text::translatable("commands.locate.biome.success")
            .arg(name)
            .arg(coordinates(position))
            .arg(distance);
        self.succeed(&source, message, false, &mut output);
        output
    }
}
