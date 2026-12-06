//! The way round a hold walked a few ticks at a time (since W2d).
//!
//! [`Walker::go_round_held`] asks up to about 170 walks of a copy of the
//! walker (straight probe walks and walks of its keys) before it answers.
//! At a platform's edge on the prewar street the Windows session's
//! window asked it every slice of the run for a hold it found no way
//! round: 7 to 14 s a slice on the two-core machine, 1.6 to 2.5 s on the
//! Mac, the play clock standing meanwhile. [`GoRoundSearch`] asks the same
//! walks in the same order, each walked on a few ticks at a time
//! ([`Walker::go_round_on`]); the walks answered are kept, and each pass
//! runs the search again from its start with those answers, so its answer
//! is the one [`Walker::go_round_held`] gives for the same question in the
//! same walking world.

use super::{ground2, GoRound, Held, Walker, CHECK_SLIDE_RADII, KEYS_FALL, KEYS_FALL_SETTLE};
use fo4_walk::controller::WalkSteps;
use fo4_walk::Character;

/// A walk not ended when its pass ran out of time: the search waits for
/// the next pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pending;

/// What a walk of the keys gives: the units each leg gained along its
/// direction, the feet at the end, the leg whose walk fell
/// ([`Walker::keys_walk_from_falls`]).
pub type KeysOut = (Vec<f64>, [f64; 3], Option<usize>);

/// The walks the way round asks ([`Walker::go_round_falls_in`]): the
/// character the copies start from, a straight walk through points
/// ([`Walker::walks_path_falls`]) and a walk of the keys
/// ([`Walker::keys_walk_from_limit`]).
pub(super) trait Probes {
    fn character<'a>(&'a self, w: &'a Walker) -> Option<&'a Character>;
    fn path(
        &mut self,
        w: &Walker,
        from: [f64; 3],
        points: &[[f64; 3]],
        fall: f64,
    ) -> Result<Option<bool>, Pending>;
    fn keys(
        &mut self,
        w: &Walker,
        feet: [f64; 3],
        legs: &[(f64, f64, f64)],
        fall: f64,
    ) -> Result<Option<KeysOut>, Pending>;
}

/// Each walk walked whole when asked, from the walker as it stands (the
/// way round as before W2d).
pub(super) struct AtOnce;

impl Probes for AtOnce {
    fn character<'a>(&'a self, w: &'a Walker) -> Option<&'a Character> {
        w.character.as_ref()
    }

    fn path(
        &mut self,
        w: &Walker,
        from: [f64; 3],
        points: &[[f64; 3]],
        fall: f64,
    ) -> Result<Option<bool>, Pending> {
        Ok(w.walks_path_falls(from, points, fall))
    }

    fn keys(
        &mut self,
        w: &Walker,
        feet: [f64; 3],
        legs: &[(f64, f64, f64)],
        fall: f64,
    ) -> Result<Option<KeysOut>, Pending> {
        Ok(w.keys_walk_from_limit(feet, legs, fall))
    }
}

/// [`Walker::walks_path_falls`] walked a number of ticks at a time: a copy
/// set down at the start walks to each point in turn.
#[derive(Debug, Clone)]
pub struct PathWalk {
    /// The copy between legs (taken while a leg is walked).
    c: Option<Character>,
    points: Vec<[f64; 3]>,
    next: usize,
    open: Option<WalkSteps>,
    slide: f64,
    fall: f64,
    answer: Option<bool>,
}

impl PathWalk {
    /// The walk of a copy of `base` set down at `from` at rest on the
    /// ground through `points`, nothing walked yet.
    fn begin(base: &Character, from: [f64; 3], points: &[[f64; 3]], fall: f64) -> Self {
        let mut c = base.clone();
        c.feet = from;
        c.velocity = [0.0; 3];
        c.grounded = true;
        let slide = CHECK_SLIDE_RADII * c.params.radius;
        PathWalk {
            c: Some(c),
            points: points.to_vec(),
            next: 0,
            open: None,
            slide,
            fall,
            answer: None,
        }
    }

    /// Walks on by at most `most` ticks of each leg begun in this call:
    /// whether every leg reached its point once the walk has ended, `None`
    /// while it goes on.
    fn on(&mut self, w: &Walker, most: u64) -> Option<bool> {
        let world = &w.way_space();
        loop {
            if self.answer.is_some() {
                return self.answer;
            }
            if self.open.is_none() {
                let Some(p) = self.points.get(self.next).copied() else {
                    self.answer = Some(true);
                    continue;
                };
                if !w.loaded_at(p) {
                    self.answer = Some(false);
                    continue;
                }
                let c = self.c.take()?;
                self.open = Some(c.walk_toward_steps(p, self.slide, self.fall));
            }
            let steps = self.open.as_mut()?;
            let out = steps.on(world, most)?;
            let c = self.open.take()?.into_character();
            if out.reached {
                self.c = Some(c);
                self.next += 1;
            } else {
                self.answer = Some(false);
            }
        }
    }
}

/// The leg of a [`KeysWalk`] being walked: its ticks, those walked, where
/// it began, its direction on the ground and what it gained.
type Leg = (usize, usize, [f64; 3], [f64; 2], f64);

/// [`Walker::keys_walk_from_limit`] walked a number of ticks at a time:
/// the legs of the keys, then (with a fall limit) the last leg's feet in
/// the air let come down.
#[derive(Debug, Clone)]
pub struct KeysWalk {
    c: Character,
    legs: Vec<(f64, f64, f64)>,
    fall: f64,
    run: bool,
    speed: f64,
    tick: f64,
    gained: Vec<f64>,
    fell: Option<usize>,
    aloft: Option<(f64, f64)>,
    /// The leg walked ([`Leg`]).
    leg: Option<Leg>,
    /// The ticks of letting the feet come down, once the legs ended.
    settle: Option<usize>,
    done: bool,
}

impl KeysWalk {
    /// The keys `legs` walked by a copy of `base` from `feet` (the copy as
    /// it stands when they are its feet, else set down there at rest), with
    /// the run key `run` and the walker's tick and speeds `tick`, `speed`.
    fn begin(
        base: &Character,
        feet: [f64; 3],
        legs: &[(f64, f64, f64)],
        fall: f64,
        (run, speed, tick): (bool, f64, f64),
    ) -> Self {
        let mut c = base.clone();
        if ground2(base.feet, feet) > 1.0 || (base.feet[2] - feet[2]).abs() > 1.0 {
            c.feet = feet;
            c.velocity = [0.0; 3];
            c.grounded = true;
        }
        c.settings.tick = tick;
        KeysWalk {
            c,
            legs: legs.to_vec(),
            fall,
            run,
            speed,
            tick,
            gained: Vec::with_capacity(legs.len()),
            fell: None,
            aloft: None,
            leg: None,
            settle: None,
            done: false,
        }
    }

    /// Walks on by at most `most` ticks: the walk's answer once it has
    /// ended, `None` while it goes on.
    fn on(&mut self, w: &Walker, most: u64) -> Option<KeysOut> {
        let world = &w.way_space();
        let r = self.c.params.radius;
        let mut left = most;
        while !self.done {
            let i = self.gained.len();
            if let Some(&(heading, key, units)) = self.legs.get(i) {
                if self.fell.is_some() {
                    self.gained.push(0.0);
                    continue;
                }
                if self.leg.is_none() {
                    let (sn, cs) = heading.to_radians().sin_cos();
                    let dir = [cs * key.signum(), sn * key.signum()];
                    let ticks = if self.speed > 0.0 && self.tick > 0.0 {
                        (1.25 * units / (self.speed * self.tick))
                            .ceil()
                            .clamp(1.0, 4000.0) as usize
                    } else {
                        0
                    };
                    // A leg begun in the air: its fall counts from its start.
                    if let Some(a) = self.aloft.as_mut() {
                        a.0 = 0.0;
                    }
                    self.leg = Some((ticks, 0, self.c.feet, dir, 0.0));
                }
                let (ticks, mut k, from, dir, mut got) = self.leg?;
                let mut ended = false;
                while k < ticks {
                    if left == 0 {
                        self.leg = Some((ticks, k, from, dir, got));
                        return None;
                    }
                    left -= 1;
                    k += 1;
                    let (before, z0) = (got, self.c.feet[2]);
                    let s = self.c.tick(
                        world,
                        fo4_walk::Input {
                            forward: key.signum(),
                            right: 0.0,
                            heading: heading.to_radians(),
                            run: self.run,
                        },
                    );
                    got = (self.c.feet[0] - from[0]) * dir[0] + (self.c.feet[1] - from[1]) * dir[1];
                    if s.grounded {
                        self.aloft = None;
                    } else if self.aloft.is_none() {
                        self.aloft = Some((before, z0));
                    }
                    if let Some((g, z)) = self.aloft {
                        if z - self.c.feet[2] > self.fall {
                            got = (g - r).max(0.0);
                            self.fell = Some(i);
                            ended = true;
                        }
                    }
                    if ended || got >= units {
                        break;
                    }
                }
                self.leg = None;
                self.gained.push(got);
                continue;
            }
            // The legs walked: a last leg's feet in the air let come down.
            let settling = self.fell.is_none() && self.fall.is_finite() && self.aloft.is_some();
            if settling {
                let (g, z) = self.aloft?;
                let mut n = self.settle.unwrap_or(0);
                while n < KEYS_FALL_SETTLE {
                    if left == 0 {
                        self.settle = Some(n);
                        return None;
                    }
                    left -= 1;
                    n += 1;
                    let s = self.c.tick(
                        world,
                        fo4_walk::Input {
                            forward: 0.0,
                            right: 0.0,
                            heading: 0.0,
                            run: false,
                        },
                    );
                    if z - self.c.feet[2] > self.fall {
                        let last = self.legs.len().saturating_sub(1);
                        if let Some(x) = self.gained.last_mut() {
                            *x = (g - r).max(0.0);
                        }
                        self.fell = Some(last);
                        break;
                    }
                    if s.grounded {
                        break;
                    }
                }
            }
            self.done = true;
        }
        Some((self.gained.clone(), self.c.feet, self.fell))
    }
}

/// A walk of the search begun and not ended.
#[derive(Debug, Clone)]
enum Open {
    Path(Box<PathWalk>),
    Keys(Box<KeysWalk>),
}

/// A walk of the search answered.
#[derive(Debug, Clone)]
enum Answer {
    Path(Option<bool>),
    Keys(Option<KeysOut>),
}

/// The question a way round answers ([`Walker::go_round_held`]'s
/// arguments): the hold, the feet, the facing on the ground, the side
/// preferred, the way (its points) and whether a back-off is left out.
#[derive(Debug, Clone, PartialEq)]
pub struct GoRoundAsk {
    pub held: Option<Held>,
    pub feet: [f64; 3],
    pub forward: [f64; 2],
    pub prefer: Option<bool>,
    pub way: Option<Vec<[f64; 3]>>,
    pub no_back: bool,
}

/// [`Walker::go_round_held`] asked across slices ([`Walker::go_round_begin`],
/// [`Walker::go_round_on`]): the question, the walking world it was asked
/// in ([`Walker::walks_token`]), the walker's character and run key when it
/// began (the copies start from them), the walks answered and the one
/// walked on, and the answer once found.
#[derive(Debug, Clone)]
pub struct GoRoundSearch {
    pub ask: GoRoundAsk,
    pub token: u64,
    base: Character,
    keys: (bool, f64, f64),
    gap: Option<Option<GoRound>>,
    answers: Vec<Answer>,
    open: Option<Open>,
    answer: Option<Option<GoRound>>,
    /// The passes run (each a slice that walked on).
    pub passes: usize,
}

impl GoRoundSearch {
    /// The answer once the search has ended (`Some(None)`: no way round).
    pub fn answer(&self) -> Option<Option<GoRound>> {
        self.answer
    }

    /// The walks answered so far.
    pub fn walks(&self) -> usize {
        self.answers.len()
    }
}

/// The search's walks in one pass: those answered in earlier passes are
/// given again in order, the next is walked on `most` ticks at a time
/// until it ends or `out_of_time` says the pass is over.
struct Stepped<'a> {
    base: &'a Character,
    keys: (bool, f64, f64),
    answers: &'a mut Vec<Answer>,
    open: &'a mut Option<Open>,
    at: usize,
    most: u64,
    out_of_time: &'a mut dyn FnMut() -> bool,
}

impl Probes for Stepped<'_> {
    fn character<'a>(&'a self, _: &'a Walker) -> Option<&'a Character> {
        Some(self.base)
    }

    fn path(
        &mut self,
        w: &Walker,
        from: [f64; 3],
        points: &[[f64; 3]],
        fall: f64,
    ) -> Result<Option<bool>, Pending> {
        if let Some(a) = self.answers.get(self.at) {
            self.at += 1;
            return match a {
                Answer::Path(x) => Ok(*x),
                // The same walks come in the same order.
                Answer::Keys(_) => unreachable!("the way round's walks came in another order"),
            };
        }
        let mut walk = match self.open.take() {
            Some(Open::Path(p)) => p,
            _ => Box::new(PathWalk::begin(self.base, from, points, fall)),
        };
        loop {
            if let Some(x) = walk.on(w, self.most) {
                self.answers.push(Answer::Path(Some(x)));
                self.at += 1;
                return Ok(Some(x));
            }
            if (self.out_of_time)() {
                *self.open = Some(Open::Path(walk));
                return Err(Pending);
            }
        }
    }

    fn keys(
        &mut self,
        w: &Walker,
        feet: [f64; 3],
        legs: &[(f64, f64, f64)],
        fall: f64,
    ) -> Result<Option<KeysOut>, Pending> {
        if let Some(a) = self.answers.get(self.at) {
            self.at += 1;
            return match a {
                Answer::Keys(x) => Ok(x.clone()),
                Answer::Path(_) => unreachable!("the way round's walks came in another order"),
            };
        }
        let mut walk = match self.open.take() {
            Some(Open::Keys(k)) => k,
            _ => Box::new(KeysWalk::begin(self.base, feet, legs, fall, self.keys)),
        };
        loop {
            if let Some(x) = walk.on(w, self.most) {
                self.answers.push(Answer::Keys(Some(x.clone())));
                self.at += 1;
                return Ok(Some(x));
            }
            if (self.out_of_time)() {
                *self.open = Some(Open::Keys(walk));
                return Err(Pending);
            }
        }
    }
}

impl Walker {
    /// [`Walker::go_round_held`]'s search begun, to be walked on a number
    /// of ticks at a time ([`Walker::go_round_on`]): the copies start from
    /// the walker's character and run key as they are now. `None` before
    /// the walker stands.
    pub fn go_round_begin(&self, ask: GoRoundAsk) -> Option<GoRoundSearch> {
        let base = self.character.clone()?;
        let speed = if self.controls.run {
            self.opts.params.run_speed
        } else {
            self.opts.params.walk_speed
        };
        Some(GoRoundSearch {
            ask,
            token: self.walks_token(),
            base,
            keys: (self.controls.run, speed, self.opts.settings.tick),
            gap: None,
            answers: Vec::new(),
            open: None,
            answer: None,
            passes: 0,
        })
    }

    /// Walks a begun [`GoRoundSearch`] on: each walk `most` ticks at a time
    /// until the search ends or `out_of_time` says so (asked between those
    /// ticks; at least `most` ticks are walked). The answer once the search
    /// has ended, the same as [`Walker::go_round_held`]'s for the same
    /// question, character, run key and walking world; `None` while it
    /// goes on.
    pub fn go_round_on(
        &self,
        s: &mut GoRoundSearch,
        most: u64,
        out_of_time: &mut dyn FnMut() -> bool,
    ) -> Option<Option<GoRound>> {
        if s.answer.is_some() {
            return s.answer;
        }
        s.passes += 1;
        let a = s.ask.clone();
        let way = a.way.as_deref();
        // An open gate's gap: a few short walks, at once.
        let gap = *s.gap.get_or_insert_with(|| {
            if self.opts.door_gap {
                self.gap_aside_of(a.held, a.feet, a.forward, way)
            } else {
                None
            }
        });
        if gap.is_some() {
            s.answer = Some(gap);
            return s.answer;
        }
        let mut probes = Stepped {
            base: &s.base,
            keys: s.keys,
            answers: &mut s.answers,
            open: &mut s.open,
            at: 0,
            most: most.max(1),
            out_of_time,
        };
        let mut pass = || -> Result<Option<GoRound>, Pending> {
            if let Some(g) = self.go_round_falls_in(
                &mut probes,
                a.held,
                a.feet,
                a.forward,
                a.prefer,
                way,
                a.no_back,
                KEYS_FALL,
            )? {
                return Ok(Some(g));
            }
            self.go_round_falls_in(
                &mut probes,
                a.held,
                a.feet,
                a.forward,
                a.prefer,
                way,
                a.no_back,
                f64::INFINITY,
            )
        };
        match pass() {
            Ok(g) => {
                s.answer = Some(g);
                s.answer
            }
            Err(Pending) => None,
        }
    }
}
