//! Work of many like tasks done in steps, a task a step: the reading of
//! many airfoil files, the writing of many spline files.
//!
//! A [`Batch`] holds its tasks and what each gave, in the tasks' order. The
//! caller does tasks on its own thread, a step at a time or for a slice of
//! time ([`Batch::run_for`]), so a window can do them between its frames
//! and show how far they are ([`Batch::progress`]); on the desktop threads
//! of the batch's own can do them instead ([`Batch::spawn`]), and the
//! caller then only waits for them a slice at a time. [`Batch::finish`]
//! does what is left and gives every task's result; dropping the batch
//! gives the work up: the threads stop after the task they are doing.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use web_time::Instant;

/// What the batch's threads and its owner share.
struct Shared<T, R> {
    /// The tasks not yet taken.
    tasks: Vec<Mutex<Option<T>>>,
    /// What each task gave.
    results: Vec<Mutex<Option<R>>>,
    /// Does a task.
    work: Box<dyn Fn(T) -> R + Send + Sync>,
    /// The next task to take.
    next: AtomicUsize,
    /// The tasks done.
    done: AtomicUsize,
    /// A task panicked: its result is missing.
    panicked: AtomicBool,
    /// The work was given up.
    stop: AtomicBool,
}

impl<T, R> Shared<T, R> {
    /// Does the next task; false when none is left to take.
    fn step(&self) -> bool {
        if self.stop.load(Ordering::Relaxed) {
            return false;
        }
        let i = self.next.fetch_add(1, Ordering::Relaxed);
        let Some(task) = self.tasks.get(i).and_then(|t| t.lock().unwrap().take()) else { return false };
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (self.work)(task))) {
            Ok(result) => *self.results[i].lock().unwrap() = Some(result),
            Err(_) => self.panicked.store(true, Ordering::Relaxed),
        }
        self.done.fetch_add(1, Ordering::Release);
        true
    }

    fn all_done(&self) -> bool {
        self.done.load(Ordering::Acquire) >= self.tasks.len()
    }
}

/// Tasks of one kind, done in steps (see the module's description).
pub struct Batch<T, R> {
    shared: Arc<Shared<T, R>>,
    /// Threads of its own do the tasks.
    threaded: bool,
}

impl<T: Send + 'static, R: Send + 'static> Batch<T, R> {
    /// The batch of `tasks`, each done by `work`; nothing is done yet.
    pub fn new(tasks: Vec<T>, work: impl Fn(T) -> R + Send + Sync + 'static) -> Self {
        let results = tasks.iter().map(|_| Mutex::new(None)).collect();
        let shared = Shared {
            tasks: tasks.into_iter().map(|t| Mutex::new(Some(t))).collect(),
            results,
            work: Box::new(work),
            next: AtomicUsize::new(0),
            done: AtomicUsize::new(0),
            panicked: AtomicBool::new(false),
            stop: AtomicBool::new(false),
        };
        Batch { shared: Arc::new(shared), threaded: false }
    }

    /// Starts up to `threads` threads that do the tasks, no more than
    /// there are tasks; none where there are no threads (the browser).
    /// Whether any started.
    pub fn spawn(&mut self, threads: usize) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        for _ in 0..threads.min(self.len()) {
            let shared = self.shared.clone();
            match std::thread::Builder::new().name("batch".into()).spawn(move || while shared.step() {}) {
                Ok(_) => self.threaded = true,
                Err(_) => break,
            }
        }
        #[cfg(target_arch = "wasm32")]
        let _ = threads;
        self.threaded
    }

    /// Whether threads of its own do the tasks: the caller need not wait
    /// for them, only look how far they are.
    pub fn threaded(&self) -> bool {
        self.threaded
    }

    /// Does the next task on this thread; false when none is left to take.
    pub fn step(&self) -> bool {
        self.shared.step()
    }

    /// Works on for `slice`: on this thread a task at least, or, where the
    /// batch has threads of its own, waiting for them. True while tasks
    /// are left.
    pub fn run_for(&self, slice: Duration) -> bool {
        let start = Instant::now();
        if self.threaded {
            while !self.shared.all_done() && start.elapsed() < slice {
                #[cfg(not(target_arch = "wasm32"))]
                std::thread::sleep(Duration::from_millis(1).min(slice.saturating_sub(start.elapsed())));
            }
        } else {
            while self.step() && start.elapsed() < slice {}
        }
        !self.shared.all_done()
    }

    /// How many tasks there are.
    pub fn len(&self) -> usize {
        self.shared.tasks.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// How many are done.
    pub fn done(&self) -> usize {
        self.shared.done.load(Ordering::Acquire).min(self.len())
    }

    /// The share of the tasks done, 0 to 1 (1 for none).
    pub fn progress(&self) -> f32 {
        if self.is_empty() {
            return 1.0;
        }
        self.done() as f32 / self.len() as f32
    }

    /// Does what is left (on this thread, beside the batch's threads) and
    /// gives each task's result, in the tasks' order.
    ///
    /// # Panics
    ///
    /// Where a task panicked, as it would have done on this thread.
    pub fn finish(self) -> Vec<R> {
        while self.step() {}
        // Tasks other threads are still doing.
        while !self.shared.all_done() {
            #[cfg(not(target_arch = "wasm32"))]
            std::thread::sleep(Duration::from_micros(200));
        }
        assert!(!self.shared.panicked.load(Ordering::Relaxed), "a task of the batch panicked");
        self.shared.results.iter().map(|r| r.lock().unwrap().take().expect("every task is done")).collect()
    }

    /// Gives up what is not done, and gives the results of the tasks done,
    /// with their places among the tasks: the threads stop after the task
    /// they are doing, which is waited for.
    pub fn stop(self) -> Vec<(usize, R)> {
        self.shared.stop.store(true, Ordering::Relaxed);
        // A task is taken before it is done: those taken are waited for.
        let taken = self.shared.next.load(Ordering::Relaxed).min(self.len());
        let untaken = (taken..self.len()).filter(|&i| self.shared.tasks[i].lock().unwrap().take().is_some()).count();
        while self.shared.done.load(Ordering::Acquire) + untaken < self.len() {
            #[cfg(not(target_arch = "wasm32"))]
            std::thread::sleep(Duration::from_micros(200));
        }
        self.shared.results.iter().enumerate().filter_map(|(i, r)| r.lock().unwrap().take().map(|r| (i, r))).collect()
    }
}

impl<T, R> Drop for Batch<T, R> {
    /// Gives the work up: the threads stop after the task they are doing.
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Done a step at a time on the caller's thread: the progress follows
    /// the tasks done, and the results come in the tasks' order.
    #[test]
    fn steps_on_the_callers_thread() {
        let batch = Batch::new((0..5).collect(), |i: i32| i * i);
        assert_eq!((batch.len(), batch.done(), batch.progress()), (5, 0, 0.0));
        assert!(batch.step());
        assert!(batch.step());
        assert_eq!((batch.done(), batch.progress()), (2, 0.4));
        // A slice of no time does one task.
        assert!(batch.run_for(Duration::ZERO));
        assert_eq!(batch.done(), 3);
        assert_eq!(batch.finish(), [0, 1, 4, 9, 16]);
        let empty = Batch::new(Vec::<i32>::new(), |i| i);
        assert_eq!(empty.progress(), 1.0);
        assert!(!empty.run_for(Duration::ZERO));
        assert!(empty.finish().is_empty());
    }

    /// Done by threads of its own, the results are as on one thread, in
    /// the tasks' order; the caller waits a slice at a time.
    #[test]
    fn threads_give_the_same_results_in_order() {
        let tasks: Vec<u64> = (0..2000).collect();
        let mut batch = Batch::new(tasks.clone(), |i: u64| {
            std::thread::sleep(Duration::from_micros(50));
            i * 3
        });
        assert!(batch.spawn(4));
        let mut slices = 0;
        while batch.run_for(Duration::from_millis(5)) {
            slices += 1;
            assert!(slices < 10_000, "the threads end");
        }
        assert_eq!(batch.progress(), 1.0);
        assert_eq!(batch.finish(), tasks.iter().map(|i| i * 3).collect::<Vec<_>>());
        // Finished early, the caller does what is left beside them.
        let mut batch = Batch::new(tasks.clone(), |i: u64| i + 1);
        batch.spawn(2);
        assert_eq!(batch.finish(), tasks.iter().map(|i| i + 1).collect::<Vec<_>>());
    }

    /// Stopped, it gives what was done, with each task's place, and the
    /// rest is not done; dropped, its threads stop.
    #[test]
    fn stopping_keeps_what_was_done() {
        let count = Arc::new(AtomicUsize::new(0));
        let counted = count.clone();
        let batch = Batch::new((0..10).collect(), move |i: usize| {
            counted.fetch_add(1, Ordering::Relaxed);
            i * 10
        });
        batch.step();
        batch.step();
        assert_eq!(batch.stop(), [(0, 0), (1, 10)]);
        assert_eq!(count.load(Ordering::Relaxed), 2);

        let count = Arc::new(AtomicUsize::new(0));
        let counted = count.clone();
        let mut batch = Batch::new((0..10_000).collect(), move |i: usize| {
            counted.fetch_add(1, Ordering::Relaxed);
            std::thread::sleep(Duration::from_micros(100));
            i
        });
        batch.spawn(3);
        batch.run_for(Duration::from_millis(5));
        let kept = batch.stop();
        let done = count.load(Ordering::Relaxed);
        assert_eq!(kept.len(), done, "every task begun is kept");
        assert!(done < 10_000);
        assert!(kept.iter().all(|&(i, r)| i == r));
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(count.load(Ordering::Relaxed), done, "nothing is done after it stopped");
    }

    /// A task that panics makes the finish panic, as on one thread.
    #[test]
    #[should_panic(expected = "a task of the batch panicked")]
    fn a_panic_is_not_lost() {
        let batch = Batch::new(vec![1, 0, 2], |i: i32| {
            assert!(i != 0, "zero");
            i
        });
        batch.finish();
    }
}
