//! The portals of the chunks which are not loaded, read off the tick for the game's
//! [`PortalSearch`](blazerod_game::game::PortalSearch)es: one thread a search, which is rare.

use std::sync::mpsc;
use std::thread;

use blazerod_game::loaded_chunks::poi::Found;

use super::Players;

/// The way back from the threads which read.
#[derive(Debug)]
pub(super) struct PortalReads {
    answer: mpsc::Sender<(u64, Vec<Found>)>,
    answers: mpsc::Receiver<(u64, Vec<Found>)>,
}

impl Default for PortalReads {
    fn default() -> Self {
        let (answer, answers) = mpsc::channel();
        Self { answer, answers }
    }
}

impl Players {
    /// Starts the searches the game asks for, and gives it those which are read.
    pub(super) fn search_portals(&mut self) {
        for search in self.game.take_portal_searches() {
            let request = search.request;
            // A dimension without files has nothing stored.
            let Some(source) = self.source_of(search.dimension) else {
                self.game.portals_read(request, Vec::new());
                continue;
            };
            let read = source.saved_portals();
            let answer = self.portal_reads.answer.clone();
            let started = thread::Builder::new()
                .name("portal records".to_owned())
                .spawn(move || {
                    let found = search.chunks().flat_map(read);
                    let found = found.filter(|found| search.holds(found)).collect();
                    // Nobody listens once the server stops.
                    let _ = answer.send((request, found));
                });
            if let Err(error) = started {
                log::error!("The portals of unloaded chunks cannot be read: {error}");
                self.game.portals_read(request, Vec::new());
            }
        }
        for (request, found) in self.portal_reads.answers.try_iter() {
            self.game.portals_read(request, found);
        }
    }
}
