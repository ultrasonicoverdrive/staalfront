//! The save writer thread (WP13.3b-3, `docs/rules/save.md` "WP13.3b-3"): the one thread that puts the bytes of
//! a save on the disk, so that the render thread never waits for the file system.
//!
//! The render thread encodes the file (identity, host state, `savefile::write_bytes`) and chooses its path,
//! then hands a [`Job`] over a channel; the thread writes it with the function it was made with (production:
//! [`write_atomic`], a temporary file renamed over the name) and sends back a [`Written`], which the runner
//! takes once per frame. The thread is made at the first job, and [`SaveWriter::finish`] closes the channel,
//! lets the thread write what was queued and joins it: a scene change and the exit call it, so no file is left
//! half written and no result is lost. Jobs are written in the order they were queued.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
#[cfg(test)]
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::save::write_atomic;
use crate::quick_save::Kind;

/// How a file is put on the disk. A test hands in its own to hold or fail a write.
pub(super) type WriteFn = dyn Fn(&Path, &[u8]) -> io::Result<()> + Send + Sync;

/// Where a job came from, which says how its end is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tag {
    /// `--save-at`.
    SaveAt,
    /// A quick save or an autosave.
    File(Kind),
}

/// What a write is about; comes back with its result.
#[derive(Clone, Debug)]
pub(super) struct Meta {
    pub tag: Tag,
    pub path: PathBuf,
    pub tick: sf_sim::Tick,
    /// The size of the file.
    pub bytes: usize,
    /// How long the sim thread stood still for the save (`SaveParts::took`).
    pub sim: Duration,
    /// When the render thread began to build the file.
    pub began: Instant,
}

/// One file to write.
pub(super) struct Job {
    pub meta: Meta,
    pub data: Vec<u8>,
}

/// A write that ended.
pub(super) struct Written {
    pub meta: Meta,
    /// From the build of the file to the end of its write.
    pub took: Duration,
    /// `Err` is the reason, worded for the player.
    pub result: Result<(), String>,
}

/// The thread, its two channels and the jobs it has not answered yet.
struct Link {
    jobs: Sender<Job>,
    done: Receiver<Written>,
    thread: JoinHandle<()>,
}

/// The runner's save writer.
pub(super) struct SaveWriter {
    write: Arc<WriteFn>,
    link: Option<Link>,
    /// The paths of the jobs handed over and not answered yet, oldest first.
    in_flight: Vec<PathBuf>,
    /// A test's hook, called when `finish` begins to wait for the thread (it opens the gate that holds a write).
    #[cfg(test)]
    pub(super) before_join: Option<Box<dyn Fn() + Send + Sync>>,
}

impl SaveWriter {
    /// A writer that writes with [`write_atomic`]. No thread yet: it is made at the first job.
    pub(super) fn new() -> SaveWriter {
        SaveWriter::with_write(write_atomic)
    }

    /// A writer that writes with `write` (the tests'; the game uses [`SaveWriter::new`]).
    pub(super) fn with_write(
        write: impl Fn(&Path, &[u8]) -> io::Result<()> + Send + Sync + 'static,
    ) -> SaveWriter {
        SaveWriter {
            write: Arc::new(write),
            link: None,
            in_flight: Vec::new(),
            #[cfg(test)]
            before_join: None,
        }
    }

    /// Queues `job`: the thread (made now if there is none) writes it after the ones before it.
    pub(super) fn submit(&mut self, job: Job) {
        let link = self.link.get_or_insert_with(|| {
            let (jobs, queue) = channel::<Job>();
            let (reply, done) = channel::<Written>();
            let write = Arc::clone(&self.write);
            let thread = std::thread::Builder::new()
                .name("sf-save-writer".to_owned())
                .spawn(move || {
                    for job in queue {
                        let result = write(&job.meta.path, &job.data)
                            .map_err(|e| format!("cannot write {}: {e}", job.meta.path.display()));
                        let took = job.meta.began.elapsed();
                        if reply
                            .send(Written {
                                meta: job.meta,
                                took,
                                result,
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                })
                .expect("the save writer thread starts");
            Link { jobs, done, thread }
        });
        self.in_flight.push(job.meta.path.clone());
        // The thread only ends when this sender is dropped or its answers have no reader.
        let _ = link.jobs.send(job);
    }

    /// How many writes are handed over and not answered yet.
    pub(super) fn in_flight(&self) -> usize {
        self.in_flight.len()
    }

    /// The paths of those writes.
    pub(super) fn paths_in_flight(&self) -> &[PathBuf] {
        &self.in_flight
    }

    /// The writes that ended since the last call; never waits.
    pub(super) fn poll(&mut self) -> Vec<Written> {
        let mut out = Vec::new();
        if let Some(link) = &self.link {
            while let Ok(w) = link.done.try_recv() {
                out.push(w);
            }
        }
        for w in &out {
            self.forget(&w.meta.path);
        }
        out
    }

    /// Waits until everything queued is written, joins the thread and returns the writes that had not been
    /// taken. A later job makes a new thread.
    pub(super) fn finish(&mut self) -> Vec<Written> {
        let Some(Link { jobs, done, thread }) = self.link.take() else {
            return Vec::new();
        };
        #[cfg(test)]
        if let Some(hook) = &self.before_join {
            hook();
        }
        drop(jobs);
        if thread.join().is_err() {
            eprintln!("sf_game: the save writer thread panicked");
        }
        let out: Vec<Written> = done.try_iter().collect();
        // A job the thread never answered (it panicked) is not in flight any more either.
        self.in_flight.clear();
        out
    }

    fn forget(&mut self, path: &Path) {
        if let Some(i) = self.in_flight.iter().position(|p| p == path) {
            self.in_flight.remove(i);
        }
    }
}

impl Drop for SaveWriter {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

/// A one-shot gate for a test's write function: it holds the writer until [`Gate::open`].
#[cfg(test)]
pub(super) struct Gate(Arc<(Mutex<bool>, std::sync::Condvar)>);

#[cfg(test)]
impl Gate {
    pub(super) fn closed() -> Gate {
        Gate(Arc::new((Mutex::new(false), std::sync::Condvar::new())))
    }

    pub(super) fn open(&self) {
        *self.0.0.lock().unwrap() = true;
        self.0.1.notify_all();
    }

    pub(super) fn wait(&self) {
        let mut open = self.0.0.lock().unwrap();
        while !*open {
            open = self.0.1.wait(open).unwrap();
        }
    }
}

#[cfg(test)]
impl Clone for Gate {
    fn clone(&self) -> Gate {
        Gate(Arc::clone(&self.0))
    }
}
