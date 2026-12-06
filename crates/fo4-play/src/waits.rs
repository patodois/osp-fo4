//! What the displayed objective's quest waits for, for a viewer's aid
//! (`--play-objective-waits`; `spec/play.md`, On screen): when the walker
//! stands at the objective's target and the objective stays open, the
//! quest's next stages not done ([`waited_stages`]: after the highest
//! stage done, in stage order, up to [`NEXT_STAGES`]) and what in the data
//! can set each one: the stage-setter table of `fo4_vm::setters` (every
//! script's set-stage calls traced back to the engine event, fragment or
//! record field that reaches them), followed through a stage set by another
//! stage up to [`CHAIN_DEPTH`] steps. Each setter's need becomes an act in
//! generic words ([`act_of`]: use, enter, leave, talk, read, take,
//! defeat) on its subject (a placed reference, a quest alias, a record);
//! the viewer names the subject from the records at run time. That these
//! stages are the ones the objective waits on and that the person's act is
//! the one their setters name are the pending rule
//! `play_objective_waits_setters_v1`; nothing here reaches the run. The
//! table is built once on a thread of its own ([`Waiter`]), with records and
//! files of its own opened from the run's manifest (the build-ahead
//! thread's pattern, [`crate::ahead`]).
use fo4_core::{Budget, Manifest};
use fo4_plugin::{typed::Store, FormKey};
use fo4_scene::timeline::norm;
use fo4_vm::setters::{Need, On, Table};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

/// How many stages after the highest one done are read (as
/// `fo4_vm::run::NEXT_STAGES` for `--next-blockers`).
pub const NEXT_STAGES: usize = 3;
/// How many are read under `play_objective_waits_scene_lines_v1`, of which
/// the line names the acts of the first [`NEXT_STAGES`] that wait on one.
pub const NEXT_STAGES_SCENE: usize = 6;
/// How many stages set by another stage are followed back.
pub const CHAIN_DEPTH: usize = 2;
/// The most acts one answer names.
pub const MAX_ACTS: usize = 8;

/// The record types of a placed reference.
const PLACED: [[u8; 4]; 4] = [*b"REFR", *b"ACHR", *b"PGRE", *b"PHZD"];

/// The person's act a setter's need names, in generic words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Act {
    Use,
    Enter,
    Leave,
    Talk,
    Read,
    Take,
    Defeat,
}

impl Act {
    /// The verb the line shows.
    pub fn verb(self) -> &'static str {
        match self {
            Act::Use => "use",
            Act::Enter => "enter",
            Act::Leave => "leave",
            Act::Talk => "talk to",
            Act::Read => "read",
            Act::Take => "take",
            Act::Defeat => "defeat",
        }
    }
    /// Whether the play mode gives the run this act from the person's
    /// input: activation (E), the walker's entering and leaving of trigger
    /// volumes, and talk through E on a person. Reading, taking and fights
    /// are not given (`spec/play.md`).
    pub fn played(self) -> bool {
        matches!(self, Act::Use | Act::Enter | Act::Leave | Act::Talk)
    }
}

/// What an act is done on.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Subject {
    /// A placed reference.
    Placed(FormKey),
    /// A placement of a base record (which one is not stored).
    Base(FormKey),
    /// The reference a quest alias holds.
    Alias(FormKey, i16),
    /// Not named by the need (a dialogue line: the person spoken to).
    None,
    /// A dialogue line a scene action names the topic of (the scene plays
    /// it; [`scene_lines`]): read as [`Subject::None`] unless
    /// `play_objective_waits_scene_lines_v1` leaves it out.
    Scene,
}

/// One act a waited stage's setter names.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Want {
    pub stage: i32,
    pub act: Act,
    pub subject: Subject,
}

/// The act and subject of a setter's need, when it is an act of the
/// person's: an engine event on its object (`onactivate`, `ontriggerenter`,
/// `ontriggerleave`, `onread`, `oncontainerchanged`, `ondeath`,
/// `ondying`), a terminal menu item (use), a dialogue line (talk). Any
/// other need (a timer, a scene's progress, a package, a custom event) is
/// none.
pub fn act_of(need: &Need) -> Option<(Act, Subject)> {
    let subject = |o: &On| match o {
        On::Record(k, s) if PLACED.contains(s) => Subject::Placed(k.clone()),
        On::Record(_, [b'Q', b'U', b'S', b'T']) => Subject::None,
        On::Record(k, _) => Subject::Base(k.clone()),
        On::Alias(q, i) => Subject::Alias(q.clone(), *i),
        On::Unattached => Subject::None,
    };
    match need {
        Need::Event(e, o) => {
            let act = match e.as_str() {
                "onactivate" => Act::Use,
                "ontriggerenter" => Act::Enter,
                "ontriggerleave" => Act::Leave,
                "onread" => Act::Read,
                "oncontainerchanged" => Act::Take,
                "ondeath" | "ondying" => Act::Defeat,
                _ => return None,
            };
            Some((act, subject(o)))
        }
        Need::Terminal(k, _) => Some((Act::Use, Subject::Base(k.clone()))),
        Need::Line(..) => Some((Act::Talk, Subject::None)),
        _ => None,
    }
}

/// The acts that can set `stage` of `quest` in table `t`, following a
/// stage set by another stage back up to `depth` steps; deduplicated, in
/// order.
pub fn wants_of(t: &Table, quest: &FormKey, stage: i32, depth: usize) -> Vec<Want> {
    let q = norm(quest);
    let mut out: Vec<Want> = Vec::new();
    for s in t
        .setters
        .iter()
        .filter(|s| s.quest.get().map(norm).as_ref() == Some(&q) && s.stage.get() == Some(&stage))
    {
        match &s.need {
            Need::Stage(q2, n2) if depth > 0 => {
                for w in wants_of(t, q2, *n2, depth - 1) {
                    if !out.iter().any(|o| o.act == w.act && o.subject == w.subject) {
                        out.push(Want { stage, ..w });
                    }
                }
            }
            n => {
                if let Some((act, subject)) = act_of(n) {
                    if !out.iter().any(|o| o.act == act && o.subject == subject) {
                        out.push(Want {
                            stage,
                            act,
                            subject,
                        });
                    }
                }
            }
        }
        if out.len() >= MAX_ACTS {
            break;
        }
    }
    out
}

/// The quest whose stage the run set last (the run's quest log read from
/// its end) while it still runs, for `play_objective_waits_latest_stage_v1`:
/// with no objective displayed, the aid names what that quest's next stages
/// wait for. `None` when the run set no stage of a quest that runs.
pub fn latest_stage_quest(w: &fo4_vm::world::World) -> Option<FormKey> {
    w.quests.log.iter().rev().find_map(|(o, ch)| {
        if !matches!(ch, fo4_vm::quest::Change::StageSet(_)) {
            return None;
        }
        let key = w.objects.get(*o)?.key.as_deref()?;
        let k = fo4_vm::data::key_record(key)?;
        let running = w
            .quests
            .states
            .get(&fo4_vm::bind::record_key(&k))
            .is_some_and(|s| s.running == Some(true));
        running.then(|| norm(&k))
    })
}

/// The stages a quest waits on under `play_objective_waits_setters_v1`:
/// its stages after the highest one `done` says is done, not done
/// themselves, in stage order, up to [`NEXT_STAGES`] (all from the start
/// when none is done).
pub fn waited_stages(stages: &[i32], done: impl Fn(i32) -> Option<bool>) -> Vec<i32> {
    waited_stages_up_to(stages, done, NEXT_STAGES)
}

/// [`waited_stages`] up to `n` stages.
pub fn waited_stages_up_to(
    stages: &[i32],
    done: impl Fn(i32) -> Option<bool>,
    n: usize,
) -> Vec<i32> {
    let mut all: Vec<i32> = stages.to_vec();
    all.sort_unstable();
    all.dedup();
    let top = all.iter().copied().filter(|s| done(*s) == Some(true)).max();
    all.into_iter()
        .filter(|s| top.is_none_or(|t| *s > t))
        .filter(|s| done(*s) != Some(true))
        .take(n)
        .collect()
}

/// The acts of the first `n` stages among `wants` (in stage order, as the
/// waits answer them) that wait on an act at all: under
/// `play_objective_waits_scene_lines_v1` the stages read go on past those
/// only a scene or a line it plays sets, and the line names the acts of
/// the first [`NEXT_STAGES`] that wait on the person.
pub fn first_stages_with_acts(wants: Vec<Want>, n: usize) -> Vec<Want> {
    let mut stages: Vec<i32> = Vec::new();
    wants
        .into_iter()
        .filter(|w| {
            if !stages.contains(&w.stage) {
                if stages.len() >= n {
                    return false;
                }
                stages.push(w.stage);
            }
            true
        })
        .collect()
}

/// The dialogue lines (INFO, normalised keys) whose topic a scene action
/// names (any field of an action resolving to a topic, as `talk_census`
/// reads them): the scene plays them, and a stage their stage field sets
/// waits on the scene, not on the person's talk
/// (`play_objective_waits_scene_lines_v1`). Records that do not read are
/// passed over.
pub fn scene_lines(store: &Store, b: &Budget) -> std::collections::BTreeSet<FormKey> {
    use std::collections::BTreeSet;
    let mut topics: BTreeSet<FormKey> = BTreeSet::new();
    for w in store.winners() {
        if w.signature != *b"SCEN" || w.deleted {
            continue;
        }
        let k = store.overrides().form_key(w.key, store.order());
        let bb = b.child();
        let Ok(Some((r, plugin))) = store.raw_with_plugin(&k, &bb) else {
            continue;
        };
        let ctx = fo4_plugin::actor::Context {
            order: store.order(),
            plugin,
        };
        let Ok(scene) = fo4_plugin::scen::Scene::read(&r, ctx, &bb) else {
            continue;
        };
        for act in &scene.actions {
            for f in &act.fields {
                if let Some(t) = f.form.as_ref().and_then(|f| f.key.clone()) {
                    if store.signature(&t) == Some(*b"DIAL") {
                        topics.insert(norm(&t));
                    }
                }
            }
        }
    }
    let mut out = BTreeSet::new();
    for (o, topic) in store.topic_children() {
        if o.signature != *b"INFO" || o.deleted || !topics.contains(&norm(&topic)) {
            continue;
        }
        out.insert(norm(&store.overrides().form_key(o.key, store.order())));
    }
    out
}

/// A request: a quest and its waited stages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub quest: FormKey,
    pub stages: Vec<i32>,
    /// `play_objective_waits_scene_lines_v1`: a line a scene plays is no
    /// act of the person's ([`wants_of_rows_with`]).
    pub scene_lines: bool,
}

/// An answer: the request, the acts of each stage in order (or why the
/// table could not be built), and the thread's wall seconds.
pub type Answer = (Ask, Result<Vec<Want>, String>, f64);

/// The stage-setter table built from a manifest's records and scripts.
pub fn build_table(m: &Manifest) -> Result<(Table, Store), String> {
    build_table_with(m).map(|(t, s, _)| (t, s))
}

/// [`build_table`] with the lines scenes play ([`scene_lines`]).
pub fn build_table_with(
    m: &Manifest,
) -> Result<(Table, Store, std::collections::BTreeSet<FormKey>), String> {
    let store =
        Store::open(m, &Budget::new(m.limits.max_override_memory)).map_err(|e| e.to_string())?;
    let vfs =
        fo4_vfs::Vfs::mount(m, &Budget::new(m.limits.max_vfs_memory)).map_err(|e| e.to_string())?;
    let b = Budget::new(m.limits.max_memory);
    let lib =
        fo4_vm::setters::read_all_scripts(&vfs, m.limits.max_memory).map_err(|e| e.to_string())?;
    let (atts, _) = fo4_vm::setters::attachments(&store, &fo4_vm::setters::owners(&store), &b)
        .map_err(|e| e.to_string())?;
    let tree = fo4_plugin::story::Tree::read(&store, &b).map_err(|e| e.to_string())?;
    let t = fo4_vm::setters::table_with(&lib, &atts, &store, Some(&tree), &b, true)
        .map_err(|e| e.to_string())?;
    let scene = scene_lines(&store, &b);
    Ok((t, store, scene))
}

/// What a setter of the table gives the waits' line ([`wants_of`] reads
/// nothing else): a stage set by another stage, or the person's act on its
/// subject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Then {
    Stage(FormKey, i32),
    Act(Act, Subject),
}

/// One row the waits keep of the table: a setter of a constant quest
/// (normalised key) and stage whose need is a stage or one of the person's
/// acts ([`act_of`]); the setters whose need is neither give the line
/// nothing and are left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub quest: FormKey,
    pub stage: i32,
    pub then: Then,
}

/// The rows of a table, in the table's order: all the waits' line reads of
/// it, a few hundred kilobytes where the table and what built it take
/// hundreds of megabytes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rows(pub Vec<Row>);

impl Rows {
    /// The rows of `t`.
    pub fn of(t: &Table) -> Rows {
        Self::of_with(t, &std::collections::BTreeSet::new())
    }

    /// [`Rows::of`], a line in `scene` (the lines scenes play,
    /// [`scene_lines`]) kept as a talk on [`Subject::Scene`].
    pub fn of_with(t: &Table, scene: &std::collections::BTreeSet<FormKey>) -> Rows {
        let mut out = Vec::new();
        for s in &t.setters {
            let (Some(q), Some(stage)) = (s.quest.get(), s.stage.get()) else {
                continue;
            };
            let then = match &s.need {
                Need::Stage(q2, n2) => Then::Stage(norm(q2), *n2),
                Need::Line(k, _) if scene.contains(&norm(k)) => {
                    Then::Act(Act::Talk, Subject::Scene)
                }
                n => match act_of(n) {
                    Some((act, subject)) => Then::Act(act, subject),
                    None => continue,
                },
            };
            out.push(Row {
                quest: norm(q),
                stage: *stage,
                then,
            });
        }
        Rows(out)
    }

    /// One line a row: `QUEST STAGE` then `stage QUEST STAGE` or `ACT`
    /// and its subject (`placed KEY`, `base KEY`, `alias QUEST INDEX`,
    /// `none`), tab-separated (read back by [`Rows::parse`]).
    pub fn text(&self) -> String {
        use std::fmt::Write as _;
        let key = fo4_scene::timeline::key_text;
        let mut out = String::new();
        for r in &self.0 {
            let then = match &r.then {
                Then::Stage(q, n) => format!("stage\t{}\t{n}", key(q)),
                Then::Act(a, sub) => {
                    let sub = match sub {
                        Subject::Placed(k) => format!("placed\t{}", key(k)),
                        Subject::Base(k) => format!("base\t{}", key(k)),
                        Subject::Alias(q, i) => format!("alias\t{}\t{i}", key(q)),
                        Subject::None => "none".into(),
                        Subject::Scene => "scene".into(),
                    };
                    format!("{}\t{sub}", act_word(*a))
                }
            };
            let _ = writeln!(out, "{}\t{}\t{then}", key(&r.quest), r.stage);
        }
        out
    }

    /// The rows [`Rows::text`] wrote.
    pub fn parse(text: &str) -> Result<Rows, String> {
        let bad = |l: &str| format!("PlayWaitsRow: {l:?}");
        let key = |w: Option<&str>, l: &str| {
            w.and_then(fo4_scene::timeline::parse_key)
                .map(|k| norm(&k))
                .ok_or_else(|| bad(l))
        };
        let num = |w: Option<&str>, l: &str| -> Result<i32, String> {
            w.and_then(|x| x.parse().ok()).ok_or_else(|| bad(l))
        };
        let mut out = Vec::new();
        for l in text.lines().filter(|l| !l.is_empty()) {
            let mut w = l.split('\t');
            let quest = key(w.next(), l)?;
            let stage = num(w.next(), l)?;
            let then = match w.next() {
                Some("stage") => Then::Stage(key(w.next(), l)?, num(w.next(), l)?),
                Some(a) => {
                    let act = act_named(a).ok_or_else(|| bad(l))?;
                    let subject = match w.next() {
                        Some("placed") => Subject::Placed(key(w.next(), l)?),
                        Some("base") => Subject::Base(key(w.next(), l)?),
                        Some("alias") => {
                            let q = key(w.next(), l)?;
                            let i = num(w.next(), l)?;
                            Subject::Alias(q, i16::try_from(i).map_err(|_| bad(l))?)
                        }
                        Some("none") => Subject::None,
                        Some("scene") => Subject::Scene,
                        _ => return Err(bad(l)),
                    };
                    Then::Act(act, subject)
                }
                None => return Err(bad(l)),
            };
            if w.next().is_some() {
                return Err(bad(l));
            }
            out.push(Row { quest, stage, then });
        }
        Ok(Rows(out))
    }
}

/// An act's word in [`Rows::text`].
fn act_word(a: Act) -> &'static str {
    match a {
        Act::Use => "use",
        Act::Enter => "enter",
        Act::Leave => "leave",
        Act::Talk => "talk",
        Act::Read => "read",
        Act::Take => "take",
        Act::Defeat => "defeat",
    }
}

fn act_named(w: &str) -> Option<Act> {
    [
        Act::Use,
        Act::Enter,
        Act::Leave,
        Act::Talk,
        Act::Read,
        Act::Take,
        Act::Defeat,
    ]
    .into_iter()
    .find(|a| act_word(*a) == w)
}

/// [`wants_of`] over the rows the waits keep: the same acts.
pub fn wants_of_rows(rows: &Rows, quest: &FormKey, stage: i32, depth: usize) -> Vec<Want> {
    wants_of_rows_with(rows, quest, stage, depth, false)
}

/// [`wants_of_rows`]; with `scene_lines`
/// (`play_objective_waits_scene_lines_v1`) a line a scene plays
/// ([`Subject::Scene`]) is no act, without it a talk to no one named
/// ([`Subject::None`]).
pub fn wants_of_rows_with(
    rows: &Rows,
    quest: &FormKey,
    stage: i32,
    depth: usize,
    scene_lines: bool,
) -> Vec<Want> {
    let q = norm(quest);
    let mut out: Vec<Want> = Vec::new();
    for r in rows.0.iter().filter(|r| r.quest == q && r.stage == stage) {
        match &r.then {
            Then::Act(_, Subject::Scene) if scene_lines => {}
            Then::Stage(q2, n2) if depth > 0 => {
                for w in wants_of_rows_with(rows, q2, *n2, depth - 1, scene_lines) {
                    if !out.iter().any(|o| o.act == w.act && o.subject == w.subject) {
                        out.push(Want { stage, ..w });
                    }
                }
            }
            Then::Stage(..) => {}
            Then::Act(act, subject) => {
                let subject = match subject {
                    Subject::Scene => Subject::None,
                    s => s.clone(),
                };
                if !out.iter().any(|o| o.act == *act && o.subject == subject) {
                    out.push(Want {
                        stage,
                        act: *act,
                        subject,
                    });
                }
            }
        }
        if out.len() >= MAX_ACTS {
            break;
        }
    }
    out
}

/// The rows of the table built from `m` ([`build_table`], [`Rows::of`]):
/// what a process that only builds them writes out.
pub fn build_rows(m: &Manifest) -> Result<Rows, String> {
    build_table_with(m).map(|(t, _, scene)| Rows::of_with(&t, &scene))
}

/// [`build_rows`] and, from the same table, the text of its setters of
/// constant quest and stage (`fo4_vm::setters::const_setters_text`): what
/// a run's `--next-blockers` reads of the table (built with the story
/// manager's tree and the outer calls), so that a run given it builds none
/// at its end (since W2f).
pub fn build_rows_and_setters(m: &Manifest) -> Result<(Rows, String), String> {
    build_table_with(m).map(|(t, _, scene)| {
        (
            Rows::of_with(&t, &scene),
            fo4_vm::setters::const_setters_text(&t),
        )
    })
}

/// [`build_rows_and_setters`]'s parameters: the table is built with the
/// story manager's tree and the outer calls ([`build_table_with`]).
pub const SETTERS_STORY: bool = true;
pub const SETTERS_OUTER: bool = true;

/// What builds the rows for a [`Waiter`]: [`build_rows`] on the waits'
/// thread, or a caller's builder (a process of its own, whose memory goes
/// with it). The flag is set when the waiter is dropped: a builder that
/// can stop early stops then (since W2e).
pub type RowsBuilder = Box<dyn FnOnce(&Manifest, &AtomicBool) -> Result<Rows, String> + Send>;

/// One thread that builds the table at its first request and then answers
/// each request (the newest of those queued).
pub struct Waiter {
    /// An ask, or `None` to build the table without one
    /// ([`Waiter::build_now`]).
    to: Option<Sender<Option<Ask>>>,
    from: Receiver<Answer>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// Set as the waiter is dropped ([`RowsBuilder`]).
    stop: Arc<AtomicBool>,
}

impl Waiter {
    pub fn spawn(m: Manifest) -> Result<Self, String> {
        Self::spawn_with(m, Box::new(|m: &Manifest, _: &AtomicBool| build_rows(m)))
    }

    /// [`Waiter::spawn`] whose rows `build` gives, once, at the first
    /// request.
    pub fn spawn_with(m: Manifest, build: RowsBuilder) -> Result<Self, String> {
        let (to, requests) = channel::<Option<Ask>>();
        let (answers, from) = channel::<Answer>();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("play objective waits".into())
            .spawn(move || {
                let mut rows: Option<Result<Rows, String>> = None;
                let mut build = Some(build);
                while let Ok(mut next) = requests.recv() {
                    while let Ok(newer) = requests.try_recv() {
                        // The newest ask; a build without one keeps it.
                        if newer.is_some() || next.is_none() {
                            next = newer;
                        }
                    }
                    let started = std::time::Instant::now();
                    let t = rows.get_or_insert_with(|| match build.take() {
                        Some(b) => b(&m, &stopped),
                        None => Err("PlayWaitsRows: no builder".into()),
                    });
                    let Some(next) = next else {
                        continue;
                    };
                    let r = match t {
                        Ok(t) => {
                            let mut all = Vec::new();
                            for s in &next.stages {
                                all.extend(wants_of_rows_with(
                                    t,
                                    &next.quest,
                                    *s,
                                    CHAIN_DEPTH,
                                    next.scene_lines,
                                ));
                            }
                            Ok(all)
                        }
                        Err(e) => Err(e.clone()),
                    };
                    let secs = started.elapsed().as_secs_f64();
                    if answers.send((next, r, secs)).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| format!("PlayObjectiveWaits: {e}"))?;
        Ok(Self {
            to: Some(to),
            from,
            thread: Some(thread),
            stop,
        })
    }

    pub fn ask(&mut self, ask: Ask) {
        if let Some(to) = &self.to {
            let _ = to.send(Some(ask));
        }
    }

    /// Has the table built now if it is not yet, with no ask to answer
    /// (since W2f: once the window has settled, for the run's saving).
    pub fn build_now(&mut self) {
        if let Some(to) = &self.to {
            let _ = to.send(None);
        }
    }

    /// The newest answer arrived since the last call, if any.
    pub fn poll(&mut self) -> Option<Answer> {
        let mut last = None;
        while let Ok(a) = self.from.try_recv() {
            last = Some(a);
        }
        last
    }
}

impl Drop for Waiter {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.to = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fo4_vm::setters::{Resolved, Setter};

    fn key(id: u32) -> FormKey {
        FormKey {
            plugin: "t.esm".into(),
            object_id: id,
        }
    }
    fn setter(quest: u32, stage: i32, need: Need) -> Setter {
        Setter {
            quest: Resolved::Const(key(quest)),
            stage: Resolved::Const(stage),
            kind: String::new(),
            need,
            depth: 0,
            site: String::new(),
        }
    }

    #[test]
    fn the_waited_stages_come_after_the_highest_one_done() {
        let stages = [10, 20, 22, 25, 30, 32, 34, 40, 50];
        let done = |s: i32| Some([10, 20, 22, 30].contains(&s));
        // 25 is not done but lies before 30, the highest done.
        assert_eq!(waited_stages(&stages, done), vec![32, 34, 40]);
        assert_eq!(waited_stages(&stages, |_| Some(false)), vec![10, 20, 22]);
        assert!(waited_stages(&stages, |_| Some(true)).is_empty());
    }

    #[test]
    fn a_setters_need_is_the_persons_act_on_its_subject() {
        let ev = |e: &str, o: On| Need::Event(e.into(), o);
        assert_eq!(
            act_of(&ev("onactivate", On::Record(key(5), *b"REFR"))),
            Some((Act::Use, Subject::Placed(key(5))))
        );
        assert_eq!(
            act_of(&ev("ontriggerenter", On::Record(key(6), *b"REFR"))),
            Some((Act::Enter, Subject::Placed(key(6))))
        );
        assert_eq!(
            act_of(&ev("ondeath", On::Alias(key(1), 92))),
            Some((Act::Defeat, Subject::Alias(key(1), 92)))
        );
        assert_eq!(
            act_of(&ev("onread", On::Record(key(7), *b"BOOK"))),
            Some((Act::Read, Subject::Base(key(7))))
        );
        assert_eq!(
            act_of(&Need::Line(key(8), true)),
            Some((Act::Talk, Subject::None))
        );
        assert_eq!(act_of(&ev("ontimer", On::Record(key(1), *b"QUST"))), None);
        assert_eq!(act_of(&Need::Custom), None);
        assert!(Act::Use.played() && !Act::Defeat.played() && !Act::Read.played());
    }

    #[test]
    fn a_stage_set_by_another_stage_is_followed_back() {
        let t = Table {
            setters: vec![
                // Stage 34 of quest 1 is set by stage 2 of quest 3, which
                // a trigger sets; a timer also sets 34 (not an act).
                setter(1, 34, Need::Stage(key(3), 2)),
                setter(
                    1,
                    34,
                    Need::Event("ontimer".into(), On::Record(key(1), *b"QUST")),
                ),
                setter(
                    3,
                    2,
                    Need::Event("ontriggerenter".into(), On::Record(key(9), *b"REFR")),
                ),
                setter(
                    1,
                    40,
                    Need::Event("onactivate".into(), On::Record(key(5), *b"REFR")),
                ),
            ],
            ..Table::default()
        };
        let w = wants_of(&t, &key(1), 34, CHAIN_DEPTH);
        assert_eq!(
            w,
            vec![Want {
                stage: 34,
                act: Act::Enter,
                subject: Subject::Placed(key(9))
            }]
        );
        // Not followed with no depth left.
        assert!(wants_of(&t, &key(1), 34, 0).is_empty());
        // The quest's key is compared case-blind on its plugin.
        let upper = FormKey {
            plugin: "T.ESM".into(),
            object_id: 1,
        };
        assert_eq!(wants_of(&t, &upper, 40, 0).len(), 1);
    }

    /// The rows kept of a table give the waits' line the same acts as the
    /// table, and read back from their text unchanged.
    #[test]
    fn the_rows_kept_give_the_same_acts_and_read_back() {
        let t = Table {
            setters: vec![
                setter(1, 34, Need::Stage(key(3), 2)),
                setter(
                    1,
                    34,
                    Need::Event("ontimer".into(), On::Record(key(1), *b"QUST")),
                ),
                setter(
                    3,
                    2,
                    Need::Event("ontriggerenter".into(), On::Record(key(9), *b"REFR")),
                ),
                setter(3, 2, Need::Line(key(8), true)),
                setter(1, 40, Need::Event("ondeath".into(), On::Alias(key(1), 92))),
                setter(
                    1,
                    41,
                    Need::Event("onread".into(), On::Record(key(7), *b"BOOK")),
                ),
            ],
            ..Table::default()
        };
        let rows = Rows::of(&t);
        // The timer gives the line nothing: not kept.
        assert_eq!(rows.0.len(), 5);
        for (q, st) in [(1, 34), (3, 2), (1, 40), (1, 41), (1, 99)] {
            for depth in [0, CHAIN_DEPTH] {
                assert_eq!(
                    wants_of_rows(&rows, &key(q), st, depth),
                    wants_of(&t, &key(q), st, depth)
                );
            }
        }
        let back = Rows::parse(&rows.text()).unwrap();
        assert_eq!(back, rows);
        assert!(Rows::parse("t.esm:00000001\t3\tswim\tnone\n").is_err());
    }

    /// The 42nd B stood at the shut front door reading `next: talk to
    /// someone`: the stage waited on was set by a line a scene plays at the
    /// door, and the door was the next act. Under
    /// `play_objective_waits_scene_lines_v1` such a line is no act of the
    /// person's, the stages read go on past those only scenes set, and the
    /// acts named are those of the first stages that wait on an act.
    #[test]
    fn a_line_a_scene_plays_is_not_the_persons_talk() {
        let t = Table {
            setters: vec![
                setter(1, 92, Need::Line(key(8), false)),
                setter(1, 93, Need::Line(key(20), false)),
                setter(
                    1,
                    97,
                    Need::Event("onactivate".into(), On::Alias(key(1), 10)),
                ),
                setter(1, 110, Need::Line(key(9), false)),
            ],
            ..Table::default()
        };
        // Lines 8 and 20 are played by a scene; line 9 is not.
        let scene: std::collections::BTreeSet<FormKey> = [key(8), key(20)].into_iter().collect();
        let rows = Rows::of_with(&t, &scene);
        assert_eq!(Rows::parse(&rows.text()).unwrap(), rows);
        let all = |on: bool| -> Vec<Want> {
            let stages = waited_stages_up_to(&[90, 92, 93, 97, 110], |s| Some(s == 90), 6);
            stages
                .iter()
                .flat_map(|s| wants_of_rows_with(&rows, &key(1), *s, CHAIN_DEPTH, on))
                .collect()
        };
        // Off: the scene's line is a talk to no one named, as before.
        let off = all(false);
        assert_eq!(off[0].stage, 92);
        assert_eq!(off[0].subject, Subject::None);
        assert_eq!(
            wants_of_rows(&rows, &key(1), 92, 0),
            wants_of(&t, &key(1), 92, 0)
        );
        // On: the door (stage 97) comes first.
        let on = first_stages_with_acts(all(true), 1);
        assert_eq!(
            on,
            vec![Want {
                stage: 97,
                act: Act::Use,
                subject: Subject::Alias(key(1), 10)
            }]
        );
        let on = first_stages_with_acts(all(true), 3);
        assert_eq!(
            on.iter().map(|w| w.stage).collect::<Vec<_>>(),
            vec![97, 110]
        );
        assert!(on.iter().all(|w| w.stage != 92));
    }

    /// Since W2e: dropping a waiter whose builder is still building tells
    /// it to stop, and the drop returns once it has.
    #[test]
    fn a_waiter_dropped_while_building_stops_its_builder() {
        let m = Manifest {
            game: fo4_core::Game::Fallout4,
            archive_invalidation: None,
            root: std::path::PathBuf::from("."),
            language: "english".into(),
            plugins: vec![],
            mounts: vec![],
            required_masters: vec![],
            excluded: vec![],
            build: None,
            limits: fo4_core::Limits::default(),
        };
        let (began, building) = channel::<()>();
        let saw = Arc::new(AtomicBool::new(false));
        let told = Arc::clone(&saw);
        let mut w = Waiter::spawn_with(
            m,
            Box::new(move |_: &Manifest, stop: &AtomicBool| {
                let _ = began.send(());
                let started = std::time::Instant::now();
                while !stop.load(Ordering::SeqCst) {
                    if started.elapsed().as_secs() > 60 {
                        return Err("never told to stop".into());
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                told.store(true, Ordering::SeqCst);
                Err("stopped".into())
            }),
        )
        .unwrap();
        w.ask(Ask {
            quest: key(1),
            stages: vec![10],
            scene_lines: false,
        });
        building.recv().unwrap();
        let dropping = std::time::Instant::now();
        drop(w);
        assert!(saw.load(Ordering::SeqCst));
        assert!(dropping.elapsed().as_secs_f64() < 10.0);
    }

    /// Since W2f: a build asked without an ask builds the table once and
    /// answers nothing; the next ask is answered from it, not built again.
    #[test]
    fn a_build_without_an_ask_builds_once_and_answers_nothing() {
        let m = Manifest {
            game: fo4_core::Game::Fallout4,
            archive_invalidation: None,
            root: std::path::PathBuf::from("."),
            language: "english".into(),
            plugins: vec![],
            mounts: vec![],
            required_masters: vec![],
            excluded: vec![],
            build: None,
            limits: fo4_core::Limits::default(),
        };
        let (built, builds) = channel::<()>();
        let mut w = Waiter::spawn_with(
            m,
            Box::new(move |_: &Manifest, _: &AtomicBool| {
                let _ = built.send(());
                Ok(Rows(vec![Row {
                    quest: key(1),
                    stage: 10,
                    then: Then::Act(Act::Use, Subject::Placed(key(2))),
                }]))
            }),
        )
        .unwrap();
        w.build_now();
        builds
            .recv_timeout(std::time::Duration::from_secs(30))
            .unwrap();
        w.build_now();
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(w.poll().is_none());
        w.ask(Ask {
            quest: key(1),
            stages: vec![10],
            scene_lines: false,
        });
        let started = std::time::Instant::now();
        let got = loop {
            if let Some(a) = w.poll() {
                break a;
            }
            assert!(started.elapsed().as_secs() < 30);
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert_eq!(got.0.stages, vec![10]);
        assert_eq!(got.1.unwrap().len(), 1);
        assert!(builds.try_recv().is_err(), "built once");
    }
}
