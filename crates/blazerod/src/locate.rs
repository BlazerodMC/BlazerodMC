//! The thread which searches for `/locate`: a search may cost seconds, which the tick
//! does not have. One at a time, in the order asked.

use std::io;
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
                    let result = search(&job);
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
        // The thread only ends with a search which panics: the command then stays
        // unanswered, as the panic is already reported.
        let _ = self.jobs.send(job);
    }

    /// The searches which are over.
    pub fn found(&self) -> impl Iterator<Item = (u64, Found)> {
        self.found.try_iter()
    }
}
