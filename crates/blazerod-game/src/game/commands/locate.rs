//! `LocateCommand`, of biomes, structures and points of interest. The search, which vanilla makes on
//! its tick thread, is the
//! server's to make elsewhere: the command leaves a [`LocateJob`] and answers once it is done.

use std::collections::BTreeMap;

use blazerod_data::PoiKind;
use blazerod_text::{ClickEvent, Color, HoverEvent, Text};
use blazerod_world::ChunkPos;

use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, Tree, Value};
use crate::game::Game;
use crate::loaded_chunks::poi::{Around, Found};
use crate::loot::Chart;
use crate::map::PIXELS;

/// How many searches may wait: a command costs seconds of a core.
const WAITING: usize = 8;

/// A search for what is closest to a block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocateJob {
    /// To give back to [`Game::located`].
    pub request: u64,
    /// The dimension searched, by name.
    pub dimension: &'static str,
    pub origin: [i32; 3],
    /// What is looked for, by name: for the log.
    pub asked: String,
    pub wanted: Wanted,
}

/// The answer of a search.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    /// A block and what is there, for `/locate`.
    Place(Option<([i32; 3], &'static str)>),
    /// Where an exploration map leads, and what it shows.
    Chart(Option<([i32; 3], Box<[u8; PIXELS]>)>),
}

/// What a [`LocateJob`] looks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wanted {
    /// Indices in the biome registry.
    Biomes(Vec<u16>),
    /// Names in the structure registry.
    Structures(Vec<&'static str>),
    /// Points of interest: the closest of the loaded chunks, known when asked, and the
    /// chunks within reach which the search then has not to read.
    Points {
        kinds: Vec<&'static PoiKind>,
        loaded_closest: Option<Found>,
        loaded: Vec<ChunkPos>,
    },
    /// The structure an exploration map leads to, and what the map shows around it: the
    /// answer goes to [`Game::charted`].
    Chart(Chart),
}

#[derive(Debug)]
struct Waiting {
    source: Source,
    origin: [i32; 3],
    asked: String,
    /// The word of the command, which the messages are named after.
    kind: &'static str,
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
    let structure = tree.literal(locate, "structure");
    let structure = tree.argument(structure, "structure", ArgumentType::Structure);
    tree.executes(structure, Action::Locate);
    let biome = tree.literal(locate, "biome");
    let biome = tree.argument(biome, "biome", ArgumentType::Biome);
    tree.executes(biome, Action::Locate);
    let poi = tree.literal(locate, "poi");
    let poi = tree.argument(poi, "poi", ArgumentType::PointOfInterest);
    tree.executes(poi, Action::Locate);
}

/// `ComponentUtils.wrapInSquareBrackets` of the coordinates, which a click writes as a
/// `tp` command. Without `y`, a `~`.
fn coordinates(x: i32, y: Option<i32>, z: i32) -> Text {
    let y = y.map_or_else(|| "~".to_owned(), |y| y.to_string());
    let inside = Text::translatable("chat.coordinates")
        .arg(x)
        .arg(y.clone())
        .arg(z);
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
        let at = self.stance(source).position;
        // `BlockPos.containing`.
        #[allow(clippy::cast_possible_truncation)]
        let origin = at.map(|c| c.floor() as i32);
        let (asked, kind, wanted) = match arguments.last() {
            Some((_, Value::Biomes { asked, ids })) => {
                (asked, "biome", Wanted::Biomes(ids.clone()))
            }
            Some((_, Value::Structures { asked, names })) => {
                (asked, "structure", Wanted::Structures(names.clone()))
            }
            Some((_, Value::Points { asked, kinds })) => {
                (asked, "poi", self.points_wanted(origin, kinds.clone()))
            }
            _ => return,
        };
        if self.locating.waiting.len() >= WAITING {
            let message = Text::translatable("command.failed");
            return self.fail(source, message, output);
        }
        let request = self.next_locate_request();
        let waiting = Waiting {
            source: source.clone(),
            origin,
            asked: asked.clone(),
            kind,
            rcon: output.reply.is_some(),
        };
        self.locating.waiting.insert(request, waiting);
        self.locating.jobs.push(LocateJob {
            request,
            dimension: self.dimension(),
            origin,
            asked: asked.clone(),
            wanted,
        });
        if source.player.is_none() {
            output.later = Some(request);
        }
    }

    /// What `/locate poi` asks of the loaded chunks, which only the tick has.
    fn points_wanted(&self, origin: [i32; 3], kinds: Vec<&'static PoiKind>) -> Wanted {
        let around = Around::locate(origin);
        let loaded = around
            .chunks()
            .filter(|&pos| self.chunks.get(pos).is_some());
        Wanted::Points {
            loaded_closest: self
                .chunks
                .closest_point(around, |kind| kinds.contains(&kind)),
            loaded: loaded.collect(),
            kinds,
        }
    }

    pub(in crate::game) fn next_locate_request(&mut self) -> u64 {
        self.locating.requests += 1;
        self.locating.requests
    }

    pub(in crate::game) fn push_locate_job(&mut self, job: LocateJob) {
        self.locating.jobs.push(job);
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

    /// `showLocateResult`: what the search `request` found, a block and what is there. For the
    /// console and RCON, what the answer leaves to the server.
    pub fn located(&mut self, request: u64, found: Option<([i32; 3], &str)>) -> ConsoleOutput {
        let Some((waiting, mut output)) = self.end_search(request) else {
            return ConsoleOutput::default();
        };
        let Waiting {
            source,
            origin,
            asked,
            kind,
            ..
        } = waiting;
        let Some((position, what)) = found else {
            let key = format!("commands.locate.{kind}.not_found");
            let message = Text::translatable(key).arg(asked);
            self.fail(&source, message, &mut output);
            return output;
        };
        let name = if asked.starts_with('#') {
            format!("{asked} ({what})")
        } else {
            asked
        };
        // A biome is at a height; the others are told by their column.
        let column = kind != "biome";
        let squared: f64 = (0..3)
            .filter(|&axis| !column || axis != 1)
            .map(|axis| f64::from(position[axis]) - f64::from(origin[axis]))
            .map(|d| d * d)
            .sum();
        // `Mth.floor(Mth.sqrt((float) distSqr))`.
        #[allow(clippy::cast_possible_truncation)]
        let distance = (squared as f32).sqrt().floor() as i32;
        let [x, y, z] = position;
        let message = Text::translatable(format!("commands.locate.{kind}.success"))
            .arg(name)
            .arg(coordinates(x, (!column).then_some(y), z))
            .arg(distance);
        self.succeed(&source, message, false, distance, &mut output);
        output
    }
}
