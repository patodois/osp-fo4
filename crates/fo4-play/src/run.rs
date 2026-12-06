//! The play mode's side of a stepped run: `fo4_vm::run`'s new-game run
//! (the code of `quest_run new-game`) with a [`Driver`] giving it its
//! input slice by slice through [`fo4_vm::run::NewGame::advance_to`].
use crate::{Driver, Next, Options, View};
use fo4_core::Budget;
use fo4_vm::run::{NewGame, Stepper, Stepping, E};

/// The voice files' seconds from their headers
/// (`fo4_audio::header_seconds`, `audio_xwma_dpds_seconds_v1`), as
/// `quest_run` reads them.
fn seconds(bytes: &[u8], name: &str, b: &Budget) -> Option<f64> {
    fo4_audio::Sound::read(bytes, name, b)
        .ok()
        .and_then(|s| fo4_audio::header_seconds(&s.wave))
}

/// A driver stepping a run, and the input counts it took back.
struct Play {
    driver: Box<dyn Driver>,
    options: Options,
    counts: crate::Counts,
    /// Measurement only: when the stepped run ended.
    stepped: Option<std::time::Instant>,
}

impl Stepper for Play {
    fn step(&mut self, run: &mut NewGame<'_, '_>) -> Result<(), E> {
        run.begin_input(Stepping {
            region: self.options.region.then_some(crate::rules::REGION),
            recheck_marks: self.options.recheck_marks,
        })?;
        while !run.ended() {
            let next = {
                let timeline = || run.timeline_now();
                let view = View {
                    vm: run.vm(),
                    store: run.store(),
                    sources: run.sources(),
                    loaded: run.loaded_track(),
                    timeline: &timeline,
                };
                self.driver.next(&view)
            };
            match next {
                Next::Slice(s) => {
                    let actions: Vec<_> = s
                        .actions
                        .iter()
                        .map(|a| (a.at, a.action, a.reference.clone()))
                        .collect();
                    let started = std::time::Instant::now();
                    let from = run.now();
                    run.advance_to(s.until, &s.points, &actions)?;
                    // Measurement only: a slice whose run (scripts, scenes,
                    // the timeline) stood the window's play clock.
                    let took = started.elapsed().as_secs_f64();
                    if took > crate::walker::SLOW_SLICE {
                        eprintln!(
                            "play: slow slice at {from:.3} s: the run's scripts and scenes {took:.2} s to {:.3} s",
                            s.until
                        );
                    }
                }
                Next::Finish => {
                    // Measurement only (since W2d: a window's saving took
                    // 46 to 73 s on the two-core machine): the run's own
                    // end after the input's.
                    let started = std::time::Instant::now();
                    let from = run.now();
                    run.finish_input()?;
                    eprintln!(
                        "play: saving: the run went on from {from:.3} s to its end at {:.3} s in {:.2} s",
                        run.now(),
                        started.elapsed().as_secs_f64()
                    );
                }
                Next::Stop => run.stop(),
            }
        }
        {
            let timeline = || run.timeline_now();
            let view = View {
                vm: run.vm(),
                store: run.store(),
                sources: run.sources(),
                loaded: run.loaded_track(),
                timeline: &timeline,
            };
            self.driver.ended(&view);
        }
        self.counts = run.take_input_counts();
        self.stepped = Some(std::time::Instant::now());
        Ok(())
    }
}

/// Runs `quest_run` with these arguments (`MANIFEST new-game OUT_DIR
/// [switches...]`), its clock loop stepped by the driver when one is given.
pub(crate) fn new_game(
    args: Vec<String>,
    driver: Option<Box<dyn Driver>>,
    options: Options,
) -> Result<crate::Played, Box<dyn std::error::Error>> {
    let mut play = driver.map(|driver| Play {
        driver,
        options,
        counts: crate::Counts::new(),
        stepped: None,
    });
    let out = fo4_vm::run::main_with(args, &seconds, play.as_mut().map(|p| p as &mut dyn Stepper));
    if let Some(t) = play.as_ref().and_then(|p| p.stepped) {
        eprintln!(
            "play: saving: the run's own outputs written and its game dropped in {:.2} s",
            t.elapsed().as_secs_f64()
        );
    }
    let (driver, counts) = match play {
        Some(p) => (Some(p.driver), p.counts),
        None => (None, crate::Counts::new()),
    };
    out.map(|()| (driver, counts))
}
