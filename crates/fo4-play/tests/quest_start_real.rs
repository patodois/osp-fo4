//! Optional, read-only: a jumped run on a user's own installation, read out
//! in the measuring harness's probe form (`osp TAG KIND VALUE`, the
//! harness's `papyrus/osp_probe.psc`) and compared with the real game's
//! answers. The default tests stay synthetic. Everything that names a record
//! comes from files the caller keeps outside the repository; the test prints
//! counts only (no record ids, names or editor ids).
//!
//! Environment (each a path, except `FO4_JUMP_PLAY` and
//! `FO4_JUMP_SWITCHES`, which are words):
//! - `FO4_MANIFEST`: the installation's manifest;
//! - `FO4_JUMP_INPUT`: the play input the walker follows (a still input);
//! - `FO4_JUMP_SITUATION`: the situation file the run jumps to;
//! - `FO4_JUMP_ARGS`: the run's new-game switches, one argument a line,
//!   `#` lines left out (as `play_setup`'s files hold them);
//! - `FO4_JUMP_COMPARE`: the comparison file the harness's
//!   `tools/analyze_jump.py compare RUN TIMELINE --tsv` writes for the real
//!   game's run (columns read, engine, game before, game after, same): its
//!   read-outs, in its order, are the ones asked, and its game-after column
//!   the game's answers;
//! - `FO4_JUMP_OUT`: a folder for the run's outputs, `readouts.txt` (the
//!   read-outs in the probe's form, tags `a0`, `a1`, ...) and
//!   `differences.tsv` (the read-outs whose answers differ);
//! - `FO4_JUMP_PLAY` (optional): play options before the situation (for
//!   example `--play-stand 0.1`);
//! - `FO4_JUMP_SWITCHES` (optional): new-game switches after the file's.
//!
//! What the engine answers, at the run's end:
//! - `running`: the quest's running state;
//! - `stage`: the current stage, as `GetStage` and `GetCurrentStageID`
//!   answer it in the run (0 when no stage was set); with
//!   `--stage-current-highest` that is the highest stage set, else the last;
//! - `stagedone`, `objective` (displayed), `objectivedone`: the quest's
//!   state;
//! - `x`, `y`, `z`, `angle`: the run's last player point in its timeline
//!   (the heading, the last one written);
//! - `none` where the run's state does not settle the answer (a quest whose
//!   state is open, a kind the run does not model).
//!
//! `cargo test --release -p fo4-play --test quest_start_real -- --ignored --nocapture`
use fo4_core::{Budget, Manifest};
use fo4_play::{input::Script, options::Play, Driver, Next, View};
use fo4_vm::quest::{QuestInfo, COMPLETED, DISPLAYED};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;

fn var(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("RequiredEnv: set {name} (see the file's head)"))
}

fn words(name: &str) -> Vec<String> {
    std::env::var(name)
        .unwrap_or_default()
        .split_whitespace()
        .map(String::from)
        .collect()
}

/// One read-out of the comparison file: its text, kind, quest key, number
/// and the game's answer after its changes.
#[derive(Debug, Clone)]
struct Ask {
    text: String,
    kind: String,
    quest: Option<String>,
    n: Option<i32>,
    game: Option<f64>,
}

fn asks(text: &str) -> Vec<Ask> {
    text.lines()
        .skip(1)
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let w: Vec<&str> = f[0].split_whitespace().collect();
            assert_eq!(w.first(), Some(&"read"), "a read-out line: {}", f[0]);
            let kind = w.get(1).copied().unwrap_or_default().to_string();
            let quest = w.get(2).and_then(|k| {
                let k = k.split('/').next().unwrap_or_default();
                fo4_vm::player::parse_key(k).map(|k| fo4_vm::bind::record_key(&k))
            });
            Ask {
                text: f[0].to_string(),
                kind,
                quest,
                n: w.get(3).and_then(|x| x.parse().ok()),
                game: f.get(3).and_then(|x| x.parse().ok()),
            }
        })
        .collect()
}

/// The walker, and the quest answers read from the run when it ends.
struct Reader {
    inner: Box<dyn Driver>,
    asks: Rc<Vec<Ask>>,
    answers: Rc<RefCell<BTreeMap<usize, Option<f64>>>>,
    max_memory: u64,
}

impl Reader {
    fn answer(&self, run: &View<'_, '_>, a: &Ask) -> Option<f64> {
        let q = a.quest.as_ref()?;
        let b = |x: bool| if x { 1.0 } else { 0.0 };
        let Some(s) = run.vm.world.quests.states.get(q) else {
            // A quest the run never touched: a new game's state from its
            // record (running when start-game enabled, nothing set).
            let key = fo4_vm::player::parse_key(q)?;
            let info = QuestInfo::load(run.store, &key, &Budget::new(self.max_memory)).ok()??;
            return match a.kind.as_str() {
                "running" => Some(b(info.start_game_enabled())),
                "stage" | "stagedone" | "objective" | "objectivedone" | "completed" => Some(0.0),
                _ => None,
            };
        };
        if s.open.is_some() {
            return None;
        }
        let objective = |kind: u8| {
            s.objectives
                .get(&(kind, a.n?))
                .copied()
                .unwrap_or(s.objectives_rest)
                .map(b)
        };
        match a.kind.as_str() {
            "running" => s.running.map(b),
            "stage" => s.running.map(|_| f64::from(s.current.unwrap_or(0))),
            "stagedone" => s.is_done(a.n?).map(b),
            "objective" => objective(DISPLAYED),
            "objectivedone" => objective(COMPLETED),
            _ => None,
        }
    }
}

impl Driver for Reader {
    fn next(&mut self, run: &View<'_, '_>) -> Next {
        self.inner.next(run)
    }
    fn ended(&mut self, run: &View<'_, '_>) {
        self.inner.ended(run);
        let mut out = BTreeMap::new();
        for (i, a) in self.asks.iter().enumerate() {
            if a.quest.is_some() {
                out.insert(i, self.answer(run, a));
            }
        }
        *self.answers.borrow_mut() = out;
    }
}

/// The run's last player point (x, y, z) and the last heading written, from
/// its timeline (`player SECONDS SPACE CELL X Y Z HEADING`).
fn last_player(timeline: &str) -> (Option<[f64; 3]>, Option<f64>) {
    let (mut pos, mut heading) = (None, None);
    for l in timeline.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        if f.first() != Some(&"player") || f.len() < 7 {
            continue;
        }
        let p: Vec<f64> = f[4..7].iter().filter_map(|x| x.parse().ok()).collect();
        if p.len() == 3 {
            pos = Some([p[0], p[1], p[2]]);
        }
        if let Some(h) = f.get(7).and_then(|x| x.parse().ok()) {
            heading = Some(h);
        }
    }
    (pos, heading)
}

fn text(v: Option<f64>) -> String {
    match v {
        None => "none".to_string(),
        Some(x) if x.fract() == 0.0 && x.abs() < 1e9 => format!("{}", x as i64),
        Some(x) => format!("{x:.6}"),
    }
}

#[test]
#[ignore = "needs a game installation and the caller's private files (see the file's head)"]
fn jumped_run_read_out_as_the_probe() {
    let manifest = var("FO4_MANIFEST");
    let input = var("FO4_JUMP_INPUT");
    let situation = var("FO4_JUMP_SITUATION");
    let out = PathBuf::from(var("FO4_JUMP_OUT"));
    let compare = std::fs::read_to_string(var("FO4_JUMP_COMPARE")).unwrap();
    let asks = Rc::new(asks(&compare));
    std::fs::create_dir_all(&out).unwrap();
    let run_out = out.join("run");
    let timeline_file = out.join("run.timeline");

    let mut a = words("FO4_JUMP_PLAY");
    a.extend(["--play-situation".to_string(), situation]);
    a.extend([
        manifest.clone(),
        input.clone(),
        run_out.to_string_lossy().into_owned(),
    ]);
    let (play, rest) = Play::parse(&a).unwrap();
    play.check().unwrap();
    assert_eq!(rest.len(), 3, "play options left: {rest:?}");
    let mut switches: Vec<String> = std::fs::read_to_string(var("FO4_JUMP_ARGS"))
        .unwrap()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(String::from)
        .collect();
    switches.extend(words("FO4_JUMP_SWITCHES"));
    switches.extend([
        "--timeline".to_string(),
        timeline_file.to_string_lossy().into_owned(),
    ]);
    let sit = play.situation.as_ref().expect("a situation");
    let switches = sit.expand(switches, &run_out).unwrap();
    let track_file = switches
        .iter()
        .position(|x| x == "--track")
        .and_then(|i| switches.get(i + 1))
        .expect("a track")
        .clone();
    let track = fo4_vm::track::Track::parse(&std::fs::read_to_string(track_file).unwrap()).unwrap();
    let mut args = vec![
        manifest.clone(),
        "new-game".to_string(),
        run_out.to_string_lossy().into_owned(),
    ];
    args.extend(switches);
    let args = play.run_args(args);

    let m = Manifest::load(Path::new(&manifest)).unwrap();
    let opened = fo4_plugin::shared::open(&m).unwrap();
    let built = play
        .build_world(&m, &opened.store, &opened.vfs, &track)
        .unwrap();
    let mut report = String::new();
    let script = Script::parse(&std::fs::read_to_string(&input).unwrap()).unwrap();
    let walker = play.walker(built, script, &mut report).unwrap();
    let answers = Rc::new(RefCell::new(BTreeMap::new()));
    let reader = Reader {
        inner: Box::new(walker),
        asks: asks.clone(),
        answers: answers.clone(),
        max_memory: m.limits.max_memory,
    };
    fo4_play::new_game_with(args, Some(Box::new(reader)), play.run_options()).unwrap();
    drop(opened);

    let (pos, heading) = last_player(&std::fs::read_to_string(&timeline_file).unwrap());
    let answers = answers.borrow();
    let mut lines = String::new();
    let mut diff = String::from("read\tengine\tgame_after\n");
    // (kind) -> [same, differ, engine none, game none]
    let mut by_kind: BTreeMap<&str, [u64; 4]> = BTreeMap::new();
    for (i, a) in asks.iter().enumerate() {
        let engine = match a.kind.as_str() {
            "x" | "y" | "z" => pos.map(|p| p["xyz".find(a.kind.as_str()).unwrap()]),
            "angle" => heading,
            _ => answers.get(&i).copied().flatten(),
        };
        let _ = writeln!(lines, "osp a{i} {} {}", a.kind, text(engine));
        let tolerance = if matches!(a.kind.as_str(), "x" | "y" | "z" | "angle") {
            1.0
        } else {
            1e-6
        };
        let c = by_kind.entry(a.kind.as_str()).or_default();
        match (engine, a.game) {
            (Some(e), Some(g)) if (e - g).abs() <= tolerance => c[0] += 1,
            (Some(e), Some(g)) => {
                c[1] += 1;
                let _ = writeln!(diff, "{}\t{}\t{}", a.text, text(Some(e)), text(Some(g)));
            }
            (None, _) => c[2] += 1,
            (_, None) => c[3] += 1,
        }
    }
    std::fs::write(out.join("readouts.txt"), &lines).unwrap();
    std::fs::write(out.join("differences.tsv"), &diff).unwrap();
    let total = |k: usize| by_kind.values().map(|c| c[k]).sum::<u64>();
    println!(
        "read-outs {}: same {}, differ {}, engine none {}, game none {}",
        asks.len(),
        total(0),
        total(1),
        total(2),
        total(3)
    );
    for (k, c) in &by_kind {
        println!(
            "  {k}: same {}, differ {}, engine none {}, game none {}",
            c[0], c[1], c[2], c[3]
        );
    }
    assert_eq!(lines.lines().count(), asks.len());
}
