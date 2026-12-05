#![forbid(unsafe_code)]
//! Measurement only (for notes; outputs never versioned): `play_run` with a
//! scripted input up to a second, then an autopilot that follows only what
//! the objective aid's next-turn line would say: the way over the stored
//! meshes to a given point (`fo4_play::route`), checked against the walking
//! world (`Walker::check_way`), searched round the places the check refuses
//! (`route::Ask::avoid`) and over dry ground (`route::WATER_WEIGHT`), the
//! walker steered `toward` the next turn each time it changes.
//!
//! `FO4_ROUTE_WALK_PERSON=1` follows the line as a person does instead
//! (`Person`: late, off in aim and in where it stops, the line renewed as
//! the window renews it; `FO4_ROUTE_WALK_SEED` picks the errors);
//! `FO4_ROUTE_WALK_DUMP=1` writes each way's points; each hold met is a
//! line of its own.
//!
//! `FO4_ROUTE_WALK_SLOPPY=1` (since the forty-sixth round) follows the
//! line as a sloppy person does instead (`Sloppy`): it sees only the
//! status line's text, the window's own words (`fo4_play::words`: the
//! held cue with the way round, else the objective aid's line), re-reads
//! it every 2 to 4 s, turns in keyboard look steps of 15 degrees (the
//! arrow keys' 90 a second), walks in presses of the forward key of 0.5 to
//! 6 s, walks a turn's distance over by 0 to 100 %, and obeys the words
//! literally (`fo4_play::words::reading`); it never sees the way. Each
//! read is a `sloppy reads:` line; the end counts the reads, those saying
//! `turn back`, and the side flips (a read naming the other side than the
//! read before within 300 units walked).
//!
//! `FO4_ROUTE_WALK_OBJECTIVE=1` follows the status line's objective
//! instead of the point: the way goes to the point the window's aid aims
//! at for the displayed objective (the nearest target whose alias holds a
//! place, with `--play-objective-target-conditions` only targets whose
//! stored conditions hold for the run's stages:
//! `fo4_play::objective::target_holds`), asked again when that point
//! moves; X Y Z is then only where the walk ends. Each way shown whose next
//! turn lies behind the walker's facing (more than 135 degrees off, as the
//! window's `turn back` or `behind you`) is a `reversal` line, counted at
//! the end.
//!
//! Since the forty-first round the walk keeps the window's choices: the
//! session's refused places left out of every later search in the space
//! (`route::Refused`), the shown way kept over a newer answer that is not
//! shorter (`route::keeps_shown`), the held place said until passed
//! (`route::HoldSaid`), each said hold a `said:` line (a `turn back` there
//! counted, round 40's words for a hold with no side), and each side cue
//! that flips (left to right or back) after the person obeyed it and the
//! line named another turn a `cue reversal` line, counted at the end.
//! `FO4_ROUTE_WALK_RECORD=1`: the input's own commands drive the walker
//! to UNTIL (nothing dropped after AFTER) and from AFTER the line is only
//! read as the window would give it along that path (a `turn:` line at
//! each change of the named turn's place, a `line:` line at
//! each change, the facing the record's), to set a session's account
//! beside what this build's line says there; since the forty-sixth
//! round also a `words:` row with the window's own words
//! (`fo4_play::words`) at each change.
//! Since the forty-ninth round `--play-guide X,Y,Z` among the play options
//! (as the window: `fo4_play::words::Guide`) leads the line to those
//! points in turn instead of X Y Z, the walk arrived when the line says the
//! guided way's end; each narrow stretch shown is a `narrow at` line (what
//! stands under its middle, the ground across it).
//! `FO4_ROUTE_WALK_ROUND40=1`: round 40's choices instead (each request
//! its own refused places, every newer answer taken, no fold of short
//! legs, a hold with no side said as `turn back`), for a comparison.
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
use fo4_play::{pick, route, walker, walker::Walker, Driver, Next, View};
use std::cell::RefCell;
use std::fmt::Write as _;
use std::path::Path;
use std::rc::Rc;

type E = Box<dyn std::error::Error>;

/// How near the point the walk counts as arrived (units on the ground).
const ARRIVED: f64 = 300.0;

/// The window's `hud::HELD_SECONDS`: how long a hold lasts before the held
/// cue says it.
const HELD_SECONDS: f64 = 0.5;

/// The window's `hud::blocked_with_way` (`fo4_play::words`, since the
/// forty-eighth round).
use fo4_play::words::blocked_with_way;

struct Follow {
    walker: Walker,
    cache: route::Cache,
    after: f64,
    to: [f64; 3],
    avoid: Vec<[f64; 3]>,
    asked_from: Option<[f64; 3]>,
    /// A block met again (the window's, since the fifty-second round,
    /// `fo4_play::words::BlockedAgain`), and whether the way shown was
    /// asked after it.
    blocked_again: fo4_play::words::BlockedAgain,
    again_asked: bool,
    turn: Option<[f64; 3]>,
    lines: Rc<RefCell<String>>,
    arrived: bool,
    /// Each way shown (not refused): its units near a solid and its units
    /// sampled (`Walker::crowded_units`).
    shown: Rc<RefCell<Vec<(f64, f64)>>>,
    unsettled: bool,
    /// The way shown now (after the searches round refused places).
    way: Option<Vec<[f64; 3]>>,
    /// `FO4_ROUTE_WALK_DUMP=1`: every way's points after its line.
    dump: bool,
    /// `FO4_ROUTE_WALK_ROOM=1`: each walk round a hold said, leg by leg.
    room_trace: bool,
    /// `FO4_ROUTE_WALK_PERSON=1`: a person who reads the line (see
    /// [`Person`]) instead of the autopilot.
    person: Option<Person>,
    /// The hold being met (its start) and every hold met: second, feet,
    /// seconds held.
    hold: Option<(f64, [f64; 3])>,
    /// When the shown way last gave way, where and why in a word (as the
    /// window since the fifty-eighth round, `play_way_changed_said_v1`).
    way_changed: Option<(f64, [f64; 3], &'static str)>,
    /// The second a hold was last probed for a door's gap (since the
    /// fifty-sixth round, for the notes: every tenth of a second held).
    gap_probed: Option<f64>,
    /// `FO4_ROUTE_WALK_ROUND38=1`: round 38's choices (the last refused
    /// way shown, no shown leg kept, no way asked again where held), for a
    /// comparison.
    last_refused: bool,
    no_keep: bool,
    /// `FO4_ROUTE_WALK_OBJECTIVE=1`: the aid's objective (see the module
    /// note) and what reading it keeps.
    objective: Option<ObjectiveFollow>,
    /// `--play-guide` (since the forty-ninth round): the points the line
    /// leads to in turn instead of the point X Y Z, the last the walk's end
    /// (arrived when the line says its end).
    guide: Option<fo4_play::words::Guide>,
    /// Where the walk ends (X Y Z).
    end: [f64; 3],
    /// The bearing the walker faces (degrees from +X toward +Y), from the
    /// last command that turned it.
    heading: Option<f64>,
    /// Ways shown whose next turn lay behind the walker's facing.
    reversals: Rc<RefCell<u32>>,
    /// `FO4_ROUTE_WALK_ROUND40=1`, `FO4_ROUTE_WALK_RECORD=1` (see the
    /// module note), and the line said last in the latter.
    round40: bool,
    record: bool,
    line: String,
    /// `FO4_ROUTE_WALK_SHUT_KEYED=SECONDS` (since the sixtieth round, with
    /// `FO4_ROUTE_WALK_RECORD=1`): the record's input ends at that second;
    /// the person then holds W into what is ahead and, once held by a shut
    /// gate whose line says `press E to open it`, keys E and W for
    /// `words::KEYED_THROUGH` units' time, and the run says where the feet
    /// end against the gate's line (`shut keyed:` rows). Since the
    /// sixty-first round it passes where the feet cross the gap's line
    /// between its ends (`words::gap_crossing`) and end a radius past it,
    /// and says what the key met.
    shut_keyed: Option<ShutKeyed>,
    /// The next turn's place the record's line named last (`turn:` rows).
    turn_said: Option<[f64; 3]>,
    /// The shown way's water crossings (`route::Way::crossings`) and
    /// narrow stretches (`route::Way::narrows`).
    crossings: Vec<[[f64; 3]; 2]>,
    narrows: Vec<[[f64; 3]; 2]>,
    narrow_half: Vec<f64>,
    /// The session's refused places, the hold said, whether the shown
    /// way's check was refused, the hold words said last.
    refused: route::Refused,
    /// The doors drawn as stored whatever their state already written
    /// (`still:` lines, since the fifty-third round).
    still_said: std::collections::BTreeSet<fo4_plugin::FormKey>,
    hold_said: Option<route::HoldSaid>,
    tally: route::HeldTally,
    shown_refused: bool,
    said: String,
    /// Counts for the end: holds said with `turn back`, side cues that
    /// flipped after being obeyed, cues renamed before reached.
    counts: Rc<RefCell<[u32; 3]>>,
    /// What an off-road triangle costs the search (`--play-objective-route-roads`).
    off_road: f64,
    /// `FO4_ROUTE_WALK_SLOPPY=1`: the sloppy person ([`Sloppy`]), the
    /// shown way's own check, the way round a hold said and the held cue
    /// kept as the window keeps them.
    sloppy: Option<Sloppy>,
    shown_check: Option<walker::WayCheck>,
    go_kept: fo4_play::words::GoRoundState,
    held_kept: Option<HeldKept>,
    /// The forward key's speed (units a second) for the person's guesses.
    speed: f64,
    /// The sloppy person's reads, reads saying `turn back`, side flips and
    /// seconds of the forward key, for the end.
    sloppy_counts: SloppyCounts,
    /// The window's words said last along a record's path.
    words_said: String,
    /// `FO4_ROUTE_WALK_PROBE=T1,T2,...` (since the forty-seventh round):
    /// at the first step at or after each second, the walker's state and
    /// what its keys walk from there in eight directions (`probe:` lines).
    probe_at: Vec<f64>,
    /// The window's drop words about the next turn (since the
    /// forty-eighth round; `FO4_ROUTE_WALK_NO_EDGES=1` leaves them out,
    /// for a comparison).
    edge_cache: fo4_play::words::EdgeCache,
    no_edges: bool,
    /// The later start's opening (`fo4_play::words::Opening`, since the
    /// forty-eighth round; `FO4_ROUTE_WALK_NO_OPENING=1` leaves it out).
    opening: fo4_play::words::Opening,
    no_opening: bool,
}

/// The held cue kept (`hud::HeldKept`): its words, toward the contact, the
/// feet and the second it was last given.
type HeldKept = (String, Option<[f64; 2]>, [f64; 3], f64);
/// The sloppy person's counts shared with the end of the walk.
type SloppyCounts = Rc<RefCell<Option<(u32, u32, u32, f64)>>>;

/// The sloppy person (`FO4_ROUTE_WALK_SLOPPY=1`; measurement only).
struct Sloppy {
    seed: u64,
    next_read: f64,
    /// What the person does next, and the step under way with when it
    /// ends (seconds of the run).
    steps: std::collections::VecDeque<Step>,
    doing: Option<(Step, f64)>,
    /// The facing (degrees from +X toward +Y).
    facing: f64,
    /// How far over (fraction) the person walks the distance of the
    /// instruction it follows now, drawn when it begins.
    over: f64,
    /// The forward key held now, and the pause between presses (until).
    pressing: bool,
    pause_until: f64,
    /// Seconds of forward key left in the walk under way, and the turn
    /// after it.
    walk_left: f64,
    then: f64,
    /// Counts: reads, reads saying `turn back`, side flips; the side the
    /// read before named and where the feet stood then.
    reads: u32,
    turn_backs: u32,
    flips: u32,
    last_side: Option<(bool, [f64; 3])>,
    /// Seconds the forward key was held in all; the second of the last
    /// step and when the press under way ends.
    walked: f64,
    last_t: f64,
    press_end: f64,
    /// The words the steps under way were planned from.
    planned: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    /// The back key held this many seconds.
    Back(f64),
    /// Turned by the arrow keys this many degrees (left positive).
    Turn(f64),
    /// The forward key, this many seconds in presses; then turn so many
    /// degrees.
    Walk(f64, f64),
}

/// The shut-gate keyed check's state ([`Follow::shut_keyed`]).
struct ShutKeyed {
    at: f64,
    phase: u8,
    /// The gate's line (its gap's ends), the feet's side of it and the
    /// door, once held.
    gap: Option<([f64; 3], [f64; 3], f64, fo4_plugin::FormKey)>,
    next: f64,
    /// The feet at each step from E on (since the sixty-first round): the
    /// check passes where the feet cross the gap's line between its ends,
    /// not where they end (`fo4_play::words::gap_crossing`).
    track: Vec<[f64; 3]>,
}

impl Sloppy {
    /// Degrees of one keyboard look step, the arrow keys' rate.
    const LOOK_STEP: f64 = 15.0;
    const ARROW_RATE: f64 = 90.0;
    /// How far aside (units) the person steps for `go round on the ...`.
    const ASIDE: f64 = 200.0;
    /// An even draw in [0, 1) (xorshift; measurement only).
    fn unit(&mut self) -> f64 {
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.seed = x;
        (x >> 11) as f64 / (1u64 << 53) as f64
    }
    /// A turn as the keys give it: whole look steps, one step off now and
    /// then.
    fn steps_of(&mut self, deg: f64) -> f64 {
        if deg.abs() < 1.0 {
            return 0.0;
        }
        let n = (deg / Self::LOOK_STEP).round();
        let u = self.unit();
        let off = if u < 0.15 {
            -1.0
        } else if u > 0.85 {
            1.0
        } else {
            0.0
        };
        let n = if n == 0.0 { deg.signum() } else { n + off };
        n * Self::LOOK_STEP
    }
    /// The plan for one reading, the walk's seconds from the speed.
    fn plan(&mut self, r: &fo4_play::words::Reading, speed: f64) -> Vec<Step> {
        let mut v = Vec::new();
        if r.back > 0.0 {
            v.push(Step::Back(r.back / speed));
        }
        let aside = |left: bool| {
            let a = if left { 90.0 } else { -90.0 };
            [
                Step::Turn(a),
                Step::Walk(Self::ASIDE / speed, 0.0),
                Step::Turn(-a),
            ]
        };
        if r.walk <= 0.0 {
            if let Some(l) = r.aside {
                v.extend(aside(l));
            }
        }
        // `line up 80 units to the left` (since the forty-seventh round):
        // a step that far to that side first.
        if r.line_up.abs() >= 1.0 {
            let a = if r.line_up > 0.0 { 90.0 } else { -90.0 };
            v.extend([
                Step::Turn(a),
                Step::Walk(r.line_up.abs() / speed, 0.0),
                Step::Turn(-a),
            ]);
        }
        // Drop words said with the turn (since the forty-eighth round): the
        // person turns the words' exact steps, one more away from a drop
        // on one side, and walks no farther than said past a drop beyond.
        let d = r.drops;
        let careful = d != fo4_play::words::Edges::default();
        let t = if careful {
            let away = match (d.left, d.right) {
                (true, false) => -Self::LOOK_STEP,
                (false, true) => Self::LOOK_STEP,
                _ => 0.0,
            };
            (r.turn / Self::LOOK_STEP).round() * Self::LOOK_STEP + away
        } else {
            self.steps_of(r.turn)
        };
        if t != 0.0 {
            v.push(Step::Turn(t));
        }
        if r.walk > 0.0 {
            self.over = self.unit();
            if d.past {
                self.over *= 0.1;
            }
            let then = self.steps_of(r.then);
            v.push(Step::Walk(r.walk * (1.0 + self.over) / speed, then));
            if let Some(l) = r.aside {
                v.extend(aside(l));
            }
        }
        v
    }
}

/// The window's side words for `to` from `feet` facing `heading`
/// (`play::cue_side`): `left`, `right`, `ahead` or `behind`.
fn side_of(feet: [f64; 3], heading: Option<f64>, to: [f64; 3]) -> &'static str {
    let (dx, dy) = (to[0] - feet[0], to[1] - feet[1]);
    match heading {
        Some(h) if dx.hypot(dy) >= 1.0 => {
            let rel = (dy.atan2(dx).to_degrees() - h).rem_euclid(360.0);
            match rel {
                r if !(15.0..345.0).contains(&r) => "ahead",
                r if r < 45.0 => "ahead, bear left",
                r if r > 315.0 => "ahead, bear right",
                r if r < 135.0 => "left",
                r if r < 225.0 => "behind",
                _ => "right",
            }
        }
        _ => "here",
    }
}

/// The window's objective aid as the walk reads it: the displayed
/// objective (read from the run's timeline when its logs grow), each
/// target's alias, stored conditions and holder's place.
#[derive(Default)]
struct ObjectiveFollow {
    conditions: bool,
    logs: (usize, usize),
    key: Option<(fo4_plugin::FormKey, i32)>,
    cells: Option<fo4_vm::track::Cells>,
    ids: std::collections::BTreeMap<(fo4_plugin::FormKey, i32), Vec<i32>>,
    lists: std::collections::BTreeMap<
        (fo4_plugin::FormKey, i32),
        Vec<Vec<fo4_plugin::condition::Condition>>,
    >,
    places:
        std::collections::BTreeMap<fo4_plugin::FormKey, Option<(fo4_plugin::FormKey, [f64; 3])>>,
    said: String,
}

impl ObjectiveFollow {
    /// The point the aid aims at in `space` for feet `feet`, as the
    /// window's `publish_objective_aim` reads it (no doors: `None` when no
    /// target stands in this space), and a note of what it read.
    fn aim(
        &mut self,
        run: &View<'_, '_>,
        space: &fo4_plugin::FormKey,
        feet: [f64; 3],
    ) -> (Option<[f64; 3]>, String) {
        let w = &run.vm.world;
        let logs = (w.quests.log.len(), w.scenes.log.len());
        if logs != self.logs {
            self.logs = logs;
            self.key = run
                .timeline()
                .and_then(|t| fo4_play::state::current_objective(&t.at(run.now())));
        }
        let Some((q, o)) = self.key.clone() else {
            return (None, "no displayed objective".into());
        };
        let store = run.store;
        let b = Budget::new(store.limits.max_memory);
        let cells = self
            .cells
            .get_or_insert_with(|| fo4_vm::track::Cells::read(store));
        let ids = self.ids.entry((q.clone(), o)).or_insert_with(|| {
            fo4_play::objective::targets(store, &q, o, &b)
                .map(|t| t.iter().map(|t| t.alias).collect())
                .unwrap_or_default()
        });
        let lists = self.lists.entry((q.clone(), o)).or_insert_with(|| {
            fo4_play::objective::target_lists(store, &q, o, &b).unwrap_or_default()
        });
        let info = w
            .quests
            .infos
            .get(&fo4_vm::bind::record_key(&q))
            .cloned()
            .flatten()
            .or_else(|| {
                fo4_vm::quest::QuestInfo::load(store, &q, &b)
                    .ok()
                    .flatten()
                    .map(Rc::new)
            });
        let Some(info) = info else {
            return (None, "no quest record".into());
        };
        let mut held = Vec::new();
        for (n, id) in ids.iter().enumerate() {
            let Ok(id) = u32::try_from(*id) else { continue };
            if let Ok(Some(fo4_vm::quest::Fill::Record(k))) = w.quests.alias_holds(w, &info, id) {
                let p = self
                    .places
                    .entry(k.clone())
                    .or_insert_with(|| fo4_play::objective::place_of(store, cells, &k, &b).ok())
                    .clone();
                if let Some(p) = p {
                    held.push((n, p));
                }
            }
        }
        let at: Vec<(fo4_plugin::FormKey, [f64; 3])> = if self.conditions {
            fo4_play::objective::shown_targets(&held, |n| {
                lists.get(n).is_none_or(|l| {
                    fo4_play::objective::target_holds(store, &w.quests, info.plugin, &info.file, l)
                })
            })
        } else {
            held.iter().map(|x| x.1.clone()).collect()
        };
        let aim = match fo4_play::objective::aim(space, feet, &at, |_| Vec::new()) {
            Some(fo4_play::objective::Aim::Target(p)) => Some(p),
            _ => None,
        };
        let note = format!(
            "objective {} {o}: {} targets, {} held, {} shown",
            fo4_scene::timeline::key_text(&q),
            ids.len(),
            held.len(),
            at.len()
        );
        (aim, note)
    }
}

/// Whether `to` lies behind a walker at `feet` facing `heading` (more than
/// 135 degrees off, the window's `behind you`).
fn behind(feet: [f64; 3], heading: Option<f64>, to: [f64; 3]) -> bool {
    let (dx, dy) = (to[0] - feet[0], to[1] - feet[1]);
    match heading {
        Some(h) if dx.hypot(dy) >= 1.0 => {
            let rel = (dy.atan2(dx).to_degrees() - h).rem_euclid(360.0);
            (135.0..225.0).contains(&rel)
        }
        _ => false,
    }
}

/// A person following the line as the 37th session's did, with a person's
/// error: after the line names a turn the person, [`Person::LATE`] seconds
/// later, faces the point it names within [`Person::AIM`] degrees (an even
/// spread from a fixed seed) and walks the distance it gives, stopping
/// within [`Person::STOP`] units of it, or earlier when held for a second
/// or when the line names another turn; then reads the line again.
struct Person {
    seed: u64,
    phase: Phase,
    /// The side the last read named (from the facing then), and whether
    /// the person stopped because the line named another turn.
    last_side: Option<&'static str>,
    renamed: bool,
    /// Holds in a row with almost no walk: at the second the person steps
    /// aside as the line's hold words say (the side a walk round finds
    /// room on, else back), as the 37th session's person did at contacts.
    stuck: u32,
}

enum Phase {
    Reading {
        ready: f64,
    },
    /// Walking a leg toward `turn`; `aside`: a step clear of a hold, not a
    /// leg the line names.
    Walking {
        from: [f64; 3],
        length: f64,
        turn: [f64; 3],
        aside: bool,
    },
}

impl Person {
    const LATE: f64 = 0.5;
    const AIM: f64 = 20.0;
    const STOP: f64 = 60.0;
    /// An even draw in [-1, 1] (xorshift; measurement only).
    fn draw(&mut self) -> f64 {
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.seed = x;
        (x >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }
}

fn ground(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The ground distance from `p` to the segment `s[0]`-`s[1]`.
fn seg_dist(p: [f64; 3], s: &[[f64; 3]]) -> f64 {
    let (a, b) = (s[0], s[1]);
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let u = if l2 > 0.0 {
        (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] - a[0] - u * d[0]).hypot(p[1] - a[1] - u * d[1])
}

impl Follow {
    fn steer(&mut self, run: &View<'_, '_>) {
        let Some((feet, space, t)) = self.walker.place() else {
            return;
        };
        if t < self.after || self.arrived {
            return;
        }
        if self.record && self.shut_keyed.is_some() {
            self.shut_step(feet, t);
        }
        // The guided way's point now (since the forty-ninth round).
        if let Some(g) = self.guide.as_mut() {
            if let Some(p) = g.aim(feet) {
                if ground(p, self.to) > 1.0 {
                    let _ = writeln!(
                        self.lines.borrow_mut(),
                        "{t:.3}\tguide {:.0},{:.0},{:.0}, {:.0} units from the feet",
                        p[0],
                        p[1],
                        p[2],
                        ground(p, feet)
                    );
                    self.to = p;
                    self.asked_from = None;
                    self.avoid.clear();
                    // As the window: a way to another point is not kept
                    // over the newer answer (`play::ROUTE_SAME_GOAL`).
                    self.way = None;
                    self.shown_check = None;
                    self.shown_refused = false;
                    self.hold_said = None;
                }
            }
        }
        // The status line's objective: the point it aims at now.
        if let Some(o) = self.objective.as_mut() {
            let (aim, note) = o.aim(run, &space, feet);
            if note != o.said {
                let _ = writeln!(self.lines.borrow_mut(), "{t:.3}\t{note}");
                o.said = note;
            }
            if let Some(p) = aim {
                if ground(p, self.to) > 32.0 {
                    let _ = writeln!(
                        self.lines.borrow_mut(),
                        "{t:.3}\taim {:.0},{:.0},{:.0}, {:.0} units from the feet",
                        p[0],
                        p[1],
                        p[2],
                        ground(p, feet)
                    );
                    self.to = p;
                    self.asked_from = None;
                    self.avoid.clear();
                }
            }
        }
        // Since the fifty-sixth round (for the notes): while held, every
        // tenth of a second, the door standing open whose part holds the
        // walker, the feet in its gap's frame and the answers the window
        // gives the hold.
        if let (Some(h), Some(head)) = (self.walker.held(), self.heading) {
            if t >= self.after && self.gap_probed.is_none_or(|p| t - p >= 0.1) {
                self.gap_probed = Some(t);
                let gap = h.source.and_then(|s| self.walker.live().open_gap(s));
                let src = h.source.map_or("-".to_string(), |s| s.to_string());
                let (sn, cs) = head.to_radians().sin_cos();
                let fw = [cs, sn];
                let place = gap.as_ref().map_or("not a door standing open".to_string(), |(k, a, b)| {
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    let l = dx.hypot(dy).max(1e-9);
                    let u = [dx / l, dy / l];
                    let n = [-u[1], u[0]];
                    let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                    let d = [feet[0] - m[0], feet[1] - m[1]];
                    let along = d[0] * u[0] + d[1] * u[1];
                    let across = d[0] * n[0] + d[1] * n[1];
                    let fa = (fw[0] * n[0] + fw[1] * n[1]) * -across.signum();
                    format!(
                        "door {} gap {:.0},{:.0} to {:.0},{:.0} ({:.0} wide): feet along {along:.0}, across {across:.0}, facing across {fa:.2}",
                        fo4_scene::timeline::key_text(k),
                        a[0], a[1], b[0], b[1], l
                    )
                });
                let aside = self.walker.gap_aside(feet, fw, self.way.as_deref());
                // Since the fifty-eighth round: what the bearing step tried,
                // and where the old words walked as a person reads them end
                // (a quarter turn to the side of the gap's middle along its
                // line, the units to the middle rounded up to tens, as
                // rounds 55 to 57 said them), in the gap's frame.
                if std::env::var("FO4_ROUTE_WALK_GAP_TRACE").is_ok_and(|v| v == "1") {
                    for l in self.walker.gap_bearing_trace(Some(h), feet, fw) {
                        let _ = writeln!(self.lines.borrow_mut(), "{t:.3}\tgap bearing tried: {l}");
                    }
                    if let Some((_, a, b)) = gap.as_ref() {
                        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                        let l = dx.hypot(dy).max(1e-9);
                        let u = [dx / l, dy / l];
                        let n = [-u[1], u[0]];
                        let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                        let frame = |p: [f64; 3]| {
                            let d = [p[0] - m[0], p[1] - m[1]];
                            (d[0] * u[0] + d[1] * u[1], d[0] * n[0] + d[1] * n[1])
                        };
                        let (al, ac) = frame(feet);
                        // As the old words chose the side: toward the
                        // middle along the line, or, with that step along
                        // the facing, toward the far point across it.
                        let mut v = [-al * u[0], -al * u[1]];
                        let vl = v[0].hypot(v[1]).max(1e-9);
                        if (fw[0] * v[0] + fw[1] * v[1]).abs() > 0.9 * vl {
                            let to = if ac.abs() > 1e-6 { -ac.signum() } else { 1.0 };
                            let beyond = to * 72.0;
                            v = [
                                m[0] + n[0] * beyond - feet[0],
                                m[1] + n[1] * beyond - feet[1],
                            ];
                        }
                        let left = fw[0] * v[1] - fw[1] * v[0] > 0.0;
                        let units = ((feet[0] - m[0]).hypot(feet[1] - m[1]) / 10.0).ceil() * 10.0;
                        let side = if left { 90.0 } else { -90.0 };
                        if let Some((g, end)) = self
                            .walker
                            .keys_walk_from(feet, &[(head + side, 1.0, units)])
                        {
                            let (ea, ec) = frame(end);
                            let _ = writeln!(
                                self.lines.borrow_mut(),
                                "{t:.3}\tgap old words walked: a quarter turn {} and {units:.0} units gained {:.0}, end along {ea:.0} across {ec:.0} (gap half {:.0})",
                                if left { "left" } else { "right" },
                                g[0],
                                l / 2.0
                            );
                        }
                    }
                }
                let way = self.way.clone();
                let round = self
                    .walker
                    .go_round_with(feet, fw, None, way.as_deref(), false);
                // Since the fifty-ninth round (for the notes,
                // `FO4_ROUTE_WALK_GATE_KEYED=1`): a person keying the gate's
                // words as they read them (`Walker::gate_keyed`).
                if std::env::var("FO4_ROUTE_WALK_GATE_KEYED").is_ok_and(|v| v == "1") {
                    if let Some(g) = round.as_ref() {
                        let words = g.words();
                        if let Some(k) = self.walker.gate_keyed(Some(h), feet, head, &words) {
                            let _ = writeln!(
                                self.lines.borrow_mut(),
                                "{t:.3}\tgate keyed: {words} | feet {:.0},{:.0} facing {head:.0} | moved {:.0?} | end along {:.0} across {:.0} | crossed {} reached {} fell {} | {}",
                                feet[0],
                                feet[1],
                                k.moved,
                                k.along,
                                k.across,
                                k.crossed,
                                k.reached,
                                k.fell,
                                if k.pass { "passes" } else { "fails" }
                            );
                        }
                    }
                }
                // Since the sixtieth round (for the notes,
                // `FO4_ROUTE_WALK_KEY_WORDS=WORDS;WORDS`): other words keyed
                // at the same hold, as a person reads them.
                if let Ok(v) = std::env::var("FO4_ROUTE_WALK_KEY_WORDS") {
                    for words in v.split(';').filter(|w| !w.is_empty()) {
                        if let Some(k) = self.walker.gate_keyed(Some(h), feet, head, words) {
                            let _ = writeln!(
                                self.lines.borrow_mut(),
                                "{t:.3}\tkeyed words: {words} | feet {:.0},{:.0} facing {head:.0} | moved {:.0?} | end along {:.0} across {:.0} | fell {} | {}",
                                feet[0],
                                feet[1],
                                k.moved,
                                k.along,
                                k.across,
                                k.fell,
                                if k.pass { "passes" } else { "fails" }
                            );
                        }
                    }
                }
                let by = self
                    .walker
                    .held_reference()
                    .map_or("-".to_string(), |k| fo4_scene::timeline::key_text(&k));
                let _ = writeln!(
                    self.lines.borrow_mut(),
                    "{t:.3}	gap probe: held since {:.3} by source {src} ({by}) at {:.0},{:.0} facing {head:.0}; {place}; gap aside {}; go round {}",
                    h.since,
                    feet[0],
                    feet[1],
                    aside.map_or("none".to_string(), |g| g.words()),
                    round.map_or("none".to_string(), |g| g.words())
                );
            }
        }
        // Holds met (`--play-held-cue`).
        match (self.walker.held(), self.hold) {
            (Some(h), None) => self.hold = Some((h.since, h.at)),
            (None, Some((since, at))) => {
                let _ = writeln!(
                    self.lines.borrow_mut(),
                    "{since:.3}\thold at {:.0},{:.0},{:.0} for {:.1} s",
                    at[0],
                    at[1],
                    at[2],
                    t - since
                );
                self.hold = None;
            }
            _ => {}
        }
        if !self.round40 {
            self.say_hold(&space, feet, t);
        }
        if self.probe_at.first().is_some_and(|p| t >= *p) {
            self.probe_at.remove(0);
            self.probe_here(feet, t);
        }
        let arrived = match &self.guide {
            Some(g) => g.ended(feet),
            None => ground(feet, self.end) <= ARRIVED,
        };
        if !self.record && arrived {
            self.arrived = true;
            let _ = writeln!(
                self.lines.borrow_mut(),
                "{t:.3}\tarrived at {:.0},{:.0},{:.0}, {:.0} units from the point",
                feet[0],
                feet[1],
                feet[2],
                ground(feet, self.end)
            );
            self.walker.push_command(Event {
                t,
                command: Command::Key(fo4_play::input::Key::Forward, false),
            });
            return;
        }
        // As the window since the fifty-second round: a block met again
        // asks for a new way from the feet with the held place refused.
        self.blocked_again.forget(feet, t);
        if self.blocked_again.again.is_none() {
            self.again_asked = false;
        }
        let again = if self.round40 || self.no_keep {
            None
        } else {
            self.blocked_again.met(
                self.walker.held().map(|h| (h.since, h.at)),
                t,
                HELD_SECONDS,
                self.asked_from,
            )
        };
        if let Some(at) = again {
            let _ = writeln!(
                self.lines.borrow_mut(),
                "{t:.3}	blocked again at {:.0},{:.0},{:.0}: a new way asked with it refused",
                at[0],
                at[1],
                at[2]
            );
            self.refused.remember(&space, at);
            self.way = None;
            self.shown_check = None;
            self.shown_refused = false;
            self.hold_said = None;
            self.tally.clear();
            if self.heading.is_none() {
                self.heading = self.walker.log.borrow().looks.last().map(|l| l.1);
            }
            self.search(run, feet, &space, t);
            self.again_asked = true;
        }
        if self.record {
            self.heading = self.walker.log.borrow().looks.last().map(|l| l.1);
            let held_long = self.walker.held().is_some_and(|h| t - h.since > 1.5);
            if again.is_none()
                && self.asked_from.is_none_or(|f| {
                    ground(f, feet) > 256.0 || (held_long && ground(f, feet) >= 16.0)
                })
            {
                self.search(run, feet, &space, t);
            }
            self.read_line(feet, t);
            // The window's own words along the record's path (since the
            // forty-sixth round), a `words:` row at each change.
            if let Some(h) = self.heading {
                let w = self.status_line(&space, feet, t, h);
                if w != self.words_said {
                    let _ = writeln!(
                        self.lines.borrow_mut(),
                        "{t:.3}\twords: {w} | feet {:.0},{:.0},{:.0} facing {:.0}",
                        feet[0],
                        feet[1],
                        feet[2],
                        h.rem_euclid(360.0)
                    );
                    self.words_said = w;
                }
            }
            return;
        }
        let near_turn = self
            .turn
            .is_some_and(|p| ground(feet, p) < 2.0 * route::ARRIVE);
        let held = self.walker.held().is_some_and(|h| t - h.since > 1.0);
        // The person's line is renewed as the window renews it (every
        // ROUTE_RENEW units walked); the autopilot's also at a turn and
        // when held.
        let renew = if self.person.is_some() || self.sloppy.is_some() {
            // As the window (`play::route_renew`): after 256 units, or
            // held 1.5 s 16 units or more from where it was asked (since
            // the forty-first round over the holds at one place,
            // `route::HeldTally`).
            let tally = self.tally.update(self.walker.held().map(|h| h.at), t);
            let held_long = !self.no_keep
                && if self.round40 {
                    self.walker.held().is_some_and(|h| t - h.since > 1.5)
                } else {
                    tally > 1.5
                };
            self.asked_from
                .is_none_or(|f| ground(f, feet) > 256.0 || (held_long && ground(f, feet) >= 16.0))
        } else {
            self.asked_from.is_none_or(|f| ground(f, feet) > 256.0)
                || near_turn
                || (held && self.asked_from.is_none_or(|f| ground(f, feet) > 1.0))
        };
        if renew && again.is_none() {
            self.tally.clear();
            // The facing the walker has at the hand-over (the window's
            // view), for the shown way's facing test (since the
            // forty-seventh round).
            if self.heading.is_none() {
                self.heading = self.walker.log.borrow().looks.last().map(|l| l.1);
            }
            self.search(run, feet, &space, t);
        }
        if self.sloppy.is_some() {
            self.sloppy_step(&space, feet, t);
            return;
        }
        if self.person.is_some() {
            self.person_step(feet, t);
            return;
        }
        let turn = self
            .way
            .as_ref()
            .and_then(|w| route::next_turn_with(w, feet, !self.round40))
            .map(|x| x.at);
        if let Some(p) = turn {
            if self.turn != Some(p) {
                let _ = writeln!(
                    self.lines.borrow_mut(),
                    "{t:.3}\tnext turn {:.0},{:.0}",
                    p[0],
                    p[1]
                );
                self.turn = Some(p);
                self.heading = Some((p[1] - feet[1]).atan2(p[0] - feet[0]).to_degrees());
                self.walker.push_command(Event {
                    t,
                    command: Command::Toward(p[0], p[1]),
                });
            }
        }
    }

    /// `FO4_ROUTE_WALK_PROBE`: the walker's state, what its keys walk from
    /// there in eight directions (60 units of the forward key, the facing
    /// first) and what the way round says from the facing.
    fn probe_here(&mut self, feet: [f64; 3], t: f64) {
        let facing = self
            .sloppy
            .as_ref()
            .map(|p| p.facing)
            .or(self.heading)
            .unwrap_or(0.0);
        let mut out = self.lines.borrow_mut();
        if let Some((f, v, g)) = self.walker.state() {
            let _ = writeln!(
                out,
                "{t:.3}\tprobe: feet {:.1},{:.1},{:.1} velocity {:.1},{:.1},{:.1} grounded {g} facing {:.0} held {:?}",
                f[0], f[1], f[2], v[0], v[1], v[2], facing.rem_euclid(360.0), self.walker.held()
            );
        }
        for k in 0..8 {
            let h = facing + 45.0 * f64::from(k);
            let fwd = self.walker.keys_walk(&[(h, 1.0, 60.0)]);
            let (sn, cs) = h.to_radians().sin_cos();
            let copy = self
                .walker
                .walks_path_from(feet, &[[feet[0] + 60.0 * cs, feet[1] + 60.0 * sn, feet[2]]]);
            let _ = writeln!(
                out,
                "{t:.3}\tprobe: facing+{:.0}: keys gain {:.1} to {:?}; ground copy walks 60: {copy:?}",
                45.0 * f64::from(k),
                fwd.as_ref().map_or(f64::NAN, |x| x.0[0]),
                fwd.map(|x| [x.1[0].round(), x.1[1].round(), x.1[2].round()])
            );
        }
        let (sn, cs) = facing.to_radians().sin_cos();
        let go = self
            .walker
            .go_round(feet, [cs, sn], None, self.way.as_deref());
        let _ = writeln!(out, "{t:.3}\tprobe: go round from the facing: {go:?}");
        // Since the forty-eighth round: the way's next turn, the copy's walk
        // straight to it, and the forward key held 400 units at headings
        // about its bearing (the lowest feet on each walk).
        if let Some(nt) = self
            .way
            .as_ref()
            .and_then(|w| route::next_turn_with(w, feet, !self.round40))
        {
            let bearing = (nt.at[1] - feet[1]).atan2(nt.at[0] - feet[0]).to_degrees();
            let trace = self.walker.walk_path_trace(feet, &[nt.at]);
            let _ = writeln!(
                out,
                "{t:.3}\tprobe: next turn {:.0},{:.0},{:.0} bearing {:.0}, {:.0} units; copy straight to it: {trace:?}",
                nt.at[0],
                nt.at[1],
                nt.at[2],
                bearing.rem_euclid(360.0),
                ground(feet, nt.at)
            );
            for k in -8..=8 {
                let h = bearing + 5.0 * f64::from(k);
                let ends: Vec<String> = [100.0, 200.0, 300.0, 400.0]
                    .iter()
                    .map(|u| match self.walker.keys_walk(&[(h, 1.0, *u)]) {
                        Some((g, f)) => format!("{:.0}:{:+.0}", g[0], f[2] - feet[2]),
                        None => "-".into(),
                    })
                    .collect();
                let _ = writeln!(
                    out,
                    "{t:.3}\tprobe: bearing{:+} ({:.0}): gain:rise at 100/200/300/400 {}",
                    5 * k,
                    h.rem_euclid(360.0),
                    ends.join(" ")
                );
            }
        }
    }

    /// The person reads the line, turns, walks a leg, stops, reads again.
    fn person_step(&mut self, feet: [f64; 3], t: f64) {
        let shown = self
            .way
            .as_ref()
            .and_then(|w| route::next_turn_with(w, feet, !self.round40))
            .map(|x| x.at);
        let held = self.walker.held().is_some_and(|h| t - h.since > 1.0);
        let Some(p) = self.person.as_mut() else {
            return;
        };
        let mut out = self.lines.borrow_mut();
        let stop = match &p.phase {
            Phase::Walking {
                from,
                length,
                turn,
                aside,
            } => {
                let walked = ground(*from, feet);
                let other = !aside && shown.is_some_and(|s| ground(s, *turn) > route::ARRIVE);
                (walked >= *length || held || other).then(|| {
                    let why = if walked >= *length {
                        "walked it"
                    } else if held {
                        "held"
                    } else {
                        "the line names another turn"
                    };
                    (walked, why)
                })
            }
            Phase::Reading { .. } => None,
        };
        if let Some((walked, why)) = stop {
            if why == "held" && walked < 24.0 {
                p.stuck += 1;
            } else {
                p.stuck = 0;
            }
            p.renamed = why == "the line names another turn";
            if p.renamed {
                self.counts.borrow_mut()[2] += 1;
            }
            let _ = writeln!(
                out,
                "{t:.3}\tperson stops after {walked:.0} units ({why}) at {:.0},{:.0},{:.0}",
                feet[0], feet[1], feet[2]
            );
            p.phase = Phase::Reading {
                ready: t + Person::LATE,
            };
            self.walker.push_command(Event {
                t,
                command: Command::Key(fo4_play::input::Key::Forward, false),
            });
            return;
        }
        let Phase::Reading { ready } = p.phase else {
            return;
        };
        let Some(at) = shown else {
            return;
        };
        if t < ready {
            return;
        }
        // Held twice in a row: a step aside where a walk round the place
        // finds room, else back.
        if p.stuck >= 2 {
            p.stuck = 0;
            let d = [at[0] - feet[0], at[1] - feet[1]];
            let l = d[0].hypot(d[1]).max(1e-9);
            let d = [d[0] / l, d[1] / l];
            let room = self.way.as_ref().map_or(walker::Room::Neither, |w| {
                self.walker.room_beside(w, feet, None)
            });
            let step = match room {
                walker::Room::Left
                | walker::Room::Back {
                    left: Some(true), ..
                } => [-d[1], d[0]],
                walker::Room::Right
                | walker::Room::Back {
                    left: Some(false), ..
                } => [d[1], -d[0]],
                walker::Room::Out { turn } => {
                    let (sn, cs) = f64::from(turn).to_radians().sin_cos();
                    [d[0] * cs - d[1] * sn, d[0] * sn + d[1] * cs]
                }
                walker::Room::Back { left: None, .. } | walker::Room::Neither => [-d[0], -d[1]],
            };
            let to = [feet[0] + step[0] * 80.0, feet[1] + step[1] * 80.0, feet[2]];
            let _ = writeln!(
                out,
                "{t:.3}\tperson steps aside ({room:?}) toward {:.0},{:.0}",
                to[0], to[1]
            );
            p.phase = Phase::Walking {
                from: feet,
                length: 70.0,
                turn: to,
                aside: true,
            };
            self.heading = Some((to[1] - feet[1]).atan2(to[0] - feet[0]).to_degrees());
            self.walker.push_command(Event {
                t,
                command: Command::Toward(to[0], to[1]),
            });
            return;
        }
        let d = ground(feet, at);
        let bearing = (at[1] - feet[1]).atan2(at[0] - feet[0]).to_degrees();
        // The side the line names from the person's facing now: a flip
        // from the side obeyed, the turn renamed before it was reached, is
        // a cue reversal.
        let side = side_of(feet, self.heading, at);
        if p.renamed
            && matches!(
                (p.last_side, side),
                (Some("left"), "right") | (Some("right"), "left")
            )
        {
            self.counts.borrow_mut()[1] += 1;
            let _ = writeln!(
                out,
                "{t:.3}\tcue reversal: {} then {side}",
                p.last_side.unwrap_or("-")
            );
        }
        p.last_side = Some(side);
        p.renamed = false;
        let aim = p.draw() * Person::AIM;
        let length = (d + p.draw() * Person::STOP).max(16.0);
        let _ = writeln!(
            out,
            "{t:.3}\tperson reads: next turn {d:.0} units at {:.0},{:.0}; faces it {aim:+.0} degrees off, walks {length:.0}; said {side}",
            at[0], at[1]
        );
        p.phase = Phase::Walking {
            from: feet,
            length,
            turn: at,
            aside: false,
        };
        self.heading = Some(bearing + aim);
        self.walker.push_command(Event {
            t,
            command: Command::Face(bearing + aim),
        });
        self.walker.push_command(Event {
            t,
            command: Command::Key(fo4_play::input::Key::Forward, true),
        });
    }

    /// One step of the shut-gate keyed check ([`Follow::shut_keyed`]).
    fn shut_step(&mut self, feet: [f64; 3], t: f64) {
        use fo4_play::input::{Command, Event, Key};
        let Some(mut k) = self.shut_keyed.take() else {
            return;
        };
        let head = self.walker.log.borrow().looks.last().map_or(0.0, |l| l.1);
        let say = |lines: &Rc<RefCell<String>>, text: String| {
            let _ = writeln!(lines.borrow_mut(), "{t:.3}\tshut keyed: {text}");
        };
        if matches!(k.phase, 2..=4) {
            k.track.push(feet);
        }
        match k.phase {
            0 if t >= k.at => {
                self.walker.push_command(Event {
                    t,
                    command: Command::Key(Key::Forward, true),
                });
                say(
                    &self.lines,
                    format!(
                        "W held from feet {:.0},{:.0} facing {head:.0}",
                        feet[0], feet[1]
                    ),
                );
                k.phase = 1;
            }
            1 => {
                let held = self.walker.held();
                let shut = held.and_then(|h| {
                    let src = h.source?;
                    let (door, a, b) = self.walker.live().shut_gap(src)?;
                    (t - h.since >= HELD_SECONDS).then_some((door, a, b))
                });
                if let Some((door, a, b)) = shut {
                    let (sn, cs) = head.to_radians().sin_cos();
                    let way = self.way.clone();
                    let round =
                        self.walker
                            .go_round_with(feet, [cs, sn], None, way.as_deref(), false);
                    let words = round.as_ref().map_or("none".to_string(), |g| g.words());
                    // The line's aim (since the sixty-second round): the
                    // person looks that way first, as told.
                    let aim_turn = round.as_ref().and_then(|g| g.gate).and_then(|g| g.aim);
                    let u = [b[0] - a[0], b[1] - a[1]];
                    let l = u[0].hypot(u[1]).max(1e-9);
                    let n = [-u[1] / l, u[0] / l];
                    let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                    let across = (feet[0] - m[0]) * n[0] + (feet[1] - m[1]) * n[1];
                    say(
                        &self.lines,
                        format!(
                            "held by shut door {} at feet {:.0},{:.0} facing {head:.0}, {across:.0} units off its line; the line says: {words}",
                            fo4_scene::timeline::key_text(&door),
                            feet[0],
                            feet[1]
                        ),
                    );
                    if words.starts_with(walker::GATE_OPEN) {
                        // What the activation key meets (since the
                        // sixty-first round, for the notes).
                        let aim = self.walker.aim().map_or("nothing".to_string(), |h| {
                            format!(
                                "{} at {:.0} units",
                                h.reference
                                    .as_ref()
                                    .map_or("-".to_string(), fo4_scene::timeline::key_text),
                                h.distance
                            )
                        });
                        say(&self.lines, format!("E: the key meets {aim}"));
                        if let Some(turn) = aim_turn {
                            let (h0, p0) = self.walker.looking();
                            let reach = self.walker.options().reach.unwrap_or(0.0);
                            let met = self
                                .walker
                                .ray_toward(h0 + turn, p0, reach)
                                .and_then(|r| r.2)
                                .map_or("nothing".to_string(), |h| {
                                    format!(
                                        "{} at {:.0} units",
                                        h.reference
                                            .as_ref()
                                            .map_or("-".to_string(), fo4_scene::timeline::key_text),
                                        h.distance
                                    )
                                });
                            say(
                                &self.lines,
                                format!("E: as the line says, turned {turn:.0} degrees first (left positive): the key meets {met}"),
                            );
                        }
                        // Where E would meet the gate from here (the
                        // sixty-second round's measurement): the eye, the
                        // look, the gap's ends, what the ray meets farther,
                        // and the facings (pitch as now, and level) whose
                        // ray meets this door within the reach.
                        let reach = self.walker.options().reach.unwrap_or(0.0);
                        let (h0, p0) = self.walker.looking();
                        let text = |h: Option<pick::Hit>| {
                            h.map_or("nothing".to_string(), |h| {
                                format!(
                                    "{} at {:.0}",
                                    h.reference
                                        .as_ref()
                                        .map_or("-".to_string(), fo4_scene::timeline::key_text),
                                    h.distance
                                )
                            })
                        };
                        if let Some((eye, dir, far)) = self.walker.ray_toward(h0, p0, 2000.0) {
                            say(
                                &self.lines,
                                format!(
                                    "E: eye {:.1},{:.1},{:.1} look {h0:.1} pitch {p0:.1} dir {:.3},{:.3},{:.3}; gap {:.1},{:.1},{:.1} to {:.1},{:.1},{:.1}; reach {reach:.0}; within 2000 the ray meets {}",
                                    eye[0], eye[1], eye[2], dir[0], dir[1], dir[2],
                                    a[0], a[1], a[2], b[0], b[1], b[2], text(far)
                                ),
                            );
                        }
                        for pitch in [p0, 0.0] {
                            let meets: Vec<f64> = (-90..=90)
                                .map(|d| h0 + f64::from(d))
                                .filter(|h| {
                                    self.walker.ray_toward(*h, pitch, reach).is_some_and(|r| {
                                        r.2.and_then(|x| x.reference)
                                            .is_some_and(|k| fo4_scene::timeline::norm(&k) == door)
                                    })
                                })
                                .collect();
                            say(
                                &self.lines,
                                format!(
                                    "E: at pitch {pitch:.0} the ray meets the door within {reach:.0} at {} of 181 facings ({})",
                                    meets.len(),
                                    meets
                                        .iter()
                                        .map(|h| format!("{:.0}", h - h0))
                                        .collect::<Vec<_>>()
                                        .join(" ")
                                ),
                            );
                        }
                        k.track.push(feet);
                        // E, then W half a second later (the gate seen
                        // to open), held for `through the gate`'s time.
                        if let Some(turn) = aim_turn {
                            self.walker.push_command(Event {
                                t,
                                command: Command::Turn(turn),
                            });
                        }
                        for command in [Command::Key(Key::Forward, false), Command::Activate] {
                            self.walker.push_command(Event { t, command });
                        }
                        k.gap = Some((a, b, across.signum(), door));
                        k.next = t + 0.5;
                        k.phase = 4;
                    } else {
                        k.phase = 9;
                    }
                } else if t > k.at + 5.0 {
                    say(
                        &self.lines,
                        "no shut gate held within 5 s: fails".to_string(),
                    );
                    k.phase = 9;
                }
            }
            4 if t >= k.next => {
                self.walker.push_command(Event {
                    t,
                    command: Command::Key(Key::Forward, true),
                });
                k.next = t + fo4_play::words::KEYED_THROUGH / self.speed;
                k.phase = 2;
            }
            2 if t >= k.next => {
                self.walker.push_command(Event {
                    t,
                    command: Command::Key(Key::Forward, false),
                });
                k.next = t + 0.5;
                k.phase = 3;
            }
            3 if t >= k.next => {
                if let Some((a, b, s, door)) = k.gap.clone() {
                    let u = [b[0] - a[0], b[1] - a[1]];
                    let l = u[0].hypot(u[1]).max(1e-9);
                    let (u, n) = ([u[0] / l, u[1] / l], [-u[1] / l, u[0] / l]);
                    let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                    let d = [feet[0] - m[0], feet[1] - m[1]];
                    let (along, across) = (d[0] * u[0] + d[1] * u[1], d[0] * n[0] + d[1] * n[1]);
                    let r = 18.0;
                    let open = self
                        .walker
                        .held_door_states()
                        .get(&door)
                        .copied()
                        .map_or("-".to_string(), |o| o.to_string());
                    // Since the sixty-first round the walk passes where it
                    // crosses the gap's line between its ends and ends a
                    // radius past it (round 60 asked where the feet end to
                    // lie between the ends: a walk through the gap at a
                    // slant ended beside the post).
                    let crossed = fo4_play::words::gap_crossing(&k.track, a, b, s);
                    let pass = -s * across >= r && crossed.is_some_and(|c| c.abs() <= l / 2.0);
                    let ended_within = along.abs() <= l / 2.0;
                    say(
                        &self.lines,
                        format!(
                            "after E and W: feet {:.0},{:.0}, along {along:.0} across {across:.0} (began on the {} side), the gap's half {:.0}, crossed its line {}, its box stands {open} (the held doors' reading): {} (round 60's end-point reading: {})",
                            feet[0],
                            feet[1],
                            if s > 0.0 { "positive" } else { "negative" },
                            l / 2.0,
                            crossed.map_or("never".to_string(), |c| format!("at {c:.0} along")),
                            if pass { "passes (far side)" } else { "fails" },
                            if -s * across >= r && ended_within { "passes" } else { "fails" }
                        ),
                    );
                }
                k.phase = 9;
            }
            _ => {}
        }
        self.shut_keyed = Some(k);
    }

    /// The status line the window would show now, from the person's
    /// facing: the held cue with the way round (`hud::held_cue`,
    /// `hud::blocked_with_way` in the window, mirrored here), else the
    /// objective aid's line (`fo4_play::words::route_line_door`).
    fn status_line(
        &mut self,
        space: &fo4_plugin::FormKey,
        feet: [f64; 3],
        t: f64,
        facing: f64,
    ) -> String {
        use fo4_play::objective::Aim;
        let heading = Some(facing);
        // As the window since the fifty-sixth round
        // (`play_turn_passed_cut_v1`): a next turn walked past is cut.
        if let Some(cut) = self
            .way
            .as_ref()
            .and_then(|w| self.walker.cut_passed_turn(w, feet, facing))
        {
            let n = route::next_turn(&cut, feet);
            let _ = writeln!(
                self.lines.borrow_mut(),
                "{t:.3}\tturn passed: cut at feet {:.0},{:.0}, next turn now {}",
                feet[0],
                feet[1],
                n.map_or("-".to_string(), |n| format!(
                    "{:.0},{:.0} ({:.0} units)",
                    n.at[0],
                    n.at[1],
                    ground(feet, n.at)
                ))
            );
            self.way = Some(cut);
        }
        let way = self.way.as_ref().map(|p| route::Way {
            points: p.clone(),
            length: 0.0,
            cells: 0,
            meshes: 0,
            triangles: 0,
            expanded: 0,
            snapped: [0.0; 2],
            crossings: self.crossings.clone(),
            narrows: self.narrows.clone(),
            narrow_half: self.narrow_half.clone(),
        });
        let said = match (self.hold_said.as_ref(), self.way.as_ref()) {
            (Some(h), Some(w)) => h
                .left(space, w, feet)
                .filter(|l| *l <= fo4_play::words::HOLD_SAID_WITHIN)
                .map(|left| walker::WayCheck {
                    checked: left,
                    whole: false,
                    refused: Some((h.at, None, None)),
                    wall: None,
                    room: h.side.or(Some(walker::Room::Neither)),
                    rewalk: None,
                }),
            _ => None,
        };
        let check = said.or_else(|| self.shown_check.clone());
        let aim = Aim::Target(self.to);
        // As the window since the forty-eighth round: the opening's way
        // behind said as a facing instruction, and the drop words about the
        // next turn.
        let opening = !self.no_opening && t >= self.after && self.opening.stands(feet, heading);
        let line = match way {
            Some(w) => {
                let no_edges = self.no_edges;
                let walker = &self.walker;
                let cache = &mut self.edge_cache;
                // As the window since the fifty-ninth round.
                cache.set_literal(walker.options().drop_literal);
                let l = fo4_play::words::route_line_opening(
                    feet,
                    heading,
                    &aim,
                    Some(&Ok(w.clone())),
                    check.as_ref(),
                    false,
                    opening,
                    |h, at, last| {
                        (!no_edges).then(|| {
                            cache.get(feet, h, at, last, |f, hh, u| {
                                walker.keys_fall(f, hh, u) == Some(true)
                            })
                        })
                    },
                );
                // As the window since the fifty-eighth round.
                fo4_play::words::aid_words(
                    l,
                    walker.options(),
                    feet,
                    heading,
                    Some(&w),
                    self.way_changed,
                    t,
                )
            }
            None => fo4_play::words::aim_line(feet, heading, &aim),
        };
        // As the window since the forty-ninth round (`--play-guide`): the
        // guided way's words.
        let line = match &self.guide {
            Some(g) => g.line(feet, &line),
            None => line,
        };
        // The held cue (`hud::held_cue`): after half a second held, kept up
        // to 8 s after while the feet stay within 60 units (8 before the
        // forty-seventh round).
        let held = self.walker.held();
        let status = match held.filter(|h| t - h.since >= HELD_SECONDS) {
            Some(h) => {
                let s = match h.top {
                    _ if h.edge => "blocked - no ground beyond".to_string(),
                    Some(top) if top <= 36.0 => "blocked - low obstacle".to_string(),
                    _ => "blocked".to_string(),
                };
                self.held_kept = Some((s.clone(), h.toward, feet, t));
                Some((s, h.toward))
            }
            None => match self.held_kept.clone() {
                Some((s, toward, at, since)) if t - since < 8.0 && ground(at, feet) <= 60.0 => {
                    Some((s, toward))
                }
                _ => {
                    self.held_kept = None;
                    None
                }
            },
        };
        let points = self.way.clone();
        let walker = &self.walker;
        let go = fo4_play::words::go_round_kept(
            &mut self.go_kept,
            held,
            feet,
            heading,
            t,
            HELD_SECONDS,
            |f, d, prefer, no_back| walker.go_round_with(f, d, prefer, points.as_deref(), no_back),
        );
        // A block met again: the new way asked after it, or none (as the
        // window since the fifty-second round).
        let go = match (self.blocked_again.again, self.again_asked) {
            (Some((_, _, back)), true) => Some(fo4_play::words::blocked_again_words(
                Some(&line),
                ground(feet, back),
            )),
            _ => go,
        };
        let Some((s, toward)) = status else {
            return line;
        };
        let side = toward.map(|d| {
            let rel = (d[1].atan2(d[0]).to_degrees() - facing + 180.0).rem_euclid(360.0) - 180.0;
            match rel {
                r if r.abs() <= 30.0 => "ahead",
                r if (30.0..=135.0).contains(&r) => "at your left",
                r if (-135.0..=-30.0).contains(&r) => "at your right",
                _ => "behind you",
            }
        });
        let cue = match side {
            Some(_) if s.ends_with("no ground beyond") => s,
            Some(side) if s == "blocked" => format!("blocked - {side}"),
            Some(side) => format!("{s} {side}"),
            None => s,
        };
        blocked_with_way(cue, Some(&line), go.as_deref())
    }

    /// The sloppy person: reads the status line when due, plans from its
    /// words, and presses the keys.
    fn sloppy_step(&mut self, space: &fo4_plugin::FormKey, feet: [f64; 3], t: f64) {
        let Some(mut p) = self.sloppy.take() else {
            return;
        };
        if p.next_read < 0.0 {
            // The first read: the facing the walker has now.
            p.facing = self.walker.log.borrow().looks.last().map_or(0.0, |l| l.1);
            p.next_read = t;
            p.last_t = t;
        }
        let dt = (t - p.last_t).max(0.0);
        p.last_t = t;
        if p.pressing {
            p.walked += dt;
            p.walk_left -= dt;
        }
        self.heading = Some(p.facing);
        // The window's line as it stands at each of its frames (its held
        // cue and way round kept between them), read only when due.
        let line = self.status_line(space, feet, t, p.facing);
        let busy = matches!(p.doing, Some((Step::Turn(_) | Step::Back(_), _)));
        if t >= p.next_read && !busy {
            p.next_read = t + 2.0 + 2.0 * p.unit();
            let r = fo4_play::words::reading(&line);
            p.reads += 1;
            if line.contains("turn back") {
                p.turn_backs += 1;
            }
            let mut out = self.lines.borrow_mut();
            if let Some(side) = r.side {
                if let Some((prev, at)) = p.last_side {
                    if prev != side && ground(at, feet) < 300.0 {
                        p.flips += 1;
                        let _ = writeln!(
                            out,
                            "{t:.3}\tsloppy flip: {} then {} within {:.0} units",
                            if prev { "left" } else { "right" },
                            if side { "left" } else { "right" },
                            ground(at, feet)
                        );
                    }
                }
                p.last_side = Some((side, feet));
            }
            let walking = matches!(p.doing, Some((Step::Walk(..), _)));
            let straight = (r.turn / Sloppy::LOOK_STEP).round() == 0.0
                && !(r.drops.left ^ r.drops.right)
                && r.back <= 0.0
                && r.aside.is_none()
                && r.walk > 0.0;
            let busy_with = p.doing.is_some() || !p.steps.is_empty();
            let what = if busy_with && line == p.planned {
                // The same words: what they said goes on.
                "the same words, goes on".to_string()
            } else if walking && straight {
                // Still the way it walks: the distance read again.
                p.walk_left = r.walk * (1.0 + p.over) / self.speed;
                p.then = p.steps_of(r.then);
                "walks on".to_string()
            } else {
                if p.pressing {
                    self.walker.push_command(Event {
                        t,
                        command: Command::Key(fo4_play::input::Key::Forward, false),
                    });
                    p.pressing = false;
                }
                p.doing = None;
                let plan = p.plan(&r, self.speed);
                p.planned = line.clone();
                let w = format!("{plan:?}");
                p.steps = plan.into();
                w
            };
            let _ = writeln!(
                out,
                "{t:.3}\tsloppy reads: {line} | feet {:.0},{:.0},{:.0} facing {:.0} | {what}",
                feet[0],
                feet[1],
                feet[2],
                p.facing.rem_euclid(360.0)
            );
        }
        // The steps under way.
        loop {
            match p.doing {
                None => {
                    let Some(s) = p.steps.pop_front() else {
                        break;
                    };
                    match s {
                        Step::Turn(d) => {
                            p.facing += d;
                            let until = t + d.abs() / Sloppy::ARROW_RATE;
                            self.walker.push_command(Event {
                                t: until,
                                command: Command::Face(p.facing.rem_euclid(360.0)),
                            });
                            p.doing = Some((s, until));
                        }
                        Step::Back(secs) => {
                            self.walker.push_command(Event {
                                t,
                                command: Command::Key(fo4_play::input::Key::Back, true),
                            });
                            p.doing = Some((s, t + secs));
                        }
                        Step::Walk(secs, then) => {
                            p.walk_left = secs;
                            p.then = then;
                            p.pause_until = t;
                            p.doing = Some((s, f64::INFINITY));
                        }
                    }
                }
                Some((Step::Turn(_), until)) => {
                    if t + 1e-9 < until {
                        break;
                    }
                    self.heading = Some(p.facing);
                    p.doing = None;
                }
                Some((Step::Back(_), until)) => {
                    if t + 1e-9 < until {
                        break;
                    }
                    self.walker.push_command(Event {
                        t,
                        command: Command::Key(fo4_play::input::Key::Back, false),
                    });
                    p.doing = None;
                }
                Some((Step::Walk(..), _)) => {
                    if p.walk_left <= 0.0 {
                        if p.pressing {
                            self.walker.push_command(Event {
                                t,
                                command: Command::Key(fo4_play::input::Key::Forward, false),
                            });
                            p.pressing = false;
                        }
                        p.doing = None;
                        if p.then != 0.0 {
                            p.steps.push_front(Step::Turn(p.then));
                            p.then = 0.0;
                        }
                        continue;
                    }
                    if p.pressing && t + 1e-9 >= p.press_end {
                        self.walker.push_command(Event {
                            t,
                            command: Command::Key(fo4_play::input::Key::Forward, false),
                        });
                        p.pressing = false;
                        p.pause_until = t + 0.1 + 0.3 * p.unit();
                    }
                    if !p.pressing && t + 1e-9 >= p.pause_until {
                        let press = (0.5 + 5.5 * p.unit()).min(p.walk_left).max(0.1);
                        p.press_end = t + press;
                        p.pressing = true;
                        self.walker.push_command(Event {
                            t,
                            command: Command::Key(fo4_play::input::Key::Forward, true),
                        });
                    }
                    break;
                }
            }
        }
        *self.sloppy_counts.borrow_mut() = Some((p.reads, p.turn_backs, p.flips, p.walked));
        self.sloppy = Some(p);
    }

    /// `FO4_ROUTE_WALK_RECORD=1`: the line's next turn (its side from the
    /// record's facing, `turn back` when behind) and hold words, a line at
    /// each change of side or words or of 100 units.
    fn read_line(&mut self, feet: [f64; 3], t: f64) {
        let Some(nt) = self
            .way
            .as_ref()
            .and_then(|w| route::next_turn_with(w, feet, !self.round40))
        else {
            return;
        };
        let side = side_of(feet, self.heading, nt.at);
        let back = if side == "behind" { "turn back, " } else { "" };
        // Each change of the turn's place, for telling a way that turned
        // from a side that flipped for the same turn.
        if self.turn_said != Some(nt.at) {
            let _ = writeln!(
                self.lines.borrow_mut(),
                "{t:.3}\tturn: {:.0},{:.0} (feet {:.0},{:.0})",
                nt.at[0],
                nt.at[1],
                feet[0],
                feet[1]
            );
            self.turn_said = Some(nt.at);
        }
        // As the window since the forty-third round: a hold said that comes
        // no later along the way than the next turn is said alone.
        let hold_first = !self.round40
            && !self.said.is_empty()
            && match (self.hold_said.as_ref(), self.way.as_ref()) {
                (Some(h), Some(w)) => route::hold_comes_first(w, feet, h.at),
                _ => false,
            };
        let line = if hold_first {
            self.said.clone()
        } else if !self.round40 {
            // As the window since the forty-fifth round: water the way
            // crosses before the turn said first.
            let w = route::Way {
                points: self.way.clone().unwrap_or_default(),
                length: 0.0,
                cells: 0,
                meshes: 0,
                triangles: 0,
                expanded: 0,
                snapped: [0.0; 2],
                crossings: self.crossings.clone(),
                narrows: self.narrows.clone(),
                narrow_half: self.narrow_half.clone(),
            };
            let cross = match route::crossing_ahead(
                &w,
                feet,
                route::CROSSING_SAID_WITHIN.min(ground(feet, nt.at)),
            ) {
                Some((_, l)) if l < 1.0 => "cross the water here, then ".to_string(),
                Some((at, l)) => format!(
                    "cross the water {:.0} units {}, then ",
                    (l / 100.0).round() * 100.0,
                    side_of(feet, self.heading, at)
                ),
                None => String::new(),
            };
            format!(
                "{cross}{back}next turn {:.0} units {side}{}",
                (ground(feet, nt.at) / 100.0).round() * 100.0,
                if nt.last { " (the aimed point)" } else { "" },
            )
        } else {
            format!(
                "{back}next turn {:.0} units {side}{}{}",
                (ground(feet, nt.at) / 100.0).round() * 100.0,
                if nt.last { " (the aimed point)" } else { "" },
                if self.said.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", self.said)
                }
            )
        };
        if line != self.line {
            let _ = writeln!(self.lines.borrow_mut(), "{t:.3}\tline: {line}");
            self.line = line;
        }
    }

    /// The hold words the window's line says now (`play::hold_kept`): the
    /// held place counted along the shown way while ahead of the feet, a
    /// line at each change of ten units or of side; gone once passed.
    fn say_hold(&mut self, space: &fo4_plugin::FormKey, feet: [f64; 3], t: f64) {
        let left = match (self.hold_said.as_ref(), self.way.as_ref()) {
            (Some(h), Some(w)) => h.left(space, w, feet).filter(|l| *l <= 600.0),
            _ => None,
        };
        let words = match (left, self.hold_said.as_ref()) {
            (Some(l), Some(h)) => {
                let side = h
                    .side
                    .and_then(|r| r.words())
                    .map(|w| format!(", {w}"))
                    .unwrap_or_default();
                // As the window since the forty-fourth round: where the
                // place lies from the facing.
                let at_side = match side_of(feet, self.heading, h.at) {
                    "left" => "to the left",
                    "right" => "to the right",
                    "behind" => "behind you",
                    _ => "ahead",
                };
                format!(
                    "held {:.0} units {at_side}{side}",
                    (l / 10.0).round() * 10.0
                )
            }
            _ => {
                self.hold_said = None;
                String::new()
            }
        };
        if words != self.said {
            let _ = writeln!(
                self.lines.borrow_mut(),
                "{t:.3}\tsaid: {}",
                if words.is_empty() {
                    "(no hold)"
                } else {
                    &words
                }
            );
            if words.contains("turn back") {
                self.counts.borrow_mut()[0] += 1;
            }
            self.said = words;
        }
    }

    /// The search, the settling and the check as the window does them,
    /// searched again round refused places; the way shown kept.
    fn search(&mut self, run: &View<'_, '_>, feet: [f64; 3], space: &fo4_plugin::FormKey, t: f64) {
        let mut out = self.lines.borrow_mut();
        self.asked_from = Some(feet);
        // As the window since the fortieth round: each request searches
        // round its own refused places; since the forty-first round also
        // round the session's in this space.
        if !self.no_keep {
            self.avoid.clear();
        }
        let session = if self.round40 {
            Vec::new()
        } else {
            self.refused.of(space)
        };
        let held_now = self.walker.held().is_some();
        let b = Budget::new(run.store.limits.max_memory);
        let mut retries = 0;
        let mut tried = Vec::new();
        // As the window since the fifty-third round: the doors it draws as
        // stored whatever their state are left out too.
        let still: Vec<[f64; 3]> = self.walker.live().drawn_still().values().copied().collect();
        for (k, at) in self.walker.live().drawn_still() {
            if self.still_said.insert(k.clone()) {
                let _ = writeln!(
                    out,
                    "{t:.3}\tstill: door {} drawn as stored whatever its state, left out of the ways at {:.0},{:.0},{:.0}",
                    fo4_scene::timeline::key_text(k),
                    at[0],
                    at[1],
                    at[2]
                );
            }
        }
        for _ in 0..=4 {
            let mut avoid = session.clone();
            avoid.extend_from_slice(&still);
            avoid.extend_from_slice(&self.avoid);
            let ask = route::Ask {
                space: space.clone(),
                from: feet,
                to: self.to,
                avoid,
                wet: route::WATER_WEIGHT,
                off_road: self.off_road,
                ahead: None,
                after_return: false,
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
                                "refused {:.0} units on at {:.0},{:.0},{:.0} ({why:?}, {})",
                                c.checked,
                                at[0],
                                at[1],
                                at[2],
                                by.as_ref()
                                    .map_or("-".into(), fo4_scene::timeline::key_text)
                            ),
                            None if c.whole => "checked whole".into(),
                            None => format!("checked {:.0} units ahead", c.checked),
                        },
                        None => "not checked".into(),
                    };
                    let via = ask
                        .ahead
                        .filter(|a| w.points.get(1).is_some_and(|p| ground(*p, *a) < 64.0))
                        .map_or("", |_| " (the way ahead)");
                    let _ = writeln!(
                        out,
                        "{t:.3}\tfeet {:.0},{:.0},{:.0}\tway {:.0} units{via}, {} corners\t{said}\tsettled {} moved, {} crowded, {} loops\tnear a solid {near:.0} of {all:.0} units",
                        feet[0],
                        feet[1],
                        feet[2],
                        w.length,
                        w.points.len().saturating_sub(2),
                        settled.moved,
                        settled.crowded,
                        settled.loops
                    );
                    // Since the fifty-sixth round (for the notes): the
                    // first leg walked again after its straight walk slid.
                    if let Some(rw) = check.as_ref().and_then(|c| c.rewalk.as_ref()) {
                        let pts = |v: &[[f64; 3]]| {
                            v.iter()
                                .map(|p| format!("{:.0},{:.0}", p[0], p[1]))
                                .collect::<Vec<_>>()
                                .join(" ")
                        };
                        let _ = writeln!(
                            out,
                            "{t:.3}\trewalk: slid at {:.0},{:.0} ({:.0} from the feet), corners {} to {}, walked {}, bends {}",
                            rw.slid[0],
                            rw.slid[1],
                            ground(rw.slid, feet),
                            rw.from,
                            rw.to,
                            pts(&rw.walked),
                            if rw.bends.is_empty() { "none".to_string() } else { pts(&rw.bends) }
                        );
                    }
                    if self.dump {
                        for p in &w.points {
                            let _ = writeln!(out, "\tpoint {:.0} {:.0} {:.0}", p[0], p[1], p[2]);
                        }
                        // A leg refused as too far: the copy traced on from
                        // where it stopped toward the next corner.
                        if let Some((at, Some(fo4_walk::controller::ProbeStop::TooFar), _)) =
                            check.as_ref().and_then(|c| c.refused.clone())
                        {
                            // The corner ending the leg nearest the place.
                            let next = w
                                .points
                                .windows(2)
                                .min_by(|a, b| seg_dist(at, a).total_cmp(&seg_dist(at, b)))
                                .map(|s| s[1]);
                            if let Some(to) =
                                next.and_then(|n| self.walker.trace_leg(at, n, 120).map(|t| (n, t)))
                            {
                                let (n, tr) = to;
                                let _ = writeln!(
                                    out,
                                    "\ttrace toward {:.0},{:.0},{:.0}",
                                    n[0], n[1], n[2]
                                );
                                for (k, (f, g, bl)) in
                                    tr.iter().enumerate().filter(|(k, _)| k % 6 == 0)
                                {
                                    let _ = writeln!(out, "\t  tick {k} feet {:.1},{:.1},{:.1} grounded {g} blocked {bl}", f[0], f[1], f[2]);
                                }
                            }
                        }
                        // A leg refused at a slide (since the fifty-second
                        // round, for the notes): the wall's side and the
                        // copy traced along the leg nearest the place from
                        // its first corner.
                        if let Some((at, Some(fo4_walk::controller::ProbeStop::Slid), _)) =
                            check.as_ref().and_then(|c| c.refused.clone())
                        {
                            if let Some(seg) = w
                                .points
                                .windows(2)
                                .min_by(|a, b| seg_dist(at, a).total_cmp(&seg_dist(at, b)))
                            {
                                let (a, b) = (seg[0], seg[1]);
                                let wall = check.as_ref().and_then(|c| c.wall);
                                let _ = writeln!(
                                    out,
                                    "\tslid leg {:.0},{:.0},{:.0} to {:.0},{:.0},{:.0}, the copy stopped at {:.0},{:.0},{:.0}, wall normal {}",
                                    a[0], a[1], a[2], b[0], b[1], b[2], at[0], at[1], at[2],
                                    wall.map_or("-".to_string(), |n| format!("{:.2},{:.2},{:.2}", n[0], n[1], n[2]))
                                );
                                // The leg the copy walked last from where it got.
                                let legs = self
                                    .walker
                                    .walk_path_trace(feet, &w.points[1..])
                                    .unwrap_or_default();
                                let (start, b) = match legs.len() {
                                    n if n >= 2 => (legs[n - 2].0, w.points[n]),
                                    _ => (feet, w.points[1]),
                                };
                                let _ = writeln!(out, "\t  traced leg from {:.0},{:.0},{:.0} to {:.0},{:.0},{:.0} ({} legs walked)", start[0], start[1], start[2], b[0], b[1], b[2], legs.len());
                                if let Some(tr) = self.walker.trace_leg(start, b, 160) {
                                    for (k, (f, g, bl)) in
                                        tr.iter().enumerate().filter(|(k, _)| k % 2 == 0)
                                    {
                                        let _ = writeln!(out, "\t  copy tick {k} feet {:.1},{:.1},{:.1} grounded {g} blocked {bl}", f[0], f[1], f[2]);
                                    }
                                }
                            }
                        }
                        // A leg refused as a drop (since the fifty-first
                        // round, for the notes): the ground under the leg
                        // nearest the place every 16 units (the highest
                        // surface below 300 units above the leg, and whose
                        // collision it is), then the copy traced along the
                        // leg from its first corner set on that ground.
                        if let Some((at, Some(fo4_walk::controller::ProbeStop::Dropped), _)) =
                            check.as_ref().and_then(|c| c.refused.clone())
                        {
                            if let Some(seg) = w
                                .points
                                .windows(2)
                                .min_by(|a, b| seg_dist(at, a).total_cmp(&seg_dist(at, b)))
                            {
                                let (a, b) = (seg[0], seg[1]);
                                let len = ground(a, b);
                                let _ = writeln!(
                                    out,
                                    "\tdrop leg {:.0},{:.0},{:.0} to {:.0},{:.0},{:.0} ({len:.0} units), the copy stopped at {:.0},{:.0},{:.0}",
                                    a[0], a[1], a[2], b[0], b[1], b[2], at[0], at[1], at[2]
                                );
                                let mut u = 0.0;
                                while u <= len {
                                    let f = if len > 0.0 { u / len } else { 0.0 };
                                    let p = [
                                        a[0] + (b[0] - a[0]) * f,
                                        a[1] + (b[1] - a[1]) * f,
                                        a[2] + (b[2] - a[2]) * f,
                                    ];
                                    let g = self.walker.ground_reference_below([
                                        p[0],
                                        p[1],
                                        p[2] + 300.0,
                                    ]);
                                    let _ = writeln!(
                                        out,
                                        "\t  under {u:.0} at {:.0},{:.0} way z {:.0} ground {}",
                                        p[0],
                                        p[1],
                                        p[2],
                                        g.map_or("-".to_string(), |(z, k)| format!(
                                            "{z:.0} {}",
                                            k.map_or("terrain or box".to_string(), |k| format!(
                                                "{}:{:08X}",
                                                k.plugin, k.object_id
                                            ))
                                        ))
                                    );
                                    u += 16.0;
                                }
                                let start = self
                                    .walker
                                    .ground_below([a[0], a[1], a[2] + 64.0])
                                    .map_or(a, |(z, _)| [a[0], a[1], z]);
                                if let Some(tr) = self.walker.trace_leg(start, b, 400) {
                                    for (k, (f, g, bl)) in
                                        tr.iter().enumerate().filter(|(k, _)| k % 4 == 0)
                                    {
                                        let _ = writeln!(out, "\t  copy tick {k} feet {:.1},{:.1},{:.1} grounded {g} blocked {bl}", f[0], f[1], f[2]);
                                    }
                                }
                            }
                        }
                    }
                    if check.as_ref().is_some_and(|c| c.refused.is_none()) {
                        self.shown.borrow_mut().push((near, all));
                    }
                    let mut shown = w.points.clone();
                    let mut shown_crossings = w.crossings.clone();
                    // As the window (`play::detour_instead`): a way round
                    // refused places more than twice the shortest refused
                    // one is not shown; that one is.
                    if !self.no_keep && check.as_ref().is_some_and(|c| c.refused.is_none()) {
                        if let Some((i, s)) = tried
                            .iter()
                            .enumerate()
                            .map(|(i, x): (usize, &(route::Way, walker::WayCheck))| (i, x.0.length))
                            .min_by(|a, b| a.1.total_cmp(&b.1))
                        {
                            if w.length > 2.0 * s {
                                let _ = writeln!(
                                    out,
                                    "{t:.3}\tthe way round, {:.0} units, is more than twice the refused one of {s:.0}: that one shown",
                                    w.length
                                );
                                shown = tried[i].0.points.clone();
                            }
                        }
                    }
                    let mut shown_check = check.clone();
                    if let Some((at, _, by)) = check.as_ref().and_then(|c| c.refused.clone()) {
                        if let Some(c) = &check {
                            tried.push((w.clone(), c.clone()));
                        }
                        // As the window (`play::ROUTE_REFUSED_AT_FEET`): a
                        // hold at the feet is said, not searched round.
                        let slid_at_feet = check.as_ref().is_some_and(|c| {
                            c.checked <= 64.0
                                && matches!(
                                    c.refused,
                                    Some((_, Some(fo4_walk::controller::ProbeStop::Slid), _))
                                )
                        });
                        if retries < 4 && !slid_at_feet {
                            retries += 1;
                            self.avoid.push(at);
                            if self.avoid.len() > 16 {
                                self.avoid.remove(0);
                            }
                            if !self.round40 && route::refused_kept(run.store, by.as_ref()) {
                                self.refused.remember(space, at);
                            }
                            continue;
                        }
                        // Out of searches, every way refused: as the
                        // window, the one held nearest the goal.
                        if !self.last_refused {
                            if let Some((b, c)) = walker::best_refused(&mut tried) {
                                let _ = writeln!(
                                    out,
                                    "{t:.3}\tshown: of the refused ways the one of {:.0} units held {:.0} units on",
                                    b.length, c.checked
                                );
                                shown = b.points;
                                shown_crossings = b.crossings;
                                shown_check = Some(c);
                            }
                        }
                    }
                    // As the window since the forty-first round: a newer
                    // answer asked as the walker walked on, not shorter,
                    // leaves the shown way (when its check passed).
                    let stays = !self.round40
                        && !self.shown_refused
                        && !held_now
                        && self.way.as_ref().is_some_and(|old| {
                            let new_refused =
                                shown_check.as_ref().is_some_and(|c| c.refused.is_some());
                            // Over an all-refused request only a shown way
                            // whose check passes again from the feet (as the
                            // window, a step of 1500 units).
                            (route::keeps_shown_over(old, &shown, feet, new_refused)
                                && (!new_refused
                                    || self
                                        .walker
                                        .check_way(old, 1500.0)
                                        .is_some_and(|c| c.refused.is_none())))
                                // As the window since the forty-sixth round:
                                // farther off it, while its rest walks.
                                || (!new_refused
                                    && route::keeps_shown_far(old, &shown, feet)
                                    && self
                                        .walker
                                        .check_way(&route::rest_from(old, feet), 1500.0)
                                        .is_some_and(|c| c.refused.is_none()))
                        });
                    // As the window since the forty-ninth round: of a
                    // refused shown way and a newer answer whose ways were
                    // all refused, the shorter stays.
                    // Not while held (the fork's sloppy person, held at the
                    // refused place itself, read `held 3 units ahead, pass it
                    // on the left` for the rest of its walk).
                    let refused_pair = !self.round40
                        && !self.no_keep
                        && !held_now
                        && self.shown_refused
                        && shown_check.as_ref().is_some_and(|c| c.refused.is_some())
                        && self
                            .way
                            .as_ref()
                            .is_some_and(|old| route::keeps_refused_shown(old, &shown, feet));
                    // Over a newer way the check passes, much longer, while
                    // the shown way's hold is far on.
                    let far_stays = !self.round40
                        && !self.no_keep
                        && self.shown_refused
                        && shown_check.as_ref().is_some_and(|c| c.refused.is_none())
                        && match (
                            self.way.as_ref(),
                            self.shown_check.as_ref().and_then(|c| c.refused.as_ref()),
                        ) {
                            (Some(old), Some((at, _, _))) => {
                                route::keeps_refused_far(old, &shown, feet, *at)
                            }
                            _ => false,
                        };
                    // Turning back to it only while the newer is not much
                    // longer.
                    let refused_stays = far_stays
                        || (refused_pair
                            && self
                                .way
                                .as_ref()
                                .is_some_and(|old| route::much_longer(old, &shown, feet)));
                    // As the window since the forty-seventh round: a shown
                    // way that turns back from the facing gives way to a
                    // newer one that does not.
                    let facing_point = self.heading.map(|h| {
                        let (sn, cs) = h.to_radians().sin_cos();
                        [feet[0] + cs, feet[1] + sn, feet[2]]
                    });
                    let ahead_now = !self.round40
                        && facing_point.is_some_and(|f| {
                            self.way
                                .as_ref()
                                .is_some_and(|old| route::turns_back(old, feet, f))
                                && !route::turns_back(&shown, feet, f)
                        });
                    let stays = ((stays || refused_pair) && !ahead_now) || refused_stays;
                    let ahead_now = ahead_now && !refused_stays;
                    // As the window: a newer way that turns back while the
                    // shown leg walks is not taken.
                    if stays {
                        let _ = writeln!(out, "{t:.3}\tthe shown way stays");
                        // As the window since the forty-sixth round: its
                        // narrow stretches looked for again (more of the
                        // walking world is loaded as the walker goes on).
                        if let Some(w) = self.way.as_ref() {
                            self.narrows = self.walker.narrows_from(w, feet, 6000.0);
                            // `FO4_ROUTE_WALK_DUMP=1` (since the fifty-eighth
                            // round): the narrow stretches of the way that
                            // stays, as looked for again.
                            if self.dump {
                                for n in &self.narrows {
                                    let _ = writeln!(
                                        out,
                                        "{t:.3}\tnarrow kept: {:.0},{:.0} to {:.0},{:.0}",
                                        n[0][0], n[0][1], n[1][0], n[1][1]
                                    );
                                }
                            }
                            self.narrow_half = self.walker.narrow_halves(w, &self.narrows);
                            // `FO4_ROUTE_WALK_ACROSS=2` (measurement only,
                            // since the fifty-first round): the profile of
                            // the way that stays too.
                            if std::env::var("FO4_ROUTE_WALK_ACROSS").is_ok_and(|v| v == "2") {
                                across_profile_near(&mut out, &self.walker, w, t, Some(feet));
                            }
                        }
                    } else if !self.no_keep
                        && !ahead_now
                        && self
                            .way
                            .as_ref()
                            .is_some_and(|old| self.walker.keeps_leg(old, &shown))
                    {
                        let _ =
                            writeln!(out, "{t:.3}\tthe shown leg kept (the newer way turns back)");
                    } else {
                        // Why the shown way gave way (since the forty-sixth
                        // round, for the notes).
                        if let Some(old) = self.way.as_ref() {
                            let (o, n) =
                                (route::next_turn(old, feet), route::next_turn(&shown, feet));
                            let _ = writeln!(
                                out,
                                "{t:.3}\tthe shown way gives way: off it {:.0}, its rest {:.0}, the newer {:.0}{}{}",
                                route::off_way(old, feet),
                                o.map_or(f64::NAN, |x| x.left),
                                n.map_or(f64::NAN, |x| x.left),
                                if self.shown_refused { ", shown refused" } else { "" },
                                if held_now { ", held" } else { "" }
                            );
                            // As the window since the fifty-eighth round
                            // (`play_way_changed_said_v1`): why, in a word.
                            self.way_changed = if self.shown_refused || held_now {
                                Some(fo4_play::words::WAY_CLOSED)
                            } else if route::off_way(old, feet) > route::KEEP_OFF_WAY {
                                Some(fo4_play::words::WAY_OFF)
                            } else {
                                None
                            }
                            .map(|why| (t, feet, why));
                        }
                        self.narrows = self.walker.narrows_from(&shown, feet, 6000.0);
                        self.narrow_half = self.walker.narrow_halves(&shown, &self.narrows);
                        // `FO4_ROUTE_WALK_ACROSS=1` (measurement only): the
                        // ground under the way and 64, 128 and 192 units to
                        // either side, every 32 units of its first 3000.
                        if std::env::var("FO4_ROUTE_WALK_ACROSS")
                            .is_ok_and(|v| v == "1" || v == "2")
                        {
                            across_profile(&mut out, &self.walker, &shown, t);
                        }
                        if !self.narrows.is_empty() {
                            let _ = writeln!(
                                out,
                                "{t:.3}\tnarrow: {}",
                                self.narrows
                                    .iter()
                                    .map(|[a, z]| format!(
                                        "{:.0},{:.0} to {:.0},{:.0}",
                                        a[0], a[1], z[0], z[1]
                                    ))
                                    .collect::<Vec<_>>()
                                    .join("; ")
                            );
                            // Since the forty-ninth round, for the notes: what
                            // stands under each stretch's middle and how low
                            // the ground lies across it.
                            for [a, z] in &self.narrows {
                                let m = [
                                    (a[0] + z[0]) / 2.0,
                                    (a[1] + z[1]) / 2.0,
                                    (a[2] + z[2]) / 2.0 + 16.0,
                                ];
                                let d = {
                                    let v = [z[0] - a[0], z[1] - a[1]];
                                    let l = v[0].hypot(v[1]).max(1e-6);
                                    [-v[1] / l, v[0] / l]
                                };
                                let under = self.walker.ground_reference_below(m);
                                let across: Vec<String> =
                                    [-192.0, -128.0, -64.0, 64.0, 128.0, 192.0]
                                        .iter()
                                        .map(|o| {
                                            self.walker
                                                .ground_below([
                                                    m[0] + d[0] * o,
                                                    m[1] + d[1] * o,
                                                    m[2] + 400.0,
                                                ])
                                                .map_or("-".to_string(), |(h, _)| {
                                                    format!("{:.0}", h - m[2] + 16.0)
                                                })
                                        })
                                        .collect();
                                let _ = writeln!(
                                    out,
                                    "{t:.3}\tnarrow at {:.0},{:.0}: under {:?}, across -192..192 {}",
                                    m[0],
                                    m[1],
                                    under.map(|(h, k)| (h.round(), k.map(|k| fo4_scene::timeline::key_text(&k)))),
                                    across.join(" ")
                                );
                            }
                        }
                        self.way = Some(shown);
                        self.crossings = shown_crossings;
                        self.shown_check = shown_check.clone();
                        self.shown_refused =
                            shown_check.as_ref().is_some_and(|c| c.refused.is_some());
                        // The hold the line says with this way: near enough,
                        // with the side a walk round finds.
                        if let (Some(c), Some(w)) = (shown_check.as_ref(), self.way.as_ref()) {
                            if let Some((at, _, _)) = c.refused.clone() {
                                if route::along(w, feet, at) <= 600.0 {
                                    let room = self.walker.room_beside(w, at, None);
                                    if self.room_trace {
                                        trace_room(&mut out, &self.walker, w, feet, at, t);
                                    }
                                    self.hold_said = Some(route::HoldSaid {
                                        space: space.clone(),
                                        at,
                                        side: Some(room),
                                    });
                                    // As the window (its check keeps the room
                                    // found, `c.room`): the shown check says
                                    // it too once the place said is passed
                                    // (mirrored since the forty-seventh round;
                                    // before, `held 0 units ahead` with no side).
                                    if let Some(c) = self.shown_check.as_mut() {
                                        c.room = Some(room);
                                    }
                                    if self.round40 && room == walker::Room::Neither {
                                        self.counts.borrow_mut()[0] += 1;
                                        let _ = writeln!(
                                            out,
                                            "{t:.3}\tsaid: held {:.0} units ahead, turn back",
                                            route::along(w, feet, at)
                                        );
                                    }
                                }
                            }
                        }
                    }
                    // The line this way gives: a next turn behind the
                    // walker's facing is the window's `turn back`.
                    if let Some(nt) = self
                        .way
                        .as_ref()
                        .and_then(|w| route::next_turn_with(w, feet, !self.round40))
                    {
                        if behind(feet, self.heading, nt.at) {
                            *self.reversals.borrow_mut() += 1;
                            let _ = writeln!(
                                out,
                                "{t:.3}\treversal: next turn {:.0} units behind the facing at {:.0},{:.0}{}",
                                ground(feet, nt.at),
                                nt.at[0],
                                nt.at[1],
                                if nt.last { " (the aimed point)" } else { "" }
                            );
                        }
                    }
                }
                Err(e) => {
                    let _ = writeln!(
                        out,
                        "{t:.3}\tfeet {:.0},{:.0}\tno way: {e}",
                        feet[0], feet[1]
                    );
                    self.way = None;
                }
            }
            break;
        }
    }
}

/// `FO4_ROUTE_WALK_ACROSS=1`: the ground across the way `points` (see the
/// call).
fn across_profile(out: &mut String, walker: &Walker, points: &[[f64; 3]], t: f64) {
    across_profile_near(out, walker, points, t, None)
}

/// [`across_profile`], with `near` the whole way's rows within 1000 units
/// of that point on the ground instead of its first 3000 units.
fn across_profile_near(
    out: &mut String,
    walker: &Walker,
    points: &[[f64; 3]],
    t: f64,
    near: Option<[f64; 3]>,
) {
    let most = if near.is_some() {
        f64::INFINITY
    } else {
        3000.0
    };
    let mut along = 0.0;
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = ground(a, b);
        if len < 1e-6 {
            continue;
        }
        let d = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
        let n = [-d[1], d[0]];
        let mut u = 0.0;
        while u < len && along + u <= most {
            let p = [
                a[0] + d[0] * u,
                a[1] + d[1] * u,
                a[2] + (b[2] - a[2]) * u / len,
            ];
            if near.is_some_and(|f| ground(f, p) > 1000.0) {
                u += 32.0;
                continue;
            }
            let h = walker.ground_below([p[0], p[1], p[2] + 16.0]).map(|g| g.0);
            let mut row = format!(
                "{t:.3}\tacross {:.0} at {:.0},{:.0} way z {:.0} ground {}",
                along + u,
                p[0],
                p[1],
                p[2],
                h.map_or("-".into(), |z| format!("{z:.0}"))
            );
            if let Some(h) = h {
                for off in [-192.0, -128.0, -64.0, 64.0, 128.0, 192.0] {
                    let q = [p[0] + n[0] * off, p[1] + n[1] * off, h + 16.0];
                    let z = walker.ground_below(q).map(|g| g.0);
                    let _ = write!(
                        row,
                        " {off:+.0}:{}",
                        z.map_or("-".into(), |z| format!("{:.0}", z - h))
                    );
                }
            }
            let _ = writeln!(out, "{row}");
            u += 32.0;
        }
        along += len;
    }
}

/// `FO4_ROUTE_WALK_ROOM=1`: the walks round the hold at `at`
/// (`Walker::room_plans`, `Walker::room_plans_back`), each leg's end and
/// why it stopped.
fn trace_room(
    out: &mut String,
    walker: &Walker,
    way: &[[f64; 3]],
    feet: [f64; 3],
    at: [f64; 3],
    t: f64,
) {
    let tries = [
        walker.room_plans(way, at, None),
        walker.room_plans_back(way, at, None),
    ];
    for (start, plans) in tries.into_iter().flatten() {
        let _ = writeln!(
            out,
            "{t:.3}\troom round {:.0},{:.0},{:.0} from {:.0},{:.0} (feet {:.0},{:.0})",
            at[0], at[1], at[2], start[0], start[1], feet[0], feet[1]
        );
        for (side, legs) in plans {
            let tr = walker.walk_path_trace(start, &legs).unwrap_or_default();
            let mut s = String::new();
            for (k, (f, ok, why)) in tr.iter().enumerate() {
                let p = legs[k];
                let _ = write!(
                    s,
                    " | to {:.0},{:.0}: at {:.0},{:.0},{:.0} {}",
                    p[0],
                    p[1],
                    f[0],
                    f[1],
                    f[2],
                    if *ok {
                        "ok".to_string()
                    } else {
                        format!("{why:?}")
                    }
                );
            }
            let _ = writeln!(out, "\t  {side:?}{s}");
        }
    }
    let _ = writeln!(
        out,
        "\t  by a slide past it: {:?}",
        walker.room_by_slide(way, at)
    );
    if let Some(nt) = route::next_turn(way, feet) {
        let tr = walker.trace_leg(feet, nt.at, 120).unwrap_or_default();
        let mut s = String::new();
        for (f, g, b) in tr.iter().step_by(4) {
            let _ = write!(
                s,
                " {:.0},{:.0},{:.0}{}{}",
                f[0],
                f[1],
                f[2],
                if *g { "" } else { "a" },
                if *b { "b" } else { "" }
            );
        }
        let _ = writeln!(
            out,
            "\t  steered from the feet toward the next turn {:.0},{:.0}:{s}",
            nt.at[0], nt.at[1]
        );
    }
    if let Some((back, _)) = walker.room_plans(way, at, None) {
        let to = walker::point_along(way, back, 16.0 + walker::ROOM_PAST);
        let tr = walker.trace_leg(back, to, 80).unwrap_or_default();
        let mut s = String::new();
        for (f, g, b) in tr.iter().step_by(4) {
            let _ = write!(
                s,
                " {:.0},{:.0},{:.0}{}{}",
                f[0],
                f[1],
                f[2],
                if *g { "" } else { "a" },
                if *b { "b" } else { "" }
            );
        }
        let _ = writeln!(out, "\t  slide toward {:.0},{:.0}:{s}", to[0], to[1]);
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
    let record = std::env::var("FO4_ROUTE_WALK_RECORD").is_ok_and(|v| v == "1");
    let shut_at: Option<f64> = std::env::var("FO4_ROUTE_WALK_SHUT_KEYED")
        .ok()
        .and_then(|v| v.parse().ok());
    script.events.retain(|e| {
        e.t <= match (record, shut_at) {
            (true, Some(s)) => s.min(until),
            (true, None) => until,
            _ => after,
        }
    });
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
    let reversals = Rc::new(RefCell::new(0u32));
    let said_counts = Rc::new(RefCell::new([0u32; 3]));
    let sloppy_counts: SloppyCounts = Rc::new(RefCell::new(None));
    let follow = Follow {
        walker: w,
        cache: route::Cache::default(),
        after,
        to,
        avoid: Vec::new(),
        asked_from: None,
        blocked_again: fo4_play::words::BlockedAgain::default(),
        again_asked: false,
        turn: None,
        lines: lines.clone(),
        arrived: false,
        shown: shown.clone(),
        unsettled: std::env::var("FO4_ROUTE_WALK_UNSETTLED").is_ok_and(|v| v == "1"),
        way: None,
        dump: std::env::var("FO4_ROUTE_WALK_DUMP").is_ok_and(|v| v == "1"),
        room_trace: std::env::var("FO4_ROUTE_WALK_ROOM").is_ok_and(|v| v == "1"),
        person: std::env::var("FO4_ROUTE_WALK_PERSON")
            .is_ok_and(|v| v == "1")
            .then(|| Person {
                seed: std::env::var("FO4_ROUTE_WALK_SEED")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0x9E37_79B9_7F4A_7C15),
                phase: Phase::Reading { ready: 0.0 },
                stuck: 0,
                last_side: None,
                renamed: false,
            }),
        hold: None,
        gap_probed: None,
        way_changed: None,
        last_refused: std::env::var("FO4_ROUTE_WALK_ROUND38").is_ok_and(|v| v == "1"),
        no_keep: std::env::var("FO4_ROUTE_WALK_ROUND38").is_ok_and(|v| v == "1"),
        objective: std::env::var("FO4_ROUTE_WALK_OBJECTIVE")
            .is_ok_and(|v| v == "1")
            .then(|| ObjectiveFollow {
                conditions: play.objective_target_conditions,
                ..ObjectiveFollow::default()
            }),
        end: play.guide.last().copied().unwrap_or(to),
        guide: (!play.guide.is_empty()).then(|| fo4_play::words::Guide::new(play.guide.clone())),
        heading: None,
        reversals: reversals.clone(),
        round40: std::env::var("FO4_ROUTE_WALK_ROUND40").is_ok_and(|v| v == "1"),
        record,
        line: String::new(),
        turn_said: None,
        crossings: Vec::new(),
        narrows: Vec::new(),
        narrow_half: Vec::new(),
        refused: route::Refused::default(),
        still_said: Default::default(),
        hold_said: None,
        tally: route::HeldTally::default(),
        shown_refused: false,
        said: String::new(),
        counts: said_counts.clone(),
        off_road: if play.objective_route_roads {
            route::OFF_ROAD_WEIGHT
        } else {
            1.0
        },
        sloppy: std::env::var("FO4_ROUTE_WALK_SLOPPY")
            .is_ok_and(|v| v == "1")
            .then(|| Sloppy {
                seed: std::env::var("FO4_ROUTE_WALK_SEED")
                    .ok()
                    .and_then(|v| v.parse::<u64>().ok())
                    .map_or(0x9E37_79B9_7F4A_7C15, |s| {
                        // Seeds 1, 2, 3 ... spread over the bits.
                        s.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1
                    }),
                next_read: -1.0,
                steps: Default::default(),
                doing: None,
                facing: 0.0,
                over: 0.0,
                pressing: false,
                pause_until: 0.0,
                walk_left: 0.0,
                then: 0.0,
                reads: 0,
                turn_backs: 0,
                flips: 0,
                last_side: None,
                walked: 0.0,
                last_t: 0.0,
                press_end: 0.0,
                planned: String::new(),
            }),
        shown_check: None,
        go_kept: Default::default(),
        held_kept: None,
        speed: play.walk_speed.unwrap_or(300.0),
        sloppy_counts: sloppy_counts.clone(),
        words_said: String::new(),
        probe_at: std::env::var("FO4_ROUTE_WALK_PROBE")
            .ok()
            .map(|v| v.split(',').filter_map(|x| x.parse().ok()).collect())
            .unwrap_or_default(),
        edge_cache: Default::default(),
        no_edges: std::env::var("FO4_ROUTE_WALK_NO_EDGES").is_ok_and(|v| v == "1"),
        opening: Default::default(),
        no_opening: std::env::var("FO4_ROUTE_WALK_NO_OPENING").is_ok_and(|v| v == "1"),
        shut_keyed: shut_at.map(|at| ShutKeyed {
            at,
            phase: 0,
            gap: None,
            next: 0.0,
            track: Vec::new(),
        }),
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
    let _ = writeln!(
        lines.borrow_mut(),
        "reversals (ways shown whose next turn lay behind the facing): {}",
        reversals.borrow()
    );
    // Since the forty-eighth round: the falls over FALL_COUNTED units after
    // AFTER (see `falls`).
    {
        let f = falls(&points, after);
        let mut out = lines.borrow_mut();
        for (t, z0, z1, at) in &f {
            let _ = writeln!(
                out,
                "fall at {t:.2} s from {z0:.0} to {z1:.0} ({:.0} units) at {:.0},{:.0}",
                z0 - z1,
                at[0],
                at[1]
            );
        }
        let _ = writeln!(out, "falls over {FALL_COUNTED:.0} units: {}", f.len());
    }
    {
        let c = said_counts.borrow();
        let _ = writeln!(
            lines.borrow_mut(),
            "holds said with turn back: {}; cue reversals (a side obeyed, then the other): {}; cues renamed before reached: {}",
            c[0], c[1], c[2]
        );
    }
    if let Some((reads, backs, flips, walked)) = *sloppy_counts.borrow() {
        let _ = writeln!(
            lines.borrow_mut(),
            "sloppy: reads {reads}, reads saying turn back {backs}, side flips {flips}, forward key held {walked:.1} s"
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

/// A fall counted at the end of a walk (units; since the forty-eighth
/// round).
const FALL_COUNTED: f64 = 150.0;

/// The falls of the track `points` from second `from` on: a block of
/// consecutive points (one space, at most 0.1 s apart) each coming down
/// faster than [`FALL_FAST`] units a second (no walkable slope is that
/// steep at the walk's speed: 300 units a second on 45 degrees comes down
/// 212), dropping more than half [`FALL_COUNTED`] in all; its height is
/// counted from where the feet began to come down to where they stop, and
/// it counts when that is more than [`FALL_COUNTED`] (the bundle's
/// `falls.py` reads `play-track.txt` the same way). Second, height before
/// and after, where.
fn falls(points: &[fo4_vm::track::Point], from: f64) -> Vec<(f64, f64, f64, [f64; 3])> {
    let p: Vec<&fo4_vm::track::Point> = points.iter().filter(|p| p.t >= from).collect();
    let n = p.len();
    let joined = |k: usize| p[k].space == p[k + 1].space && p[k + 1].t - p[k].t <= 0.1;
    let fast = |k: usize| {
        let dt = p[k + 1].t - p[k].t;
        joined(k) && dt > 0.0 && (p[k + 1].pos[2] - p[k].pos[2]) / dt < -FALL_FAST
    };
    let mut out = Vec::new();
    let mut k = 0;
    while k + 1 < n {
        if !fast(k) {
            k += 1;
            continue;
        }
        let mut j = k;
        while j + 1 < n && fast(j) {
            j += 1;
        }
        if p[k].pos[2] - p[j].pos[2] > FALL_COUNTED / 2.0 {
            let mut a = k;
            while a > 0 && joined(a - 1) && p[a - 1].pos[2] >= p[a].pos[2] - 0.01 {
                a -= 1;
            }
            let mut b = j;
            while b + 1 < n && joined(b) && p[b + 1].pos[2] <= p[b].pos[2] + 0.01 {
                b += 1;
            }
            if p[a].pos[2] - p[b].pos[2] > FALL_COUNTED {
                out.push((p[a].t, p[a].pos[2], p[b].pos[2], p[a].pos));
            }
            k = b + 1;
            continue;
        }
        k = j + 1;
    }
    out
}

/// Units a second down beyond which a point of the track is falling
/// ([`falls`]).
const FALL_FAST: f64 = 300.0;

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(2);
    }
}
