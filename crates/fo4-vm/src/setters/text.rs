//! The setters of a [`Table`] whose quest and stage are constants (all
//! [`Table::of_stage`] can give), as lines of text and back: how a table
//! built in another process (the play window's rows' process, since W2f)
//! reaches the run that needs it, the same setters in the same order.
use super::{Need, On, Resolved, ScenePoint, Setter, Table};
use fo4_plugin::FormKey;
use std::fmt::Write as _;

/// The first word of each line [`const_setters_text`] writes.
const LINE: &str = "setter";

/// Tabs, line ends and backslashes escaped, so a field stays one field.
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

/// [`esc`] read back.
fn unesc(s: &str) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        out.push(match it.next()? {
            '\\' => '\\',
            't' => '\t',
            'n' => '\n',
            'r' => '\r',
            _ => return None,
        });
    }
    Some(out)
}

/// A key as written: its plugin as stored (escaped), a colon, its id.
fn key(k: &FormKey) -> String {
    format!("{}:{:08X}", esc(&k.plugin), k.object_id)
}

fn parse_key(s: &str) -> Option<FormKey> {
    let (p, id) = s.rsplit_once(':')?;
    if id.len() != 8 {
        return None;
    }
    Some(FormKey {
        plugin: unesc(p)?,
        object_id: u32::from_str_radix(id, 16).ok()?,
    })
}

fn need(n: &Need) -> String {
    match n {
        Need::Stage(q, s) => format!("stage\t{}\t{s}", key(q)),
        Need::Event(e, on) => {
            let on = match on {
                On::Record(k, sg) => format!("record\t{}\t{}", key(k), hex4(*sg)),
                On::Alias(q, i) => format!("alias\t{}\t{i}", key(q)),
                On::Unattached => "unattached".into(),
            };
            format!("event\t{}\t{on}", esc(e))
        }
        Need::Remote(t, e) => format!("remote\t{}\t{}", esc(t), esc(e)),
        Need::Custom => "custom".into(),
        Need::Scene(k, p) => {
            let p = match p {
                ScenePoint::Begin => "begin".into(),
                ScenePoint::End => "end".into(),
                ScenePoint::Phase(i, f) => format!("phase\t{i}\t{f}"),
                ScenePoint::PhaseField(i, e) => format!("field\t{i}\t{}", u8::from(*e)),
            };
            format!("scene\t{}\t{p}", key(k))
        }
        Need::Line(k, e) => format!("line\t{}\t{}", key(k), u8::from(*e)),
        Need::Package(k, b) => format!("package\t{}\t{b}", key(k)),
        Need::Perk(k, e) => format!("perk\t{}\t{e}", key(k)),
        Need::Terminal(k, i) => format!("terminal\t{}\t{i}", key(k)),
        Need::QuestStart(k) => format!("start\t{}", key(k)),
        Need::Unreached => "unreached".into(),
    }
}

fn hex4(s: [u8; 4]) -> String {
    s.iter().map(|b| format!("{b:02X}")).collect()
}

fn parse_hex4(s: &str) -> Option<[u8; 4]> {
    if s.len() != 8 {
        return None;
    }
    let mut out = [0u8; 4];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(s.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(out)
}

/// The setters of `t` whose quest and stage are constants, one line each
/// in the table's order (read back by [`parse_const_setters`]).
pub fn const_setters_text(t: &Table) -> String {
    let mut out = String::new();
    for s in &t.setters {
        let (Some(q), Some(stage)) = (s.quest.get(), s.stage.get()) else {
            continue;
        };
        let _ = writeln!(
            out,
            "{LINE}\t{}\t{stage}\t{}\t{}\t{}\t{}",
            key(q),
            s.depth,
            esc(&s.kind),
            esc(&s.site),
            need(&s.need)
        );
    }
    out
}

/// The table [`const_setters_text`] wrote: its setters alone (no starters,
/// stages or counts), which is all [`Table::of_stage`] reads.
pub fn parse_const_setters(text: &str) -> Result<Table, String> {
    let mut t = Table::default();
    for l in text.lines().filter(|l| !l.is_empty()) {
        t.setters
            .push(parse_line(l).ok_or_else(|| format!("SettersText: {l:?}"))?);
    }
    Ok(t)
}

fn parse_line(l: &str) -> Option<Setter> {
    let mut w = l.split('\t');
    if w.next()? != LINE {
        return None;
    }
    let quest = parse_key(w.next()?)?;
    let stage: i32 = w.next()?.parse().ok()?;
    let depth: usize = w.next()?.parse().ok()?;
    let kind = unesc(w.next()?)?;
    let site = unesc(w.next()?)?;
    let k = |x: Option<&str>| parse_key(x?);
    let n = match w.next()? {
        "stage" => Need::Stage(k(w.next())?, w.next()?.parse().ok()?),
        "event" => {
            let e = unesc(w.next()?)?;
            let on = match w.next()? {
                "record" => On::Record(k(w.next())?, parse_hex4(w.next()?)?),
                "alias" => On::Alias(k(w.next())?, w.next()?.parse().ok()?),
                "unattached" => On::Unattached,
                _ => return None,
            };
            Need::Event(e, on)
        }
        "remote" => Need::Remote(unesc(w.next()?)?, unesc(w.next()?)?),
        "custom" => Need::Custom,
        "scene" => {
            let s = k(w.next())?;
            let p = match w.next()? {
                "begin" => ScenePoint::Begin,
                "end" => ScenePoint::End,
                "phase" => ScenePoint::Phase(w.next()?.parse().ok()?, w.next()?.parse().ok()?),
                "field" => ScenePoint::PhaseField(
                    w.next()?.parse().ok()?,
                    match w.next()? {
                        "0" => false,
                        "1" => true,
                        _ => return None,
                    },
                ),
                _ => return None,
            };
            Need::Scene(s, p)
        }
        "line" => Need::Line(
            k(w.next())?,
            match w.next()? {
                "0" => false,
                "1" => true,
                _ => return None,
            },
        ),
        "package" => Need::Package(k(w.next())?, w.next()?.parse().ok()?),
        "perk" => Need::Perk(k(w.next())?, w.next()?.parse().ok()?),
        "terminal" => Need::Terminal(k(w.next())?, w.next()?.parse().ok()?),
        "start" => Need::QuestStart(k(w.next())?),
        "unreached" => Need::Unreached,
        _ => return None,
    };
    if w.next().is_some() {
        return None;
    }
    Some(Setter {
        quest: Resolved::Const(quest),
        stage: Resolved::Const(stage),
        kind,
        need: n,
        depth,
        site,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(p: &str, id: u32) -> FormKey {
        FormKey {
            plugin: p.into(),
            object_id: id,
        }
    }

    fn setter(q: Resolved<FormKey>, stage: Resolved<i32>, need: Need, site: &str) -> Setter {
        Setter {
            quest: q,
            stage,
            kind: "a quest stage fragment".into(),
            need,
            depth: 1,
            site: site.into(),
        }
    }

    /// Every need's form, a plugin name with odd characters and a site with
    /// a tab and a line end: the constant setters come back the same, in
    /// the same order; an open quest or stage is left out (no
    /// [`Table::of_stage`] gives it).
    #[test]
    fn the_constant_setters_come_back_the_same() {
        let q = k("A.esm", 0x0000_0D41);
        let needs = vec![
            Need::Stage(k("b.esp", 7), -3),
            Need::Event("onactivate".into(), On::Record(k("A.esm", 9), *b"REFR")),
            Need::Event("onx".into(), On::Record(k("A.esm", 9), [0, 9, 255, b'\t'])),
            Need::Event("ontriggerenter".into(), On::Alias(k("A.esm", 2), -1)),
            Need::Event("ontimer".into(), On::Unattached),
            Need::Remote("Actor".into(), "onhit".into()),
            Need::Custom,
            Need::Scene(k("A.esm", 3), ScenePoint::Begin),
            Need::Scene(k("A.esm", 3), ScenePoint::End),
            Need::Scene(k("A.esm", 3), ScenePoint::Phase(4, 2)),
            Need::Scene(k("A.esm", 3), ScenePoint::PhaseField(5, true)),
            Need::Scene(k("A.esm", 3), ScenePoint::PhaseField(5, false)),
            Need::Line(k("A.esm", 4), true),
            Need::Line(k("A.esm", 4), false),
            Need::Package(k("A.esm", 5), 0x81),
            Need::Perk(k("A.esm", 6), 65535),
            Need::Terminal(k("A.esm", 7), u32::MAX),
            Need::QuestStart(k("we:ird\\na\tme.esm", 8)),
            Need::Unreached,
        ];
        let mut t = Table::default();
        for (i, n) in needs.iter().enumerate() {
            t.setters.push(setter(
                Resolved::Const(q.clone()),
                Resolved::Const(i as i32 * 10),
                n.clone(),
                &format!("script{i}\tfunction\nrecord \\ {i}"),
            ));
        }
        t.setters.insert(
            3,
            setter(
                Resolved::Open("a variable"),
                Resolved::Const(1),
                Need::Custom,
                "s",
            ),
        );
        t.setters.push(setter(
            Resolved::Const(q.clone()),
            Resolved::Open("x"),
            Need::Custom,
            "s",
        ));
        let text = const_setters_text(&t);
        assert_eq!(text.lines().count(), needs.len());
        let back = parse_const_setters(&text).unwrap();
        let want: Vec<&Setter> = t
            .setters
            .iter()
            .filter(|s| s.quest.get().is_some() && s.stage.get().is_some())
            .collect();
        assert_eq!(back.setters.len(), want.len());
        for (a, b) in back.setters.iter().zip(want) {
            assert_eq!(a.quest, b.quest);
            assert_eq!(a.stage, b.stage);
            assert_eq!(a.kind, b.kind);
            assert_eq!(a.need, b.need);
            assert_eq!(a.depth, b.depth);
            assert_eq!(a.site, b.site);
        }
        for (i, _) in needs.iter().enumerate() {
            let s = i as i32 * 10;
            assert_eq!(
                back.of_stage(&q, s).len(),
                t.of_stage(&q, s).len(),
                "stage {s}"
            );
        }
        assert_eq!(const_setters_text(&back), text);
    }

    #[test]
    fn a_line_that_does_not_read_is_refused() {
        for bad in [
            "setter\tA.esm:00000001\t1\t0\tk\ts\tnope",
            "other\tA.esm:00000001\t1\t0\tk\ts\tcustom",
            "setter\tA.esm:1\t1\t0\tk\ts\tcustom",
            "setter\tA.esm:00000001\t1\t0\tk\ts\tcustom\textra",
            "setter\tA.esm:00000001\t1\t0\tk\\q\ts\tcustom",
        ] {
            assert!(parse_const_setters(bad).is_err(), "{bad}");
        }
        assert!(parse_const_setters("").unwrap().setters.is_empty());
    }
}
