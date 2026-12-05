//! What a person's play of the opening needs from their own installation,
//! written outside the repository by `play_setup` (`examples/play_setup.rs`,
//! `spec/play.md`, The local files from the person's own data).
//!
//! The repository keeps no game record ids, so the files that name records
//! are the person's. This module writes what the data gives by a rule that
//! names no record, and says in words what it does not give:
//!
//! - the manifest ([`Installation::read`], [`Installation::manifest`]): the
//!   game's fixed masters the data folder holds, in the order the game loads
//!   them (`fo4_core::Game::fixed_masters`), each with the archives named
//!   after it (`<master without extension> - <part>.ba2`), the parts of one
//!   master in byte order of their lower-case names; voices of another
//!   language and every other archive, plugin and loose file are left out
//!   and listed. The set and the order are our rule, not the game's: the
//!   game's own lists of archives are in its configuration files, which
//!   this does not read; on the measured data the rule gives the mounts the
//!   earlier runs used, less the Creation Club archives;
//! - the run's switches ([`run_args`]): the run's readings that are pending
//!   rules and the caller assumptions that name no record, each labelled as
//!   what it is, and the lines a rule over the records gives
//!   ([`log_entry_function_quests`]);
//! - the local argument file ([`local_args`]) with the manifest, the data
//!   folder and the run's files, and a `# missing:` line for each thing the
//!   data does not give ([`MISSING`]), which `scripts/windows/play.ps1`
//!   refuses to start with.
//!
//! Nothing here is a table of record ids, and the tests use synthetic files
//! only.
use fo4_plugin::FormKey;
use std::path::{Path, PathBuf};

/// The record header version of the plugins this project was measured on
/// (the TES4 record's form version, u16 at byte 20).
pub const KNOWN_FORM_VERSION: u16 = 131;
/// The `HEDR` versions of the measured masters (f32 at the start of `HEDR`).
pub const KNOWN_HEDR: [f32; 2] = [1.0, 0.95];
/// The archive header version every measured archive holds. The reader also
/// reads 7 and 8 (a later build of the game); those are refused unless the
/// person asks for them (`--accept-unmeasured`), as no run was measured on them.
pub const MEASURED_ARCHIVE_VERSION: u32 = 1;
/// The only language the play was measured with (strings and voices).
pub const LANGUAGE: &str = "english";
/// The language code archive names carry for [`LANGUAGE`] (`Voices_en`).
const LANGUAGE_CODE: &str = "en";

/// One master the data folder holds.
#[derive(Debug, Clone, PartialEq)]
pub struct Master {
    /// The file name as stored in the folder.
    pub name: String,
    pub size: u64,
    /// SHA-256 of the file, lower-case hex.
    pub sha256: String,
    pub form_version: u16,
    pub hedr: f32,
}

/// One archive mounted for a master.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Archive {
    pub name: String,
    pub version: u32,
}

/// What the rule mounts from a data folder, and what it leaves out.
#[derive(Debug, Clone, PartialEq)]
pub struct Installation {
    pub data: PathBuf,
    pub masters: Vec<Master>,
    /// Fixed masters the folder does not hold.
    pub absent: Vec<String>,
    /// In mount order.
    pub archives: Vec<Archive>,
    /// Files of the folder left out, with why.
    pub left_out: Vec<(String, &'static str)>,
    /// Folders of the folder (loose files, never mounted) with how many
    /// files each holds.
    pub loose: Vec<(String, u64)>,
}

/// Lower-case ASCII, for comparing file names as the game's file systems do.
fn fold(s: &str) -> String {
    s.to_ascii_lowercase()
}

fn read_head(path: &Path, n: usize) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut b = vec![0u8; n];
    let mut got = 0;
    while got < n {
        let k = f
            .read(&mut b[got..])
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if k == 0 {
            break;
        }
        got += k;
    }
    b.truncate(got);
    Ok(b)
}

/// A master's header: (form version, HEDR version), or why it is not one
/// this project knows.
pub fn master_header(bytes: &[u8]) -> Result<(u16, f32), String> {
    if bytes.len() < 34 || &bytes[0..4] != b"TES4" {
        return Err("it does not start with a TES4 header record".into());
    }
    let form_version = u16::from_le_bytes([bytes[20], bytes[21]]);
    if &bytes[24..28] != b"HEDR" {
        return Err("its header record does not start with HEDR".into());
    }
    let size = u16::from_le_bytes([bytes[28], bytes[29]]);
    if size < 4 {
        return Err(format!("its HEDR holds {size} bytes, fewer than 4"));
    }
    let hedr = f32::from_le_bytes([bytes[30], bytes[31], bytes[32], bytes[33]]);
    Ok((form_version, hedr))
}

/// An archive's header version, or why it is not an archive.
pub fn archive_version(bytes: &[u8]) -> Result<u32, String> {
    if bytes.len() < 8 || &bytes[0..4] != b"BTDX" {
        return Err("it does not start with BTDX".into());
    }
    Ok(u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]))
}

/// The part of an archive's name after `<stem> - ` when it is named after
/// the master `stem` (both compared folded), with its `.ba2` cut.
fn part_of<'a>(archive: &'a str, stem: &str) -> Option<&'a str> {
    let f = fold(archive);
    let head = format!("{} - ", fold(stem));
    if !f.starts_with(&head) || !f.ends_with(".ba2") || f.len() <= head.len() + 4 {
        return None;
    }
    archive.get(head.len()..archive.len() - 4)
}

/// Whether an archive part is voices of another language than [`LANGUAGE`]
/// (`Voices_xx` with `xx` not its code).
fn other_voices(part: &str) -> bool {
    fold(part)
        .strip_prefix("voices_")
        .is_some_and(|code| code != LANGUAGE_CODE)
}

fn sha256_of(path: &Path) -> Result<(u64, String), String> {
    let src = fo4_core::FileSource::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let d = fo4_core::digest(&src).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((fo4_core::ReadAt::len(&src), d))
}

fn count_files(dir: &Path, depth: usize) -> u64 {
    if depth > 16 {
        return 0;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut n = 0;
    for e in rd.flatten() {
        match e.file_type() {
            Ok(t) if t.is_dir() => n += count_files(&e.path(), depth + 1),
            Ok(_) => n += 1,
            Err(_) => {}
        }
    }
    n
}

impl Installation {
    /// Reads the data folder by the rule above (module notes). Refuses, with
    /// a plain reason, a folder without the base master, a master whose
    /// header is not the known layout, a language other than [`LANGUAGE`],
    /// and an archive of another header version than the measured one
    /// unless `accept_unmeasured`.
    pub fn read(
        data: &Path,
        language: &str,
        accept_unmeasured: bool,
    ) -> Result<Installation, String> {
        if language != LANGUAGE {
            return Err(format!(
                "the language {language:?} was never measured here (strings and voices): only {LANGUAGE:?}"
            ));
        }
        let rd = std::fs::read_dir(data)
            .map_err(|e| format!("the data folder {}: {e}", data.display()))?;
        let mut files: Vec<String> = Vec::new();
        let mut dirs: Vec<String> = Vec::new();
        for e in rd {
            let e = e.map_err(|e| format!("the data folder {}: {e}", data.display()))?;
            let Some(name) = e.file_name().to_str().map(String::from) else {
                continue;
            };
            match e.file_type() {
                Ok(t) if t.is_dir() => dirs.push(name),
                Ok(_) => files.push(name),
                Err(_) => {}
            }
        }
        // Byte order of the folded names, then of the names: the same on
        // every system whatever order the folder lists them in.
        files.sort_by(|a, b| fold(a).cmp(&fold(b)).then(a.cmp(b)));
        dirs.sort_by(|a, b| fold(a).cmp(&fold(b)).then(a.cmp(b)));
        let fixed = fo4_core::Game::Fallout4.fixed_masters();
        let mut masters = Vec::new();
        let mut absent = Vec::new();
        for m in fixed {
            match files.iter().find(|f| fold(f) == fold(m)) {
                None => absent.push(m.to_string()),
                Some(name) => {
                    let path = data.join(name);
                    let head = read_head(&path, 64)?;
                    let (form_version, hedr) = master_header(&head)
                        .map_err(|e| format!("{name} is not a master this project reads: {e}"))?;
                    if form_version != KNOWN_FORM_VERSION || !KNOWN_HEDR.contains(&hedr) {
                        return Err(format!(
                            "{name}: header form version {form_version}, HEDR version {hedr}; this project knows form version {KNOWN_FORM_VERSION} with HEDR 1.0 or 0.95 (the game's 1.10.163 build): another build's records are not read here"
                        ));
                    }
                    let (size, sha256) = sha256_of(&path)?;
                    masters.push(Master {
                        name: name.clone(),
                        size,
                        sha256,
                        form_version,
                        hedr,
                    });
                }
            }
        }
        if masters
            .first()
            .is_none_or(|m| fold(&m.name) != fold(fixed[0]))
        {
            return Err(format!(
                "{} holds no {}: give the game's Data folder",
                data.display(),
                fixed[0]
            ));
        }
        let mut archives = Vec::new();
        let mut left_out = Vec::new();
        let mut taken = std::collections::BTreeSet::new();
        for m in &masters {
            let stem = m.name.get(..m.name.len().saturating_sub(4)).unwrap_or("");
            for f in &files {
                let Some(part) = part_of(f, stem) else {
                    continue;
                };
                taken.insert(f.clone());
                if other_voices(part) {
                    left_out.push((f.clone(), "voices of another language"));
                    continue;
                }
                let version = archive_version(&read_head(&data.join(f), 8)?)
                    .map_err(|e| format!("{f} is not an archive this project reads: {e}"))?;
                if version != MEASURED_ARCHIVE_VERSION && !accept_unmeasured {
                    return Err(format!(
                        "{f}: archive version {version}; every run of this project was measured on version {MEASURED_ARCHIVE_VERSION} (the game's 1.10.163 build). A record made there will not replay the same on this data. Give --accept-unmeasured to write the files anyway"
                    ));
                }
                archives.push(Archive {
                    name: f.clone(),
                    version,
                });
            }
        }
        for f in &files {
            if taken.contains(f) || masters.iter().any(|m| &m.name == f) {
                continue;
            }
            let x = fold(f);
            let why = if x.ends_with(".ba2") {
                "an archive no fixed master names (Creation Club content or a mod)"
            } else if x.ends_with(".esm") || x.ends_with(".esp") || x.ends_with(".esl") {
                "a plugin outside the game's fixed masters (Creation Club content or a mod)"
            } else {
                continue;
            };
            left_out.push((f.clone(), why));
        }
        let loose = dirs
            .iter()
            .map(|d| (d.clone(), count_files(&data.join(d), 0)))
            .filter(|(_, n)| *n > 0)
            .collect();
        Ok(Installation {
            data: data.to_path_buf(),
            masters,
            absent,
            archives,
            left_out,
            loose,
        })
    }

    /// The manifest (`spec/manifest-vfs.md`) as JSON text, the same bytes
    /// for the same folder.
    pub fn manifest(&self) -> String {
        let names: Vec<&str> = self.masters.iter().map(|m| m.name.as_str()).collect();
        let v = serde_json::json!({
            "root": self.data.to_string_lossy(),
            "language": LANGUAGE,
            "build": "written by play_setup: the game's fixed masters this folder holds and the archives named after each, our rule, not the game's (spec/play.md, The local files from the person's own data)",
            "plugins": names.iter().map(|n| serde_json::json!({"name": n, "path": n})).collect::<Vec<_>>(),
            "required_masters": names,
            "mounts": self.archives.iter().map(|a| serde_json::json!({"kind": "archive", "path": a.name, "plugin": null})).collect::<Vec<_>>(),
            "limits": {
                "max_records": 20_000_000u64,
                "max_subrecords": 200_000_000u64,
                "max_entries": 5_000_000u64,
                "max_memory": 536_870_912u64,
                "max_vfs_memory": 1_073_741_824u64,
                "max_override_memory": 2_147_483_648u64,
                "max_report_bytes": 201_326_592u64,
                "max_payload": 536_870_912u64
            },
            "excluded": self.left_out.iter().filter(|(f, _)| fold(f).ends_with(".ba2")).map(|(f, _)| f.as_str()).collect::<Vec<_>>(),
            "game": "fallout4"
        });
        let mut s = serde_json::to_string_pretty(&v).unwrap_or_default();
        s.push('\n');
        s
    }
}

/// The output folder made and checked: not inside the game's folder (the
/// data folder's parent) and not inside a Git repository, and holding no
/// file but the ones this writes. Returns it canonical.
pub fn out_folder(out: &Path, data: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let o = fo4_core::canonical(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let d = fo4_core::canonical(data).map_err(|e| format!("{}: {e}", data.display()))?;
    let game = d.parent().unwrap_or(&d);
    if o.starts_with(game) {
        return Err(format!(
            "{} lies inside the game's folder {}: write the files elsewhere (the game's files are read only)",
            o.display(),
            game.display()
        ));
    }
    for a in o.ancestors() {
        if a.join(".git").exists() {
            return Err(format!(
                "{} lies inside the Git repository {}: these files name your game's records, which never enter a repository; write them elsewhere",
                o.display(),
                a.display()
            ));
        }
    }
    let rd = std::fs::read_dir(&o).map_err(|e| format!("{}: {e}", o.display()))?;
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if !WRITTEN.contains(&n.as_str()) {
            return Err(format!(
                "{} already holds {n}, which play_setup does not write: give an empty folder or one play_setup wrote",
                o.display()
            ));
        }
    }
    Ok(o)
}

/// The files (and the run's output folder) `play_setup` writes.
pub const WRITTEN: [&str; 6] = [
    "manifest.json",
    "opening.local.args",
    "opening.run.args",
    "MISSING.txt",
    "setup.txt",
    "out",
];

/// The rule behind `--cond-70-player-sex-for` (`cond_fn_70_player_sex_v1`
/// read in named quests): every quest one of whose stage log entries carries
/// a condition of function `function` (CTDA u16 at byte 8). Keys as the run
/// reads them, sorted.
pub fn log_entry_function_quests<'a>(
    quests: impl IntoIterator<Item = (&'a FormKey, &'a fo4_plugin::quest::Quest)>,
    function: u16,
) -> Vec<String> {
    let mut out: Vec<String> = quests
        .into_iter()
        .filter(|(_, q)| {
            q.stages.iter().any(|s| {
                s.entries.iter().any(|e| {
                    e.conditions
                        .iter()
                        .any(|c| u16::from_le_bytes([c.data[8], c.data[9]]) == function)
                })
            })
        })
        .map(|(k, _)| key(k))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// A record key as the run's switches write it (`plugin.esm:0001ABCD`).
pub fn key(k: &FormKey) -> String {
    format!("{}:{:08X}", fold(&k.plugin), k.object_id & 0x00ff_ffff)
}

/// What a line of the run's switches is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A reading of the run, off by default in `quest_run`: a pending rule
    /// of `spec/hypotheses.tsv`.
    Reading(&'static str),
    /// An assumption of ours standing for what the running game decides.
    Assumption,
    /// A report the run writes (no reading).
    Report,
}

/// The run's switches that name no record, in the order the earlier steps'
/// switches file gave them: (switch and values, kind, what it does).
pub const ID_FREE: &[(&[&str], Kind, &str)] = &[
    (&["--scene-recheck"], Kind::Reading("scene_condition_recheck_v1"), "a scene stopped on its conditions is offered its phase again when the quest state changes"),
    (&["--stage-fields"], Kind::Reading("record_set_stage_fields_v1"), "scene and phase stage fields set their stages"),
    (&["--cond-550-clock"], Kind::Reading("cond_fn_550_clock_actions_v1"), "condition function 550 from the scene clock"),
    (&["--alias-location-refs"], Kind::Reading("quest_alias_location_ref_v1"), "reference aliases filled from their location's special references"),
    (&["--none-array-length"], Kind::Reading("pex_array_none_length_v1"), "the length of a none array"),
    (&["--line-stage-fields"], Kind::Reading("dialogue_line_stage_fields_v1"), "the stage fields of the line a timed dialogue action plays"),
    (&["--trigger-box"], Kind::Reading("world_trigger_box_v1"), "box trigger volumes from placed activators"),
    (&["--trigger-sphere"], Kind::Reading("world_trigger_sphere_v1"), "sphere trigger volumes from placed activators"),
    (&["--trigger-instant"], Kind::Reading("world_trigger_instant_v1"), "trigger enter and leave raised at the second the hold changes"),
    (&["--trigger-enabled"], Kind::Reading("world_trigger_enabled_v1"), "only enabled triggers raise events"),
    (&["--trigger-order"], Kind::Reading("world_trigger_order_v1"), "trigger events in the order of their crossings"),
    (&["--distance-events"], Kind::Reading("world_distance_events_v1"), "distance registrations raise their events"),
    (&["--distance-once"], Kind::Reading("world_distance_once_v1"), "a distance registration raises once"),
    (&["--placed-positions"], Kind::Reading("world_placed_position_v1"), "placed references at their stored positions"),
    (&["--position-natives"], Kind::Reading("world_position_natives_v1"), "position natives answered from the track and the stored positions"),
    (&["--cell-natives"], Kind::Reading("world_cell_natives_v1"), "cell natives answered from the track"),
    (&["--location-native"], Kind::Reading("world_location_native_v1"), "the location native answered from the track"),
    (&["--alias-unique-actors"], Kind::Reading("quest_alias_unique_actor_ref_v1"), "unique actor aliases hold the one placed actor of their base"),
    (&["--player-no-record"], Kind::Reading("vm_player_no_record_v1"), "the player is a handle with no record"),
    (&["--enable-child-flag-ignored"], Kind::Reading("xesp_child_own_flag_ignored_v1"), "a child's own initially-disabled flag carries no state under an enable parent"),
    (&["--greeting-on-talk"], Kind::Reading("dialogue_greeting_on_talk_v1"), "a greeting line when the player talks to an actor"),
    (&["--hello-lines"], Kind::Reading("dialogue_hello_proximity_v1"), "a hello line when the player comes near an actor"),
    (&["--actor-positions"], Kind::Reading("world_actor_placed_position_v1"), "placed actors at their stored positions"),
    (&["--actor-triggers"], Kind::Reading("world_actor_trigger_v1"), "actors' moves raise trigger events"),
    (&["--anim-events"], Kind::Reading("vm_anim_event_registration_v1"), "animation event registrations kept and delivered"),
    (&["--anim-event-case"], Kind::Reading("anim_event_name_case_v1"), "animation event names compared ignoring case"),
    (&["--anim-graphs"], Kind::Reading("anim_graph_model_transition_v1"), "a reference's behaviour graph followed through PlayAnimation"),
    (&["--anim-graph-keys"], Kind::Reading("anim_graph_sequence_keys_v1"), "a graph's sequences raise their text keys"),
    (&["--timers", "50"], Kind::Assumption, "queued timers fired after the jobs, up to 50 firings"),
    (&["--assume-cond", "555=1"], Kind::Assumption, "every condition of function 555 has the value 1"),
    (&["--assume-line-seconds", "3"], Kind::Assumption, "a line whose audio does not settle its time lasts 3 s"),
    (&["--assume-packages-complete"], Kind::Assumption, "package actions complete as they start"),
    (&["--assume-start-scene-actions"], Kind::Reading("scene_start_scene_action_v1"), "start-scene actions complete as they start (an assumption of the scene clock)"),
    (&["--assume-player-choice", "0"], Kind::Assumption, "the player picks choice 0"),
    (&["--trigger-body", "120"], Kind::Reading("world_trigger_body_v1"), "the player's body reaches 120 units up from its reference point (the height is ours)"),
    (&["--assume-los", "true"], Kind::Assumption, "every line of sight question answers true"),
    (&["--package-destinations", "10"], Kind::Reading("pack_location_destination_v1"), "a scene package's actor at its package's placed location after 10 s (the seconds are ours)"),
    (&["--moveto-target"], Kind::Reading("world_moveto_target_v1"), "MoveTo with zero offsets places its receiver at its target"),
    (&["--load-in-cell"], Kind::Reading("world_load_reference_enters_v1"), "OnLoad where the world model says a reference's 3D loads"),
    (&["--cond-131-clock"], Kind::Reading("cond_fn_131_action_percent_v1"), "condition function 131 from the scene clock"),
    (&["--location-refs-distinct"], Kind::Reading("quest_alias_location_ref_distinct_v1"), "repeated special reference rows naming one reference count once"),
    (&["--cond-1-distance"], Kind::Reading("cond_fn_1_track_distance_v1"), "condition function 1 from the world model's positions"),
    (&["--cond-player-word"], Kind::Reading("cond_player_reference_word_v1"), "the first plugin's id 0x14 as the player's reference word"),
    (&["--activate-actors"], Kind::Reading("vm_event_activate_actor_v1"), "the player's activation of placed actors"),
    (&["--sit-events"], Kind::Reading("vm_event_sit_v1"), "sit and get-up events to the sitter's and the furniture's receivers"),
    (&["--activate-furniture-sits"], Kind::Reading("vm_furniture_activate_sits_v1"), "a script's default activation of a furniture read as a sit"),
    (&["--player-base-object"], Kind::Reading("vm_player_base_object_v1"), "the base-object natives on the player"),
    (&["--assume-player-sex", "0"], Kind::Assumption, "the player's base answers sex 0 (the line choices read with it, cond_fn_70_player_sex_v1)"),
    (&["--keywords-records"], Kind::Reading("vm_keyword_records_v1"), "HasKeyword from the records' keyword lists"),
    (&["--keywords-runtime"], Kind::Reading("vm_keyword_runtime_v1"), "HasKeyword from the run's AddKeyword and RemoveKeyword"),
    (&["--collection-location-refs"], Kind::Reading("quest_collection_alias_location_refs_v1"), "collection aliases hold their location's special references"),
    (&["--assume-anim-registration", "true"], Kind::Assumption, "a made animation event registration answers true"),
    (&["--scene-actions-skipped-start"], Kind::Reading("scene_action_skipped_start_v1"), "an action whose start phase was skipped starts with the next phase it spans"),
    (&["--scene-recheck-variables"], Kind::Reading("scene_condition_recheck_variable_v1"), "a stopped scene offered again when a quest variable its conditions read is written"),
    (&["--setters-outer-calls"], Kind::Reading("setter_outer_call_entry_v1"), "the stage-setter table follows a quest function one call outward"),
    (&["--activate-furniture-events"], Kind::Reading("vm_furniture_activate_events_sits_v1"), "a script's activation with events of a furniture read as a sit too"),
    (&["--activate-furniture-get-up"], Kind::Reading("vm_furniture_activate_get_up_v1"), "a script's activation of the furniture its actor sits in read as getting up"),
    (&["--assume-menu-mode", "false"], Kind::Assumption, "IsInMenuMode answers false"),
    (&["--scene-clock", "400"], Kind::Reading("scene_clock_v1"), "the scene clock, up to 400 advances (the count is ours)"),
    (&["--no-line-holds-ends"], Kind::Reading("scene_dialogue_no_line_holds_ends_v1"), "a dialogue action none of whose lines holds ends as it starts"),
    (&["--assume-player-in-combat", "false"], Kind::Assumption, "IsInCombat on the player answers false"),
    (&["--sit-state"], Kind::Reading("vm_sit_state_v1"), "GetSitState from the run's sitters"),
    (&["--anim-graph-start-settled"], Kind::Reading("anim_graph_start_settled_v1"), "a graph first read has played its start state's once-only sequence"),
    (&["--anim-sequence-case"], Kind::Reading("anim_graph_sequence_name_case_v1"), "a state's sequence name found ignoring case"),
    (&["--text-equal-ignore-case"], Kind::Reading("pex_text_equal_ignore_case_v1"), "texts differing only in case are equal"),
    (&["--assume-message-button", "2"], Kind::Assumption, "Message.Show answers button 2"),
    (&["--load-doors"], Kind::Reading("world_load_door_xtel_v1"), "a change of space passes through the load door to its stored teleport position"),
    (&["--line-start-scene"], Kind::Reading("dialogue_line_start_scene_v1"), "a line starts the scene its field names as it ends"),
    (&["--line-fragments"], Kind::Reading("dialogue_line_fragments_v1"), "lines run their begin and end fragments"),
    (&["--info-groups"], Kind::Reading("dialogue_info_group_conditions_v1"), "lines outside scenes held to their info group's conditions"),
    (&["--next-blockers"], Kind::Report, "what can set the stages a stopped run waits on (quest-run-next-blockers.txt)"),
    (&["--load-on-arrival"], Kind::Reading("world_load_player_arrives_v1"), "OnLoad when the player arrives"),
    (&["--action-after-actor-moves"], Kind::Reading("caller_actor_move_after_v1"), "a stage gate also holds its actor's assumed moves"),
    (&["--hello-owed"], Kind::Reading("dialogue_hello_owed_v1"), "a hello that played no line stays owed while the player stays inside"),
    (&["--package-moves-outlive-scene"], Kind::Reading("pack_destination_outlives_scene_v1"), "a stopped scene's scheduled package moves stand"),
    (&["--activate-furniture-events-deliver"], Kind::Reading("vm_furniture_activate_events_delivered_v1"), "such an activation also delivers OnActivate to the furniture's scripts"),
    (&["--sit-end-walk-events", "64"], Kind::Reading("vm_sit_events_activation_ended_by_track_v1"), "the player's sit ends when the track walks 64 units away (the distance is ours)"),
    (&["--sit-end-other-activation"], Kind::Reading("vm_sit_events_activation_ended_by_other_activation_v1"), "the player's sit ends before another activation"),
];

/// What the data does not give, one item a thing: (the lines it stands for,
/// what it is and why no rule gives it, what the person loses without it).
pub const MISSING: &[(&str, &str, &str)] = &[
    (
        "the run's --then QUEST:0 (the opening's start)",
        "the quest a new game starts with. No record names it: it carries no start flag, no story manager node lists it and no script call starts it (spec/vm.md, Where the opening stops); the game's executable starts it",
        "the run sets no stage of the opening: nobody speaks, no scene plays, nothing the opening's scripts open opens",
    ),
    (
        "the local file's start cell, --eye and --look; the run's --track FILE (its first point is the start, its points the cells the run reads)",
        "where a new game puts the player: named only by the start quest's own script (its first stage moves the player to a marker), so it follows the item above; the track was a walk planned by hand",
        "the window cannot open and play_run cannot run: there is no start (the run also refuses the world model's switches of this file without a track)",
    ),
    (
        "the run's --then QUEST:STAGE@SECONDS and its --action-after (the end of character creation)",
        "the stage the character creation's menu sets when it closes, timed by hand; the window has no such menu",
        "the run waits at the mirror",
    ),
    (
        "the run's --time-scale-global, --player-base and --hello-distance-setting",
        "the time-scale global, the player's base and the game setting of the greeting distance: the executable picks them by their editor ids or form ids; no record points at them",
        "the run refuses this file's --hello-lines, --hello-owed, --player-base-object, --assume-player-sex and --cond-70-player-sex-for lines (take them out to run without these); then game-time timers are not ordered against real time, aliases and natives that need the player's base answer nothing, no hello line plays, the lines read by the player's sex stay open and a situation's item, av and level lines are not applied (its JUMP lines say so)",
    ),
    (
        "the run's --furniture-graph-events SIT GET_UP",
        "the event names a sit sends to a furniture's behaviour graph, picked by hand from the graphs; no rule picks them yet",
        "a furniture's graph (the pods) is not told of a sit",
    ),
    (
        "the run's --assume-open, --assume-activate, --assume-talk and the --action-after gates that hold them",
        "the person's acts written at seconds by hand",
        "nothing: in the window the person's E activates what the crosshair meets and the run receives it. Except talking: E is an activation, and a stage that waits on a conversation waits",
    ),
    (
        "the run's --assume-anim-event and --assume-graph-event (with their --action-after)",
        "events the game's animation system raises (an idle's end, the robot's talking, the player's camera and Pip-Boy, the vault elevator's ascent), written at seconds by hand; the run models no animation that raises them",
        "the stages that wait on them wait (the vault's suit, the Pip-Boy, the elevator's ride up)",
    ),
    (
        "the run's --assume-line, --assume-player-choice-for, --assume-cond-for, --assume-first-line-for and the robot quest's --cond-70-player-sex-for",
        "the person's dialogue choices and the lines picked where several may play; the window has no dialogue menu. The robot quest's line read by the player's sex has no rule that leaves out the quests whose reading retimes the opening (spec/vm.md)",
        "conversations that wait on a choice wait",
    ),
    (
        "the run's --assume-actor-at",
        "where an actor walks during the opening (package travel the run does not model), written at seconds by hand",
        "the actor stays where its record places it",
    ),
    (
        "the local file's --play-elevator (six) and --play-elevator-also-with",
        "the references whose collision moves (elevators, a gear door) and a still part that rides with one, chosen where the walk met them; no rule selects them from the data yet",
        "the walker does not ride the elevators nor pass the gear door: the vault cannot be entered or left",
    ),
    (
        "the local file's --play-activate-opens and --play-activate-person",
        "the references whose timed open or activation (item 6) the person's E stands for, so needed only with those timed acts",
        "with item 6 left out, nothing; the front door is then not held closed at load (--play-held-doors-at-load reads that list)",
    ),
    (
        "the run's --actor-values and its six --actor-value-role lines (health, action-points, carry-weight, strength, endurance, agility)",
        "which actor-value records the measured formulas (E1) speak of: the measurement named them by the console's words, which are editor ids, and no rule over the records picks them; the store also needs the run's --player-base (item 4)",
        "the actor-value store stays off: conditions on actor values and levels stay undetermined, the natives that read them answer nothing, and a situation's level and av lines are not applied (its JUMP lines say so; with this item and item 4 the jump turns the store on itself)",
    ),
];

/// The run's switches file: the id-free lines labelled, then the rule's
/// lines, then a note for each missing thing.
pub fn run_args(fn70: &[String]) -> String {
    let mut s = String::new();
    s.push_str("# opening.run.args: the opening's new-game switches (quest_run new-game), written by play_setup.\n");
    s.push_str("# One argument a line; lines starting with # are notes, which the window, play.ps1 and --args leave out.\n");
    s.push_str("# Every line is ours: a reading of the run that is a pending rule (spec/hypotheses.tsv), an assumption\n");
    s.push_str("# standing for what the running game decides, or a line a rule over this data gave. None of them is measured\n");
    s.push_str("# game behaviour. What the data does not give is at the end and in MISSING.txt.\n");
    for (words, kind, what) in ID_FREE {
        match kind {
            Kind::Reading(rule) => s.push_str(&format!("# reading, pending rule {rule}: {what}\n")),
            Kind::Assumption => {
                s.push_str(&format!("# assumption (ours, not the game's): {what}\n"))
            }
            Kind::Report => s.push_str(&format!("# report: {what}\n")),
        }
        for w in *words {
            s.push_str(w);
            s.push('\n');
        }
    }
    s.push_str("# by rule from this data: every quest one of whose stage log entries carries a condition of function 70\n");
    s.push_str("# (the player's sex), read with --assume-player-sex (reading, pending rule cond_fn_70_player_sex_v1)\n");
    for q in fn70 {
        s.push_str("--cond-70-player-sex-for\n");
        s.push_str(q);
        s.push('\n');
    }
    for (i, (lines, _, _)) in MISSING.iter().enumerate() {
        if lines.contains("the run's") {
            s.push_str(&format!(
                "# missing (MISSING.txt, item {}): {lines}\n",
                i + 1
            ));
        }
    }
    s
}

/// The local argument file: manifest, data folder, the run's files, and a
/// `# missing:` note for each missing thing of the local file.
pub fn local_args(manifest: &Path, data: &Path, run: &Path, out: &Path) -> String {
    let mut s = String::new();
    s.push_str("# opening.local.args: written by play_setup from your game data (one argument a line, # starts a note).\n");
    s.push_str("# Give it first: fo4-view --args opening.local.args --args apps/fo4-view/presets/play-opening.args,\n");
    s.push_str("# or scripts/windows/play.ps1 -LocalArgs opening.local.args.\n");
    s.push_str("# The manifest: the game's fixed masters this folder holds and the archives named after each (setup.txt).\n");
    s.push_str(&format!("{}\n", manifest.display()));
    s.push_str("# The data folder.\n");
    s.push_str(&format!("{}\n", data.display()));
    for (i, (lines, what, loses)) in MISSING.iter().enumerate() {
        if lines.contains("the local file's") {
            s.push_str(&format!(
                "# missing: {lines} (MISSING.txt, item {}): {what}. Without it: {loses}.\n",
                i + 1
            ));
        }
    }
    s.push_str("# The run's new-game switches (labelled in the file) and where the run writes its outputs.\n");
    s.push_str(&format!(
        "--play-run\n{}\n--play-out\n{}\n",
        run.display(),
        out.display()
    ));
    s
}

/// MISSING.txt.
pub fn missing_text() -> String {
    let mut s = String::from(
        "What play_setup could not write: the things your game data does not give by a rule that names no record.\n\
         The repository keeps no game record ids, and play_setup writes none it did not find by a rule, so these are\n\
         left out. Each item says which lines it stands for, why the data does not give it, and what the play loses.\n\
         If you know them from your own notes, add the lines to opening.local.args and opening.run.args yourself and\n\
         remove the '# missing' lines of opening.local.args (play.ps1 refuses to start while they are there).\n\n",
    );
    for (i, (lines, what, loses)) in MISSING.iter().enumerate() {
        s.push_str(&format!(
            "{}. {lines}\n   What it is: {what}.\n   Without it: {loses}.\n\n",
            i + 1
        ));
    }
    s
}

/// setup.txt: what was read and what was decided.
pub fn setup_text(i: &Installation, fn70: &[String], accept_unmeasured: bool) -> String {
    let mut s = String::from("play_setup: what it read and decided (spec/play.md, The local files from the person's own data)\n");
    s.push_str(&format!("data folder: {}\n", i.data.display()));
    s.push_str(&format!("language: {LANGUAGE}\n"));
    s.push_str("masters (the game's fixed masters in the order the game loads them, those this folder holds):\n");
    for m in &i.masters {
        s.push_str(&format!(
            "  {}\t{} bytes\tsha256 {}\tform version {}\tHEDR {}\n",
            m.name, m.size, m.sha256, m.form_version, m.hedr
        ));
    }
    for a in &i.absent {
        s.push_str(&format!(
            "  {a}\tabsent: its records are not loaded; a record made with it does not replay the same (its quests that start with a new game are not there)\n"
        ));
    }
    s.push_str("archives mounted (each master's '<name> - <part>.ba2', the parts in byte order of their lower-case names; our rule, not the game's: its own archive lists are in its configuration files, not read here):\n");
    for a in &i.archives {
        s.push_str(&format!("  {}\tversion {}\n", a.name, a.version));
    }
    if accept_unmeasured {
        s.push_str(
            "--accept-unmeasured: archives of a version no run was measured on are mounted\n",
        );
    }
    s.push_str("left out:\n");
    for (f, why) in &i.left_out {
        s.push_str(&format!("  {f}\t{why}\n"));
    }
    for (d, n) in &i.loose {
        s.push_str(&format!(
            "  {d}/\t{n} loose files: never mounted (loose files stand over the archives' own; a script extender's or a mod's scripts would change the run)\n"
        ));
    }
    s.push_str("by rule from the records: quests one of whose stage log entries carries a condition of function 70:\n");
    for q in fn70 {
        s.push_str(&format!("  {q}\n"));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tes4(form_version: u16, hedr: f32) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(b"TES4");
        b.extend_from_slice(&18u32.to_le_bytes());
        b.extend_from_slice(&0x81u32.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&form_version.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(b"HEDR");
        b.extend_from_slice(&12u16.to_le_bytes());
        b.extend_from_slice(&hedr.to_le_bytes());
        b.extend_from_slice(&[0; 8]);
        b
    }
    fn ba2(version: u32) -> Vec<u8> {
        let mut b = b"BTDX".to_vec();
        b.extend_from_slice(&version.to_le_bytes());
        b.extend_from_slice(b"GNRL");
        b.extend_from_slice(&[0; 12]);
        b
    }
    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn tmp(name: &str) -> Tmp {
        let p = std::env::temp_dir().join(format!("fo4-play-setup-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
    /// A synthetic installation: `Game/Data` with two fixed masters, their
    /// archives, an archive of another language, one no master names, a
    /// plugin outside the fixed list and a folder of loose files.
    fn installation(t: &Tmp) -> PathBuf {
        let d = t.0.join("Game").join("Data");
        std::fs::create_dir_all(d.join("Scripts")).unwrap();
        let w = |n: &str, b: &[u8]| std::fs::write(d.join(n), b).unwrap();
        w("Fallout4.esm", &tes4(131, 1.0));
        w("DLCRobot.esm", &tes4(131, 0.95));
        w("Fallout4 - Textures1.ba2", &ba2(1));
        w("Fallout4 - Meshes.ba2", &ba2(1));
        w("Fallout4 - MeshesExtra.ba2", &ba2(1));
        w("DLCRobot - Voices_en.ba2", &ba2(1));
        w("DLCRobot - Main.ba2", &ba2(1));
        w("DLCRobot - Voices_fr.ba2", &ba2(1));
        w("ccSomething - Main.ba2", &ba2(1));
        w("ccSomething.esl", &tes4(131, 1.0));
        w("Fallout4 - Geometry.csg", b"x");
        w("Scripts/A.pex", b"x");
        d
    }

    #[test]
    fn the_rule_mounts_the_fixed_masters_and_the_archives_named_after_each() {
        let t = tmp("rule");
        let d = installation(&t);
        let i = Installation::read(&d, LANGUAGE, false).unwrap();
        let masters: Vec<&str> = i.masters.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(masters, ["Fallout4.esm", "DLCRobot.esm"]);
        assert_eq!(i.absent.len(), 5);
        let mounts: Vec<&str> = i.archives.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(
            mounts,
            [
                "Fallout4 - Meshes.ba2",
                "Fallout4 - MeshesExtra.ba2",
                "Fallout4 - Textures1.ba2",
                "DLCRobot - Main.ba2",
                "DLCRobot - Voices_en.ba2",
            ]
        );
        let left: Vec<&str> = i.left_out.iter().map(|(f, _)| f.as_str()).collect();
        assert_eq!(
            left,
            [
                "DLCRobot - Voices_fr.ba2",
                "ccSomething - Main.ba2",
                "ccSomething.esl"
            ]
        );
        assert_eq!(i.loose, [("Scripts".to_string(), 1)]);
        // The manifest loads as one and is the same bytes on a second read.
        let text = i.manifest();
        let m: fo4_core::Manifest = serde_json::from_str(&text).unwrap();
        m.validate("synthetic").unwrap();
        assert_eq!(m.mounts.len(), 5);
        assert_eq!(
            Installation::read(&d, LANGUAGE, false).unwrap().manifest(),
            text
        );
    }

    #[test]
    fn data_it_does_not_know_is_refused_with_a_reason() {
        let t = tmp("refuse");
        let d = installation(&t);
        std::fs::write(d.join("Fallout4 - Meshes.ba2"), ba2(8)).unwrap();
        let e = Installation::read(&d, LANGUAGE, false).unwrap_err();
        assert!(
            e.contains("archive version 8") && e.contains("--accept-unmeasured"),
            "{e}"
        );
        let i = Installation::read(&d, LANGUAGE, true).unwrap();
        assert!(i.archives.iter().any(|a| a.version == 8));
        std::fs::write(d.join("DLCRobot.esm"), tes4(132, 0.95)).unwrap();
        let e = Installation::read(&d, LANGUAGE, true).unwrap_err();
        assert!(e.contains("form version 132"), "{e}");
        std::fs::remove_file(d.join("Fallout4.esm")).unwrap();
        std::fs::write(d.join("DLCRobot.esm"), tes4(131, 0.95)).unwrap();
        let e = Installation::read(&d, LANGUAGE, true).unwrap_err();
        assert!(e.contains("holds no Fallout4.esm"), "{e}");
        let e = Installation::read(&d, "french", true).unwrap_err();
        assert!(e.contains("never measured"), "{e}");
    }

    #[test]
    fn the_files_go_neither_into_the_game_nor_into_a_repository() {
        let t = tmp("out");
        let d = installation(&t);
        let e = out_folder(&t.0.join("Game").join("mine"), &d).unwrap_err();
        assert!(e.contains("inside the game's folder"), "{e}");
        let repo = t.0.join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        let e = out_folder(&repo.join("a").join("b"), &d).unwrap_err();
        assert!(e.contains("Git repository"), "{e}");
        let ok = t.0.join("mine");
        out_folder(&ok, &d).unwrap();
        std::fs::write(ok.join("manifest.json"), "{}").unwrap();
        out_folder(&ok, &d).unwrap();
        std::fs::write(ok.join("notes.txt"), "x").unwrap();
        let e = out_folder(&ok, &d).unwrap_err();
        assert!(e.contains("notes.txt"), "{e}");
    }

    #[test]
    fn the_written_switches_name_no_record_but_those_a_rule_found() {
        let s = run_args(&["x.esm:00000001".to_string()]);
        let lines: Vec<&str> = s.lines().filter(|l| !l.starts_with('#')).collect();
        for l in &lines {
            assert!(
                l.starts_with("--")
                    || l.parse::<f64>().is_ok()
                    || *l == "true"
                    || *l == "false"
                    || l.split_once('=')
                        .is_some_and(|(a, b)| a.parse::<u16>().is_ok() && b.parse::<f64>().is_ok())
                    || *l == "x.esm:00000001",
                "{l}"
            );
        }
        assert_eq!(
            lines
                .iter()
                .filter(|l| **l == "--cond-70-player-sex-for")
                .count(),
            1
        );
        // Every switch once.
        let mut seen = std::collections::BTreeSet::new();
        for (w, _, _) in ID_FREE {
            assert!(seen.insert(w[0]), "{} twice", w[0]);
        }
        let local = local_args(
            Path::new("m.json"),
            Path::new("Data"),
            Path::new("r"),
            Path::new("o"),
        );
        assert!(
            local
                .lines()
                .filter(|l| l.starts_with("# missing:"))
                .count()
                >= 2
        );
        assert!(missing_text().contains(&format!("{}. ", MISSING.len())));
    }

    #[test]
    fn every_rule_the_labels_name_is_pending_in_the_registry() {
        let reg = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../spec/hypotheses.tsv"
        ))
        .unwrap();
        let status: std::collections::BTreeMap<&str, &str> = reg
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let w: Vec<&str> = l.split('\t').collect();
                Some((*w.first()?, *w.get(5)?))
            })
            .collect();
        for (w, kind, _) in ID_FREE {
            if let Kind::Reading(rule) = kind {
                assert_eq!(status.get(rule), Some(&"pending"), "{} names {rule}", w[0]);
            }
        }
    }

    #[test]
    fn the_rule_takes_the_quests_whose_log_entries_read_the_function() {
        let k = |id| FormKey {
            plugin: "Base.esm".into(),
            object_id: id,
        };
        let cond = |f: u16| {
            let mut data = [0u8; 32];
            data[8..10].copy_from_slice(&f.to_le_bytes());
            fo4_plugin::quest::Condition {
                index: 0,
                data,
                cis1: None,
                cis2: None,
            }
        };
        let quest = |fs: &[u16]| fo4_plugin::quest::Quest {
            editor_id: None,
            vmad: None,
            name: None,
            general: None,
            event: None,
            location: None,
            xnam: None,
            text_globals: Vec::new(),
            filter: None,
            // A quest condition of the function is not a log entry's.
            conditions: vec![cond(70)],
            next: None,
            event_conditions: Vec::new(),
            stages: vec![fo4_plugin::quest::Stage {
                index: 0,
                stage: 1,
                flags: 0,
                byte3: 0,
                entries: vec![fo4_plugin::quest::LogEntry {
                    index: 0,
                    flags: 0,
                    conditions: fs.iter().map(|f| cond(*f)).collect(),
                    note: None,
                    text: None,
                }],
            }],
            objectives: Vec::new(),
            next_alias: None,
            aliases: Vec::new(),
            gnam: None,
            snam: None,
            fields: Vec::new(),
        };
        let (a, b, c) = (k(0x2), k(0x1), k(0x3));
        let (qa, qb, qc) = (quest(&[70]), quest(&[14, 70]), quest(&[14]));
        let got = log_entry_function_quests([(&a, &qa), (&b, &qb), (&c, &qc)], 70);
        assert_eq!(got, ["base.esm:00000001", "base.esm:00000002"]);
    }
}
