//! A walking world built ahead on a thread of its own (`--play-build-ahead`,
//! a play-mode policy that changes no outcome; `spec/play.md`, the
//! thirty-second-session step): while the walker walks the loaded squares,
//! the square it nears is built on this thread over the run's records and
//! files (one store and archive index for every thread, shared read-only:
//! `fo4_plugin::shared`), and handed over through a channel when the walker
//! crosses into it. Nothing else is shared between the threads: a request
//! is sent, an owned result comes back. A build that is not finished when it
//! is needed is waited for; one that was never asked is built where it is
//! needed, as before. Either way the world is the one a build in place
//! would give, and which way it came depends only on what was asked, so a
//! run is the same with and without it, however fast the thread was.
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// What a build gives back: the round it was asked in, the request, its
/// result and the wall seconds the build took on the thread.
type Done<K, T> = (u64, K, Result<T, String>, f64);

/// What the thread tells: a build begun, a build done.
enum Told<K, T> {
    Begun(u64, K),
    Done(Done<K, T>),
}

/// A builder the thread's loop calls once per request.
pub type Builder<'x, K, T> = dyn FnMut(&K) -> Result<T, String> + 'x;

/// The thread's request loop, handed a builder ([`Ahead::spawn_serving`]).
pub type Serve<'s, K, T> = dyn for<'x> FnMut(&'x mut Builder<'x, K, T>) + 's;

/// What the thread answers for a request a newer one replaced before its
/// build began.
pub const SKIPPED: &str = "PlayBuildAheadSkipped";

/// One thread that builds what it is asked in the newest round, in the order
/// asked. A request of a round a newer one replaced is answered as skipped,
/// and one still queued behind another build when it is needed is not
/// waited for by [`Ahead::take`]: the caller builds it ([`Ahead::build_waiting`]
/// builds it next on the thread). The world handed over is the same either
/// way, only the wait differs.
pub struct Ahead<K, T> {
    to: Option<Sender<(u64, K)>>,
    from: Receiver<Told<K, T>>,
    /// The request of this round whose build has begun and not ended.
    begun: Option<K>,
    /// The round: one hand-over ([`Ahead::take`]) ends it, and what was
    /// asked in it and not taken is dropped.
    round: u64,
    /// Requests of this round not answered yet.
    asked: Vec<K>,
    /// Answers of this round not taken yet, with their builds' seconds.
    done: Vec<(K, Result<T, String>, f64)>,
    /// The wall seconds the build last handed over took on the thread
    /// (W2c: said with the hand-over; the thread's pace, never an output).
    pub last_seconds: Option<f64>,
    /// When each request of this round was asked, and the wall seconds
    /// from the ask to the last hand-over (W2c, as `last_seconds`).
    asked_at: Vec<(K, std::time::Instant)>,
    pub last_asked: Option<f64>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// Builds asked, answers taken finished, answers waited for.
    pub counts: [u64; 3],
    /// The round, shared with the thread (since W2g): a request of an
    /// ended round still queued is skipped, not built (W2f-X: a square
    /// asked before a hand-over was built for 16.9 s after it, and the
    /// square needed next waited behind it).
    current: Arc<AtomicU64>,
    /// The caller's order of preference among this round's requests
    /// ([`Ahead::prefer`]), shared with the thread: the next build is the
    /// first queued request in it, else the first asked.
    order: Arc<Mutex<Vec<K>>>,
    /// Builds of an ended round the thread skipped before they began.
    pub skipped: Arc<AtomicU64>,
}

/// The position in `queue` of the request the thread builds next: the
/// first one whose key comes earliest in `order`, else the first queued
/// (W2g; [`Ahead::prefer`]).
fn next_in<K: PartialEq>(
    queue: &std::collections::VecDeque<(u64, K)>,
    order: &[K],
) -> Option<usize> {
    order
        .iter()
        .find_map(|o| queue.iter().position(|q| q.1 == *o))
        .or(if queue.is_empty() { None } else { Some(0) })
}

impl<K, T> Ahead<K, T>
where
    K: PartialEq + Clone + Send + 'static,
    T: Send + 'static,
{
    /// Starts the thread: `make` runs on it first and gives the builder
    /// (which may then hold what stays on the thread: a cache kept from one
    /// build to the next).
    pub fn spawn<M, G>(make: M) -> Result<Self, String>
    where
        M: FnOnce() -> G + Send + 'static,
        G: FnMut(&K) -> Result<T, String>,
    {
        Self::spawn_serving(move |serve: &mut Serve<'_, K, T>| {
            let mut build = make();
            serve(&mut build);
        })
    }

    /// Starts the thread with `body`, which runs on it and hands the
    /// thread's request loop a builder: what the builder borrows (the
    /// shared records and files, a cache kept from one build to the next)
    /// lives in `body` for as long as the loop serves.
    pub fn spawn_serving<F>(body: F) -> Result<Self, String>
    where
        F: FnOnce(&mut Serve<'_, K, T>) + Send + 'static,
    {
        let (to, requests) = channel::<(u64, K)>();
        let (answers, from) = channel::<Told<K, T>>();
        let current = Arc::new(AtomicU64::new(0));
        let order: Arc<Mutex<Vec<K>>> = Arc::new(Mutex::new(Vec::new()));
        let skipped = Arc::new(AtomicU64::new(0));
        let (now, prefer, skips) = (
            Arc::clone(&current),
            Arc::clone(&order),
            Arc::clone(&skipped),
        );
        let thread = std::thread::Builder::new()
            .name("play build ahead".into())
            .spawn(move || {
                let mut serve = |build: &mut Builder<'_, K, T>| {
                    let mut queue: std::collections::VecDeque<(u64, K)> = Default::default();
                    loop {
                        if queue.is_empty() {
                            match requests.recv() {
                                Ok(r) => queue.push_back(r),
                                Err(_) => return,
                            }
                        }
                        while let Ok(r) = requests.try_recv() {
                            queue.push_back(r);
                        }
                        // The requests of the newest round are built in the
                        // caller's order of preference, else in the order
                        // asked; those of an older round (or of one the
                        // caller has ended since) are answered as skipped,
                        // for the caller to build.
                        let newest = queue
                            .iter()
                            .map(|r| r.0)
                            .max()
                            .unwrap_or(0)
                            .max(now.load(Ordering::Acquire));
                        while let Some(i) = queue.iter().position(|r| r.0 < newest) {
                            if let Some((round, k)) = queue.remove(i) {
                                skips.fetch_add(1, Ordering::Relaxed);
                                let skipped = Told::Done((round, k, Err(SKIPPED.into()), 0.0));
                                if answers.send(skipped).is_err() {
                                    return;
                                }
                            }
                        }
                        let at = {
                            let order = prefer.lock().map(|o| o.clone()).unwrap_or_default();
                            next_in(&queue, &order)
                        };
                        let Some((round, k)) = at.and_then(|i| queue.remove(i)) else {
                            continue;
                        };
                        if answers.send(Told::Begun(round, k.clone())).is_err() {
                            return;
                        }
                        let began = std::time::Instant::now();
                        let r = build(&k);
                        let took = began.elapsed().as_secs_f64();
                        if answers.send(Told::Done((round, k, r, took))).is_err() {
                            return;
                        }
                    }
                };
                body(&mut serve);
            })
            .map_err(|e| format!("PlayBuildAhead: {e}"))?;
        Ok(Self {
            to: Some(to),
            from,
            begun: None,
            round: 0,
            asked: Vec::new(),
            done: Vec::new(),
            thread: Some(thread),
            counts: [0; 3],
            last_seconds: None,
            asked_at: Vec::new(),
            last_asked: None,
            current,
            order,
            skipped,
        })
    }

    /// Sets the order in which this round's requests still queued are
    /// built (the nearest square first, as the caller sees it now): a
    /// request not in `order` comes after those in it, in the order asked.
    /// The worlds are the same; only which is ready first differs.
    pub fn prefer(&mut self, order: &[K]) {
        if let Ok(mut o) = self.order.lock() {
            if o.as_slice() != order {
                o.clear();
                o.extend(order.iter().cloned());
            }
        }
    }

    /// Keeps what the thread told of this round.
    fn keep(&mut self, told: Told<K, T>) {
        match told {
            Told::Begun(round, k) => {
                if round == self.round {
                    self.begun = Some(k);
                }
            }
            Told::Done((round, k, r, took)) => {
                if round != self.round {
                    return;
                }
                if self.begun.as_ref() == Some(&k) {
                    self.begun = None;
                }
                if let Some(i) = self.asked.iter().position(|a| *a == k) {
                    self.asked.remove(i);
                }
                self.done.push((k, r, took));
            }
        }
    }

    fn poll(&mut self) {
        while let Ok(d) = self.from.try_recv() {
            self.keep(d);
        }
    }

    /// Asks for `k` unless it was asked already in this round.
    pub fn ask(&mut self, k: K) {
        self.poll();
        if self.asked.contains(&k) || self.done.iter().any(|d| d.0 == k) {
            return;
        }
        if let Some(to) = &self.to {
            if to.send((self.round, k.clone())).is_ok() {
                self.asked_at.push((k.clone(), std::time::Instant::now()));
                self.asked.push(k);
                self.counts[0] += 1;
            }
        }
    }

    /// Whether `k` was asked in this round (its answer waited for, being
    /// built or arrived): a hand-over of something never asked is left to
    /// the caller without ending the round.
    pub fn asked(&mut self, k: &K) -> bool {
        self.poll();
        self.asked.contains(k) || self.done.iter().any(|d| d.0 == *k)
    }

    /// Whether nothing of this round is asked and unanswered (W2c: an ask
    /// made only when it can delay no other build).
    pub fn idle(&mut self) -> bool {
        self.poll();
        self.asked.is_empty()
    }

    /// Whether the answer for `k` has arrived.
    pub fn ready(&mut self, k: &K) -> bool {
        self.poll();
        self.done.iter().any(|d| d.0 == *k)
    }

    /// The hand-over: the build of `k` if it was asked in this round and
    /// has ended (the answer taken) or begun (the answer waited for); `None`
    /// when it was not asked, was replaced by a newer request or still waits
    /// behind another build (the caller builds it in place). Ends the round:
    /// every other request and answer of it is dropped.
    pub fn take(&mut self, k: &K) -> Option<Result<T, String>> {
        // The round ends with this hand-over whatever it gives: told to the
        // thread first, so that the build it begins next (while this one is
        // waited for) is not one of this round's.
        self.current.store(self.round + 1, Ordering::Release);
        self.poll();
        self.last_seconds = None;
        self.last_asked = self
            .asked_at
            .iter()
            .find(|a| a.0 == *k)
            .map(|a| a.1.elapsed().as_secs_f64());
        let got = if let Some(i) = self.done.iter().position(|d| d.0 == *k) {
            self.counts[1] += 1;
            let (_, r, took) = self.done.swap_remove(i);
            self.last_seconds = Some(took);
            Some(r)
        } else if self.begun.as_ref() == Some(k) {
            let mut got = None;
            while let Ok(told) = self.from.recv() {
                match told {
                    Told::Done((round, d, r, took)) if round == self.round && d == *k => {
                        got = Some(r);
                        self.last_seconds = Some(took);
                        break;
                    }
                    other => self.keep(other),
                }
            }
            if got.is_some() {
                self.counts[2] += 1;
            }
            got
        } else {
            None
        };
        let got = got.filter(|r| !matches!(r, Err(e) if e == SKIPPED));
        self.end_round();
        got
    }

    /// The build of `k` on the thread, waited for: [`Ahead::take`]'s answer
    /// when it gives one, else `k` asked as the newest request (so the
    /// thread builds it next) and its answer waited for. Ends the round.
    /// `None` only when the thread is gone. The world is the one a build
    /// in place gives; only where it is built differs.
    pub fn build_waiting(&mut self, k: &K) -> Option<Result<T, String>> {
        if let Some(got) = self.take(k) {
            return Some(got);
        }
        // `take` ended the round: the request goes in the new one, alone.
        let to = self.to.as_ref()?;
        to.send((self.round, k.clone())).ok()?;
        self.counts[0] += 1;
        let mut got = None;
        while let Ok(told) = self.from.recv() {
            match told {
                Told::Done((round, d, r, took)) if round == self.round && d == *k => {
                    got = Some(r);
                    self.last_seconds = Some(took);
                    break;
                }
                _ => {}
            }
        }
        if got.is_some() {
            self.counts[2] += 1;
        }
        self.end_round();
        got
    }

    /// Ends the round: every request and answer of it is dropped.
    fn end_round(&mut self) {
        self.round += 1;
        self.current.store(self.round, Ordering::Release);
        if let Ok(mut o) = self.order.lock() {
            o.clear();
        }
        self.asked.clear();
        self.asked_at.clear();
        self.done.clear();
        self.begun = None;
    }
}

/// Dropped, the thread is let go without waiting for the build under way
/// (since W2g: the window's saving joined it and waited for a square's
/// build of up to 20 s on the two-core machine). It ends after that build,
/// its answer unread; what it holds (the shared records and files) it holds
/// until then.
impl<K, T> Drop for Ahead<K, T> {
    fn drop(&mut self) {
        self.to = None;
        drop(self.thread.take());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fo4_walk::World;
    use std::sync::{Arc, Mutex};

    /// A synthetic world for a square: one floor triangle at the square's
    /// height, as a build would give it.
    fn square_world(k: &[i32; 2]) -> Result<World, String> {
        let b = fo4_core::Budget::new(1 << 20);
        let mut w = World::new();
        let (x, y) = (f64::from(k[0]) * 100.0, f64::from(k[1]) * 100.0);
        w.add_triangles(
            &[[
                [x, y, 1.0],
                [x + 100.0, y, 1.0],
                [x + 100.0, y + 100.0, 1.0],
            ]],
            "floor",
            &b,
        )
        .map_err(|e| e.to_string())?;
        Ok(w)
    }

    /// W2c: a hand-over says how long its build took on the thread and how
    /// long before it was asked; a build in place (never asked) says none.
    #[test]
    fn a_hand_over_says_its_builds_seconds() {
        let mut a: Ahead<[i32; 2], World> = Ahead::spawn(|| {
            |k: &[i32; 2]| {
                std::thread::sleep(std::time::Duration::from_millis(30));
                square_world(k)
            }
        })
        .unwrap();
        assert!(a.idle());
        a.ask([1, 0]);
        assert!(!a.idle() || a.ready(&[1, 0]));
        while !a.ready(&[1, 0]) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // Answered: nothing asked is left unanswered.
        assert!(a.idle());
        assert!(a.take(&[1, 0]).is_some_and(|r| r.is_ok()));
        let (asked, build) = (a.last_asked.unwrap(), a.last_seconds.unwrap());
        assert!(build >= 0.03 && asked >= build, "{asked} {build}");
        assert!(a.take(&[2, 0]).is_none());
        assert_eq!((a.last_asked, a.last_seconds), (None, None));
        assert!(a.build_waiting(&[2, 0]).is_some_and(|r| r.is_ok()));
        assert!(a.last_seconds.is_some_and(|x| x >= 0.03));
    }

    /// The handover: a world asked ahead comes back whole, built on the
    /// other thread; one being built is waited for; one never asked, or
    /// queued behind another build, is left to the caller; a hand-over drops
    /// the round's other requests.
    #[test]
    fn a_world_built_ahead_is_handed_over_whole() {
        let gate = Arc::new(Mutex::new(()));
        let (started_tx, started) = std::sync::mpsc::channel::<[i32; 2]>();
        let g = Arc::clone(&gate);
        let held = gate.lock().unwrap();
        let mut a: Ahead<[i32; 2], World> = Ahead::spawn(move || {
            move |k: &[i32; 2]| {
                let _ = started_tx.send(*k);
                // Each build waits for the test to open the gate.
                drop(g.lock().unwrap());
                square_world(k)
            }
        })
        .unwrap();
        a.ask([1, 0]);
        a.ask([1, 0]);
        assert_eq!(a.counts[0], 1);
        assert_eq!(started.recv().unwrap(), [1, 0]);
        a.ask([0, 1]);
        assert!(!a.ready(&[1, 0]));
        drop(held);
        // Being built: waited for, and the same world a build in place
        // gives.
        let w = a.take(&[1, 0]).unwrap().unwrap();
        let fresh = square_world(&[1, 0]).unwrap();
        assert_eq!(w.bounds, fresh.bounds);
        assert_eq!(w.entries.len(), fresh.entries.len());
        // The other request of that round was dropped with it.
        assert!(a.take(&[0, 1]).is_none());
        // Not asked: the caller builds it.
        assert!(a.take(&[5, 5]).is_none());
        // The dropped [0, 1] may still be queued or being built on the
        // thread: a build waited for behind it (built or skipped) leaves the
        // thread idle before the gate is taken again, else that build would
        // wait on the gate while the test waits for [1, 1] behind it (the
        // Windows runner's hang).
        let _ = a.build_waiting(&[9, 9]).unwrap();
        // Queued behind another build: `take` leaves it to the caller.
        let held = gate.lock().unwrap();
        a.ask([1, 1]);
        while started.try_recv().ok() != Some([1, 1]) {
            std::thread::yield_now();
        }
        a.ask([3, 3]);
        a.ask([4, 4]);
        assert!(a.take(&[3, 3]).is_none());
        drop(held);
        // Asked and finished before it is needed: taken ready.
        a.ask([2, 0]);
        while !a.ready(&[2, 0]) {
            std::thread::yield_now();
        }
        let w2 = a.take(&[2, 0]).unwrap().unwrap();
        assert_eq!(w2.bounds, square_world(&[2, 0]).unwrap().bounds);
        // Taken once only.
        assert!(a.take(&[2, 0]).is_none());
    }

    /// A square not asked, or queued behind another build, is built next on
    /// the thread and waited for, not left to the caller: the same world,
    /// counted as asked and waited for.
    #[test]
    fn a_square_not_asked_is_built_on_the_thread_and_waited_for() {
        let gate = Arc::new(Mutex::new(()));
        let g = Arc::clone(&gate);
        let built = Arc::new(Mutex::new(Vec::new()));
        let b = Arc::clone(&built);
        let mut a: Ahead<[i32; 2], World> =
            Ahead::spawn_serving(move |serve: &mut Serve<'_, [i32; 2], World>| {
                // What the builder keeps from one build to the next lives
                // on the thread.
                let mut count = 0u32;
                serve(&mut |k: &[i32; 2]| {
                    drop(g.lock().unwrap());
                    count += 1;
                    b.lock().unwrap().push((*k, count));
                    square_world(k)
                });
            })
            .unwrap();
        // Never asked.
        let w = a.build_waiting(&[7, 7]).unwrap().unwrap();
        assert_eq!(w.bounds, square_world(&[7, 7]).unwrap().bounds);
        assert_eq!(a.counts, [1, 0, 1]);
        // Queued behind another build and replaced by a newer request.
        let held = gate.lock().unwrap();
        a.ask([1, 1]);
        a.ask([2, 2]);
        a.ask([3, 3]);
        drop(held);
        let w = a.build_waiting(&[2, 2]).unwrap().unwrap();
        assert_eq!(w.bounds, square_world(&[2, 2]).unwrap().bounds);
        // The thread kept its state between builds.
        let order = built.lock().unwrap().clone();
        assert_eq!(order.first(), Some(&([7, 7], 1)));
        // The thread may already have gone on to a square still queued, so
        // the waited one is looked for, not taken to be the last.
        assert!(order.iter().skip(1).any(|x| x.0 == [2, 2]));
        assert!(order.windows(2).all(|w| w[1].1 == w[0].1 + 1));
    }

    /// W2: whether a request was asked in this round (the crossing at a
    /// ride's end takes the world beyond the door only then); asking about
    /// one never asked leaves the round's other requests in place.
    #[test]
    fn whether_a_request_was_asked_leaves_the_round_as_it_is() {
        let mut a: Ahead<[i32; 2], World> =
            Ahead::spawn(move || move |k: &[i32; 2]| square_world(k)).unwrap();
        assert!(!a.asked(&[9, 9]));
        a.ask([1, 0]);
        assert!(a.asked(&[1, 0]));
        assert!(!a.asked(&[9, 9]));
        while !a.ready(&[1, 0]) {
            std::thread::yield_now();
        }
        // Arrived: still asked, and the round goes on.
        assert!(a.asked(&[1, 0]));
        assert_eq!(a.counts, [1, 0, 0]);
        let w = a.take(&[1, 0]).unwrap().unwrap();
        assert_eq!(w.bounds, square_world(&[1, 0]).unwrap().bounds);
        // Taken: the round ended with it.
        assert!(!a.asked(&[1, 0]));
    }

    /// Every square asked in the newest round is built, in the order asked;
    /// those of a round a hand-over ended are skipped.
    #[test]
    fn every_square_of_the_round_is_built_in_the_order_asked() {
        let gate = Arc::new(Mutex::new(()));
        let g = Arc::clone(&gate);
        let order = Arc::new(Mutex::new(Vec::new()));
        let o = Arc::clone(&order);
        let mut a: Ahead<[i32; 2], World> = Ahead::spawn(move || {
            move |k: &[i32; 2]| {
                drop(g.lock().unwrap());
                o.lock().unwrap().push(*k);
                square_world(k)
            }
        })
        .unwrap();
        let held = gate.lock().unwrap();
        a.ask([1, 0]);
        a.ask([0, 1]);
        a.ask([1, 1]);
        drop(held);
        for k in [[1, 0], [0, 1], [1, 1]] {
            while !a.ready(&k) {
                std::thread::yield_now();
            }
        }
        assert_eq!(*order.lock().unwrap(), vec![[1, 0], [0, 1], [1, 1]]);
        assert!(a.take(&[0, 1]).unwrap().is_ok());
        // The round ended: the others went with it.
        assert!(a.take(&[1, 1]).is_none());
    }

    /// W2g: a request of a round a hand-over ended, still queued when the
    /// thread is free, is skipped and never built, even when no newer
    /// request is queued yet; the next square needed is built at once.
    #[test]
    fn a_request_of_an_ended_round_is_not_built() {
        let gate = Arc::new(Mutex::new(()));
        let g = Arc::clone(&gate);
        let order = Arc::new(Mutex::new(Vec::new()));
        let o = Arc::clone(&order);
        let (started_tx, started) = std::sync::mpsc::channel::<[i32; 2]>();
        let mut a: Ahead<[i32; 2], World> = Ahead::spawn(move || {
            move |k: &[i32; 2]| {
                let _ = started_tx.send(*k);
                drop(g.lock().unwrap());
                o.lock().unwrap().push(*k);
                square_world(k)
            }
        })
        .unwrap();
        let held = gate.lock().unwrap();
        a.ask([1, 0]);
        a.ask([2, 0]);
        a.ask([3, 0]);
        assert_eq!(started.recv().unwrap(), [1, 0]);
        // The hand-over of the build under way ends the round while the
        // other two are still queued.
        drop(held);
        assert!(a.take(&[1, 0]).unwrap().is_ok());
        let w = a.build_waiting(&[9, 9]).unwrap().unwrap();
        assert_eq!(w.bounds, square_world(&[9, 9]).unwrap().bounds);
        assert_eq!(*order.lock().unwrap(), vec![[1, 0], [9, 9]]);
        assert_eq!(a.skipped.load(Ordering::Relaxed), 2);
    }

    /// W2g: the requests still queued are built in the caller's order of
    /// preference, those it does not name after them in the order asked.
    #[test]
    fn the_queued_requests_are_built_in_the_order_preferred() {
        let gate = Arc::new(Mutex::new(()));
        let g = Arc::clone(&gate);
        let order = Arc::new(Mutex::new(Vec::new()));
        let o = Arc::clone(&order);
        let (started_tx, started) = std::sync::mpsc::channel::<[i32; 2]>();
        let mut a: Ahead<[i32; 2], World> = Ahead::spawn(move || {
            move |k: &[i32; 2]| {
                let _ = started_tx.send(*k);
                drop(g.lock().unwrap());
                o.lock().unwrap().push(*k);
                square_world(k)
            }
        })
        .unwrap();
        let held = gate.lock().unwrap();
        a.ask([1, 0]);
        assert_eq!(started.recv().unwrap(), [1, 0]);
        a.ask([2, 0]);
        a.ask([3, 0]);
        a.ask([4, 0]);
        a.prefer(&[[4, 0], [5, 5], [3, 0]]);
        drop(held);
        for k in [[1, 0], [2, 0], [3, 0], [4, 0]] {
            while !a.ready(&k) {
                std::thread::yield_now();
            }
        }
        assert_eq!(*order.lock().unwrap(), vec![[1, 0], [4, 0], [3, 0], [2, 0]]);
        assert_eq!(
            next_in(&std::collections::VecDeque::<(u64, u8)>::new(), &[1]),
            None
        );
    }

    /// Near two edges, both squares beyond them are asked, the nearer first,
    /// and the square beyond the corner after them.
    #[test]
    fn near_a_corner_both_edges_and_the_corner_are_asked() {
        use crate::walker::{ahead_squares, AHEAD_LEAD};
        let side = crate::world::CELL_SIZE;
        let feet = [side - 100.0, 300.0, 0.0];
        assert_eq!(ahead_squares(feet, [0, 0]), vec![[1, 0], [0, -1], [1, -1]]);
        let feet = [side - 500.0, side - 50.0, 0.0];
        assert_eq!(ahead_squares(feet, [0, 0]), vec![[0, 1], [1, 0], [1, 1]]);
        let one = [side - 10.0, side / 2.0, 0.0];
        assert_eq!(ahead_squares(one, [0, 0]), vec![[1, 0]]);
        assert!(ahead_squares([side / 2.0, AHEAD_LEAD + 1.0, 0.0], [0, 0]).is_empty());
    }

    /// The square built ahead is the one beyond the nearest edge, once the
    /// feet come within the lead of it; none in a square's middle.
    #[test]
    fn the_square_ahead_is_beyond_the_nearest_edge() {
        use crate::walker::{ahead_square, AHEAD_LEAD};
        let side = crate::world::CELL_SIZE;
        assert_eq!(ahead_square([side / 2.0, side / 2.0, 0.0], [0, 0]), None);
        assert_eq!(
            ahead_square([side - 10.0, side / 2.0, 0.0], [0, 0]),
            Some([1, 0])
        );
        assert_eq!(ahead_square([10.0, side / 2.0, 0.0], [0, 0]), Some([-1, 0]));
        assert_eq!(
            ahead_square([side / 2.0, 1.0 - AHEAD_LEAD, 0.0], [0, -1]),
            Some([0, 0])
        );
        assert_eq!(
            ahead_square([side / 2.0, AHEAD_LEAD + 1.0, 0.0], [0, 0]),
            None
        );
    }
}
