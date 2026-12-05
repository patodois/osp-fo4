//! `FO4_VIEW_MEMORY=SECONDS` (measurement only): every that many seconds
//! of the window's wall clock, one line of what the window holds: the
//! GPU memory wgpu's allocator gave out (where the backend has one:
//! Direct3D 12 and Vulkan; Metal says none), summed by the resources'
//! labels with the digits of a label taken out (Bevy numbers its slabs),
//! and the main world's asset counts; then each label whose bytes or count
//! changed since the last line; and, from the render world, how many
//! objects of each kind wgpu holds by id. Nothing is drawn differently.
use bevy::prelude::*;
use bevy::render::renderer::RenderDevice;
use std::collections::BTreeMap;

/// The seconds between two lines (`FO4_VIEW_MEMORY`), `None` when unset,
/// unread or not above 0.
pub fn every() -> Option<f64> {
    std::env::var("FO4_VIEW_MEMORY")
        .ok()?
        .parse::<f64>()
        .ok()
        .filter(|s| s.is_finite() && *s > 0.0)
}

/// A label with its digits taken out: `general mesh slab 12 (vertex
/// buffer)` and `... slab 13 ...` sum together.
pub fn label_kind(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut digits = false;
    for c in name.chars() {
        if c.is_ascii_digit() {
            if !digits {
                out.push('#');
            }
            digits = true;
        } else {
            digits = false;
            out.push(c);
        }
    }
    out
}

/// Count and bytes of each label kind.
pub type Kinds = BTreeMap<String, (u64, u64)>;

/// The allocations summed by [`label_kind`].
pub fn kinds<'a>(allocations: impl Iterator<Item = (&'a str, u64)>) -> Kinds {
    let mut k = Kinds::new();
    for (name, size) in allocations {
        let e = k.entry(label_kind(name)).or_default();
        e.0 += 1;
        e.1 += size;
    }
    k
}

/// The kinds whose count or bytes changed from `before` to `now`, largest
/// change in bytes first: (kind, count change, bytes change, bytes now).
pub fn changes(before: &Kinds, now: &Kinds) -> Vec<(String, i64, i64, u64)> {
    let mut out = Vec::new();
    for name in before.keys().chain(now.keys()) {
        if out.iter().any(|c: &(String, i64, i64, u64)| &c.0 == name) {
            continue;
        }
        let a = before.get(name).copied().unwrap_or_default();
        let b = now.get(name).copied().unwrap_or_default();
        if a != b {
            out.push((
                name.clone(),
                b.0 as i64 - a.0 as i64,
                b.1 as i64 - a.1 as i64,
                b.1,
            ));
        }
    }
    out.sort_by(|x, y| y.2.abs().cmp(&x.2.abs()).then(x.0.cmp(&y.0)));
    out
}

/// `FO4_VIEW_WRITE_CHURN=N[,BYTES]` (measurement only): N writes of BYTES
/// (default 256) into one small buffer of the viewer's every frame, each
/// through the queue as Bevy writes its own per-frame buffers, to measure
/// what one such write costs the process over time. Nothing is drawn
/// differently.
pub fn churn() -> Option<(u32, u64)> {
    let v = std::env::var("FO4_VIEW_WRITE_CHURN").ok()?;
    let mut w = v.split(',');
    let n = w.next()?.trim().parse::<u32>().ok().filter(|n| *n > 0)?;
    let bytes = match w.next() {
        Some(b) => b
            .trim()
            .parse::<u64>()
            .ok()
            .filter(|b| *b >= 4 && b % 4 == 0)?,
        None => 256,
    };
    Some((n, bytes))
}

/// [`churn`]'s numbers, for [`churn_writes`].
#[derive(Resource)]
pub struct Churn {
    pub n: u32,
    pub bytes: u64,
}

/// The writes of [`churn`], a system of the last schedule.
pub fn churn_writes(
    churn: Res<Churn>,
    device: Option<Res<RenderDevice>>,
    queue: Option<Res<bevy::render::renderer::RenderQueue>>,
    mut buffer: Local<Option<bevy::render::render_resource::Buffer>>,
) {
    let (Some(device), Some(queue)) = (device, queue) else {
        return;
    };
    let b = buffer.get_or_insert_with(|| {
        device.create_buffer(&bevy::render::render_resource::BufferDescriptor {
            label: Some("fo4-view write churn"),
            size: churn.bytes,
            usage: bevy::render::render_resource::BufferUsages::COPY_DST
                | bevy::render::render_resource::BufferUsages::STORAGE,
            mapped_at_creation: false,
        })
    });
    let data = vec![0u8; churn.bytes as usize];
    for _ in 0..churn.n {
        queue.write_buffer(b, 0, &data);
    }
}

fn mib(b: f64) -> f64 {
    b / (1024.0 * 1024.0)
}

/// The window's memory lines' state.
#[derive(Resource)]
pub struct MemoryLog {
    every: f64,
    started: std::time::Instant,
    next: f64,
    before: Kinds,
}

impl MemoryLog {
    pub fn new(every: f64) -> Self {
        Self {
            every,
            started: std::time::Instant::now(),
            next: 0.0,
            before: Kinds::new(),
        }
    }
}

/// The line, when it is due (a system of the last schedule).
pub fn report(world: &mut World) {
    let now = {
        let Some(log) = world.get_resource::<MemoryLog>() else {
            return;
        };
        let t = log.started.elapsed().as_secs_f64();
        if t < log.next {
            return;
        }
        t
    };
    let frame = world
        .get_resource::<bevy::diagnostic::FrameCount>()
        .map_or(0, |f| f.0);
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64());
    let report = world
        .get_resource::<RenderDevice>()
        .and_then(|d| d.wgpu_device().generate_allocator_report());
    let len = |n: Option<usize>| n.map_or("-".to_string(), |n| n.to_string());
    let assets = format!(
        "assets: meshes {}, images {}, standard materials {}",
        len(world.get_resource::<Assets<Mesh>>().map(|a| a.len())),
        len(world.get_resource::<Assets<Image>>().map(|a| a.len())),
        len(world
            .get_resource::<Assets<StandardMaterial>>()
            .map(|a| a.len())),
    );
    let Some(mut log) = world.get_resource_mut::<MemoryLog>() else {
        return;
    };
    log.next = now + log.every;
    let Some(r) = report else {
        println!(
            "memory at {now:.1} s (frame {frame}, unix {unix:.3}): no GPU allocator report on this backend; {assets}"
        );
        return;
    };
    let k = kinds(r.allocations.iter().map(|a| (a.name.as_str(), a.size)));
    let mut top: Vec<_> = k.iter().collect();
    top.sort_by(|a, b| b.1 .1.cmp(&a.1 .1).then(a.0.cmp(b.0)));
    let top: Vec<String> = top
        .iter()
        .take(8)
        .map(|(n, (c, b))| format!("{n} x{c} {:.1} MiB", mib(*b as f64)))
        .collect();
    let changed: Vec<String> = changes(&log.before, &k)
        .iter()
        .take(8)
        .map(|(n, c, b, now)| {
            format!(
                "{n} {c:+} ({:+.1} MiB, {:.1} MiB now)",
                mib(*b as f64),
                mib(*now as f64)
            )
        })
        .collect();
    println!(
        "memory at {now:.1} s (frame {frame}, unix {unix:.3}): GPU allocator {:.1} MiB in {} allocations, {:.1} MiB in {} blocks; {assets}; largest: {}; changed: {}",
        mib(r.total_allocated_bytes as f64),
        r.allocations.len(),
        mib(r.total_reserved_bytes as f64),
        r.blocks.len(),
        top.join("; "),
        if changed.is_empty() {
            "none".to_string()
        } else {
            changed.join("; ")
        }
    );
    log.before = k;
}

/// The render world's line, on the same clock as [`report`]: how many
/// objects of each kind wgpu holds by id for the program (Bevy and the
/// viewer), so a count that climbs frame after frame shows a leak above
/// wgpu, and flat counts put it below.
#[derive(Resource)]
pub struct ObjectsLog {
    every: f64,
    started: std::time::Instant,
    next: f64,
}

impl ObjectsLog {
    pub fn new(every: f64) -> Self {
        Self {
            every,
            started: std::time::Instant::now(),
            next: 0.0,
        }
    }
}

/// [`ObjectsLog`]'s line, when it is due (a system of the render schedule).
pub fn objects(
    mut log: ResMut<ObjectsLog>,
    instance: Option<Res<bevy::render::renderer::RenderInstance>>,
) {
    let now = log.started.elapsed().as_secs_f64();
    if now < log.next {
        return;
    }
    log.next = now + log.every;
    let Some(report) = instance.and_then(|i| i.generate_report()) else {
        return;
    };
    let h = report.hub_report();
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64());
    println!(
        "objects at {now:.1} s (unix {unix:.3}): buffers {}, textures {}, texture views {}, samplers {}, bind groups {}, bind group layouts {}, command encoders {}, command buffers {}, query sets {}, render pipelines {}, compute pipelines {}, shader modules {}, surfaces {}",
        h.buffers.num_allocated,
        h.textures.num_allocated,
        h.texture_views.num_allocated,
        h.samplers.num_allocated,
        h.bind_groups.num_allocated,
        h.bind_group_layouts.num_allocated,
        h.command_encoders.num_allocated,
        h.command_buffers.num_allocated,
        h.query_sets.num_allocated,
        h.render_pipelines.num_allocated,
        h.compute_pipelines.num_allocated,
        h.shader_modules.num_allocated,
        report.surfaces().num_allocated,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_sum_without_their_digits() {
        assert_eq!(
            label_kind("general mesh slab 12 (vertex buffer)"),
            "general mesh slab # (vertex buffer)"
        );
        let k = kinds(
            [
                ("large mesh slab 3 (vertex buffer)", 10),
                ("large mesh slab 41 (vertex buffer)", 5),
                ("Unlabeled buffer", 7),
            ]
            .into_iter(),
        );
        assert_eq!(k["large mesh slab # (vertex buffer)"], (2, 15));
        let mut later = k.clone();
        later.insert("Unlabeled buffer".into(), (3, 21));
        assert_eq!(
            changes(&k, &later),
            vec![("Unlabeled buffer".to_string(), 2, 14, 21)]
        );
    }
}
