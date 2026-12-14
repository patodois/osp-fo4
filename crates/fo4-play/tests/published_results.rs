#![forbid(unsafe_code)]
//! Published measurements replayed against the engine's own rule code
//! (docs/published-replay.md).
//!
//! The measuring repository (`osp-f4se-measure`) publishes its results as
//! `results/*.json`: numbers, formulas, method and hashes. This test feeds
//! the measured inputs of each result to the engine function that
//! implements the rule the result backs and compares the engine's answer
//! with the measured output, exactly or within the tolerance the result or
//! its published decision rules state (named at each comparison). A
//! `supported` rule that stops reproducing its measurement fails here.
//!
//! `tests/published/` keeps a byte copy of each result that holds only
//! numbers, formulas, method and hashes (its SHA-256 checked against
//! `SOURCES.tsv`), and for the others only the numbers replayed
//! (`extracts.tsv`, each with its JSON pointer). `SOURCES.tsv` lists every
//! results file with how far it is replayed; the reasons are in
//! docs/published-replay.md, which a test here checks against it.

use fo4_scene::hypotheses::{self, Status};
use fo4_vm::avstore::{self, ActorValues, Holder, Role, Used};
use fo4_vm::damage::{self, Formula};
use fo4_vm::invstore;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/published")
}

/// One row of `SOURCES.tsv`.
#[derive(Debug, Clone)]
struct Source {
    file: String,
    sha256: String,
    earlier: Option<String>,
    kept: String,
    replay: String,
}

fn sources() -> Vec<Source> {
    let text = std::fs::read_to_string(dir().join("SOURCES.tsv")).unwrap();
    let mut out = Vec::new();
    for line in text.lines().map(|l| l.trim_end_matches('\r')) {
        if line.starts_with('#') || line.is_empty() || line.starts_with("file\t") {
            continue;
        }
        let c: Vec<&str> = line.split('\t').collect();
        assert_eq!(c.len(), 5, "SOURCES.tsv: five columns: {line}");
        out.push(Source {
            file: c[0].into(),
            sha256: c[1].into(),
            earlier: (c[2] != "-").then(|| c[2].to_string()),
            kept: c[3].into(),
            replay: c[4].into(),
        });
    }
    out
}

fn source(file: &str) -> Source {
    sources()
        .into_iter()
        .find(|s| s.file == file)
        .unwrap_or_else(|| panic!("{file} is not in SOURCES.tsv"))
}

/// A kept copy, its bytes checked against the published SHA-256 first.
fn copy(file: &str) -> Value {
    let s = source(file);
    assert_eq!(s.kept, "copy", "{file} is not kept as a copy");
    let bytes = std::fs::read(dir().join(file)).unwrap();
    assert_eq!(
        fo4_core::digest_bytes(&bytes),
        s.sha256,
        "{file}: the copy differs from the published file"
    );
    serde_json::from_slice(&bytes).unwrap()
}

/// The numbers of `extracts.tsv`, by file and JSON pointer.
fn extracts() -> BTreeMap<(String, String), f64> {
    let text = std::fs::read_to_string(dir().join("extracts.tsv")).unwrap();
    let mut out = BTreeMap::new();
    for line in text.lines().map(|l| l.trim_end_matches('\r')) {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let c: Vec<&str> = line.split('\t').collect();
        assert_eq!(c.len(), 3, "extracts.tsv: three columns: {line}");
        let v: f64 = c[2]
            .parse()
            .unwrap_or_else(|_| panic!("not a number: {line}"));
        let old = out.insert((c[0].to_string(), c[1].to_string()), v);
        assert!(old.is_none(), "extracts.tsv: a pointer twice: {line}");
    }
    out
}

/// The extracted number of `file` at `pointer`.
struct Extract {
    file: &'static str,
    all: BTreeMap<(String, String), f64>,
}
impl Extract {
    fn new(file: &'static str) -> Self {
        assert_eq!(
            source(file).kept,
            "extract",
            "{file} is not kept as an extract"
        );
        Extract {
            file,
            all: extracts(),
        }
    }
    fn x(&self, pointer: &str) -> f64 {
        *self
            .all
            .get(&(self.file.to_string(), pointer.to_string()))
            .unwrap_or_else(|| panic!("{}: no extract at {pointer}", self.file))
    }
}

fn num(v: &Value, pointer: &str) -> f64 {
    v.pointer(pointer)
        .and_then(Value::as_f64)
        .unwrap_or_else(|| panic!("no number at {pointer}"))
}

/// The engine's answer against a measured number, within `tolerance`.
fn close(what: &str, engine: f64, measured: f64, tolerance: f64) {
    assert!(
        (engine - measured).abs() <= tolerance,
        "{what}: the engine gives {engine}, the measurement {measured} (tolerance {tolerance})"
    );
}

/// The registry rows a replay backs, at the status the replay was written
/// for: a row that changes status wants its replay read again.
fn rows(expected: &[(&str, Status)]) {
    for (name, status) in expected {
        assert_eq!(
            hypotheses::status(name),
            Some(*status),
            "{name}: its status in spec/hypotheses.tsv"
        );
    }
}

/// A synthetic plugin's bytes as a source.
struct Owned(Vec<u8>);
impl fo4_core::ReadAt for Owned {
    fn name(&self) -> &str {
        "published.esm"
    }
    fn len(&self) -> u64 {
        self.0.len() as u64
    }
    fn read_exact_at(&self, o: u64, out: &mut [u8]) -> fo4_core::Result<()> {
        fo4_core::SliceSource {
            name: self.name(),
            bytes: &self.0,
        }
        .read_exact_at(o, out)
    }
}

/// A store the replays that need none of its records can pass: one
/// synthetic master with a header and no records.
fn empty_store() -> fo4_plugin::typed::Store {
    let mut hedr = Vec::new();
    hedr.extend(1.0f32.to_le_bytes());
    hedr.extend(0u32.to_le_bytes());
    hedr.extend(0x800u32.to_le_bytes());
    let mut sub = b"HEDR".to_vec();
    sub.extend((hedr.len() as u16).to_le_bytes());
    sub.extend(&hedr);
    let mut r = b"TES4".to_vec();
    r.extend((sub.len() as u32).to_le_bytes());
    r.extend(fo4_plugin::MASTER.to_le_bytes());
    r.extend([0u8; 12]);
    r.extend(&sub);
    let sources: Vec<(String, Box<dyn fo4_core::ReadAt>)> =
        vec![("published.esm".into(), Box::new(Owned(r)))];
    fo4_plugin::typed::Store::from_sources(
        fo4_core::Game::Fallout4,
        sources,
        fo4_core::Limits::default(),
        &fo4_core::Budget::new(8 << 20),
    )
    .unwrap()
}

const MAX: u64 = 1 << 24;

#[test]
fn the_manifest_lists_every_published_result_and_each_copy_is_unchanged() {
    let s = sources();
    assert_eq!(
        s.len(),
        36,
        "the twelve results files published at 5033d95, CF1's to CF10's, CF12's to CF18's, CF13's part E, CF14's versions 3 and 5, CF19's version 2, CF20's part W, CF22's and TP3's (test profile)"
    );
    let ex = extracts();
    for r in &s {
        assert!(
            ["copy", "extract", "none"].contains(&r.kept.as_str()),
            "{r:?}"
        );
        assert!(
            ["full", "partial", "none"].contains(&r.replay.as_str()),
            "{r:?}"
        );
        assert_eq!(r.sha256.len(), 64, "{r:?}");
        let copied = dir().join(&r.file).exists();
        assert_eq!(copied, r.kept == "copy", "{}: copy on disk", r.file);
        if copied {
            let bytes = std::fs::read(dir().join(&r.file)).unwrap();
            assert_eq!(
                fo4_core::digest_bytes(&bytes),
                r.sha256,
                "{}: the copy differs from the published file",
                r.file
            );
        }
        let extracted = ex.keys().any(|(f, _)| f == &r.file);
        assert_eq!(extracted, r.kept == "extract", "{}: extracts", r.file);
        assert_eq!(r.kept == "none", r.replay == "none", "{r:?}");
    }
    for (f, _) in ex.keys() {
        assert!(s.iter().any(|r| &r.file == f), "{f}: extracted, not listed");
    }
    for e in std::fs::read_dir(dir()).unwrap() {
        let name = e.unwrap().file_name().into_string().unwrap();
        if name.ends_with(".json") {
            assert!(
                s.iter().any(|r| r.file == name && r.kept == "copy"),
                "{name}: a JSON file here that is not a listed copy"
            );
        }
    }
}

#[test]
fn the_registry_cites_the_published_files_by_their_hashes() {
    let s = sources();
    let reg = hypotheses::REGISTRY;
    // Every results file the registry names is listed.
    let mut at = 0;
    while let Some(i) = reg[at..].find("results/") {
        let start = at + i + "results/".len();
        let rest = &reg[start..];
        if let Some(end) = rest.find(".json") {
            let name = &rest[..end + ".json".len()];
            if !name.contains(char::is_whitespace) && name.len() < 64 {
                assert!(
                    s.iter().any(|r| r.file == name),
                    "the registry names {name}, which SOURCES.tsv does not list"
                );
            }
        }
        at = start;
    }
    // Every hash it cites for one is the published one or a listed earlier one.
    for r in &s {
        let needle = format!("{}, sha256 ", r.file);
        let mut at = 0;
        while let Some(i) = reg[at..].find(&needle) {
            let h = &reg[at + i + needle.len()..][..64];
            assert!(
                h == r.sha256 || r.earlier.as_deref() == Some(h),
                "{}: the registry cites {h}",
                r.file
            );
            at += i + needle.len();
        }
    }
}

#[test]
fn the_replay_page_matches_the_manifest() {
    let page = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/published-replay.md"),
    )
    .unwrap();
    for r in sources() {
        let head = format!("| `{}` |", r.file);
        let line = page
            .lines()
            .find(|l| l.starts_with(&head))
            .unwrap_or_else(|| panic!("docs/published-replay.md has no row for {}", r.file));
        let c: Vec<&str> = line.split('|').map(str::trim).collect();
        assert_eq!(c[2], r.kept, "{}: kept", r.file);
        assert_eq!(c[3], r.replay, "{}: replay", r.file);
    }
}

/// E1: the three formulas (`avstore::e1`) against the published least
/// squares fit over the levels and attributes E1 covered, within the fit's
/// own largest residual.
#[test]
fn e1_maxima_replay_the_published_fit() {
    rows(&[
        ("av_player_max_health_e1_v1", Status::Supported),
        ("av_player_max_action_points_e1_v1", Status::Supported),
        ("av_player_max_carry_weight_e1_v1", Status::Supported),
    ]);
    let v = copy("e1-windows-2026-12-05.json");
    assert_eq!(v["accepted_measurement"], Value::Bool(true));
    for (model, attribute, role) in [
        ("health", "endurance", Role::Health),
        ("action_points", "agility", Role::ActionPoints),
        ("carry_weight", "strength", Role::CarryWeight),
    ] {
        let m = &v["models"][model];
        assert_eq!(m["identified"], Value::Bool(true), "{model}");
        assert_eq!(m["attribute"], Value::String(attribute.into()), "{model}");
        let t = |k: &str| num(m, &format!("/fit_terms/{k}"));
        let c = [
            t("intercept"),
            t("level_minus_one"),
            t("attribute_minus_one"),
            t("level_minus_one*attribute_minus_one"),
        ];
        let residual = num(m, "/max_abs_residual");
        let mut n = 0;
        for l in avstore::E1_LEVELS {
            for x in 1..=10 {
                let (l1, x1) = (f64::from(l - 1), f64::from(x - 1));
                let fit = c[0] + c[1] * l1 + c[2] * x1 + c[3] * l1 * x1;
                let engine = avstore::e1(role, f64::from(l), f64::from(x)).unwrap();
                close(&format!("E1 {model} L {l} X {x}"), engine, fit, residual);
                n += 1;
            }
        }
        assert_eq!(n, 500);
    }
}

/// E2: the settings the engine holds are the ones read in the run, and the
/// loss formula (`Formula::E2`) from the calibrated D gives the published
/// prediction and the smallest repeated loss at each resistance, within
/// the residuals the result states (results/README.md: under 5e-6).
#[test]
fn e2_losses_replay_the_published_resistances() {
    rows(&[("damage_physical_e2_v1", Status::Supported)]);
    let v = copy("e2-windows-2026-12-05.json");
    let m = &v["models"]["damage_after_resistance"];
    let s = &m["settings"];
    // The game holds these as f32 and the file writes them widened; the
    // JSON reader may land a unit in the last place off the f64, so they are
    // compared as the f32 they are, and the engine's must be exactly one.
    let f32_of = |engine: f64, published: f64, what: &str| {
        assert_eq!(engine, f64::from(engine as f32), "{what}: not an f32");
        assert_eq!(engine as f32, published as f32, "{what}");
    };
    f32_of(
        damage::E2_FACTOR,
        num(s, "/physical_damage_factor_f"),
        "factor",
    );
    f32_of(
        damage::E2_EXPONENT,
        num(s, "/armour_reduction_exponent_e"),
        "exponent",
    );
    f32_of(damage::E2_MIN, num(s, "/min_reduction"), "minimum");
    f32_of(damage::E2_MAX, num(s, "/max_reduction"), "maximum");
    f32_of(damage::E2_D, num(m, "/calibrated_D"), "D");
    let d = damage::E2_D;
    let points = m["per_resistance"].as_array().unwrap();
    assert_eq!(points.len(), 4);
    for p in points {
        let r = num(p, "/resistance");
        let observed = num(p, "/smallest_repeated_loss");
        let engine = Formula::E2.loss(d, r).unwrap().0;
        assert_eq!(damage::within_e2(false, true, d, r), Ok(()), "R {r}");
        if r == 0.0 {
            f32_of(d, observed, "the loss at R 0");
            assert_eq!(engine, d);
            continue;
        }
        let predicted = num(p, "/predicted_from_zero_resistance");
        // The same formula and settings: only the last bits of pow may differ.
        close(
            &format!("E2 prediction R {r}"),
            engine,
            predicted,
            1e-12 * predicted,
        );
        close(&format!("E2 loss R {r}"), engine, observed, 5e-6);
    }
}

/// AV1 part A and B: the XP each level needs (`avstore::xp_total`), exact
/// at every level from 1 to 101 (level 0 is reported, not judged).
#[test]
fn av1_xp_curve_replays_every_level() {
    rows(&[("av_xp_level_curve_v1", Status::Supported)]);
    let v = copy("av1-windows-2026-12-05.json");
    for part in ["A", "B"] {
        let c = &v["models"][part]["xp_curve"];
        assert_eq!(c["verdict"], Value::String("confirmed".into()));
        assert_eq!(num(c, "/settings/xp_base"), 200.0);
        assert_eq!(num(c, "/settings/xp_bump"), 75.0);
        for l in avstore::XP_LEVELS {
            let measured = num(c, &format!("/total_xp_by_level/{l}"));
            assert_eq!(
                avstore::xp_total(l),
                measured,
                "AV1 part {part}: XP for level {l}"
            );
        }
    }
}

/// AV1: the level a running XP total gives (`avstore::level_for_xp`) at
/// each console step, exact.
#[test]
fn av1_xp_given_replays_every_step() {
    rows(&[("av_xp_level_curve_v1", Status::Supported)]);
    let v = copy("av1-windows-2026-12-05.json");
    let c = &v["models"]["A"]["xp_console"];
    let start = num(c, "/start_experience");
    let steps = c["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 10);
    for s in steps {
        let xp = num(s, "/experience");
        assert_eq!(xp, start + num(s, "/total_given"), "a running total");
        let level = num(s, "/level");
        assert_eq!(
            f64::from(avstore::level_for_xp(xp).unwrap()),
            level,
            "AV1: the level at {xp} XP"
        );
    }
}

/// AV1: the XP a script reward gives (`avstore::reward_xp`) against the
/// gain read, within AV1's 0.001 (docs/av1.md, Decision rules).
#[test]
fn av1_rewards_replay_every_gain() {
    rows(&[("av_reward_xp_av1_v1", Status::Supported)]);
    let v = copy("av1-windows-2026-12-05.json");
    let r = &v["models"]["A"]["xp_reward"];
    assert_eq!(num(r, "/settings/mod_base"), 1.0);
    let steps = r["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 8);
    for s in steps {
        let (n, direct, i) = (
            num(s, "/amount"),
            num(s, "/direct") == 1.0,
            num(s, "/intelligence"),
        );
        let engine = avstore::reward_xp(n, direct, i);
        close(
            &format!("AV1 reward {n} direct {direct} I {i}"),
            engine,
            num(s, "/gain"),
            0.001,
        );
    }
}

/// AV1 part B: the player's maxima after `setlevel` (`avstore::e1`) on
/// both read-outs, within AV1's 0.01 (rule 2). Levels 75 and 100 lie
/// beyond E1's points and back the outside rule, which CF13 confirmed.
#[test]
fn av1_derived_maxima_replay_every_level() {
    rows(&[
        ("av_player_max_health_e1_v1", Status::Supported),
        ("av_player_max_action_points_e1_v1", Status::Supported),
        ("av_player_max_carry_weight_e1_v1", Status::Supported),
        ("av_player_derived_outside_e1_v1", Status::Supported),
    ]);
    let v = copy("av1-windows-2026-12-05.json");
    let d = &v["models"]["B"]["derived"];
    let (mut within, mut beyond) = (0.0, 0.0);
    for p in d["points"].as_array().unwrap() {
        let l = num(p, "/level");
        for (key, attribute, role) in [
            ("health", "endurance", Role::Health),
            ("action_points", "agility", Role::ActionPoints),
            ("carry_weight", "strength", Role::CarryWeight),
        ] {
            let x = num(p, &format!("/attributes/{attribute}"));
            let engine = avstore::e1(role, l, x).unwrap();
            for read in ["snapshot_maximum", "probe_maximum"] {
                close(
                    &format!("AV1 {key} {read} L {l}"),
                    engine,
                    num(p, &format!("/{key}/{read}")),
                    0.01,
                );
            }
            if l <= 50.0 {
                within += 1.0;
            } else {
                beyond += 1.0;
            }
        }
    }
    assert_eq!(within, num(d, "/snapshot_within/judged"));
    assert_eq!(beyond, num(d, "/snapshot_beyond/judged"));
}

/// AV1: each set, damage, restore and modify step replayed on the store's
/// layers (`ActorValues`), starting from the first read of each actor and
/// value; value, base and maximum (base plus modifier) before and after
/// every step within AV1's 0.001.
#[test]
fn av1_value_changes_replay_every_step() {
    rows(&[("av_value_layers_av1_v1", Status::Supported)]);
    let v = copy("av1-windows-2026-12-05.json");
    let steps = v["models"]["A"]["changes"]["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 32);
    let store = empty_store();
    let mut stores: BTreeMap<(String, String), ActorValues> = BTreeMap::new();
    let mut replayed = 0;
    for s in steps {
        let actor = s["actor"].as_str().unwrap().to_string();
        let av = s["av"].as_str().unwrap().to_string();
        let who = if actor == "player" {
            Holder::Player
        } else {
            Holder::of_key("published.esm:000800").unwrap()
        };
        let read = |a: &mut ActorValues, used: &mut Used| {
            let value = a.value(&store, MAX, &who, &av, used).unwrap();
            let base = a.base_value(&store, MAX, &who, &av, used).unwrap();
            let max = base + a.modifier_of(&who, &av);
            (f64::from(value), f64::from(base), f64::from(max))
        };
        let a = stores
            .entry((actor.clone(), av.clone()))
            .or_insert_with(|| {
                let mut a = ActorValues::default();
                a.on = true;
                let (value, base, max) = (
                    num(s, "/before/value") as f32,
                    num(s, "/before/base") as f32,
                    num(s, "/before/maximum") as f32,
                );
                a.set_base(&who, &av, base);
                if max != base {
                    a.modify(&who, &av, max - base);
                }
                if value != max {
                    a.damage(&who, &av, max - value);
                }
                a
            });
        let mut used = Used::new();
        let what = format!("AV1 {actor} {av} {}", s["op"]);
        let got = read(a, &mut used);
        close(
            &format!("{what} before value"),
            got.0,
            num(s, "/before/value"),
            0.001,
        );
        close(
            &format!("{what} before base"),
            got.1,
            num(s, "/before/base"),
            0.001,
        );
        close(
            &format!("{what} before maximum"),
            got.2,
            num(s, "/before/maximum"),
            0.001,
        );
        let x = num(s, "/amount") as f32;
        match s["op"].as_str().unwrap() {
            "set" => a.set_base(&who, &av, x),
            "damage" => a.damage(&who, &av, x),
            "restore" => a.restore(&who, &av, x),
            "mod" => a.modify(&who, &av, x),
            other => panic!("an operation AV1 does not name: {other}"),
        }
        let got = read(a, &mut used);
        close(
            &format!("{what} after value"),
            got.0,
            num(s, "/after/value"),
            0.001,
        );
        close(
            &format!("{what} after base"),
            got.1,
            num(s, "/after/base"),
            0.001,
        );
        close(
            &format!("{what} after maximum"),
            got.2,
            num(s, "/after/maximum"),
            0.001,
        );
        assert!(used.contains("av_value_layers_av1_v1"), "{what}");
        replayed += 1;
    }
    assert_eq!(replayed, 32);
}

/// DM1 part A: a melee hit's D from the weapon's base (`damage::melee_d`)
/// and its loss (`Formula::E2`) at each resistance, within DM1's decision
/// rules (docs/dm1.md): 0.005 on E2's one-hit reading (rule 1, power hits
/// held to the same), 1 % on D over the base (rule 2), 0.5 % outside E2's
/// resistances and at the worn ratings' sum (rules 3 and 6).
#[test]
fn dm1_hits_replay_d_the_formula_its_bounds_and_armour() {
    rows(&[
        ("damage_physical_e2_v1", Status::Supported),
        ("damage_melee_weapon_dm1_v1", Status::Supported),
        ("damage_physical_formula_dm1_v1", Status::Supported),
        ("damage_armour_rating_dm1_v1", Status::Supported),
    ]);
    let e = Extract::new("dm1-windows-2026-12-06.json");
    assert!(damage::dm1_settings(&Formula::E2));
    let base = e.x("/models/A/rows/2_weapons/weapons/0/base_damage") as u16;
    // Rule 1: E2's weapon, plain and power hits.
    for i in 0..4 {
        let p = |k: &str| e.x(&format!("/models/A/rows/1_e2_one_hit/points/{i}/{k}"));
        let r = p("r");
        for (power, key) in [(false, "d"), (true, "power_loss")] {
            let d = damage::melee_d(base, power);
            assert_eq!(damage::within_dm1(false, true, d, r), Ok(()), "R {r}");
            let engine = Formula::E2.loss(d, r).unwrap().0;
            close(&format!("DM1 rule 1 {key} R {r}"), engine, p(key), 0.005);
        }
    }
    // Rule 2: D over the record's base damage, three weapons.
    for i in 0..3 {
        let p = |k: &str| e.x(&format!("/models/A/rows/2_weapons/weapons/{i}/{k}"));
        let b = p("base_damage") as u16;
        for (power, key) in [(false, "d"), (true, "power_loss")] {
            let measured = p(key);
            close(
                &format!("DM1 rule 2 base {b} {key}"),
                damage::melee_d(b, power),
                measured,
                0.01 * measured,
            );
        }
    }
    // Rule 3: the bounded formula from D at R 0.
    let d = e.x("/models/A/rows/3_outside_e2/d");
    for i in 0..6 {
        let p = |k: &str| e.x(&format!("/models/A/rows/3_outside_e2/points/{i}/{k}"));
        let r = p("r");
        assert_eq!(damage::within_dm1(false, true, d, r), Ok(()), "R {r}");
        let measured = p("loss");
        let engine = Formula::E2.loss(d, r).unwrap().0;
        close(
            &format!("DM1 rule 3 R {r}"),
            engine,
            measured,
            0.005 * measured,
        );
    }
    // Rule 6: the loss at the resistance the engine gives, the actor value
    // read without armour plus the ratings worn.
    let naked = e.x("/models/A/rows/6_armour/naked_dr");
    close(
        "DM1 rule 6 without armour",
        Formula::E2.loss(d, naked).unwrap().0,
        e.x("/models/A/rows/6_armour/naked_loss"),
        0.005 * d,
    );
    for i in 0..2 {
        let p = |k: &str| e.x(&format!("/models/A/rows/6_armour/rows/{i}/{k}"));
        let r = naked + p("rating_sum");
        let measured = p("loss");
        let engine = Formula::E2.loss(d, r).unwrap().0;
        close(
            &format!("DM1 rule 6 R {r}"),
            engine,
            measured,
            0.005 * measured,
        );
    }
}

/// DM1 part B: an actor's action points and carry weight from its listed
/// sum and its attribute (`avstore::npc_derived_dm1`), within DM1's 0.01
/// (rule 7).
#[test]
fn dm1_actor_action_points_and_carry_weight_replay_six_actors() {
    rows(&[
        ("av_npc_action_points_dm1_v1", Status::Supported),
        ("av_npc_carry_weight_dm1_v1", Status::Supported),
    ]);
    let e = Extract::new("dm1-windows-2026-12-06.json");
    for i in 0..6 {
        let p = |k: &str| e.x(&format!("/models/B/rows/7_npc_values/rows/{i}/{k}")) as f32;
        for (role, key, attribute) in [
            (Role::ActionPoints, "ap", "agility"),
            (Role::CarryWeight, "cw", "strength"),
        ] {
            let engine = avstore::npc_derived_dm1(
                role,
                p(&format!("listed/{key}")),
                p(&format!("attributes/{attribute}")),
            )
            .unwrap();
            close(
                &format!("DM1 rule 7 actor {i} {key}"),
                f64::from(engine),
                f64::from(p(&format!("read/{key}"))),
                0.01,
            );
        }
    }
}

/// IT1 part B: over-encumbered when the carried weight is greater than the
/// carry weight (`invstore::over_encumbered`), exact at the three states
/// on both reads; the walk the controller is asked for then
/// (`fo4_play::walker::over_encumbered_input` times the walk speed), within
/// the published figure's last decimal (92.5, results/README.md).
#[test]
fn it1_over_encumbrance_replays_the_three_states() {
    rows(&[("inventory_over_encumbered_it1_v1", Status::Supported)]);
    let e = Extract::new("it1-windows-2026-12-05.json");
    for i in 0..3 {
        for read in ["after", "later"] {
            let p = |k: &str| e.x(&format!("/models/B/encumbrance/states/{i}/{read}/{k}"));
            assert_eq!(
                invstore::over_encumbered(p("weight"), p("carry")),
                p("over") == 1.0,
                "IT1 state {i} {read}: weight {} carry {}",
                p("weight"),
                p("carry")
            );
        }
    }
    let walk = fo4_walk::Params::PROVISIONAL.walk_speed;
    let input = fo4_play::walker::over_encumbered_input(
        fo4_walk::Input {
            forward: 1.0,
            right: 0.0,
            heading: 0.0,
            run: true,
            sneak: false,
        },
        walk,
    );
    assert!(!input.run);
    close(
        "IT1 over-encumbered speed",
        input.forward.hypot(input.right) * walk,
        e.x("/models/B/encumbrance/states/2/speed/speed_units_per_s"),
        0.05,
    );
}

/// EF1 part A: the player's health under rads at a maximum of 1000 (the
/// store's value with `rads_cut`), within EF1's 2 on health (docs/ef1.md).
/// The damage of the hurt cases is the maximum less the file's no-cut
/// prediction (the run's damage, as the file states it).
#[test]
fn ef1_rads_cut_replays_the_five_cases() {
    rows(&[("effect_rads_cut_max_health_v1", Status::Supported)]);
    let e = Extract::new("ef1-windows-2026-12-06.json");
    let store = empty_store();
    for case in [
        "rads_100_full",
        "rads_100_hurt",
        "rads_500_full",
        "rads_500_hurt",
        "rads_back",
    ] {
        let p = |k: &str| {
            e.x(&format!(
                "/models/A/rules/effect_rads_cut_max_health_v1/cases/{case}/{k}"
            ))
        };
        let mut a = ActorValues::default();
        a.on = true;
        a.rads_cut = true;
        a.roles.insert(Role::Health, "health".into());
        a.roles.insert(Role::Rads, "rads".into());
        let who = Holder::Player;
        let max = p("first_full");
        a.set_base(&who, "health", max as f32);
        let damage = max - p("predictions/no_cut");
        if damage != 0.0 {
            a.damage(&who, "health", damage as f32);
        }
        a.set_base(&who, "rads", p("rads") as f32);
        let mut used = Used::new();
        let engine = a.value(&store, MAX, &who, "health", &mut used).unwrap();
        close(&format!("EF1 {case}"), f64::from(engine), p("health"), 2.0);
    }
}

/// PK1 part B: a hit whose D a perk's entry changed loses the formula's
/// loss of that D at the resistance (`Formula::E2`); D is the same case's
/// loss read at R 0, the resistance 50 (docs/pk1.md, rule 6); within PK1's
/// 0.5 % of the prediction, at least 0.011.
#[test]
fn pk1_damage_before_the_resistance_replays_three_cases() {
    rows(&[
        (
            "perk_damage_taken_before_resistance_pk1_v1",
            Status::Supported,
        ),
        ("perk_damage_dealt_before_resistance_v1", Status::Supported),
    ]);
    let e = Extract::new("pk1-windows-2026-12-06.json");
    let r = 50.0;
    for (at_zero, at_r) in [
        (
            "perk_fn_3_multiply_v1/cases/B:taken_mul_r0",
            "perk_damage_taken_after_loss_v1/cases/B:taken_mul_r50",
        ),
        (
            "perk_fn_1_set_v1/cases/B:taken_set_r0",
            "perk_damage_taken_after_loss_v1/cases/B:taken_set_r50",
        ),
        (
            "perk_run_actors_v1/cases/B:placed_r0",
            "perk_damage_dealt_before_resistance_v1/cases/B:placed_r50",
        ),
    ] {
        let d = e.x(&format!("/models/rules/{at_zero}/observed"));
        let engine = Formula::E2.loss(d, r).unwrap().0;
        close(
            &format!("PK1 D {d} R {r}"),
            engine,
            e.x(&format!("/models/rules/{at_r}/observed")),
            (0.005 * engine).max(0.011),
        );
    }
}

/// CF1 part B: the player's energy shots at an energy resistance R lose the
/// same weapon's loss at 0 in the same run times `Formula::E2`'s multiplier
/// at its typed amount T (`loss(T, R) / T`), the physical resistance not
/// counted (the two controls), within the pre-registered 0.5 %.
#[test]
fn cf1_energy_losses_replay_ten_points() {
    rows(&[("damage_typed_energy_dm1_v1", Status::Supported)]);
    let e = Extract::new("cf1-windows-2026-12-12.json");
    let b = "/models/B/rules/damage_typed_energy_dm1_v1";
    for (i, weapon) in (0..10).map(|i| (i, if i < 7 { "energy" } else { "energy_alt" })) {
        let t = e.x(&format!("{b}/weapons/{weapon}/typed_damage"));
        let at_zero = e.x(&format!("{b}/weapons/{weapon}/reference_classes/0/loss"));
        let r = e.x(&format!("{b}/points/{i}/er"));
        let engine = at_zero * Formula::E2.loss(t, r).unwrap().0 / t;
        close(
            &format!(
                "CF1 {weapon} R {r} physical {}",
                e.x(&format!("{b}/points/{i}/dr"))
            ),
            engine,
            e.x(&format!("{b}/points/{i}/classes/0/loss")),
            0.005 * engine,
        );
    }
}

/// The copies and extracts against a checkout of the measuring repository:
/// `OSP_F4SE_MEASURE_RESULTS` names its `results` directory.
#[test]
#[ignore = "needs a checkout of osp-f4se-measure (OSP_F4SE_MEASURE_RESULTS=.../results)"]
fn extracts_match_their_published_sources() {
    let root = PathBuf::from(
        std::env::var_os("OSP_F4SE_MEASURE_RESULTS")
            .expect("OSP_F4SE_MEASURE_RESULTS names the results directory"),
    );
    let ex = extracts();
    for r in sources() {
        let bytes = std::fs::read(root.join(&r.file)).unwrap();
        assert_eq!(fo4_core::digest_bytes(&bytes), r.sha256, "{}", r.file);
        if r.kept == "copy" {
            assert_eq!(std::fs::read(dir().join(&r.file)).unwrap(), bytes);
        }
        let v: Value = serde_json::from_slice(&bytes).unwrap();
        for ((f, pointer), x) in &ex {
            if f != &r.file {
                continue;
            }
            let y = num(&v, pointer);
            // Two decimal parsers: equal, or one unit in the last place apart.
            assert!(
                *x == y || (x - y).abs() <= f64::EPSILON * x.abs().max(y.abs()),
                "{f} {pointer}: extract {x}, source {y}"
            );
        }
    }
}

/// CF3: under the measured preset the walker's speeds and eye height
/// (`fo4_walk::Params::measured`) against the confirmation's judged reads,
/// within its pre-registered tolerances (3 % a key set, 1.25 % pooled, 0.05
/// on the eye); the frustum's 15 and 12000 are the reference frame's. The
/// default walker keeps the placeholders (not replayed: they are pending).
#[test]
fn cf3_measured_walk_replays_the_confirmation() {
    rows(&[
        ("walk_speed_walk_movt_m1_v1", Status::Supported),
        ("walk_speed_run_movt_m1_v1", Status::Supported),
        ("walk_eye_height_m1_v1", Status::Supported),
        ("camera_frustum_near_far_m1_v1", Status::Supported),
    ]);
    let v = copy("cf3-windows-2026-12-13.json");
    assert_eq!(v["accepted_measurement"], Value::Bool(true));
    let p = fo4_walk::Params::PROVISIONAL.measured(hypotheses::status);
    for (gait, engine) in [("walk", p.walk_speed), ("run", p.run_speed)] {
        let g = &v["models"]["speeds"][gait];
        assert_eq!(g["verdict"], Value::String("confirmed".into()), "{gait}");
        close(
            &format!("CF3 {gait} pooled"),
            engine,
            num(g, "/pooled_speed"),
            0.0125 * engine,
        );
        let keys = g["per_key_set"].as_object().unwrap();
        assert_eq!(keys.len(), 4, "{gait}");
        for (k, d) in keys {
            close(
                &format!("CF3 {gait} {k}"),
                engine,
                num(d, "/speed"),
                0.03 * engine,
            );
        }
    }
    let dumps = v["models"]["camera_dumps"].as_object().unwrap();
    let mut judged = 0;
    for (name, d) in dumps {
        if d["judged"] != Value::Bool(true) {
            continue;
        }
        judged += 1;
        close(
            &format!("CF3 eye {name}"),
            p.eye_height,
            num(d, "/height"),
            0.05,
        );
        close(
            &format!("CF3 near {name}"),
            fo4_scene::camera::REFERENCE_NEAR,
            num(d, "/near"),
            0.001,
        );
        close(
            &format!("CF3 far {name}"),
            fo4_scene::camera::REFERENCE_FAR,
            num(d, "/far"),
            0.5,
        );
    }
    assert_eq!(judged, 5);
}

/// CF5 part B (`results/cf5-windows-2026-12-13.json`): the walker's measured
/// sneaking (`fo4_walk::Params::measured`, `walk_sneak_speed_cf3_v1`) against
/// each key's speed (3 %) and the pooled speed (1.25 %) of both gaits and the
/// eye at the three sneaking dumps (0.05); the measured walk and run speeds
/// against each diagonal pair and the pooled speed, the controller giving two
/// keys one key's speed (`walk_diagonal_one_key_speed_cf3_v1`).
#[test]
fn cf5_measured_sneak_and_diagonal_replay_the_confirmation() {
    rows(&[
        ("walk_sneak_speed_cf3_v1", Status::Supported),
        ("walk_diagonal_one_key_speed_cf3_v1", Status::Supported),
        ("walk_speed_walk_movt_m1_v1", Status::Supported),
        ("walk_speed_run_movt_m1_v1", Status::Supported),
    ]);
    let v = copy("cf5-windows-2026-12-13.json");
    assert_eq!(v["accepted_measurement"], Value::Bool(true));
    let p = fo4_walk::Params::PROVISIONAL.measured(hypotheses::status);
    let s = p.sneak.expect("sneaking under the measured parameters");
    let r = &v["models"]["B"]["rules"];
    for (rule, gait, engine, keys) in [
        ("sneak", "run", s.run_speed, 4),
        ("sneak", "walk", s.walk_speed, 4),
        ("diagonal", "run", p.run_speed, 3),
        ("diagonal", "walk", p.walk_speed, 3),
    ] {
        let g = &r[rule][gait];
        assert_eq!(
            g["verdict"],
            Value::String("confirmed".into()),
            "{rule} {gait}"
        );
        close(
            &format!("CF5 {rule} {gait} pooled"),
            engine,
            num(g, "/pooled_speed"),
            0.0125 * engine,
        );
        let sets = g["per_key_set"].as_object().unwrap();
        assert_eq!(sets.len(), keys, "{rule} {gait}");
        for (k, d) in sets {
            close(
                &format!("CF5 {rule} {gait} {k}"),
                engine,
                num(d, "/speed"),
                0.03 * engine,
            );
        }
    }
    let mut judged = 0;
    for (name, d) in v["models"]["B"]["camera_dumps"].as_object().unwrap() {
        if d["sneaking"] != Value::Bool(true) {
            continue;
        }
        judged += 1;
        close(
            &format!("CF5 sneaking eye {name}"),
            s.eye_height,
            num(d, "/height"),
            0.05,
        );
    }
    assert_eq!(judged, 3);
}
