//! The effect step over synthetic plugins (no game data): the readers of
//! `fo4_plugin::effects`, the model's applications under each switch,
//! conditions on effects, the natives and functions 214 and 264, and a
//! headless timeline printing each actor value over time with the rules it
//! relied on.
use super::quest::{group, key, record, sub, Owned};
use crate::{
    avstore::{ActorValues, Holder, Role, Used},
    cond::{Facts, Party, StaticFacts},
    effects::{self, Change, End, Layer, Stack, Switches},
    quest::QuestHost,
    rules, NativeCall, Reply, Val, Vm,
};
use fo4_core::{Budget, Limits, ReadAt};
use fo4_plugin::{effects as rec, typed::Store};

pub(super) const MAX: u64 = 1 << 24;
const HP: u32 = 0x900;
const AP: u32 = 0x901;
const CW: u32 = 0x902;
const STR: u32 = 0x903;
const END: u32 = 0x904;
const AGI: u32 = 0x905;
const RADS: u32 = 0x906;
const PER: u32 = 0x907;
const RACE: u32 = 0x911;
/// The player's base: level 1, Strength, Endurance and Agility 5 (health
/// 105 and carry weight 250 by E1).
const PB: u32 = 0x920;
const NPC: u32 = 0x921;
/// A base with a template.
const NPCT: u32 = 0x922;
/// Strength, flag 0x2.
const M_STR: u32 = 0x930;
/// Health, no flag.
const M_HEAL: u32 = 0x931;
/// Rads, no flag.
const M_RAD: u32 = 0x932;
/// Health, flag 0x4.
const M_DET: u32 = 0x933;
/// Archetype 1, no actor value.
const M_SCR: u32 = 0x934;
/// Perception, flag 0x2, its own condition: function 214 of M_STR == 1.
const M_PER_C: u32 = 0x935;
/// Agility, flag 0x2, its own condition: function 45 (never answered).
const M_UNK: u32 = 0x936;
/// Agility, flag 0x2: the race's ability.
const M_AB: u32 = 0x937;
/// Perception, flag 0x2: the addiction.
const M_ADD: u32 = 0x938;
/// Archetype 34 on Strength.
const M_34: u32 = 0x939;
const CHEM_A: u32 = 0x940;
const CHEM_B: u32 = 0x941;
/// Two entries on health.
const CHEM_C: u32 = 0x942;
const RACE_AB: u32 = 0x951;
const BASE_AB: u32 = 0x952;
const RADSRC: u32 = 0x953;
const ADDICT: u32 = 0x954;
const CONDSP: u32 = 0x955;
const DETSP: u32 = 0x956;
const SP34: u32 = 0x957;
const CELL: u32 = 0x9a0;
const A1: u32 = 0x9b0;
const A2: u32 = 0x9b1;

pub(super) fn w(v: u32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}
pub(super) fn avif(id: u32) -> Vec<u8> {
    record(
        b"AVIF",
        id,
        &[
            sub(b"EDID", b"AV\0"),
            sub(b"NAM0", &0f32.to_le_bytes()),
            sub(b"AVFL", &w(0)),
        ]
        .concat(),
    )
}
pub(super) fn acbs() -> Vec<u8> {
    let mut d = 0u32.to_le_bytes().to_vec();
    d.extend(0u16.to_le_bytes());
    d.extend(1u16.to_le_bytes());
    d.extend([0u8; 12]);
    sub(b"ACBS", &d)
}
pub(super) fn ctda(function: u16, p1: u32) -> Vec<u8> {
    let mut d = vec![0u8; 32];
    d[4..8].copy_from_slice(&1.0f32.to_le_bytes());
    d[8..10].copy_from_slice(&function.to_le_bytes());
    d[12..16].copy_from_slice(&w(p1));
    d[28..32].copy_from_slice(&(-1i32).to_le_bytes());
    sub(b"CTDA", &d)
}
pub(super) fn mgef(id: u32, flags: u32, archetype: u32, av: u32, conds: &[Vec<u8>]) -> Vec<u8> {
    let mut d = vec![0u8; rec::MGEF_DATA_SIZE];
    d[0..4].copy_from_slice(&w(flags));
    d[rec::MGEF_ARCHETYPE_AT..rec::MGEF_ARCHETYPE_AT + 4].copy_from_slice(&w(archetype));
    d[rec::MGEF_ACTOR_VALUE_AT..rec::MGEF_ACTOR_VALUE_AT + 4].copy_from_slice(&w(av));
    let mut v = vec![sub(b"EDID", b"M\0"), sub(b"DATA", &d), sub(b"DNAM", b"\0")];
    v.extend(conds.iter().cloned());
    record(b"MGEF", id, &v.concat())
}
pub(super) fn entry(effect: u32, magnitude: f32, duration: u32, conds: &[Vec<u8>]) -> Vec<u8> {
    let mut e = magnitude.to_le_bytes().to_vec();
    e.extend(0u32.to_le_bytes());
    e.extend(duration.to_le_bytes());
    let mut v = vec![sub(b"EFID", &w(effect)), sub(b"EFIT", &e)];
    v.extend(conds.iter().cloned());
    v.concat()
}
fn spel(id: u32, entries: &[Vec<u8>]) -> Vec<u8> {
    let mut v = vec![sub(b"EDID", b"S\0"), sub(b"SPIT", &[0u8; 36])];
    v.extend(entries.iter().cloned());
    record(b"SPEL", id, &v.concat())
}
pub(super) fn alch(id: u32, addiction: u32, chance: f32, entries: &[Vec<u8>]) -> Vec<u8> {
    let mut enit = 10i32.to_le_bytes().to_vec();
    enit.extend(0u32.to_le_bytes());
    enit.extend(addiction.to_le_bytes());
    enit.extend(chance.to_le_bytes());
    enit.extend(0u32.to_le_bytes());
    let mut v = vec![sub(b"EDID", b"C\0"), sub(b"ENIT", &enit)];
    v.extend(entries.iter().cloned());
    record(b"ALCH", id, &v.concat())
}
pub(super) fn prps(pairs: &[(u32, f32)]) -> Vec<u8> {
    let mut d = Vec::new();
    for (k, v) in pairs {
        d.extend(k.to_le_bytes());
        d.extend(v.to_le_bytes());
    }
    sub(b"PRPS", &d)
}

fn store() -> Store {
    let avifs: Vec<u8> = [HP, AP, CW, STR, END, AGI, RADS, PER]
        .into_iter()
        .flat_map(avif)
        .collect();
    let race = record(
        b"RACE",
        RACE,
        &[sub(b"EDID", b"R\0"), sub(b"SPLO", &w(RACE_AB))].concat(),
    );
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
        record(
            b"NPC_",
            NPCT,
            &[
                sub(b"EDID", b"T\0"),
                acbs(),
                sub(b"RNAM", &w(RACE)),
                sub(b"TPLT", &w(NPC)),
            ]
            .concat(),
        ),
    ]
    .concat();
    let mgefs = [
        mgef(M_STR, rec::flag::RECOVER, 0, STR, &[]),
        mgef(M_HEAL, 0, 0, HP, &[]),
        mgef(M_RAD, 0, 0, RADS, &[]),
        mgef(M_DET, rec::flag::DETRIMENTAL, 0, HP, &[]),
        mgef(M_SCR, 0, 1, 0, &[]),
        mgef(M_PER_C, rec::flag::RECOVER, 0, PER, &[ctda(214, M_STR)]),
        mgef(M_UNK, rec::flag::RECOVER, 0, AGI, &[ctda(45, 0)]),
        mgef(M_AB, rec::flag::RECOVER, 0, AGI, &[]),
        mgef(M_ADD, rec::flag::RECOVER, 0, PER, &[]),
        mgef(M_34, 0, 34, STR, &[]),
    ]
    .concat();
    let spels = [
        spel(RACE_AB, &[entry(M_AB, 1.0, 0, &[])]),
        spel(BASE_AB, &[entry(M_SCR, 0.0, 0, &[])]),
        spel(RADSRC, &[entry(M_RAD, 10.0, 3, &[])]),
        spel(ADDICT, &[entry(M_ADD, -1.0, 0, &[])]),
        spel(
            CONDSP,
            &[entry(M_PER_C, 1.0, 10, &[]), entry(M_UNK, 1.0, 10, &[])],
        ),
        spel(DETSP, &[entry(M_DET, 7.0, 0, &[])]),
        spel(SP34, &[entry(M_34, 2.0, 5, &[])]),
    ]
    .concat();
    let alchs = [
        alch(
            CHEM_A,
            0,
            0.0,
            &[entry(M_STR, 2.0, 10, &[]), entry(M_HEAL, 5.0, 4, &[])],
        ),
        alch(CHEM_B, ADDICT, 0.5, &[entry(M_STR, 3.0, 6, &[])]),
        alch(
            CHEM_C,
            0,
            0.0,
            &[entry(M_HEAL, 5.0, 0, &[]), entry(M_HEAL, 3.0, 0, &[])],
        ),
    ]
    .concat();
    let refs = [
        record(b"ACHR", A1, &sub(b"NAME", &w(NPC))),
        record(b"ACHR", A2, &sub(b"NAME", &w(NPCT))),
    ]
    .concat();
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

pub(super) fn rk(id: u32) -> String {
    crate::bind::record_key(&key(id))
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
        (Role::Rads, RADS),
    ] {
        a.roles.insert(r, rk(id));
    }
    a.player_base = Some(key(PB));
    a.player_level = Some(a.start_level(s, MAX, &mut Used::new()).unwrap());
    a
}

/// Every model switch on, the damage layer for rates and instants, the
/// modifier layer for rads, stacking by adding.
fn all_on() -> Switches {
    Switches {
        on: true,
        duration_real: true,
        recover_modifier: true,
        rate: true,
        instant: true,
        layer: Some(Layer::Damage),
        layer_for: vec![(rk(RADS), Layer::Modifier)],
        sign_detrimental: true,
        stack: Some(Stack::Add),
        order_record: true,
        conditions_at_start: true,
        rads_cut: true,
        addiction_seed: Some(7),
        natives: true,
        addspell_constant: true,
        start_spell_lists: true,
        ..Switches::default()
    }
}

fn world(s: &Store, sw: Switches) -> crate::world::World {
    let mut w = crate::world::World::default();
    w.runstate.avs = avs(s);
    w.runstate.avs.rads_cut = sw.rads_cut;
    w.effects.sw = sw;
    w
}

fn value(
    s: &Store,
    w: &mut crate::world::World,
    who: &Holder,
    av: u32,
) -> Result<f32, &'static str> {
    effects::advance(w);
    w.runstate.avs.value(s, MAX, who, &rk(av), &mut Used::new())
}

pub(super) fn at(w: &mut crate::world::World, t: f64) {
    w.now[crate::world::Clock::Real as usize] = t;
}

#[test]
fn the_readers_take_the_effect_fields_as_stored() {
    let s = store();
    let b = Budget::new(MAX);
    let (r, p) = s.raw_with_plugin(&key(M_PER_C), &b).unwrap().unwrap();
    let m = rec::MagicEffect::decode(&r, s.order(), p, &b).unwrap();
    assert_eq!(
        (m.flags, m.archetype, m.actor_value.clone(), m.scripted),
        (rec::flag::RECOVER, 0, Some(key(PER)), false)
    );
    assert_eq!(m.conditions, Some(3));
    assert_eq!(rec::conditions_at(&r, m.conditions, &b).unwrap().len(), 1);
    let (r, p) = s.raw_with_plugin(&key(CHEM_B), &b).unwrap().unwrap();
    let i = rec::Ingestible::decode(&r, s.order(), p).unwrap();
    assert_eq!(
        (i.value, i.addiction.clone(), i.addiction_chance),
        (10, Some(key(ADDICT)), 0.5)
    );
    let l = rec::effect_list(&r, s.order(), p).unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!(
        (
            l[0].effect.clone(),
            l[0].magnitude,
            l[0].area,
            l[0].duration
        ),
        (Some(key(M_STR)), 3.0, 0, 6)
    );
    let (r, p) = s.raw_with_plugin(&key(PB), &b).unwrap().unwrap();
    assert_eq!(
        rec::spell_list(&r, s.order(), p).unwrap(),
        vec![key(BASE_AB)]
    );
    // A wrong type and a wrong size are errors.
    assert!(rec::Ingestible::decode(&r, s.order(), p).is_err());
    let mut bad = s.raw(&key(RADSRC), &b).unwrap().unwrap();
    let efit = bad
        .subrecords
        .iter()
        .position(|x| x.signature == *b"EFIT")
        .unwrap();
    bad.subrecords[efit].signature = *b"XXXX";
    assert!(rec::effect_list(&bad, s.order(), 0).is_err());
}

#[test]
fn without_their_rules_entries_leave_their_actor_values_open() {
    let s = store();
    let mut w = world(
        &s,
        Switches {
            on: true,
            ..Switches::default()
        },
    );
    let p = Holder::Player;
    effects::consume(&s, MAX, &mut w, &p, &key(CHEM_A), &mut effects::no_facts);
    // No clock for the durations: both entries open their actor values.
    assert!(value(&s, &mut w, &p, STR).is_err());
    assert!(value(&s, &mut w, &p, HP).is_err());
    let open: Vec<_> = w
        .effects
        .active
        .iter()
        .map(|a| match &a.change {
            Change::Open(why) => why.clone(),
            c => format!("{c:?}"),
        })
        .collect();
    assert!(
        open.iter().all(|x| x.contains("--effect-duration-real")),
        "{open:?}"
    );
    // The addiction without a seed: the spell open.
    effects::consume(&s, MAX, &mut w, &p, &key(CHEM_B), &mut effects::no_facts);
    assert_eq!(
        effects::has_spell(&s, MAX, &mut w, &p, &rk(ADDICT)),
        Err(effects::ADDICTION_OPEN)
    );
    // Without the clock rule, presence after the start is open too.
    w.effects.sw.natives = true;
    assert!(effects::has_magic_effect(&s, MAX, &mut w, &p, &rk(M_STR)).is_err());
}

#[test]
fn layers_signs_order_and_stacking_follow_their_switches() {
    let s = store();
    let p = Holder::Player;
    let mut sw = all_on();
    sw.layer = None;
    sw.layer_for.clear();
    sw.order_record = false;
    sw.stack = None;
    sw.sign_detrimental = false;
    let mut w = world(&s, sw);
    w.runstate.avs.damage(&p, &rk(HP), 30.0);
    // No layer named: the healing rate is open.
    effects::consume(&s, MAX, &mut w, &p, &key(CHEM_A), &mut effects::no_facts);
    assert!(value(&s, &mut w, &p, HP).is_err());
    // The Strength entry moved the modifier: 5 + 2.
    assert_eq!(value(&s, &mut w, &p, STR), Ok(7.0));
    // Two entries of one list on health without the order rule: open.
    let mut w2 = world(&s, {
        let mut x = all_on();
        x.order_record = false;
        x
    });
    effects::consume(&s, MAX, &mut w2, &p, &key(CHEM_C), &mut effects::no_facts);
    assert!(w2
        .effects
        .lines
        .iter()
        .all(|(_, l)| l.contains("--effect-order-record")));
    // With it: 5 then 3 restored, from 30 damage: 105 - 22.
    let mut w3 = world(&s, all_on());
    w3.runstate.avs.damage(&p, &rk(HP), 30.0);
    effects::consume(&s, MAX, &mut w3, &p, &key(CHEM_C), &mut effects::no_facts);
    assert_eq!(value(&s, &mut w3, &p, HP), Ok(83.0));
    // Flag 0x4 on health outside EF1's health rule: open even under the
    // sign rule (measured on attributes, part C), open without it.
    effects::apply(
        &s,
        MAX,
        &mut w3,
        &p,
        &key(DETSP),
        effects::How::Cast,
        &mut effects::no_facts,
    );
    assert!(value(&s, &mut w3, &p, HP).is_err());
    assert!(w3
        .effects
        .lines
        .last()
        .unwrap()
        .1
        .contains("other than an attribute"));
    effects::apply(
        &s,
        MAX,
        &mut w,
        &p,
        &key(DETSP),
        effects::How::Cast,
        &mut effects::no_facts,
    );
    assert!(w
        .effects
        .lines
        .last()
        .unwrap()
        .1
        .contains("--effect-sign-detrimental"));
    // The same effect again while active, without a stacking rule: open.
    effects::consume(&s, MAX, &mut w, &p, &key(CHEM_B), &mut effects::no_facts);
    assert!(value(&s, &mut w, &p, STR).is_err());
    // Refresh: the first ends, the second runs.
    let mut w4 = world(&s, {
        let mut x = all_on();
        x.stack = Some(Stack::Refresh);
        x
    });
    effects::consume(&s, MAX, &mut w4, &p, &key(CHEM_A), &mut effects::no_facts);
    at(&mut w4, 1.0);
    effects::consume(&s, MAX, &mut w4, &p, &key(CHEM_B), &mut effects::no_facts);
    assert_eq!(value(&s, &mut w4, &p, STR), Ok(8.0));
    at(&mut w4, 7.0);
    assert_eq!(value(&s, &mut w4, &p, STR), Ok(5.0));
    // Archetype 34: open whatever the switches.
    effects::apply(
        &s,
        MAX,
        &mut w4,
        &p,
        &key(SP34),
        effects::How::Cast,
        &mut effects::no_facts,
    );
    assert!(value(&s, &mut w4, &p, STR).is_err());
    assert!(w4.effects.lines.last().unwrap().1.contains("archetype 34"));
}

#[test]
fn spells_at_the_start_addspell_and_functions_214_and_264() {
    let s = store();
    let p = Holder::Player;
    let mut w = world(&s, all_on());
    // The start lists: the base's and the race's.
    assert_eq!(
        effects::has_spell(&s, MAX, &mut w, &p, &rk(BASE_AB)),
        Ok(true)
    );
    assert_eq!(
        effects::has_spell(&s, MAX, &mut w, &p, &rk(RACE_AB)),
        Ok(true)
    );
    assert_eq!(
        effects::has_spell(&s, MAX, &mut w, &p, &rk(RADSRC)),
        Ok(false)
    );
    assert_eq!(
        effects::has_magic_effect(&s, MAX, &mut w, &p, &rk(M_AB)),
        Ok(true)
    );
    assert_eq!(
        effects::has_magic_effect(&s, MAX, &mut w, &p, &rk(M_STR)),
        Ok(false)
    );
    let t = Holder::Ref(key(A2));
    assert!(effects::has_spell(&s, MAX, &mut w, &t, &rk(BASE_AB)).is_err());
    // AddSpell under the constant rule: the modifier for as long.
    effects::add_spell(&s, MAX, &mut w, &p, &key(ADDICT), &mut effects::no_facts);
    at(&mut w, 100.0);
    assert_eq!(value(&s, &mut w, &p, PER), Ok(-1.0));
    assert_eq!(
        effects::has_spell(&s, MAX, &mut w, &p, &rk(ADDICT)),
        Ok(true)
    );
    effects::end_spell(&mut w, &p, &rk(ADDICT), true);
    assert_eq!(value(&s, &mut w, &p, PER), Ok(0.0));
    assert_eq!(
        effects::has_spell(&s, MAX, &mut w, &p, &rk(ADDICT)),
        Ok(false)
    );
    // A removed start spell takes its effect with it.
    effects::end_spell(&mut w, &p, &rk(RACE_AB), true);
    assert_eq!(
        effects::has_magic_effect(&s, MAX, &mut w, &p, &rk(M_AB)),
        Ok(false)
    );
    // The new-game facts of cond_blockers: only with the reading.
    let mut off = StaticFacts::new_game(&s, MAX);
    assert!(off.has_spell(&Party::Player, &rk(BASE_AB)).is_err());
    let mut f = StaticFacts::new_game(&s, MAX)
        .with_player_base(key(PB))
        .with_effect_start();
    assert_eq!(f.has_spell(&Party::Player, &rk(BASE_AB)), Ok(true));
    assert_eq!(f.has_magic_effect(&Party::Player, &rk(M_AB)), Ok(true));
    assert_eq!(
        f.has_magic_effect(&Party::Record(key(A1)), &rk(M_AB)),
        Ok(true)
    );
    assert!(f.has_spell(&Party::Record(key(A2)), &rk(RACE_AB)).is_err());
}

fn native(script: &str, name: &str, receiver: usize, args: Vec<Val>) -> NativeCall {
    NativeCall {
        script: script.into(),
        name: name.into(),
        receiver: Some(Val::Object(receiver)),
        instance: None,
        args,
        param_types: Vec::new(),
        return_type: "none".into(),
    }
}

#[test]
fn the_quest_host_applies_casts_and_evaluates_effect_conditions_on_the_target() {
    let s = store();
    let b = Budget::new(MAX);
    let mut l = super::quest::library();
    let mut host = QuestHost::new(&s, MAX);
    host.cond.switches.state_on(214);
    let mut vm = Vm::new(&mut l, &mut host);
    let pl = vm.world.player("actor");
    let spell = crate::data::record_object(&mut vm.world, &s, &key(CONDSP), "spell", &b).unwrap();
    let chem = crate::data::record_object(&mut vm.world, &s, &key(CHEM_A), "potion", &b).unwrap();
    let str_fx =
        crate::data::record_object(&mut vm.world, &s, &key(M_STR), "magiceffect", &b).unwrap();
    vm.world.runstate.avs = avs(&s);
    vm.world.effects.sw = Switches {
        on: true,
        duration_real: true,
        recover_modifier: true,
        conditions_at_start: true,
        natives: true,
        ..Switches::default()
    };
    let cast = native(
        "spell",
        "cast",
        spell,
        vec![Val::Object(pl), Val::Object(pl)],
    );
    // Function 214 of M_STR on the target: no start state, open.
    let _ = vm.host.call(&cast, &mut vm.world);
    let lines: Vec<String> = vm.world.effects.lines.iter().map(|x| x.1.clone()).collect();
    assert!(
        lines[0].contains("conditions are undetermined"),
        "{lines:?}"
    );
    assert!(lines[1].contains("function 45"), "{lines:?}");
    // With the start state: false, the entry skipped (after the first
    // cast's open applications ended).
    vm.world.now[0] = 20.0;
    vm.world.effects.sw.start_spell_lists = true;
    vm.world.effects.lines.clear();
    let _ = vm.host.call(&cast, &mut vm.world);
    assert_eq!(
        vm.world.effects.counts["entries\tskipped: their conditions are false"],
        1
    );
    // After the chem: true, Perception +1 for 10 s.
    let eq = native("actor", "equipitem", pl, vec![Val::Object(chem)]);
    let _ = vm.host.call(&eq, &mut vm.world);
    let has = native("actor", "hasmagiceffect", pl, vec![Val::Object(str_fx)]);
    assert!(matches!(
        vm.host.call(&has, &mut vm.world),
        Reply::Value(Val::Bool(true))
    ));
    vm.world.effects.lines.clear();
    let _ = vm.host.call(&cast, &mut vm.world);
    assert!(
        vm.world.effects.lines[0].1.contains("modifier +1"),
        "{:?}",
        vm.world.effects.lines
    );
    // Perception stays open: the first cast's open application opened it,
    // and only a SetValue closes an open value.
    assert!(vm
        .world
        .runstate
        .avs
        .value(&s, MAX, &Holder::Player, &rk(PER), &mut Used::new())
        .is_err());
    assert_eq!(
        effects::has_magic_effect(&s, MAX, &mut vm.world, &Holder::Player, &rk(M_PER_C)),
        Ok(true)
    );
    vm.world.now[0] = 31.0;
    assert!(matches!(
        vm.host.call(&has, &mut vm.world),
        Reply::Value(Val::Bool(false))
    ));
}

/// One line of the timeline: each actor value's value or its reason, and
/// the rules the reading and the applications on it relied on.
fn timeline_line(s: &Store, w: &mut crate::world::World, t: f64) -> String {
    at(w, t);
    effects::advance(w);
    let p = Holder::Player;
    let mut parts = Vec::new();
    for (word, id) in [
        ("strength", STR),
        ("health", HP),
        ("rads", RADS),
        ("carry weight", CW),
    ] {
        let mut used = Used::new();
        let v = w.runstate.avs.value(s, MAX, &p, &rk(id), &mut used);
        let mut rs: Vec<&str> = effects::rules_on(w, &p, &rk(id));
        for u in used {
            if !rs.contains(&u) {
                rs.push(u);
            }
        }
        parts.push(match v {
            Ok(x) => format!("{word} {x} [{}]", rs.join(" ")),
            Err(why) => format!("{word} open: {why}"),
        });
    }
    format!("t={t:>4}: {}", parts.join("; "))
}

/// The headless timeline (`spec/effects.md`): the player, damaged 30, takes
/// chem A (Strength +2 for 10 s with flag 0x2, health 5 a second for 4 s)
/// at 0, a radiation source (rads 10 a second for 3 s) at 2 and chem B
/// (Strength +3 for 6 s, addiction chance 0.5) at 5, every model switch
/// on; then the same without the stacking rule.
#[test]
fn headless_timeline_two_chems_and_a_radiation_source() {
    let s = store();
    let p = Holder::Player;
    let mut out = Vec::new();
    for stack in [Some(Stack::Add), None] {
        let mut sw = all_on();
        sw.stack = stack;
        let mut w = world(&s, sw);
        w.runstate.avs.damage(&p, &rk(HP), 30.0);
        out.push(format!(
            "## stacking: {}",
            match stack {
                Some(_) => "effect_stack_add_v1",
                None => "no rule (--effect-stack not given)",
            }
        ));
        for t in 0..=12 {
            let t = f64::from(t);
            at(&mut w, t);
            match t as u32 {
                0 => effects::consume(&s, MAX, &mut w, &p, &key(CHEM_A), &mut effects::no_facts),
                2 => {
                    effects::apply(
                        &s,
                        MAX,
                        &mut w,
                        &p,
                        &key(RADSRC),
                        effects::How::Cast,
                        &mut effects::no_facts,
                    );
                }
                5 => effects::consume(&s, MAX, &mut w, &p, &key(CHEM_B), &mut effects::no_facts),
                _ => {}
            }
            out.push(timeline_line(&s, &mut w, t));
            let str_now = value(&s, &mut w, &p, STR);
            match (stack.is_some(), t as u32) {
                // Strength 5 + 2 + 3 between 5 and 10, then 5 + 3, then 5.
                (true, 7) => assert_eq!(str_now, Ok(10.0)),
                (true, 10) => assert_eq!(str_now, Ok(8.0)),
                (true, 12) => assert_eq!(str_now, Ok(5.0)),
                (false, 7) => assert!(str_now.is_err()),
                // Carry weight: Strength carries a modifier, not measured.
                (_, 3) => assert!(value(&s, &mut w, &p, CW).is_err()),
                _ => {}
            }
        }
        out.push("## the model's lines".into());
        for (t, l) in &w.effects.lines {
            out.push(format!("  {t} s: {l}"));
        }
        if stack.is_some() {
            // Health: 30 damage healed by 20 over 4 s, then rads 30 at a
            // maximum of 105: EF1 read the cut at 1000 only (where less and
            // a share agree; PK1 reported a share at 10,000), so the health
            // is open. Before the rads: 105 - 30 + 20 would be 95.
            assert_eq!(value(&s, &mut w, &p, RADS), Ok(30.0));
            assert_eq!(
                value(&s, &mut w, &p, HP),
                Err(crate::avstore::RADS_OUTSIDE_EF1)
            );
        }
    }
    let text = out.join("\n");
    assert!(text.contains(rules::EFFECT_RADS_CUT));
    assert!(text.contains("addiction draw 1"));
    println!("{text}");
}

#[test]
fn the_switches_parse_count_their_words_and_need_the_model() {
    let words = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<String>>();
    let mut a = words(&["--effect-instant"]);
    assert!(Switches::take(&mut a).is_err());
    let mut a = words(&["--effects", "--effect-addspell-constant"]);
    assert!(Switches::take(&mut a).is_err(), "needs the natives");
    let mut a = words(&[
        "x",
        "--effects",
        "--effect-change-layer",
        "damage",
        "--effect-change-layer-for",
        "test.esm:000906",
        "modifier",
        "--effect-stack",
        "add",
        "--effect-addiction-seed",
        "7",
        "--effect-natives",
        "--effect-addspell-constant",
    ]);
    let n = a.len();
    let sw = Switches::take(&mut a).unwrap();
    assert_eq!(a, vec!["x".to_string()]);
    assert_eq!(sw.words(), n - 1);
    assert_eq!(sw.layer, Some(Layer::Damage));
    assert_eq!(sw.census_lines().len(), 7);
    assert_eq!(Switches::default().census_lines().len(), 0);
    let _ = End::Now;
}

#[test]
fn every_rule_of_the_effect_step_is_registered_with_ef1s_status() {
    for r in [
        rules::EFFECT_LAYER_DAMAGE,
        rules::EFFECT_LAYER_MODIFIER,
        rules::EFFECT_ORDER_RECORD,
        rules::EFFECT_START_EFFECTS,
        rules::EFFECT_OTHER_ACTORS,
        rules::EFFECT_STACK_OTHER_SOURCE,
        rules::EFFECT_ADDSPELL_ABILITY,
        rules::EFFECT_ADDICTION_ODDS_FIT,
    ] {
        assert_eq!(rules::status(r), Some("pending"), "{r}");
        assert!(rules::ALL.contains(&r), "{r}");
    }
    for r in rules::MEASURED_EF1 {
        assert!(
            matches!(rules::status(r), Some("supported" | "observed")),
            "{r}"
        );
        assert!(
            rules::MEASURED.contains(&r) && !rules::ALL.contains(&r),
            "{r}"
        );
    }
    for r in [
        rules::EFFECT_STACK_REFRESH,
        rules::EFFECT_CONDITIONS_AT_START,
        rules::EFFECT_ADDICTION_CHANCE,
        rules::EFFECT_ADDSPELL_CONSTANT,
    ] {
        assert_eq!(rules::status(r), Some("refuted"), "{r}");
        assert!(
            !rules::MEASURED.contains(&r) && !rules::ALL.contains(&r),
            "{r}"
        );
    }
}
