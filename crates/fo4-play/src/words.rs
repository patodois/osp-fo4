//! The objective aid's words (viewer policy, nothing about the game): the
//! status line the window shows for the way to the aimed point
//! ([`route_line_door`]), where a place lies from the facing
//! ([`cue_side`]), and the way round a hold ([`go_round_kept`]). Kept here,
//! not in the window, so that `route_walk`'s person reads the same words
//! the window shows (since the forty-sixth round).

/// The window's `route_line_checked` (the way's check said in the brackets after
/// the way), where `door` says the hold is a shut door
/// the person opens with E (a held door of a door record, its box
/// standing; the window's `hold_is_door`): said as `a door N units ahead, open
/// it` instead of `held` (viewer policy since the forty-second round:
/// the 40th B read `held 420 units ahead` at the shut front door, the
/// way out, as blocked, and walked to the kitchen's back, where no door
/// record stands).
pub fn route_line_door(
    feet: [f64; 3],
    heading: Option<f64>,
    aim: &crate::objective::Aim,
    way: Option<&Result<crate::route::Way, String>>,
    check: Option<&crate::walker::WayCheck>,
    door: bool,
) -> String {
    route_line_door_pick(feet, heading, aim, way, check, door, false)
}

/// [`route_line_door`] naming with `raw` the way's next corner as it is
/// ([`route_line_pick`]).
fn route_line_door_pick(
    feet: [f64; 3],
    heading: Option<f64>,
    aim: &crate::objective::Aim,
    way: Option<&Result<crate::route::Way, String>>,
    check: Option<&crate::walker::WayCheck>,
    door: bool,
    raw: bool,
) -> String {
    let line = route_line_pick(feet, heading, aim, way, raw);
    let Some(c) = check.filter(|_| matches!(way, Some(Ok(_)))) else {
        return line;
    };
    let words = match (&c.refused, c.whole) {
        (Some((at, _, _)), _) => {
            // Counted along the way from the feet as they move; said
            // only near enough to act on, with a side only where a
            // walk round it found room.
            // A place the feet have passed along the way is not said
            // (since the forty-fourth round: the 42nd L read `held 78
            // units ahead` past the fence's opening it was held at, the
            // distance counted back along the way).
            let left = match way.and_then(|w| w.as_ref().ok()) {
                Some(w) => match crate::route::hold_ahead(&w.points, feet, *at) {
                    Some(l) => l,
                    None => return line,
                },
                None => c.checked,
            };
            if left > HOLD_SAID_WITHIN {
                return line;
            }
            let at_side = hold_where(feet, heading, *at);
            // The side said is one the walker's own collision test
            // passes (since the forty-fifth round: round 44 said a side
            // to try where no walk passed, and the 43rd L at a creek
            // moved sideways only); where none passes, how far to back
            // off (`crate::walker::Walker::go_round`).
            match c.room.and_then(|r| room_words_from(r, left)) {
                _ if door => format!("a door {left:.0} units {at_side}, open it"),
                Some(w) => format!("held {left:.0} units {at_side}, {w}"),
                // No side at all (before the walker stands): never
                // `turn back` while the way ahead is checked up to it
                // (since the forty-first round).
                None => format!("held {left:.0} units {at_side}"),
            }
        }
        (None, true) => "checked".to_string(),
        (None, false) => format!("checked {:.0} units ahead", c.checked),
    };
    // A hold said is one instruction (viewer policy since the
    // forty-third round: the 41st F read `held 176 units ahead, pass it
    // on the left` beside `next turn 251 units to the right`, followed
    // the turn and never saw the hold count down): when it comes no
    // later along the way than the next turn it takes the turn's place;
    // when the turn comes first the turn is said alone, and the hold
    // once the turn is passed.
    if let (Some((at, _, _)), Some(Ok(w))) = (&c.refused, way) {
        let head = line.split(" - ").next().unwrap_or(&line);
        let head = head.split(" (way ").next().unwrap_or(head);
        let way_left = line
            .rfind("(way ")
            .map(|i| line[i..].trim_end_matches(')').to_string());
        let (Some(way_left), true) = (way_left, line.starts_with("objective: ")) else {
            return line;
        };
        if crate::route::hold_comes_first(&w.points, feet, *at) {
            let head = match head.rsplit_once(" units ") {
                Some((h, _)) => format!("{h} units"),
                None => head.to_string(),
            };
            return format!("{head} - {words} {way_left})");
        }
        return line;
    }
    match line.strip_suffix(')') {
        Some(head) if head.contains("(way ") => format!("{head}, {words})"),
        _ => line,
    }
}

/// How much farther than its back-off (units along the way) a held place
/// may lie and the back-off still be said with it ([`room_words_from`]).
pub const BACK_SAID_SLACK: f64 = 32.0;

/// The words of the room found at a held place said `left` units before
/// it (viewer policy since the forty-ninth round: the sloppy person in the
/// lift's yard read `held 265 units ahead, back off 200 units`, backed off
/// as told, read `held 505 units ahead, back off 200 units` and backed off
/// again, 665 units off the way): a back-off is said only while the place
/// lies within the back-off ([`BACK_SAID_SLACK`] more); farther, only the
/// side it leads to (`pass it on the left`), or nothing.
pub fn room_words_from(room: crate::walker::Room, left: f64) -> Option<String> {
    match room {
        crate::walker::Room::Back { units, left: side }
            if left > f64::from(units) + BACK_SAID_SLACK =>
        {
            side.map(|l| {
                if l {
                    "pass it on the left".to_string()
                } else {
                    "pass it on the right".to_string()
                }
            })
        }
        r => r.words(),
    }
}

/// How near (units on the ground) a guided point counts as reached
/// ([`Guide`]).
pub const GUIDE_REACHED: f64 = 150.0;

/// What the line says at the last guided point ([`Guide`]).
pub const GUIDE_END: &str = "guide: here - the guided way ends here";

/// The points a later start's line leads to in turn instead of the
/// objective's target (`--play-guide`; viewer guidance since the
/// forty-ninth round, nothing about the game: the fork's line ended at a
/// house and no session walked the large wooden deck, so a third start
/// leads over it to its far end). Each point is passed once the feet come
/// within [`GUIDE_REACHED`] of it; the last is the way's end.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Guide {
    pub points: Vec<[f64; 3]>,
    pub next: usize,
}

impl Guide {
    pub fn new(points: Vec<[f64; 3]>) -> Guide {
        Guide { points, next: 0 }
    }

    /// The point the line leads to from `feet` (points reached passed);
    /// `None` with no points.
    pub fn aim(&mut self, feet: [f64; 3]) -> Option<[f64; 3]> {
        let ground = |p: [f64; 3]| (p[0] - feet[0]).hypot(p[1] - feet[1]);
        while self.next + 1 < self.points.len() && ground(self.points[self.next]) <= GUIDE_REACHED {
            self.next += 1;
        }
        self.points.get(self.next).copied()
    }

    /// Whether the feet stand at the last point (every one before it
    /// passed).
    pub fn ended(&self, feet: [f64; 3]) -> bool {
        self.next + 1 == self.points.len()
            && self
                .points
                .last()
                .is_some_and(|p| (p[0] - feet[0]).hypot(p[1] - feet[1]) <= GUIDE_REACHED)
    }

    /// The objective aid's line for the guided way: `guide: ...` in place
    /// of `objective: ...`, [`GUIDE_END`] at the end.
    pub fn line(&self, feet: [f64; 3], line: &str) -> String {
        if self.ended(feet) {
            return GUIDE_END.to_string();
        }
        match line.strip_prefix("objective: ") {
            Some(rest) => format!("guide: {rest}"),
            None => line.to_string(),
        }
    }
}

/// The way round a hold said with the held cue ([`go_round_kept`]):
/// the feet it was found from, the hold's second, the move's direction on
/// the ground (the side, the way out, or back for a back-off), what was
/// found, and the facing it was found from (a unit direction on the
/// ground; since the forty-seventh round).
#[derive(Debug, Clone, Copy)]
pub struct GoRoundKept {
    pub feet: [f64; 3],
    pub since: f64,
    pub side: Option<[f64; 2]>,
    pub go: crate::walker::GoRound,
    pub forward: [f64; 2],
}

/// The way round kept between frames ([`go_round_kept`]) and the
/// back-offs said (feet, second, the unit direction backed along on the
/// ground, whether the feet then went [`GO_ROUND_TRIED`] units or more that
/// way; since the forty-seventh round): a hold met within [`BACKED_NEAR`]
/// of where a back-off was said and walked, within [`BACKED_SECONDS`], is
/// not answered with another back-off.
#[derive(Debug, Clone, Default)]
pub struct GoRoundState {
    pub kept: Option<GoRoundKept>,
    pub backed: Vec<([f64; 3], f64, [f64; 2], bool)>,
}

/// How far (units on the ground) the feet may get from where the way
/// round a hold was found and it still be said for the same obstacle
/// ([`go_round_kept`]), and how far toward the side said they must have
/// got, held again, for that side to count as tried and failed.
pub const GO_ROUND_KEEP: f64 = 96.0;
pub const GO_ROUND_TRIED: f64 = 16.0;
/// How nearly (cosine) the contact of a new hold must lie toward the side
/// said for that side to count as tried ([`go_round_kept`]).
pub const GO_ROUND_MET: f64 = 0.7;
/// Degrees the facing may turn from the one the way round was found from
/// before its words are said again from the new facing ([`kept_words`];
/// viewer policy since the forty-seventh round: the sloppy person from
/// the lift read `go round on the left` found while it faced 105 degrees
/// further left, turned left into the wall and stood there for the rest of
/// its walk).
pub const GO_ROUND_FACING: f64 = 45.0;
/// How near (units on the ground) and how soon (seconds) a hold met again
/// counts as the one a back-off was said at ([`GoRoundState`]; viewer
/// policy since the forty-seventh round: the sloppy person from the lift
/// backed off as said, walked the way's words into the same hold and was
/// told to back off again, for the rest of its walk).
pub const BACKED_NEAR: f64 = 96.0;
pub const BACKED_SECONDS: f64 = 60.0;

/// The words of a way out in the direction `rel` degrees from the facing
/// (left positive): `way out: ahead`, `bear left`, `to the left`, `sharp
/// left`, `turn back`.
pub fn way_out_words(rel: f64) -> String {
    let lr = if rel > 0.0 { "left" } else { "right" };
    match rel.abs() {
        a if a <= 20.0 => "way out: ahead".to_string(),
        a if a <= 60.0 => format!("way out: bear {lr}"),
        a if a <= 110.0 => format!("way out: to the {lr}"),
        a if a <= 160.0 => format!("way out: sharp {lr}"),
        _ => "way out: turn back".to_string(),
    }
}

/// The kept way round said from the facing `heading` ([`GoRoundKept`]): its
/// own words while the facing is within [`GO_ROUND_FACING`] of the one it
/// was found from; else the same move on the ground said from the new
/// facing: a side that now lies to the left or right (60 to 120 degrees
/// off) as that side, a back-off that still lies behind as the back-off,
/// anything else as the way out in its direction ([`way_out_words`]).
pub fn kept_words(k: &GoRoundKept, heading: Option<f64>) -> String {
    let (Some(h), Some(s)) = (heading, k.side) else {
        return k.go.words();
    };
    let f = [h.to_radians().cos(), h.to_radians().sin()];
    if f[0] * k.forward[0] + f[1] * k.forward[1] >= GO_ROUND_FACING.to_radians().cos() {
        return k.go.words();
    }
    // A back-off then a side: its first move is back along the old facing.
    let d = if k.go.back > 0.0 && k.go.left.is_some() {
        [-k.forward[0], -k.forward[1]]
    } else {
        s
    };
    let rel = ((d[1].atan2(d[0]).to_degrees() - h + 180.0).rem_euclid(360.0)) - 180.0;
    let back_alone = k.go.left.is_none() && k.go.turn == 0.0;
    // A gate's words (since the fifty-eighth round,
    // `play_door_gap_bearing_v1`, `play_door_shut_open_said_v1`): said
    // again from the new facing.
    if let Some(g) = &k.go.gate {
        return g.words(h, k.go.not_through, k.go.aside);
    }
    // An open gate's gap (`play_door_gap_aside_v1`) keeps its words, its
    // side said again from the new facing (since the fifty-seventh round:
    // the 54th G's person turned after the hold, and the side alone would
    // have lost the gate and whether the way goes through it).
    if k.go.aside > 0.0 && k.go.left.is_some() {
        return crate::walker::GoRound {
            left: Some(rel > 0.0),
            ..k.go
        }
        .words();
    }
    match k.go.left {
        Some(_) if k.go.back < 1.0 && (60.0..=120.0).contains(&rel.abs()) => if rel > 0.0 {
            "on the left"
        } else {
            "on the right"
        }
        .to_string(),
        _ if back_alone && rel.abs() > 160.0 => k.go.words(),
        _ => way_out_words(rel),
    }
}

/// The held cue's seconds (the window's `hud::HELD_SECONDS`): a hold
/// stands that long before the status line says `blocked`.
pub const HELD_CUE_SECONDS: f64 = 0.5;

/// The seconds a hold has stood when the window's way round answers it
/// ([`go_round_answered`]'s `held_seconds`) and keeps it as the last hold:
/// the held cue's `held_seconds`, or under `play_hold_answered_before_cue_v1`
/// (`--play-held-answer-early`, `early`; since the sixtieth round) one
/// slice of the run (`slice`, `--play-slice`) less, not below 0. The
/// window asks the way round only at its slices; the cue comes up on the
/// window's own clock. The 57th G's person held W into the open yellow
/// gate's free end: the last slice with the hold standing saw it 0.48 s
/// old, the cue came up at half a second, the key was let go before the
/// next slice, so the hold was never answered and the line said the way's
/// piece alone (`go round: next turn 144 units to the left`, no side to
/// walk round the leaf); at its face the first answer came a slice after
/// the cue, the line saying the same until then. A viewer's policy, not
/// the game's.
pub fn answer_held_seconds(held_seconds: f64, slice: f64, early: bool) -> f64 {
    if early && slice.is_finite() && slice > 0.0 {
        (held_seconds - slice).max(0.0)
    } else {
        held_seconds
    }
}

/// The hold the way round answers ([`go_round_kept`]; viewer policy since
/// the fifty-seventh round): the hold standing (`held`), else the last hold
/// the window was shown (`last`: the hold, the second it was last seen
/// standing, the feet then) while the window's held cue still says it: it
/// had stood `held_seconds` or more by that second (the cue came up), `now`
/// is less than `linger` seconds after it and the feet stand within
/// `across` units on the ground of the feet then (the window's
/// `hud::HELD_SECONDS`, `hud::HELD_LINGER`, `hud::HELD_LINGER_ACROSS`).
/// The 54th G's person held W 0.7 s into an open gate's leaf: the window's
/// cue came up at half a second and lingered eight, but the way round was
/// asked only at the run's slices (every quarter second or so), the last
/// one with the hold standing came before its half second and the next
/// after the key was let go, so no way round was found and the line said
/// the way's piece alone (`go round: next turn 780 units to the right`).
///
/// A hold standing that is younger than `held_seconds` gives way to such a
/// last hold (since the fifty-eighth round): sliding along a gate's leaf
/// the walker's own hold begins again every few ticks while the slide's
/// hold (`crate::walker::Slide`, half a second keyed) is what the cue
/// says; the 55th G's person read `go round: next turn 687 units to the
/// right` at the blue gate's free end and `go round: next turn 631 units
/// behind you` at the shut blue gate, the way round never asked for the
/// hold the cue said. The window keeps as its last hold only one that had
/// stood `held_seconds` (`Seen::note_held`).
#[allow(clippy::too_many_arguments)]
pub fn answered_hold(
    held: Option<crate::walker::Held>,
    last: Option<(crate::walker::Held, f64, [f64; 3])>,
    feet: [f64; 3],
    now: f64,
    held_seconds: f64,
    linger: f64,
    across: f64,
) -> Option<crate::walker::Held> {
    let lingering = || {
        let (h, seen, at) = last?;
        (seen - h.since >= held_seconds
            && now >= seen
            && now - seen < linger
            && (feet[0] - at[0]).hypot(feet[1] - at[1]) <= across)
            .then_some(h)
    };
    match held {
        Some(h) if now - h.since >= held_seconds => Some(h),
        Some(h) => lingering().or(Some(h)),
        None => lingering(),
    }
}

/// [`go_round_kept`] for the hold [`answered_hold`] gives (the window's
/// way round since the fifty-seventh round): `probe` is asked with that
/// hold (`Walker::go_round_held`), so a hold let go whose cue the window
/// still draws is answered from what held the walker.
#[allow(clippy::too_many_arguments)]
pub fn go_round_answered(
    state: &mut GoRoundState,
    held: Option<crate::walker::Held>,
    last: Option<(crate::walker::Held, f64, [f64; 3])>,
    feet: [f64; 3],
    heading: Option<f64>,
    now: f64,
    (held_seconds, linger, across): (f64, f64, f64),
    probe: impl FnOnce(
        Option<crate::walker::Held>,
        [f64; 3],
        [f64; 2],
        Option<bool>,
        bool,
    ) -> Option<crate::walker::GoRound>,
) -> Option<String> {
    let hold = answered_hold(held, last, feet, now, held_seconds, linger, across);
    go_round_kept(
        state,
        hold,
        feet,
        heading,
        now,
        held_seconds,
        |f, d, prefer, no_back| probe(hold, f, d, prefer, no_back),
    )
}

/// The words of the way round what holds the walker (viewer policy since
/// the forty-fifth round: the 43rd F, held at a low piece, read `go
/// round: ... bear right` from the way's next turn, bore right and did
/// not move, then read the same hold with `to the left`): once held for
/// `held_seconds` (the window's `hud::HELD_SECONDS`), the walker's own collision test from
/// its feet facing its heading (`probe`: `Walker::go_round_with`, with
/// whether a back-off is left out) gives the
/// side that gets past, else how far to back off; the words stay while
/// the feet stay within [`GO_ROUND_KEEP`] of where it was found, found
/// again only when a new hold comes after the person went
/// [`GO_ROUND_TRIED`] units or more toward the side said (that side
/// tried and failed: the other preferred) or while held that far from
/// where it was found (since the forty-seventh round), and said from the
/// facing
/// ([`kept_words`]). A hold met near where a back-off was said, soon
/// after, is not answered with another ([`GoRoundState`]). `None` with no
/// hold found.
pub fn go_round_kept(
    state: &mut GoRoundState,
    held: Option<crate::walker::Held>,
    feet: [f64; 3],
    heading: Option<f64>,
    now: f64,
    held_seconds: f64,
    probe: impl FnOnce([f64; 3], [f64; 2], Option<bool>, bool) -> Option<crate::walker::GoRound>,
) -> Option<String> {
    let ground = |a: [f64; 3], b: [f64; 3]| (a[0] - b[0]).hypot(a[1] - b[1]);
    if state
        .kept
        .is_some_and(|k| ground(k.feet, feet) > GO_ROUND_KEEP)
    {
        state.kept = None;
    }
    state
        .backed
        .retain(|(_, t, _, _)| now - *t <= BACKED_SECONDS && now >= *t);
    for (at, _, d, went) in &mut state.backed {
        if (feet[0] - at[0]) * d[0] + (feet[1] - at[1]) * d[1] >= GO_ROUND_TRIED {
            *went = true;
        }
    }
    if let Some(h) = held.filter(|h| now - h.since >= held_seconds) {
        // Tried and failed: held again after going toward the side said,
        // or held by something on that side (since the forty-sixth round:
        // the headless sloppy person read `blocked - at your left - go
        // round on the left` and stood against the left for the rest of
        // its walk); a way out or a back-off, held again after going that
        // way or by something there. The side tried, on the ground.
        let tried = state.kept.and_then(|k| {
            let s = k.side?;
            let v = [feet[0] - k.feet[0], feet[1] - k.feet[1]];
            let went = v[0] * s[0] + v[1] * s[1] >= GO_ROUND_TRIED;
            let met = h
                .toward
                .is_some_and(|d| d[0] * s[0] + d[1] * s[1] >= GO_ROUND_MET);
            (h.since > k.since && (went || met)).then_some((s, k))
        });
        // Held with the feet [`GO_ROUND_TRIED`] units or more from where
        // the way round was found (since the forty-seventh round; a slide
        // along a wall is one hold): found again from there, the move and
        // its keys checked where the person now stands (the 45th B slid 43
        // units along the wall after `back off 200 units` was found and
        // backed off 21).
        let moved = state
            .kept
            .is_some_and(|k| ground(k.feet, feet) >= GO_ROUND_TRIED);
        if state.kept.is_none() || tried.is_some() || moved {
            let forward = heading
                .map(|d| [d.to_radians().cos(), d.to_radians().sin()])
                .or(h.toward);
            if let Some(f) = forward {
                // The other side than the one tried, from this facing.
                let prefer = tried.map(|(s, k)| {
                    let cross = f[0] * s[1] - f[1] * s[0];
                    let left = if cross.abs() > 0.2 {
                        cross > 0.0
                    } else {
                        k.go.left.unwrap_or(k.go.turn > 0.0)
                    };
                    !left
                });
                let no_back = state
                    .backed
                    .iter()
                    .any(|(at, _, _, went)| *went && ground(*at, feet) <= BACKED_NEAR);
                if let Some(go) = probe(feet, f, prefer, no_back) {
                    // The way the person goes: the side, the way out, or
                    // back for a back-off.
                    let side = match go.left {
                        Some(l) => Some(if l { [-f[1], f[0]] } else { [f[1], -f[0]] }),
                        None if go.turn != 0.0 => {
                            let (sn, cs) = go.turn.to_radians().sin_cos();
                            Some([f[0] * cs - f[1] * sn, f[0] * sn + f[1] * cs])
                        }
                        None => Some([-f[0], -f[1]]),
                    };
                    if go.back > 0.0 {
                        state.backed.push((feet, now, [-f[0], -f[1]], false));
                    }
                    state.kept = Some(GoRoundKept {
                        feet,
                        since: h.since,
                        side,
                        go,
                        forward: f,
                    });
                }
            }
        }
    } else if let Some(k) = state.kept.filter(|k| {
        // A back-off said alone whose feet moved on [`GO_ROUND_TRIED`]
        // units or more, not backward, while no hold stands (the held cue
        // lingering): found again from where they are, so that the
        // back-off said is one the back key walks from there (since the
        // forty-seventh round: the 45th B's slide carried the feet 43
        // units on and a hold of less than half a second ended there).
        let v = [feet[0] - k.feet[0], feet[1] - k.feet[1]];
        k.go.left.is_none()
            && k.go.turn == 0.0
            && k.go.back > 0.0
            && ground(k.feet, feet) >= GO_ROUND_TRIED
            && -(v[0] * k.forward[0] + v[1] * k.forward[1]) < GO_ROUND_TRIED
    }) {
        if let Some(f) = heading.map(|d| [d.to_radians().cos(), d.to_radians().sin()]) {
            let no_back = state
                .backed
                .iter()
                .any(|(at, _, _, went)| *went && ground(*at, feet) <= BACKED_NEAR);
            match probe(feet, f, None, no_back) {
                Some(go) => {
                    let side = match go.left {
                        Some(l) => Some(if l { [-f[1], f[0]] } else { [f[1], -f[0]] }),
                        None if go.turn != 0.0 => {
                            let (sn, cs) = go.turn.to_radians().sin_cos();
                            Some([f[0] * cs - f[1] * sn, f[0] * sn + f[1] * cs])
                        }
                        None => Some([-f[0], -f[1]]),
                    };
                    if go.back > 0.0 {
                        state.backed.push((feet, now, [-f[0], -f[1]], false));
                    }
                    state.kept = Some(GoRoundKept {
                        feet,
                        since: k.since,
                        side,
                        go,
                        forward: f,
                    });
                }
                None => state.kept = None,
            }
        }
    }
    state.kept.map(|k| kept_words(&k, heading))
}

/// Where a held place said lies from the person's facing (viewer policy
/// since the forty-fourth round: the 42nd F stood held in a corner
/// reading `held 121 units ahead` while the place lay behind its left
/// shoulder, and pressed W into the wall): `ahead` within the
/// straight-on cone and its bear-left or bear-right widening, else
/// [`cue_side`]'s `to the left`, `to the right` or `behind you`; `ahead`
/// with no facing known.
pub fn hold_where(feet: [f64; 3], heading: Option<f64>, at: [f64; 3]) -> &'static str {
    match cue_side(feet, heading, at) {
        s @ ("to the left" | "to the right" | "behind you") => s,
        _ => "ahead",
    }
}

/// How near along the way (game units) a place the way's check was
/// held at is said (viewer policy, the thirty-ninth round: the 37th
/// session's `held 4318 units ahead` was too far to mean anything).
pub const HOLD_SAID_WITHIN: f64 = 600.0;

/// The objective aid's words with the way over the stored meshes
/// (`--play-objective-route`, `play_objective_route_navmesh_v1`): the
/// straight distance to the aimed point as [`aim_line`] gives it, then
/// the next turn of the way ([`crate::route::next_turn`]): `- next
/// turn N units <side>` when a corner comes before the aimed point,
/// the side of the aimed point's end of the way when none does, and the
/// way left in brackets; `(no stored way: straight line)` with the
/// straight side when the search found none; [`aim_line`]'s words while
/// no answer has come.
pub fn route_line(
    feet: [f64; 3],
    heading: Option<f64>,
    aim: &crate::objective::Aim,
    way: Option<&Result<crate::route::Way, String>>,
) -> String {
    route_line_pick(feet, heading, aim, way, false)
}

/// [`route_line`], naming with `raw` the way's next corner as it is
/// (`crate::route::next_turn_folding` with nothing folded) instead of the
/// next turn of its simplification (since the forty-eighth round, where
/// the straight walk to that turn falls: [`Edges::on`]).
fn route_line_pick(
    feet: [f64; 3],
    heading: Option<f64>,
    aim: &crate::objective::Aim,
    way: Option<&Result<crate::route::Way, String>>,
    raw: bool,
) -> String {
    use crate::objective::Aim;
    let (door, to) = match aim {
        Aim::Target(p) => ("", *p),
        Aim::Door(p) => ("door ", *p),
        Aim::Elsewhere => return aim_line(feet, heading, aim),
    };
    let ground = |a: [f64; 3], b: [f64; 3]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let d = ground(feet, to);
    match way {
        Some(Err(_)) => format!(
            "objective: {door}{d:.0} units {} (no stored way: straight line)",
            cue_side(feet, heading, to)
        ),
        Some(Ok(w)) => match pick_turn(&w.points, feet, raw) {
            Some(t) if t.last => format!(
                "objective: {door}{d:.0} units {} (way {:.0})",
                cue_side(feet, heading, t.at),
                t.left
            ),
            Some(t) => {
                let side = cue_side(feet, heading, t.at);
                // Behind the walker: said plainly, before the turn.
                let back = if side == "behind you" {
                    "turn back, "
                } else {
                    ""
                };
                // Water the way crosses before the turn: said first,
                // with where it lies (since the forty-fifth round).
                let cross = crossing_words(w, feet, heading, ground(feet, t.at));
                // A narrow crossing within [`crate::route::NARROW_SAID_WITHIN`]
                // past the turn: said after it, in place of how the way
                // turns there (since the forty-eighth round).
                let then =
                    match narrow_after_turn(w, feet, heading, &t).filter(|_| cross.is_empty()) {
                        Some(n) => n,
                        None => turn_after(&pick_points(&w.points, raw), feet, t.at)
                            .map(|s| format!(", then {s}"))
                            .unwrap_or_default(),
                    };
                format!(
                    "objective: {door}{d:.0} units - {cross}{back}next turn {:.0} units {side}{then} (way {:.0})",
                    ground(feet, t.at),
                    t.left
                )
            }
            None => aim_line(feet, heading, aim),
        },
        None => aim_line(feet, heading, aim),
    }
}

/// How far (units on the ground) the way's next turn lies for its leg to
/// be long, and how far off the facing (degrees) such a turn is still said
/// `ahead, bear left` or `ahead, bear right` ([`long_leg_side`]; viewer
/// words since the fifty-eighth round, `play_long_leg_bearing_v1`).
pub const LONG_LEG: f64 = 1000.0;
pub const LONG_LEG_BEAR: f64 = 67.5;

/// `play_long_leg_bearing_v1` (`--play-long-leg-bearing`): the line with a
/// next turn [`LONG_LEG`] units or more from the feet (not the way's end)
/// that [`cue_side`] says `to the left` or `to the right` while it lies
/// within [`LONG_LEG_BEAR`] degrees of the facing said `ahead, bear left`
/// or `ahead, bear right` instead; the line as it is otherwise. `bear` is
/// said for a place 15 to 45 degrees off the facing ([`cue_side`]); the
/// 55th F's person read `next turn 1334 units to the right` for a turn 51
/// degrees to the right, turned a quarter turn, walked the 1,318-unit leg
/// 39 degrees off it and climbed the ridge's shoulder beside it.
pub fn long_leg_side(
    line: &str,
    feet: [f64; 3],
    heading: Option<f64>,
    points: &[[f64; 3]],
) -> String {
    let (Some(h), Some(t)) = (heading, pick_turn(points, feet, false)) else {
        return line.to_string();
    };
    let d = (t.at[0] - feet[0]).hypot(t.at[1] - feet[1]);
    if t.last || d < LONG_LEG {
        return line.to_string();
    }
    let rel = ((t.at[1] - feet[1]).atan2(t.at[0] - feet[0]).to_degrees() - h + 180.0)
        .rem_euclid(360.0)
        - 180.0;
    if rel.abs() > LONG_LEG_BEAR {
        return line.to_string();
    }
    let key = format!("next turn {d:.0} units ");
    let Some(i) = line.find(&key) else {
        return line.to_string();
    };
    let at = i + key.len();
    for (old, new) in [
        ("to the left", "ahead, bear left"),
        ("to the right", "ahead, bear right"),
    ] {
        if line[at..].starts_with(old) {
            let mut out = line.to_string();
            out.replace_range(at..at + old.len(), new);
            return out;
        }
    }
    line.to_string()
}

/// How long (seconds) and how near where it changed (units on the ground)
/// a change of the objective aid's way is said ([`way_changed_said`];
/// viewer words since the fifty-eighth round, `play_way_changed_said_v1`).
pub const WAY_CHANGED_SECONDS: f64 = 8.0;
pub const WAY_CHANGED_NEAR: f64 = 400.0;
/// Why the way changed, in a word: the feet left it, or it was refused or
/// held ahead ([`way_changed_said`]).
pub const WAY_OFF: &str = "off the way";
pub const WAY_CLOSED: &str = "ahead is closed";
/// The lead of a changed way's words.
pub const WAY_CHANGED_LEAD: &str = "way changed (";

/// `play_way_changed_said_v1` (`--play-way-changed`): a line whose next
/// turn lies behind the person (`turn back, next turn ...`) said with the
/// change of way before it, `way changed (off the way): turn back, next
/// turn 354 units behind you`; any other line as it is. The 54th F's
/// person read `turn back` three times where the way had changed under
/// them (a corner counted as reached while they walked straight on, a
/// walk 4 s off a turn said to the left, a rock that held them), and the
/// 55th F's once after a leg it walked off; none said that the way was a
/// new one.
pub fn way_changed_said(line: &str, why: &str) -> String {
    match line.find(" - turn back, next turn ") {
        Some(i) => {
            let at = i + " - ".len();
            let mut out = line.to_string();
            out.insert_str(at, &format!("{WAY_CHANGED_LEAD}{why}): "));
            out
        }
        None => line.to_string(),
    }
}

/// The objective aid's line with the words of the switches that follow
/// it (since the fifty-eighth round; the window and `route_walk` say the
/// same): `play_long_leg_bearing_v1` ([`long_leg_side`], over the shown
/// way's `points`) and `play_way_changed_said_v1` ([`way_changed_said`],
/// `changed`: when the shown way last gave way, where the feet stood and
/// why; said within [`WAY_CHANGED_SECONDS`] of `now` and
/// [`WAY_CHANGED_NEAR`] of where it changed).
pub fn aid_words(
    line: String,
    opts: &crate::walker::Options,
    feet: [f64; 3],
    heading: Option<f64>,
    way: Option<&crate::route::Way>,
    changed: Option<(f64, [f64; 3], &str)>,
    now: f64,
) -> String {
    let line = match way {
        Some(w) if opts.long_leg_bearing => long_leg_side(&line, feet, heading, &w.points),
        _ => line,
    };
    let line = match way {
        Some(w) if opts.narrow_next_leg => narrow_next_leg(&line, w, feet, heading),
        _ => line,
    };
    match changed {
        Some((t0, at, why))
            if opts.way_changed
                && now >= t0
                && now - t0 <= WAY_CHANGED_SECONDS
                && (feet[0] - at[0]).hypot(feet[1] - at[1]) <= WAY_CHANGED_NEAR =>
        {
            way_changed_said(&line, why)
        }
        _ => line,
    }
}

/// `play_narrow_after_turn_leg_v1` (`--play-narrow-next-leg`): the line
/// with a next turn (not the way's end) whose leg after it enters a
/// narrow stretch of the way ([`crate::route::Way::narrows`]) within
/// [`crate::route::NARROW_SAID_WITHIN`] units of the turn, along the way,
/// said with that turn (`next turn 276 units to the left, then narrow
/// crossing 352 units on, line up ...`), after how the way turns there
/// when the line says it (`..., then turn right, then narrow crossing
/// ...`: kept since round 58's measure, said in its place the lift's
/// sloppy walks went from 113.4 to 114.2 s), however far the feet stand
/// from the turn or off the way; the line as it is when it says a narrow
/// crossing already or there is none. [`narrow_after_turn`] counts its
/// 600 units from the feet, their distance off the way added
/// ([`crate::route::hold_ahead`]): the 54th G's person, walking straight
/// on 146 units off the way while it bent, read `next turn 237 units to
/// the left, then turn right` with the footbridge 352 units past that
/// turn (683 units counted from the feet), went down beside the boards
/// and fell to the creek.
pub fn narrow_next_leg(
    line: &str,
    w: &crate::route::Way,
    feet: [f64; 3],
    heading: Option<f64>,
) -> String {
    if line.contains("narrow crossing") {
        return line.to_string();
    }
    let Some(t) = pick_turn(&w.points, feet, false).filter(|t| !t.last) else {
        return line.to_string();
    };
    let to_turn = crate::route::along(&w.points, feet, t.at);
    let Some((_, l)) =
        crate::route::narrow_ahead(w, feet, to_turn + crate::route::NARROW_SAID_WITHIN)
    else {
        return line.to_string();
    };
    if l <= to_turn + 1.0 {
        return line.to_string();
    }
    let d = (t.at[0] - feet[0]).hypot(t.at[1] - feet[1]);
    let key = format!("next turn {d:.0} units ");
    let Some(i) = line.find(&key) else {
        return line.to_string();
    };
    let j = line[i..].find(" (way ").map_or(line.len(), |k| i + k);
    let piece = &line[i..j];
    format!(
        "{}{piece}, then narrow crossing {:.0} units on{}{}",
        &line[..i],
        l - to_turn,
        line_up_words(w, feet, heading),
        &line[j..]
    )
}

/// The words after a changed way's lead ([`way_changed_said`]), or the
/// words as they are.
fn after_way_changed(w: &str) -> &str {
    match w
        .strip_prefix(WAY_CHANGED_LEAD)
        .and_then(|x| x.split_once("): "))
    {
        Some((_, rest)) => rest,
        None => w,
    }
}

/// The words for water the way crosses before its next turn, else for a
/// narrow stretch of it (`narrow crossing 300 units ahead, bear right,
/// then `; [`crate::route::narrow_ahead`])
/// (`turn`: that turn's distance; viewer policy since the forty-fifth
/// round, `crate::route::crossing_ahead`): `cross the water 300
/// units ahead, bear left, then ` (the side from the facing, as
/// [`cue_side`]), `cross the water here, then ` once in it; empty when
/// none comes within [`crate::route::CROSSING_SAID_WITHIN`] and
/// before the turn. The 43rd L stood at a creek reading `next turn 627
/// units ahead` and could not tell where to cross.
pub fn crossing_words(
    w: &crate::route::Way,
    feet: [f64; 3],
    heading: Option<f64>,
    turn: f64,
) -> String {
    let within = crate::route::CROSSING_SAID_WITHIN.min(turn);
    match crate::route::crossing_ahead(w, feet, within) {
        Some((_, l)) if l < 1.0 => "cross the water here, then ".to_string(),
        Some((at, l)) => format!(
            "cross the water {:.0} units {}, then ",
            l,
            cue_side(feet, heading, at)
        ),
        // Narrow ground with a drop on both sides (since the forty-sixth
        // round: a small bridge over a creek the 44th L did not take for
        // the way).
        // Narrow ground within NARROW_SAID_WITHIN (since the forty-ninth
        // round; with the footbridge now found from farther, `narrow
        // crossing 762 units to the right` had the sloppy person turn a
        // whole side and walk into the creek beside it).
        None => {
            match crate::route::narrow_ahead(w, feet, within.min(crate::route::NARROW_SAID_WITHIN))
            {
                Some((_, l)) if l < 1.0 => "narrow crossing here, then ".to_string(),
                // Near the entry the words come from the stretch's own
                // direction, never from the bearing to the entry's point
                // (since the fiftieth round: the 48th L read the side flip
                // with tiny steps two units from it).
                Some((_, l)) if l <= NARROW_HERE_WITHIN => match near_entry_words(w, feet, heading)
                {
                    None => "narrow crossing here, then ".to_string(),
                    Some(x) => format!("narrow crossing {l:.0} units ahead{x}, then "),
                },
                Some((at, l)) => format!(
                    "narrow crossing {:.0} units {}{}, then ",
                    l,
                    cue_side(feet, heading, at),
                    line_up_words(w, feet, heading)
                ),
                None => String::new(),
            }
        }
    }
}

/// The way's next turn from the feet ([`crate::route::next_turn`]), or with
/// `raw` its next corner as it is.
fn pick_turn(points: &[[f64; 3]], feet: [f64; 3], raw: bool) -> Option<crate::route::Turn> {
    if raw {
        crate::route::next_turn_folding(points, feet, false, false)
    } else {
        crate::route::next_turn(points, feet)
    }
}

/// The corners a turn is named among: the way's simplification
/// ([`crate::route::turns`]), or with `raw` the way's own.
fn pick_points(points: &[[f64; 3]], raw: bool) -> Vec<[f64; 3]> {
    if raw {
        points.to_vec()
    } else {
        crate::route::turns(points)
    }
}

/// The words for a narrow crossing that comes after the next turn `t`
/// but within [`crate::route::NARROW_SAID_WITHIN`] along the way from the
/// feet (viewer policy since the forty-eighth round: the 46th L read `next
/// turn 264 units to the left` 485 units from the footbridge's entrance
/// and first read `narrow crossing` at 361 units, the deck left of the
/// crosshair): `, then narrow crossing 220 units on` (counted from the
/// turn), with how far to line up with its entrance's axis; `None` when
/// none.
pub fn narrow_after_turn(
    w: &crate::route::Way,
    feet: [f64; 3],
    heading: Option<f64>,
    t: &crate::route::Turn,
) -> Option<String> {
    let (_, l) = crate::route::narrow_ahead(w, feet, crate::route::NARROW_SAID_WITHIN)?;
    let to_turn = crate::route::along(&w.points, feet, t.at);
    (l > to_turn + 1.0).then(|| {
        format!(
            ", then narrow crossing {:.0} units on{}",
            l - to_turn,
            line_up_words(w, feet, heading)
        )
    })
}

/// The words for lining up with a narrow stretch near ahead
/// ([`crate::route::line_up`]; viewer policy since the forty-seventh
/// round): `, line up 80 units to the left` (the side from the facing,
/// else from the way's direction); empty when there is nothing to line up.
pub fn line_up_words(w: &crate::route::Way, feet: [f64; 3], heading: Option<f64>) -> String {
    let Some((off, half, l, d)) = crate::route::line_up_at(w, feet) else {
        return String::new();
    };
    if off.abs() <= half {
        // Farther from the entry the side said with the crossing aims at
        // it; only near it the facing along the stretch is said.
        if l > LINE_UP_NEAR {
            return String::new();
        }
        // Lined up across: the facing along the stretch (since the
        // forty-ninth round: the 47th L stood lined up across a gully it
        // took for the crossing with the footbridge off to its side).
        let Some(h) = heading else {
            return String::new();
        };
        let rel = ((d[1].atan2(d[0]).to_degrees() - h + 180.0).rem_euclid(360.0)) - 180.0;
        let lr = if rel > 0.0 { "left" } else { "right" };
        return match rel.abs() {
            a if a <= LINE_UP_FACING => String::new(),
            a if a <= 45.0 => format!(", line up: bear {lr}"),
            _ => format!(", line up: turn {lr}"),
        };
    }
    let to = [feet[0] - d[1] * off, feet[1] + d[0] * off, feet[2]];
    let side = match cue_side(feet, heading, to) {
        s @ ("to the left" | "to the right") => s,
        _ if off > 0.0 => "to the left",
        _ => "to the right",
    };
    format!(", line up {:.0} units {side}", off.abs())
}

/// Degrees the facing may lie off a narrow stretch's direction once lined
/// up across before the line says to turn along it, and how near its entry
/// (units along the way) that is said ([`line_up_words`]).
pub const LINE_UP_FACING: f64 = 10.0;
pub const LINE_UP_NEAR: f64 = 150.0;

/// How near a narrow crossing's entry (units along the way) the line says
/// `narrow crossing here` once the feet stand on its axis facing along it
/// within [`LINE_UP_FACING`], and takes the side of anything still to do
/// from the stretch's direction alone ([`near_entry_words`]; viewer policy
/// since the fiftieth round).
pub const NARROW_HERE_WITHIN: f64 = 120.0;

/// What is left to do within [`NARROW_HERE_WITHIN`] of a narrow crossing's
/// entry, from the stretch's direction and the feet's offset from its axis
/// only, so that a step that does not cross the axis or a turn never flips
/// a side: `, line up 30 units to the left` off the axis (left of the
/// stretch's direction), `, line up: bear right` on it facing more than
/// [`LINE_UP_FACING`] off; `None` when on the axis facing along it (the
/// crossing is here) or with no stretch near.
pub fn near_entry_words(
    w: &crate::route::Way,
    feet: [f64; 3],
    heading: Option<f64>,
) -> Option<String> {
    let (off, half, _, d) = crate::route::line_up_at(w, feet)?;
    if off.abs() > half {
        let side = if off > 0.0 {
            "to the left"
        } else {
            "to the right"
        };
        return Some(format!(", line up {:.0} units {side}", off.abs()));
    }
    let h = heading?;
    let rel = ((d[1].atan2(d[0]).to_degrees() - h + 180.0).rem_euclid(360.0)) - 180.0;
    let lr = if rel > 0.0 { "left" } else { "right" };
    match rel.abs() {
        a if a <= LINE_UP_FACING => None,
        a if a <= 45.0 => Some(format!(", line up: bear {lr}")),
        _ => Some(format!(", line up: turn {lr}")),
    }
}

/// Degrees the way turns at a corner beyond which the line says `turn
/// left` or `turn right` after the turn's distance (viewer policy since the
/// forty-sixth round: a person reading every few seconds reaches a turn
/// between two reads and needs to know which way it goes; the 44th F
/// walked 6.7 s past a 515-unit turn), beyond which `sharp left` or `sharp
/// right` (viewer policy), and beyond which it says `turn back`.
pub const TURN_SAID: f64 = 45.0;
pub const TURN_SHARP: f64 = 100.0;
pub const TURN_BACK: f64 = 150.0;
/// How far off the way (units) the feet stand before the way's own turn
/// at a corner names it when the walk from the feet turns less
/// ([`turn_after`]); on the way the two agree but for the walker's own
/// sway.
pub const TURN_OWN_OFF: f64 = 96.0;

/// How the way turns at its corner `at` (reached from `feet`): `turn
/// left` or `turn right` past [`TURN_SAID`], `sharp left` or `sharp right`
/// past [`TURN_SHARP`], `turn back` past [`TURN_BACK`]; `None` for a
/// gentler turn or the way's end. A turn the walk from the feet makes
/// gentler than [`TURN_SAID`] is `bear left` or `bear right` when the feet
/// stand more than [`TURN_OWN_OFF`] units off the way and the way's own
/// legs turn past it to the same side there: the way still turns there,
/// and from the feet the person turns less (viewer policy since the
/// fifty-first round: after a step aside at a wall the 49th B stood 12
/// units off where the 48th had and 179 off the way, the walk from the
/// feet turned 44 degrees where the way turns 59, and `then turn right`
/// went with nothing in its place; `turn right` there would have the
/// person turn a whole side where from the feet the way turns less).
pub fn turn_after(points: &[[f64; 3]], feet: [f64; 3], at: [f64; 3]) -> Option<&'static str> {
    let i = points.iter().position(|p| *p == at)?;
    let next = points.get(i + 1)?;
    let bearing = |p: [f64; 3], q: [f64; 3]| (q[1] - p[1]).atan2(q[0] - p[0]);
    let degrees = |a: f64, b: f64| ((b - a).to_degrees() + 180.0).rem_euclid(360.0) - 180.0;
    let b = bearing(at, *next);
    let turn = degrees(bearing(feet, at), b);
    let own = i
        .checked_sub(1)
        .map(|k| degrees(bearing(points[k], at), b))
        .filter(|o| o.abs() > TURN_SAID && o.signum() == turn.signum())
        .filter(|_| crate::route::off_way(points, feet) > TURN_OWN_OFF);
    if turn.abs() <= TURN_SAID {
        if let Some(o) = own {
            return Some(if o > 0.0 { "bear left" } else { "bear right" });
        }
    }
    match turn {
        t if t.abs() > TURN_BACK => Some("turn back"),
        t if t > TURN_SHARP => Some("sharp left"),
        t if t < -TURN_SHARP => Some("sharp right"),
        t if t > TURN_SAID => Some("turn left"),
        t if t < -TURN_SAID => Some("turn right"),
        _ => None,
    }
}

/// The objective aid's words (viewer aid, `--play-objective-aim`): the
/// ground distance and side from the heading as the cues give them
/// ([`cue_side`]) to the target, or to the load door toward it, or
/// `objective: elsewhere`.
pub fn aim_line(feet: [f64; 3], heading: Option<f64>, aim: &crate::objective::Aim) -> String {
    use crate::objective::Aim;
    let words = |to: [f64; 3]| {
        let d = (to[0] - feet[0]).hypot(to[1] - feet[1]);
        format!("{d:.0} units {}", cue_side(feet, heading, to))
    };
    match aim {
        Aim::Target(p) => format!("objective: {}", words(*p)),
        Aim::Door(p) => format!("objective: door {}", words(*p)),
        Aim::Elsewhere => "objective: elsewhere".to_string(),
    }
}

/// Degrees either side of the heading within which a place is said to
/// be straight `ahead`; from there to 45 degrees it is `ahead, bear
/// left` or `ahead, bear right` (viewer policy). The 24th session's A
/// stood at the house with its cue's aim, the doorway, 39 degrees to
/// the right and the crosshair on the siding beside it while the cue
/// said only `ahead`.
pub const CUE_STRAIGHT: f64 = 15.0;

/// Where `to` lies from the walker's heading (degrees from +X towards
/// +Y) as the cue words it.
pub fn cue_side(feet: [f64; 3], heading: Option<f64>, to: [f64; 3]) -> &'static str {
    let (dx, dy) = (to[0] - feet[0], to[1] - feet[1]);
    match heading {
        Some(h) if dx.hypot(dy) >= 1.0 => {
            let rel = (dy.atan2(dx).to_degrees() - h).rem_euclid(360.0);
            match rel {
                r if !(CUE_STRAIGHT..360.0 - CUE_STRAIGHT).contains(&r) => "ahead",
                r if r < 45.0 => "ahead, bear left",
                r if r > 315.0 => "ahead, bear right",
                r if r < 135.0 => "to the left",
                r if r < 225.0 => "behind you",
                _ => "to the right",
            }
        }
        _ => "here",
    }
}

/// One key of a person following a gate's words as they read them
/// ([`gate_keys`]; measurement and `play_door_gap_keyed_v1`): units held on
/// the back key, a turn (degrees, left positive), units held on the forward
/// key (held for the time those units take at the walking speed), and the
/// forward key held for [`KEYED_THROUGH`] units' time `through the gate`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GateKey {
    Back(f64),
    Turn(f64),
    Walk(f64),
    Through,
}

/// How far a person turns for a gate's turn words (degrees): `bear`,
/// `turn`, `turn sharp` (a quarter turn: the 56th G's person turned about a
/// quarter turn for `turn sharp right`), and how long they hold the forward
/// key for `through the gate` (units at the walking speed: the 56th G's
/// person held it 0.4 s, 120 units at the play preset's 300 a second). A
/// person's reading, not the game's ([`gate_keys`]).
pub const KEYED_BEAR: f64 = 40.0;
pub const KEYED_SIDE: f64 = 90.0;
pub const KEYED_SHARP: f64 = 90.0;
pub const KEYED_THROUGH: f64 = 120.0;

/// Where a walk of `track` (feet in order) first crosses the line through
/// `a` and `b` from the side of sign `s` (the sign of the distance across
/// the line the walk began on) to the other: the distance along the line
/// from its middle at the crossing, or `None` when it never crosses. The
/// shut-gate keyed check of `route_walk` (since the sixty-first round)
/// passes a walk that crosses between the gap's ends, wherever its feet
/// end; measurement only, nothing in the run reads it.
pub fn gap_crossing(track: &[[f64; 3]], a: [f64; 3], b: [f64; 3], s: f64) -> Option<f64> {
    let u = [b[0] - a[0], b[1] - a[1]];
    let l = u[0].hypot(u[1]).max(1e-9);
    let (u, n) = ([u[0] / l, u[1] / l], [-u[1] / l, u[0] / l]);
    let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let at = |p: &[f64; 3]| {
        let d = [p[0] - m[0], p[1] - m[1]];
        (d[0] * u[0] + d[1] * u[1], d[0] * n[0] + d[1] * n[1])
    };
    track.windows(2).find_map(|w| {
        let (p, q) = (at(&w[0]), at(&w[1]));
        (s * p.1 >= 0.0 && s * q.1 < 0.0).then(|| {
            let f = p.1 / (p.1 - q.1);
            p.0 + f * (q.0 - p.0)
        })
    })
}

/// How far a person keying `go round on the left` steps to that side
/// (units of the forward key after a quarter turn) before turning back to
/// the facing and walking on [`crate::walker::GO_ROUND_ON`] units: the
/// headless sloppy person's step aside (`route_walk`). A person's
/// reading, not the game's ([`round_keys`]).
pub const KEYED_ROUND_ASIDE: f64 = 200.0;

/// The way round a hold as a person keys it (since the sixtieth round, the
/// check of `play_hold_answered_before_cue_v1` at a gate the way does not
/// go through): `[go round ]on the left` (or `right`), after `back off N
/// units, then ` when said: the back key for N units, a quarter turn to
/// that side, [`KEYED_ROUND_ASIDE`] units, a quarter turn back, then
/// [`crate::walker::GO_ROUND_ON`] units on. `None` for other words.
pub fn round_keys(words: &str) -> Option<Vec<GateKey>> {
    let mut x = words.trim();
    x = x.strip_prefix("go round ").unwrap_or(x);
    let mut keys = Vec::new();
    if let Some(b) = x.strip_prefix("back off ") {
        let (n, rest) = units(b)?;
        keys.push(GateKey::Back(n));
        x = rest.trim_start().trim_start_matches(", then ").trim_start();
    }
    let side = if x.starts_with("on the left") {
        KEYED_SIDE
    } else if x.starts_with("on the right") {
        -KEYED_SIDE
    } else {
        return None;
    };
    keys.extend([
        GateKey::Turn(side),
        GateKey::Walk(KEYED_ROUND_ASIDE),
        GateKey::Turn(-side),
        GateKey::Walk(crate::walker::GO_ROUND_ON),
    ]);
    Some(keys)
}

/// A gate's words as a person keys them ([`GateKey`]), and whether the
/// words lead through the gate (`true`: `the gap: turn right, walk 60
/// units, then turn left through the gate`) or only to its gap (`false`:
/// `the gate's gap is 80 units ahead, but the way does not go through this
/// gate`). The words may stand anywhere in a held line. `None` for words
/// that are not a gate's way (`press E to open it` among them).
pub fn gate_keys(words: &str) -> Option<(Vec<GateKey>, bool)> {
    let turn_of = |w: &str| -> f64 {
        let w = w.trim();
        let lr = if w.ends_with("left") { 1.0 } else { -1.0 };
        if w.starts_with("turn back") {
            READ_BACK
        } else if w.starts_with("turn sharp ") {
            lr * KEYED_SHARP
        } else if w.starts_with("turn ") {
            lr * KEYED_SIDE
        } else if w.starts_with("bear ") {
            lr * KEYED_BEAR
        } else {
            0.0
        }
    };
    if let Some(keys) = round_keys(words) {
        return Some((keys, false));
    }
    if let Some(i) = words.find("the gate's gap is ") {
        let x = &words[i + "the gate's gap is ".len()..];
        let (n, rest) = units(x)?;
        let side = rest.trim_start();
        let t = if side.starts_with("on the left") {
            KEYED_SIDE
        } else if side.starts_with("on the right") {
            -KEYED_SIDE
        } else if side.starts_with("behind") {
            READ_BACK
        } else {
            0.0
        };
        return Some((vec![GateKey::Turn(t), GateKey::Walk(n)], false));
    }
    let i = words.find(crate::walker::GATE_GAP)?;
    let mut x = &words[i + crate::walker::GATE_GAP.len()..];
    let mut keys = Vec::new();
    if let Some(b) = x.strip_prefix("back off ") {
        let (n, rest) = units(b)?;
        keys.push(GateKey::Back(n));
        x = rest.trim_start_matches(", ");
    }
    for part in x.split(", then ") {
        if let Some(j) = part.find(" through the gate") {
            let w = &part[..j];
            keys.push(GateKey::Turn(if w.trim() == "on" {
                0.0
            } else {
                turn_of(w)
            }));
            keys.push(GateKey::Through);
            return Some((keys, true));
        }
        let j = part.find("walk ")?;
        let (n, _) = units(&part[j + "walk ".len()..])?;
        keys.push(GateKey::Turn(turn_of(part[..j].trim_end_matches(", "))));
        keys.push(GateKey::Walk(n));
    }
    None
}

/// What a person who obeys the status line's words literally does with
/// one reading of it ([`reading`]; measurement and tests only, nothing
/// about the game: `route_walk`'s sloppy person reads the line this way
/// since the forty-sixth round). Angles are degrees, left positive; the
/// person turns before walking, walks, then turns again.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Reading {
    /// Units to back off (the back key) before anything else.
    pub back: f64,
    /// A step to one side first (`go round on the left`: `Some(true)`).
    pub aside: Option<bool>,
    /// Degrees to turn before walking.
    pub turn: f64,
    /// Units to walk after the turn.
    pub walk: f64,
    /// Degrees to turn once the walk is done (`then sharp right`).
    pub then: f64,
    /// The words say `turn back`.
    pub turn_back: bool,
    /// The side the words name for where to go (left: `Some(true)`),
    /// `None` for ahead, behind or no side.
    pub side: Option<bool>,
    /// Units to step sideways first to line up with a narrow crossing
    /// (`line up 80 units to the left`: 80; to the right negative).
    pub line_up: f64,
    /// The drop words said with the turn ([`with_edges`]; since the
    /// forty-eighth round).
    pub drops: Edges,
}

/// How far a person turns for each side word (degrees): `bear`, `to the
/// left` or `to the right`, `sharp`, `turn back` (measurement only).
pub const READ_BEAR: f64 = 30.0;
pub const READ_SIDE: f64 = 90.0;
pub const READ_SHARP: f64 = 120.0;
pub const READ_BACK: f64 = 180.0;
/// How far a person walks for `way out: ...` (units).
pub const READ_OUT: f64 = 200.0;

/// The side words' turn (left positive) and side, from [`cue_side`]'s
/// words.
fn side_turn(s: &str) -> (f64, Option<bool>) {
    let s = s.trim();
    if s.starts_with("ahead, bear left") {
        (READ_BEAR, Some(true))
    } else if s.starts_with("ahead, bear right") {
        (-READ_BEAR, Some(false))
    } else if s.starts_with("behind") {
        (READ_BACK, None)
    } else if s.starts_with("to the left") {
        (READ_SIDE, Some(true))
    } else if s.starts_with("to the right") {
        (-READ_SIDE, Some(false))
    } else {
        (0.0, None)
    }
}

/// The `then` words' turn: `sharp left`, `sharp right`, `turn back`.
fn then_turn(s: &str) -> f64 {
    let s = s.trim_start();
    if s.starts_with("sharp left") {
        READ_SHARP
    } else if s.starts_with("sharp right") {
        -READ_SHARP
    } else if s.starts_with("turn back") {
        READ_BACK
    } else if s.starts_with("turn left") {
        READ_SIDE
    } else if s.starts_with("turn right") {
        -READ_SIDE
    } else {
        0.0
    }
}

/// The number before ` units` at the start of `s`, and the rest after it.
fn units(s: &str) -> Option<(f64, &str)> {
    let s = s.trim_start();
    let end = s.find(" units")?;
    let n = s[..end].trim().parse::<f64>().ok()?;
    Some((n, &s[end + " units".len()..]))
}

/// The status line's words as a person obeying them literally reads them
/// ([`Reading`]): the held cue (`blocked ... - go round on the left, then
/// <the way's words>`, `back off N units`) or the objective aid's line
/// (`objective: D units - [turn back, ]next turn N units <side>[, then
/// sharp right] (way ...)`, `held N units <side>, pass it on the left`,
/// `cross the water N units <side>, then ...`, the aimed point's side
/// when no turn comes first). Words it does not know read as standing
/// still.
pub fn reading(line: &str) -> Reading {
    // `face about, then ...` at the opening (since the forty-eighth
    // round): the rest read from the facing turned about, then the turn
    // about added; not a return.
    if let Some(i) = line.find(" - face about, then ") {
        let rest = format!(
            "{} - {}",
            &line[..i],
            &line[i + " - face about, then ".len()..]
        );
        let mut r = reading(&rest);
        r.turn = (r.turn + READ_BACK + 180.0).rem_euclid(360.0) - 180.0;
        if r.turn == -180.0 {
            r.turn = READ_BACK;
        }
        return r;
    }
    let mut r = Reading::default();
    let line = line.trim();
    // The way's words without the brackets after them.
    let cut = |s: &str| -> String { s.split(" (way ").next().unwrap_or(s).to_string() };
    // `no way from here - go back N units` (since the fifty-second round):
    // turned about, that far.
    if let Some(x) = line.strip_prefix(NO_WAY) {
        if let Some(i) = x.find("go back ") {
            r.walk = units(&x[i + "go back ".len()..]).map_or(0.0, |u| u.0);
        }
        r.turn = READ_BACK;
        r.turn_back = true;
        return r;
    }
    // `blocked - ... - new way: next turn ...`: the new way's words.
    if let (true, Some(i)) = (line.starts_with("blocked"), line.find(NEW_WAY)) {
        return reading(&format!(
            "objective: 0 units - {}",
            &line[i + NEW_WAY.len()..]
        ));
    }
    if line.starts_with("blocked") {
        // `blocked - at your right (a fixed piece) - go round on the left,
        // then next turn ...`; `- back off 200 units`; `- go round: ...`.
        let rest = match line.split_once(") - ").or_else(|| {
            let mut it = line.splitn(3, " - ");
            let _ = it.next();
            let second = it.next()?;
            match it.next() {
                Some(third) => Some((second, third)),
                None => Some(("", second)),
            }
        }) {
            Some((_, rest)) => rest.to_string(),
            None => return r,
        };
        let rest = cut(&rest);
        // `the gate's gap is 40 units on the left, but the way does not go
        // through this gate: next turn ...` (since the fifty-sixth round):
        // the way's piece, not the gap.
        if let Some(i) = rest.find(crate::walker::GAP_NOT_THROUGH) {
            let w = rest[i + crate::walker::GAP_NOT_THROUGH.len()..].trim_start_matches(": ");
            return if w.is_empty() {
                r
            } else {
                reading(&format!("objective: 0 units - {w}"))
            };
        }
        // `the gap: turn sharp right, walk 50 units, then turn left through
        // the gate` (since the fifty-eighth round,
        // `play_door_gap_bearing_v1`): the turn, the walk, the turn after.
        if let Some(x) = rest.strip_prefix(crate::walker::GATE_GAP) {
            let turn_of = |w: &str| -> f64 {
                let w = w.split(',').next().unwrap_or(w).trim();
                let lr = if w.ends_with("left") { 1.0 } else { -1.0 };
                if w.starts_with("turn back") {
                    READ_BACK
                } else if w.starts_with("turn sharp") {
                    lr * 135.0
                } else if w.starts_with("turn ") {
                    lr * READ_SIDE
                } else if w.starts_with("bear ") {
                    lr * 45.0
                } else {
                    0.0
                }
            };
            let x = match x.strip_prefix("back off ").and_then(units) {
                Some((n, rest)) => {
                    r.back = n;
                    rest.trim_start_matches(", ")
                }
                None => x,
            };
            let (first, then) = x.split_once(", then ").unwrap_or((x, ""));
            if let Some(i) = first.find("walk ") {
                r.walk = units(&first[i + "walk ".len()..]).map_or(0.0, |u| u.0);
                r.turn = turn_of(first[..i].trim_end_matches(", "));
                r.then = turn_of(then.split(" through").next().unwrap_or(""));
            } else {
                r.turn = turn_of(first.split(" through").next().unwrap_or(""));
            }
            r.side = (r.turn != 0.0 && r.turn.abs() < 180.0).then_some(r.turn > 0.0);
            r.turn_back = r.turn == READ_BACK;
            return r;
        }
        if let Some(i) = rest.find("back off ") {
            if let Some((n, _)) = units(&rest[i + "back off ".len()..]) {
                r.back = n;
            }
        }
        let mut pieces = rest.split(", then ");
        let head = pieces.next().unwrap_or(&rest);
        // `back off 190 units, then on the right`: the side after the
        // back-off (since the forty-ninth round; before, the side was read
        // only in the first piece and a person backed off, then walked the
        // way's words into the same hold).
        let side_piece = if head.starts_with("back off ") {
            pieces.next().unwrap_or("")
        } else {
            head
        };
        // `way out: to the left`: turned that way, a few steps on.
        if let Some(x) = head.strip_prefix("way out: ") {
            if x.starts_with("turn back") {
                r.turn = READ_BACK;
                r.turn_back = true;
            } else if x.starts_with("ahead") {
                r.turn = 0.0;
            } else {
                let lr = if x.ends_with("left") { 1.0 } else { -1.0 };
                r.turn = lr
                    * if x.starts_with("bear") {
                        45.0
                    } else if x.starts_with("sharp") {
                        135.0
                    } else {
                        READ_SIDE
                    };
                r.side = Some(lr > 0.0);
            }
            r.walk = READ_OUT;
            return r;
        }
        if side_piece.contains("on the left") {
            r.aside = Some(true);
        } else if side_piece.contains("on the right") {
            r.aside = Some(false);
        }
        if let Some(w) = rest.strip_prefix("go round: ") {
            let way = reading(&format!("objective: 0 units - {w}"));
            return Reading {
                back: r.back,
                ..way
            };
        }
        // The way's words after the way round: read after it is done
        // (the next reading).
        return r;
    }
    let Some(body) = line
        .strip_prefix("objective: ")
        .or_else(|| line.strip_prefix("guide: "))
    else {
        return r;
    };
    let body = cut(body);
    let body = body.strip_prefix("door ").unwrap_or(&body).to_string();
    let Some((d, after)) = units(&body) else {
        return r;
    };
    let Some(words) = after.strip_prefix(" - ") else {
        // No turn before the aimed point: its side and distance.
        let (turn, side) = side_turn(after);
        r.turn = turn;
        r.side = side;
        r.turn_back = turn == READ_BACK;
        r.walk = d;
        // `play_drop_literal_walk_v1` (since the fifty-ninth round).
        r.drops.past = after.contains("drop past it");
        return r;
    };
    // A changed way's lead (since the fifty-eighth round): the words after
    // it.
    let mut w = after_way_changed(words.trim());
    // The facing falls (since the forty-eighth round).
    if let Some(x) = w.strip_prefix("drop ahead, ") {
        r.drops.ahead = true;
        w = x;
    }
    // Water or a narrow crossing said before the turn: walk there first.
    for lead in ["cross the water ", "narrow crossing "] {
        if let Some(x) = w.strip_prefix(lead) {
            if let Some((n, rest)) = units(x) {
                let (t, side) = side_turn(rest);
                r.turn = t;
                r.side = side;
                r.walk = n;
                // `line up: bear left` (since the forty-ninth round): a turn
                // of half the words' along the stretch.
                if let Some(i) = rest.find("line up: ") {
                    let x = rest[i + "line up: ".len()..]
                        .split(',')
                        .next()
                        .unwrap_or("");
                    let a = if x.starts_with("bear") {
                        READ_BEAR / 2.0
                    } else {
                        READ_SIDE / 2.0
                    };
                    r.turn += if x.contains("left") { a } else { -a };
                }
                if let Some(i) = rest.find("line up ") {
                    if let Some((u, lr)) = units(&rest[i + "line up ".len()..]) {
                        r.line_up = if lr.trim_start().starts_with("to the left") {
                            u
                        } else {
                            -u
                        };
                    }
                }
                return r;
            }
            if let Some(rest) = x.strip_prefix("here, then ") {
                w = rest;
            }
        }
    }
    if let Some(x) = w.strip_prefix("turn back, ") {
        r.turn_back = true;
        w = x;
    }
    if let Some(x) = w.strip_prefix("next turn ") {
        if let Some((n, rest)) = units(x) {
            let (main, then) = match rest.split_once(", then ") {
                Some((m, t)) => (m, Some(t)),
                None => (rest, None),
            };
            r.drops.left = main.contains("drop on the left") || main.contains("drop on both");
            r.drops.right = main.contains("drop on the right") || main.contains("drop on both");
            r.drops.past = main.contains("drop past it");
            let (t, side) = side_turn(main);
            r.turn = t;
            r.side = side;
            r.walk = n;
            r.then = then.map_or(0.0, then_turn);
            r.turn_back |= t == READ_BACK;
        }
        return r;
    }
    // `held N units <where>, pass it on the left`, `..., back off 200
    // units`, `a door N units <where>, open it`, `step N units <side>`.
    for lead in ["held ", "a door ", "step "] {
        if let Some(x) = w.strip_prefix(lead) {
            if let Some((n, rest)) = units(x) {
                let (t, side) = side_turn(rest);
                r.turn = t;
                r.side = side;
                r.walk = n;
                if let Some(i) = rest.find("back off ") {
                    r.back = units(&rest[i + "back off ".len()..]).map_or(0.0, |u| u.0);
                    r.walk = 0.0;
                }
                if rest.contains("pass it on the left") {
                    r.aside = Some(true);
                } else if rest.contains("pass it on the right") {
                    r.aside = Some(false);
                }
                // `held 0 units ahead, way out: to the left` (since the
                // forty-seventh round): the way out from where it stands.
                if let Some(i) = rest.find("way out: ") {
                    let out = rest[i..].split(" (way ").next().unwrap_or(&rest[i..]);
                    return reading(&format!("blocked - ahead - {out}"));
                }
            }
            return r;
        }
    }
    r
}

/// Where a walk of the person's keys toward the way's next turn meets a
/// fall the walker cannot climb back (`crate::walker::KEYS_FALL`; viewer
/// policy since the forty-eighth round: the 46th F faced 146 degrees,
/// read `next turn 955 units ahead, bear right` for a turn at 121, bore
/// right by 7 and stepped off the deck's approach, a fall of 387 units,
/// while the straight walk to the turn stays on the deck): the facing
/// itself (`ahead`), a walk [`EDGE_AIM`] degrees left or right of the
/// turn's bearing, and a walk on past the turn along the same bearing
/// (`past`), each for at most [`EDGE_LOOK`] units (the walk past the turn
/// as far as the turn lies, at most [`EDGE_LOOK_ON`], since the
/// forty-ninth round).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Edges {
    pub ahead: bool,
    pub left: bool,
    pub right: bool,
    pub past: bool,
    /// The straight walk to the turn itself falls within [`EDGE_LOOK_ON`]
    /// (the turn folded over corners that go round a drop): the line names
    /// the way's next corner as it is instead ([`route_line_opening`]).
    pub on: bool,
    /// A turn [`cue_side`] names `to the left` or `to the right` from the
    /// facing: the walk a quarter turn that way from the facing, as the
    /// words say it, falls within the turn's distance (at most
    /// [`EDGE_LOOK_ON`]; since the fifty-third round, for
    /// [`with_edges_at`]; no words of its own).
    pub quarter: bool,
    /// Under `play_drop_literal_walk_v1` (`--play-drop-literal`, since the
    /// fifty-ninth round; [`edges_with`]): what the person's own walk on
    /// each of the two side words meets; all [`LiteralFall::Stays`]
    /// otherwise.
    pub literal: Literal,
}

/// Where the walk a person makes for side words meets a fall
/// ([`Literal`]): nowhere within [`LITERAL_OVER`] times the turn's
/// distance, only past the turn's distance, or within it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LiteralFall {
    #[default]
    Stays,
    Past,
    Within,
}

/// `play_drop_literal_walk_v1` (`--play-drop-literal`, since the
/// fifty-ninth round): the walks a person makes for a next turn said
/// `ahead, bear left` (the facing turned [`READ_BEAR`] degrees that way)
/// and `to the left` (turned [`READ_SIDE`]), each held as far as the turn
/// lies times [`LITERAL_OVER`] (a person overshoots a turn by up to its own
/// distance; at most [`EDGE_LOOK_ON`]); for the way's end (`end`) the walk
/// its own side words say ([`cue_side`]: ahead, bear, to the side, behind).
/// The fork's sloppy person, seeds 5 and 10 of rounds 55 to 58, fell twice
/// off the large wooden deck's north edge: told `next turn 161 units to the
/// right` for a turn 48 degrees right, it turned a quarter turn and walked
/// 229 units (the quarter turn's walk falls at about 200, past the 161 the
/// [`Edges::quarter`] look covers); told `drop ahead, next turn 212 units
/// ahead, bear left` for a turn 55 degrees left, it bore 30 degrees and
/// fell 80 units on, where the turn's own bearing and 20 degrees either
/// side of it stay on the deck.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Literal {
    pub bear: LiteralFall,
    pub side: LiteralFall,
    pub end: LiteralFall,
}

/// How far a person may walk past a turn, as a multiple of the turn's
/// distance ([`Literal`]; the sloppy person of `route_walk` walks a turn's
/// distance over by 0 to 100 %).
pub const LITERAL_OVER: f64 = 2.0;
/// From how many degrees off the facing a turn said `ahead, bear ...` may
/// be said `to the ...` instead, and up to how many a turn said `to the
/// ...` may be said `ahead, bear ...` ([`Literal`]).
pub const LITERAL_SIDE_FROM: f64 = 30.0;
pub const LITERAL_BEAR_UPTO: f64 = 90.0;

/// How far (units) and how many degrees off the turn's bearing the walks
/// of [`Edges`] look; how far the feet move or the facing turns (units,
/// degrees) before [`EdgeCache`] looks again.
pub const EDGE_LOOK: f64 = 300.0;
pub const EDGE_LOOK_ON: f64 = 1200.0;
/// The farthest turn (units from the feet) whose walk past looks as far on
/// as the turn lies ([`Edges::past`]); past a farther turn the walk looks
/// [`EDGE_LOOK`] on, as before the forty-ninth round. A turn farther than
/// about one read's walk is read again before it is reached (viewer policy
/// since the fiftieth round: the far look said `drop past it` for turns
/// 1000 to 1500 units on, and the sloppy person's fork walk went from 1 to
/// 5 falls over 150 units).
pub const EDGE_PAST_NEAR: f64 = 800.0;
/// How far from the feet (units) one hold of the forward key takes the
/// person: four seconds at the play preset's walk speed of 300 units a
/// second. Past a turn farther than [`EDGE_PAST_NEAR`] the walk past it
/// still looks as far as this reach from the feet ([`past_look`]; viewer
/// policy since the fifty-first round: a fall the next hold can reach is
/// said, one beyond it waits for a nearer read).
pub const EDGE_REACH: f64 = 1200.0;
pub const EDGE_AIM: f64 = 20.0;
pub const EDGE_AGAIN: f64 = 32.0;
pub const EDGE_AGAIN_TURN: f64 = 10.0;

/// The [`Edges`] about the turn at `to` from `feet` facing `heading`
/// (degrees from +X toward +Y), where `falls(from, bearing, units)` says
/// whether the person's forward key held that far from `from` at that
/// bearing falls (`crate::walker::Walker::keys_fall`). The facing is
/// looked along only when it lies more than [`CUE_STRAIGHT`] off the
/// turn's bearing (else it is the walk to the turn); the walk past the
/// turn only for a turn that is not the way's end (`last`).
pub fn edges(
    feet: [f64; 3],
    heading: Option<f64>,
    to: [f64; 3],
    last: bool,
    falls: impl Fn([f64; 3], f64, f64) -> bool,
) -> Edges {
    edges_with(feet, heading, to, last, false, falls)
}

/// [`edges`], with [`Edges::literal`] read when `literal`
/// (`play_drop_literal_walk_v1`): for a turn 15 to 135 degrees off the
/// facing, the walks of `bear` and of a quarter turn toward it, each
/// [`LITERAL_OVER`] times the turn's distance (at most [`EDGE_LOOK_ON`]),
/// and where one falls whether it falls within the turn's distance; for the
/// way's end (`last`), the walk its side words say.
pub fn edges_with(
    feet: [f64; 3],
    heading: Option<f64>,
    to: [f64; 3],
    last: bool,
    literal: bool,
    falls: impl Fn([f64; 3], f64, f64) -> bool,
) -> Edges {
    let d = (to[0] - feet[0]).hypot(to[1] - feet[1]);
    if d < 1.0 {
        return Edges::default();
    }
    let mut lit = Literal::default();
    if let (true, Some(h)) = (literal, heading) {
        let b = (to[1] - feet[1]).atan2(to[0] - feet[0]).to_degrees();
        let rel = (b - h + 180.0).rem_euclid(360.0) - 180.0;
        let far = (LITERAL_OVER * d).min(EDGE_LOOK_ON);
        let near = d.min(EDGE_LOOK_ON);
        let fall = |turn: f64| {
            if !falls(feet, h + turn, far) {
                LiteralFall::Stays
            } else if far > near && !falls(feet, h + turn, near) {
                LiteralFall::Past
            } else {
                LiteralFall::Within
            }
        };
        let s = rel.signum();
        if last {
            let turn = match rel.abs() {
                a if a <= CUE_STRAIGHT => 0.0,
                a if a <= 45.0 => s * READ_BEAR,
                a if a <= 135.0 => s * READ_SIDE,
                _ => READ_BACK,
            };
            lit.end = fall(turn);
        } else if rel.abs() > CUE_STRAIGHT && rel.abs() < 135.0 {
            lit.bear = fall(s * READ_BEAR);
            lit.side = fall(s * READ_SIDE);
        }
    }
    let mut e = edges_plain(feet, heading, to, last, d, falls);
    e.literal = lit;
    e
}

fn edges_plain(
    feet: [f64; 3],
    heading: Option<f64>,
    to: [f64; 3],
    last: bool,
    d: f64,
    falls: impl Fn([f64; 3], f64, f64) -> bool,
) -> Edges {
    let look = d.min(EDGE_LOOK);
    let b = (to[1] - feet[1]).atan2(to[0] - feet[0]).to_degrees();
    let off = |h: f64| ((h - b + 180.0).rem_euclid(360.0) - 180.0).abs();
    Edges {
        ahead: heading.is_some_and(|h| off(h) > CUE_STRAIGHT && falls(feet, h, look)),
        left: falls(feet, b + EDGE_AIM, look),
        right: falls(feet, b - EDGE_AIM, look),
        // As far on past the turn as the turn lies (since the forty-ninth
        // round; EDGE_LOOK before: the sloppy person overshot a turn 724
        // units on by more than 300 and stepped off the deck's broken end),
        // for a turn within EDGE_PAST_NEAR (since the fiftieth round).
        past: !last && falls(to, b, past_look(d)),
        on: falls(feet, b, d.min(EDGE_LOOK_ON)),
        quarter: heading.is_some_and(|h| {
            let rel = (b - h + 180.0).rem_euclid(360.0) - 180.0;
            (45.0..135.0).contains(&rel.abs())
                && falls(feet, h + 90.0 * rel.signum(), d.min(EDGE_LOOK_ON))
        }),
        literal: Literal::default(),
    }
}

/// How far on past a turn `d` units from the feet [`edges`] looks: as far
/// as the turn lies within [`EDGE_PAST_NEAR`] (at most [`EDGE_LOOK_ON`]),
/// past a farther turn [`EDGE_LOOK`] or, when more, as far as the next
/// hold's reach from the feet ([`EDGE_REACH`]).
pub fn past_look(d: f64) -> f64 {
    if d <= EDGE_PAST_NEAR {
        d.min(EDGE_LOOK_ON)
    } else {
        d.min(EDGE_LOOK.max(EDGE_REACH - d))
    }
}

/// [`Edges`] kept between frames, for the two turns last asked about (the
/// next turn and the way's next corner): looked for again when the feet
/// move [`EDGE_AGAIN`] units or the facing turns [`EDGE_AGAIN_TURN`]
/// degrees.
#[derive(Debug, Clone, Default)]
pub struct EdgeCache {
    kept: Vec<(EdgeAsked, Edges)>,
    /// [`edges_with`]'s `literal` (`play_drop_literal_walk_v1`).
    literal: bool,
    /// [`EdgeCache::get_within`]: each walk's answer, by where it starts,
    /// its bearing and its length, while the walking world stays as it was
    /// (`world`, the caller's token of its state).
    walks: Vec<(EdgeWalk, bool)>,
    world: u64,
}

/// What a walk of [`edges_with`] is: its start, its bearing (degrees) and
/// its length (units).
pub type EdgeWalk = ([f64; 3], f64, f64);

/// The most walks [`EdgeCache`] keeps answered (the oldest go first): a
/// line asks at most ten walks for each of its two turns.
pub const EDGE_WALKS_KEPT: usize = 64;

/// What [`EdgeCache`] keeps an answer for: the feet, the facing, the turn.
type EdgeAsked = ([f64; 3], Option<f64>, [f64; 3]);

impl EdgeCache {
    /// The edges about the turn at `to` ([`edges`]), looked for again only
    /// when due.
    pub fn get(
        &mut self,
        feet: [f64; 3],
        heading: Option<f64>,
        to: [f64; 3],
        last: bool,
        falls: impl Fn([f64; 3], f64, f64) -> bool,
    ) -> Edges {
        let fresh = |(f, h, _): &EdgeAsked| {
            (f[0] - feet[0]).hypot(f[1] - feet[1]) <= EDGE_AGAIN
                && match (*h, heading) {
                    (Some(a), Some(b)) => {
                        ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs() <= EDGE_AGAIN_TURN
                    }
                    (a, b) => a.is_some() == b.is_some(),
                }
        };
        if let Some((_, e)) = self.kept.iter().find(|(k, _)| k.2 == to && fresh(k)) {
            return *e;
        }
        let e = edges_with(feet, heading, to, last, self.literal, falls);
        self.kept.retain(|(k, _)| k.2 != to);
        if self.kept.len() >= 2 {
            self.kept.remove(0);
        }
        self.kept.push(((feet, heading, to), e));
        e
    }

    /// [`EdgeCache::get`] whose walks may not all be answered at once (the
    /// window's objective aid, since W3: in the vault's pod room the walks
    /// of one line took 2 s on the Mac and 8 s on the two-core machine, on
    /// the run's thread, the play clock held). `falls` answers a walk, or
    /// `None` when it has not ended yet (the caller walks it on later,
    /// [`crate::walker::Walker::keys_fall_on`]). Each walk answered is kept
    /// ([`EDGE_WALKS_KEPT`]) and not asked again from the same start, at
    /// the same bearing and length, while the walking world stays as it was
    /// ([`EdgeCache::set_world`]): a person standing and turning asks the
    /// walks along and beside the turn again and again. The edges, once
    /// every walk they need is answered, are kept as [`EdgeCache::get`]
    /// keeps them; until then the edges last kept for the same turn are
    /// given (from a little way back or another facing), else none (the
    /// line without drop words, viewer policy).
    pub fn get_within(
        &mut self,
        feet: [f64; 3],
        heading: Option<f64>,
        to: [f64; 3],
        last: bool,
        mut falls: impl FnMut([f64; 3], f64, f64) -> Option<bool>,
    ) -> Option<Edges> {
        let fresh = |(f, h, _): &EdgeAsked| {
            (f[0] - feet[0]).hypot(f[1] - feet[1]) <= EDGE_AGAIN
                && match (*h, heading) {
                    (Some(a), Some(b)) => {
                        ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs() <= EDGE_AGAIN_TURN
                    }
                    (a, b) => a.is_some() == b.is_some(),
                }
        };
        if let Some((_, e)) = self.kept.iter().find(|(k, _)| k.2 == to && fresh(k)) {
            return Some(*e);
        }
        let walks = std::cell::RefCell::new(std::mem::take(&mut self.walks));
        let open = std::cell::Cell::new(false);
        let falls = std::cell::RefCell::new(&mut falls);
        let e = edges_with(feet, heading, to, last, self.literal, |f, b, u| {
            if let Some((_, x)) = walks.borrow().iter().find(|(k, _)| *k == (f, b, u)) {
                return *x;
            }
            // One walk at a time: the first not answered is walked on, the
            // rest wait for it.
            if open.get() {
                return false;
            }
            match (falls.borrow_mut())(f, b, u) {
                Some(x) => {
                    let mut w = walks.borrow_mut();
                    if w.len() >= EDGE_WALKS_KEPT {
                        w.remove(0);
                    }
                    w.push(((f, b, u), x));
                    x
                }
                None => {
                    open.set(true);
                    false
                }
            }
        });
        self.walks = walks.into_inner();
        if open.get() {
            return self.kept.iter().find(|(k, _)| k.2 == to).map(|(_, e)| *e);
        }
        self.kept.retain(|(k, _)| k.2 != to);
        if self.kept.len() >= 2 {
            self.kept.remove(0);
        }
        self.kept.push(((feet, heading, to), e));
        Some(e)
    }

    /// The caller's token of the walking world's state: a change forgets
    /// the walks answered ([`EdgeCache::get_within`]).
    pub fn set_world(&mut self, world: u64) {
        if self.world != world {
            self.walks.clear();
            self.world = world;
        }
    }

    /// Forgets the edges (no way shown).
    pub fn clear(&mut self) {
        self.kept.clear();
    }

    /// Reads [`Edges::literal`] from now on when `on`
    /// (`play_drop_literal_walk_v1`, the walker's `drop_literal`); a
    /// change forgets what was kept.
    pub fn set_literal(&mut self, on: bool) {
        if self.literal != on {
            self.kept.clear();
            self.literal = on;
        }
    }
}

/// How many degrees off the facing a turn named with drop words
/// ([`Edges`]), or whose quarter turn as the words say it falls
/// ([`Edges::quarter`]), is still said `ahead, bear left` (`right`)
/// instead of `to the left` (viewer policy since the fifty-third round:
/// the sloppy person led over the large wooden deck read `drop ahead,
/// next turn 525 units to the right` for a turn 49 degrees to the right,
/// turned a quarter turn and walked off the deck's side; on the fork's
/// way over the same deck it read `next turn 780 units to the right`, no
/// drop said, and did the same). Otherwise the side words are
/// [`cue_side`]'s.
pub const DROP_BEAR_WITHIN: f64 = 60.0;

/// [`with_edges`] with the turn at `to` from `feet` facing `heading`: when
/// the edges say a drop or the words' quarter turn falls
/// ([`Edges::quarter`]), a turn within [`DROP_BEAR_WITHIN`] degrees of the
/// facing (and past [`CUE_STRAIGHT`]) that the line names `to the left`
/// or `to the right` is named `ahead, bear left` (`right`) instead.
pub fn with_edges_at(
    line: &str,
    e: Edges,
    feet: [f64; 3],
    heading: Option<f64>,
    to: [f64; 3],
) -> String {
    let drop = e.ahead || e.left || e.right || e.past || e.quarter;
    let rel = heading.and_then(|h| {
        let (dx, dy) = (to[0] - feet[0], to[1] - feet[1]);
        (dx.hypot(dy) >= 1.0)
            .then(|| ((dy.atan2(dx).to_degrees() - h + 180.0).rem_euclid(360.0)) - 180.0)
    });
    let line = match (drop, rel, line.find("next turn ")) {
        (true, Some(r), Some(i)) if r.abs() > CUE_STRAIGHT && r.abs() <= DROP_BEAR_WITHIN => {
            let (from, into) = if r > 0.0 {
                (" units to the left", " units ahead, bear left")
            } else {
                (" units to the right", " units ahead, bear right")
            };
            match line[i..].find(" units ") {
                Some(u) if line[i + u..].starts_with(from) => {
                    let at = i + u;
                    format!("{}{into}{}", &line[..at], &line[at + from.len()..])
                }
                _ => line.to_string(),
            }
        }
        _ => line.to_string(),
    };
    let (line, e) = literal_words(&line, e, rel);
    with_edges(&line, e)
}

/// `play_drop_literal_walk_v1` ([`Literal`]): when the walk of the side
/// words the line says for its next turn (`ahead, bear left` or `to the
/// left`) falls and the other side words' walk does not, the other words
/// (a turn said `to the ...` only from [`LITERAL_SIDE_FROM`] degrees off
/// the facing, `ahead, bear ...` only up to [`LITERAL_BEAR_UPTO`]); else,
/// when it falls only past the turn's distance, `drop past it`. For the
/// way's end, `drop past it` when its walk falls only past its distance.
fn literal_words(line: &str, mut e: Edges, rel: Option<f64>) -> (String, Edges) {
    if e.literal == Literal::default() {
        return (line.to_string(), e);
    }
    if !line.contains("next turn ") {
        if e.literal.end == LiteralFall::Past {
            e.past = true;
        }
        return (line.to_string(), e);
    }
    let (Some(r), Some(i)) = (rel, line.find("next turn ")) else {
        return (line.to_string(), e);
    };
    let lr = if r > 0.0 { "left" } else { "right" };
    let bear = format!(" units ahead, bear {lr}");
    let side = format!(" units to the {lr}");
    let Some(u) = line[i..].find(" units ") else {
        return (line.to_string(), e);
    };
    let at = i + u;
    let (said, mine, other, other_ok) = if line[at..].starts_with(&bear) {
        (
            &bear,
            e.literal.bear,
            e.literal.side,
            r.abs() >= LITERAL_SIDE_FROM,
        )
    } else if line[at..].starts_with(&side) {
        (
            &side,
            e.literal.side,
            e.literal.bear,
            r.abs() <= LITERAL_BEAR_UPTO,
        )
    } else {
        return (line.to_string(), e);
    };
    if mine == LiteralFall::Stays {
        return (line.to_string(), e);
    }
    if other == LiteralFall::Stays && other_ok {
        let into = if said == &bear { &side } else { &bear };
        let out = format!("{}{into}{}", &line[..at], &line[at + said.len()..]);
        return (out, e);
    }
    if mine == LiteralFall::Past {
        e.past = true;
    }
    (line.to_string(), e)
}

/// The side words of an aimed point's line ([`cue_side`]), the longest
/// first.
const END_SIDES: [&str; 7] = [
    "ahead, bear left",
    "ahead, bear right",
    "to the left",
    "to the right",
    "behind you",
    "ahead",
    "here",
];

/// The objective aid's line with its drop words ([`Edges`]): `drop
/// ahead, ` after the distance when the facing falls, and after the next
/// turn's side `, drop on the left` (`on the right`, `on both sides`) and
/// `, drop past it`. A line with no `next turn` is as it was.
pub fn with_edges(line: &str, e: Edges) -> String {
    let Some(i) = line.find("next turn ") else {
        // The way's end (`play_drop_literal_walk_v1`, [`Literal::end`]):
        // `N units <side>, drop past it`.
        if e.past && e.literal.end == LiteralFall::Past {
            let at = line.find(" - ").map_or(0, |k| k + " - ".len());
            if let Some(u) = line[at..].find(" units ") {
                let from = at + u + " units ".len();
                if let Some(w) = END_SIDES.iter().find(|w| line[from..].starts_with(*w)) {
                    let mut out = line.to_string();
                    out.insert_str(from + w.len(), ", drop past it");
                    return out;
                }
            }
        }
        return line.to_string();
    };
    let mut out = line.to_string();
    // After the side words of the turn.
    let side_end = line[i..].find(" units ").and_then(|u| {
        let at = i + u + " units ".len();
        [
            "ahead, bear left",
            "ahead, bear right",
            "to the left",
            "to the right",
            "behind you",
            "ahead",
            "here",
        ]
        .iter()
        .find(|w| line[at..].starts_with(*w))
        .map(|w| at + w.len())
    });
    if let Some(end) = side_end {
        let mut tail = String::new();
        match (e.left, e.right) {
            (true, true) => tail.push_str(", drop on both sides"),
            (true, false) => tail.push_str(", drop on the left"),
            (false, true) => tail.push_str(", drop on the right"),
            _ => {}
        }
        if e.past {
            tail.push_str(", drop past it");
        }
        out.insert_str(end, &tail);
    }
    if e.ahead {
        // Said first, after the distance (`objective: N units - `).
        let at = line.find(" - ").map_or(i, |k| k + " - ".len());
        out.insert_str(at, "drop ahead, ");
    }
    out
}

/// The held cue with the way to go round what holds the walker (the
/// window's `hud::blocked_with_way`, kept here since the forty-eighth
/// round so that `route_walk`'s person reads the same words): when the
/// objective aid has a way (`aim`, its line), the held cue is followed by
/// the way round the walker's own collision test found (`round`: `on the
/// left`, `back off 60 units, then on the right`, `way out: sharp left`)
/// and ONE piece of the way's words after it ([`first_piece`]; viewer
/// policy since the forty-eighth round: the 46th F read `... back off 130
/// units, then on the right, then turn back, next turn 530 units...` cut
/// at the window's edge); the rest of the way's words return when the
/// block clears. Without a way round, the way's piece as `go round: ...`;
/// without a line, or with one that names no way, the cue alone.
pub fn blocked_with_way(cue: String, aim: Option<&str>, round: Option<&str>) -> String {
    if !cue.starts_with("blocked") {
        return cue;
    }
    let what = aim.filter(|a| a.contains("(way ")).map(|aim| {
        let what = match aim.split_once(" - ") {
            Some((_, rest)) => rest,
            None => aim.strip_prefix("objective: ").unwrap_or(aim),
        };
        first_piece(what.split(" (way ").next().unwrap_or(what))
    });
    match (round, what) {
        // A block met again (since the fifty-second round,
        // [`BlockedAgain`]): the new way asked from the feet, or none.
        (Some(r), _) if r.starts_with(NO_WAY) => r.to_string(),
        (Some(r), _) if r.starts_with(NEW_WAY) => format!("{cue} - {r}"),
        // An open gate the way does not go through (since the fifty-sixth
        // round, `play_door_gap_open_leaf_v1`): its gap's side, then the
        // way's piece.
        (Some(r), w) if r.ends_with(crate::walker::GAP_NOT_THROUGH) => match w {
            Some(w) => format!("{cue} - {r}: {w}"),
            None => format!("{cue} - {r}"),
        },
        // A shut gate the way goes through (since the fifty-eighth round,
        // `play_door_shut_open_said_v1`): to open it, nothing after.
        (Some(r), _) if r.starts_with(crate::walker::GATE_OPEN) => format!("{cue} - {r}"),
        (Some(r), w) => {
            let first = if r.starts_with("on the") {
                format!("go round {r}")
            } else {
                r.to_string()
            };
            // The way's own words for a hold the walker is at say the
            // same thing again: the walker's alone.
            match w.filter(|w| !w.starts_with("held ")) {
                Some(w) => format!("{cue} - {first}, then {w}"),
                None => format!("{cue} - {first}"),
            }
        }
        (None, Some(w)) => format!("{cue} - go round: {w}"),
        (None, None) => cue,
    }
}

/// How near (units on the ground) and how soon (seconds) after another a
/// hold counts as the same block met again ([`BlockedAgain`]; a viewer's
/// policy since the fifty-second round: the 50th L read five `blocked`
/// lines in two minutes at one fence, each with a way round that did not
/// get the person past it).
pub const BLOCKED_AGAIN_NEAR: f64 = 300.0;
pub const BLOCKED_AGAIN_SECONDS: f64 = 60.0;

/// The words that lead the way asked again after a block met again
/// ([`blocked_again_words`]).
pub const NEW_WAY: &str = "new way: ";
/// The words when no way passes from the feet ([`no_way_words`]).
pub const NO_WAY: &str = "no way from here";

/// The holds the walker met, for a block met again (a viewer's policy
/// since the fifty-second round): from the second hold within
/// [`BLOCKED_AGAIN_NEAR`] and [`BLOCKED_AGAIN_SECONDS`] of an earlier one,
/// the window asks for a new way from the feet with the held place
/// refused and says it ([`blocked_again_words`]), or says there is none
/// ([`no_way_words`]). A hold counts once it has lasted as long as the
/// held cue waits (`held_seconds`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BlockedAgain {
    /// Each hold counted: where it began, its second.
    holds: Vec<([f64; 3], f64)>,
    /// The hold met again whose new way is asked or said: where it began,
    /// its second, and where the way shown before it was asked from.
    pub again: Option<([f64; 3], f64, [f64; 3])>,
}

impl BlockedAgain {
    /// The walker's hold now (`held`: its second and where it began), seen
    /// at `now`; `Some(place)` once for a hold that is the second within
    /// [`BLOCKED_AGAIN_NEAR`] and [`BLOCKED_AGAIN_SECONDS`] of one counted
    /// before. `asked_from`: where the way shown was asked from (the way
    /// back said when no new way passes).
    pub fn met(
        &mut self,
        held: Option<(f64, [f64; 3])>,
        now: f64,
        held_seconds: f64,
        asked_from: Option<[f64; 3]>,
    ) -> Option<[f64; 3]> {
        let ground = |a: [f64; 3], b: [f64; 3]| (a[0] - b[0]).hypot(a[1] - b[1]);
        self.holds
            .retain(|(_, t)| now - *t <= BLOCKED_AGAIN_SECONDS && now >= *t);
        let (since, at) = held.filter(|(since, _)| now - since >= held_seconds)?;
        if self.holds.iter().any(|(_, t)| *t == since) {
            return None;
        }
        let again = self
            .holds
            .iter()
            .any(|(p, _)| ground(*p, at) <= BLOCKED_AGAIN_NEAR);
        self.holds.push((at, since));
        if !again {
            return None;
        }
        self.again = Some((at, since, asked_from.unwrap_or(at)));
        Some(at)
    }

    /// Forgets the hold met again once the walker is BLOCKED_AGAIN_NEAR
    /// from it or BLOCKED_AGAIN_SECONDS after it.
    pub fn forget(&mut self, feet: [f64; 3], now: f64) {
        let ground = |a: [f64; 3], b: [f64; 3]| (a[0] - b[0]).hypot(a[1] - b[1]);
        if self.again.is_some_and(|(at, t, _)| {
            ground(at, feet) > BLOCKED_AGAIN_NEAR || now - t > BLOCKED_AGAIN_SECONDS
        }) {
            self.again = None;
        }
    }
}

/// The way round said for a block met again ([`BlockedAgain`]): with a
/// new way from the feet the check passes (`line`, the objective aid's
/// words of it) `new way: ` and its first instruction ([`first_piece`]);
/// with none, [`no_way_words`] back to where the way shown before was
/// asked from (`back`, units on the ground).
pub fn blocked_again_words(line: Option<&str>, back: f64) -> String {
    let what = line.filter(|a| a.contains("(way ")).map(|aim| {
        let what = match aim.split_once(" - ") {
            Some((_, rest)) => rest,
            None => aim.strip_prefix("objective: ").unwrap_or(aim),
        };
        first_piece(what.split(" (way ").next().unwrap_or(what))
    });
    match what {
        Some(w) if !w.starts_with("held ") => format!("{NEW_WAY}{w}"),
        _ => no_way_words(back),
    }
}

/// `no way from here - go back N units`: N at least [`BLOCKED_AGAIN_NEAR`]
/// (past it a hold is a block of its own, and the window's way is asked
/// again from there; the 50th L's way shown had been asked a few steps
/// back, and `go back 60 units` led the headless sloppy person into the
/// same hold).
pub fn no_way_words(back: f64) -> String {
    format!(
        "{NO_WAY} - go back {:.0} units",
        back.max(BLOCKED_AGAIN_NEAR)
    )
}

/// The first instruction of the objective aid's words (after the
/// distance, without the brackets): the facing words (`face about, then`,
/// `drop ahead, `, `turn back, `) left out, cut at its first `, then `,
/// with the drop and line-up words after its side left out: `next turn 530
/// units behind you`, `cross the water 300 units ahead, bear left`, `held
/// 35 units to the right, back off 200 units` (since the forty-eighth
/// round).
pub fn first_piece(words: &str) -> String {
    let mut w = after_way_changed(words.trim());
    for lead in ["face about, then ", "drop ahead, ", "turn back, "] {
        if let Some(x) = w.strip_prefix(lead) {
            w = x;
        }
    }
    let head = w.split(", then ").next().unwrap_or(w);
    let mut out = head.to_string();
    for tail in [", drop on ", ", drop past it", ", line up "] {
        if let Some(i) = out.find(tail) {
            out.truncate(i);
        }
    }
    out
}

/// Shorter forms of a status line, longest first, for a window too narrow
/// to show it whole (viewer policy since the forty-eighth round): the
/// line; without what the way's brackets say after its length (`, checked
/// 6256 units ahead`); without the brackets; without the turn after the
/// next one (`, then sharp right`); without the drop words; a held cue's
/// line ([`blocked_with_way`]) at last without the way's piece after the
/// way round.
pub fn shorter(line: &str) -> Vec<String> {
    let mut v = vec![line.to_string()];
    let mut cur = line.to_string();
    // The brackets' check.
    if let Some(i) = cur.rfind(" (way ") {
        if let Some(c) = cur[i..].find(", ") {
            let mut x = cur[..i + c].to_string();
            x.push(')');
            cur = x;
            v.push(cur.clone());
        }
    }
    // The brackets.
    if let Some(i) = cur.rfind(" (way ") {
        cur.truncate(i);
        v.push(cur.clone());
    }
    // The turn after the next one: the last `, then ` after `next turn`.
    if let Some(n) = cur.find("next turn ") {
        if let Some(j) = cur[n..].find(", then ") {
            cur.truncate(n + j);
            v.push(cur.clone());
        }
    }
    for tail in [
        ", drop past it",
        ", drop on both sides",
        ", drop on the left",
        ", drop on the right",
    ] {
        if let Some(i) = cur.find(tail) {
            cur.replace_range(i..i + tail.len(), "");
        }
    }
    if v.last() != Some(&cur) {
        v.push(cur.clone());
    }
    // A held cue's line: at last the way round alone (the piece after it
    // returns when the block clears).
    if cur.starts_with("blocked") {
        if let Some(i) = cur.rfind(", then ") {
            if !cur[i + ", then ".len()..].starts_with("on the") {
                cur.truncate(i);
                v.push(cur);
            }
        }
    }
    v
}

/// The later start's opening said as a facing instruction (viewer policy
/// since the forty-eighth round: the fork's later start opened with `turn
/// back, next turn 1016 units behind you` in 10 of 10 sloppy walks, and the
/// view is not turned): from the hand-over until the facing has turned
/// [`OPENING_TURNED`] degrees from its first or the feet moved
/// [`OPENING_MOVED`] units, a way whose next turn lies behind is said as
/// `face about, then next turn N units ahead` (the side said from the
/// facing turned about), not as a return.
#[derive(Debug, Clone, Default)]
pub struct Opening {
    start: Option<([f64; 3], Option<f64>)>,
    done: bool,
}
pub const OPENING_TURNED: f64 = 120.0;
pub const OPENING_MOVED: f64 = 96.0;

impl Opening {
    /// Whether the opening still stands with the feet and facing now (the
    /// first call is the hand-over's).
    pub fn stands(&mut self, feet: [f64; 3], heading: Option<f64>) -> bool {
        if self.done {
            return false;
        }
        let (f0, h0) = *self.start.get_or_insert((feet, heading));
        let turned = match (h0, heading) {
            (Some(a), Some(b)) => {
                ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs() > OPENING_TURNED
            }
            _ => false,
        };
        if turned || (f0[0] - feet[0]).hypot(f0[1] - feet[1]) > OPENING_MOVED {
            self.done = true;
        }
        !self.done
    }
}

/// [`route_line_door`] at the opening ([`Opening`]): where its next turn
/// lies behind the facing (`turn back`), the words from the facing turned
/// about, after `face about, then `; else the line as it is. `drops(facing,
/// turn, last)` gives the drop words ([`with_edges`]) about a turn from a
/// facing; where the straight walk to the next turn falls ([`Edges::on`])
/// the line names the way's next corner as it is, with its own drop words.
#[allow(clippy::too_many_arguments)]
pub fn route_line_opening(
    feet: [f64; 3],
    heading: Option<f64>,
    aim: &crate::objective::Aim,
    way: Option<&Result<crate::route::Way, String>>,
    check: Option<&crate::walker::WayCheck>,
    door: bool,
    opening: bool,
    mut drops: impl FnMut(Option<f64>, [f64; 3], bool) -> Option<Edges>,
) -> String {
    let points = match way {
        Some(Ok(w)) => Some(&w.points[..]),
        _ => None,
    };
    let turn = |raw: bool| points.and_then(|p| pick_turn(p, feet, raw));
    let line = route_line_door(feet, heading, aim, way, check, door);
    let about = heading.map(|h| (h + 180.0).rem_euclid(360.0));
    if opening && line.contains("turn back, next turn ") {
        let l = route_line_door(feet, about, aim, way, check, door);
        if l.contains("next turn ") && !l.contains("turn back, ") {
            let l = match turn(false).and_then(|t| drops(about, t.at, t.last).map(|e| (e, t.at))) {
                Some((e, at)) => with_edges_at(&l, e, feet, about, at),
                None => l,
            };
            let at = l.find(" - ").map_or(0, |k| k + " - ".len());
            let mut out = l;
            out.insert_str(at, "face about, then ");
            return out;
        }
    }
    let Some(t) = turn(false) else {
        return line;
    };
    match drops(heading, t.at, t.last) {
        Some(e) if e.on => match turn(true).filter(|r| r.at != t.at) {
            Some(r) => {
                let l = route_line_door_pick(feet, heading, aim, way, check, door, true);
                match drops(heading, r.at, r.last) {
                    Some(e) => with_edges_at(&l, e, feet, heading, r.at),
                    None => l,
                }
            }
            None => with_edges_at(&line, e, feet, heading, t.at),
        },
        Some(e) => with_edges_at(&line, e, feet, heading, t.at),
        None => line,
    }
}

#[cfg(test)]
mod tests {

    /// The shut-gate check's crossing (round 61): a walk at a slant that
    /// crosses a gate's line between its ends and ends beside a post, past
    /// the gap's end along the line, crosses inside the gap; a walk round
    /// the post's end does not; one that never crosses gives none.
    #[test]
    fn a_slanted_walk_through_a_gap_crosses_between_its_ends() {
        let (a, b) = ([-60.0, 0.0, 0.0], [60.0, 0.0, 0.0]);
        // From y = +20 (side +1) at a slant of 45 degrees, 160 units.
        let slant: Vec<[f64; 3]> = (0..=16)
            .map(|i| {
                let d = 10.0 * f64::from(i);
                [10.0 + d * 0.707, 20.0 - d * 0.707, 0.0]
            })
            .collect();
        let end = slant[slant.len() - 1];
        // The end lies past the gap's end along the line (x > 60).
        assert!(end[0] > 60.0 && end[1] < -18.0, "{end:?}");
        let c = gap_crossing(&slant, a, b, 1.0).expect("crosses");
        assert!((c - 30.0).abs() < 1.0, "{c}");
        // Round the post: crosses at x = 90.
        let round = [[90.0, 30.0, 0.0], [90.0, -30.0, 0.0]];
        assert!(gap_crossing(&round, a, b, 1.0).is_some_and(|c| c > 60.0));
        // Along the line, never across.
        let along = [[-50.0, 10.0, 0.0], [50.0, 10.0, 0.0]];
        assert_eq!(gap_crossing(&along, a, b, 1.0), None);
    }
    use super::*;

    /// The 54th G (since the fifty-seventh round): a hold let go before a
    /// slice asked the way round is answered while its cue lingers, from
    /// the hold (not from the walker standing free), and not once the cue
    /// is gone, nor for a hold shorter than the cue's half second.
    #[test]
    fn a_hold_let_go_whose_cue_lingers_is_the_one_answered() {
        use crate::walker::Held;
        let h = Held {
            since: 10.0,
            at: [0.0; 3],
            top: None,
            edge: false,
            toward: Some([1.0, 0.0]),
            source: Some(7),
        };
        let r = (0.5, 8.0, 60.0);
        let ans = |held, last, feet, now| answered_hold(held, last, feet, now, r.0, r.1, r.2);
        assert_eq!(ans(Some(h), None, [0.0; 3], 10.6), Some(h));
        let last = Some((h, 10.7, [0.0; 3]));
        assert_eq!(ans(None, last, [5.0, 0.0, 0.0], 10.8), Some(h));
        assert_eq!(ans(None, last, [5.0, 0.0, 0.0], 18.8), None);
        assert_eq!(ans(None, last, [70.0, 0.0, 0.0], 10.8), None);
        assert_eq!(ans(None, Some((h, 10.4, [0.0; 3])), [0.0; 3], 10.8), None);
        // The probe is asked with that hold.
        let mut state = GoRoundState::default();
        let mut asked = None;
        let go = go_round_answered(
            &mut state,
            None,
            last,
            [0.0; 3],
            Some(0.0),
            10.8,
            r,
            |hold, _, _, _, _| {
                asked = hold;
                Some(crate::walker::GoRound {
                    back: 0.0,
                    left: Some(false),
                    turn: 0.0,
                    aside: 70.0,
                    not_through: true,
                    gate: None,
                })
            },
        );
        assert_eq!(asked, Some(h));
        assert_eq!(
            go.as_deref(),
            Some("the gate's gap is 70 units on the right, but the way does not go through this gate")
        );
    }

    /// `play_hold_answered_before_cue_v1` (since the sixtieth round): a
    /// hold whose last slice standing saw it 0.48 s old (the cue comes up
    /// at half a second on the window's clock) and whose key is let go
    /// before the next slice. With the cue's half second the slice does
    /// not answer it and the window keeps no last hold, so nothing answers
    /// it while its cue lingers; one slice earlier it is answered at that
    /// slice, and the side said.
    #[test]
    fn a_hold_let_go_between_slices_is_answered_a_slice_early() {
        use crate::walker::Held;
        let h = Held {
            since: 20.0,
            at: [0.0; 3],
            top: None,
            edge: false,
            toward: Some([1.0, 0.0]),
            source: Some(9),
        };
        let probe = |_: Option<Held>, _: [f64; 3], _: [f64; 2], _: Option<bool>, _: bool| {
            Some(crate::walker::GoRound {
                back: 0.0,
                left: Some(true),
                turn: 0.0,
                aside: 0.0,
                not_through: false,
                gate: None,
            })
        };
        let answer = |early: bool| {
            let at = answer_held_seconds(HELD_CUE_SECONDS, 0.25, early);
            let reach = (at, 8.0, 60.0);
            let mut state = GoRoundState::default();
            // The slice at 0.48 s, the hold standing.
            let first = go_round_answered(
                &mut state,
                Some(h),
                None,
                [0.0; 3],
                Some(0.0),
                20.48,
                reach,
                probe,
            );
            // The window keeps a last hold only once it stood `at`.
            let last = (0.48 >= at).then_some((h, 20.48, [0.0; 3]));
            // The next slice: let go, the cue lingering.
            let next = go_round_answered(
                &mut state,
                None,
                last,
                [0.0; 3],
                Some(0.0),
                20.73,
                reach,
                probe,
            );
            (first, next)
        };
        assert_eq!(answer(false), (None, None));
        assert_eq!(
            answer(true),
            (
                Some("on the left".to_string()),
                Some("on the left".to_string())
            )
        );
        assert_eq!(answer_held_seconds(0.5, 0.25, true), 0.25);
        assert_eq!(answer_held_seconds(0.5, 0.75, true), 0.0);
        assert_eq!(answer_held_seconds(0.5, 0.25, false), 0.5);
    }

    /// An open gate's gap said after the person turned more than
    /// [`GO_ROUND_FACING`] keeps its words, the side said from the new
    /// facing (since the fifty-seventh round; before, `on the left`).
    /// A slide along a gate's leaf (the 55th G's blue gate, free end and
    /// shut): the walker's own hold begins again every few ticks while the
    /// slide's hold, half a second keyed, is what the window's cue says;
    /// at a slice the hold standing is a quarter second old. The way round
    /// answers the last hold the cue said, not the young one (none would
    /// be answered).
    #[test]
    fn a_young_hold_gives_way_to_the_slide_s_hold_the_cue_says() {
        let feet = [0.0, 0.0, 0.0];
        let hold = |since: f64| crate::walker::Held {
            since,
            at: feet,
            top: None,
            edge: false,
            toward: Some([1.0, 0.0]),
            source: Some(7),
        };
        let reach = (0.5, 8.0, 60.0);
        let young = hold(2648.5);
        let slid = (hold(2648.1), 2648.68, feet);
        let got = answered_hold(
            Some(young),
            Some(slid),
            feet,
            2648.8,
            reach.0,
            reach.1,
            reach.2,
        );
        assert_eq!(got.map(|h| h.since), Some(2648.1));
        // The way round is asked for it.
        let mut state = GoRoundState::default();
        let mut asked = None;
        let words = go_round_answered(
            &mut state,
            Some(young),
            Some(slid),
            feet,
            Some(0.0),
            2648.8,
            reach,
            |h, _, _, _, _| {
                asked = h.map(|h| h.since);
                Some(crate::walker::GoRound {
                    back: 0.0,
                    left: Some(true),
                    turn: 0.0,
                    aside: 0.0,
                    not_through: false,
                    gate: None,
                })
            },
        );
        assert_eq!(
            (asked, words.as_deref()),
            (Some(2648.1), Some("on the left"))
        );
        // A hold half a second old stands for itself; no last one: the
        // young hold, not answered yet.
        let old = hold(2648.2);
        assert_eq!(
            answered_hold(
                Some(old),
                Some(slid),
                feet,
                2648.8,
                reach.0,
                reach.1,
                reach.2
            )
            .map(|h| h.since),
            Some(2648.2)
        );
        assert_eq!(
            answered_hold(Some(young), None, feet, 2648.8, reach.0, reach.1, reach.2)
                .map(|h| h.since),
            Some(2648.5)
        );
    }

    #[test]
    fn a_gap_kept_keeps_its_words_when_the_person_turns() {
        let k = GoRoundKept {
            feet: [0.0; 3],
            since: 1.0,
            side: Some([0.0, -1.0]),
            go: crate::walker::GoRound {
                back: 0.0,
                left: Some(false),
                turn: 0.0,
                aside: 70.0,
                not_through: false,
                gate: None,
            },
            forward: [1.0, 0.0],
        };
        assert_eq!(
            kept_words(&k, Some(0.0)),
            "step 70 units aside on the right, through the gate"
        );
        assert_eq!(
            kept_words(&k, Some(180.0)),
            "step 70 units aside on the left, through the gate"
        );
        assert_eq!(
            kept_words(&k, Some(-60.0)),
            "step 70 units aside on the right, through the gate"
        );
    }

    /// The 50th L read five `blocked` lines in two minutes at one fence:
    /// from the second hold within 300 units and 60 s the line gives a new
    /// way from the feet, or says there is none and how far back to go
    /// (since the fifty-second round).
    #[test]
    fn a_block_met_again_gives_a_new_way_or_says_there_is_none() {
        let mut b = BlockedAgain::default();
        let from = Some([-400.0, 0.0, 0.0]);
        // Not counted before the held cue's half second.
        assert_eq!(b.met(Some((10.0, [0.0; 3])), 10.2, 0.5, from), None);
        assert_eq!(b.met(Some((10.0, [0.0; 3])), 10.6, 0.5, from), None);
        assert_eq!(b.met(Some((10.0, [0.0; 3])), 12.0, 0.5, from), None);
        // Another hold far off: not the same block.
        assert_eq!(
            b.met(Some((20.0, [900.0, 0.0, 0.0])), 21.0, 0.5, from),
            None
        );
        // A second hold within 300 units and 60 s: met again, once.
        let at = [120.0, 40.0, 0.0];
        assert_eq!(b.met(Some((40.0, at)), 41.0, 0.5, from), Some(at));
        assert_eq!(b.met(Some((40.0, at)), 42.0, 0.5, from), None);
        assert_eq!(b.again, Some((at, 40.0, [-400.0, 0.0, 0.0])));
        // More than 60 s after the holds before it: a first hold again.
        let mut c = BlockedAgain::default();
        assert_eq!(c.met(Some((0.0, [0.0; 3])), 1.0, 0.5, None), None);
        assert_eq!(c.met(Some((70.0, [10.0, 0.0, 0.0])), 71.0, 0.5, None), None);
        // Forgotten once the walker is past 300 units or 60 s.
        b.forget([100.0, 0.0, 0.0], 50.0);
        assert!(b.again.is_some());
        b.forget([500.0, 0.0, 0.0], 50.0);
        assert!(b.again.is_none());
        // The words: the new way's first instruction, or none.
        let line = "objective: 900 units - next turn 515 units to the right, then sharp left (way 1200, checked)";
        let go = blocked_again_words(Some(line), 520.0);
        assert_eq!(go, "new way: next turn 515 units to the right");
        assert_eq!(
            blocked_with_way(
                "blocked - ahead (a fixed piece)".into(),
                Some(line),
                Some(&go)
            ),
            "blocked - ahead (a fixed piece) - new way: next turn 515 units to the right"
        );
        let held = "objective: 900 units - held 30 units ahead, back off 200 units (way 1200)";
        let none = blocked_again_words(Some(held), 520.0);
        assert_eq!(none, "no way from here - go back 520 units");
        assert_eq!(
            blocked_again_words(None, 12.0),
            "no way from here - go back 300 units"
        );
        assert_eq!(
            blocked_with_way("blocked - ahead".into(), Some(held), Some(&none)),
            "no way from here - go back 520 units"
        );
        // Read as a person reads them.
        let r =
            reading("blocked - ahead (a fixed piece) - new way: next turn 515 units to the right");
        assert_eq!((r.turn, r.walk, r.side), (-READ_SIDE, 515.0, Some(false)));
        let r = reading("no way from here - go back 520 units");
        assert_eq!((r.turn, r.walk, r.turn_back), (READ_BACK, 520.0, true));
    }

    /// Near a drop a turn 49 degrees to the right is said `ahead, bear
    /// right`, not `to the right` (since the fifty-third round: the sloppy
    /// person turned a quarter turn for it and walked off the large wooden
    /// deck's side); without drop words, or past 60 degrees, as before.
    #[test]
    fn near_a_drop_a_turn_under_sixty_degrees_is_said_bear() {
        let feet = [0.0, 0.0, 0.0];
        // Facing +Y (90 degrees); the turn 49 degrees to the right.
        let a = (90.0f64 - 49.0).to_radians();
        let to = [525.0 * a.cos(), 525.0 * a.sin(), 0.0];
        let side = cue_side(feet, Some(90.0), to);
        assert_eq!(side, "to the right");
        let line = format!("guide: 806 units - next turn 525 units {side} (way 806, checked)");
        let drop = Edges {
            ahead: true,
            ..Edges::default()
        };
        let said = with_edges_at(&line, drop, feet, Some(90.0), to);
        assert_eq!(
            said,
            "guide: 806 units - drop ahead, next turn 525 units ahead, bear right (way 806, checked)"
        );
        let r = reading(&said);
        assert_eq!(r.turn, -READ_BEAR);
        // No drop: the side words stay.
        assert_eq!(
            with_edges_at(&line, Edges::default(), feet, Some(90.0), to),
            line
        );
        // Past 60 degrees: the side words stay, with the drop words.
        let b = (90.0f64 - 70.0).to_radians();
        let far = [525.0 * b.cos(), 525.0 * b.sin(), 0.0];
        assert_eq!(
            with_edges_at(&line, drop, feet, Some(90.0), far),
            "guide: 806 units - drop ahead, next turn 525 units to the right (way 806, checked)"
        );
        // No drop words, but the quarter turn the words say falls.
        let quarter = Edges {
            quarter: true,
            ..Edges::default()
        };
        assert_eq!(
            with_edges_at(&line, quarter, feet, Some(90.0), to),
            "guide: 806 units - next turn 525 units ahead, bear right (way 806, checked)"
        );
        // Read from the falls: a quarter turn right of the facing (0
        // degrees) falls, the turn's own bearing (41) does not.
        let falls = |_: [f64; 3], h: f64, _: f64| h.rem_euclid(360.0) < 10.0;
        let e = edges(feet, Some(90.0), to, false, falls);
        assert!(e.quarter && !e.left && !e.right && !e.ahead, "{e:?}");
        let e = edges(
            feet,
            Some(90.0),
            to,
            false,
            |_: [f64; 3], _: f64, _: f64| false,
        );
        assert!(!e.quarter);
        // To the left, with a drop on its left.
        let c = (90.0f64 + 50.0).to_radians();
        let left = [300.0 * c.cos(), 300.0 * c.sin(), 0.0];
        let l =
            "objective: 900 units - next turn 300 units to the left, then turn right (way 1200)";
        let e = Edges {
            left: true,
            ..Edges::default()
        };
        assert_eq!(
            with_edges_at(l, e, feet, Some(90.0), left),
            "objective: 900 units - next turn 300 units ahead, bear left, drop on the left, then turn right (way 1200)"
        );
    }

    /// A gate's words as a person keys them (`play_door_gap_keyed_v1`):
    /// `turn sharp` a quarter turn, `bear` 40 degrees, each walk held for
    /// its units, `through the gate` held for [`KEYED_THROUGH`] units; the
    /// gap the way does not go through, its side and units only.
    #[test]
    fn a_gate_s_words_as_a_person_keys_them() {
        use GateKey::*;
        let line = "blocked - ahead (a door) - the gap: turn sharp right, walk 70 units, then bear left through the gate, then next turn 742 units to the right";
        assert_eq!(
            gate_keys(line),
            Some((vec![Turn(-90.0), Walk(70.0), Turn(40.0), Through], true))
        );
        assert_eq!(
            gate_keys("the gap: back off 60 units, turn left, walk 140 units, then turn right, walk 30 units, then on through the gate"),
            Some((
                vec![
                    Back(60.0),
                    Turn(90.0),
                    Walk(140.0),
                    Turn(-90.0),
                    Walk(30.0),
                    Turn(0.0),
                    Through
                ],
                true
            ))
        );
        // The way round (since the sixtieth round).
        assert_eq!(
            gate_keys("on the left"),
            Some((
                vec![Turn(90.0), Walk(200.0), Turn(-90.0), Walk(160.0)],
                false
            ))
        );
        assert_eq!(
            gate_keys("go round back off 60 units, then on the right"),
            Some((
                vec![
                    Back(60.0),
                    Turn(-90.0),
                    Walk(200.0),
                    Turn(90.0),
                    Walk(160.0)
                ],
                false
            ))
        );
        assert_eq!(round_keys("the gap: turn right through the gate"), None);
        assert_eq!(
            gate_keys("the gap: walk 40 units ahead, then turn back through the gate"),
            Some((vec![Turn(0.0), Walk(40.0), Turn(180.0), Through], true))
        );
        assert_eq!(
            gate_keys("the gate's gap is 80 units ahead, but the way does not go through this gate: next turn 738 units to the left"),
            Some((vec![Turn(0.0), Walk(80.0)], false))
        );
        assert_eq!(
            gate_keys("the gate's gap is 130 units on the left, but the way does not go through this gate"),
            Some((vec![Turn(90.0), Walk(130.0)], false))
        );
        assert_eq!(
            gate_keys("blocked - ahead (a door) - press E to open it"),
            None
        );
    }

    /// `play_drop_literal_walk_v1`: the drop words read from the walk the
    /// line's own side words say, as far as a person overshoots (the fork's
    /// sloppy seeds 5 and 10 off the large wooden deck's north edge).
    #[test]
    fn the_drop_words_read_the_walk_the_side_words_say() {
        let feet = [0.0; 3];
        // Facing +Y (90 degrees); a turn 48 degrees right, 160 units on:
        // said `to the right`.
        let a = (90.0f64 - 48.0).to_radians();
        let to = [160.0 * a.cos(), 160.0 * a.sin(), 0.0];
        let side = cue_side(feet, Some(90.0), to);
        let line = format!("objective: 900 units - next turn 160 units {side} (way 1200)");
        assert_eq!(side, "to the right");
        // A quarter turn right (0 degrees) falls past 200 units; nothing
        // else falls. The quarter look covers only the turn's 160 units.
        let quarter_past = |_: [f64; 3], h: f64, u: f64| h.rem_euclid(360.0) < 1.0 && u > 200.0;
        let off = edges(feet, Some(90.0), to, false, quarter_past);
        assert_eq!(off.literal, Literal::default());
        assert_eq!(with_edges_at(&line, off, feet, Some(90.0), to), line);
        let e = edges_with(feet, Some(90.0), to, false, true, quarter_past);
        assert_eq!(
            e.literal,
            Literal {
                bear: LiteralFall::Stays,
                side: LiteralFall::Past,
                end: LiteralFall::Stays,
            }
        );
        let said = with_edges_at(&line, e, feet, Some(90.0), to);
        assert_eq!(
            said,
            "objective: 900 units - next turn 160 units ahead, bear right (way 1200)"
        );
        assert_eq!(reading(&said).turn, -READ_BEAR);
        // The bear's walk (60 degrees) falls past it too: the side words
        // stay, with `drop past it`, which the person reads.
        let both_past = |_: [f64; 3], h: f64, u: f64| {
            let h = h.rem_euclid(360.0);
            (h < 1.0 || (59.0..61.0).contains(&h)) && u > 200.0
        };
        let e = edges_with(feet, Some(90.0), to, false, true, both_past);
        let said = with_edges_at(&line, e, feet, Some(90.0), to);
        assert_eq!(
            said,
            "objective: 900 units - next turn 160 units to the right, drop past it (way 1200)"
        );
        assert!(reading(&said).drops.past);
        // A turn 55 degrees left with the facing falling: said `ahead, bear
        // left` near a drop; the bear's walk (120 degrees) falls within the
        // turn's distance and a quarter turn's (180) does not: `to the left`.
        let b = (90.0f64 + 55.0).to_radians();
        let to = [212.0 * b.cos(), 212.0 * b.sin(), 0.0];
        let line = format!(
            "objective: 900 units - next turn 212 units {} (way 1200)",
            cue_side(feet, Some(90.0), to)
        );
        let bear_falls = |_: [f64; 3], h: f64, _: f64| {
            let h = h.rem_euclid(360.0);
            (119.0..121.0).contains(&h) || (89.0..91.0).contains(&h)
        };
        let off = edges(feet, Some(90.0), to, false, bear_falls);
        assert_eq!(
            with_edges_at(&line, off, feet, Some(90.0), to),
            "objective: 900 units - drop ahead, next turn 212 units ahead, bear left (way 1200)"
        );
        let e = edges_with(feet, Some(90.0), to, false, true, bear_falls);
        assert_eq!(e.literal.bear, LiteralFall::Within);
        assert_eq!(e.literal.side, LiteralFall::Stays);
        assert_eq!(
            with_edges_at(&line, e, feet, Some(90.0), to),
            "objective: 900 units - drop ahead, next turn 212 units to the left (way 1200)"
        );
        // The way's end behind the person: turned about, a walk past it
        // falls; `drop past it` after its side words, read by the person.
        let end = [0.0, -312.0, 0.0];
        let line = "guide: 312 units behind you (way 312, checked)";
        let back_past = |_: [f64; 3], h: f64, u: f64| {
            (269.0..271.0).contains(&h.rem_euclid(360.0)) && u > 400.0
        };
        let off = edges(feet, Some(90.0), end, true, back_past);
        assert_eq!(with_edges_at(line, off, feet, Some(90.0), end), line);
        let e = edges_with(feet, Some(90.0), end, true, true, back_past);
        assert_eq!(e.literal.end, LiteralFall::Past);
        let said = with_edges_at(line, e, feet, Some(90.0), end);
        assert_eq!(
            said,
            "guide: 312 units behind you, drop past it (way 312, checked)"
        );
        let r = reading(&said);
        assert!(r.drops.past);
        assert_eq!((r.turn, r.walk), (READ_BACK, 312.0));
    }

    #[test]
    fn a_literal_reading_of_the_lines_words() {
        let r = reading("objective: 3128 units - turn back, next turn 646 units behind you, then sharp right (way 4646, checked)");
        assert!(r.turn_back);
        assert_eq!((r.turn, r.walk, r.then), (READ_BACK, 646.0, -READ_SHARP));
        let r = reading("objective: 5353 units - next turn 256 units ahead, bear left (way 9331, checked 6332 units ahead)");
        assert_eq!((r.turn, r.walk, r.side), (READ_BEAR, 256.0, Some(true)));
        assert!(!r.turn_back);
        let r = reading("objective: 900 units - next turn 515 units to the right (way 1200)");
        assert_eq!((r.turn, r.walk, r.side), (-READ_SIDE, 515.0, Some(false)));
        // A back-off then a side: both (forty-ninth round).
        let r = reading("blocked - ahead - back off 190 units, then on the right, then next turn 384 units to the left");
        assert_eq!((r.back, r.aside), (190.0, Some(false)));
        let r =
            reading("blocked - ahead - back off 200 units, then next turn 475 units to the left");
        assert_eq!((r.back, r.aside), (200.0, None));
        let r = reading("blocked - at your right (a fixed piece) - go round on the left, then turn back, next turn 147 units behind you");
        assert_eq!((r.aside, r.walk, r.back), (Some(true), 0.0, 0.0));
        let r = reading("blocked - low obstacle ahead (a fixed piece) - back off 200 units");
        assert_eq!((r.back, r.aside), (200.0, None));
        let r = reading(
            "objective: 3729 units - held 209 units ahead, pass it on the right (way 4211)",
        );
        assert_eq!((r.walk, r.aside, r.turn), (209.0, Some(false), 0.0));
        let r = reading("objective: 300 units to the left (way 310)");
        assert_eq!((r.turn, r.walk), (READ_SIDE, 300.0));
        let r =
            reading("objective: 900 units - held 0 units ahead, way out: to the left (way 1000)");
        assert_eq!((r.turn, r.walk), (READ_SIDE, READ_OUT));
        let r = reading("blocked - ahead - go round: next turn 451 units ahead, bear right");
        assert_eq!((r.turn, r.walk), (-READ_BEAR, 451.0));
        assert_eq!(reading("objective: elsewhere"), Reading::default());
    }

    #[test]
    fn the_window_line_read_back_turns_a_person_toward_the_turn() {
        use crate::objective::Aim;
        let way = crate::route::Way {
            points: vec![[0.0, 0.0, 0.0], [-500.0, 0.0, 0.0], [-200.0, 800.0, 0.0]],
            length: 1300.0,
            cells: 0,
            meshes: 0,
            triangles: 0,
            expanded: 0,
            snapped: [0.0; 2],
            crossings: Vec::new(),
            narrows: Vec::new(),
            narrow_half: Vec::new(),
        };
        // Facing +X with the way's first corner behind: turned back.
        let line = route_line(
            [0.0; 3],
            Some(0.0),
            &Aim::Target([-200.0, 800.0, 0.0]),
            Some(&Ok(way)),
        );
        let r = reading(&line);
        assert!(r.turn_back, "{line}");
        assert_eq!(r.walk, 500.0, "{line}");
        assert_eq!(r.then, -READ_SHARP, "{line}");
    }

    #[test]
    fn the_line_says_which_way_a_turn_goes() {
        use crate::objective::Aim;
        let way = |points: Vec<[f64; 3]>| crate::route::Way {
            points,
            length: 0.0,
            cells: 0,
            meshes: 0,
            triangles: 0,
            expanded: 0,
            snapped: [0.0; 2],
            crossings: Vec::new(),
            narrows: Vec::new(),
            narrow_half: Vec::new(),
        };
        let end = [1000.0, 1000.0, 0.0];
        let w = way(vec![
            [0.0; 3],
            [1000.0, 0.0, 0.0],
            [1000.0, 300.0, 0.0],
            end,
        ]);
        // Walking +X toward a corner the way turns left at by 90 degrees.
        let line = route_line(
            [400.0, 0.0, 0.0],
            Some(0.0),
            &Aim::Target(end),
            Some(&Ok(w.clone())),
        );
        assert!(
            line.contains("next turn 600 units ahead, then turn left"),
            "{line}"
        );
        assert_eq!(reading(&line).then, READ_SIDE);
        // Walked 300 past it: the corner after it, not behind.
        let line = route_line(
            [1300.0, 0.0, 0.0],
            Some(0.0),
            &Aim::Target(end),
            Some(&Ok(w)),
        );
        assert!(!reading(&line).turn_back, "{line}");
    }

    #[test]
    fn a_narrow_stretch_of_the_way_is_said_before_the_turn() {
        use crate::objective::Aim;
        let to = [600.0, 1200.0, 0.0];
        let w = crate::route::Way {
            points: vec![[0.0; 3], [0.0, 1200.0, 0.0], to],
            length: 1800.0,
            cells: 0,
            meshes: 0,
            triangles: 0,
            expanded: 0,
            snapped: [0.0; 2],
            crossings: Vec::new(),
            narrows: vec![[[0.0, 400.0, 0.0], [0.0, 520.0, 0.0]]],
            narrow_half: Vec::new(),
        };
        let line = route_line([0.0; 3], Some(90.0), &Aim::Target(to), Some(&Ok(w.clone())));
        assert!(
            line.contains(" - narrow crossing 400 units ahead, then next turn 1200 units ahead"),
            "{line}"
        );
        let r = reading(&line);
        assert_eq!((r.walk, r.turn), (400.0, 0.0));
        // On it, then past it.
        let on = route_line(
            [0.0, 450.0, 0.0],
            Some(90.0),
            &Aim::Target(to),
            Some(&Ok(w.clone())),
        );
        assert!(
            on.contains(" - narrow crossing here, then next turn"),
            "{on}"
        );
        let past = route_line(
            [0.0, 600.0, 0.0],
            Some(90.0),
            &Aim::Target(to),
            Some(&Ok(w)),
        );
        assert!(!past.contains("narrow"), "{past}");
    }

    /// The sloppy person from the lift was held facing 315 degrees, the
    /// way round found `on the left` (toward 45); it then turned to 210 and
    /// read `go round on the left`, turned left into the wall and stood
    /// there. The kept move is said from the facing it is read with.
    #[test]
    fn a_kept_way_round_is_said_from_the_facing_it_is_read_with() {
        use crate::walker::GoRound;
        let f = |deg: f64| [deg.to_radians().cos(), deg.to_radians().sin()];
        let side = |go: GoRound, from: f64| {
            let fw = f(from);
            let s = match go.left {
                Some(true) => [-fw[1], fw[0]],
                Some(false) => [fw[1], -fw[0]],
                None => [-fw[0], -fw[1]],
            };
            GoRoundKept {
                feet: [0.0; 3],
                since: 0.0,
                side: Some(s),
                go,
                forward: fw,
            }
        };
        let left = GoRound {
            back: 0.0,
            left: Some(true),
            turn: 0.0,
            aside: 0.0,
            not_through: false,
            gate: None,
        };
        let k = side(left, 315.0);
        assert_eq!(kept_words(&k, Some(320.0)), "on the left");
        assert_eq!(kept_words(&k, Some(210.0)), "way out: turn back");
        assert!(!reading(&format!(
            "blocked - at your left - go round {}",
            kept_words(&k, Some(210.0))
        ))
        .aside
        .is_some());
        // Facing farther right: a sharp left; turned round: the other side.
        assert_eq!(kept_words(&k, Some(250.0)), "way out: sharp left");
        assert_eq!(kept_words(&k, Some(135.0)), "on the right");
        // A back-off read facing back the way it goes: still a back-off;
        // read sideways: the way out that way.
        let back = GoRound {
            back: 100.0,
            left: None,
            turn: 0.0,
            aside: 0.0,
            not_through: false,
            gate: None,
        };
        let k = side(back, 0.0);
        assert_eq!(kept_words(&k, Some(10.0)), "back off 100 units");
        assert_eq!(kept_words(&k, Some(90.0)), "way out: to the left");
        let r = reading("blocked - ahead - way out: ahead");
        assert_eq!((r.turn, r.walk), (0.0, READ_OUT));
    }

    /// The sloppy person from the lift backed off as said, walked the
    /// way's words into the same hold and was told to back off again for
    /// the rest of its walk: a hold met again near where a back-off was
    /// said, soon after, asks for no back-off.
    #[test]
    fn a_hold_met_again_after_a_back_off_asks_for_no_other() {
        use crate::walker::{GoRound, Held};
        let hold = |since: f64| Held {
            since,
            at: [0.0; 3],
            top: None,
            edge: false,
            toward: Some([1.0, 0.0]),
            source: None,
        };
        let asked = std::cell::RefCell::new(Vec::new());
        let probe = |_f: [f64; 3], _d: [f64; 2], _p: Option<bool>, no_back: bool| {
            asked.borrow_mut().push(no_back);
            Some(if no_back {
                GoRound {
                    back: 0.0,
                    left: None,
                    turn: 90.0,
                    aside: 0.0,
                    not_through: false,
                    gate: None,
                }
            } else {
                GoRound {
                    back: 120.0,
                    left: None,
                    turn: 0.0,
                    aside: 0.0,
                    not_through: false,
                    gate: None,
                }
            })
        };
        let mut state = GoRoundState::default();
        let w = go_round_kept(
            &mut state,
            Some(hold(1.0)),
            [0.0; 3],
            Some(0.0),
            1.6,
            0.5,
            probe,
        );
        assert_eq!(w.as_deref(), Some("back off 120 units"));
        // Backed off 120 (the words go), walked back into the same place.
        let w = go_round_kept(
            &mut state,
            None,
            [-120.0, 0.0, 0.0],
            Some(0.0),
            3.0,
            0.5,
            probe,
        );
        assert_eq!(w, None);
        let w = go_round_kept(
            &mut state,
            Some(hold(5.0)),
            [2.0, 0.0, 0.0],
            Some(0.0),
            5.6,
            0.5,
            probe,
        );
        assert_eq!(w.as_deref(), Some("way out: to the left"));
        assert_eq!(*asked.borrow(), vec![false, true]);
        // A back-off found, then the same hold slid 40 units on along the
        // wall: found again from there.
        let mut slid = GoRoundState::default();
        let _ = go_round_kept(
            &mut slid,
            Some(hold(100.0)),
            [0.0; 3],
            Some(0.0),
            100.6,
            0.5,
            probe,
        );
        let n = asked.borrow().len();
        let _ = go_round_kept(
            &mut slid,
            Some(hold(100.0)),
            [0.0, 40.0, 0.0],
            Some(0.0),
            101.6,
            0.5,
            probe,
        );
        assert_eq!(asked.borrow().len(), n + 1);
        // Not backed off yet: a back-off may be said again from there.
        assert_eq!(asked.borrow().last(), Some(&false));
        // The hold over, the cue lingering, the feet carried 30 units on
        // (not back): the back-off found again from there.
        let n = asked.borrow().len();
        let _ = go_round_kept(
            &mut slid,
            None,
            [30.0, 40.0, 0.0],
            Some(0.0),
            102.0,
            0.5,
            probe,
        );
        assert_eq!(asked.borrow().len(), n + 1);
        // Backing off as said: not asked again.
        let _ = go_round_kept(
            &mut slid,
            None,
            [0.0, 40.0, 0.0],
            Some(0.0),
            102.5,
            0.5,
            probe,
        );
        assert_eq!(asked.borrow().len(), n + 1);
        // Long after: a back-off may be said there again.
        let mut late = state.clone();
        late.kept = None;
        let _ = go_round_kept(
            &mut late,
            Some(hold(90.0)),
            [2.0, 0.0, 0.0],
            Some(0.0),
            90.6,
            0.5,
            probe,
        );
        assert_eq!(asked.borrow().last(), Some(&false));
    }

    /// A made-up way: from the origin a leg along +Y to a turn at
    /// `turn`, then a leg to the right with a narrow stretch `narrow`
    /// units past the turn, on to the goal.
    fn bent_way(turn: f64, narrow: f64) -> crate::route::Way {
        crate::route::Way {
            points: vec![[0.0; 3], [0.0, turn, 0.0], [2000.0, turn, 0.0]],
            length: turn + 2000.0,
            cells: 0,
            meshes: 0,
            triangles: 0,
            expanded: 0,
            snapped: [0.0; 2],
            crossings: Vec::new(),
            narrows: vec![[[narrow, turn, 0.0], [narrow + 120.0, turn, 0.0]]],
            narrow_half: vec![40.0],
        }
    }

    /// `play_narrow_after_turn_leg_v1`: the 54th G's footbridge 352 units
    /// past the next turn, the person walking straight on 146 units off the
    /// way: the line without the switch says how the way turns after the
    /// turn (the crossing, counted from the feet with their distance off
    /// the way added, lies past 600); with it, the crossing is said with
    /// the turn, counted from the turn, and the person reads it.
    #[test]
    fn a_narrow_crossing_on_the_leg_after_the_turn_is_said_with_it() {
        use crate::objective::Aim;
        let w = bent_way(400.0, 352.0);
        let to = [2000.0, 400.0, 0.0];
        let feet = [-146.0, 170.0, 0.0];
        let line = route_line(feet, Some(90.0), &Aim::Target(to), Some(&Ok(w.clone())));
        assert!(!line.contains("narrow crossing"), "{line}");
        let opts = crate::walker::Options {
            narrow_next_leg: true,
            ..crate::walker::Options::default()
        };
        let said = aid_words(line.clone(), &opts, feet, Some(90.0), Some(&w), None, 0.0);
        assert!(
            said.contains(", then narrow crossing 352 units on"),
            "{said}"
        );
        assert!(said.ends_with(")"), "{said}");
        assert_eq!(reading(&said).walk, reading(&line).walk);
        // How the way turns after it is kept (the sloppy person's reading
        // unchanged).
        assert_eq!(reading(&said).then, reading(&line).then);
        assert!(
            line.contains(", then turn right") && said.contains(", then turn right, then narrow"),
            "{line} / {said}"
        );
        // Farther than 600 past the turn: nothing more.
        let w = bent_way(400.0, 700.0);
        let line = route_line(feet, Some(90.0), &Aim::Target(to), Some(&Ok(w.clone())));
        assert_eq!(
            aid_words(line.clone(), &opts, feet, Some(90.0), Some(&w), None, 0.0),
            line
        );
    }

    /// `play_long_leg_bearing_v1`: the 55th F's 1,334-unit leg 51 degrees
    /// right of the facing, said `to the right` (a quarter turn) without
    /// the switch, `ahead, bear right` with it; a nearer turn, or one
    /// farther off the facing, as before.
    #[test]
    fn a_long_leg_s_turn_near_the_facing_is_said_as_bear() {
        use crate::objective::Aim;
        let opts = crate::walker::Options {
            long_leg_bearing: true,
            ..crate::walker::Options::default()
        };
        let at = |deg: f64, d: f64| {
            let (sn, cs) = deg.to_radians().sin_cos();
            [d * cs, d * sn, 0.0]
        };
        let say = |turn: [f64; 3]| {
            let to = [turn[0] + 3000.0, turn[1], 0.0];
            let w = crate::route::Way {
                points: vec![[0.0; 3], turn, to],
                length: 5000.0,
                cells: 0,
                meshes: 0,
                triangles: 0,
                expanded: 0,
                snapped: [0.0; 2],
                crossings: Vec::new(),
                narrows: Vec::new(),
                narrow_half: Vec::new(),
            };
            let line = route_line([0.0; 3], Some(0.0), &Aim::Target(to), Some(&Ok(w.clone())));
            (
                line.clone(),
                aid_words(line, &opts, [0.0; 3], Some(0.0), Some(&w), None, 0.0),
            )
        };
        let (off, on) = say(at(-51.0, 1334.0));
        assert!(off.contains("next turn 1334 units to the right"), "{off}");
        assert!(
            on.contains("next turn 1334 units ahead, bear right"),
            "{on}"
        );
        assert_eq!(reading(&on).turn, -READ_BEAR);
        let (off, on) = say(at(-51.0, 900.0));
        assert_eq!(off, on);
        let (off, on) = say(at(-80.0, 1334.0));
        assert_eq!(off, on);
    }

    /// `play_way_changed_said_v1`: a newer way whose next turn lies behind
    /// the person is said as a change, with why, for a while near where it
    /// changed; the person reads the turn as before.
    #[test]
    fn a_way_changed_under_the_person_says_so_before_turn_back() {
        let line = "objective: 26403 units - turn back, next turn 294 units behind you, then sharp right (way 34576, checked 6410 units ahead)";
        let opts = crate::walker::Options {
            way_changed: true,
            ..crate::walker::Options::default()
        };
        let feet = [0.0, 0.0, 0.0];
        let changed = Some((3305.5, [100.0, 0.0, 0.0], WAY_OFF));
        let said = aid_words(
            line.to_string(),
            &opts,
            feet,
            Some(0.0),
            None,
            changed,
            3306.0,
        );
        assert_eq!(said, "objective: 26403 units - way changed (off the way): turn back, next turn 294 units behind you, then sharp right (way 34576, checked 6410 units ahead)");
        assert_eq!(reading(&said), reading(line));
        assert_eq!(
            first_piece(&said[said.find(" - ").unwrap() + 3..]),
            "next turn 294 units behind you"
        );
        // Later, farther, or off: as it was.
        assert_eq!(
            aid_words(
                line.to_string(),
                &opts,
                feet,
                Some(0.0),
                None,
                changed,
                3314.0
            ),
            line
        );
        assert_eq!(
            aid_words(
                line.to_string(),
                &opts,
                [600.0, 0.0, 0.0],
                Some(0.0),
                None,
                changed,
                3306.0
            ),
            line
        );
        let off = crate::walker::Options::default();
        assert_eq!(
            aid_words(
                line.to_string(),
                &off,
                feet,
                Some(0.0),
                None,
                changed,
                3306.0
            ),
            line
        );
        // A line that does not turn back: as it was.
        let ahead = "objective: 26403 units - next turn 294 units ahead (way 34576)";
        assert_eq!(
            aid_words(
                ahead.to_string(),
                &opts,
                feet,
                Some(0.0),
                None,
                changed,
                3306.0
            ),
            ahead
        );
    }

    /// The 45th L read `next turn 1648 units ahead` with the deck left of
    /// the crosshair and was told to line up only at the lip: while a
    /// narrow stretch is the next piece of the way within 400 units and
    /// the feet stand off its entry's line by more than its half width,
    /// the line says how far to which side.
    #[test]
    fn a_narrow_crossing_near_ahead_says_how_far_to_line_up() {
        use crate::objective::Aim;
        let to = [600.0, 1200.0, 0.0];
        let w = crate::route::Way {
            points: vec![[0.0; 3], [0.0, 1200.0, 0.0], to],
            length: 1800.0,
            cells: 0,
            meshes: 0,
            triangles: 0,
            expanded: 0,
            snapped: [0.0; 2],
            crossings: Vec::new(),
            narrows: vec![[[0.0, 400.0, 0.0], [0.0, 520.0, 0.0]]],
            narrow_half: vec![40.0],
        };
        // Facing +Y, 100 units right of the deck's line (x = 100): 300
        // units before it, line up 100 to the left.
        let line = route_line(
            [100.0, 100.0, 0.0],
            Some(90.0),
            &Aim::Target(to),
            Some(&Ok(w.clone())),
        );
        assert!(
            line.contains(", line up 100 units to the left, then "),
            "{line}"
        );
        let r = reading(&line);
        assert_eq!(r.line_up, 100.0, "{line}");
        // Within the half width, or farther than 400 along: nothing.
        let near = route_line(
            [30.0, 100.0, 0.0],
            Some(90.0),
            &Aim::Target(to),
            Some(&Ok(w.clone())),
        );
        assert!(!near.contains("line up"), "{near}");
        let far = route_line(
            [-100.0, -300.0, 0.0],
            Some(90.0),
            &Aim::Target(to),
            Some(&Ok(w.clone())),
        );
        assert!(!far.contains("line up"), "{far}");
        // Left of it: to the right.
        let left = route_line(
            [-90.0, 150.0, 0.0],
            Some(90.0),
            &Aim::Target(to),
            Some(&Ok(w)),
        );
        assert!(left.contains("line up 90 units to the right"), "{left}");
        assert_eq!(reading(&left).line_up, -90.0);
    }

    /// The headless sloppy person read `blocked - at your left - go round
    /// on the left`, stepped left into what held it and stood there: a new
    /// hold whose contact lies on the side said is that side tried, and
    /// the other is looked for.
    #[test]
    fn a_hold_met_on_the_side_said_is_that_side_tried() {
        use crate::walker::{GoRound, Held};
        let hold = |since: f64, toward: [f64; 2]| Held {
            since,
            at: [0.0; 3],
            top: None,
            edge: false,
            toward: Some(toward),
            source: None,
        };
        let asked = std::cell::RefCell::new(Vec::new());
        let probe = |f: [f64; 3], _d: [f64; 2], prefer: Option<bool>, _no_back: bool| {
            asked.borrow_mut().push((f, prefer));
            Some(GoRound {
                back: 0.0,
                left: Some(prefer != Some(false)),
                turn: 0.0,
                aside: 0.0,
                not_through: false,
                gate: None,
            })
        };
        let mut kept = GoRoundState::default();
        let feet = [0.0; 3];
        // Facing +X, held ahead: left first.
        let w = go_round_kept(
            &mut kept,
            Some(hold(1.0, [1.0, 0.0])),
            feet,
            Some(0.0),
            1.6,
            0.5,
            probe,
        );
        assert_eq!(w.as_deref(), Some("on the left"));
        // Held again, the contact on the left (+Y), the feet hardly moved.
        let w = go_round_kept(
            &mut kept,
            Some(hold(3.0, [0.0, 1.0])),
            [1.0, 1.0, 0.0],
            Some(0.0),
            3.6,
            0.5,
            probe,
        );
        assert_eq!(w.as_deref(), Some("on the right"));
        assert_eq!(asked.borrow().last().map(|a| a.1), Some(Some(false)));
        // Held again ahead, not on the side said: kept as it is.
        let n = asked.borrow().len();
        let w = go_round_kept(
            &mut kept,
            Some(hold(5.0, [1.0, 0.0])),
            [1.0, 1.0, 0.0],
            Some(0.0),
            5.6,
            0.5,
            probe,
        );
        assert_eq!(w.as_deref(), Some("on the right"));
        assert_eq!(asked.borrow().len(), n);
    }

    fn way_of(points: Vec<[f64; 3]>) -> crate::route::Way {
        crate::route::Way {
            points,
            length: 0.0,
            cells: 0,
            meshes: 0,
            triangles: 0,
            expanded: 0,
            snapped: [0.0; 2],
            crossings: Vec::new(),
            narrows: Vec::new(),
            narrow_half: Vec::new(),
        }
    }

    /// The 46th F faced 146 degrees, read `next turn 955 units ahead, bear
    /// right` for a turn at 121 degrees, bore right by 7 and fell off the
    /// deck's approach: the walk of the facing, and of 20 degrees left of
    /// the turn, fall. The line now says so, and a person who obeys it
    /// turns as said and one look step more away from the drop.
    #[test]
    fn a_turn_beside_a_drop_is_said_with_the_drop() {
        use crate::objective::Aim;
        let (sn, cs) = 121.0_f64.to_radians().sin_cos();
        let turn = [955.0 * cs, 955.0 * sn, 0.0];
        let way = way_of(vec![
            [0.0; 3],
            turn,
            [turn[0] - 800.0, turn[1] + 600.0, 0.0],
        ]);
        // Headings from 130 to 175 degrees walk off the edge.
        let falls = |_: [f64; 3], h: f64, _: f64| (130.0..=175.0).contains(&h.rem_euclid(360.0));
        let e = edges([0.0; 3], Some(146.0), turn, false, falls);
        assert_eq!(
            e,
            Edges {
                ahead: true,
                left: true,
                right: false,
                past: false,
                on: false,
                quarter: false,
                literal: Literal::default(),
            }
        );
        let line = route_line(
            [0.0; 3],
            Some(146.0),
            &Aim::Target(way.points[2]),
            Some(&Ok(way)),
        );
        assert!(
            line.contains("next turn 955 units ahead, bear right"),
            "{line}"
        );
        let said = with_edges(&line, e);
        assert!(
            said.contains(" - drop ahead, next turn 955 units ahead, bear right, drop on the left"),
            "{said}"
        );
        let r = reading(&said);
        assert_eq!((r.turn, r.walk), (-READ_BEAR, 955.0));
        assert_eq!(r.drops, e);
        // Nothing falls: the line as it was.
        assert_eq!(with_edges(&line, Edges::default()), line);
        let none = edges(
            [0.0; 3],
            Some(146.0),
            turn,
            false,
            |_: [f64; 3], _: f64, _: f64| false,
        );
        assert_eq!(none, Edges::default());
        // Kept while the feet and the facing stay.
        let mut c = EdgeCache::default();
        let n = std::cell::Cell::new(0);
        let count = |f: [f64; 3], h: f64, u: f64| {
            n.set(n.get() + 1);
            falls(f, h, u)
        };
        let _ = c.get([0.0; 3], Some(146.0), turn, false, count);
        let k = n.get();
        assert_eq!(c.get([10.0, 0.0, 0.0], Some(150.0), turn, false, count), e);
        assert_eq!(n.get(), k);
        let _ = c.get([40.0, 0.0, 0.0], Some(150.0), turn, false, count);
        assert!(n.get() > k);
    }

    /// W3: in the vault's pod room the drop words' walks held the play
    /// clock 2 to 9 s again and again while the person stood and turned.
    /// The window now answers them a few ticks at a time: `get_within`
    /// gives the edges `get` gives once every walk is answered, nothing (or
    /// the edges kept for the turn) before, asks the walks in order one at
    /// a time, and does not ask an answered walk again from the same feet
    /// while the walking world stays.
    #[test]
    fn the_drop_words_walks_are_answered_in_steps_and_kept() {
        let (sn, cs) = 121.0_f64.to_radians().sin_cos();
        let turn = [955.0 * cs, 955.0 * sn, 0.0];
        let falls = |_: [f64; 3], h: f64, _: f64| (130.0..=175.0).contains(&h.rem_euclid(360.0));
        let whole = EdgeCache::default().get([0.0; 3], Some(146.0), turn, false, falls);
        // Each walk takes three calls to answer; a call asks one walk.
        let mut c = EdgeCache::default();
        let asked = std::cell::RefCell::new(Vec::<EdgeWalk>::new());
        let mut calls = 0;
        let got = loop {
            calls += 1;
            let r = c.get_within([0.0; 3], Some(146.0), turn, false, |f, h, u| {
                let mut a = asked.borrow_mut();
                a.push((f, h, u));
                let n = a.iter().filter(|x| **x == (f, h, u)).count();
                (n >= 3).then(|| falls(f, h, u))
            });
            if let Some(e) = r {
                break e;
            }
            assert!(calls < 100);
        };
        assert_eq!(got, whole);
        let walks: std::collections::BTreeSet<String> =
            asked.borrow().iter().map(|w| format!("{w:?}")).collect();
        assert_eq!(
            asked.borrow().len(),
            3 * walks.len(),
            "each walk asked until answered, once more none"
        );
        assert!(calls > walks.len());
        // Turned more than EDGE_AGAIN_TURN on the spot: only the walks of
        // the new facing are asked (along and beside the turn are kept).
        let n = std::cell::Cell::new(0);
        let e = c
            .get_within([0.0; 3], Some(100.0), turn, false, |f, h, u| {
                n.set(n.get() + 1);
                Some(falls(f, h, u))
            })
            .unwrap();
        assert_eq!(
            e,
            EdgeCache::default().get([0.0; 3], Some(100.0), turn, false, falls)
        );
        assert!(
            n.get() >= 1 && n.get() < walks.len(),
            "{} of {}",
            n.get(),
            walks.len()
        );
        // The walking world changed: every walk is asked again.
        c.set_world(7);
        let m = std::cell::Cell::new(0);
        let _ = c.get_within([0.0; 3], Some(160.0), turn, false, |f, h, u| {
            m.set(m.get() + 1);
            Some(falls(f, h, u))
        });
        assert!(m.get() >= 4, "{}", m.get());
        // Not all answered: the edges kept for the same turn stand.
        let stale = c.get_within([500.0, 0.0, 0.0], Some(160.0), turn, false, |_, _, _| None);
        assert!(stale.is_some());
        let none =
            EdgeCache::default().get_within([0.0; 3], Some(146.0), turn, false, |_, _, _| None);
        assert_eq!(none, None);
    }

    /// The 46th F read `... back off 130 units, then on the right, then
    /// turn back, next turn 530 units...`, cut at the window's edge: a held
    /// cue says the way round and one piece of the way's words.
    #[test]
    fn a_held_cue_says_the_way_round_and_one_piece_after_it() {
        let cue = "blocked - low obstacle at your left (a fixed piece)".to_string();
        let aim = "objective: 9448 units - drop ahead, turn back, next turn 530 units behind you, drop on the left, then sharp right (way 12474, checked 5538 units ahead)";
        assert_eq!(
            blocked_with_way(cue.clone(), Some(aim), Some("back off 130 units, then on the right")),
            "blocked - low obstacle at your left (a fixed piece) - back off 130 units, then on the right, then next turn 530 units behind you"
        );
        assert_eq!(
            first_piece(
                "cross the water 300 units ahead, bear left, then next turn 900 units to the right"
            ),
            "cross the water 300 units ahead, bear left"
        );
        assert_eq!(
            first_piece("narrow crossing 271 units ahead, bear left, line up 68 units to the right, then next turn 1171 units ahead"),
            "narrow crossing 271 units ahead, bear left"
        );
        assert_eq!(
            blocked_with_way(cue.clone(), Some(aim), None),
            "blocked - low obstacle at your left (a fixed piece) - go round: next turn 530 units behind you"
        );
        // The person reads the way round alone first.
        let r = reading(&blocked_with_way(
            cue,
            Some(aim),
            Some("back off 130 units, then on the right"),
        ));
        assert_eq!(r.back, 130.0);
        // A status line's shorter forms, the last without the turn after.
        let s = shorter("objective: 9448 units - next turn 530 units ahead, bear left, drop on the left, then sharp right (way 12474, checked 5538 units ahead)");
        assert_eq!(s[1], "objective: 9448 units - next turn 530 units ahead, bear left, drop on the left, then sharp right (way 12474)");
        assert_eq!(s[2], "objective: 9448 units - next turn 530 units ahead, bear left, drop on the left, then sharp right");
        assert_eq!(
            s[3],
            "objective: 9448 units - next turn 530 units ahead, bear left, drop on the left"
        );
        assert_eq!(
            s[4],
            "objective: 9448 units - next turn 530 units ahead, bear left"
        );
    }

    /// The fork's later start opened with `turn back, next turn 1016 units
    /// behind you` in 10 of 10 sloppy walks: at the hand-over a way behind
    /// is said as a facing instruction, read as a turn about and not as a
    /// return, once, until the person has turned or walked on.
    #[test]
    fn the_opening_says_a_way_behind_as_a_facing_instruction() {
        use crate::objective::Aim;
        let way = way_of(vec![[0.0; 3], [-1016.0, 0.0, 0.0], [-1016.0, 900.0, 0.0]]);
        let aim = Aim::Target([-1016.0, 900.0, 0.0]);
        let w = Ok(way);
        let plain = route_line_opening(
            [0.0; 3],
            Some(0.0),
            &aim,
            Some(&w),
            None,
            false,
            false,
            |_, _, _| None,
        );
        assert!(
            plain.contains("turn back, next turn 1016 units behind you"),
            "{plain}"
        );
        let said = route_line_opening(
            [0.0; 3],
            Some(0.0),
            &aim,
            Some(&w),
            None,
            false,
            true,
            |_, _, _| None,
        );
        assert!(
            said.contains(" - face about, then next turn 1016 units ahead, then turn right"),
            "{said}"
        );
        assert!(!said.contains("turn back"), "{said}");
        let r = reading(&said);
        assert_eq!((r.turn, r.walk, r.turn_back), (READ_BACK, 1016.0, false));
        assert_eq!(r.then, -READ_SIDE);
        // Once: it stands until the facing turns or the feet walk on.
        let mut o = Opening::default();
        assert!(o.stands([0.0; 3], Some(0.0)));
        assert!(o.stands([20.0, 0.0, 0.0], Some(60.0)));
        assert!(!o.stands([20.0, 0.0, 0.0], Some(170.0)));
        assert!(!o.stands([0.0; 3], Some(0.0)));
        let mut o = Opening::default();
        assert!(o.stands([0.0; 3], Some(0.0)));
        assert!(!o.stands([100.0, 0.0, 0.0], Some(0.0)));
    }

    /// The 46th L read `next turn 264 units to the left` 485 units from
    /// the footbridge's entrance and first read `narrow crossing` at 361: a
    /// narrow crossing within 600 units along the way past the next turn is
    /// said with the turn, in place of how the way turns there.
    #[test]
    fn a_narrow_crossing_past_the_next_turn_is_said_with_it() {
        use crate::objective::Aim;
        let mut w = way_of(vec![[0.0; 3], [0.0, 300.0, 0.0], [900.0, 300.0, 0.0]]);
        w.narrows = vec![[[200.0, 300.0, 0.0], [320.0, 300.0, 0.0]]];
        w.narrow_half = vec![40.0];
        let to = Aim::Target([900.0, 300.0, 0.0]);
        let line = route_line([0.0; 3], Some(90.0), &to, Some(&Ok(w.clone())));
        assert!(
            line.contains("next turn 300 units ahead, then narrow crossing 200 units on"),
            "{line}"
        );
        // Farther than 600 along: the turn's own words.
        let line = route_line([0.0, -200.0, 0.0], Some(90.0), &to, Some(&Ok(w)));
        assert!(
            line.contains("next turn 500 units ahead, then turn right"),
            "{line}"
        );
    }

    /// The sloppy person from the lift read `next turn 729 units ahead`,
    /// walked straight at it and fell off a ledge 645 units on: the turn
    /// was folded over the corners that go round the ledge. Where the
    /// straight walk to the next turn falls, the line names the way's next
    /// corner as it is (forty-eighth round).
    #[test]
    fn a_turn_whose_straight_walk_falls_is_named_by_the_way_s_own_corner() {
        use crate::objective::Aim;
        // Corners 40 units off the straight line (folded), round a ledge.
        let w = way_of(vec![
            [0.0; 3],
            [300.0, 40.0, 0.0],
            [600.0, 40.0, 0.0],
            [900.0, 0.0, 0.0],
            [900.0, 900.0, 0.0],
        ]);
        let aim = Aim::Target([900.0, 900.0, 0.0]);
        let w = Ok(w);
        let plain = route_line_opening(
            [0.0; 3],
            Some(0.0),
            &aim,
            Some(&w),
            None,
            false,
            false,
            |_, _, _| None,
        );
        assert!(plain.contains("next turn 900 units ahead"), "{plain}");
        // The straight walk along y 0 falls past x 400; along the corners not.
        let falls = |f: [f64; 3], h: f64, u: f64| {
            let (sn, cs) = h.to_radians().sin_cos();
            (0..=20).any(|k| {
                let d = u * f64::from(k) / 20.0;
                let (x, y) = (f[0] + cs * d, f[1] + sn * d);
                x > 400.0 && x < 500.0 && y.abs() < 20.0
            })
        };
        let mut c = EdgeCache::default();
        let said = route_line_opening(
            [0.0; 3],
            Some(0.0),
            &aim,
            Some(&w),
            None,
            false,
            false,
            |h, at, last| Some(c.get([0.0; 3], h, at, last, falls)),
        );
        assert!(said.contains("next turn 303 units ahead"), "{said}");
        assert!(!said.contains("900 units"), "{said}");
    }

    /// The sloppy person in the lift's yard read `held 265 units ahead,
    /// back off 200 units` and backed off from 265 units away, three times
    /// (forty-eighth round's walks): a back-off is said only within its
    /// distance of the place; farther, its side alone, or nothing.
    #[test]
    fn a_back_off_is_said_only_near_the_held_place() {
        use crate::objective::Aim;
        use crate::walker::{Room, WayCheck};
        let way = way_of(vec![[0.0; 3], [1000.0, 0.0, 0.0], [1000.0, 800.0, 0.0]]);
        let line = |feet: [f64; 3], room: Room| {
            let check = WayCheck {
                checked: 300.0,
                whole: false,
                refused: Some(([300.0, 0.0, 0.0], None, None)),
                wall: None,
                room: Some(room),
                rewalk: None,
            };
            route_line_door(
                feet,
                Some(0.0),
                &Aim::Target([1000.0, 800.0, 0.0]),
                Some(&Ok(way.clone())),
                Some(&check),
                false,
            )
        };
        let back = Room::Back {
            units: 200,
            left: None,
        };
        let far = line([0.0; 3], back);
        assert!(far.contains("held 300 units ahead"), "{far}");
        assert!(!far.contains("back off"), "{far}");
        let near = line([150.0, 0.0, 0.0], back);
        assert!(
            near.contains("held 150 units ahead, back off 200 units"),
            "{near}"
        );
        let side = Room::Back {
            units: 60,
            left: Some(true),
        };
        let far = line([0.0; 3], side);
        assert!(
            far.contains("held 300 units ahead, pass it on the left"),
            "{far}"
        );
        assert_eq!(reading(&far).back, 0.0);
        let near = line([260.0, 0.0, 0.0], side);
        assert!(
            near.contains("back off 60 units, then pass it on the left"),
            "{near}"
        );
    }

    /// The deck start's line (forty-ninth round): the guided points in
    /// turn, each passed within GUIDE_REACHED, said `guide: ...`, and the
    /// end said; read as the objective's line is.
    #[test]
    fn a_guided_way_leads_to_its_points_in_turn_and_says_its_end() {
        let mut g = Guide::new(vec![[1000.0, 0.0, 0.0], [1000.0, 1000.0, 0.0]]);
        assert_eq!(g.aim([0.0; 3]), Some([1000.0, 0.0, 0.0]));
        assert_eq!(g.aim([900.0, 0.0, 0.0]), Some([1000.0, 1000.0, 0.0]));
        // Passed once: walking back does not aim at it again.
        assert_eq!(g.aim([0.0; 3]), Some([1000.0, 1000.0, 0.0]));
        assert!(!g.ended([1000.0, 700.0, 0.0]));
        let l = g.line(
            [1000.0, 700.0, 0.0],
            "objective: 300 units - next turn 300 units ahead (way 300, checked)",
        );
        assert_eq!(
            l,
            "guide: 300 units - next turn 300 units ahead (way 300, checked)"
        );
        let r = reading(&l);
        assert_eq!((r.walk, r.turn), (300.0, 0.0));
        assert!(g.ended([1000.0, 900.0, 0.0]));
        assert_eq!(g.line([1000.0, 900.0, 0.0], "objective: here"), GUIDE_END);
        // The first point is never the end while another follows.
        let g = Guide::new(vec![[0.0; 3], [5000.0, 0.0, 0.0]]);
        assert!(!g.ended([0.0; 3]));
    }

    /// The 47th L stood lined up across with the footbridge off to its
    /// side (forty-ninth round): lined up across, the line says to turn
    /// along the stretch while the facing is more than LINE_UP_FACING off
    /// it, and nothing once it is.
    #[test]
    fn lined_up_across_the_facing_along_the_crossing_is_said() {
        let mut way = way_of(vec![[0.0; 3], [300.0, 0.0, 0.0], [700.0, 0.0, 0.0]]);
        way.narrows = vec![[[300.0, 0.0, 0.0], [600.0, 0.0, 0.0]]];
        way.narrow_half = vec![48.0];
        let near = [200.0, 10.0, 0.0];
        assert_eq!(line_up_words(&way, near, Some(0.0)), "");
        assert_eq!(line_up_words(&way, near, Some(5.0)), "");
        assert_eq!(
            line_up_words(&way, near, Some(-25.0)),
            ", line up: bear left"
        );
        assert_eq!(
            line_up_words(&way, near, Some(70.0)),
            ", line up: turn right"
        );
        // Farther than LINE_UP_NEAR: the crossing's own side aims at it.
        assert_eq!(line_up_words(&way, [0.0, 10.0, 0.0], Some(70.0)), "");
        // Off the axis: how far, as before.
        assert_eq!(
            line_up_words(&way, [0.0, 120.0, 0.0], Some(0.0)),
            ", line up 120 units to the right"
        );
        let r = reading("objective: 900 units - narrow crossing 300 units ahead, line up: bear left, then next turn 700 units to the right (way 900)");
        assert_eq!((r.turn, r.walk), (READ_BEAR / 2.0, 300.0));
    }

    /// With the footbridge found from farther (forty-ninth round) the
    /// sloppy person read `narrow crossing 762 units to the right`, turned a
    /// whole side and walked into the creek: narrow ground before the next
    /// turn is said within NARROW_SAID_WITHIN, the turn's words farther.
    #[test]
    fn a_narrow_crossing_is_said_within_its_distance() {
        use crate::objective::Aim;
        let mut w = way_of(vec![[0.0; 3], [0.0, 2000.0, 0.0], [900.0, 2000.0, 0.0]]);
        w.narrows = vec![[[0.0, 800.0, 0.0], [0.0, 1000.0, 0.0]]];
        w.narrow_half = vec![40.0];
        let to = Aim::Target([900.0, 2000.0, 0.0]);
        let far = route_line([0.0; 3], Some(90.0), &to, Some(&Ok(w.clone())));
        assert!(!far.contains("narrow crossing"), "{far}");
        let near = route_line([0.0, 300.0, 0.0], Some(90.0), &to, Some(&Ok(w)));
        assert!(near.contains("narrow crossing 500 units ahead"), "{near}");
    }

    /// The 48th L stood two units from the footbridge's entry and the side
    /// flipped with tiny steps (fiftieth round): within NARROW_HERE_WITHIN
    /// of the entry, on its axis and facing along it, the line says the
    /// crossing is here until the far bank; a side said there comes from
    /// the stretch's direction, so steps on either side of the entry's
    /// point never flip it.
    #[test]
    fn near_the_entry_the_crossing_is_here_and_its_side_holds() {
        use crate::objective::Aim;
        let mut w = way_of(vec![[0.0; 3], [0.0, 2000.0, 0.0], [900.0, 2000.0, 0.0]]);
        w.narrows = vec![[[0.0, 800.0, 0.0], [0.0, 1000.0, 0.0]]];
        w.narrow_half = vec![40.0];
        let to = Aim::Target([900.0, 2000.0, 0.0]);
        let line = |feet: [f64; 3], h: f64| route_line(feet, Some(h), &to, Some(&Ok(w.clone())));
        // 100 units before the entry, on the axis, facing along within 10
        // degrees: here, no side, no line up.
        for (feet, h) in [
            ([0.0, 700.0, 0.0], 90.0),
            ([3.0, 790.0, 0.0], 84.0),
            ([-3.0, 798.0, 0.0], 97.0),
        ] {
            let l = line(feet, h);
            assert!(l.contains(" - narrow crossing here, then "), "{l}");
            assert!(
                !l.contains("line up") && !l.contains("left") && !l.contains("right,"),
                "{l}"
            );
        }
        // On the planks and to the far bank: here.
        assert!(line([0.0, 900.0, 0.0], 60.0).contains("narrow crossing here"));
        // Two units before the entry, a tap to either side of its point:
        // the side comes from the stretch's direction and stays.
        let a = line([1.5, 798.0, 0.0], 120.0);
        let b = line([-1.5, 798.0, 0.0], 120.0);
        assert!(
            a.contains(" units ahead, line up: bear right, then "),
            "{a}"
        );
        assert!(
            b.contains(" units ahead, line up: bear right, then "),
            "{b}"
        );
        // Off the axis: how far, the side from the axis.
        let off = line([60.0, 760.0, 0.0], 90.0);
        assert!(
            off.contains(" units ahead, line up 60 units to the left, then "),
            "{off}"
        );
        // Farther than NARROW_HERE_WITHIN: as before, the side of the entry.
        let far = line([0.0, 500.0, 0.0], 90.0);
        assert!(far.contains("narrow crossing 300 units ahead"), "{far}");
    }

    /// The sloppy person overshot a turn 724 units on by more than
    /// EDGE_LOOK and stepped off the deck's broken end (forty-ninth round):
    /// the walk past the turn looks as far on as the turn lies.
    #[test]
    fn a_drop_past_a_far_turn_is_said() {
        let turn = [700.0, 0.0, 0.0];
        // From the turn on along +X the keys fall after 500 units.
        let falls = |from: [f64; 3], h: f64, u: f64| {
            from == turn && h.rem_euclid(360.0) < 1.0 && u >= 500.0
        };
        let e = edges([0.0; 3], Some(0.0), turn, false, falls);
        assert!(e.past, "{e:?}");
        assert!(!edges([0.0; 3], Some(0.0), [400.0, 0.0, 0.0], false, falls).past);
    }

    /// The fiftieth round: past a turn farther than EDGE_PAST_NEAR the walk
    /// looks EDGE_LOOK on (the far look made the sloppy fork walk read
    /// `drop past it` for turns 1000 to 1500 units on, and fall more).
    #[test]
    fn a_drop_far_past_a_far_turn_waits_for_a_nearer_read() {
        let turn = [1340.0, 0.0, 0.0];
        // From the turn on along +X the keys fall after 500 units.
        let falls = |from: [f64; 3], h: f64, u: f64| {
            from == turn && h.rem_euclid(360.0) < 1.0 && u >= 500.0
        };
        assert!(!edges([0.0; 3], Some(0.0), turn, false, falls).past);
        // Near the turn the far look is said.
        assert!(edges([700.0, 0.0, 0.0], Some(0.0), turn, false, falls).past);
        // A drop within EDGE_LOOK past a far turn is still said.
        let near_drop = |from: [f64; 3], h: f64, u: f64| {
            from == turn && h.rem_euclid(360.0) < 1.0 && u >= 250.0
        };
        assert!(edges([0.0; 3], Some(0.0), turn, false, near_drop).past);
        assert_eq!(past_look(724.0), 724.0);
        assert_eq!(past_look(1340.0), EDGE_LOOK);
    }

    /// The 49th B stood 12 units off the 48th's place after a step aside
    /// at a wall (fifty-first round): the walk from the feet turned 44
    /// degrees at the corner, the way's own legs 59, and `then turn right`
    /// went; the way's own turn is said as `bear right`. A gentle turn of the way stays
    /// unsaid, and the way's turn never says the other side.
    #[test]
    fn a_turn_of_the_way_is_said_when_the_walk_from_the_feet_turns_less() {
        // Legs: south-south-east 600 units, then south-west.
        let way = [
            [0.0, 0.0, 0.0],
            [157.0, -582.0, 0.0],
            [-1422.0, -2202.0, 0.0],
        ];
        let at = way[1];
        // Behind the way's first corner, a little to the east: from there
        // the walk to the turn runs due south and turns 44 degrees.
        assert_eq!(
            turn_after(&way, [158.0, 103.0, 0.0], at),
            Some("bear right")
        );
        assert_eq!(
            turn_after(&way, [146.0, 102.0, 0.0], at),
            Some("turn right")
        );
        // Beside the way just before a corner the walk from the feet turns
        // 8 degrees where the way turns 50: the feet's walk names it, as
        // before.
        let corner = [[0.0, 0.0, 0.0], [0.0, -600.0, 0.0], [-600.0, -1100.0, 0.0]];
        assert_eq!(turn_after(&corner, [90.0, -500.0, 0.0], corner[1]), None);
        assert_eq!(
            turn_after(&corner, [0.0, -300.0, 0.0], corner[1]),
            Some("turn right")
        );
        // A way that turns gently (30 degrees) stays unsaid.
        let gentle = [[0.0, 0.0, 0.0], [0.0, -600.0, 0.0], [-346.0, -1200.0, 0.0]];
        assert_eq!(turn_after(&gentle, [0.0, 100.0, 0.0], gentle[1]), None);
        // From far to the side the walk turns the other way: as before.
        let wide = turn_after(&way, [2000.0, -300.0, 0.0], at);
        assert!(!wide.is_some_and(|w| w.ends_with("right")), "{wide:?}");
    }

    /// The fifty-first round: past a turn just farther than EDGE_PAST_NEAR
    /// a fall the next hold of the forward key reaches (within EDGE_REACH
    /// of the feet) is said; one beyond that reach is not.
    #[test]
    fn a_drop_past_a_far_turn_within_one_hold_is_said() {
        let turn = [850.0, 0.0, 0.0];
        // From the turn on along +X the keys fall after 330 units: 1180
        // from the feet.
        let falls = |from: [f64; 3], h: f64, u: f64| {
            from == turn && h.rem_euclid(360.0) < 1.0 && u >= 330.0
        };
        assert!(edges([0.0; 3], Some(0.0), turn, false, falls).past);
        // The same fall past a turn 1000 units on lies 1330 from the feet.
        let far = [1000.0, 0.0, 0.0];
        let falls_far =
            |from: [f64; 3], h: f64, u: f64| from == far && h.rem_euclid(360.0) < 1.0 && u >= 330.0;
        assert!(!edges([0.0; 3], Some(0.0), far, false, falls_far).past);
        assert_eq!(past_look(850.0), 350.0);
        assert_eq!(past_look(1000.0), EDGE_LOOK);
    }
}
