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
    /// The jobs handed over and not answered yet, oldest first.
    in_flight: Vec<Meta>,
    /// Jobs that never reached a thread (it was gone); told by the next `poll`.
    lost: Vec<Written>,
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
            lost: Vec::new(),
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
        // The thread only ends when this sender is dropped, its answers have no reader, or it panicked. A job
        // sent to one that has gone comes back here: it is told as failed by the next `poll`, which also
        // takes the dead link away so that the next job makes a new thread.
        let meta = job.meta.clone();
        match link.jobs.send(job) {
            Ok(()) => self.in_flight.push(meta),
            Err(_) => self.lost.push(stopped(meta)),
        }
    }

    /// How many writes are handed over and not answered yet.
    pub(super) fn in_flight(&self) -> usize {
        self.in_flight.len()
    }

    /// The paths of those writes, oldest first.
    pub(super) fn paths_in_flight(&self) -> Vec<PathBuf> {
        self.in_flight.iter().map(|m| m.path.clone()).collect()
    }

    /// The writes that ended since the last call; never waits.
    ///
    /// A thread that has ended while jobs are still unanswered (it panicked) is noticed here: those jobs are
    /// told as failed, nothing stays "in flight", and the next job makes a new thread.
    pub(super) fn poll(&mut self) -> Vec<Written> {
        let mut out = std::mem::take(&mut self.lost);
        // Asked before the answers are taken: a thread that ended has sent everything it ever will.
        let ended = self.link.as_ref().is_some_and(|l| l.thread.is_finished());
        if let Some(link) = &self.link {
            while let Ok(w) = link.done.try_recv() {
                forget(&mut self.in_flight, &w.meta.path);
                out.push(w);
            }
        }
        if ended {
            if let Some(link) = self.link.take() {
                let _ = link.thread.join();
            }
            out.extend(self.in_flight.drain(..).map(stopped));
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
        let mut out = std::mem::take(&mut self.lost);
        for w in done.try_iter() {
            forget(&mut self.in_flight, &w.meta.path);
            out.push(w);
        }
        // A job the thread never answered (it panicked) is told as failed, not forgotten.
        out.extend(self.in_flight.drain(..).map(stopped));
        out
    }
}

/// The end of a job that no thread wrote.
fn stopped(meta: Meta) -> Written {
    Written {
        took: meta.began.elapsed(),
        result: Err(format!(
            "cannot write {}: the save writer thread stopped",
            meta.path.display()
        )),
        meta,
    }
}

/// Takes the oldest job in flight for `path` out of the list.
fn forget(in_flight: &mut Vec<Meta>, path: &Path) {
    if let Some(i) = in_flight.iter().position(|m| m.path == path) {
        in_flight.remove(i);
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

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;

    fn job(name: &str) -> Job {
        Job {
            meta: Meta {
                tag: Tag::SaveAt,
                path: PathBuf::from(name),
                tick: sf_sim::Tick(1),
                bytes: 1,
                sim: Duration::ZERO,
                began: Instant::now(),
            },
            data: vec![1],
        }
    }

    /// A write that panics once kills the thread. Every job it had not answered, and every job sent to it
    /// afterwards, is told as failed (none stays "in flight"), and the next job makes a new thread that writes.
    #[test]
    fn a_dead_thread_fails_its_jobs_and_the_next_job_makes_a_new_thread() {
        let panics = Arc::new(AtomicBool::new(true));
        let p = Arc::clone(&panics);
        let mut w = SaveWriter::with_write(move |_, _| {
            assert!(
                !p.swap(false, Ordering::SeqCst),
                "the write hook panics once"
            );
            Ok(())
        });
        w.submit(job("a"));
        // Jobs go on being sent until one finds the thread gone (the send is what tells `submit`).
        let until = Instant::now() + Duration::from_secs(60);
        let mut sent = 1;
        while w.lost.is_empty() {
            assert!(
                Instant::now() < until,
                "no job found the dead writer thread within 60 s"
            );
            w.submit(job("b"));
            sent += 1;
            std::thread::yield_now();
        }
        let mut told = Vec::new();
        while told.len() < sent {
            assert!(
                Instant::now() < until,
                "only {} of {sent} jobs were told within 60 s",
                told.len()
            );
            told.extend(w.poll());
            std::thread::yield_now();
        }
        assert_eq!(told.len(), sent);
        assert!(told.iter().all(|t| {
            t.result
                .as_ref()
                .is_err_and(|e| e.ends_with("the save writer thread stopped"))
        }));
        assert_eq!(w.in_flight(), 0, "nothing is left in flight");
        w.submit(job("c"));
        let after = w.finish();
        assert_eq!(after.len(), 1);
        assert!(after[0].result.is_ok(), "a new thread wrote it");
    }
}
