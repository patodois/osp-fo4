use crate::model_policy::{self, Animation, ModelPolicy};
use crate::paths::Citation;
use fo4_core::{add, limit, path_key_bytes, Budget, Error, Result, SourceSpan};
use fo4_plugin::static_frame::Class;
use fo4_vfs::Vfs;
use serde::Serialize;
use std::collections::HashMap;
#[cfg(test)]
#[path = "../../fo4-material/src/test_builder.rs"]
mod material_fixture;
struct Dependency {
    path: Vec<u8>,
    class: Citation,
    offset: u64,
    shader: Option<CitingShader>,
    slot: Option<TextureSlot>,
}
/// Where a file cites a texture: a material's slot (by the reader's slot
/// name), a NIF texture set's slot (by position) or an effect shader's
/// field; `palette` says whether the citing material or shader sets a
/// greyscale-to-palette flag (`spec/materials.md`, Missing textures).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum TextureSlot {
    Material { slot: &'static str, palette: bool },
    TextureSet(u32),
    Effect { field: &'static str, palette: bool },
}
impl TextureSlot {
    /// Whether the draw build (`fo4_render::draw`) can sample a texture
    /// cited here: a material's diffuse or base texture, a texture set's
    /// first slot, an effect shader's source texture, and a greyscale
    /// texture where a palette flag is set. Every other slot is one this
    /// unlit frame never reads.
    pub fn sampled_by_frame(self) -> bool {
        match self {
            Self::Material { slot, palette } => {
                matches!(slot, "diffuse" | "base")
                    || (palette && matches!(slot, "greyscale" | "grayscale"))
            }
            Self::TextureSet(k) => k == 0,
            Self::Effect { field, palette } => {
                field == "Source Texture" || (palette && field == "Greyscale Texture")
            }
        }
    }
}
/// How a model cites one of its dependencies: the citation class and, for a
/// shader's material name, what the citing shader holds of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Cited {
    pub class: Citation,
    pub shader: Option<CitingShader>,
    /// For a texture citation, the slot that cites it.
    pub slot: Option<TextureSlot>,
}
/// The shader block whose `Name` cites a material: its type and whether it
/// carries a texture of its own (a lighting shader's texture set with a
/// non-empty first texture, an effect shader's non-empty source texture).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CitingShader {
    pub effect: bool,
    pub texture: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum AssetKind {
    Model,
    Material,
    Texture,
}
#[derive(Debug, Serialize)]
pub struct Asset {
    pub pending_live_proof: Vec<&'static str>,
    pub alpha: Option<MaterialAlpha>,
    pub kind: AssetKind,
    #[serde(serialize_with = "fo4_core::serialize_hex")]
    pub path: Vec<u8>,
    pub origin: Option<SourceSpan>,
    pub dependencies: Vec<usize>,
    /// How each of `dependencies` is cited (same order).
    #[serde(skip)]
    pub dependency_citations: Vec<Cited>,
    pub blockers: Vec<Error>,
    /// Indices into `blockers` raised while following this file's material
    /// and texture citations (`crate::readiness::Origin::ModelCitation`).
    #[serde(skip)]
    pub citation_blockers: Vec<usize>,
    pub uninterpreted: u64,
    pub outside_blocks: std::collections::BTreeMap<String, u64>,
    pub shapes: u64,
    pub cycles: Vec<Cycle>,
    pub animations: Vec<Animation>,
    pub suppressed_texture_sets: u64,
    pub rejections: Vec<Rejection>,
    pub path_resolutions: Vec<crate::paths::ResolvedPath>,
    pub texture_audit: Vec<model_policy::TextureCitation>,
    pub ready: bool,
    #[serde(skip)]
    loading: bool,
}
#[derive(Debug, Clone, Copy, Serialize)]
pub struct MaterialAlpha {
    pub enabled: u8,
    pub source: u32,
    pub destination: u32,
    pub alpha_test_enabled: u8,
    pub alpha_test_ref: u8,
    pub previous_mode: Option<&'static str>,
    pub previously_blocked: bool,
}
#[derive(Debug, Serialize)]
pub struct Rejection {
    pub class: Citation,
    pub offset: u64,
    #[serde(serialize_with = "fo4_core::serialize_hex")]
    pub raw: Vec<u8>,
    /// For a texture citation, the slot that cites it (not serialized).
    #[serde(skip)]
    pub slot: Option<TextureSlot>,
    /// The path is rootless, and no archive or loose folder holds it with
    /// its citation's root added (`asset_path_missing_root_v1` found no
    /// file): the file is missing whichever reading (not serialized).
    #[serde(skip)]
    pub rooted_missing: bool,
}
#[derive(Debug, Serialize)]
pub struct Cycle {
    pub edges: Vec<CycleEdge>,
}
#[derive(Debug, Serialize)]
pub struct CycleEdge {
    pub from: usize,
    pub to: usize,
    pub class: Citation,
    pub offset: u64,
}
#[derive(Clone, Copy)]
struct Active {
    node: usize,
    incoming: Option<(Citation, u64)>,
}
// A fixed, bounded stack value avoids an otherwise unnecessary heap allocation.
#[allow(clippy::large_enum_variant)]
pub enum DecodedAsset<'a> {
    Model(fo4_nif::Nif<'a>),
    Material(fo4_material::Material<'a>),
    Texture(fo4_texture::Texture<'a>),
}
pub struct Assets<'a> {
    pub nodes: Vec<Asset>,
    pub path_policy: crate::RuleLevel,
    index: HashMap<Vec<u8>, usize>,
    vfs: &'a Vfs,
    allocation: Budget,
    unavailable: bool,
    active: Vec<Active>,
    /// The clock's switches the rest tags of models are read with
    /// (`crate::rest::tags_with`); all off by default.
    pub clock: crate::clock::Switches,
    /// Files read for [`Assets::with_decoded`] kept for the next read of
    /// the same asset, within a cap ([`Assets::keep_files`]; none by
    /// default).
    files: std::cell::RefCell<FileCache>,
    /// The parses [`Assets::with_decoded`] made, by kind (models,
    /// materials, textures): count and seconds ([`Assets::parses`]).
    parses: std::cell::Cell<[(u64, f64); 3]>,
    /// Models [`Assets::with_decoded`] parsed, kept for the next read of
    /// the same model within a cap ([`Assets::keep_models`]; none by
    /// default).
    models: std::cell::RefCell<ModelMemo>,
}

/// The parsed models [`Assets::keep_models`] keeps: by asset, the file's
/// bytes, the parse, and the credits the parse charged (charged again to
/// the reader's budget at a hit, so that the reader's account is the one a
/// parse leaves); the least recently used first out.
#[derive(Default)]
struct ModelMemo {
    cap: u64,
    used: u64,
    /// Bytes, parse, credits charged, the entry's size and its last stamp.
    map: HashMap<usize, ModelEntry>,
    order: std::collections::VecDeque<(usize, u64)>,
    stamp: u64,
    hits: u64,
    parsed: u64,
    /// The present round of [`Assets::age_kept`]; each entry keeps the
    /// round of its last use.
    round: u64,
}
struct ModelEntry {
    bytes: std::sync::Arc<Vec<u8>>,
    body: std::sync::Arc<fo4_nif::NifBody>,
    charge: u64,
    size: u64,
    stamp: u64,
    round: u64,
}

/// What [`Assets::keep_models`] holds: models, their counted size (file
/// bytes and parse credits), the reads it answered and the models parsed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeptModels {
    pub models: usize,
    pub bytes: u64,
    pub hits: u64,
    pub parsed: u64,
}

impl ModelMemo {
    /// The kept parse of `id`, its place refreshed.
    fn get(
        &mut self,
        id: usize,
    ) -> Option<(
        std::sync::Arc<Vec<u8>>,
        std::sync::Arc<fo4_nif::NifBody>,
        u64,
    )> {
        self.stamp += 1;
        let stamp = self.stamp;
        let round = self.round;
        let e = self.map.get_mut(&id)?;
        e.stamp = stamp;
        e.round = round;
        let out = (e.bytes.clone(), e.body.clone(), e.charge);
        self.order.push_back((id, stamp));
        if self.order.len() > 2 * self.map.len() + 64 {
            let map = &self.map;
            self.order
                .retain(|(i, s)| map.get(i).is_some_and(|e| e.stamp == *s));
        }
        Some(out)
    }
    /// Keeps a parse when its size fits a quarter of the cap, making room
    /// by the least recently used.
    fn insert(
        &mut self,
        id: usize,
        bytes: std::sync::Arc<Vec<u8>>,
        body: std::sync::Arc<fo4_nif::NifBody>,
        charge: u64,
    ) {
        let size = (bytes.len() as u64).saturating_add(charge);
        if size > self.cap / 4 || self.map.contains_key(&id) {
            return;
        }
        while self.used + size > self.cap {
            if !self.evict_one() {
                break;
            }
        }
        self.used += size;
        self.stamp += 1;
        let stamp = self.stamp;
        self.map.insert(
            id,
            ModelEntry {
                bytes,
                body,
                charge,
                size,
                stamp,
                round: self.round,
            },
        );
        self.order.push_back((id, stamp));
    }
    /// A new round; the models last used before the `keep` latest rounds
    /// leave. Returns how many left and their size.
    fn age(&mut self, keep: u64) -> (usize, u64) {
        self.round += 1;
        let cut = self.round.saturating_sub(keep);
        let (mut n, mut size) = (0, 0);
        self.map.retain(|_, e| {
            let stays = e.round >= cut;
            if !stays {
                n += 1;
                size += e.size;
            }
            stays
        });
        self.used -= size;
        let map = &self.map;
        self.order
            .retain(|(i, s)| map.get(i).is_some_and(|e| e.stamp == *s));
        (n, size)
    }
    fn evict_one(&mut self) -> bool {
        while let Some((old, s)) = self.order.pop_front() {
            if self.map.get(&old).is_some_and(|e| e.stamp == s) {
                if let Some(e) = self.map.remove(&old) {
                    self.used -= e.size;
                }
                return true;
            }
        }
        false
    }
}

/// The files [`Assets::keep_files`] keeps: by asset, the least recently
/// used first out (a read refreshes a file's place).
#[derive(Default)]
struct FileCache {
    cap: u64,
    used: u64,
    /// The bytes by asset and the stamp of their last use.
    map: HashMap<usize, (std::sync::Arc<Vec<u8>>, u64)>,
    /// The round of [`Assets::age_kept`] each kept file was last used in,
    /// and the present round.
    rounds: HashMap<usize, u64>,
    round: u64,
    /// (asset, stamp) by use, oldest first; an entry whose stamp is no
    /// longer its asset's is stale and skipped.
    order: std::collections::VecDeque<(usize, u64)>,
    stamp: u64,
    hits: u64,
    reads: u64,
    /// Files the visit of a new asset put in (read once for its parse and
    /// its later draws).
    from_visits: u64,
}

/// What [`Assets::keep_files`] holds: files, their bytes, the reads it
/// answered and the reads that went to the archives.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeptFiles {
    pub files: usize,
    pub bytes: u64,
    pub hits: u64,
    pub reads: u64,
    /// Files a new asset's visit read and kept (not counted in `reads`).
    pub from_visits: u64,
}

impl FileCache {
    /// Keeps `bytes` for asset `id` when they fit a quarter of the cap,
    /// making room by the least recently used; a kept file stays as it is.
    /// Whether the file is kept.
    fn insert(&mut self, id: usize, bytes: std::sync::Arc<Vec<u8>>) -> bool {
        let n = bytes.len() as u64;
        if n > self.cap / 4 || self.map.contains_key(&id) {
            return false;
        }
        while self.used + n > self.cap {
            if !self.evict_one() {
                break;
            }
        }
        self.used += n;
        self.stamp += 1;
        self.map.insert(id, (bytes, self.stamp));
        self.rounds.insert(id, self.round);
        self.order.push_back((id, self.stamp));
        true
    }
    /// A new round; the files last used before the `keep` latest rounds
    /// leave. Returns how many left and their bytes.
    fn age(&mut self, keep: u64) -> (usize, u64) {
        self.round += 1;
        let cut = self.round.saturating_sub(keep);
        let rounds = &mut self.rounds;
        let (mut n, mut bytes) = (0, 0);
        self.map.retain(|id, (b, _)| {
            let stays = rounds.get(id).is_some_and(|r| *r >= cut);
            if !stays {
                n += 1;
                bytes += b.len() as u64;
                rounds.remove(id);
            }
            stays
        });
        self.used -= bytes;
        let map = &self.map;
        self.order
            .retain(|(i, s)| map.get(i).is_some_and(|(_, t)| t == s));
        (n, bytes)
    }
    /// The kept bytes of `id`, its place refreshed (most recently used).
    fn get(&mut self, id: usize) -> Option<std::sync::Arc<Vec<u8>>> {
        self.stamp += 1;
        let stamp = self.stamp;
        let (bytes, s) = self.map.get_mut(&id)?;
        *s = stamp;
        let bytes = bytes.clone();
        self.rounds.insert(id, self.round);
        self.order.push_back((id, stamp));
        // Stale entries are dropped once they outnumber the live ones.
        if self.order.len() > 2 * self.map.len() + 64 {
            let map = &self.map;
            self.order
                .retain(|(i, s)| map.get(i).is_some_and(|(_, t)| t == s));
        }
        Some(bytes)
    }
    /// Removes the least recently used file; `false` when none is kept.
    fn evict_one(&mut self) -> bool {
        while let Some((old, s)) = self.order.pop_front() {
            if self.map.get(&old).is_some_and(|(_, t)| *t == s) {
                if let Some((b, _)) = self.map.remove(&old) {
                    self.used -= b.len() as u64;
                    self.rounds.remove(&old);
                }
                return true;
            }
        }
        false
    }
}
impl<'a> Assets<'a> {
    /// Keeps the files [`Assets::with_decoded`] reads and the files the
    /// visit of a new asset reads for its parse, up to `cap` bytes in all
    /// (a file above a quarter of it is not kept; the least recently used
    /// go first), so a later read of the same asset does not extract it
    /// from its archive again (a caller's policy: the play window's cell
    /// loads). `0`, the default, keeps none. What a read gives is
    /// unchanged.
    pub fn keep_files(&mut self, cap: u64) {
        let f = self.files.get_mut();
        f.cap = cap;
        while f.used > cap {
            if !f.evict_one() {
                break;
            }
        }
        if f.map.is_empty() {
            f.order.clear();
        }
    }
    /// Keeps the models [`Assets::with_decoded`] parses, up to `cap` in
    /// all (a model's file bytes and the credits its parse charged; one
    /// above a quarter of the cap is not kept; the least recently used go
    /// first), so that a later read of the same model is not parsed again
    /// (a caller's policy: the play window's cell loads). A read answered
    /// from them gives the same parse of the same bytes and charges the
    /// reader's budget what the parse charged; an error is never kept.
    /// They are not counted in [`Assets::memory_used`]. `0`, the default,
    /// keeps none.
    pub fn keep_models(&mut self, cap: u64) {
        let m = self.models.get_mut();
        m.cap = cap;
        while m.used > cap {
            if !m.evict_one() {
                break;
            }
        }
        if m.map.is_empty() {
            m.order.clear();
        }
    }
    /// Starts a new round of use of the kept files and models (a caller's
    /// policy: one round per cell load of the play window) and lets go of
    /// those last used before the `keep` latest rounds, whatever room their
    /// caps still have: what the loads of the squares left behind read and
    /// the nearer loads did not read again. What a read gives is unchanged
    /// (a file or model let go is read again from its archive). Returns
    /// the files and the models that left, each a count and bytes.
    pub fn age_kept(&mut self, keep: u64) -> [(usize, u64); 2] {
        [
            self.files.get_mut().age(keep),
            self.models.get_mut().age(keep),
        ]
    }
    /// What [`Assets::keep_models`] holds now.
    pub fn kept_models(&self) -> KeptModels {
        let m = self.models.borrow();
        KeptModels {
            models: m.map.len(),
            bytes: m.used,
            hits: m.hits,
            parsed: m.parsed,
        }
    }
    /// What [`Assets::keep_files`] holds now.
    /// The parses [`Assets::with_decoded`] made since these assets were
    /// built, by kind: models, materials, textures, each a count and the
    /// seconds spent parsing (the file's read is not counted). A
    /// measurement: reading it changes nothing.
    pub fn parses(&self) -> [(u64, f64); 3] {
        self.parses.get()
    }

    pub fn kept_files(&self) -> KeptFiles {
        let f = self.files.borrow();
        KeptFiles {
            files: f.map.len(),
            bytes: f.used,
            hits: f.hits,
            reads: f.reads,
            from_visits: f.from_visits,
        }
    }
    pub fn new(vfs: &'a Vfs, b: &Budget) -> Self {
        Self::with_policy(vfs, b, crate::RuleLevel::Facts)
    }
    pub fn with_policy(vfs: &'a Vfs, b: &Budget, path_policy: crate::RuleLevel) -> Self {
        Self {
            path_policy,
            nodes: Vec::new(),
            index: HashMap::new(),
            vfs,
            // The cache grows with every asset of the scene: an account of
            // `b`, bounded where `b` is, not a scope of one read.
            allocation: b.account(),
            unavailable: false,
            active: Vec::new(),
            clock: crate::clock::Switches::default(),
            files: Default::default(),
            parses: Default::default(),
            models: Default::default(),
        }
    }
    pub fn resolve_path(
        &self,
        c: Citation,
        raw: &[u8],
        b: &Budget,
    ) -> Result<crate::paths::ResolvedPath> {
        crate::paths::resolve_with(c, raw, self.vfs, self.path_policy, b)
    }
    pub fn memory_used(&self) -> u64 {
        self.allocation.used()
    }
    /// Moves the asset graph's credits to an account of `b`: charged there
    /// with what the graph holds (and with what it grows by from now on),
    /// released from the budget it was read under. Refused, the graph
    /// unchanged, when `b` has no room for them.
    pub fn account_to(&mut self, b: &Budget) -> Result<()> {
        let next = b.account();
        next.charge(self.allocation.used(), "asset graph", 0)?;
        self.allocation = next;
        Ok(())
    }
    /// The node of `kind` whose path is exactly `path`, as a scan of
    /// [`Assets::nodes`] finds it: through the loader's index when the
    /// entry it holds for that path is such a node, else by the scan (a
    /// node pushed without the index, or a path the index normalizes to
    /// another node's spelling). `None` when no node has it.
    pub fn find(&self, kind: AssetKind, path: &[u8]) -> Option<usize> {
        let normalized = path_key_bytes(path);
        let mut key = Vec::with_capacity(path.len() + 1);
        key.push(kind as u8);
        key.extend_from_slice(normalized.as_deref().unwrap_or(path));
        if let Some(&i) = self.index.get(&key) {
            if self
                .nodes
                .get(i)
                .is_some_and(|a| a.kind == kind && a.path == path)
            {
                return Some(i);
            }
        }
        self.nodes
            .iter()
            .position(|a| a.kind == kind && a.path == path)
    }
    pub fn unavailable(&self) -> bool {
        self.unavailable
    }
    pub fn load(&mut self, kind: AssetKind, path: &[u8], work: &Budget) -> Result<usize> {
        if self.unavailable {
            return Err(Error::new(
                "AssetCacheUnavailable",
                "asset graph",
                0,
                "new asset cache after interrupted inspection",
                "previous resource failure left unpublished entries",
            ));
        }
        let inserted = self.nodes.len();
        let result = self.visit(kind, path, work, 0, None);
        // Publication can fail after inserting an identity. Such an entry is not
        // an active recursive dependency once this top-level inspection ends.
        for node in &mut self.nodes[inserted..] {
            if node.loading {
                self.unavailable = true;
                node.loading = false;
            }
        }
        self.active.clear();
        result
    }
    fn visit(
        &mut self,
        kind: AssetKind,
        path: &[u8],
        parent: &Budget,
        depth: u64,
        incoming: Option<(Citation, u64)>,
    ) -> Result<usize> {
        let l = self.vfs.limits();
        limit(depth, l.max_depth, "asset graph", 0)?;
        let mut cache_key = Vec::new();
        let key_size = path.len().checked_add(1).ok_or_else(|| {
            Error::new(
                "Overflow",
                "asset graph",
                0,
                "path length + kind",
                path.len(),
            )
        })?;
        let lookup = parent.child();
        lookup.reserve(&mut cache_key, key_size, "asset graph", 0)?;
        cache_key.push(kind as u8);
        let normalized = path_key_bytes(path);
        cache_key.extend_from_slice(normalized.as_deref().unwrap_or(path));
        if let Some(i) = self.index.get(&cache_key).copied() {
            if self.nodes[i].loading {
                let start = self
                    .active
                    .iter()
                    .position(|f| f.node == i)
                    .ok_or_else(|| {
                        Error::new(
                            "AssetCacheUnavailable",
                            "asset graph",
                            0,
                            "loading node on active stack",
                            i,
                        )
                    })?;
                let owner = self.active.last().map(|f| f.node).ok_or_else(|| {
                    Error::new("AssetCacheUnavailable", "asset graph", 0, "active owner", i)
                })?;
                let mut edges = Vec::new();
                self.allocation
                    .reserve(&mut edges, self.active.len() - start, "cycle", 0)?;
                for j in start + 1..self.active.len() {
                    let (class, offset) = self.active[j].incoming.ok_or_else(|| {
                        Error::new(
                            "AssetCacheUnavailable",
                            "cycle",
                            0,
                            "citation on recursive edge",
                            j,
                        )
                    })?;
                    edges.push(CycleEdge {
                        from: self.active[j - 1].node,
                        to: self.active[j].node,
                        class,
                        offset,
                    });
                }
                let (class, offset) = incoming.ok_or_else(|| {
                    Error::new("AssetCacheUnavailable", "cycle", 0, "closing citation", i)
                })?;
                edges.push(CycleEdge {
                    from: owner,
                    to: i,
                    class,
                    offset,
                });
                let classes = edges
                    .iter()
                    .map(|e| e.class.rule().0)
                    .collect::<Vec<_>>()
                    .join(",");
                let label = format!("length={};edges={classes}", edges.len());
                self.allocation
                    .reserve(&mut self.nodes[owner].cycles, 1, "cycle", offset)?;
                self.nodes[owner].cycles.push(Cycle { edges });
                // Registered closure policy, not an observed engine behavior.
                // Only the material-parent self-edge adds no new file to this closure.
                if owner == i
                    && self.active.len() - start == 1
                    && class == Citation::MaterialParent
                    && kind == AssetKind::Material
                {
                    if !self.nodes[owner]
                        .pending_live_proof
                        .contains(&"bgsm_self_wetness_template_stop_v1")
                    {
                        self.allocation.reserve(
                            &mut self.nodes[owner].pending_live_proof,
                            1,
                            "cycle rule",
                            offset,
                        )?;
                        self.nodes[owner]
                            .pending_live_proof
                            .push("bgsm_self_wetness_template_stop_v1");
                    }
                    return Ok(i);
                }
                return Err(Error::new(
                    "AssetDependencyCycle",
                    "asset graph",
                    offset,
                    "acyclic dependency",
                    label,
                ));
            }
            return Ok(i);
        }
        limit(self.nodes.len() as u64 + 1, l.max_entries, "asset graph", 0)?;
        self.allocation.charge(
            (cache_key.len() + path.len() + 128) as u64,
            "asset graph",
            0,
        )?;
        self.index
            .try_reserve(1)
            .map_err(|e| Error::new("AllocationFailed", "asset graph", 0, "asset index", e))?;
        self.allocation
            .reserve(&mut self.nodes, 1, "asset graph", 0)?;
        let i = self.nodes.len();
        let mut owned = Vec::new();
        self.allocation
            .reserve(&mut owned, path.len(), "asset graph", 0)?;
        owned.extend_from_slice(path);
        self.nodes.push(Asset {
            pending_live_proof: Vec::new(),
            alpha: None,
            kind,
            path: owned,
            origin: None,
            dependencies: Vec::new(),
            dependency_citations: Vec::new(),
            blockers: Vec::new(),
            citation_blockers: Vec::new(),
            uninterpreted: 0,
            outside_blocks: std::collections::BTreeMap::new(),
            shapes: 0,
            cycles: Vec::new(),
            animations: Vec::new(),
            suppressed_texture_sets: 0,
            rejections: Vec::new(),
            path_resolutions: Vec::new(),
            texture_audit: Vec::new(),
            ready: false,
            loading: true,
        });
        // The key kept to take the node out of the index again when its
        // read was refused for want of room ([`Budget::refused_at_ceiling`]).
        let mut indexed = Vec::new();
        lookup.reserve(&mut indexed, cache_key.len(), "asset graph", 0)?;
        indexed.extend_from_slice(&cache_key);
        // Hash capacity was reserved above; publish only after all owned node
        // allocations succeeded, so a failed reserve cannot leave an invalid ID.
        self.index.insert(cache_key, i);
        self.allocation
            .reserve(&mut self.active, 1, "asset stack", 0)?;
        self.active.push(Active { node: i, incoming });
        let work = parent.child();
        let attempt = (|| {
            normalized.map_err(|e| {
                Error::new(
                    "RejectedVfsPath",
                    &e.source.file,
                    e.source.offset,
                    &e.expected,
                    &e.found,
                )
            })?;
            let c = self.vfs.winner_bytes(path).map_err(|e| {
                if e.code == "MissingPath" {
                    Error::new(
                        match kind {
                            AssetKind::Model => "MissingModel",
                            AssetKind::Material => "MissingMaterial",
                            AssetKind::Texture => "MissingTexture",
                        },
                        &e.source.file,
                        e.source.offset,
                        "winning VFS entry",
                        fo4_core::HexBytes(path),
                    )
                } else {
                    e
                }
            })?;
            let origin = self.vfs.provenance(c)?;
            self.allocation.charge(
                (origin.file.len() + origin.archive_entry.as_ref().map_or(0, String::len)) as u64,
                &origin.file,
                origin.offset,
            )?;
            self.nodes[i].origin = Some(origin);
            let bytes = std::sync::Arc::new(self.vfs.read_candidate(c, &work)?);
            // Kept for the draws that read this asset next (the files'
            // cap, `Assets::keep_files`), so it is not read twice.
            {
                let mut f = self.files.borrow_mut();
                if f.cap > 0 && f.insert(i, bytes.clone()) {
                    f.from_visits += 1;
                }
            }
            let mut deps: Vec<Dependency> = Vec::new();
            match kind {
                AssetKind::Model => {
                    let n = fo4_nif::Nif::read(
                        &bytes,
                        &c.original,
                        fo4_core::Game::Fallout4,
                        l,
                        &work,
                    )?;
                    let policy = ModelPolicy::inspect_with(&n, self.vfs, self.path_policy, &work)?;
                    // What each animation block is at rest, by what uses it
                    // (`crate::rest`); each tag is its own blocker.
                    let rest = crate::rest::tags_with(&n, self.clock, &work)?;
                    self.nodes[i].texture_audit = policy.texture_citations(&n, &self.allocation)?;
                    for (index, block) in n.blocks.iter().enumerate() {
                        if policy.visual[index] && n.block_types[block.type_index as usize] == "BSEffectShaderProperty"
                            && policy.material[index] != model_policy::MaterialStatus::Resolved
                            && block.decoded.as_ref().is_some_and(|d| model_policy::fields(d).iter().any(|f| f.name == "Source Texture" && matches!(&f.value, fo4_nif::Value::Bytes(p) if p.is_empty()))) {
                            self.block(i, Error::new("UnverifiedEffectColorOnly", &c.original, block.data.start as u64, "measured untextured effect equation", "explicit empty Source Texture"))?;
                        }
                    }

                    let mut stack = Vec::new();
                    let mut seen = Vec::new();
                    work.reserve(&mut seen, n.blocks.len(), &c.original, 0)?;
                    seen.resize(n.blocks.len(), false);
                    for root in &n.roots {
                        if *root >= 0 {
                            work.reserve(&mut stack, 1, &c.original, 0)?;
                            stack.push((*root as usize, 0));
                        }
                    }
                    while let Some((index, d)) = stack.pop() {
                        limit(d, l.max_depth, &c.original, 0)?;
                        if seen[index] {
                            continue;
                        }
                        seen[index] = true;
                        let block = &n.blocks[index];
                        let ty = &n.block_types[block.type_index as usize];
                        let class = model_policy::block_class(ty);
                        if model_policy::visibility_editor_marker(&n, index) {
                            self.block(
                                i,
                                Error::new(
                                    "UnverifiedVisibilityEditorMarker",
                                    &c.original,
                                    block.data.start as u64,
                                    "measured visibility of helper geometry",
                                    "VisibilityEditorMarker:0 mesh; raw data retained",
                                ),
                            )?;
                        }
                        if model_policy::editor_marker_object(&n, index)
                            || model_policy::editor_marker_suffix(&n, index)
                        {
                            self.block(
                                i,
                                Error::new(
                                    "UnverifiedNifEditorMarkerVisibility",
                                    &c.original,
                                    block.data.start as u64,
                                    "live visibility measurement of named editor subtree",
                                    "EditorMarker subtree retained; no hiding fact asserted",
                                ),
                            )?;
                        }
                        if model_policy::editor_marker_suffix(&n, index) {
                            self.block(
                                i,
                                Error::new(
                                    "UnverifiedNifEditorMarkerSuffixVisibility",
                                    &c.original,
                                    block.data.start as u64,
                                    "live visibility and node-identity measurement",
                                    "EditorMarker decimal suffix; interpretation unverified",
                                ),
                            )?;
                        }
                        if class == Class::Outside {
                            if !self.nodes[i].outside_blocks.contains_key(ty) {
                                self.allocation.charge(
                                    ty.len() as u64 + 128,
                                    &c.original,
                                    block.data.start as u64,
                                )?;
                            }
                            let count = self.nodes[i].outside_blocks.entry(ty.clone()).or_default();
                            *count = add(*count, 1, &c.original, block.data.start as u64)?;
                            continue;
                        }
                        if class == Class::Unknown && block.decoded.is_some() {
                            self.block(
                                i,
                                Error::new(
                                    "UnsupportedNifBlockSemantics",
                                    &c.original,
                                    block.data.start as u64,
                                    "documented static-frame role",
                                    ty,
                                ),
                            )?;
                        }
                        if class == Class::State {
                            let a = model_policy::animation(&n, &policy, index, &self.allocation)?;
                            let visual = a.target_in_visual;
                            self.allocation.reserve(
                                &mut self.nodes[i].animations,
                                1,
                                &c.original,
                                block.data.start as u64,
                            )?;
                            self.nodes[i].animations.push(a);
                            for tag in rest.get(index).map_or(&[][..], Vec::as_slice) {
                                self.block(
                                    i,
                                    Error::new(
                                        "UnsupportedAnimationRuntime",
                                        &c.original,
                                        block.data.start as u64,
                                        "static state without controller evaluation",
                                        format!("{ty};target_in_visual={visual:?};rest={tag}"),
                                    ),
                                )?;
                            }
                        }
                        for e in &block.diagnostics {
                            self.block(i, e.clone())?;
                        }
                        let Some(data) = &block.decoded else {
                            self.block(
                                i,
                                Error::new(
                                    "UnsupportedNifBlock",
                                    &c.original,
                                    block.data.start as u64,
                                    "decoded reached block",
                                    ty,
                                ),
                            )?;
                            continue;
                        };
                        if !block.raw_tail.is_empty() {
                            self.nodes[i].uninterpreted += 1;
                            self.block(
                                i,
                                Error::new(
                                    "UnsupportedNifBlockTail",
                                    &c.original,
                                    block.raw_tail.start as u64,
                                    "fully decoded reached block",
                                    ty,
                                ),
                            )?;
                        }
                        let fields = match data {
                            fo4_nif::Data::Node { fields, children } => {
                                for child in children {
                                    if *child >= 0 {
                                        work.reserve(
                                            &mut stack,
                                            1,
                                            &c.original,
                                            block.data.start as u64,
                                        )?;
                                        stack.push((*child as usize, d + 1));
                                    }
                                }
                                fields
                            }
                            fo4_nif::Data::Fields(f) => f,
                            fo4_nif::Data::Mesh(m) => {
                                self.nodes[i].shapes = add(
                                    self.nodes[i].shapes,
                                    1,
                                    &c.original,
                                    block.data.start as u64,
                                )?;
                                if m.vertices
                                    .as_ref()
                                    .is_some_and(|v| v.iter().any(|v| v.raw_skin.is_some()))
                                {
                                    self.block(
                                        i,
                                        Error::new(
                                            "UnsupportedSkinning",
                                            &c.original,
                                            block.data.start as u64,
                                            "static vertices",
                                            ty,
                                        ),
                                    )?;
                                }
                                &m.fields
                            }
                        };
                        // Texture set slots by position; an effect shader's
                        // palette flags (Shader Flags 1 bits 4 and 5).
                        let mut set_slot = 0u32;
                        let effect_palette = ty == "BSEffectShaderProperty"
                            && fields.iter().any(|f| {
                                f.name == "Shader Flags 1"
                                    && matches!(f.value, fo4_nif::Value::U32(v) if v & 0x30 != 0)
                            });
                        for f in fields {
                            let slot = if ty == "BSShaderTextureSet" && f.name == "Texture" {
                                set_slot += 1;
                                Some(TextureSlot::TextureSet(set_slot - 1))
                            } else {
                                Some(TextureSlot::Effect {
                                    field: f.name,
                                    palette: effect_palette,
                                })
                            };
                            match &f.value {
                                fo4_nif::Value::Ref(v) if *v >= 0 => {
                                    // Target is a weak back pointer, not owned controller data.
                                    if class == Class::State && model_policy::weak_edge(ty, f.name)
                                    {
                                        continue;
                                    }
                                    if policy.suppress[index] && f.name == "Texture Set" {
                                        self.nodes[i].suppressed_texture_sets = add(
                                            self.nodes[i].suppressed_texture_sets,
                                            1,
                                            &c.original,
                                            f.offset,
                                        )?;
                                        continue;
                                    }
                                    work.reserve(&mut stack, 1, &c.original, f.offset)?;
                                    stack.push((*v as usize, d + 1));
                                }
                                fo4_nif::Value::Raw(_) => {
                                    self.nodes[i].uninterpreted += 1;
                                    self.block(
                                        i,
                                        Error::new(
                                            "UnsupportedNifField",
                                            &c.original,
                                            f.offset,
                                            "interpreted reached field",
                                            format!("{ty}.{}", f.name),
                                        ),
                                    )?;
                                }
                                fo4_nif::Value::StringIndex(v)
                                    if matches!(f.name, "Name" | "Root Material")
                                        && matches!(
                                            ty.as_str(),
                                            "BSLightingShaderProperty" | "BSEffectShaderProperty"
                                        ) =>
                                {
                                    if let Some(path) = n.strings.get(*v as usize) {
                                        if !path.is_empty() {
                                            if path[path.len().saturating_sub(5)..]
                                                .eq_ignore_ascii_case(b".bgsm")
                                                || path[path.len().saturating_sub(5)..]
                                                    .eq_ignore_ascii_case(b".bgem")
                                            {
                                                push_dep(
                                                    &mut deps,
                                                    if f.name == "Root Material" {
                                                        Citation::NifRootMaterial
                                                    } else {
                                                        Citation::NifMaterial
                                                    },
                                                    path,
                                                    &work,
                                                    &c.original,
                                                    f.offset,
                                                )?;
                                                if f.name == "Name" {
                                                    if let Some(d) = deps.last_mut() {
                                                        d.shader =
                                                            Some(citing_shader(&n, ty, fields));
                                                    }
                                                }
                                            } else {
                                                self.block(
                                                    i,
                                                    Error::new(
                                                        "UnsupportedShaderMaterialName",
                                                        &c.original,
                                                        f.offset,
                                                        "BGSM/BGEM path or empty name",
                                                        fo4_core::HexBytes(path),
                                                    ),
                                                )?;
                                            }
                                        }
                                    }
                                }
                                fo4_nif::Value::Bytes(path)
                                    if !path.is_empty()
                                        && ((ty == "BSShaderTextureSet"
                                            && f.name == "Texture")
                                            || (ty == "BSEffectShaderProperty"
                                                && matches!(
                                                    f.name,
                                                    "Source Texture"
                                                        | "Greyscale Texture"
                                                        | "Environment Map Texture"
                                                        | "Normal Texture"
                                                        | "Environment Mask Texture"
                                                ))) =>
                                {
                                    push_dep(
                                        &mut deps,
                                        Citation::NifTexture,
                                        path,
                                        &work,
                                        &c.original,
                                        f.offset,
                                    )?;
                                    if let Some(d) = deps.last_mut() {
                                        d.slot = slot;
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
                AssetKind::Material => {
                    let mat = fo4_material::Material::read(&bytes, &c.original, l, &work)?;
                    use fo4_material::BlendMode;
                    let blend = &mat.common.alpha_blend;
                    if let fo4_material::Kind::Bgem(effect) = &mat.kind {
                        if effect.base_texture.bytes().is_empty() {
                            self.block(
                                i,
                                Error::new(
                                    "UnverifiedEffectColorOnly",
                                    &c.original,
                                    effect.base_texture.offset,
                                    "measured untextured effect equation",
                                    "explicit empty BGEM base texture",
                                ),
                            )?;
                        }
                    }

                    self.nodes[i].alpha = Some(MaterialAlpha {
                        enabled: blend.enabled,
                        source: blend.source,
                        destination: blend.destination,
                        alpha_test_enabled: mat.common.alpha_test.0,
                        alpha_test_ref: mat.common.alpha_test_ref,
                        previous_mode: blend.mode.as_ref().map(|m| match m {
                            BlendMode::Unknown => "Unknown",
                            BlendMode::None => "None",
                            BlendMode::Standard => "Standard",
                            BlendMode::Additive => "Additive",
                            BlendMode::Multiplicative => "Multiplicative",
                        }),
                        previously_blocked: matches!(blend.mode, None | Some(BlendMode::Unknown)),
                    });
                    self.nodes[i].uninterpreted = mat.uninterpreted_fields();
                    for (component, count) in mat.uninterpreted_components() {
                        self.block(
                            i,
                            Error::new(
                                "UnsupportedMaterialFields",
                                &c.original,
                                0,
                                format!("interpreted component; {count} uninterpreted fields"),
                                if component == "alpha_blend.enabled_factors_unsourced" {
                                    format!(
                                        "alpha_blend.enabled_factors_unsourced({},{},{})",
                                        blend.enabled, blend.source, blend.destination
                                    )
                                } else {
                                    component.into()
                                },
                            ),
                        )?;
                    }
                    let palette = mat.common.grayscale_to_palette_color.0 != 0
                        || matches!(&mat.kind, fo4_material::Kind::Bgem(e) if e.grayscale_to_palette_alpha.0 != 0);
                    for (slot, p) in mat.texture_paths() {
                        if !p.bytes().is_empty() {
                            push_dep(
                                &mut deps,
                                Citation::MaterialTexture,
                                p.bytes(),
                                &work,
                                &c.original,
                                p.offset,
                            )?;
                            if let Some(d) = deps.last_mut() {
                                d.slot = Some(TextureSlot::Material { slot, palette });
                            }
                        }
                    }
                    if let fo4_material::Kind::Bgsm(m) = &mat.kind {
                        if !m.root_material_path.bytes().is_empty() {
                            push_dep(
                                &mut deps,
                                Citation::MaterialParent,
                                m.root_material_path.bytes(),
                                &work,
                                &c.original,
                                m.root_material_path.offset,
                            )?;
                        }
                    }
                }
                AssetKind::Texture => {
                    fo4_texture::Texture::read(&bytes, &c.original, l, &work)?;
                }
            }
            for dep in deps {
                let path = match crate::paths::resolve_with(
                    dep.class,
                    &dep.path,
                    self.vfs,
                    self.path_policy,
                    &work,
                ) {
                    Ok(resolved) => {
                        for e in resolved.diagnostics(&c.original, dep.offset, &work)? {
                            self.block_citation(i, e)?;
                        }
                        let mut key = Vec::new();
                        self.allocation.reserve(
                            &mut key,
                            resolved.key.len(),
                            &c.original,
                            dep.offset,
                        )?;
                        key.extend_from_slice(&resolved.key);
                        if !resolved.hypotheses.is_empty() {
                            self.allocation.charge(
                                (dep.path.len() + resolved.key.len() + 512) as u64,
                                &c.original,
                                dep.offset,
                            )?;
                            self.allocation.reserve(
                                &mut self.nodes[i].path_resolutions,
                                1,
                                &c.original,
                                dep.offset,
                            )?;
                            self.nodes[i].path_resolutions.push(resolved);
                        }
                        key
                    }
                    Err(mut e) => {
                        let mut raw = Vec::new();
                        self.allocation.reserve(
                            &mut raw,
                            dep.path.len(),
                            &c.original,
                            dep.offset,
                        )?;
                        raw.extend_from_slice(&dep.path);
                        self.allocation.reserve(
                            &mut self.nodes[i].rejections,
                            1,
                            &c.original,
                            dep.offset,
                        )?;
                        let rooted_missing = crate::paths::candidate(dep.class, &dep.path, &work)
                            .is_ok_and(|c| {
                                c.hypotheses == [crate::hypotheses::PATH_ROOT]
                                    && self.vfs.winner_bytes(&c.key).is_err()
                            });
                        self.nodes[i].rejections.push(Rejection {
                            class: dep.class,
                            offset: dep.offset,
                            raw,
                            slot: dep.slot,
                            rooted_missing,
                        });
                        e.source.file = c.original.clone();
                        e.source.offset = dep.offset;
                        self.block_citation(i, e)?;
                        continue;
                    }
                };
                match self.visit(
                    dep.class.asset_kind(),
                    &path,
                    &work,
                    depth + 1,
                    Some((dep.class, dep.offset)),
                ) {
                    Ok(target) => {
                        if target == i
                            && dep.class == Citation::MaterialParent
                            && kind == AssetKind::Material
                            && self.nodes[i]
                                .pending_live_proof
                                .contains(&"bgsm_self_wetness_template_stop_v1")
                        {
                            // Keep the authored edge in cycles, but the terminal
                            // file-set closure must not depend on its own ready bit.
                            continue;
                        }
                        self.allocation.reserve(
                            &mut self.nodes[i].dependencies,
                            1,
                            &c.original,
                            0,
                        )?;
                        self.nodes[i].dependencies.push(target);
                        self.allocation.reserve(
                            &mut self.nodes[i].dependency_citations,
                            1,
                            &c.original,
                            0,
                        )?;
                        self.nodes[i].dependency_citations.push(Cited {
                            class: dep.class,
                            shader: dep.shader,
                            slot: dep.slot,
                        });
                    }
                    Err(e) => self.block_citation(i, e)?,
                }
            }
            Ok(())
        })();
        if let Err(e) = attempt {
            self.block(i, e)?;
        }
        if self.active.pop().is_none_or(|f| f.node != i) {
            return Err(Error::new(
                "AssetCacheUnavailable",
                "asset stack",
                0,
                "balanced active stack",
                i,
            ));
        }
        self.nodes[i].loading = false;
        self.nodes[i].ready = self.nodes[i].blockers.is_empty()
            && self.nodes[i]
                .dependencies
                .iter()
                .all(|d| self.nodes[*d].ready);
        // A read refused for want of room (this load's budget, or the
        // graph's) says nothing about the file: this load sees the node
        // blocked as it is, and a later load of the path reads it again.
        // A dependency's such refusal is the citing node's blocker too.
        if self.nodes[i]
            .blockers
            .iter()
            .any(|e| work.refused_at_ceiling(e) || self.allocation.refused_at_ceiling(e))
        {
            self.index.remove(&indexed);
        }
        Ok(i)
    }
    fn block(&mut self, i: usize, e: Error) -> Result<()> {
        self.allocation.charge(
            (e.code.len() + e.expected.len() + e.found.len() + e.source.file.len() + 128) as u64,
            &e.source.file,
            e.source.offset,
        )?;
        self.allocation.reserve(
            &mut self.nodes[i].blockers,
            1,
            &e.source.file,
            e.source.offset,
        )?;
        self.nodes[i].blockers.push(e);
        Ok(())
    }
    /// [`Self::block`] for an error met while following a citation of node `i`.
    fn block_citation(&mut self, i: usize, e: Error) -> Result<()> {
        let at = self.nodes[i].blockers.len();
        self.allocation.reserve(
            &mut self.nodes[i].citation_blockers,
            1,
            &e.source.file,
            e.source.offset,
        )?;
        self.block(i, e)?;
        self.nodes[i].citation_blockers.push(at);
        Ok(())
    }
    /// Typed, bounded re-read of any declared asset; no whole-archive extraction.
    /// The caller's budget owns allocations moved out by the callback.
    pub fn with_decoded<R>(
        &self,
        id: usize,
        b: &Budget,
        f: impl for<'v> FnOnce(DecodedAsset<'v>) -> Result<R>,
    ) -> Result<R> {
        let node = self.nodes.get(id).ok_or_else(|| {
            Error::new("InvalidAssetIndex", "asset graph", 0, self.nodes.len(), id)
        })?;
        let c = self.vfs.winner_bytes(&node.path)?;
        if node.kind == AssetKind::Model {
            let hit = {
                let mut m = self.models.borrow_mut();
                let hit = if m.cap > 0 { m.get(id) } else { None };
                if hit.is_some() {
                    m.hits += 1;
                }
                hit
            };
            if let Some((bytes, body, charge)) = hit {
                b.charge(charge, &c.original, 0)?;
                return f(DecodedAsset::Model(fo4_nif::Nif::shared(body, &bytes)));
            }
        }
        let kept = {
            let mut f = self.files.borrow_mut();
            let k = f.get(id);
            if k.is_some() {
                f.hits += 1;
            } else {
                f.reads += 1;
            }
            k
        };
        let bytes = match kept {
            Some(k) => k,
            None => {
                let read = std::sync::Arc::new(self.vfs.read_candidate(c, b)?);
                let mut f = self.files.borrow_mut();
                if f.cap > 0 {
                    f.insert(id, read.clone());
                }
                read
            }
        };
        let l = self.vfs.limits();
        let started = std::time::Instant::now();
        let parsed = match node.kind {
            AssetKind::Model => {
                let before = b.used();
                let n = fo4_nif::Nif::read(&bytes, &c.original, fo4_core::Game::Fallout4, l, b)?;
                let mut m = self.models.borrow_mut();
                if m.cap > 0 {
                    m.parsed += 1;
                    let charge = b.used().saturating_sub(before);
                    m.insert(id, bytes.clone(), n.body().clone(), charge);
                }
                DecodedAsset::Model(n)
            }
            AssetKind::Material => {
                DecodedAsset::Material(fo4_material::Material::read(&bytes, &c.original, l, b)?)
            }
            AssetKind::Texture => {
                DecodedAsset::Texture(fo4_texture::Texture::read(&bytes, &c.original, l, b)?)
            }
        };
        let kind = match node.kind {
            AssetKind::Model => 0,
            AssetKind::Material => 1,
            AssetKind::Texture => 2,
        };
        let mut p = self.parses.get();
        p[kind].0 += 1;
        p[kind].1 += started.elapsed().as_secs_f64();
        self.parses.set(p);
        f(parsed)
    }
    pub fn closure(&self, roots: &[usize], b: &Budget) -> Result<Vec<usize>> {
        let scratch = b.child();
        let mut result = Vec::new();
        let mut pending = Vec::new();
        let mut seen = std::collections::HashSet::new();
        scratch.reserve(&mut pending, roots.len(), "asset graph", 0)?;
        pending.extend_from_slice(roots);
        while let Some(i) = pending.pop() {
            let node = self.nodes.get(i).ok_or_else(|| {
                Error::new("InvalidAssetIndex", "asset graph", 0, self.nodes.len(), i)
            })?;
            if seen.contains(&i) {
                continue;
            }
            scratch.charge(32, "asset graph", 0)?;
            seen.try_reserve(1).map_err(|e| {
                Error::new("AllocationFailed", "asset graph", 0, "reached index", e)
            })?;
            seen.insert(i);
            b.reserve(&mut result, 1, "asset graph", 0)?;
            result.push(i);
            scratch.reserve(&mut pending, node.dependencies.len(), "asset graph", 0)?;
            pending.extend_from_slice(&node.dependencies);
        }
        result.sort_unstable();
        Ok(result)
    }
}
/// What a shader block with `fields` holds of its own: an effect shader's
/// source texture, a lighting shader's texture set's first texture.
fn citing_shader(n: &fo4_nif::Nif<'_>, ty: &str, fields: &[fo4_nif::Field]) -> CitingShader {
    let bytes = |f: &[fo4_nif::Field], name: &str| {
        f.iter().find_map(|x| match &x.value {
            fo4_nif::Value::Bytes(p) if x.name == name => Some(!p.is_empty()),
            _ => None,
        })
    };
    if ty == "BSEffectShaderProperty" {
        return CitingShader {
            effect: true,
            texture: bytes(fields, "Source Texture").unwrap_or(false),
        };
    }
    let set = fields.iter().find_map(|x| match x.value {
        fo4_nif::Value::Ref(r) if x.name == "Texture Set" && r >= 0 => Some(r as usize),
        _ => None,
    });
    let texture = set
        .and_then(|i| n.blocks.get(i))
        .and_then(|b| b.decoded.as_ref())
        .and_then(|d| bytes(model_policy::fields(d), "Texture"))
        .unwrap_or(false);
    CitingShader {
        effect: false,
        texture,
    }
}
fn push_dep(
    deps: &mut Vec<Dependency>,
    class: Citation,
    path: &[u8],
    b: &Budget,
    file: &str,
    offset: u64,
) -> Result<()> {
    b.reserve(deps, 1, file, offset)?;
    let mut v = Vec::new();
    b.reserve(&mut v, path.len(), file, offset)?;
    v.extend_from_slice(path);
    deps.push(Dependency {
        path: v,
        class,
        offset,
        shader: None,
        slot: None,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn terminal_self_material_publishes_ready_but_two_files_still_block() {
        fn wire(parent: &[u8]) -> Vec<u8> {
            let mut bytes = super::material_fixture::fixture(b"BGSM", 2, false, b"").v;
            bytes[32] = 0;
            let budget = Budget::new(1 << 20);
            let parsed = fo4_material::Material::read(
                &bytes,
                "synthetic",
                &fo4_core::Limits::default(),
                &budget,
            )
            .unwrap();
            let fo4_material::Kind::Bgsm(material) = parsed.kind else {
                panic!()
            };
            let at = material.root_material_path.offset as usize;
            let mut replacement = ((parent.len() + 1) as u32).to_le_bytes().to_vec();
            replacement.extend(parent);
            replacement.push(0);
            bytes.splice(at - 4..at + 1, replacement);
            bytes
        }
        let dir = fo4_core::TestDir::new("case14-material-terminal");
        std::fs::create_dir(dir.join("materials")).unwrap();
        for (name, parent) in [
            ("self.bgsm", b"self.bgsm".as_slice()),
            ("a.bgsm", b"b.bgsm"),
            ("b.bgsm", b"a.bgsm"),
            ("child.bgsm", b"absent.bgsm"),
        ] {
            std::fs::write(dir.join("materials").join(name), wire(parent)).unwrap();
        }
        let manifest = fo4_core::Manifest {
            game: fo4_core::Game::Fallout4,
            root: dir.to_path_buf(),
            language: "english".into(),
            plugins: vec![fo4_core::PluginSpec {
                name: "synthetic.esm".into(),
                path: "synthetic.esm".into(),
            }],
            mounts: vec![fo4_core::Mount::Loose {
                plugin: None,
                base: None,
                files: vec![
                    "materials/self.bgsm".into(),
                    "materials/a.bgsm".into(),
                    "materials/b.bgsm".into(),
                    "materials/child.bgsm".into(),
                ],
            }],
            required_masters: Vec::new(),
            excluded: Vec::new(),
            build: Some("synthetic".into()),
            limits: fo4_core::Limits::default(),
            archive_invalidation: None,
        };
        let vfs = Vfs::mount(&manifest, &Budget::new(1 << 20)).unwrap();
        let budget = Budget::new(4 << 20);
        let mut assets = Assets::new(&vfs, &budget);
        let id = assets
            .load(AssetKind::Material, b"materials/self.bgsm", &budget)
            .unwrap();
        assert!(assets.nodes[id].ready, "{:?}", assets.nodes[id].blockers);
        assert!(assets.nodes[id].dependencies.is_empty());
        assert_eq!(assets.closure(&[id], &budget).unwrap(), [id]);
        assert_eq!(assets.nodes[id].cycles[0].edges.len(), 1);
        let a = assets
            .load(AssetKind::Material, b"materials/a.bgsm", &budget)
            .unwrap();
        let closure = assets.closure(&[a], &budget).unwrap();
        assert_eq!(closure.len(), 2);
        assert!(!assets.nodes[a].ready);
        assert!(closure.iter().any(|id| assets.nodes[*id]
            .blockers
            .iter()
            .any(|e| e.code == "AssetDependencyCycle" && e.found.starts_with("length=2;"))));
        // A parent file that is absent is cited as a parent only: the draw
        // build reads the child's own fields (`missing`).
        let child = assets
            .load(AssetKind::Material, b"materials/child.bgsm", &budget)
            .unwrap();
        assert_eq!(
            assets.nodes[child].dependency_citations[0].class,
            Citation::MaterialParent
        );
        let closure = assets.closure(&[child], &budget).unwrap();
        let missing = crate::missing::classify(&assets, &closure, &[], &budget).unwrap();
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].roles.parent, 1);
        assert_eq!(
            missing[0].read,
            crate::missing::Read::Needed(crate::missing::PARENT_ONLY)
        );
    }
    #[test]
    fn self_parent_is_a_length_one_citation_cycle_not_a_cache_failure() {
        let dir = fo4_core::TestDir::new("case13-cycle");
        let manifest = fo4_core::Manifest {
            game: fo4_core::Game::Fallout4,
            root: dir.to_path_buf(),
            language: "english".into(),
            plugins: vec![fo4_core::PluginSpec {
                name: "synthetic.esm".into(),
                path: "synthetic.esm".into(),
            }],
            mounts: Vec::new(),
            required_masters: Vec::new(),
            excluded: Vec::new(),
            build: None,
            limits: fo4_core::Limits::default(),
            archive_invalidation: None,
        };
        let v = Vfs::mount(&manifest, &Budget::new(1 << 20)).unwrap();
        let b = Budget::new(1 << 20);
        let mut assets = Assets::new(&v, &b);
        let path = b"materials/self.bgsm".to_vec();
        let mut key = vec![AssetKind::Material as u8];
        key.extend_from_slice(&path);
        assets.index.insert(key, 0);
        assets.nodes.push(Asset {
            pending_live_proof: Vec::new(),
            alpha: None,
            kind: AssetKind::Material,
            path,
            origin: None,
            dependencies: Vec::new(),
            dependency_citations: Vec::new(),
            blockers: Vec::new(),
            citation_blockers: Vec::new(),
            uninterpreted: 0,
            outside_blocks: Default::default(),
            shapes: 0,
            cycles: Vec::new(),
            animations: Vec::new(),
            suppressed_texture_sets: 0,
            rejections: Vec::new(),
            path_resolutions: Vec::new(),
            texture_audit: Vec::new(),
            ready: false,
            loading: true,
        });
        assets.active.push(Active {
            node: 0,
            incoming: None,
        });
        let result = assets
            .visit(
                AssetKind::Material,
                b"materials/self.bgsm",
                &b,
                1,
                Some((Citation::MaterialParent, 12)),
            )
            .unwrap();
        assert_eq!(result, 0);
        assert_eq!(
            assets.nodes[0].pending_live_proof,
            ["bgsm_self_wetness_template_stop_v1"]
        );
        // A different edge class is not covered by the reviewer's decision.
        let error = assets
            .visit(
                AssetKind::Material,
                b"materials/self.bgsm",
                &b,
                1,
                Some((Citation::MaterialTexture, 14)),
            )
            .unwrap_err();
        assert_eq!(error.code, "AssetDependencyCycle");
        let cycle = &assets.nodes[0].cycles[0];
        assert_eq!(cycle.edges.len(), 1);
        assert_eq!(cycle.edges[0].from, 0);
        assert_eq!(cycle.edges[0].to, 0);
        assert_eq!(cycle.edges[0].class, Citation::MaterialParent);
        assert_eq!(cycle.edges[0].offset, 12);
        assets.nodes.push(Asset {
            pending_live_proof: Vec::new(),
            alpha: None,
            kind: AssetKind::Material,
            path: b"materials/other.bgsm".to_vec(),
            origin: None,
            dependencies: Vec::new(),
            dependency_citations: Vec::new(),
            blockers: Vec::new(),
            citation_blockers: Vec::new(),
            uninterpreted: 0,
            outside_blocks: Default::default(),
            shapes: 0,
            cycles: Vec::new(),
            animations: Vec::new(),
            suppressed_texture_sets: 0,
            rejections: Vec::new(),
            path_resolutions: Vec::new(),
            texture_audit: Vec::new(),
            ready: false,
            loading: true,
        });
        assets.active.push(Active {
            node: 1,
            incoming: Some((Citation::MaterialParent, 20)),
        });
        let error = assets
            .visit(
                AssetKind::Material,
                b"materials/self.bgsm",
                &b,
                2,
                Some((Citation::MaterialParent, 30)),
            )
            .unwrap_err();
        assert_eq!(error.code, "AssetDependencyCycle");
        assert!(error.found.starts_with("length=2;"));
        assert!(assets.nodes[1].pending_live_proof.is_empty());
        assert!(!assets.unavailable());
    }

    /// `Assets::keep_files`' store: the least recently used files leave
    /// first to make room, a read refreshes a file, a file above a quarter
    /// of the cap is not kept, a file kept once is not kept twice.
    #[test]
    fn kept_files_leave_least_recently_used_first_within_the_cap() {
        let bytes = |n: usize| std::sync::Arc::new(vec![0u8; n]);
        let mut f = FileCache {
            cap: 100,
            ..FileCache::default()
        };
        assert!(f.insert(1, bytes(20)));
        assert!(f.insert(2, bytes(25)));
        assert!(!f.insert(3, bytes(26)));
        assert_eq!((f.map.len(), f.used), (2, 45));
        assert!(!f.insert(2, bytes(25)));
        assert_eq!(f.order.len(), 2);
        // File 1 is read again: file 2 is now the least recently used.
        assert!(f.get(1).is_some());
        for id in 4..7 {
            f.insert(id, bytes(20));
        }
        // 20 + 25 + 3 x 20 = 105 > 100: file 2 left, file 1 stayed.
        assert!(f.map.contains_key(&1) && !f.map.contains_key(&2));
        assert_eq!(f.used, 80);
        assert!(f.used <= f.cap);
        // Many reads of one file leave the stale entries bounded.
        for _ in 0..1000 {
            f.get(1);
        }
        assert!(f.order.len() <= 2 * f.map.len() + 65, "{}", f.order.len());
        // The next file in goes in place of the least recently used (4).
        f.insert(7, bytes(21));
        assert!(!f.map.contains_key(&4) && f.map.contains_key(&1));
        assert!(f.used <= f.cap);
    }

    #[test]
    fn the_model_memo_keeps_within_its_cap_least_recent_out() {
        let body = || {
            std::sync::Arc::new(fo4_nif::NifBody {
                version: 0x14020007,
                user_version: 12,
                bs_version: 130,
                exports: Vec::new(),
                block_types: Vec::new(),
                strings: Vec::new(),
                max_string_length: 0,
                groups: Vec::new(),
                roots: Vec::new(),
                blocks: Vec::new(),
            })
        };
        let bytes = |n: usize| std::sync::Arc::new(vec![0u8; n]);
        let mut m = ModelMemo {
            cap: 100,
            ..ModelMemo::default()
        };
        // A model counts its bytes and its parse's credits; one above a
        // quarter of the cap is not kept.
        m.insert(1, bytes(10), body(), 10);
        m.insert(2, bytes(30), body(), 0);
        assert_eq!((m.map.len(), m.used), (1, 20));
        m.insert(3, bytes(20), body(), 5);
        m.insert(4, bytes(20), body(), 5);
        assert_eq!(m.used, 70);
        // A read refreshes 1; the next insert past the cap drops 3.
        assert_eq!(m.get(1).map(|(_, _, c)| c), Some(10));
        m.insert(5, bytes(20), body(), 5);
        m.insert(6, bytes(20), body(), 5);
        assert!(m.map.contains_key(&1) && !m.map.contains_key(&3));
        assert!(m.used <= m.cap);
        assert!(m.get(3).is_none());
    }

    /// `Assets::age_kept`: a file or model not used in the latest rounds
    /// leaves though its cap has room; one used in any of them stays.
    #[test]
    fn kept_files_and_models_not_used_in_the_latest_rounds_leave() {
        let bytes = |n: usize| std::sync::Arc::new(vec![0u8; n]);
        let mut f = FileCache {
            cap: 1000,
            ..FileCache::default()
        };
        f.insert(1, bytes(10));
        f.insert(2, bytes(20));
        // Round 1: file 1 read again, file 3 new.
        assert_eq!(f.age(2), (0, 0));
        assert!(f.get(1).is_some());
        f.insert(3, bytes(30));
        // Round 2: nothing used; files 1, 2 and 3 were used within two rounds.
        assert_eq!(f.age(2), (0, 0));
        // Round 3: file 2 (last used in round 0) leaves, 1 and 3 stay.
        assert_eq!(f.age(2), (1, 20));
        assert!(!f.map.contains_key(&2) && f.map.contains_key(&1) && f.map.contains_key(&3));
        assert_eq!(f.used, 40);
        // Round 4: both leave; nothing stale is left behind.
        assert_eq!(f.age(2), (2, 40));
        assert_eq!(
            (f.map.len(), f.used, f.order.len(), f.rounds.len()),
            (0, 0, 0, 0)
        );

        let body = || {
            std::sync::Arc::new(fo4_nif::NifBody {
                version: 0x14020007,
                user_version: 12,
                bs_version: 130,
                exports: Vec::new(),
                block_types: Vec::new(),
                strings: Vec::new(),
                max_string_length: 0,
                groups: Vec::new(),
                roots: Vec::new(),
                blocks: Vec::new(),
            })
        };
        let mut m = ModelMemo {
            cap: 1000,
            ..ModelMemo::default()
        };
        m.insert(1, bytes(10), body(), 5);
        m.insert(2, bytes(10), body(), 5);
        m.age(1);
        assert!(m.get(2).is_some());
        // Round 2 keeps only what round 1 used.
        assert_eq!(m.age(1), (1, 15));
        assert!(m.map.contains_key(&2) && !m.map.contains_key(&1));
        assert_eq!(m.used, 15);
    }
    /// code-4a F01: a read refused for want of room is not kept as the
    /// file's blocker: the load that met it sees the node blocked, a later
    /// load of the path with room reads it again. A file's own refusal is
    /// kept.
    #[test]
    fn a_read_refused_for_want_of_room_is_read_again_by_a_later_load() {
        let dir = fo4_core::TestDir::new("assets-refused-room");
        let root = dir.join("Data");
        std::fs::create_dir_all(root.join("textures")).unwrap();
        // A one-texel RGBA8 DDS (legacy header, byte masks).
        let mut h = [0u32; 31];
        h[0] = 124;
        h[1] = 0x100f;
        h[2] = 1;
        h[3] = 1;
        h[4] = 4;
        h[6] = 1;
        h[18] = 32;
        h[19] = 0x41;
        h[21] = 32;
        h[22] = 0xff;
        h[23] = 0xff00;
        h[24] = 0xff0000;
        h[25] = 0xff00_0000;
        h[26] = 0x1000;
        let mut dds = b"DDS ".to_vec();
        for n in h {
            dds.extend(n.to_le_bytes());
        }
        dds.extend([1, 2, 3, 255]);
        std::fs::write(root.join("textures/t.dds"), &dds).unwrap();
        std::fs::write(root.join("textures/bad.dds"), b"not a texture").unwrap();
        let manifest = fo4_core::Manifest {
            game: fo4_core::Game::Fallout4,
            root,
            language: "english".into(),
            plugins: vec![fo4_core::PluginSpec {
                name: "synthetic.esm".into(),
                path: "synthetic.esm".into(),
            }],
            mounts: vec![fo4_core::Mount::Loose {
                plugin: None,
                base: None,
                files: vec!["textures/t.dds".into(), "textures/bad.dds".into()],
            }],
            required_masters: Vec::new(),
            excluded: Vec::new(),
            build: None,
            limits: fo4_core::Limits::default(),
            archive_invalidation: None,
        };
        let v = Vfs::mount(&manifest, &Budget::new(1 << 20)).unwrap();
        let b = Budget::new(1 << 20);
        let mut assets = Assets::new(&v, &b);
        let refused = assets
            .load(AssetKind::Texture, b"textures\\t.dds", &Budget::new(100))
            .unwrap();
        let n = &assets.nodes[refused];
        assert!(!n.ready);
        assert_eq!(n.blockers[0].code, "LimitExceeded", "{:?}", n.blockers);
        let read = assets
            .load(
                AssetKind::Texture,
                b"textures\\t.dds",
                &Budget::new(1 << 20),
            )
            .unwrap();
        assert_ne!(read, refused);
        assert!(
            assets.nodes[read].ready,
            "{:?}",
            assets.nodes[read].blockers
        );
        // Read once with room: kept.
        let again = assets
            .load(AssetKind::Texture, b"textures\\t.dds", &Budget::new(100))
            .unwrap();
        assert_eq!(again, read);
        // The file's own refusal stays the node's.
        let bad = assets
            .load(
                AssetKind::Texture,
                b"textures\\bad.dds",
                &Budget::new(1 << 20),
            )
            .unwrap();
        assert!(!assets.nodes[bad].blockers.is_empty());
        let bad_again = assets
            .load(
                AssetKind::Texture,
                b"textures\\bad.dds",
                &Budget::new(1 << 20),
            )
            .unwrap();
        assert_eq!(bad_again, bad);
    }
    /// `Assets::account_to` moves the graph's credits to the new budget
    /// and refuses one without room for them.
    #[test]
    fn the_asset_graph_moves_its_credits_to_another_budget() {
        let dir = fo4_core::TestDir::new("assets-account");
        let manifest = fo4_core::Manifest {
            game: fo4_core::Game::Fallout4,
            root: dir.to_path_buf(),
            language: "english".into(),
            plugins: vec![fo4_core::PluginSpec {
                name: "synthetic.esm".into(),
                path: "synthetic.esm".into(),
            }],
            mounts: Vec::new(),
            required_masters: Vec::new(),
            excluded: Vec::new(),
            build: None,
            limits: fo4_core::Limits::default(),
            archive_invalidation: None,
        };
        let v = Vfs::mount(&manifest, &Budget::new(1 << 20)).unwrap();
        let first = Budget::new(1 << 20);
        let mut assets = Assets::new(&v, &first);
        assets.allocation.charge(1000, "synthetic", 0).unwrap();
        assert_eq!(first.used(), 1000);
        let small = Budget::new(999);
        assert!(assets.account_to(&small).is_err());
        assert_eq!((first.used(), small.used()), (1000, 0));
        let next = Budget::new(1 << 20);
        assets.account_to(&next).unwrap();
        assert_eq!((first.used(), next.used()), (0, 1000));
        assert_eq!(assets.memory_used(), 1000);
        // What it grows by is the new budget's.
        assets.allocation.charge(24, "synthetic", 0).unwrap();
        assert_eq!((first.used(), next.used()), (0, 1024));
    }
    /// `Assets::find` answers as the scan of the nodes in order does (an
    /// indexed node, one pushed without the index, a spelling the index
    /// normalizes to another node's, a kind that differs), and a long
    /// table is looked up without a scan per lookup.
    #[test]
    fn find_answers_as_the_scan_and_without_a_scan_per_lookup() {
        let dir = fo4_core::TestDir::new("assets-find");
        let manifest = fo4_core::Manifest {
            game: fo4_core::Game::Fallout4,
            root: dir.to_path_buf(),
            language: "english".into(),
            plugins: vec![fo4_core::PluginSpec {
                name: "synthetic.esm".into(),
                path: "synthetic.esm".into(),
            }],
            mounts: Vec::new(),
            required_masters: Vec::new(),
            excluded: Vec::new(),
            build: None,
            limits: fo4_core::Limits::default(),
            archive_invalidation: None,
        };
        let v = Vfs::mount(&manifest, &Budget::new(1 << 20)).unwrap();
        let b = Budget::new(1 << 20);
        let mut assets = Assets::new(&v, &b);
        let node = |kind: AssetKind, path: Vec<u8>| Asset {
            pending_live_proof: Vec::new(),
            alpha: None,
            kind,
            path,
            origin: None,
            dependencies: Vec::new(),
            dependency_citations: Vec::new(),
            blockers: Vec::new(),
            citation_blockers: Vec::new(),
            uninterpreted: 0,
            outside_blocks: Default::default(),
            shapes: 0,
            cycles: Vec::new(),
            animations: Vec::new(),
            suppressed_texture_sets: 0,
            rejections: Vec::new(),
            path_resolutions: Vec::new(),
            texture_audit: Vec::new(),
            ready: true,
            loading: false,
        };
        let count = 100_000usize;
        for k in 0..count {
            let path = format!("meshes\\set{}\\m{k}.nif", k % 7).into_bytes();
            let mut key = vec![AssetKind::Model as u8];
            key.extend(path_key_bytes(&path).unwrap());
            assets.index.insert(key, assets.nodes.len());
            assets.nodes.push(node(AssetKind::Model, path));
        }
        // Pushed without the index; and a spelling whose normal form is an
        // indexed node's.
        assets
            .nodes
            .push(node(AssetKind::Texture, b"textures\\t.dds".to_vec()));
        assets
            .nodes
            .push(node(AssetKind::Model, b"MESHES/SET0/M0.NIF".to_vec()));
        let scan = |a: &Assets<'_>, kind: AssetKind, path: &[u8]| {
            a.nodes
                .iter()
                .position(|n| n.kind == kind && n.path == path)
        };
        for (kind, path) in [
            (AssetKind::Model, b"meshes\\set3\\m10.nif".as_slice()),
            (AssetKind::Texture, b"textures\\t.dds"),
            (AssetKind::Model, b"MESHES/SET0/M0.NIF"),
            (AssetKind::Model, b"meshes/set0/m0.nif"),
            (AssetKind::Material, b"meshes\\set3\\m10.nif"),
            (AssetKind::Model, b"meshes\\absent.nif"),
        ] {
            assert_eq!(
                assets.find(kind, path),
                scan(&assets, kind, path),
                "{}",
                String::from_utf8_lossy(path)
            );
        }
        assert_eq!(
            assets.find(AssetKind::Model, b"MESHES/SET0/M0.NIF"),
            Some(count + 1)
        );
        // Every indexed node once: a scan per lookup would compare about
        // count * count / 2 paths.
        let started = std::time::Instant::now();
        for k in (0..count).rev() {
            let path = format!("meshes\\set{}\\m{k}.nif", k % 7).into_bytes();
            assert_eq!(assets.find(AssetKind::Model, &path), Some(k));
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
    }
}
