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
    /// Measurement only: when the stepped run ended, and when the last
    /// part was told ([`Stepper::part`]).
    stepped: Option<std::time::Instant>,
    part: Option<std::time::Instant>,
}

impl Stepper for Play {
    fn step(&mut self, run: &mut NewGame<'_, '_>) -> Result<(), E> {
        run.begin_input(Stepping {
            region: self.options.region.then_some(crate::rules::REGION),
            recheck_marks: self.options.recheck_marks,
        })?;
        self.part("the input begun");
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
        self.part = self.stepped;
        Ok(())
    }

    /// Measurement only (since W2e): each part of the run's start before
    /// its first slice and of saving after its end, with its seconds
    /// (`play: start: part: ...`, `play: saving: part: ...`).
    fn part(&mut self, part: &str) {
        let now = std::time::Instant::now();
        if let Some(t) = self.part.replace(now) {
            eprintln!(
                "{}",
                part_line(self.stepped.is_some(), part, (now - t).as_secs_f64())
            );
        }
    }

    /// The driver's table (since W2f), if it has one.
    fn setters_table(&mut self, story: bool, outer: bool) -> Option<fo4_vm::setters::Table> {
        self.driver.setters_table(story, outer)
    }

    /// The caller's [`Options::leave_to_exit`] (since W2h).
    fn leave_to_exit(&self) -> bool {
        self.options.leave_to_exit
    }
}

/// The line said for one part of the run's start (`ended` false) or of
/// saving (measurement only).
pub(crate) fn part_line(ended: bool, part: &str, seconds: f64) -> String {
    format!(
        "play: {}: part: {part} in {seconds:.2} s",
        if ended { "saving" } else { "start" }
    )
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
        part: Some(std::time::Instant::now()),
    });
    let out = fo4_vm::run::main_with(args, seconds, play.as_mut().map(|p| p as &mut dyn Stepper));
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

#[cfg(test)]
mod tests {
    /// Since W2e: a part of the run's start, and one of saving after the
    /// stepped run ended, said with its seconds.
    #[test]
    fn a_part_is_said_with_its_side_and_seconds() {
        assert_eq!(
            super::part_line(false, "the voice files listed", 0.094),
            "play: start: part: the voice files listed in 0.09 s"
        );
        assert_eq!(
            super::part_line(true, "the census written", 12.0),
            "play: saving: part: the census written in 12.00 s"
        );
    }
}
