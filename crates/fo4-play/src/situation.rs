//! A situation file: a jump to a place and a state, as a **test aid, not
//! game behaviour** (`spec/play.md`, Jumping to a situation). One small text
//! format names a start (space, position, heading), forced quest stages,
//! items, actor values, a level, placed actors and the like; it expands into
//! the switches the run already takes (`--track` with the start as its first
//! point, `--then`, `--assume-actor-at`, the actor-value store's
//! `--set-actor-value` and `--player-level`, and the inventory model's
//! `--set-item-count`). A file with `item` lines turns the run's
//! `--inventories` on, one with `av` or `level` lines its `--actor-values`,
//! when the run's switches give what those models need (`--player-base`,
//! and for the store its six `--actor-value-role` lines); else those lines
//! are reported as not applied ([`Given`]). A `perk` line is the perk
//! model's `--set-perk player PERK` when the run's switches have `--perks`,
//! else not applied. What the engine has no state for yet
//! (factions, globals, locks, weather, the hour) is
//! accepted and reported as not applied, never dropped in silence. The measuring harness turns the same file into a
//! console batch for the real game, so both sides reach the situation by a
//! fresh state and the same forced changes.
//!
//! Every output of a jumped run carries `JUMP` lines ([`Situation::stamp`]):
//! the file's name and SHA-256, and each directive with what it forced, so a
//! jumped run can never pass for a played one.
//!
//! ```text
//! osp-situation 1
//! # one directive a line; # starts a comment
//! label TEXT                      a name for the situation (shown in the JUMP lines)
//! start SPACE X Y Z HEADING       the walker's start: the track's first point; HEADING in degrees,
//!                                 0 along +X, 90 along +Y (the input's `face`)
//! cell CELL                       the window's start cell (else SPACE)
//! stage QUEST N                   a stage forced from outside any script, in the file's order
//! item HOLDER ITEM N              an item count (HOLDER: player or a reference)
//! av HOLDER AV N                  an actor value
//! level N                         the player's level
//! actor REF SPACE X Y Z           a placed actor moved there at the start
//! global GLOBAL VALUE             a global's value
//! perk PERK                       a perk the player has
//! faction REF FACTION RANK        a faction rank
//! lock REF LEVEL                  a lock's level; unlock REF: unlocked
//! weather WEATHER                 the weather
//! hour H                          the game hour
//! seek RECORD SECONDS             a later start in a recorded input (the window's own switches)
//! read WHAT ...                   a read-out the real game's console takes after the jump
//! ```
//!
//! A record is `plugin:XXXXXXXX`, optionally followed by `/EDITOR_ID` (the
//! name the game's console takes); a quest is its editor ID, as `--then`
//! takes it.
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The first line of a situation file.
pub const MAGIC: &str = "osp-situation";
/// The format version this reader knows.
pub const VERSION: u32 = 1;
/// The longest situation file read (bytes).
pub const MAX_BYTES: usize = 64 * 1024;
/// The most directives a file may hold.
pub const MAX_DIRECTIVES: usize = 4096;
/// The track file a jump with a start writes in the run's output folder.
pub const TRACK_FILE: &str = "jump-track.txt";
/// The outputs of a run a jump stamps when they exist (besides the
/// timeline the switches name).
pub const STAMPED: [&str; 6] = [
    "play.txt",
    "play-track.txt",
    "quest-run-census.txt",
    "quest-run-names.txt",
    "quest-run-next-blockers.txt",
    "quest-run-next-blockers-names.txt",
];

/// A record as a situation names it: its key (`plugin:XXXXXXXX`, as the
/// run's switches take it) and, when given, its editor ID (the console's).
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub key: String,
    pub editor_id: Option<String>,
}

/// Who holds an item or an actor value.
#[derive(Debug, Clone, PartialEq)]
pub enum Holder {
    Player,
    Ref(Record),
}

/// One directive of a situation file.
#[derive(Debug, Clone, PartialEq)]
pub enum Directive {
    Label(String),
    Start {
        space: Record,
        pos: [f64; 3],
        heading: f64,
    },
    Cell(Record),
    Stage(String, u32),
    Item(Holder, Record, i64),
    Av(Holder, Record, f64),
    Level(u32),
    Actor(Record, Record, [f64; 3]),
    Global(Record, f64),
    Perk(Record),
    Faction(Holder, Record, i32),
    Lock(Record, Option<u32>),
    Weather(Record),
    Hour(f64),
    Seek(String, f64),
    Read(Vec<String>),
}

/// A situation file read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Situation {
    /// The file's name (no folder: the JUMP lines name no machine path).
    pub name: String,
    /// The file's SHA-256, lower-case hex.
    pub sha256: String,
    /// The directives in the file's order (each with its line, as written).
    pub directives: Vec<(String, Directive)>,
}

/// What the run's own switches give the models a situation's `item`, `av`
/// and `level` lines need. Neither the player's base nor the store's roles
/// follow from the data by a rule (`play_setup`'s MISSING.txt, items 4 and
/// 12): a jump never makes them up. With them, the jump turns the model on
/// (`--inventories`, `--actor-values`) when the switches lack it; without
/// them, the lines are not applied and their `JUMP` lines say why.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Given {
    /// `--player-base EDITOR_ID` is among the switches.
    pub player_base: bool,
    /// `--actor-value-role` is given for every role the store measures.
    pub roles: bool,
    /// `--perks` is among the switches (the perk model, `fo4_vm::perks`).
    pub perks: bool,
    /// `--measured` is among the switches (`fo4_vm::preset`): the models
    /// are the preset's, and a line the run would hold only by a pending
    /// rule (a count, a value, a level or a perk the caller sets) is not
    /// applied.
    pub measured: bool,
}

impl Given {
    /// What `switches` give (the run's new-game switches, before or after
    /// [`Situation::expand`]: the jump adds neither).
    pub fn of(switches: &[String]) -> Given {
        let roles: Vec<&str> = switches
            .windows(2)
            .filter(|w| w[0] == "--actor-value-role")
            .map(|w| w[1].as_str())
            .collect();
        Given {
            perks: switches.iter().any(|x| x == "--perks"),
            measured: switches.iter().any(|x| x == fo4_vm::preset::FLAG),
            player_base: switches.iter().any(|x| x == "--player-base"),
            roles: fo4_vm::avstore::Role::ALL
                .iter()
                .all(|r| roles.contains(&r.word())),
        }
    }
    /// Whether the inventory model can run (`--inventories` needs the
    /// player's base).
    fn inventories(self) -> bool {
        self.player_base
    }
    /// Whether the actor-value store can run (`--actor-values` needs the
    /// player's base and every role).
    fn actor_values(self) -> bool {
        self.player_base && self.roles
    }
}

/// Why a `perk` line is not applied without the perk model.
const NO_PERKS: &str = "the perk model is the run's --perks (with --actor-values, --perks-base and --player-base-object), which the run's switches do not give";
/// Why an `item` line is not applied without the player's base.
const NO_BASE: &str = "the inventory model needs the run's --player-base EDITOR_ID, which play_setup's data does not give (MISSING.txt, item 4)";
/// Why an `av` or `level` line is not applied without the store's needs.
const NO_STORE: &str = "the actor-value store needs the run's --player-base EDITOR_ID and its six --actor-value-role lines, which play_setup's data does not give (MISSING.txt, items 4 and 12)";

/// Why an `item`, `av`, `level` or `perk` line is not applied under the
/// measured preset.
const NO_MEASURED: &str = "the measured preset (--measured) turns no pending rule on, and what a caller sets rests on one (inventory_set_by_caller_v1, av_set_by_caller_v1, the caller's --set-perk)";

/// What a jump did with one directive.
#[derive(Debug, Clone, PartialEq)]
pub enum Applied {
    /// Expanded into the run's switches (shown with them).
    Forced(Vec<String>),
    /// Expanded into a caller's answer: the run answers the scripts that ask
    /// with it, nothing in the run holds it as state.
    Answer(Vec<String>, &'static str),
    /// Expanded into switches that set engine state (the actor-value store's
    /// level and values): what they set, and what reads it.
    Applied(Vec<String>, &'static str),
    /// Read by the window only (`cell`).
    Window(&'static str),
    /// Accepted and not applied: why.
    NotApplied(&'static str),
    /// A real game read-out: the engine's own outputs hold its answer.
    ReadOut,
    /// The label.
    Label,
}

fn word_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
}

/// A record token: `plugin:XXXXXXXX[/EDITOR_ID]`.
fn record(s: &str) -> Result<Record, String> {
    let (k, e) = match s.split_once('/') {
        Some((k, e)) => (k, Some(e)),
        None => (s, None),
    };
    let key = fo4_vm::player::parse_key(k)
        .ok_or_else(|| format!("{s}: a record as plugin:XXXXXXXX[/EDITOR_ID]"))?;
    if let Some(e) = e {
        if !word_ok(e) || e.contains('.') {
            return Err(format!("{s}: an editor ID of letters, digits and _"));
        }
    }
    Ok(Record {
        key: fo4_vm::bind::record_key(&key),
        editor_id: e.map(String::from),
    })
}

fn holder(s: &str) -> Result<Holder, String> {
    if s == "player" {
        Ok(Holder::Player)
    } else {
        record(s).map(Holder::Ref)
    }
}

fn number(s: &str) -> Result<f64, String> {
    s.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("{s}: a finite number"))
}

fn editor_id(s: &str) -> Result<String, String> {
    if word_ok(s) && !s.contains('.') && !s.contains('-') {
        Ok(s.to_string())
    } else {
        Err(format!("{s}: an editor ID of letters, digits and _"))
    }
}

impl Holder {
    fn text(&self) -> String {
        match self {
            Holder::Player => "player".to_string(),
            Holder::Ref(r) => r.key.clone(),
        }
    }
}

impl Situation {
    /// Reads a situation file's text; `name` is the file's name (its folder
    /// is not kept).
    pub fn parse(name: &str, text: &str) -> Result<Situation, String> {
        if text.len() > MAX_BYTES {
            return Err(format!(
                "{name}: a situation file of more than {MAX_BYTES} bytes"
            ));
        }
        let mut lines = text.lines().enumerate().filter_map(|(n, l)| {
            let l = l.split('#').next().unwrap_or("").trim();
            (!l.is_empty()).then_some((n + 1, l))
        });
        match lines.next() {
            Some((_, l)) if l == format!("{MAGIC} {VERSION}") => {}
            _ => {
                return Err(format!(
                    "{name}: not a situation file: the first line is not `{MAGIC} {VERSION}`"
                ))
            }
        }
        let mut out = Situation {
            name: name.to_string(),
            sha256: fo4_core::digest_bytes(text.as_bytes()),
            directives: Vec::new(),
        };
        let mut starts = 0;
        for (n, line) in lines {
            let bad = |why: String| format!("{name} line {n}: {why}");
            let w: Vec<&str> = line.split_whitespace().collect();
            let want = |k: usize, usage: &str| -> Result<(), String> {
                if w.len() == k {
                    Ok(())
                } else {
                    Err(bad(format!("expected `{usage}`")))
                }
            };
            let d = match w[0] {
                "label" => Directive::Label(w[1..].join(" ")),
                "start" => {
                    want(6, "start SPACE X Y Z HEADING")?;
                    starts += 1;
                    Directive::Start {
                        space: record(w[1]).map_err(bad)?,
                        pos: [
                            number(w[2]).map_err(bad)?,
                            number(w[3]).map_err(bad)?,
                            number(w[4]).map_err(bad)?,
                        ],
                        heading: number(w[5]).map_err(bad)?,
                    }
                }
                "cell" => {
                    want(2, "cell CELL")?;
                    Directive::Cell(record(w[1]).map_err(bad)?)
                }
                "stage" => {
                    want(3, "stage QUEST N")?;
                    let q = editor_id(w[1]).map_err(bad)?;
                    let s = w[2]
                        .parse::<u32>()
                        .map_err(|_| bad(format!("{}: a stage number", w[2])))?;
                    Directive::Stage(q, s)
                }
                "item" => {
                    want(4, "item HOLDER ITEM N")?;
                    let k = w[3]
                        .parse::<i64>()
                        .map_err(|_| bad(format!("{}: a whole count", w[3])))?;
                    Directive::Item(holder(w[1]).map_err(bad)?, record(w[2]).map_err(bad)?, k)
                }
                "av" => {
                    want(4, "av HOLDER AV N")?;
                    Directive::Av(
                        holder(w[1]).map_err(bad)?,
                        record(w[2]).map_err(bad)?,
                        number(w[3]).map_err(bad)?,
                    )
                }
                "level" => {
                    want(2, "level N")?;
                    Directive::Level(
                        w[1].parse::<u32>()
                            .ok()
                            .filter(|l| (1..=65535).contains(l))
                            .ok_or_else(|| bad(format!("{}: a level from 1", w[1])))?,
                    )
                }
                "actor" => {
                    want(6, "actor REF SPACE X Y Z")?;
                    Directive::Actor(
                        record(w[1]).map_err(bad)?,
                        record(w[2]).map_err(bad)?,
                        [
                            number(w[3]).map_err(bad)?,
                            number(w[4]).map_err(bad)?,
                            number(w[5]).map_err(bad)?,
                        ],
                    )
                }
                "global" => {
                    want(3, "global GLOBAL VALUE")?;
                    Directive::Global(record(w[1]).map_err(bad)?, number(w[2]).map_err(bad)?)
                }
                "perk" => {
                    want(2, "perk PERK")?;
                    Directive::Perk(record(w[1]).map_err(bad)?)
                }
                "faction" => {
                    want(4, "faction HOLDER FACTION RANK")?;
                    Directive::Faction(
                        holder(w[1]).map_err(bad)?,
                        record(w[2]).map_err(bad)?,
                        w[3].parse::<i32>()
                            .map_err(|_| bad(format!("{}: a rank", w[3])))?,
                    )
                }
                "lock" => {
                    want(3, "lock REF LEVEL")?;
                    Directive::Lock(
                        record(w[1]).map_err(bad)?,
                        Some(
                            w[2].parse::<u32>()
                                .ok()
                                .filter(|l| *l <= 255)
                                .ok_or_else(|| bad(format!("{}: a lock level 0-255", w[2])))?,
                        ),
                    )
                }
                "unlock" => {
                    want(2, "unlock REF")?;
                    Directive::Lock(record(w[1]).map_err(bad)?, None)
                }
                "weather" => {
                    want(2, "weather WEATHER")?;
                    Directive::Weather(record(w[1]).map_err(bad)?)
                }
                "hour" => {
                    want(2, "hour H")?;
                    let h = number(w[1]).map_err(bad)?;
                    if !(0.0..24.0).contains(&h) {
                        return Err(bad(format!("{}: an hour from 0 to under 24", w[1])));
                    }
                    Directive::Hour(h)
                }
                "seek" => {
                    want(3, "seek RECORD SECONDS")?;
                    let s = number(w[2]).map_err(bad)?;
                    if s < 0.0 {
                        return Err(bad("seek takes seconds, 0 or more".into()));
                    }
                    Directive::Seek(w[1].to_string(), s)
                }
                "read" => {
                    // A read-out's words: its kind, then editor ids, numbers or
                    // records (`plugin:XXXXXXXX[/EDITOR_ID]`).
                    let ok = |x: &&str| word_ok(x) || record(x).is_ok();
                    if w.len() < 2 || w.len() > 4 || !w[1..].iter().all(ok) {
                        return Err(bad("expected `read WHAT [ARGUMENTS]`".into()));
                    }
                    Directive::Read(w[1..].iter().map(|s| s.to_string()).collect())
                }
                other => return Err(bad(format!("unknown directive `{other}`"))),
            };
            if out.directives.len() >= MAX_DIRECTIVES {
                return Err(bad(format!("more than {MAX_DIRECTIVES} directives")));
            }
            out.directives.push((line.to_string(), d));
        }
        if starts > 1 {
            return Err(format!("{name}: more than one start"));
        }
        Ok(out)
    }

    /// Reads a situation file.
    pub fn read(path: &Path) -> Result<Situation, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if bytes.len() > MAX_BYTES {
            return Err(format!(
                "{}: a situation file of more than {MAX_BYTES} bytes",
                path.display()
            ));
        }
        let text = String::from_utf8(bytes)
            .map_err(|_| format!("{}: a situation file is UTF-8 text", path.display()))?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Situation::parse(&name, &text)
    }

    /// The start, when the file gives one.
    pub fn start(&self) -> Option<(&Record, [f64; 3], f64)> {
        self.directives.iter().find_map(|(_, d)| match d {
            Directive::Start {
                space,
                pos,
                heading,
            } => Some((space, *pos, *heading)),
            _ => None,
        })
    }

    /// The window's start cell: `cell`, else the start's space.
    pub fn window_cell(&self) -> Option<String> {
        self.directives
            .iter()
            .find_map(|(_, d)| match d {
                Directive::Cell(c) => Some(c.key.clone()),
                _ => None,
            })
            .or_else(|| self.start().map(|(s, _, _)| s.key.clone()))
    }

    /// Whether the file has a line of the inventory model (`item`) and of
    /// the actor-value store (`av`, `level`).
    fn needs(&self) -> (bool, bool) {
        let has = |f: fn(&Directive) -> bool| self.directives.iter().any(|(_, d)| f(d));
        (
            has(|d| matches!(d, Directive::Item(..))),
            has(|d| matches!(d, Directive::Av(..) | Directive::Level(_))),
        )
    }

    /// The model switches the jump turns on, each with why: `--inventories`
    /// for `item` lines and `--actor-values` for `av` and `level` lines,
    /// when `given` lets the model run.
    pub fn models(&self, given: Given) -> Vec<(&'static str, &'static str)> {
        let (items, store) = self.needs();
        let mut out = Vec::new();
        if given.measured {
            // The preset turns its models on itself; a jump line adds none.
            return out;
        }
        if items && given.inventories() {
            out.push((
                "--inventories",
                "the situation's item lines set the inventory model's counts",
            ));
        }
        if store && given.actor_values() {
            out.push((
                "--actor-values",
                "the situation's av and level lines set the actor-value store",
            ));
        }
        out
    }

    /// What the jump does with each directive, in the file's order, with
    /// the run's switches giving `given`.
    pub fn applied(&self, track: &str, given: Given) -> Vec<(&str, Applied)> {
        const NO_STATE: &str = "no such state yet";
        self.directives
            .iter()
            .map(|(line, d)| {
                let a = match d {
                    Directive::Label(_) => Applied::Label,
                    Directive::Start { .. } => Applied::Forced(vec![
                        "--track".to_string(),
                        format!("{track} (its one point)"),
                    ]),
                    Directive::Cell(_) => Applied::Window("the window's start cell; headless, the start's space alone"),
                    Directive::Stage(q, n) => Applied::Forced(vec!["--then".into(), format!("{q}:{n}")]),
                    Directive::Item(..) | Directive::Av(..) | Directive::Level(_) | Directive::Perk(_)
                        if given.measured =>
                    {
                        Applied::NotApplied(NO_MEASURED)
                    }
                    Directive::Item(..) if !given.inventories() => Applied::NotApplied(NO_BASE),
                    Directive::Av(..) | Directive::Level(_) if !given.actor_values() => {
                        Applied::NotApplied(NO_STORE)
                    }
                    Directive::Item(h, i, n) => Applied::Applied(
                        vec!["--set-item-count".into(), h.text(), i.key.clone(), n.to_string()],
                        "the inventory model's count, as additem or removeitem to N sets it; the model is the run's --inventories",
                    ),
                    Directive::Av(h, av, x) => Applied::Applied(
                        vec!["--set-actor-value".into(), h.text(), av.key.clone(), x.to_string()],
                        "the actor-value store's base, as setav sets it; the store is the run's --actor-values",
                    ),
                    Directive::Level(n) => Applied::Applied(
                        vec!["--player-level".into(), n.to_string()],
                        "the actor-value store's player level, as setlevel sets it; the store is the run's --actor-values",
                    ),
                    Directive::Actor(r, s, p) => Applied::Forced(vec![
                        "--assume-actor-at".into(),
                        r.key.clone(),
                        s.key.clone(),
                        p[0].to_string(),
                        p[1].to_string(),
                        format!("{}@0", p[2]),
                    ]),
                    Directive::Perk(_) if !given.perks => Applied::NotApplied(NO_PERKS),
                    Directive::Perk(p) => Applied::Applied(
                        vec!["--set-perk".into(), "player".into(), p.key.clone()],
                        "the perk model's AddPerk at the start, as addperk gives it; the model is the run's --perks",
                    ),
                    Directive::Global(..)
                    | Directive::Faction(..)
                    | Directive::Lock(..)
                    | Directive::Weather(_)
                    | Directive::Hour(_) => Applied::NotApplied(NO_STATE),
                    Directive::Seek(..) => Applied::NotApplied(
                        "the window's own --play-keys-after RECORD --play-from SECONDS give a later start",
                    ),
                    Directive::Read(_) => Applied::ReadOut,
                };
                (line.as_str(), a)
            })
            .collect()
    }

    /// The `JUMP` lines of a jumped run's outputs: the file, then each
    /// directive and what the jump did with it, then the models it turns on
    /// (with the run's switches giving `given`).
    pub fn jump_lines(&self, given: Given) -> Vec<String> {
        let label = self
            .directives
            .iter()
            .find_map(|(_, d)| match d {
                Directive::Label(l) => Some(l.as_str()),
                _ => None,
            })
            .unwrap_or("");
        let mut out = vec![format!(
            "JUMP test aid, not game behaviour: situation {} sha256 {}{}",
            self.name,
            self.sha256,
            if label.is_empty() {
                String::new()
            } else {
                format!(" ({label})")
            }
        )];
        let mut reads = 0usize;
        for (line, a) in self.applied(TRACK_FILE, given) {
            let l = match a {
                Applied::Label => continue,
                Applied::ReadOut => {
                    reads += 1;
                    continue;
                }
                Applied::Forced(s) => format!("JUMP forced: {line} -> {}", s.join(" ")),
                Applied::Answer(s, why) => {
                    format!("JUMP caller answer: {line} -> {} ({why})", s.join(" "))
                }
                Applied::Applied(s, why) => {
                    format!("JUMP applied: {line} -> {} ({why})", s.join(" "))
                }
                Applied::Window(why) => format!("JUMP window: {line} ({why})"),
                Applied::NotApplied(why) => format!("JUMP not applied: {line} ({why})"),
            };
            // One line each, no tab (the timeline's fields are tab-separated).
            out.push(l.replace(['\t', '\r', '\n'], " "));
        }
        for (switch, why) in self.models(given) {
            out.push(format!(
                "JUMP model: {switch} ({why}; added when the run's switches lack it)"
            ));
        }
        if reads > 0 {
            // Read-outs force nothing; one line counts them (a comparison may
            // ask hundreds).
            out.push(format!(
                "JUMP read-outs: {reads} for the real game's console, none forced here (the run's outputs hold the engine's answer)"
            ));
        }
        out
    }

    /// The run's new-game switches with the jump in them: every `--track`
    /// replaced by the start's one-point track (written to `out_dir`) when
    /// the file gives a start, then the forced and answered directives in
    /// the file's order, then the model switches ([`Situation::models`])
    /// the switches lack.
    pub fn expand(&self, switches: Vec<String>, out_dir: &Path) -> Result<Vec<String>, String> {
        let given = Given::of(&switches);
        let missing: Vec<&str> = self
            .models(given)
            .into_iter()
            .map(|(s, _)| s)
            .filter(|s| !switches.iter().any(|x| x == s))
            .collect();
        let mut out = Vec::with_capacity(switches.len() + 2 * self.directives.len());
        let start = self.start();
        let mut i = 0;
        while i < switches.len() {
            if start.is_some() && switches[i] == "--track" {
                i += 2;
                continue;
            }
            out.push(switches[i].clone());
            i += 1;
        }
        if let Some((space, pos, heading)) = start {
            std::fs::create_dir_all(out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
            let path: PathBuf = out_dir.join(TRACK_FILE);
            let mut text = String::new();
            for l in self.jump_lines(given) {
                let _ = writeln!(text, "# {l}");
            }
            let _ = writeln!(
                text,
                "0.000 {} {} {} {} {}",
                space.key, pos[0], pos[1], pos[2], heading
            );
            std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
            out.push("--track".into());
            out.push(path.to_string_lossy().into_owned());
        }
        for (_, a) in self.applied(TRACK_FILE, given) {
            match a {
                Applied::Forced(s) if s[0] != "--track" => out.extend(s),
                Applied::Answer(s, _) | Applied::Applied(s, _) => out.extend(s),
                _ => {}
            }
        }
        out.extend(missing.into_iter().map(String::from));
        Ok(out)
    }

    /// Puts the `JUMP` lines at the head of a run's outputs: the text files
    /// [`STAMPED`] names in `out_dir` (a track file with `# ` before each,
    /// as its comments), and the timeline right after its first line, as
    /// its comments. `given`: what the run's switches give
    /// ([`Given::of`], before or after the expansion).
    pub fn stamp(
        &self,
        out_dir: &Path,
        timeline: Option<&Path>,
        given: Given,
    ) -> Result<(), String> {
        let lines = self.jump_lines(given);
        let plain: String = lines.iter().map(|l| format!("{l}\n")).collect();
        let hashed: String = lines.iter().map(|l| format!("# {l}\n")).collect();
        for name in STAMPED {
            let p = out_dir.join(name);
            if !p.is_file() {
                continue;
            }
            let body = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            if body.starts_with("JUMP ") || body.starts_with("# JUMP ") {
                continue;
            }
            let head = if name == "play-track.txt" {
                &hashed
            } else {
                &plain
            };
            std::fs::write(&p, format!("{head}{body}"))
                .map_err(|e| format!("{}: {e}", p.display()))?;
        }
        if let Some(t) = timeline.filter(|t| t.is_file()) {
            let body = std::fs::read_to_string(t).map_err(|e| format!("{}: {e}", t.display()))?;
            let (first, rest) = match body.split_once('\n') {
                Some((f, r)) => (f, r),
                None => (body.as_str(), ""),
            };
            if !rest.starts_with("# JUMP ") {
                std::fs::write(t, format!("{first}\n{hashed}{rest}"))
                    .map_err(|e| format!("{}: {e}", t.display()))?;
            }
        }
        Ok(())
    }

    /// Prepends the `JUMP` lines to a report being written (`play.txt`).
    pub fn head(&self, report: &str, given: Given) -> String {
        let mut s = String::new();
        for l in self.jump_lines(given) {
            let _ = writeln!(s, "{l}");
        }
        s.push_str(report);
        s
    }
}

/// The timeline file the run's switches name (`--timeline FILE`, the first
/// one, as the run reads it), if any.
pub fn timeline_of(switches: &[String]) -> Option<PathBuf> {
    switches
        .iter()
        .position(|x| x == "--timeline")
        .and_then(|i| switches.get(i + 1))
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "osp-situation 1\n\
        # synthetic records only\n\
        label a room after waking\n\
        start test.esm:00000A01 10 -20.5 3 90\n\
        cell test.esm:00000A02/RoomCell\n\
        stage QuestOne 1\n\
        stage QuestOne 5\n\
        item player test.esm:00000B01 3\n\
        av player test.esm:00000C01/Health 100\n\
        level 5\n\
        actor test.esm:00000D01 test.esm:00000A01 1 2 3\n\
        global test.esm:00000E01/HourGlobal 12\n\
        perk test.esm:00000F01\n\
        faction player test.esm:00000F02 1\n\
        unlock test.esm:00000F03\n\
        weather test.esm:00000F04\n\
        hour 13.5\n\
        read stage QuestOne\n\
        read running test.esm:00000A03/QuestTwo\n";

    /// The player's base and every role of the store: what the item, av and
    /// level lines need (synthetic records).
    fn store_switches() -> Vec<String> {
        let mut v = vec!["--player-base".to_string(), "PlayerBase".to_string()];
        for (i, r) in fo4_vm::avstore::Role::ALL.iter().enumerate() {
            v.push("--actor-value-role".into());
            v.push(r.word().into());
            v.push(format!("test.esm:00000C1{i}"));
        }
        v
    }
    const ALL: Given = Given {
        player_base: true,
        roles: true,
        perks: false,
        measured: false,
    };

    fn scratch(tag: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("fo4-play-situation-{tag}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        d
    }

    #[test]
    fn reads_every_directive() {
        let s = Situation::parse("room.situation", FILE).unwrap();
        assert_eq!(s.directives.len(), 17);
        assert_eq!(s.name, "room.situation");
        assert_eq!(s.sha256.len(), 64);
        let (space, pos, h) = s.start().unwrap();
        assert_eq!(space.key, "test.esm:00000A01");
        assert_eq!(pos, [10.0, -20.5, 3.0]);
        assert_eq!(h, 90.0);
        assert_eq!(s.window_cell().as_deref(), Some("test.esm:00000A02"));
        assert!(s.directives.iter().any(|(_, d)| matches!(d,
            Directive::Av(Holder::Player, r, x) if r.editor_id.as_deref() == Some("Health") && *x == 100.0)));
    }

    #[test]
    fn under_the_measured_preset_no_line_turns_a_pending_rule_on() {
        let s = Situation::parse("room.situation", FILE).unwrap();
        let mut sw = store_switches();
        sw.push("--perks".into());
        sw.push(fo4_vm::preset::FLAG.into());
        let given = Given::of(&sw);
        assert!(given.measured);
        assert!(s.models(given).is_empty());
        let lines = s.jump_lines(given);
        assert!(!lines.iter().any(|l| l.starts_with("JUMP model: ")));
        assert!(!lines.iter().any(|l| l.starts_with("JUMP applied: ")));
        for l in [
            "item player test.esm:00000B01 3",
            "level 5",
            "perk test.esm:00000F01",
        ] {
            assert!(
                lines.contains(&format!("JUMP not applied: {l} ({NO_MEASURED})")),
                "{l}"
            );
        }
        let out = s.expand(sw.clone(), &scratch("measured")).unwrap();
        for x in [
            "--set-item-count",
            "--set-actor-value",
            "--player-level",
            "--set-perk",
        ] {
            assert!(!out.iter().any(|y| y == x), "{x}");
        }
        assert_eq!(out.iter().filter(|x| *x == "--inventories").count(), 0);
        // Since PK1 the preset accepts the caller's `--perks` beside it (its
        // records are measured), and still refuses the caller's
        // `--set-perk`, which the jump does not give under the preset.
        let m = fo4_vm::preset::Measured::expand(&mut out.clone())
            .unwrap()
            .unwrap();
        assert!(m.rules_on.iter().all(|(_, r)| fo4_vm::preset::supported(r)));
        let mut run = out;
        run.extend([
            "--set-perk".into(),
            "player".into(),
            "test.esm:00000F01".into(),
        ]);
        assert!(fo4_vm::preset::Measured::expand(&mut run).is_err());
    }

    #[test]
    fn the_w1_file_names_no_record() {
        let s = Situation::parse(
            "measured-w1.situation",
            include_str!("../../../apps/fo4-view/presets/measured-w1.situation"),
        )
        .unwrap();
        assert!(s.start().is_none());
        assert!(s
            .directives
            .iter()
            .all(|(_, d)| matches!(d, Directive::Label(_) | Directive::Read(_))));
        let mut sw = store_switches();
        sw.push(fo4_vm::preset::FLAG.into());
        let lines = s.jump_lines(Given::of(&sw));
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[1].starts_with("JUMP read-outs: 4 "));
    }

    #[test]
    fn the_repository_example_reads() {
        let s = Situation::parse(
            "synthetic.situation",
            include_str!("../../../examples/synthetic.situation"),
        )
        .unwrap();
        let lines = s.jump_lines(ALL);
        assert!(lines.contains(&"JUMP applied: level 5 -> --player-level 5 (the actor-value store's player level, as setlevel sets it; the store is the run's --actor-values)".to_string()));
        assert!(lines.contains(&"JUMP forced: stage QuestOne 1 -> --then QuestOne:1".to_string()));
        assert!(lines.last().unwrap().starts_with("JUMP read-outs: 6 "));
        // With play_setup's files alone (no player's base, no roles).
        let lines = s.jump_lines(Given::default());
        assert!(lines.contains(&format!("JUMP not applied: level 5 ({NO_STORE})")));
        assert!(lines.contains(&format!(
            "JUMP not applied: item player test.esm:00000B01 3 ({NO_BASE})"
        )));
    }

    #[test]
    fn refuses_what_it_does_not_know() {
        assert!(Situation::parse("x", "osp-situation 2\n").is_err());
        assert!(Situation::parse("x", "label no magic\n").is_err());
        let e = Situation::parse("x", "osp-situation 1\nteleport 1 2 3\n").unwrap_err();
        assert!(
            e.contains("line 2") && e.contains("unknown directive"),
            "{e}"
        );
        assert!(Situation::parse("x", "osp-situation 1\nstage Q x\n").is_err());
        assert!(Situation::parse("x", "osp-situation 1\nstage Q.x 1\n").is_err());
        assert!(Situation::parse("x", "osp-situation 1\nstart test.esm:1 0 0 0\n").is_err());
        assert!(Situation::parse("x", "osp-situation 1\nstart test.esm:1 0 0 inf 0\n").is_err());
        assert!(Situation::parse("x", "osp-situation 1\nitem player nokey 1\n").is_err());
        assert!(Situation::parse("x", "osp-situation 1\nhour 24\n").is_err());
        assert!(Situation::parse(
            "x",
            "osp-situation 1\nstart a.esm:1 0 0 0 0\nstart a.esm:1 0 0 0 0\n"
        )
        .is_err());
    }

    #[test]
    fn nothing_is_dropped_in_silence() {
        let s = Situation::parse("room.situation", FILE).unwrap();
        let lines = s.jump_lines(ALL);
        assert!(lines[0]
            .starts_with("JUMP test aid, not game behaviour: situation room.situation sha256 "));
        assert!(lines[0].ends_with("(a room after waking)"));
        // Every directive but the label has a line (the read-outs one in
        // all), and each model turned on one.
        assert_eq!(lines.len(), 1 + 15 + 2);
        assert!(lines
            .iter()
            .all(|l| l.starts_with("JUMP ") && !l.contains('\t')));
        let not = lines
            .iter()
            .filter(|l| l.starts_with("JUMP not applied: "))
            .count();
        // global, perk, faction, unlock, weather, hour.
        assert_eq!(not, 6);
        // With the perk model among the switches, the perk line is its
        // AddPerk at the start.
        let with = s.jump_lines(Given { perks: true, ..ALL });
        assert!(with
            .iter()
            .any(|l| l.starts_with("JUMP applied: perk ") && l.contains("-> --set-perk player ")));
        assert_eq!(
            with.iter()
                .filter(|l| l.starts_with("JUMP not applied: "))
                .count(),
            5
        );
        assert!(Given::of(&["--perks".to_string()]).perks);
        assert!(!lines.iter().any(|l| l.contains("--assume-actor-value")));
        assert!(lines.contains(&"JUMP applied: level 5 -> --player-level 5 (the actor-value store's player level, as setlevel sets it; the store is the run's --actor-values)".to_string()));
        assert!(lines.contains(&"JUMP applied: av player test.esm:00000C01/Health 100 -> --set-actor-value player test.esm:00000C01 100 (the actor-value store's base, as setav sets it; the store is the run's --actor-values)".to_string()));
        assert!(lines.contains(&"JUMP forced: stage QuestOne 5 -> --then QuestOne:5".to_string()));
        assert!(lines.contains(&"JUMP applied: item player test.esm:00000B01 3 -> --set-item-count player test.esm:00000B01 3 (the inventory model's count, as additem or removeitem to N sets it; the model is the run's --inventories)".to_string()));
        assert!(lines.contains(&"JUMP model: --inventories (the situation's item lines set the inventory model's counts; added when the run's switches lack it)".to_string()));
        assert!(lines.contains(&"JUMP model: --actor-values (the situation's av and level lines set the actor-value store; added when the run's switches lack it)".to_string()));
        assert!(lines
            .last()
            .unwrap()
            .starts_with("JUMP read-outs: 2 for the real game's console"));
        // Without the player's base the three lines are not applied, said
        // so, and no model is turned on; with the base and not the roles,
        // only the item line is applied.
        let lines = s.jump_lines(Given::default());
        let not = |l: &Vec<String>| {
            l.iter()
                .filter(|l| l.starts_with("JUMP not applied: "))
                .count()
        };
        assert_eq!(not(&lines), 6 + 3);
        assert!(!lines.iter().any(|l| l.starts_with("JUMP model: ")));
        let base = Given {
            player_base: true,
            roles: false,
            perks: false,
            measured: false,
        };
        let lines = s.jump_lines(base);
        assert_eq!(not(&lines), 6 + 2);
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.starts_with("JUMP model: "))
                .count(),
            1
        );
    }

    #[test]
    fn expands_into_the_runs_switches() {
        let s = Situation::parse("room.situation", FILE).unwrap();
        let d = scratch("expand");
        let mut before: Vec<String> = [
            "--track",
            "old.track",
            "--trigger-box",
            "--track",
            "older.track",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        before.extend(store_switches());
        let out = s.expand(before, &d).unwrap();
        let track = d.join(TRACK_FILE).to_string_lossy().into_owned();
        let mut want: Vec<String> = vec!["--trigger-box".to_string()];
        want.extend(store_switches());
        want.extend(
            [
                "--track",
                track.as_str(),
                "--then",
                "QuestOne:1",
                "--then",
                "QuestOne:5",
                "--set-item-count",
                "player",
                "test.esm:00000B01",
                "3",
                "--set-actor-value",
                "player",
                "test.esm:00000C01",
                "100",
                "--player-level",
                "5",
                "--assume-actor-at",
                "test.esm:00000D01",
                "test.esm:00000A01",
                "1",
                "2",
                "3@0",
                "--inventories",
                "--actor-values",
            ]
            .iter()
            .map(|s| s.to_string()),
        );
        assert_eq!(out, want);
        // A model the switches already turn on is not added twice; without
        // the player's base the item, av and level lines add nothing.
        let mut on = store_switches();
        on.push("--inventories".into());
        let out = s.expand(on, &d).unwrap();
        assert_eq!(out.iter().filter(|x| *x == "--inventories").count(), 1);
        assert_eq!(out.last().map(String::as_str), Some("--actor-values"));
        let out = s.expand(Vec::new(), &d).unwrap();
        assert!(!out.iter().any(|x| x == "--set-item-count"
            || x == "--set-actor-value"
            || x == "--player-level"
            || x == "--inventories"
            || x == "--actor-values"));
        assert_eq!(Given::of(&store_switches()), ALL);
        assert_eq!(
            Given::of(&store_switches()[..2]),
            Given {
                player_base: true,
                roles: false,
                perks: false,
                measured: false
            }
        );
        let t = fo4_vm::track::Track::parse(&std::fs::read_to_string(&track).unwrap()).unwrap();
        assert_eq!(t.points.len(), 1);
        assert_eq!(t.points[0].pos, [10.0, -20.5, 3.0]);
        assert_eq!(t.points[0].facing, Some(90.0));
        // Without a start the switches' own track stays.
        let s = Situation::parse("s", "osp-situation 1\nstage Q 2\n").unwrap();
        let out = s
            .expand(vec!["--track".into(), "own.track".into()], &d)
            .unwrap();
        assert_eq!(out, ["--track", "own.track", "--then", "Q:2"]);
    }

    #[test]
    fn stamps_the_outputs_once() {
        let s = Situation::parse("room.situation", FILE).unwrap();
        let d = scratch("stamp");
        std::fs::write(d.join("quest-run-census.txt"), "count\t1\n").unwrap();
        std::fs::write(d.join("play-track.txt"), "0.000 test.esm:00000A01 1 2 3\n").unwrap();
        let tl = d.join("run.timeline");
        std::fs::write(&tl, "osp-run-timeline\t1\nnote\tx\n").unwrap();
        s.stamp(&d, Some(&tl), Given::default()).unwrap();
        s.stamp(&d, Some(&tl), Given::default()).unwrap();
        let census = std::fs::read_to_string(d.join("quest-run-census.txt")).unwrap();
        assert!(census.starts_with("JUMP test aid"));
        assert_eq!(census.matches("JUMP test aid").count(), 1);
        assert!(census.ends_with("count\t1\n"));
        let track = std::fs::read_to_string(d.join("play-track.txt")).unwrap();
        assert!(track.starts_with("# JUMP test aid"));
        assert_eq!(fo4_vm::track::Track::parse(&track).unwrap().points.len(), 1);
        let t = std::fs::read_to_string(&tl).unwrap();
        assert!(t.starts_with("osp-run-timeline\t1\n# JUMP test aid"));
        assert_eq!(t.matches("JUMP test aid").count(), 1);
        fo4_scene::timeline::Timeline::parse(&t).unwrap();
        assert!(s
            .head("walker\n", Given::default())
            .starts_with("JUMP test aid"));
    }

    #[test]
    fn finds_the_timeline_the_switches_name() {
        let a: Vec<String> = ["--x", "--timeline", "a.t", "--timeline", "b.t"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(timeline_of(&a), Some(PathBuf::from("a.t")));
        assert_eq!(timeline_of(&[]), None);
    }
}
