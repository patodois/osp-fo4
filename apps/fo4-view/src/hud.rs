//! What the play window shows in its viewport (`--play-hud`, on with
//! `--play-keys`; `spec/play.md`, On screen): a small crosshair at the
//! centre, under it one line naming what E would activate when a target is
//! in reach (a short action and a plain name) or, for a moment, what an
//! activation did, the subtitle being spoken (wrapped to three lines), the
//! objective the run shows in the top left corner, and "paused",
//! "loading" or, once the person's input is over, that the run is saving
//! its outputs ([`ENDING`]). Viewer policy, no rule: presentation only,
//! nothing here reaches the run.
//!
//! The text is drawn with the viewer's own 5 by 7 ASCII font
//! ([`crate::hud_font`]; the pinned Bevy compiles no text renderer and no
//! font) into small images, each shown by a quad of a camera of its own
//! that draws after the scene (`crate::gpu`'s `hud_*` systems).
use crate::hud_font::{GLYPHS, HEIGHT, WIDTH};

/// The pixels between two glyphs, and the box's margin around the text.
const GAP: usize = 1;
const MARGIN: usize = 2;

/// An RGBA8 image (sRGB), rows top first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raster {
    pub size: [u32; 2],
    pub rgba: Vec<u8>,
}

/// One of the HUD's places.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slot {
    Crosshair,
    /// Under the crosshair: what E would activate.
    Prompt,
    /// Near the bottom: the line being spoken.
    Subtitle,
    /// Near the top: paused, loading.
    Status,
    /// The top left corner: the objective the run shows.
    Objective,
    /// The whole window, opaque: a later start's seek drawn as nothing but
    /// its status line (`crate::play::FromStage::Preparing`).
    Curtain,
}

impl Slot {
    pub const ALL: [Slot; 6] = [
        Slot::Curtain,
        Slot::Crosshair,
        Slot::Prompt,
        Slot::Subtitle,
        Slot::Status,
        Slot::Objective,
    ];
}

/// The lines a subtitle may take at most.
pub const SUBTITLE_LINES: usize = 3;

/// The lines the status line may take at most (viewer policy): a long
/// objective aid's way and its check go on a second line instead of
/// being cut at the window's width (the 36th sessions).
pub const STATUS_LINES: usize = 2;

/// The status line once the person's input is over while the run writes
/// its outputs (up to 52 s on a two-core machine): until W2 it read
/// "ending", which said nothing of the saving (a Windows session at 960
/// by 540, where the title's saving words fell off the title bar). Viewer
/// policy. Two lines at 960 by 540.
pub const ENDING: &str =
    "input ended - saving the run's outputs, the window closes when they are written";

/// The lines the debug line under the objective may take at most
/// (`--debug-walk-lines` with `--actor-values`): wrapped, not cut, so the
/// level, health, action points and carry weight all show at 960 by 540
/// (W1, where one cut line ended at the level). Viewer policy.
pub const DEBUG_LINES: usize = 3;

/// The objective corner's lines the status line's row ([`STATUS_ROW`])
/// clears: the objective and one debug line. A longer corner (a wrapped
/// debug line) moves the status line down by its extra lines
/// ([`place_sized`]).
pub const OBJECTIVE_ROWS: usize = 2;

/// `text` broken at spaces into lines of `columns` characters at most
/// (a word longer than a line cut), `most` lines at most, the last marked
/// by three dots when text is left over.
pub fn wrap(text: &str, columns: usize, most: usize) -> Vec<String> {
    let columns = columns.max(4);
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let mut word = word.to_string();
        loop {
            let n = line.chars().count();
            let w = word.chars().count();
            if n == 0 && w > columns {
                let head: String = word.chars().take(columns).collect();
                word = word.chars().skip(columns).collect();
                lines.push(head);
                continue;
            }
            if n > 0 && n + 1 + w > columns {
                lines.push(std::mem::take(&mut line));
                continue;
            }
            if n > 0 {
                line.push(' ');
            }
            line.push_str(&word);
            break;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    if lines.len() > most {
        lines.truncate(most);
        if let Some(last) = lines.last_mut() {
            *last = fit(&format!("{last}..."), columns);
            if !last.ends_with("...") {
                *last = format!("{}...", last.chars().take(columns - 3).collect::<String>());
            }
        }
    }
    lines
}

/// The status line in at most [`STATUS_LINES`] lines of `columns`: the
/// first of its shorter forms (`fo4_play::words::shorter`: the brackets'
/// check, the brackets, the turn after the next, the drop words left out)
/// that fits whole, else the shortest wrapped and cut (viewer policy since
/// the forty-eighth round: the 46th F's block lines were cut at the
/// window's edge).
pub fn status_wrap(text: &str, columns: usize) -> Vec<String> {
    let forms = fo4_play::words::shorter(text);
    let mut last = Vec::new();
    for f in &forms {
        let l = wrap(&ascii(f), columns, STATUS_LINES + 1);
        if l.len() <= STATUS_LINES {
            return l;
        }
        last = wrap(&ascii(f), columns, STATUS_LINES);
    }
    last
}

/// The text as the font can draw it: printable ASCII, the common
/// typographic quotes and dashes turned into theirs, any other character
/// a question mark, line breaks and tabs a space.
pub fn ascii(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            ' '..='~' => c,
            '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{2032}' => '\'',
            '\u{201c}' | '\u{201d}' | '\u{201e}' | '\u{2033}' => '"',
            '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
            '\u{2026}' => '.',
            '\n' | '\r' | '\t' => ' ',
            _ => '?',
        })
        .collect()
}

/// `text` cut to `most` characters, the cut marked by three dots.
pub fn fit(text: &str, most: usize) -> String {
    let n = text.chars().count();
    if n <= most {
        return text.to_string();
    }
    let keep = most.saturating_sub(3);
    text.chars()
        .take(keep)
        .chain("...".chars())
        .take(most)
        .collect()
}

/// One line of text in white on a box of translucent black, one texel per
/// font pixel; `None` for an empty line.
#[cfg(test)]
pub fn text(line: &str) -> Option<Raster> {
    lines(&[line.to_string()], false)
}

/// Lines of text in white on one box of translucent black, each centred
/// (or from the left with `left`), one texel per font pixel; `None` when
/// every line is empty.
pub fn lines(lines: &[String], left: bool) -> Option<Raster> {
    let lines: Vec<String> = lines.iter().map(|l| ascii(l)).collect();
    let most = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    if most == 0 {
        return None;
    }
    let w = MARGIN * 2 + most * (WIDTH + GAP) - GAP;
    let row_h = HEIGHT + 2 * GAP;
    let h = MARGIN * 2 + lines.len() * row_h - 2 * GAP;
    let mut rgba = Vec::with_capacity(w * h * 4);
    for _ in 0..w * h {
        rgba.extend_from_slice(&[0, 0, 0, 150]);
    }
    for (r, line) in lines.iter().enumerate() {
        let n = line.chars().count();
        let x_start = if left {
            0
        } else {
            (most - n) * (WIDTH + GAP) / 2
        };
        for (i, c) in line.chars().enumerate() {
            let g = &GLYPHS[(c as usize) - 32];
            let x0 = MARGIN + x_start + i * (WIDTH + GAP);
            for (row, bits) in g.iter().enumerate() {
                for col in 0..WIDTH {
                    if bits & (1 << (WIDTH - 1 - col)) != 0 {
                        let at = ((MARGIN + r * row_h + row) * w + x0 + col) * 4;
                        rgba[at..at + 4].copy_from_slice(&[255, 255, 255, 255]);
                    }
                }
            }
        }
    }
    Some(Raster {
        size: [w as u32, h as u32],
        rgba,
    })
}

/// The crosshair: a plus of white strokes edged in black, `arm` texels
/// from the centre each way, with a gap at the centre.
pub fn crosshair(arm: usize) -> Raster {
    let s = 2 * arm + 3;
    let mut rgba = vec![0u8; s * s * 4];
    let c = arm + 1;
    let mut put = |x: usize, y: usize, v: [u8; 4]| {
        let at = (y * s + x) * 4;
        if rgba[at + 3] < v[3] || v[0] == 255 {
            rgba[at..at + 4].copy_from_slice(&v);
        }
    };
    let stroke = |k: usize| (k + 2 <= c || k >= c + 2) && k >= 1 && k + 1 < s;
    // The edge first, then the white over it.
    for pass in 0..2 {
        for k in 0..s {
            if !stroke(k) {
                continue;
            }
            for (x, y) in [(k, c), (c, k)] {
                if pass == 0 {
                    for (dx, dy) in [(0, 1), (2, 1), (1, 0), (1, 2)] {
                        let (xx, yy) = (x + dx, y + dy);
                        if (1..=s).contains(&xx) && (1..=s).contains(&yy) {
                            put(xx - 1, yy - 1, [0, 0, 0, 200]);
                        }
                    }
                } else {
                    put(x, y, [255, 255, 255, 255]);
                }
            }
        }
    }
    Raster {
        size: [s as u32, s as u32],
        rgba,
    }
}

/// What the HUD shows this frame.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shown {
    /// What E would activate (a short action and a plain name), `None`
    /// when nothing usable is in reach.
    pub prompt: Option<String>,
    /// What the last activation did, shown in the prompt's place for a
    /// moment after it.
    pub confirm: Option<String>,
    pub subtitle: Option<String>,
    /// The objective the run shows.
    pub objective: Option<String>,
    pub paused: bool,
    pub loading: bool,
    /// The person's input is over (Escape): the run goes on to its end and
    /// writes its outputs while the play clock stands; the status line
    /// says so instead of "loading".
    pub ending: bool,
    /// A named platform near the walker is moving under a sequence the
    /// run started, or has just stopped ([`platform_status`]): the status
    /// line says so when nothing else holds it.
    pub platform: Option<String>,
    /// `--play-objective-aim`: where the displayed objective's target lies
    /// (`crate::play::aim_line`), on the status line when nothing above
    /// holds it.
    pub objective_aim: Option<String>,
    /// With `--timeline-quiet-markers`: the display name of the stand-in
    /// the walker faces near ([`standin_near`]), in the prompt's place when
    /// nothing usable is in reach.
    pub standin: Option<String>,
    /// `--play-from`: the later start's words (`crate::play::from_words`)
    /// on the status line before anything else, and whether the seek is
    /// drawn as the curtain alone (every other slot hidden).
    pub from: Option<String>,
    pub curtain: bool,
    /// `--debug-walk-lines` with the run's `--actor-values`: the store's
    /// line (level, health, action points, carry weight, each labelled as
    /// the store's answer), under the objective in its corner. A debug
    /// line, not the game's HUD.
    pub debug: Option<String>,
}

/// How near (units on the ground) and how far off the heading (degrees
/// either side) a stand-in must stand for the line to name it (viewer
/// policy, the fortieth round: the 38th session's person read the slim
/// post as a bollard).
pub const STANDIN_NEAR: f64 = 400.0;
pub const STANDIN_FACING: f64 = 30.0;

/// The words for the nearest stand-in of `standins` (place, display name)
/// within [`STANDIN_NEAR`] of `feet` and [`STANDIN_FACING`] of `heading`:
/// `<name> (stand-in: no model drawn)`; `None` when none is.
pub fn standin_near(
    feet: [f64; 3],
    heading: Option<f64>,
    standins: &[([f64; 3], String)],
) -> Option<String> {
    let h = heading?;
    standins
        .iter()
        .filter_map(|(p, name)| {
            let (dx, dy) = (p[0] - feet[0], p[1] - feet[1]);
            let d = dx.hypot(dy);
            let off = (dy.atan2(dx).to_degrees() - h + 180.0).rem_euclid(360.0) - 180.0;
            (d <= STANDIN_NEAR && (d < 1.0 || off.abs() <= STANDIN_FACING)).then_some((d, name))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, n)| format!("{n} (stand-in: no model drawn)"))
}

/// A named platform as the status line reads it: the boxes of its moving
/// parts' collision where they stand now, whether one carries the walker,
/// and that part's own visible motion
/// (`fo4_play::elevator::Platform::carried_moving`, `carried_starts`,
/// `carried_until`): whether it moves now, the second it sets off when it
/// stands and a started sequence moves it later, the second its motion
/// ends.
#[derive(Debug, Clone, PartialEq)]
pub struct PlatformNear {
    pub boxes: Vec<([f64; 3], [f64; 3])>,
    pub carries: bool,
    pub carried_moving: bool,
    pub carried_starts: Option<f64>,
    pub carried_until: Option<f64>,
}

/// How near (units, horizontally from the walker's feet to a moving
/// part's box, and vertically within the same reach) a platform must be
/// for the status line to speak of it. Viewer policy.
pub const PLATFORM_NEAR: f64 = 300.0;
/// How long "platform ready" shows after the motion ended. Viewer policy.
pub const PLATFORM_READY_SECONDS: f64 = 4.0;

/// The status line's platform cue at second `t` for a walker whose feet
/// stand at `feet`. It speaks only of a platform one of whose parts
/// carries the walker, and only of that part's own motion: "platform
/// moving - ready in N s" while the part moves (N: whole seconds to the
/// end of its motion, rounded up); "platform starts in N s" while it
/// stands and a sequence the run started moves it later (N: whole seconds
/// to that start); "platform ready" for [`PLATFORM_READY_SECONDS`] after
/// `ended` (the end second the cue last counted down to, kept by the
/// caller) while the walker is still on it; `None` otherwise, and always
/// when no part carries the walker (a platform beside the walker, even one
/// its activation set off, says nothing). Returns the cue and the end
/// second to keep. Viewer policy: the seconds are the sequences' own keys
/// read as visible motion (`fo4_play::elevator::CUE_STILL`), nothing about
/// the game.
pub fn platform_status(
    near: &[PlatformNear],
    feet: [f64; 3],
    t: f64,
    ended: Option<f64>,
) -> (Option<String>, Option<f64>) {
    let close = |b: &([f64; 3], [f64; 3])| {
        let d = |i: usize| (b.0[i] - feet[i]).max(feet[i] - b.1[i]).max(0.0);
        d(0).hypot(d(1)) <= PLATFORM_NEAR && d(2) <= PLATFORM_NEAR
    };
    let ours: Vec<&PlatformNear> = near
        .iter()
        .filter(|p| p.carries && p.boxes.iter().any(close))
        .collect();
    let moving = ours
        .iter()
        .filter(|p| p.carried_moving)
        .filter_map(|p| p.carried_until.filter(|e| *e > t))
        .fold(None, |m: Option<f64>, e| Some(m.map_or(e, |m| m.max(e))));
    if let Some(e) = moving {
        let n = (e - t).ceil().max(1.0);
        return (
            Some(format!("platform moving - ready in {n:.0} s")),
            Some(e),
        );
    }
    let starts = ours
        .iter()
        .filter_map(|p| p.carried_starts.filter(|s| *s > t))
        .fold(None, |m: Option<f64>, s| Some(m.map_or(s, |m| m.min(s))));
    if let Some(s) = starts {
        let n = (s - t).ceil().max(1.0);
        return (Some(format!("platform starts in {n:.0} s")), ended);
    }
    match ended {
        Some(e) if t >= e && t - e < PLATFORM_READY_SECONDS => (
            (!ours.is_empty()).then(|| "platform ready".to_string()),
            Some(e),
        ),
        Some(e) if t < e => (None, Some(e)),
        _ => (None, None),
    }
}

/// How long (seconds) the walker must be held against a blocking shape
/// before the status line says so. Viewer policy: half a second since
/// round 33 (the 31st session's person pressed 1.6 s against a pier and
/// the walker was held for the last 0.8 s of it, too short for a second).
pub const HELD_SECONDS: f64 = 0.5;
/// The height above the feet (units) at or below which what holds the
/// walker is a "low obstacle": a knee's height for a figure whose eye
/// stands at the walker's 120 units (knee height about 0.285 of stature,
/// eye height about 0.936 of it, as human body proportions go: 120 x 0.285
/// / 0.936 = 36.5). Viewer policy, nothing about the game. Round 33 used two
/// fifths of the eye height, 48, read against the one primitive met last.
pub const HELD_LOW: f64 = 36.0;

/// The status line's held cue (`--play-held-cue`, a viewer aid that
/// claims nothing about the game): `held`, the second the walker's hold
/// against a blocking shape began and how high above its feet the shapes
/// holding it reach (`fo4_play::walker::Held::since` and `top`, the highest
/// contact: `fo4_play::walker::held_top`). After [`HELD_SECONDS`] without
/// progress, "blocked - low obstacle" when that is at most [`HELD_LOW`],
/// "blocked" otherwise (or when it is not known); `None` before. No
/// object is named: the cue says why the walker stands when the cause may
/// lie below the eye's frame. `edge` (`fo4_play::walker::Held::edge`): the
/// walker was last held at the edge of the loaded land
/// (`play_walk_held_at_land_edge_v1`), "blocked - no ground beyond".
pub fn held_status(held: Option<(f64, Option<f64>, bool)>, t: f64) -> Option<String> {
    let (_, top, edge) = held.filter(|h| t - h.0 >= HELD_SECONDS)?;
    Some(match top {
        _ if edge => "blocked - no ground beyond".to_string(),
        Some(top) if top <= HELD_LOW => "blocked - low obstacle".to_string(),
        _ => "blocked".to_string(),
    })
}

/// How long (seconds) the held cue stays at most after the hold ends while
/// the feet stay where it was shown: a person taps the key against what
/// holds the walker, lets go and looks. The 31st session's person looked
/// 3.5 to 6 s after letting go and found the 2 s of round 32 gone; the cue
/// now stays while the walker stands there, up to this. Viewer policy.
pub const HELD_LINGER: f64 = 8.0;
/// How far (units, across) the feet may get from where the held cue was
/// shown for it to linger: 60 since the forty-seventh round (8 before, as
/// `fo4_play::walker::HELD_PROGRESS`): the 45th session's person read two
/// block clauses in the small view and found them gone or changed by the
/// full picture, after a short step away.
pub const HELD_LINGER_ACROSS: f64 = 60.0;
/// [`HELD_SECONDS`], [`HELD_LINGER`] and [`HELD_LINGER_ACROSS`] together:
/// the window's way round answers the hold its held cue says
/// (`fo4_play::words::go_round_answered`, since the fifty-seventh round).
pub const HELD_REACH: (f64, f64, f64) = (HELD_SECONDS, HELD_LINGER, HELD_LINGER_ACROSS);

/// Degrees either side of the view's heading within which the holding
/// contact is said to be `ahead`; from there to 135 degrees it is at the
/// left or right, beyond that behind. Viewer policy: the 33rd session's
/// person stood at a barricade with the forward view open while a rail at
/// the feet, to the side, held the walker, and took a full turn to see it.
pub const HELD_AHEAD: f64 = 30.0;

/// Where the holding contact lies from the view: `toward`, the unit
/// horizontal direction from the feet toward it
/// (`fo4_play::walker::Held::toward`), against `heading` (degrees from +X
/// towards +Y, the camera's); `None` when either is not known.
pub fn held_side(toward: Option<[f64; 2]>, heading: Option<f64>) -> Option<&'static str> {
    let (d, h) = (toward?, heading?);
    let rel = (d[1].atan2(d[0]).to_degrees() - h + 180.0).rem_euclid(360.0) - 180.0;
    Some(match rel {
        r if r.abs() <= HELD_AHEAD => "ahead",
        r if (HELD_AHEAD..=135.0).contains(&r) => "at your left",
        r if (-135.0..=-HELD_AHEAD).contains(&r) => "at your right",
        _ => "behind you",
    })
}

/// The held cue's words: [`held_status`]'s, with the side of the contact
/// ([`held_side`]) after them when it is known (`blocked - at your left`,
/// `blocked - low obstacle at your left`); never at the land's edge.
pub fn held_words(status: &str, side: Option<&str>) -> String {
    match side {
        Some(_) if status.ends_with("no ground beyond") => status.to_string(),
        Some(side) if status == "blocked" => format!("blocked - {side}"),
        Some(side) => format!("{status} {side}"),
        None => status.to_string(),
    }
}

/// The held cue with the way to go round what holds the walker (viewer
/// policy since the forty-third round: the 41st B stood at the house's
/// wall reading `blocked - ahead (a fixed piece)`, told why it stood and
/// not where to go): when the objective aid has a way (`aim`, its line),
/// the held cue is followed by the way's next instruction, the part of
/// the line after its distance (`next turn N units SIDE`, a hold to pass,
/// the side of the aimed point), so the side to go round is said. Without
/// a line, or with a line that names no way, the cue alone.
///
/// Since the forty-fifth round `round` (the play thread's
/// `crate::play::go_round_kept`: the walker's own collision test from its
/// feet) comes first when known, the way's instruction after it: `go round
/// on the left, then next turn ...`, or `back off 200 units, then next turn
/// ...` (the 43rd F bore right as `go round: next turn 451 units ahead, bear
/// right` said and stood held; the way's next turn named no side to go
/// round).
///
/// Since the forty-eighth round the words are `fo4_play::words`' (one piece
/// of the way's words after the way round), so that `route_walk`'s person
/// reads the same.
pub fn blocked_with_way(cue: String, aim: Option<&str>, round: Option<&str>) -> String {
    fo4_play::words::blocked_with_way(cue, aim, round)
}

/// The kind word the held cue adds for what holds the walker (viewer
/// policy, nothing about the game): from the record type of the base of
/// the reference whose collision holds it, a short generic word; `None`
/// for a type with no word here (no name from the data is shown).
pub fn held_kind(sig: [u8; 4], fixed: Option<bool>) -> Option<&'static str> {
    Some(match &sig {
        // Whether the piece moves is this build's, not the record type's:
        // a movable static's collision stands fixed in the walking world
        // as a static's does; only a part a named platform's sequence
        // moves (or a reference the run moved) is a moving piece.
        b"STAT" | b"SCOL" | b"MSTT" if fixed == Some(false) => "a moving piece",
        b"STAT" | b"SCOL" | b"MSTT" => "a fixed piece",
        b"ACTI" | b"TACT" => "an activator",
        b"DOOR" => "a door",
        b"FURN" => "furniture",
        b"CONT" => "a container",
        b"TERM" => "a terminal",
        b"FLOR" => "a plant",
        b"TREE" => "a tree",
        b"NPC_" => "a person",
        b"MISC" | b"WEAP" | b"ARMO" | b"BOOK" | b"ALCH" | b"AMMO" | b"KEYM" | b"NOTE" => "an item",
        _ => return None,
    })
}

/// The view's heading a hold is said from: the one when the hold began
/// (`since`, the hold's first second), kept while the same hold lasts, so
/// that the side is that of the contact as the person saw it when held,
/// not as a later turn of the view or a strafe on shows it (the 36th B's
/// rail read `ahead` and `behind`). Viewer policy. Returns what to keep:
/// the hold's second and that heading.
pub fn hold_view(
    kept: Option<(f64, Option<f64>)>,
    since: Option<f64>,
    view: Option<f64>,
) -> Option<(f64, Option<f64>)> {
    let since = since?;
    match kept {
        Some((s, h)) if s == since && h.is_some() => Some((s, h)),
        _ => Some((since, view)),
    }
}

/// What the held cue keeps between frames: [`held_status`]'s text, the
/// direction toward the contact, the feet where it was last given and that
/// second ([`held_cue`]).
pub type HeldKept = (String, Option<[f64; 2]>, [f64; 3], f64);

/// The held cue shown at second `t` with the feet at `feet` and the view's
/// heading `heading`: the cue [`held_status`] gives with the side of the
/// contact `toward` ([`held_words`]), kept (text, direction, feet, second
/// last given) for [`HELD_LINGER`] after it stops giving one while the feet
/// stay within [`HELD_LINGER_ACROSS`] of where it was; the side is said
/// again from the heading each frame, so a person turning to look sees it
/// come ahead. The play window gives the heading the hold began with
/// ([`hold_view`]). Returns the cue and what to keep.
pub fn held_cue(
    held: Option<(f64, Option<f64>, bool)>,
    toward: Option<[f64; 2]>,
    heading: Option<f64>,
    feet: [f64; 3],
    t: f64,
    kept: Option<HeldKept>,
) -> (Option<String>, Option<HeldKept>) {
    if let Some(s) = held_status(held, t) {
        let words = held_words(&s, held_side(toward, heading));
        return (Some(words), Some((s, toward, feet, t)));
    }
    match kept {
        Some((s, toward, at, since))
            if t - since < HELD_LINGER
                && (at[0] - feet[0]).hypot(at[1] - feet[1]) <= HELD_LINGER_ACROSS =>
        {
            let words = held_words(&s, held_side(toward, heading));
            (Some(words), Some((s, toward, at, since)))
        }
        _ => (None, None),
    }
}

/// The status line's held words as the window draws them (`gpu::hud_update`,
/// since the fifty-seventh round one function so that a test reads the
/// drawn text): the held cue ([`held_cue`], kept as it gives), the kind of
/// what holds the walker in brackets (`kind`, from [`held_kind`]; not
/// after `no ground beyond`), then the way round said with it
/// ([`blocked_with_way`]: `aim`, the objective aid's line, and `round`,
/// the walker's way round, `crate::play::Seen::go_round`).
#[allow(clippy::too_many_arguments)]
pub fn held_line(
    held: Option<(f64, Option<f64>, bool)>,
    toward: Option<[f64; 2]>,
    heading: Option<f64>,
    feet: [f64; 3],
    t: f64,
    kept: Option<HeldKept>,
    kind: Option<&str>,
    aim: Option<&str>,
    round: Option<&str>,
) -> (Option<String>, Option<HeldKept>) {
    let (cue, keep) = held_cue(held, toward, heading, feet, t, kept);
    let cue = cue.map(|c| match kind {
        Some(k) if !c.ends_with("no ground beyond") => format!("{c} ({k})"),
        _ => c,
    });
    (cue.map(|c| blocked_with_way(c, aim, round)), keep)
}

impl Shown {
    /// The text of a one-line slot (`None`: the slot is hidden; a subtitle
    /// as its lines joined). `columns`: the characters a line may hold.
    #[cfg(test)]
    pub fn text(&self, slot: Slot, columns: usize) -> Option<String> {
        self.lines(slot, columns).map(|l| l.join(" "))
    }

    /// The lines of a slot (`None`: the slot is hidden): one line, cut to
    /// `columns` characters, but the subtitle, wrapped to
    /// [`SUBTITLE_LINES`] lines, and the status line, wrapped to
    /// [`STATUS_LINES`].
    pub fn lines(&self, slot: Slot, columns: usize) -> Option<Vec<String>> {
        // A later start's seek: the curtain and its status line alone.
        match slot {
            Slot::Curtain => return self.curtain.then(|| vec![String::new()]),
            Slot::Status => {}
            _ if self.curtain => return None,
            _ => {}
        }
        let t = match slot {
            Slot::Curtain => return None,
            Slot::Status if self.from.is_some() => self.from.clone()?,
            Slot::Crosshair => return Some(vec![String::new()]),
            Slot::Prompt => match (&self.confirm, &self.prompt) {
                (Some(c), _) => format!("E  {c}"),
                (None, Some(p)) => format!("E  {p}"),
                (None, None) => self.standin.clone()?,
            },
            Slot::Subtitle => {
                let l = wrap(&ascii(self.subtitle.as_ref()?), columns, SUBTITLE_LINES);
                return (!l.is_empty()).then_some(l);
            }
            Slot::Objective => {
                let mut l: Vec<String> = self
                    .objective
                    .iter()
                    .map(|t| fit(&ascii(t), columns))
                    .filter(|t| !t.trim().is_empty())
                    .collect();
                if let Some(d) = &self.debug {
                    l.extend(wrap(&ascii(d), columns, DEBUG_LINES));
                }
                return (!l.is_empty()).then_some(l);
            }
            Slot::Status if self.ending => ENDING.into(),
            Slot::Status => match (self.paused, self.loading) {
                (true, true) => "paused - loading".into(),
                (true, false) => "paused".into(),
                // The way's last words stay while a load or a walking
                // world's build is in progress, said as being updated.
                (false, true) => match &self.objective_aim {
                    Some(a) => format!("{a} (updating)"),
                    None => "loading".into(),
                },
                (false, false) => self.platform.clone().or(self.objective_aim.clone())?,
            },
        };
        if slot == Slot::Status {
            let l = status_wrap(&t, columns);
            return (!l.is_empty() && !l.iter().all(|x| x.trim().is_empty())).then_some(l);
        }
        let t = fit(&ascii(&t), columns);
        (!t.trim().is_empty()).then(|| vec![t])
    }
}

/// The size of one font pixel on screen (window pixels) for a window
/// `height` pixels high: 2 at least, larger in tall windows.
pub fn scale(height: f32) -> f32 {
    (height / 360.0).round().max(2.0)
}

/// How many one-line heights below the window's top edge the status line
/// is centred: the objective's box spans from one to two lines below the
/// top edge, so the status line's (one line high) spans from three to
/// four, one line clear of it. Viewer policy.
pub const STATUS_ROW: f32 = 3.5;

/// Where a slot's quad is centred (window pixels from the centre, y up) in
/// a window `size` with font pixels of `k`, for a one-line raster.
#[cfg(test)]
pub fn place(slot: Slot, size: [f32; 2], k: f32) -> [f32; 2] {
    place_sized(slot, size, k, [0, (HEIGHT + 2 * MARGIN) as u32], 1)
}

/// Where a slot's quad of `raster` texels is centred: the subtitle's
/// bottom edge where a one-line subtitle's is (more lines grow upward),
/// the objective in the top left corner, the others as [`place`] says.
/// `objective`: the objective corner's lines; past [`OBJECTIVE_ROWS`]
/// each moves the status line down by a line of the corner's box.
pub fn place_sized(
    slot: Slot,
    size: [f32; 2],
    k: f32,
    raster: [u32; 2],
    objective: usize,
) -> [f32; 2] {
    let line = (HEIGHT + 2 * MARGIN) as f32 * k;
    let below = objective.saturating_sub(OBJECTIVE_ROWS) as f32 * (HEIGHT + 2 * GAP) as f32 * k;
    let [rw, rh] = [raster[0] as f32 * k, raster[1] as f32 * k];
    match slot {
        Slot::Crosshair | Slot::Curtain => [0.0, 0.0],
        Slot::Prompt => [0.0, -(2.0 * line)],
        Slot::Subtitle => [0.0, -size[1] / 2.0 + 1.5 * line + rh / 2.0],
        // A row below the objective's (whose box takes the row from one
        // line below the top edge), so a long objective never lies under
        // it: centred [`STATUS_ROW`] lines below the top edge.
        // Its top edge stays where a one-line status line's is; a second
        // line grows downward.
        Slot::Status => [
            0.0,
            size[1] / 2.0 - (STATUS_ROW - 0.5) * line - below - rh / 2.0,
        ],
        Slot::Objective => [
            -size[0] / 2.0 + line + rw / 2.0,
            size[1] / 2.0 - line - rh / 2.0,
        ],
    }
}

/// How many characters a line may hold in a window `width` pixels wide.
pub fn columns(width: f32, k: f32) -> usize {
    let each = (WIDTH + GAP) as f32 * k;
    ((width * 0.9 / each).floor() as usize).max(8)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 39th later starts showed other scenes during the seek: the
    /// curtain hides every slot but the status line, which says the seek's
    /// progress; at the hand-over the status line says to press a key.
    #[test]
    fn a_later_start_draws_only_its_preparing_line_until_the_hand_over() {
        let seek = Shown {
            curtain: true,
            from: Some("preparing: 812 of 3206 s".into()),
            objective: Some("an objective".into()),
            prompt: Some("use something".into()),
            objective_aim: Some("objective: 300 units ahead".into()),
            ..Shown::default()
        };
        assert_eq!(seek.lines(Slot::Curtain, 80), Some(vec![String::new()]));
        assert_eq!(
            seek.text(Slot::Status, 80).as_deref(),
            Some("preparing: 812 of 3206 s")
        );
        for slot in [
            Slot::Crosshair,
            Slot::Prompt,
            Slot::Subtitle,
            Slot::Objective,
        ] {
            assert_eq!(seek.lines(slot, 80), None, "{slot:?}");
        }
        let ready = Shown {
            curtain: false,
            from: Some("ready - press any key".into()),
            ..seek.clone()
        };
        assert_eq!(ready.lines(Slot::Curtain, 80), None);
        assert_eq!(
            ready.text(Slot::Status, 80).as_deref(),
            Some("ready - press any key")
        );
        assert!(ready.lines(Slot::Objective, 80).is_some());
        let play = Shown {
            from: None,
            ..ready
        };
        assert_eq!(
            play.text(Slot::Status, 80).as_deref(),
            Some("objective: 300 units ahead")
        );
    }

    #[test]
    fn every_printable_code_has_a_glyph_and_text_is_drawn_in_it() {
        assert_eq!(GLYPHS.len(), 95);
        // Space is empty; every other glyph has a pixel.
        assert!(GLYPHS[0].iter().all(|r| *r == 0));
        for (i, g) in GLYPHS.iter().enumerate().skip(1) {
            assert!(g.iter().any(|r| *r != 0), "code {}", i + 32);
            assert!(g.iter().all(|r| *r < 32), "code {}", i + 32);
        }
        let r = text("E  door").unwrap();
        assert_eq!(r.size, [2 * 2 + 7 * 6 - 1, 11]);
        assert_eq!(r.rgba.len(), (r.size[0] * r.size[1] * 4) as usize);
        // The E's top row: five white pixels from the margin.
        let row = 2 * r.size[0] as usize;
        let white = |x: usize| r.rgba[(row + x) * 4..(row + x) * 4 + 4] == [255, 255, 255, 255];
        assert!((2..7).all(white));
        assert!(!white(7));
        assert!(text("").is_none());
    }

    /// The 36th B: a rail met at the left read `ahead` after the view
    /// turned, and `behind` after a strafe on: the side is said from the
    /// view the hold began with, for as long as that hold lasts.
    #[test]
    fn the_side_of_a_hold_is_said_from_the_view_it_began_with() {
        let feet = [0.0, 0.0, 0.0];
        let tall = Some((10.0, Some(100.0), false));
        // Held facing +X (heading 0) with the contact at +Y: at the left.
        let v = hold_view(None, Some(10.0), Some(0.0));
        assert_eq!(v, Some((10.0, Some(0.0))));
        let (cue, _) = held_cue(
            tall,
            Some([0.0, 1.0]),
            v.and_then(|x| x.1),
            feet,
            11.0,
            None,
        );
        assert_eq!(cue.as_deref(), Some("blocked - at your left"));
        // The view turns toward the contact (heading 90): the same hold
        // keeps the side it began with.
        let v = hold_view(v, Some(10.0), Some(90.0));
        assert_eq!(v, Some((10.0, Some(0.0))));
        let (cue, _) = held_cue(
            tall,
            Some([0.0, 1.0]),
            v.and_then(|x| x.1),
            feet,
            11.5,
            None,
        );
        assert_eq!(cue.as_deref(), Some("blocked - at your left"));
        // A new hold is said from the view then.
        let v = hold_view(v, Some(20.0), Some(90.0));
        assert_eq!(v, Some((20.0, Some(90.0))));
        let tall2 = Some((20.0, Some(100.0), false));
        let (cue, _) = held_cue(
            tall2,
            Some([0.0, 1.0]),
            v.and_then(|x| x.1),
            feet,
            21.0,
            None,
        );
        assert_eq!(cue.as_deref(), Some("blocked - ahead"));
        assert_eq!(hold_view(v, None, Some(0.0)), None);
    }

    /// The 36th sessions: a long objective aid was cut at the window's
    /// width, its way and check lost: it goes on a second line, the top
    /// edge where one line's is.
    #[test]
    fn a_long_status_line_goes_on_a_second_line() {
        let aim = "objective: 25160 units - next turn 381 units to the left (way 26070, held 300 units ahead, pass it on the right)";
        let s = Shown {
            objective_aim: Some(aim.into()),
            ..Shown::default()
        };
        let l = s.lines(Slot::Status, 70).unwrap();
        assert_eq!(l.len(), 2);
        assert!(l[0].starts_with("objective: 25160 units"));
        assert!(l[1].ends_with("pass it on the right)"));
        let line = (HEIGHT + 2 * MARGIN) as f32 * 2.0;
        let one = place_sized(
            Slot::Status,
            [1280.0, 720.0],
            2.0,
            [100, (HEIGHT + 2 * MARGIN) as u32],
            1,
        );
        let two = place_sized(
            Slot::Status,
            [1280.0, 720.0],
            2.0,
            [100, (2 * (HEIGHT + 2 * MARGIN)) as u32],
            1,
        );
        assert!((one[1] - (360.0 - STATUS_ROW * line)).abs() < 1e-3);
        assert!((two[1] - (one[1] - line / 2.0)).abs() < 1e-3);
    }

    /// `--debug-walk-lines` with the run's `--actor-values`: the store's
    /// line goes under the objective in its corner, alone when the run
    /// shows no objective; without it the corner is as before.
    #[test]
    fn the_actor_values_debug_line_goes_under_the_objective() {
        let line = "actor values (debug, the store's answer, not the game's HUD): level 1, health 85, action-points 70, carry-weight 210";
        let both = Shown {
            objective: Some("Find the way out".into()),
            debug: Some(line.into()),
            ..Shown::default()
        };
        assert_eq!(
            both.lines(Slot::Objective, 200).unwrap(),
            vec!["Find the way out".to_string(), line.to_string()]
        );
        let alone = Shown {
            debug: Some(line.into()),
            ..Shown::default()
        };
        assert_eq!(
            alone.lines(Slot::Objective, 200).unwrap(),
            vec![line.to_string()]
        );
        let without = Shown {
            objective: Some("Find the way out".into()),
            ..Shown::default()
        };
        assert_eq!(
            without.lines(Slot::Objective, 200).unwrap(),
            vec!["Find the way out".to_string()]
        );
        assert!(Shown::default().lines(Slot::Objective, 200).is_none());
        // The curtain hides it with the rest.
        let curtain = Shown {
            curtain: true,
            ..both
        };
        assert!(curtain.lines(Slot::Objective, 200).is_none());
    }

    #[test]
    fn text_is_made_ascii_and_cut_to_the_line() {
        assert_eq!(
            ascii("It\u{2019}s \u{201c}fine\u{201d} \u{2014} caf\u{e9}\n"),
            "It's \"fine\" - caf? "
        );
        assert_eq!(fit("abcdefghij", 8), "abcde...");
        assert_eq!(fit("abc", 8), "abc");
        let s = Shown {
            prompt: Some("DOOR front door".into()),
            subtitle: Some("You think?".into()),
            paused: true,
            ..Shown::default()
        };
        assert_eq!(s.text(Slot::Prompt, 80).unwrap(), "E  DOOR front door");
        assert_eq!(s.text(Slot::Prompt, 10).unwrap(), "E  DOOR...");
        assert_eq!(s.text(Slot::Status, 80).unwrap(), "paused");
        assert_eq!(s.text(Slot::Subtitle, 80).unwrap(), "You think?");
        let none = Shown::default();
        assert!(none.text(Slot::Prompt, 80).is_none());
        assert!(none.text(Slot::Status, 80).is_none());
        assert!(none.text(Slot::Subtitle, 80).is_none());
        assert_eq!(none.text(Slot::Crosshair, 80), Some(String::new()));
        let loading = Shown {
            loading: true,
            ..Shown::default()
        };
        assert_eq!(loading.text(Slot::Status, 80).unwrap(), "loading");
        // After the input's end the standing clock is the run finishing,
        // not a load.
        let ending = Shown {
            ending: true,
            ..loading
        };
        assert_eq!(ending.text(Slot::Status, 80).unwrap(), ENDING);
        // A platform cue shows only when nothing else holds the line.
        let platform = Shown {
            platform: Some("platform ready".into()),
            ..Shown::default()
        };
        assert_eq!(platform.text(Slot::Status, 80).unwrap(), "platform ready");
        let held = Shown {
            loading: true,
            ..platform
        };
        assert_eq!(held.text(Slot::Status, 80).unwrap(), "loading");
    }

    /// A deck under the walker: its own motion's seconds.
    fn deck(moving: bool, starts: Option<f64>, until: Option<f64>) -> PlatformNear {
        PlatformNear {
            boxes: vec![([0.0, 0.0, 50.0], [100.0, 100.0, 140.0])],
            carries: true,
            carried_moving: moving,
            carried_starts: starts,
            carried_until: until,
        }
    }

    /// The 30th sessions: the walker stood against shapes below the eye's
    /// frame (a rail at the shin, a tipped panel, a bank). A synthetic hold:
    /// The 41st B at the house's wall: the held cue says why the walker
    /// stands and, with a way, which way to go round (forty-third round).
    #[test]
    fn a_blocked_cue_says_the_way_round_when_there_is_one() {
        let cue = "blocked - ahead (a fixed piece)".to_string();
        assert_eq!(
            blocked_with_way(
                cue.clone(),
                Some("objective: 3507 units - next turn 311 units to the left (way 4310, checked)"),
                None
            ),
            "blocked - ahead (a fixed piece) - go round: next turn 311 units to the left"
        );
        assert_eq!(
            blocked_with_way(
                cue.clone(),
                Some("objective: 300 units to the right (way 310)"),
                None
            ),
            "blocked - ahead (a fixed piece) - go round: 300 units to the right"
        );
        // No way found, no line, or not blocked: as before.
        assert_eq!(
            blocked_with_way(
                cue.clone(),
                Some("objective: 300 units ahead (no stored way: straight line)"),
                None
            ),
            cue
        );
        assert_eq!(blocked_with_way(cue.clone(), None, None), cue);
        assert_eq!(
            blocked_with_way(
                "platform moving".into(),
                Some("objective: 3 units ahead (way 3)"),
                Some("on the left")
            ),
            "platform moving"
        );
    }

    /// The 43rd F held at a low piece read `go round: next turn 451 units
    /// ahead, bear right`, bore right and stood held: the way's next turn is
    /// not a side to go round. The walker's own test's side comes first,
    /// the way's instruction after it; where no side passes, how far to back
    /// off.
    #[test]
    fn a_blocked_cue_says_the_side_the_walker_passes_first() {
        let cue = "blocked - low obstacle ahead (a fixed piece)".to_string();
        let aim = Some(
            "objective: 3507 units - next turn 451 units ahead, bear right (way 4310, checked)",
        );
        assert_eq!(
            blocked_with_way(cue.clone(), aim, Some("on the left")),
            "blocked - low obstacle ahead (a fixed piece) - go round on the left, then next turn 451 units ahead, bear right"
        );
        assert_eq!(
            blocked_with_way(cue.clone(), aim, Some("back off 200 units")),
            "blocked - low obstacle ahead (a fixed piece) - back off 200 units, then next turn 451 units ahead, bear right"
        );
        assert_eq!(
            blocked_with_way(cue.clone(), None, Some("on the right")),
            "blocked - low obstacle ahead (a fixed piece) - go round on the right"
        );
        // The way's line already a hold: said once, the walker's words.
        assert_eq!(
            blocked_with_way(
                cue.clone(),
                Some("objective: 3239 units - held 35 units to the right, back off 200 units (way 4257)"),
                Some("back off 200 units")
            ),
            "blocked - low obstacle ahead (a fixed piece) - back off 200 units"
        );
    }

    /// The 46th F's block lines were cut at the window's edge (`... then
    /// turn back, next turn 530 units...`): the longest words a held cue's
    /// line and the objective aid's line can build fit whole in a window
    /// 1280 wide (forty-eighth round); in a narrower one the held cue keeps
    /// its way round and drops the way's piece.
    #[test]
    fn the_longest_status_lines_fit_a_window_1280_wide() {
        let columns = columns(1280.0, scale(720.0));
        let longest_cue = "blocked - low obstacle at your right (a moving piece)";
        let pieces = [
            "objective: 99999 units - drop ahead, turn back, next turn 99999 units behind you, drop on both sides, drop past it, then sharp right (way 999999, checked 99999 units ahead)",
            "objective: door 99999 units - cross the water 1000 units ahead, bear right, then next turn 99999 units ahead, bear right (way 999999, checked 99999 units ahead)",
            "objective: 99999 units - narrow crossing 1000 units ahead, bear right, line up 999 units to the right, then next turn 99999 units ahead (way 999999)",
        ];
        for aim in pieces {
            for round in [
                "back off 200 units, then on the right",
                "way out: sharp right",
            ] {
                let line = blocked_with_way(longest_cue.to_string(), Some(aim), Some(round));
                let l = status_wrap(&line, columns);
                assert!(l.len() <= STATUS_LINES, "{l:?}");
                assert!(l.iter().all(|x| !x.ends_with("...")), "{l:?}");
                assert_eq!(l.join(" "), line, "{line}");
            }
            let l = status_wrap(aim, columns);
            assert!(
                l.len() <= STATUS_LINES && l.iter().all(|x| !x.ends_with("...")),
                "{l:?}"
            );
            assert!(l.join(" ").contains("next turn 99999 units"), "{l:?}");
        }
        let face = "objective: door 99999 units - face about, then drop ahead, cross the water 1000 units ahead, bear right, then next turn 99999 units ahead, bear right, drop on both sides, drop past it, then sharp right (way 999999, checked 99999 units ahead)";
        let l = status_wrap(face, columns);
        assert!(
            l.len() <= STATUS_LINES && l.iter().all(|x| !x.ends_with("...")),
            "{l:?}"
        );
        // A window 900 wide: the held cue and its way round, whole.
        let narrow = columns_of(900.0);
        let line = blocked_with_way(
            longest_cue.to_string(),
            Some(pieces[1]),
            Some("back off 200 units, then on the right"),
        );
        let l = status_wrap(&line, narrow);
        assert!(l.iter().all(|x| !x.ends_with("...")), "{l:?}");
        assert_eq!(
            l.join(" "),
            "blocked - low obstacle at your right (a moving piece) - back off 200 units, then on the right"
        );
    }

    fn columns_of(width: f32) -> usize {
        columns(width, scale(width * 9.0 / 16.0))
    }

    /// nothing for the first half second, then "blocked", with "low obstacle"
    /// when what holds it is no higher than the knee.
    #[test]
    fn a_walker_held_a_second_says_blocked_and_whether_low() {
        let held = |top: Option<f64>| (10.0, top, false);
        assert_eq!(held_status(None, 20.0), None);
        assert_eq!(held_status(Some(held(Some(24.0))), 10.4), None);
        // Half a second held already says so (round 33).
        assert_eq!(
            held_status(Some(held(Some(24.0))), 10.5).as_deref(),
            Some("blocked - low obstacle")
        );
        // Held at the edge of the loaded land.
        assert_eq!(
            held_status(Some((10.0, None, true)), 10.6).as_deref(),
            Some("blocked - no ground beyond")
        );
        assert_eq!(
            held_status(Some(held(Some(24.0))), 11.0).as_deref(),
            Some("blocked - low obstacle")
        );
        assert_eq!(
            held_status(Some(held(Some(72.0))), 11.2).as_deref(),
            Some("blocked")
        );
        assert_eq!(
            held_status(Some(held(None)), 11.2).as_deref(),
            Some("blocked")
        );
        assert_eq!(
            held_status(Some(held(Some(HELD_LOW))), 12.0).as_deref(),
            Some("blocked - low obstacle")
        );
    }

    /// The 32nd sessions: `blocked - low obstacle` against a barricade's
    /// rail and post, whose shapes reach 84 to 100 units above the feet
    /// (the top of the capsule's core) though one board's box stood about 30
    /// units up,
    /// and against a bank whose lip reaches 31. Both sides of the knee: the
    /// bank is low, the rail is not, and what stood between round 33's 48
    /// and a knee (40.8 at a statue's base) is no longer called low.
    #[test]
    fn low_obstacle_is_said_only_below_the_knee() {
        let held = |top: f64| held_status(Some((10.0, Some(top), false)), 11.0);
        assert_eq!(held(30.9).as_deref(), Some("blocked - low obstacle"));
        assert_eq!(held(36.0).as_deref(), Some("blocked - low obstacle"));
        assert_eq!(held(40.8).as_deref(), Some("blocked"));
        assert_eq!(held(84.6).as_deref(), Some("blocked"));
        assert_eq!(held(100.0).as_deref(), Some("blocked"));
    }

    /// Replayed, the 30th session's A tapped the key a second against the
    /// panel at the control stairs and let go as the cue came; the 31st's
    /// person looked 3.5 to 6 s after letting go: the cue stays while the
    /// feet stay, up to eight seconds, and goes when the walker moves away.
    /// The 54th G at 2716.6 s, the drawn line itself (since the
    /// fifty-seventh round): the walker held 0.7 s by an open gate's leaf,
    /// shown at each tick of the person's path (60 frames a second), the
    /// way round asked at the run's slices (about a quarter second apart),
    /// the last one with the hold standing before its half second and the
    /// next after the key was let go. The line the window draws
    /// ([`held_line`], as `gpu::hud_update` calls it, with the way round
    /// `crate::play` asks through `fo4_play::words::go_round_answered`)
    /// six seconds later says the gap; before, `go round: next turn 780
    /// units to the right`.
    #[test]
    fn the_drawn_line_answers_a_hold_let_go_before_a_slice_asked() {
        use fo4_play::walker::{GoRound, Held};
        let feet = [0.0, 0.0, 0.0];
        let hold = Held {
            since: 10.05,
            at: feet,
            top: None,
            edge: false,
            toward: Some([1.0, 0.0]),
            source: Some(7),
        };
        let aim = "objective: 4702 units - next turn 780 units to the right (way 5298, checked)";
        // The made-up gate's part is source 7: its gap, the way not through.
        let probe = |h: Option<Held>| {
            h.and_then(|h| h.source)
                .filter(|s| *s == 7)
                .map(|_| GoRound {
                    back: 0.0,
                    left: Some(false),
                    turn: 0.0,
                    aside: 70.0,
                    not_through: true,
                    gate: None,
                })
        };
        let mut state = fo4_play::words::GoRoundState::default();
        let (mut kept, mut last, mut round, mut drawn) = (None, None, None, None);
        let slices = [10.26, 10.52, 10.78, 11.04];
        let mut next = 0;
        for i in 0..=420 {
            let t = 10.0 + f64::from(i) / 60.0;
            let held = (t >= hold.since && t < 10.70).then_some(hold);
            if let Some(h) = held {
                last = Some((h, t, feet));
            }
            while next < slices.len() && slices[next] <= t {
                round = fo4_play::words::go_round_answered(
                    &mut state,
                    held,
                    last,
                    feet,
                    Some(0.0),
                    t,
                    HELD_REACH,
                    |h, _, _, _, _| probe(h),
                );
                next += 1;
            }
            let (line, keep) = held_line(
                held.map(|h| (h.since, h.top, h.edge)),
                held.and_then(|h| h.toward),
                Some(0.0),
                feet,
                t,
                kept.take(),
                Some("a door"),
                Some(aim),
                round.as_deref(),
            );
            kept = keep;
            if t >= 16.6 && drawn.is_none() {
                drawn = Some(line);
            }
        }
        assert_eq!(
            drawn.flatten().as_deref(),
            Some("blocked - ahead (a door) - the gate's gap is 70 units on the right, but the way does not go through this gate: next turn 780 units to the right")
        );
    }

    /// The 55th G's gate holds, the drawn line itself (since the
    /// fifty-eighth round): a slide along a gate's leaf, the walker's own
    /// hold beginning again every few ticks (a quarter second old at each
    /// slice) while the slide's hold, half a second keyed, is what the cue
    /// says; the way round answers the slide's hold. At a shut gate the
    /// person's E opens the line says to open it and nothing after
    /// (`play_door_shut_open_said_v1`); at an open gate's leaf the gap's
    /// bearing words (`play_door_gap_bearing_v1`) then the way's piece.
    /// Before, the line said the way's piece alone (`go round: next turn
    /// 631 units behind you`).
    #[test]
    fn the_drawn_line_answers_a_slide_at_a_gate_with_the_gate_s_words() {
        use fo4_play::walker::{GateStep, GoRound, Held};
        let feet = [0.0, 0.0, 0.0];
        let hold = |since: f64| Held {
            since,
            at: feet,
            top: None,
            edge: false,
            toward: Some([1.0, 0.0]),
            source: Some(7),
        };
        let aim = "objective: 4407 units - turn back, next turn 631 units behind you, then turn left (way 5136, checked)";
        let gate = |open: bool| GoRound {
            back: 0.0,
            left: None,
            turn: if open { 0.0 } else { -135.0 },
            aside: 80.0,
            not_through: false,
            gate: Some(GateStep {
                back: 0.0,
                pre: None,
                bearing: -135.0,
                walk: 40.0,
                through: 90.0,
                middle: 180.0,
                open,
                from: 0.0,
                keyed: false,
                aim: None,
            }),
        };
        for (open, want) in [
            (true, "blocked - ahead (a door) - press E to open it"),
            (false, "blocked - ahead (a door) - the gap: turn sharp right, walk 40 units, then turn sharp right through the gate, then next turn 631 units behind you"),
        ] {
            let mut state = fo4_play::words::GoRoundState::default();
            let (mut kept, mut last, mut round, mut drawn) = (None, None, None, None);
            let slide = hold(10.0);
            for i in 0..=120 {
                let t = 10.0 + f64::from(i) / 60.0;
                // The slide's hold from 10.55 s; the walker's own, younger,
                // at the slices.
                let shown = (t < 11.4).then(|| if t >= 10.55 { slide } else { hold(t) });
                if let Some(h) = shown.filter(|h| t - h.since >= HELD_SECONDS) {
                    last = Some((h, t, feet));
                }
                if (t - 10.8).abs() < 1e-9 || (t - 11.3).abs() < 0.01 {
                    let young = Some(hold(t - 0.25));
                    round = fo4_play::words::go_round_answered(
                        &mut state,
                        young,
                        last,
                        feet,
                        Some(0.0),
                        t,
                        HELD_REACH,
                        |h, _, _, _, _| h.filter(|h| h.since == 10.0).map(|_| gate(open)),
                    );
                }
                let (line, keep) = held_line(
                    shown.map(|h| (h.since, h.top, h.edge)),
                    shown.and_then(|h| h.toward),
                    Some(0.0),
                    feet,
                    t,
                    kept.take(),
                    Some("a door"),
                    Some(aim),
                    round.as_deref(),
                );
                kept = keep;
                if i == 120 {
                    drawn = line;
                }
            }
            assert_eq!(drawn.as_deref(), Some(want));
        }
    }

    #[test]
    fn the_held_cue_lingers_after_the_key_is_let_go_while_the_feet_stay() {
        let feet = [0.0, 0.0, 0.0];
        let cue = |held, f, t, kept| held_cue(held, None, None, f, t, kept);
        let (c, kept) = cue(Some((10.0, Some(30.0), false)), feet, 11.0, None);
        assert_eq!(c.as_deref(), Some("blocked - low obstacle"));
        let (c, kept2) = cue(None, [3.0, 0.0, 0.0], 12.5, kept.clone());
        assert_eq!(c.as_deref(), Some("blocked - low obstacle"));
        // Six seconds after the key was let go, the walker still there.
        let (c, kept3) = cue(None, feet, 17.0, kept2);
        assert_eq!(c.as_deref(), Some("blocked - low obstacle"));
        assert_eq!(cue(None, feet, 19.1, kept3), (None, None));
        // A step of 40 units away keeps it (the 45th session read two
        // block clauses in the small view and found them gone by the full
        // picture; since the forty-seventh round it stays until 60 units).
        let (c, _) = cue(None, [40.0, 0.0, 0.0], 11.5, kept.clone());
        assert_eq!(c.as_deref(), Some("blocked - low obstacle"));
        assert_eq!(cue(None, [70.0, 0.0, 0.0], 11.5, kept), (None, None));
        assert_eq!(cue(None, feet, 11.5, None), (None, None));
    }

    /// The 33rd session's barricade: the view open ahead, a rail at the
    /// feet to the side holding the walker. The cue says which side, on
    /// both sides, with the low wording when it applies, and says it again
    /// from the heading while the person turns after letting go.
    #[test]
    fn the_held_cue_names_the_kind_of_thing_from_its_record_type() {
        assert_eq!(held_kind(*b"STAT", Some(true)), Some("a fixed piece"));
        assert_eq!(held_kind(*b"DOOR", Some(true)), Some("a door"));
        assert_eq!(held_kind(*b"LIGH", Some(true)), None);
    }

    /// The 35th session's street post (a movable static) said `a movable
    /// piece` while its collision stood fixed in the walking world: the
    /// kind word is whether the piece moves in this build.
    #[test]
    fn a_piece_whose_collision_stands_fixed_is_a_fixed_piece() {
        assert_eq!(held_kind(*b"MSTT", Some(true)), Some("a fixed piece"));
        assert_eq!(held_kind(*b"MSTT", None), Some("a fixed piece"));
        assert_eq!(held_kind(*b"STAT", Some(false)), Some("a moving piece"));
        assert_eq!(held_kind(*b"MSTT", Some(false)), Some("a moving piece"));
    }

    /// The 35th session's rail end: the contact 40 degrees off the view
    /// was said `ahead`; ahead is within 30 degrees of the view now.
    #[test]
    fn ahead_is_within_thirty_degrees_of_the_view() {
        let at = |deg: f64| {
            let r = deg.to_radians();
            held_side(Some([r.cos(), r.sin()]), Some(0.0))
        };
        assert_eq!(at(25.0), Some("ahead"));
        assert_eq!(at(-29.0), Some("ahead"));
        assert_eq!(at(40.0), Some("at your left"));
        assert_eq!(at(-40.0), Some("at your right"));
    }

    #[test]
    fn the_held_cue_says_on_which_side_the_contact_is() {
        let feet = [0.0; 3];
        let tall = Some((10.0, Some(90.0), false));
        let low = Some((10.0, Some(20.0), false));
        // Heading +X (0 degrees): +Y is the left, -Y the right.
        let (left, _) = held_cue(tall, Some([0.0, 1.0]), Some(0.0), feet, 11.0, None);
        assert_eq!(left.as_deref(), Some("blocked - at your left"));
        let (right, _) = held_cue(tall, Some([0.0, -1.0]), Some(0.0), feet, 11.0, None);
        assert_eq!(right.as_deref(), Some("blocked - at your right"));
        let (ahead, _) = held_cue(low, Some([1.0, 0.2]), Some(0.0), feet, 11.0, None);
        assert_eq!(ahead.as_deref(), Some("blocked - low obstacle ahead"));
        let (low_right, kept) = held_cue(low, Some([0.0, -1.0]), Some(0.0), feet, 11.0, None);
        assert_eq!(
            low_right.as_deref(),
            Some("blocked - low obstacle at your right")
        );
        // Let go, then turned right by 90 degrees: the contact is ahead.
        let (turned, _) = held_cue(None, None, Some(-90.0), feet, 12.0, kept);
        assert_eq!(turned.as_deref(), Some("blocked - low obstacle ahead"));
        assert_eq!(held_side(Some([-1.0, 0.0]), Some(0.0)), Some("behind you"));
        assert_eq!(held_side(None, Some(0.0)), None);
        // The land's edge names no side.
        let edge = Some((10.0, None, true));
        let (e, _) = held_cue(edge, Some([0.0, 1.0]), Some(0.0), feet, 11.0, None);
        assert_eq!(e.as_deref(), Some("blocked - no ground beyond"));
    }

    /// The 31st session's long objective ran under the status line's place
    /// at the top centre: the status line now has a row of its own below
    /// W2: at 960 by 540 (72 columns) the saving state goes whole on the
    /// status line's two lines, and the actor values' debug line wraps
    /// under the objective with its four values whole, the status line
    /// moved below the corner.
    #[test]
    fn at_960_by_540_the_saving_state_and_the_four_values_show_whole() {
        let size = [960.0, 540.0];
        let k = scale(size[1]);
        let n = columns(size[0], k);
        assert_eq!(n, 72);
        let ending = Shown {
            ending: true,
            ..Shown::default()
        };
        let l = ending.lines(Slot::Status, n).unwrap();
        assert!(l.len() <= STATUS_LINES, "{l:?}");
        assert_eq!(l.join(" "), ENDING);
        assert!(l[0].starts_with("input ended - saving"), "{l:?}");
        let line = "actor values (debug, the store's answer, not the game's HUD): level 1, health 100, action points 90, carry weight 210";
        let corner = Shown {
            objective: Some("Find the way out".into()),
            debug: Some(line.into()),
            ..Shown::default()
        };
        let l = corner.lines(Slot::Objective, n).unwrap();
        assert!(
            l.len() > OBJECTIVE_ROWS && l.len() <= 1 + DEBUG_LINES,
            "{l:?}"
        );
        assert!(l
            .iter()
            .all(|x| x.chars().count() <= n && !x.ends_with("...")));
        assert_eq!(l[0], "Find the way out");
        assert_eq!(l[1..].join(" "), line);
        for v in [
            "level 1",
            "health 100",
            "action points 90",
            "carry weight 210",
        ] {
            assert!(l[1..].join(" ").contains(v), "{v}: {l:?}");
        }
        // The status line lies below the taller corner.
        let one = (HEIGHT + 2 * MARGIN) as u32;
        let r = lines(&l, true).unwrap();
        let o = place_sized(Slot::Objective, size, k, r.size, l.len());
        let s = place_sized(Slot::Status, size, k, [40, one], l.len());
        let objective_bottom = o[1] - r.size[1] as f32 * k / 2.0;
        let status_top = s[1] + one as f32 * k / 2.0;
        assert!(objective_bottom > status_top, "{o:?} {s:?}");
        // With a corner of two lines or fewer the status line stays put.
        let kept = place_sized(Slot::Status, size, k, [40, one], OBJECTIVE_ROWS);
        assert_eq!(kept, place_sized(Slot::Status, size, k, [40, one], 1));
    }

    /// the objective's, at every window size.
    #[test]
    fn the_status_line_lies_below_a_long_objective() {
        let one = (HEIGHT + 2 * MARGIN) as u32;
        for size in [
            [1280.0, 720.0],
            [1920.0, 1080.0],
            [2560.0, 1440.0],
            [800.0, 600.0],
        ] {
            let k = scale(size[1]);
            let line = one as f32 * k;
            let n = columns(size[0], k) as u32;
            let wide = n * (WIDTH + GAP) as u32 + 2 * MARGIN as u32;
            let o = place_sized(Slot::Objective, size, k, [wide, one], 1);
            let s = place_sized(Slot::Status, size, k, [40, one], 1);
            // The objective's bottom edge above the status line's top edge.
            let objective_bottom = o[1] - line / 2.0;
            let status_top = s[1] + line / 2.0;
            assert!(objective_bottom > status_top, "{size:?} {o:?} {s:?}");
            // Still near the top.
            assert!(s[1] > size[1] / 2.0 - 5.0 * line, "{size:?}");
        }
    }

    #[test]
    fn a_moving_deck_under_the_walker_counts_down_to_the_end_of_its_motion() {
        let feet = [50.0, 50.0, 140.0];
        let (cue, kept) = platform_status(&[deck(true, None, Some(43.3))], feet, 10.0, None);
        assert_eq!(cue.as_deref(), Some("platform moving - ready in 34 s"));
        assert_eq!(kept, Some(43.3));
        // Far away (a box the walker is not near): nothing.
        let far = [150.0 + PLATFORM_NEAR + 1.0, 50.0, 0.0];
        assert_eq!(
            platform_status(&[deck(true, None, Some(43.3))], far, 10.0, None),
            (None, None)
        );
        // Stopped: "platform ready" for a few seconds after the kept end.
        let (cue, kept) = platform_status(&[deck(false, None, None)], feet, 44.0, Some(43.3));
        assert_eq!(cue.as_deref(), Some("platform ready"));
        assert_eq!(kept, Some(43.3));
        let late = 43.3 + PLATFORM_READY_SECONDS + 0.1;
        assert_eq!(
            platform_status(&[deck(false, None, None)], feet, late, Some(43.3)),
            (None, None)
        );
    }

    /// The 30th sessions (a): on the surface lift's upper deck the count
    /// ran while the deck stood (its first sequence holds the deck's pose,
    /// with noise in its keys). A deck that stands says when it sets off,
    /// when that is known, and nothing else; the count starts when it moves.
    #[test]
    fn a_standing_deck_under_the_walker_says_when_it_starts_not_that_it_moves() {
        let feet = [50.0, 50.0, 140.0];
        let (cue, kept) = platform_status(&[deck(false, Some(12.4), Some(31.0))], feet, 10.0, None);
        assert_eq!(cue.as_deref(), Some("platform starts in 3 s"));
        assert_eq!(kept, None);
        // Standing with no start known: nothing.
        assert_eq!(
            platform_status(&[deck(false, None, None)], feet, 10.0, None),
            (None, None)
        );
        // Then moving: the count to its own end.
        let (cue, _) = platform_status(&[deck(true, None, Some(31.0))], feet, 12.5, None);
        assert_eq!(cue.as_deref(), Some("platform moving - ready in 19 s"));
    }

    /// The 30th sessions (b): beside the exit ramp, on the fixed floor, the
    /// count ran for the ramp the person's activation set moving. And the
    /// 28th: platforms the person had nothing to do with. A platform none
    /// of whose parts carries the walker says nothing, moving or stopped.
    #[test]
    fn a_platform_not_under_the_walker_says_nothing() {
        let beside = |moving: bool, until: Option<f64>| PlatformNear {
            carries: false,
            ..deck(moving, None, until)
        };
        let feet = [150.0, 50.0, 0.0];
        assert_eq!(
            platform_status(&[beside(true, Some(43.3))], feet, 10.0, None),
            (None, None)
        );
        assert_eq!(
            platform_status(&[beside(false, None)], feet, 44.0, Some(43.3)).0,
            None
        );
        // Beside the walker's own deck, the other's later end is not
        // counted down to.
        let own = deck(true, None, Some(20.0));
        let (cue, kept) = platform_status(
            &[beside(true, Some(43.3)), own],
            [50.0, 50.0, 140.0],
            10.0,
            None,
        );
        assert_eq!(cue.as_deref(), Some("platform moving - ready in 10 s"));
        assert_eq!(kept, Some(20.0));
    }

    /// The 30th sessions (c): just after the load door that puts the walker
    /// on the rising surface deck, the count is the deck's own rise (it
    /// moves from its sequence's first key): it shows, and goes down.
    #[test]
    fn the_deck_a_load_door_puts_the_walker_on_counts_its_own_rise() {
        let feet = [50.0, 50.0, 140.0];
        let rising = deck(true, None, Some(1703.9));
        let (cue, kept) =
            platform_status(std::slice::from_ref(&rising), feet, 1692.5, Some(1692.1));
        assert_eq!(cue.as_deref(), Some("platform moving - ready in 12 s"));
        assert_eq!(kept, Some(1703.9));
        let (cue, _) = platform_status(&[rising], feet, 1698.0, kept);
        assert_eq!(cue.as_deref(), Some("platform moving - ready in 6 s"));
    }

    /// The 29th sessions: on the lower deck, settled under the walker
    /// while the run's scene held it, the cue counted down to the end of
    /// the deck's sequence, whose other parts still moved. The carrying
    /// part's own motion is all that counts.
    #[test]
    fn a_settled_deck_under_the_walker_counts_nothing_while_its_other_parts_move() {
        let feet = [50.0, 50.0, 140.0];
        let (cue, kept) = platform_status(&[deck(true, None, Some(43.3))], feet, 40.0, None);
        assert_eq!(cue.as_deref(), Some("platform moving - ready in 4 s"));
        assert_eq!(kept, Some(43.3));
        let (cue, _) = platform_status(&[deck(false, None, None)], feet, 46.7, Some(43.3));
        assert_eq!(cue.as_deref(), Some("platform ready"));
        assert_eq!(
            platform_status(&[deck(false, None, None)], feet, 50.0, Some(43.3)),
            (None, None)
        );
    }

    #[test]
    fn the_crosshair_is_a_plus_with_an_open_centre() {
        let r = crosshair(5);
        assert_eq!(r.size, [13, 13]);
        let px = |x: usize, y: usize| {
            let at = (y * 13 + x) * 4;
            r.rgba[at..at + 4].to_vec()
        };
        assert_eq!(px(6, 6)[3], 0, "the centre is open");
        assert_eq!(px(6, 2), [255, 255, 255, 255]);
        assert_eq!(px(2, 6), [255, 255, 255, 255]);
        assert_eq!(px(0, 0)[3], 0);
        assert_eq!(scale(720.0), 2.0);
        assert_eq!(scale(1440.0), 4.0);
        assert!(columns(1280.0, 2.0) >= 90);
        let p = place(Slot::Subtitle, [1280.0, 720.0], 2.0);
        assert!(p[1] < -300.0);
        // The objective in the top left corner.
        let o = place_sized(Slot::Objective, [1280.0, 720.0], 2.0, [100, 11], 1);
        assert!(o[0] < -500.0 && o[1] > 300.0, "{o:?}");
    }

    #[test]
    fn long_subtitles_wrap_to_three_lines_and_confirmations_take_the_prompt() {
        let w = wrap("one two three four five six seven", 10, 3);
        assert_eq!(w, ["one two", "three four", "five si..."]);
        assert_eq!(
            wrap("one two three four five six", 12, 2),
            ["one two", "three fou..."]
        );
        assert_eq!(wrap("short", 10, 3), ["short"]);
        assert_eq!(wrap("abcdefghijklmn", 6, 3), ["abcdef", "ghijkl", "mn"]);
        assert!(wrap("", 10, 3).is_empty());
        let s = Shown {
            prompt: Some("open DOOR".into()),
            confirm: Some("opened".into()),
            subtitle: Some("a b c d e f g h i j k l m n o p q r s t".into()),
            objective: Some("Leave the place".into()),
            ..Shown::default()
        };
        assert_eq!(s.text(Slot::Prompt, 80).unwrap(), "E  opened");
        let l = s.lines(Slot::Subtitle, 12).unwrap();
        assert_eq!(l.len(), 3);
        assert!(l[2].ends_with("..."));
        assert_eq!(s.text(Slot::Objective, 80).unwrap(), "Leave the place");
        let r = lines(&l, false).unwrap();
        assert_eq!(r.size[1] as usize, 2 * 2 + 3 * (7 + 2) - 2);
        let without = Shown { confirm: None, ..s };
        assert_eq!(without.text(Slot::Prompt, 80).unwrap(), "E  open DOOR");
    }

    /// The objective aid stands on the status line when nothing else
    /// holds it, and gives way to the held cue, a platform and loading.
    #[test]
    fn the_objective_aid_is_on_the_status_line_when_nothing_else_is() {
        let aid = Shown {
            objective_aim: Some("objective: 2400 units to the left".into()),
            ..Shown::default()
        };
        assert_eq!(
            aid.text(Slot::Status, 80).as_deref(),
            Some("objective: 2400 units to the left")
        );
        let held = Shown {
            platform: Some("blocked".into()),
            ..aid.clone()
        };
        assert_eq!(held.text(Slot::Status, 80).as_deref(), Some("blocked"));
        // A load keeps the way's last words, said as being updated (the
        // 35th session's town: the turn vanished behind a loading line).
        let loading = Shown {
            loading: true,
            ..aid.clone()
        };
        assert_eq!(
            loading.text(Slot::Status, 80).as_deref(),
            Some("objective: 2400 units to the left (updating)")
        );
        assert_eq!(Shown::default().text(Slot::Status, 80), None);
    }

    /// The 38th session's person read the slim post as a bollard: the
    /// stand-in faced within 400 units is named under the crosshair when
    /// nothing usable is in reach, the nearest of two, and not when it
    /// stands behind, too far, or when a prompt holds the slot.
    #[test]
    fn a_stand_in_faced_near_is_named_where_the_prompt_goes() {
        let s = [
            ([300.0, 0.0, 0.0], "Ann".to_string()),
            ([200.0, 20.0, 0.0], "Bo".to_string()),
            ([-100.0, 0.0, 0.0], "Cy".to_string()),
        ];
        let at = |h: f64| standin_near([0.0; 3], Some(h), &s);
        assert_eq!(at(0.0).as_deref(), Some("Bo (stand-in: no model drawn)"));
        assert_eq!(at(180.0).as_deref(), Some("Cy (stand-in: no model drawn)"));
        assert_eq!(at(90.0), None);
        assert_eq!(standin_near([-900.0, 0.0, 0.0], Some(0.0), &s[..1]), None);
        let shown = Shown {
            standin: at(0.0),
            ..Shown::default()
        };
        assert_eq!(
            shown.text(Slot::Prompt, 80).as_deref(),
            Some("Bo (stand-in: no model drawn)")
        );
        let prompted = Shown {
            prompt: Some("use Box".into()),
            ..shown
        };
        assert_eq!(
            prompted.text(Slot::Prompt, 80).as_deref(),
            Some("E  use Box")
        );
    }
}
