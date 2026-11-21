//! Candidate report for a live collision probe: base-game STAT records whose
//! winning model holds exactly one `bhkNPCollisionObject` on one
//! `bhkPhysicsSystem` with one body whose shape decodes to vertices.
//!
//! One item per model (with every STAT that cites it) gives the stored values
//! a measurement of the running game needs to predict where the model's
//! collision surface lies: the node chain from the footer root to the
//! collision object's Target, the body's stored translation and four f32, the
//! shape class chain, the box of the decoded collision vertices and whether
//! those vertices are the eight corners of that box, and the box of each
//! render mesh in its own frame with its node chain. Models without any
//! collision block are listed separately, as negative controls.
//!
//! Nothing here applies a unit, a composition convention or a body
//! placement: those are the hypotheses the live probe measures
//! (`spec/hypotheses.tsv`). Output is game data and stays in the output
//! directory.
use crate::Reports;
use fo4_core::{Budget, Manifest, Result};
use fo4_havok::{
    CompressedMesh, Container, ConvexPolytope, MeshData, PhysicsSystem, ScaledConvex,
    COMPRESSED_MESH, CONVEX_POLYTOPE, PHYSICS_SYSTEM, SCALED_CONVEX,
};
use fo4_nif::{Data, Nif, SystemKind, Value};
use fo4_plugin::FormKey;
use fo4_vfs::Vfs;
use serde::Serialize;
use std::collections::BTreeMap;

/// Only base-game records: their FormIDs are the runtime IDs.
const PLUGIN: &str = "Fallout4.esm";
/// Shapes with at most this many used vertices list them.
const SMALL_VERTICES: usize = 16;

#[derive(Default, Serialize)]
pub struct Summary {
    pub stat_records: u64,
    pub models: u64,
    pub models_unresolved: u64,
    pub models_absent: u64,
    pub models_failed: u64,
    /// "status" -> models.
    pub status: BTreeMap<String, u64>,
}

#[derive(Serialize, Clone)]
struct Base {
    form_id: String,
    editor_id: Option<String>,
    record_flags: u32,
    bounds: Option<[i16; 6]>,
}

/// One NiAVObject on a chain from the footer root, root first.
#[derive(Serialize, Clone)]
struct Link {
    block: usize,
    block_type: String,
    name: Option<String>,
    /// Stored f32 bits as numbers; the 3×3 rotation in stored order.
    translation: [f32; 3],
    rotation: [f32; 9],
    scale: f32,
}

#[derive(Serialize)]
struct RenderMesh {
    chain: Vec<Link>,
    vertices: usize,
    min: [f32; 3],
    max: [f32; 3],
}

#[derive(Serialize)]
struct Shape {
    /// Class names from the body's shape down to the geometry, in order.
    classes: Vec<String>,
    /// Stored f32 at byte 20 of the geometry object (polytope only).
    polytope_f32_20: Option<f32>,
    /// Scaled convex scale and translation, as stored.
    scaled_convex: Option<([f32; 3], [f32; 3])>,
    vertices: usize,
    primitives: usize,
    min: [f32; 3],
    max: [f32; 3],
    /// Distinct values per axis (exact f32 equality) among the used vertices.
    distinct_per_axis: [usize; 3],
    /// Every used vertex is a corner of the box: at most two values per axis.
    box_corners_only: bool,
    /// The used vertices at the top value span the whole XY box.
    top_spans_box: bool,
    /// The used vertices themselves when there are at most
    /// [`SMALL_VERTICES`] of them, in decoded order.
    small_vertices: Option<Vec<[f32; 3]>>,
}

#[derive(Serialize)]
struct Probe {
    kind: &'static str,
    model: String,
    bases: Vec<Base>,
    status: String,
    target_chain: Option<Vec<Link>>,
    collision_flags: Option<u16>,
    body_id: Option<u32>,
    body_translation: Option<[f32; 3]>,
    body_rotation: Option<[f32; 4]>,
    shape: Option<Shape>,
    render: Vec<RenderMesh>,
}

fn floats(fields: &[fo4_nif::Field], name: &str) -> Vec<f32> {
    fields
        .iter()
        .filter(|f| f.name == name)
        .filter_map(|f| match f.value {
            Value::FloatBits(b) => Some(f32::from_bits(b)),
            _ => None,
        })
        .collect()
}

fn link(n: &Nif<'_>, block: usize) -> Option<Link> {
    let b = n.blocks.get(block)?;
    let fields = match &b.decoded {
        Some(Data::Node { fields, .. }) => fields,
        Some(Data::Mesh(m)) => &m.fields,
        _ => return None,
    };
    let name = fields
        .iter()
        .find(|f| f.name == "Name")
        .and_then(|f| match f.value {
            Value::StringIndex(i) => n.strings.get(i as usize),
            _ => None,
        })
        .map(|s| String::from_utf8_lossy(s).into_owned());
    let t = floats(fields, "Translation");
    let r = floats(fields, "Rotation");
    let s = floats(fields, "Scale");
    Some(Link {
        block,
        block_type: n
            .block_types
            .get(b.type_index as usize)
            .cloned()
            .unwrap_or_default(),
        name,
        translation: t.try_into().ok()?,
        rotation: r.try_into().ok()?,
        scale: *s.first()?,
    })
}

/// Parent of every block through node child lists; `None` for roots and for
/// blocks with more than one parent.
fn parents(n: &Nif<'_>) -> Vec<Option<usize>> {
    let mut p: Vec<Option<usize>> = vec![None; n.blocks.len()];
    let mut seen = vec![0u8; n.blocks.len()];
    for (i, b) in n.blocks.iter().enumerate() {
        if let Some(Data::Node { children, .. }) = &b.decoded {
            for c in children {
                if let Some(slot) = usize::try_from(*c).ok().filter(|c| *c < p.len()) {
                    seen[slot] = seen[slot].saturating_add(1);
                    p[slot] = Some(i);
                }
            }
        }
    }
    for (slot, count) in p.iter_mut().zip(seen) {
        if count > 1 {
            *slot = None;
        }
    }
    p
}

/// Chain from the footer root to `block`, root first; `None` when the block
/// does not hang below the single footer root.
fn chain(n: &Nif<'_>, parents: &[Option<usize>], block: usize) -> Option<Vec<Link>> {
    let root = match n.roots.as_slice() {
        [r] => usize::try_from(*r).ok()?,
        _ => return None,
    };
    let mut at = block;
    let mut out = Vec::new();
    for _ in 0..=n.blocks.len() {
        out.push(link(n, at)?);
        if at == root {
            out.reverse();
            return Some(out);
        }
        at = (*parents.get(at)?)?;
    }
    None
}

fn grow(bx: &mut ([f32; 3], [f32; 3]), p: [f32; 3]) {
    for (k, v) in p.iter().enumerate() {
        bx.0[k] = bx.0[k].min(*v);
        bx.1[k] = bx.1[k].max(*v);
    }
}

fn shape_view(c: &Container<'_>, index: usize, file: &str, base: u64) -> Result<Option<Shape>> {
    let mut classes = Vec::new();
    let mut at = index;
    let mut scaled = None;
    let class = |i: usize| c.objects.get(i).map_or("none", |o| o.class);
    classes.push(class(at).to_owned());
    if class(at) == SCALED_CONVEX {
        let s = ScaledConvex::read(c, at, file, base)?;
        scaled = Some((s.scale, s.translation));
        at = s.child;
        classes.push(class(at).to_owned());
    }
    let b = Budget::new(1 << 26);
    let (vertices, primitives, polytope): (Vec<[f32; 3]>, usize, Option<f32>) = match class(at) {
        COMPRESSED_MESH => {
            let shape = CompressedMesh::read(c, at, file, base)?;
            let data = MeshData::read(c, shape.data, file, base, &b)?;
            let g = data.geometry(&b)?;
            if !g.is_complete() {
                return Ok(None);
            }
            let mut used = vec![false; g.vertices.len()];
            for p in &g.primitives {
                for i in p.indices {
                    if let Some(u) = used.get_mut(i as usize) {
                        *u = true;
                    }
                }
            }
            let v = g
                .vertices
                .iter()
                .zip(&used)
                .filter(|(_, u)| **u)
                .map(|(v, _)| *v)
                .collect();
            (v, g.primitives.len(), None)
        }
        CONVEX_POLYTOPE => {
            let p = ConvexPolytope::read(c, at, file, base)?;
            let r = p
                .bytes()
                .get(20..24)
                .map(|w| f32::from_le_bytes([w[0], w[1], w[2], w[3]]));
            (p.vertices().collect(), p.face_count, r)
        }
        _ => return Ok(None),
    };
    Ok(summarize(classes, polytope, scaled, &vertices, primitives))
}

/// Box, distinct values, corner and top-span checks of the used vertices;
/// `None` for an empty set.
fn summarize(
    classes: Vec<String>,
    polytope_f32_20: Option<f32>,
    scaled_convex: Option<([f32; 3], [f32; 3])>,
    vertices: &[[f32; 3]],
    primitives: usize,
) -> Option<Shape> {
    if vertices.is_empty() {
        return None;
    }
    let mut bx = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for v in vertices {
        grow(&mut bx, *v);
    }
    let mut distinct = [0usize; 3];
    for (k, d) in distinct.iter_mut().enumerate() {
        let mut values: Vec<u32> = vertices.iter().map(|v| v[k].to_bits()).collect();
        values.sort_unstable();
        values.dedup();
        *d = values.len();
    }
    let corners = vertices
        .iter()
        .all(|v| (0..3).all(|k| v[k] == bx.0[k] || v[k] == bx.1[k]));
    let top: Vec<&[f32; 3]> = vertices.iter().filter(|v| v[2] == bx.1[2]).collect();
    let spans =
        (0..2).all(|k| top.iter().any(|v| v[k] == bx.0[k]) && top.iter().any(|v| v[k] == bx.1[k]));
    Some(Shape {
        classes,
        polytope_f32_20,
        scaled_convex,
        vertices: vertices.len(),
        primitives,
        min: bx.0,
        max: bx.1,
        distinct_per_axis: distinct,
        box_corners_only: corners,
        top_spans_box: spans,
        small_vertices: (vertices.len() <= SMALL_VERTICES).then(|| vertices.to_vec()),
    })
}

fn render(n: &Nif<'_>, parents: &[Option<usize>]) -> Vec<RenderMesh> {
    let mut out = Vec::new();
    for (i, b) in n.blocks.iter().enumerate() {
        let Some(Data::Mesh(m)) = &b.decoded else {
            continue;
        };
        let mut bx = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        let mut count = 0;
        for p in m.vertices.iter().flatten().filter_map(|v| v.position) {
            grow(&mut bx, p);
            count += 1;
        }
        if count == 0 {
            continue;
        }
        if let Some(chain) = chain(n, parents, i) {
            out.push(RenderMesh {
                chain,
                vertices: count,
                min: bx.0,
                max: bx.1,
            });
        }
    }
    out
}

/// Status and contents for one model.
fn model(n: &Nif<'_>, file: &str, b: &Budget, p: &mut Probe) -> Result<()> {
    let parents = parents(n);
    p.render = render(n, &parents);
    let col = n.collision(file, b)?;
    if col.objects.is_empty() && col.systems.is_empty() {
        p.status = "no_collision_block".into();
        return Ok(());
    }
    let ([object], [system]) = (col.objects.as_slice(), col.systems.as_slice()) else {
        p.status = "not_one_object_on_one_system".into();
        return Ok(());
    };
    if system.kind != SystemKind::Physics {
        p.status = "ragdoll_system".into();
        return Ok(());
    }
    p.collision_flags = Some(object.flags);
    p.body_id = Some(object.body_id);
    p.target_chain = usize::try_from(object.target)
        .ok()
        .and_then(|t| chain(n, &parents, t));
    if p.target_chain.is_none() {
        p.status = "target_not_below_single_root".into();
        return Ok(());
    }
    let c = Container::read(system.payload, file, system.payload_offset, b)?;
    if c.objects.first().map(|o| o.class) != Some(PHYSICS_SYSTEM) {
        p.status = "no_physics_system_object".into();
        return Ok(());
    }
    let sys = PhysicsSystem::read(&c, 0, file, system.payload_offset, b)?;
    let [body] = sys.bodies.as_slice() else {
        p.status = "not_one_body".into();
        return Ok(());
    };
    p.body_translation = Some(body.translation);
    p.body_rotation = Some(body.rotation);
    p.shape = shape_view(&c, body.shape, file, system.payload_offset)?;
    p.status = if p.shape.is_some() {
        "one_body_with_vertices".into()
    } else {
        "one_body_without_decoded_vertices".into()
    };
    Ok(())
}

pub fn sweep(m: &Manifest, r: &mut Reports) -> Result<()> {
    r.items_enabled = true;
    let v = Vfs::mount(m, &Budget::new(m.limits.max_vfs_memory))?;
    for e in &v.diagnostics {
        r.error(e)?;
    }
    v.check_complete()?;
    r.summary.vfs_memory = v.memory_used();
    r.summary.fingerprint = Some(v.fingerprint()?.to_owned());
    r.summary.fingerprint_scope = Some("assets".into());
    let index = Budget::new(m.limits.max_override_memory);
    let store = fo4_plugin::typed::Store::open(m, &index)?;
    for e in &store.diagnostics {
        r.error(e)?;
    }
    let mut s = Summary::default();
    let mut models: BTreeMap<Vec<u8>, (String, Vec<Base>)> = BTreeMap::new();
    for winner in store.winners() {
        if &winner.signature != b"STAT" || winner.deleted {
            continue;
        }
        let key: FormKey = store.overrides().form_key(winner.key, store.order());
        if !key.plugin.eq_ignore_ascii_case(PLUGIN) {
            continue;
        }
        let work = Budget::new(m.limits.max_memory);
        let Some(record) = store.raw(&key, &work)? else {
            continue;
        };
        s.stat_records += 1;
        let mut model = None;
        let mut editor = None;
        let mut bounds = None;
        for f in record.fields(&m.limits, &work)? {
            match (&f.signature, f.value) {
                (b"MODL", fo4_plugin::Value::Text(t)) if model.is_none() => model = Some(t),
                (b"EDID", fo4_plugin::Value::Text(t)) if editor.is_none() => editor = Some(t),
                (b"OBND", fo4_plugin::Value::Bounds(x)) => bounds = Some(x),
                _ => {}
            }
        }
        let Some(model) = model.filter(|m| !m.is_empty()) else {
            continue;
        };
        let resolved = match fo4_scene::paths::resolve_with(
            fo4_scene::paths::Citation::RecordModel,
            model.as_bytes(),
            &v,
            fo4_scene::RuleLevel::Measured,
            &work,
        ) {
            Ok(x) => x,
            Err(_) => {
                s.models_unresolved += 1;
                continue;
            }
        };
        models
            .entry(resolved.key)
            .or_insert_with(|| (model.clone(), Vec::new()))
            .1
            .push(Base {
                form_id: format!("{:08X}", key.object_id),
                editor_id: editor,
                record_flags: record.flags,
                bounds,
            });
    }
    for (key, (path, bases)) in models {
        s.models += 1;
        let work = Budget::new(m.limits.max_memory);
        let mut p = Probe {
            kind: "collision_probe_model",
            model: path.clone(),
            bases,
            status: String::new(),
            target_chain: None,
            collision_flags: None,
            body_id: None,
            body_translation: None,
            body_rotation: None,
            shape: None,
            render: Vec::new(),
        };
        let result = v.read_path_bytes(&key, &work).and_then(|bytes| {
            let n = Nif::read(&bytes, &path, m.game, &m.limits, &work)?;
            model(&n, &path, &work, &mut p)
        });
        if let Err(e) = result {
            // A model cited by a record but absent from the mounts is counted,
            // as the collision census does, not a read failure.
            if e.code == "MissingPath" {
                s.models_absent += 1;
                r.notice(&e)?;
            } else {
                s.models_failed += 1;
                r.error(&e)?;
            }
            continue;
        }
        *s.status.entry(p.status.clone()).or_default() += 1;
        if matches!(
            p.status.as_str(),
            "one_body_with_vertices" | "no_collision_block"
        ) {
            r.item(&p)?;
        }
    }
    let mut text = String::from("# section\tkey\tvalue\n");
    for (k, value) in [
        ("stat_records", s.stat_records),
        ("models", s.models),
        ("models_unresolved", s.models_unresolved),
        ("models_absent", s.models_absent),
        ("models_failed", s.models_failed),
    ] {
        text.push_str(&format!("total\t{k}\t{value}\n"));
    }
    for (k, value) in &s.status {
        text.push_str(&format!("status\t{k}\t{value}\n"));
    }
    r.tsv = Some(("collision-probe.tsv", text));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(v: &[[f32; 3]]) -> Shape {
        summarize(vec![COMPRESSED_MESH.into()], None, None, v, 6).unwrap()
    }

    #[test]
    fn box_corners_and_top_span() {
        let mut corners = Vec::new();
        for x in [-1.0, 1.0] {
            for y in [0.0, 2.0] {
                for z in [0.0, 3.0] {
                    corners.push([x, y, z]);
                }
            }
        }
        let s = shape(&corners);
        assert!(s.box_corners_only && s.top_spans_box);
        assert_eq!((s.min, s.max), ([-1.0, 0.0, 0.0], [1.0, 2.0, 3.0]));
        assert_eq!(s.distinct_per_axis, [2, 2, 2]);
        assert_eq!(s.small_vertices.as_ref().map(Vec::len), Some(8));
        // A vertex inside the box is not a corner; a top that misses one
        // side of the box does not span it.
        let mut inner = corners.clone();
        inner.push([0.0, 1.0, 1.0]);
        assert!(!shape(&inner).box_corners_only);
        let mut low = corners.clone();
        low.retain(|v| !(v[0] == 1.0 && v[2] == 3.0));
        assert!(!shape(&low).top_spans_box);
        assert!(summarize(Vec::new(), None, None, &[], 0).is_none());
        let many: Vec<[f32; 3]> = (0..17).map(|i| [i as f32, 0.0, 0.0]).collect();
        assert!(shape(&many).small_vertices.is_none());
    }
}
