//! The thread which searches for `/locate`: a search may cost seconds, which the tick
//! does not have. One at a time, in the order asked.

use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc;
use std::thread;

use blazerod_game::game::LocateJob;

/// A block and its biome, if the search found one.
pub type Found = Option<([i32; 3], u16)>;

pub struct Locator {
    jobs: mpsc::Sender<LocateJob>,
    found: mpsc::Receiver<(u64, Found)>,
}

impl Locator {
    /// The thread ends once the `Locator` is dropped and its search is over.
    pub fn start(search: impl Fn(&LocateJob) -> Found + Send + 'static) -> io::Result<Self> {
        let (jobs, asked) = mpsc::channel::<LocateJob>();
        let (answer, found) = mpsc::channel();
        thread::Builder::new()
            .name("locate".to_owned())
            .spawn(move || {
                for job in asked {
                    let started = std::time::Instant::now();
                    // A search which panics is reported and answers nothing found: what waits
                    // for it must be let go.
                    let result = catch_unwind(AssertUnwindSafe(|| search(&job))).unwrap_or(None);
                    let taken = started.elapsed().as_millis();
                    log::info!("Locating a biome took {taken} ms");
                    if answer.send((job.request, result)).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self { jobs, found })
    }

    pub fn ask(&self, job: LocateJob) {
        // The thread only ends once the `Locator` is dropped.
        let _ = self.jobs.send(job);
    }

    /// The searches which are over.
    pub fn found(&self) -> impl Iterator<Item = (u64, Found)> {
        self.found.try_iter()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_search_which_panics_is_answered_and_the_next_one_made() {
        let locator = Locator::start(|job| {
            assert!(job.request != 1, "no search");
            Some(([1, 2, 3], 4))
        })
        .unwrap();
        for request in [1, 2] {
            locator.ask(LocateJob {
                request,
                origin: [0; 3],
                biomes: Vec::new(),
            });
        }
        let next = || locator.found.recv_timeout(Duration::from_secs(30)).unwrap();
        assert_eq!(next(), (1, None));
        assert_eq!(next(), (2, Some(([1, 2, 3], 4))));
    }
}
