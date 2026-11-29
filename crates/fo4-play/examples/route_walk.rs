#![forbid(unsafe_code)]
//! Measurement only (for notes; outputs never versioned): `play_run` with a
//! scripted input up to a second, then an autopilot that follows only what
//! the objective aid's next-turn line would say: the way over the stored
//! meshes to a given point (`fo4_play::route`), checked against the walking
//! world (`Walker::check_way`), searched round the places the check refuses
//! (`route::Ask::avoid`) and over dry ground (`route::WATER_WEIGHT`), the
//! walker steered `toward` the next turn each time it changes.
//!
//! ```text
//! route_walk MANIFEST INPUT OUT_DIR AFTER X Y Z UNTIL [play options] -- [new-game switches...]
//! ```
//!
//! The input's commands after AFTER are dropped; the input ends at UNTIL.
//! Writes `route-walk.txt` (each search: second, feet, way, check, turn;
//! the arrival or the distance left at the end), `play.txt` and
//! `play-track.txt` in OUT_DIR, and the run's outputs there.
use fo4_core::{Budget, Manifest};
use fo4_play::input::{Command, Event, Script};
use fo4_play::options::Play;
use fo4_play::{route, walker, walker::Walker, Driver, Next, View};
use std::cell::RefCell;
use std::fmt::Write as _;
use std::path::Path;
use std::rc::Rc;

type E = Box<dyn std::error::Error>;

/// How near the point the walk counts as arrived (units on the ground).
const ARRIVED: f64 = 300.0;

struct Follow {
    walker: Walker,
    cache: route::Cache,
    after: f64,
    to: [f64; 3],
    avoid: Vec<[f64; 3]>,
    asked_from: Option<[f64; 3]>,
    turn: Option<[f64; 3]>,
    lines: Rc<RefCell<String>>,
    arrived: bool,
    /// Each way shown (not refused): its units near a solid and its units
    /// sampled (`Walker::crowded_units`).
    shown: Rc<RefCell<Vec<(f64, f64)>>>,
    unsettled: bool,
}

fn ground(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl Follow {
    fn steer(&mut self, run: &View<'_, '_>) {
        let Some((feet, space, t)) = self.walker.place() else {
            return;
        };
        if t < self.after || self.arrived {
            return;
        }
        let mut out = self.lines.borrow_mut();
        if ground(feet, self.to) <= ARRIVED {
            self.arrived = true;
            let _ = writeln!(
                out,
                "{t:.3}\tarrived at {:.0},{:.0},{:.0}, {:.0} units from the point",
                feet[0],
                feet[1],
                feet[2],
                ground(feet, self.to)
            );
            self.walker.push_command(Event {
                t,
                command: Command::Toward(feet[0], feet[1]),
            });
            return;
        }
        let near_turn = self
            .turn
            .is_some_and(|p| ground(feet, p) < 2.0 * route::ARRIVE);
        let held = self.walker.held().is_some_and(|h| t - h.since > 1.0);
        let renew = self.asked_from.is_none_or(|f| ground(f, feet) > 256.0)
            || near_turn
            || (held && self.asked_from.is_none_or(|f| ground(f, feet) > 1.0));
        if !renew {
            return;
        }
        self.asked_from = Some(feet);
        let b = Budget::new(run.store.limits.max_memory);
        let mut turn = None;
        let mut retries = 0;
        for _ in 0..=4 {
            let ask = route::Ask {
                space: space.clone(),
                from: feet,
                to: self.to,
                avoid: self.avoid.clone(),
                wet: route::WATER_WEIGHT,
            };
            match self.cache.way(run.store, &ask, &b) {
                Ok(mut w) => {
                    // `FO4_ROUTE_WALK_UNSETTLED=1`: the way as round 37
                    // showed it (no corner moved, no loop cut, a slide of
                    // four radii), for a comparison.
                    let (settled, check) = if self.unsettled {
                        (
                            walker::Settled::default(),
                            self.walker.check_way_with(&w.points, 6000.0, 4.0),
                        )
                    } else {
                        let s = self.walker.settle_way(&mut w.points);
                        (s, self.walker.check_way(&w.points, 6000.0))
                    };
                    let (near, all) = self.walker.crowded_units(&w.points, 6000.0);
                    let said = match &check {
                        Some(c) => match &c.refused {
                            Some((at, why, by)) => format!(
                                "refused {:.0} units on at {:.0},{:.0} ({why:?}, {})",
                                c.checked,
                                at[0],
                                at[1],
                                by.as_ref()
                                    .map_or("-".into(), fo4_scene::timeline::key_text)
                            ),
                            None if c.whole => "checked whole".into(),
                            None => format!("checked {:.0} units ahead", c.checked),
                        },
                        None => "not checked".into(),
                    };
                    let _ = writeln!(
                        out,
                        "{t:.3}\tfeet {:.0},{:.0},{:.0}\tway {:.0} units, {} corners\t{said}\tsettled {} moved, {} crowded, {} loops\tnear a solid {near:.0} of {all:.0} units",
                        feet[0],
                        feet[1],
                        feet[2],
                        w.length,
                        w.points.len().saturating_sub(2),
                        settled.moved,
                        settled.crowded,
                        settled.loops
                    );
                    if check.as_ref().is_some_and(|c| c.refused.is_none()) {
                        self.shown.borrow_mut().push((near, all));
                    }
                    if let Some((at, _, _)) = check.as_ref().and_then(|c| c.refused.clone()) {
                        if retries < 4 {
                            retries += 1;
                            self.avoid.push(at);
                            if self.avoid.len() > 16 {
                                self.avoid.remove(0);
                            }
                            continue;
                        }
                    }
                    turn = route::next_turn(&w.points, feet).map(|x| x.at);
                }
                Err(e) => {
                    let _ = writeln!(
                        out,
                        "{t:.3}\tfeet {:.0},{:.0}\tno way: {e}",
                        feet[0], feet[1]
                    );
                }
            }
            break;
        }
        if let Some(p) = turn {
            if self.turn != Some(p) {
                let _ = writeln!(out, "{t:.3}\tnext turn {:.0},{:.0}", p[0], p[1]);
                self.turn = Some(p);
                self.walker.push_command(Event {
                    t,
                    command: Command::Toward(p[0], p[1]),
                });
            }
        }
    }
}

impl Driver for Follow {
    fn next(&mut self, run: &View<'_, '_>) -> Next {
        self.steer(run);
        self.walker.next(run)
    }
}

fn run() -> Result<(), E> {
    let all: Vec<String> = std::env::args().skip(1).collect();
    let usage = "route_walk MANIFEST INPUT OUT_DIR AFTER X Y Z UNTIL [play options] -- [new-game switches...]";
    let split = all.iter().position(|x| x == "--").ok_or(usage)?;
    let (mine, switches) = (all[..split].to_vec(), all[split + 1..].to_vec());
    let (play, a) = Play::parse(&mine)?;
    play.check()?;
    let [manifest, input, out, after, x, y, z, until] = a.as_slice() else {
        return Err(usage.into());
    };
    let (after, until): (f64, f64) = (after.parse()?, until.parse()?);
    let to = [x.parse()?, y.parse()?, z.parse()?];
    let track_file = switches
        .iter()
        .position(|x| x == "--track")
        .and_then(|i| switches.get(i + 1))
        .ok_or("the new-game switches need --track FILE")?;
    let track = fo4_vm::track::Track::parse(&std::fs::read_to_string(track_file)?)?;
    std::fs::create_dir_all(out)?;
    let mut args = vec![manifest.clone(), "new-game".to_string(), out.clone()];
    args.extend(switches.iter().cloned());
    let args = play.run_args(args);
    let mut script = Script::parse(&std::fs::read_to_string(input)?)?;
    script.events.retain(|e| e.t <= after);
    script.events.push(Event {
        t: until,
        command: Command::End,
    });
    let m = Manifest::load(Path::new(manifest))?;
    let opened = fo4_plugin::shared::open(&m)?;
    let built = play.build_world(&m, &opened.store, &opened.vfs, &track)?;
    let mut report = String::new();
    let w = play.walker(built, script, &mut report)?;
    let log = w.log.clone();
    let lines = Rc::new(RefCell::new(String::new()));
    let shown = Rc::new(RefCell::new(Vec::new()));
    let follow = Follow {
        walker: w,
        cache: route::Cache::default(),
        after,
        to,
        avoid: Vec::new(),
        asked_from: None,
        turn: None,
        lines: lines.clone(),
        arrived: false,
        shown: shown.clone(),
        unsettled: std::env::var("FO4_ROUTE_WALK_UNSETTLED").is_ok_and(|v| v == "1"),
    };
    let (_, counts) = fo4_play::new_game_with(args, Some(Box::new(follow)), play.run_options())?;
    for (k, v) in &counts {
        let _ = writeln!(report, "{k}\t{v}");
    }
    let l = log.borrow();
    fo4_play::report::walker(&l, &mut report);
    let points = fo4_play::report::track_points(&track, &l);
    if let Some(last) = points.last() {
        let _ = writeln!(
            lines.borrow_mut(),
            "end at {:.3} s: feet {:.0},{:.0},{:.0}, {:.0} units from the point",
            last.t,
            last.pos[0],
            last.pos[1],
            last.pos[2],
            ground(last.pos, to)
        );
    }
    {
        let shown = shown.borrow();
        let near: f64 = shown.iter().map(|x| x.0).sum();
        let all: f64 = shown.iter().map(|x| x.1).sum();
        let _ = writeln!(
            lines.borrow_mut(),
            "ways shown (checked, not refused): {}; of their checked stretches {near:.0} of {all:.0} units ({:.1}%) run with a solid within one radius of the walker",
            shown.len(),
            if all > 0.0 { 100.0 * near / all } else { 0.0 }
        );
    }
    std::fs::write(
        Path::new(out).join("play-track.txt"),
        fo4_play::report::track_text(&points),
    )?;
    drop(opened);
    std::fs::write(Path::new(out).join("play.txt"), report)?;
    std::fs::write(
        Path::new(out).join("route-walk.txt"),
        lines.borrow().as_str(),
    )?;
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(2);
    }
}
