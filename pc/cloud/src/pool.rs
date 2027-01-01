//! A few threads and a queue with set times. When idle, no one wakes up.
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Condvar, Mutex, MutexGuard},
    time::{Duration, Instant},
};

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

type Job = Box<dyn FnOnce() + Send>;
#[derive(Default)]
struct Queue {
    jobs: Vec<(Instant, u64, Job)>,
    seq: u64,
    stop: bool,
}
pub struct Pool(Arc<(Mutex<Queue>, Condvar)>);

impl Pool {
    /// `newest`: the newest request goes first (covers: what's on screen now).
    pub fn new(threads: usize, name: &str, newest: bool) -> Self {
        let shared: Arc<(Mutex<Queue>, Condvar)> = Arc::default();
        for _ in 0..threads {
            let s = shared.clone();
            std::thread::Builder::new()
                .name(name.into())
                .spawn(move || work(&s, newest))
                .expect("thread");
        }
        Self(shared)
    }
    pub fn run(&self, job: impl FnOnce() + Send + 'static) {
        self.after(Duration::ZERO, job)
    }
    pub fn after(&self, delay: Duration, job: impl FnOnce() + Send + 'static) {
        let mut q = lock(&self.0.0);
        if q.stop {
            return;
        }
        q.seq += 1;
        let seq = q.seq;
        q.jobs.push((Instant::now() + delay, seq, Box::new(job)));
        self.0.1.notify_all();
    }
    /// Drops what is in the queue; whoever is in the middle of a request finishes on its own.
    pub fn stop(&self) {
        let jobs = {
            let mut q = lock(&self.0.0);
            q.stop = true;
            std::mem::take(&mut q.jobs)
        };
        self.0.1.notify_all();
        drop(jobs);
    }
}

fn work(s: &(Mutex<Queue>, Condvar), newest: bool) {
    let mut q = lock(&s.0);
    loop {
        if q.stop {
            return;
        }
        let now = Instant::now();
        let due = q.jobs.iter().enumerate().filter(|(_, j)| j.0 <= now);
        let pick = if newest {
            due.max_by_key(|(_, j)| j.1)
        } else {
            due.min_by_key(|(_, j)| (j.0, j.1))
        }
        .map(|(i, _)| i);
        if let Some(i) = pick {
            let job = q.jobs.swap_remove(i).2;
            drop(q);
            let _ = catch_unwind(AssertUnwindSafe(job));
            q = lock(&s.0);
            continue;
        }
        q = match q.jobs.iter().map(|j| j.0).min() {
            Some(t) => s.1.wait_timeout(q, t - now).unwrap_or_else(|e| e.into_inner()).0,
            None => s.1.wait(q).unwrap_or_else(|e| e.into_inner()),
        };
    }
}
