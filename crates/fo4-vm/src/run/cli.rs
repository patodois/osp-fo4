//! The command line of `quest_run`: [`parse`] reads it into a [`Command`],
//! [`Command::run`] opens the data and runs the mode.
use super::*;
use std::path::PathBuf;

/// What the command line sets besides [`Options`] and [`Then`]: the
/// condition evaluator's switches and the caller's assumptions, the scene
/// clock, and the timeline's file. Each run reads them from here (the
/// example once kept them per thread).
#[derive(Clone)]
pub struct Settings {
    /// The condition evaluator switches (`--no-cond-fn-N`,
    /// `--no-cond-run-on`) and the caller's assumptions (`--assume-cond
    /// N=VALUE`).
    pub cond: (crate::cond::Switches, BTreeMap<u16, f32>),
    /// The caller's assumptions scoped to one quest's records
    /// (`--assume-cond-for QUEST N=VALUE`).
    pub cond_for: BTreeMap<String, BTreeMap<u16, f32>>,
    /// The scene clock and the caller's assumptions as the command line
    /// gives them; [`Command::run`] turns it on (with the voice files'
    /// seconds unless `--no-line-audio`) when `--scene-clock N` is given,
    /// and leaves the default clock otherwise.
    pub clock: scene::Clock,
    /// Lines timed by their audio (not `--no-line-audio`).
    pub line_audio: bool,
    /// `--timeline FILE`: the new-game run writes its timeline there.
    pub timeline: Option<PathBuf>,
    /// The groups of kind 10, read by [`Command::run`] when scenes are on.
    pub groups: Option<Rc<scene::Groups>>,
}

/// A parsed command line: `MANIFEST MODE ARG` and the switches.
pub struct Command {
    pub manifest: PathBuf,
    /// `stages`, `new-game`, `fragments`, `scenes`, or a quest's editor ID.
    pub mode: String,
    /// OUT_DIR, or the stage of `QUEST STAGE`.
    pub arg: String,
    pub options: Options,
    pub then: Then,
    pub settings: Settings,
}

/// Parses and runs a `quest_run` command line (without the program's
/// name); a new-game run with the scene clock on is stepped by `stepper`
/// when one is given ([`Stepper`]).
pub fn main_with(
    args: Vec<String>,
    seconds: HeaderSeconds,
    stepper: Option<&mut dyn Stepper>,
) -> Result<(), E> {
    parse(args)?.run(seconds, stepper)
}

/// Reads a `quest_run` command line (without the program's name). Every
/// usage error is named here; the data is not opened.
pub fn parse(mut a: Vec<String>) -> Result<Command, E> {
    let flag = |a: &mut Vec<String>, f: &str| {
        let on = a.iter().any(|x| x == f);
        a.retain(|x| x != f);
        on
    };
    // The measured preset (`crate::preset`, `--measured`): its switches
    // join the command line before anything reads it.
    let measured = crate::preset::Measured::expand(&mut a)?;
    let mut timeline = None;
    if let Some(i) = a.iter().position(|x| x == "--timeline") {
        let f = a.get(i + 1).cloned().ok_or("--timeline FILE")?;
        timeline = Some(PathBuf::from(f));
        a.drain(i..i + 2);
    }
    let no_custom = flag(&mut a, "--no-custom");
    let custom_nested = flag(&mut a, "--custom-nested");
    let opts = Options {
        nested: !flag(&mut a, "--queued"),
        conditions: !flag(&mut a, "--no-conditions"),
        stage_event: !flag(&mut a, "--no-stage-event"),
        remote: !flag(&mut a, "--no-remote"),
        custom: match (no_custom, custom_nested) {
            (true, _) => None,
            (false, true) => Some(CustomOrder::Nested),
            (false, false) => Some(CustomOrder::Queued),
        },
        story: !flag(&mut a, "--no-story"),
        enable_chain: !flag(&mut a, "--no-enable-chain"),
        scenes: !flag(&mut a, "--no-scenes"),
        scenes_with_quest: !flag(&mut a, "--no-scenes-with-quest"),
        stage_fields: flag(&mut a, "--stage-fields"),
        action_conditions: flag(&mut a, "--cond-550-clock"),
        location_fills: flag(&mut a, "--alias-location-refs"),
        line_fields: flag(&mut a, "--line-stage-fields"),
        lines: crate::line::Switches {
            fragments: flag(&mut a, "--line-fragments"),
            start_scene: flag(&mut a, "--line-start-scene"),
        },
        none_arrays: crate::NoneArrays {
            length: flag(&mut a, "--none-array-length"),
            read: flag(&mut a, "--none-array-read"),
            find: flag(&mut a, "--none-array-find"),
            change: flag(&mut a, "--none-array-change"),
        },
        child_flag_ignored: flag(&mut a, "--enable-child-flag-ignored"),
        action_percent: flag(&mut a, "--cond-131-clock"),
        conditions_end: flag(&mut a, "--phase-conditions-end"),
        texts_ignore_case: flag(&mut a, "--text-equal-ignore-case"),
        auto_state_inherited: flag(&mut a, "--auto-state-inherited"),
        property_implicit_instance: flag(&mut a, "--property-implicit-instance"),
        stage_current_highest: flag(&mut a, "--stage-current-highest"),
        scene_subject_player: flag(&mut a, "--scene-subject-player"),
        cast_none: flag(&mut a, "--cast-none-not-of-type"),
    };
    let mut switches = crate::cond::Switches::all();
    let mut assume: BTreeMap<u16, f32> = BTreeMap::new();
    a.retain(|x| {
        if let Some(n) = x
            .strip_prefix("--no-cond-fn-")
            .and_then(|n| n.parse::<u16>().ok())
        {
            switches.off(n);
            false
        } else if x == "--no-cond-run-on" {
            switches.run_on_off = true;
            false
        } else {
            true
        }
    });
    // C1's readings (`cond::C1`, off by default; every mode).
    switches.c1 = crate::cond::C1::take(&mut a);
    // The conditions state step's readings (`--cond-fn-N`, off by default).
    let mut unknown_state = None;
    a.retain(
        |x| match x.strip_prefix("--cond-fn-").map(str::parse::<u16>) {
            Some(Ok(n)) => {
                if !switches.state_on(n) {
                    unknown_state = Some(n);
                }
                false
            }
            _ => true,
        },
    );
    if let Some(n) = unknown_state {
        return Err(format!(
            "--cond-fn-{n}: the state step reads only functions {}",
            crate::cond::STATE
                .iter()
                .map(|(f, _)| f.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )
        .into());
    }
    while let Some(i) = a.iter().position(|x| x == "--assume-cond") {
        let v = a.get(i + 1).cloned().ok_or("--assume-cond N=VALUE")?;
        let (f, x) = v.split_once('=').ok_or("--assume-cond N=VALUE")?;
        assume.insert(f.parse()?, x.parse()?);
        a.drain(i..i + 2);
    }
    let mut assume_for: BTreeMap<String, BTreeMap<u16, f32>> = BTreeMap::new();
    while let Some(i) = a.iter().position(|x| x == "--assume-cond-for") {
        let (Some(q), Some(v)) = (a.get(i + 1).cloned(), a.get(i + 2).cloned()) else {
            return Err("--assume-cond-for PLUGIN:OBJECTID N=VALUE".into());
        };
        let q = crate::player::parse_key(&q).ok_or("--assume-cond-for PLUGIN:OBJECTID N=VALUE")?;
        let (f, x) = v
            .split_once('=')
            .ok_or("--assume-cond-for PLUGIN:OBJECTID N=VALUE")?;
        assume_for
            .entry(crate::bind::record_key(&q))
            .or_default()
            .insert(f.parse()?, x.parse()?);
        a.drain(i..i + 3);
    }
    // The words the new-game switches and assumptions take (counted, so
    // that another mode given one of them refuses it instead of ignoring it).
    let before_new_game = a.len();
    let mut then = Then {
        next_blockers: flag(&mut a, "--next-blockers"),
        recheck: flag(&mut a, "--scene-recheck").then(|| std::cell::Cell::new(0)),
        recheck_variables: flag(&mut a, "--scene-recheck-variables"),
        outer_calls: flag(&mut a, "--setters-outer-calls"),
        unique_fills: flag(&mut a, "--alias-unique-actors"),
        player_no_record: flag(&mut a, "--player-no-record"),
        location_distinct: flag(&mut a, "--location-refs-distinct"),
        location_placed: flag(&mut a, "--alias-location-placed-refs"),
        location_shared: flag(&mut a, "--location-refs-shared"),
        hit_events: flag(&mut a, "--hit-events"),
        hit_init: flag(&mut a, "--hit-init-registrations"),
        combat_events: flag(&mut a, "--combat-state-events"),
        death_events: flag(&mut a, "--death-events"),
        dead_state: flag(&mut a, "--dead-state"),
        combat_natives: flag(&mut a, "--combat-state-natives"),
        global_values: flag(&mut a, "--global-values"),
        global_value_undetermined: flag(&mut a, "--global-value-undetermined"),
        census_run_state: flag(&mut a, "--census-run-state"),
        lock_state: flag(&mut a, "--lock-state"),
        activation_state: flag(&mut a, "--activation-state"),
        lock_events: flag(&mut a, "--lock-events"),
        lock_events_script: flag(&mut a, "--lock-events-script"),
        terminal_fragments: flag(&mut a, "--terminal-fragments"),
        item_added_events: flag(&mut a, "--item-added-events"),
        inventory_filter_init: flag(&mut a, "--inventory-filter-init"),
        item_added_counts: flag(&mut a, "--item-added-counts"),
        perks_base: flag(&mut a, "--perks-base"),
        factions_base: flag(&mut a, "--factions-base"),
        faction_ranks: flag(&mut a, "--faction-ranks"),
        base_sex: flag(&mut a, "--base-sex"),
        perks_actors: flag(&mut a, "--perks-actors"),
        alias_created: flag(&mut a, "--alias-created-refs"),
        alias_external: flag(&mut a, "--alias-external"),
        alias_match: flag(&mut a, "--alias-match-conditions"),
        alias_match_order: flag(&mut a, "--alias-match-order"),
        alias_match_loaded: flag(&mut a, "--alias-match-loaded"),
        alias_match_allow_disabled: flag(&mut a, "--alias-match-allow-disabled"),
        quest_start_event_refused: flag(&mut a, "--quest-start-event-refused"),
        global_constant_refused: flag(&mut a, "--global-constant-refused"),
        line_script_events: flag(&mut a, "--line-script-events"),
        quest_partial_previous: flag(&mut a, "--quest-partial-previous"),
        container_events: flag(&mut a, "--container-change-events"),
        location_events: flag(&mut a, "--location-change-events"),
        location_parents: flag(&mut a, "--location-parents"),
        timers_per_timer: flag(&mut a, "--timers-per-timer"),
        av_store: flag(&mut a, "--actor-values"),
        av_npc_plus_four: flag(&mut a, "--av-npc-attributes-plus-four"),
        av_npc_derived: flag(&mut a, "--av-npc-derived-dm1"),
        av_relative_floor: flag(&mut a, "--av-level-relative-floor"),
        inventories: flag(&mut a, "--inventories"),
        timeline_deaths: flag(&mut a, "--timeline-deaths"),
        timeline_sits: flag(&mut a, "--timeline-sits"),
        timeline_sequences: flag(&mut a, "--timeline-sequences"),
        cond_distance: flag(&mut a, "--cond-1-distance"),
        player_word: flag(&mut a, "--cond-player-word"),
        cond_player_sex: flag(&mut a, "--cond-70-player-sex"),
        activate_actors: flag(&mut a, "--activate-actors"),
        sit_events: flag(&mut a, "--sit-events"),
        sit_activate: flag(&mut a, "--activate-furniture-sits"),
        sit_in_use: flag(&mut a, "--furniture-in-use"),
        sit_activate_events: flag(&mut a, "--activate-furniture-events"),
        sit_activate_events_deliver: flag(&mut a, "--activate-furniture-events-deliver"),
        sit_end_other_activation: flag(&mut a, "--sit-end-other-activation"),
        sit_activate_get_up: flag(&mut a, "--activate-furniture-get-up"),
        sit_state: flag(&mut a, "--sit-state"),
        anim_start_settled: flag(&mut a, "--anim-graph-start-settled"),
        anim_sequence_case: flag(&mut a, "--anim-sequence-case"),
        player_base_object: flag(&mut a, "--player-base-object"),
        menu_events: flag(&mut a, "--menu-events"),
        keywords_records: flag(&mut a, "--keywords-records"),
        keywords_runtime: flag(&mut a, "--keywords-runtime"),
        collection_fills: flag(&mut a, "--collection-location-refs"),
        collection_unfilled_empty: flag(&mut a, "--collection-unfilled-empty"),
        anim: [
            flag(&mut a, "--anim-events"),
            flag(&mut a, "--anim-event-case"),
            flag(&mut a, "--anim-graphs"),
            flag(&mut a, "--anim-graph-keys"),
        ],
        talk: crate::talk::Switches {
            greeting: flag(&mut a, "--greeting-on-talk"),
            hello: flag(&mut a, "--hello-lines"),
            priority: flag(&mut a, "--dialogue-priority"),
            stage_fields: false,
            info_groups: flag(&mut a, "--info-groups"),
            hello_owed: flag(&mut a, "--hello-owed"),
        },
        ..Then::default()
    };
    while let Some(i) = a.iter().position(|x| x == "--cond-70-player-sex-for") {
        let q = a
            .get(i + 1)
            .and_then(|q| crate::player::parse_key(q))
            .ok_or("--cond-70-player-sex-for takes a quest as PLUGIN:OBJECTID")?;
        then.cond_player_sex_for.push(crate::bind::record_key(&q));
        a.drain(i..i + 2);
    }
    // The caller's button in message boxes.
    if let Some(i) = a.iter().position(|x| x == "--assume-message-button") {
        let v = a.get(i + 1).ok_or("--assume-message-button N")?;
        then.message_button = Some(v.parse()?);
        a.drain(i..i + 2);
    }
    // The caller's answer of whether the player is in combat.
    if let Some(i) = a.iter().position(|x| x == "--assume-player-in-combat") {
        let v = match a.get(i + 1).map(String::as_str) {
            Some("true") => true,
            Some("false") => false,
            _ => return Err("--assume-player-in-combat true|false".into()),
        };
        then.player_combat = Some(v);
        a.drain(i..i + 2);
    }
    // The caller's answer of whether a menu is open.
    if let Some(i) = a.iter().position(|x| x == "--assume-menu-mode") {
        let v = match a.get(i + 1).map(String::as_str) {
            Some("true") => true,
            Some("false") => false,
            _ => return Err("--assume-menu-mode true|false".into()),
        };
        then.menu_mode = Some(v);
        a.drain(i..i + 2);
    }
    // The caller's answer of animation event registrations.
    if let Some(i) = a.iter().position(|x| x == "--assume-anim-registration") {
        let v = match a.get(i + 1).map(String::as_str) {
            Some("true") => true,
            Some("false") => false,
            _ => return Err("--assume-anim-registration true|false".into()),
        };
        then.anim_registration = Some(v);
        a.drain(i..i + 2);
    }
    // The caller's assumed animation events: REF EVENT[@SECONDS].
    while let Some(i) = a.iter().position(|x| x == "--assume-anim-event") {
        let usage = "--assume-anim-event PLUGIN:OBJECTID|player EVENT[@SECONDS]";
        let key = a.get(i + 1).cloned().ok_or(usage)?;
        let v = a.get(i + 2).cloned().ok_or(usage)?;
        let (event, at) = match v.rsplit_once('@') {
            Some((e, t)) => (e.to_string(), Some(t.parse::<f64>()?)),
            None => (v, None),
        };
        then.actions.push(Caller {
            what: What::Anim(key, event),
            at,
            after: None,
        });
        a.drain(i..i + 3);
    }
    // The caller's graph events: REF EVENT[@SECONDS].
    while let Some(i) = a.iter().position(|x| x == "--assume-graph-event") {
        let usage = "--assume-graph-event PLUGIN:OBJECTID EVENT[@SECONDS]";
        let key = a.get(i + 1).cloned().ok_or(usage)?;
        let v = a.get(i + 2).cloned().ok_or(usage)?;
        let (event, at) = match v.rsplit_once('@') {
            Some((e, t)) => (e.to_string(), Some(t.parse::<f64>()?)),
            None => (v, None),
        };
        then.actions.push(Caller {
            what: What::Graph(key, event),
            at,
            after: None,
        });
        a.drain(i..i + 3);
    }
    // The caller's assumed actor moves: REF SPACE X Y Z@SECONDS.
    while let Some(i) = a.iter().position(|x| x == "--assume-actor-at") {
        let usage = "--assume-actor-at REF SPACE X Y Z@SECONDS";
        let v: Vec<String> = a.get(i + 1..i + 6).ok_or(usage)?.to_vec();
        let (z, t) = v[4].rsplit_once('@').ok_or(usage)?;
        let num = |s: &str| -> Result<f64, E> {
            let x: f64 = s.parse()?;
            if x.is_finite() {
                Ok(x)
            } else {
                Err("a number that is not finite".into())
            }
        };
        then.actor_moves.push(crate::track::ActorMove {
            t: num(t)?,
            actor: crate::player::parse_key(&v[0]).ok_or(usage)?,
            space: crate::player::parse_key(&v[1]).ok_or(usage)?,
            pos: [num(&v[2])?, num(&v[3])?, num(z)?],
        });
        a.drain(i..i + 6);
    }
    // The caller's fight events: REF[@SECONDS], REF TARGET STATE[@SECONDS],
    // REF KILLER[@SECONDS].
    while let Some(i) = a
        .iter()
        .position(|x| x == "--assume-hit" || x == "--assume-combat-state" || x == "--assume-death")
    {
        let usage = "--assume-hit REF[@SECONDS], --assume-combat-state REF TARGET|player STATE[@SECONDS], --assume-death REF KILLER|player[@SECONDS]";
        let n = match a[i].as_str() {
            "--assume-hit" => 1,
            "--assume-death" => 2,
            _ => 3,
        };
        let mut v: Vec<String> = a.get(i + 1..i + 1 + n).ok_or(usage)?.to_vec();
        let last = v.pop().ok_or(usage)?;
        let (body, at) = match last.rsplit_once('@') {
            Some((x, t)) => (x.to_string(), Some(t.parse::<f64>()?)),
            None => (last, None),
        };
        v.push(body);
        let what = match a[i].as_str() {
            "--assume-hit" => What::Hit(v[0].clone()),
            "--assume-death" => What::Death(v[0].clone(), v[1].clone()),
            _ => What::Combat(v[0].clone(), v[1].clone(), v[2].parse()?),
        };
        then.actions.push(Caller {
            what,
            at,
            after: None,
        });
        a.drain(i..i + 1 + n);
    }
    // The caller's hits under the damage model: ATTACKER TARGET KIND
    // AMOUNT[@SECONDS].
    while let Some(i) = a.iter().position(|x| x == "--assume-attack") {
        let usage =
            "--assume-attack ATTACKER|player TARGET|player physical|DMGT|weapon|melee|melee-power D|WEAPON[@SECONDS]";
        let mut v: Vec<String> = a.get(i + 1..i + 5).ok_or(usage)?.to_vec();
        let last = v.pop().ok_or(usage)?;
        let (body, at) = match last.rsplit_once('@') {
            Some((x, t)) => (x.to_string(), Some(t.parse::<f64>()?)),
            None => (last, None),
        };
        v.push(body);
        super::caller::attack_kind(&v[2], &v[3]).map_err(|_| usage)?;
        then.actions.push(Caller {
            what: What::Attack(v[0].clone(), v[1].clone(), v[2].clone(), v[3].clone()),
            at,
            after: None,
        });
        a.drain(i..i + 5);
    }
    // The distance past which the track ends the player's sit an
    // activation with events brought.
    if let Some(i) = a.iter().position(|x| x == "--sit-end-walk-events") {
        let v: f64 = a.get(i + 1).ok_or("--sit-end-walk-events UNITS")?.parse()?;
        if !(v.is_finite() && v > 0.0) {
            return Err("--sit-end-walk-events takes a positive distance".into());
        }
        then.sit_end_walk_events = Some(v);
        a.drain(i..i + 2);
    }
    // The distance past which the track ends the player's sit.
    if let Some(i) = a.iter().position(|x| x == "--sit-end-walk") {
        let v: f64 = a.get(i + 1).ok_or("--sit-end-walk UNITS")?.parse()?;
        if !(v.is_finite() && v > 0.0) {
            return Err("--sit-end-walk takes a positive distance".into());
        }
        then.sit_end_walk = Some(v);
        a.drain(i..i + 2);
    }
    // The caller's unlocks: REF[@SECONDS].
    while let Some(i) = a.iter().position(|x| x == "--assume-unlock") {
        let v = a
            .get(i + 1)
            .cloned()
            .ok_or("--assume-unlock PLUGIN:OBJECTID[@SECONDS]")?;
        let (body, at) = match v.rsplit_once('@') {
            Some((x, t)) => (x.to_string(), Some(t.parse::<f64>()?)),
            None => (v.clone(), None),
        };
        then.actions.push(Caller {
            what: What::Unlock(body),
            at,
            after: None,
        });
        a.drain(i..i + 2);
    }
    // The caller's item counts: HOLDER|player ITEM N.
    while let Some(i) = a.iter().position(|x| x == "--assume-item-count") {
        let usage = "--assume-item-count PLUGIN:OBJECTID|player PLUGIN:OBJECTID N";
        let v: Vec<String> = a.get(i + 1..i + 4).ok_or(usage)?.to_vec();
        let key = |s: &str| -> Result<String, E> {
            if s == "player" {
                return Ok(s.to_string());
            }
            let k = crate::player::parse_key(s).ok_or(usage)?;
            Ok(crate::bind::record_key(&k))
        };
        then.item_counts
            .push(((key(&v[0])?, key(&v[1])?), v[2].parse()?));
        a.drain(i..i + 4);
    }
    // The caller's terminal picks: REF ID[@SECONDS].
    while let Some(i) = a.iter().position(|x| x == "--assume-terminal-item") {
        let usage = "--assume-terminal-item PLUGIN:OBJECTID ID[@SECONDS]";
        let key = a.get(i + 1).cloned().ok_or(usage)?;
        let v = a.get(i + 2).cloned().ok_or(usage)?;
        let (id, at) = match v.rsplit_once('@') {
            Some((x, t)) => (x.to_string(), Some(t.parse::<f64>()?)),
            None => (v, None),
        };
        crate::player::parse_key(&key).ok_or(usage)?;
        then.actions.push(Caller {
            what: What::Terminal(key, id.parse()?),
            at,
            after: None,
        });
        a.drain(i..i + 3);
    }
    // The caller's items added: HOLDER|player ITEM N SOURCE[@SECONDS].
    while let Some(i) = a.iter().position(|x| x == "--assume-item-added") {
        let usage =
            "--assume-item-added PLUGIN:OBJECTID|player PLUGIN:OBJECTID N player|none[@SECONDS]";
        let v: Vec<String> = a.get(i + 1..i + 5).ok_or(usage)?.to_vec();
        let (source, at) = match v[3].rsplit_once('@') {
            Some((x, t)) => (x.to_string(), Some(t.parse::<f64>()?)),
            None => (v[3].clone(), None),
        };
        if source != "player" && source != "none" {
            return Err(usage.into());
        }
        if v[0] != "player" {
            crate::player::parse_key(&v[0]).ok_or(usage)?;
        }
        crate::player::parse_key(&v[1]).ok_or(usage)?;
        then.actions.push(Caller {
            what: What::ItemAdded(v[0].clone(), v[1].clone(), v[2].parse()?, source),
            at,
            after: None,
        });
        a.drain(i..i + 5);
    }
    // The caller's container changes: REF NEW OLD[@SECONDS], NEW and OLD a
    // holder, player or none.
    while let Some(i) = a.iter().position(|x| x == "--assume-container-change") {
        let usage = "--assume-container-change PLUGIN:OBJECTID PLUGIN:OBJECTID|player|none PLUGIN:OBJECTID|player|none[@SECONDS]";
        let v: Vec<String> = a.get(i + 1..i + 4).ok_or(usage)?.to_vec();
        let (old, at) = match v[2].rsplit_once('@') {
            Some((x, t)) => (x.to_string(), Some(t.parse::<f64>()?)),
            None => (v[2].clone(), None),
        };
        crate::player::parse_key(&v[0]).ok_or(usage)?;
        for h in [&v[1], &old] {
            if h != "player" && h != "none" {
                crate::player::parse_key(h).ok_or(usage)?;
            }
        }
        then.actions.push(Caller {
            what: What::ContainerChange(v[0].clone(), v[1].clone(), old),
            at,
            after: None,
        });
        a.drain(i..i + 4);
    }
    // The caller's location changes: ACTOR OLD NEW[@SECONDS], ACTOR player,
    // a placed actor or EDITOR_ID#ALIAS, OLD and NEW a location or none.
    while let Some(i) = a.iter().position(|x| x == "--assume-location-change") {
        let usage = "--assume-location-change PLUGIN:OBJECTID|EDITOR_ID#ALIAS|player PLUGIN:OBJECTID|none PLUGIN:OBJECTID|none[@SECONDS]";
        let v: Vec<String> = a.get(i + 1..i + 4).ok_or(usage)?.to_vec();
        let (new, at) = match v[2].rsplit_once('@') {
            Some((x, t)) => (x.to_string(), Some(t.parse::<f64>()?)),
            None => (v[2].clone(), None),
        };
        if v[0] != "player" && !v[0].contains('#') {
            crate::player::parse_key(&v[0]).ok_or(usage)?;
        }
        for l in [&v[1], &new] {
            if l != "none" {
                crate::player::parse_key(l).ok_or(usage)?;
            }
        }
        then.actions.push(Caller {
            what: What::LocationChange(v[0].clone(), v[1].clone(), new),
            at,
            after: None,
        });
        a.drain(i..i + 4);
    }
    // The caller's actor values: HOLDER|player AVIF N.
    while let Some(i) = a.iter().position(|x| x == "--assume-actor-value") {
        let usage = "--assume-actor-value PLUGIN:OBJECTID|player PLUGIN:OBJECTID N";
        let v: Vec<String> = a.get(i + 1..i + 4).ok_or(usage)?.to_vec();
        let key = |s: &str| -> Result<String, E> {
            if s == "player" {
                return Ok(s.to_string());
            }
            let k = crate::player::parse_key(s).ok_or(usage)?;
            Ok(crate::bind::record_key(&k))
        };
        let x: f32 = v[2].parse()?;
        if !x.is_finite() {
            return Err(usage.into());
        }
        then.actor_values.push(((key(&v[0])?, key(&v[1])?), x));
        a.drain(i..i + 4);
    }
    // The actor-value store's roles, the player's level and set values.
    while let Some(i) = a.iter().position(|x| x == "--actor-value-role") {
        let usage = "--actor-value-role health|action-points|carry-weight|strength|endurance|agility|perception|charisma|intelligence|luck|experience|rads|addiction-odds|addiction-count PLUGIN:OBJECTID";
        let v: Vec<String> = a.get(i + 1..i + 3).ok_or(usage)?.to_vec();
        let role = crate::avstore::Role::parse(&v[0]).ok_or(usage)?;
        let k = crate::player::parse_key(&v[1]).ok_or(usage)?;
        if then.av_roles.iter().any(|(r, _)| *r == role) {
            return Err(format!("--actor-value-role {} given twice", role.word()).into());
        }
        then.av_roles.push((role, crate::bind::record_key(&k)));
        a.drain(i..i + 3);
    }
    if let Some(i) = a.iter().position(|x| x == "--player-level") {
        let usage = "--player-level N (1 or more)";
        let n: i32 = a.get(i + 1).ok_or(usage)?.parse().map_err(|_| usage)?;
        if n < 1 {
            return Err(usage.into());
        }
        then.player_level = Some(n);
        a.drain(i..i + 2);
    }
    while let Some(i) = a.iter().position(|x| x == "--set-actor-value") {
        let usage = "--set-actor-value PLUGIN:OBJECTID|player PLUGIN:OBJECTID N";
        let v: Vec<String> = a.get(i + 1..i + 4).ok_or(usage)?.to_vec();
        let key = |s: &str| -> Result<String, E> {
            if s == "player" {
                return Ok(s.to_string());
            }
            let k = crate::player::parse_key(s).ok_or(usage)?;
            Ok(crate::bind::record_key(&k))
        };
        let x: f32 = v[2].parse()?;
        if !x.is_finite() {
            return Err(usage.into());
        }
        then.set_actor_values.push(((key(&v[0])?, key(&v[1])?), x));
        a.drain(i..i + 4);
    }
    // The inventory model's seed and set counts.
    if let Some(i) = a.iter().position(|x| x == "--item-leveled-seed") {
        let usage = "--item-leveled-seed SEED (an unsigned integer)";
        let n: u64 = a.get(i + 1).ok_or(usage)?.parse().map_err(|_| usage)?;
        then.item_seed = Some(n);
        a.drain(i..i + 2);
    }
    while let Some(i) = a.iter().position(|x| x == "--set-item-count") {
        let usage = "--set-item-count PLUGIN:OBJECTID|player PLUGIN:OBJECTID N";
        let v: Vec<String> = a.get(i + 1..i + 4).ok_or(usage)?.to_vec();
        let key = |s: &str| -> Result<String, E> {
            if s == "player" {
                return Ok(s.to_string());
            }
            let k = crate::player::parse_key(s).ok_or(usage)?;
            Ok(crate::bind::record_key(&k))
        };
        let n: i64 = v[2].parse().map_err(|_| usage)?;
        if n < 0 {
            return Err(usage.into());
        }
        then.set_item_counts.push(((key(&v[0])?, key(&v[1])?), n));
        a.drain(i..i + 4);
    }
    // IT1's readings of the inventory model (`invstore::Readings`).
    then.item_readings = crate::invstore::Readings::take(&mut a)?;
    // The damage model's switches (`damage::Switches`).
    then.damage = crate::damage::Switches::take(&mut a)?;
    // The effect model's switches (`effects::Switches`).
    then.effects = crate::effects::Switches::take(&mut a)?;
    // The perk model's switches (`perks::Switches`).
    then.perks = crate::perks::Switches::take(&mut a)?;
    // The caller's furniture use and menu events.
    while let Some(i) = a.iter().position(|x| {
        x == "--assume-sit" || x == "--assume-get-up" || x == "--assume-looks-menu-event"
    }) {
        let v = a.get(i + 1).cloned().ok_or(
            "--assume-sit and --assume-get-up take PLUGIN:OBJECTID[@SECONDS], --assume-looks-menu-event N[@SECONDS]",
        )?;
        let (body, at) = match v.rsplit_once('@') {
            Some((x, t)) => (x.to_string(), Some(t.parse::<f64>()?)),
            None => (v.clone(), None),
        };
        let what = match a[i].as_str() {
            "--assume-sit" => What::Sit(body, true),
            "--assume-get-up" => What::Sit(body, false),
            _ => What::Looks(body.parse()?),
        };
        then.actions.push(Caller {
            what,
            at,
            after: None,
        });
        a.drain(i..i + 2);
    }
    if let Some(i) = a.iter().position(|x| x == "--furniture-graph-events") {
        let usage = "--furniture-graph-events SIT_EVENT GET_UP_EVENT";
        let sit = a.get(i + 1).cloned().ok_or(usage)?;
        let up = a.get(i + 2).cloned().ok_or(usage)?;
        then.furniture_graph_events = Some((sit, up));
        a.drain(i..i + 3);
    }
    if let Some(i) = a.iter().position(|x| x == "--assume-player-sex") {
        let v = a.get(i + 1).ok_or("--assume-player-sex N")?;
        then.player_sex = Some(v.parse()?);
        a.drain(i..i + 2);
    }
    while let Some(i) = a.iter().position(|x| x == "--assume-menu") {
        let usage = "--assume-menu NAME open|close[@SECONDS]";
        let name = a.get(i + 1).cloned().ok_or(usage)?;
        let v = a.get(i + 2).cloned().ok_or(usage)?;
        let (how, at) = match v.rsplit_once('@') {
            Some((x, t)) => (x.to_string(), Some(t.parse::<f64>()?)),
            None => (v.clone(), None),
        };
        let opening = match how.as_str() {
            "open" => true,
            "close" => false,
            _ => return Err(usage.into()),
        };
        then.actions.push(Caller {
            what: What::Menu(name, opening),
            at,
            after: None,
        });
        a.drain(i..i + 3);
    }
    while let Some(i) = a.iter().position(|x| {
        x == "--player-base" || x == "--hello-distance-setting" || x == "--assume-line"
    }) {
        let v = a.get(i + 1).cloned().ok_or(
            "--player-base and --hello-distance-setting take an editor ID, --assume-line a line",
        )?;
        match a[i].as_str() {
            "--player-base" => then.player_base = Some(v),
            "--assume-line" => then.assume_lines.push(v),
            _ => then.hello_setting = Some(v),
        }
        a.drain(i..i + 2);
    }
    while let Some(i) = a.iter().position(|x| {
        x == "--then"
            || x == "--timers"
            || x == "--time-scale-global"
            || x == "--assume-talk"
            || crate::player::Action::from_switch(x).is_some()
    }) {
        let v = a.get(i + 1).cloned().ok_or(
            "--then, --timers, --time-scale-global and the --assume-<action> switches take a value",
        )?;
        // An optional `@SECONDS`: when the caller's action happens.
        let (body, at) = match v.rsplit_once('@') {
            Some((x, t)) if a[i] != "--timers" && a[i] != "--time-scale-global" => {
                (x.to_string(), Some(t.parse::<f64>()?))
            }
            _ => (v.clone(), None),
        };
        if let Some(action) = crate::player::Action::from_switch(&a[i]) {
            then.actions.push(Caller {
                what: What::Player(action, body),
                at,
                after: None,
            });
        } else if a[i] == "--assume-talk" {
            then.actions.push(Caller {
                what: What::Talk(body),
                at,
                after: None,
            });
        } else if a[i] == "--then" {
            let (q, n) = body
                .split_once(':')
                .ok_or("--then EDITOR_ID:STAGE[@SECONDS]")?;
            then.actions.push(Caller {
                what: What::Stage(q.to_string(), n.parse()?),
                at,
                after: None,
            });
        } else if a[i] == "--timers" {
            then.timers = v.parse()?;
        } else {
            then.time_scale = Some(v);
        }
        a.drain(i..i + 2);
    }
    // The player's track and the world model's readings (`crate::track`).
    let world_sw = crate::track::Switches {
        boxes: flag(&mut a, "--trigger-box"),
        spheres: flag(&mut a, "--trigger-sphere"),
        point: flag(&mut a, "--trigger-point"),
        instant: flag(&mut a, "--trigger-instant"),
        enabled: flag(&mut a, "--trigger-enabled"),
        order: flag(&mut a, "--trigger-order"),
        distance: flag(&mut a, "--distance-events"),
        distance_once: flag(&mut a, "--distance-once"),
        placed: flag(&mut a, "--placed-positions"),
        position_natives: flag(&mut a, "--position-natives"),
        cell_natives: flag(&mut a, "--cell-natives"),
        location_native: flag(&mut a, "--location-native"),
        assume_los: None,
        body: None,
        actors: flag(&mut a, "--actor-positions"),
        actor_triggers: flag(&mut a, "--actor-triggers"),
        moveto_target: flag(&mut a, "--moveto-target"),
        load_doors: flag(&mut a, "--load-doors"),
    };
    then.loads.enters = flag(&mut a, "--load-in-cell");
    then.loads.arrival = flag(&mut a, "--load-on-arrival");
    let mut world_sw = world_sw;
    let mut track_file = None;
    while let Some(i) = a.iter().position(|x| {
        x == "--track" || x == "--assume-los" || x == "--trigger-body" || x == "--load-grid"
    }) {
        let v = a.get(i + 1).cloned().ok_or(
            "--track FILE, --assume-los true|false, --trigger-body HEIGHT and --load-grid N take a value",
        )?;
        match a[i].as_str() {
            "--track" => track_file = Some(v),
            "--trigger-body" => world_sw.body = Some(v.parse()?),
            "--load-grid" => {
                let n: u32 = v.parse()?;
                if n > crate::load::MAX_GRID {
                    return Err(format!(
                        "--load-grid N takes at most {} (each load visits (2N+1)^2 squares)",
                        crate::load::MAX_GRID
                    )
                    .into());
                }
                then.loads.grid = Some(n);
            }
            _ => world_sw.assume_los = Some(v.parse()?),
        }
        a.drain(i..i + 2);
    }
    match track_file {
        Some(f) => {
            let text = std::fs::read_to_string(&f)?;
            then.track = Some((crate::track::Track::parse(&text)?, world_sw));
        }
        None if world_sw != crate::track::Switches::default() || then.loads.any() => {
            return Err("the world model's switches need --track FILE".into());
        }
        None => {}
    }
    if world_sw.point && world_sw.body.is_some() {
        return Err(
            "--trigger-point and --trigger-body are two readings of one thing: give one".into(),
        );
    }
    let mut new_game_words = before_new_game - a.len();
    // The scene clock and the caller's assumptions about scene actions.
    let mut clock = scene::Clock {
        timers: !flag(&mut a, "--no-timer-actions"),
        assume_packages: flag(&mut a, "--assume-packages-complete"),
        assume_start_scenes: flag(&mut a, "--assume-start-scene-actions"),
        assume_first_line: flag(&mut a, "--assume-first-line"),
        start_skipped: flag(&mut a, "--scene-actions-skipped-start"),
        npc_responses: flag(&mut a, "--npc-response-lines"),
        no_line_ends: flag(&mut a, "--no-line-holds-ends"),
        package_after_stop: flag(&mut a, "--package-moves-outlive-scene"),
        ..scene::Clock::default()
    };
    let line_audio = !flag(&mut a, "--no-line-audio");
    // The caller's assumptions scoped to one quest's scenes.
    while let Some(i) = a
        .iter()
        .position(|x| x == "--assume-player-choice-for" || x == "--assume-first-line-for")
    {
        let q = a
            .get(i + 1)
            .and_then(|q| crate::player::parse_key(q))
            .ok_or("--assume-player-choice-for and --assume-first-line-for take a scene or a quest as PLUGIN:OBJECTID")?;
        let q = crate::bind::record_key(&q);
        if a[i] == "--assume-first-line-for" {
            clock.first_line_for.insert(q);
            a.drain(i..i + 2);
        } else {
            let n: usize = a
                .get(i + 2)
                .ok_or("--assume-player-choice-for SCENE|QUEST N")?
                .parse()?;
            if n >= scene::PLAYER_CHOICES.len() {
                return Err("--assume-player-choice-for takes 0 to 3".into());
            }
            clock.choice_for.insert(q, n);
            a.drain(i..i + 3);
        }
    }
    while let Some(i) = a.iter().position(|x| {
        x == "--scene-clock"
            || x == "--assume-line-seconds"
            || x == "--assume-player-choice"
            || x == "--package-destinations"
    }) {
        let v = a.get(i + 1).cloned().ok_or(
            "--scene-clock, --assume-line-seconds, --assume-player-choice and --package-destinations take a value",
        )?;
        match a[i].as_str() {
            "--scene-clock" => then.scene_clock = v.parse()?,
            "--assume-line-seconds" => clock.assume_line_seconds = Some(v.parse()?),
            "--package-destinations" => {
                let n: f64 = v.parse()?;
                if !n.is_finite() || n < 0.0 {
                    return Err("--package-destinations takes seconds, not negative".into());
                }
                clock.package_arrival = Some(n);
            }
            _ => clock.assume_player_choice = Some(v.parse()?),
        }
        a.drain(i..i + 2);
    }
    let assumed = clock.assume_packages
        || clock.assume_start_scenes
        || clock.assume_line_seconds.is_some()
        || clock.assume_player_choice.is_some()
        || clock.assume_first_line
        || !clock.choice_for.is_empty()
        || !clock.first_line_for.is_empty()
        || clock.start_skipped
        || clock.npc_responses
        || clock.no_line_ends
        || opts.line_fields
        || opts.lines.fragments
        || opts.lines.start_scene;
    if then.scene_clock == 0 && (assumed || !clock.timers || !line_audio) {
        return Err("the scene action switches and assumptions need --scene-clock N".into());
    }
    if then.scene_clock == 0 && then.track.is_some() {
        return Err("--track needs --scene-clock N".into());
    }
    let talk_on = then.talk != crate::talk::Switches::default()
        || then.actions.iter().any(|x| matches!(x.what, What::Talk(_)));
    if talk_on && then.scene_clock == 0 {
        return Err("--greeting-on-talk, --hello-lines, --dialogue-priority and --assume-talk need --scene-clock N".into());
    }
    if clock.package_arrival.is_some() && !world_sw.actors {
        return Err("--package-destinations needs --track FILE and --actor-positions".into());
    }
    if clock.package_after_stop && clock.package_arrival.is_none() {
        return Err("--package-moves-outlive-scene needs --package-destinations SECONDS".into());
    }
    if then.talk.hello_owed && !then.talk.hello {
        return Err("--hello-owed needs --hello-lines".into());
    }
    if !then.actor_moves.is_empty() && !world_sw.actors {
        return Err("--assume-actor-at needs --track FILE and --actor-positions".into());
    }
    if then.talk.hello && (!world_sw.actors || then.hello_setting.is_none()) {
        return Err(
            "--hello-lines needs --track FILE, --actor-positions and --hello-distance-setting EDITOR_ID"
                .into(),
        );
    }
    let assumed_anim = then
        .actions
        .iter()
        .any(|x| matches!(x.what, What::Anim(..)));
    let assumed_menu = then
        .actions
        .iter()
        .any(|x| matches!(x.what, What::Menu(..) | What::Looks(_)));
    if (then.player_base_object || then.player_sex.is_some()) && then.player_base.is_none() {
        return Err(
            "--player-base-object and --assume-player-sex need --player-base EDITOR_ID".into(),
        );
    }
    if then.player_sex.is_some() && !then.player_base_object {
        return Err("--assume-player-sex needs --player-base-object".into());
    }
    if (then.location_distinct || then.location_placed) && !opts.location_fills {
        return Err(
            "--location-refs-distinct and --alias-location-placed-refs need --alias-location-refs"
                .into(),
        );
    }
    if then.cond_distance && then.track.is_none() {
        return Err("--cond-1-distance needs --track FILE".into());
    }
    // A gate also names the assumed actor moves of its actor at its
    // second (`--action-after-actor-moves`, `caller_actor_move_after_v1`).
    let before_gates = a.len();
    then.actor_move_gates = flag(&mut a, "--action-after-actor-moves");
    // The caller's gates: --action-after TARGET@SECONDS EDITOR_ID:STAGE.
    while let Some(i) = a.iter().position(|x| x == "--action-after") {
        let usage = "--action-after TARGET@SECONDS EDITOR_ID:STAGE (TARGET: the action's reference key, menu name, looks event number or EDITOR_ID:STAGE)";
        let target = a.get(i + 1).cloned().ok_or(usage)?;
        let gate = a.get(i + 2).cloned().ok_or(usage)?;
        let (target, at) = target.rsplit_once('@').ok_or(usage)?;
        let at: f64 = at.parse()?;
        let (q, n) = gate.rsplit_once(':').ok_or(usage)?;
        let n: i32 = n.parse()?;
        // Every timed caller action on that target at that second.
        let mut found = false;
        for x in then
            .actions
            .iter_mut()
            .filter(|x| x.at == Some(at) && x.target().eq_ignore_ascii_case(target))
        {
            x.after = Some((q.to_string(), n));
            found = true;
        }
        // Under `--action-after-actor-moves`: the assumed moves of that
        // actor at that second, each now a timed caller action held until
        // the stage (a move a gate already holds is matched above, as an
        // action is, and takes the later gate).
        if then.actor_move_gates {
            let moves: Vec<crate::track::ActorMove> = then
                .actor_moves
                .iter()
                .filter(|m| {
                    m.t == at && crate::bind::record_key(&m.actor).eq_ignore_ascii_case(target)
                })
                .filter(|m| {
                    !then
                        .actions
                        .iter()
                        .any(|x| matches!(&x.what, What::Move(h) if h == *m))
                })
                .cloned()
                .collect();
            for m in moves {
                then.actions.push(Caller {
                    what: What::Move(m),
                    at: Some(at),
                    after: Some((q.to_string(), n)),
                });
                found = true;
            }
        }
        if !found {
            then.unmatched_gates += 1;
        }
        a.drain(i..i + 3);
    }
    if then.actions.iter().any(|x| x.after.is_some()) && then.scene_clock == 0 {
        return Err("--action-after needs --scene-clock N".into());
    }
    // A held action's offset from its gate (`--action-after-offset`) and
    // the input's actions standing for written ones (`--input-action-at`).
    then.action_offset = flag(&mut a, "--action-after-offset");
    while let Some(i) = a.iter().position(|x| x == "--input-action-at") {
        let usage = "--input-action-at activate|open PLUGIN:OBJECTID@SECONDS";
        let action = match a.get(i + 1).map(String::as_str) {
            Some("activate") => crate::player::Action::Activate,
            Some("open") => crate::player::Action::Open,
            _ => return Err(usage.into()),
        };
        let v = a.get(i + 2).cloned().ok_or(usage)?;
        let (k, at) = v.rsplit_once('@').ok_or(usage)?;
        let k = crate::player::parse_key(k).ok_or(usage)?;
        let at: f64 = at.parse()?;
        if !at.is_finite() {
            return Err(usage.into());
        }
        then.input_written
            .push((action, crate::bind::record_key(&k), at));
        a.drain(i..i + 3);
    }
    new_game_words += before_gates - a.len();
    if then.action_offset && then.scene_clock == 0 {
        return Err("--action-after-offset needs --scene-clock N".into());
    }
    if !then.input_written.is_empty() && !then.action_offset {
        return Err("--input-action-at needs --action-after-offset".into());
    }
    if then.anim_registration.is_some() && !then.anim[0] {
        return Err("--assume-anim-registration needs --anim-events".into());
    }
    let assumed_sit = then.actions.iter().any(|x| matches!(x.what, What::Sit(..)));
    if (assumed_sit
        || then.sit_activate
        || then.sit_in_use
        || then.sit_activate_events
        || then.sit_activate_get_up
        || then.sit_state)
        && !then.sit_events
    {
        return Err("--assume-sit, --assume-get-up, --activate-furniture-sits, --activate-furniture-events, --activate-furniture-get-up, --furniture-in-use and --sit-state need --sit-events".into());
    }
    if then.furniture_graph_events.is_some()
        && (!then.anim[2]
            || !(then.sit_activate || then.sit_activate_events || then.sit_activate_get_up))
    {
        return Err("--furniture-graph-events needs --anim-graphs and a scripted activation reading (--activate-furniture-sits, --activate-furniture-events or --activate-furniture-get-up)".into());
    }
    let assumed = |f: fn(&What) -> bool| then.actions.iter().any(|x| f(&x.what));
    if (assumed(|w| matches!(w, What::Hit(_))) || then.hit_init) && !then.hit_events {
        return Err("--assume-hit and --hit-init-registrations need --hit-events".into());
    }
    if assumed(|w| matches!(w, What::Combat(..))) && !then.combat_events {
        return Err("--assume-combat-state needs --combat-state-events".into());
    }
    if assumed(|w| matches!(w, What::Death(..))) && !then.death_events {
        return Err("--assume-death needs --death-events".into());
    }
    if then.combat_natives && then.player_combat.is_some() {
        return Err(
            "--combat-state-natives and --assume-player-in-combat answer the same native: give one"
                .into(),
        );
    }
    if then.collection_unfilled_empty && !then.collection_fills {
        return Err("--collection-unfilled-empty needs --collection-location-refs".into());
    }
    if then.timers_per_timer && then.timers == 0 {
        return Err("--timers-per-timer needs --timers N".into());
    }
    if then.sit_activate_events_deliver && !then.sit_activate_events {
        return Err("--activate-furniture-events-deliver needs --activate-furniture-events".into());
    }
    if then.sit_end_other_activation && !then.sit_activate_events {
        return Err("--sit-end-other-activation needs --activate-furniture-events".into());
    }
    if then.sit_end_walk_events.is_some() && !then.sit_activate_events {
        return Err("--sit-end-walk-events needs --activate-furniture-events".into());
    }
    if then.sit_end_walk.is_some() && !then.sit_events {
        return Err("--sit-end-walk needs --sit-events".into());
    }
    if then.lock_events_script && !then.lock_state {
        return Err("--lock-events-script needs --lock-state".into());
    }
    if then.inventory_filter_init && !then.item_added_events {
        return Err("--inventory-filter-init needs --item-added-events".into());
    }
    if (!then.av_roles.is_empty()
        || then.player_level.is_some()
        || !then.set_actor_values.is_empty()
        || then.av_npc_plus_four
        || then.av_npc_derived
        || then.av_relative_floor)
        && !then.av_store
    {
        return Err(
            "--actor-value-role, --player-level, --set-actor-value, --av-npc-attributes-plus-four, --av-npc-derived-dm1 and --av-level-relative-floor need --actor-values".into(),
        );
    }
    if then.av_store {
        if then.player_base.is_none() {
            return Err("--actor-values needs --player-base EDITOR_ID".into());
        }
        if let Some(r) = crate::avstore::Role::ALL
            .into_iter()
            .find(|r| !then.av_roles.iter().any(|(x, _)| x == r))
        {
            return Err(format!(
                "--actor-values needs --actor-value-role for every measured role; {} is missing",
                r.word()
            )
            .into());
        }
    }
    if (then.item_seed.is_some() || !then.set_item_counts.is_empty()) && !then.inventories {
        return Err("--item-leveled-seed and --set-item-count need --inventories".into());
    }
    if then.item_readings.any() && !then.inventories {
        return Err("the inventory model's readings (--item-entry-chance and the others) need --inventories".into());
    }
    if then.damage.model && !(then.av_store && then.inventories) {
        return Err("--damage-model needs --actor-values and --inventories".into());
    }
    if then.damage.events && !(then.hit_events && then.death_events) {
        return Err("--damage-events needs --hit-events and --death-events".into());
    }
    if then.effects.on && !then.av_store {
        return Err("--effects needs --actor-values".into());
    }
    if then.perks.on && !(then.av_store && then.perks_base) {
        return Err("--perks needs --actor-values and --perks-base".into());
    }
    if (then.perks.abilities || then.perks.effect_magnitude || then.perks.effect_duration)
        && !then.effects.on
    {
        return Err(
            "--perk-abilities, --perk-effect-magnitude and --perk-effect-duration need --effects"
                .into(),
        );
    }
    if (then.perks.damage_dealt || then.perks.damage_taken || then.perks.damage_taken_pre)
        && !then.damage.model
    {
        return Err(
            "--perk-damage-dealt, --perk-damage-taken-pre and --perk-damage-taken need --damage-model"
                .into(),
        );
    }
    if then.effects.rads_cut
        && !then
            .av_roles
            .iter()
            .any(|(r, _)| *r == crate::avstore::Role::Rads)
    {
        return Err(
            "--effect-rads-cut-health needs --actor-value-role rads PLUGIN:OBJECTID".into(),
        );
    }
    if then.effects.addiction_odds
        && !then
            .av_roles
            .iter()
            .any(|(r, _)| *r == crate::avstore::Role::AddictionOdds)
    {
        return Err(
            "--effect-addiction-odds needs --actor-value-role addiction-odds PLUGIN:OBJECTID"
                .into(),
        );
    }
    if assumed(|w| matches!(w, What::Attack(..))) && !then.damage.model {
        return Err("--assume-attack needs --damage-model".into());
    }
    if then.inventories && then.player_base.is_none() {
        return Err("--inventories needs --player-base EDITOR_ID".into());
    }
    if then.perks_base && !then.player_base_object {
        return Err("--perks-base needs --player-base-object".into());
    }
    if switches.c1.keywords_base_form && !then.keywords_records {
        return Err("--keywords-base-form needs --keywords-records".into());
    }
    if switches.c1.rank_not_member && !(then.faction_ranks || switches.state(73)) {
        return Err("--faction-rank-not-member needs --faction-ranks or --cond-fn-73".into());
    }
    if switches.c1.place_current && !(switches.state(67) || switches.state(359)) {
        return Err("--cond-place-current needs --cond-fn-67 or --cond-fn-359".into());
    }
    if switches.c1.location_parents && !switches.state(359) {
        return Err("--cond-fn-359-parents needs --cond-fn-359".into());
    }
    if then.faction_ranks && !then.factions_base {
        return Err("--faction-ranks needs --factions-base".into());
    }
    if then.perks_actors && !then.perks_base {
        return Err("--perks-actors needs --perks-base".into());
    }
    if then.global_value_undetermined && !then.global_values {
        return Err("--global-value-undetermined needs --global-values".into());
    }
    if then.alias_match_order && !then.alias_match {
        return Err("--alias-match-order needs --alias-match-conditions".into());
    }
    if then.alias_match_loaded && !then.alias_match {
        return Err("--alias-match-loaded needs --alias-match-conditions".into());
    }
    if then.alias_match_allow_disabled && !then.alias_match {
        return Err("--alias-match-allow-disabled needs --alias-match-conditions".into());
    }
    if then.location_shared && !opts.location_fills {
        return Err("--location-refs-shared needs --alias-location-refs".into());
    }
    if assumed_menu && !then.menu_events {
        return Err("--assume-menu and --assume-looks-menu-event need --menu-events".into());
    }
    if (assumed_anim || then.anim[1]) && !then.anim[0] {
        return Err("--assume-anim-event and --anim-event-case need --anim-events".into());
    }
    if (opts.action_percent || opts.conditions_end) && then.scene_clock == 0 {
        return Err("--cond-131-clock and --phase-conditions-end need --scene-clock N".into());
    }
    if (then.anim_start_settled || then.anim_sequence_case) && !then.anim[2] {
        return Err(
            "--anim-graph-start-settled and --anim-sequence-case need --anim-graphs".into(),
        );
    }
    if then.anim[3] && !then.anim[2] {
        return Err("--anim-graph-keys needs --anim-graphs".into());
    }
    if !then.anim[2]
        && then
            .actions
            .iter()
            .any(|x| matches!(x.what, What::Graph(..)))
    {
        return Err("--assume-graph-event needs --anim-graphs".into());
    }
    if then.anim[2] && then.scene_clock == 0 {
        return Err("--anim-graphs needs --scene-clock N".into());
    }
    if then.scene_clock == 0 && then.actions.iter().any(|x| x.at.is_some()) {
        return Err("an action at a second (@SECONDS) needs --scene-clock N".into());
    }
    if clock
        .assume_player_choice
        .is_some_and(|n| n >= scene::PLAYER_CHOICES.len())
    {
        return Err("--assume-player-choice takes 0 to 3".into());
    }
    let usage = "quest_run MANIFEST (stages OUT_DIR | new-game OUT_DIR | fragments OUT_DIR | scenes OUT_DIR | QUEST STAGE) [--queued] [--no-conditions] [--no-stage-event] [--no-remote] [--no-custom | --custom-nested] [--no-story] [--no-enable-chain] [--no-scenes] [--no-scenes-with-quest] [--no-cond-fn-N]... [--no-cond-run-on] [--assume-cond N=VALUE]... [--assume-cond-for QUEST N=VALUE]...; fragments OUT_DIR and scenes OUT_DIR run every INFO, PACK and PERK fragment and start every scene in a fresh interpreter; new-game also takes --then EDITOR_ID:STAGE[@SECONDS] (repeated), --assume-activate, --assume-trigger-enter, --assume-trigger-leave and --assume-open PLUGIN:OBJECTID[@SECONDS] (repeated), --timers N and --time-scale-global EDITOR_ID, assumptions of the caller, --scene-recheck, --stage-fields, --cond-550-clock, --alias-location-refs and --next-blockers; new-game and scenes take --scene-clock N (advance the scene clock up to N times) with --no-timer-actions, --no-line-audio, --assume-line-seconds X with --no-line-holds-ends, --assume-player-choice N (0 to 3), --assume-player-choice-for SCENE|QUEST N and --assume-first-line-for SCENE|QUEST (as PLUGIN:OBJECTID, repeated; a scene's over its quest's), --assume-packages-complete, --assume-start-scene-actions, --line-stage-fields, --line-fragments, --line-start-scene and --assume-first-line; every mode takes --none-array-length, --none-array-read, --none-array-find, --none-array-change, --enable-child-flag-ignored, --text-equal-ignore-case, --auto-state-inherited, --stage-current-highest, --scene-subject-player and --cast-none-not-of-type; new-game with --scene-clock takes --track FILE (the player's track, lines SECONDS SPACE X Y Z [FACING]) with --trigger-box, --trigger-sphere, --trigger-point or --trigger-body HEIGHT, --trigger-instant, --trigger-enabled, --trigger-order, --distance-events, --distance-once, --placed-positions, --position-natives, --cell-natives, --location-native and --assume-los true|false, --actor-positions, --actor-triggers and --assume-actor-at REF SPACE X Y Z@SECONDS (repeated); new-game takes --alias-unique-actors, --player-base EDITOR_ID and --player-no-record, and with --scene-clock --assume-talk PLUGIN:OBJECTID[@SECONDS] (repeated), --greeting-on-talk, --hello-lines with --hello-distance-setting EDITOR_ID and --hello-owed, --dialogue-priority, --info-groups and --assume-line PLUGIN:OBJECTID (repeated); new-game with --track and --actor-positions takes --package-destinations SECONDS with --package-moves-outlive-scene; new-game takes --anim-events with --anim-event-case and --assume-anim-event PLUGIN:OBJECTID|player EVENT[@SECONDS] (repeated), and with --scene-clock --anim-graphs with --anim-graph-keys, --anim-graph-start-settled, --anim-sequence-case and --assume-graph-event PLUGIN:OBJECTID EVENT[@SECONDS] (repeated); new-game with --track takes --moveto-target, --load-doors, --load-in-cell, --load-on-arrival and --load-grid N, and --assume-load PLUGIN:OBJECTID[@SECONDS] (repeated); new-game and scenes with --scene-clock take --cond-131-clock and --phase-conditions-end; new-game takes --location-refs-distinct and --alias-location-placed-refs and --location-refs-shared (with --alias-location-refs), --cond-1-distance (with --track), --cond-player-word and --cond-70-player-sex or --cond-70-player-sex-for QUEST (repeated; with --player-base-object and --assume-player-sex), --activate-actors, --sit-events with --assume-sit and --assume-get-up PLUGIN:OBJECTID[@SECONDS] (repeated), --activate-furniture-sits, --activate-furniture-events, --activate-furniture-get-up, --furniture-in-use and --sit-state, with --anim-graphs --furniture-graph-events SIT_EVENT GET_UP_EVENT, --menu-events with --assume-menu NAME open|close[@SECONDS] and --assume-looks-menu-event N[@SECONDS] (repeated), --assume-menu-mode true|false, --assume-message-button N, --assume-player-in-combat true|false, and --player-base-object (with --player-base) with --assume-player-sex N, --keywords-records and --keywords-runtime, and --collection-location-refs with --collection-unfilled-empty, and with --anim-events --assume-anim-registration true|false; new-game and scenes with --scene-clock take --scene-actions-skipped-start; new-game with --scene-clock takes --action-after TARGET@SECONDS EDITOR_ID:STAGE (repeated) with --action-after-offset and, for a stepped run's input, --input-action-at activate|open PLUGIN:OBJECTID@SECONDS (repeated); new-game takes --scene-recheck-variables, and with --next-blockers --setters-outer-calls; new-game takes --hit-events with --hit-init-registrations and --assume-hit PLUGIN:OBJECTID[@SECONDS], --combat-state-events with --assume-combat-state PLUGIN:OBJECTID TARGET STATE[@SECONDS], --death-events with --assume-death PLUGIN:OBJECTID KILLER[@SECONDS] (TARGET and KILLER a placed actor or player; repeated), --dead-state and --combat-state-natives (not with --assume-player-in-combat); new-game takes --global-values with --global-value-undetermined, --lock-state, --lock-events, --assume-unlock PLUGIN:OBJECTID[@SECONDS], --assume-item-count HOLDER|player ITEM N, --property-implicit-instance, --npc-response-lines, --timeline-deaths, --timeline-sits and --census-run-state; new-game takes --activation-state, --lock-events-script (with --lock-state), --terminal-fragments with --assume-terminal-item PLUGIN:OBJECTID ID[@SECONDS], --item-added-events with --inventory-filter-init, --item-added-counts, --assume-item-added HOLDER|player ITEM N player|none[@SECONDS], --perks-base (with --player-base-object), --factions-base and --assume-actor-value HOLDER|player AVIF N; new-game takes --alias-created-refs, --alias-external, --line-script-events, --timeline-sequences and --sit-end-walk UNITS (with --track and --sit-events), and the fight assumptions name the reference an alias holds as EDITOR_ID#ALIAS; new-game takes --quest-partial-previous, --container-change-events with --assume-container-change PLUGIN:OBJECTID HOLDER|player|none HOLDER|player|none[@SECONDS], --location-change-events with --assume-location-change PLUGIN:OBJECTID|EDITOR_ID#ALIAS|player LOCATION|none LOCATION|none[@SECONDS] (repeated), --location-parents and --timers-per-timer (with --timers N); new-game and stages take --actor-values (the actor-value store, with --player-base EDITOR_ID and --actor-value-role health|action-points|carry-weight|strength|endurance|agility PLUGIN:OBJECTID for each role, and optionally perception|charisma|intelligence|luck|experience|rads|addiction-odds|addiction-count) with --player-level N, --set-actor-value PLUGIN:OBJECTID|player PLUGIN:OBJECTID N (repeated), --av-npc-attributes-plus-four, --av-npc-derived-dm1 and --av-level-relative-floor, and stages also --cond-player-word; new-game and stages take --inventories (the inventory model, with --player-base EDITOR_ID) with --item-leveled-seed SEED, --set-item-count PLUGIN:OBJECTID|player PLUGIN:OBJECTID N (repeated) and IT1's readings --item-entry-chance, --item-list-global, --item-list-max-count with --item-list-max-count-open pick-first|cap-after|first-gave|first-forms, --item-list-fields-no-effect, --item-listed-weapon-ammo, --item-template-own, --item-equip-settle and --item-over-encumbered, and C1's readings --item-weapon-own-ammo and --item-template-inventory-own, and AM1's readings --item-weapon-ammo-list and --item-list-max-count-first-gave (with --item-list-max-count); every mode takes --cond-fn-N for N one of 45, 46, 67, 70, 71, 73, 74, 359, 391, 448 and 560 (the conditions state step, spec/conditions.md) and C1's readings --faction-rank-not-member (with --faction-ranks or --cond-fn-73), --cond-place-current (with --cond-fn-67 or --cond-fn-359), --cond-fn-359-parents (with --cond-fn-359) and --keywords-base-form (with --keywords-records); new-game and stages take --faction-ranks (with --factions-base), --base-sex and --perks-actors (with --perks-base), and stages also the run-state readings --player-base-object (with --player-base), --global-values with --global-value-undetermined, --lock-state, --activation-state, --perks-base, --factions-base, --keywords-records, --keywords-runtime, --dead-state and --collection-location-refs with --collection-unfilled-empty; new-game and stages take --alias-match-conditions with --alias-match-order, --alias-match-loaded and --alias-match-allow-disabled, --quest-start-event-refused and --global-constant-refused, and stages also the alias readings --alias-unique-actors (with --player-base), --alias-created-refs, --alias-external, --location-refs-distinct, --alias-location-placed-refs and --location-refs-shared (with --alias-location-refs); new-game and stages take --damage-model (the damage model, with --actor-values, --inventories and --damage-resist-av PLUGIN:OBJECTID) with --damage-type DMGT AVIF FACTOR EXPONENT MIN MAX and --damage-limb-condition PLUGIN:OBJECTID (repeated), --damage-outside-e2, --damage-melee-weapon, --damage-formula-dm1 (with --damage-settings FACTOR EXPONENT MIN MAX, the game settings' editor IDs), --damage-armour, --damage-armour-rating, --damage-death-at-zero with --damage-death-by-hit, --damage-kill-native, --damage-alive-at-start, --damage-dead-at-start-flag, --damage-player-shot-factor-two and --damage-events (with --hit-events and --death-events), and new-game --assume-attack ATTACKER|player TARGET|player physical|DMGT|weapon|melee|melee-power D|WEAPON[@SECONDS] (repeated); new-game and stages take --effects (the effect model, with --actor-values) with --effect-duration-real, --effect-recover-modifier, --effect-rate-per-second, --effect-instant, --effect-change-layer damage|modifier, --effect-change-layer-for PLUGIN:OBJECTID damage|modifier (repeated), --effect-layer-ef1, --effect-sign-detrimental, --effect-stack add|refresh, --effect-stack-add with --effect-stack-other-source, --effect-order-record, --effect-conditions-at-start, --effect-conditions-continuous, --effect-rads-cut-health (with --actor-value-role rads), --effect-addiction-seed SEED, --effect-addiction-odds (with --actor-value-role addiction-odds) with --effect-addiction-odds-fit SEED, --effect-natives with --effect-addspell-constant and --effect-addspell-types with --effect-addspell-ability, and --effect-start-spell-lists; every mode takes --cond-fn-214 and --cond-fn-264 (answered from the effect model)";
    if a.len() != 3 {
        return Err(usage.into());
    }
    let mut a = a.into_iter();
    let (Some(manifest), Some(mode), Some(arg)) = (a.next(), a.next(), a.next()) else {
        return Err(usage.into());
    };
    // The stage sweep also takes the actor-value store and the inventory
    // model (each fresh interpreter starts with them) and the condition
    // player word.
    let sweep_words = if mode == "stages" {
        usize::from(then.av_store)
            + usize::from(then.av_npc_plus_four)
            + usize::from(then.av_npc_derived)
            + usize::from(then.av_relative_floor)
            + 3 * then.av_roles.len()
            + 2 * usize::from(then.player_level.is_some())
            + 4 * then.set_actor_values.len()
            + 2 * usize::from(
                (then.av_store || then.inventories || then.player_base_object || then.unique_fills)
                    && then.player_base.is_some(),
            )
            + [
                then.unique_fills,
                then.location_distinct,
                then.location_placed,
                then.location_shared,
                then.alias_created,
                then.alias_external,
                then.alias_match,
                then.alias_match_order,
                then.alias_match_loaded,
                then.alias_match_allow_disabled,
                then.quest_start_event_refused,
                then.global_constant_refused,
                then.player_base_object,
                then.global_values,
                then.global_value_undetermined,
                then.lock_state,
                then.activation_state,
                then.perks_base,
                then.factions_base,
                then.faction_ranks,
                then.base_sex,
                then.perks_actors,
                then.keywords_records,
                then.keywords_runtime,
                then.dead_state,
                then.collection_fills,
                then.collection_unfilled_empty,
            ]
            .into_iter()
            .filter(|x| *x)
            .count()
            + usize::from(then.player_word)
            + usize::from(then.inventories)
            + 2 * usize::from(then.item_seed.is_some())
            + 4 * then.set_item_counts.len()
            + then.item_readings.words()
            + then.damage.words()
            + then.effects.words()
            + then.perks.words()
    } else {
        0
    };
    if measured.is_some() && mode != "new-game" {
        return Err(format!("{mode}: --measured is new-game's").into());
    }
    // A base reading the preset added whose every rule is held reads as
    // off: what rests on it stays undetermined (`crate::preset`).
    if let Some(m) = &measured {
        let held = |r| m.held.holds(r);
        then.global_values &= !held(crate::rules::GLOBAL_RUNTIME_VALUE);
        then.dead_state &= !held(crate::rules::DEAD_STATE);
        then.keywords_records &= !held(crate::rules::KEYWORD_RECORDS);
        then.player_base_object &= !held(crate::rules::PLAYER_BASE_OBJECT);
    }
    then.measured = measured;
    if new_game_words > sweep_words && mode != "new-game" {
        return Err(format!(
            "{mode}: the new-game switches and assumptions given ({new_game_words} words) are new-game's; this mode would ignore them"
        )
        .into());
    }
    Ok(Command {
        manifest: PathBuf::from(manifest),
        mode,
        arg,
        options: opts,
        then,
        settings: Settings {
            cond: (switches, assume),
            cond_for: assume_for,
            clock,
            line_audio,
            timeline,
            groups: None,
        },
    })
}

impl Command {
    /// The actor-value store the run starts with (`--actor-values`, the
    /// player's base by `--player-base`), and the rules it relied on;
    /// `None` when the store is off. For a test or a report that reads the
    /// store without running.
    pub fn actor_values(
        &self,
        store: &Store,
        max: u64,
    ) -> Result<
        Option<(
            crate::avstore::ActorValues,
            std::collections::BTreeSet<&'static str>,
        )>,
        E,
    > {
        let base = match &self.then.player_base {
            Some(e) if self.then.av_store => {
                Some(super::setup::npc_by_editor_id(store, &Budget::new(max), e)?)
            }
            _ => None,
        };
        super::game::av_setup(store, max, base, &self.then)
    }

    /// The inventory model as a new-game run starts it (`--inventories`,
    /// `--item-leveled-seed`, `--set-item-count`), `None` when the switch is
    /// off; `avs` gives the levels (the store [`Command::actor_values`]
    /// starts, or one that is off), as in the run.
    pub fn inventories(
        &self,
        store: &Store,
        max: u64,
        avs: &mut crate::avstore::ActorValues,
    ) -> Result<
        Option<(
            crate::invstore::Inventories,
            std::collections::BTreeSet<&'static str>,
        )>,
        E,
    > {
        let base = match &self.then.player_base {
            Some(e) if self.then.inventories => {
                Some(super::setup::npc_by_editor_id(store, &Budget::new(max), e)?)
            }
            _ => None,
        };
        super::game::items_setup(store, max, base, &self.then, avs)
    }

    /// Opens the manifest's data and runs the mode; a new-game run with the
    /// scene clock on is stepped by `stepper` when one is given.
    pub fn run(self, seconds: HeaderSeconds, stepper: Option<&mut dyn Stepper>) -> Result<(), E> {
        let Command {
            manifest,
            mode,
            arg,
            options: opts,
            then,
            mut settings,
        } = self;
        let mut parts = game::Parts(stepper);
        parts.done("the command line read");
        let m = Manifest::load(&manifest)?;
        // One store and archive index for every thread of a play run that
        // reads records (`fo4_plugin::shared`): the window's data thread,
        // the walker's build-ahead thread and the way's search take this one.
        let opened = fo4_plugin::shared::open(&m)?;
        let (vfs, store) = (&*opened.vfs, &*opened.store);
        parts.done("the records and archives opened (or taken from another thread)");
        if opts.scenes {
            settings.groups = Some(Rc::new(scene::Groups::read(store)));
            parts.done("the scenes' info groups read");
        }
        let mut clock = std::mem::take(&mut settings.clock);
        if then.scene_clock > 0 {
            if !opts.scenes {
                return Err("--scene-clock needs scenes on".into());
            }
            clock.on = true;
            if settings.line_audio {
                clock.voice = Some(Rc::new(load_voice(&m, &opened.vfs, store, seconds)?));
                parts.done("the voice files listed");
            }
            settings.clock = clock;
        }
        let out = Path::new(&arg);
        match mode.as_str() {
            "stages" => stages(&m, vfs, store, out, opts, &settings, &then),
            "new-game" => {
                game::new_game((&m, vfs, store), out, opts, &then, &settings, &mut parts)?;
                // Every output of a run under the measured preset says so.
                if let Some(p) = &then.measured {
                    crate::preset::stamp(out, settings.timeline.as_deref(), &p.lines())?;
                    parts.done("the measured preset's lines stamped");
                }
                parts.drop_or_leave(
                    (then, settings),
                    "the run's switches, scene groups and voice seconds",
                );
                drop(opened);
                parts.done("the run's hold on the records and archives dropped");
                Ok(())
            }
            "fragments" => fragments(&m, vfs, store, out, opts, &settings),
            "scenes" => scenes(&m, vfs, store, out, opts, then.scene_clock, &settings),
            q => one(&m, vfs, store, q, arg.parse()?, opts, &settings),
        }
    }
}
