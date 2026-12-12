//! The window's play mode (`--play-run`, `spec/play.md`): `quest_run
//! new-game` on its own thread (`fo4_play::link`), fed each frame with the
//! walker's feet, the frame clock and the activation key's target, and the
//! run's second, last stage and spoken lines shown in the title bar. The
//! loop's pieces are tested headless (`fo4_play::link::Frames`, the pick);
//! the window itself has not been opened by anyone (no one can sit at the
//! machine): the play mode's tested path is `play_run`.
//!
//! With `--play-input FILE` the run is driven instead by `play_run`'s
//! walker (`fo4_play::walker::Walker`, built from the same play options
//! through `crate::play_switches`) and that scripted input, on the run's
//! thread, held back by the window's clock ([`Gate`]); the window draws
//! from the walker's eye ([`Seen`]) and loads the cell the walker's walking
//! world was last built about.
#[cfg(feature = "script-event")]
pub use enabled::*;

/// Without the interpreter the play mode cannot start.
#[cfg(not(feature = "script-event"))]
#[derive(Debug)]
pub enum PlayRun {}

#[cfg(not(feature = "script-event"))]
impl PlayRun {
    pub fn wants_live(&self) -> bool {
        match *self {}
    }
    pub fn scripted(&self) -> bool {
        match *self {}
    }
}

#[cfg(not(feature = "script-event"))]
pub fn start(_: &crate::cli::Play, _: &mut crate::cli::Scene) -> Result<PlayRun, String> {
    Err("--play-run needs a viewer built with --features script-event".into())
}

#[cfg(feature = "script-event")]
mod enabled {
    use fo4_play::link::{self, Frames, Status, ToRun};
    use fo4_play::live::{Decision, Live, Piece, RefInfo, RunState};
    use fo4_play::{Driver, Next, View};
    use fo4_plugin::FormKey;
    use std::cell::RefCell;
    use std::collections::{BTreeMap, BTreeSet};
    use std::fmt::Write as _;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{channel, Receiver, Sender};
    use std::sync::{Arc, Condvar, Mutex};

    /// What the window's live world needs from the load
    /// (`--play-live-world`).
    pub struct LiveLoad {
        pub dormant: Piece,
        pub info: BTreeMap<FormKey, RefInfo>,
        pub space: FormKey,
        /// The placed reference of each drawn instance tag.
        pub tags: BTreeMap<u32, FormKey>,
        /// The walking world as loaded (a copy of the window's).
        pub world: Option<fo4_walk::World>,
    }

    /// The scene's references the run may enable, drawn for the window to
    /// hide or show: the initially disabled ones loaded and put in after
    /// the instances, the instances an enable parent disables made enabled.
    pub struct Dormant {
        loaded_from: usize,
        forced: Vec<(usize, Option<bool>)>,
    }

    /// Puts the references the run may enable into the scene before its
    /// draw list is built ([`undraw_dormant`] after).
    pub fn draw_dormant(
        scene: &mut fo4_scene::Scene,
        loader: &mut fo4_scene::Loader<'_>,
        budget: &fo4_core::Budget,
    ) -> fo4_core::Result<Dormant> {
        let loaded_from = scene.instances.len();
        let mut forced = Vec::new();
        for (k, i) in scene.instances.iter_mut().enumerate() {
            if i.disabled_by_enable_parent() {
                forced.push((k, i.enable.as_ref().and_then(|p| p.enabled)));
                i.set_enabled(Some(true));
            }
        }
        let keys: Vec<FormKey> = scene.disabled.iter().map(|c| c.key.clone()).collect();
        for k in keys {
            let scope = budget.child();
            if let Ok(i) = loader.instance(&k, &scope) {
                scope.commit(budget)?;
                scene.assets.extend_from_slice(&i.assets);
                scene.instances.push(i);
            }
        }
        scene.assets.sort_unstable();
        scene.assets.dedup();
        println!(
            "play: {} initially disabled references and {} instances an enable parent disables drawn for the live world (hidden until the run enables them)",
            scene.instances.len() - loaded_from,
            forced.len()
        );
        Ok(Dormant {
            loaded_from,
            forced,
        })
    }

    /// Takes the references [`draw_dormant`] put in out again.
    pub fn undraw_dormant(scene: &mut fo4_scene::Scene, d: Dormant) {
        scene.instances.truncate(d.loaded_from);
        for (k, was) in d.forced {
            if let Some(i) = scene.instances.get_mut(k) {
                i.set_enabled(was);
            }
        }
    }
    /// The window's link to the run: what the frame system needs.
    pub struct PlayRun {
        pub frames: Frames,
        /// [`PlayRun::close`] was done (since W2h).
        closed: bool,
        to_run: Sender<ToRun>,
        status: Mutex<Receiver<Status>>,
        thread: Option<link::RunThread>,
        pub last: Status,
        /// The run's last enable or disable of each reference.
        pub visibility: std::collections::BTreeMap<FormKey, bool>,
        pub reach: Option<f64>,
        pub bounds: bool,
        /// The placed reference of each source of the walking world and
        /// the object bounds of those with no collision (from the load).
        pub refs: Vec<Option<FormKey>>,
        pub boxes: fo4_play::pick::Boxes,
        /// Activations sent: (second, what the ray met).
        pub activations: Vec<(f64, String)>,
        /// `--play-live-world` asked for.
        live_asked: bool,
        nowait: bool,
        /// `--play-collision-child-flag-agrees`: the window's live world
        /// decides as the run's walker does.
        child_flag_agrees: bool,
        /// The live world and the drawn references by instance tag.
        pub live: Option<(Live, BTreeMap<u32, FormKey>)>,
        /// The run's last state, and how many times it was applied.
        state: Option<RunState>,
        pub generation: u64,
        /// The run's last state the live world applied (applied again to
        /// the live world of a cell loaded later).
        applied: Option<RunState>,
        /// `--play-input` or `--play-keys`: the scripted run.
        scripted: Option<Scripted>,
        /// `--play-keys-from`: the synthetic person's events and the
        /// walking speed it steers at (taken by the window).
        pub synthetic: Option<(Vec<crate::person::Timed>, f64)>,
        /// `--play-keys-after FILE`: the heading and pitch the recorded
        /// input last gave by `--play-from`'s second, the window's look at
        /// the hand-over ([`after_look`]).
        pub after_look: Option<(f64, f64)>,
        /// The pad read with the keys: the synthetic person's `pad` lines
        /// or `--play-pad` (taken by the window, `crate::pad`).
        pub pad: Option<crate::pad::Wanted>,
        /// The viewport's crosshair and lines (`--play-hud`, on with
        /// `--play-keys`; `crate::hud`).
        pub hud: bool,
        /// `--debug-walk-lines` (a debug tool): the walking world's shapes
        /// near the walker drawn over the picture ([`WalkLines`]).
        pub walk_lines: bool,
        /// `--measured` among the run's switches and `--play-situation
        /// FILE`: the title's first words, so a session under the measured
        /// preset says so and a jumped one can never pass for a played one.
        pub jump: Option<String>,
    }

    /// How far from the walker's feet (units) the walking world's shapes
    /// are drawn with `--debug-walk-lines`, how far the feet move before
    /// they are read again, and the most segments drawn (a tool's bounds:
    /// cheap, and nothing read when the switch is off).
    pub const WALK_LINES_RADIUS: f64 = 400.0;
    pub const WALK_LINES_MOVE: f64 = 16.0;
    pub const WALK_LINES_MAX: usize = 60_000;

    /// `--debug-walk-lines`: the walking world's solid shapes within
    /// [`WALK_LINES_RADIUS`] of the walker's feet as segments
    /// (`fo4_play::lines::near`), read on the run's thread when the feet
    /// moved [`WALK_LINES_MOVE`] or the walking world changed, numbered.
    #[derive(Debug, Clone, Default)]
    pub struct WalkLines {
        pub generation: u64,
        pub at: [f64; 3],
        /// The walking world's state the segments were read in: hidden
        /// sources, entries, and the live world's applies, holds and
        /// releases.
        pub state: (usize, usize, u64, u64, u64),
        pub segments: Vec<fo4_play::lines::Segment>,
    }

    /// `--play-from`: the second the run goes to unpaced, whether the gate
    /// was opened to it, since when the window stood ready there, and
    /// whether the window's pace took over.
    struct PlayFrom {
        at: f64,
        opened: bool,
        ready_since: Option<std::time::Instant>,
        done: bool,
        /// The window stood ready at the second (the hand-over), and the
        /// person has given a key since (the clock is held till then).
        there: bool,
        keyed: bool,
    }

    /// Where a later start stands (`--play-from`, viewer policy since the
    /// forty-first round): the run going to its second, the window drawing
    /// only `preparing: S of T s`; or there, the clock held until the
    /// person's first key, `ready - press any key` on the status line.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub enum FromStage {
        Preparing { now: f64, at: f64 },
        Ready,
    }

    /// The status line's words for a later start's stage.
    /// [`PlayRun::seek_skips_loads`] on its parts: a seek not done and not
    /// there, the run's second `t` short of the second `at` and the run not
    /// waiting at it.
    pub fn seek_short(done: bool, there: bool, t: f64, at: f64, waits: bool) -> bool {
        !done && !there && t < at && !waits
    }

    pub fn from_words(stage: FromStage) -> String {
        match stage {
            FromStage::Preparing { now, at } => {
                format!("preparing: {:.0} of {:.0} s", now.min(at).floor(), at)
            }
            FromStage::Ready => "ready - press any key".to_string(),
        }
    }

    /// Whether a later start's clock runs at the hand-over: the window has
    /// stood ready there [`FROM_SETTLE_SECONDS`] (`ready_for` wall
    /// seconds) and the person has given a key (`keyed`); the 39th F's run
    /// went on 237 s before the person looked.
    pub fn from_released(ready_for: f64, keyed: bool) -> bool {
        ready_for >= FROM_SETTLE_SECONDS && keyed
    }

    /// Whether a frame's commands hold a key of the person's (not only a
    /// look): what ends a later start's hold at the hand-over.
    pub fn has_key(commands: &[fo4_play::input::Command]) -> bool {
        use fo4_play::input::Command;
        commands
            .iter()
            .any(|c| !matches!(c, Command::Face(_) | Command::Pitch(_)))
    }

    /// Wall seconds the window holds the play clock at `--play-from`'s
    /// second once its cell is drawn, for the cast and the exposure to come
    /// (viewer policy).
    pub const FROM_SETTLE_SECONDS: f64 = 4.0;

    /// The window's side of the scripted run (`--play-input`).
    struct Scripted {
        gate: Arc<Gate>,
        seen: Arc<Mutex<Seen>>,
        /// The scene's switches, for the cells loaded later.
        scene: crate::cli::Scene,
        /// The cell drawn (`None`: the caller's CELL was not given as a key).
        drawn: Option<FormKey>,
        /// A cell being loaded: when, for which second of the run.
        loading: Option<Loading>,
        shots: Option<(String, f64)>,
        /// `--play-shots-between FROM TO EVERY`.
        shots_between: Vec<[f64; 3]>,
        /// `--play-from SECONDS`: the second, whether the gate was opened
        /// to it, and since when the window stood ready there.
        from: Option<PlayFrom>,
        /// `--timeline-cast`: the cast's worker and what it built.
        cast: Option<CastWork>,
        /// `--play-keys`: a person's keys drive the walker.
        keys: bool,
        /// The play data thread ([`data_worker`]), started with the run:
        /// the cell loads and the cast's builds.
        data: Sender<DataAsk>,
        /// Set when a cell load is asked of the play data thread, cleared
        /// when it starts it: a cast being built gives way.
        cell_asked: Arc<AtomicBool>,
        /// The window's first cell, until [`PlayRun::prepare`] asks the
        /// play data thread to read it again.
        prepare: Option<(Box<crate::cli::Scene>, bool)>,
        /// The space and grid square last asked to be drawn ahead
        /// ([`PlayRun::draw_ahead`], since W2d).
        ahead_sent: Option<(FormKey, [i32; 2])>,
    }

    /// A cell load asked of the play data thread: the scene's switches for
    /// the cell, the live world, where the result goes and when it was
    /// asked.
    struct CellAsk {
        scene: Box<crate::cli::Scene>,
        cell: FormKey,
        live: bool,
        at: f64,
        started: std::time::Instant,
        reply: Sender<Result<Reloaded, String>>,
        /// The cell drawn when it was asked (`None`: not as a key).
        from: Option<FormKey>,
        /// `--timeline-cast`: the new cell's cast, built right after the
        /// cell on the play data thread (viewer policy).
        cast: Option<CastAsk>,
    }

    /// A cell asked to be drawn ahead of a ride's crossing (viewer policy,
    /// since W2d): the space beyond the ride's load door and the grid
    /// square of the door's place in it (its cell found on the play data
    /// thread, `fo4_play::world::start_cell`), the scene's switches, the
    /// live world, the run's second and the cell drawn when asked.
    struct AheadAsk {
        scene: Box<crate::cli::Scene>,
        space: FormKey,
        square: [i32; 2],
        live: bool,
        at: f64,
        from: Option<FormKey>,
    }

    /// The memory (MiB) the machine must have available for the window to
    /// draw a ride's far cell ahead (viewer policy, since W2d): holding it
    /// beside the cell drawn costs about 310 MiB (W2c, the surface's
    /// drawing beside the vault's); the two-core machine had 1206 MB
    /// available at the vault's exit and 1895 MB on the lift. Below it, or
    /// unread, the cell is loaded at the crossing as before.
    pub const DRAW_AHEAD_FREE_MIB: u64 = 1024;

    /// Whether a cell is drawn ahead with `available` MiB available
    /// ([`DRAW_AHEAD_FREE_MIB`]; `None`: not read).
    pub fn draws_ahead(available: Option<u64>) -> bool {
        available.is_some_and(|m| m >= DRAW_AHEAD_FREE_MIB)
    }

    /// The memory (MiB) the machine must have available for the play data
    /// thread to keep a load's assets for the next one (viewer policy,
    /// since W2f): the kept files, models and asset graph hold some 0.5 to
    /// 0.9 GiB (`load::KEPT_FILES_MAX`, `load::KEPT_MODELS_MAX`,
    /// `load::KEPT_ASSETS_MAX`; headless on W2c-X's loads 490 MiB less
    /// settled without the files and models, the next loads 0.7 s slower).
    /// Below it the kept assets are dropped after the load, the next load
    /// reading its files again; on the two-core machine with 8 GB the
    /// window had 289 MB available at W2e-X's keys. Unread: kept, as
    /// before. `FO4_VIEW_KEPT_FREE_MIB` sets another (measurement only).
    pub const KEPT_FREE_MIB: u64 = 1024;

    /// How often at most the play data thread reads the machine's memory
    /// for [`KEPT_FREE_MIB`] (seconds). On Windows a read takes about a
    /// second of the thread; it is still made four times as often there,
    /// because a machine whose graphics memory is the system's own can lose
    /// the headroom between two loads (W2i).
    pub const KEPT_FREE_READ_SECONDS: f64 = if cfg!(windows) { 15.0 } else { 60.0 };

    /// [`KEPT_FREE_MIB`], or `FO4_VIEW_KEPT_FREE_MIB` when set.
    fn kept_free_mib() -> u64 {
        std::env::var("FO4_VIEW_KEPT_FREE_MIB")
            .ok()
            .and_then(|x| x.parse().ok())
            .unwrap_or(KEPT_FREE_MIB)
    }

    /// Whether a load's assets are kept for the next with `available` MiB
    /// available and `least` asked ([`KEPT_FREE_MIB`]; `None`: not read,
    /// kept).
    pub fn keeps_assets(available: Option<u64>, least: u64) -> bool {
        available.is_none_or(|m| m >= least)
    }

    /// After a load on the play data thread: the kept assets dropped when
    /// the machine is short of memory ([`KEPT_FREE_MIB`]), its memory read
    /// at most every [`KEPT_FREE_READ_SECONDS`] (`last`: the last read).
    fn trim_kept(
        kept: &mut crate::load::KeptAssets<'_>,
        last: &mut Option<std::time::Instant>,
        after: &str,
    ) {
        if kept.assets.is_none()
            || last.is_some_and(|t| t.elapsed().as_secs_f64() < KEPT_FREE_READ_SECONDS)
        {
            return;
        }
        *last = Some(std::time::Instant::now());
        let least = kept_free_mib();
        let free = crate::free_memory::available_mib();
        if !keeps_assets(free, least) {
            kept.assets = None;
            println!(
                "play: the assets kept for the next load dropped after {after}: {} MiB available, at least {least} asked to keep them (viewer policy)",
                free.map_or("not read".to_string(), |m| m.to_string())
            );
        }
    }

    /// A cell drawn ahead and kept for its crossing: the cell, the run's
    /// second it was asked at, its load's seconds and the load.
    struct Ready<T> {
        cell: FormKey,
        at: f64,
        seconds: f64,
        value: T,
    }

    /// The load kept ahead when `cell` is the one asked (taken); any other
    /// is dropped (`Err` with its cell), so no more than one is held.
    fn take_ready<T>(
        ready: &mut Option<Ready<T>>,
        cell: &FormKey,
    ) -> Result<Option<Ready<T>>, FormKey> {
        match ready.take() {
            Some(r) if r.cell == *cell => Ok(Some(r)),
            Some(r) => Err(r.cell),
            None => Ok(None),
        }
    }

    /// An ask taken by the play data thread: a cell drawn ahead kept
    /// aside (the newest; done only when nothing else is asked), the rest
    /// queued in the order asked.
    fn route_ask(
        queue: &mut std::collections::VecDeque<DataAsk>,
        ahead: &mut Option<AheadAsk>,
        a: DataAsk,
    ) {
        match a {
            DataAsk::Ahead(x) => *ahead = Some(x),
            other => queue.push_back(other),
        }
    }

    /// The window's cast (`--play-run ... --timeline-cast`): the play data
    /// thread builds the run's actors of a cell at a second of the run's
    /// timeline ([`crate::timeline::cast_scene`]).
    struct CastWork {
        to: Sender<DataAsk>,
        from: Mutex<Receiver<CastDone>>,
        /// The request on its way: its cell and signature.
        asked: Option<(FormKey, CastSig)>,
        /// The signature of the cast drawn (or being uploaded) and its cell.
        built: Option<(FormKey, CastSig)>,
        /// The timeline's relevant event seconds, of the snapshot `gen`.
        times: (u64, Vec<f64>),
        /// Builds drawn, for the report.
        builds: u64,
    }

    impl CastWork {
        /// The signature of the cast at `second` of timeline `t` (snapshot
        /// `gen`): its cast events up to that second.
        fn signature(
            &mut self,
            t: &fo4_scene::timeline::Timeline,
            gen: u64,
            second: f64,
        ) -> CastSig {
            if self.times.0 != gen {
                let mut times: Vec<f64> = t
                    .events
                    .iter()
                    .filter(|e| cast_event(&e.what))
                    .map(|e| e.t)
                    .collect();
                times.sort_by(f64::total_cmp);
                self.times = (gen, times);
            }
            self.times.1.partition_point(|x| *x <= second)
        }
    }

    /// What decides the cast of a cell at a second: the timeline's
    /// actor, visibility, death and sit events up to that second (their
    /// count).
    type CastSig = usize;

    struct CastAsk {
        cell: FormKey,
        timeline: Arc<fo4_scene::timeline::Timeline>,
        second: f64,
        sig: CastSig,
    }

    /// The cast built for a cell and signature; `Ok(None)`: set aside
    /// unbuilt because a cell load was asked.
    type CastDone = (
        FormKey,
        CastSig,
        Result<Option<crate::timeline::CastScene>, String>,
    );

    /// The timeline's events a cast depends on: an actor's place, a
    /// visibility change, a death, a sit or a get-up.
    fn cast_event(w: &fo4_scene::timeline::What) -> bool {
        use fo4_scene::timeline::What;
        match w {
            What::Actor { .. } | What::Visibility { .. } => true,
            What::Note(t) => fo4_scene::timeline::body_note(t).is_some(),
            _ => false,
        }
    }

    /// What the play data thread is asked: a cast, a cell load, or the
    /// window's first cell read again for the assets it leaves the first
    /// change of cell (`Prepare`: the scene's switches and the live world;
    /// what it draws is dropped).
    enum DataAsk {
        Cast(CastAsk),
        Cell(CellAsk),
        Prepare(Box<crate::cli::Scene>, bool),
        /// A cell drawn ahead of a ride's crossing (since W2d).
        Ahead(AheadAsk),
    }

    /// Whether two cells lie in one worldspace (both exterior cells of it),
    /// so that what is placed in one stands where it stands in the other.
    fn same_world(store: &fo4_plugin::typed::Store, a: &FormKey, b: &FormKey) -> bool {
        let norm = fo4_scene::timeline::norm;
        match (store.world(a), store.world(b)) {
            (Some(x), Some(y)) => norm(&x) == norm(&y),
            _ => false,
        }
    }

    /// Whether the grid squares loaded about two exterior cells of one
    /// worldspace meet (each cell's grid within `around` steps of a square
    /// of the other's: at most twice `around` apart on either axis). `None`
    /// when either is no exterior cell with a grid, or they lie in two
    /// worldspaces.
    pub fn squares_meet(from: Option<[i32; 2]>, to: Option<[i32; 2]>, around: u32) -> Option<bool> {
        let (a, b) = (from?, to?);
        let reach = 2 * i64::from(around);
        let d = (i64::from(a[0]) - i64::from(b[0]))
            .abs()
            .max((i64::from(a[1]) - i64::from(b[1])).abs());
        Some(d <= reach)
    }

    /// The kept assets are dropped before a cell load whose squares meet
    /// none of the cell drawn's (viewer policy, since the fiftieth round):
    /// both exterior cells, of two worldspaces or of one with no grid
    /// square loaded about the one within `around` of the other (interior
    /// cells keep them). The files, models and parsed graph the window
    /// kept from a place it left (the first cell and the seek's casts at a
    /// `--play-from` hand-over) are not read again there, and holding them
    /// through the new cell's load and upload made the window's peak.
    fn drops_kept(
        store: &fo4_plugin::typed::Store,
        from: &FormKey,
        to: &FormKey,
        around: u32,
    ) -> bool {
        let (Some(_), Some(_)) = (store.world(from), store.world(to)) else {
            return false;
        };
        if !same_world(store, from, to) {
            return true;
        }
        let b = fo4_core::Budget::new(1 << 24);
        let grid = |k: &FormKey| fo4_scene::grid::grid_of(store, k, &b).ok().flatten();
        squares_meet(grid(from), grid(to), around) == Some(false)
    }

    /// What the play data thread does next of what it was asked (`queue`,
    /// in the order asked) and the first cell's read kept aside
    /// (`prepare`): a cell load first; else the newest cast, the older ones
    /// dropped; else the first cell read again ([`DataAsk::Prepare`] is
    /// taken out of the queue into `prepare` as it comes).
    fn next_ask(
        queue: &mut std::collections::VecDeque<DataAsk>,
        prepare: &mut Option<(Box<crate::cli::Scene>, bool)>,
    ) -> Option<DataAsk> {
        if let Some(i) = queue.iter().position(|a| matches!(a, DataAsk::Prepare(..))) {
            if let Some(DataAsk::Prepare(s, live)) = queue.remove(i) {
                *prepare = Some((s, live));
            }
        }
        match queue.iter().position(|a| matches!(a, DataAsk::Cell(_))) {
            Some(i) => queue.remove(i),
            None => match queue.pop_back() {
                Some(last) => {
                    queue.clear();
                    Some(last)
                }
                None => prepare.take().map(|(s, live)| DataAsk::Prepare(s, live)),
            },
        }
    }

    /// Queues the cast asked with a cell load once the cell is loaded: as
    /// the newest cast ([`next_ask`] builds the newest and drops the older
    /// ones), so that a cast of the cell before still queued is the one
    /// dropped, and the window's ask for the new cell is answered.
    fn cast_after_load(queue: &mut std::collections::VecDeque<DataAsk>, c: CastAsk) {
        queue.push_back(DataAsk::Cast(c));
    }

    /// The window's play data thread (viewer policy): it opens the game
    /// data once as the run starts (the plugins and the archives,
    /// `crate::load::Sources`) and keeps it for the cast's builds
    /// ([`crate::timeline::cast_scene`]) and the cell loads
    /// ([`crate::load_scene_with`]), so a change of cell does not open them
    /// again and the window keeps one set of them open for both. A cell
    /// load asked is done first (the window waits for it): a cast being
    /// built when one is asked (`cell_asked`) is set aside between two of
    /// its steps and the cell loaded (the window asks the new cell's cast
    /// once it is drawn); of the cast's requests only the newest counts.
    /// What it loads is what a load that opens the data gives.
    fn data_worker(
        scene: crate::cli::Scene,
        cast: Option<(crate::timeline::Args, Sender<CastDone>)>,
        asks: Receiver<DataAsk>,
        cell_asked: Arc<AtomicBool>,
    ) {
        let opened = std::time::Instant::now();
        let sources = crate::load::open(&scene.manifest, &scene.data).map_err(|e| e.to_string());
        match &sources {
            Ok(_) => println!(
                "play: the play data thread's game data opened in {:.2} s, kept for the cast and the cell loads",
                opened.elapsed().as_secs_f64()
            ),
            Err(e) => eprintln!("play: the play data thread's sources: {e}"),
        }
        // What one cell load leaves for the next (`load::KeptAssets`).
        let mut kept = crate::load::KeptAssets::default();
        // When the machine's memory was last read for them (since W2f).
        let mut kept_read: Option<std::time::Instant> = None;
        // The window's first cell, read again here for its assets
        // ([`DataAsk::Prepare`]), once nothing else is asked.
        let mut prepare: Option<(Box<crate::cli::Scene>, bool)> = None;
        let mut queue: std::collections::VecDeque<DataAsk> = std::collections::VecDeque::new();
        // A cell to draw ahead of a ride's crossing, and the one drawn
        // ahead and kept for it (since W2d).
        let mut ahead: Option<AheadAsk> = None;
        let mut ready: Option<Ready<Reloaded>> = None;
        loop {
            if queue.is_empty() && prepare.is_none() && ahead.is_none() {
                match asks.recv() {
                    Ok(a) => route_ask(&mut queue, &mut ahead, a),
                    Err(_) => return,
                }
            }
            while let Ok(a) = asks.try_recv() {
                route_ask(&mut queue, &mut ahead, a);
            }
            match next_ask(&mut queue, &mut prepare) {
                Some(DataAsk::Cell(mut a)) => {
                    cell_asked.store(false, Ordering::SeqCst);
                    let keep_cast = match (&sources, &a.from) {
                        (Ok(src), Some(from)) => same_world(&src.store, from, &a.cell),
                        _ => false,
                    };
                    let cast_after = a.cast.take();
                    // Drawn ahead (since W2d): the load kept is the answer.
                    match take_ready(&mut ready, &a.cell) {
                        Ok(Some(r)) => {
                            let mut x = r.value;
                            x.keep_cast = keep_cast;
                            x.asked_at = a.at;
                            x.load_seconds = a.started.elapsed().as_secs_f64();
                            println!(
                                "play: draw ahead: cell {} asked at {:.3} s of the run taken as drawn ahead (asked ahead at {:.3} s, loaded in {:.2} s on the play data thread)",
                                fo4_scene::timeline::key_text(&a.cell),
                                a.at,
                                r.at,
                                r.seconds
                            );
                            let _ = a.reply.send(Ok(x));
                            if let Some(c) = cast_after {
                                cast_after_load(&mut queue, c);
                            }
                            continue;
                        }
                        Ok(None) => {}
                        Err(other) => println!(
                            "play: draw ahead: cell {} drawn ahead dropped: the cell asked at {:.3} s of the run is {}",
                            fo4_scene::timeline::key_text(&other),
                            a.at,
                            fo4_scene::timeline::key_text(&a.cell)
                        ),
                    }
                    if let (Ok(src), Some(from), true) = (&sources, &a.from, kept.assets.is_some())
                    {
                        if drops_kept(&src.store, from, &a.cell, a.scene.around) {
                            kept.assets = None;
                            println!(
                                "play: the assets kept for the next load dropped before loading {}: its squares meet none of {}'s (viewer policy)",
                                fo4_scene::timeline::key_text(&a.cell),
                                fo4_scene::timeline::key_text(from)
                            );
                        }
                    }
                    // Measurement only: the load's wall time against the
                    // CPU time this thread ran meanwhile.
                    let (wall0, cpu0) = (
                        std::time::Instant::now(),
                        crate::thread_clock::thread_cpu_seconds(),
                    );
                    let r = match &sources {
                        Ok(src) => crate::load_scene_with(
                            &a.scene,
                            true,
                            a.live,
                            Some(src),
                            Some(&mut kept),
                        )
                        .map(|(gpu, options, mut loaded)| {
                            let mut live = loaded.live.take();
                            if let Some(l) = live.as_mut() {
                                l.world = loaded.walk.take();
                            }
                            Reloaded {
                                gpu,
                                clear: options.clear,
                                cell: a.cell,
                                pick: loaded.pick.take(),
                                live,
                                load_seconds: a.started.elapsed().as_secs_f64(),
                                waited: 0.0,
                                asked_at: a.at,
                                keep_cast,
                            }
                        })
                        .map_err(|e| e.to_string()),
                        Err(e) => Err(format!("PlayCellSources: {e}")),
                    };
                    let loaded = r.is_ok();
                    let cpu = crate::thread_clock::thread_cpu_seconds()
                        .zip(cpu0)
                        .map(|(c1, c0)| c1 - c0);
                    println!(
                        "play: load clocks: {}",
                        crate::thread_clock::clocks_line(wall0.elapsed().as_secs_f64(), cpu)
                    );
                    let _ = a.reply.send(r);
                    trim_kept(&mut kept, &mut kept_read, "a cell load");
                    // The new cell's cast next, unless a cell is asked
                    // before it starts.
                    if let (true, Some(c)) = (loaded, cast_after) {
                        cast_after_load(&mut queue, c);
                    }
                }
                Some(DataAsk::Prepare(first, live)) => {
                    let Ok(src) = &sources else {
                        continue;
                    };
                    // Read again only to keep its assets: not when the
                    // machine is short of memory (since W2f).
                    kept_read = Some(std::time::Instant::now());
                    let free = crate::free_memory::available_mib();
                    if !keeps_assets(free, kept_free_mib()) {
                        println!(
                            "play: the window's first cell not read again on the play data thread: {} MiB available, at least {} asked to keep its assets (viewer policy)",
                            free.map_or("not read".to_string(), |m| m.to_string()),
                            kept_free_mib()
                        );
                        continue;
                    }
                    let started = std::time::Instant::now();
                    match crate::load_scene_with(&first, true, live, Some(src), Some(&mut kept)) {
                        Ok(_) => println!(
                            "play: the window's first cell read again on the play data thread in {:.2} s, its assets kept for the first change of cell (what it drew dropped)",
                            started.elapsed().as_secs_f64()
                        ),
                        Err(e) => eprintln!("play: the first cell read again: {e}"),
                    }
                    #[cfg(windows)]
                    trim_kept(&mut kept, &mut kept_read, "preparing the first cell");
                }
                Some(DataAsk::Cast(ask)) => {
                    let (Some((args, done)), Ok(src)) = (&cast, &sources) else {
                        continue;
                    };
                    let started = std::time::Instant::now();
                    let stop = || cell_asked.load(Ordering::SeqCst);
                    let r = if stop() {
                        Ok(None)
                    } else {
                        crate::timeline::cast_scene(
                            src,
                            &scene,
                            args,
                            &ask.cell,
                            &ask.timeline,
                            ask.second,
                            &stop,
                            Some(&mut kept),
                        )
                        .map_err(|e| e.to_string())
                    };
                    if matches!(r, Ok(None)) {
                        println!(
                            "play: cast of {} at {:.3} s of the run set aside after {:.2} s: a cell load was asked",
                            fo4_scene::timeline::key_text(&ask.cell),
                            ask.second,
                            started.elapsed().as_secs_f64()
                        );
                    }
                    if done.send((ask.cell, ask.sig, r)).is_err() {
                        return;
                    }
                    trim_kept(&mut kept, &mut kept_read, "a cast");
                }
                Some(DataAsk::Ahead(a)) => ahead = Some(a),
                None => {
                    if let (Some(a), Ok(src)) = (ahead.take(), &sources) {
                        load_ahead(a, src, &mut kept, &mut ready);
                    }
                }
            }
        }
    }

    /// Draws a ride's far cell ahead on the play data thread (viewer
    /// policy, since W2d): finds the cell at the ask's space and square;
    /// unless it is the cell drawn or the one already kept, and when the
    /// machine has [`DRAW_AHEAD_FREE_MIB`] available, loads it as a cell
    /// load does (the kept assets dropped first by the same rule) and keeps
    /// it for the crossing in place of any kept before. Else nothing: the
    /// crossing loads it as before.
    fn load_ahead<'s>(
        a: AheadAsk,
        src: &'s crate::load::Sources,
        kept: &mut crate::load::KeptAssets<'s>,
        ready: &mut Option<Ready<Reloaded>>,
    ) {
        let key = fo4_scene::timeline::key_text;
        let b = fo4_core::Budget::new(1 << 28);
        let middle = fo4_play::world::square_middle(a.square);
        let cell = match fo4_play::world::start_cell(&src.store, &a.space, middle, &b) {
            Ok(c) => c,
            Err(e) => {
                eprintln!(
                    "play: draw ahead: no cell in {} at square {:?}: {e}",
                    key(&a.space),
                    a.square
                );
                return;
            }
        };
        if a.from.as_ref() == Some(&cell) || ready.as_ref().is_some_and(|r| r.cell == cell) {
            return;
        }
        if let (Some(from), true) = (&a.from, kept.assets.is_some()) {
            if drops_kept(&src.store, from, &cell, a.scene.around) {
                kept.assets = None;
                println!(
                    "play: the assets kept for the next load dropped before drawing {} ahead: its squares meet none of {}'s (viewer policy)",
                    key(&cell),
                    key(from)
                );
            }
        }
        // Free the unrelated cache before measuring whether both drawings fit.
        let free = crate::free_memory::available_mib();
        if !draws_ahead(free) {
            println!(
                "play: draw ahead: cell {} beyond a ride's load door not drawn ahead: {} MiB available, at least {DRAW_AHEAD_FREE_MIB} asked (loaded at its crossing)",
                key(&cell),
                free.map_or("not read".to_string(), |m| m.to_string())
            );
            return;
        }
        *ready = None;
        let started = std::time::Instant::now();
        let mut scene = a.scene;
        scene.cell = key(&cell);
        match crate::load_scene_with(&scene, true, a.live, Some(src), Some(kept)) {
            Ok((gpu, options, mut loaded)) => {
                let mut live = loaded.live.take();
                if let Some(l) = live.as_mut() {
                    l.world = loaded.walk.take();
                }
                let seconds = started.elapsed().as_secs_f64();
                println!(
                    "play: draw ahead: cell {} beyond a ride's load door loaded in {seconds:.2} s on the play data thread (asked at {:.3} s of the run, {} MiB available at its start); kept for its crossing",
                    key(&cell),
                    a.at,
                    free.unwrap_or(0)
                );
                *ready = Some(Ready {
                    cell: cell.clone(),
                    at: a.at,
                    seconds,
                    value: Reloaded {
                        gpu,
                        clear: options.clear,
                        cell,
                        pick: loaded.pick.take(),
                        live,
                        load_seconds: seconds,
                        waited: 0.0,
                        asked_at: a.at,
                        keep_cast: false,
                    },
                });
            }
            Err(e) => eprintln!("play: draw ahead: loading {}: {e}", key(&cell)),
        }
    }

    /// A cell being loaded: its thread's channel, when it started and the
    /// run's second it was asked at.
    type Loading = (
        Mutex<Receiver<Result<Reloaded, String>>>,
        std::time::Instant,
        f64,
    );

    /// A loaded cell whose upload the window waits for.
    pub struct Loaded {
        pub cell: FormKey,
        pub load_seconds: f64,
        pub started: std::time::Instant,
    }

    /// A cell loaded for the scripted walker.
    pub struct Reloaded {
        pub gpu: crate::scene::GpuScene,
        pub clear: [f32; 4],
        pub cell: FormKey,
        pick: Option<(Vec<Option<FormKey>>, fo4_play::pick::Boxes)>,
        live: Option<LiveLoad>,
        /// Seconds of the load (the loading thread's) and since the
        /// walker reached the cell, and the run's second it was asked at.
        pub load_seconds: f64,
        pub waited: f64,
        pub asked_at: f64,
        /// The cell drawn before lies in the same worldspace: the cast
        /// drawn stays until the new cell's is uploaded (viewer policy).
        pub keep_cast: bool,
    }

    /// Reads the switches file, puts the walker at the run's first point
    /// (the eye that far above it, looking the same way) and starts the
    /// run.
    pub fn start(p: &crate::cli::Play, s: &mut crate::cli::Scene) -> Result<PlayRun, String> {
        let text = std::fs::read_to_string(&p.run).map_err(|e| format!("{}: {e}", p.run))?;
        // Lines starting with # are notes (the labels play_setup writes), as
        // in --args files.
        let switches: Vec<String> = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(String::from)
            .collect();
        // A jump (`--play-situation FILE`, a test aid): the start's track
        // and the forced switches go into the run's switches; the window
        // starts in the situation's cell, facing its heading.
        let sit = p.switches.situation.as_ref();
        let switches = match sit {
            Some(sit) => sit.expand(switches, std::path::Path::new(&p.out))?,
            None => switches,
        };
        if let Some(cell) = sit.and_then(|x| x.start().and(x.window_cell())) {
            s.cell = cell;
        }
        // The measured preset (`--measured` among the run's switches,
        // `fo4_vm::preset`): said first, in plain words, and in the title.
        let measured = fo4_vm::preset::Measured::of(&switches);
        if let Some(m) = &measured {
            println!(
                "play: {} (--measured): every rule the registry marks supported that has a switch is on, nothing pending or observed; what rests on a pending or observed rule stays undetermined",
                m.plain()
            );
            for o in &m.off {
                println!("play: measured preset: {} is off: {}", o.flag, o.why);
            }
        }
        let track = switches
            .iter()
            .position(|x| x == "--track")
            .and_then(|i| switches.get(i + 1))
            .ok_or("PlayNoTrack: the switches need --track FILE (its first point is the start)")?;
        let t = fo4_vm::track::Track::parse(
            &std::fs::read_to_string(track).map_err(|e| format!("{track}: {e}"))?,
        )?;
        let first = t
            .points
            .first()
            .ok_or("PlayNoTrack: an empty track")?
            .clone();
        let eye_height = fo4_walk::Params::PROVISIONAL.eye_height;
        let d: [f64; 3] = match sit.and_then(|x| x.start()) {
            Some((_, _, heading)) => {
                let h = heading.to_radians();
                [100.0 * h.cos(), 100.0 * h.sin(), 0.0]
            }
            None => std::array::from_fn(|i| s.look[i] - s.eye[i]),
        };
        s.eye = [first.pos[0], first.pos[1], first.pos[2] + eye_height];
        s.look = std::array::from_fn(|i| s.eye[i] + d[i]);
        let mut args = vec![s.manifest.clone(), "new-game".to_string(), p.out.clone()];
        args.extend(switches);
        // --play-activate-opens: the caller's timed opens of those
        // references are left to the walker's activations.
        let args = p.switches.run_args(args);
        let sw = &p.switches;
        let mut pad = p.pad.map(|reset| crate::pad::Wanted::Device { reset });
        let after_look = match &p.input {
            Some(crate::cli::Input::Keys(crate::cli::Keys { after: Some(a), .. })) => {
                let (file, at) = &**a;
                let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
                let script =
                    fo4_play::input::Script::parse(&text).map_err(|e| format!("{file}: {e}"))?;
                let events = after_events(&script, *at);
                println!(
                    "play: --play-keys-after {file}: {} commands up to {at:.3} s of the run, then the person's keys",
                    events.len()
                );
                after_look(&events)
            }
            _ => None,
        };
        let synthetic = match &p.input {
            Some(crate::cli::Input::Keys(crate::cli::Keys {
                synthetic: Some(file),
                ..
            })) => {
                let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
                let (events, states) =
                    crate::person::split_pad(crate::person::parse_synthetic(&text)?);
                if !states.is_empty() {
                    if pad.is_some() {
                        return Err(format!(
                            "{file}: a scripted pad (pad lines) and --play-pad: one of them"
                        ));
                    }
                    println!(
                        "play: a scripted pad (--play-keys-from {file}, test and measurement only): {} pad states read as the pad's",
                        states.len()
                    );
                    pad = Some(crate::pad::Wanted::Fake(crate::pad::FakePad::new(states)));
                }
                let speed = sw
                    .walk_speed
                    .unwrap_or(fo4_walk::Params::PROVISIONAL.walk_speed);
                println!(
                    "play: a synthetic person (--play-keys-from {file}, test and measurement only): {} events injected as key, button and mouse input",
                    events.len()
                );
                Some((events, speed))
            }
            _ => None,
        };
        let (to_run, status, thread, scripted) = match &p.input {
            None => {
                let (to_run, status, thread) = link::spawn(args).map_err(|e| e.to_string())?;
                println!(
                    "play: the run starts at {:?} in {}; E activates within {:?} units",
                    first.pos,
                    fo4_vm::bind::record_key(&first.space),
                    sw.reach
                );
                (to_run, status, thread, None)
            }
            Some(input) => {
                let keys = matches!(input, crate::cli::Input::Keys(_));
                if let Some((dir, _)) = &p.shots {
                    std::fs::create_dir_all(dir).map_err(|e| format!("{dir}: {e}"))?;
                }
                let gate = Arc::new(Gate::default());
                let seen = Arc::new(Mutex::new(Seen {
                    walk_lines_wanted: p.walk_lines,
                    ..Seen::default()
                }));
                let (status_tx, status) = channel();
                // Nothing reads the window's slices: the walker gives them.
                let (to_run, _) = channel();
                let (manifest, run_input, out) = (s.manifest.clone(), input.clone(), p.out.clone());
                let data = s.data.clone();
                let (sw, g, sn, track) = (sw.clone(), gate.clone(), seen.clone(), t.clone());
                let with_timeline = s.play_cast.is_some();
                let measured = measured.as_ref().map(|m| m.lines());
                let thread = std::thread::Builder::new()
                    .name("fo4-play scripted run".into())
                    .spawn(move || {
                        let r = scripted_run(
                            &manifest,
                            &run_input,
                            &data,
                            &out,
                            &sw,
                            args,
                            measured,
                            &track,
                            g,
                            sn.clone(),
                            status_tx,
                            with_timeline,
                        )
                        .map_err(|e| e.to_string());
                        // Said at once: a window waiting on a shot due
                        // would otherwise never say it.
                        if let Err(e) = &r {
                            eprintln!("play: the scripted run stopped: {e}");
                        }
                        if let Ok(mut s) = sn.lock() {
                            s.done = Some(r.as_ref().map(|_| ()).map_err(Clone::clone));
                        }
                        r
                    })
                    .map_err(|e| e.to_string())?;
                match input.file() {
                    Some(file) => println!(
                        "play: the scripted run starts at {:?} in {}, driven by play_run's walker and {file} (--play-input); the run waits for the window's clock",
                        first.pos,
                        fo4_vm::bind::record_key(&first.space),
                    ),
                    None => println!(
                        "play: the run starts at {:?} in {}, driven by play_run's walker and the keyboard and mouse (--play-keys): W/S/A/D move, Shift runs, the left mouse button held turns and looks, E activates, P pauses, Escape ends the input; the run waits for the window's clock",
                        first.pos,
                        fo4_vm::bind::record_key(&first.space),
                    ),
                }
                let drawn = fo4_scene::timeline::parse_key(&s.cell);
                let (data, asks) = channel();
                let (done, from) = channel();
                let (scene, cast_args) = (s.clone(), s.play_cast.clone());
                let cell_asked = Arc::new(AtomicBool::new(false));
                let asked = cell_asked.clone();
                std::thread::Builder::new()
                    .name("fo4-view play data".into())
                    .spawn(move || data_worker(scene, cast_args.map(|a| (a, done)), asks, asked))
                    .map_err(|e| format!("play: the play data thread: {e}"))?;
                // The window loads its first cell itself; once it draws, the
                // play data thread reads it again ([`PlayRun::prepare`]).
                let prepare = Some((Box::new(s.clone()), p.switches.live_world));
                let cast = match &s.play_cast {
                    Some(a) => {
                        println!(
                            "play: the run's actors drawn as their characters from the run's timeline (--timeline-cast{}), built again on their own thread when the run changes an actor's place or presence",
                            if a.pose.any() { ", start clip" } else { "" }
                        );
                        Some(CastWork {
                            to: data.clone(),
                            from: Mutex::new(from),
                            asked: None,
                            built: None,
                            times: (u64::MAX, Vec::new()),
                            builds: 0,
                        })
                    }
                    None => None,
                };
                let scripted = Scripted {
                    gate,
                    seen,
                    scene: s.clone(),
                    drawn,
                    loading: None,
                    shots: p.shots.clone(),
                    shots_between: p.shots_between.clone(),
                    from: p.from.map(|at| PlayFrom {
                        at,
                        opened: false,
                        ready_since: None,
                        done: false,
                        there: false,
                        keyed: false,
                    }),
                    cast,
                    keys,
                    data,
                    cell_asked,
                    prepare,
                    ahead_sent: None,
                };
                (to_run, status, thread, Some(scripted))
            }
        };
        Ok(PlayRun {
            frames: Frames::new(first),
            closed: false,
            to_run,
            status: Mutex::new(status),
            thread: Some(thread),
            last: Status::default(),
            visibility: Default::default(),
            reach: sw.reach,
            bounds: sw.pick_bounds,
            refs: Vec::new(),
            boxes: Default::default(),
            activations: Vec::new(),
            live_asked: sw.live_world,
            nowait: sw.nowait,
            child_flag_agrees: sw.child_flag_agrees,
            live: None,
            state: None,
            generation: 0,
            applied: None,
            scripted,
            synthetic,
            after_look,
            pad,
            hud: p.hud,
            walk_lines: p.walk_lines,
            jump: {
                let parts: Vec<String> = measured
                    .as_ref()
                    .map(|m| {
                        format!(
                            "MEASURED preset: {} measured rules on, {} pending held",
                            m.rules_on.len(),
                            m.held.rules.len()
                        )
                    })
                    .into_iter()
                    .chain(sit.map(|x| format!("JUMP {} (test aid, not game behaviour)", x.name)))
                    .collect();
                (!parts.is_empty()).then(|| parts.join(" | "))
            },
        })
    }

    impl PlayRun {
        /// Whether `--play-live-world` was asked for.
        pub fn wants_live(&self) -> bool {
            self.live_asked
        }

        /// The live world from the load: from now on the run's state
        /// changes what the window walks in, picks and draws.
        pub fn follow(&mut self, l: LiveLoad) -> Result<(), String> {
            let world = l.world.ok_or("PlayLiveWorld: no walking world")?;
            let live = Live::new(
                world,
                self.refs.clone(),
                l.dormant,
                l.info,
                l.space,
                self.nowait,
            )
            .map_err(|e| e.to_string())?
            .with_child_flag_agrees(self.child_flag_agrees);
            println!(
                "play: the walking world and the drawn references follow the run (--play-live-world{})",
                if self.nowait { ", --play-nowait" } else { "" }
            );
            self.live = Some((live, l.tags));
            Ok(())
        }

        /// What the live world decides for the reference drawn under an
        /// instance tag (`None`: not a reference it knows).
        pub fn decision(&self, tag: u32) -> Option<Decision> {
            let (live, tags) = self.live.as_ref()?;
            live.decision(tags.get(&tag)?)
        }

        /// One frame: the slice to the run, then the statuses it sent
        /// since the last frame. Returns the title when it changed.
        pub fn frame(
            &mut self,
            dt: f64,
            feet: [f64; 3],
            activated: Option<FormKey>,
        ) -> Option<String> {
            let slice = self.frames.frame(dt, feet, activated);
            let _ = self.to_run.send(ToRun::Slice(slice));
            let changed = self.statuses();
            changed.then(|| link::title(&self.last))
        }

        /// Reads the statuses the run sent since the last frame and gives
        /// the live world the run's state; whether the title changed.
        fn statuses(&mut self) -> bool {
            let mut changed = false;
            if let Ok(rx) = self.status.lock() {
                while let Ok(s) = rx.try_recv() {
                    if let Some(v) = &s.visibility {
                        self.visibility = v.clone();
                    }
                    if let Some(r) = &s.run {
                        self.state = Some(r.clone());
                    }
                    changed |= s.subtitles != self.last.subtitles
                        || s.stage != self.last.stage
                        || (s.now - self.last.now).abs() >= 0.1;
                    self.last = s;
                }
            }
            if let (Some((live, _)), Some(state)) = (self.live.as_mut(), self.state.take()) {
                let b = fo4_core::Budget::new(1 << 32);
                match live.apply(&state, &b) {
                    Ok(n) if n > 0 => self.generation += 1,
                    Ok(_) => {}
                    Err(e) => eprintln!("play: the live world: {e}"),
                }
                if self.scripted.is_some() {
                    self.applied = Some(state);
                }
            }
            changed
        }

        /// Whether the run is driven by `play_run`'s walker (`--play-input`
        /// or `--play-keys`).
        pub fn scripted(&self) -> bool {
            self.scripted.is_some()
        }

        /// Whether a person's keys drive the walker (`--play-keys`).
        pub fn keys(&self) -> bool {
            self.scripted.as_ref().is_some_and(|s| s.keys)
        }

        /// One frame of the person's mode: the window's clock lets the run
        /// go `dt` seconds further (0 while paused or a cell is loading),
        /// the person's commands of the frame stamped at the play clock's
        /// second they reach the walker at (`Gate::submit`). Returns the
        /// title, when it changed, and the play clock (that second: the
        /// walker's clock with what a busy run is owed, which stops
        /// [`GATE_BUSY_MAX`] ahead of a busy run while the window's frames
        /// go on).
        pub fn person_frame(
            &mut self,
            dt: f64,
            wall: f64,
            commands: Vec<fo4_play::input::Command>,
        ) -> (Option<String>, f64) {
            let mut clock = 0.0;
            if let Some(s) = &self.scripted {
                let (events, at) = s.gate.submit(dt, wall, commands);
                clock = at;
                for e in events {
                    if !matches!(
                        e.command,
                        fo4_play::input::Command::Face(_) | fo4_play::input::Command::Pitch(_)
                    ) {
                        println!("play: person: {e}");
                    }
                }
            }
            (self.statuses().then(|| link::title(&self.last)), clock)
        }

        /// `--play-from`: whether the window holds the play clock this
        /// frame. The first call opens the gate to the second (the run goes
        /// there as fast as it computes); the clock is held until the run
        /// is there, the window is `ready` (its cell drawn),
        /// [`FROM_SETTLE_SECONDS`] have passed and (since the forty-first
        /// round) the person has given a key ([`PlayRun::play_from_key`]),
        /// then never again.
        pub fn play_from_holds(&mut self, t: f64, ready: bool) -> bool {
            let Some(s) = self.scripted.as_mut() else {
                return false;
            };
            let Some(f) = s.from.as_mut() else {
                return false;
            };
            if f.done {
                return false;
            }
            if !f.opened {
                s.gate.open_to(f.at);
                f.opened = true;
                println!(
                    "play: --play-from {:.3}: the run goes unpaced to that second",
                    f.at
                );
            }
            // There: the run's clock reached the second, or the run waits at
            // the opened horizon (its last slice may end just short of it).
            let there = t >= f.at || s.gate.waits_at(f.at);
            if !there || !ready {
                f.ready_since = None;
                return true;
            }
            if !f.there {
                f.there = true;
                println!(
                    "play: --play-from {:.3}: the window stands ready there{}",
                    f.at,
                    if s.keys {
                        "; the clock waits for the person's first key"
                    } else {
                        ""
                    }
                );
            }
            let since = *f.ready_since.get_or_insert_with(std::time::Instant::now);
            // A recorded input (`--play-input`) has no person to wait for.
            if !from_released(since.elapsed().as_secs_f64(), f.keyed || !s.keys) {
                return true;
            }
            f.done = true;
            println!(
                "play: --play-from {:.3}: the window's pace takes over at {t:.3} s of the run after {:.3} wall s ready",
                f.at,
                since.elapsed().as_secs_f64()
            );
            false
        }

        /// `--play-from`: the person gave a key (counted once the window
        /// stands ready at the second; one given before is kept by the
        /// gate and counts too).
        pub fn play_from_key(&mut self) {
            let Some(f) = self.scripted.as_mut().and_then(|s| s.from.as_mut()) else {
                return;
            };
            if f.keyed {
                return;
            }
            f.keyed = true;
            match f.ready_since {
                Some(ready) => println!(
                    "play: --play-from {:.3}: first key after {:.3} wall s ready",
                    f.at,
                    ready.elapsed().as_secs_f64()
                ),
                None => println!("play: --play-from {:.3}: first key before ready", f.at),
            }
        }

        /// Whether `--play-from`'s seek has not yet reached its second
        /// (the run's second `t` short of it and the run not waiting at its
        /// horizon): the window loads no cell meanwhile (viewer policy since
        /// the forty-fourth round: the window loaded and kept the drawing
        /// of every space the seek passed through, which it never draws,
        /// and its memory peaked during the seek), then the walker's own
        /// cell once there.
        pub fn seek_skips_loads(&self, t: f64) -> bool {
            let Some(s) = self.scripted.as_ref() else {
                return false;
            };
            let Some(f) = s.from.as_ref() else {
                return false;
            };
            seek_short(f.done, f.there, t, f.at, s.gate.waits_at(f.at))
        }

        /// `--play-from`'s stage while the window has not taken over
        /// ([`FromStage`]); `now`: the run's second.
        pub fn play_from_stage(&self, now: f64) -> Option<FromStage> {
            let s = self.scripted.as_ref()?;
            let f = s.from.as_ref()?;
            match (f.done, f.there) {
                (true, _) => None,
                (false, false) => Some(FromStage::Preparing { now, at: f.at }),
                (false, true) => s.keys.then_some(FromStage::Ready),
            }
        }

        /// `--play-from`'s second while the window has not taken over: no
        /// frame is written before it.
        pub fn play_from_pending(&self) -> Option<f64> {
            let f = self.scripted.as_ref()?.from.as_ref()?;
            (!f.done).then_some(f.at)
        }

        /// The shots asked for (`--play-shots DIR --play-shot-every S`).
        pub fn shots(&self) -> Option<&(String, f64)> {
            self.scripted.as_ref()?.shots.as_ref()
        }

        /// The second of the frame after one written at `after`: the next
        /// multiple of the shot period, or sooner the next second of a
        /// denser stretch (`--play-shots-between`).
        pub fn next_shot(&self, after: f64) -> Option<f64> {
            let s = self.scripted.as_ref()?;
            let (_, every) = s.shots.as_ref()?;
            Some(next_shot(after, *every, &s.shots_between))
        }

        /// The game data's folder (outputs are refused inside it).
        pub fn data_root(&self) -> Option<&str> {
            Some(self.scripted.as_ref()?.scene.data.as_str())
        }

        /// `--draw-cast-settles`: the drawn actors' places whose ground the
        /// window wants (`Seen::ground_asked`); the play thread answers at
        /// its next publish.
        pub fn ask_ground(&self, asks: BTreeMap<FormKey, [f64; 3]>) {
            if let Some(s) = self.scripted.as_ref() {
                if let Ok(mut seen) = s.seen.lock() {
                    if seen.ground_asked != asks {
                        seen.ground_asked = asks;
                    }
                }
            }
        }

        /// Where the scripted walker stands now.
        pub fn seen(&self) -> Option<Seen> {
            let s = self.scripted.as_ref()?;
            s.seen.lock().ok().map(|s| s.clone())
        }

        /// Whether `--debug-walk-lines` was asked for.
        pub fn walk_lines_wanted(&self) -> bool {
            self.walk_lines
        }

        /// `--debug-walk-lines`: the segments last read, without the rest
        /// of what the window sees.
        pub fn walk_lines(&self) -> Option<Arc<WalkLines>> {
            let s = self.scripted.as_ref()?;
            s.seen.lock().ok().and_then(|s| s.walk_lines.clone())
        }

        /// One frame of the scripted run: the window's clock lets the run
        /// go `dt` seconds further (0 while a cell is loading); the
        /// statuses the run sent are read. The title, when it changed.
        pub fn scripted_frame(&mut self, dt: f64) -> Option<String> {
            if let Some(s) = &self.scripted {
                s.gate.advance(dt);
            }
            self.statuses().then(|| link::title(&self.last))
        }

        /// Of those, the texts the data settles (the viewport's subtitle).
        pub fn spoken_texts(&self) -> &[String] {
            &self.last.texts
        }

        /// The objective the run shows (its text), at the last status.
        pub fn objective(&self) -> Option<&str> {
            self.last.objective.as_deref()
        }

        /// `--debug-walk-lines` with the run's `--actor-values`: the
        /// store's debug line (`fo4_vm::avstore::player_line`), at the
        /// last status; `None` without the debug switch.
        pub fn actor_values_line(&self) -> Option<&str> {
            self.walk_lines
                .then_some(self.last.actor_values.as_deref())
                .flatten()
        }

        /// The title with the play clock's second (the walker's clock, what
        /// the window draws), not the run's last event's. The measured
        /// preset and the jump are not in it: the window's title puts them
        /// first ([`PlayRun::jump`], `crate::gpu`'s `play_readout`).
        pub fn title_at(&self, clock: f64) -> String {
            link::title_at(&self.last, clock)
        }

        /// The measured preset's and the jump's words for the title
        /// (`MEASURED ... | JUMP ...`), `None` for a played run without the
        /// preset.
        pub fn jump(&self) -> Option<&str> {
            self.jump.as_deref()
        }

        /// Whether the run's actors are drawn (`--timeline-cast`).
        pub fn casts(&self) -> bool {
            self.scripted.as_ref().is_some_and(|s| s.cast.is_some())
        }

        /// Whether a cell is being loaded.
        pub fn loading(&self) -> bool {
            self.scripted.as_ref().is_some_and(|s| s.loading.is_some())
        }

        /// The cell the walker's walking world is about (or is being built
        /// about: the window loads it while the walker builds) when the
        /// window draws another and loads none.
        pub fn cell_wanted(&self, seen: &Seen) -> Option<FormKey> {
            let s = self.scripted.as_ref()?;
            let cell = seen.next_cell.as_ref().or(seen.cell.as_ref())?;
            (s.loading.is_none() && s.drawn.as_ref() != Some(cell)).then(|| cell.clone())
        }

        /// Loads `cell` on its own thread, with the window's scene switches
        /// (its walking world too when the live world was asked for); with
        /// `--timeline-cast` the play data thread builds the new cell's
        /// cast at the run's second `at` right after (viewer policy).
        pub fn load(&mut self, cell: FormKey, at: f64, seen: &Seen) {
            let live = self.live_asked;
            let Some(s) = self.scripted.as_mut() else {
                return;
            };
            let cast = match (s.cast.as_mut(), &seen.timeline) {
                (Some(c), Some(t)) => {
                    let sig = c.signature(t, seen.timeline_gen, at);
                    c.asked = Some((cell.clone(), sig));
                    Some(CastAsk {
                        cell: cell.clone(),
                        timeline: t.clone(),
                        second: at,
                        sig,
                    })
                }
                _ => None,
            };
            let mut scene = s.scene.clone();
            scene.cell = fo4_scene::timeline::key_text(&cell);
            // `--exposure-eye` is measured from the walker's eye at the
            // load (once per cell, not per frame).
            if let Some(view) = s.seen.lock().ok().and_then(|x| eye_look(&x)) {
                (scene.eye, scene.look) = view;
            }
            let (tx, rx) = channel();
            let started = std::time::Instant::now();
            println!(
                "play: at {at:.3} s the walker's walking world is about cell {}; the window loads it",
                scene.cell
            );
            let ask = CellAsk {
                scene: Box::new(scene),
                cell,
                live,
                at,
                started,
                reply: tx,
                from: s.drawn.clone(),
                cast,
            };
            s.cell_asked.store(true, Ordering::SeqCst);
            match s.data.send(DataAsk::Cell(ask)) {
                Ok(()) => s.loading = Some((Mutex::new(rx), started, at)),
                Err(_) => eprintln!("play: the play data thread is gone"),
            }
        }

        /// Asks the play data thread to draw ahead the cell beyond a ride's
        /// load door the walker's build-ahead was last asked for
        /// (`Seen::draw_ahead`; viewer policy since W2d), once per space
        /// and square: the crossing then takes it loaded
        /// ([`DRAW_AHEAD_FREE_MIB`] guards the memory).
        pub fn draw_ahead(&mut self, seen: &Seen) {
            let live = self.live_asked;
            let Some(s) = self.scripted.as_mut() else {
                return;
            };
            let Some((space, square, at, from)) = seen.draw_ahead.clone() else {
                return;
            };
            if s.ahead_sent.as_ref() == Some(&(space.clone(), square)) {
                return;
            }
            s.ahead_sent = Some((space.clone(), square));
            // Since W2e: an ask the walker has since left the space of (a
            // ride the replay's seek crossed before the window could draw
            // ahead) is not drawn: the walker no longer rides it.
            if ahead_left_behind(from.as_ref(), seen.space.as_ref()) {
                println!(
                    "play: draw ahead: at {:.3} s the cell beyond a ride's load door into {} at square {square:?} (the ride's world asked at {at:.3} s) is not drawn: the walker has left the space it was asked in",
                    seen.t,
                    fo4_scene::timeline::key_text(&space)
                );
                return;
            }
            let mut scene = s.scene.clone();
            if let Some(view) = eye_look(seen) {
                (scene.eye, scene.look) = view;
            }
            println!(
                "play: draw ahead: at {:.3} s the window asks the cell beyond a ride's load door into {} at square {square:?} (the ride's world asked at {at:.3} s)",
                seen.t,
                fo4_scene::timeline::key_text(&space)
            );
            let ask = AheadAsk {
                scene: Box::new(scene),
                space,
                square,
                live,
                at,
                from: s.drawn.clone(),
            };
            if s.data.send(DataAsk::Ahead(ask)).is_err() {
                eprintln!("play: the play data thread is gone");
            }
        }

        /// The cell loaded, when its thread is done: from now on it is the
        /// cell drawn, and the activation and the live world read its load.
        pub fn loaded(&mut self) -> Option<Result<Reloaded, String>> {
            let s = self.scripted.as_mut()?;
            let (rx, started, _) = s.loading.as_ref()?;
            let r = match rx.lock().map(|rx| rx.try_recv()) {
                Ok(Ok(r)) => r,
                Ok(Err(std::sync::mpsc::TryRecvError::Empty)) => return None,
                _ => Err("PlayCellLoad: the loading thread stopped".into()),
            };
            let waited = started.elapsed().as_secs_f64();
            s.loading = None;
            let mut r = match r {
                Ok(r) => r,
                Err(e) => return Some(Err(e)),
            };
            r.waited = waited;
            s.drawn = Some(r.cell.clone());
            // The new cell's cast is built anew.
            if let Some(c) = s.cast.as_mut() {
                c.built = None;
            }
            if let Some((refs, boxes)) = r.pick.take() {
                self.refs = refs;
                self.boxes = boxes;
            }
            if let Some(l) = r.live.take() {
                self.live = None;
                match self.follow(l) {
                    Ok(()) => {
                        let state = self.applied.clone();
                        if let (Some((live, _)), Some(state)) = (self.live.as_mut(), state) {
                            let b = fo4_core::Budget::new(1 << 32);
                            match live.apply(&state, &b) {
                                Ok(_) => self.generation += 1,
                                Err(e) => eprintln!("play: the live world: {e}"),
                            }
                        }
                    }
                    Err(e) => eprintln!("play: the live world of the loaded cell: {e}"),
                }
            }
            Some(Ok(r))
        }

        /// Asks the play data thread, once, to read the window's first cell
        /// again when it has nothing else to do ([`DataAsk::Prepare`]): the
        /// first change of cell then starts from its assets instead of an
        /// empty cache. Called each frame after the cast is asked, so the
        /// first cast is built before it.
        pub fn prepare(&mut self) {
            let Some(s) = self.scripted.as_mut() else {
                return;
            };
            if let Some((scene, live)) = s.prepare.take() {
                if s.data.send(DataAsk::Prepare(scene, live)).is_err() {
                    eprintln!("play: the play data thread is gone");
                }
            }
        }

        /// `--timeline-cast`: asks the cast's thread for the run's actors of
        /// the drawn cell at the run's second when what decides them
        /// changed since the cast drawn (or asked for), none being built.
        pub fn cast_ask(&mut self, seen: &Seen) {
            let Some(s) = self.scripted.as_mut() else {
                return;
            };
            let (Some(c), Some(cell), Some(t)) = (s.cast.as_mut(), s.drawn.clone(), &seen.timeline)
            else {
                return;
            };
            // One at a time, and none while a cell loads: the new cell's
            // cast is asked once it is drawn.
            if c.asked.is_some() || s.loading.is_some() {
                return;
            }
            let sig = c.signature(t, seen.timeline_gen, seen.t);
            if c.built.as_ref() == Some(&(cell.clone(), sig)) {
                return;
            }
            let ask = CastAsk {
                cell: cell.clone(),
                timeline: t.clone(),
                second: seen.t,
                sig,
            };
            if c.to.send(DataAsk::Cast(ask)).is_ok() {
                c.asked = Some((cell, sig));
            }
        }

        /// The cast the thread built, when it is for the cell drawn: the
        /// window draws it in place of the one before.
        pub fn cast_done(&mut self) -> Option<crate::timeline::CastScene> {
            let s = self.scripted.as_mut()?;
            let drawn = s.drawn.clone();
            let c = s.cast.as_mut()?;
            let (cell, sig, r) = c.from.lock().ok()?.try_recv().ok()?;
            // A cast asked before the one asked with a cell load (set
            // aside, or built for the cell before) leaves that one asked.
            if c.asked.as_ref() == Some(&(cell.clone(), sig)) {
                c.asked = None;
            }
            if drawn.as_ref() != Some(&cell) {
                return None;
            }
            match r {
                Ok(Some(x)) => {
                    c.built = Some((cell, sig));
                    c.builds += 1;
                    Some(x)
                }
                // Set aside for a cell load: asked again when due.
                Ok(None) => None,
                Err(e) => {
                    eprintln!("play: the cast: {e}");
                    // Not asked again until something changes.
                    c.built = Some((cell, sig));
                    None
                }
            }
        }

        /// What the activation key meets from the eye along `dir`.
        pub fn pick(
            &mut self,
            world: &fo4_walk::World,
            eye: [f64; 3],
            dir: [f64; 3],
        ) -> Option<FormKey> {
            let reach = self.reach?;
            let vis = &self.visibility;
            let boxes = self.bounds.then_some(&self.boxes);
            let hit = match &self.live {
                Some((live, _)) => live.pick(boxes, eye, dir, reach, &|k| {
                    live.decision(k) == Some(Decision::Absent)
                }),
                None => fo4_play::pick::first_of(world, &self.refs, boxes, eye, dir, reach, &|k| {
                    vis.get(k) == Some(&false)
                }),
            };
            let t = self.frames.t;
            let text = match &hit {
                Some(h) => format!("{:?} at {:.1} units", h.reference, h.distance),
                None => "nothing within reach".into(),
            };
            println!("play: activate at {t:.3} s: {text}");
            self.activations.push((t, text));
            hit.and_then(|h| h.reference)
        }
    }

    impl Drop for PlayRun {
        fn drop(&mut self) {
            self.close();
        }
    }

    impl PlayRun {
        /// The window closed: the run stops, writes its outputs and the
        /// window's process waits for it; its cast's and its input's
        /// counts are said. Once: dropping the run does it, and since W2h
        /// the window's process before it exits without dropping its
        /// world ([`leave_at_close`]).
        pub fn close(&mut self) {
            if std::mem::replace(&mut self.closed, true) {
                return;
            }
            let _ = self.to_run.send(ToRun::Stop);
            if let Some(s) = &self.scripted {
                s.gate.stop();
                if let Some(c) = &s.cast {
                    let cost = s.seen.lock().map(|x| x.timeline_cost).unwrap_or_default();
                    println!(
                        "play: cast: {} casts drawn; the run's timeline read {} times in {:.2} s on the run's thread",
                        c.builds, cost.0, cost.1
                    );
                }
            }
            if let Some(t) = self.thread.take() {
                match t.join() {
                    Ok(Ok(counts)) => {
                        for (k, v) in counts {
                            println!("play: {k}\t{v}");
                        }
                    }
                    Ok(Err(e)) => eprintln!("play: the run failed: {e}"),
                    Err(_) => eprintln!("play: the run's thread panicked"),
                }
            }
        }
    }

    // ---- The scripted input (`--play-input`) ----

    /// How far the window's clock lets the scripted run go: the run waits
    /// for each slice's second until the window has drawn that far. While
    /// the run is busy (not waiting: a walking world built again, a load
    /// door crossed) the clock does not run ahead of it by more than
    /// [`GATE_BUSY_MAX`], so the window does not draw a place the run has
    /// already left for long.
    #[derive(Default)]
    pub struct Gate {
        state: Mutex<GateState>,
        moved: Condvar,
    }

    #[derive(Default)]
    struct GateState {
        /// The second the run may reach.
        horizon: f64,
        /// The window's seconds drawn while the run was busy, given when it
        /// waits again.
        owed: f64,
        waiting: bool,
        stopped: bool,
        /// The person's commands at their seconds, not yet taken by the
        /// walker (`--play-keys`), in the order of their seconds.
        queued: Vec<fo4_play::input::Event>,
        /// The play clock at the last frame that gave the person's
        /// commands a second, and the second no later command goes before
        /// (after commands made while the clock stood).
        stamped: f64,
        floor: f64,
        /// Commands made while the play clock stood (a walking world built
        /// again, a cell loading), with the window's wall clock when each
        /// was made: given when the clock runs again ([`Gate::submit`]).
        deferred: Vec<(f64, fo4_play::input::Command)>,
    }

    impl GateState {
        /// The window drew `dt` seconds more: the horizon moves while the
        /// run waits, else the run is owed them, up to [`GATE_BUSY_MAX`].
        fn add(&mut self, dt: f64) {
            if dt.is_finite() && dt > 0.0 {
                if self.waiting {
                    self.horizon += dt;
                } else {
                    self.owed = (self.owed + dt).min(GATE_BUSY_MAX);
                }
            }
        }
    }

    /// The window's seconds a busy run may be owed at most.
    pub const GATE_BUSY_MAX: f64 = 0.25;

    /// Commands made while the play clock stood are given as it runs
    /// again, spread as they were made, each gap between two of them kept
    /// up to this many seconds of the play clock (a viewer policy: a key
    /// tapped during a load still moves the walker for as long as it was
    /// held, up to this).
    pub const DEFERRED_GAP_MAX: f64 = 0.5;

    impl Gate {
        /// Waits until the window's clock reaches `until`; `false` when the
        /// window closed.
        fn wait(&self, until: f64) -> bool {
            self.wait_then(until, |_| ()).is_some()
        }

        /// Waits as [`Gate::wait`] does, then reads the state; `None` when
        /// the window closed.
        fn wait_then<T>(&self, until: f64, read: impl FnOnce(&mut GateState) -> T) -> Option<T> {
            let mut g = self.state.lock().ok()?;
            if g.owed > 0.0 {
                g.horizon += std::mem::take(&mut g.owed);
            }
            while g.horizon < until && !g.stopped {
                g.waiting = true;
                g = self.moved.wait(g).ok()?;
            }
            g.waiting = false;
            if g.stopped {
                return None;
            }
            Some(read(&mut g))
        }

        /// The walker's side of the person's mode: waits until the
        /// window's clock reaches `until`, then takes the commands queued
        /// up to the clock, with the clock (every command up to it is
        /// known: later ones are stamped after it). `None`: the window
        /// closed.
        fn take_until(&self, until: f64) -> Option<(Vec<fo4_play::input::Event>, f64)> {
            self.wait_then(until, |g| {
                let n = g.queued.partition_point(|e| e.t <= g.horizon);
                (g.queued.drain(..n).collect(), g.horizon)
            })
        }

        /// The window's side of the person's mode: the window drew `dt`
        /// seconds more ([`Gate::advance`]) and the person gave `commands`
        /// in that frame, at `wall` seconds of the window's wall clock.
        /// They are stamped at the second the walker's clock reaches with
        /// this frame (the horizon, or what the busy run is owed added to
        /// it), which is after every second the walker was told it knows.
        /// In a frame where that clock does not move (the run busy past
        /// what it may be owed, a cell loading) they are kept, in order,
        /// and given when it moves again: spread from that second as they
        /// were made (each gap at most [`DEFERRED_GAP_MAX`]), looks kept to
        /// the last, later commands after them; so a key held across the stand
        /// stays held and a press made during it is neither lost nor
        /// collapsed with its release. Returns the commands stamped, and
        /// that second (the play clock).
        fn submit(
            &self,
            dt: f64,
            wall: f64,
            commands: Vec<fo4_play::input::Command>,
        ) -> (Vec<fo4_play::input::Event>, f64) {
            use fo4_play::input::{Command, Event};
            let mut events = Vec::new();
            let mut clock = 0.0;
            if let Ok(mut g) = self.state.lock() {
                // Stamped under the same lock as the clock moves, before
                // the walker can take the new horizon.
                g.add(dt);
                let t = g.horizon + g.owed;
                if t > g.stamped {
                    let base = t.max(g.floor);
                    let mut before = g.deferred.first().map_or(0.0, |d| d.0);
                    let mut off = 0.0;
                    for (w, command) in std::mem::take(&mut g.deferred) {
                        off += (w - before).clamp(0.0, DEFERRED_GAP_MAX);
                        before = w;
                        events.push(Event {
                            t: base + off,
                            command,
                        });
                    }
                    let at = base + off;
                    events.extend(commands.into_iter().map(|command| Event { t: at, command }));
                    g.floor = at;
                    g.stamped = t;
                    for e in &events {
                        let k = g.queued.partition_point(|q| q.t <= e.t);
                        g.queued.insert(k, *e);
                    }
                } else {
                    for command in commands {
                        // A look made while the clock stands replaces the
                        // one before it.
                        let look = |c: &Command| {
                            std::mem::discriminant(c) == std::mem::discriminant(&command)
                                && matches!(c, Command::Face(_) | Command::Pitch(_))
                        };
                        g.deferred.retain(|(_, c)| !look(c));
                        g.deferred.push((wall, command));
                    }
                }
                clock = t;
            }
            self.moved.notify_all();
            (events, clock)
        }

        /// The window drew `dt` seconds more: the run may go that much
        /// further when it waits, else (busy) when it next waits, up to
        /// [`GATE_BUSY_MAX`].
        fn advance(&self, dt: f64) {
            if let Ok(mut g) = self.state.lock() {
                g.add(dt);
            }
            self.moved.notify_all();
        }

        fn stop(&self) {
            if let Ok(mut g) = self.state.lock() {
                g.stopped = true;
            }
            self.moved.notify_all();
        }

        /// Whether the run waits for the window with the horizon at
        /// `until` or past it.
        fn waits_at(&self, until: f64) -> bool {
            self.state
                .lock()
                .is_ok_and(|g| g.waiting && g.horizon >= until)
        }

        /// `--play-from`: the run may go up to `until` whatever the
        /// window's clock (the horizon is raised to it, never lowered).
        /// The walker knows the recorded commands up to that second, so a
        /// command the person makes while the clock stands there is kept
        /// and given after it, when the clock runs (since the fifty-seventh
        /// round: a synthetic person's key in the first frame at the second
        /// was stamped at the second itself, and the walker, which knew it
        /// already, stopped with `PlayArrival`).
        fn open_to(&self, until: f64) {
            if let Ok(mut g) = self.state.lock() {
                if until.is_finite() && until > g.horizon {
                    g.horizon = until;
                }
                if until.is_finite() && until > g.stamped {
                    g.stamped = until;
                    g.floor = g.floor.max(until);
                }
            }
            self.moved.notify_all();
        }
    }

    /// The play thread's answer for one actor's place (`Seen::ground`):
    /// the place asked, and the height and the upward part of the normal
    /// of the highest surface under it (`None`: nothing there).
    pub type GroundAnswer = ([f64; 3], Option<(f64, f64)>);

    /// Where the scripted walker stands as the window draws it.
    #[derive(Debug, Clone, Default)]
    pub struct Seen {
        /// The second the run may reach (the last slice's end).
        pub t: f64,
        pub feet: Option<[f64; 3]>,
        pub space: Option<FormKey>,
        /// The cell the walker's walking world was last built about (the
        /// start, a grid square left, a load door, a MoveTo, a sit).
        pub cell: Option<FormKey>,
        /// Degrees from +X towards +Y, and above the horizontal.
        pub heading: Option<f64>,
        pub pitch: f64,
        /// The input is over or the run stopped.
        pub finished: bool,
        /// The run's thread is done: its error, if any.
        pub done: Option<Result<(), String>>,
        /// `--timeline-cast`: the run's timeline as last read, how many
        /// times it was read, and (reads, seconds) spent reading it.
        pub timeline: Option<Arc<fo4_scene::timeline::Timeline>>,
        pub timeline_gen: u64,
        pub timeline_cost: (u64, f64),
        /// The named platforms' moving parts where the walker's collision
        /// stands (`fo4_play::walker::Walker::platforms`).
        pub platforms: Vec<fo4_play::elevator::Platform>,
        /// With `--play-held-cue`: the walker's hold against a blocking
        /// shape (`fo4_play::walker::Held`; the status line's held cue).
        pub held: Option<fo4_play::walker::Held>,
        /// The last hold [`Seen::held`] showed that had stood half a second
        /// (the held cue's; since the fifty-eighth round), the second it
        /// was last seen standing and the feet then (since the
        /// fifty-seventh round:
        /// the way round answers a hold whose cue lingers after the key is
        /// let go, `fo4_play::words::answered_hold`).
        pub held_last: Option<(fo4_play::walker::Held, f64, [f64; 3])>,
        /// The seconds a hold stands before the way round answers it and
        /// before it is kept as [`Seen::held_last`]: the held cue's half
        /// second, or one slice less under `--play-held-answer-early`
        /// (`fo4_play::words::answer_held_seconds`; since the sixtieth
        /// round). `None`: the cue's.
        pub held_answer: Option<f64>,
        /// The record type of the base of the reference whose collision
        /// holds the walker in its last hold (`--play-held-cue`; the HUD's
        /// kind word, `crate::hud::held_kind`), kept until the next hold.
        pub held_kind: Option<[u8; 4]>,
        /// Whether that collision stands fixed in the walking world
        /// (`fo4_play::walker::Walker::held_fixed`; the kind word).
        pub held_fixed: Option<bool>,
        /// The held doors the walker's walking worlds have held so far,
        /// each with whether its box stands now
        /// (`fo4_play::walker::Walker::held_door_states`).
        pub doors: std::collections::BTreeMap<FormKey, bool>,
        /// `--debug-walk-lines`: asked for, and the segments last read.
        pub walk_lines_wanted: bool,
        pub walk_lines: Option<Arc<WalkLines>>,
        /// The collision markers' boxes of the walker's walking world, with
        /// their bounds and whether each stands now
        /// (`fo4_play::walker::Walker::marker_box_states`).
        pub boxes: std::collections::BTreeMap<FormKey, fo4_play::live::MarkerBoxState>,
        /// `--play-keys`: what the activation key would meet from the
        /// walker's eye (`fo4_play::walker::Walker::aim`), as a label.
        pub aim: Option<String>,
        /// Whether that is a thing E uses (not a static's collision or
        /// box, not a collision of no reference): the HUD's prompt.
        pub aim_usable: bool,
        /// The viewport's prompt for it: a short action and a plain name,
        /// from the record's type and display name only (`prompt_posed`).
        pub prompt: Option<String>,
        /// What the person's last activation did, as the viewport confirms
        /// it (opened, used, nothing), numbered so a window shows each once.
        pub confirm: Option<(u64, String)>,
        /// Where to go when the run has set no stage for a while
        /// ([`cue_line`]).
        pub cue: Option<String>,
        /// `--play-objective-aim`: where the displayed objective's target
        /// lies from the walker ([`aim_line`]; the status line's aid).
        pub objective_aim: Option<String>,
        /// With the aid's way: where the walker held now gets past what
        /// holds it, by its own collision test (`on the left`, `back off 200
        /// units`; `fo4_play::words::go_round_answered`), said with the held cue.
        pub go_round: Option<String>,
        /// The walker's walking world is being built again (the run is
        /// busy with it): the HUD says loading.
        pub building: bool,
        /// The cell that walking world is being built about: the window
        /// loads its drawing meanwhile.
        pub next_cell: Option<FormKey>,
        /// The space and grid square beyond a ride's load door whose
        /// walking world was last asked ahead, and the second (since W2d):
        /// the window draws that cell ahead ([`PlayRun::draw_ahead`]);
        /// since W2e with the walker's space when it was asked.
        pub draw_ahead: Option<(FormKey, [i32; 2], f64, Option<FormKey>)>,
        /// `--draw-cast-settles`: the places of the drawn actors the window
        /// asks the ground under (written by the window,
        /// [`Play::ask_ground`]), and the play thread's answers: for each
        /// actor the place asked and the walking world's highest surface at
        /// or below it raised by `crate::scene::SETTLE_UP` (its height and
        /// the upward part of its normal; `None`: nothing there).
        pub ground_asked: BTreeMap<FormKey, [f64; 3]>,
        pub ground: BTreeMap<FormKey, GroundAnswer>,
    }

    impl Seen {
        /// Keeps the hold shown now as the last one, with the second and
        /// the feet ([`Seen::held_last`]).
        pub fn note_held(&mut self) {
            // Only a hold the cue says (half a second old or more; since
            // the fifty-eighth round): a slide's own holds beginning again
            // every few ticks no longer replace it
            // (`fo4_play::words::answered_hold`).
            let at = self.held_answer.unwrap_or(crate::hud::HELD_SECONDS);
            if let Some(h) = self.held.filter(|h| self.t - h.since >= at) {
                self.held_last = Some((h, self.t, self.feet.unwrap_or(h.at)));
            }
        }
    }

    /// The scripted walker as the run's driver, held back by the window's
    /// clock; what the window shows is sent through the keyboard's link
    /// ([`fo4_play::link::Link`]) unchanged.
    struct Paced {
        walker: fo4_play::walker::Walker,
        log: Rc<RefCell<fo4_play::walker::Log>>,
        gate: Arc<Gate>,
        seen: Arc<Mutex<Seen>>,
        link: link::Link,
        feed: Sender<ToRun>,
        /// The log's grid rebuilds, crossings and looks already read.
        read: (usize, usize, usize),
        /// `--timeline-cast`: the run's timeline given to the window when
        /// the run's effects, logs or moves grew.
        timeline: Option<TimelineRead>,
        /// `--play-keys`: the camera's heading from the person's looks (not
        /// the walk's direction).
        keys: Option<BTreeMap<FormKey, Label>>,
        /// What E would meet given to the window, with a person's keys or a
        /// recorded input alike, and the labels of the references met so
        /// far (label, usable, base record type, display name).
        labels: BTreeMap<FormKey, Label>,
        /// The activations the log held when last read (a person's or a
        /// recorded input's), and
        /// an activation waiting for the run to take it: its line so far
        /// and the run's counts before it ([`Paced::publish_confirm`]).
        confirm: Confirming,
        /// The references whose activation also opens them.
        opens: Vec<FormKey>,
        /// When the run's thread started and the seconds its walking world
        /// took, said with its first slice ([`start_line`], since W3).
        started: Option<(std::time::Instant, f64)>,
        /// The held doors' states at the last look (`confirm_door`).
        confirm_doors: BTreeMap<FormKey, bool>,
        /// An activation read but not yet confirmed ([`confirm_ready`]).
        pending: Option<PendingConfirm>,
        /// The quest log's length and the run's second when it last grew
        /// ([`Paced::publish_cue`]).
        progress: (usize, f64),
        /// Each quest objective's last value the quest log gave
        /// ([`quest_progress`]), and the kinds of entries already reported
        /// as not counting.
        objectives: BTreeMap<(usize, u8, i32), Option<bool>>,
        not_counted: BTreeSet<&'static str>,
        /// The entries that counted as progress, by kind and quest, since
        /// the last report (a report every minute of the run).
        counted: (f64, BTreeMap<String, u64>),
        /// The person's activation targets (`--play-activate-person`): the
        /// space each stands in, its bounds' centre and its display name,
        /// read once ([`Paced::publish_cue`]).
        persons_at: Option<PersonsAt>,
        /// The run's effects read so far and the references a script
        /// activated in them ([`Paced::publish_cue`]: a target a script
        /// activated is used).
        scripted: (usize, BTreeSet<FormKey>),
        /// The use cue's last account in the window's log (a report: why
        /// it names a target or none), printed at each change.
        use_why: String,
        /// The go-back cue's sight walks of its place's look (since W2c).
        cue_look: CueLook,
        /// The progress second whose stall was last reported.
        stall_said: f64,
        /// The end of the last slice handed to the run: the input's clock
        /// ([`cue_clock`]).
        clock: f64,
        /// `--play-objective-aim`: what the objective aid has read so far
        /// ([`Paced::publish_objective_aim`]).
        aim: Option<ObjectiveAim>,
        /// `--play-from` with `--play-keys-after`: the seek's second and
        /// where its time went on the run's thread ([`SeekCost`]).
        seek: Option<SeekCost>,
    }

    /// Where a later start's seek spends the run thread's time
    /// (measurement only, said once at the second): slices, the walker's
    /// part, the window's status phases and the rest (the run's scripts and
    /// the link), against the wall seconds since the first slice.
    pub struct SeekCost {
        pub until: f64,
        /// The window's aid started (said once, [`seek_waits`]).
        aid: bool,
        started: Option<std::time::Instant>,
        slices: u64,
        walker: f64,
        phases: BTreeMap<&'static str, f64>,
        said: bool,
    }

    impl SeekCost {
        pub fn new(until: f64) -> Self {
            SeekCost {
                until,
                aid: false,
                started: None,
                slices: 0,
                walker: 0.0,
                phases: BTreeMap::new(),
                said: false,
            }
        }

        /// One slice's costs, the slice ending at the run's second `now`;
        /// at the second the line is printed once (that slice counted).
        pub fn add(&mut self, now: f64, phases: &[(&'static str, f64)], walker: f64) {
            let started = *self.started.get_or_insert_with(std::time::Instant::now);
            if self.said {
                return;
            }
            self.slices += 1;
            self.walker += walker;
            for (k, v) in phases {
                *self.phases.entry(k).or_default() += v;
            }
            if now >= self.until {
                self.said = true;
                println!(
                    "play: --play-from {:.3}: {}",
                    self.until,
                    self.line(started.elapsed().as_secs_f64())
                );
            }
        }

        /// The seek's line for `wall` seconds.
        pub fn line(&self, wall: f64) -> String {
            let status: f64 = self.phases.values().sum();
            let parts: Vec<String> = self
                .phases
                .iter()
                .filter(|x| *x.1 >= 0.05)
                .map(|(k, v)| format!("{k} {v:.1}"))
                .collect();
            format!(
                "the seek took {wall:.1} wall s on the run's thread: {} slices, the walker {:.1} s, the window's status {status:.1} s ({}), the run's scripts, scenes and link {:.1} s",
                self.slices,
                self.walker,
                if parts.is_empty() { "-".to_string() } else { parts.join(", ") },
                (wall - self.walker - status).max(0.0)
            )
        }
    }

    /// The wall time the objective aid's drop-words walks may take in one
    /// slice of the run's thread (viewer policy, since W3): past it a walk
    /// not ended waits for the next slice. In the vault's pod room one walk
    /// of [`fo4_play::walker::Walker::keys_fall`] took 1.5 s on the Mac, a
    /// line asked up to twenty, and the play clock stood meanwhile.
    pub const AID_WALK_SECONDS: f64 = 0.02;
    /// The ticks a drop-words walk is walked between looks at the clock;
    /// at least these are walked in a slice, so every walk ends.
    pub const AID_WALK_TICKS: usize = 4;
    /// The most drop-words walks kept begun (the oldest go first).
    pub const AID_WALKS_OPEN: usize = 4;

    /// The drop words' walk `walk` (start, bearing, length) walked on from
    /// where it stood (begun if new, [`fo4_play::walker::Walker::keys_fall_begin`])
    /// until it ends or [`AID_WALK_SECONDS`] since `began` have passed
    /// (checked every [`AID_WALK_TICKS`] ticks): its answer, the same as
    /// `keys_fall(..) == Some(true)`, or `None` while it goes on. A walk
    /// begun from no more than [`fo4_play::words::EDGE_AGAIN`] units away,
    /// its bearing within [`fo4_play::words::EDGE_AGAIN_TURN`] degrees and
    /// its length within `EDGE_AGAIN` units, stands for it (a person
    /// walking asks each slice from new feet; the line's drop words are
    /// kept over that much already, [`fo4_play::words::EdgeCache`]).
    fn aid_walk_on(
        walker: &fo4_play::walker::Walker,
        open: &mut Vec<(fo4_play::words::EdgeWalk, fo4_play::walker::FallWalk)>,
        walk: fo4_play::words::EdgeWalk,
        began: std::time::Instant,
    ) -> Option<bool> {
        use fo4_play::words::{EDGE_AGAIN, EDGE_AGAIN_TURN};
        let near = |k: &fo4_play::words::EdgeWalk| {
            (k.0[0] - walk.0[0]).hypot(k.0[1] - walk.0[1]) <= EDGE_AGAIN
                && (k.0[2] - walk.0[2]).abs() <= EDGE_AGAIN
                && ((k.1 - walk.1 + 180.0).rem_euclid(360.0) - 180.0).abs() <= EDGE_AGAIN_TURN
                && (k.2 - walk.2).abs() <= EDGE_AGAIN
        };
        let i = match open
            .iter()
            .position(|(k, _)| *k == walk)
            .or_else(|| open.iter().position(|(k, _)| near(k)))
        {
            Some(i) => i,
            None => {
                let Some(w) = walker.keys_fall_begin(walk.0, walk.1, walk.2) else {
                    return Some(false);
                };
                if open.len() >= AID_WALKS_OPEN {
                    open.remove(0);
                }
                open.push((walk, w));
                open.len() - 1
            }
        };
        loop {
            if let Some(x) = walker.keys_fall_on(&mut open[i].1, AID_WALK_TICKS) {
                open.remove(i);
                return Some(x);
            }
            if began.elapsed().as_secs_f64() >= AID_WALK_SECONDS {
                return None;
            }
        }
    }

    /// The wall time the way round a hold may take in one slice of the
    /// run's thread (viewer policy, since W2d): past it a walk not ended
    /// waits for the next slice. At the platform's edge on the prewar
    /// street the way round (`fo4_play::walker::Walker::go_round_held`,
    /// up to about 170 walks of a copy of the walker) found nothing and
    /// was asked again every slice: 1.6 to 2.5 s each on the Mac, 7 to
    /// 14 s on the two-core machine, the play clock standing meanwhile.
    pub const ROUND_WALK_SECONDS: f64 = 0.02;
    /// The ticks a way round's walk is walked between looks at the clock;
    /// at least these are walked in a slice, so every search ends.
    pub const ROUND_WALK_TICKS: u64 = 4;
    /// A question asked again with the feet within this (game units, on
    /// the ground and in height) of one searched, and the facing within
    /// [`ROUND_ASK_TURN`] degrees, takes its search and answer (viewer
    /// policy, since W2d: a walker held against a shape stands within a
    /// few units, its feet moving by 3 units from slice to slice).
    pub const ROUND_ASK_NEAR: f64 = 8.0;
    pub const ROUND_ASK_TURN: f64 = 5.0;
    /// The answers kept (the oldest go first).
    pub const ROUND_KEPT: usize = 8;

    /// The way round a hold asked across slices (viewer policy, since
    /// W2d): the search begun and not ended
    /// ([`fo4_play::walker::GoRoundSearch`]), and the answers found, each
    /// with its question and the walking world it was found in
    /// ([`fo4_play::walker::Walker::walks_token`]). An answer of no way
    /// round is kept too: the same hold asked again from the same feet and
    /// facing is not searched again.
    #[derive(Default)]
    pub struct RoundLook {
        open: Option<fo4_play::walker::GoRoundSearch>,
        kept: Vec<(
            fo4_play::walker::GoRoundAsk,
            u64,
            Option<fo4_play::walker::GoRound>,
        )>,
        /// The last ask went on past its slice: its walks go on.
        pub pending: bool,
    }

    impl RoundLook {
        /// Whether `b` asks what `a` asked (the same hold, side preferred,
        /// back-off left out and way; the feet within [`ROUND_ASK_NEAR`];
        /// the facing within [`ROUND_ASK_TURN`] degrees).
        pub fn same(a: &fo4_play::walker::GoRoundAsk, b: &fo4_play::walker::GoRoundAsk) -> bool {
            let turn = |f: [f64; 2], g: [f64; 2]| {
                let d = f[1].atan2(f[0]) - g[1].atan2(g[0]);
                (d.to_degrees() + 180.0).rem_euclid(360.0) - 180.0
            };
            a.held == b.held
                && a.prefer == b.prefer
                && a.no_back == b.no_back
                && a.way == b.way
                && (a.feet[0] - b.feet[0]).hypot(a.feet[1] - b.feet[1]) <= ROUND_ASK_NEAR
                && (a.feet[2] - b.feet[2]).abs() <= ROUND_ASK_NEAR
                && turn(a.forward, b.forward).abs() <= ROUND_ASK_TURN
        }

        /// The way round `ask` asks of `walker`: a kept answer for the
        /// same question in the same walking world; else the search for
        /// it (begun if new: a search for another question or world is
        /// dropped) walked on [`ROUND_WALK_TICKS`] ticks at a time until it
        /// ends or [`ROUND_WALK_SECONDS`] since `began` have passed. `None`
        /// while it goes on ([`RoundLook::pending`] set) or before the
        /// walker stands; `Some(None)` for no way round.
        pub fn ask(
            &mut self,
            walker: &fo4_play::walker::Walker,
            ask: fo4_play::walker::GoRoundAsk,
            began: std::time::Instant,
        ) -> Option<Option<fo4_play::walker::GoRound>> {
            self.pending = false;
            let token = walker.walks_token();
            if let Some((_, _, g)) = self
                .kept
                .iter()
                .rev()
                .find(|(a, t, _)| *t == token && Self::same(a, &ask))
            {
                return Some(*g);
            }
            let mut s = match self.open.take() {
                Some(s) if s.token == token && Self::same(&s.ask, &ask) => s,
                _ => walker.go_round_begin(ask)?,
            };
            let mut out_of_time = || began.elapsed().as_secs_f64() >= ROUND_WALK_SECONDS;
            match walker.go_round_on(&mut s, ROUND_WALK_TICKS, &mut out_of_time) {
                Some(g) => {
                    if self.kept.len() >= ROUND_KEPT {
                        self.kept.remove(0);
                    }
                    self.kept.push((s.ask, s.token, g));
                    Some(g)
                }
                None => {
                    self.open = Some(s);
                    self.pending = true;
                    None
                }
            }
        }
    }

    /// Whether a ride's draw-ahead ask is left behind (since W2e): the
    /// walker stands now in another space than the one it was asked in.
    /// An ask or a walker of no known space is not.
    pub fn ahead_left_behind(asked_in: Option<&FormKey>, now_in: Option<&FormKey>) -> bool {
        matches!((asked_in, now_in), (Some(a), Some(n)) if a != n)
    }

    /// The run thread's start, said once at its first slice (since W3: on
    /// the two-core machine the play clock first ran about four minutes
    /// after launch and nothing said where the run's thread spent them):
    /// the seconds from its start to its first slice, of them its walking
    /// world's, and the rest (the game's records and its new start).
    pub fn start_line(walk: f64, first: f64) -> String {
        format!(
            "play: the run's thread reached its first slice {first:.2} s after it started (its walking world {walk:.2} s, the game's records and new start {:.2} s)",
            (first - walk).max(0.0)
        )
    }

    /// What the objective aid reads once and keeps (`--play-objective-aim`):
    /// the placements' index, each objective's target aliases, the quest
    /// records the run has not cached, each reference's stored place, the
    /// doors between two spaces, and the last report line.
    #[derive(Default)]
    struct ObjectiveAim {
        cells: Option<fo4_vm::track::Cells>,
        targets: BTreeMap<(FormKey, i32), Vec<i32>>,
        infos: BTreeMap<FormKey, Option<Rc<fo4_vm::quest::QuestInfo>>>,
        places: BTreeMap<FormKey, Option<(FormKey, [f64; 3])>>,
        doors: BTreeMap<(FormKey, FormKey), Vec<[f64; 3]>>,
        said: String,
        /// `--play-objective-route`: the way's thread (started at the first
        /// need), the last request sent, the newest answer and its report.
        route: bool,
        router: Option<fo4_play::route::Router>,
        asked: Option<fo4_play::route::Ask>,
        way: Option<(fo4_play::route::Ask, Result<fo4_play::route::Way, String>)>,
        route_said: String,
        /// The places the walking world refused on the ways to the aimed
        /// point (`Walker::check_way`), left out of the next searches, and
        /// what the check of the way shown found.
        avoid: Vec<[f64; 3]>,
        /// The places refused in this session, per space, left out of every
        /// later search there (`fo4_play::route::Refused`, since the
        /// forty-first round), and the held place last said, said again
        /// until passed (`fo4_play::route::HoldSaid`).
        refused: fo4_play::route::Refused,
        hold_said: Option<fo4_play::route::HoldSaid>,
        /// The seconds held at about one place over its holds
        /// (`fo4_play::route::HeldTally`, since the forty-first round).
        tally: fo4_play::route::HeldTally,
        /// The waits' subjects' display names, read once each.
        names: BTreeMap<FormKey, Option<String>>,
        /// Searches again since the last request from a new place.
        retries: usize,
        /// The ways of this request the check refused, with their checks,
        /// for a choice among them when the searches run out
        /// (`fo4_play::walker::best_refused`).
        tried: Vec<(fo4_play::route::Way, fo4_play::walker::WayCheck)>,
        way_check: Option<fo4_play::walker::WayCheck>,
        /// The shown way's check being walked, a step a slice
        /// ([`ROUTE_CHECK_STEP`]), and how far it may go now.
        way_walk: Option<(fo4_play::walker::WayWalk, f64)>,
        /// `--play-objective-route-dry` (`play_objective_route_water_flag_v1`).
        dry: bool,
        /// `--play-objective-route-roads` (`play_objective_route_road_flag_v1`).
        roads: bool,
        /// `--play-objective-waits`: the stage-setter table's thread
        /// (started at the first need), the last request, the newest
        /// answer and its report.
        waits: bool,
        /// `--play-objective-waits-latest`
        /// (`play_objective_waits_latest_stage_v1`).
        waits_latest: bool,
        /// `--play-objective-waits-scene-lines`
        /// (`play_objective_waits_scene_lines_v1`).
        waits_scene_lines: bool,
        /// `--play-objective-target-conditions`
        /// (`play_objective_target_conditions_v1`): the conditions stored
        /// after each target, read once an objective, and whether they are
        /// read at all.
        conditions: bool,
        /// `--play-objective-distance`
        /// (`play_objective_distance_registration_v1`).
        distance: bool,
        /// The last report line of the distance waits.
        distance_said: String,
        /// The way round what holds the walker said with the held cue
        /// (`fo4_play::words::go_round_kept`, since the forty-fifth round).
        go_round: GoRoundState,
        /// The way round's walks, a few ticks a slice, and the answers
        /// found ([`RoundLook`], since W2d).
        round_look: RoundLook,
        /// A block met again (`fo4_play::words::BlockedAgain`, since the
        /// fifty-second round) and where its new way was asked from.
        blocked_again: fo4_play::words::BlockedAgain,
        again_asked: Option<[f64; 3]>,
        /// The drop words about the shown way's next turn
        /// (`fo4_play::words::EdgeCache`, since the forty-eighth round).
        edges: fo4_play::words::EdgeCache,
        /// The drop words' walks being walked, a few ticks a slice
        /// ([`aid_walk_on`], since W3), by their start, bearing and length.
        fall_walks: Vec<(fo4_play::words::EdgeWalk, fo4_play::walker::FallWalk)>,
        /// `--play-turn-passed` (`play_turn_passed_cut_v1`, since the
        /// fifty-sixth round): the shown way's next turn and the feet where
        /// a cut there was last tried and not walked (not tried again
        /// until either changes).
        passed: Option<([f64; 3], [f64; 3])>,
        /// `--play-way-changed` (`play_way_changed_said_v1`, since the
        /// fifty-eighth round): when the shown way last gave way to a newer
        /// one for the same goal, where the feet stood and why in a word.
        way_changed: Option<(f64, [f64; 3], &'static str)>,
        /// A later start's opening (`fo4_play::words::Opening`, since the
        /// forty-eighth round): armed once the run is at `--play-from`'s
        /// second.
        opening: fo4_play::words::Opening,
        /// `--play-guide` (`fo4_play::words::Guide`, since the forty-ninth
        /// round): after a later start's hand-over the line leads to these
        /// points instead of the objective's target.
        guide: Option<fo4_play::words::Guide>,
        lists: BTreeMap<(FormKey, i32), Vec<Vec<fo4_plugin::condition::Condition>>>,
        /// The manifest file the rows' process reads
        /// ([`waits_rows_in_a_process`]).
        manifest: String,
        waiter: Option<fo4_play::waits::Waiter>,
        /// Since W2f: the rows' process's text of the stage-setter table's
        /// setters (`fo4_vm::setters::const_setters_text`), for the run's
        /// saving ([`Driver::setters_table`]); empty until it has built.
        setters: SettersSlot,
        /// Since W2h: set at the input's end; a rows' process still waiting
        /// for memory ([`ROWS_FREE_MIB`]) then starts at once.
        hurry: Arc<std::sync::atomic::AtomicBool>,
        /// Since W2f: the rows' process was started (once, when the window
        /// has settled: [`WAITS_SETTLE_SECONDS`]).
        waits_started: bool,
        /// Since W2f: where the feet stood and the way's points when the
        /// shown way's narrow stretches were last looked for; a way kept
        /// with the feet still there is not looked along again (W2e-X: the
        /// clock stood 2.6 s at a scene's skip, the aid looking 0.2 to
        /// 0.26 s a slice along the same way from the same place).
        narrows_at: Option<([f64; 3], Vec<[f64; 3]>)>,
        waits_asked: Option<fo4_play::waits::Ask>,
        waits_got: Option<WaitsGot>,
        waits_said: String,
        /// Measurement only: this slice's parts ([`Laps`]).
        laps: Laps,
    }

    type WaitsGot = (
        fo4_play::waits::Ask,
        Result<Vec<fo4_play::waits::Want>, String>,
    );

    /// Where the rows' process leaves the text of the table's setters for
    /// the run's saving, or why it has none, once it has ended
    /// ([`waits_rows_in_a_process`]).
    pub type SettersSlot = Arc<Mutex<Option<Result<String, String>>>>;

    /// How many seconds of the run after the keys (`--play-from`'s second,
    /// else the run's start) the window waits before it starts the rows'
    /// process (viewer policy, since W2f): its 1.0 to 1.2 GiB then come
    /// after the first cell's loads, not with them. The waits' line at a
    /// target waits as long.
    pub const WAITS_SETTLE_SECONDS: f64 = 30.0;

    /// Whether the window's process ends without dropping what the
    /// operating system frees anyway, once every output is written (since
    /// W2h, viewer policy; on the two-core machine W2g-X's close spent
    /// 3.65 s dropping the interpreter, 2.10 s the walker and its threads,
    /// and 10.63 s from the run's last output to the window's loop's end,
    /// the app's world cleared). On unless `FO4_VIEW_DROP_AT_CLOSE` is
    /// set (measurement: everything dropped as before). The outputs are
    /// the same either way: each is written and closed before.
    pub fn leave_at_close() -> bool {
        std::env::var_os("FO4_VIEW_DROP_AT_CLOSE").is_none()
    }

    /// The longest the input's end waits for a rows' process still
    /// building, for its table at the run's saving (since W2f; viewer
    /// policy). Past it the process is stopped and the saving builds the
    /// table itself, as before.
    pub const WAITS_END_WAIT_SECONDS: f64 = 90.0;

    /// Mebibytes the machine must have available before the rows' process
    /// starts (since W2h, viewer policy): its peak, 1.0 to 1.05 GiB on the
    /// Mac (W2f), and half a gibibyte to spare. On the 8 GB machine W2g-X
    /// had 235 MB available a minute after the keys with the process at
    /// 974 MiB. `FO4_VIEW_ROWS_FREE_MIB` sets another (measurement only).
    pub const ROWS_FREE_MIB: u64 = 1536;

    /// Seconds between two reads of the available memory while the rows'
    /// process waits for it ([`ROWS_FREE_MIB`]; a read on Windows starts a
    /// PowerShell of about a second, on the waits' own thread).
    pub const ROWS_FREE_POLL_SECONDS: f64 = 15.0;

    /// The longest the rows' process waits for memory before it starts
    /// anyway (seconds; viewer policy): its rows and the saving's table
    /// are wanted within the session. The input's end ends the wait.
    pub const ROWS_FREE_WAIT_SECONDS: f64 = 120.0;

    /// [`ROWS_FREE_MIB`], or `FO4_VIEW_ROWS_FREE_MIB` when set.
    fn rows_free_mib() -> u64 {
        std::env::var("FO4_VIEW_ROWS_FREE_MIB")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(ROWS_FREE_MIB)
    }

    /// The first line of the rows' kept output (since W2h,
    /// [`rows_kept_path`]), before the key of what built it.
    pub const ROWS_KEPT_HEAD: &str = "# fo4-view waits rows, kept for key ";

    /// FNV-1a, 64 bits: a key that stays the same from one build and run
    /// to the next (the standard hasher's does not promise that).
    pub fn fnv64(bytes: &[u8]) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in bytes {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }

    /// What the rows' process's output is built from (since W2h): the
    /// viewer that builds it (its size and time), the manifest file's
    /// bytes, and each plugin, archive and loose file the manifest names
    /// (its size and time), as one text; `None` when any cannot be read
    /// (the process then runs, as before).
    pub fn rows_inputs(
        exe: &std::path::Path,
        manifest_file: &str,
        m: &fo4_core::Manifest,
    ) -> Option<String> {
        use std::fmt::Write as _;
        let stamp = |p: &std::path::Path| -> Option<String> {
            let md = std::fs::metadata(p).ok()?;
            let t = md
                .modified()
                .ok()?
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?
                .as_nanos();
            Some(format!("{} {t}", md.len()))
        };
        let mut text = String::new();
        let _ = writeln!(text, "viewer {}", stamp(exe)?);
        let _ = writeln!(
            text,
            "manifest {:016x}",
            fnv64(&std::fs::read(manifest_file).ok()?)
        );
        let mut files: Vec<std::path::PathBuf> =
            m.plugins.iter().map(|p| m.root.join(&p.path)).collect();
        for mount in &m.mounts {
            match mount {
                fo4_core::Mount::Archive { path, .. } => files.push(m.root.join(path)),
                fo4_core::Mount::Loose { base, files: f, .. } => {
                    let b = match base {
                        Some(b) => m.root.join(b),
                        None => m.root.clone(),
                    };
                    files.extend(f.iter().map(|x| b.join(x)));
                }
            }
        }
        for f in files {
            let _ = writeln!(text, "{} {}", f.display(), stamp(&f)?);
        }
        Some(text)
    }

    /// Where the rows' process's output is kept for the next window of the
    /// same viewer and game files (since W2h): beside the viewer, one file
    /// (`fo4-view.waits-rows.txt`), its first line [`ROWS_KEPT_HEAD`] and
    /// the key; the process writes it ([`waits_rows_main`], beside and then
    /// put in place, so a reader never sees half of it) and a new key
    /// writes it again. `FO4_VIEW_WAITS_ROWS_KEPT=0` keeps and reads
    /// nothing (measurement).
    pub fn rows_kept_path(exe: &std::path::Path) -> Option<std::path::PathBuf> {
        if std::env::var("FO4_VIEW_WAITS_ROWS_KEPT").is_ok_and(|v| v == "0") {
            return None;
        }
        Some(exe.with_extension("waits-rows.txt"))
    }

    /// The kept output's text after its first line, when that line holds
    /// `key`.
    pub fn rows_kept_text(kept: &str, key: &str) -> Option<String> {
        let (head, rest) = kept.split_once('\n')?;
        (head.strip_prefix(ROWS_KEPT_HEAD)? == key).then(|| rest.to_string())
    }

    /// Reads a completed rows file after checking its viewer and manifest key.
    fn read_kept_rows(
        exe: &std::path::Path,
        manifest: &str,
        m: &fo4_core::Manifest,
    ) -> Option<String> {
        let path = rows_kept_path(exe)?;
        let text = std::fs::read_to_string(path).ok()?;
        let inputs = rows_inputs(exe, manifest, m)?;
        rows_kept_text(&text, &format!("{:016x}", fnv64(inputs.as_bytes())))
    }

    /// The line between the rows and the setters in the rows' process's
    /// output ([`waits_rows_main`]).
    pub const SETTERS_MARK: &str = "--- setters\n";

    /// Whether the shown way's narrow stretches were looked for from
    /// `feet` along `points` last (`at`; since W2f): then they are as they
    /// were, the walking world unchanged while the feet stand.
    pub fn narrows_looked(
        at: Option<&([f64; 3], Vec<[f64; 3]>)>,
        feet: [f64; 3],
        points: &[[f64; 3]],
    ) -> bool {
        at.is_some_and(|(f, p)| *f == feet && p.as_slice() == points)
    }

    /// The rows' process's output split at [`SETTERS_MARK`]: the rows'
    /// text and the setters' text (none in an output without the mark).
    pub fn split_rows_output(out: &str) -> (&str, Option<&str>) {
        let at = if out.starts_with(SETTERS_MARK) {
            Some(0)
        } else {
            out.find(&format!("\n{SETTERS_MARK}")).map(|i| i + 1)
        };
        match at {
            Some(i) => (&out[..i], Some(&out[i + SETTERS_MARK.len()..])),
            None => (out, None),
        }
    }

    /// Measurement only: the wall seconds of the named parts of one
    /// slice's objective aid, summed by name ([`Laps::lap`]: the time since
    /// the last mark goes to the name given), said with a slow slice of
    /// the window's status.
    #[derive(Default)]
    pub struct Laps {
        at: Option<std::time::Instant>,
        pub parts: Vec<(&'static str, f64)>,
    }

    impl Laps {
        /// Starts the laps afresh (the parts of the last slice dropped).
        pub fn start(&mut self) {
            self.parts.clear();
            self.at = Some(std::time::Instant::now());
        }

        /// The time since the last mark (or the start) added to `name`.
        pub fn lap(&mut self, name: &'static str) {
            let now = std::time::Instant::now();
            let s = self.at.map_or(0.0, |a| (now - a).as_secs_f64());
            self.at = Some(now);
            match self.parts.iter_mut().find(|p| p.0 == name) {
                Some(p) => p.1 += s,
                None => self.parts.push((name, s)),
            }
        }
    }

    /// The waits' rows built by a process of their own: this viewer run
    /// again with `--play-waits-rows MANIFEST` ([`waits_rows_main`]), its
    /// rows read from its output. The table and the records and scripts
    /// that build it (some 700 MiB the allocator would keep after the
    /// build) go with that process; the window keeps the rows alone, and
    /// since W2f the text of the table's setters in `setters` for the
    /// run's saving. On Windows the process runs below normal priority
    /// (since W2f): on two cores it gives way to the window's threads.
    fn waits_rows_in_a_process(
        manifest: String,
        setters: SettersSlot,
        hurry: Arc<std::sync::atomic::AtomicBool>,
    ) -> fo4_play::waits::RowsBuilder {
        Box::new(move |m, stop| {
            let (rows, table) = rows_from_a_process(&manifest, m, stop, &hurry);
            if let Ok(mut slot) = setters.lock() {
                *slot = Some(table);
            }
            rows
        })
    }

    /// [`waits_rows_in_a_process`]'s build: the rows, and the setters'
    /// text or why there is none.
    fn rows_from_a_process(
        manifest: &str,
        m: &fo4_core::Manifest,
        stop: &std::sync::atomic::AtomicBool,
        hurry: &std::sync::atomic::AtomicBool,
    ) -> (
        Result<fo4_play::waits::Rows, String>,
        Result<String, String>,
    ) {
        let both = |e: String| (Err(e.clone()), Err(e));
        let exe = match waits_rows_exe() {
            Ok(x) => x,
            Err(e) => return both(format!("PlayWaitsRows: {e}")),
        };
        let started = std::time::Instant::now();
        // Since W2h: the output an earlier window of the same viewer and
        // game files kept, when there is one.
        if let Some(text) = read_kept_rows(&exe, manifest, m) {
            println!(
                "play: objective waits: the rows' process's output kept by an earlier window of this viewer and these game files read in {:.2} s (no process started)",
                started.elapsed().as_secs_f64()
            );
            return rows_and_table(&text, started, "kept");
        }
        // Since W2h: the process starts once the machine has the memory
        // for it, or after the longest wait, or at the input's end.
        let need = rows_free_mib();
        let mut last = None;
        loop {
            let waited = started.elapsed().as_secs_f64();
            if hurry.load(std::sync::atomic::Ordering::SeqCst) || waited >= ROWS_FREE_WAIT_SECONDS {
                break;
            }
            if stop.load(std::sync::atomic::Ordering::SeqCst) {
                println!(
                    "play: objective waits: the rows' process not started after {waited:.2} s (the input ended)"
                );
                return both("PlayWaitsRows: the rows' process stopped as the input ended".into());
            }
            last = crate::free_memory::available_mib();
            match last {
                Some(a) if a < need => {}
                _ => break,
            }
            let poll = std::time::Instant::now();
            while poll.elapsed().as_secs_f64() < ROWS_FREE_POLL_SECONDS
                && !stop.load(std::sync::atomic::Ordering::SeqCst)
                && !hurry.load(std::sync::atomic::Ordering::SeqCst)
            {
                std::thread::sleep(std::time::Duration::from_millis(STOP_POLL_MS));
            }
        }
        let waited = started.elapsed().as_secs_f64();
        if waited >= 1.0 {
            println!(
                "play: objective waits: the rows' process starts after {waited:.2} s waiting for memory ({} MiB available at the last read, at least {need} asked; viewer policy)",
                last.map_or("unknown".to_string(), |a| a.to_string())
            );
        }
        let mut cmd = std::process::Command::new(&exe);
        cmd.arg(WAITS_ROWS_FLAG).arg(manifest);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // BELOW_NORMAL_PRIORITY_CLASS.
            cmd.creation_flags(0x0000_4000);
        }
        let out = match output_unless_stopped(cmd, stop) {
            Ok(Some(out)) => out,
            Ok(None) => {
                println!(
                    "play: objective waits: the rows' process stopped after {:.2} s (the input ended)",
                    started.elapsed().as_secs_f64()
                );
                return both("PlayWaitsRows: the rows' process stopped as the input ended".into());
            }
            Err(e) => return both(format!("PlayWaitsRows: {e}")),
        };
        if !out.status.success() {
            return both(format!(
                "PlayWaitsRows: the rows' process ended {}: {}",
                out.status,
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        let text = String::from_utf8_lossy(&out.stdout);
        rows_and_table(&text, started, String::from_utf8_lossy(&out.stderr).trim())
    }

    /// The rows and the setters' text of a rows' process's output (from
    /// the process, or kept: `from` says), each said.
    fn rows_and_table(
        text: &str,
        started: std::time::Instant,
        from: &str,
    ) -> (
        Result<fo4_play::waits::Rows, String>,
        Result<String, String>,
    ) {
        let (rows_text, setters_text) = split_rows_output(text);
        let rows = fo4_play::waits::Rows::parse(rows_text);
        if let Ok(rows) = &rows {
            println!(
                "play: objective waits: {} rows from the rows' process in {:.2} s ({})",
                rows.0.len(),
                started.elapsed().as_secs_f64(),
                from
            );
        }
        let table = match setters_text {
            Some(s) => {
                println!(
                    "play: objective waits: the table's setters from the rows' process kept for the saving ({} lines, {} bytes)",
                    s.lines().count(),
                    s.len()
                );
                Ok(s.to_string())
            }
            None => Err("PlayWaitsRows: no setters in the rows' process's output".into()),
        };
        (rows, table)
    }

    /// A process's output as `Command::output` gives it, or `None` when
    /// `stop` is set first: the process is then ended (its own child,
    /// by its handle) and waited for (since W2e: the rows' process went on
    /// some 50 s after the input ended, on the two-core machine through
    /// the window's saving, for rows nobody would read).
    pub(crate) fn output_unless_stopped(
        mut cmd: std::process::Command,
        stop: &std::sync::atomic::AtomicBool,
    ) -> std::io::Result<Option<std::process::Output>> {
        use std::process::Stdio;
        fn drain<R: std::io::Read + Send + 'static>(
            r: Option<R>,
        ) -> Option<std::thread::JoinHandle<Vec<u8>>> {
            r.map(|mut r| {
                std::thread::spawn(move || {
                    let mut v = Vec::new();
                    let _ = r.read_to_end(&mut v);
                    v
                })
            })
        }
        let mut child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let (out, err) = (drain(child.stdout.take()), drain(child.stderr.take()));
        let status = loop {
            if let Some(s) = child.try_wait()? {
                break Some(s);
            }
            if stop.load(std::sync::atomic::Ordering::SeqCst) {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            std::thread::sleep(std::time::Duration::from_millis(STOP_POLL_MS));
        };
        let take = |h: Option<std::thread::JoinHandle<Vec<u8>>>| {
            h.and_then(|h| h.join().ok()).unwrap_or_default()
        };
        let (stdout, stderr) = (take(out), take(err));
        Ok(status.map(|status| std::process::Output {
            status,
            stdout,
            stderr,
        }))
    }

    /// How often [`output_unless_stopped`] looks whether its process ended
    /// or it was told to stop (milliseconds; viewer policy).
    const STOP_POLL_MS: u64 = 50;

    /// The flag that runs this viewer as the waits' rows' process.
    pub const WAITS_ROWS_FLAG: &str = "--play-waits-rows";

    /// The viewer that builds the waits' rows: this one.
    #[cfg(not(test))]
    fn waits_rows_exe() -> std::io::Result<std::path::PathBuf> {
        std::env::current_exe()
    }

    /// In the tests (a test binary is not the viewer): the viewer
    /// `FO4_VIEW_WAITS_ROWS_EXE` names, else this binary (whose rows'
    /// process then fails and the aid has no waits' line).
    #[cfg(test)]
    fn waits_rows_exe() -> std::io::Result<std::path::PathBuf> {
        match std::env::var_os("FO4_VIEW_WAITS_ROWS_EXE") {
            Some(x) => Ok(x.into()),
            None => std::env::current_exe(),
        }
    }

    /// `--play-waits-rows MANIFEST`: builds the stage-setter table of the
    /// manifest's records and scripts and writes the waits' rows to
    /// standard output ([`fo4_play::waits::Rows::text`]), then since W2f
    /// [`SETTERS_MARK`] and the text of the table's setters of constant
    /// quest and stage (`fo4_vm::setters::const_setters_text`, for the
    /// run's saving), its seconds to standard error.
    pub fn waits_rows_main(manifest: &str) -> Result<(), String> {
        let started = std::time::Instant::now();
        let m =
            fo4_core::Manifest::load(std::path::Path::new(manifest)).map_err(|e| e.to_string())?;
        let (rows, setters) = fo4_play::waits::build_rows_and_setters(&m)?;
        let text = format!("{}{SETTERS_MARK}{setters}", rows.text());
        use std::io::Write as _;
        let mut out = std::io::stdout().lock();
        out.write_all(text.as_bytes())
            .and_then(|()| out.flush())
            .map_err(|e| e.to_string())?;
        // Since W2h: kept beside this viewer for the next window of the
        // same viewer and game files ([`rows_kept_path`]); run alone after
        // a build it prepares the first window too.
        let kept = std::env::current_exe().ok().and_then(|exe| {
            let key = rows_inputs(&exe, manifest, &m)?;
            Some((
                rows_kept_path(&exe)?,
                format!("{:016x}", fnv64(key.as_bytes())),
            ))
        });
        let said = match kept {
            Some((path, key)) => {
                let part = path.with_extension("txt.part");
                match std::fs::write(&part, format!("{ROWS_KEPT_HEAD}{key}\n{text}"))
                    .and_then(|()| std::fs::rename(&part, &path))
                {
                    Ok(()) => format!("kept in {}", path.display()),
                    Err(e) => format!("not kept: {e}"),
                }
            }
            None => "not kept".to_string(),
        };
        eprintln!(
            "built in {:.2} s in a process of its own, {said}",
            started.elapsed().as_secs_f64()
        );
        Ok(())
    }

    /// How near the objective's target (game units on the ground) the
    /// walker counts as there for the waits' line (viewer policy): the
    /// 34th session's person stood 29 to 445 units from it at the house.
    pub const HERE_REACH: f64 = 512.0;

    /// The placed reference the objective aid aims at: of the targets'
    /// places `at` and the references `refs` holding them (in the same
    /// order), the one standing at `p`.
    pub fn aimed_reference(
        at: &[(FormKey, [f64; 3])],
        refs: &[FormKey],
        p: [f64; 3],
    ) -> Option<FormKey> {
        at.iter()
            .position(|(_, x)| *x == p)
            .and_then(|i| refs.get(i))
            .cloned()
    }

    /// One act of the waits' line: the act, the subject's display name
    /// when the records give one, its place when it stands in the walker's
    /// space, and for a subject with no name its kind from the records at
    /// run time with its state when the play mode knows it (`door, open`;
    /// [`subject_kind`]).
    pub type HereAct = (
        fo4_play::waits::Act,
        Option<String>,
        Option<[f64; 3]>,
        Option<String>,
    );

    /// A kind word for a waits subject the records give no name (viewer
    /// policy, read at run time, no name shown): a reference that stores a
    /// primitive (`XPRM`, a trigger volume) is `marked area`, else its
    /// base's record type: `door`, `activator`, `container`, `furniture`,
    /// `terminal`; `None` for any other.
    pub fn subject_kind(
        store: &fo4_plugin::typed::Store,
        k: &FormKey,
        b: &fo4_core::Budget,
    ) -> Option<&'static str> {
        if let Ok(Some((r, _))) = store.raw_with_plugin(k, b) {
            if r.signature != *b"NPC_" && matches!(fo4_vm::track::primitive_of(&r), Ok(Some(_))) {
                return Some("marked area");
            }
        }
        let base = fo4_vm::bind::base_of(store, k, b).ok().flatten()?;
        Some(match &store.signature(&base)? {
            b"DOOR" => "door",
            b"ACTI" | b"TACT" => "activator",
            b"CONT" => "container",
            b"FURN" => "furniture",
            b"TERM" => "terminal",
            _ => return None,
        })
    }

    /// What an act is about in general words, for a line that names no
    /// subject near (`entering a place`, `talking to someone`).
    pub fn act_in_general(act: fo4_play::waits::Act) -> &'static str {
        use fo4_play::waits::Act;
        match act {
            Act::Use => "using something",
            Act::Enter => "entering a place",
            Act::Leave => "leaving a place",
            Act::Talk => "talking to someone",
            Act::Read => "reading something",
            Act::Take => "taking something",
            Act::Defeat => "a fight",
        }
    }

    /// The waits' line (`--play-objective-waits`,
    /// `play_objective_waits_setters_v1`): `objective: here - ` and one
    /// act, the first the next stages' setters name (in the order the
    /// stages wait for them) whose subject stands within [`HERE_REACH`] of
    /// the walker or has no known place in this space (a subject farther
    /// away is passed over), `<verb> <name>` with the distance and side
    /// when the subject stands more than [`CUE_STRAIGHT`] units away. A
    /// subject with no name is said by its kind read at run time with its
    /// state (`enter the marked area`, `use the door (shut)`), else
    /// `the marked place` for enter and leave, `something` to use or take,
    /// `someone` to talk to, `something to read`, and for a fight `defeat -
    /// nothing to fight here in this build` (never a bare `it`). ` (not
    /// run in this build)` when the act is not one the play mode gives the
    /// run; `objective: here - the records name no act for what comes next`
    /// when there is none. When none stands near, the nearest subject with
    /// a place in this space and a name or a kind, with its distance and
    /// side (`objective: here - next: enter the marked area, 1450 units to
    /// the left`; since the thirty-ninth round), else what the next stages
    /// wait for in general words and that it is not here (`objective: here
    /// - next: entering a place, not here (none within 512 units)`).
    pub fn here_line(feet: [f64; 3], heading: Option<f64>, acts: &[HereAct]) -> String {
        use fo4_play::waits::Act;
        if acts.is_empty() {
            return "objective: here - the records name no act for what comes next".into();
        }
        let near = |at: &Option<[f64; 3]>| match at {
            Some(p) => {
                let d = (p[0] - feet[0]).hypot(p[1] - feet[1]);
                (d <= HERE_REACH).then_some(d)
            }
            None => Some(f64::INFINITY),
        };
        let Some((d, (act, name, at, kind))) = acts.iter().find_map(|a| near(&a.2).map(|d| (d, a)))
        else {
            // None near: the nearest subject with a place, by its name or
            // kind, its distance and side (the 37th session's `entering a
            // place, not here` left the place unsaid).
            let nearest = acts
                .iter()
                .filter_map(|a| {
                    let p = a.2?;
                    Some(((p[0] - feet[0]).hypot(p[1] - feet[1]), p, a))
                })
                .min_by(|x, y| x.0.total_cmp(&y.0));
            if let Some((d, p, (act, name, _, kind))) = nearest {
                let what = match (name, kind) {
                    (Some(n), _) => Some(format!("{} {n}", act.verb())),
                    (None, Some(k)) => Some(format!("{} the {k}", act.verb())),
                    (None, None) => None,
                };
                if let Some(what) = what.filter(|_| *act != Act::Defeat) {
                    return format!(
                        "objective: here - next: {what}, {d:.0} units {}",
                        cue_side(feet, heading, p)
                    );
                }
            }
            let mut general: Vec<&str> = Vec::new();
            for (act, ..) in acts {
                let g = act_in_general(*act);
                if !general.contains(&g) {
                    general.push(g);
                }
            }
            general.truncate(2);
            return format!(
                "objective: here - next: {}, not here (none within {HERE_REACH:.0} units)",
                general.join(" or ")
            );
        };
        let mut w = match (name, kind, act) {
            (Some(n), _, _) => format!("{} {n}", act.verb()),
            (None, _, Act::Defeat) => "defeat - nothing to fight here in this build".into(),
            (None, Some(k), _) => format!("{} the {k}", act.verb()),
            (None, None, Act::Enter | Act::Leave) => format!("{} the marked place", act.verb()),
            (None, None, Act::Talk) => "talk to someone".into(),
            (None, None, Act::Read) => "read something".into(),
            (None, None, Act::Use | Act::Take) => format!("{} something", act.verb()),
        };
        if let Some(p) = at {
            if d > CUE_STRAIGHT && !(name.is_none() && *act == Act::Defeat) {
                w += &format!(" {d:.0} units {}", cue_side(feet, heading, *p));
            }
        }
        let unplayed = !act.played() && !w.ends_with("in this build");
        format!(
            "objective: here - {w}{}",
            if unplayed {
                " (not run in this build)"
            } else {
                ""
            }
        )
    }

    /// A target's place (space and position) and the reference holding it.
    pub type HeldTarget = ((FormKey, [f64; 3]), FormKey);

    /// The start of the waits' line when the records name no act.
    pub const HERE_NO_ACT: &str = "objective: here - the records name no act";

    /// The waits' line ([`here_line`]) said with no objective displayed
    /// (`--play-objective-waits-latest`, `play_objective_waits_latest_stage_v1`;
    /// since the forty-third round: the 41st B stood at the shut front door
    /// the quest waited on with no line at all): `no objective shown - next:`
    /// and the act with its subject, distance and side; `None` when the
    /// records name no act (nothing said, as before).
    pub fn latest_line(here: &str) -> Option<String> {
        if here.starts_with(HERE_NO_ACT) {
            return None;
        }
        // Only the waits' line: before its answer the aid's own words
        // (`objective: 0 units here`) mean nothing here.
        let rest = here.strip_prefix("objective: here - ")?;
        let rest = rest.strip_prefix("next: ").unwrap_or(rest);
        Some(format!("no objective shown - next: {rest}"))
    }

    /// The aid's words for a place the run waits for the walker to come
    /// within (`--play-objective-distance`,
    /// `play_objective_distance_registration_v1`): `objective: step N units
    /// <side>` toward the registration's reference, N the units left to
    /// its threshold rounded up (said down to 1); `None` once inside.
    pub fn step_line(
        feet: [f64; 3],
        heading: Option<f64>,
        w: &fo4_play::step::Wait,
    ) -> Option<String> {
        let n = fo4_play::step::left(feet, w);
        (n > 0.0).then(|| {
            format!(
                "objective: step {:.0} units {} (the run waits for you within {:.0} units of a placed mark there)",
                n.ceil().max(1.0),
                cue_side(feet, heading, fo4_play::step::toward(w)),
                w.within
            )
        })
    }

    /// How far along the way (game units) its check against the walking
    /// world walks at most, and how many times one request is searched
    /// again round a refused place before the way is shown as it is
    /// (viewer policy).
    pub const ROUTE_CHECK_MOST: f64 = 6000.0;
    /// How far the check walks on in one slice of the run (viewer policy,
    /// the thirty-eighth round: a whole check took up to 0.4 s of a slice
    /// on the run's thread).
    pub const ROUTE_CHECK_STEP: f64 = 1500.0;
    pub const ROUTE_AVOID_MOST: usize = 4;
    /// How near the walker (game units along the way) a place the way's
    /// check is refused at is said as a hold and not searched round
    /// (viewer policy, the fortieth round: the 38th A stood beside a post
    /// on the trail before the first bridge; the check slid off it 33
    /// units on, the searches round it each time met it again, the walker's
    /// own triangles kept, and the fifth way, 19,582 units back round the
    /// hills, was shown as `turn back`).
    pub const ROUTE_REFUSED_AT_FEET: f64 = 64.0;

    /// How much longer (times) than the shortest way the check refused for a
    /// request a way found round the refused places may be and still be
    /// shown (viewer policy, the fortieth round): beyond it the refused way
    /// is shown with its hold said.
    pub const ROUTE_DETOUR_MOST: f64 = 2.0;

    /// The refused way (index into `tried`, their lengths) to show instead
    /// of a way of `length` found round them: the shortest, when `length`
    /// is more than [`ROUTE_DETOUR_MOST`] times it.
    pub fn detour_instead(length: f64, tried: &[f64]) -> Option<usize> {
        let (i, s) = tried
            .iter()
            .copied()
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        (length > ROUTE_DETOUR_MOST * s).then_some(i)
    }

    /// Whether a way the check refused `checked` units on, its copy stopped
    /// for `why`, is searched again round the place: while fewer than
    /// [`ROUTE_AVOID_MOST`] searches were made for the request, and not for
    /// a slide within [`ROUTE_REFUSED_AT_FEET`] of the walker (a step aside
    /// passes it; a block there, a barricade across the way, is searched
    /// round).
    pub fn search_round(
        retries: usize,
        checked: Option<f64>,
        why: Option<fo4_walk::controller::ProbeStop>,
    ) -> bool {
        let slid_at_feet = why == Some(fo4_walk::controller::ProbeStop::Slid)
            && checked.is_some_and(|c| c <= ROUTE_REFUSED_AT_FEET);
        retries < ROUTE_AVOID_MOST && !slid_at_feet
    }
    /// The most refused places kept for a goal's searches (the oldest
    /// go first).
    pub const ROUTE_AVOID_KEPT: usize = 16;

    /// [`route_line`] with what the way's check against the walking world
    /// found (`fo4_play::walker::Walker::check_way`): `checked N units
    /// ahead` when it stopped where the walking world ends, `checked` when
    /// it walked the way whole, `held N units ahead` when it was refused
    /// there after the searches round it, in the brackets after the way.
    /// (The window says it through `fo4_play::words::route_line_opening`;
    /// kept for the tests' readings.)
    #[cfg(test)]
    pub fn route_line_checked(
        feet: [f64; 3],
        heading: Option<f64>,
        aim: &fo4_play::objective::Aim,
        way: Option<&Result<fo4_play::route::Way, String>>,
        check: Option<&fo4_play::walker::WayCheck>,
    ) -> String {
        route_line_door(feet, heading, aim, way, check, false)
    }

    // The line's words are fo4-play's (`fo4_play::words`, since the
    // forty-sixth round), so that `route_walk`'s person reads what the
    // window shows.
    pub use fo4_play::words::{aim_line, cue_side, GoRoundState, CUE_STRAIGHT, HOLD_SAID_WITHIN};
    #[cfg(test)]
    pub use fo4_play::words::{go_round_kept, route_line, route_line_door, turn_after};

    /// Whether a hold is a shut door the person opens with E: its
    /// reference's base is a door record and the held doors' reading holds
    /// its box standing (`shut`: `Some(true)`). A door that reading does not
    /// hold, or holds open, or any other solid is a plain hold.
    pub fn hold_is_door(kind: Option<[u8; 4]>, shut: Option<bool>) -> bool {
        kind == Some(*b"DOOR") && shut == Some(true)
    }

    /// A request's places to leave out: the session's refused places of
    /// `space` (`fo4_play::route::Refused`), the doors the window draws as
    /// stored whatever their state (`still`: where their moving parts
    /// stand, `fo4_play::live::Live::drawn_still`; since the fifty-third
    /// round, so that the way does not count on a gate the person sees
    /// shut) and the request's own.
    pub fn with_session(
        refused: &fo4_play::route::Refused,
        space: &FormKey,
        still: &[[f64; 3]],
        own: &[[f64; 3]],
    ) -> Vec<[f64; 3]> {
        let mut v = refused.of(space);
        v.extend_from_slice(still);
        v.extend_from_slice(own);
        v
    }

    /// The check to say with the shown way (viewer policy since the
    /// forty-first round): a hold the shown way's check found near enough
    /// to be said is kept as the place said (`fo4_play::route::HoldSaid`);
    /// while no such hold is found, the place said last is said again,
    /// counted along the shown way, until the feet pass it or the way runs
    /// elsewhere ([`fo4_play::route::HoldSaid::left`]). `None`: the shown
    /// way's own check.
    pub fn hold_kept(
        said: &mut Option<fo4_play::route::HoldSaid>,
        space: &FormKey,
        feet: [f64; 3],
        answer: Option<&(fo4_play::route::Ask, Result<fo4_play::route::Way, String>)>,
        check: Option<&fo4_play::walker::WayCheck>,
    ) -> Option<fo4_play::walker::WayCheck> {
        let Some((_, Ok(w))) = answer else {
            *said = None;
            return None;
        };
        if let Some((at, _, _)) = check.and_then(|c| c.refused.clone()) {
            if fo4_play::route::hold_ahead(&w.points, feet, at)
                .is_some_and(|l| l <= HOLD_SAID_WITHIN)
            {
                *said = Some(fo4_play::route::HoldSaid {
                    space: space.clone(),
                    at,
                    side: check.and_then(|c| c.room),
                });
            }
            return None;
        }
        let h = said.as_ref()?;
        match h.left(space, &w.points, feet) {
            Some(left) if left <= HOLD_SAID_WITHIN => Some(fo4_play::walker::WayCheck {
                checked: left,
                whole: false,
                refused: Some((h.at, None, None)),
                wall: None,
                room: h.side.or(Some(fo4_play::walker::Room::Neither)),
                rewalk: None,
            }),
            _ => {
                *said = None;
                None
            }
        }
    }

    /// The side [`pass_side`] suggests as a [`fo4_play::walker::Room`], for
    /// the walk round the held place to try first.
    pub fn room_first(
        points: &[[f64; 3]],
        at: [f64; 3],
        wall: Option<[f64; 3]>,
    ) -> Option<fo4_play::walker::Room> {
        use fo4_play::walker::Room;
        match pass_side(points, at, wall)? {
            "on the left" => Some(Room::Left),
            _ => Some(Room::Right),
        }
    }

    /// The side to pass the solid that held the way's check at `at`
    /// (`on the left`, `on the right`): the solid stands against the
    /// normal `wall` of the contact that held it, so it is passed on the
    /// other side of the way's direction there; `None` without a contact
    /// or when the solid lies along the way.
    pub fn pass_side(
        points: &[[f64; 3]],
        at: [f64; 3],
        wall: Option<[f64; 3]>,
    ) -> Option<&'static str> {
        let n = wall?;
        let h = n[0].hypot(n[1]);
        if h < 0.05 || points.len() < 2 {
            return None;
        }
        let solid = [-n[0] / h, -n[1] / h];
        // The way's leg nearest the place it was held.
        let mut best = (f64::INFINITY, [0.0, 0.0]);
        for w in points.windows(2) {
            let (a, b) = (w[0], w[1]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let len2 = d[0] * d[0] + d[1] * d[1];
            if len2 <= 1e-9 {
                continue;
            }
            let u = (((at[0] - a[0]) * d[0] + (at[1] - a[1]) * d[1]) / len2).clamp(0.0, 1.0);
            let q = [a[0] + d[0] * u, a[1] + d[1] * u];
            let dist = (at[0] - q[0]).hypot(at[1] - q[1]);
            if dist < best.0 {
                best = (dist, d);
            }
        }
        let d = best.1;
        let len = d[0].hypot(d[1]);
        if !best.0.is_finite() || len <= 1e-9 {
            return None;
        }
        let cross = (d[0] * solid[1] - d[1] * solid[0]) / len;
        match cross {
            c if c > 0.2 => Some("on the right"),
            c if c < -0.2 => Some("on the left"),
            _ => None,
        }
    }

    /// How far the walker walks (game units on the ground) before the way
    /// is asked for again from where it stands (viewer policy), and how far
    /// the aimed point may move for an answer to still stand for it.
    pub const ROUTE_RENEW: f64 = 256.0;
    pub const ROUTE_SAME_GOAL: f64 = 32.0;
    /// How far (game units, in three dimensions) the feet must move for a
    /// way asked where the search found none to be asked again (viewer
    /// policy, the thirty-ninth round: the 37th A's walker rode the lift up
    /// from where no stored mesh lay and the line kept `no stored way` at
    /// the top, the ask's place on the ground unchanged).
    pub const ROUTE_RENEW_AFTER_NONE: f64 = 64.0;
    /// How long (seconds of the walker's clock) a hold lasts before the
    /// way is asked again from where the walker is held, when it was asked
    /// [`ROUTE_RENEW_HELD_MOVED`] units or more from there (viewer policy,
    /// the thirty-ninth round: a person held at a corner kept a line asked
    /// up to 256 units back, whose check said nothing of the hold).
    pub const ROUTE_RENEW_HELD: f64 = 1.5;
    pub const ROUTE_RENEW_HELD_MOVED: f64 = 16.0;

    /// A point a unit ahead of `feet` facing `heading` (degrees from +X
    /// toward +Y), for `fo4_play::route::turns_back`.
    pub fn facing_point(feet: [f64; 3], heading: f64) -> [f64; 3] {
        let (sn, cs) = heading.to_radians().sin_cos();
        [feet[0] + cs, feet[1] + sn, feet[2]]
    }

    /// Whether the way is asked for again: no ask yet, another space or
    /// goal, the feet [`ROUTE_RENEW`] from where it was asked in three
    /// dimensions (a lift moves the feet up, not along the ground), or
    /// [`ROUTE_RENEW_AFTER_NONE`] when the answer was that there is none,
    /// or [`ROUTE_RENEW_HELD_MOVED`] while the walker has been held
    /// [`ROUTE_RENEW_HELD`] seconds (`held_long`).
    pub fn route_renew(
        asked: Option<(&FormKey, [f64; 3], [f64; 3])>,
        none: bool,
        held_long: bool,
        space: &FormKey,
        to: [f64; 3],
        feet: [f64; 3],
    ) -> bool {
        let ground = |a: [f64; 3], b: [f64; 3]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let Some((s, from, goal)) = asked else {
            return true;
        };
        let moved = ground(from, feet).hypot(from[2] - feet[2]);
        s != space
            || ground(goal, to) > ROUTE_SAME_GOAL
            || moved > ROUTE_RENEW
            || (none && moved > ROUTE_RENEW_AFTER_NONE)
            || (held_long && moved >= ROUTE_RENEW_HELD_MOVED)
    }

    /// The asked-again cue's words with what it sends the walker into (viewer
    /// policy, the fortieth round: the 38th B read `Go back: 134 units
    /// behind you` in the house without knowing for what): the place is a
    /// volume the run waits for the walker to walk into, said as the waits'
    /// line says it, `the marked area`.
    pub fn cue_into(line: &str) -> String {
        match line.strip_prefix("Go back: ") {
            Some(rest) => format!("Go back into the marked area: {rest}"),
            None => line.to_string(),
        }
    }

    /// What the asked-again cue adds (viewer policy): what is left to do at
    /// the place it names. The 33rd session's person read `Go back` at an
    /// open-looking checkpoint and did not know a place passed before a
    /// stage there had run asks again when walked into.
    pub const CUE_AGAIN: &str = " - walk in there again";

    /// Run seconds with no change of the run's quest log before the
    /// viewport shows where to go (viewer policy).
    pub const CUE_AFTER: f64 = 30.0;

    /// The second the cues' wait is measured at (viewer policy): the
    /// input's clock (the end of the last slice handed to the run), not
    /// only the run's second. The run's second is that of its last event,
    /// and it stands still while nothing is due (the 22nd session's A,
    /// 2225.8 to 2290.6 s after the console: no event, so no stall was
    /// ever seen and no use cue came).
    pub fn cue_clock(run_now: f64, input_until: f64) -> f64 {
        run_now.max(input_until)
    }

    /// How far short of a later start's second the input handed to the run
    /// may end for the seek to count as over (viewer policy since the
    /// forty-second round): the walker's last slice before the second may
    /// end short of it by up to a slice (the 40th F: 3205.904 of 3206) and
    /// then waits there for the person's first key.
    pub const SEEK_SHORT: f64 = 0.5;

    /// Whether what only the window reads (the cast's timeline, the aim,
    /// the objective aid) still waits for a later start's second `until`
    /// (`None`: no later start): judged by the input's clock ([`cue_clock`]:
    /// the end of the last slice handed to the run), never by the run's own
    /// second alone, which stands at its last event while nothing is due
    /// (the 40th F and L sessions: the person stood or walked where nothing
    /// was due, the run's second stayed short of the start's, and the
    /// objective line, the E prompt and the cast never came back).
    pub fn seek_waits(until: Option<f64>, run_now: f64, input_until: f64) -> bool {
        until.is_some_and(|u| cue_clock(run_now, input_until) < u - SEEK_SHORT)
    }

    /// The farthest place the cue names (game units on the ground, to the
    /// volume's nearest point): a viewer policy. The seventeenth session's
    /// hill cue named a place 4,400 to 5,800 units back while going on was
    /// right; the house cue that helped was 186 units away.
    pub const CUE_REACH: f64 = 2048.0;

    /// The cue's volume key, after a tab the viewport does not show (the
    /// HUD cuts at it; the watch log keeps it).
    pub fn cue_tag(key: &str) -> String {
        format!("\t{key}")
    }

    /// The viewport's cue toward the nearest place the run asks about again
    /// (viewer policy, `fo4_vm::track::Place::asking_again`): its distance
    /// on the ground and where it lies from the walker's heading (degrees
    /// from +X towards +Y), from the walker's feet to the place's centre.
    pub fn cue_line(feet: [f64; 3], heading: Option<f64>, to: [f64; 3]) -> String {
        let (dx, dy) = (to[0] - feet[0], to[1] - feet[1]);
        let d = (dx * dx + dy * dy).sqrt();
        format!("Go back: {d:.0} units {}", cue_side(feet, heading, to))
    }

    /// How much nearer than the way's whole length (game units) the cue's
    /// aim must lie for the cue to name it apart (viewer policy): a door
    /// the way passes close by, the rest of the way beyond it.
    pub const CUE_AIM_APART: f64 = 96.0;

    /// How far along the walker's own trail the cue aims (game units of
    /// trail; viewer policy): near enough that the straight line to it
    /// stays on the way the walker came, past a door rather than through a
    /// wall beside it.
    pub const CUE_AIM_TRAIL: f64 = 96.0;

    /// The most trail points the cue looks back over (viewer policy: a
    /// bound on the work of one look; about half an hour of walking).
    pub const CUE_TRAIL_MAX: usize = 20_000;

    /// The farthest apart (game units) the walker's last point before it
    /// left the space and its first on coming back may be for the way back
    /// to pass over the stretch in another space (viewer policy: one door,
    /// left and entered again; the 21st session stepped out of the house
    /// and back and the cue pointed through a wall).
    pub const CUE_DOOR_JOIN: f64 = 128.0;

    /// What the cue adds when it has no way back and the straight line to
    /// the place is not walked (viewer policy).
    pub const CUE_NOT_STRAIGHT: &str = " (not straight: go round)";

    /// Two points of the walker's own trail this near each other on the
    /// ground (game units; two capsule radii of the walk's placeholder) are
    /// joined by the way back [`cue_trail`] gives, what the walker walked
    /// between them left out (viewer policy): nearer than a wall's two
    /// sides can be for a capsule of that radius.
    pub const CUE_CUT: f64 = 32.0;
    /// ... and this near in height (game units; viewer policy): not a
    /// floor above or below.
    pub const CUE_CUT_RISE: f64 = 24.0;

    /// The cue along the way the walker came (viewer policy): back along
    /// the walker's own track (`track`, in time order) in the space
    /// `space` from the feet to the latest point inside the place
    /// (`inside`), the length of that way and the point [`CUE_AIM_TRAIL`]
    /// along it to aim at. Loops are cut: from each point the way goes on
    /// to the earliest-walked point of the trail within [`CUE_CUT`] (and
    /// [`CUE_CUT_RISE`]) of it, so a detour the walker came back from is
    /// left out and the length falls as the walker follows the cue. `None`
    /// when the track in that space holds no point inside the place within
    /// [`CUE_TRAIL_MAX`] points (the caller keeps the straight line). The
    /// track is ground the walker walked, so the aim follows a door or a
    /// corridor where the place's nearest point lies behind a wall.
    #[cfg(test)]
    pub fn cue_trail(
        track: &[fo4_play::Point],
        space: &FormKey,
        feet: [f64; 3],
        inside: impl Fn([f64; 3]) -> bool,
    ) -> Option<([f64; 3], f64)> {
        let way = cue_way(track, space, feet, inside)?;
        Some(way_aim(&way, 0))
    }

    /// The aim [`CUE_AIM_TRAIL`] along `way` from its point `from` and the
    /// length from there to its end.
    fn way_aim(way: &[[f64; 3]], from: usize) -> ([f64; 3], f64) {
        let flat = |a: [f64; 3], b: [f64; 3]| (b[0] - a[0]).hypot(b[1] - a[1]);
        let (mut len, mut aim) = (0.0, None);
        for w in way[from..].windows(2) {
            len += flat(w[0], w[1]);
            if aim.is_none() && len >= CUE_AIM_TRAIL {
                aim = Some(w[1]);
            }
        }
        (aim.unwrap_or(way[way.len() - 1]), len)
    }

    /// The most sight lines one cue tries along the way (viewer policy: a
    /// bound on the work of one look).
    pub const CUE_SIGHT_TRIES: usize = 24;

    /// The wall time the go-back cue's sight walks may take in one slice of
    /// the run's thread (viewer policy, since W2c): past it a walk not
    /// ended waits for the next slice. On the prewar street by the platform
    /// ramp one cue asked 25 walks ([`fo4_play::walker::Walker::walks_to`])
    /// of up to 1.9 s each on the Mac, 27 s in all (111 s on the two-core
    /// machine), and the play clock stood meanwhile.
    pub const CUE_WALK_SECONDS: f64 = 0.02;
    /// The ticks a sight walk is walked between looks at the clock; at
    /// least these are walked in a slice, so every walk ends.
    pub const CUE_WALK_TICKS: u64 = 4;
    /// The farthest point (game units on the ground from the feet) the cue
    /// walks to for a sight line (viewer policy, since W2c): no farther
    /// than the farthest place it names ([`CUE_REACH`]); a point beyond is
    /// not in sight. The street's walks of 3,000 to 4,800 units took 0.7
    /// to 1.9 s each and none got there.
    pub const CUE_SIGHT_REACH: f64 = CUE_REACH;
    /// Feet within this (game units) of where a look began keep its
    /// answers (viewer policy, since W2c: as the drop words keep theirs,
    /// `fo4_play::words::EDGE_AGAIN`); farther, the look begins again.
    pub const CUE_LOOK_AGAIN: f64 = 32.0;
    /// A point asked within this (game units) of one a look answered takes
    /// its answer (the place's nearest point moves with the feet).
    pub const CUE_ASK_NEAR: f64 = 8.0;

    /// The go-back cue's sight walks of one look (viewer policy, since
    /// W2c): for one place, from one start of the feet, in one walking
    /// world (the walker's token, `Walker::walks_token`), the points
    /// answered, the walk begun and not ended, and whether this slice's
    /// pass left a point unanswered.
    #[derive(Default)]
    pub struct CueLook {
        key: String,
        feet: [f64; 3],
        token: u64,
        answers: Vec<([f64; 3], bool)>,
        open: Option<([f64; 3], fo4_walk::controller::WalkSteps)>,
        /// A point went unanswered in this pass: the look is not done.
        pub pending: bool,
    }

    impl CueLook {
        /// A slice's pass for the place `key` from `feet` in the walking
        /// world `token`: the look begins again when the place or the
        /// world changed or the feet moved more than [`CUE_LOOK_AGAIN`].
        pub fn pass(&mut self, key: &str, feet: [f64; 3], token: u64) {
            let moved = (feet[0] - self.feet[0]).hypot(feet[1] - self.feet[1]) > CUE_LOOK_AGAIN
                || (feet[2] - self.feet[2]).abs() > CUE_LOOK_AGAIN;
            if key != self.key || token != self.token || moved {
                *self = CueLook {
                    key: key.to_string(),
                    feet,
                    token,
                    ..CueLook::default()
                };
            }
            self.pending = false;
        }

        /// Whether the walker's body walks straight from `feet` to `p`
        /// ([`fo4_play::walker::Walker::walks_to`]) as far as this pass
        /// may ask: a point beyond [`CUE_SIGHT_REACH`] is not walked
        /// (`Some(false)`); one answered (within [`CUE_ASK_NEAR`]) takes
        /// its answer; else, unless a point already went unanswered in this
        /// pass, its walk is walked on [`CUE_WALK_TICKS`] ticks at a time
        /// until it ends or [`CUE_WALK_SECONDS`] since `began` have passed.
        /// `None` while the walk goes on ([`CueLook::pending`] set) or
        /// before the walker stands.
        pub fn ask(
            &mut self,
            walker: &fo4_play::walker::Walker,
            feet: [f64; 3],
            p: [f64; 3],
            began: std::time::Instant,
        ) -> Option<bool> {
            if (p[0] - feet[0]).hypot(p[1] - feet[1]) > CUE_SIGHT_REACH {
                return Some(false);
            }
            let near = |a: &[f64; 3]| {
                (a[0] - p[0]).hypot(a[1] - p[1]) <= CUE_ASK_NEAR
                    && (a[2] - p[2]).abs() <= CUE_ASK_NEAR
            };
            if let Some((_, x)) = self.answers.iter().find(|(a, _)| near(a)) {
                return Some(*x);
            }
            if self.pending {
                return None;
            }
            let mut steps = match self.open.take() {
                Some((a, w)) if near(&a) => w,
                _ => walker.walks_to_begin(p)?,
            };
            loop {
                if let Some(x) = walker.walks_to_on(&mut steps, CUE_WALK_TICKS) {
                    self.answers.push((p, x));
                    return Some(x);
                }
                if began.elapsed().as_secs_f64() >= CUE_WALK_SECONDS {
                    self.open = Some((p, steps));
                    self.pending = true;
                    return None;
                }
            }
        }
    }

    /// The cue when the walker can see ahead (viewer policy): `to` is the
    /// place's nearest point, `way` the way back [`cue_way`] gives (from
    /// the feet to the place), `seen` whether the straight line from the
    /// feet to a point is open (the caller asks whether the walker's body
    /// walks it, `fo4_play::Walker::walks_to`). The place's point in sight: straight at it, its distance
    /// on the ground. Else the way's point nearest the place's end in sight
    /// (of at most [`CUE_SIGHT_TRIES`] spread along it): aimed at directly,
    /// the length the straight line to it and the way on from it. Else the
    /// way as [`cue_trail`] gives it, its aim brought back to the end of
    /// the way's first straight stretch ([`cue_straight_stretch`]) when
    /// the way turns before it. So the way back does
    /// not grow while the walker walks an open line toward the place.
    pub fn cue_sighted(
        feet: [f64; 3],
        to: [f64; 3],
        way: &[[f64; 3]],
        mut seen: impl FnMut([f64; 3]) -> bool,
    ) -> ([f64; 3], f64, bool) {
        let flat = |a: [f64; 3], b: [f64; 3]| (b[0] - a[0]).hypot(b[1] - a[1]);
        if seen(to) {
            return (to, flat(feet, to), true);
        }
        let last = way.len().saturating_sub(1);
        if last >= 1 {
            let step = last.div_ceil(CUE_SIGHT_TRIES).max(1);
            let mut k = last;
            loop {
                if seen(way[k]) {
                    let (_, rest) = way_aim(way, k);
                    return (way[k], flat(feet, way[k]) + rest, true);
                }
                if k <= step {
                    break;
                }
                k -= step;
            }
        }
        let (aim, len) = way_aim(way, 0);
        // Not past a turn of the way: the straight line to the aim stays
        // over the way the walker walked (the 22nd session's cue aimed
        // past the trail's turn at a door and the line ran into the wall
        // beside it).
        let k = way.iter().position(|p| *p == aim).unwrap_or(last);
        let kept = cue_straight_stretch(way, k);
        if kept < k {
            let (_, rest) = way_aim(way, kept);
            return (way[kept], flat(feet, way[kept]) + rest, false);
        }
        (aim, len, false)
    }

    /// Half the width (game units; viewer policy: the walk's placeholder
    /// capsule radius) of the stretch around the straight line from the
    /// feet within which the way's points must stay ([`cue_straight_stretch`]).
    pub const CUE_CORRIDOR: f64 = 16.0;

    /// The farthest of the way's points `1..=to` (index into `way`, whose
    /// first point is the feet) such that every way point before it lies
    /// within [`CUE_CORRIDOR`] on the ground of the straight line from the
    /// feet to it: the line stays over ground the walker walked. At least
    /// the first point.
    pub fn cue_straight_stretch(way: &[[f64; 3]], to: usize) -> usize {
        let to = to.min(way.len().saturating_sub(1));
        let feet = way[0];
        let mut best = to.min(1);
        for k in 2..=to {
            let (dx, dy) = (way[k][0] - feet[0], way[k][1] - feet[1]);
            let len = dx.hypot(dy);
            if len < 1e-9 {
                continue;
            }
            let off = |p: &[f64; 3]| ((p[0] - feet[0]) * dy - (p[1] - feet[1]) * dx).abs() / len;
            if way[1..k].iter().all(|p| off(p) <= CUE_CORRIDOR) {
                best = k;
            } else {
                break;
            }
        }
        best
    }

    /// The way back of [`cue_trail`]: the feet, then the trail's points it
    /// keeps, to the first point inside the place.
    pub fn cue_way(
        track: &[fo4_play::Point],
        space: &FormKey,
        feet: [f64; 3],
        inside: impl Fn([f64; 3]) -> bool,
    ) -> Option<Vec<[f64; 3]>> {
        // The trail back: the feet, then the track newest first, to the
        // first point inside the place.
        let mut pts = vec![feet];
        let mut found = false;
        // A stretch in another space is passed over when the walker left
        // and came back at one door (the trail's two ends within
        // [`CUE_DOOR_JOIN`]); else there is no way back in this space.
        let mut away = false;
        for p in track.iter().rev().take(CUE_TRAIL_MAX) {
            if fo4_scene::timeline::norm(&p.space) != *space {
                away = true;
                continue;
            }
            if away {
                let last = pts[pts.len() - 1];
                if (p.pos[0] - last[0]).hypot(p.pos[1] - last[1]) > CUE_DOOR_JOIN
                    || (p.pos[2] - last[2]).abs() > CUE_DOOR_JOIN
                {
                    return None;
                }
                away = false;
            }
            pts.push(p.pos);
            if inside(p.pos) {
                found = true;
                break;
            }
        }
        if !found {
            return None;
        }
        let cell = |p: [f64; 3]| {
            (
                (p[0] / CUE_CUT).floor() as i64,
                (p[1] / CUE_CUT).floor() as i64,
            )
        };
        let mut grid: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
        for (k, p) in pts.iter().enumerate() {
            grid.entry(cell(*p)).or_default().push(k);
        }
        let flat = |a: [f64; 3], b: [f64; 3]| (b[0] - a[0]).hypot(b[1] - a[1]);
        let near =
            |a: [f64; 3], b: [f64; 3]| flat(a, b) <= CUE_CUT && (b[2] - a[2]).abs() <= CUE_CUT_RISE;
        let last = pts.len() - 1;
        let mut i = 0;
        let mut way = vec![pts[0]];
        while i < last {
            let (cx, cy) = cell(pts[i]);
            let mut j = i + 1;
            for gx in cx - 1..=cx + 1 {
                for gy in cy - 1..=cy + 1 {
                    let Some(ks) = grid.get(&(gx, gy)) else {
                        continue;
                    };
                    // The latest index in this cell near enough.
                    let best = ks
                        .iter()
                        .rev()
                        .take_while(|k| **k > j)
                        .find(|k| near(pts[i], pts[**k]))
                        .copied();
                    if let Some(k) = best {
                        j = k;
                    }
                }
            }
            i = j;
            way.push(pts[i]);
        }
        Some(way)
    }

    /// [`cue_line`] with the distance along the trail [`cue_trail`] gave
    /// and its side from the aim.
    pub fn cue_line_trail(
        feet: [f64; 3],
        heading: Option<f64>,
        aim: [f64; 3],
        length: f64,
    ) -> String {
        let side = cue_side(feet, heading, aim);
        let near = (aim[0] - feet[0]).hypot(aim[1] - feet[1]);
        if near >= 1.0 && length - near >= CUE_AIM_APART {
            // The way's next point is near and the way goes on past it
            // (a doorway): its own distance and side, the rest after.
            format!("Go back: {length:.0} units; first {near:.0} {side}",)
        } else {
            format!("Go back: {length:.0} units {side}")
        }
    }

    /// The person's activation targets by reference: the space each stands
    /// in, its bounds' centre and its display name ([`use_target`]).
    pub type PersonsAt = BTreeMap<FormKey, (FormKey, [f64; 3], Option<String>)>;

    /// The person's activation target the use cue names (viewer policy):
    /// of `at` (each target's space, bounds' centre and name), those in
    /// `space` within [`CUE_REACH`] of the feet on the ground that E has not
    /// met yet (`met`), the nearest.
    pub fn use_target(
        feet: [f64; 3],
        space: &FormKey,
        at: &PersonsAt,
        met: &[FormKey],
    ) -> Option<(FormKey, [f64; 3], Option<String>)> {
        let d = |p: &[f64; 3]| (p[0] - feet[0]).hypot(p[1] - feet[1]);
        at.iter()
            .filter(|(k, (sp, c, _))| sp == space && !met.contains(k) && d(c) <= CUE_REACH)
            .min_by(|a, b| d(&a.1 .1).total_cmp(&d(&b.1 .1)))
            .map(|(k, (_, c, n))| (k.clone(), *c, n.clone()))
    }

    /// Whether new quest log entries are progress for the cues (viewer
    /// policy: the cues wait for [`CUE_AFTER`] run seconds without
    /// progress): a stage set the first time, a quest started or stopped,
    /// an objective whose value changed (`objectives` keeps each one's last value). Not
    /// a stage set again and refused, nor an objective set to the value it
    /// had (the 22nd session's run logged such entries again and again
    /// from the vault on, and no use cue came). Also the kinds of entries
    /// that did not count.
    pub fn quest_progress(
        new: &[(usize, fo4_vm::quest::Change)],
        objectives: &mut BTreeMap<(usize, u8, i32), Option<bool>>,
    ) -> (bool, Vec<&'static str>) {
        use fo4_vm::quest::Change;
        let mut counts = false;
        let mut skipped = Vec::new();
        for (o, c) in new {
            match c {
                Change::StageRepeatRefused(_) => skipped.push("a stage set again and refused"),
                Change::Objective(kind, n, v) => {
                    if objectives.insert((*o, *kind, *n), *v) == Some(*v) {
                        skipped.push("an objective set to the value it had");
                    } else {
                        counts = true;
                    }
                }
                // A stage set again (one the quest allows to repeat): not
                // new; kept under the objective map's key kind 255.
                Change::StageSet(n) => {
                    if objectives.insert((*o, 255, *n), Some(true)).is_some() {
                        skipped.push("a stage set again");
                    } else {
                        counts = true;
                    }
                }
                Change::Opened(_) => skipped.push("a quest opened"),
                _ => counts = true,
            }
        }
        (counts, skipped)
    }

    /// The person's activation targets the use cue no longer names (viewer
    /// policy): those E met (`e_met`), those a script activated
    /// (`scripted`: picking up the device's holder activates the device),
    /// and those the run made absent (`absent`: taken or disabled). Once
    /// used, a target stays retired.
    pub fn used_targets(
        e_met: impl Iterator<Item = FormKey>,
        scripted: &BTreeSet<FormKey>,
        absent: impl Fn(&FormKey) -> bool,
        at: &PersonsAt,
    ) -> Vec<FormKey> {
        let mut out: Vec<FormKey> = e_met.collect();
        for k in at.keys() {
            if scripted.contains(&fo4_scene::timeline::norm(k)) || absent(k) {
                out.push(k.clone());
            }
        }
        out
    }

    /// Height (game units) above or below the eye past which the use cue
    /// says so (viewer policy).
    pub const CUE_USE_RISE: f64 = 40.0;

    /// The use cue's words (viewer policy): what to use (its display name,
    /// `(not drawn)` when the window's loads left it out), its distance on
    /// the ground and side from the heading as [`cue_line`] gives them, and
    /// how far below or above the eye (`feet` plus `eye`) it lies.
    pub fn cue_use_line(
        feet: [f64; 3],
        eye: f64,
        heading: Option<f64>,
        centre: [f64; 3],
        name: Option<&str>,
        not_drawn: bool,
    ) -> String {
        let line = cue_line(feet, heading, centre);
        let rest = line.strip_prefix("Go back: ").unwrap_or(&line);
        let rise = centre[2] - (feet[2] + eye);
        let height = if rise < -CUE_USE_RISE {
            format!(", {:.0} below the eye", -rise)
        } else if rise > CUE_USE_RISE {
            format!(", {rise:.0} above the eye")
        } else {
            String::new()
        };
        format!(
            "Use {}{}: {rest}{height}",
            name.unwrap_or("it"),
            if not_drawn { " (not drawn)" } else { "" }
        )
    }

    /// An activation whose confirmation waits for what its press does to
    /// show: the target (`None` when the ray met nothing of a placed
    /// reference), the run's second when it was read, the run's counts and
    /// the held doors' states before the slice it was logged in, and the
    /// subtitle texts the viewport showed then.
    struct PendingConfirm {
        target: Option<FormKey>,
        at: f64,
        before: (usize, usize, usize),
        doors: BTreeMap<FormKey, bool>,
        texts: Vec<String>,
        /// The walker left the door the press met as it stands
        /// ([`confirm_used`]).
        kept: bool,
    }

    /// Run seconds a confirmation waits at most for a door's pose to turn
    /// or a line's text to show (viewer policy): the held doors' reading
    /// takes the person's toggle at the next walking-world update, about a
    /// tenth of a second after the press.
    pub const CONFIRM_WAIT: f64 = 0.5;

    /// A reference met by the activation: its label, whether E uses it,
    /// its base's record type and display name (the prompt's words).
    type Label = (
        String,
        bool,
        Option<[u8; 4]>,
        Option<String>,
        Option<String>,
    );

    /// The activations read, the run's counts at the last look (before the
    /// slice the run took since) and the confirmations shown.
    type Confirming = (usize, (usize, usize, usize), u64);

    /// The words of a press on a door the person's E left as it stands
    /// (`play_door_toggle_blocked_unchanged_v1`): the door is held, so the
    /// confirmation does not say it opened (viewer policy).
    pub const CONFIRM_HELD: &str = "held: left as it stands";

    /// The confirmation of an activation the walker logged in the slice the
    /// run took between two looks at its counts (viewer policy): opened (a
    /// reference the caller's opens name), used (the run's quest or scene
    /// log grew over that slice: a stage or a scene changed), used with no
    /// stage or scene changed (only the scripts' calls grew: the press
    /// reached the target's scripts, which changed no stage or scene) or
    /// nothing happened.
    ///
    /// With `kept` the press met a door the walker left as it stands
    /// ([`fo4_play::walker::Walker::door_kept`]), which says so
    /// ([`CONFIRM_HELD`]) in place of opened, whether or not the caller's
    /// opens name it.
    pub fn confirm_used(
        opened: bool,
        kept: bool,
        before: (usize, usize, usize),
        after: (usize, usize, usize),
    ) -> &'static str {
        if kept {
            CONFIRM_HELD
        } else if opened {
            "opened"
        } else if (after.1, after.2) != (before.1, before.2) {
            "used"
        } else if after != before {
            "used, no stage or scene changed"
        } else {
            "nothing happened"
        }
    }

    /// Whether an activation's confirmation is ready to show (viewer
    /// policy): at once when a held door's pose turned; else, until
    /// [`CONFIRM_WAIT`] passed, it waits while a held door the press met
    /// has not turned yet and nothing else happened, and while a press
    /// that changed a stage or scene has no new subtitle yet and its
    /// target's scripts named nothing they activated (`activated`: the
    /// confirmation can name what the press did at once, so the previous
    /// one does not stay up).
    pub fn confirm_ready(
        door: Option<&str>,
        used: &str,
        door_known: bool,
        new_text: bool,
        activated: bool,
        waited: f64,
    ) -> bool {
        if door.is_some() || waited >= CONFIRM_WAIT {
            return true;
        }
        match used {
            "nothing happened" => !door_known,
            "used" => new_text || activated,
            _ => true,
        }
    }

    /// The confirmation's words (viewer policy): the door's turn, else
    /// what the run did ([`confirm_used`]), with the reference the
    /// target's scripts activated, and, when the press was no door's turn,
    /// the first subtitle that appeared since the press, in the run's own
    /// words: a refusal says why as its line does.
    pub fn confirm_text(
        door: Option<&str>,
        used: &str,
        activated: Option<&str>,
        new_text: Option<&str>,
    ) -> String {
        let mut l = door.unwrap_or(used).to_string();
        if let Some(t) = activated {
            let _ = write!(l, " ({t} activated)");
        }
        if let (None, Some(t)) = (door, new_text) {
            let _ = write!(l, ": \"{t}\"");
        }
        l
    }

    /// The confirmation of a held door the person's E turned
    /// (`--play-door-toggle`): its drawn pose after the slice, open when
    /// its box left (`play_door_drawn_as_held_v1`).
    pub fn confirm_door(was_open: Option<bool>, open: Option<bool>) -> Option<&'static str> {
        match (was_open, open) {
            (Some(a), Some(b)) if a != b => Some(if b { "opened" } else { "closed" }),
            _ => None,
        }
    }

    /// The prompt with the display name of the furniture a scripted
    /// reference links to (viewer policy: `use NAME: LINKED`), the name
    /// read as `linked_furniture_name` reads it.
    pub fn prompt_linked(prompt: String, linked: Option<&str>) -> String {
        match linked.map(str::trim).filter(|n| !n.is_empty()) {
            Some(n) => format!("{prompt}: {n}"),
            None => prompt,
        }
    }

    /// The display name of the placed furniture a reference with scripts
    /// (a VMAD) links to without a keyword (its XLKR, read as
    /// `vm_host_linked_ref_xlkr_v1` reads it), when there is exactly one
    /// such link and the furniture's base has a name: the thing a scripted
    /// activator hands the activation on to, as the exit's device
    /// activator's script does (the run's own effect log). Viewer policy.
    fn linked_furniture_name(
        store: &fo4_plugin::typed::Store,
        texts: &mut fo4_play::state::Texts<'_>,
        k: &FormKey,
        b: &fo4_core::Budget,
    ) -> Option<String> {
        let (r, plugin) = store.raw_with_plugin(k, b).ok().flatten()?;
        if !r.subrecords.iter().any(|s| s.signature == *b"VMAD") {
            return None;
        }
        let links = fo4_vm::data::linked_refs(store, &r, plugin)?;
        let mut plain = links.into_iter().filter(|(kw, _)| kw.is_none());
        let (Some((_, Some(to))), None) = (plain.next(), plain.next()) else {
            return None;
        };
        let base = fo4_vm::bind::base_of(store, &to, b).ok().flatten()?;
        if store.signature(&base) != Some(*b"FURN") {
            return None;
        }
        texts.display_name(store, &base)
    }

    /// What the run had when its timeline was last read: effects, quest
    /// and scene log entries, native moves; the snapshots taken and their
    /// seconds (wall time).
    #[derive(Default)]
    struct TimelineRead {
        seen: Option<(usize, usize, usize, usize, usize)>,
        /// The run's second of the last read.
        at: Option<f64>,
        taken: u64,
        seconds: f64,
    }

    /// Run seconds between two reads of the run's timeline for the cast at
    /// least (a viewer policy: each read costs about a quarter of a second
    /// on the run's thread in the opening); a change is read at the first
    /// slice after.
    pub const CAST_TIMELINE_EVERY: f64 = 5.0;

    impl Paced {
        /// Where the walker was settled at the start, before the first
        /// slice waits for the window's clock (which starts once the
        /// walker stands somewhere).
        fn publish_start(&self) {
            let log = self.log.borrow();
            let Ok(mut s) = self.seen.lock() else {
                return;
            };
            if s.feet.is_none() {
                if let Some((p, feet, _)) = &log.start {
                    s.feet = Some(*feet);
                    s.space = Some(p.space.clone());
                }
            }
        }

        fn publish(&mut self, n: &Next) {
            let platforms = self.walker.platforms();
            let held = self.walker.held();
            let doors = self.walker.held_door_states();
            let boxes = self.walker.marker_box_states();
            let log = self.log.borrow();
            let Ok(mut s) = self.seen.lock() else {
                return;
            };
            s.platforms = platforms;
            s.held = held;
            s.doors = doors;
            s.boxes = boxes;
            // The ground under the actors the window asks about
            // (`--draw-cast-settles`), asked again at each publish: the
            // walker's world grows and changes as it walks (an answer of
            // nothing given before the squares under an actor loaded
            // would otherwise stand).
            let asked: Vec<(FormKey, [f64; 3])> = s
                .ground_asked
                .iter()
                .map(|(k, p)| (k.clone(), *p))
                .collect();
            for (k, p) in asked {
                let hit = self
                    .walker
                    .ground_below([p[0], p[1], p[2] + crate::scene::SETTLE_UP]);
                s.ground.insert(k, (p, hit));
            }
            let keep: Vec<FormKey> = s.ground_asked.keys().cloned().collect();
            s.ground.retain(|k, _| keep.contains(k));
            // The heading: the slice's horizontal move, else a look command
            // given at or after its last point (`face`, `turn`: commands
            // due at a slice's end come after its move), else as it was.
            let look = (log.looks.len() > self.read.2)
                .then(|| log.looks.last())
                .flatten()
                .copied();
            if let Some((_, _, pitch)) = look {
                s.pitch = pitch;
            }
            let mut moved = None;
            match n {
                Next::Slice(slice) => {
                    if let Some(p) = slice.points.last() {
                        let looked_after = look.is_some_and(|l| l.0 >= p.t);
                        if let (Some(f), true, false) =
                            (s.feet, s.space.as_ref() == Some(&p.space), looked_after)
                        {
                            moved = Some([p.pos[0] - f[0], p.pos[1] - f[1]]);
                        }
                        s.feet = Some(p.pos);
                        s.space = Some(p.space.clone());
                    }
                    s.t = slice.until;
                }
                Next::Finish | Next::Stop => s.finished = true,
            }
            s.note_held();
            s.heading = if self.keys.is_some() {
                look.map(|l| l.1).or(s.heading)
            } else {
                heading(s.heading, moved, look.map(|l| l.1))
            };
            // `--debug-walk-lines`: the walking world's shapes near the
            // feet, read again when the feet moved or the world changed.
            if let (true, Some(f)) = (s.walk_lines_wanted, s.feet) {
                let live = self.walker.live();
                let space = live.space();
                let state = (
                    space.hidden_count(),
                    space.entries(),
                    live.stats.applies,
                    live.stats.held,
                    live.stats.released,
                );
                let stale = s.walk_lines.as_ref().is_none_or(|w| {
                    w.state != state
                        || (w.at[0] - f[0]).hypot(w.at[1] - f[1]) > WALK_LINES_MOVE
                        || (w.at[2] - f[2]).abs() > WALK_LINES_MOVE
                });
                if stale {
                    let generation = s.walk_lines.as_ref().map_or(1, |w| w.generation + 1);
                    let segments = fo4_play::lines::near(
                        space,
                        &fo4_play::live::BASE,
                        f,
                        WALK_LINES_RADIUS,
                        WALK_LINES_MAX,
                    );
                    s.walk_lines = Some(Arc::new(WalkLines {
                        generation,
                        at: f,
                        state,
                        segments,
                    }));
                }
            }
            let grid = log
                .grid
                .last()
                .filter(|_| log.grid.len() > self.read.0)
                .map(|g| (g.0, g.1.clone()));
            let door = log
                .doors
                .last()
                .filter(|_| log.doors.len() > self.read.1)
                .map(|d| (d.t, d.cell.clone()));
            let newest = match (grid, door) {
                (Some(g), Some(d)) => Some(if d.0 >= g.0 { d.1 } else { g.1 }),
                (g, d) => g.or(d).map(|x| x.1),
            };
            if let Some(c) = newest {
                s.cell = Some(c);
            }
            self.read = (log.grid.len(), log.doors.len(), log.looks.len());
        }
    }

    /// The second of the next frame after `after`: the next multiple of
    /// `every`, or sooner the next `FROM + k EVERY` (not past `TO`) of a
    /// stretch `[FROM, TO, EVERY]` of `between`.
    pub fn next_shot(after: f64, every: f64, between: &[[f64; 3]]) -> f64 {
        let mut next = ((after / every).floor() + 1.0) * every;
        for [from, to, step] in between {
            let t = if after < *from {
                *from
            } else {
                from + (((after - from) / step).floor() + 1.0) * step
            };
            if t <= *to && t > after {
                next = next.min(t);
            }
        }
        next
    }

    /// The walker's eye and a point 100 units along its heading and pitch
    /// (the camera's pose), when it stands somewhere.
    pub fn eye_look(s: &Seen) -> Option<([f64; 3], [f64; 3])> {
        let feet = s.feet?;
        let eye = [
            feet[0],
            feet[1],
            feet[2] + fo4_walk::Params::PROVISIONAL.eye_height,
        ];
        let (h, p) = (s.heading?.to_radians(), s.pitch.to_radians());
        let d = [h.cos() * p.cos(), h.sin() * p.cos(), p.sin()];
        Some((eye, std::array::from_fn(|i| eye[i] + 100.0 * d[i])))
    }

    /// A horizontal move shorter than this (units) leaves the heading.
    const HEADING_MOVE: f64 = 0.5;

    /// The camera's heading (degrees from +X towards +Y) after a slice:
    /// along the slice's horizontal move when it moved, else the heading a
    /// look command of the slice set, else the one before.
    fn heading(before: Option<f64>, moved: Option<[f64; 2]>, look: Option<f64>) -> Option<f64> {
        match moved {
            Some(d) if d[0].hypot(d[1]) > HEADING_MOVE => Some(d[1].atan2(d[0]).to_degrees()),
            _ => look.or(before),
        }
    }

    impl Paced {
        /// `--timeline-cast`: the run's timeline as it stands, to the
        /// window, when the run did something since the last read. Reading
        /// it changes nothing in the run (`View::timeline`).
        fn publish_timeline(&mut self, run: &View<'_, '_>) {
            let Some(r) = self.timeline.as_mut() else {
                return;
            };
            let w = &run.vm.world;
            let now = (
                run.vm.effects.len(),
                w.quests.log.len(),
                w.scenes.log.len(),
                w.place.native_at.len(),
                w.place.moved_at.len(),
            );
            if r.seen == Some(now) || r.at.is_some_and(|a| run.now() < a + CAST_TIMELINE_EVERY) {
                return;
            }
            r.seen = Some(now);
            r.at = Some(run.now());
            let started = std::time::Instant::now();
            let t = run.timeline();
            r.taken += 1;
            r.seconds += started.elapsed().as_secs_f64();
            if let (Some(t), Ok(mut s)) = (t, self.seen.lock()) {
                s.timeline = Some(Arc::new(t));
                s.timeline_gen += 1;
                s.timeline_cost = (r.taken, r.seconds);
            }
        }
    }

    impl Paced {
        /// `--play-keys`: what the activation key would meet now, labelled
        /// by its base record (type and editor ID) and its key.
        fn publish_aim(&mut self, run: &View<'_, '_>) {
            let labels = &mut self.labels;
            // The held doors' poses as the window draws them: a door
            // whose box left is drawn open (`play_door_drawn_as_held_v1`).
            let doors = self.walker.held_door_states();
            let aim = self.walker.aim().map(|h| match h.reference {
                Some(k) => {
                    let (label, usable, kind, name, linked) =
                        labels.entry(k.clone()).or_insert_with(|| {
                            let b = fo4_core::Budget::new(run.store.limits.max_memory);
                            let base = fo4_vm::bind::base_of(run.store, &k, &b).ok().flatten();
                            let kind = base.as_ref().and_then(|base| run.store.signature(base));
                            // A static's base (the kinds the activatable
                            // object bounds leave out) is not something E uses.
                            let usable =
                                kind.is_some_and(|s| !fo4_play::rules::STATIC_KINDS.contains(&s));
                            let (m, vfs) = run.sources();
                            let mut texts = fo4_play::state::Texts::new(vfs, &m.language, &b);
                            let name = base
                                .as_ref()
                                .and_then(|base| texts.display_name(run.store, base));
                            let linked = linked_furniture_name(run.store, &mut texts, &k, &b);
                            let what = base
                                .and_then(|base| fo4_vm::bind::label(run.store, &base, &b).ok())
                                .unwrap_or_else(|| "a reference".into());
                            (
                                format!("{what} ({})", fo4_vm::bind::record_key(&k)),
                                usable,
                                kind,
                                name,
                                linked,
                            )
                        });
                    let n = fo4_scene::timeline::norm(&k);
                    let open = doors.get(&n) == Some(&false);
                    let prompt = if self.walker.door_kept(&k) {
                        // `play_door_toggle_blocked_unchanged_v1`: E leaves
                        // it as it stands, so the prompt offers no action.
                        prompt_blocked(*kind, name.as_deref())
                    } else {
                        prompt_posed(*kind, name.as_deref(), open)
                    };
                    let prompt = prompt_linked(prompt, linked.as_deref());
                    // A door the held doors' reading has not held is drawn
                    // nowhere (the window shows a door only by that
                    // reading; refused at render readiness otherwise).
                    let unheld_door = *kind == Some(*b"DOOR") && !doors.contains_key(&n);
                    (
                        format!("{label} at {:.0} units", h.distance),
                        *usable,
                        prompt_offered(
                            prompt_cued(prompt, unheld_door || crate::load::not_drawn(&k)),
                            self.walker.live().drawn_still().contains_key(&n),
                        ),
                    )
                }
                None => (
                    format!("collision of no reference at {:.0} units", h.distance),
                    false,
                    None,
                ),
            });
            if let Ok(mut s) = self.seen.lock() {
                s.aim_usable = aim.as_ref().is_some_and(|a| a.1);
                s.prompt = aim.as_ref().and_then(|a| a.2.clone());
                s.aim = aim.map(|a| a.0);
            }
        }
    }

    /// The viewport's prompt for a reference whose base is of `kind` and
    /// named `name` (its display name, when it has one): a short action
    /// by the record's type and the plain name (viewer policy: a door or a
    /// container is opened, anything else used; a door with no name is
    /// named by its type). A door the window draws in its open pose
    /// (`open`: a held door whose box left, `play_door_drawn_as_held_v1`)
    /// is closed: the words follow the drawn pose; what E does to an open
    /// door is the walker's activation as for any door, unchanged. `open`
    /// changes nothing for any other type.
    pub fn prompt_posed(kind: Option<[u8; 4]>, name: Option<&str>, open: bool) -> String {
        let opens = matches!(kind.as_ref(), Some(b"DOOR") | Some(b"CONT"));
        let verb = match (opens, open && kind == Some(*b"DOOR")) {
            (_, true) => "close",
            (true, false) => "open",
            (false, false) => "use",
        };
        match (name.map(str::trim).filter(|n| !n.is_empty()), kind) {
            (Some(n), _) => format!("{verb} {n}"),
            (None, Some(k)) if opens => format!("{verb} {}", String::from_utf8_lossy(&k)),
            (None, _) => verb.to_string(),
        }
    }

    /// The viewport's prompt for a door the person's activation leaves as
    /// it stands (`play_door_toggle_blocked_unchanged_v1`): its plain name
    /// alone, no action (viewer policy; a door with no name is named by its
    /// type, as [`prompt_posed`] names it).
    pub fn prompt_blocked(kind: Option<[u8; 4]>, name: Option<&str>) -> String {
        match (name.map(str::trim).filter(|n| !n.is_empty()), kind) {
            (Some(n), _) => n.to_string(),
            (None, Some(k)) => String::from_utf8_lossy(&k).into_owned(),
            (None, None) => "door".to_string(),
        }
    }

    /// The prompt offered for the reference the crosshair meets: none for
    /// a door the window draws as stored whatever its state (`still`: its
    /// sequence named Open moves only skinned shapes, which the window's
    /// door drawing does not pose; `fo4_play::live::Live::drawn_still`).
    /// Viewer policy since the fifty-third round: the 50th L's person
    /// read `close` and `open` at a garden gate that never moved on the
    /// screen. What E does is unchanged.
    pub fn prompt_offered(prompt: String, still: bool) -> Option<String> {
        (!still).then_some(prompt)
    }

    /// The prompt with the cue for a target the window does not draw
    /// (viewer policy: the person aims at nothing visible, so the prompt
    /// says so; what E does is unchanged).
    pub fn prompt_cued(prompt: String, not_drawn: bool) -> String {
        if not_drawn {
            format!("{prompt} (not drawn)")
        } else {
            prompt
        }
    }

    /// The display name of the first other placed reference the run's
    /// scripts activated (`ObjectReference.Activate`) among the effects
    /// `from..to`, `target` itself left out: what an activation handed on
    /// (viewer policy, read from the run's effect log).
    fn activated_by_scripts(
        run: &View<'_, '_>,
        target: &FormKey,
        from: usize,
        to: usize,
    ) -> Option<String> {
        let w = &run.vm.world;
        let t = fo4_vm::bind::record_key(target);
        let b = fo4_core::Budget::new(run.store.limits.max_memory);
        let (m, vfs) = run.sources();
        for e in run.vm.effects.get(from..to)? {
            if e.native != "objectreference.activate" {
                continue;
            }
            let Some(k) = e
                .receiver_object
                .and_then(|o| w.objects.get(o))
                .and_then(|o| o.key.as_deref())
                .and_then(fo4_vm::data::key_record)
            else {
                continue;
            };
            if fo4_vm::bind::record_key(&k) == t {
                continue;
            }
            let base = fo4_vm::bind::base_of(run.store, &k, &b).ok().flatten()?;
            return fo4_play::state::Texts::new(vfs, &m.language, &b)
                .display_name(run.store, &base);
        }
        None
    }

    /// The run's counts an activation can change: effects, quest log,
    /// scene log.
    fn run_counts(run: &View<'_, '_>) -> (usize, usize, usize) {
        let w = &run.vm.world;
        (run.vm.effects.len(), w.quests.log.len(), w.scenes.log.len())
    }

    impl Paced {
        /// What the last activation did ([`confirm_used`]), read once the run
        /// took the slice the walker logged it in: the walker logs it as it
        /// builds the slice, so the counts are those of the last look
        /// against now. Viewer policy, read from the run without changing
        /// it; nothing to use when the ray met nothing of a placed
        /// reference.
        fn publish_confirm(&mut self, run: &View<'_, '_>) {
            let now = run_counts(run);
            let before = std::mem::replace(&mut self.confirm.1, now);
            let doors = self.walker.held_door_states();
            let doors_before = std::mem::replace(&mut self.confirm_doors, doors.clone());
            let mut lines = Vec::new();
            let log = self.log.borrow();
            if log.activations.len() > self.confirm.0 {
                let a = &log.activations[log.activations.len() - 1];
                self.confirm.0 = log.activations.len();
                // An earlier one still waiting is shown as it stands.
                if let Some(p) = self.pending.take() {
                    lines.push(self.confirm_words(run, &p, now, &doors));
                }
                let target = a.3.as_ref().ok().map(|(k, _)| k.clone());
                let kept = target.as_ref().is_some_and(|k| self.walker.door_kept(k));
                self.pending = Some(PendingConfirm {
                    kept,
                    target,
                    at: run.now(),
                    before,
                    doors: doors_before,
                    texts: self.link.texts().to_vec(),
                });
            }
            drop(log);
            if let Some(p) = self.pending.take() {
                match &p.target {
                    None => lines.push("nothing to use".to_string()),
                    Some(k) => {
                        let n = fo4_scene::timeline::norm(k);
                        let pose = |m: &BTreeMap<FormKey, bool>| m.get(&n).map(|c| !c);
                        let door = confirm_door(pose(&p.doors), pose(&doors));
                        let used = confirm_used(self.opens.contains(&n), p.kept, p.before, now);
                        let known = p.doors.contains_key(&n) || doors.contains_key(&n);
                        let new_text = self.new_text(&p).is_some();
                        let activated = activated_by_scripts(run, k, p.before.0, now.0).is_some();
                        if confirm_ready(door, used, known, new_text, activated, run.now() - p.at) {
                            lines.push(self.confirm_words(run, &p, now, &doors));
                        } else {
                            self.pending = Some(p);
                        }
                    }
                }
            }
            for l in lines {
                self.confirm.2 += 1;
                if let Ok(mut s) = self.seen.lock() {
                    s.confirm = Some((self.confirm.2, l));
                }
            }
        }

        /// Where to go ([`cue_line`]) when the run's quest log has not grown
        /// for [`CUE_AFTER`] run seconds and a place the walker passed is
        /// asked about again in the walker's space: the nearest. Read from
        /// the run without changing it.
        fn publish_cue(&mut self, run: &View<'_, '_>) {
            let w = &run.vm.world;
            let now = cue_clock(run.now(), self.clock);
            if w.quests.log.len() != self.progress.0 {
                let new = w.quests.log.get(self.progress.0..).unwrap_or_default();
                let (counts, skipped) = quest_progress(new, &mut self.objectives);
                if counts {
                    for (o, c) in new {
                        let kind = format!("{c:?}");
                        let kind = kind.split('(').next().unwrap_or("").to_string();
                        *self.counted.1.entry(format!("{kind} of {o}")).or_default() += 1;
                    }
                }
                for k in skipped {
                    if self.not_counted.insert(k) {
                        println!(
                            "play: quest log at {now:.3} s of the run: {k} does not count as progress for the cues"
                        );
                    }
                }
                self.progress = (
                    w.quests.log.len(),
                    if counts { now } else { self.progress.1 },
                );
            }
            // The references a script activated since the last look.
            if let Some(new) = run.vm.effects.get(self.scripted.0..) {
                for e in new {
                    if e.native != "objectreference.activate" {
                        continue;
                    }
                    if let Some(k) = e
                        .receiver_object
                        .and_then(|o| w.objects.get(o))
                        .and_then(|o| o.key.as_deref())
                        .and_then(fo4_vm::data::key_record)
                    {
                        self.scripted.1.insert(fo4_scene::timeline::norm(&k));
                    }
                }
                self.scripted.0 = run.vm.effects.len();
            }
            if self.persons_at.is_none() && now - self.progress.1 >= CUE_AFTER {
                let b = fo4_core::Budget::new(run.store.limits.max_memory);
                let (m, vfs) = run.sources();
                let mut texts = fo4_play::state::Texts::new(vfs, &m.language, &b);
                let mut at = BTreeMap::new();
                for k in self.walker.persons() {
                    let space = fo4_play::world::space_of(run.store, k);
                    let centre = fo4_play::world::bounds_centre(run.store, k, &b);
                    let name = fo4_vm::bind::base_of(run.store, k, &b)
                        .ok()
                        .flatten()
                        .and_then(|base| texts.display_name(run.store, &base));
                    if let (Some(space), Some(centre)) = (space, centre) {
                        at.insert(k.clone(), (fo4_scene::timeline::norm(&space), centre, name));
                    }
                }
                self.persons_at = Some(at);
            }
            // A report of the quest log's entries (all kinds, of batches
            // that counted as progress), each minute of the run.
            if now - self.counted.0 >= 60.0 {
                if !self.counted.1.is_empty() {
                    let all: Vec<String> = self
                        .counted
                        .1
                        .iter()
                        .map(|(k, n)| format!("{k} x{n}"))
                        .collect();
                    println!(
                        "play: quest log progress from {:.0} s to {now:.0} s of the run (last at {:.3} s): {}",
                        self.counted.0,
                        self.progress.1,
                        all.join(", ")
                    );
                }
                self.counted = (now, BTreeMap::new());
            }
            let Ok(mut s) = self.seen.lock() else {
                return;
            };
            // A report each time the quest log's progress stalls.
            if now - self.progress.1 >= CUE_AFTER && self.stall_said != self.progress.1 {
                self.stall_said = self.progress.1;
                println!(
                    "play: cues: no quest progress since {:.3} s at {now:.3} s of the run (feet {}, space {}, targets {}, building {})",
                    self.progress.1,
                    s.feet.is_some(),
                    s.space.as_ref().map_or("-".to_string(), fo4_scene::timeline::key_text),
                    self.persons_at.as_ref().map_or(0, BTreeMap::len),
                    s.building
                );
            }
            // The person's activation targets not yet met by E in the
            // walker's space and reach, nearest first: where to use.
            let use_cue = match (s.feet, s.space.as_ref(), self.persons_at.as_ref()) {
                (Some(f), Some(space), Some(at))
                    if !s.building && now - self.progress.1 >= CUE_AFTER =>
                {
                    let space = fo4_scene::timeline::norm(space);
                    let log = self.log.borrow();
                    let e_met = log.activations.iter().filter_map(|a| {
                        a.3.as_ref().ok().map(|(k, _)| fo4_scene::timeline::norm(k))
                    });
                    let walker = &self.walker;
                    let met = used_targets(e_met, &self.scripted.1, |k| walker.made_absent(k), at);
                    // A report of each target: retired (and why) or how far.
                    let why: Vec<String> = at
                        .iter()
                        .map(|(k, (sp, c, _))| {
                            let n = fo4_scene::timeline::norm(k);
                            let state = if self.scripted.1.contains(&n) {
                                "activated by a script".to_string()
                            } else if walker.made_absent(k) {
                                "made absent".to_string()
                            } else if met.contains(k) {
                                "met by E".to_string()
                            } else if *sp != space {
                                format!(
                                    "in another space ({}, the walker in {})",
                                    fo4_scene::timeline::key_text(sp),
                                    fo4_scene::timeline::key_text(&space)
                                )
                            } else if (c[0] - f[0]).hypot(c[1] - f[1]) > CUE_REACH {
                                "out of reach".to_string()
                            } else {
                                "named when nearest".to_string()
                            };
                            format!("{} {state}", fo4_scene::timeline::key_text(k))
                        })
                        .collect();
                    let why = why.join(", ");
                    if why != self.use_why {
                        println!("play: use cue at {now:.3} s of the run: {why}");
                        self.use_why = why;
                    }
                    let eye = self.walker.eye_height().unwrap_or(0.0);
                    use_target(f, &space, at, &met).map(|(k, centre, name)| {
                        cue_use_line(
                            f,
                            eye,
                            s.heading,
                            centre,
                            name.as_deref(),
                            crate::load::not_drawn(&k),
                        ) + &cue_tag(&fo4_scene::timeline::key_text(&k))
                    })
                }
                (feet, space, at) => {
                    if now - self.progress.1 >= CUE_AFTER {
                        let why = format!(
                            "not asked ({}{}{}{})",
                            if feet.is_none() { "no feet, " } else { "" },
                            if space.is_none() { "no space, " } else { "" },
                            if at.is_none() {
                                "targets not read, "
                            } else {
                                ""
                            },
                            if s.building { "the window builds" } else { "" }
                        );
                        if why != self.use_why {
                            println!("play: use cue at {now:.3} s of the run: {why}");
                            self.use_why = why;
                        }
                    }
                    None
                }
            };
            let cue = if now - self.progress.1 < CUE_AFTER {
                None
            } else if use_cue.is_some() {
                use_cue
            } else {
                match (s.feet, s.space.as_ref()) {
                    // Not while the window loads.
                    (Some(f), Some(space)) if !s.building => {
                        let space = fo4_scene::timeline::norm(space);
                        let d = |p: &[f64; 3]| (p[0] - f[0]).hypot(p[1] - f[1]);
                        w.place
                            .asking_again(&w.quests.log)
                            .into_iter()
                            // A volume whose hold changed without an event
                            // (an undetermined enable) is not named.
                            .filter(|v| !w.place.blocked.contains(v))
                            .filter_map(|v| w.place.volumes.get(v))
                            .filter(|v| fo4_scene::timeline::norm(&v.space) == space)
                            // Not one the feet stand in.
                            .filter(|v| !v.contains(f))
                            .map(|v| (v.nearest(f), fo4_scene::timeline::key_text(&v.key), v))
                            .filter(|(to, _, _)| d(to) <= CUE_REACH)
                            .min_by(|a, b| d(&a.0).total_cmp(&d(&b.0)))
                            .map(|(to, key, v)| {
                                // Along the walker's own trail when it
                                // passed the place in this space.
                                let log = self.log.borrow();
                                let walker = &self.walker;
                                // The sight walks of this place's look,
                                // a few ticks a slice (since W2c).
                                let look = &mut self.cue_look;
                                look.pass(&key, f, walker.walks_token());
                                let began = std::time::Instant::now();
                                let line = match cue_way(&log.track, &space, f, |p| v.contains(p)) {
                                    Some(way) => {
                                        // Straight at the place, or at the
                                        // way's latest point, when the
                                        // walker's body walks the straight
                                        // line there (a sight line at eye
                                        // height passed over a bookcase in
                                        // the 21st session).
                                        let mut seen =
                                            |p: [f64; 3]| look.ask(walker, f, p, began) == Some(true);
                                        let (aim, len, open) = cue_sighted(f, to, &way, &mut seen);
                                        let sighting = look.pending;
                                        // How the cue was found, for the
                                        // watch only (after a second tab).
                                        let how = match (open, aim == to) {
                                            (true, true) => "walked to the place",
                                            (true, false) => "walked to the way's point",
                                            _ if sighting => "along the way (its sight walks go on)",
                                            _ => "along the way",
                                        };
                                        // The way's first point and
                                        // whether the body walks to it.
                                        let first = way.get(1).map_or(String::new(), |p| {
                                            format!(
                                                ", first ({:.0}, {:.0}) {}",
                                                p[0],
                                                p[1],
                                                match look.ask(walker, f, *p, began) {
                                                    Some(true) => "walked",
                                                    None if look.pending => "not walked yet",
                                                    _ => "not walked",
                                                }
                                            )
                                        });
                                        let how = format!(
                                            "{how}, aim ({:.0}, {:.0}), feet ({:.0}, {:.0}), way of {} points{first}",
                                            aim[0],
                                            aim[1],
                                            f[0],
                                            f[1],
                                            way.len()
                                        );
                                        (cue_line_trail(f, s.heading, aim, len), how)
                                    }
                                    // No way back in this space: the
                                    // straight line, said to be no way
                                    // when the walker's body does not
                                    // walk it.
                                    None => match look.ask(walker, f, to, began) {
                                        Some(false) => (
                                            cue_line(f, s.heading, to) + CUE_NOT_STRAIGHT,
                                            "straight, no way back, not walked".to_string(),
                                        ),
                                        None if look.pending => (
                                            cue_line(f, s.heading, to),
                                            "straight, no way back, not walked yet".to_string(),
                                        ),
                                        _ => (
                                            cue_line(f, s.heading, to),
                                            "straight, no way back".to_string(),
                                        ),
                                    },
                                };
                                cue_into(&line.0) + CUE_AGAIN + &cue_tag(&key) + "\t" + &line.1
                            })
                    }
                    _ => None,
                }
            };
            s.cue = cue;
        }

        /// `--play-objective-aim` (`play_objective_target_nearest_v1`): the
        /// displayed objective's targets ([`fo4_play::objective::targets`]),
        /// the reference each one's alias holds now in the run
        /// (`fo4_vm::quest::Quests::alias_holds`), their stored places, and
        /// the aid's line for the walker's feet and heading
        /// ([`fo4_play::objective::aim`], [`aim_line`]). Read from the run
        /// without changing it; a report line at each change of what the
        /// targets hold.
        fn publish_objective_aim(&mut self, run: &View<'_, '_>) {
            // A later start's second (`--play-from` with
            // `--play-keys-after`): the opening's hand-over.
            let from_at = self.seek.as_ref().map(|s| s.until);
            // The doors drawn as stored whatever their state: no way
            // through them (since the fifty-third round).
            let still: Vec<[f64; 3]> = self.walker.live().drawn_still().values().copied().collect();
            let Some(a) = self.aim.as_mut() else {
                return;
            };
            a.laps.start();
            // Since W2f: the rows' process starts once, when the window has
            // settled, and builds the table at once (for the run's saving
            // too, whether or not the walker comes to a target).
            if a.waits
                && !a.waits_started
                && run.now() >= from_at.unwrap_or(0.0) + WAITS_SETTLE_SECONDS
            {
                a.waits_started = true;
                match fo4_play::waits::Waiter::spawn_with(
                    run.sources().0.clone(),
                    waits_rows_in_a_process(
                        a.manifest.clone(),
                        Arc::clone(&a.setters),
                        Arc::clone(&a.hurry),
                    ),
                ) {
                    Ok(mut x) => {
                        x.build_now();
                        println!(
                            "play: objective waits: the rows' process started at {:.3} s of the run (the window settled)",
                            run.now()
                        );
                        a.waiter = Some(x);
                    }
                    Err(e) => println!("play: objective waits: {e}"),
                }
            }
            let slice_began = std::time::Instant::now();
            let mut key = self.link.objective_key().cloned();
            // No objective displayed: the quest whose stage the run set
            // last, its next stages' acts named as at a target
            // (`--play-objective-waits-latest`).
            let latest = key.is_none() && a.waits && a.waits_latest;
            if latest {
                key = fo4_play::waits::latest_stage_quest(&run.vm.world).map(|q| (q, -1));
            }
            let latest = latest && key.is_some();
            let (feet, space, heading, building, seen_t, seen_held, held_last) =
                match self.seen.lock() {
                    Ok(s) => (
                        s.feet,
                        s.space.clone(),
                        s.heading,
                        s.building,
                        s.t,
                        s.held,
                        s.held_last,
                    ),
                    Err(_) => return,
                };
            // While the walker builds its walking world the line said last
            // stays (the status line adds `(updating)`).
            if building {
                return;
            }
            let line = match (key, feet, space.clone()) {
                (Some((q, o)), Some(feet), Some(space)) => {
                    let store = run.store;
                    let b = fo4_core::Budget::new(store.limits.max_memory);
                    let ObjectiveAim {
                        cells,
                        targets,
                        infos,
                        places,
                        doors,
                        said,
                        route,
                        router,
                        asked,
                        way,
                        route_said,
                        avoid,
                        refused,
                        hold_said,
                        tally,
                        names,
                        retries,
                        tried,
                        way_check,
                        way_walk,
                        dry,
                        roads,
                        waits,
                        waits_latest: _,
                        waits_scene_lines,
                        manifest: _,
                        waiter,
                        setters: _,
                        waits_started: _,
                        narrows_at,
                        waits_asked,
                        waits_got,
                        waits_said,
                        conditions,
                        lists,
                        distance: _,
                        distance_said: _,
                        go_round: _,
                        round_look: _,
                        blocked_again,
                        again_asked,
                        edges,
                        fall_walks,
                        passed,
                        way_changed,
                        opening,
                        guide,
                        laps,
                        hurry: _,
                    } = &mut *a;
                    let cells = cells.get_or_insert_with(|| fo4_vm::track::Cells::read(store));
                    let ids = targets.entry((q.clone(), o)).or_insert_with(|| {
                        fo4_play::objective::targets(store, &q, o, &b)
                            .map(|t| t.iter().map(|t| t.alias).collect())
                            .unwrap_or_default()
                    });
                    let w = &run.vm.world;
                    let info = w
                        .quests
                        .infos
                        .get(&fo4_vm::bind::record_key(&q))
                        .cloned()
                        .flatten()
                        .or_else(|| {
                            infos
                                .entry(q.clone())
                                .or_insert_with(|| {
                                    fo4_vm::quest::QuestInfo::load(store, &q, &b)
                                        .ok()
                                        .flatten()
                                        .map(Rc::new)
                                })
                                .clone()
                        });
                    // Each target's stored conditions, for its reading
                    // against the run's stages (read once an objective).
                    let lists = (*conditions).then(|| {
                        &*lists.entry((q.clone(), o)).or_insert_with(|| {
                            fo4_play::objective::target_lists(store, &q, o, &b).unwrap_or_default()
                        })
                    });
                    let mut at = Vec::new();
                    let mut held_refs: Vec<FormKey> = Vec::new();
                    let mut how = Vec::new();
                    // The target index of each held place, for the reading
                    // of its conditions.
                    let mut held_index: Vec<usize> = Vec::new();
                    for (n, id) in ids.iter().enumerate() {
                        let held = match (&info, u32::try_from(*id)) {
                            (Some(i), Ok(id)) => w.quests.alias_holds(w, i, id),
                            _ => Err("no quest record or alias index"),
                        };
                        match held {
                            Ok(Some(fo4_vm::quest::Fill::Record(k))) => {
                                let p = places
                                    .entry(k.clone())
                                    .or_insert_with(|| {
                                        fo4_play::objective::place_of(store, cells, &k, &b).ok()
                                    })
                                    .clone();
                                match p {
                                    Some(p) => {
                                        held_index.push(n);
                                        held_refs.push(k.clone());
                                        how.push(format!(
                                            "alias {id} {} in {}",
                                            fo4_scene::timeline::key_text(&k),
                                            fo4_scene::timeline::key_text(&p.0)
                                        ));
                                        at.push(p);
                                    }
                                    None => how.push(format!(
                                        "alias {id} {} without a stored place",
                                        fo4_scene::timeline::key_text(&k)
                                    )),
                                }
                            }
                            Ok(Some(fo4_vm::quest::Fill::Player)) => {
                                how.push(format!("alias {id} the player"))
                            }
                            Ok(None) => how.push(format!("alias {id} empty")),
                            Err(e) => how.push(format!("alias {id} {e}")),
                        }
                    }
                    // Targets whose stored conditions are false for the
                    // run's stages are passed over (all kept when none holds).
                    if let (Some(lists), Some(i)) = (lists, &info) {
                        let holds = |n: usize| {
                            lists.get(n).is_none_or(|l| {
                                fo4_play::objective::target_holds(
                                    store, &w.quests, i.plugin, &i.file, l,
                                )
                            })
                        };
                        let pairs: Vec<(usize, HeldTarget)> = held_index
                            .iter()
                            .copied()
                            .zip(at.iter().cloned().zip(held_refs.iter().cloned()))
                            .collect();
                        let passed = pairs.iter().filter(|(n, _)| !holds(*n)).count();
                        let kept = fo4_play::objective::shown_targets(&pairs, holds);
                        if kept.len() < pairs.len() {
                            how.push(format!("{passed} passed over for their conditions"));
                        } else if passed > 0 {
                            how.push(format!(
                                "none holds its conditions, all {} kept",
                                pairs.len()
                            ));
                        }
                        (at, held_refs) = kept.into_iter().unzip();
                    }
                    let space = fo4_scene::timeline::norm(&space);
                    let aim = fo4_play::objective::aim(&space, feet, &at, |to| {
                        doors
                            .entry((space.clone(), to.clone()))
                            .or_insert_with(|| {
                                fo4_play::objective::doors_toward(store, cells, &space, to, &b)
                            })
                            .clone()
                    });
                    // With no objective displayed the walker stands at the
                    // quest's "target": its acts are named from here.
                    let aim = if latest {
                        Some(fo4_play::objective::Aim::Target(feet))
                    } else {
                        aim
                    };
                    // `--play-guide` (since the forty-ninth round): after a
                    // later start's hand-over, the guided points in turn.
                    let guided = guide
                        .as_mut()
                        .filter(|_| from_at.is_none_or(|at| seen_t >= at))
                        .and_then(|g| g.aim(feet));
                    let aim = match guided {
                        Some(p) => Some(fo4_play::objective::Aim::Target(p)),
                        None => aim,
                    };
                    let report = format!(
                        "objective {} {o}: {} targets ({}); aim {}",
                        fo4_scene::timeline::key_text(&q),
                        ids.len(),
                        how.join(", "),
                        match &aim {
                            Some(fo4_play::objective::Aim::Target(_)) => "a target in this space",
                            Some(fo4_play::objective::Aim::Door(_)) => "a door toward a target",
                            Some(fo4_play::objective::Aim::Elsewhere) => "elsewhere",
                            None => "none",
                        }
                    );
                    if *said != report {
                        println!(
                            "play: objective aim at {:.3} s of the run: {report}",
                            run.now()
                        );
                        *said = report;
                    }
                    let to = match &aim {
                        Some(fo4_play::objective::Aim::Target(p))
                        | Some(fo4_play::objective::Aim::Door(p)) => Some(*p),
                        _ => None,
                    };
                    laps.lap("targets");
                    // At the target: what the quest's next stages wait for.
                    let here = match (&aim, &info) {
                        (Some(fo4_play::objective::Aim::Target(p)), Some(info))
                            if *waits
                                && guided.is_none()
                                && (p[0] - feet[0]).hypot(p[1] - feet[1]) <= HERE_REACH =>
                        {
                            let st = w.quests.states.get(&fo4_vm::bind::record_key(&info.key));
                            let stages: Vec<i32> =
                                info.stages.iter().map(|s| i32::from(s.stage)).collect();
                            let stages = fo4_play::waits::waited_stages_up_to(
                                &stages,
                                |n| st.and_then(|s| s.is_done(n)),
                                if *waits_scene_lines {
                                    fo4_play::waits::NEXT_STAGES_SCENE
                                } else {
                                    fo4_play::waits::NEXT_STAGES
                                },
                            );
                            let ask = fo4_play::waits::Ask {
                                quest: q.clone(),
                                stages,
                                scene_lines: *waits_scene_lines,
                            };
                            // The rows' process starts once the window has
                            // settled (since W2f; above): till then the
                            // line has no waits, as while it builds.
                            if let Some(x) = waiter.as_mut() {
                                if let Some((got_ask, got, secs)) = x.poll() {
                                    let report = match &got {
                                        Ok(ws) => ws
                                            .iter()
                                            .map(|w| {
                                                format!(
                                                    "stage {} {} {:?}",
                                                    w.stage,
                                                    w.act.verb(),
                                                    w.subject
                                                )
                                            })
                                            .collect::<Vec<_>>()
                                            .join(", "),
                                        Err(e) => format!("no table: {e}"),
                                    };
                                    let report = format!(
                                        "{} stages {:?}: {}",
                                        fo4_scene::timeline::key_text(&got_ask.quest),
                                        got_ask.stages,
                                        if report.is_empty() {
                                            "no act".into()
                                        } else {
                                            report
                                        }
                                    );
                                    if *waits_said != report {
                                        println!(
                                            "play: objective waits at {:.3} s of the run: {report} ({secs:.2} s)",
                                            run.now()
                                        );
                                        *waits_said = report;
                                    }
                                    *waits_got = Some((got_ask, got));
                                }
                                if waits_asked.as_ref() != Some(&ask) {
                                    x.ask(ask.clone());
                                    *waits_asked = Some(ask.clone());
                                }
                            }
                            match waits_got.as_ref().filter(|g| g.0 == ask) {
                                Some((_, Ok(wants))) => {
                                    // Of the stages read past those only
                                    // scenes set, the first that wait on
                                    // an act.
                                    let wants = if *waits_scene_lines {
                                        fo4_play::waits::first_stages_with_acts(
                                            wants.clone(),
                                            fo4_play::waits::NEXT_STAGES,
                                        )
                                    } else {
                                        wants.clone()
                                    };
                                    let (m, vfs) = run.sources();
                                    // Read only for a subject not named
                                    // before: a string table is loaded
                                    // anew for each new reader.
                                    let mut texts: Option<fo4_play::state::Texts<'_>> = None;
                                    let mut acts: Vec<HereAct> = Vec::new();
                                    for want in &wants {
                                        use fo4_play::waits::Subject as S;
                                        let k = match &want.subject {
                                            S::Placed(k) | S::Base(k) => Some(k.clone()),
                                            S::Alias(aq, ai) => {
                                                let ainfo = if fo4_scene::timeline::norm(aq)
                                                    == fo4_scene::timeline::norm(&q)
                                                {
                                                    Some(info.clone())
                                                } else {
                                                    None
                                                };
                                                match ainfo.map(|i| {
                                                    w.quests.alias_holds(
                                                        w,
                                                        &i,
                                                        u32::try_from(*ai).unwrap_or(u32::MAX),
                                                    )
                                                }) {
                                                    Some(Ok(Some(
                                                        fo4_vm::quest::Fill::Record(k),
                                                    ))) => Some(k),
                                                    _ => None,
                                                }
                                            }
                                            // A line's listener: the target
                                            // the aid aims at.
                                            S::None | S::Scene => {
                                                aimed_reference(&at, &held_refs, *p)
                                            }
                                        };
                                        let name = k.as_ref().and_then(|k| {
                                            names
                                                .entry(k.clone())
                                                .or_insert_with(|| {
                                                    let texts = texts.get_or_insert_with(|| {
                                                        fo4_play::state::Texts::new(
                                                            vfs,
                                                            &m.language,
                                                            &b,
                                                        )
                                                    });
                                                    fo4_vm::bind::base_of(store, k, &b)
                                                        .ok()
                                                        .flatten()
                                                        .and_then(|base| {
                                                            texts.display_name(store, &base)
                                                        })
                                                        .or_else(|| texts.display_name(store, k))
                                                })
                                                .clone()
                                        });
                                        let place = match (&want.subject, &k) {
                                            (S::Base(_), _) | (_, None) => None,
                                            (_, Some(k)) => places
                                                .entry(k.clone())
                                                .or_insert_with(|| {
                                                    fo4_play::objective::place_of(
                                                        store, cells, k, &b,
                                                    )
                                                    .ok()
                                                })
                                                .clone()
                                                .filter(|(sp, _)| {
                                                    fo4_scene::timeline::norm(sp) == space
                                                })
                                                .map(|(_, p)| p),
                                        };
                                        // No name: the kind from the records,
                                        // a door with whether its box stands.
                                        let kind = match (&name, &k) {
                                            (None, Some(k)) => {
                                                subject_kind(store, k, &b).map(|kind| {
                                                    let state = (kind == "door")
                                                        .then(|| {
                                                            self.walker
                                                                .held_door_states()
                                                                .get(&fo4_scene::timeline::norm(k))
                                                                .copied()
                                                        })
                                                        .flatten();
                                                    match state {
                                                        Some(true) => format!("{kind} (shut)"),
                                                        Some(false) => format!("{kind} (open)"),
                                                        None => kind.to_string(),
                                                    }
                                                })
                                            }
                                            _ => None,
                                        };
                                        acts.push((want.act, name, place, kind));
                                    }
                                    Some(here_line(feet, heading, &acts))
                                }
                                _ => None,
                            }
                        }
                        _ => None,
                    };
                    laps.lap("waits");
                    match (to, *route && !latest) {
                        _ if here.is_some() => here,
                        (Some(to), true) => {
                            if router.is_none() {
                                match fo4_play::route::Router::spawn(run.sources().0.clone()) {
                                    Ok(r) => *router = Some(r),
                                    Err(e) => println!("play: objective route: {e}"),
                                }
                            }
                            let ground =
                                |a: [f64; 3], b: [f64; 3]| (a[0] - b[0]).hypot(a[1] - b[1]);
                            if let Some(r) = router.as_mut() {
                                if let Some((ask, mut got, secs)) = r.poll() {
                                    // Corners kept a walker's width clear of
                                    // the walking world's solids, loops cut
                                    // (`Walker::settle_way`), before the check.
                                    laps.lap("route");
                                    let settled = match &mut got {
                                        Ok(w) if ask.space == space => {
                                            Some(self.walker.settle_way(&mut w.points))
                                        }
                                        _ => None,
                                    };
                                    laps.lap("settle");
                                    if let Some(st) =
                                        settled.filter(|x| x.moved + x.crowded + x.loops > 0)
                                    {
                                        println!(
                                            "play: objective route at {:.3} s of the run: {} corners moved clear of solids, {} left crowded, {} loops cut",
                                            run.now(),
                                            st.moved,
                                            st.crowded,
                                            st.loops
                                        );
                                    }
                                    let report = match &got {
                                        Ok(w) => format!(
                                            "way {:.0} units, {} corners ({} cells, {} meshes, {} triangles, put on {:.0}/{:.0})",
                                            w.length,
                                            w.points.len().saturating_sub(2),
                                            w.cells,
                                            w.meshes,
                                            w.triangles,
                                            w.snapped[0],
                                            w.snapped[1]
                                        ),
                                        Err(e) => format!("no way: {e}"),
                                    };
                                    // A line when the answer turns from a way to none
                                    // or back, or the aimed point changes.
                                    let state = format!(
                                        "{} {:.0} {:.0}",
                                        got.is_ok(),
                                        ask.to[0],
                                        ask.to[1]
                                    );
                                    if *route_said != state {
                                        println!(
                                            "play: objective route at {:.3} s of the run: {report} in {secs:.2} s",
                                            run.now()
                                        );
                                        *route_said = state;
                                    }
                                    // The way checked against the walking
                                    // world before it is shown; a place it
                                    // refuses is searched round, up to
                                    // ROUTE_AVOID_MOST places a goal.
                                    // A step of the check now, the rest on
                                    // the next slices (no slice walks the
                                    // whole of it: the run's stand).
                                    let mut walk = match &got {
                                        Ok(w) if ask.space == space => {
                                            self.walker.check_way_start(&w.points).map(|mut k| {
                                                self.walker.check_way_more(
                                                    &w.points,
                                                    &mut k,
                                                    ROUTE_CHECK_STEP,
                                                    fo4_play::walker::CHECK_SLIDE_RADII,
                                                );
                                                (k, ROUTE_CHECK_STEP)
                                            })
                                        }
                                        _ => None,
                                    };
                                    laps.lap("check");
                                    let check = walk.as_ref().map(|k| k.0.out.clone());
                                    let refusal = check.as_ref().and_then(|c| c.refused.clone());
                                    if let (Ok(w), Some(c), Some(_)) = (&got, &check, &refusal) {
                                        tried.push((w.clone(), c.clone()));
                                    }
                                    // A hold at the walker's own feet is
                                    // said (a step aside passes it), not
                                    // searched round.
                                    let round = search_round(
                                        *retries,
                                        check.as_ref().map(|c| c.checked),
                                        refusal.as_ref().and_then(|r| r.1),
                                    );
                                    match refusal {
                                        Some((at, why, by)) if round => {
                                            println!(
                                                "play: objective route at {:.3} s of the run: the walking world refuses the way {:.0} units on at {:.0},{:.0} ({why:?}{}); searched again without it",
                                                run.now(),
                                                check.as_ref().map_or(0.0, |c| c.checked),
                                                at[0],
                                                at[1],
                                                by.as_ref()
                                                    .map(|k| format!(", {}", fo4_scene::timeline::key_text(k)))
                                                    .unwrap_or_default()
                                            );
                                            avoid.push(at);
                                            if avoid.len() > ROUTE_AVOID_KEPT {
                                                avoid.remove(0);
                                            }
                                            if fo4_play::route::refused_kept(store, by.as_ref()) {
                                                refused.remember(&ask.space, at);
                                            }
                                            *retries += 1;
                                            let q = fo4_play::route::Ask {
                                                avoid: with_session(
                                                    refused, &ask.space, &still, avoid,
                                                ),
                                                ..ask
                                            };
                                            r.ask(q.clone());
                                            *asked = Some(q);
                                        }
                                        _ => {
                                            // Out of searches with every way
                                            // refused: the one that gets
                                            // nearest the goal before its hold.
                                            let (got, check, walk) = match (got, refusal) {
                                                (Ok(_), Some(_)) => {
                                                    match fo4_play::walker::best_refused(tried) {
                                                        Some((w, c)) => (Ok(w), Some(c), None),
                                                        None => (Err("no way".into()), None, None),
                                                    }
                                                }
                                                // A way round the refused places
                                                // much longer than the shortest
                                                // refused one: that one, its hold
                                                // said.
                                                (Ok(w), None) => match detour_instead(
                                                    w.length,
                                                    &tried
                                                        .iter()
                                                        .map(|x| x.0.length)
                                                        .collect::<Vec<_>>(),
                                                ) {
                                                    Some(i) => {
                                                        let round = w.length;
                                                        let (w, c) = tried.swap_remove(i);
                                                        println!(
                                                            "play: objective route at {:.3} s of the run: the way round the refused places is {round:.0} units, more than {ROUTE_DETOUR_MOST} times the refused one of {:.0}: that one shown, its hold said",
                                                            run.now(),
                                                            w.length
                                                        );
                                                        tried.clear();
                                                        (Ok(w), Some(c), None)
                                                    }
                                                    None => (Ok(w), check, walk.take()),
                                                },
                                                (g, _) => (g, check, walk.take()),
                                            };
                                            // A person half way along a leg is
                                            // not sent back while it walks.
                                            let shown_fine = way_check
                                                .as_ref()
                                                .is_none_or(|c| c.refused.is_none());
                                            let held_now = self.walker.held().is_some();
                                            let (keep, stays) = match (way.as_ref(), &got) {
                                                (Some((q, Ok(old))), Ok(new))
                                                    if q.space == ask.space
                                                        && ground(q.to, ask.to)
                                                            <= ROUTE_SAME_GOAL =>
                                                {
                                                    // Over a request whose ways were
                                                    // all refused, only a shown way
                                                    // its check passes again from
                                                    // the feet (a step of it).
                                                    let new_refused = check
                                                        .as_ref()
                                                        .is_some_and(|c| c.refused.is_some());
                                                    let near = fo4_play::route::keeps_shown_over(
                                                        &old.points,
                                                        &new.points,
                                                        feet,
                                                        new_refused,
                                                    ) && (!new_refused
                                                        || self
                                                            .walker
                                                            .check_way(
                                                                &old.points,
                                                                ROUTE_CHECK_STEP,
                                                            )
                                                            .is_some_and(|c| c.refused.is_none()));
                                                    // Farther off it (since the
                                                    // forty-sixth round), while
                                                    // its rest walks from the feet.
                                                    let far = !new_refused
                                                        && fo4_play::route::keeps_shown_far(
                                                            &old.points,
                                                            &new.points,
                                                            feet,
                                                        )
                                                        && self
                                                            .walker
                                                            .check_way(
                                                                &fo4_play::route::rest_from(
                                                                    &old.points,
                                                                    feet,
                                                                ),
                                                                ROUTE_CHECK_STEP,
                                                            )
                                                            .is_some_and(|c| c.refused.is_none());
                                                    // A shown way that turns back
                                                    // from the facing gives way to a
                                                    // newer one that does not (since
                                                    // the forty-seventh round).
                                                    let ahead_now = heading.is_some_and(|h| {
                                                        let f = facing_point(feet, h);
                                                        fo4_play::route::turns_back(
                                                            &old.points,
                                                            feet,
                                                            f,
                                                        ) && !fo4_play::route::turns_back(
                                                            &new.points,
                                                            feet,
                                                            f,
                                                        )
                                                    });
                                                    // Of a refused shown way and a
                                                    // newer answer whose ways were
                                                    // all refused, the shorter
                                                    // stays while the walker is not
                                                    // held (since the forty-ninth
                                                    // round).
                                                    let refused_pair = !shown_fine
                                                        && !held_now
                                                        && new_refused
                                                        && fo4_play::route::keeps_refused_shown(
                                                            &old.points,
                                                            &new.points,
                                                            feet,
                                                        );
                                                    // Over a newer way the check
                                                    // passes, much longer, while the
                                                    // shown way's hold is far on.
                                                    let far_stays = !shown_fine
                                                        && !new_refused
                                                        && way_check
                                                            .as_ref()
                                                            .and_then(|c| c.refused.as_ref())
                                                            .is_some_and(|(at, _, _)| {
                                                                fo4_play::route::keeps_refused_far(
                                                                    &old.points,
                                                                    &new.points,
                                                                    feet,
                                                                    *at,
                                                                )
                                                            });
                                                    // Even turning back to it while
                                                    // the newer is much longer.
                                                    let refused_stays = far_stays
                                                        || (refused_pair
                                                            && fo4_play::route::much_longer(
                                                                &old.points,
                                                                &new.points,
                                                                feet,
                                                            ));
                                                    let stays = (!ahead_now
                                                        && ((shown_fine
                                                            && !held_now
                                                            && (near || far))
                                                            || refused_pair))
                                                        || refused_stays;
                                                    let ahead_now = ahead_now && !refused_stays;
                                                    (
                                                        stays
                                                            || (!ahead_now
                                                                && self.walker.keeps_leg(
                                                                    &old.points,
                                                                    &new.points,
                                                                )),
                                                        stays,
                                                    )
                                                }
                                                _ => (false, false),
                                            };
                                            laps.lap("keep");
                                            if stays {
                                                // Quiet: most answers asked
                                                // again as the walker walks on.
                                                // Its narrow stretches looked
                                                // for again (more of the walking
                                                // world is loaded by now).
                                                if let Some((_, Ok(w))) = way.as_mut() {
                                                    if !narrows_looked(
                                                        narrows_at.as_ref(),
                                                        feet,
                                                        &w.points,
                                                    ) {
                                                        w.narrows = self.walker.narrows_from(
                                                            &w.points,
                                                            feet,
                                                            ROUTE_CHECK_MOST,
                                                        );
                                                        w.narrow_half = self
                                                            .walker
                                                            .narrow_halves(&w.points, &w.narrows);
                                                        *narrows_at =
                                                            Some((feet, w.points.clone()));
                                                    }
                                                }
                                            } else if keep {
                                                println!(
                                                    "play: objective route at {:.3} s of the run: the shown leg kept (the newer way turns back while it walks)",
                                                    run.now()
                                                );
                                            } else {
                                                // Narrow ground along it
                                                // (since the forty-sixth round).
                                                let got = got.map(|mut w| {
                                                    w.narrows = self.walker.narrows_from(
                                                        &w.points,
                                                        feet,
                                                        ROUTE_CHECK_MOST,
                                                    );
                                                    w.narrow_half = self
                                                        .walker
                                                        .narrow_halves(&w.points, &w.narrows);
                                                    w
                                                });
                                                // Why the shown way gave way,
                                                // in a word (since the
                                                // fifty-eighth round).
                                                *way_changed = match (way.as_ref(), &got) {
                                                    (Some((q, Ok(old))), Ok(_))
                                                        if q.space == ask.space
                                                            && ground(q.to, ask.to)
                                                                <= ROUTE_SAME_GOAL =>
                                                    {
                                                        if !shown_fine || held_now {
                                                            Some(fo4_play::words::WAY_CLOSED)
                                                        } else if fo4_play::route::off_way(
                                                            &old.points,
                                                            feet,
                                                        ) > fo4_play::route::KEEP_OFF_WAY
                                                        {
                                                            Some(fo4_play::words::WAY_OFF)
                                                        } else {
                                                            None
                                                        }
                                                    }
                                                    _ => None,
                                                }
                                                .map(|why| (run.now(), feet, why));
                                                *narrows_at = got
                                                    .as_ref()
                                                    .ok()
                                                    .map(|w| (feet, w.points.clone()));
                                                *way = Some((ask, got));
                                                *way_check = check;
                                                *way_walk = walk;
                                            }
                                            laps.lap("narrows");
                                        }
                                    }
                                }
                                laps.lap("route");
                                // The shown way's check walked on a step.
                                let on = match (way.as_ref(), way_walk.as_mut()) {
                                    (Some((ask, Ok(w))), Some((k, until)))
                                        if ask.space == space
                                            && !k.done
                                            && *until < ROUTE_CHECK_MOST =>
                                    {
                                        *until = (*until + ROUTE_CHECK_STEP).min(ROUTE_CHECK_MOST);
                                        self.walker.check_way_more(
                                            &w.points,
                                            k,
                                            *until,
                                            fo4_play::walker::CHECK_SLIDE_RADII,
                                        );
                                        Some((ask.clone(), k.out.clone()))
                                    }
                                    _ => None,
                                };
                                laps.lap("check");
                                if let Some((ask, c)) = on {
                                    if let (Some((_, Ok(w))), Some(_)) = (way.as_ref(), &c.refused)
                                    {
                                        tried.push((w.clone(), c.clone()));
                                    }
                                    match c.refused.clone() {
                                        Some((at, why, by)) if *retries < ROUTE_AVOID_MOST => {
                                            println!(
                                                "play: objective route at {:.3} s of the run: the walking world refuses the way {:.0} units on at {:.0},{:.0} ({why:?}{}); searched again without it",
                                                run.now(),
                                                c.checked,
                                                at[0],
                                                at[1],
                                                by.as_ref()
                                                    .map(|k| format!(", {}", fo4_scene::timeline::key_text(k)))
                                                    .unwrap_or_default()
                                            );
                                            avoid.push(at);
                                            if avoid.len() > ROUTE_AVOID_KEPT {
                                                avoid.remove(0);
                                            }
                                            if fo4_play::route::refused_kept(store, by.as_ref()) {
                                                refused.remember(&ask.space, at);
                                            }
                                            *retries += 1;
                                            let q = fo4_play::route::Ask {
                                                avoid: with_session(
                                                    refused, &ask.space, &still, avoid,
                                                ),
                                                ..ask
                                            };
                                            r.ask(q.clone());
                                            *asked = Some(q);
                                            *way_check = Some(c);
                                            *way_walk = None;
                                        }
                                        _ => *way_check = Some(c),
                                    }
                                }
                                // Another goal or space: the refused places
                                // were of the ways to the one before.
                                if asked.as_ref().is_some_and(|q| {
                                    q.space != space || ground(q.to, to) > ROUTE_SAME_GOAL
                                }) {
                                    avoid.clear();
                                }
                                // A block met again (since the fifty-second
                                // round): a new way from the feet with the
                                // held place refused for the session.
                                blocked_again.forget(feet, seen_t);
                                if blocked_again.again.is_none() {
                                    *again_asked = None;
                                }
                                // The person's holds only: not those of a
                                // later start's recorded seek.
                                let again = blocked_again.met(
                                    seen_held
                                        .filter(|_| from_at.is_none_or(|at| seen_t >= at))
                                        .map(|h| (h.since, h.at)),
                                    seen_t,
                                    crate::hud::HELD_SECONDS,
                                    asked.as_ref().map(|q| q.from),
                                );
                                if let Some(at) = again {
                                    println!(
                                        "play: objective route at {:.3} s of the run: blocked again at {:.0},{:.0},{:.0} (walker {seen_t:.3} s): a new way asked with it refused",
                                        run.now(),
                                        at[0],
                                        at[1],
                                        at[2]
                                    );
                                    refused.remember(&space, at);
                                    *way = None;
                                    *way_check = None;
                                    *way_walk = None;
                                    *hold_said = None;
                                }
                                let none = matches!(way.as_ref(), Some((_, Err(_))));
                                // Held long: one hold, or holds at one place
                                // over steps back (a person pushing again).
                                let held_long = match self.walker.place() {
                                    Some((_, _, t)) => {
                                        tally.update(self.walker.held().map(|h| h.at), t)
                                            > ROUTE_RENEW_HELD
                                    }
                                    None => false,
                                };
                                let renew = again.is_some()
                                    || route_renew(
                                        asked.as_ref().map(|q| (&q.space, q.from, q.to)),
                                        none,
                                        held_long,
                                        &space,
                                        to,
                                        feet,
                                    );
                                if again.is_some() {
                                    *again_asked = Some(feet);
                                }
                                if renew {
                                    tally.clear();
                                    *retries = 0;
                                    tried.clear();
                                    // Each request searches round its own
                                    // refused places (since the fortieth
                                    // round: kept across requests they led
                                    // the 38th A's way 19,582 units back).
                                    avoid.clear();
                                    let q = fo4_play::route::Ask {
                                        space: space.clone(),
                                        from: feet,
                                        to,
                                        avoid: with_session(refused, &space, &still, avoid),
                                        wet: if *dry {
                                            fo4_play::route::WATER_WEIGHT
                                        } else {
                                            1.0
                                        },
                                        off_road: if *roads {
                                            fo4_play::route::OFF_ROAD_WEIGHT
                                        } else {
                                            1.0
                                        },
                                        ahead: None,
                                        after_return: false,
                                    };
                                    r.ask(q.clone());
                                    *asked = Some(q);
                                }
                            }
                            laps.lap("route");
                            // A next turn the person walked past is cut
                            // when a copy walks on to the turn after it
                            // (`play_turn_passed_cut_v1`, since the
                            // fifty-sixth round); the shown way's check
                            // stays as it was.
                            if let (Some(h), Some((q, Ok(w)))) = (heading, way.as_mut()) {
                                let next = fo4_play::route::next_turn(&w.points, feet);
                                let tried = passed.is_some_and(|(at, f)| {
                                    next.is_some_and(|n| n.at == at) && ground(f, feet) < 16.0
                                });
                                if q.space == space && !tried {
                                    match self.walker.cut_passed_turn(&w.points, feet, h) {
                                        Some(cut) => {
                                            println!(
                                                "play: objective route at {:.3} s of the run: the next turn walked past at {:.0},{:.0}: the way cut to the turn after it",
                                                run.now(),
                                                feet[0],
                                                feet[1]
                                            );
                                            w.points = cut;
                                            *way_walk = None;
                                            *passed = None;
                                        }
                                        None => *passed = next.map(|n| (n.at, feet)),
                                    }
                                }
                            }
                            laps.lap("turn passed");
                            let answer = way.as_ref().filter(|(q, _)| {
                                q.space == space && ground(q.to, to) <= ROUTE_SAME_GOAL
                            });
                            // Where the shown way's check was held near
                            // enough to be said, a walk round the place
                            // looks for room on either side (once).
                            if let (Some((_, Ok(w))), Some(c)) = (answer, way_check.as_mut()) {
                                if let (Some((at, _, _)), None) = (c.refused.clone(), c.room) {
                                    if fo4_play::route::along(&w.points, feet, at)
                                        <= HOLD_SAID_WITHIN
                                    {
                                        let first = room_first(&w.points, at, c.wall);
                                        let room = self.walker.room_beside(&w.points, at, first);
                                        println!(
                                            "play: objective route at {:.3} s of the run: the hold {:.0} units on at {:.0},{:.0} (feet {:.0},{:.0}{}): room {room:?}",
                                            run.now(),
                                            fo4_play::route::along(&w.points, feet, at),
                                            at[0],
                                            at[1],
                                            feet[0],
                                            feet[1],
                                            c.refused
                                                .as_ref()
                                                .and_then(|r| r.2.as_ref())
                                                .map(|k| format!(", {}", fo4_scene::timeline::key_text(k)))
                                                .unwrap_or_default()
                                        );
                                        c.room = Some(room);
                                    }
                                }
                            }
                            laps.lap("room");
                            let check = answer.and(way_check.as_ref());
                            let kept = hold_kept(hold_said, &space, feet, answer, check);
                            let said = kept.as_ref().or(check);
                            let door = said
                                .and_then(|c| c.refused.as_ref())
                                .and_then(|r| r.2.as_ref())
                                .is_some_and(|k| {
                                    let shut = self
                                        .walker
                                        .held_door_states()
                                        .get(&fo4_scene::timeline::norm(k))
                                        .copied();
                                    let kind = fo4_vm::bind::base_of(store, k, &b)
                                        .ok()
                                        .flatten()
                                        .and_then(|base| store.signature(&base));
                                    hold_is_door(kind, shut)
                                });
                            // The drop words about the next turn and a
                            // later start's opening (since the
                            // forty-eighth round).
                            if !matches!(answer.map(|w| &w.1), Some(Ok(_))) {
                                edges.clear();
                            }
                            let opening = from_at.is_some_and(|at| seen_t >= at)
                                && opening.stands(feet, heading);
                            let walker = &self.walker;
                            // `play_drop_literal_walk_v1` (since the
                            // fifty-ninth round).
                            edges.set_literal(walker.options().drop_literal);
                            edges.set_world(walker.walks_token());
                            let now = run.now();
                            let changed = *way_changed;
                            aim.map(|x| {
                                let l = fo4_play::words::route_line_opening(
                                    feet,
                                    heading,
                                    &x,
                                    answer.map(|w| &w.1),
                                    said,
                                    door,
                                    opening,
                                    |h, at, last| {
                                        // Bounded since W3: the walks
                                        // are walked on a few ticks a
                                        // slice and their answers kept.
                                        edges.get_within(feet, h, at, last, |f, hh, u| {
                                            aid_walk_on(walker, fall_walks, (f, hh, u), slice_began)
                                        })
                                    },
                                );
                                fo4_play::words::aid_words(
                                    l,
                                    walker.options(),
                                    feet,
                                    heading,
                                    answer.and_then(|w| w.1.as_ref().ok()),
                                    changed,
                                    now,
                                )
                            })
                        }
                        _ => aim.map(|x| aim_line(feet, heading, &x)),
                    }
                }
                _ => None,
            };
            a.laps.lap("words");
            let line = if latest {
                line.and_then(|l| latest_line(&l))
            } else {
                line
            };
            // The guided way's words (since the forty-ninth round).
            let line = match (a.guide.as_ref(), feet) {
                (Some(g), Some(f)) if from_at.is_none_or(|at| seen_t >= at) => {
                    line.map(|l| g.line(f, &l))
                }
                _ => line,
            };
            // No objective to point at (or at its target with no act
            // named): the distance a registration of the run waits for,
            // before the latest quest's acts.
            let line = match (feet, space.clone()) {
                (Some(feet), Some(space))
                    if a.distance
                        && (latest
                            || line.as_deref().is_none_or(|l| l.starts_with(HERE_NO_ACT))) =>
                {
                    let store = run.store;
                    let b = fo4_core::Budget::new(store.limits.max_memory);
                    let cells = a
                        .cells
                        .get_or_insert_with(|| fo4_vm::track::Cells::read(store));
                    let places = &mut a.places;
                    let regs = fo4_play::step::registrations(&run.vm.world);
                    let waited = fo4_play::step::waited(&regs, &space, |k| {
                        places
                            .entry(k.clone())
                            .or_insert_with(|| {
                                fo4_play::objective::place_of(store, cells, k, &b).ok()
                            })
                            .clone()
                    });
                    let report = format!(
                        "{} registrations, {} with the player not raised; waited {}",
                        regs.len(),
                        regs.iter().filter(|r| r.player && !r.fired).count(),
                        match &waited {
                            Some(w) => format!(
                                "{} within {:.0} at {:.0},{:.0},{:.0}",
                                fo4_scene::timeline::key_text(&w.reference),
                                w.within,
                                w.at[0],
                                w.at[1],
                                w.at[2]
                            ),
                            None => "none".into(),
                        }
                    );
                    if a.distance_said != report {
                        println!(
                            "play: objective distance at {:.3} s of the run: {report}",
                            run.now()
                        );
                        a.distance_said = report;
                    }
                    waited.and_then(|w| step_line(feet, heading, &w)).or(line)
                }
                _ => line,
            };
            a.laps.lap("distance");
            // Where the walker, held, gets past what holds it (since the
            // forty-fifth round), with the way shown in this space.
            let go = match (feet, space.as_ref()) {
                (Some(feet), Some(space)) => {
                    let points = a
                        .way
                        .as_ref()
                        .filter(|(q, _)| &q.space == space)
                        .and_then(|(_, w)| w.as_ref().ok())
                        .map(|w| w.points.clone());
                    let walker = &self.walker;
                    let round_look = &mut a.round_look;
                    // The hold and the second the window shows (the run's
                    // own second stands at its last event); a hold let go
                    // whose cue the window still says is answered too
                    // (since the fifty-seventh round).
                    let mut asked = None;
                    let go = fo4_play::words::go_round_answered(
                        &mut a.go_round,
                        seen_held,
                        held_last,
                        feet,
                        heading,
                        seen_t,
                        {
                            // `--play-held-answer-early` (since the
                            // sixtieth round).
                            let (h, linger, across) = crate::hud::HELD_REACH;
                            let o = walker.options();
                            (
                                fo4_play::words::answer_held_seconds(
                                    h,
                                    o.slice,
                                    o.held_answer_early,
                                ),
                                linger,
                                across,
                            )
                        },
                        |hold, f, d, prefer, no_back| {
                            // Walked a few ticks a slice and kept (since
                            // W2d): no answer while its walks go on.
                            let g = round_look
                                .ask(
                                    walker,
                                    fo4_play::walker::GoRoundAsk {
                                        held: hold,
                                        feet: f,
                                        forward: d,
                                        prefer,
                                        way: points.clone(),
                                        no_back,
                                    },
                                    slice_began,
                                )
                                .flatten();
                            asked = Some((hold, f, g));
                            g
                        },
                    );
                    // Each way round found is logged (measurement only,
                    // since the fifty-eighth round: what the window
                    // answered a hold with, read beside its pictures).
                    if asked.is_none()
                        && (seen_held.is_some() || held_last.is_some_and(|l| seen_t - l.1 < 1.0))
                    {
                        // A hold at this slice not answered (measurement
                        // only, since the fifty-eighth round).
                        println!(
                            "play: way round at {:.3} s of the run: not asked; standing {}, last {}",
                            seen_t,
                            seen_held.map_or("-".to_string(), |h| format!("since {:.3} source {:?}", h.since, h.source)),
                            held_last.map_or("-".to_string(), |(h, at, _)| format!("since {:.3} seen {:.3} source {:?}", h.since, at, h.source)),
                        );
                    }
                    if let Some((hold, f, g)) = asked {
                        println!(
                            "play: way round at {:.3} s of the run: hold since {} by source {}, standing {}, feet {:.0},{:.0}: {}",
                            seen_t,
                            hold.map_or("-".to_string(), |h| format!("{:.3}", h.since)),
                            hold.and_then(|h| h.source)
                                .map_or("-".to_string(), |x| x.to_string()),
                            seen_held.is_some(),
                            f[0],
                            f[1],
                            match g {
                                Some(g) => g.words(),
                                // Since W2d: its walks go on next slice.
                                None if a.round_look.pending => "its walks go on".to_string(),
                                None => "none".to_string(),
                            }
                        );
                    }
                    // A block met again: once its new way is answered, that
                    // way's first instruction, or that there is none (since
                    // the fifty-second round).
                    let answered = a.again_asked.is_some_and(|f| {
                        a.way
                            .as_ref()
                            .is_some_and(|(q, _)| q.from == f && &q.space == space)
                    });
                    match a.blocked_again.again {
                        Some((_, _, back)) if answered => {
                            Some(fo4_play::words::blocked_again_words(
                                line.as_deref(),
                                (feet[0] - back[0]).hypot(feet[1] - back[1]),
                            ))
                        }
                        _ => go,
                    }
                }
                _ => None,
            };
            a.laps.lap("way round");
            if let Ok(mut s) = self.seen.lock() {
                s.objective_aim = line;
                s.go_round = go;
            }
        }

        /// The first subtitle the viewport shows that it did not show when
        /// the pending activation was read.
        fn new_text(&self, p: &PendingConfirm) -> Option<String> {
            self.link
                .texts()
                .iter()
                .find(|t| !p.texts.contains(t))
                .cloned()
        }

        /// A pending activation's confirmation as it stands now.
        fn confirm_words(
            &self,
            run: &View<'_, '_>,
            p: &PendingConfirm,
            now: (usize, usize, usize),
            doors: &BTreeMap<FormKey, bool>,
        ) -> String {
            let Some(k) = &p.target else {
                return "nothing to use".to_string();
            };
            let n = fo4_scene::timeline::norm(k);
            let pose = |m: &BTreeMap<FormKey, bool>| m.get(&n).map(|c| !c);
            let door = confirm_door(pose(&p.doors), pose(doors));
            let used = confirm_used(self.opens.contains(&n), p.kept, p.before, now);
            let activated = activated_by_scripts(run, k, p.before.0, now.0);
            let text = self.new_text(p);
            confirm_text(door, used, activated.as_deref(), text.as_deref())
        }
    }

    impl Driver for Paced {
        fn next(&mut self, run: &View<'_, '_>) -> Next {
            if let Some((t, walk)) = self.started.take() {
                println!("{}", start_line(walk, t.elapsed().as_secs_f64()));
            }
            // Measurement only: the window's own part of a slice on the
            // run's thread, said when it stands the play clock.
            let mut phases: Vec<(&'static str, f64)> = Vec::new();
            let mut lap = std::time::Instant::now();
            let mut mark = |phases: &mut Vec<(&'static str, f64)>, name: &'static str| {
                phases.push((name, lap.elapsed().as_secs_f64()));
                lap = std::time::Instant::now();
            };
            // `--play-from`: while the run goes to the second, the window
            // draws only its preparing line; what only the window reads
            // (the cast's timeline, the aim, the objective aid) waits for
            // the second (since the forty-first round; the run's own
            // outputs are the same), judged by the input's clock since the
            // forty-second round ([`seek_waits`]).
            let seeking = seek_waits(self.seek.as_ref().map(|k| k.until), run.now(), self.clock);
            if let Some(k) = self.seek.as_mut().filter(|k| !seeking && !k.aid) {
                k.aid = true;
                println!(
                    "play: --play-from {:.3}: the window's aid starts with the input at {:.3} s (the run's last event at {:.3} s)",
                    k.until,
                    self.clock,
                    run.now()
                );
            }
            if !seeking {
                self.publish_timeline(run);
            }
            mark(&mut phases, "timeline");
            if !seeking {
                self.publish_aim(run);
            }
            mark(&mut phases, "aim");
            self.publish_confirm(run);
            mark(&mut phases, "confirm");
            self.publish_cue(run);
            mark(&mut phases, "cue");
            if let Some(a) = self.aim.as_mut() {
                a.laps.parts.clear();
            }
            if !seeking {
                self.publish_objective_aim(run);
            }
            mark(&mut phases, "objective aid");
            let own: f64 = phases.iter().map(|p| p.1).sum();
            if own > fo4_play::walker::SLOW_SLICE {
                eprintln!(
                    "play: slow slice at {:.3} s: the window's status {own:.2} s ({})",
                    run.now(),
                    fo4_play::walker::phases_line(&phases)
                );
                // The objective aid's own parts (measurement only).
                if let Some(a) = self.aim.as_ref().filter(|a| !a.laps.parts.is_empty()) {
                    eprintln!(
                        "play: objective aid parts at {:.3} s: {}",
                        run.now(),
                        fo4_play::walker::phases_line(&a.laps.parts)
                    );
                }
            }
            let walked = std::time::Instant::now();
            let mut n = self.walker.next(run);
            if let (Some(k), Next::Slice(s)) = (self.seek.as_mut(), &n) {
                // Said at the slice that reaches the second (the clock may
                // then stand there for the person's first key).
                k.add(s.until, &phases, walked.elapsed().as_secs_f64());
            }
            // What kind of thing holds the walker (`--play-held-cue`).
            if self.walker.held().is_some() {
                let b = fo4_core::Budget::new(1 << 20);
                let kind = self
                    .walker
                    .held_reference()
                    .and_then(|k| fo4_vm::bind::base_of(run.store, &k, &b).ok().flatten())
                    .and_then(|base| run.store.signature(&base));
                let fixed = self.walker.held_fixed();
                if let Ok(mut s) = self.seen.lock() {
                    s.held_kind = kind;
                    s.held_fixed = fixed;
                }
            }
            self.publish_start();
            if let Next::Slice(s) = &n {
                self.clock = self.clock.max(s.until);
                if !self.gate.wait(s.until) {
                    n = Next::Stop;
                }
            }
            self.publish(&n);
            let _ = self.feed.send(match n {
                Next::Slice(s) => ToRun::Slice(s),
                Next::Finish => ToRun::Finish,
                Next::Stop => ToRun::Stop,
            });
            self.link.next(run)
        }

        /// The input ended (since W2e): the objective aid's waits are
        /// read no more, so their rows' process, if it still builds, stops
        /// rather than going on through the run's saving. Since W2f it is
        /// first given up to [`WAITS_END_WAIT_SECONDS`] to end, for its
        /// table at the saving ([`Driver::setters_table`]).
        fn ended(&mut self, _run: &View<'_, '_>) {
            if let Some(a) = self.aim.as_mut() {
                a.waits_started = true;
                a.hurry.store(true, std::sync::atomic::Ordering::SeqCst);
                if a.waiter.is_some() {
                    let began = std::time::Instant::now();
                    let ready = loop {
                        if a.setters.lock().map(|s| s.is_some()).unwrap_or(true) {
                            break true;
                        }
                        if began.elapsed().as_secs_f64() >= WAITS_END_WAIT_SECONDS {
                            break false;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(STOP_POLL_MS));
                    };
                    println!(
                        "play: objective waits: the input ended; the rows' process {} after {:.2} s",
                        if ready { "had ended" } else { "is stopped" },
                        began.elapsed().as_secs_f64()
                    );
                }
                a.waiter = None;
            }
        }

        /// The rows' process's table for the run's saving (since W2f),
        /// when it built the one the saving asks for.
        fn setters_table(&mut self, story: bool, outer: bool) -> Option<fo4_vm::setters::Table> {
            let a = self.aim.as_mut()?;
            if (story, outer)
                != (
                    fo4_play::waits::SETTERS_STORY,
                    fo4_play::waits::SETTERS_OUTER,
                )
            {
                return None;
            }
            let text = a.setters.lock().ok()?.take();
            let began = std::time::Instant::now();
            let (got, source) = match text {
                Some(text) => (
                    text.and_then(|t| fo4_vm::setters::parse_const_setters(&t)),
                    "the rows' process",
                ),
                None if a.waits => {
                    // A short leg can end before the waits worker is
                    // scheduled. The saved table is still available.
                    let exe = waits_rows_exe().ok()?;
                    rows_kept_path(&exe)?;
                    let manifest =
                        fo4_core::Manifest::load(std::path::Path::new(&a.manifest)).ok()?;
                    let text = read_kept_rows(&exe, &a.manifest, &manifest)?;
                    let (_, setters) = split_rows_output(&text);
                    (
                        fo4_vm::setters::parse_const_setters(setters?),
                        "the kept rows file",
                    )
                }
                None => return None,
            };
            match got {
                Ok(t) => {
                    eprintln!(
                        "play: saving: part: the stage-setter table read from {source} ({} setters) in {:.2} s",
                        t.setters.len(),
                        began.elapsed().as_secs_f64()
                    );
                    Some(t)
                }
                Err(e) => {
                    eprintln!("play: saving: no table from the rows' process ({e}); built here");
                    None
                }
            }
        }
    }

    /// The person's commands as the walker takes them (`--play-keys`): it
    /// waits on the window's clock ([`Gate::take_until`]), shows the
    /// window where the walker stands at each wait (each tick, so the
    /// camera follows the walk smoothly) and writes each command it takes
    /// to the record (`--play-record`) as it arrives.
    struct Person {
        gate: Arc<Gate>,
        seen: Arc<Mutex<Seen>>,
        log: Rc<RefCell<fo4_play::walker::Log>>,
        record: Option<std::fs::File>,
        received: u64,
        /// `--play-keys-after`: the recorded commands still to give before
        /// the person's own ([`after_events`]).
        prefix: std::collections::VecDeque<fo4_play::input::Event>,
        /// The last second the walker was let know every command up to,
        /// and whether an `end` (Escape) was given.
        horizon: f64,
        ended: bool,
    }

    impl Person {
        /// The window stopped the run without Escape (its graphics device
        /// lost, the window closed): the record ends with `closed` at the
        /// last second the walker knew, so `play_run` with it stops where
        /// this run stopped (`fo4_play::input`, `closed`).
        fn close_record(&mut self) {
            let Some(mut f) = self.record.take() else {
                return;
            };
            if self.ended || !self.horizon.is_finite() {
                return;
            }
            let why = crate::gpu::renderer_lost().unwrap_or("the window closed");
            use std::io::Write as _;
            if let Err(x) = writeln!(
                f,
                "# the window stopped the run without Escape ({why}): no command after this second\n{} closed",
                self.horizon
            )
            .and_then(|()| f.flush())
            {
                eprintln!("play: --play-record: {x}");
            }
        }
    }

    /// `--play-keys-after FILE --play-from SECONDS`: the recorded input's
    /// commands up to that second, its end left out, and a release at that
    /// second of each movement key the record still holds there (the
    /// person goes on from there with nothing held).
    pub fn after_events(script: &fo4_play::input::Script, at: f64) -> Vec<fo4_play::input::Event> {
        use fo4_play::input::{Command, Event};
        let mut out: Vec<Event> = script
            .events
            .iter()
            .filter(|e| e.t <= at && !matches!(e.command, Command::End))
            .cloned()
            .collect();
        let mut held: Vec<fo4_play::input::Key> = Vec::new();
        for e in &out {
            if let Command::Key(k, down) = e.command {
                held.retain(|h| *h != k);
                if down {
                    held.push(k);
                }
            }
        }
        out.extend(held.into_iter().map(|k| Event {
            t: at,
            command: Command::Key(k, false),
        }));
        out
    }

    /// The heading and pitch (degrees) the last `face` and `pitch`
    /// commands of `events` leave: where the window looks when the person
    /// takes over (`None` without a `face`).
    pub fn after_look(events: &[fo4_play::input::Event]) -> Option<(f64, f64)> {
        use fo4_play::input::Command;
        let heading = events.iter().rev().find_map(|e| match e.command {
            Command::Face(h) => Some(h),
            _ => None,
        })?;
        let pitch = events
            .iter()
            .rev()
            .find_map(|e| match e.command {
                Command::Pitch(p) => Some(p),
                _ => None,
            })
            .unwrap_or(0.0);
        Some((heading, pitch))
    }

    impl fo4_play::walker::Arrivals for Person {
        fn wait(
            &mut self,
            until: f64,
            at: f64,
            feet: Option<[f64; 3]>,
        ) -> Option<(Vec<fo4_play::input::Event>, f64)> {
            if let (Ok(mut s), Some(f)) = (self.seen.lock(), feet) {
                if s.space.is_none() {
                    s.space = self.log.borrow().start.as_ref().map(|x| x.0.space.clone());
                }
                s.feet = Some(f);
                s.t = s.t.max(at);
            }
            let Some((person, horizon)) = self.gate.take_until(until) else {
                self.close_record();
                return None;
            };
            // The recorded commands first, as far as the horizon goes.
            let mut events = Vec::new();
            while self.prefix.front().is_some_and(|e| e.t <= horizon) {
                events.extend(self.prefix.pop_front());
            }
            events.extend(person);
            if let Some(f) = self.record.as_mut() {
                use std::io::Write as _;
                for e in &events {
                    if let Err(x) = writeln!(f, "{e}").and_then(|()| f.flush()) {
                        eprintln!("play: --play-record: {x}");
                        self.record = None;
                        break;
                    }
                }
            }
            self.received += events.len() as u64;
            self.ended |= events
                .iter()
                .any(|e| e.command == fo4_play::input::Command::End);
            self.horizon = horizon;
            Some((events, horizon))
        }

        /// The named platforms at the tick the feet stand at
        /// (`fo4_play::walker::Arrivals::platforms`): the window draws the
        /// moving parts and the actors riding them with the walker's feet
        /// of the same tick (the 22nd session saw riders 50 units off the
        /// walker's feet between slices of the ride down).
        fn platforms(&mut self, platforms: Vec<fo4_play::elevator::Platform>) {
            if let Ok(mut s) = self.seen.lock() {
                s.platforms = platforms;
            }
        }

        /// The walker's hold at the tick the feet stand at
        /// (`--play-held-cue`).
        fn held(&mut self, held: Option<fo4_play::walker::Held>) {
            if let Ok(mut s) = self.seen.lock() {
                s.held = held;
                s.note_held();
            }
        }
    }

    impl Drop for Person {
        fn drop(&mut self) {
            println!(
                "play: person: {} commands taken by the walker",
                self.received
            );
        }
    }

    type E = Box<dyn std::error::Error>;

    /// The scripted run on its own thread: the walking world built about
    /// the track's first point and the walker driven by the input file, as
    /// `play_run` builds them; `play.txt` and `play-track.txt` written to
    /// the run's output folder at its end, headed by `measured` (the
    /// measured preset's lines) and the jump's lines as every output is.
    #[allow(clippy::too_many_arguments)]
    fn scripted_run(
        manifest: &str,
        input: &crate::cli::Input,
        data: &str,
        out: &str,
        switches: &crate::play_switches::Switches,
        args: Vec<String>,
        measured: Option<Vec<String>>,
        track: &fo4_vm::track::Track,
        gate: Arc<Gate>,
        seen: Arc<Mutex<Seen>>,
        status: Sender<Status>,
        with_timeline: bool,
    ) -> Result<BTreeMap<String, u64>, E> {
        use fo4_core::Manifest;
        let started = std::time::Instant::now();
        let script = match input {
            crate::cli::Input::Script(file) => {
                fo4_play::input::Script::parse(&std::fs::read_to_string(file)?)?
            }
            crate::cli::Input::Keys(_) => fo4_play::input::Script::default(),
        };
        // `--play-record FILE`: opened before the run starts (an output
        // under ./build, never inside the game's folder).
        let record = match input {
            crate::cli::Input::Keys(crate::cli::Keys {
                record: Some(file), ..
            }) => {
                let mut f = crate::load::output_file(file, Some(std::path::Path::new(data)))?;
                let command: Vec<String> = std::env::args().collect();
                let header = format!(
                    "# the commands the walker received from fo4-view --play-keys, as they arrived (spec/play.md, The person's input)\n# play_run with this file, the same play options (--play-stand among them) and the same new-game switches gives the same run\n# window: {}\n",
                    command.join(" ")
                );
                std::io::Write::write_all(&mut f, header.as_bytes())?;
                Some(f)
            }
            _ => None,
        };
        let m = Manifest::load(std::path::Path::new(manifest))?;
        // The records and archive index the run then takes (one for every
        // thread, `fo4_plugin::shared`), held until the run ends.
        let opened = fo4_plugin::shared::open(&m)?;
        let (store, vfs) = (&*opened.store, &*opened.vfs);
        let built = switches.build_world(&m, store, vfs, track)?;
        if let Ok(mut s) = seen.lock() {
            s.cell = Some(built.cell.clone());
        }
        let mut report = String::new();
        let mut walker = switches.walker(built, script, &mut report)?;
        // The cell a walking world is being built about goes to the window
        // as the build starts, so it loads the cell's drawing meanwhile.
        let told = seen.clone();
        walker = walker.with_on_load(Box::new(move |cell| {
            if let Ok(mut s) = told.lock() {
                match cell {
                    Some(c) => {
                        s.building = true;
                        s.next_cell = Some(c.clone());
                    }
                    None => {
                        s.building = false;
                        if let Some(c) = s.next_cell.take() {
                            s.cell = Some(c);
                        }
                    }
                }
            }
        }));
        // The world beyond a ride's load door asked ahead goes to the
        // window, which draws that cell ahead (since W2d).
        let told = seen.clone();
        walker = walker.with_on_ahead(Box::new(move |space, square, t| {
            if let Ok(mut s) = told.lock() {
                let from = s.space.clone();
                s.draw_ahead = Some((space.clone(), square, t, from));
            }
        }));
        // `--play-held-answer-early` (since the sixtieth round): the way
        // round answered one slice before the held cue comes up.
        if let Ok(mut s) = seen.lock() {
            let o = walker.options();
            s.held_answer = Some(fo4_play::words::answer_held_seconds(
                crate::hud::HELD_SECONDS,
                o.slice,
                o.held_answer_early,
            ));
        }
        let log = walker.log.clone();
        let keys = matches!(input, crate::cli::Input::Keys(_));
        if keys {
            walker = walker.with_arrivals(Box::new(Person {
                gate: gate.clone(),
                seen: seen.clone(),
                log: log.clone(),
                record,
                received: 0,
                horizon: f64::NEG_INFINITY,
                ended: false,
                prefix: match input {
                    crate::cli::Input::Keys(crate::cli::Keys { after: Some(a), .. }) => {
                        after_events(
                            &fo4_play::input::Script::parse(&std::fs::read_to_string(&a.0)?)?,
                            a.1,
                        )
                        .into()
                    }
                    _ => Default::default(),
                },
            }))?;
        }
        let (feed, from_walker) = channel();
        let mut paced = Paced {
            walker,
            log: log.clone(),
            gate,
            seen,
            link: link::Link::new(from_walker, status),
            feed,
            read: (0, 0, 0),
            timeline: with_timeline.then(TimelineRead::default),
            keys: keys.then(BTreeMap::new),
            labels: BTreeMap::new(),
            confirm: (0, (0, 0, 0), 0),
            confirm_doors: BTreeMap::new(),
            pending: None,
            progress: (0, 0.0),
            objectives: BTreeMap::new(),
            not_counted: BTreeSet::new(),
            counted: (0.0, BTreeMap::new()),
            persons_at: None,
            scripted: (0, BTreeSet::new()),
            use_why: String::new(),
            cue_look: CueLook::default(),
            stall_said: -1.0,
            clock: 0.0,
            seek: match input {
                crate::cli::Input::Keys(crate::cli::Keys { after: Some(a), .. }) => {
                    Some(SeekCost::new(a.1))
                }
                _ => None,
            },
            aim: switches.objective_aim.then(|| ObjectiveAim {
                route: switches.objective_route,
                dry: switches.objective_route_dry,
                waits_latest: switches.objective_waits_latest,
                waits_scene_lines: switches.objective_waits_scene_lines,
                roads: switches.objective_route_roads,
                waits: switches.objective_waits,
                conditions: switches.objective_target_conditions,
                distance: switches.objective_distance,
                guide: (!switches.guide.is_empty())
                    .then(|| fo4_play::words::Guide::new(switches.guide.clone())),
                manifest: manifest.to_string(),
                ..ObjectiveAim::default()
            }),
            opens: switches
                .opens
                .iter()
                .map(fo4_scene::timeline::norm)
                .collect(),
            started: None,
        };
        let prepared = started.elapsed().as_secs_f64();
        paced.started = Some((started, prepared));
        let timeline = fo4_play::situation::timeline_of(&args);
        let given = fo4_play::situation::Given::of(&args);
        let leave = leave_at_close();
        let (driver, counts) = fo4_play::new_game_with(
            args,
            Some(Box::new(paced)),
            fo4_play::Options {
                leave_to_exit: leave,
                ..switches.run_options()
            },
        )?;
        // Measurement only (since W2d): where the window's saving goes;
        // since W2e the window's own driver too (the walker, its worlds,
        // the aid and the threads it joins). Since W2h left to the
        // process's exit with [`leave_at_close`]: the rows' process was
        // ended at the input's end (`Driver::ended`), and nothing of the
        // driver writes an output.
        let dropping = std::time::Instant::now();
        let how = if leave {
            std::mem::forget(driver);
            "left to the process's exit"
        } else {
            drop(driver);
            "dropped"
        };
        eprintln!(
            "play: saving: part: the window's walker, aid and their threads {how} in {:.2} s",
            dropping.elapsed().as_secs_f64()
        );
        let ended = std::time::Instant::now();
        drop(opened);
        let dropped = ended.elapsed().as_secs_f64();
        let _ = writeln!(
            report,
            "seconds: walk world {prepared:.2}, run {:.2} (paced by the window's clock)",
            started.elapsed().as_secs_f64() - prepared
        );
        for (k, v) in &counts {
            let _ = writeln!(report, "{k}\t{v}");
        }
        let l = log.borrow();
        fo4_play::report::walker(&l, &mut report);
        let points = fo4_play::report::track_points(track, &l);
        // Every output of a run under the measured preset and of a jumped
        // run says so, headed as `play_run`'s are (W2: the window's
        // `play.txt` and `play-track.txt` lacked the MEASURED lines).
        fo4_play::report::write(
            std::path::Path::new(out),
            Some(&fo4_play::report::track_text(&points)),
            &report,
            timeline.as_deref(),
            measured.as_deref(),
            switches.situation.as_ref().map(|s| (s, given)),
        )?;
        eprintln!(
            "play: saving: the records and archives dropped in {dropped:.2} s, the window's report written in {:.2} s",
            ended.elapsed().as_secs_f64() - dropped
        );
        Ok(counts)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// The kept assets are dropped only before a load whose squares
        /// meet none of the drawn cell's (round 50: the `--play-from`
        /// hand-over held the first cell's assets through the new cell's
        /// load and upload).
        #[test]
        fn kept_assets_go_only_where_no_square_is_shared() {
            assert_eq!(squares_meet(Some([0, 0]), Some([2, -2]), 1), Some(true));
            assert_eq!(squares_meet(Some([0, 0]), Some([3, 0]), 1), Some(false));
            assert_eq!(squares_meet(Some([5, 5]), Some([0, 1]), 1), Some(false));
            assert_eq!(squares_meet(Some([0, 0]), Some([4, 4]), 2), Some(true));
            assert_eq!(squares_meet(None, Some([0, 0]), 1), None);
            assert_eq!(
                squares_meet(Some([i32::MIN, 0]), Some([i32::MAX, 0]), 3),
                Some(false)
            );
        }

        /// Measurement only, with the game data (outputs outside git): the
        /// scripted play window's exposure per view at given views of one
        /// cell loaded as the window loads it. `FO4_VIEW_EXPOSURE` names a
        /// local list: `args FILE` (the window's argument files, in order),
        /// `cell KEY` and per view `view EX,EY,EZ LX,LY,LZ`. Prints the
        /// exposure measured on every face as loaded, then with the draws
        /// the window hides at load left out (the references the live world
        /// starts absent, the held doors' draws), then also without the
        /// named platforms' skinned draws (which the window skins again by
        /// the parts' places in the run), and the references and draws
        /// whose faces the eye meets most in the first, and how many of the
        /// points seen no placed light reaches.
        #[test]
        #[ignore = "needs the game data and a local list named by FO4_VIEW_EXPOSURE (measurement only)"]
        fn measure_the_view_exposure() {
            let list = std::env::var("FO4_VIEW_EXPOSURE").expect("FO4_VIEW_EXPOSURE");
            let text = std::fs::read_to_string(&list).unwrap();
            let point = |x: &str| -> [f64; 3] {
                let v: Vec<f64> = x.split(',').map(|v| v.parse().unwrap()).collect();
                [v[0], v[1], v[2]]
            };
            let (mut args, mut cell, mut views) = (Vec::new(), None, Vec::new());
            for line in text.lines() {
                let w: Vec<&str> = line.split_whitespace().collect();
                match w.as_slice() {
                    ["args", f] => args.extend(["--args".to_string(), f.to_string()]),
                    ["cell", c] => cell = Some(c.to_string()),
                    ["view", e, l] => views.push((point(e), point(l))),
                    _ => {}
                }
            }
            let args = crate::cli::expand_args(&args, &|f| {
                std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))
            })
            .unwrap();
            let crate::cli::Command::Window { scene: mut s, .. } =
                crate::cli::parse(&args).unwrap()
            else {
                panic!("not the window's arguments")
            };
            s.cell = cell.expect("cell KEY");
            let (gpu, _, loaded) = crate::load_scene(&s, true, true).unwrap();
            let mut v = gpu.view_exposure.clone().expect("--exposure-eye per view");
            let crate::scene::Seen::Faces(faces) = v.triangles.clone() else {
                panic!("--exposure-eye-visible")
            };
            let draws = v.face_draws.clone();
            let tag_of: BTreeMap<usize, u32> = gpu
                .draws
                .iter()
                .zip(&gpu.instances)
                .map(|(d, i)| (*d, i.tag))
                .collect();
            let live = loaded.live.as_ref().expect("--play-live-world");
            let absent: BTreeSet<&FormKey> = live
                .info
                .iter()
                .filter(|(_, i)| i.piece != 0)
                .map(|(k, _)| k)
                .collect();
            let door_draws: BTreeSet<usize> = loaded.doors.iter().map(|d| d.0).collect();
            let mut hidden = crate::scene::DrawnNow::default();
            for (d, tag) in &tag_of {
                let gone = live
                    .tags
                    .get(tag)
                    .is_some_and(|k| absent.contains(&fo4_scene::timeline::norm(k)));
                if gone || door_draws.contains(d) {
                    hidden.hidden.insert(*d as u32);
                }
            }
            println!(
                "measure: {} faces, {} draws hidden at load ({} of held doors)",
                faces.len(),
                hidden.hidden.len(),
                door_draws.len()
            );
            let t0 = std::time::Instant::now();
            for (eye, look) in views {
                v.set_drawn(crate::scene::DrawnNow::default());
                println!("measure: view {eye:?} {look:?}");
                println!("measure: as loaded: {}", v.measure(eye, look, t0));
                let size = fo4_scene::camera::REFERENCE_SIZE;
                let cam = fo4_scene::camera::look_at(
                    eye,
                    look,
                    fo4_scene::camera::reference_frustum(size),
                    size,
                )
                .unwrap();
                let mut by_ref: BTreeMap<String, (usize, bool)> = BTreeMap::new();
                let mut by_draw: BTreeMap<usize, usize> = BTreeMap::new();
                for (fi, _, _) in fo4_render::seen_visible_of(
                    &faces,
                    &|_| true,
                    &[],
                    &cam,
                    fo4_render::VISIBLE_GRID,
                ) {
                    let d = draws[fi] as usize;
                    *by_draw.entry(d).or_default() += 1;
                    let key = tag_of
                        .get(&d)
                        .and_then(|t| live.tags.get(t))
                        .map_or("-".to_string(), fo4_scene::timeline::key_text);
                    let e = by_ref.entry(key).or_insert((0, false));
                    e.0 += 1;
                    e.1 |= hidden.hidden.contains(&(d as u32));
                }
                let mut top: Vec<_> = by_ref.into_iter().collect();
                top.sort_by_key(|x| std::cmp::Reverse(x.1 .0));
                for (k, (n, h)) in top.iter().take(12) {
                    println!(
                        "measure:   {n} cells {k}{}",
                        if *h { " (hidden at load)" } else { "" }
                    );
                }
                let mut draws_top: Vec<_> = by_draw.into_iter().collect();
                draws_top.sort_by_key(|x| std::cmp::Reverse(x.1));
                for (d, n) in draws_top.iter().take(8) {
                    let at = gpu.draws.iter().position(|x| x == d);
                    let platform = at.and_then(|k| gpu.platforms.iter().find(|p| p.instance == k));
                    let skin = at.is_some_and(|k| gpu.skins.iter().any(|x| x.instance == k));
                    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
                    let mut count = 0usize;
                    for (f, fd) in faces.iter().zip(draws.iter()) {
                        if *fd as usize == *d {
                            count += 1;
                            for p in f {
                                for k in 0..3 {
                                    lo[k] = lo[k].min(p[k]);
                                    hi[k] = hi[k].max(p[k]);
                                }
                            }
                        }
                    }
                    println!("measure:   draw {d}: {count} faces within {lo:?} to {hi:?}");
                    println!(
                        "measure:   draw {d}: {n} cells; {}{}",
                        platform.map_or("not a platform's".to_string(), |p| format!(
                            "a platform's shape ({}, chain {:?}, {} bones)",
                            p.model,
                            p.chain,
                            p.bones.len()
                        )),
                        if skin { ", skinned again" } else { "" }
                    );
                }
                v.set_drawn(hidden.clone());
                println!("measure: as drawn at load: {}", v.measure(eye, look, t0));
                // The skinned platform draws the window skins again by
                // their parts: here left out (the parts' places are the
                // run's).
                let mut no_skins = hidden.clone();
                for k in &gpu.skins {
                    if let Some(d) = gpu.draws.get(k.instance) {
                        no_skins.hidden.insert(*d as u32);
                    }
                }
                // What no placed light reaches among the points the eye
                // sees (the light there is the ambient alone), by reference.
                let mut dark: BTreeMap<String, usize> = BTreeMap::new();
                let mut dim: BTreeMap<String, usize> = BTreeMap::new();
                let seen = no_skins.seen(&faces, &draws, &cam, fo4_render::VISIBLE_GRID);
                let keep = |fi: usize| !no_skins.hidden.contains(&draws[fi]);
                let met =
                    fo4_render::seen_visible_of(&faces, &keep, &[], &cam, fo4_render::VISIBLE_GRID);
                for ((fi, _, _), (p, n)) in met.iter().zip(&seen) {
                    let some = v
                        .grid
                        .as_ref()
                        .map_or(&[][..], |g| g.at(*p))
                        .iter()
                        .map(|k| *k as usize);
                    let lit = v.light.at_some(*p, *n, some);
                    let alone = v.light.at_some(*p, *n, std::iter::empty());
                    let key = tag_of
                        .get(&(draws[*fi] as usize))
                        .and_then(|t| live.tags.get(t))
                        .map_or("-".to_string(), fo4_scene::timeline::key_text);
                    if lit.iter().sum::<f32>() / 3. < 0.15 {
                        *dim.entry(key.clone()).or_default() += 1;
                    }
                    if lit == alone {
                        *dark.entry(key).or_default() += 1;
                    }
                }
                let mut dim: Vec<_> = dim.into_iter().collect();
                dim.sort_by_key(|x| std::cmp::Reverse(x.1));
                println!(
                    "measure: {} of {} points seen take a light under 0.15; most on {:?}",
                    dim.iter().map(|x| x.1).sum::<usize>(),
                    seen.len(),
                    &dim[..dim.len().min(4)]
                );
                let mut dark: Vec<_> = dark.into_iter().collect();
                dark.sort_by_key(|x| std::cmp::Reverse(x.1));
                println!(
                    "measure: {} of {} points seen lit by the ambient alone (no placed light reaches); most on {:?}",
                    dark.iter().map(|x| x.1).sum::<usize>(),
                    seen.len(),
                    &dark[..dark.len().min(4)]
                );
                v.set_drawn(no_skins);
                println!(
                    "measure: without the skinned platform draws: {}",
                    v.measure(eye, look, t0)
                );
            }
        }

        /// Measurement only, with the game data (outputs outside git): a
        /// session's record driven through the window's run thread headless
        /// (`scripted_run`: the walker, the window's status and its
        /// objective aid, [`Paced`]), the window's clock never holding it,
        /// so each slow slice of the window's status (and the objective
        /// aid's parts) is said on standard error as the window says it.
        /// No window and no drawing. `FO4_VIEW_PLAY_AID` names a local
        /// list: `args FILE` (the window's argument files, in order),
        /// `record FILE` (the session's `record.input`, given as the
        /// scripted input) and `out DIR` (the run's outputs);
        /// `FO4_VIEW_WAITS_ROWS_EXE` a viewer for the waits' rows.
        #[test]
        #[ignore = "needs the game data and a session's files named by FO4_VIEW_PLAY_AID (measurement only)"]
        fn measure_the_objective_aid() {
            let list = std::env::var("FO4_VIEW_PLAY_AID").expect("FO4_VIEW_PLAY_AID");
            let text = std::fs::read_to_string(&list).unwrap();
            let (mut args, mut record, mut out) = (Vec::new(), None, None);
            for line in text.lines() {
                let w: Vec<&str> = line.split_whitespace().collect();
                match w.as_slice() {
                    ["args", f] => args.extend(["--args".to_string(), f.to_string()]),
                    ["record", f] => record = Some(f.to_string()),
                    ["out", d] => out = Some(d.to_string()),
                    _ => {}
                }
            }
            let args = crate::cli::expand_args(&args, &|f| {
                std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))
            })
            .unwrap();
            let crate::cli::Command::Window {
                scene: s,
                play: Some(mut p),
                ..
            } = crate::cli::parse(&args).unwrap()
            else {
                panic!("not the play window's arguments")
            };
            p.input = Some(crate::cli::Input::Script(record.expect("record FILE")));
            p.out = out.expect("out DIR");
            std::fs::create_dir_all(&p.out).unwrap();
            // The run's switches as `start` makes them.
            let text = std::fs::read_to_string(&p.run).unwrap();
            let switches: Vec<String> = text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .map(String::from)
                .collect();
            let switches = match p.switches.situation.as_ref() {
                Some(sit) => sit.expand(switches, std::path::Path::new(&p.out)).unwrap(),
                None => switches,
            };
            let measured = fo4_vm::preset::Measured::of(&switches).map(|m| m.lines());
            let track = switches
                .iter()
                .position(|x| x == "--track")
                .and_then(|i| switches.get(i + 1))
                .expect("--track FILE");
            let track =
                fo4_vm::track::Track::parse(&std::fs::read_to_string(track).unwrap()).unwrap();
            let mut run = vec![s.manifest.clone(), "new-game".to_string(), p.out.clone()];
            run.extend(switches);
            let run = p.switches.run_args(run);
            let gate = Arc::new(Gate::default());
            gate.state.lock().unwrap().horizon = f64::INFINITY;
            let seen = Arc::new(Mutex::new(Seen::default()));
            let (status, _kept) = channel();
            let started = std::time::Instant::now();
            let counts = scripted_run(
                &s.manifest,
                p.input.as_ref().unwrap(),
                &s.data,
                &p.out,
                &p.switches,
                run,
                measured,
                &track,
                gate,
                seen,
                status,
                s.play_cast.is_some(),
            )
            .unwrap();
            println!(
                "measure: the run ended in {:.1} s, {} counts",
                started.elapsed().as_secs_f64(),
                counts.len()
            );
        }

        /// Measurement only, with the game data (outputs outside git): a
        /// session's window cell loads replayed headless on the play data
        /// thread as the window asks them. `FO4_VIEW_PLAY_LOADS` names a
        /// local list: `args FILE` (the window's argument files, in order),
        /// `timeline FILE` (the session's run timeline, for the casts),
        /// `lead SECONDS` (how long a cast is built before the cell is
        /// asked, default 0.5) and per cell load `load SECOND CELL DRAWN`
        /// (the run's second, the cell asked and the cell drawn before it,
        /// whose cast is in progress when the cell is asked) and, between
        /// them, `cast SECOND CELL` (a cast the window built there, built
        /// and waited for in its place in the list, so the kept files see
        /// the casts' reads as the window's did). Prints per load when the
        /// cast came back and when the cell did. Since W2d also `ahead
        /// SECOND SPACE X Y DRAWN` (a ride's far cell asked to be drawn
        /// ahead, as `PlayRun::draw_ahead` asks it with the cell DRAWN
        /// drawn) and `sleep SECONDS` (the play between two asks).
        #[test]
        #[ignore = "needs the game data and a session's files named by FO4_VIEW_PLAY_LOADS (measurement only)"]
        fn measure_the_windows_cell_loads() {
            let list = std::env::var("FO4_VIEW_PLAY_LOADS").expect("FO4_VIEW_PLAY_LOADS");
            let text = std::fs::read_to_string(&list).unwrap();
            let (mut args, mut timeline, mut lead, mut loads) = (Vec::new(), None, 0.5, Vec::new());
            for line in text.lines() {
                let w: Vec<&str> = line.split_whitespace().collect();
                match w.as_slice() {
                    ["args", f] => args.extend(["--args".to_string(), f.to_string()]),
                    ["timeline", f] => timeline = Some(f.to_string()),
                    ["lead", x] => lead = x.parse::<f64>().unwrap(),
                    ["load", t, cell, drawn] => loads.push((
                        t.parse::<f64>().unwrap(),
                        cell.to_string(),
                        Some(drawn.to_string()),
                    )),
                    ["cast", t, cell] => {
                        loads.push((t.parse::<f64>().unwrap(), cell.to_string(), None))
                    }
                    // Since W2d: kept in the list's order by their markers.
                    ["ahead", t, space, x, y, drawn] => loads.push((
                        t.parse::<f64>().unwrap(),
                        format!("{space} {x} {y}"),
                        Some(format!("ahead {drawn}")),
                    )),
                    ["sleep", x] => loads.push((
                        x.parse::<f64>().unwrap(),
                        String::new(),
                        Some("sleep".into()),
                    )),
                    _ => {}
                }
            }
            let args = crate::cli::expand_args(&args, &|f| {
                std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))
            })
            .unwrap();
            let crate::cli::Command::Window { scene: s, .. } = crate::cli::parse(&args).unwrap()
            else {
                panic!("not the window's arguments")
            };
            let t = timeline.expect("timeline FILE");
            let tl = Arc::new(
                fo4_scene::timeline::Timeline::parse(&std::fs::read_to_string(t).unwrap()).unwrap(),
            );
            let key = |k: &str| fo4_scene::timeline::parse_key(k).expect("a record key");
            let (data, asks) = channel();
            let (done, from) = channel();
            let (scene, cast) = (s.clone(), s.play_cast.clone());
            let cell_asked = Arc::new(AtomicBool::new(false));
            let asked = cell_asked.clone();
            std::thread::spawn(move || data_worker(scene, cast.map(|a| (a, done)), asks, asked));
            // As the window does: its own load of the first cell, then
            // (`PlayRun::prepare`) the first cell asked again of the play
            // data thread.
            let started = std::time::Instant::now();
            // The window keeps the converted scene, not the draw list.
            let (_drawn, _, first) = crate::load_scene(&s, true, true).unwrap();
            drop(first);
            println!(
                "measure: first load {} in {:.2} s",
                s.cell,
                started.elapsed().as_secs_f64()
            );
            data.send(DataAsk::Prepare(Box::new(s.clone()), true))
                .unwrap();
            // The window's first change of cell comes minutes later.
            std::thread::sleep(std::time::Duration::from_secs_f64(
                std::env::var("FO4_VIEW_PLAY_LOADS_WAIT")
                    .ok()
                    .and_then(|x| x.parse().ok())
                    .unwrap_or(12.0),
            ));
            // `gap`: the cast of the new cell asked as the window asked it
            // before the eleventh-session step, once the cell is back
            // (`FO4_VIEW_PLAY_PROTOCOL=after`), and the seconds from the
            // cell's arrival to its cast's.
            let after = std::env::var("FO4_VIEW_PLAY_PROTOCOL").as_deref() == Ok("after");
            for (second, cell, drawn) in loads {
                if drawn.as_deref() == Some("sleep") {
                    std::thread::sleep(std::time::Duration::from_secs_f64(second));
                    println!("measure: slept {second:.1} s");
                    continue;
                }
                if let Some(d) = drawn.as_deref().and_then(|d| d.strip_prefix("ahead ")) {
                    let w: Vec<&str> = cell.split_whitespace().collect();
                    data.send(DataAsk::Ahead(AheadAsk {
                        scene: Box::new(s.clone()),
                        space: key(w[0]),
                        square: [w[1].parse().unwrap(), w[2].parse().unwrap()],
                        live: true,
                        at: second,
                        from: Some(key(d)),
                    }))
                    .unwrap();
                    println!("measure: ahead {cell} asked at {second:.3} s");
                    continue;
                }
                let Some(drawn) = drawn else {
                    let t0 = std::time::Instant::now();
                    data.send(DataAsk::Cast(CastAsk {
                        cell: key(&cell),
                        timeline: tl.clone(),
                        second,
                        sig: 0,
                    }))
                    .unwrap();
                    let r = from.recv().unwrap();
                    println!(
                        "measure: cast {cell} at {second:.3} s: {} in {:.2} s",
                        if matches!(r.2, Ok(Some(_))) {
                            "built"
                        } else {
                            "not built"
                        },
                        t0.elapsed().as_secs_f64()
                    );
                    continue;
                };
                if lead > 0.0 {
                    let ask = CastAsk {
                        cell: key(&drawn),
                        timeline: tl.clone(),
                        second,
                        sig: 0,
                    };
                    data.send(DataAsk::Cast(ask)).unwrap();
                    std::thread::sleep(std::time::Duration::from_secs_f64(lead));
                }
                let asked = std::time::Instant::now();
                let mut scene = s.clone();
                scene.cell = cell.clone();
                let (reply, loaded) = channel();
                // The new cell's cast with the cell (the window since the
                // eleventh-session step), unless `after`.
                let with = (!after).then(|| CastAsk {
                    cell: key(&cell),
                    timeline: tl.clone(),
                    second,
                    sig: 1,
                });
                let ask = CellAsk {
                    scene: Box::new(scene),
                    cell: key(&cell),
                    live: true,
                    at: second,
                    started: asked,
                    reply,
                    from: Some(key(&drawn)),
                    cast: with,
                };
                cell_asked.store(true, Ordering::SeqCst);
                data.send(DataAsk::Cell(ask)).unwrap();
                let mut cast_at = (lead <= 0.0).then(|| (0.0, "none asked".to_string()));
                let mut cell_at = None;
                let mut keep = false;
                while cast_at.is_none() || cell_at.is_none() {
                    if let Ok((_, _, r)) = from.try_recv() {
                        let how = match &r {
                            Ok(Some(_)) => "built".to_string(),
                            Ok(None) => "set aside".to_string(),
                            Err(e) => e.clone(),
                        };
                        cast_at = Some((asked.elapsed().as_secs_f64(), how));
                    }
                    if let Ok(r) = loaded.try_recv() {
                        let r = r.unwrap();
                        cell_at = Some(asked.elapsed().as_secs_f64());
                        keep = r.keep_cast;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                let (c, how) = cast_at.unwrap();
                let l = cell_at.unwrap();
                let waited = if c < l { c } else { 0.0 };
                println!(
                    "measure: load {cell} at {second:.3} s: cast of {drawn} back {c:.2} s after the cell's ask ({how}), cell back {l:.2} s after it; waited {waited:.2} s, loaded in {:.2} s",
                    l - waited
                );
                if !after {
                    let r = from.recv().unwrap();
                    println!(
                        "measure: gap {cell} at {second:.3} s: geometry {l:.2} s after the ask, its cast {:.2} s after the geometry ({}); the cast before {}",
                        asked.elapsed().as_secs_f64() - l,
                        if matches!(r.2, Ok(Some(_))) { "built" } else { "not built" },
                        if keep { "stays (one worldspace)" } else { "leaves with its cell" }
                    );
                } else {
                    let back = std::time::Instant::now();
                    let ask = CastAsk {
                        cell: key(&cell),
                        timeline: tl.clone(),
                        second,
                        sig: 0,
                    };
                    data.send(DataAsk::Cast(ask)).unwrap();
                    let r = from.recv().unwrap();
                    println!(
                        "measure: gap {cell} at {second:.3} s: geometry {l:.2} s after the ask, its cast {:.2} s after the geometry ({})",
                        back.elapsed().as_secs_f64(),
                        if matches!(r.2, Ok(Some(_))) { "built" } else { "not built" }
                    );
                }
            }
        }

        /// The cast asked with a cell load and the ones the window asks
        /// after it read one signature: the timeline's cast events up to
        /// the second (a visibility change counts, a stage does not), read
        /// again for a newer snapshot of the timeline.
        #[test]
        fn a_casts_signature_counts_the_cast_events_up_to_its_second() {
            use fo4_scene::timeline::{Event, Timeline, What};
            let key = |id: u32| FormKey {
                plugin: "a.esm".into(),
                object_id: id,
            };
            let shown = |t: f64| Event {
                t,
                what: What::Visibility {
                    reference: key(7),
                    shown: true,
                    nowait: false,
                },
            };
            let stage = |t: f64| Event {
                t,
                what: What::Stage {
                    quest: key(9),
                    stage: 10,
                },
            };
            let (tx, _) = channel();
            let (_, rx) = channel();
            let mut c = CastWork {
                to: tx,
                from: Mutex::new(rx),
                asked: None,
                built: None,
                times: (u64::MAX, Vec::new()),
                builds: 0,
            };
            let t = Timeline {
                events: vec![shown(5.0), stage(6.0), shown(10.0)],
                ..Timeline::default()
            };
            assert_eq!(c.signature(&t, 1, 4.0), 0);
            assert_eq!(c.signature(&t, 1, 5.0), 1);
            assert_eq!(c.signature(&t, 1, 9.0), 1);
            // The same snapshot is not read again; a newer one is.
            let more = Timeline {
                events: vec![shown(5.0), shown(7.0), shown(10.0)],
                ..Timeline::default()
            };
            assert_eq!(c.signature(&more, 1, 9.0), 1);
            assert_eq!(c.signature(&more, 2, 9.0), 2);
        }

        #[test]
        fn the_data_thread_loads_a_cell_first_then_the_newest_cast_then_the_first_cell_again() {
            let line = "m d C --under-hypotheses --walk --eye 0,0,0 --look 1,0,0 --play-run s --play-out o --play-input i --timeline-cast";
            let args: Vec<String> = line.split_whitespace().map(String::from).collect();
            let crate::cli::Command::Window { scene, .. } = crate::cli::parse(&args).unwrap()
            else {
                panic!()
            };
            let key = |id: u32| FormKey {
                plugin: "a.esm".into(),
                object_id: id,
            };
            let cast = |sig: usize| {
                DataAsk::Cast(CastAsk {
                    cell: key(1),
                    timeline: Arc::new(fo4_scene::timeline::Timeline::default()),
                    second: 0.0,
                    sig,
                })
            };
            let (reply, _) = channel();
            let cell = DataAsk::Cell(CellAsk {
                scene: Box::new(scene.clone()),
                cell: key(2),
                live: false,
                at: 0.0,
                started: std::time::Instant::now(),
                reply,
                from: Some(key(1)),
                cast: None,
            });
            let mut queue: std::collections::VecDeque<DataAsk> = [
                cast(1),
                DataAsk::Prepare(Box::new(scene), true),
                cell,
                cast(2),
            ]
            .into();
            let mut prepare = None;
            let what = |a: Option<DataAsk>| match a {
                Some(DataAsk::Cell(c)) => format!("cell {:x}", c.cell.object_id),
                Some(DataAsk::Cast(c)) => format!("cast {}", c.sig),
                Some(DataAsk::Prepare(_, live)) => format!("prepare {live}"),
                Some(DataAsk::Ahead(a)) => format!("ahead {:x}", a.space.object_id),
                None => "none".into(),
            };
            assert_eq!(what(next_ask(&mut queue, &mut prepare)), "cell 2");
            assert!(prepare.is_some());
            assert_eq!(what(next_ask(&mut queue, &mut prepare)), "cast 2");
            assert!(queue.is_empty());
            assert_eq!(what(next_ask(&mut queue, &mut prepare)), "prepare true");
            assert_eq!(what(next_ask(&mut queue, &mut prepare)), "none");
        }

        /// W2d: a cell to draw ahead is kept aside as it comes (the newest
        /// counts) and never queued, so no cell load or cast waits behind
        /// it; the play data thread draws it only when nothing else is
        /// asked. A load kept ahead answers only its own cell; another
        /// cell asked drops it. It is drawn only with the memory asked.
        #[test]
        fn a_cell_drawn_ahead_waits_for_the_rest_and_answers_only_its_crossing() {
            let line = "m d C --under-hypotheses --walk --eye 0,0,0 --look 1,0,0 --play-run s --play-out o --play-input i --timeline-cast";
            let args: Vec<String> = line.split_whitespace().map(String::from).collect();
            let crate::cli::Command::Window { scene, .. } = crate::cli::parse(&args).unwrap()
            else {
                panic!()
            };
            let key = |id: u32| FormKey {
                plugin: "a.esm".into(),
                object_id: id,
            };
            let ahead = |space: u32| {
                DataAsk::Ahead(AheadAsk {
                    scene: Box::new(scene.clone()),
                    space: key(space),
                    square: [0, 0],
                    live: true,
                    at: 1.0,
                    from: Some(key(1)),
                })
            };
            let cast = DataAsk::Cast(CastAsk {
                cell: key(1),
                timeline: Arc::new(fo4_scene::timeline::Timeline::default()),
                second: 0.0,
                sig: 3,
            });
            let mut queue = std::collections::VecDeque::new();
            let mut aside = None;
            for a in [ahead(7), cast, ahead(8)] {
                route_ask(&mut queue, &mut aside, a);
            }
            assert_eq!(queue.len(), 1);
            assert_eq!(aside.as_ref().map(|a| a.space.object_id), Some(8));
            let mut prepare = None;
            assert!(matches!(
                next_ask(&mut queue, &mut prepare),
                Some(DataAsk::Cast(_))
            ));
            assert!(next_ask(&mut queue, &mut prepare).is_none());
            // Kept ahead: its own cell takes it, another drops it.
            let ready = |cell: u32| {
                Some(Ready {
                    cell: key(cell),
                    at: 1.0,
                    seconds: 2.0,
                    value: cell,
                })
            };
            let mut r = ready(5);
            assert!(matches!(take_ready(&mut r, &key(5)), Ok(Some(x)) if x.value == 5));
            assert!(r.is_none());
            let mut r = ready(5);
            assert_eq!(take_ready(&mut r, &key(6)).err(), Some(key(5)));
            assert!(r.is_none());
            let mut r: Option<Ready<u32>> = None;
            assert!(matches!(take_ready(&mut r, &key(6)), Ok(None)));
            // The memory guard.
            assert!(!draws_ahead(None));
            assert!(!draws_ahead(Some(DRAW_AHEAD_FREE_MIB - 1)));
            assert!(draws_ahead(Some(DRAW_AHEAD_FREE_MIB)));
        }

        /// W2f: a load's assets are kept for the next unless the machine
        /// has less than the least asked available; unread, kept as before.
        #[test]
        fn kept_assets_need_the_memory_asked() {
            assert!(keeps_assets(None, KEPT_FREE_MIB));
            assert!(!keeps_assets(Some(KEPT_FREE_MIB - 1), KEPT_FREE_MIB));
            assert!(keeps_assets(Some(KEPT_FREE_MIB), KEPT_FREE_MIB));
            let mut kept = crate::load::KeptAssets::default();
            let mut last = None;
            // Nothing kept: the memory is not read.
            trim_kept(&mut kept, &mut last, "a test");
            assert!(last.is_none());
        }

        /// code-6b B01: a cast of the cell before still queued when a cell
        /// load ends is dropped for the new cell's cast, not the reverse.
        #[test]
        fn the_new_cells_cast_is_built_before_an_older_cast_still_queued() {
            let key = |id: u32| FormKey {
                plugin: "a.esm".into(),
                object_id: id,
            };
            let cast = |cell: u32, sig: usize| CastAsk {
                cell: key(cell),
                timeline: Arc::new(fo4_scene::timeline::Timeline::default()),
                second: 0.0,
                sig,
            };
            let mut queue: std::collections::VecDeque<DataAsk> = [DataAsk::Cast(cast(1, 4))].into();
            cast_after_load(&mut queue, cast(2, 5));
            let mut prepare = None;
            match next_ask(&mut queue, &mut prepare) {
                Some(DataAsk::Cast(c)) => assert_eq!((c.cell.object_id, c.sig), (2, 5)),
                _ => panic!("the new cell's cast"),
            }
            assert!(queue.is_empty());
        }

        /// The asked-again cue says what it sends the walker into.
        #[test]
        fn the_go_back_cue_names_the_marked_area() {
            assert_eq!(
                cue_into(&cue_line([0.0; 3], Some(0.0), [-134.0, 0.0, 0.0])),
                "Go back into the marked area: 134 units behind you"
            );
            assert_eq!(cue_into("platform ready"), "platform ready");
        }

        /// The 38th A's searches round refused places ended on a way of
        /// 19,582 units for a goal a refused way of about 4,500 reached:
        /// beyond twice the shortest refused way, that one is shown.
        #[test]
        fn a_detour_twice_the_refused_way_is_not_shown() {
            assert_eq!(detour_instead(19_582.0, &[5_550.0, 4_507.0]), Some(1));
            assert_eq!(detour_instead(8_000.0, &[4_507.0, 6_000.0]), None);
            assert_eq!(detour_instead(8_000.0, &[]), None);
        }

        /// The 38th A's check slid off a post 33 units from the feet and
        /// the searches round it ended on a 19,582-unit detour said as
        /// `turn back`: a hold at the feet is not searched round, one
        /// farther on is, up to the searches a request has.
        #[test]
        fn a_hold_at_the_feet_is_not_searched_round() {
            use fo4_walk::controller::ProbeStop;
            assert!(!search_round(0, Some(33.0), Some(ProbeStop::Slid)));
            assert!(search_round(0, Some(33.0), Some(ProbeStop::Blocked)));
            assert!(search_round(0, Some(500.0), Some(ProbeStop::Slid)));
            assert!(!search_round(ROUTE_AVOID_MOST, Some(500.0), None));
        }

        /// A person's session started later in the story: the record's
        /// commands up to the second (its end left out) go first, and the
        /// window looks where the record last faced.
        #[test]
        fn a_later_start_takes_the_record_to_its_second_and_its_last_look() {
            let script = fo4_play::input::Script::parse(
                "0 face 10\n1 forward on\n2 pitch -5\n3 face 200\n5 face 300\n6 end\n",
            )
            .unwrap();
            let events = after_events(&script, 4.0);
            // The key still held at the second is let go there.
            assert_eq!(events.len(), 5);
            assert_eq!(events[4].to_string(), "4 forward off");
            assert_eq!(after_look(&events), Some((200.0, -5.0)));
            assert!(after_events(&script, 9.0)
                .iter()
                .all(|e| !matches!(e.command, fo4_play::input::Command::End)));
            assert_eq!(after_look(&events[1..2]), None);
        }

        /// W2c: the go-back cue's sight walks go on across slices, a few
        /// ticks each once the slice's time is spent, and answer as the
        /// walk made at once; an answer stands for points near it while
        /// the feet stay; a point beyond the cue's reach is not walked; the
        /// look begins again when the feet move, the place or the world
        /// changes.
        #[test]
        fn the_cues_sight_walks_go_on_across_slices_and_answer_as_one_walk() {
            use fo4_core::Budget;
            let b = Budget::new(1 << 24);
            let mut world = fo4_walk::World::new();
            let sq = |x0: f64, x1: f64, z: f64| {
                [
                    [[x0, -3000.0, z], [x1, -3000.0, z], [x1, 3000.0, z]],
                    [[x0, -3000.0, z], [x1, 3000.0, z], [x0, 3000.0, z]],
                ]
            };
            world
                .add_triangles(&sq(-3000.0, 3000.0, 0.0), "ground", &b)
                .unwrap();
            // A wall across +X at 400 units.
            let hull: Vec<[f64; 3]> = (0..8)
                .map(|i| {
                    [
                        if i & 1 == 0 { 400.0 } else { 420.0 },
                        if i & 2 == 0 { -1000.0 } else { 1000.0 },
                        if i & 4 == 0 { 0.0 } else { 300.0 },
                    ]
                })
                .collect();
            world.add_hull(&hull, 0.0, "wall", &b).unwrap();
            world.rebuild(256.0, &b).unwrap();
            let mut w = fo4_play::walker::Walker::new(
                world,
                vec![None, None],
                fo4_play::input::Script::parse("0 face 0\n2 end\n").unwrap(),
                fo4_play::walker::Options::default(),
            )
            .unwrap();
            let start = fo4_play::Point {
                t: 0.0,
                space: FormKey {
                    plugin: "a.esm".into(),
                    object_id: 1,
                },
                pos: [0.0, 0.0, 5.0],
                facing: None,
            };
            let _ = w.step(0.0, Some(&start)).unwrap();
            let feet = w.place().unwrap().0;
            let token = w.walks_token();
            let spent = std::time::Instant::now() - std::time::Duration::from_secs(1);
            let mut look = CueLook::default();
            for to in [
                [800.0, 0.0, 0.0],
                [0.0, 1200.0, 0.0],
                [-1500.0, -200.0, 0.0],
            ] {
                let whole = w.walks_to(to);
                look.pass("place", feet, token);
                let mut calls = 0;
                let got = loop {
                    calls += 1;
                    let x = look.ask(&w, feet, to, spent);
                    if x.is_some() {
                        break x;
                    }
                    assert!(look.pending);
                    // A later ask in the same pass waits without walking.
                    assert_eq!(look.ask(&w, feet, [0.0, -500.0, 0.0], spent), None);
                    look.pass("place", feet, token);
                    assert!(calls < 100_000);
                };
                assert_eq!(got, whole, "{to:?}");
                assert!(calls > 1, "{to:?}: {calls}");
                // Kept: asked again, and near it, without walking.
                let fresh = std::time::Instant::now() + std::time::Duration::from_secs(3600);
                assert_eq!(look.ask(&w, feet, to, spent), whole);
                assert_eq!(
                    look.ask(&w, feet, [to[0] + 5.0, to[1], to[2]], fresh),
                    whole
                );
            }
            assert_eq!(w.walks_to([800.0, 0.0, 0.0]), Some(false));
            assert_eq!(w.walks_to([0.0, 1200.0, 0.0]), Some(true));
            // Beyond the cue's reach: not in sight, nothing walked.
            look.pass("place", feet, token);
            assert_eq!(
                look.ask(&w, feet, [0.0, CUE_SIGHT_REACH + 10.0, 0.0], spent),
                Some(false)
            );
            assert!(!look.pending);
            // Feet a little away keep the answers; farther, a new look.
            let moved = [feet[0] + 10.0, feet[1], feet[2]];
            look.pass("place", moved, token);
            assert_eq!(look.ask(&w, moved, [800.0, 0.0, 0.0], spent), Some(false));
            for (key, at, tok) in [
                ("place", [feet[0] + 100.0, feet[1], feet[2]], token),
                ("other", feet, token),
                ("place", feet, token ^ 1),
            ] {
                let x = loop {
                    look.pass("place", feet, token);
                    if let Some(x) = look.ask(&w, feet, [800.0, 0.0, 0.0], spent) {
                        break x;
                    }
                };
                assert!(!x, "{key}");
                look.pass(key, at, tok);
                assert_eq!(
                    look.ask(&w, at, [800.0, 0.0, 0.0], spent),
                    None,
                    "{key} {at:?}"
                );
            }
        }

        /// W2d: at the platform's edge the way round found nothing and was
        /// searched again every slice, 1.6 to 2.5 s each on the Mac. The
        /// search goes on a few ticks a slice and answers as the whole
        /// search does; its answer, none included, is kept for the same
        /// hold from feet a few units off and the same facing, and a new
        /// facing, feet, hold or walking world searches again.
        #[test]
        fn the_way_round_goes_on_across_slices_and_keeps_its_answer() {
            use fo4_core::Budget;
            use fo4_play::walker::GoRoundAsk;
            let b = Budget::new(1 << 24);
            let mut world = fo4_walk::World::new();
            world
                .add_triangles(
                    &[
                        [
                            [-3000.0, -3000.0, 0.0],
                            [3000.0, -3000.0, 0.0],
                            [3000.0, 3000.0, 0.0],
                        ],
                        [
                            [-3000.0, -3000.0, 0.0],
                            [3000.0, 3000.0, 0.0],
                            [-3000.0, 3000.0, 0.0],
                        ],
                    ],
                    "ground",
                    &b,
                )
                .unwrap();
            // A wall across +X 20 units ahead of the feet, ending 120 units
            // to their right: the way round is on the right.
            let hull: Vec<[f64; 3]> = (0..8)
                .map(|i| {
                    [
                        if i & 1 == 0 { 20.0 + 17.0 } else { 60.0 },
                        if i & 2 == 0 { -120.0 } else { 2000.0 },
                        if i & 4 == 0 { 0.0 } else { 300.0 },
                    ]
                })
                .collect();
            world.add_hull(&hull, 0.0, "wall", &b).unwrap();
            world.rebuild(256.0, &b).unwrap();
            let mut w = fo4_play::walker::Walker::new(
                world,
                vec![None, None],
                fo4_play::input::Script::parse("0 face 0\n2 end\n").unwrap(),
                fo4_play::walker::Options::default(),
            )
            .unwrap();
            let start = fo4_play::Point {
                t: 0.0,
                space: FormKey {
                    plugin: "a.esm".into(),
                    object_id: 1,
                },
                pos: [0.0, 0.0, 5.0],
                facing: None,
            };
            let _ = w.step(0.0, Some(&start)).unwrap();
            let feet = w.place().unwrap().0;
            let ask = |feet: [f64; 3], forward: [f64; 2]| GoRoundAsk {
                held: None,
                feet,
                forward,
                prefer: None,
                way: None,
                no_back: false,
            };
            let spent = std::time::Instant::now() - std::time::Duration::from_secs(1);
            let fresh = std::time::Instant::now() + std::time::Duration::from_secs(3600);
            let mut look = RoundLook::default();
            for forward in [[1.0, 0.0], [0.0, 1.0]] {
                let whole = w.go_round_held(None, feet, forward, None, None, false);
                let mut slices = 0;
                let got = loop {
                    slices += 1;
                    if let Some(g) = look.ask(&w, ask(feet, forward), spent) {
                        break g;
                    }
                    assert!(look.pending);
                    assert!(slices < 100_000);
                };
                assert_eq!(got, whole, "{forward:?}");
                assert!(slices > 1, "{forward:?}: {slices}");
                assert!(!look.pending);
                // Kept: asked again from feet a few units off and a facing
                // a few degrees off, answered with no walk (a spent slice
                // would leave a new search pending).
                let off = [feet[0] + 5.0, feet[1] - 3.0, feet[2]];
                let turned = [
                    forward[0] + 0.05 * forward[1],
                    forward[1] - 0.05 * forward[0],
                ];
                assert_eq!(look.ask(&w, ask(off, turned), spent), Some(whole));
                assert_eq!(look.ask(&w, ask(feet, forward), fresh), Some(whole));
            }
            // A side found ahead; none to the left of the wall's open end.
            assert!(look.kept.iter().any(|(_, _, g)| g.is_some()));
            // Another facing, other feet or another hold: searched again
            // (pending in a spent slice; another walking world, a token
            // the walker's own test covers, likewise).
            let held = fo4_play::walker::Held {
                since: 1.0,
                at: feet,
                top: None,
                edge: false,
                toward: None,
                source: None,
            };
            for a in [
                ask(feet, [-1.0, 0.0]),
                ask([feet[0] + 20.0, feet[1], feet[2]], [1.0, 0.0]),
                GoRoundAsk {
                    held: Some(held),
                    ..ask(feet, [1.0, 0.0])
                },
            ] {
                assert_eq!(look.ask(&w, a.clone(), spent), None, "{a:?}");
                assert!(look.pending);
            }
            assert!(RoundLook::same(
                &ask(feet, [1.0, 0.0]),
                &ask(feet, [1.0, 0.08])
            ));
            assert!(!RoundLook::same(
                &ask(feet, [1.0, 0.0]),
                &ask(feet, [1.0, 0.1])
            ));
        }

        /// W3: the objective aid's drop-words walks held the play clock 2
        /// to 9 s in the vault's pod room. A walk is walked on a few ticks
        /// at a time once the slice's time is spent, kept begun between
        /// slices, and answers as the whole walk does.
        #[test]
        fn the_aids_walks_go_on_across_slices_and_answer_as_one_walk() {
            use fo4_core::Budget;
            let b = Budget::new(1 << 24);
            let mut world = fo4_walk::World::new();
            let sq = |x0: f64, x1: f64, z: f64| {
                [
                    [[x0, -2000.0, z], [x1, -2000.0, z], [x1, 2000.0, z]],
                    [[x0, -2000.0, z], [x1, 2000.0, z], [x0, 2000.0, z]],
                ]
            };
            world
                .add_triangles(&sq(-3000.0, 3000.0, 0.0), "ground", &b)
                .unwrap();
            let hull: Vec<[f64; 3]> = (0..8)
                .map(|i| {
                    [
                        if i & 1 == 0 { -2000.0 } else { 0.0 },
                        if i & 2 == 0 { -1000.0 } else { 1000.0 },
                        if i & 4 == 0 { 0.0 } else { 200.0 },
                    ]
                })
                .collect();
            world.add_hull(&hull, 0.0, "deck", &b).unwrap();
            world.rebuild(256.0, &b).unwrap();
            let mut w = fo4_play::walker::Walker::new(
                world,
                vec![None, None],
                fo4_play::input::Script::parse("0 face 0\n2 end\n").unwrap(),
                fo4_play::walker::Options::default(),
            )
            .unwrap();
            let start = fo4_play::Point {
                t: 0.0,
                space: FormKey {
                    plugin: "a.esm".into(),
                    object_id: 1,
                },
                pos: [-300.0, 0.0, 205.0],
                facing: None,
            };
            let _ = w.step(0.0, Some(&start)).unwrap();
            let feet = w.live().space().ray_down(-300.0, 0.0, 300.0).map(|h| h.z);
            assert!(feet.is_some_and(|z| (z - 200.0).abs() < 1.0), "{feet:?}");
            let from = [-300.0, 0.0, 200.0];
            let mut open = Vec::new();
            let spent = std::time::Instant::now() - std::time::Duration::from_secs(1);
            for (heading, units) in [(0.0, 600.0), (180.0, 600.0)] {
                let whole = w.keys_fall(from, heading, units) == Some(true);
                // The slice's time spent: AID_WALK_TICKS a call.
                let mut calls = 0;
                let got = loop {
                    calls += 1;
                    if let Some(x) = aid_walk_on(&w, &mut open, (from, heading, units), spent) {
                        break x;
                    }
                    assert_eq!(open.len(), 1);
                    assert!(calls < 10_000);
                };
                assert_eq!(got, whole, "{heading}");
                assert!(calls > 1, "{heading}: {calls}");
                assert!(open.is_empty());
                // Time left: the whole walk in one call.
                let now = std::time::Instant::now();
                assert_eq!(
                    aid_walk_on(&w, &mut open, (from, heading, units), now),
                    Some(whole)
                );
            }
            assert!(w.keys_fall(from, 0.0, 600.0) == Some(true));
            assert!(w.keys_fall(from, 180.0, 600.0) == Some(false));
            // A walk asked from feet a step on stands for the one begun.
            assert_eq!(aid_walk_on(&w, &mut open, (from, 0.0, 600.0), spent), None);
            let on = [from[0] + 10.0, from[1], from[2]];
            assert_eq!(aid_walk_on(&w, &mut open, (on, 3.0, 590.0), spent), None);
            assert_eq!(open.len(), 1);
            open.clear();
            // At most AID_WALKS_OPEN walks are kept begun.
            for i in 0..AID_WALKS_OPEN + 2 {
                let _ = aid_walk_on(&w, &mut open, (from, 30.0 * i as f64, 600.0), spent);
            }
            assert_eq!(open.len(), AID_WALKS_OPEN);
        }

        /// W3: the run thread's start is said with its parts.
        #[test]
        fn the_runs_start_is_said_with_its_parts() {
            assert_eq!(
                start_line(4.09, 9.5),
                "play: the run's thread reached its first slice 9.50 s after it started (its walking world 4.09 s, the game's records and new start 5.41 s)"
            );
            assert!(start_line(3.0, 2.0).ends_with("new start 0.00 s)"));
        }

        /// W2e: a draw-ahead ask is left behind once the walker stands in
        /// another space than the one it was asked in (W2d-X: a ride's ask
        /// of the seek, sent at the hand-over long after its crossing).
        #[test]
        fn a_draw_ahead_ask_the_walker_left_is_left_behind() {
            let k = |id| FormKey {
                plugin: "a.esm".into(),
                object_id: id,
            };
            assert!(!ahead_left_behind(Some(&k(1)), Some(&k(1))));
            assert!(ahead_left_behind(Some(&k(1)), Some(&k(2))));
            assert!(!ahead_left_behind(None, Some(&k(2))));
            assert!(!ahead_left_behind(Some(&k(1)), None));
            assert!(!ahead_left_behind(None, None));
        }

        /// W2e: a process told to stop is ended and gives no output; one
        /// that ends first gives its output as `Command::output` does.
        #[cfg(unix)]
        #[test]
        fn a_process_told_to_stop_is_ended() {
            use std::sync::atomic::{AtomicBool, Ordering};
            let stop = std::sync::Arc::new(AtomicBool::new(false));
            let mut cmd = std::process::Command::new("/bin/sleep");
            cmd.arg("60");
            let told = stop.clone();
            let teller = std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(200));
                told.store(true, Ordering::SeqCst);
            });
            let started = std::time::Instant::now();
            assert!(output_unless_stopped(cmd, &stop).unwrap().is_none());
            assert!(started.elapsed().as_secs_f64() < 10.0);
            teller.join().unwrap();
            let mut cmd = std::process::Command::new("/bin/echo");
            cmd.arg("rows");
            let out = output_unless_stopped(cmd, &AtomicBool::new(false))
                .unwrap()
                .unwrap();
            assert!(out.status.success());
            assert_eq!(out.stdout, b"rows\n");
        }

        /// W2f: a kept way is looked along again only from another place
        /// or along other points.
        #[test]
        fn a_way_is_looked_along_again_only_when_the_feet_or_the_way_moved() {
            let pts = vec![[0.0, 0.0, 0.0], [100.0, 0.0, 0.0]];
            let at = ([1.0, 2.0, 3.0], pts.clone());
            assert!(!narrows_looked(None, [1.0, 2.0, 3.0], &pts));
            assert!(narrows_looked(Some(&at), [1.0, 2.0, 3.0], &pts));
            assert!(!narrows_looked(Some(&at), [1.0, 2.0, 4.0], &pts));
            assert!(!narrows_looked(Some(&at), [1.0, 2.0, 3.0], &pts[..1]));
        }

        /// W2f: the rows' process's output parts at the setters' mark; an
        /// output without it (an older viewer) has rows alone.
        #[test]
        fn the_rows_output_parts_at_the_setters_mark() {
            let rows = "a:00000001\t10\tstage\ta:00000001\t20\n";
            let setters = "setter\ta:00000001\t20\t0\tk\ts\tstage\n";
            let both = format!("{rows}{SETTERS_MARK}{setters}");
            assert_eq!(split_rows_output(&both), (rows, Some(setters)));
            assert_eq!(split_rows_output(rows), (rows, None));
            assert_eq!(
                split_rows_output(&format!("{SETTERS_MARK}{setters}")),
                ("", Some(setters))
            );
            assert_eq!(
                split_rows_output(&format!("{rows}{SETTERS_MARK}")),
                (rows, Some(""))
            );
        }

        /// W2h: the kept rows' output is read only under its own key, and
        /// the key follows the viewer, the manifest and every file it names.
        #[test]
        fn the_kept_rows_are_read_only_under_their_key() {
            assert_eq!(fnv64(b""), 0xcbf2_9ce4_8422_2325);
            assert_eq!(fnv64(b"a"), 0xaf63_dc4c_8601_ec8c);
            let kept = format!("{ROWS_KEPT_HEAD}00ff\nrows\n{SETTERS_MARK}setters\n");
            assert_eq!(
                rows_kept_text(&kept, "00ff").as_deref(),
                Some(&format!("rows\n{SETTERS_MARK}setters\n")[..])
            );
            assert_eq!(rows_kept_text(&kept, "00fe"), None);
            assert_eq!(rows_kept_text("rows\n", "00ff"), None);
            let dir =
                std::env::temp_dir().join(format!("fo4-view-w2h-kept-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let (exe, man, plugin) = (dir.join("viewer"), dir.join("m.json"), dir.join("a.esm"));
            std::fs::write(&exe, b"viewer").unwrap();
            std::fs::write(&man, b"{}").unwrap();
            std::fs::write(&plugin, b"plugin").unwrap();
            let m = fo4_core::Manifest {
                game: fo4_core::Game::Fallout4,
                archive_invalidation: None,
                root: dir.clone(),
                language: "english".into(),
                plugins: vec![fo4_core::PluginSpec {
                    name: "a.esm".into(),
                    path: "a.esm".into(),
                }],
                mounts: vec![],
                required_masters: vec![],
                excluded: vec![],
                build: None,
                limits: fo4_core::Limits::default(),
            };
            let manifest = man.to_str().unwrap();
            let first = rows_inputs(&exe, manifest, &m).unwrap();
            assert_eq!(rows_inputs(&exe, manifest, &m).as_ref(), Some(&first));
            std::fs::write(&plugin, b"plugin, longer").unwrap();
            let second = rows_inputs(&exe, manifest, &m).unwrap();
            assert_ne!(second, first);
            std::fs::write(&man, b"{ }").unwrap();
            assert_ne!(rows_inputs(&exe, manifest, &m).unwrap(), second);
            // A file the manifest names that is not there: nothing kept.
            std::fs::remove_file(&plugin).unwrap();
            assert_eq!(rows_inputs(&exe, manifest, &m), None);
            std::fs::remove_dir_all(&dir).unwrap();
        }

        /// W2f: a rows' process that fails still fills the setters' slot
        /// (with why), so the input's end does not wait for it. Here the
        /// process is this test binary, which refuses the rows' flag.
        #[test]
        fn a_failed_rows_process_fills_the_setters_slot() {
            if std::env::var_os("FO4_VIEW_WAITS_ROWS_EXE").is_some() {
                return;
            }
            let slot = SettersSlot::default();
            let build = waits_rows_in_a_process(
                "no-such.manifest".into(),
                Arc::clone(&slot),
                Arc::new(std::sync::atomic::AtomicBool::new(true)),
            );
            let m = fo4_core::Manifest {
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
            let rows = build(&m, &std::sync::atomic::AtomicBool::new(false));
            assert!(rows.is_err());
            assert!(matches!(slot.lock().unwrap().as_ref(), Some(Err(_))));
        }

        /// The seek's line is said at the slice that reaches the second
        /// (the clock may stand there after it), that slice counted.
        #[test]
        fn the_seeks_costs_are_said_at_the_slice_reaching_the_second() {
            let mut k = SeekCost::new(10.0);
            k.add(5.0, &[("aim", 0.5)], 1.0);
            assert!(!k.said);
            k.add(10.0, &[("aim", 0.25)], 1.0);
            assert!(k.said);
            assert_eq!(k.slices, 2);
            let l = k.line(10.0);
            assert!(l.contains("2 slices, the walker 2.0 s"), "{l}");
            assert!(l.contains("aim 0.8"), "{l}");
            k.add(11.0, &[("aim", 5.0)], 9.0);
            assert_eq!(k.slices, 2);
        }

        /// The 40th B read `held 420 units ahead` at the shut front door
        /// (the way out) as blocked: a hold that is a shut door E opens is
        /// said as a door to open, without a side; any other hold as before.
        #[test]
        fn a_hold_at_a_shut_door_is_said_as_a_door_to_open() {
            use fo4_play::objective::Aim;
            use fo4_play::route::Way;
            use fo4_play::walker::{Room, WayCheck};
            assert!(hold_is_door(Some(*b"DOOR"), Some(true)));
            assert!(!hold_is_door(Some(*b"DOOR"), Some(false)));
            assert!(!hold_is_door(Some(*b"DOOR"), None));
            assert!(!hold_is_door(Some(*b"STAT"), Some(true)));
            let w = Ok(Way {
                points: vec![[0.0, 0.0, 0.0], [400.0, 0.0, 0.0], [400.0, 600.0, 0.0]],
                length: 1000.0,
                cells: 1,
                meshes: 1,
                triangles: 1,
                expanded: 0,
                snapped: [0.0, 0.0],
                crossings: Vec::new(),
                narrows: Vec::new(),
                narrow_half: Vec::new(),
            });
            let c = WayCheck {
                checked: 300.0,
                whole: false,
                refused: Some(([300.0, 0.0, 0.0], None, None)),
                wall: None,
                room: Some(Room::Left),
                rewalk: None,
            };
            let to = [400.0, 600.0, 0.0];
            let door = route_line_door(
                [0.0; 3],
                Some(0.0),
                &Aim::Target(to),
                Some(&w),
                Some(&c),
                true,
            );
            // The door comes before the next turn: said alone, in the
            // turn's place (since the forty-third round).
            assert_eq!(
                door,
                "objective: 721 units - a door 300 units ahead, open it (way 1000)"
            );
            let held = route_line_door(
                [0.0; 3],
                Some(0.0),
                &Aim::Target(to),
                Some(&w),
                Some(&c),
                false,
            );
            assert_eq!(
                held,
                "objective: 721 units - held 300 units ahead, pass it on the left (way 1000)"
            );
        }

        /// The 41st B at 517 s: the front door shut, the quest waiting on
        /// its use, no objective displayed and no line. The waits' line is
        /// said with no objective (forty-third round).
        #[test]
        fn with_no_objective_the_latest_quest_s_act_is_said() {
            assert_eq!(
                latest_line("objective: here - use the door (shut) 300 units ahead").as_deref(),
                Some("no objective shown - next: use the door (shut) 300 units ahead")
            );
            assert_eq!(
                latest_line(
                    "objective: here - next: enter the marked area, 1450 units to the left"
                )
                .as_deref(),
                Some("no objective shown - next: enter the marked area, 1450 units to the left")
            );
            assert_eq!(
                latest_line("objective: here - the records name no act for what comes next"),
                None
            );
            // Before the stage-setter table answers: nothing.
            assert_eq!(latest_line("objective: 0 units here"), None);
        }

        /// The 41st F read `held 176 units ahead, pass it on the left` beside
        /// `next turn 251 units to the right` and followed the turn: one
        /// instruction is said, the nearer along the way; a turn before the
        /// hold is said alone and the hold, counting down, once it is passed
        /// (forty-third round).
        #[test]
        fn a_hold_and_the_next_turn_are_never_said_together() {
            use fo4_play::objective::Aim;
            use fo4_play::route::Way;
            use fo4_play::walker::{Room, WayCheck};
            let to = [400.0, 600.0, 0.0];
            let w = Ok(Way {
                points: vec![[0.0, 0.0, 0.0], [400.0, 0.0, 0.0], to],
                length: 1000.0,
                cells: 1,
                meshes: 1,
                triangles: 1,
                expanded: 0,
                snapped: [0.0, 0.0],
                crossings: Vec::new(),
                narrows: Vec::new(),
                narrow_half: Vec::new(),
            });
            let hold = |at: [f64; 3]| WayCheck {
                checked: 0.0,
                whole: false,
                refused: Some((at, None, None)),
                wall: None,
                room: Some(Room::Left),
                rewalk: None,
            };
            let say = |feet: [f64; 3], c: &WayCheck| {
                route_line_door(feet, Some(0.0), &Aim::Target(to), Some(&w), Some(c), false)
            };
            // The hold after the turn: the turn alone.
            let after = hold([400.0, 150.0, 0.0]);
            let first = say([0.0; 3], &after);
            assert!(first.contains("next turn 400 units"), "{first}");
            assert!(!first.contains("held"), "{first}");
            // Past the turn, facing along the leg (+Y): the hold alone,
            // counting down.
            let lines: Vec<String> = [20.0, 70.0, 120.0]
                .iter()
                .map(|y| {
                    route_line_door(
                        [400.0, *y, 0.0],
                        Some(90.0),
                        &Aim::Target(to),
                        Some(&w),
                        Some(&after),
                        false,
                    )
                })
                .collect();
            for (l, n) in lines.iter().zip([130, 80, 30]) {
                assert!(
                    l.contains(&format!(
                        " - held {n} units ahead, pass it on the left (way "
                    )),
                    "{l}"
                );
                assert!(!l.contains("next turn"), "{l}");
            }
            // The hold before the turn: the hold alone.
            let before = say([0.0; 3], &hold([200.0, 0.0, 0.0]));
            assert!(
                before.contains(" - held 200 units ahead, pass it on the left (way "),
                "{before}"
            );
            assert!(!before.contains("next turn"), "{before}");
        }

        /// The 40th later starts: the run's own second stood at its last
        /// event (3205.904 s at the fork) while the person stood or walked
        /// where nothing was due, so the window's aid waited for ever; it
        /// starts once the input handed to the run reaches the second, the
        /// run's second wherever it stands (forty-second round).
        #[test]
        fn a_later_start_s_aid_starts_with_the_input_while_the_run_has_nothing_due() {
            // Seeking: the run and the input still far from the second.
            assert!(seek_waits(Some(3206.0), 812.7, 812.7));
            // The last slice before the first key ends just short of it.
            assert!(!seek_waits(Some(3206.0), 3205.904, 3205.904));
            // After the key the input goes on; the run's second stays at
            // its last event (nothing due where the person stands).
            assert!(!seek_waits(Some(3206.0), 3205.904, 3206.25));
            assert!(!seek_waits(Some(3206.0), 3205.904, 3449.4));
            assert!(!seek_waits(Some(1766.0), 1765.7, 2015.9));
            // No later start: nothing waits.
            assert!(!seek_waits(None, 0.0, 0.0));
        }

        /// The 39th later starts: the seek drawn as `preparing: S of T s`,
        /// the clock held at the hand-over until a key, a look alone not
        /// one (forty-first round).
        #[test]
        fn a_later_start_waits_for_the_first_key_and_says_so() {
            use fo4_play::input::{Command, Key};
            assert!(!from_released(FROM_SETTLE_SECONDS + 600.0, false));
            assert!(!from_released(1.0, true));
            assert!(from_released(FROM_SETTLE_SECONDS, true));
            assert!(!has_key(&[Command::Face(90.0), Command::Pitch(-5.0)]));
            assert!(has_key(&[
                Command::Face(90.0),
                Command::Key(Key::Forward, true)
            ]));
            assert!(has_key(&[Command::Activate]));
            assert_eq!(
                from_words(FromStage::Preparing {
                    now: 812.7,
                    at: 3206.0
                }),
                "preparing: 812 of 3206 s"
            );
            assert_eq!(
                from_words(FromStage::Preparing {
                    now: 3206.4,
                    at: 3206.0
                }),
                "preparing: 3206 of 3206 s"
            );
            assert_eq!(from_words(FromStage::Ready), "ready - press any key");
            // No cell is loaded while the seek is short of its second.
            assert!(seek_short(false, false, 812.0, 3206.0, false));
            assert!(!seek_short(false, false, 3206.0, 3206.0, false));
            assert!(!seek_short(false, false, 3205.9, 3206.0, true));
            assert!(!seek_short(false, true, 812.0, 3206.0, false));
            assert!(!seek_short(true, false, 812.0, 3206.0, false));
        }

        #[test]
        fn play_from_opens_the_gate_to_its_second_and_never_lowers_it() {
            let gate = Gate::default();
            // Busy frames are owed at most GATE_BUSY_MAX; the open is not.
            gate.open_to(745.0);
            assert!(gate.wait(745.0));
            assert!(!gate.waits_at(745.0));
            gate.state.lock().unwrap().waiting = true;
            assert!(gate.waits_at(745.0) && !gate.waits_at(746.0));
            gate.state.lock().unwrap().waiting = false;
            gate.open_to(10.0);
            gate.open_to(f64::NAN);
            assert_eq!(gate.state.lock().unwrap().horizon, 745.0);
        }

        /// A command made at a later start's second, before the clock
        /// runs, is given after that second (the walker knows the recorded
        /// commands up to it): never at it.
        #[test]
        fn a_command_at_the_hand_over_second_is_given_after_it() {
            use fo4_play::input::{Command, Key};
            let gate = Gate::default();
            gate.open_to(2705.0);
            let (given, clock) = gate.submit(0.0, 1.0, vec![Command::Key(Key::Run, true)]);
            assert!(given.is_empty());
            assert_eq!(clock, 2705.0);
            let (given, _) = gate.submit(0.016, 1.1, vec![]);
            assert_eq!(given.len(), 1);
            assert!(given[0].t > 2705.0, "{}", given[0].t);
        }

        #[test]
        fn the_gate_holds_the_run_until_the_window_draws_that_far() {
            let gate = Arc::new(Gate::default());
            // Frames drawn while the run is busy (not waiting): owed, at
            // most GATE_BUSY_MAX; no time from a frame of no finite or a
            // negative length.
            for _ in 0..4 {
                gate.advance(0.25);
            }
            gate.advance(f64::NAN);
            gate.advance(-1.0);
            let (first, waited) = channel();
            let g = gate.clone();
            let run = std::thread::spawn(move || {
                // The owed 0.25 s let the first slice go at once.
                let _ = first.send(g.wait(GATE_BUSY_MAX));
                // The next waits for the window's frames.
                g.wait(1.0)
            });
            assert!(waited.recv().unwrap());
            // Frames of 0.25 s until the run is through (it waits between).
            let mut n = 0;
            while !run.is_finished() && n < 10_000 {
                gate.advance(0.25);
                n += 1;
                std::thread::yield_now();
            }
            assert!(run.join().unwrap());
            let h = gate.state.lock().unwrap().horizon;
            assert!(h >= 1.0, "{h}");
            // The window closed: a run waiting is let go, refused.
            gate.stop();
            assert!(!gate.wait(h + 1.0));
        }

        #[test]
        fn commands_made_while_the_clock_stands_are_given_when_it_runs() {
            use fo4_play::input::{Command, Key};
            let gate = Gate::default();
            // The walker waits: the clock runs with the frames.
            gate.state.lock().unwrap().waiting = true;
            let (e, t) = gate.submit(0.5, 0.0, vec![Command::Key(Key::Forward, true)]);
            assert_eq!((e.len(), t), (1, 0.5));
            // The walker is busy (a walking world built again): owed at
            // most GATE_BUSY_MAX, then the clock stands; the person lets W
            // go, taps S (0.4 s) and looks twice while it stands.
            gate.state.lock().unwrap().waiting = false;
            let (e, t) = gate.submit(0.25, 1.0, vec![]);
            assert_eq!((e.len(), t), (0, 0.75));
            for (wall, c) in [
                (
                    2.0,
                    vec![Command::Key(Key::Forward, false), Command::Face(10.0)],
                ),
                (
                    3.0,
                    vec![Command::Key(Key::Back, true), Command::Face(20.0)],
                ),
                (3.4, vec![Command::Key(Key::Back, false)]),
            ] {
                let (e, t) = gate.submit(1.0 / 60.0, wall, c);
                assert!(e.is_empty());
                assert_eq!(t, 0.75);
            }
            // A cell loads (no time), D pressed.
            let (e, _) = gate.submit(0.0, 9.0, vec![Command::Key(Key::Right, true)]);
            assert!(e.is_empty());
            // The run waits again: the clock runs; the commands come in
            // their order, spread as made (each gap at most
            // DEFERRED_GAP_MAX: the tap of S keeps its 0.4 s), the looks
            // kept to the last, this frame's after them.
            gate.state.lock().unwrap().waiting = true;
            let (e, t) = gate.submit(0.1, 9.5, vec![Command::Pitch(-5.0)]);
            assert!((t - 0.85).abs() < 1e-12);
            let got: Vec<(f64, Command)> = e.iter().map(|x| (x.t, x.command)).collect();
            let at = |x: f64, after: f64| (x - 0.85f64 - after).abs() < 1e-9;
            assert_eq!(got.len(), 6, "{got:?}");
            assert!(at(got[0].0, 0.0) && got[0].1 == Command::Key(Key::Forward, false));
            assert!(at(got[1].0, 0.5) && got[1].1 == Command::Key(Key::Back, true));
            assert!(at(got[2].0, 0.5) && got[2].1 == Command::Face(20.0));
            assert!(at(got[3].0, 0.9) && got[3].1 == Command::Key(Key::Back, false));
            assert!(at(got[4].0, 1.4) && got[4].1 == Command::Key(Key::Right, true));
            assert!(at(got[5].0, 1.4) && got[5].1 == Command::Pitch(-5.0));
            // The next frame's commands go after them; the queue is in
            // the order of the seconds.
            let (e, _) = gate.submit(0.1, 9.6, vec![Command::Key(Key::Right, false)]);
            assert!(at(e[0].t, 1.4));
            let q = gate.state.lock().unwrap().queued.clone();
            assert!(q.windows(2).all(|w| w[0].t <= w[1].t));
            assert_eq!(q.len(), 8);
        }

        #[test]
        fn the_exposure_is_measured_from_the_walkers_eye() {
            let mut s = Seen::default();
            assert!(eye_look(&s).is_none());
            s.feet = Some([1.0, 2.0, 3.0]);
            s.heading = Some(90.0);
            let (eye, look) = eye_look(&s).unwrap();
            assert_eq!(eye[2], 3.0 + fo4_walk::Params::PROVISIONAL.eye_height);
            assert!((look[1] - eye[1] - 100.0).abs() < 1e-9 && (look[0] - eye[0]).abs() < 1e-9);
        }

        #[test]
        fn the_cues_wait_on_the_input_clock_while_the_run_has_no_event() {
            // The run's last event at 2225.8 s, the input handed to it up
            // to 2260 s: 34.2 s without progress, past the wait.
            let now = cue_clock(2225.8, 2260.0);
            assert!(now - 2225.8 >= CUE_AFTER);
            // Before any slice the run's own second stands.
            assert_eq!(cue_clock(12.5, 0.0), 12.5);
        }

        #[test]
        fn only_a_change_of_quest_state_is_progress_for_the_cues() {
            use fo4_vm::quest::Change;
            let mut obj = BTreeMap::new();
            // A stage set again and refused, over and over: no progress.
            let refused = vec![(3, Change::StageRepeatRefused(30)); 5];
            let (counts, skipped) = quest_progress(&refused, &mut obj);
            assert!(!counts && skipped.len() == 5);
            // An objective shown: progress; shown again: none.
            let shown = [(3, Change::Objective(0, 10, Some(true)))];
            assert!(quest_progress(&shown, &mut obj).0);
            let (counts, skipped) = quest_progress(&shown, &mut obj);
            assert!(!counts && skipped == ["an objective set to the value it had"]);
            // Hidden, or another quest's: progress.
            assert!(quest_progress(&[(3, Change::Objective(0, 10, Some(false)))], &mut obj).0);
            assert!(quest_progress(&[(4, Change::Objective(0, 10, Some(false)))], &mut obj).0);
            // A stage set among refusals: progress.
            let mixed = [
                (3, Change::StageRepeatRefused(30)),
                (3, Change::StageSet(40)),
            ];
            assert!(quest_progress(&mixed, &mut obj).0);
            // The same stage set again (a repeatable stage): no progress.
            let again = quest_progress(&[(3, Change::StageSet(40))], &mut obj);
            assert!(!again.0 && again.1 == ["a stage set again"]);
            assert!(quest_progress(&[(5, Change::Started)], &mut obj).0);
        }

        #[test]
        fn the_objective_aid_says_how_far_and_which_side_or_elsewhere() {
            use fo4_play::objective::Aim;
            // Heading +X: a target 2400 units ahead and 30 degrees left.
            let to = [
                2400.0 * 30f64.to_radians().cos(),
                2400.0 * 30f64.to_radians().sin(),
                0.0,
            ];
            assert_eq!(
                aim_line([0.0; 3], Some(0.0), &Aim::Target(to)),
                "objective: 2400 units ahead, bear left"
            );
            assert_eq!(
                aim_line([0.0; 3], Some(0.0), &Aim::Door([0.0, -300.0, 0.0])),
                "objective: door 300 units to the right"
            );
            assert_eq!(
                aim_line([0.0; 3], Some(0.0), &Aim::Elsewhere),
                "objective: elsewhere"
            );
            assert!(CUE_AGAIN.starts_with(" - "));
        }

        #[test]
        fn a_line_is_spoken_to_the_target_aimed_at_not_the_first() {
            let k = |id| FormKey {
                plugin: "t.esm".into(),
                object_id: id,
            };
            let space = k(1);
            let at = vec![
                (space.clone(), [0.0, 3600.0, 0.0]),
                (space, [10.0, 0.0, 0.0]),
            ];
            let refs = vec![k(5), k(6)];
            assert_eq!(aimed_reference(&at, &refs, [10.0, 0.0, 0.0]), Some(k(6)));
            assert_eq!(aimed_reference(&at, &refs, [1.0, 1.0, 1.0]), None);
        }

        #[test]
        fn at_the_target_the_line_names_what_comes_next() {
            use fo4_play::waits::Act;
            // Heading +X: a trigger 300 units to the left, then a thing to
            // use with no place in this space: one act, the first.
            let acts: Vec<HereAct> = vec![
                (Act::Enter, None, Some([0.0, 300.0, 0.0]), None),
                (Act::Use, Some("Terminal".into()), None, None),
                (Act::Talk, Some("Mr. Someone".into()), None, None),
            ];
            assert_eq!(
                here_line([0.0; 3], Some(0.0), &acts),
                "objective: here - enter the marked place 300 units to the left"
            );
            // Only acts the play mode does not give the run: said so.
            let fights: Vec<HereAct> = vec![
                (
                    Act::Defeat,
                    Some("Creature".into()),
                    Some([5.0, 0.0, 0.0]),
                    None,
                ),
                (
                    Act::Defeat,
                    Some("Creature".into()),
                    Some([5.0, 0.0, 0.0]),
                    None,
                ),
            ];
            assert_eq!(
                here_line([0.0; 3], Some(0.0), &fights),
                "objective: here - defeat Creature (not run in this build)"
            );
            assert_eq!(
                here_line([0.0; 3], Some(0.0), &[]),
                "objective: here - the records name no act for what comes next"
            );
        }

        /// The 35th session's first `here` named places thousands of units
        /// away, and the house's fight said `defeat it`: only what stands
        /// within reach, and a subject with no name said by its kind. The
        /// 36th's home marker listed two acts: one now, the first the
        /// stages wait for.
        #[test]
        fn at_the_target_only_what_is_near_is_named_and_never_a_bare_it() {
            use fo4_play::waits::Act;
            let far_then_near: Vec<HereAct> = vec![
                (Act::Enter, None, Some([0.0, 3215.0, 0.0]), None),
                (
                    Act::Talk,
                    Some("Officer".into()),
                    Some([400.0, 0.0, 0.0]),
                    None,
                ),
                (Act::Use, None, Some([0.0, -100.0, 0.0]), None),
            ];
            assert_eq!(
                here_line([0.0; 3], Some(0.0), &far_then_near),
                "objective: here - talk to Officer 400 units ahead"
            );
            let fight: Vec<HereAct> = vec![(Act::Defeat, None, None, None)];
            let line = here_line([0.0; 3], Some(0.0), &fight);
            assert_eq!(
                line,
                "objective: here - defeat - nothing to fight here in this build"
            );
            assert!(!line.contains(" it"));
        }

        /// The 38th session's person stood on the lift's disk with no line
        /// while the run waited for a distance registration: the step into
        /// it is said with the units left (rounded up, a few units too) and
        /// the side, and nothing once inside.
        #[test]
        fn the_step_into_a_waited_distance_is_said_until_inside() {
            let w = fo4_play::step::Wait {
                reference: FormKey {
                    plugin: "t.esm".into(),
                    object_id: 1,
                },
                at: [500.0, 0.0, 0.0],
                within: 100.0,
                since: 0.0,
            };
            assert_eq!(
                step_line([100.0, 0.0, 0.0], Some(0.0), &w).as_deref(),
                Some("objective: step 300 units ahead (the run waits for you within 100 units of a placed mark there)")
            );
            let few = step_line([396.5, 0.0, 0.0], Some(90.0), &w).unwrap();
            assert!(
                few.starts_with("objective: step 4 units to the right"),
                "{few}"
            );
            assert_eq!(step_line([420.0, 0.0, 0.0], Some(0.0), &w), None);
        }

        /// The 36th's `nothing it names within 512 units` left the act
        /// unclear, and `enter the marked place` did not say which place:
        /// what the stages wait for in general words when none of it is
        /// near, and the subject's kind and state when known.
        #[test]
        fn the_waits_line_says_what_it_waits_for_and_the_kind_of_place() {
            use fo4_play::waits::Act;
            let only_far: Vec<HereAct> = vec![
                (Act::Enter, None, Some([0.0, 3215.0, 0.0]), None),
                (Act::Talk, None, Some([0.0, -4000.0, 0.0]), None),
                (Act::Enter, None, Some([900.0, 0.0, 0.0]), None),
            ];
            let line = here_line([0.0; 3], Some(0.0), &only_far);
            assert_eq!(
                line,
                "objective: here - next: entering a place or talking to someone, not here (none within 512 units)"
            );
            assert!(!line.contains("nothing it names"));
            // The 37th's `entering a place, not here`: where the records
            // give the place's kind, the nearest is named with its
            // distance and side.
            let far_area: Vec<HereAct> = vec![
                (Act::Talk, None, Some([0.0, -4000.0, 0.0]), None),
                (
                    Act::Enter,
                    None,
                    Some([0.0, 1450.0, 0.0]),
                    Some("marked area".into()),
                ),
            ];
            assert_eq!(
                here_line([0.0; 3], Some(0.0), &far_area),
                "objective: here - next: enter the marked area, 1450 units to the left"
            );
            let door: Vec<HereAct> = vec![(
                Act::Enter,
                None,
                Some([300.0, 0.0, 0.0]),
                Some("door (shut)".into()),
            )];
            assert_eq!(
                here_line([0.0; 3], Some(0.0), &door),
                "objective: here - enter the door (shut) 300 units ahead"
            );
            let area: Vec<HereAct> = vec![(
                Act::Enter,
                None,
                Some([10.0, 0.0, 0.0]),
                Some("marked area".into()),
            )];
            assert_eq!(
                here_line([0.0; 3], Some(0.0), &area),
                "objective: here - enter the marked area"
            );
        }

        #[test]
        fn the_objective_route_names_the_next_turn_beside_the_distance() {
            use fo4_play::objective::Aim;
            use fo4_play::route::Way;
            let way = |points: Vec<[f64; 3]>| Way {
                length: 0.0,
                points,
                cells: 1,
                meshes: 1,
                triangles: 1,
                expanded: 1,
                snapped: [0.0; 2],
                crossings: Vec::new(),
                narrows: Vec::new(),
                narrow_half: Vec::new(),
            };
            // Heading +X; the target 1000 units ahead, behind a wall the way
            // goes round: first 400 units to the left, then on.
            let to = [1000.0, 0.0, 0.0];
            let w = Ok(way(vec![
                [0.0, 0.0, 0.0],
                [0.0, 400.0, 0.0],
                [1000.0, 400.0, 0.0],
                to,
            ]));
            assert_eq!(
                route_line([0.0; 3], Some(0.0), &Aim::Target(to), Some(&w)),
                "objective: 1000 units - next turn 400 units to the left, then turn right (way 1800)"
            );
            // Past the last corner: the end's side and the way left.
            assert_eq!(
                route_line(
                    [1000.0, 390.0, 0.0],
                    Some(-90.0),
                    &Aim::Target(to),
                    Some(&w)
                ),
                "objective: 390 units ahead (way 390)"
            );
            // None found: the straight line, said so.
            let none: Result<Way, String> = Err("no stored way joins them".into());
            assert_eq!(
                route_line([0.0; 3], Some(0.0), &Aim::Door(to), Some(&none)),
                "objective: door 1000 units ahead (no stored way: straight line)"
            );
            // No answer yet: today's words.
            assert_eq!(
                route_line([0.0; 3], Some(0.0), &Aim::Target(to), None),
                aim_line([0.0; 3], Some(0.0), &Aim::Target(to))
            );
        }

        /// The 37th A's lift: the way was asked at the foot of the shaft,
        /// where no stored mesh lies, and not again at the top (the feet
        /// had not moved on the ground). A ride up asks again; so does a
        /// short walk after an answer of no way.
        #[test]
        fn the_way_is_asked_again_after_a_ride_and_after_no_way() {
            let space = FormKey {
                plugin: "a.esm".into(),
                object_id: 1,
            };
            let to = [5000.0, 0.0, 0.0];
            let from = [0.0, 0.0, 0.0];
            let asked = Some((&space, from, to));
            assert!(route_renew(None, false, false, &space, to, from));
            assert!(!route_renew(
                asked,
                false,
                false,
                &space,
                to,
                [100.0, 0.0, 0.0]
            ));
            // Up the lift: 1000 units, nothing on the ground.
            assert!(route_renew(
                asked,
                false,
                false,
                &space,
                to,
                [0.0, 0.0, 1000.0]
            ));
            // No way found: 80 units on asks again, 40 do not.
            assert!(route_renew(
                asked,
                true,
                false,
                &space,
                to,
                [80.0, 0.0, 0.0]
            ));
            assert!(!route_renew(
                asked,
                true,
                false,
                &space,
                to,
                [40.0, 0.0, 0.0]
            ));
            assert!(!route_renew(
                asked,
                false,
                false,
                &space,
                to,
                [80.0, 0.0, 0.0]
            ));
            // Held a while 100 units on: asked again from there, once.
            assert!(route_renew(
                asked,
                false,
                true,
                &space,
                to,
                [100.0, 0.0, 0.0]
            ));
            let here = Some((&space, [100.0, 0.0, 0.0], to));
            assert!(!route_renew(
                here,
                false,
                true,
                &space,
                to,
                [100.0, 0.0, 0.0]
            ));
        }

        /// The 39th F's `held 186 units ahead`, gone after 85 units toward
        /// it: a hold said is said again on a newer way whose check passes
        /// it, counting down, until the feet pass it (forty-first round).
        #[test]
        fn a_hold_said_stays_until_passed_and_counts_down() {
            use fo4_play::route::{Ask, Way};
            use fo4_play::walker::{Room, WayCheck};
            let space = FormKey {
                plugin: "a.esm".into(),
                object_id: 0x3c,
            };
            let way = |points: Vec<[f64; 3]>| {
                (
                    Ask {
                        space: space.clone(),
                        from: points[0],
                        to: points[points.len() - 1],
                        avoid: Vec::new(),
                        wet: 1.0,
                        off_road: 1.0,
                        ahead: None,
                        after_return: false,
                    },
                    Ok(Way {
                        length: 0.0,
                        points,
                        cells: 1,
                        meshes: 1,
                        triangles: 1,
                        expanded: 1,
                        snapped: [0.0; 2],
                        crossings: Vec::new(),
                        narrows: Vec::new(),
                        narrow_half: Vec::new(),
                    }),
                )
            };
            let first = way(vec![[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0]]);
            let held = WayCheck {
                checked: 186.0,
                whole: false,
                refused: Some(([186.0, 0.0, 0.0], None, None)),
                wall: None,
                room: Some(Room::Right),
                rewalk: None,
            };
            let mut said = None;
            // The shown way's own check holds: said as it is, and kept.
            assert!(hold_kept(&mut said, &space, [0.0; 3], Some(&first), Some(&held)).is_none());
            assert!(said.is_some());
            // 85 units on, a newer way from there whose check passes the
            // place 40 units beside it: the hold still said, 94 left along it.
            let newer = way(vec![
                [85.0, 0.0, 0.0],
                [186.0, -40.0, 0.0],
                [1000.0, 0.0, 0.0],
            ]);
            let passes = WayCheck {
                checked: 900.0,
                whole: true,
                refused: None,
                wall: None,
                room: None,
                rewalk: None,
            };
            let k = hold_kept(
                &mut said,
                &space,
                [85.0, 0.0, 0.0],
                Some(&newer),
                Some(&passes),
            )
            .expect("the hold still said");
            assert_eq!(k.room, Some(Room::Right));
            let left = |k: &WayCheck| {
                fo4_play::route::along(
                    match &newer.1 {
                        Ok(w) => &w.points,
                        Err(_) => unreachable!(),
                    },
                    [85.0, 0.0, 0.0],
                    k.refused.as_ref().unwrap().0,
                )
            };
            assert!((left(&k) - 94.0).abs() < 5.0, "{}", left(&k));
            // Past it: gone.
            assert!(hold_kept(
                &mut said,
                &space,
                [300.0, 0.0, 0.0],
                Some(&newer),
                Some(&passes)
            )
            .is_none());
            assert!(said.is_none());
            // A way that runs elsewhere lets it go too.
            let mut said = Some(fo4_play::route::HoldSaid {
                space: space.clone(),
                at: [186.0, 0.0, 0.0],
                side: None,
            });
            let away = way(vec![[85.0, 0.0, 0.0], [85.0, 900.0, 0.0]]);
            assert!(hold_kept(
                &mut said,
                &space,
                [85.0, 0.0, 0.0],
                Some(&away),
                Some(&passes)
            )
            .is_none());
            assert!(said.is_none());
        }

        /// The session's refused places go with every later request in
        /// their space, before the request's own (forty-first round).
        #[test]
        fn a_request_leaves_out_the_sessions_refused_places() {
            let key = |object_id: u32| FormKey {
                plugin: "a.esm".into(),
                object_id,
            };
            let (a, b) = (key(0x3c), key(0x3d));
            let mut r = fo4_play::route::Refused::default();
            assert!(r.remember(&a, [10.0, 0.0, 0.0]));
            assert!(r.remember(&b, [99.0, 0.0, 0.0]));
            assert_eq!(
                with_session(&r, &a, &[], &[[5.0, 5.0, 0.0]]),
                vec![[10.0, 0.0, 0.0], [5.0, 5.0, 0.0]]
            );
            assert_eq!(with_session(&r, &b, &[], &[]), vec![[99.0, 0.0, 0.0]]);
            // A door drawn as stored whatever its state is left out of
            // every request (since the fifty-third round).
            assert_eq!(
                with_session(&r, &a, &[[40.0, 0.0, 0.0]], &[[5.0, 5.0, 0.0]]),
                vec![[10.0, 0.0, 0.0], [40.0, 0.0, 0.0], [5.0, 5.0, 0.0]]
            );
        }

        /// The way's check against the walking world is said in its
        /// brackets: walked whole, as far as the walking world goes, or
        /// held where it was refused.
        #[test]
        fn the_ways_check_is_said_beside_the_way() {
            use fo4_play::objective::Aim;
            use fo4_play::route::Way;
            use fo4_play::walker::WayCheck;
            let to = [1000.0, 0.0, 0.0];
            let w = Ok(Way {
                length: 0.0,
                points: vec![[0.0, 0.0, 0.0], [0.0, 400.0, 0.0], [1000.0, 400.0, 0.0], to],
                cells: 1,
                meshes: 1,
                triangles: 1,
                expanded: 1,
                snapped: [0.0; 2],
                crossings: Vec::new(),
                narrows: Vec::new(),
                narrow_half: Vec::new(),
            });
            let line = |c: WayCheck| {
                route_line_checked([0.0; 3], Some(0.0), &Aim::Target(to), Some(&w), Some(&c))
            };
            let part = WayCheck {
                checked: 650.0,
                whole: false,
                refused: None,
                wall: None,
                room: None,
                rewalk: None,
            };
            assert_eq!(
                line(part.clone()),
                "objective: 1000 units - next turn 400 units to the left, then turn right (way 1800, checked 650 units ahead)"
            );
            assert!(line(WayCheck {
                whole: true,
                ..part.clone()
            })
            .ends_with("(way 1800, checked)"));
            assert!(line(WayCheck {
                refused: Some(([0.0, 300.0, 0.0], None, None)),
                checked: 300.0,
                ..part.clone()
            })
            .ends_with(" - held 300 units to the left (way 1800)"));
            // The 37th's sides: said where a walk round the place found
            // room; since the forty-fifth round no side to try (round 44's
            // `try passing it on the right` from the contact's normal) but,
            // where the walker's own test passes none, how far to back off.
            // The place lies to the left of the facing (+X) on the way's
            // first leg.
            use fo4_play::walker::Room;
            let held = |room: Option<Room>| {
                line(WayCheck {
                    refused: Some(([0.0, 300.0, 0.0], None, None)),
                    checked: 300.0,
                    wall: Some([1.0, 0.0, 0.0]),
                    room,
                    ..part.clone()
                })
            };
            assert!(held(None).ends_with(" - held 300 units to the left (way 1800)"));
            assert_eq!(
                held(Some(Room::Right)),
                "objective: 1000 units - held 300 units to the left, pass it on the right (way 1800)"
            );
            assert!(held(Some(Room::Left))
                .ends_with("held 300 units to the left, pass it on the left (way 1800)"));
            // Since the forty-ninth round a back-off is said only within its
            // own distance of the place (`words::room_words_from`): 300
            // units before it, its side alone, or nothing.
            assert!(held(Some(Room::Back {
                units: 64,
                left: Some(true)
            }))
            .ends_with("held 300 units to the left, pass it on the left (way 1800)"));
            assert!(held(Some(Room::Back {
                units: 200,
                left: None
            }))
            .ends_with(" - held 300 units to the left (way 1800)"));
            assert!(held(Some(Room::Out { turn: 90 }))
                .ends_with("held 300 units to the left, way out: to the left (way 1800)"));
            // No room known: no side, never `turn back` while the way is
            // checked up to the hold (the 39th B's open gate, since the
            // forty-first round).
            assert!(held(Some(Room::Neither)).ends_with(" - held 300 units to the left (way 1800)"));
            assert!(!held(Some(Room::Neither)).contains("turn back"));
            // The 37th's `held 4318 units ahead`: too far to say; and the
            // held place counts down as the walker walks toward it (B's
            // `held 57` stayed 57).
            let far = WayCheck {
                refused: Some(([700.0, 400.0, 0.0], None, None)),
                checked: 1100.0,
                ..part.clone()
            };
            assert_eq!(
                line(far.clone()),
                "objective: 1000 units - next turn 400 units to the left, then turn right (way 1800)"
            );
            let near = route_line_checked(
                [0.0, 400.0, 0.0],
                Some(0.0),
                &Aim::Target(to),
                Some(&w),
                Some(&far),
            );
            assert!(!near.contains("held"), "{near}");
            let nearer = route_line_checked(
                [300.0, 400.0, 0.0],
                Some(0.0),
                &Aim::Target(to),
                Some(&w),
                Some(&far),
            );
            assert!(nearer.contains(" - held 400 units ahead (way "), "{nearer}");
            assert!(!nearer.contains("next turn"), "{nearer}");
            // A side from the contact's normal is what the walk tries
            // first.
            let pts = [[0.0, 0.0, 0.0], [0.0, 400.0, 0.0]];
            assert_eq!(
                room_first(&pts, [0.0, 300.0, 0.0], Some([1.0, 0.0, 0.0])),
                Some(Room::Right)
            );
            assert_eq!(room_first(&pts, [0.0, 300.0, 0.0], None), None);
            // No way: no check said.
            let none: Result<Way, String> = Err("no stored way joins them".into());
            assert_eq!(
                route_line_checked([0.0; 3], Some(0.0), &Aim::Target(to), Some(&none), None),
                "objective: 1000 units ahead (no stored way: straight line)"
            );
        }

        /// The 43rd L stood at a creek reading `next turn 627 units ahead`
        /// and could not tell where to cross. Water the way crosses before
        /// its next turn is said first, with where it lies; not past the
        /// turn, nor once left behind.
        #[test]
        fn water_the_way_crosses_is_said_before_the_turn() {
            use fo4_play::objective::Aim;
            use fo4_play::route::Way;
            let to = [0.0, 3000.0, 0.0];
            let way = |crossings: Vec<[[f64; 3]; 2]>| {
                Ok(Way {
                    length: 0.0,
                    points: vec![
                        [0.0, 0.0, 0.0],
                        [0.0, 1200.0, 0.0],
                        [600.0, 1200.0, 0.0],
                        to,
                    ],
                    cells: 1,
                    meshes: 1,
                    triangles: 1,
                    expanded: 1,
                    snapped: [0.0; 2],
                    crossings,
                    narrows: Vec::new(),
                    narrow_half: Vec::new(),
                })
            };
            let creek = way(vec![[[0.0, 400.0, 0.0], [0.0, 520.0, 0.0]]]);
            let say = |feet: [f64; 3], w: &Result<Way, String>| {
                route_line(feet, Some(90.0), &Aim::Target(to), Some(w))
            };
            assert!(
                say([0.0, 0.0, 0.0], &creek).contains(
                    " - cross the water 400 units ahead, then next turn 1200 units ahead, then turn right (way "
                ),
                "{}",
                say([0.0, 0.0, 0.0], &creek)
            );
            assert!(
                say([0.0, 450.0, 0.0], &creek).contains(" - cross the water here, then next turn ")
            );
            let past = say([0.0, 700.0, 0.0], &creek);
            assert!(!past.contains("water"), "{past}");
            // Beyond the next turn: the turn alone.
            let later = way(vec![[[300.0, 1200.0, 0.0], [400.0, 1200.0, 0.0]]]);
            assert!(!say([0.0, 0.0, 0.0], &later).contains("water"));
            // No crossing: as before.
            assert!(!say([0.0, 0.0, 0.0], &way(Vec::new())).contains("water"));
        }

        /// The 43rd F, held at a low piece, bore right as the line said and
        /// stood held, then read the same hold with the other side. The way
        /// round a hold comes from the walker's own test from its feet; it
        /// stays while the feet stay at the same obstacle, and is found
        /// again, the other side first, only after the side said was tried
        /// (the feet went toward it) and a new hold came.
        #[test]
        fn the_way_round_a_hold_stays_until_its_side_is_tried() {
            use fo4_play::walker::{GoRound, Held};
            let hold = |since: f64, at: [f64; 3]| Held {
                since,
                at,
                top: Some(20.0),
                edge: false,
                toward: Some([1.0, 0.0]),
                source: None,
            };
            let mut kept = GoRoundState::default();
            let calls = std::cell::RefCell::new(Vec::new());
            let probe = |left: bool| {
                let calls = &calls;
                move |f: [f64; 3], d: [f64; 2], prefer: Option<bool>, _no_back: bool| {
                    calls.borrow_mut().push((f, d, prefer));
                    Some(GoRound {
                        back: 0.0,
                        left: Some(left),
                        turn: 0.0,
                        aside: 0.0,
                        not_through: false,
                        gate: None,
                    })
                }
            };
            let feet = [0.0, 0.0, 0.0];
            // Not held long enough: nothing found, nothing said.
            assert_eq!(
                go_round_kept(
                    &mut kept,
                    Some(hold(10.0, feet)),
                    feet,
                    Some(0.0),
                    10.2,
                    crate::hud::HELD_SECONDS,
                    probe(true)
                ),
                None
            );
            assert!(calls.borrow().is_empty());
            // Held: found once, facing the heading (+X).
            assert_eq!(
                go_round_kept(
                    &mut kept,
                    Some(hold(10.0, feet)),
                    feet,
                    Some(0.0),
                    10.6,
                    crate::hud::HELD_SECONDS,
                    probe(true)
                )
                .as_deref(),
                Some("on the left")
            );
            assert_eq!(calls.borrow().len(), 1);
            assert!((calls.borrow()[0].1[0] - 1.0).abs() < 1e-9);
            // Turning (the line naming the way's turn on the other side) and
            // a few units of shuffle at the same obstacle: the same words, no
            // new test.
            let near = [3.0, -6.0, 0.0];
            for heading in [-40.0, 40.0] {
                assert_eq!(
                    go_round_kept(
                        &mut kept,
                        Some(hold(11.5, near)),
                        near,
                        Some(heading),
                        12.5,
                        crate::hud::HELD_SECONDS,
                        probe(false)
                    )
                    .as_deref(),
                    Some("on the left")
                );
            }
            assert_eq!(calls.borrow().len(), 1);
            // The left tried (the feet 30 units toward +Y) and held again:
            // found again, the right preferred.
            let tried = [0.0, 30.0, 0.0];
            assert_eq!(
                go_round_kept(
                    &mut kept,
                    Some(hold(14.0, tried)),
                    tried,
                    Some(0.0),
                    14.6,
                    crate::hud::HELD_SECONDS,
                    probe(false)
                )
                .as_deref(),
                Some("on the right")
            );
            assert_eq!(calls.borrow().len(), 2);
            assert_eq!(calls.borrow()[1].2, Some(false));
            // Gone past it: nothing said once the feet are far.
            let far = [400.0, 0.0, 0.0];
            assert_eq!(
                go_round_kept(
                    &mut kept,
                    None,
                    far,
                    Some(0.0),
                    20.0,
                    crate::hud::HELD_SECONDS,
                    probe(true)
                ),
                None
            );
        }

        /// The 42nd L read `held 78 units ahead` past the fence's opening the
        /// way's check was held at: the distance counted back along the way.
        /// A held place the feet have passed is not said; one ahead is said
        /// with where it lies from the facing (the 42nd F pressed W into a
        /// wall reading `held 121 units ahead` with the place behind its
        /// left shoulder).
        #[test]
        fn a_hold_passed_is_not_said_and_one_ahead_says_where_it_lies() {
            use fo4_play::objective::Aim;
            use fo4_play::route::Way;
            use fo4_play::walker::{Room, WayCheck};
            let to = [0.0, 1000.0, 0.0];
            let w = Ok(Way {
                length: 0.0,
                points: vec![[0.0, 0.0, 0.0], [0.0, 400.0, 0.0], [600.0, 400.0, 0.0], to],
                cells: 1,
                meshes: 1,
                triangles: 1,
                expanded: 1,
                snapped: [0.0; 2],
                crossings: Vec::new(),
                narrows: Vec::new(),
                narrow_half: Vec::new(),
            });
            let hold = WayCheck {
                checked: 100.0,
                whole: false,
                refused: Some(([0.0, 100.0, 0.0], None, None)),
                wall: None,
                room: Some(Room::Right),
                rewalk: None,
            };
            let line = |feet: [f64; 3], heading: f64| {
                route_line_checked(feet, Some(heading), &Aim::Target(to), Some(&w), Some(&hold))
            };
            // Facing along the leg (+Y): ahead, counting down.
            assert!(line([0.0, 0.0, 0.0], 90.0)
                .contains(" - held 100 units ahead, pass it on the right (way "));
            assert!(line([0.0, 60.0, 0.0], 90.0)
                .contains(" - held 40 units ahead, pass it on the right (way "));
            // Facing away: where it lies.
            assert!(line([0.0, 0.0, 0.0], -90.0)
                .contains(" - held 100 units behind you, pass it on the right (way "));
            assert!(line([0.0, 0.0, 0.0], 0.0)
                .contains(" - held 100 units to the left, pass it on the right (way "));
            // Passed: not said, the next turn is.
            let past = line([300.0, 410.0, 0.0], 0.0);
            assert!(!past.contains("held"), "{past}");
            assert!(past.contains("next turn"), "{past}");
            assert_eq!(
                fo4_play::route::hold_ahead(
                    &w.as_ref().unwrap().points,
                    [300.0, 410.0, 0.0],
                    [0.0, 100.0, 0.0]
                ),
                None
            );
        }

        /// The 35th session's vault turn flipped behind the walker and the
        /// channel's junction doubled back: said plainly.
        #[test]
        fn a_turn_behind_or_sharp_is_said_plainly() {
            use fo4_play::objective::Aim;
            use fo4_play::route::Way;
            let way = |points: Vec<[f64; 3]>| Way {
                length: 0.0,
                points,
                cells: 1,
                meshes: 1,
                triangles: 1,
                expanded: 1,
                snapped: [0.0; 2],
                crossings: Vec::new(),
                narrows: Vec::new(),
                narrow_half: Vec::new(),
            };
            // Heading +X; the next corner 300 units ahead, where the way
            // doubles back to the left (a junction's far branch).
            let to = [0.0, 300.0, 0.0];
            let w = Ok(way(vec![
                [0.0, 0.0, 0.0],
                [300.0, 0.0, 0.0],
                [100.0, 150.0, 0.0],
                to,
            ]));
            assert_eq!(
                route_line([0.0; 3], Some(0.0), &Aim::Target(to), Some(&w)),
                "objective: 300 units - next turn 300 units ahead, then sharp left (way 730)"
            );
            // The corner behind the walker: turn back first.
            assert_eq!(
                route_line([0.0; 3], Some(180.0), &Aim::Target(to), Some(&w)),
                "objective: 300 units - turn back, next turn 300 units behind you, then sharp left (way 730)"
            );
            let straight = [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [200.0, 10.0, 0.0]];
            assert_eq!(turn_after(&straight, [0.0; 3], [100.0, 0.0, 0.0]), None);
            let back = [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [0.0, 5.0, 0.0]];
            assert_eq!(
                turn_after(&back, [0.0; 3], [100.0, 0.0, 0.0]),
                Some("turn back")
            );
        }

        #[test]
        fn the_cue_names_a_near_place_with_its_key_for_the_watch() {
            let line = cue_line([0.0, 0.0, 0.0], Some(0.0), [186.0, 0.0, 0.0]) + &cue_tag("a:1");
            assert_eq!(line, "Go back: 186 units ahead\ta:1");
            assert_eq!(line.split('\t').next(), Some("Go back: 186 units ahead"));
            const { assert!(CUE_REACH < 4400.0 && CUE_REACH > 186.0) };
        }

        #[test]
        fn denser_frames_come_between_the_periods() {
            assert_eq!(next_shot(0.0, 30.0, &[]), 30.0);
            let b = [[478.0, 512.0, 2.0], [725.0, 800.0, 2.0]];
            assert_eq!(next_shot(450.0, 30.0, &b), 478.0);
            assert_eq!(next_shot(478.0, 30.0, &b), 480.0);
            assert_eq!(next_shot(480.3, 30.0, &b), 482.0);
            assert_eq!(next_shot(511.0, 30.0, &b), 512.0);
            assert_eq!(next_shot(512.0, 30.0, &b), 540.0);
            assert_eq!(next_shot(720.0, 30.0, &b), 725.0);
            assert_eq!(next_shot(800.0, 30.0, &b), 810.0);
        }

        #[test]
        fn the_prompt_is_a_short_action_and_a_plain_name() {
            assert_eq!(
                prompt_posed(Some(*b"DOOR"), Some("Front Door"), false),
                "open Front Door"
            );
            assert_eq!(prompt_posed(Some(*b"DOOR"), None, false), "open DOOR");
            assert_eq!(prompt_posed(Some(*b"CONT"), Some(" "), false), "open CONT");
            assert_eq!(
                prompt_posed(Some(*b"ACTI"), Some("Console"), false),
                "use Console"
            );
            assert_eq!(prompt_posed(Some(*b"FURN"), None, false), "use");
            assert_eq!(prompt_cued("use Lamp".into(), true), "use Lamp (not drawn)");
            // A door drawn as stored whatever its state: no prompt.
            assert_eq!(prompt_offered("close Gate".into(), true), None);
            assert_eq!(
                prompt_offered("close Gate".into(), false).as_deref(),
                Some("close Gate")
            );
            assert_eq!(
                prompt_blocked(Some(*b"DOOR"), Some("Front Door")),
                "Front Door"
            );
            assert_eq!(prompt_blocked(Some(*b"DOOR"), Some(" ")), "DOOR");
            assert_eq!(prompt_blocked(None, None), "door");
            assert_eq!(prompt_cued("use Lamp".into(), false), "use Lamp");
            // The confirmation compares the counts before and after the
            // slice the activation came in (the run took it between looks).
            assert_eq!(confirm_used(false, false, (1, 2, 3), (1, 3, 3)), "used");
            assert_eq!(
                confirm_used(false, false, (1, 2, 3), (1, 2, 3)),
                "nothing happened"
            );
            assert_eq!(confirm_used(true, false, (1, 2, 3), (1, 2, 3)), "opened");
            // Only the scripts' calls grew: the press reached the target,
            // which changed no stage or scene (a script that refused it).
            assert_eq!(
                confirm_used(false, false, (1, 2, 3), (7, 2, 3)),
                "used, no stage or scene changed"
            );
            assert_eq!(confirm_used(false, false, (1, 2, 3), (7, 2, 4)), "used");
            // A door the walker left as it stands (held, its activation
            // blocked) says so, even when the caller's opens name it and
            // the run's logs grew.
            for after in [(1, 2, 3), (7, 2, 4)] {
                assert_eq!(confirm_used(true, true, (1, 2, 3), after), CONFIRM_HELD);
                assert_eq!(confirm_used(false, true, (1, 2, 3), after), CONFIRM_HELD);
            }
            assert_eq!(confirm_used(true, false, (1, 2, 3), (1, 2, 3)), "opened");
            assert!(confirm_ready(None, CONFIRM_HELD, true, false, false, 0.0));
            assert_eq!(
                confirm_text(None, CONFIRM_HELD, None, None),
                "held: left as it stands"
            );
            // A held door the person's E turned says which way.
            assert_eq!(confirm_door(Some(true), Some(false)), Some("closed"));
            assert_eq!(confirm_door(Some(false), Some(true)), Some("opened"));
            assert_eq!(confirm_door(Some(true), Some(true)), None);
            assert_eq!(confirm_door(None, Some(true)), None);
            // A held door the press met waits for its pose to turn (the
            // held doors' reading takes the toggle after the slice), then
            // says opened or closed; a door that is no held door, or one
            // that never turns, says nothing happened.
            assert!(!confirm_ready(
                None,
                "nothing happened",
                true,
                false,
                false,
                0.1
            ));
            assert!(confirm_ready(
                Some("closed"),
                "nothing happened",
                true,
                false,
                false,
                0.1
            ));
            assert!(confirm_ready(
                None,
                "nothing happened",
                false,
                false,
                false,
                0.0
            ));
            assert!(confirm_ready(
                None,
                "nothing happened",
                true,
                false,
                false,
                CONFIRM_WAIT
            ));
            assert_eq!(
                confirm_text(Some("closed"), "nothing happened", None, None),
                "closed"
            );
            // A stage the press set waits for the line it starts, whose
            // text the confirmation carries in the run's own words.
            assert!(!confirm_ready(None, "used", false, false, false, 0.2));
            assert!(confirm_ready(None, "used", false, true, false, 0.2));
            // The scripts named what the press activated: at once (the
            // exit console after the device, seventeenth session).
            assert!(confirm_ready(None, "used", false, false, true, 0.2));
            assert!(confirm_ready(
                None,
                "used",
                false,
                false,
                false,
                CONFIRM_WAIT
            ));
            assert_eq!(
                confirm_text(None, "used", None, Some("Needs the key. Have a nice day.")),
                "used: \"Needs the key. Have a nice day.\""
            );
            assert_eq!(
                confirm_text(None, "used", Some("Lever"), None),
                "used (Lever activated)"
            );
            // The cue toward a place: its distance on the ground and its
            // side from the heading (+X is heading 0, +Y is 90).
            assert_eq!(
                cue_line([0.0, 0.0, 0.0], Some(0.0), [400.0, 300.0, 50.0]),
                "Go back: 500 units ahead, bear left"
            );
            assert_eq!(
                cue_line([0.0; 3], Some(0.0), [400.0, 50.0, 0.0]),
                "Go back: 403 units ahead"
            );
            assert_eq!(
                cue_line([0.0; 3], Some(0.0), [400.0, -300.0, 0.0]),
                "Go back: 500 units ahead, bear right"
            );
            // The 24th session's A at the house: heading 95 degrees, the
            // way's aim (a doorway) 47 units off at 56 degrees, the way 503
            // units long: the doorway named apart, to the right.
            assert_eq!(
                cue_line_trail([0.0; 3], Some(95.0), [26.0, 39.0, 0.0], 503.0),
                "Go back: 503 units; first 47 ahead, bear right"
            );
            // The aim nearly the whole way: the way's length alone.
            assert_eq!(
                cue_line_trail([0.0; 3], Some(95.0), [26.0, 39.0, 0.0], 100.0),
                "Go back: 100 units ahead, bear right"
            );
            assert_eq!(
                cue_line([0.0; 3], Some(0.0), [0.0, 200.0, 0.0]),
                "Go back: 200 units to the left"
            );
            assert_eq!(
                cue_line([0.0; 3], Some(90.0), [0.0, -200.0, 0.0]),
                "Go back: 200 units behind you"
            );
            assert_eq!(
                cue_line([0.0; 3], Some(90.0), [200.0, 0.0, 0.0]),
                "Go back: 200 units to the right"
            );
            assert_eq!(
                cue_line([0.0; 3], None, [200.0, 0.0, 0.0]),
                "Go back: 200 units here"
            );
            // Along the trail: the walker came from a room at x < 0
            // through a door at (0, 100) and stands at (100, 0); the
            // place's nearest point lies straight ahead behind a wall, the
            // trail leads to the door first.
            let space = FormKey {
                plugin: "a.esm".into(),
                object_id: 7,
            };
            let other = FormKey {
                plugin: "a.esm".into(),
                object_id: 8,
            };
            let pt = |x: f64, y: f64, space: &FormKey| fo4_play::Point {
                t: 0.0,
                space: space.clone(),
                pos: [x, y, 0.0],
                facing: None,
            };
            let room = |p: [f64; 3]| p[0] < 0.0;
            let track = vec![
                pt(-50.0, 100.0, &space),
                pt(0.0, 100.0, &space),
                pt(50.0, 50.0, &space),
                pt(100.0, 0.0, &space),
            ];
            let (aim, len) = cue_trail(&track, &space, [100.0, 0.0, 0.0], room).unwrap();
            assert_eq!(aim, [0.0, 100.0, 0.0]);
            assert!(
                (len - (2.0 * 50f64.hypot(50.0) + 50.0)).abs() < 1e-9,
                "{len}"
            );
            // Facing +Y the door is ahead (the place's straight line, -X,
            // would be to the left).
            assert_eq!(
                cue_line_trail([100.0, 0.0, 0.0], Some(135.0), aim, len),
                "Go back: 191 units ahead"
            );
            // Another space between, left and entered again at one door:
            // passed over, the trail as before.
            let mut cut = track.clone();
            cut.insert(2, pt(0.0, 0.0, &other));
            assert_eq!(
                cue_trail(&cut, &space, [100.0, 0.0, 0.0], room),
                Some((aim, len))
            );
            // Left at one door and back at another far from it: no trail,
            // the straight line stays.
            let far = vec![
                pt(-50.0, 100.0, &space),
                pt(0.0, 0.0, &other),
                pt(300.0, -300.0, &space),
                pt(100.0, 0.0, &space),
            ];
            assert_eq!(cue_trail(&far, &space, [100.0, 0.0, 0.0], room), None);
            // A short trail aims at the first point inside.
            assert_eq!(
                cue_trail(&track[..1], &space, [-10.0, 100.0, 0.0], room),
                Some(([-50.0, 100.0, 0.0], 40.0))
            );
            assert_eq!(cue_trail(&[], &space, [0.0; 3], room), None);
            // A detour the walker came back from is cut: out of the door at
            // (0, 100), east to (200, 100), north to (200, 300) and back
            // to (200, 110), east to (300, 100). The way back is 300 units,
            // not 680, and it falls as the walker follows it.
            let mut walk = vec![pt(-20.0, 100.0, &space)];
            let mut leg = |from: [f64; 2], to: [f64; 2]| {
                for k in 1..=10 {
                    let f = f64::from(k) / 10.0;
                    let (x, y) = (
                        from[0] + (to[0] - from[0]) * f,
                        from[1] + (to[1] - from[1]) * f,
                    );
                    walk.push(pt(x, y, &space));
                }
            };
            leg([-20.0, 100.0], [200.0, 100.0]);
            leg([200.0, 100.0], [200.0, 300.0]);
            leg([200.0, 300.0], [200.0, 110.0]);
            leg([200.0, 110.0], [300.0, 100.0]);
            let (_, len) = cue_trail(&walk, &space, [300.0, 100.0, 0.0], room).unwrap();
            assert!(len < 330.0, "{len}");
            walk.extend([pt(250.0, 100.0, &space), pt(200.0, 100.0, &space)]);
            let (aim, len2) = cue_trail(&walk, &space, [200.0, 100.0, 0.0], room).unwrap();
            assert!(len2 < len - 90.0, "{len2} after {len}");
            // Aimed back along the corridor, not up the detour.
            assert!(aim[1] < 150.0 && aim[0] < 200.0, "{aim:?}");
            // The use cue: the nearest target not yet met, in the space and
            // reach; its words give the side and the height from the eye.
            let k = |id: u32| FormKey {
                plugin: "base.esm".into(),
                object_id: id,
            };
            let mut at = BTreeMap::new();
            at.insert(
                k(1),
                (space.clone(), [40.0, 0.0, 10.0], Some("Device".to_string())),
            );
            at.insert(k(2), (space.clone(), [10.0, 0.0, 10.0], None));
            at.insert(k(3), (k(9), [5.0, 0.0, 10.0], None));
            at.insert(k(4), (space.clone(), [5000.0, 0.0, 10.0], None));
            let feet = [0.0, 0.0, 0.0];
            assert_eq!(use_target(feet, &space, &at, &[]).map(|t| t.0), Some(k(2)));
            let (t, c, n) = use_target(feet, &space, &at, &[k(2)]).unwrap();
            assert_eq!(t, k(1));
            assert_eq!(
                cue_use_line(feet, 120.0, Some(0.0), c, n.as_deref(), true),
                "Use Device (not drawn): 40 units ahead, 110 below the eye"
            );
            assert_eq!(use_target(feet, &space, &at, &[k(1), k(2)]), None);
            // Retired once used: a script activated the device (its holder
            // was picked up), so with E only on the holder (k(7), not a
            // target) nothing is named; a target the run made absent is
            // retired too, and E's own targets stay retired.
            let scripted: BTreeSet<FormKey> = [k(1)].into_iter().collect();
            let used = used_targets([k(7)].into_iter(), &scripted, |_| false, &at);
            assert_eq!(
                use_target(feet, &space, &at, &used).map(|t| t.0),
                Some(k(2))
            );
            let used = used_targets([k(2)].into_iter(), &scripted, |_| false, &at);
            assert_eq!(use_target(feet, &space, &at, &used), None);
            let used = used_targets(std::iter::empty(), &BTreeSet::new(), |x| *x == k(2), &at);
            assert_eq!(
                use_target(feet, &space, &at, &used).map(|t| t.0),
                Some(k(1))
            );
            let used = used_targets(std::iter::empty(), &BTreeSet::new(), |_| false, &at);
            assert_eq!(
                use_target(feet, &space, &at, &used).map(|t| t.0),
                Some(k(2))
            );
            // In sight: the walker walked from the room's door (0, 100)
            // east to (300, 100) and turns back west toward the room. The
            // way back is the corridor; with the room's point in sight the
            // cue points at it directly and its length is the straight
            // line, which falls step by step as the walker walks toward it.
            let way = cue_way(&walk, &space, [300.0, 100.0, 0.0], room).unwrap();
            let to = [0.0, 100.0, 0.0];
            let open = |_: [f64; 3]| true;
            let (aim, len, sighted) = cue_sighted([300.0, 100.0, 0.0], to, &way, open);
            assert!(sighted && aim == to && (len - 300.0).abs() < 1e-9);
            let mut last = len;
            for x in [260.0, 220.0, 180.0, 140.0] {
                let (_, l, _) = cue_sighted([x, 100.0, 0.0], to, &way, open);
                assert!(l < last, "{l} after {last}");
                last = l;
            }
            // The place hidden (a wall at x < 100), a way point east of the
            // wall in sight: aimed at the latest such point, the length the
            // straight line to it and the way on from it.
            let east = |p: [f64; 3]| p[0] >= 100.0;
            let (aim, len, sighted) = cue_sighted([300.0, 100.0, 0.0], to, &way, east);
            assert!(sighted && aim[0] >= 100.0 && aim[0] < 130.0, "{aim:?}");
            assert!(len < 330.0, "{len}");
            // Nothing in sight and the way turns (north to a door at
            // (0, 40), then west): aimed at the turn, not 96 units along
            // across the wall's corner (the straight line to it stays
            // within the corridor of the trail); the length the line to
            // it and the way on from it.
            let mut bent: Vec<[f64; 3]> = (0..=8).map(|i| [0.0, 5.0 * f64::from(i), 0.0]).collect();
            bent.extend((1..=40).map(|i| [-5.0 * f64::from(i), 40.0, 0.0]));
            let (aim, len, sighted) =
                cue_sighted([0.0, 0.0, 0.0], [-200.0, 40.0, 0.0], &bent, |_| false);
            assert!(
                !sighted && (aim[1] - 40.0).abs() < 1e-9 && aim[0] > -20.0,
                "{aim:?}"
            );
            assert!((len - (15f64.hypot(40.0) + 185.0)).abs() < 1e-6, "{len}");
            assert_eq!(cue_straight_stretch(&bent, 48), 11);
            assert_eq!(cue_straight_stretch(&bent, 5), 5);
            // Nothing in sight: the way as cue_trail gives it.
            let (aim, len, sighted) = cue_sighted([300.0, 100.0, 0.0], to, &way, |_| false);
            assert_eq!(
                (aim, len),
                cue_trail(&walk, &space, [300.0, 100.0, 0.0], room).unwrap()
            );
            assert!(!sighted);
            // A door's turn carries no line.
            assert_eq!(
                confirm_text(Some("opened"), "used", None, Some("Hi.")),
                "opened"
            );
            assert!(confirm_ready(None, "opened", false, false, false, 0.0));
            // A scripted activator's linked furniture is named after it.
            assert_eq!(
                prompt_linked("use Crate".into(), Some("Seat")),
                "use Crate: Seat"
            );
            assert_eq!(prompt_linked("use Lamp".into(), Some(" ")), "use Lamp");
            assert_eq!(prompt_linked("use Lamp".into(), None), "use Lamp");
            assert_eq!(prompt_posed(None, None, false), "use");
            // A door drawn open reads close; the pose changes no other type.
            assert_eq!(
                prompt_posed(Some(*b"DOOR"), Some("Front Door"), true),
                "close Front Door"
            );
            assert_eq!(prompt_posed(Some(*b"DOOR"), None, true), "close DOOR");
            assert_eq!(
                prompt_posed(Some(*b"DOOR"), Some("Front Door"), false),
                "open Front Door"
            );
            assert_eq!(prompt_posed(Some(*b"CONT"), None, true), "open CONT");
            assert_eq!(
                prompt_posed(Some(*b"ACTI"), Some("Console"), true),
                "use Console"
            );
        }

        #[test]
        fn the_camera_looks_along_the_move_else_where_the_input_faced() {
            assert_eq!(heading(None, None, None), None);
            assert_eq!(heading(Some(5.0), None, None), Some(5.0));
            // A face command while standing.
            assert_eq!(heading(Some(5.0), Some([0.1, 0.0]), Some(10.0)), Some(10.0));
            // A move wins over the command's heading.
            assert_eq!(heading(Some(5.0), Some([0.0, 2.0]), Some(10.0)), Some(90.0));
            assert_eq!(heading(None, Some([-3.0, 0.0]), None), Some(180.0));
        }
    }
}
