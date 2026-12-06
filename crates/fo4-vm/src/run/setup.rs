//! Pieces every mode of a quest run sets up: the story tree, the quest
//! host, the world's event switches, the voice files, models' graphs, and
//! lookups by editor ID.
use super::*;

/// The story manager's nodes, read once when the story manager is on.
pub(super) fn story_tree(store: &Store, o: Options) -> Result<Option<Rc<Tree>>, E> {
    if !o.story {
        return Ok(None);
    }
    let b = Budget::new(store.limits.max_memory);
    Ok(Some(Rc::new(Tree::read(store, &b)?)))
}

pub(super) fn host<'s>(
    store: &'s Store,
    vfs: &'s Vfs,
    max: u64,
    o: Options,
    tree: &Option<Rc<Tree>>,
    settings: &Settings,
) -> QuestHost<'s> {
    let mut h = QuestHost::new(store, max);
    h.cond.switches = settings.cond.0.clone();
    h.cond.assume = settings.cond.1.clone();
    h.cond.assume_for = settings.cond_for.clone();
    if h.cond.switches.on(629) {
        h.cond.scripts = Some(std::cell::RefCell::new(Box::new(VfsLibrary::new(vfs, max))));
    }
    h.evaluate = o.conditions;
    h.stage_event = o.stage_event;
    h.data.enable_chain = o.enable_chain;
    h.data.child_flag_ignored = o.child_flag_ignored;
    h.cond.scene_subject_player = o.scene_subject_player;
    if o.story {
        h.story = tree.clone();
    }
    h
}

/// Switches the world's event delivery as the options say.
pub(super) fn events_on(vm: &mut Vm<'_>, o: Options, settings: &Settings) {
    vm.world.events.remote = o.remote;
    vm.world.events.custom = o.custom;
    vm.world.scenes.on = o.scenes;
    vm.world.scenes.begin_on_quest_start = o.scenes && o.scenes_with_quest;
    vm.world.scenes.stage_fields = o.scenes && o.stage_fields;
    vm.world.scenes.action_conditions = o.scenes && o.action_conditions;
    vm.world.scenes.action_percent = o.scenes && o.action_percent;
    vm.world.scenes.conditions_end = o.scenes && o.conditions_end;
    vm.world.quests.location_fills = o.location_fills;
    vm.world.scenes.line_fields = o.scenes && o.line_fields;
    if o.scenes {
        vm.world.scenes.lines = o.lines;
    }
    vm.none_arrays = o.none_arrays;
    vm.texts_ignore_case = o.texts_ignore_case;
    vm.auto_state_inherited = o.auto_state_inherited;
    vm.property_implicit_instance = o.property_implicit_instance;
    vm.cast_none = o.cast_none;
    vm.world.quests.current_highest = o.stage_current_highest;
    if o.scenes {
        vm.world.scenes.groups = settings.groups.clone();
        vm.world.scenes.clock = settings.clock.clone();
    }
}

/// The voice files of the mounted archives with the seconds their headers
/// declare, read by the caller (`fo4_audio::header_seconds`,
/// `audio_xwma_dpds_seconds_v1`), and the lines of every topic.
pub(super) fn load_voice(
    m: &Manifest,
    vfs: &std::sync::Arc<Vfs>,
    store: &Store,
    seconds: HeaderSeconds,
) -> Result<voice::Voice, E> {
    let mut v = voice::Voice {
        topics: voice::Topics::read(store),
        ..voice::Voice::default()
    };
    let c = &vfs.candidates;
    for (i, x) in c.iter().enumerate() {
        let Some(k) = &x.key else { continue };
        let winner = c.get(i + 1).and_then(|n| n.key.as_ref()) != Some(k);
        if !winner || voice::parse_path(k).is_none() {
            continue;
        }
        v.files.add_mounted(k, i);
    }
    // Each file read the first time a line needs its seconds (since W2e;
    // the same bytes and the same seconds as the start read them before).
    // A file that does not read has no seconds, as one whose header does
    // not declare them.
    let (vfs, max) = (std::sync::Arc::clone(vfs), m.limits.max_payload);
    v.files.set_reader(voice::ReadSeconds(Box::new(move |i| {
        let x = vfs.candidates.get(i)?;
        let b = Budget::new(max);
        let bytes = vfs.read_candidate(x, &b).ok()?;
        seconds(&bytes, &x.original, &b)
    })));
    Ok(v)
}

/// Reads models' graphs through the mounted archives
/// (`fo4_scene::anim_graph::model_graph`), once per model text.
pub(super) struct VfsGraphs<'a> {
    pub(super) vfs: &'a Vfs,
    pub(super) cache: BTreeMap<String, Result<Rc<fo4_scene::anim_graph::ModelGraph>, String>>,
}
impl crate::anim::GraphSource for VfsGraphs<'_> {
    fn graph(&mut self, model: &str) -> Result<Rc<fo4_scene::anim_graph::ModelGraph>, String> {
        let key = model.to_ascii_lowercase();
        if let Some(g) = self.cache.get(&key) {
            return g.clone();
        }
        let limits = self.vfs.limits().clone();
        let b = Budget::new(limits.max_memory);
        let g = fo4_scene::anim_graph::model_graph(self.vfs, model, &limits, &b).map(Rc::new);
        self.cache.insert(key, g.clone());
        g
    }
}

/// The winning NPC_ of an editor ID.
pub(super) fn npc_by_editor_id(store: &Store, b: &Budget, edid: &str) -> Result<FormKey, E> {
    Ok(store
        .winners()
        .filter(|w| !w.deleted && w.signature == *b"NPC_")
        .map(|w| store.overrides().form_key(w.key, store.order()))
        .find(|k| {
            store
                .raw(k, &b.child())
                .ok()
                .flatten()
                .and_then(|r| bind::editor_id(&r))
                .is_some_and(|e| e.eq_ignore_ascii_case(edid))
        })
        .ok_or("no NPC_ of that editor ID")?)
}

/// The DATA of the winning game setting (GMST) of an editor ID, read as
/// an f32 (`dialogue_hello_proximity_v1` reads the hello distance so).
pub(super) fn game_setting_float(store: &Store, b: &Budget, edid: &str) -> Result<f32, E> {
    for w in store
        .winners()
        .filter(|w| !w.deleted && w.signature == *b"GMST")
    {
        let k = store.overrides().form_key(w.key, store.order());
        let Some(r) = store.raw(&k, &b.child())? else {
            continue;
        };
        if !bind::editor_id(&r).is_some_and(|e| e.eq_ignore_ascii_case(edid)) {
            continue;
        }
        let d = r
            .subrecords
            .iter()
            .find(|s| s.signature == *b"DATA")
            .map(|s| r.data(s))
            .ok_or("the game setting has no DATA")?;
        let a: [u8; 4] = d
            .try_into()
            .map_err(|_| "the game setting's DATA is not 4 bytes")?;
        let v = f32::from_le_bytes(a);
        if !v.is_finite() || v < 0.0 {
            return Err("the game setting is not a finite distance".into());
        }
        return Ok(v);
    }
    Err("no game setting of that editor ID".into())
}

/// [`quest_by_editor_id`], found once a run and kept in the run's quest
/// table (`Quests::editor_ids`): a caller's gated actions ask for the same
/// editor IDs at every slice, and each search reads every quest record
/// (round 43's profile of a replay: most of the run's own time).
pub(super) fn quest_by_editor_id_in(
    vm: &mut Vm<'_>,
    store: &Store,
    b: &Budget,
    edid: &str,
) -> Result<FormKey, E> {
    quest_by_editor_id_kept(&mut vm.world.quests.editor_ids, store, b, edid)
}

/// [`quest_by_editor_id_in`] over the table `kept`.
pub(super) fn quest_by_editor_id_kept(
    kept: &mut BTreeMap<String, Option<FormKey>>,
    store: &Store,
    b: &Budget,
    edid: &str,
) -> Result<FormKey, E> {
    let key = edid.to_ascii_lowercase();
    if let Some(k) = kept.get(&key) {
        return k.clone().ok_or_else(|| "no quest of that editor ID".into());
    }
    let found = quest_by_editor_id(store, b, edid).ok();
    kept.insert(key, found.clone());
    found.ok_or_else(|| "no quest of that editor ID".into())
}

pub(super) fn quest_by_editor_id(store: &Store, b: &Budget, edid: &str) -> Result<FormKey, E> {
    Ok(store
        .winners()
        .filter(|w| !w.deleted && w.signature == *b"QUST")
        .map(|w| store.overrides().form_key(w.key, store.order()))
        .find(|k| {
            store
                .raw(k, &b.child())
                .ok()
                .flatten()
                .and_then(|r| bind::editor_id(&r))
                .is_some_and(|e| e.eq_ignore_ascii_case(edid))
        })
        .ok_or("no quest of that editor ID")?)
}

/// The GLOB whose editor ID the caller named: the role
/// `vm_timer_time_scale_v1` gives it is an assumption of the rule.
pub(super) fn time_scale_global(store: &Store, b: &Budget, name: &str) -> Option<FormKey> {
    store
        .winners()
        .filter(|w| !w.deleted && w.signature == *b"GLOB")
        .map(|w| store.overrides().form_key(w.key, store.order()))
        .find(|k| {
            store
                .raw(k, &b.child())
                .ok()
                .flatten()
                .and_then(|r| bind::editor_id(&r))
                .is_some_and(|e| e.eq_ignore_ascii_case(name))
        })
}

/// The time scale a run has: the value of the last
/// `GlobalVariable.SetValue` of the global with a determined argument, or
/// the stored FLTV when no native of the run touched the global; `None`
/// when another native touched it after that or the argument is
/// undetermined (`vm_timer_time_scale_v1`).
pub(super) fn time_scale(vm: &Vm<'_>, store: &Store, g: &FormKey, _b: &Budget) -> Option<f64> {
    let key = bind::record_key(g);
    let touched: Vec<&Effect> = vm
        .effects
        .iter()
        .filter(|e| {
            e.receiver_object
                .and_then(|o| vm.world.objects[o].key.as_ref())
                .is_some_and(|k| *k == key)
                || e.args.iter().any(|a| a.contains(&key))
        })
        .collect();
    match touched.last() {
        None => crate::data::global_fltv(store, g, store.limits.max_memory)
            .ok()
            .map(f64::from),
        Some(e) if e.native == "globalvariable.setvalue" => {
            e.args.first().and_then(|a| a.parse::<f64>().ok())
        }
        Some(e) if e.native == "globalvariable.getvalue" => {
            // A read changes nothing: the value before it stands.
            let before: Vec<&&Effect> = touched
                .iter()
                .filter(|x| x.native != "globalvariable.getvalue")
                .collect();
            match before.last() {
                None => crate::data::global_fltv(store, g, store.limits.max_memory)
                    .ok()
                    .map(f64::from),
                Some(x) if x.native == "globalvariable.setvalue" => {
                    x.args.first().and_then(|a| a.parse::<f64>().ok())
                }
                _ => None,
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod editor_id_tests {
    use super::*;
    use fo4_core::{Limits, ReadAt, SliceSource};

    struct Owned(Vec<u8>);
    impl ReadAt for Owned {
        fn name(&self) -> &str {
            "test.esm"
        }
        fn len(&self) -> u64 {
            self.0.len() as u64
        }
        fn read_exact_at(&self, o: u64, out: &mut [u8]) -> fo4_core::Result<()> {
            SliceSource {
                name: self.name(),
                bytes: &self.0,
            }
            .read_exact_at(o, out)
        }
    }

    fn sub(sig: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut v = sig.to_vec();
        v.extend((data.len() as u16).to_le_bytes());
        v.extend(data);
        v
    }

    fn record(sig: &[u8; 4], id: u32, data: &[u8]) -> Vec<u8> {
        let mut out = sig.to_vec();
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(0u32.to_le_bytes());
        out.extend(id.to_le_bytes());
        out.extend(0u32.to_le_bytes());
        out.extend(131u16.to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out.extend(data);
        out
    }

    /// Round 43's profile of a replay: the gated callers searched every
    /// quest record for the same editor IDs at every slice. The quest an
    /// editor ID names is found once and kept, and so is a miss.
    #[test]
    fn a_quest_found_by_its_editor_id_is_kept() {
        let mut hedr = 0.95f32.to_le_bytes().to_vec();
        hedr.extend(2u32.to_le_bytes());
        hedr.extend(0x900u32.to_le_bytes());
        let mut plugin = record(b"TES4", 0, &sub(b"HEDR", &hedr));
        plugin[8..12].copy_from_slice(&fo4_plugin::MASTER.to_le_bytes());
        plugin.extend(record(b"QUST", 0x900, &sub(b"EDID", b"QA\0")));
        plugin.extend(record(b"QUST", 0x910, &sub(b"EDID", b"QB\0")));
        let sources: Vec<(String, Box<dyn ReadAt>)> =
            vec![("test.esm".into(), Box::new(Owned(plugin)))];
        let store = Store::from_sources(
            fo4_core::Game::Fallout4,
            sources,
            Limits::default(),
            &Budget::new(8 << 20),
        )
        .unwrap();
        let b = Budget::new(1 << 20);
        let mut kept = BTreeMap::new();
        let qb = quest_by_editor_id_kept(&mut kept, &store, &b, "qb").unwrap();
        assert_eq!(qb, quest_by_editor_id(&store, &b, "QB").unwrap());
        assert_eq!(kept.get("qb"), Some(&Some(qb.clone())));
        assert!(quest_by_editor_id_kept(&mut kept, &store, &b, "QZ").is_err());
        assert_eq!(kept.get("qz"), Some(&None));
        // What is kept is answered without the search: a key put there
        // stands for its editor ID.
        let qa = quest_by_editor_id(&store, &b, "QA").unwrap();
        kept.insert("qb".into(), Some(qa.clone()));
        assert_eq!(
            quest_by_editor_id_kept(&mut kept, &store, &b, "QB").unwrap(),
            qa
        );
    }
}
