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
        // One core, or a host with no threads (the browser's wasm): the jobs run here, in order.
        if workers <= 1 {
            jobs.into_iter().for_each(|job| job());
            return;
        }
        let queue = Mutex::new(jobs.into_iter());
        let next = || queue.lock().unwrap_or_else(|e| e.into_inner()).next();
        // The first job's panic, raised again here with its own payload, so a cancelled query
        // unwinds its starter as `Cancelled` (`Spawn::all`); the other workers stop taking jobs.
        let raised: Mutex<Option<Box<dyn std::any::Any + Send>>> = Mutex::new(None);
        let raise = |p| {
            let mut first = raised.lock().unwrap_or_else(|e| e.into_inner());
            first.get_or_insert(p);
        };
        let stopped = || raised.lock().unwrap_or_else(|e| e.into_inner()).is_some();
        std::thread::scope(|s| {
            for _ in 0..workers {
                s.spawn(|| {
                    while let Some(job) = next().filter(|_| !stopped()) {
                        if let Err(p) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job))
                        {
                            raise(p);
                        }
                    }
                });
            }
        });
        if let Some(p) = raised.into_inner().unwrap_or_else(|e| e.into_inner()) {
            std::panic::resume_unwind(p);
        }
    }
}
