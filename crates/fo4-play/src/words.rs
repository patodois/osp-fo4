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
    let line = route_line(feet, heading, aim, way);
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
            match c.room.and_then(|r| r.words()) {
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
        Some(Ok(w)) => match crate::route::next_turn(&w.points, feet) {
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
                let then = turn_after(&crate::route::turns(&w.points), feet, t.at)
                    .map(|s| format!(", then {s}"))
                    .unwrap_or_default();
                // Water the way crosses before the turn: said first,
                // with where it lies (since the forty-fifth round).
                let cross = crossing_words(w, feet, heading, ground(feet, t.at));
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
        None => match crate::route::narrow_ahead(w, feet, within) {
            Some((_, l)) if l < 1.0 => "narrow crossing here, then ".to_string(),
            Some((at, l)) => format!(
                "narrow crossing {:.0} units {}{}, then ",
                l,
                cue_side(feet, heading, at),
                line_up_words(w, feet, heading)
            ),
            None => String::new(),
        },
    }
}

/// The words for lining up with a narrow stretch near ahead
/// ([`crate::route::line_up`]; viewer policy since the forty-seventh
/// round): `, line up 80 units to the left` (the side from the facing,
/// else from the way's direction); empty when there is nothing to line up.
pub fn line_up_words(w: &crate::route::Way, feet: [f64; 3], heading: Option<f64>) -> String {
    let Some(off) = crate::route::line_up(w, feet) else {
        return String::new();
    };
    let d = w
        .narrows
        .first()
        .and_then(|[a, _]| crate::route::leg_direction(&w.points, *a))
        .unwrap_or([1.0, 0.0]);
    let to = [feet[0] - d[1] * off, feet[1] + d[0] * off, feet[2]];
    let side = match cue_side(feet, heading, to) {
        s @ ("to the left" | "to the right") => s,
        _ if off > 0.0 => "to the left",
        _ => "to the right",
    };
    format!(", line up {:.0} units {side}", off.abs())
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

/// How the way turns at its corner `at` (reached from `feet`): `turn
/// left` or `turn right` past [`TURN_SAID`], `sharp left` or `sharp right`
/// past [`TURN_SHARP`], `turn back` past [`TURN_BACK`]; `None` for a
/// gentler turn or the way's end.
pub fn turn_after(points: &[[f64; 3]], feet: [f64; 3], at: [f64; 3]) -> Option<&'static str> {
    let i = points.iter().position(|p| *p == at)?;
    let next = points.get(i + 1)?;
    let a = (at[1] - feet[1]).atan2(at[0] - feet[0]);
    let b = (next[1] - at[1]).atan2(next[0] - at[0]);
    let turn = ((b - a).to_degrees() + 180.0).rem_euclid(360.0) - 180.0;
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
    let mut r = Reading::default();
    let line = line.trim();
    // The way's words without the brackets after them.
    let cut = |s: &str| -> String { s.split(" (way ").next().unwrap_or(s).to_string() };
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
        if let Some(i) = rest.find("back off ") {
            if let Some((n, _)) = units(&rest[i + "back off ".len()..]) {
                r.back = n;
            }
        }
        let head = rest.split(", then ").next().unwrap_or(&rest);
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
        if head.contains("on the left") {
            r.aside = Some(true);
        } else if head.contains("on the right") {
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
    let Some(body) = line.strip_prefix("objective: ") else {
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
        return r;
    };
    let mut w = words.trim();
    // Water or a narrow crossing said before the turn: walk there first.
    for lead in ["cross the water ", "narrow crossing "] {
        if let Some(x) = w.strip_prefix(lead) {
            if let Some((n, rest)) = units(x) {
                let (t, side) = side_turn(rest);
                r.turn = t;
                r.side = side;
                r.walk = n;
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

#[cfg(test)]
mod tests {
    use super::*;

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
                }
            } else {
                GoRound {
                    back: 120.0,
                    left: None,
                    turn: 0.0,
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
}
