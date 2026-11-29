#![forbid(unsafe_code)]
//! What the records store for a quest objective's targets, for measurement
//! notes: `objective_probe MANIFEST QUEST_KEY OBJECTIVE [FROM_SPACE_KEY]`
//! prints each target of the objective (QSTA: alias index, flags, how many
//! conditions and their function indices), the alias it names (kind, flag
//! word, the tags of its values), what the records alone fill it with (its
//! forced reference or the unique actor's base), that reference's stored
//! space and position, and, with FROM_SPACE_KEY, the load doors of that
//! space leading straight into the reference's space
//! (`fo4_play::objective::doors_toward`). Output goes to standard output;
//! it is never versioned.
use fo4_core::{Budget, Manifest};
use fo4_plugin::typed::Store;
use std::path::Path;

type E = Box<dyn std::error::Error>;

fn run() -> Result<(), E> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let usage = "objective_probe MANIFEST QUEST_KEY OBJECTIVE [FROM_SPACE_KEY]";
    let (manifest, quest, objective, from) = match a.as_slice() {
        [m, q, o] => (m, q, o, None),
        [m, q, o, f] => (m, q, o, Some(f)),
        _ => return Err(usage.into()),
    };
    let quest = fo4_vm::player::parse_key(quest).ok_or(usage)?;
    let from = from
        .map(|f| fo4_vm::player::parse_key(f).ok_or(usage))
        .transpose()?;
    let objective: i32 = objective.parse()?;
    let m = Manifest::load(Path::new(manifest))?;
    let store = Store::open(&m, &Budget::new(m.limits.max_override_memory))?;
    let b = Budget::new(m.limits.max_memory);
    let started = std::time::Instant::now();
    let cells = fo4_vm::track::Cells::read(&store);
    let unique = fo4_vm::quest::UniqueActors::read(&store, &b);
    println!(
        "placements index read in {:.2} s",
        started.elapsed().as_secs_f64()
    );
    let (r, plugin) = store
        .raw_with_plugin(&quest, &b)?
        .ok_or("no winning record of the quest")?;
    let ctx = fo4_plugin::actor::Context {
        order: store.order(),
        plugin,
    };
    let q = fo4_plugin::quest::Quest::read(&r, ctx, &b)?;
    let info = fo4_vm::quest::QuestInfo::load(&store, &quest, &b)?.ok_or("not a quest")?;
    let o = q
        .objective(u16::try_from(objective)?)
        .ok_or("no objective of that index")?;
    println!(
        "objective {objective}: flags {:08x}, {} targets",
        o.flags,
        o.targets.len()
    );
    for t in &o.targets {
        let funcs: Vec<String> = t
            .conditions
            .iter()
            .map(|c| format!("{}", u16::from_le_bytes([c.data[8], c.data[9]])))
            .collect();
        println!(
            "target alias {} flags {:08x} keyword {:?} conditions {} (functions {})",
            t.alias,
            t.flags,
            t.keyword.key,
            t.conditions.len(),
            funcs.join(" ")
        );
        // Each condition's fields as stored (operator, value, function,
        // parameters, run-on), for notes.
        for c in &t.conditions {
            let k = fo4_plugin::condition::Condition::from(c).ctda;
            println!(
                "  condition op {} flags {:02x} value {} function {} param1 {:08X} param2 {} run-on {}",
                k.operator(),
                k.flags(),
                f32::from_bits(k.value),
                k.function,
                k.param1,
                k.param2,
                k.run_on
            );
        }
        let Some(al) = u32::try_from(t.alias).ok().and_then(|id| q.alias(id)) else {
            println!("  no alias of that index");
            continue;
        };
        let tags: Vec<String> = al
            .values
            .iter()
            .map(|v| String::from_utf8_lossy(&v.tag()).into_owned())
            .collect();
        println!(
            "  alias {} {:?} flags {:08x} values {}",
            al.id,
            al.kind,
            al.flags,
            tags.join(" ")
        );
        let id = al.id;
        let mut fill = info.fill_of(id, true);
        if let (Ok(None), Some(base)) = (&fill, info.unique_actors.get(&id)) {
            fill = unique.fill(base).map(|f| match f {
                fo4_vm::quest::Fill::Record(k) => Some(k),
                fo4_vm::quest::Fill::Player => None,
            });
        }
        println!(
            "  records' fill: {fill:?}; unique actor base {:?}; external {:?}; created {:?}",
            info.unique_actors.get(&id),
            info.external.get(&id),
            info.created.get(&id)
        );
        if let Ok(Some(k)) = fill {
            match fo4_play::objective::place_of(&store, &cells, &k, &b) {
                Ok((space, at)) => {
                    println!(
                        "  place: space {}:{:08X} kind {:?} at {:.0} {:.0} {:.0}",
                        space.plugin,
                        space.object_id,
                        store.kind(&space),
                        at[0],
                        at[1],
                        at[2]
                    );
                    if let Some(f) = &from {
                        let t0 = std::time::Instant::now();
                        let d = fo4_play::objective::doors_toward(&store, &cells, f, &space, &b);
                        println!(
                            "  doors from {}:{:08X}: {:?} ({:.2} s)",
                            f.plugin,
                            f.object_id,
                            d,
                            t0.elapsed().as_secs_f64()
                        );
                    }
                }
                Err(e) => println!("  place: {e}"),
            }
        }
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("objective_probe: {e}");
        std::process::exit(1);
    }
}
