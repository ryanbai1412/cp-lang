//! The threads the database runs a query's independent keys on (`Db::each`): stages never
//! start threads themselves.
use cpl_next_db::db::Spawn;

pub(crate) struct Threads;

impl Spawn for Threads {
    fn all<'s>(&self, jobs: Vec<Box<dyn FnOnce() + Send + 's>>) {
        std::thread::scope(|s| jobs.into_iter().for_each(|j| drop(s.spawn(j))));
    }
}
