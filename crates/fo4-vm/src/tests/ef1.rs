//! EF1's measurements in the effect model, over synthetic records (no game
//! data): each test takes EF1's numbers (results/ef1-windows-2026-12-06.json
//! of the measuring repository at commit 2d63ed2) as its expectation where
//! the model can reproduce them, and checks that what EF1 did not cover is
//! left open or held.
use super::effects::{acbs, alch, at, avif, ctda, entry, mgef, prps, rk, w, MAX};
use super::quest::{group, key, record, sub, Owned};
use crate::{
    avstore::{ActorValues, Holder, Role, Used},
    cond::Truth,
    effects::{self, How, Switches},
    rules,
    world::World,
};
use fo4_core::{Budget, Limits, ReadAt};
use fo4_plugin::{condition::Condition, effects as rec, typed::Store};
use std::cell::Cell;

const HP: u32 = 0x900;
const AP: u32 = 0x901;
const CW: u32 = 0x902;
const STR: u32 = 0x903;
const END: u32 = 0x904;
const AGI: u32 = 0x905;
const RADS: u32 = 0x906;
const PER: u32 = 0x907;
/// No role: a speed-like actor value.
const SPD: u32 = 0x908;
const ODDS: u32 = 0x909;
const COUNT: u32 = 0x90a;
const CHA: u32 = 0x90b;
const RACE: u32 = 0x911;
const PB: u32 = 0x920;
const NPC: u32 = 0x921;
const M_HEAL: u32 = 0x930;
const M_AP: u32 = 0x931;
/// Flag 0x2 on the speed-like value.
const M_SPD: u32 = 0x932;
/// Rads with flag 0x4.
const M_RAD: u32 = 0x933;
/// Rads without flag 0x4 (a lowering item).
const M_RADDN: u32 = 0x934;
/// Health with flag 0x4.
const M_HARM: u32 = 0x935;
/// Perception with flags 0x2 and 0x4.
const M_PER: u32 = 0x936;
/// The odds with flag 0x4 (a dose).
const M_ODDS: u32 = 0x937;
/// The odds without flag 0x4 (the cure).
const M_CURE: u32 = 0x938;
/// Archetype 1, no actor value (a script effect).
const M_SCR: u32 = 0x939;
const M_CHA34: u32 = 0x93a;
/// Health with a condition of its own.
const M_HEAL_C: u32 = 0x93b;
/// Charisma with flag 0x2.
const M_CHA: u32 = 0x93c;
const HEAL: u32 = 0x940;
const HEAL2: u32 = 0x941;
const INSTANT: u32 = 0x942;
const APR: u32 = 0x943;
const FORT: u32 = 0x944;
const RAD12: u32 = 0x945;
const RAD7: u32 = 0x946;
const RAD4: u32 = 0x947;
const RADDN: u32 = 0x948;
const HARM: u32 = 0x949;
const HARMATTR: u32 = 0x94a;
const COND: u32 = 0x94b;
const CONDINST: u32 = 0x94c;
const CONDMOD: u32 = 0x94d;
const CONDOWN: u32 = 0x94e;
const DOSE: u32 = 0x94f;
const CURE: u32 = 0x950;
const BASE_AB: u32 = 0x960;
const SP_PLAIN: u32 = 0x961;
const SP_ABIL: u32 = 0x962;
const ADDSP: u32 = 0x963;
const CELL: u32 = 0x9a0;
const A1: u32 = 0x9b0;

fn spel_t(id: u32, ty: u32, entries: &[Vec<u8>]) -> Vec<u8> {
    let mut spit = vec![0u8; 36];
    spit[rec::SPELL_TYPE_AT..rec::SPELL_TYPE_AT + 4].copy_from_slice(&w(ty));
    let mut v = vec![sub(b"EDID", b"S\0"), sub(b"SPIT", &spit)];
    v.extend(entries.iter().cloned());
    record(b"SPEL", id, &v.concat())
}

fn store() -> Store {
    let avifs: Vec<u8> = [HP, AP, CW, STR, END, AGI, RADS, PER, SPD, ODDS, COUNT, CHA]
        .into_iter()
        .flat_map(avif)
        .collect();
    let race = record(b"RACE", RACE, &sub(b"EDID", b"R\0"));
    let npcs = [
        record(
            b"NPC_",
            PB,
            &[
                sub(b"EDID", b"P\0"),
                acbs(),
                sub(b"RNAM", &w(RACE)),
                prps(&[(STR, 5.0), (END, 5.0), (AGI, 5.0)]),
                sub(b"SPLO", &w(BASE_AB)),
            ]
            .concat(),
        ),
        record(
            b"NPC_",
            NPC,
            &[sub(b"EDID", b"N\0"), acbs(), sub(b"RNAM", &w(RACE))].concat(),
        ),
    ]
    .concat();
    let (rcv, det) = (rec::flag::RECOVER, rec::flag::DETRIMENTAL);
    let mgefs = [
        mgef(M_HEAL, 0, 0, HP, &[]),
        mgef(M_AP, 0, 0, AP, &[]),
        mgef(M_SPD, rcv, 0, SPD, &[]),
        mgef(M_RAD, det, 0, RADS, &[]),
        mgef(M_RADDN, 0, 0, RADS, &[]),
        mgef(M_HARM, det, 0, HP, &[]),
        mgef(M_PER, rcv | det, 0, PER, &[]),
        mgef(M_ODDS, det, 0, ODDS, &[]),
        mgef(M_CURE, 0, 0, ODDS, &[]),
        mgef(M_SCR, 0, 1, 0, &[]),
        mgef(M_CHA34, 0, 34, CHA, &[]),
        mgef(M_HEAL_C, 0, 0, HP, &[ctda(214, M_SCR)]),
        mgef(M_CHA, rcv, 0, CHA, &[]),
    ]
    .concat();
    let c = || vec![ctda(214, M_SCR)];
    let alchs = [
        alch(HEAL, 0, 0.0, &[entry(M_HEAL, 4.0, 10, &[])]),
        alch(HEAL2, 0, 0.0, &[entry(M_HEAL, 11.0, 10, &[])]),
        alch(INSTANT, 0, 0.0, &[entry(M_HEAL, 9.0, 0, &[])]),
        alch(APR, 0, 0.0, &[entry(M_AP, 4.5, 10, &[])]),
        alch(FORT, 0, 0.0, &[entry(M_SPD, 250.0, 10, &[])]),
        alch(RAD12, 0, 0.0, &[entry(M_RAD, 12.0, 0, &[])]),
        alch(RAD7, 0, 0.0, &[entry(M_RAD, 7.0, 0, &[])]),
        alch(RAD4, 0, 0.0, &[entry(M_RAD, 4.0, 0, &[])]),
        alch(RADDN, 0, 0.0, &[entry(M_RADDN, 20.0, 0, &[])]),
        alch(HARM, 0, 0.0, &[entry(M_HARM, 30.0, 0, &[])]),
        alch(HARMATTR, 0, 0.0, &[entry(M_PER, 1.0, 120, &[])]),
        alch(
            COND,
            0,
            0.0,
            &[entry(M_HEAL, 2.0, 10, &[]), entry(M_AP, 1.0, 10, &c())],
        ),
        alch(CONDINST, 0, 0.0, &[entry(M_HEAL, 9.0, 0, &c())]),
        alch(CONDMOD, 0, 0.0, &[entry(M_SPD, 1.0, 10, &c())]),
        alch(CONDOWN, 0, 0.0, &[entry(M_HEAL_C, 2.0, 10, &[])]),
        alch(
            DOSE,
            ADDSP,
            0.1,
            &[entry(M_ODDS, 25.0, 0, &[]), entry(M_SPD, 2.0, 300, &[])],
        ),
        alch(CURE, 0, 0.0, &[entry(M_CURE, 9999.0, 0, &[])]),
    ]
    .concat();
    let spels = [
        spel_t(
            BASE_AB,
            rec::spell_type::ABILITY,
            &[entry(M_CHA, 1.0, 0, &[])],
        ),
        spel_t(
            SP_PLAIN,
            rec::spell_type::PLAIN,
            &[entry(M_SPD, 2.0, 7, &[])],
        ),
        spel_t(
            SP_ABIL,
            rec::spell_type::ABILITY,
            &[entry(M_CHA, 1.0, 0, &[])],
        ),
        spel_t(
            ADDSP,
            rec::spell_type::ADDICTION,
            &[entry(M_CHA34, -1.0, 0, &[]), entry(M_SCR, 0.0, 0, &[])],
        ),
    ]
    .concat();
    let refs = record(b"ACHR", A1, &sub(b"NAME", &w(NPC)));
    let cell = record(b"CELL", CELL, &sub(b"EDID", b"Room\0"));
    let cells = group(
        2,
        [0; 4],
        &[
            cell,
            group(6, CELL.to_le_bytes(), &group(9, CELL.to_le_bytes(), &refs)),
        ]
        .concat(),
    );
    let mut hedr = 0.95f32.to_le_bytes().to_vec();
    hedr.extend(30u32.to_le_bytes());
    hedr.extend(0x9f0u32.to_le_bytes());
    let mut plugin = {
        let mut r = record(b"TES4", 0, &sub(b"HEDR", &hedr));
        r[8..12].copy_from_slice(&fo4_plugin::MASTER.to_le_bytes());
        r
    };
    for (sig, data) in [
        (*b"AVIF", avifs),
        (*b"RACE", race),
        (*b"NPC_", npcs),
        (*b"MGEF", mgefs),
        (*b"SPEL", spels),
        (*b"ALCH", alchs),
    ] {
        plugin.extend(group(0, sig, &data));
    }
    plugin.extend(group(0, *b"CELL", &cells));
    let sources: Vec<(String, Box<dyn ReadAt>)> =
        vec![("test.esm".into(), Box::new(Owned(plugin)))];
    Store::from_sources(
        fo4_core::Game::Fallout4,
        sources,
        Limits::default(),
        &Budget::new(8 << 20),
    )
    .unwrap()
}

fn avs(s: &Store) -> ActorValues {
    let mut a = ActorValues::default();
    a.on = true;
    for (r, id) in [
        (Role::Health, HP),
        (Role::ActionPoints, AP),
        (Role::CarryWeight, CW),
        (Role::Strength, STR),
        (Role::Endurance, END),
        (Role::Agility, AGI),
        (Role::Perception, PER),
        (Role::Charisma, CHA),
        (Role::Rads, RADS),
        (Role::AddictionOdds, ODDS),
        (Role::AddictionCount, COUNT),
    ] {
        a.roles.insert(r, rk(id));
    }
    a.player_base = Some(key(PB));
    a.player_level = Some(a.start_level(s, MAX, &mut Used::new()).unwrap());
    a
}

/// The switches the measured preset turns on (`--measured`), the rads cut
/// and the odds with their roles named.
fn measured() -> Switches {
    Switches {
        on: true,
        duration_real: true,
        recover_modifier: true,
        rate: true,
        instant: true,
        layer_ef1: true,
        sign_detrimental: true,
        stack_add: true,
        conditions_continuous: true,
        rads_cut: true,
        addiction_odds: true,
        natives: true,
        addspell_types: true,
        start_spell_lists: true,
        ..Switches::default()
    }
}

fn world(s: &Store, sw: Switches) -> World {
    let mut w = World::default();
    w.runstate.avs = avs(s);
    w.runstate.avs.rads_cut = sw.rads_cut;
    w.effects.sw = sw;
    w
}

fn value(s: &Store, w: &mut World, who: &Holder, av: u32) -> Result<f32, &'static str> {
    effects::advance(w);
    w.runstate.avs.value(s, MAX, who, &rk(av), &mut Used::new())
}

fn eat(s: &Store, w: &mut World, item: u32) {
    effects::consume(
        s,
        MAX,
        w,
        &Holder::Player,
        &key(item),
        &mut effects::no_facts,
    );
}

fn close(a: Result<f32, &'static str>, b: f32) {
    let a = a.unwrap();
    assert!((a - b).abs() < 1e-3, "{a} against {b}");
}

fn last_line(w: &World) -> &str {
    &w.effects.lines.last().unwrap().1
}

#[test]
fn ef1_rates_durations_instants_and_layers() {
    let s = store();
    let p = Holder::Player;
    let mut w = world(&s, measured());
    // A heal of 4 a second for 10 s from 100 damage: 40, linear (EF1: slope
    // 3.9984, total 40, end 10.373 s).
    let full = value(&s, &mut w, &p, HP).unwrap();
    w.runstate.avs.damage(&p, &rk(HP), 100.0);
    eat(&s, &mut w, HEAL);
    at(&mut w, 5.0);
    close(value(&s, &mut w, &p, HP), full - 100.0 + 20.0);
    at(&mut w, 10.0);
    close(value(&s, &mut w, &p, HP), full - 60.0);
    at(&mut w, 12.0);
    close(value(&s, &mut w, &p, HP), full - 60.0);
    assert!(
        w.effects
            .lines
            .iter()
            .any(|(_, l)| l.contains(rules::EFFECT_LAYER_DAMAGE_EF1)
                && l.contains(rules::EFFECT_RATE))
    );
    // Action points: 4.5 a second for 10 s, 45 from damage (EF1: slope
    // 4.5031, total 45).
    let ap = value(&s, &mut w, &p, AP).unwrap();
    w.runstate.avs.damage(&p, &rk(AP), 60.0);
    eat(&s, &mut w, APR);
    at(&mut w, 22.0);
    close(value(&s, &mut w, &p, AP), ap - 15.0);
    // At full a heal changes nothing (the damage layer).
    w.runstate.avs.restore(&p, &rk(HP), 1000.0);
    eat(&s, &mut w, HEAL);
    at(&mut w, 40.0);
    close(value(&s, &mut w, &p, HP), full);
    // An instant entry: +9 once (EF1: +9 within 0.34 s).
    w.runstate.avs.damage(&p, &rk(HP), 20.0);
    eat(&s, &mut w, INSTANT);
    close(value(&s, &mut w, &p, HP), full - 11.0);
    at(&mut w, 45.0);
    close(value(&s, &mut w, &p, HP), full - 11.0);
    // Flag 0x2: the modifier by +250 for its duration, back after (EF1).
    eat(&s, &mut w, FORT);
    close(value(&s, &mut w, &p, SPD), 250.0);
    at(&mut w, 55.0);
    close(value(&s, &mut w, &p, SPD), 0.0);
    // Health with flag 0x4: +30 stored, 30 taken (EF1).
    eat(&s, &mut w, HARM);
    close(value(&s, &mut w, &p, HP), full - 41.0);
    assert!(last_line(&w).contains(rules::EFFECT_SIGN_HEALTH_EF1));
    // Rads with flag 0x4 rise on the modifier, the base fixed (EF1: +12,
    // +7, +4).
    for x in [RAD12, RAD7, RAD4] {
        eat(&s, &mut w, x);
    }
    close(value(&s, &mut w, &p, RADS), 23.0);
    assert_eq!(w.runstate.avs.modifier_of(&p, &rk(RADS)), 23.0);
    // An attribute with flag 0x4 whose fall would end below 1 (the
    // synthetic perception starts at 0): open, not clamped (part A's floor
    // is not judged).
    eat(&s, &mut w, HARMATTR);
    assert!(value(&s, &mut w, &p, PER).is_err());
    assert!(last_line(&w).contains("below 1"), "{}", last_line(&w));
    // A rads entry without flag 0x4: not covered (open).
    eat(&s, &mut w, RADDN);
    assert!(value(&s, &mut w, &p, RADS).is_err());
}

#[test]
fn ef1_the_same_source_adds_another_source_waits() {
    let s = store();
    let p = Holder::Player;
    let mut w = world(&s, measured());
    let full = value(&s, &mut w, &p, HP).unwrap();
    w.runstate.avs.damage(&p, &rk(HP), 100.0);
    // The same item twice, the second at 2.222 s (EF1: total 80, slope
    // 8.0008 while both run, end 12.226 s; refresh would give 48.89).
    eat(&s, &mut w, HEAL);
    at(&mut w, 2.222);
    eat(&s, &mut w, HEAL);
    assert!(last_line(&w).contains(rules::EFFECT_STACK_ADD));
    at(&mut w, 5.0);
    let a = value(&s, &mut w, &p, HP).unwrap();
    at(&mut w, 6.0);
    close(value(&s, &mut w, &p, HP), a + 8.0);
    at(&mut w, 13.0);
    close(value(&s, &mut w, &p, HP), full - 20.0);
    // Another item of the same magic effect while active: open without the
    // pending rule; with it both run (EF1 reported 150).
    let mut w2 = world(&s, measured());
    w2.runstate.avs.damage(&p, &rk(HP), 100.0);
    eat(&s, &mut w2, HEAL);
    eat(&s, &mut w2, HEAL2);
    assert!(value(&s, &mut w2, &p, HP).is_err());
    assert!(last_line(&w2).contains("--effect-stack-other-source"));
    let mut sw = measured();
    sw.stack_other_source = true;
    let mut w3 = world(&s, sw);
    w3.runstate.avs.set_base(&p, &rk(HP), 1000.0);
    w3.runstate.avs.damage(&p, &rk(HP), 200.0);
    eat(&s, &mut w3, HEAL);
    eat(&s, &mut w3, HEAL2);
    assert!(last_line(&w3).contains(rules::EFFECT_STACK_OTHER_SOURCE));
    at(&mut w3, 11.0);
    close(value(&s, &mut w3, &p, HP), 950.0);
}

#[test]
fn ef1_entry_conditions_are_read_throughout() {
    let s = store();
    let p = Holder::Player;
    for start in [false, true] {
        let held = Cell::new(start);
        let mut ev =
            |_: &mut World, _: &Holder, _: &[Condition], _: usize, _: &str, _: &mut Used| {
                if held.get() {
                    Truth::True
                } else {
                    Truth::False
                }
            };
        let mut w = world(&s, measured());
        w.runstate.avs.damage(&p, &rk(HP), 100.0);
        w.runstate.avs.damage(&p, &rk(AP), 50.0);
        let (hp, ap) = (
            value(&s, &mut w, &p, HP).unwrap(),
            value(&s, &mut w, &p, AP).unwrap(),
        );
        effects::consume(&s, MAX, &mut w, &p, &key(COND), &mut ev);
        // The condition changes at 3.075 s (EF1's case); the model reads it
        // at the next native call it sees.
        at(&mut w, 3.075);
        held.set(!start);
        effects::advance(&mut w);
        effects::reread(&mut w, &mut ev);
        at(&mut w, 12.0);
        // The unconditioned 2 a second: 20; the conditioned 1 a second for
        // 6.925 s or 3.075 s (EF1: slopes 2.001 then 3.003, and 3.010 then
        // 2.002; the two entries there shared health).
        close(value(&s, &mut w, &p, HP), hp + 20.0);
        close(
            value(&s, &mut w, &p, AP),
            ap + if start { 3.075 } else { 6.925 },
        );
        assert!(w
            .effects
            .lines
            .iter()
            .any(|(_, l)| l.contains(rules::EFFECT_CONDITIONS_CONTINUOUS_EF1)
                && l.contains(if start { "no longer hold" } else { "now hold" })));
        // An instant applies only when they hold as it applies.
        let before = value(&s, &mut w, &p, HP).unwrap();
        effects::consume(&s, MAX, &mut w, &p, &key(CONDINST), &mut ev);
        close(
            value(&s, &mut w, &p, HP),
            before + if start { 0.0 } else { 9.0 },
        );
        // Not covered: a modifier entry with conditions, a rate whose magic
        // effect has its own.
        effects::consume(&s, MAX, &mut w, &p, &key(CONDMOD), &mut ev);
        assert!(value(&s, &mut w, &p, SPD).is_err());
        effects::consume(&s, MAX, &mut w, &p, &key(CONDOWN), &mut ev);
        assert!(value(&s, &mut w, &p, HP).is_err());
    }
}

#[test]
fn ef1_addspell_of_a_plain_or_addiction_spell_applies_nothing() {
    let s = store();
    let p = Holder::Player;
    let mut w = world(&s, measured());
    for sp in [SP_PLAIN, ADDSP] {
        effects::add_spell(&s, MAX, &mut w, &p, &key(sp), &mut effects::no_facts);
        assert!(last_line(&w).contains(rules::EFFECT_ADDSPELL_NONE_EF1));
        assert_eq!(effects::has_spell(&s, MAX, &mut w, &p, &rk(sp)), Ok(true));
    }
    // EF1: no change in 30 s; the count and the script effect stay 0.
    at(&mut w, 30.0);
    close(value(&s, &mut w, &p, SPD), 0.0);
    close(value(&s, &mut w, &p, CHA), 0.0);
    assert!(w.effects.active.is_empty());
    // An ability: open without the pending rule, applied with it.
    effects::add_spell(&s, MAX, &mut w, &p, &key(SP_ABIL), &mut effects::no_facts);
    assert!(value(&s, &mut w, &p, CHA).is_err());
    assert!(last_line(&w).contains("--effect-addspell-ability"));
    let mut sw = measured();
    sw.addspell_ability = true;
    let mut w2 = world(&s, sw);
    effects::add_spell(&s, MAX, &mut w2, &p, &key(SP_ABIL), &mut effects::no_facts);
    close(value(&s, &mut w2, &p, CHA), 1.0);
    assert!(last_line(&w2).contains(rules::EFFECT_ADDSPELL_ABILITY));
    effects::end_spell(&mut w2, &p, &rk(SP_ABIL), true);
    close(value(&s, &mut w2, &p, CHA), 0.0);
}

#[test]
fn ef1_addiction_odds_rise_a_dose_the_cure_resets_the_addiction_open() {
    let s = store();
    let p = Holder::Player;
    let mut w = world(&s, measured());
    w.runstate.avs.set_base(&p, &rk(ODDS), -70.0);
    // +25 a dose (EF1: -70, -45, -20, ...).
    eat(&s, &mut w, DOSE);
    close(value(&s, &mut w, &p, ODDS), -45.0);
    assert!(w
        .effects
        .lines
        .iter()
        .any(|(_, l)| l.contains(rules::EFFECT_ADDICTION_ODDS_EF1) && l.contains("odds")));
    // HasSpell of the addiction spell 0; whether it addicts open.
    assert_eq!(
        effects::has_spell(&s, MAX, &mut w, &p, &rk(ADDSP)),
        Ok(false)
    );
    assert_eq!(
        effects::has_magic_effect(&s, MAX, &mut w, &p, &rk(M_SCR)),
        Err(effects::ADDICTION_ODDS_OPEN)
    );
    // The count: known until the item's effects end (300 s), open then.
    at(&mut w, 299.0);
    close(value(&s, &mut w, &p, COUNT), 0.0);
    at(&mut w, 300.0);
    assert!(value(&s, &mut w, &p, COUNT).is_err());
    eat(&s, &mut w, DOSE);
    close(value(&s, &mut w, &p, ODDS), -20.0);
    // The cure: back to -70 (EF1: every one of 325 cures).
    eat(&s, &mut w, CURE);
    close(value(&s, &mut w, &p, ODDS), -70.0);
    assert!(last_line(&w).contains("back to its base"));
    // The fit (pending): odds 80 before the dose, chance 1: addicted, the
    // script effect active, HasSpell 0, the count +1 at the item's end.
    let mut sw = measured();
    sw.addiction_fit = Some(3);
    let mut w2 = world(&s, sw.clone());
    w2.runstate.avs.set_base(&p, &rk(ODDS), 80.0);
    eat(&s, &mut w2, DOSE);
    assert_eq!(
        effects::has_magic_effect(&s, MAX, &mut w2, &p, &rk(M_SCR)),
        Ok(true)
    );
    assert_eq!(
        effects::has_spell(&s, MAX, &mut w2, &p, &rk(ADDSP)),
        Ok(false)
    );
    at(&mut w2, 300.0);
    close(value(&s, &mut w2, &p, COUNT), 1.0);
    assert!(w2
        .effects
        .lines
        .iter()
        .any(|(_, l)| l.contains(rules::EFFECT_ADDICTION_ODDS_FIT)));
    // Odds -70 before the dose: chance 0, not addicted.
    let mut w3 = world(&s, sw);
    w3.runstate.avs.set_base(&p, &rk(ODDS), -70.0);
    eat(&s, &mut w3, DOSE);
    assert_eq!(
        effects::has_magic_effect(&s, MAX, &mut w3, &p, &rk(M_SCR)),
        Ok(false)
    );
    at(&mut w3, 300.0);
    close(value(&s, &mut w3, &p, COUNT), 0.0);
}

#[test]
fn ef1_rads_cut_the_maximum_and_damage_comes_off_it() {
    let s = store();
    let p = Holder::Player;
    let mut w = world(&s, measured());
    w.runstate.avs.set_base(&p, &rk(HP), 1000.0);
    // EF1: 900 at 100 rads, 850 with 50 damage; 500 and 450 at 500; 1000
    // at 0.
    for (rads, dmg, health) in [
        (100.0, 0.0, 900.0),
        (100.0, 50.0, 850.0),
        (500.0, 0.0, 500.0),
        (500.0, 50.0, 450.0),
        (0.0, 0.0, 1000.0),
    ] {
        w.runstate.avs.set_base(&p, &rk(RADS), rads);
        w.runstate.avs.restore(&p, &rk(HP), 1000.0);
        w.runstate.avs.damage(&p, &rk(HP), dmg);
        close(value(&s, &mut w, &p, HP), health);
    }
    // Narrowed after PK1 (`fbf06f0`): at a maximum other than 1000 the cut
    // is open. PK1 reported 5000 at a base of 10,000 with 500 rads (a
    // share), where "less" gives 9500; neither is modelled there.
    w.runstate.avs.set_base(&p, &rk(HP), 10_000.0);
    w.runstate.avs.set_base(&p, &rk(RADS), 500.0);
    assert_eq!(
        value(&s, &mut w, &p, HP),
        Err(crate::avstore::RADS_OUTSIDE_EF1)
    );
    w.runstate.avs.set_base(&p, &rk(RADS), 0.0);
    close(value(&s, &mut w, &p, HP), 10_000.0);
}

#[test]
fn ef1_natives_and_what_the_preset_holds() {
    let s = store();
    let p = Holder::Player;
    let mut w = world(&s, measured());
    // A cast: HasMagicEffect 0, 1, 0; HasSpell 0 under it (EF1).
    let spd = rk(M_SPD);
    assert_eq!(
        effects::has_magic_effect(&s, MAX, &mut w, &p, &spd),
        Ok(false)
    );
    effects::apply(
        &s,
        MAX,
        &mut w,
        &p,
        &key(SP_PLAIN),
        How::Cast,
        &mut effects::no_facts,
    );
    assert_eq!(
        effects::has_magic_effect(&s, MAX, &mut w, &p, &spd),
        Ok(true)
    );
    assert_eq!(
        effects::has_spell(&s, MAX, &mut w, &p, &rk(SP_PLAIN)),
        Ok(false)
    );
    close(value(&s, &mut w, &p, SPD), 2.0);
    at(&mut w, 8.0);
    assert_eq!(
        effects::has_magic_effect(&s, MAX, &mut w, &p, &spd),
        Ok(false)
    );
    // The start lists: HasSpell 1 for the base's spell (EF1).
    assert_eq!(
        effects::has_spell(&s, MAX, &mut w, &p, &rk(BASE_AB)),
        Ok(true)
    );
    // Under the preset: the effects at the start and other actors held.
    w.preset = crate::preset::Held {
        rules: [rules::EFFECT_START_EFFECTS, rules::EFFECT_OTHER_ACTORS]
            .into_iter()
            .collect(),
    };
    assert_eq!(
        effects::has_magic_effect(&s, MAX, &mut w, &p, &spd),
        Err(effects::START_EFFECTS_HELD)
    );
    assert_eq!(
        effects::has_spell(&s, MAX, &mut w, &p, &rk(BASE_AB)),
        Ok(true)
    );
    let a1 = Holder::Ref(key(A1));
    w.runstate.avs.set_base(&a1, &rk(HP), 100.0);
    effects::apply(
        &s,
        MAX,
        &mut w,
        &a1,
        &key(INSTANT),
        How::Cast,
        &mut effects::no_facts,
    );
    assert!(value(&s, &mut w, &a1, HP).is_err());
    assert!(last_line(&w).contains("effect_other_actors_v1, held"));
    assert!(effects::has_magic_effect(&s, MAX, &mut w, &a1, &rk(M_HEAL)).is_err());
    // Without the preset the other actor takes it, under the pending rule.
    let mut w2 = world(&s, measured());
    w2.runstate.avs.set_base(&a1, &rk(HP), 100.0);
    w2.runstate.avs.damage(&a1, &rk(HP), 20.0);
    effects::apply(
        &s,
        MAX,
        &mut w2,
        &a1,
        &key(INSTANT),
        How::Cast,
        &mut effects::no_facts,
    );
    close(value(&s, &mut w2, &a1, HP), 89.0);
    assert!(last_line(&w2).contains(rules::EFFECT_OTHER_ACTORS));
}

#[test]
fn ef1_switches_parse_and_exclude_the_refuted_forms() {
    let words = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<String>>();
    let mut a = words(&[
        "x",
        "--effects",
        "--effect-layer-ef1",
        "--effect-stack-add",
        "--effect-stack-other-source",
        "--effect-conditions-continuous",
        "--effect-addiction-odds",
        "--effect-addiction-odds-fit",
        "9",
        "--effect-natives",
        "--effect-addspell-types",
        "--effect-addspell-ability",
    ]);
    let n = a.len();
    let sw = Switches::take(&mut a).unwrap();
    assert_eq!(a, vec!["x".to_string()]);
    assert_eq!(sw.words(), n - 1);
    assert_eq!(sw.addiction_fit, Some(9));
    assert_eq!(sw.census_lines().len(), 10);
    for bad in [
        &["--effects", "--effect-stack-add", "--effect-stack", "add"][..],
        &["--effects", "--effect-stack-other-source"],
        &[
            "--effects",
            "--effect-conditions-continuous",
            "--effect-conditions-at-start",
        ],
        &[
            "--effects",
            "--effect-natives",
            "--effect-addspell-types",
            "--effect-addspell-constant",
        ],
        &["--effects", "--effect-addspell-types"],
        &[
            "--effects",
            "--effect-addiction-odds",
            "--effect-addiction-seed",
            "1",
        ],
        &["--effects", "--effect-addiction-odds-fit", "1"],
        &["--effect-layer-ef1"],
    ] {
        assert!(Switches::take(&mut words(bad)).is_err(), "{bad:?}");
    }
}

/// EF1 part C (results/ef1-windows-2026-12-06.json at b96c237): the five
/// attributes set to 5 first; a flag 0x4 entry of stored +1 on perception
/// (flag 0x2, 120 s) read 4 from 0.34 s to 12.05 s; ignoring the sign
/// gives 6, no effect 5.
#[test]
fn ef1c_a_detrimental_entry_lowers_an_attribute_at_5_by_its_magnitude() {
    let s = store();
    let p = Holder::Player;
    let mut w = world(&s, measured());
    for a in [PER, CHA, STR, END] {
        w.runstate.avs.set_base(&p, &rk(a), 5.0);
    }
    at(&mut w, 10.0);
    eat(&s, &mut w, HARMATTR);
    assert!(last_line(&w).contains(rules::EFFECT_SIGN_DETRIMENTAL));
    for t in [10.34, 22.05] {
        at(&mut w, t);
        close(value(&s, &mut w, &p, PER), 4.0);
    }
    // On the modifier layer, the base fixed at 5.
    assert_eq!(w.runstate.avs.modifier_of(&p, &rk(PER)), -1.0);
    // Its 120 s over (real seconds), back to 5.
    at(&mut w, 131.0);
    close(value(&s, &mut w, &p, PER), 5.0);
    // Without the switch the sign is open, as before part C.
    let mut sw = measured();
    sw.sign_detrimental = false;
    let mut w0 = world(&s, sw);
    w0.runstate.avs.set_base(&p, &rk(PER), 5.0);
    eat(&s, &mut w0, HARMATTR);
    assert!(value(&s, &mut w0, &p, PER).is_err());
    assert!(last_line(&w0).contains("--effect-sign-detrimental"));
    // At 1 (part A) the attribute did not fall: no floor is modelled, the
    // fall below 1 is open, never 0 and never clamped to 1.
    let mut w1 = world(&s, measured());
    w1.runstate.avs.set_base(&p, &rk(PER), 1.0);
    eat(&s, &mut w1, HARMATTR);
    assert!(value(&s, &mut w1, &p, PER).is_err());
    assert!(last_line(&w1).contains("below 1"));
    assert!(!w1
        .effects
        .lines
        .iter()
        .any(|(_, l)| l.contains(rules::EFFECT_SIGN_DETRIMENTAL)));
    // Health keeps its own measured rule (-30 for +30, again in part C).
    let mut wh = world(&s, measured());
    let full = value(&s, &mut wh, &p, HP).unwrap();
    eat(&s, &mut wh, HARM);
    close(value(&s, &mut wh, &p, HP), full - 30.0);
    assert!(last_line(&wh).contains(rules::EFFECT_SIGN_HEALTH_EF1));
    // Rads with the flag still rise (their own rule), not negated.
    eat(&s, &mut wh, RAD7);
    close(value(&s, &mut wh, &p, RADS), 7.0);
}

/// EF1 part C: AddSpell of an addiction-type spell (type 10) with the
/// attributes at 5 applies nothing (charisma stays 5, the count 0); an
/// ability stays the pending rule's, refused by the preset.
#[test]
fn ef1c_addspell_of_an_addiction_spell_at_5_applies_nothing() {
    let s = store();
    let p = Holder::Player;
    let mut w = world(&s, measured());
    for a in [PER, CHA, STR, END] {
        w.runstate.avs.set_base(&p, &rk(a), 5.0);
    }
    effects::add_spell(&s, MAX, &mut w, &p, &key(ADDSP), &mut effects::no_facts);
    assert!(last_line(&w).contains(rules::EFFECT_ADDSPELL_NONE_EF1));
    assert_eq!(
        effects::has_spell(&s, MAX, &mut w, &p, &rk(ADDSP)),
        Ok(true)
    );
    at(&mut w, 5.04);
    for a in [CHA, STR, END] {
        close(value(&s, &mut w, &p, a), 5.0);
    }
    close(value(&s, &mut w, &p, COUNT), 0.0);
    effects::end_spell(&mut w, &p, &rk(ADDSP), true);
    assert_eq!(
        effects::has_spell(&s, MAX, &mut w, &p, &rk(ADDSP)),
        Ok(false)
    );
    assert!(!measured().addspell_ability);
}
