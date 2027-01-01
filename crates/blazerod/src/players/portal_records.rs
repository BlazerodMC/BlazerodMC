//! The portals of the chunks which are not loaded, read off the tick for the game's
//! [`PortalSearch`]es: one thread reads one square at a time, and the searches of the same
//! squares share what it finds.

use std::collections::VecDeque;
use std::io;
use std::sync::{Arc, mpsc};
use std::thread;

use blazerod_game::game::PortalSearch;
use blazerod_game::loaded_chunks::poi::Found;
use blazerod_world::ChunkPos;

use super::Players;
use crate::chunks::Source;

/// The squares which wait for the reader at most: the game keeps the other searches.
const QUEUE: usize = 8;

/// One square of one dimension, and those who asked for it.
struct Square {
    dimension: &'static str,
    chunks: Vec<ChunkPos>,
    waiting: Vec<PortalSearch>,
}

type Asked = (Arc<Source>, Vec<ChunkPos>);

/// The thread which reads, started with the first search.
struct Reader {
    ask: mpsc::Sender<Asked>,
    answers: mpsc::Receiver<Vec<Found>>,
}

impl Reader {
    fn start() -> io::Result<Self> {
        let (ask, asked) = mpsc::channel::<Asked>();
        let (answer, answers) = mpsc::channel();
        thread::Builder::new()
            .name("portal records".to_owned())
            .spawn(move || {
                for (source, chunks) in asked {
                    let read = source.saved_portals();
                    let found = chunks.into_iter().flat_map(read).collect();
                    // Nobody listens once the server stops.
                    if answer.send(found).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self { ask, answers })
    }
}

#[derive(Default)]
pub(super) struct PortalReads {
    reader: Option<Reader>,
    /// The first is the one being read while `reading`.
    queue: VecDeque<Square>,
    reading: bool,
}

impl Players {
    /// Gives the game what is read, takes its new searches and has the next square read.
    pub(super) fn search_portals(&mut self) {
        let reader = self.portal_reads.reader.as_ref();
        if let Some(found) = reader.and_then(|reader| reader.answers.try_recv().ok()) {
            self.answer_square(&found);
        }
        let room = QUEUE - self.portal_reads.queue.len().min(QUEUE);
        for search in self.game.take_portal_searches(room) {
            let chunks: Vec<_> = search.chunks().collect();
            let queue = &mut self.portal_reads.queue;
            let same = queue
                .iter_mut()
                .find(|square| square.dimension == search.dimension && square.chunks == chunks);
            match same {
                Some(square) => square.waiting.push(search),
                None => queue.push_back(Square {
                    dimension: search.dimension,
                    chunks,
                    waiting: vec![search],
                }),
            }
        }
        if !self.portal_reads.reading {
            self.read_next_square();
        }
    }

    fn answer_square(&mut self, found: &[Found]) {
        self.portal_reads.reading = false;
        let Some(square) = self.portal_reads.queue.pop_front() else {
            return;
        };
        for search in square.waiting {
            let held = found.iter().copied().filter(|found| search.holds(found));
            self.game.portals_read(search.request, held.collect());
        }
    }

    fn read_next_square(&mut self) {
        let Some(square) = self.portal_reads.queue.front() else {
            return;
        };
        let (dimension, chunks) = (square.dimension, square.chunks.clone());
        // A dimension without files has nothing stored.
        let Some(source) = self.source_of(dimension) else {
            return self.answer_square(&[]);
        };
        if self.portal_reads.reader.is_none() {
            match Reader::start() {
                Ok(reader) => self.portal_reads.reader = Some(reader),
                Err(error) => {
                    log::error!("The portals of unloaded chunks cannot be read: {error}");
                    return self.answer_square(&[]);
                }
            }
        }
        let reader = self.portal_reads.reader.as_ref();
        self.portal_reads.reading =
            reader.is_some_and(|reader| reader.ask.send((source, chunks)).is_ok());
    }
}
