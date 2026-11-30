#![forbid(unsafe_code)]
//! What the stage-setter table names for a quest's stages, for measurement
//! notes: `waits_probe MANIFEST QUEST_KEY STAGE...` builds the table
//! (`fo4_play::waits::build_table_with`, timed) and prints, for each stage, the
//! acts its setters name (`fo4_play::waits::wants_of`, following stages
//! set by stages back `CHAIN_DEPTH` steps) with each subject's key and
//! display name, then every setter of the stage with its need. Output goes
//! to standard output; it is never versioned.
use fo4_core::{Budget, Manifest};
use fo4_play::waits::{build_table_with, wants_of, Subject, CHAIN_DEPTH};
use std::path::Path;

type E = Box<dyn std::error::Error>;

fn run() -> Result<(), E> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let usage = "waits_probe MANIFEST QUEST_KEY STAGE...";
    if a.len() < 3 {
        return Err(usage.into());
    }
    let m = Manifest::load(Path::new(&a[0]))?;
    let quest = fo4_vm::player::parse_key(&a[1]).ok_or(usage)?;
    let started = std::time::Instant::now();
    let (t, store, scene) = build_table_with(&m)?;
    println!(
        "table: {} setters, {} starters, built in {:.2} s",
        t.setters.len(),
        t.starters.len(),
        started.elapsed().as_secs_f64()
    );
    if let Some((_, st)) = t.stages.get(&fo4_vm::bind::record_key(&quest)) {
        let list: Vec<String> = st.iter().map(|(n, f)| format!("{n}:{f:x}")).collect();
        println!("stages of the quest (stage:flags): {}", list.join(" "));
    }
    let vfs = fo4_vfs::Vfs::mount(&m, &Budget::new(m.limits.max_vfs_memory))?;
    let b = Budget::new(m.limits.max_memory);
    let mut texts = fo4_play::state::Texts::new(&vfs, &m.language, &b);
    let mut name = |k: &fo4_plugin::FormKey| {
        let base = fo4_vm::bind::base_of(&store, k, &b).ok().flatten();
        base.as_ref()
            .and_then(|x| texts.display_name(&store, x))
            .or_else(|| texts.display_name(&store, k))
            .unwrap_or_else(|| "-".into())
    };
    for s in &a[2..] {
        let stage: i32 = s.parse()?;
        println!("## stage {stage}");
        for w in wants_of(&t, &quest, stage, CHAIN_DEPTH) {
            let subj = match &w.subject {
                Subject::Placed(k) | Subject::Base(k) => {
                    format!("{} ({})", fo4_scene::timeline::key_text(k), name(k))
                }
                Subject::Alias(q, i) => {
                    format!("alias {i} of {}", fo4_scene::timeline::key_text(q))
                }
                Subject::None | Subject::Scene => "-".into(),
            };
            println!("want {} {subj}", w.act.verb());
        }
        for st in t.of_stage(&quest, stage) {
            let played = match &st.need {
                fo4_vm::setters::Need::Line(k, _) => {
                    if scene.contains(&fo4_scene::timeline::norm(k)) {
                        " | the line's topic is named by a scene action"
                    } else {
                        " | no scene action names the line's topic"
                    }
                }
                _ => "",
            };
            println!(
                "setter: {} | {} | {}{played}",
                st.kind,
                st.need.text(&store),
                st.site
            );
        }
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("waits_probe: {e}");
        std::process::exit(1);
    }
}
