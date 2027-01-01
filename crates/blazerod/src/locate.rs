//! The thread which searches for `/locate`: a search may cost seconds, which the tick
//! does not have. One at a time, in the order asked.

use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc;
use std::thread;

use blazerod_game::game::{Answer, LocateJob};

/// What became of a search: `Err` if it broke, which is not to find nothing.
pub type Outcome = Result<Answer, Broken>;

#[derive(Debug, PartialEq, Eq)]
pub struct Broken;

pub struct Locator {
    jobs: mpsc::Sender<LocateJob>,
    found: mpsc::Receiver<(u64, Outcome)>,
}

impl Locator {
    /// The thread ends once the `Locator` is dropped and its search is over.
    pub fn start(search: impl Fn(&LocateJob) -> Answer + Send + 'static) -> io::Result<Self> {
        let (jobs, asked) = mpsc::channel::<LocateJob>();
        let (answer, found) = mpsc::channel();
        thread::Builder::new()
            .name("locate".to_owned())
            .spawn(move || {
                for job in asked {
                    let started = std::time::Instant::now();
                    // What waits for a search which panics must be let go.
                    let search = AssertUnwindSafe(|| search(&job));
                    let result = catch_unwind(search).map_err(|panic| {
                        let said = panic.downcast_ref::<&str>().copied();
                        let said =
                            said.or_else(|| panic.downcast_ref::<String>().map(String::as_str));
                        log::error!("A search of /locate panicked: {}", said.unwrap_or_default());
                        Broken
                    });
                    let taken = started.elapsed().as_millis();
                    log::info!("Locating {} took {taken} ms", job.asked);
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
    pub fn found(&self) -> impl Iterator<Item = (u64, Outcome)> {
        self.found.try_iter()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use blazerod_game::game::Wanted;

    use super::*;

    #[test]
    fn a_search_which_panics_is_told_apart_and_the_next_one_made() {
        let locator = Locator::start(|job| {
            assert!(job.request != 1, "no search");
            Answer::Place(Some(([1, 2, 3], "found")))
        })
        .unwrap();
        for request in [1, 2] {
            locator.ask(LocateJob {
                dimension: "minecraft:overworld",
                request,
                origin: [0; 3],
                asked: String::new(),
                wanted: Wanted::Biomes(Vec::new()),
            });
        }
        let next = || locator.found.recv_timeout(Duration::from_secs(30)).unwrap();
        assert_eq!(next(), (1, Err(Broken)));
        assert_eq!(next(), (2, Ok(Answer::Place(Some(([1, 2, 3], "found"))))));
    }
}
