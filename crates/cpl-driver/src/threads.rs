//! The threads the database runs a query's independent keys on (`Db::each`): stages never
//! start threads themselves.
use cpl_db::db::Spawn;
use std::sync::Mutex;

/// One worker per core, each taking the next job until none is left.
pub(crate) struct Threads;

impl Spawn for Threads {
    fn all<'s>(&self, jobs: Vec<Box<dyn FnOnce() + Send + 's>>) {
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        let workers = cores.min(jobs.len());
        let queue = Mutex::new(jobs.into_iter());
        let next = || queue.lock().unwrap_or_else(|e| e.into_inner()).next();
        std::thread::scope(|s| {
            for _ in 0..workers {
                s.spawn(|| {
                    while let Some(job) = next() {
                        job();
                    }
                });
            }
        });
    }
}
