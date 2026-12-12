//! Bevy side: the unlit surface material, the reference projection, scene
//! upload, one offscreen frame, and the windowed free-fly viewer.
use crate::{
    cells::Message,
    coords,
    fly::{FlyInput, FlySettings, FlyState},
    live::{Live, Slot},
    scene::{GpuMesh, GpuScene, GpuTexture, Instance, Surface, TexelFormat},
    script::{Phase, Steer, SETTLE_FRAMES},
    stream::AssetKey,
    walk::WalkView,
};
use bevy::render::storage::ShaderBuffer;
use bevy::{
    asset::{embedded_asset, embedded_path, AssetPath, RenderAssetUsages},
    camera::{
        visibility::{NoFrustumCulling, RenderLayers},
        CameraProjection, ClearColorConfig, Projection, RenderTarget, SubCameraView,
    },
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    input::mouse::AccumulatedMouseMotion,
    math::{Mat4, Vec3A},
    mesh::{Indices, MeshTag, MeshVertexBufferLayoutRef, PrimitiveTopology},
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::{
        pipelined_rendering::PipelinedRenderingPlugin,
        render_resource::{
            AsBindGroup, BlendComponent, BlendOperation, BlendState, CachedPipelineState,
            CompareFunction, Extent3d, Face, PipelineCache, PollType, RenderPipelineDescriptor,
            ShaderType, SpecializedMeshPipelineError, TextureDimension, TextureFormat,
        },
        renderer::RenderDevice,
        settings::WgpuFeatures,
        view::screenshot::{Screenshot, ScreenshotCaptured},
        RenderApp, RenderPlugin,
    },
    shader::{ShaderCacheError, ShaderRef},
    window::{ExitCondition, PrimaryWindow},
    winit::WinitPlugin,
};
use fo4_render::BlockFormat;
use fo4_scene::camera::Camera as CpuCamera;
use std::sync::{
    mpsc::{Receiver, Sender},
    Arc, Mutex,
};

pub struct ViewerPlugin;
impl Plugin for ViewerPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "surface.wesl");
        app.add_plugins(MaterialPlugin::<SurfaceMaterial>::default())
            .add_plugins((
                bevy::render::extract_resource::ExtractResourcePlugin::<SoftDepthBuffer>::default(),
                bevy::render::extract_component::ExtractComponentPlugin::<SoftDepthCamera>::default(
                ),
            ));
        // Since W2g: the scene's cameras wait for the output copies'
        // pipelines ([`CopiesReady`]).
        let copies = CopiesReady::default();
        app.insert_resource(copies.clone())
            .add_systems(Update, open_copy_gate);
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            use bevy::core_pipeline::{
                core_3d::{main_opaque_pass_3d, main_transparent_pass_3d},
                schedule::Core3d,
            };
            render.insert_resource(copies);
            render
                .add_systems(
                    Core3d,
                    copy_soft_depth
                        .after(main_opaque_pass_3d)
                        .before(main_transparent_pass_3d),
                )
                .add_systems(
                    bevy::render::Render,
                    warm_blit_pipelines.in_set(bevy::render::RenderSystems::Prepare),
                );
        }
        // A render error stops the drawing for good (Bevy's own policy
        // quits as well): the window says why, hides, and quits a frame
        // later, so the run writes its outputs with the window gone and
        // `window` returns the error ([`renderer_lost`]).
        app.insert_resource(bevy::render::error_handler::RenderErrorHandler(
            render_error_policy,
        ))
        .add_systems(Last, close_when_lost);
        if let Some(s) = render_error_at() {
            println!("window: a render error is raised on purpose after {s} s (FO4_VIEW_RENDER_ERROR_AT, a test)");
            app.add_systems(
                Last,
                move |device: Option<Res<RenderDevice>>,
                      time: Res<Time<Real>>,
                      mut done: Local<bool>| {
                    if !*done && time.elapsed_secs_f64() >= s {
                        if let Some(d) = device {
                            *done = true;
                            let _refused = d.wgpu_device().create_buffer(
                                &bevy::render::render_resource::BufferDescriptor {
                                    label: Some("fo4-view refused on purpose"),
                                    size: 3,
                                    usage: bevy::render::render_resource::BufferUsages::COPY_SRC,
                                    mapped_at_creation: true,
                                },
                            );
                        }
                    }
                },
            );
        }
        if let Some(s) = crate::memory::every() {
            app.insert_resource(crate::memory::MemoryLog::new(s))
                .add_systems(Last, crate::memory::report);
            if let Some(render) = app.get_sub_app_mut(RenderApp) {
                render
                    .insert_resource(crate::memory::ObjectsLog::new(s))
                    .add_systems(bevy::render::Render, crate::memory::objects);
            }
        }
        if let Some(ms) = crate::parts::threshold_ms() {
            crate::parts::add_render(app, ms);
        }
        if let Some((n, bytes)) = crate::memory::churn() {
            println!("window: {n} queue writes of {bytes} bytes every frame (FO4_VIEW_WRITE_CHURN, measurement only)");
            app.insert_resource(crate::memory::Churn { n, bytes })
                .add_systems(Last, crate::memory::churn_writes);
        }
        if render_size_env().is_some() {
            app.add_systems(PostUpdate, fit_present);
        }
        if no_indirect() {
            app.add_systems(PostUpdate, cameras_without_indirect);
        }
        if let Some(ms) = frame_sleep_ms() {
            app.add_systems(Last, move || {
                std::thread::sleep(std::time::Duration::from_millis(ms))
            });
        }
    }
}

/// The keys of the pipelines that copy a view's drawing to its output
/// (Bevy's upscaling, `BlitPipelineKey`) a view of output `format` and
/// source `space` may be given: replacing what is there (the first camera
/// of an output) or blended over it (a later one), as Bevy picks them for
/// a camera that names no blend.
pub fn blit_keys(
    format: bevy::render::render_resource::TextureFormat,
    space: Option<bevy::camera::CompositingSpace>,
) -> [bevy::core_pipeline::blit::BlitPipelineKey; 2] {
    use bevy::core_pipeline::blit::BlitPipelineKey;
    use bevy::render::render_resource::BlendState;
    [None, Some(BlendState::ALPHA_BLENDING)].map(|blend_state| BlitPipelineKey {
        target_format: format,
        blend_state,
        samples: 1,
        source_space: space,
    })
}

/// Asks, from a view's first frame, for both pipelines that may copy its
/// drawing to its output ([`blit_keys`]; viewer policy, since W2f; each
/// frame, a lookup once asked). Bevy
/// asks for the one a view needs when its key changes and waits for it
/// there and then; on Windows the pipelines are built in turn on the
/// task pool, so in W2e-Y the window's fourth frame (the HUD's camera
/// given a blended copy once the scene's camera came before it) waited
/// 13.1 s behind the 35 surface pipelines then being built. Asked here,
/// the blended copy is built with the first frame's pipelines and ready
/// by then. Nothing is drawn differently.
///
/// Since W2g, the window's own output too (its format, the space of a
/// camera that names none), and [`CopiesReady`] is set once every copy
/// asked is built: W2f-Y's fourth frame still waited 10.7 s, its copies
/// having been asked with the first frame's pipelines but built, on the
/// one thread Bevy gives them, after half of them.
fn warm_blit_pipelines(
    cache: Res<bevy::render::render_resource::PipelineCache>,
    blit: Option<Res<bevy::core_pipeline::blit::BlitPipeline>>,
    mut pipelines: ResMut<
        bevy::render::render_resource::SpecializedRenderPipelines<
            bevy::core_pipeline::blit::BlitPipeline,
        >,
    >,
    views: Query<(
        &bevy::render::view::ViewTarget,
        Option<&bevy::render::view::ResolvedCompositingSpace>,
    )>,
    windows: Query<&bevy::render::view::ExtractedWindow>,
    ready: Option<Res<CopiesReady>>,
) {
    let Some(blit) = blit else {
        return;
    };
    let mut keys = Vec::new();
    for (target, space) in &views {
        let Some(format) = target.out_texture_view_format() else {
            continue;
        };
        let space = bevy::render::view::ResolvedCompositingSpace::space(space);
        keys.extend(blit_keys(format, space));
    }
    for w in &windows {
        if let Some(format) = w.swap_chain_texture_view_format {
            keys.extend(blit_keys(format, None));
        }
    }
    let mut built = !keys.is_empty();
    for key in keys {
        let id = pipelines.specialize(&cache, &blit, key);
        built &= matches!(
            cache.get_render_pipeline_state(id),
            CachedPipelineState::Ok(_)
        );
    }
    if let Some(r) = ready {
        if built {
            r.0.store(true, std::sync::atomic::Ordering::Release);
        }
    }
}

/// Since W2g (viewer policy): set by the render world once every copy to an
/// output it has asked for ([`warm_blit_pipelines`]) is built. The window's
/// scene cameras, spawned when the scene is ([`hold_for_copies`]), stay
/// inactive until then, so no frame waits for a copy's pipeline (Bevy waits
/// for it where a view first needs it; on Windows the pipelines are built in
/// turn on one thread, and in W2f-Y the scene's first frame waited 10.7 s
/// behind 17 of them). Frames go on meanwhile; the scene is drawn from the
/// frame after. Nothing is drawn differently once it is.
#[derive(Resource, Clone, Default)]
pub struct CopiesReady(pub Arc<std::sync::atomic::AtomicBool>);

/// A camera held inactive until [`CopiesReady`] (or [`COPY_GATE_SECONDS`]),
/// since when.
#[derive(Component)]
struct AwaitCopies(std::time::Instant);

/// The longest a scene camera waits for the copies' pipelines: past it, it
/// is let in and Bevy waits as before.
const COPY_GATE_SECONDS: f64 = 60.0;

/// Holds the camera `e` inactive until the copies are built
/// ([`CopiesReady`]); nothing when they already are.
fn hold_for_copies(world: &mut World, e: Entity) {
    let ready = world
        .get_resource::<CopiesReady>()
        .is_none_or(|r| r.0.load(std::sync::atomic::Ordering::Acquire));
    if ready {
        return;
    }
    if let Ok(mut c) = world.get_entity_mut(e) {
        if let Some(mut camera) = c.get_mut::<Camera>() {
            camera.is_active = false;
            c.insert(AwaitCopies(std::time::Instant::now()));
        }
    }
}

/// Whether a camera held since `waited` seconds is let in.
fn copy_gate_opens(ready: bool, waited: f64) -> bool {
    ready || waited >= COPY_GATE_SECONDS
}

/// Each frame: the held cameras let in once the copies are built.
fn open_copy_gate(
    mut commands: Commands,
    ready: Option<Res<CopiesReady>>,
    mut held: Query<(Entity, &mut Camera, &AwaitCopies)>,
) {
    let built = ready.is_none_or(|r| r.0.load(std::sync::atomic::Ordering::Acquire));
    for (e, mut camera, since) in &mut held {
        let waited = since.0.elapsed().as_secs_f64();
        if copy_gate_opens(built, waited) {
            camera.is_active = true;
            commands.entity(e).remove::<AwaitCopies>();
            eprintln!(
                "window: a scene camera held {waited:.2} s for the output copies' pipelines ({})",
                if built {
                    "built"
                } else {
                    "not built yet: let in at the limit"
                }
            );
        }
    }
}

/// Why the drawing stopped for good, as the first render error said it
/// (the graphics device lost, out of memory, a refused command): set once
/// by [`render_error_policy`].
static RENDERER_LOST: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Measurement only (since W2g: on the two-core machine the window hid
/// 4.4 s after its last frame in W2f-Y and 9.5 s in W2f-X, unlogged): when
/// the scripted run's end asked the window to close.
static CLOSE_ASKED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

/// `text` on one line, its runs of white space (line breaks included) one
/// space each: a render error's description spans lines (wgpu's "Caused
/// by:"), and it goes into the log's one line and the record's comment
/// line, where a second line would not read as a command.
pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Why the drawing stopped for good, if it did (one line, [`one_line`]).
pub fn renderer_lost() -> Option<&'static str> {
    RENDERER_LOST.get().map(String::as_str)
}

/// Set by [`render_error_policy`]: the frames since the drawing stopped.
#[derive(Resource, Default)]
struct DrawingStopped(u32);

/// The viewer's answer to a render error: it is said once, the drawing
/// stops (Bevy's own policy also stops it, and quits), and
/// [`close_when_lost`] closes the window.
fn render_error_policy(
    error: &bevy::render::error_handler::RenderError,
    main: &mut World,
    _render: &mut World,
) -> bevy::render::error_handler::RenderErrorPolicy {
    use bevy::render::error_handler::ErrorType;
    let what = match error.ty {
        ErrorType::DeviceLost => "the graphics device was lost",
        ErrorType::OutOfMemory => "the graphics device ran out of memory",
        ErrorType::Validation => "the graphics device refused a command",
        ErrorType::Internal => "the graphics device failed",
    };
    let why = one_line(&error.description);
    let line = if why.is_empty() {
        what.to_string()
    } else {
        format!("{what} ({why})")
    };
    if RENDERER_LOST.set(line.clone()).is_ok() {
        println!("window: {line}: the drawing stops, the run stops and writes its outputs, and the window closes");
        eprintln!("window: {line}: the drawing stops, the run stops and writes its outputs, and the window closes");
    }
    main.init_resource::<DrawingStopped>();
    bevy::render::error_handler::RenderErrorPolicy::StopRendering
}

/// After a render error: the window is hidden at once, and the app quits
/// with an error the frame after (its run then stops and writes its
/// outputs while nothing shows a frozen picture).
fn close_when_lost(world: &mut World) {
    let Some(mut stopped) = world.get_resource_mut::<DrawingStopped>() else {
        return;
    };
    stopped.0 += 1;
    if stopped.0 == 1 {
        let mut windows = world.query::<&mut Window>();
        for mut w in windows.iter_mut(world) {
            w.visible = false;
        }
    } else {
        world.write_message(AppExit::error());
    }
}

/// `FO4_VIEW_RENDER_ERROR_AT=SECONDS` (a test only): that many seconds
/// after the window started, it makes a buffer the graphics device must
/// refuse (mapped at creation with a size not a multiple of 4), so wgpu
/// reports an error and Bevy hands it to [`render_error_policy`], the path
/// a lost device takes. Destroying the device instead was tried: Bevy's
/// own systems then panic on its dead buffers before any error reaches the
/// handler, which is not what a lost device does.
fn render_error_at() -> Option<f64> {
    std::env::var("FO4_VIEW_RENDER_ERROR_AT")
        .ok()?
        .parse::<f64>()
        .ok()
        .filter(|s| s.is_finite() && *s >= 0.0)
}

/// `FO4_VIEW_FRAME_SLEEP_MS=N` (measurement only, since the fifty-first
/// round): every frame waits N milliseconds more, to run a record at a
/// lower frame rate and compare its outputs (AGENTS.md, One step for
/// everything that moves). `None` when unset, unread or 0.
pub fn frame_sleep_ms() -> Option<u64> {
    std::env::var("FO4_VIEW_FRAME_SLEEP_MS")
        .ok()?
        .parse::<u64>()
        .ok()
        .filter(|ms| *ms > 0)
}

/// The render plugin every app of the viewer uses. On Windows, unless
/// `WGPU_BACKEND` names a backend, it asks for Direct3D 12: wgpu's own
/// choice there is Vulkan first, and an Intel Vulkan driver of 2020
/// (Iris Plus 640) faults inside the driver as the first frames are drawn,
/// where Direct3D 12 draws them. Other systems keep Bevy's choice.
pub fn render_plugin(synchronous_pipeline_compilation: bool) -> RenderPlugin {
    let mut plugin = RenderPlugin {
        synchronous_pipeline_compilation,
        ..default()
    };
    if cfg!(windows) {
        let mut settings = bevy::render::settings::WgpuSettings::default();
        if std::env::var_os("WGPU_BACKEND").is_none() {
            settings.backends = Some(bevy::render::settings::Backends::DX12);
        }
        if no_indirect() && std::env::var_os("WGPU_VALIDATION_INDIRECT_CALL").is_none() {
            settings
                .instance_flags
                .remove(bevy::render::settings::InstanceFlags::VALIDATION_INDIRECT_CALL);
        }
        settings.memory_hints = gpu_blocks(std::env::var("FO4_VIEW_GPU_BLOCKS").ok().as_deref());
        plugin.render_creation =
            bevy::render::settings::RenderCreation::Automatic(Box::new(settings));
    }
    plugin
}

/// The blocks wgpu's Direct3D 12 allocator takes from the device (since
/// W2h, viewer policy, Windows only): small ones (wgpu's `MemoryUsage`
/// hint, 8 to 64 MiB a block for the GPU's own memory, 4 to 32 MiB for
/// uploads) unless `FO4_VIEW_GPU_BLOCKS=large` asks for wgpu's default
/// (`Performance`, 128 to 256 MiB and 64 to 128 MiB). The allocator gives
/// a block back only once it holds nothing, and keeps one of each kind
/// even then: on the two-core machine, whose graphics memory is the
/// system's own, porte3's 54-minute window held 1472 to 1600 MiB of blocks
/// for 360 to 744 MiB of resources (`FO4_VIEW_MEMORY`), all of it charged
/// to the process's private bytes. Nothing is drawn differently.
pub fn gpu_blocks(asked: Option<&str>) -> bevy::render::settings::MemoryHints {
    match asked {
        Some("large") => bevy::render::settings::MemoryHints::Performance,
        _ => bevy::render::settings::MemoryHints::MemoryUsage,
    }
}

/// With [`no_indirect`], every camera of the app draws without indirect
/// draws (`NoIndirectDrawing`): the scene's, its shadow views (Bevy gives
/// them their camera's), and the overlays' (water tint, walk lines, HUD,
/// the scaled picture's). Then nothing calls for wgpu's indirect-call
/// validation, which [`render_plugin`] leaves out on Windows: on Direct3D 12
/// it grew the process's graphics memory every frame even with the scene's
/// camera alone drawing directly (`docs/next-steps.md`, Windows step 2).
fn cameras_without_indirect(
    mut commands: Commands,
    cameras: Query<
        Entity,
        (
            Added<Camera>,
            Without<bevy::render::view::NoIndirectDrawing>,
        ),
    >,
) {
    for e in &cameras {
        commands
            .entity(e)
            .insert(bevy::render::view::NoIndirectDrawing);
    }
}

/// `FO4_VIEW_WINDOW=WIDTHxHEIGHT[,novsync]` (measurement only): the
/// window's size in logical pixels instead of Bevy's 1280x720 (the
/// system's display scaling applies) and, with `novsync`, frames presented
/// without waiting for the display, to read how long a frame takes past
/// the display's rate. `novsync` alone keeps the size. Nothing drawn or
/// run changes but the frame's size and pace.
pub fn window_env() -> Option<(Option<[u32; 2]>, bool)> {
    window_setting(&std::env::var("FO4_VIEW_WINDOW").ok()?)
}

/// [`window_env`]'s text: `None` when it does not read.
pub fn window_setting(text: &str) -> Option<(Option<[u32; 2]>, bool)> {
    let mut size = None;
    let mut novsync = false;
    for part in text.split(',').map(str::trim) {
        if part.eq_ignore_ascii_case("novsync") {
            novsync = true;
            continue;
        }
        let (w, h) = part.split_once(['x', 'X'])?;
        let (w, h) = (w.trim().parse::<u32>().ok()?, h.trim().parse::<u32>().ok()?);
        if w == 0 || h == 0 || w > 16384 || h > 16384 || size.is_some() {
            return None;
        }
        size = Some([w, h]);
    }
    Some((size, novsync))
}

/// `FO4_VIEW_RENDER=WIDTHxHEIGHT` (off by default): the window's scene is
/// drawn at that size into an image, and the image is scaled with linear
/// filtering over the whole window, which costs fewer pixels on a GPU
/// bound by them; the HUD and the other overlays are drawn after it at
/// the window's own size. Give the window's aspect: the image fills the
/// window whatever its own aspect. Nothing else drawn or run changes.
pub fn render_size_env() -> Option<[u32; 2]> {
    render_size_setting(&std::env::var("FO4_VIEW_RENDER").ok()?)
}

/// [`render_size_env`]'s text: a size and nothing else, else `None`.
pub fn render_size_setting(text: &str) -> Option<[u32; 2]> {
    match window_setting(text)? {
        (Some(size), false) => Some(size),
        _ => None,
    }
}

/// The layer of the quad that shows the scaled scene ([`render_size_env`]).
const PRESENT_LAYER: usize = 28;

/// The quad of [`PRESENT_LAYER`], one window pixel a unit, sized to the
/// window each frame ([`fit_present`]).
#[derive(Component)]
struct PresentQuad;

/// `FO4_VIEW_RENDER`: the image the scene camera draws into, and the camera
/// and quad that draw it over the window before every overlay (order 10:
/// after the scene's camera, before the walk lines, the tint and the HUD).
fn present_target(world: &mut World, size: [u32; 2]) -> Handle<Image> {
    let mut image =
        Image::new_target_texture(size[0], size[1], TextureFormat::Bgra8UnormSrgb, None);
    image.sampler = ImageSampler::linear();
    let target = world.resource_mut::<Assets<Image>>().add(image);
    let mesh = world
        .resource_mut::<Assets<Mesh>>()
        .add(hud_mesh([1.0, 1.0]));
    let material = world
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: Color::WHITE,
            base_color_texture: Some(target.clone()),
            unlit: true,
            cull_mode: None,
            ..default()
        });
    world.spawn((
        Camera3d::default(),
        Camera {
            order: 10,
            clear_color: ClearColorConfig::Custom(Color::BLACK),
            ..default()
        },
        Projection::Orthographic(OrthographicProjection::default_3d()),
        Transform::IDENTITY,
        Msaa::Off,
        Tonemapping::None,
        DebandDither::Disabled,
        RenderLayers::layer(PRESENT_LAYER),
    ));
    world.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(material),
        Transform::from_xyz(0.0, 0.0, -10.0),
        RenderLayers::layer(PRESENT_LAYER),
        PresentQuad,
    ));
    println!(
        "window: the scene drawn at {}x{} and scaled to the window (FO4_VIEW_RENDER)",
        size[0], size[1]
    );
    target
}

/// The scaled scene's quad covers the window ([`present_target`]).
fn fit_present(
    windows: Query<&Window, With<PrimaryWindow>>,
    mut quads: Query<&mut Transform, With<PresentQuad>>,
) {
    let Ok(w) = windows.single() else {
        return;
    };
    for mut t in &mut quads {
        t.scale = Vec3::new(w.width(), w.height(), 1.0);
    }
}

/// The window's title until the scene draws and, in the scripted play,
/// until its clock first runs (the keys taken from then on,
/// [`show_readout`]): the first frames load and upload the cell, which
/// takes tens of seconds on a small machine while the window is black, and
/// the run's start takes as long again with the picture shown (the Windows
/// step's first person session waited 20 s at a black window with no word
/// of it; the third step's saw the play title over a black window and a
/// picture that took no keys for another 20 s). W2's session on the
/// two-core machine with 8 GB took the keys 4 min 23 to 29 s after launch,
/// so the caption says five minutes (since W3).
pub const LOADING_TITLE: &str =
    "fo4-view: loading - the picture comes first, then the keys work (up to five minutes on a small machine)";

/// The window the viewer opens: titled, sized and paced as
/// [`window_env`] asks, else Bevy's defaults.
fn primary_window() -> Window {
    let mut w = Window {
        title: LOADING_TITLE.into(),
        ..default()
    };
    if let Some((size, novsync)) = window_env() {
        if let Some([x, y]) = size {
            w.resolution = bevy::window::WindowResolution::new(x, y);
        }
        if novsync {
            w.present_mode = bevy::window::PresentMode::AutoNoVsync;
        }
    }
    w
}

/// Bytes before the copied depth in [`SoftDepthBuffer`]: its header (width,
/// height, words a row, 1 when the depth below is this frame's) padded to
/// the copy offset alignment. 512, not 256: Direct3D 12 places a texture
/// copy in a buffer at a multiple of 512 bytes, and wgpu copies any other
/// offset through a buffer of its own each time, which it held until the
/// window ran out of memory (the Windows step). `surface.wesl`'s
/// `SOFT_DEPTH_HEADER_WORDS` is this in words.
pub const SOFT_DEPTH_HEADER_BYTES: u64 = 512;
/// The window's soft depth buffer holds a view of up to this size; a larger
/// view draws its soft surfaces without the fade (`--draw-soft-effects`).
pub const SOFT_DEPTH_MAX_VIEW: [u32; 2] = [4096, 2880];

/// `--draw-soft-effects` (`effect_soft_depth_fade_linear_v1`): the buffer
/// every material binds at 5, into which the colour camera's opaque depth
/// is copied after the opaque pass and before the blended one
/// ([`copy_soft_depth`]); its header says whether it holds this frame's.
/// Without the switch a header alone (nothing copied, no fade).
#[derive(Resource, Clone, bevy::render::extract_resource::ExtractResource)]
#[extract_app(RenderApp)]
pub struct SoftDepthBuffer(pub Handle<ShaderBuffer>);

/// The window was started with `--draw-soft-effects` ([`Aids::soft_effects`]).
#[derive(Resource)]
struct SoftEffectsOn;

/// `--view-near UNITS` (`window_near_clip_assumed_v1`): the window's
/// camera clips this many units in front of the eye instead of the
/// reference frame's [`fo4_scene::camera::REFERENCE_NEAR`].
#[derive(Resource, Clone, Copy)]
pub struct ViewNear(pub u32);

/// The camera whose opaque depth [`copy_soft_depth`] copies.
#[derive(Component, Clone, Copy, bevy::render::extract_component::ExtractComponent)]
#[extract_app(RenderApp)]
pub struct SoftDepthCamera;

/// Bytes of the soft depth buffer for a view of `size` (rows padded to 256
/// bytes, as a copy from a texture to a buffer asks).
pub fn soft_depth_bytes(size: [u32; 2]) -> (u32, u64) {
    let row = (size[0] * 4).div_ceil(256) * 256;
    (
        row,
        SOFT_DEPTH_HEADER_BYTES + u64::from(row) * u64::from(size[1]),
    )
}

/// The soft depth buffer every material binds: inserted for a view of
/// `size` (`Some`: the switch is on), or found, or a header alone.
fn soft_depth_buffer(world: &mut World, size: Option<[u32; 2]>) -> Handle<ShaderBuffer> {
    if size.is_none() {
        if let Some(b) = world.get_resource::<SoftDepthBuffer>() {
            return b.0.clone();
        }
    }
    let bytes = size.map_or(SOFT_DEPTH_HEADER_BYTES, |s| soft_depth_bytes(s).1);
    world.init_resource::<Assets<ShaderBuffer>>();
    let handle = world
        .resource_mut::<Assets<ShaderBuffer>>()
        .add(ShaderBuffer::with_size(
            bytes,
            RenderAssetUsages::RENDER_WORLD,
        ));
    world.insert_resource(SoftDepthBuffer(handle.clone()));
    handle
}

/// Copies the soft depth camera's opaque depth into the soft depth buffer
/// and writes its header (a render system between Bevy's opaque and
/// blended passes): the blended surfaces then read the depth every opaque
/// draw left, as the CPU's `opaque_depth` holds it. A view larger than the
/// buffer, or a depth that cannot be copied, writes a header that says so
/// and nothing fades.
fn copy_soft_depth(
    view: bevy::render::renderer::ViewQuery<
        &bevy::render::view::ViewDepthStencilTexture,
        With<SoftDepthCamera>,
    >,
    soft: Option<Res<SoftDepthBuffer>>,
    buffers: Res<bevy::render::render_asset::RenderAssets<bevy::render::storage::GpuShaderBuffer>>,
    queue: Res<bevy::render::renderer::RenderQueue>,
    mut ctx: bevy::render::renderer::RenderContext,
) {
    use bevy::render::render_resource::{
        TexelCopyBufferInfo, TexelCopyBufferLayout, TextureUsages,
    };
    let Some(soft) = soft else {
        return;
    };
    let Some(gpu) = buffers.get(&soft.0) else {
        return;
    };
    let texture = view.into_inner().texture();
    let size = texture.size();
    let (row, bytes) = soft_depth_bytes([size.width, size.height]);
    let fits = bytes <= gpu.buffer.size() && texture.usage().contains(TextureUsages::COPY_SRC);
    let header: Vec<u8> = [size.width, size.height, row / 4, u32::from(fits)]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    queue.write_buffer(&gpu.buffer, 0, &header);
    if !fits {
        return;
    }
    ctx.command_encoder().copy_texture_to_buffer(
        texture.as_image_copy(),
        TexelCopyBufferInfo {
            buffer: &gpu.buffer,
            layout: TexelCopyBufferLayout {
                offset: SOFT_DEPTH_HEADER_BYTES,
                bytes_per_row: Some(row),
                rows_per_image: Some(size.height),
            },
        },
        size,
    );
}

/// The colour camera's depth usages with the soft depth copy.
fn soft_depth_camera() -> (Camera3d, SoftDepthCamera) {
    use bevy::render::render_resource::TextureUsages;
    (
        Camera3d {
            depth_texture_usages: (TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC)
                .into(),
            ..default()
        },
        SoftDepthCamera,
    )
}

/// Added to a terrain texture pass's view distance in Bevy's sort of the
/// blended surfaces (distances grow toward the eye, sorted ascending): far
/// beyond any loaded view, so every pass is drawn before every other
/// blended surface, and small enough that f32 keeps whole units of
/// distance among the passes themselves.
pub const OVERLAY_SORT_BIAS: f32 = -8.0e6;

/// Uniform block of `surface.wesl` (`SurfaceParams`), field for field.
#[derive(Clone, Copy, Debug, ShaderType)]
pub struct SurfaceUniform {
    pub uv_scale: Vec2,
    pub uv_offset: Vec2,
    pub test_ref: f32,
    pub opacity: f32,
    pub test_function: u32,
    pub skip_zero_alpha: u32,
    pub opaque_texture: u32,
    /// 1: `falloff` holds an effect falloff (start and stop angle as
    /// cosines, start and stop opacity).
    pub falloff_on: u32,
    /// Palette lookups: bit 0 colour, bit 1 alpha.
    pub palette_lookups: u32,
    pub falloff: Vec4,
    /// `SurfaceParams::colour` (RGB; 1 without one).
    pub tint: Vec4,
    /// Bit 0: lit by the light buffer (`SurfaceParams::lit`); bit 1: lit
    /// with the vertex normals (`SurfaceParams::smooth`).
    pub mode: u32,
    /// `SurfaceParams::soft_depth` (0 without one: no fade).
    pub soft_depth: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MaterialKey {
    pub surface: crate::scene::SurfaceKey,
    /// Instance-tag pass: no blending, depth written, tag bytes as colour.
    pub tag_pass: bool,
    /// A pipeline of its own for this surface (its index plus one; 0:
    /// shared by key). Bevy orders opaque draws by pipeline, then by the
    /// slot each material was given, which follows a hash of asset ids that
    /// changes from build to build; with one pipeline per surface,
    /// specialised in spawn order, exact depth ties resolve the same way in
    /// every build and run (headless frames).
    pub rank: u32,
    /// The sky of the light buffer ([`spawn_sky`]): the shader's `sky`
    /// entry point, at the far depth, kept only where nothing is drawn.
    pub sky: bool,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
#[bind_group_data(MaterialKey)]
pub struct SurfaceMaterial {
    #[uniform(0)]
    pub params: SurfaceUniform,
    #[texture(1)]
    #[sampler(2)]
    pub texture: Handle<Image>,
    /// The palette of a palette lookup (sampled with the texture's sampler
    /// at its base level, the coordinates kept inside its edge texel
    /// centres, which is a clamp to the edge); Bevy's fallback image when
    /// the surface has none.
    #[texture(3)]
    pub palette: Option<Handle<Image>>,
    /// The frame's light (`scene::light_words`), one buffer for every
    /// material; a buffer without light when the frame has none.
    #[storage(4, read_only)]
    pub lights: Handle<ShaderBuffer>,
    /// The opaque depth after the opaque pass ([`SoftDepthBuffer`]), one
    /// buffer for every material.
    #[storage(5, read_only)]
    pub soft_depth: Handle<ShaderBuffer>,
    pub key: MaterialKey,
}

/// The light buffer every material binds ([`SurfaceMaterial::lights`]).
#[derive(Resource, Clone)]
struct LightBuffer(Handle<ShaderBuffer>);

/// Inserts the light buffer of `light` (a buffer without light for `None`)
/// and returns its handle.
fn insert_light_buffer(
    world: &mut World,
    light: Option<&crate::scene::GpuLight>,
) -> Handle<ShaderBuffer> {
    let words = match light {
        Some(l) => l.words.clone(),
        None => vec![0f32; 4 * crate::scene::LIGHT_HEADER_ROWS],
    };
    // An app has the asset store; a bare world (the tests') gets one.
    world.init_resource::<Assets<ShaderBuffer>>();
    let handle = world
        .resource_mut::<Assets<ShaderBuffer>>()
        .add(ShaderBuffer::new(words, RenderAssetUsages::RENDER_WORLD));
    world.insert_resource(LightBuffer(handle.clone()));
    handle
}
impl From<&SurfaceMaterial> for MaterialKey {
    fn from(m: &SurfaceMaterial) -> Self {
        m.key
    }
}

impl Material for SurfaceMaterial {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("surface.wesl")).with_source("embedded"),
        )
    }
    /// Blended surfaces go to Bevy's transparent phase (sorted back to front,
    /// no depth write), like the CPU's second, sorted pass of blended
    /// triangles that test against but never write the opaque depth.
    fn alpha_mode(&self) -> AlphaMode {
        if !self.key.tag_pass && self.key.surface.blend.is_some() {
            AlphaMode::Blend
        } else {
            AlphaMode::Opaque
        }
    }
    /// The terrain's texture passes (overlays) sort before every other
    /// blended surface ([`OVERLAY_SORT_BIAS`]), as the CPU frame draws them
    /// first: they only add to the terrain's colour where the terrain is
    /// the nearest opaque surface, and the water and every other blended
    /// surface blend over the finished terrain, whatever their distance.
    fn depth_bias(&self) -> f32 {
        if self.key.surface.overlay && !self.key.tag_pass {
            OVERLAY_SORT_BIAS
        } else {
            0.0
        }
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn enable_oit() -> bool {
        false
    }
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let key = key.bind_group_data;
        descriptor.primitive.cull_mode = key.surface.cull_back.then_some(Face::Back);
        // The CPU keeps a sample only when it is strictly nearer than the
        // stored depth (`depth >= opaque_depth` is rejected); Bevy's default
        // GreaterEqual (reverse Z) would also keep exact ties. An overlay
        // draw (the terrain's texture passes) keeps exact ties in colour, as
        // the CPU does; its tag never replaces a stored one at equal depth.
        if let Some(depth) = descriptor.depth_stencil.as_mut() {
            depth.depth_compare = Some(if key.surface.overlay && !key.tag_pass {
                CompareFunction::GreaterEqual
            } else {
                CompareFunction::Greater
            });
            // The sky writes the far depth (0, reverse Z) and no depth: it
            // passes only where nothing has been drawn, before or after it.
            if key.sky {
                depth.depth_compare = Some(CompareFunction::GreaterEqual);
                depth.depth_write_enabled = Some(false);
            }
        }
        // Material pipelines always have a fragment stage with one target.
        let Some(fragment) = descriptor.fragment.as_mut() else {
            return Ok(());
        };
        let srgb = fragment
            .targets
            .first()
            .and_then(Option::as_ref)
            .is_some_and(|t| t.format.is_srgb());
        // The module holds two entry points: the surfaces' and the sky's.
        fragment.entry_point = Some(if key.sky { "sky" } else { "fragment" }.into());
        if key.tag_pass {
            fragment.shader_defs.push("INSTANCE_TAG".into());
        } else if srgb {
            fragment.shader_defs.push("TARGET_SRGB".into());
        }
        if let Some(Some(target)) = fragment.targets.first_mut() {
            target.blend = if key.tag_pass {
                None
            } else {
                key.surface.blend.map(|(src, dst)| {
                    let c = BlendComponent {
                        src_factor: src,
                        dst_factor: dst,
                        operation: BlendOperation::Add,
                    };
                    BlendState { color: c, alpha: c }
                })
            };
        }
        Ok(())
    }
}

/// `Camera::project_coordinates` as a Bevy projection. With `follow_aspect`
/// (windowed mode) a resize keeps the horizontal slopes and sets the vertical
/// ones from the aspect ratio, as `reference_slopes` does; otherwise the
/// frustum is fixed to the CPU camera's.
#[derive(Debug, Clone)]
pub struct ViewerProjection {
    pub frustum: [f64; 6],
    pub follow_aspect: bool,
}
impl CameraProjection for ViewerProjection {
    fn get_clip_from_view(&self) -> Mat4 {
        coords::clip_from_view(self.frustum)
    }
    fn get_clip_from_view_for_sub(&self, sub: &SubCameraView) -> Mat4 {
        coords::clip_from_view(coords::sub_frustum(
            self.frustum,
            [f64::from(sub.full_size.x), f64::from(sub.full_size.y)],
            [f64::from(sub.offset.x), f64::from(sub.offset.y)],
            [f64::from(sub.size.x), f64::from(sub.size.y)],
        ))
    }
    fn update(&mut self, width: f32, height: f32) {
        if self.follow_aspect && width > 0. && height > 0. {
            let top = self.frustum[1] * f64::from(height) / f64::from(width);
            self.frustum[2] = top;
            self.frustum[3] = -top;
        }
    }
    fn far(&self) -> f32 {
        self.frustum[5] as f32
    }
    fn get_frustum_corners(&self, z_near: f32, z_far: f32) -> [Vec3A; 8] {
        coords::frustum_corners(self.frustum, z_near, z_far)
    }
}

struct Uploaded {
    meshes: Vec<Handle<Mesh>>,
    images: Vec<Handle<Image>>,
    /// The meshes whose data stays in the scene after their upload (read
    /// again after the spawn: skinned platforms, the terrain cut over a
    /// ride); the others' data is moved into their upload. `None` keeps
    /// every mesh's (the scene's meshes read again whole).
    kept: Option<std::collections::BTreeSet<usize>>,
    /// Textures that took the GPU image of one already drawn
    /// ([`DrawnImages`]), and their bytes.
    shared: (usize, usize),
}

/// The GPU images of the textures uploaded with a content key
/// (`GpuScene::texture_keys`), by key: a later upload of the same content
/// takes the image while it is still alive instead of uploading it again.
/// The 37th A's town loads held the new cell's textures beside the drawn
/// cell's, most of them the same (viewer policy, the thirty-ninth round).
#[derive(Resource, Default)]
struct DrawnImages(std::collections::HashMap<crate::stream::AssetKey, AssetId<Image>>);

/// The wgpu format of a texture's texels: RGBA16F for decoded texels, the
/// matching block format (unorm: stored values, as the CPU reads them) for
/// stored blocks.
fn texel_format(format: TexelFormat) -> TextureFormat {
    match format {
        TexelFormat::Rgba16Float => TextureFormat::Rgba16Float,
        TexelFormat::Blocks(b) => match b {
            BlockFormat::Bc1 | BlockFormat::Bc1Alpha => TextureFormat::Bc1RgbaUnorm,
            BlockFormat::Bc2 => TextureFormat::Bc2RgbaUnorm,
            BlockFormat::Bc3 => TextureFormat::Bc3RgbaUnorm,
            BlockFormat::Bc4 => TextureFormat::Bc4RUnorm,
            BlockFormat::Bc5 => TextureFormat::Bc5RgUnorm,
            BlockFormat::Bc7 => TextureFormat::Bc7RgbaUnorm,
        },
    }
}

/// Texture bytes added per frame at most (one texture at least): each
/// frame's staging copies are freed before the next batch, so all the
/// textures are never held twice at once.
const UPLOAD_BATCH_BYTES: usize = 64 << 20;

/// Uploads the meshes; textures follow in batches ([`upload_textures`]).
/// Stored blocks need a device that samples BC formats.
fn upload_meshes(world: &mut World, scene: &mut GpuScene) -> Result<Uploaded, String> {
    let mut up = begin_upload(world, scene)?;
    while !upload_mesh_batch(world, scene, &mut up, usize::MAX) {}
    Ok(up)
}

/// An upload of `scene` begun, nothing added yet; refused when its stored
/// blocks need a device that samples BC formats and this one does not.
fn begin_upload(world: &World, scene: &GpuScene) -> Result<Uploaded, String> {
    let blocks = scene
        .textures
        .iter()
        .any(|t| matches!(t.format, TexelFormat::Blocks(_)));
    if blocks && !samples_blocks(world) {
        return Err(
            "GpuWithoutBcTextures: this device cannot sample block-compressed textures; use --reference-textures"
                .into(),
        );
    }
    Ok(Uploaded {
        meshes: Vec::new(),
        images: Vec::new(),
        kept: None,
        shared: (0, 0),
    })
}

/// The meshes of `scene` read again after its spawn: its skinned
/// platforms' and its kept terrain instances' (the window's play scene);
/// every other mesh's data can move into its upload. The 37th A's town
/// loads held a scene's mesh data twice while it uploaded (viewer policy,
/// the thirty-ninth round).
fn meshes_read_after_spawn(scene: &GpuScene) -> std::collections::BTreeSet<usize> {
    let mut kept: std::collections::BTreeSet<usize> = scene.skins.iter().map(|k| k.mesh).collect();
    kept.extend(scene.door_skins.iter().map(|k| k.mesh));
    for k in &scene.terrain {
        if let Some(i) = scene.instances.get(*k) {
            kept.insert(i.mesh);
        }
    }
    kept
}

/// The bytes of a mesh's vertex and index data.
fn mesh_bytes(m: &GpuMesh) -> usize {
    m.positions.len() * 12
        + m.uvs.len() * 8
        + m.colors.as_ref().map_or(0, |c| c.len() * 16)
        + m.normals.as_ref().map_or(0, |n| n.len() * 12)
        + m.indices.len() * 2
}

/// Adds the next batch of meshes, at most `budget` bytes of vertex and
/// index data (one mesh at least), so that a cell's upload is spread over
/// frames; true once every mesh has been added.
fn upload_mesh_batch(
    world: &mut World,
    scene: &mut GpuScene,
    up: &mut Uploaded,
    budget: usize,
) -> bool {
    let mut meshes = world.resource_mut::<Assets<Mesh>>();
    let mut bytes = 0usize;
    while let Some(m) = scene.meshes.get_mut(up.meshes.len()) {
        let n = mesh_bytes(m);
        if bytes > 0 && bytes.saturating_add(n) > budget {
            return false;
        }
        bytes = bytes.saturating_add(n);
        let i = up.meshes.len();
        let data = match &up.kept {
            Some(kept) if !kept.contains(&i) => std::mem::take(m),
            _ => m.clone(),
        };
        up.meshes.push(meshes.add(bevy_mesh(data)));
    }
    true
}

/// Whether the device samples block-compressed textures.
fn samples_blocks(world: &World) -> bool {
    world
        .resource::<RenderDevice>()
        .features()
        .contains(WgpuFeatures::TEXTURE_COMPRESSION_BC)
}

/// A triangle-list mesh of `m`'s data, moved in.
fn bevy_mesh(m: GpuMesh) -> Mesh {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, m.positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, m.uvs)
    .with_inserted_indices(Indices::U16(m.indices));
    if let Some(colors) = m.colors {
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    }
    if let Some(normals) = m.normals {
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    }
    mesh
}

/// The image of `t`, its bytes moved in.
fn bevy_image(t: &mut GpuTexture) -> Image {
    let mut image = Image::new_uninit(
        Extent3d {
            width: t.width,
            height: t.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        texel_format(t.format),
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = t.levels;
    image.data = Some(std::mem::take(&mut t.bytes));
    // Wrap and bilinear within one level, the level chosen in the
    // shader: the CPU `Texture::sample_lod` with `bilinear`.
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Nearest,
        ..default()
    });
    image
}

/// Adds the next batch of textures, their bytes moved into the images;
/// true once every texture has been added.
fn upload_textures(world: &mut World, scene: &mut GpuScene, up: &mut Uploaded) -> bool {
    let mut drawn = world.remove_resource::<DrawnImages>().unwrap_or_default();
    let mut images = world.resource_mut::<Assets<Image>>();
    if up.images.is_empty() {
        drawn.0.retain(|_, id| images.contains(*id));
    }
    let mut bytes = 0;
    let mut done = true;
    while let Some(t) = scene.textures.get_mut(up.images.len()) {
        let key = scene.texture_keys.get(up.images.len()).copied();
        if let Some(h) = key
            .and_then(|k| drawn.0.get(&k).copied())
            .and_then(|id| images.get_strong_handle(id))
        {
            up.shared.0 += 1;
            up.shared.1 += t.bytes.len();
            t.bytes = Vec::new();
            up.images.push(h);
            continue;
        }
        if bytes > 0 && bytes + t.bytes.len() > UPLOAD_BATCH_BYTES {
            done = false;
            break;
        }
        bytes += t.bytes.len();
        let h = images.add(bevy_image(t));
        if let Some(k) = key {
            drawn.0.insert(k, h.id());
        }
        up.images.push(h);
    }
    world.insert_resource(drawn);
    done
}

fn spawn(
    world: &mut World,
    scene: &GpuScene,
    up: &Uploaded,
    tag_pass: bool,
    layer: usize,
    ranked: bool,
) -> Vec<Entity> {
    spawn_instances(
        world,
        &scene.surfaces,
        &scene.instances,
        &up.meshes,
        &up.images,
        tag_pass,
        layer,
        ranked,
    )
}

/// The uniform block of `p`.
fn uniform(p: &crate::scene::SurfaceParams) -> SurfaceUniform {
    SurfaceUniform {
        uv_scale: Vec2::from_array(p.uv_scale),
        uv_offset: Vec2::from_array(p.uv_offset),
        test_ref: p.test_ref,
        opacity: p.opacity,
        test_function: p.test_function,
        skip_zero_alpha: u32::from(p.skip_zero_alpha),
        opaque_texture: u32::from(p.opaque_texture),
        falloff_on: u32::from(p.falloff.is_some()),
        palette_lookups: p.palette,
        falloff: Vec4::from_array(p.falloff.unwrap_or([0.; 4])),
        tint: {
            let c = p.colour.unwrap_or([1.; 3]);
            Vec4::new(c[0], c[1], c[2], 1.)
        },
        mode: u32::from(p.lit) | u32::from(p.smooth) << 1,
        soft_depth: p.soft_depth.unwrap_or(0.),
    }
}

/// The material of `surface` drawing `image`, with its own pipeline when
/// `rank` is not 0 ([`MaterialKey::rank`]).
fn surface_material(
    surface: &Surface,
    image: Handle<Image>,
    palette: Option<Handle<Image>>,
    lights: Handle<ShaderBuffer>,
    soft_depth: Handle<ShaderBuffer>,
    tag_pass: bool,
    rank: u32,
) -> SurfaceMaterial {
    SurfaceMaterial {
        params: uniform(&surface.params),
        texture: image,
        palette,
        lights,
        soft_depth,
        key: MaterialKey {
            surface: surface.key,
            tag_pass,
            rank,
            sky: false,
        },
    }
}

/// The components of one drawn instance.
type InstanceBundle = (
    Mesh3d,
    MeshMaterial3d<SurfaceMaterial>,
    MeshTag,
    Transform,
    NoFrustumCulling,
    RenderLayers,
);

/// One drawn instance.
fn instance_bundle(
    mesh: Handle<Mesh>,
    material: Handle<SurfaceMaterial>,
    instance: &Instance,
    layer: usize,
) -> InstanceBundle {
    (
        Mesh3d(mesh),
        MeshMaterial3d(material),
        // `Draw::instance`, read by the tag pass's shader.
        MeshTag::new(instance.tag),
        Transform {
            translation: instance.translation,
            rotation: instance.rotation,
            scale: instance.scale,
        },
        // The CPU draws every triangle and clips; no culling by bounds.
        NoFrustumCulling,
        RenderLayers::layer(layer),
    )
}

/// Spawns `instances`, whose surfaces index `surfaces`, with the uploaded
/// `meshes` and `images` their indices name; returns the entities. With
/// `ranked` each surface has a pipeline of its own ([`MaterialKey::rank`]).
#[allow(clippy::too_many_arguments)]
fn spawn_instances(
    world: &mut World,
    surfaces: &[Surface],
    instances: &[Instance],
    meshes: &[Handle<Mesh>],
    images: &[Handle<Image>],
    tag_pass: bool,
    layer: usize,
    ranked: bool,
) -> Vec<Entity> {
    let lights = match world.get_resource::<LightBuffer>() {
        Some(b) => b.0.clone(),
        None => insert_light_buffer(world, None),
    };
    let soft = soft_depth_buffer(world, None);
    let mut materials = world.resource_mut::<Assets<SurfaceMaterial>>();
    let mut handles = std::collections::BTreeMap::new();
    let mut entities = Vec::with_capacity(instances.len());
    for instance in instances {
        let surface = &surfaces[instance.surface];
        // One material per surface in both passes: the tag pass reads each
        // instance's tag from its `MeshTag`.
        let rank = if ranked {
            u32::try_from(instance.surface)
                .ok()
                .and_then(|r| r.checked_add(1))
                .unwrap_or(u32::MAX)
        } else {
            0
        };
        let material = handles
            .entry(instance.surface)
            .or_insert_with(|| {
                materials.add(surface_material(
                    surface,
                    images[surface.texture].clone(),
                    surface.palette.map(|p| images[p].clone()),
                    lights.clone(),
                    soft.clone(),
                    tag_pass,
                    rank,
                ))
            })
            .clone();
        entities.push(instance_bundle(
            meshes[instance.mesh].clone(),
            material,
            instance,
            layer,
        ));
    }
    if !ranked {
        return world.spawn_batch(entities).collect();
    }
    // Bevy specialises and queues the newest entity first: spawned last to
    // first, the first instance of the list gets the first pipeline and is
    // drawn first, so it wins an exact depth tie as in the CPU frame.
    let mut spawned: Vec<Entity> = world.spawn_batch(entities.into_iter().rev()).collect();
    spawned.reverse();
    spawned
}

/// The sky of a headless colour frame: a cube around the eye on the colour
/// pass's layer whose material colours each pixel by its view direction
/// from the light buffer's sky at the far depth, so that it shows only
/// where nothing is drawn and blended surfaces blend over it (as
/// `fo4_render::render_lit` fills the background before any draw).
fn spawn_sky(
    world: &mut World,
    eye: Vec3,
    layer: usize,
    lights: Handle<ShaderBuffer>,
    up: &Uploaded,
) -> Entity {
    let half = 100.0f32;
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    );
    let corners: Vec<[f32; 3]> = (0..8)
        .map(|k| {
            [
                if k & 1 == 0 { -half } else { half },
                if k & 2 == 0 { -half } else { half },
                if k & 4 == 0 { -half } else { half },
            ]
        })
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, corners);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0f32, 1., 0.]; 8]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0f32, 0.]; 8]);
    mesh.insert_indices(Indices::U16(vec![
        0, 1, 3, 0, 3, 2, 4, 6, 7, 4, 7, 5, 0, 4, 5, 0, 5, 1, 2, 3, 7, 2, 7, 6, 0, 2, 6, 0, 6, 4,
        1, 5, 7, 1, 7, 3,
    ]));
    let mesh = world.resource_mut::<Assets<Mesh>>().add(mesh);
    let image = up.images.first().cloned().unwrap_or_default();
    let material = SurfaceMaterial {
        params: SurfaceUniform {
            uv_scale: Vec2::ONE,
            uv_offset: Vec2::ZERO,
            test_ref: 0.,
            opacity: 1.,
            test_function: crate::scene::TEST_ALWAYS,
            skip_zero_alpha: 0,
            opaque_texture: 0,
            falloff_on: 0,
            palette_lookups: 0,
            falloff: Vec4::ZERO,
            tint: Vec4::ONE,
            mode: 0,
            soft_depth: 0.,
        },
        texture: image,
        palette: None,
        lights,
        soft_depth: soft_depth_buffer(world, None),
        key: MaterialKey {
            surface: crate::scene::SurfaceKey {
                blend: None,
                cull_back: false,
                overlay: false,
            },
            tag_pass: false,
            rank: 0,
            sky: true,
        },
    };
    let material = world
        .resource_mut::<Assets<SurfaceMaterial>>()
        .add(material);
    world
        .spawn((
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Transform::from_translation(eye),
            NoFrustumCulling,
            RenderLayers::layer(layer),
        ))
        .id()
}

fn camera_bundle(
    pose: (Vec3, Quat),
    frustum: [f64; 6],
    follow_aspect: bool,
    clear: Color,
    order: isize,
    layer: usize,
) -> impl Bundle {
    (
        Camera3d::default(),
        Camera {
            order,
            clear_color: ClearColorConfig::Custom(clear),
            ..default()
        },
        Projection::custom(ViewerProjection {
            frustum,
            follow_aspect,
        }),
        Transform::from_translation(pose.0).with_rotation(pose.1),
        // One sample per pixel, no tone curve, no dither: the CPU frame.
        Msaa::Off,
        Tonemapping::None,
        DebandDither::Disabled,
        RenderLayers::layer(layer),
    )
}

pub struct Frames {
    /// RGBA8 as stored, row-major, top row first.
    pub color: Vec<u8>,
    /// Little-endian `Draw::instance` per pixel, `u32::MAX` for background.
    pub tags: Option<Vec<u8>>,
}

const MAX_FRAMES: u32 = 600;
const READY_FRAMES: u32 = 3;

/// Whether every pipeline of `app`'s render world is ready: `Ok(true)`
/// when none is waiting, `Ok(false)` while some are queued, being created,
/// or waiting for a shader or a shader import that the asset server is
/// still loading (Bevy keeps those in an error state for one frame and
/// retries them, `ShaderNotLoaded` and `ShaderImportNotYetAvailable`), and
/// `Err` for a pipeline that failed for good. Shaders load on Bevy's task
/// pools, which every app of a process shares, so how many frames the
/// loads take depends on what else the process runs (tests in parallel).
pub(crate) fn pipelines_ready(app: &App) -> Result<bool, String> {
    let cache = app.sub_app(RenderApp).world().resource::<PipelineCache>();
    for p in cache.pipelines() {
        if let CachedPipelineState::Err(e) = &p.state {
            if !matches!(
                e,
                ShaderCacheError::ShaderNotLoaded(_)
                    | ShaderCacheError::ShaderImportNotYetAvailable
            ) {
                return Err(format!("PipelineError: {e}"));
            }
        }
    }
    Ok(cache.waiting_pipelines().next().is_none())
}

/// One offscreen frame of `camera`. Renders until no pipeline is waiting,
/// then captures until two consecutive frames are byte-identical, so a frame
/// with an asset or pipeline still loading is never returned.
pub fn headless(
    scene: &mut GpuScene,
    camera: &CpuCamera,
    clear: [f32; 4],
    want_tags: bool,
) -> Result<Frames, String> {
    let pose = coords::camera_pose(camera)?;
    let [width, height] = camera.size;
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .set(render_plugin(true))
            .disable::<WinitPlugin>()
            // Keep the render world in this thread so its pipeline cache can
            // be inspected between frames.
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins(ViewerPlugin);
    app.finish();
    app.cleanup();

    let mut up = upload_meshes(app.world_mut(), scene)?;
    while !upload_textures(app.world_mut(), scene, &mut up) {
        app.update();
        app.world()
            .resource::<RenderDevice>()
            .wgpu_device()
            .poll(PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .map_err(|e| format!("GpuPoll: {e}"))?;
    }
    let world = app.world_mut();
    let lights = insert_light_buffer(world, scene.light.as_ref());
    // `--draw-soft-effects`: a list with a soft surface copies the colour
    // pass's opaque depth for it.
    let soft = scene.surfaces.iter().any(|s| s.params.soft_depth.is_some());
    if soft {
        soft_depth_buffer(world, Some([width, height]));
    }
    let sky = scene.light.as_ref().is_some_and(|l| l.sky);
    let mut targets = Vec::new();
    let passes: &[bool] = if want_tags { &[false, true] } else { &[false] };
    for (k, &tag_pass) in passes.iter().enumerate() {
        spawn(world, scene, &up, tag_pass, k, true);
        let mut target = Image::new_target_texture(width, height, TextureFormat::Rgba8Unorm, None);
        target.asset_usage = RenderAssetUsages::RENDER_WORLD;
        let target = world.resource_mut::<Assets<Image>>().add(target);
        // The tag pass clears to all-ones bytes: u32::MAX, the CPU background
        // tag. On this linear (Rgba8Unorm) target a linear colour is stored
        // as is, like the CPU frame's clear value.
        let [r, g, b, a] = if tag_pass { [1.; 4] } else { clear };
        let clear = Color::LinearRgba(LinearRgba::new(r, g, b, a));
        // The sky on the colour pass's layer (never on the tag pass's).
        if sky && !tag_pass {
            spawn_sky(world, pose.0, k, lights.clone(), &up);
        }
        let mut c = world.spawn((
            camera_bundle(pose, camera.frustum, false, clear, k as isize, k),
            RenderTarget::Image(target.clone().into()),
            // Indirect drawing orders a batch's draws on the GPU, which
            // changes exact depth ties from run to run.
            bevy::render::view::NoIndirectDrawing,
        ));
        if soft && !tag_pass {
            c.insert(soft_depth_camera());
        }
        // `--draw-water`: below the surface the frame is tinted.
        let below = fo4_render::terrain::water_above_eye(&scene.water, camera.translation);
        if below.is_some() && !tag_pass {
            let _ = spawn_tint(
                world,
                Some(RenderTarget::Image(target.clone().into())),
                50 + k as isize,
                true,
            );
        }
        targets.push(target);
    }

    let captured: Arc<Mutex<Vec<Option<Image>>>> = Arc::new(Mutex::new(vec![None; targets.len()]));
    let mut ready = 0;
    let mut requested = false;
    let mut previous: Option<Vec<Vec<u8>>> = None;
    for _ in 0..MAX_FRAMES {
        app.update();
        app.world()
            .resource::<RenderDevice>()
            .wgpu_device()
            .poll(PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .map_err(|e| format!("GpuPoll: {e}"))?;
        ready = if pipelines_ready(&app)? { ready + 1 } else { 0 };
        if ready < READY_FRAMES {
            continue;
        }
        if !requested {
            let world = app.world_mut();
            for (k, target) in targets.iter().enumerate() {
                let slot = captured.clone();
                world.spawn(Screenshot::image(target.clone())).observe(
                    move |shot: On<ScreenshotCaptured>| {
                        if let Ok(mut slots) = slot.lock() {
                            slots[k] = Some(shot.event().image.clone());
                        }
                    },
                );
            }
            requested = true;
            continue;
        }
        let images = {
            let mut slots = captured.lock().map_err(|_| "ScreenshotLock")?;
            if slots.iter().any(Option::is_none) {
                continue;
            }
            std::mem::replace(&mut *slots, vec![None; targets.len()])
        };
        let mut bytes = Vec::with_capacity(images.len());
        for image in images.into_iter().flatten() {
            if image.texture_descriptor.format != TextureFormat::Rgba8Unorm {
                return Err(format!(
                    "UnexpectedCaptureFormat: {:?}",
                    image.texture_descriptor.format
                ));
            }
            let data = image.data.ok_or("EmptyCapture")?;
            if data.len() != width as usize * height as usize * 4 {
                return Err(format!("CaptureSize: {} bytes", data.len()));
            }
            bytes.push(data);
        }
        requested = false;
        if previous.as_ref() == Some(&bytes) {
            let mut frames = bytes.into_iter();
            return Ok(Frames {
                color: frames.next().ok_or("MissingColorCapture")?,
                tags: frames.next(),
            });
        }
        previous = Some(bytes);
    }
    Err(format!(
        "HeadlessFrameNotStable: no two consecutive identical frames within {MAX_FRAMES} updates"
    ))
}

#[derive(Resource)]
struct Fly {
    state: FlyState,
    settings: FlySettings,
    /// The pose of `--eye`/`--look`, restored by R.
    start: FlyState,
    /// Whether the window starts walking; R restores that mode too.
    start_walking: bool,
}
/// Title-bar readout of mode, speed and position, and when it was last
/// written to the window.
#[derive(Resource, Default)]
struct Readout {
    text: String,
    shown: String,
    since: f64,
}
/// Seconds between title-bar updates.
const READOUT_PERIOD: f64 = 0.2;
/// Walk mode: the walking world, one piece per loaded cell when the grid
/// moves, and, while walking, the walker.
#[derive(Resource)]
struct Walk {
    space: fo4_walk::WorldSet<[i32; 2]>,
    active: Option<WalkView>,
}

/// The moving grid in the window: the channel to the loading thread, the
/// cell last sent as the centre and the cells received.
#[derive(Resource)]
pub struct Stream {
    centres: Sender<[i32; 2]>,
    messages: Mutex<Receiver<Message>>,
    sent: Option<[i32; 2]>,
    live: Live,
    /// Grid steps loaded around the player (`--around`), for a scripted
    /// run's check that the cells around it are drawn.
    load: u32,
}
impl Stream {
    pub fn new(centres: Sender<[i32; 2]>, messages: Receiver<Message>) -> Self {
        Self {
            centres,
            messages: Mutex::new(messages),
            sent: None,
            live: Live::default(),
            load: 0,
        }
    }
    /// The same, loading `n` grid steps around the player.
    pub fn loading(self, n: u32) -> Self {
        Self { load: n, ..self }
    }
}
/// The scene until it is spawned: its clear colour and what was uploaded.
#[derive(Resource)]
struct PendingScene(GpuScene, [f32; 4], Option<Uploaded>);
/// `--actor-clip`'s animation, waiting for the scene's meshes to upload.
#[derive(Resource)]
struct PendingClip(crate::clip::Animation);

/// `--time`: the game clock's seconds at the window's first frame.
#[derive(Resource)]
struct PendingClock(f64);

/// The window's game clock (`--time`): every animated surface's material,
/// its params as converted and its tracks; each frame the params at the
/// clock's time are written to the material. Instances the clock moves
/// (behind its transform switches): each frame their entity's transform is
/// set from the same chain as the CPU's.
#[derive(Resource)]
struct SurfaceClock {
    start: f64,
    started: Option<f64>,
    entries: Vec<(
        Handle<SurfaceMaterial>,
        crate::scene::SurfaceParams,
        crate::scene::Animated,
    )>,
    moving: Vec<(Entity, fo4_render::Motion)>,
}

/// Advances the game clock with the frame clock and sets the animated
/// surfaces' params at its time.
fn advance_clock(
    time: Res<Time>,
    clock: Option<ResMut<SurfaceClock>>,
    mut materials: ResMut<Assets<SurfaceMaterial>>,
    mut transforms: Query<&mut Transform>,
) {
    let Some(mut c) = clock else {
        return;
    };
    let now = time.elapsed_secs_f64();
    let started = *c.started.get_or_insert(now);
    let t = c.start + now - started;
    for (handle, base, a) in &c.entries {
        let p = match crate::scene::animated_params(*base, a, t) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(2);
            }
        };
        if let Some(mut m) = materials.get_mut(handle) {
            m.params = uniform(&p);
        }
    }
    for (entity, motion) in &c.moving {
        let (translation, rotation, scale) = match crate::scene::moving_transform(motion, t) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(2);
            }
        };
        if let Ok(mut tr) = transforms.get_mut(*entity) {
            *tr = Transform {
                translation,
                rotation,
                scale,
            };
        }
    }
}
#[derive(Component)]
struct FlyCamera;

/// The window's sky (the light switches' `--sky-weather`), kept about the
/// camera.
#[derive(Component)]
struct WindowSky;

/// The render layer of the water tint's camera and quad ([`spawn_tint`]).
const TINT_LAYER: usize = 30;

/// The quad that tints the whole frame while the eye is below the water
/// ([`spawn_tint`], [`water_tint`]).
#[derive(Component)]
struct WaterTint;

/// `--draw-water`: the loaded scene's water squares, grid and height
/// (`GpuScene::water`), for [`water_tint`].
#[derive(Resource, Default)]
struct WaterSquares(Vec<([i32; 2], f64)>);

/// The frame's tint below the water (a viewer's colour, the surface's own,
/// `fo4_render::terrain::WATER_RGBA`; no rule about swimming): a camera of
/// its own drawing after the scene's (`order`) with no clear, and one quad
/// far larger than any frame, unlit and blended by the water's opacity, as
/// `fo4_render::terrain::tint_below_water` blends the CPU frame. Drawn into
/// `target` (the window's when `None`), shown when `visible`.
fn spawn_tint(
    world: &mut World,
    target: Option<RenderTarget>,
    order: isize,
    visible: bool,
) -> Entity {
    let mut c = world.spawn((
        Camera3d::default(),
        Camera {
            order,
            clear_color: ClearColorConfig::None,
            ..default()
        },
        Projection::Orthographic(OrthographicProjection::default_3d()),
        Transform::IDENTITY,
        Msaa::Off,
        Tonemapping::None,
        DebandDither::Disabled,
        RenderLayers::layer(TINT_LAYER),
    ));
    if let Some(t) = target {
        c.insert(t);
    }
    let camera = c.id();
    let [r, g, b, a] = fo4_render::terrain::WATER_RGBA;
    let mesh = world.resource_mut::<Assets<Mesh>>().add(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                [-1.0e6, -1.0e6, 0.0],
                [1.0e6, -1.0e6, 0.0],
                [1.0e6, 1.0e6, 0.0],
                [-1.0e6, 1.0e6, 0.0],
            ],
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4])
        .with_inserted_indices(Indices::U16(vec![0, 1, 2, 0, 2, 3])),
    );
    let material = world
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: Color::LinearRgba(LinearRgba::new(r, g, b, a)),
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            ..default()
        });
    world.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(material),
        Transform::from_xyz(0.0, 0.0, -10.0),
        if visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        },
        NoFrustumCulling,
        RenderLayers::layer(TINT_LAYER),
        WaterTint,
    ));
    camera
}

/// The game position of a Bevy point (`coords::GAME_TO_BEVY` undone).
fn bevy_to_game(p: Vec3) -> [f64; 3] {
    [f64::from(p.x), -f64::from(p.z), f64::from(p.y)]
}

/// Each frame: the water tint shown while the camera stands below the
/// water of the square it is in (`fo4_render::terrain::water_above_eye`).
fn water_tint(
    squares: Option<Res<WaterSquares>>,
    cameras: Query<&Transform, With<FlyCamera>>,
    mut tints: Query<&mut Visibility, With<WaterTint>>,
) {
    let below = match (squares, cameras.iter().next()) {
        (Some(s), Some(c)) => {
            fo4_render::terrain::water_above_eye(&s.0, bevy_to_game(c.translation)).is_some()
        }
        _ => false,
    };
    for mut v in &mut tints {
        let want = if below {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if *v != want {
            *v = want;
        }
    }
}

/// Keeps the sky's cube about the camera.
fn follow_sky(
    cameras: Query<&Transform, With<FlyCamera>>,
    mut skies: Query<&mut Transform, (With<WindowSky>, Without<FlyCamera>)>,
) {
    let Some(c) = cameras.iter().next() else {
        return;
    };
    for mut t in &mut skies {
        t.translation = c.translation;
    }
}

/// The run's actors drawn by the scripted play mode's cast
/// (`--timeline-cast`): spawned apart from the cell's instances, which the
/// live world's decisions do not reach.
///
/// It carries its actor's reference and place and its spawned translation
/// ([`ride_cast`] with `--draw-cast-on-platforms`, [`watch_play`]).
/// An entity of the cell before a load of another space, drawn until the
/// walker stands in the new cell ([`PlayDrawn::leaving`]): the scripted
/// play's per-frame work (live world, platforms, doors, cast, exposure)
/// passes it by.
#[cfg(feature = "script-event")]
#[derive(Component)]
struct Leaving;

#[cfg(feature = "script-event")]
#[derive(Component)]
struct CastEntity {
    place: Option<(fo4_plugin::FormKey, [f64; 3])>,
    base: Vec3,
    /// `--draw-cast-on-platforms`.
    ride: bool,
    /// `--draw-cast-keeps-its-part`.
    keep: bool,
    /// `--draw-cast-keeps-clear`.
    clear: bool,
    /// `--draw-cast-settles`, for an actor it may stand on the ground
    /// (`crate::scene::CastPlace::settle`).
    settle: bool,
    /// With it, its actor's drawn body (`crate::scene::cast_body`).
    body: std::sync::Arc<crate::scene::CastBody>,
    /// The space of the cell the cast was built for.
    space: Option<fo4_plugin::FormKey>,
    /// Its scale as spawned, and when: with `--draw-cast-settles` an actor
    /// whose ground the play thread has not answered yet is not drawn for
    /// up to [`CAST_SETTLE_WAIT`] (no frames at the stored height, then a
    /// drop).
    scale: Vec3,
    born: std::time::Instant,
    /// Its rotation as spawned (`--timeline-walk`, [`walk_cast`]).
    rotation: Quat,
}

/// Longest wall-clock seconds a new cast's actor waits undrawn for the play
/// thread's answer on its ground (`--draw-cast-settles`, viewer policy);
/// after it the actor is drawn at its place.
#[cfg(feature = "script-event")]
const CAST_SETTLE_WAIT: f64 = 1.5;

/// A cast built for the drawn cell, until it is uploaded and replaces the
/// one drawn.
#[cfg(feature = "script-event")]
#[derive(Resource)]
struct PendingCast(
    GpuScene,
    Option<Uploaded>,
    std::time::Instant,
    Option<crate::clip::CastClips>,
    Vec<crate::timeline::DrawnWalk>,
);

/// Uploads a pending cast a batch of textures per frame, then replaces the
/// drawn cast by it.
#[cfg(feature = "script-event")]
fn spawn_cast(world: &mut World) {
    // Not before the cell it stands in is spawned.
    if world.contains_resource::<PendingScene>()
        || world
            .get_resource::<Playing>()
            .is_some_and(|p| p.2.held.is_some())
    {
        return;
    }
    let Some(PendingCast(mut scene, up, asked, clips, walks)) =
        world.remove_resource::<PendingCast>()
    else {
        return;
    };
    let mut up = match up {
        Some(up) => up,
        None => match begin_upload(world, &scene) {
            // The cast's mesh data is not read after its spawn, but for
            // the meshes its clips pose again (`--actor-clip-play-clock`).
            Ok(up) => Uploaded {
                kept: Some(
                    clips
                        .as_ref()
                        .map(|c| crate::clip::CastPlay::slots(c, &scene))
                        .unwrap_or_default()
                        .into_iter()
                        .collect(),
                ),
                ..up
            },
            Err(e) => {
                eprintln!("play: the cast's upload: {e}");
                return;
            }
        },
    };
    if !upload_mesh_batch(world, &mut scene, &mut up, UPLOAD_BATCH_BYTES)
        || !upload_textures(world, &mut scene, &mut up)
    {
        world.insert_resource(PendingCast(scene, Some(up), asked, clips, walks));
        return;
    }
    let old: Vec<Entity> = world
        .query_filtered::<Entity, With<CastEntity>>()
        .iter(world)
        .collect();
    let removed = old.len();
    for e in old {
        world.despawn(e);
    }
    let entities = spawn(world, &scene, &up, false, 0, false);
    let places: std::collections::BTreeMap<
        u32,
        (
            &crate::scene::CastPlace,
            std::sync::Arc<crate::scene::CastBody>,
        ),
    > = scene
        .cast_places
        .iter()
        .map(|c| (c.tag, (c, std::sync::Arc::new(c.body.clone()))))
        .collect();
    let born = std::time::Instant::now();
    for (e, i) in entities.iter().zip(&scene.instances) {
        let place = places.get(&i.tag);
        let (scale, rotation) = world
            .entity(*e)
            .get::<Transform>()
            .map_or((Vec3::ONE, Quat::IDENTITY), |t| (t.scale, t.rotation));
        world.entity_mut(*e).insert(CastEntity {
            scale,
            rotation,
            born,
            place: place.map(|(c, _)| (c.reference.clone(), c.place)),
            body: place.map(|(_, b)| b.clone()).unwrap_or_default(),
            base: i.translation,
            ride: scene.cast_ride,
            keep: scene.cast_keep,
            clear: scene.cast_clear,
            settle: place.is_some_and(|(c, _)| c.settle),
            space: scene.cast_space.clone(),
        });
        // `--timeline-walk`: an actor with a walk is not drawn the frame it
        // spawns at its place; `walk_cast` draws it on its way (or at its
        // place, arrived) from the next frame.
        let walks_here = place.is_some_and(|(c, _)| {
            walks.iter().any(|w| {
                w.walk.reference == c.reference
                    && (0..3).all(|j| (w.walk.place[j] - c.place[j]).abs() <= 1e-6)
            })
        });
        if walks_here {
            if let Some(mut t) = world.entity_mut(*e).get_mut::<Transform>() {
                t.scale = Vec3::ZERO;
            }
        }
    }
    println!(
        "play: cast drawn: {} instances in place of {removed}, uploaded in {:.2} s",
        entities.len(),
        asked.elapsed().as_secs_f64()
    );
    // `--timeline-walk`: this cast's walks are drawn from now on (the
    // seconds each walk was first drawn at are kept).
    if let Some(mut playing) = world.get_resource_mut::<Playing>() {
        let drawn = &mut playing.2;
        drawn.walk_ground = scene.cast_walk_ground;
        drawn.walks = walks
            .into_iter()
            .map(|w| (w.walk.reference.clone(), w))
            .collect();
        if !drawn.walks.is_empty() {
            println!(
                "play: cast walks: {} actors of the cast drawn walking their way ({})",
                drawn.walks.len(),
                fo4_scene::hypotheses::TIMELINE_MOVE_WALKS
            );
        }
    }
    // `--actor-clip-play-clock`: this cast's clips play from now on (the
    // cast before's stop with it).
    match clips {
        Some(c) => {
            let play = crate::clip::CastPlay::new(c, &scene, &up.meshes);
            world.insert_resource(play);
        }
        None => {
            world.remove_resource::<crate::clip::CastPlay>();
        }
    }
}

/// Each drawn frame of the scripted play window with
/// `--actor-clip-play-clock` (`char_graph_clip_play_clock_v1`): the drawn
/// cast's start clips posed at the second `play_scripted` set
/// (`crate::play::Drawn::cast_second`).
#[cfg(feature = "script-event")]
fn animate_cast(
    playing: Res<Playing>,
    play: Option<ResMut<crate::clip::CastPlay>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let (Some(mut play), Some(second)) = (play, playing.2.cast_second) else {
        return;
    };
    crate::clip::animate_cast(second, &playing.2.walk_starts, &mut play, &mut meshes);
}

/// Bevy pose of a free-fly state, through the same `look_at` as the CPU.
fn fly_pose(state: &FlyState) -> Result<(Vec3, Quat), String> {
    // Only the pose is used; the frame size and frustum do not affect it.
    let size = fo4_scene::camera::REFERENCE_SIZE;
    let frustum = fo4_scene::camera::reference_frustum(size);
    let camera = fo4_scene::camera::look_at(state.eye, state.look_point(), frustum, size)
        .map_err(|e| e.to_string())?;
    coords::camera_pose(&camera)
}

/// Uploads the scene a batch of textures per frame, then spawns it and the
/// camera.
fn spawn_window_scene(world: &mut World) {
    let Some(PendingScene(mut scene, clear, up)) = world.remove_resource::<PendingScene>() else {
        return;
    };
    let mut up = match up {
        Some(up) => up,
        None => match begin_upload(world, &scene) {
            // A clip read after the spawn reads the meshes whole.
            Ok(up) if world.contains_resource::<PendingClip>() => up,
            Ok(up) => Uploaded {
                kept: Some(meshes_read_after_spawn(&scene)),
                ..up
            },
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(2);
            }
        },
    };
    // A batch of meshes, then of textures, per frame: the frames go on
    // while a cell uploads.
    if !upload_mesh_batch(world, &mut scene, &mut up, UPLOAD_BATCH_BYTES)
        || !upload_textures(world, &mut scene, &mut up)
    {
        world.insert_resource(PendingScene(scene, clear, Some(up)));
        return;
    }
    if up.shared.0 > 0 {
        println!(
            "play: {} of {} textures ({:.1} MiB) took the GPU image of one drawn with the same content",
            up.shared.0,
            up.images.len(),
            up.shared.1 as f64 / f64::from(1u32 << 20)
        );
    }
    // The scene's light (the light switches of the scripted play mode; a
    // buffer without light otherwise, as before) and its sky, which
    // follows the camera ([`follow_sky`]).
    let lights = insert_light_buffer(world, scene.light.as_ref());
    // The scripted play window's exposure per view ([`expose_view`]).
    #[cfg(feature = "script-event")]
    let view_exposure = {
        world.remove_resource::<PlayExposure>();
        scene.view_exposure.take()
    };
    let old: Vec<Entity> = world
        .query_filtered::<Entity, With<WindowSky>>()
        .iter(world)
        .collect();
    for e in old {
        world.despawn(e);
    }
    // `--draw-water`: the frame's tint below the surface ([`water_tint`]).
    if !scene.water.is_empty()
        && world
            .query_filtered::<(), With<WaterTint>>()
            .iter(world)
            .next()
            .is_none()
    {
        let tint = spawn_tint(world, None, 50, false);
        hold_for_copies(world, tint);
    }
    world.insert_resource(WaterSquares(scene.water.clone()));
    if scene.light.as_ref().is_some_and(|l| l.sky) {
        let eye = fly_pose(&world.resource::<Fly>().state).map_or(Vec3::ZERO, |p| p.0);
        let e = spawn_sky(world, eye, 0, lights, &up);
        world.entity_mut(e).insert(WindowSky);
    }
    // The scripted play window's cell before, drawn until now.
    // A load of another space keeps them drawn until the walker stands
    // in the new cell ([`PlayDrawn::leaving`]).
    #[cfg(feature = "script-event")]
    {
        let old = world
            .get_resource_mut::<Playing>()
            .map(|mut p| {
                let old = std::mem::take(&mut p.2.old);
                if let Some((_, since)) = p.2.leaving_for.as_mut() {
                    // The wait counts from the new cell's spawn, not from
                    // the load's return (its cast and upload come first).
                    *since = std::time::Instant::now();
                    p.2.leaving.extend(old);
                    Vec::new()
                } else {
                    old
                }
            })
            .unwrap_or_default();
        for e in old {
            if let Ok(e) = world.get_entity_mut(e) {
                e.despawn();
            }
        }
    }
    let entities = spawn(world, &scene, &up, false, 0, false);
    // The exposure per view measures on what is drawn: each draw's
    // instance and the transform it was spawned with.
    #[cfg(feature = "script-event")]
    if let Some(v) = view_exposure {
        let n = scene.draws.iter().max().map_or(0, |d| d + 1);
        let mut by_draw = vec![None; n];
        for ((e, i), d) in entities.iter().zip(&scene.instances).zip(&scene.draws) {
            by_draw[*d] = Some((
                *e,
                Transform {
                    translation: i.translation,
                    rotation: i.rotation,
                    scale: i.scale,
                },
            ));
        }
        world.insert_resource(PlayExposure {
            view: v,
            by_draw,
            draw_of: scene.draws.clone(),
            checked: None,
        });
    }
    // The scripted play window's named platforms: their instances, to
    // follow the walker's parts ([`follow_platforms`]).
    #[cfg(feature = "script-event")]
    {
        world.remove_resource::<PlayPlatforms>();
        let drawn_platforms = scene.platforms.clone();
        let drawn: Vec<(Entity, crate::scene::PlatformInstance)> =
            std::mem::take(&mut scene.platforms)
                .into_iter()
                .filter_map(|p| entities.get(p.instance).map(|e| (*e, p)))
                .collect();
        if !drawn.is_empty() {
            world.insert_resource(PlayPlatforms {
                drawn,
                reported: false,
                traced: Vec::new(),
            });
        }
        world.remove_resource::<PlaySkins>();
        let skins: Vec<SkinTarget> = std::mem::take(&mut scene.skins)
            .into_iter()
            .filter_map(|k| {
                let platform = drawn_platforms
                    .iter()
                    .find(|p| p.instance == k.instance)?
                    .clone();
                let g = scene.meshes.get(k.mesh)?;
                Some(SkinTarget {
                    platform,
                    handle: up.meshes.get(k.mesh)?.clone(),
                    uvs: g.uvs.clone(),
                    colors: g.colors.clone(),
                    normals: g.normals.clone(),
                    indices: g.indices.clone(),
                    skin: k,
                    last: None,
                    faces: None,
                })
            })
            .collect();
        if !skins.is_empty() {
            println!(
                "play: {} skinned platform draws kept to follow their bones' parts",
                skins.len()
            );
            world.insert_resource(PlaySkins {
                drawn: skins,
                reported: false,
                positions: Vec::new(),
            });
        }
        world.remove_resource::<PlayLeaves>();
        let leaves: Vec<(Entity, crate::scene::LeafInstance)> = std::mem::take(&mut scene.leaves)
            .into_iter()
            .filter_map(|l| entities.get(l.instance).map(|e| (*e, l)))
            .collect();
        if !leaves.is_empty() {
            world.insert_resource(PlayLeaves {
                drawn: leaves,
                shown: std::collections::BTreeMap::new(),
            });
        }
        world.remove_resource::<PlayTerrain>();
        let terrain: Vec<TerrainTarget> = std::mem::take(&mut scene.terrain)
            .into_iter()
            .filter_map(|k| {
                let i = scene.instances.get(k)?;
                let m = scene.meshes.get(i.mesh)?;
                Some(TerrainTarget {
                    entity: *entities.get(k)?,
                    handle: up.meshes.get(i.mesh)?.clone(),
                    mesh: GpuMesh {
                        positions: m.positions.clone(),
                        uvs: m.uvs.clone(),
                        colors: m.colors.clone(),
                        normals: m.normals.clone(),
                        indices: m.indices.clone(),
                    },
                    cut: false,
                })
            })
            .collect();
        if !terrain.is_empty() {
            world.insert_resource(PlayTerrain {
                drawn: terrain,
                cut: None,
            });
        }
        world.remove_resource::<PlayDoors>();
        let doors: Vec<(Entity, crate::scene::DoorInstance)> = std::mem::take(&mut scene.doors)
            .into_iter()
            .filter_map(|d| entities.get(d.instance).map(|e| (*e, d)))
            .collect();
        // Each door's skinned draw gets a mesh of its own: the build draws
        // one mesh for every door of the same model at rest, and each door
        // turns on its own.
        let mut door_skins: Vec<DoorSkinTarget> = Vec::new();
        for k in std::mem::take(&mut scene.door_skins) {
            let (Some(e), Some(g)) = (entities.get(k.instance).copied(), scene.meshes.get(k.mesh))
            else {
                continue;
            };
            let (open_positions, open_normals) =
                crate::scene::door_open_mesh(&k.shape, &k.rest, &k.open, g.normals.as_deref());
            if open_positions.len() != g.positions.len() {
                continue;
            }
            let rest = GpuMesh {
                positions: g.positions.clone(),
                uvs: g.uvs.clone(),
                colors: g.colors.clone(),
                normals: g.normals.clone(),
                indices: g.indices.clone(),
            };
            let handle = world
                .resource_mut::<Assets<Mesh>>()
                .add(bevy_mesh(rest.clone()));
            world.entity_mut(e).insert(Mesh3d(handle.clone()));
            door_skins.push(DoorSkinTarget {
                reference: k.reference,
                handle,
                rest,
                open_positions,
                open_normals,
                open: false,
            });
        }
        if !door_skins.is_empty() {
            println!(
                "play: {} skinned door draws kept to be posed by their sequence named Open (play_door_skin_posed_v1)",
                door_skins.len()
            );
        }
        if !doors.is_empty() {
            world.insert_resource(PlayDoors {
                drawn: doors,
                shown: std::collections::BTreeMap::new(),
                skins: door_skins,
            });
        }
    }
    if let Some(PendingClock(start)) = world.remove_resource::<PendingClock>() {
        // Each animated surface's material, through its first instance.
        let mut entries = Vec::new();
        for a in std::mem::take(&mut scene.animated) {
            let Some(k) = scene.instances.iter().position(|i| i.surface == a.surface) else {
                continue;
            };
            let Some(handle) = entities
                .get(k)
                .and_then(|e| world.get::<MeshMaterial3d<SurfaceMaterial>>(*e))
                .map(|m| m.0.clone())
            else {
                continue;
            };
            entries.push((handle, scene.surfaces[a.surface].params, a));
        }
        let moving = std::mem::take(&mut scene.moving)
            .into_iter()
            .filter_map(|m| entities.get(m.instance).map(|e| (*e, m.motion)))
            .collect();
        world.insert_resource(SurfaceClock {
            start,
            started: None,
            entries,
            moving,
        });
    }
    if let Some(PendingClip(animation)) = world.remove_resource::<PendingClip>() {
        let playing = crate::clip::Playing::new(animation, &scene, &up.meshes);
        world.insert_resource(playing);
    }
    // The window's swap chain is expected to be sRGB (the shader checks the
    // real format; the clear colour cannot): an sRGB colour with the CPU's
    // clear values is stored as those values.
    let clear = Color::Srgba(Srgba::new(clear[0], clear[1], clear[2], clear[3]));
    // A scene loaded later (the scripted play mode's change of cell) keeps
    // the camera there is.
    if world
        .query_filtered::<(), With<FlyCamera>>()
        .iter(world)
        .next()
        .is_some()
    {
        return;
    }
    let fly = world.resource::<Fly>();
    let Ok(pose) = fly_pose(&fly.state) else {
        return;
    };
    // The window's first resize sets the vertical slopes from its aspect.
    let mut frustum = fo4_scene::camera::reference_frustum(fo4_scene::camera::REFERENCE_SIZE);
    if let Some(near) = world.get_resource::<ViewNear>() {
        frustum[4] = f64::from(near.0);
    }
    let soft = world.contains_resource::<SoftEffectsOn>();
    let scaled = render_size_env().map(|size| present_target(world, size));
    let mut c = world.spawn((camera_bundle(pose, frustum, true, clear, 0, 0), FlyCamera));
    let scene_camera = c.id();
    if let Some(target) = scaled {
        c.insert(RenderTarget::Image(target.into()));
    }
    if soft {
        c.insert(soft_depth_camera());
    }
    if no_indirect() {
        println!(
            "window: no indirect draws{}",
            if cfg!(windows) {
                " (and no indirect-call validation)"
            } else {
                ""
            }
        );
        c.insert(bevy::render::view::NoIndirectDrawing);
    }
    hold_for_copies(world, scene_camera);
}

/// Mouse motion used for looking this frame: the raw device motion when
/// there is any, else the motion of the cursor in the window. Synthetic
/// input (for example scripted drags on macOS) can move the cursor without
/// producing raw device motion; both are never added.
pub fn look_delta(raw: Vec2, cursor: Vec2) -> [f64; 2] {
    let d = if raw != Vec2::ZERO { raw } else { cursor };
    [f64::from(d.x), f64::from(d.y)]
}

/// Title-bar text: mode, speed and position.
fn readout(fly: &Fly, walk: Option<&Walk>, input: FlyInput) -> String {
    let p = |v: [f64; 3]| format!("{:.1}, {:.1}, {:.1}", v[0], v[1], v[2]);
    match walk.and_then(|w| w.active.as_ref().map(|v| (w, v))) {
        Some((w, v)) => {
            let c = &v.character;
            let gait = if input.fast { "run" } else { "walk" };
            let set = if input.fast {
                c.params.run_speed
            } else {
                c.params.walk_speed
            };
            let mut t = format!(
                "fo4-view | walk | {gait} {set:.0} u/s, moving {:.0} u/s | feet {} | {}",
                c.velocity[0].hypot(c.velocity[1]),
                p(c.feet),
                if c.grounded { "on ground" } else { "in air" },
            );
            if v.recoveries > 0 {
                t.push_str(&format!(" | put back {}x", v.recoveries));
            }
            if fo4_walk::Space::bounds(&w.space).is_none() {
                t.push_str(" | no collision");
            }
            t
        }
        None => {
            let speed = if input.fast {
                fly.settings.fast_speed
            } else {
                fly.settings.speed
            };
            format!(
                "fo4-view | fly | {speed:.0} u/s{} | eye {}",
                if input.fast { " (Shift)" } else { "" },
                p(fly.state.eye)
            )
        }
    }
}

/// The readout `text` with its eye field (" | eye X, Y, Z", as
/// [`readout`] writes it in fly mode) giving `eye` instead: the play mode
/// moves the camera after the readout was built in the frame
/// ([`fly_camera`] runs before [`play_scripted`]), and the title must name
/// the eye the frame draws from (the 30th sessions: at the cut onto the
/// rising surface deck the title read the eye of the frame before, at the
/// load door's place, while the picture was the shaft). Text with no eye
/// field is returned as it is.
#[cfg(feature = "script-event")]
fn readout_with_eye(text: &str, eye: [f64; 3]) -> String {
    const FIELD: &str = " | eye ";
    let Some(at) = text.find(FIELD) else {
        return text.to_string();
    };
    let from = at + FIELD.len();
    let to = text[from..].find(" | ").map_or(text.len(), |k| from + k);
    format!(
        "{}{:.1}, {:.1}, {:.1}{}",
        &text[..from],
        eye[0],
        eye[1],
        eye[2],
        &text[to..]
    )
}

#[allow(clippy::too_many_arguments)]
fn fly_camera(
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    mut cursor: MessageReader<CursorMoved>,
    time: Res<Time>,
    mut fly: ResMut<Fly>,
    walk: Option<ResMut<Walk>>,
    stream: Option<Res<Stream>>,
    mut readout_text: ResMut<Readout>,
    mut cameras: Query<&mut Transform, With<FlyCamera>>,
    // The cell the walker last waited for, and whether its landing after
    // the wait is still to be logged.
    mut waited: Local<(Option<[i32; 2]>, bool)>,
    mut script: Option<ResMut<Script>>,
) {
    let cursor_delta: Vec2 = cursor.read().filter_map(|m| m.delta).sum();
    // A scripted run steers the walker; the keys and mouse do nothing.
    let keys_on = script.is_none();
    let input = FlyInput::from_keys(
        [
            keys.pressed(KeyCode::KeyW),
            keys.pressed(KeyCode::KeyS),
            keys.pressed(KeyCode::KeyA),
            keys.pressed(KeyCode::KeyD),
        ],
        keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]),
        buttons
            .pressed(MouseButton::Left)
            .then(|| look_delta(motion.delta, cursor_delta)),
    );
    let input = if keys_on { input } else { FlyInput::default() };
    let dt = time.delta_secs_f64();
    let restart = match script.as_deref_mut() {
        None => keys.just_pressed(KeyCode::KeyR),
        Some(s) => std::mem::take(&mut s.restart),
    };
    if restart {
        fly.state = fly.start;
    }
    let mut walk = walk;
    // With the moving grid, the cell under the walker that has not
    // arrived yet (the walker waits).
    let mut waiting = None;
    let next = match walk.as_deref_mut() {
        Some(walk) => {
            if restart {
                walk.active = if fly.start_walking {
                    WalkView::from_fly(
                        fly.start,
                        fo4_walk::Params::PROVISIONAL,
                        fo4_walk::Settings::DEFAULT,
                    )
                    .ok()
                } else {
                    None
                };
            } else if keys_on && keys.just_pressed(KeyCode::Tab) {
                walk.active = match walk.active.take() {
                    Some(_) => None,
                    None => WalkView::from_fly(
                        fly.state,
                        fo4_walk::Params::PROVISIONAL,
                        fo4_walk::Settings::DEFAULT,
                    )
                    .ok(),
                };
            }
            match walk.active.as_mut() {
                Some(view) => {
                    let feet = view.character.feet;
                    waiting = stream.as_ref().and_then(|s| {
                        crate::stream::cell_at(feet[0], feet[1]).filter(|g| !s.live.arrived(*g))
                    });
                    let steering = script.as_deref_mut().filter(|s| s.phase == Phase::Walking);
                    if waiting.is_some() {
                        view.hold(input, fly.settings, dt);
                    } else if let Some(s) = steering {
                        s.walk(view, &walk.space, dt);
                    } else {
                        view.step(&walk.space, input, fly.settings, dt);
                    }
                    view.look
                }
                None => fly.state.step(input, fly.settings, dt),
            }
        }
        None => fly.state.step(input, fly.settings, dt),
    };
    let Ok(pose) = fly_pose(&next) else {
        return;
    };
    fly.state = next;
    for mut transform in &mut cameras {
        transform.translation = pose.0;
        transform.rotation = pose.1;
    }
    if stream.is_some() {
        log_wait(&mut waited, waiting, walk.as_deref());
    }
    let mut text = readout(&fly, walk.as_deref(), input);
    if let Some(s) = &stream {
        text.push_str(&format!(
            " | cells {} ({} uploading)",
            s.live.cells.len(),
            s.live.waiting.len()
        ));
    }
    if let Some(g) = waiting {
        text.push_str(&format!(" | waiting for cell {},{}", g[0], g[1]));
    }
    readout_text.text = text;
    readout_text.since += dt;
}

/// Logs when the walker starts and stops waiting for a cell, and where it
/// first stands after a wait.
fn log_wait(state: &mut (Option<[i32; 2]>, bool), waiting: Option<[i32; 2]>, walk: Option<&Walk>) {
    let Some(c) = walk.and_then(|w| w.active.as_ref()).map(|v| &v.character) else {
        return;
    };
    let f = c.feet;
    match (state.0, waiting) {
        (None, Some(g)) => println!(
            "stream: walker waits for cell {},{} at feet {:.1},{:.1},{:.1}",
            g[0], g[1], f[0], f[1], f[2]
        ),
        (Some(g), None) => {
            println!("stream: cell {},{} arrived; walker moves", g[0], g[1]);
            state.1 = true;
        }
        _ => {}
    }
    state.0 = waiting;
    if state.1 && c.grounded {
        println!(
            "stream: walker stands at feet {:.1},{:.1},{:.1}",
            f[0], f[1], f[2]
        );
        state.1 = false;
    }
}

/// Writes the readout to the window title when it changed, at most every
/// [`READOUT_PERIOD`] seconds. The scripted play's window keeps
/// [`LOADING_TITLE`] until the play clock first runs, as the person's keys
/// move nothing before (viewer policy; the run is unchanged).
fn show_readout(
    mut readout: ResMut<Readout>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    #[cfg(feature = "script-event")] playing: Option<Res<Playing>>,
) {
    #[cfg(feature = "script-event")]
    if playing.is_some_and(|p| p.2.clock.0 <= 0.0) {
        return;
    }
    if readout.text == readout.shown || readout.since < READOUT_PERIOD {
        return;
    }
    for mut window in &mut windows {
        window.title.clone_from(&readout.text);
    }
    readout.shown = readout.text.clone();
    readout.since = 0.0;
}

/// Windowed viewer, free-fly or, with a walking world, walking (Tab
/// switches); returns when the window is closed.
#[allow(clippy::too_many_arguments)]
pub fn window(
    scene: GpuScene,
    start: FlyState,
    settings: FlySettings,
    walk: Option<fo4_walk::World>,
    clear: [f32; 4],
    aids: Aids,
    clip: Option<crate::clip::Animation>,
    time: Option<f64>,
    play: Option<crate::play::PlayRun>,
) -> Result<(), String> {
    fly_pose(&start)?;
    let start_walking = walk.is_some();
    let walk = match walk {
        Some(world) => {
            let view = WalkView::from_fly(
                start,
                fo4_walk::Params::PROVISIONAL,
                fo4_walk::Settings::DEFAULT,
            )?;
            // The world loaded at start, as the one piece of a set.
            let mut space = fo4_walk::WorldSet::new();
            space.insert([0, 0], world).map_err(|e| e.to_string())?;
            Some(Walk {
                space,
                active: Some(view),
            })
        }
        None => None,
    };
    let mut app = App::new();
    if let Some(walk) = walk {
        app.insert_resource(walk);
    }
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(primary_window()),
                ..default()
            })
            .set(render_plugin(false))
            .set(window_pbr()),
    )
    .add_plugins(ViewerPlugin)
    .insert_resource(Fly {
        state: start,
        settings,
        start,
        start_walking,
    })
    .init_resource::<Readout>()
    .insert_resource(PendingScene(scene, clear, None))
    .add_systems(
        Update,
        (spawn_window_scene, fly_camera, show_readout).chain(),
    )
    .add_systems(Update, follow_sky.after(fly_camera))
    .add_systems(Update, water_tint.after(follow_sky));
    if let Some(animation) = clip {
        app.insert_resource(PendingClip(animation))
            .add_systems(Update, crate::clip::animate.after(spawn_window_scene));
    }
    if let Some(t) = time {
        app.insert_resource(PendingClock(t))
            .add_systems(Update, advance_clock.after(spawn_window_scene));
    }
    #[cfg(feature = "script-event")]
    if let Some(mut p) = play {
        let scripted = p.scripted();
        // --play-keys: the person's keys and mouse, read after the free-fly
        // system and turned into commands by the scripted window's system.
        if p.keys() {
            // `--play-keys-after`: the look the record leaves at the hand-over.
            let (yaw, pitch) = p
                .after_look
                .unwrap_or((start.yaw.to_degrees(), start.pitch.to_degrees()));
            let person =
                crate::person::Person::new(yaw, pitch, settings.radians_per_pixel.to_degrees());
            let synthetic = p.synthetic.take();
            let with_synthetic = synthetic.is_some();
            app.insert_resource(PersonInput {
                person,
                synthetic: synthetic
                    .map(|(events, speed)| (crate::person::Synthetic::new(events), speed)),
                last_dt: 0.0,
                synthetic_done: false,
                drag: crate::person::Drag::default(),
                shift_modifier: false,
            })
            .add_systems(Update, person_keys.after(fly_camera).before(play_scripted));
            #[cfg(windows)]
            app.add_systems(Update, pace_saving_window.after(play_scripted));
            // The pad read with the keys: a scripted pad, or the device
            // (`--play-pad`), whose reader starts its own thread here.
            if let Some(w) = p.pad.take() {
                app.insert_resource(PadInput {
                    source: crate::pad::open(w)?,
                    state: crate::person::PadState::default(),
                    status: crate::pad::Status::default(),
                    focused: None,
                });
                println!(
                    "play: pad: left stick walks (runs near full tilt), right stick looks, A activates, Menu pauses, View or B held {} s ends (viewer policy, not measured game behaviour)",
                    crate::person::PAD_END_HOLD_SECONDS
                );
            }
            if with_synthetic {
                app.add_systems(PreUpdate, person_inject.before(bevy::input::InputSystems));
            }
        }
        // --play-hud (on with --play-keys): the viewport's crosshair and
        // lines, drawn by a camera of their own after the scene.
        if p.hud && scripted {
            app.add_systems(Startup, hud_spawn)
                .add_systems(Update, hud_update.after(play_scripted));
        }
        // --debug-walk-lines (a debug tool): the walking world's shapes
        // over the picture; no system at all without it.
        if p.walk_lines_wanted() && scripted {
            println!(
                "play: the walking world's shapes within {} units of the walker drawn as lines over the picture (--debug-walk-lines, a debug tool: green the world as loaded, orange the pieces the run shows or hides)",
                crate::play::WALK_LINES_RADIUS
            );
            app.add_systems(Update, walk_lines_update.after(play_scripted));
        }
        app.insert_resource(Playing(p, String::new(), PlayDrawn::default()))
            .add_systems(Last, exit_after_frame.after(FrameLogged));
        if let Some(w) = PlayWatch::from_env() {
            println!("play: watching the cast and the held doors (FO4_VIEW_PLAY_WATCH)");
            app.insert_resource(w);
        }
        if scripted {
            app.add_systems(Update, play_scripted.after(fly_camera).before(show_readout))
                .add_systems(Update, spawn_cast.after(play_scripted))
                .add_systems(Update, animate_cast.after(spawn_cast));
            if let Some(ms) = crate::parts::threshold_ms() {
                crate::parts::add_main(&mut app, ms, play_scripted, spawn_cast, animate_cast);
            }
        } else {
            app.add_systems(Update, play_frame.after(fly_camera).before(show_readout));
        }
    }
    #[cfg(not(feature = "script-event"))]
    if let Some(p) = play {
        match p {}
    }
    aids.add_to(&mut app);
    app.run();
    // Measurement only (since W2g): where the closing goes after the last
    // frame, the loop's end and the app's world dropped.
    let ran = std::time::Instant::now();
    drop(app);
    if let Some(asked) = CLOSE_ASKED.get() {
        eprintln!(
            "play: closing: the window's loop ended {:.2} s after the run asked it to close, its world dropped in {:.2} s",
            ran.duration_since(*asked).as_secs_f64(),
            ran.elapsed().as_secs_f64()
        );
    }
    window_ended()
}

/// Since W2h ([`crate::play::leave_at_close`]): the scripted run is done
/// and has written its outputs; the window's process exits at this frame's
/// end ([`exit_after_frame`]).
#[cfg(feature = "script-event")]
#[derive(Resource)]
struct ExitAfterFrame;

/// The window's process ends once the scripted run is done (W2h, viewer
/// policy): the run has written and closed its outputs on its thread, the
/// frames being written were joined, and here the frame log and the
/// watch are flushed and the run's close is done as dropping it does (its
/// counts said); then the process exits with success, as the window's
/// loop would after the app's world was cleared (W2g-X: 10.63 s on the
/// two-core machine), leaving that world to the operating system. Not
/// after a render error: that path closes as before.
#[cfg(feature = "script-event")]
fn exit_after_frame(world: &mut World) {
    if !world.contains_resource::<ExitAfterFrame>() || renderer_lost().is_some() {
        return;
    }
    use std::io::Write as _;
    if let Some(mut log) = world.get_resource_mut::<FrameLog>() {
        let _ = log.out.flush();
    }
    if let Some(mut w) = world.get_resource_mut::<PlayWatch>() {
        let _ = w.out.flush();
    }
    if let Some(mut p) = world.remove_resource::<Playing>() {
        p.0.close();
        std::mem::forget(p);
    }
    if let Some(asked) = CLOSE_ASKED.get() {
        eprintln!(
            "play: closing: the window's process exits {:.2} s after the run asked it to close, its world left to the exit (viewer policy; FO4_VIEW_DROP_AT_CLOSE drops it)",
            asked.elapsed().as_secs_f64()
        );
    }
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    std::process::exit(0);
}

/// How a window's loop ended: an error when the drawing stopped for good
/// ([`renderer_lost`]); the run has written its outputs by then.
fn window_ended() -> Result<(), String> {
    match renderer_lost() {
        Some(why) => Err(format!(
            "window: {why}; the window closed and the run wrote its outputs up to there"
        )),
        None => Ok(()),
    }
}

/// The play mode's link to the run, its last title text and what the
/// live world last did to the drawn instances.
#[cfg(feature = "script-event")]
#[derive(Resource)]
struct Playing(crate::play::PlayRun, String, PlayDrawn);

/// The render layer of the HUD's camera and quads (`--play-hud`): the
/// scene's cameras draw layer 0 or their own.
#[cfg(feature = "script-event")]
const HUD_LAYER: usize = 31;

/// `--debug-walk-lines`: the layer and camera that draw the walking
/// world's shapes over the picture (a debug tool, off by default and never
/// in the play preset), after the scene and before the HUD.
#[cfg(feature = "script-event")]
const WALK_LINES_LAYER: usize = 29;

#[cfg(feature = "script-event")]
#[derive(Component)]
struct WalkLinesCamera;

/// The colours of the segments: the world as loaded, and the pieces the
/// run shows or hides (a held door's leaf, a platform).
#[cfg(feature = "script-event")]
const WALK_LINES_LOADED: [f32; 4] = [0.2, 1.0, 0.35, 1.0];
#[cfg(feature = "script-event")]
const WALK_LINES_OTHER: [f32; 4] = [1.0, 0.45, 0.1, 1.0];

/// A line-list mesh of the segments, in Bevy's axes
/// (`crate::coords::game_to_bevy`); one point twice when there is none.
#[cfg(feature = "script-event")]
fn walk_lines_mesh(segments: &[fo4_play::lines::Segment]) -> Mesh {
    let mut pos = Vec::with_capacity(segments.len() * 2);
    let mut col = Vec::with_capacity(segments.len() * 2);
    for sg in segments {
        let c = if sg.loaded {
            WALK_LINES_LOADED
        } else {
            WALK_LINES_OTHER
        };
        for p in [sg.a, sg.b] {
            pos.push(crate::coords::game_to_bevy(p).map(|v| v as f32));
            col.push(c);
        }
    }
    if pos.is_empty() {
        pos = vec![[0.0; 3]; 2];
        col = vec![[0.0; 4]; 2];
    }
    let n = pos.len();
    Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 0.0, 1.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
}

/// `--debug-walk-lines`: a camera of its own on [`WALK_LINES_LAYER`]
/// following the window's (no clear: the lines stand over the picture),
/// and one line mesh made again when the run's thread read new segments
/// (`crate::play::WalkLines`).
#[cfg(feature = "script-event")]
#[allow(clippy::type_complexity)]
fn walk_lines_update(
    playing: Res<Playing>,
    mut shown: Local<(u64, Option<Handle<Mesh>>, bool)>,
    mut commands: Commands,
    fly: Query<(&Transform, &Projection), (With<FlyCamera>, Without<WalkLinesCamera>)>,
    mut cams: Query<(&mut Transform, &mut Projection), With<WalkLinesCamera>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some((ft, fp)) = fly.iter().next() else {
        return;
    };
    match cams.iter_mut().next() {
        Some((mut t, mut p)) => {
            *t = *ft;
            *p = fp.clone();
        }
        // Spawned once (the query sees it from the next frame on).
        None if shown.2 => {}
        None => {
            shown.2 = true;
            commands.spawn((
                Camera3d::default(),
                Camera {
                    order: 50,
                    clear_color: ClearColorConfig::None,
                    ..default()
                },
                fp.clone(),
                *ft,
                Msaa::Off,
                Tonemapping::None,
                DebandDither::Disabled,
                RenderLayers::layer(WALK_LINES_LAYER),
                WalkLinesCamera,
            ));
        }
    }
    let Some(lines) = playing.0.walk_lines() else {
        return;
    };
    if lines.generation == shown.0 {
        return;
    }
    shown.0 = lines.generation;
    let mesh = walk_lines_mesh(&lines.segments);
    match &shown.1 {
        Some(h) => {
            if let Some(mut m) = meshes.get_mut(h) {
                *m = mesh;
            }
        }
        None => {
            let h = meshes.add(mesh);
            let material = materials.add(StandardMaterial {
                base_color: Color::WHITE,
                unlit: true,
                cull_mode: None,
                ..default()
            });
            commands.spawn((
                Mesh3d(h.clone()),
                MeshMaterial3d(material),
                Transform::IDENTITY,
                NoFrustumCulling,
                RenderLayers::layer(WALK_LINES_LAYER),
            ));
            shown.1 = Some(h);
        }
    }
}

/// One quad of the HUD (`crate::hud`): its slot, what it shows and the
/// assets it draws with.
#[cfg(feature = "script-event")]
#[derive(Component)]
struct HudQuad {
    slot: crate::hud::Slot,
    shown: Option<(Option<String>, [u32; 3])>,
    image: Handle<Image>,
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
}

/// A quad `size` window pixels wide and high, centred, facing +Z.
fn hud_mesh(size: [f32; 2]) -> Mesh {
    let [w, h] = [size[0] / 2.0, size[1] / 2.0];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![[-w, -h, 0.0], [w, -h, 0.0], [w, h, 0.0], [-w, h, 0.0]],
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4])
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
    )
    .with_inserted_indices(Indices::U16(vec![0, 1, 2, 0, 2, 3]))
}

/// An sRGB image of a HUD raster, sampled by its nearest texel.
#[cfg(feature = "script-event")]
fn hud_image(r: &crate::hud::Raster) -> Image {
    let mut image = Image::new_uninit(
        Extent3d {
            width: r.size[0],
            height: r.size[1],
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.data = Some(r.rgba.clone());
    image.sampler = ImageSampler::nearest();
    image
}

/// `--play-hud`, at start: the HUD's camera (an orthographic one whose
/// units are window pixels, drawing after the scene with no clear) and one
/// hidden quad per slot.
#[cfg(feature = "script-event")]
fn hud_spawn(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Camera3d::default(),
        Camera {
            order: 100,
            clear_color: ClearColorConfig::None,
            ..default()
        },
        Projection::Orthographic(OrthographicProjection::default_3d()),
        Transform::IDENTITY,
        Msaa::Off,
        Tonemapping::None,
        DebandDither::Disabled,
        RenderLayers::layer(HUD_LAYER),
    ));
    for slot in crate::hud::Slot::ALL {
        let image = images.add(hud_image(&crate::hud::Raster {
            size: [1, 1],
            rgba: vec![0; 4],
        }));
        let mesh = meshes.add(hud_mesh([1.0, 1.0]));
        let material = materials.add(StandardMaterial {
            base_color: Color::WHITE,
            base_color_texture: Some(image.clone()),
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            ..default()
        });
        commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_xyz(0.0, 0.0, -10.0),
            Visibility::Hidden,
            RenderLayers::layer(HUD_LAYER),
            HudQuad {
                slot,
                shown: None,
                image,
                mesh,
                material,
            },
        ));
    }
}

/// The names of the causes that are on, joined (`hud_update`'s log).
#[cfg(feature = "script-event")]
fn status_causes(causes: &[(&str, bool)]) -> String {
    causes
        .iter()
        .filter(|c| c.1)
        .map(|c| c.0)
        .collect::<Vec<_>>()
        .join(", ")
}

/// `--play-hud`, each frame: what the HUD shows (what E would activate
/// when it is a thing E uses, the line being spoken, paused, loading,
/// ending), each slot's image made again only when its text or the
/// window's size changed; the log names the status line's causes each
/// time they change.
#[cfg(feature = "script-event")]
#[allow(clippy::too_many_arguments)]
fn hud_update(
    playing: Res<Playing>,
    person: Option<Res<PersonInput>>,
    mut confirmed: Local<(u64, Option<std::time::Instant>)>,
    mut status: Local<String>,
    mut platform_end: Local<Option<f64>>,
    mut held_kept: Local<Option<crate::hud::HeldKept>>,
    mut held_view: Local<Option<(f64, Option<f64>)>>,
    mut held_said: Local<Option<String>>,
    pending: Option<Res<PendingScene>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut quads: Query<(&mut HudQuad, &mut Transform, &mut Visibility)>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(window) = windows.iter().next() else {
        return;
    };
    let size = [window.width(), window.height()];
    let Playing(p, _, drawn) = &*playing;
    let seen = p.seen().unwrap_or_default();
    // An activation's confirmation shows for a moment once.
    if let Some((n, _)) = &seen.confirm {
        if *n != confirmed.0 {
            *confirmed = (*n, Some(std::time::Instant::now()));
        }
    }
    let confirm = confirmed
        .1
        .filter(|at| at.elapsed().as_secs_f64() < HUD_CONFIRM_SECONDS)
        .and_then(|_| seen.confirm.as_ref().map(|c| c.1.clone()));
    // The play clock standing while nothing is paused: the run is busy
    // (a walking world built, a load) and the viewport says so.
    let stood = drawn
        .clock
        .1
        .is_some_and(|at| at.elapsed().as_secs_f64() > HUD_STOOD_SECONDS);
    let texts = p.spoken_texts();
    // A named platform near the walker, in its space, one of whose parts
    // carries the walker: that part's own motion (viewer policy,
    // `crate::hud::platform_status`).
    let same_space = |k: &fo4_plugin::FormKey| {
        seen.space
            .as_ref()
            .is_some_and(|s| s.object_id == k.object_id && s.plugin.eq_ignore_ascii_case(&k.plugin))
    };
    let near: Vec<crate::hud::PlatformNear> = seen
        .platforms
        .iter()
        .filter(|pl| same_space(&pl.space))
        .map(|pl| crate::hud::PlatformNear {
            boxes: pl.parts.iter().filter_map(|m| m.box_now()).collect(),
            carries: pl.parts.iter().any(|m| m.carries),
            carried_moving: pl.carried_moving,
            carried_starts: pl.carried_starts,
            carried_until: pl.carried_until,
        })
        .collect();
    let (platform, kept) = match seen.feet {
        Some(feet) => crate::hud::platform_status(&near, feet, seen.t, *platform_end),
        None => (None, None),
    };
    *platform_end = kept;
    // The held cue when no platform speaks (`--play-held-cue`, viewer aid).
    let platform = match seen.feet {
        Some(feet) => {
            // The side is said from where the person looked (the view,
            // else the walker's heading) when the hold began.
            let view = person.as_ref().map(|x| x.person.heading).or(seen.heading);
            *held_view = crate::hud::hold_view(*held_view, seen.held.map(|h| h.since), view);
            let view = match *held_view {
                Some((_, Some(h))) => Some(h),
                _ => view,
            };
            // The kind of thing that holds the walker, from its record type
            // and whether its collision moves in this build; with a way to
            // the objective, the side to go round.
            let (cue, keep) = crate::hud::held_line(
                seen.held.map(|h| (h.since, h.top, h.edge)),
                seen.held.and_then(|h| h.toward),
                view,
                feet,
                seen.t,
                held_kept.take(),
                seen.held_kind
                    .and_then(|k| crate::hud::held_kind(k, seen.held_fixed)),
                seen.objective_aim.as_deref(),
                seen.go_round.as_deref(),
            );
            *held_kept = keep;
            platform.or(cue)
        }
        None => platform,
    };
    // The log names each held or platform line the status line draws
    // (measurement only, since the fifty-seventh round: a window replay's
    // drawn line is read from its log as well as from its pictures).
    if *held_said != platform {
        if let Some(l) = &platform {
            println!("play: status held line at {:.3} s of the run: {l}", seen.t);
        }
        *held_said = platform.clone();
    }
    let shown = crate::hud::Shown {
        prompt: seen.prompt.clone().filter(|_| seen.aim_usable),
        confirm,
        subtitle: (!texts.is_empty()).then(|| texts.join(" / ")),
        // The objective, and where to go when the run has waited a while
        // on a place the walker passed (`crate::play::cue_line`).
        // The cue's volume key (after a tab) is for the watch log only.
        objective: match (
            p.objective(),
            seen.cue
                .as_deref()
                .map(|c| c.split('\t').next().unwrap_or(c)),
        ) {
            (Some(o), Some(c)) => Some(format!("{o} - {c}")),
            (o, c) => o.or(c).map(str::to_string),
        },
        paused: person.as_ref().is_some_and(|x| x.person.paused),
        // A load in the space drawn goes on while the walker walks: the
        // line says loading only while the play clock stands for it.
        loading: !matches!(drawn.stood_for, "" | "-") || seen.building || stood,
        ending: person.as_ref().is_some_and(|x| x.person.ended),
        platform,
        objective_aim: seen.objective_aim.clone(),
        standin: seen
            .feet
            .and_then(|f| crate::hud::standin_near(f, seen.heading, &drawn.standins)),
        from: p.play_from_stage(seen.t).map(crate::play::from_words),
        curtain: matches!(
            p.play_from_stage(seen.t),
            Some(crate::play::FromStage::Preparing { .. })
        ),
        debug: p.actor_values_line().map(str::to_string),
    };
    // The log names what holds the status line each time it changes
    // (measurement only: what a person saw as "loading").
    let causes = status_causes(&[
        ("a cell loading", p.loading()),
        ("an upload", drawn.uploading.is_some()),
        ("a cell held for its cast", drawn.held.is_some()),
        ("a scene to spawn", pending.is_some()),
        ("the walker building its walking world", seen.building),
        ("the play clock standing", stood),
        (
            "the window holding the play clock",
            !matches!(drawn.stood_for, "" | "-"),
        ),
        ("the input ended", shown.ending),
        ("paused", shown.paused),
        (
            "a platform moving near the walker",
            shown
                .platform
                .as_deref()
                .is_some_and(|t| t.starts_with("platform moving")),
        ),
        (
            "the walker held against a shape",
            shown
                .platform
                .as_deref()
                .is_some_and(|t| t.starts_with("blocked")),
        ),
        (
            "a platform under the walker about to start",
            shown
                .platform
                .as_deref()
                .is_some_and(|t| t.starts_with("platform starts")),
        ),
        (
            "a platform near the walker ready",
            shown.platform.as_deref() == Some("platform ready"),
        ),
    ]);
    if *status != causes {
        println!(
            "play: viewport status at {:.3} s of the run: {}",
            seen.t,
            if causes.is_empty() {
                "none"
            } else {
                causes.as_str()
            }
        );
        *status = causes;
    }
    let k = crate::hud::scale(size[1]);
    let columns = crate::hud::columns(size[0], k);
    // The objective corner's lines: a wrapped debug line under the
    // objective moves the status line down (W2).
    let corner = shown
        .lines(crate::hud::Slot::Objective, columns)
        .map_or(0, |l| l.len());
    let key = [size[0] as u32, size[1] as u32, corner as u32];
    for (mut q, mut t, mut v) in &mut quads {
        let lines = shown.lines(q.slot, columns);
        let now = Some((lines.as_ref().map(|l| l.join("\n")), key));
        if q.shown == now {
            continue;
        }
        q.shown = now;
        let raster = match (&lines, q.slot) {
            (None, _) => None,
            (Some(_), crate::hud::Slot::Crosshair) => Some(crate::hud::crosshair(5)),
            // One opaque texel stretched over the window, behind the
            // other slots.
            (Some(_), crate::hud::Slot::Curtain) => Some(crate::hud::Raster {
                size: [1, 1],
                rgba: vec![12, 12, 14, 255],
            }),
            (Some(l), crate::hud::Slot::Objective) => crate::hud::lines(l, true),
            (Some(l), _) => crate::hud::lines(l, false),
        };
        let Some(r) = raster else {
            *v = Visibility::Hidden;
            continue;
        };
        let at = crate::hud::place_sized(q.slot, size, k, r.size, corner);
        let _ = images.insert(&q.image, hud_image(&r));
        // The material is prepared again with the new image (its bind
        // group holds the image it was prepared with).
        if let Some(mut m) = materials.get_mut(&q.material) {
            m.base_color_texture = Some(q.image.clone());
        }
        let (quad, z) = match q.slot {
            crate::hud::Slot::Curtain => ([size[0] + 4.0, size[1] + 4.0], -20.0),
            _ => ([r.size[0] as f32 * k, r.size[1] as f32 * k], -10.0),
        };
        let _ = meshes.insert(&q.mesh, hud_mesh(quad));
        t.translation = Vec3::new(at[0], at[1], z);
        *v = Visibility::Visible;
    }
}

/// The live world's generation last applied to the window
/// (`--play-live-world`), and each drawn reference instance's translation
/// as spawned.
#[cfg(feature = "script-event")]
#[derive(Default)]
struct PlayDrawn {
    /// With `--timeline-quiet-markers`: the cast's stand-ins, each place
    /// and display name (`crate::timeline::CastScene::standins`).
    standins: Vec<([f64; 3], String)>,
    /// `--draw-cast-on-platforms`: each actor's place, the height its
    /// feet were last drawn at and, with `--draw-cast-keeps-its-part`, the
    /// part it stood on ([`ride_cast`]).
    feet: std::collections::BTreeMap<
        fo4_plugin::FormKey,
        ([f64; 3], f64, Option<crate::scene::PartKey>),
    >,
    applied: Option<u64>,
    /// `--draw-cast-settles`: the census last printed (actors drawn on the
    /// ground, most units dropped, most raised; [`ride_cast`]).
    settled: (usize, i64, i64, [usize; 4]),
    /// `--draw-cast-keeps-clear`: the actors drawn moved clear of the
    /// walker the frame before, each with its offset, and the run's second
    /// of that frame ([`clear_cast`]).
    cleared: (
        std::collections::BTreeMap<fo4_plugin::FormKey, [f64; 2]>,
        Option<f64>,
    ),
    spawned: std::collections::HashMap<Entity, Vec3>,
    /// The scripted run: frames to wait before a loaded cell's upload is
    /// read (its scene resource arrives through the commands), with the
    /// cell's load.
    uploading: Option<(u32, crate::play::Loaded)>,
    /// The scripted run's frame captures (`--play-shots`).
    shots: PlayShots,
    /// The play clock at the last frame and, while it stands with nothing
    /// paused, since when (the HUD's loading line).
    clock: (f64, Option<std::time::Instant>),
    /// The run's second the drawn cast's clips are posed at this frame
    /// (`--actor-clip-play-clock`, [`crate::clip::cast_second`]).
    cast_second: Option<f64>,
    /// `--timeline-walk` ([`walk_cast`]): the drawn cast's walks by actor,
    /// the run's second each walk was first drawn at (by actor and the
    /// move's second; kept across casts), and the actors drawn walking the
    /// frame before.
    walks: std::collections::BTreeMap<fo4_plugin::FormKey, crate::timeline::DrawnWalk>,
    walk_starts: std::collections::BTreeMap<(fo4_plugin::FormKey, u64), f64>,
    walking: std::collections::BTreeSet<fo4_plugin::FormKey>,
    /// With `--draw-cast-walk-ground`: where each walking actor stood on
    /// its way the frame before, the ground the play thread is asked for.
    walk_asks: std::collections::BTreeMap<fo4_plugin::FormKey, [f64; 3]>,
    /// `--draw-cast-walk-ground`, as the drawn cast was built.
    walk_ground: bool,
    /// The drawn cell's entities (and its cast's, when it leaves with
    /// it) a loaded cell replaces: drawn until the new cell's are spawned
    /// ([`spawn_window_scene`]), so the old view stays meanwhile.
    old: Vec<Entity>,
    /// A loaded cell of another space held back until its cast is built
    /// or [`CAST_REVEAL_WAIT`] passes (viewer policy): its scene, its
    /// load, since when, and whether the cast came.
    held: Option<(PendingScene, crate::play::Loaded, std::time::Instant, bool)>,
    /// The entities of the cell before a load of another space, kept
    /// drawn after the new cell spawns until the walker stands in that
    /// cell (`spawn_window_scene` moves them here from `old`;
    /// [`play_scripted`] despawns them), with the loaded cell and since
    /// when (the load's return, then the new cell's spawn): the walker's new feet reach the window only once the run goes
    /// on, so until then the camera stands at the old eye.
    leaving: Vec<Entity>,
    leaving_for: Option<(fo4_plugin::FormKey, std::time::Instant)>,
    /// The walker's space when the window last drew the walker's own cell
    /// (nothing loading, uploading or held, the walker building nothing):
    /// a load of a cell in that space does not stand the play clock
    /// ([`drawing_holds`]).
    drawn_space: Option<fo4_plugin::FormKey>,
    /// Why the window stood the play clock this frame, for the frame log
    /// (measurement only): `-` when it did not.
    stood_for: &'static str,
}

/// Whether the window stands the play clock this frame for its drawing
/// (viewer policy; the run's outcome does not depend on it): a cell of
/// another space is held back for its cast, or the walker's space is not
/// the space the window last drew the walker's cell in (a door into
/// another space, the start). A load, upload or spawn of a cell in the
/// space drawn goes on while the walker walks, the cells drawn before it
/// standing in the picture meanwhile.
#[cfg(feature = "script-event")]
fn drawing_holds(
    walker_space: Option<&fo4_plugin::FormKey>,
    drawn_space: Option<&fo4_plugin::FormKey>,
    held: bool,
) -> bool {
    held || walker_space.is_none() || walker_space != drawn_space
}

/// Wall seconds the cell before a load of another space stays drawn
/// after the new one spawns at most, waiting for the walker to stand in
/// the new cell (viewer policy).
#[cfg(feature = "script-event")]
const LEAVING_MAX: f64 = 2.0;

/// Whether the cell before a load of another space goes: the walker
/// stands in the loaded cell (`walker`), or it waited [`LEAVING_MAX`]
/// wall seconds.
#[cfg(feature = "script-event")]
fn leaving_done(
    walker: Option<&fo4_plugin::FormKey>,
    loaded: &fo4_plugin::FormKey,
    waited: f64,
) -> bool {
    walker == Some(loaded) || waited >= LEAVING_MAX
}

/// Wall seconds a loaded cell of another space waits for its cast before
/// it is drawn without it (viewer policy: geometry and cast revealed
/// together when the cast is that close).
#[cfg(feature = "script-event")]
const CAST_REVEAL_WAIT: f64 = 1.5;

/// Seconds an activation's confirmation stays in the prompt's place, and
/// the wall seconds the play clock may stand before the viewport says
/// loading (viewer policy).
#[cfg(feature = "script-event")]
const HUD_CONFIRM_SECONDS: f64 = 1.5;
#[cfg(feature = "script-event")]
const HUD_STOOD_SECONDS: f64 = 0.5;

/// `--play-shots`: the next multiple of the shot period, and the frame
/// asked for (at which second, where the walker stood) until it arrives.
#[cfg(feature = "script-event")]
#[derive(Default)]
struct PlayShots {
    next: f64,
    asked: Option<(f64, crate::play::Seen)>,
    captured: Arc<Mutex<Option<Image>>>,
    written: u32,
    /// The frame at the run's end was asked for.
    last: bool,
    /// The frames being encoded and written on their own threads.
    writing: Vec<std::thread::JoinHandle<()>>,
    /// `FO4_VIEW_HOLD_SHOTS=SECONDS` (measurement only): while the scene
    /// is not ready (a load, its cast, its upload) a frame every SECONDS
    /// of wall time, named by the run's second and a count
    /// (`tSECONDS-hNNN.jpg`): what the viewport shows while the clock
    /// stands. The name of the frame asked, the last asked, the count.
    hold_name: Option<String>,
    hold_last: Option<std::time::Instant>,
    hold_n: u32,
    /// With `FO4_VIEW_HOLD_SHOTS`: frames are written that way too until
    /// this second of the run, one second past the end of each load (what
    /// the viewport shows as the new space starts), and whether a load
    /// ended this frame.
    after_until: f64,
    after_load: bool,
}

/// `FO4_VIEW_HOLD_SHOTS`: wall seconds between frames written while the
/// scripted window's scene is not ready (measurement only; unset, none).
#[cfg(feature = "script-event")]
fn hold_shot_every() -> Option<f64> {
    std::env::var("FO4_VIEW_HOLD_SHOTS")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0.0)
}

/// With `--play-live-world`, when the live world changed (and once the
/// scene is spawned): the walking world mirrors it, and each drawn instance
/// of a reference it knows is hidden where the reference is absent and
/// moved by the reference's move where it was moved.
#[cfg(feature = "script-event")]
fn play_live<F: bevy::ecs::query::QueryFilter>(
    p: &crate::play::PlayRun,
    drawn: &mut PlayDrawn,
    walk: Option<&mut Walk>,
    instances: &mut Query<(Entity, &MeshTag, &mut Visibility, &mut Transform), F>,
) {
    let Some((live, _)) = &p.live else { return };
    if drawn.applied == Some(p.generation) || instances.is_empty() {
        return;
    }
    if let Some(w) = walk {
        if let Err(e) = live.mirror_into(&mut w.space) {
            eprintln!("play: the live world's collision: {e}");
        }
    }
    let (mut hidden, mut moved) = (0usize, 0usize);
    for (e, tag, mut vis, mut t) in instances.iter_mut() {
        let Some(d) = p.decision(tag.value) else {
            continue;
        };
        let base = *drawn.spawned.entry(e).or_insert(t.translation);
        match d {
            fo4_play::live::Decision::Absent => {
                *vis = Visibility::Hidden;
                hidden += 1;
            }
            fo4_play::live::Decision::Present(v) => {
                *vis = Visibility::Inherited;
                let b = crate::coords::game_to_bevy(v);
                t.translation = base + Vec3::new(b[0] as f32, b[1] as f32, b[2] as f32);
                moved += usize::from(v != [0.0; 3]);
            }
        }
    }
    println!(
        "play: live world generation {} drawn: {hidden} instances hidden, {moved} moved",
        p.generation
    );
    drawn.applied = Some(p.generation);
}

/// Each frame of the scripted play window with `--draw-cast-on-platforms`
/// (`play_cast_stands_on_platform_v1`): each actor of the cast is drawn
/// with its feet on the named platforms' part under its place, from where
/// they were drawn the frame before ([`crate::scene::stand_on_platform_part`]),
/// else at its place; a change of place starts from the place again. With
/// `--draw-cast-keeps-its-part` (`play_cast_keeps_its_part_v1`) an actor
/// rides the part it stood on the frame before while that part is under it
/// ([`crate::scene::stand_on_platform_part`]).
#[cfg(feature = "script-event")]
fn ride_cast<F: bevy::ecs::query::QueryFilter>(
    seen: &crate::play::Seen,
    feet: &mut std::collections::BTreeMap<
        fo4_plugin::FormKey,
        ([f64; 3], f64, Option<crate::scene::PartKey>),
    >,
    census: &mut (usize, i64, i64, [usize; 4]),
    casts: &mut Query<(Entity, &CastEntity, &mut Transform), F>,
) {
    let reach = fo4_walk::Params::PROVISIONAL.height;
    // Each actor's height, and whether it waits undrawn for its ground.
    let mut now: std::collections::BTreeMap<fo4_plugin::FormKey, (f64, bool)> =
        std::collections::BTreeMap::new();
    // `--draw-cast-settles` (`play_cast_settles_on_ground_v1`): an actor
    // no platform's part holds stands on the ground the play thread found
    // under its place (`crate::scene::settle_z`).
    let mut settled: std::collections::BTreeMap<fo4_plugin::FormKey, f64> =
        std::collections::BTreeMap::new();
    // The others asked about, each by why it stays (see `why`; 4 on a
    // platform's part).
    let mut stays: Vec<u8> = Vec::new();
    for (_, c, mut t) in casts.iter_mut() {
        let Some((k, place)) = &c.place else {
            continue;
        };
        if !c.ride && !c.settle {
            continue;
        }
        let (z, waits) = *now.entry(k.clone()).or_insert_with(|| {
            let answered = seen.ground.get(k).is_some_and(|(q, _)| q == place);
            let ground = || {
                c.settle
                    .then(|| seen.ground.get(k))
                    .flatten()
                    .filter(|(q, _)| q == place)
                    .and_then(|(_, hit)| crate::scene::settle_z(*place, *hit))
            };
            // Why an actor asked about stays at its place: 1 not answered
            // yet, 2 nothing under it, 3 ground out of reach or too steep.
            let why = || match seen.ground.get(k).filter(|(q, _)| q == place) {
                None => 1,
                Some((_, None)) => 2,
                Some(_) => 3,
            };
            if !c.ride {
                let g = ground();
                if g.is_none() && c.settle {
                    stays.push(why());
                }
                let z = g.unwrap_or(place[2]);
                if c.settle {
                    settled.insert(k.clone(), z - place[2]);
                }
                return (z, c.settle && !answered);
            }
            let (was, kept) = match feet.get(k) {
                Some((p, z, part)) if p == place => (*z, part.clone()),
                _ => (place[2], None),
            };
            let stood = crate::scene::stand_on_platform_part(
                &seen.platforms,
                c.space.as_ref(),
                *place,
                was,
                reach,
                kept.as_ref().filter(|_| c.keep),
            );
            let z = stood.as_ref().map_or(place[2], |s| s.0);
            let part_now = stood.as_ref().map(|s| &s.1);
            let part_was = feet.get(k).and_then(|f| f.2.as_ref());
            if part_now != part_was {
                // Which part an actor stands on, and the parts under its
                // place then, each with its top (a report of the play
                // window's reading; nothing changes).
                let under = crate::scene::parts_under(&seen.platforms, c.space.as_ref(), *place);
                println!(
                    "play: cast {} part {} at {:.3} s of the run (feet {:.1}, from {:.1}, place {:.1}); under its place: {}",
                    fo4_scene::timeline::key_text(k),
                    part_now.map_or("none".to_string(), |(r, i)| format!(
                        "{}#{i}",
                        fo4_scene::timeline::key_text(r)
                    )),
                    seen.t,
                    z,
                    was,
                    place[2],
                    under
                );
            }
            let boarded = (z - place[2]).abs() > 1e-6 && (was - place[2]).abs() <= 1e-6;
            if boarded {
                println!(
                    "play: cast {} stands on a named platform's part {:.1} units from its place at {:.3} s of the run (play_cast_stands_on_platform_v1)",
                    fo4_scene::timeline::key_text(k),
                    z - place[2],
                    seen.t
                );
            }
            let on_part = stood.is_some();
            feet.insert(k.clone(), (*place, z, stood.map(|s| s.1)));
            // Not one a platform's part holds (the ride down).
            if !on_part && c.settle {
                if let Some(g) = ground() {
                    settled.insert(k.clone(), g - place[2]);
                    return (g, false);
                }
                stays.push(why());
                return (z, !answered);
            } else if c.settle {
                stays.push(4);
            }
            (z, false)
        });
        let dz = (z - place[2]) as f32;
        // Game +Z is Bevy +Y (`coords`).
        let want = c.base + Vec3::new(0.0, dz, 0.0);
        if t.translation.y != want.y {
            t.translation.y = want.y;
        }
        // Not drawn while its ground is not answered yet, for a while.
        let scale = if waits && c.born.elapsed().as_secs_f64() < CAST_SETTLE_WAIT {
            Vec3::ZERO
        } else {
            c.scale
        };
        if t.scale != scale {
            t.scale = scale;
        }
    }
    // The census, at each change: actors drawn off their place's height,
    // the most dropped and the most raised (whole units).
    let moved: Vec<f64> = settled
        .values()
        .copied()
        .filter(|d| d.abs() >= 0.5)
        .collect();
    let count = |w: u8| stays.iter().filter(|x| **x == w).count();
    let line = (
        moved.len(),
        moved.iter().fold(0.0f64, |m, d| m.max(-d)).round() as i64,
        moved.iter().fold(0.0f64, |m, d| m.max(*d)).round() as i64,
        [count(1), count(2), count(3), count(4)],
    );
    if !(settled.is_empty() && stays.is_empty()) && line != *census {
        // Which actor dropped most (a report: who the census's drop is).
        let most = settled
            .iter()
            .filter(|(_, d)| **d <= -0.5)
            .min_by(|a, b| a.1.total_cmp(b.1))
            .map_or("-".to_string(), |(k, _)| fo4_scene::timeline::key_text(k));
        println!(
            "play: settled: {} actors, max drop {} ({most}), max rise {}; kept at their place: {} not answered yet, {} with nothing under them, {} with ground out of reach or too steep, {} on a platform's part; at {:.3} s of the run (play_cast_settles_on_ground_v1)",
            line.0, line.1, line.2, line.3[0], line.3[1], line.3[2], line.3[3], seen.t
        );
        *census = line;
    }
}

/// How near (game units on the ground) the point the play thread answered
/// a walking actor's ground for must lie to where it stands now for that
/// ground to be read (`--draw-cast-walk-ground`; a viewer's policy: the
/// answer comes a slice late).
#[cfg(feature = "script-event")]
const WALK_GROUND_NEAR: f64 = 64.0;

/// Each frame of the scripted play window with `--timeline-walk`
/// (`timeline_move_walks_navmesh_v1`): each actor of the drawn cast with a
/// walk ([`PlayDrawn::walks`]) is drawn at its place on the way at the
/// run's `second` counted from the second the walk was first drawn (the
/// move's second, or later when the cast carrying it was drawn later:
/// the whole way is walked), turned about its place from the facing the
/// cast gave it to its way's (`timeline_actor_faces_way_v1`), its feet at
/// the way's height or with `ground` (`--draw-cast-walk-ground`,
/// `play_cast_walk_on_ground_v1`) on the walking world's ground the play
/// thread found near there; once arrived it stands as the cast built it.
/// While it walks this replaces what the platforms', settling and
/// keep-clear readings gave it.
#[cfg(feature = "script-event")]
fn walk_cast<F: bevy::ecs::query::QueryFilter>(
    seen: &crate::play::Seen,
    drawn: &mut PlayDrawn,
    second: f64,
    ground: bool,
    casts: &mut Query<(Entity, &CastEntity, &mut Transform), F>,
) {
    use std::collections::{BTreeMap, BTreeSet};
    let mut now: BTreeSet<fo4_plugin::FormKey> = BTreeSet::new();
    let mut asks: BTreeMap<fo4_plugin::FormKey, [f64; 3]> = BTreeMap::new();
    let mut per: BTreeMap<fo4_plugin::FormKey, Option<([f64; 3], f64)>> = BTreeMap::new();
    let PlayDrawn {
        walks,
        walk_starts,
        walking,
        ..
    } = &mut *drawn;
    for (_, c, mut t) in casts.iter_mut() {
        let Some((k, place)) = &c.place else {
            continue;
        };
        let Some(w) = walks.get(k) else {
            continue;
        };
        if (0..3).any(|i| (w.walk.place[i] - place[i]).abs() > 1e-6) {
            continue;
        }
        let pose = per.entry(k.clone()).or_insert_with(|| {
            let walk = &w.walk.walk;
            let first = walk_starts.contains_key(&(k.clone(), walk.start.to_bits()));
            let start = *walk_starts
                .entry((k.clone(), walk.start.to_bits()))
                .or_insert(second.max(walk.start));
            let at = walk.at(walk.start + (second - start));
            if at.arrived {
                return None;
            }
            if !first {
                println!(
                    "play: cast walk {} from {:.3} s of the run (its move at {:.3} s): {:.0} units at {} a second, {:.1} s ({})",
                    fo4_scene::timeline::key_text(k),
                    start,
                    walk.start,
                    walk.length,
                    walk.speed,
                    walk.seconds(),
                    fo4_scene::hypotheses::TIMELINE_MOVE_WALKS
                );
            }
            let mut p = at.pos;
            if ground {
                asks.insert(k.clone(), at.pos);
                if let Some((q, hit)) = seen.ground.get(k) {
                    if (q[0] - p[0]).hypot(q[1] - p[1]) <= WALK_GROUND_NEAR {
                        if let Some(z) = crate::scene::settle_z(*q, *hit) {
                            p[2] += z - q[2];
                        }
                    }
                }
            }
            let turn = match (w.walk.faces_way, at.heading) {
                (true, Some(h)) => f64::from(h) - f64::from(w.heading),
                _ => 0.0,
            };
            Some((p, turn))
        });
        match *pose {
            Some((p, turn)) => {
                now.insert(k.clone());
                let (at, r) = crate::scene::walk_transform(*place, c.base, c.rotation, p, turn);
                if t.translation != at {
                    t.translation = at;
                }
                if t.rotation != r {
                    t.rotation = r;
                }
                // Drawn while it walks, whatever the settling's wait.
                if t.scale != c.scale {
                    t.scale = c.scale;
                }
            }
            None => {
                if walking.contains(k) {
                    t.translation = c.base;
                    t.rotation = c.rotation;
                }
                // Hidden at its spawn (`spawn_cast`): shown, unless the
                // settling decides its drawing.
                if !(c.ride || c.settle) && t.scale != c.scale {
                    t.scale = c.scale;
                }
            }
        }
    }
    for k in walking.iter().filter(|k| !now.contains(*k)) {
        println!(
            "play: cast walk {} arrived at {second:.3} s of the run",
            fo4_scene::timeline::key_text(k)
        );
    }
    *walking = now;
    drawn.walk_asks = asks;
}

/// Each frame of the scripted play window with `--draw-cast-keeps-clear`
/// (`play_cast_kept_clear_of_walker_v1`): each actor of the cast is drawn
/// moved horizontally so that its drawn body at the eye's height
/// ([`crate::scene::cast_clear_circle`]) stays out of the eye's reach, eased
/// from the frame before ([`crate::scene::ease_cast_clear`]: carried round
/// the eye, never through it), over whatever height `ride_cast` gave it.
/// `cleared` holds the actors moved the frame before with their offsets and
/// that frame's second, for one log line each time an actor starts being
/// moved.
#[cfg(feature = "script-event")]
fn clear_cast<F: bevy::ecs::query::QueryFilter>(
    seen: &crate::play::Seen,
    cleared: &mut (
        std::collections::BTreeMap<fo4_plugin::FormKey, [f64; 2]>,
        Option<f64>,
    ),
    casts: &mut Query<(Entity, &CastEntity, &mut Transform), F>,
) {
    let dt = cleared.1.map_or(0.0, |t| (seen.t - t).clamp(0.0, 0.25));
    let eye = seen
        .feet
        .map(|f| [f[0], f[1], f[2] + fo4_walk::Params::PROVISIONAL.eye_height]);
    let mut now: std::collections::BTreeMap<fo4_plugin::FormKey, [f64; 2]> =
        std::collections::BTreeMap::new();
    for (_, c, mut t) in casts.iter_mut() {
        let (Some((k, place)), true) = (&c.place, c.clear) else {
            continue;
        };
        let o = match now.get(k) {
            Some(o) => *o,
            None => {
                let shown = cleared.0.get(k).copied().unwrap_or([0.0; 2]);
                // Its feet's height as `ride_cast` drew them (game +Z is
                // Bevy +Y).
                let dz = f64::from(t.translation.y - c.base.y);
                let circle =
                    eye.and_then(|e| crate::scene::cast_clear_circle(*place, dz, &c.body, e));
                let o = match eye {
                    Some(e) => crate::scene::ease_cast_clear(shown, circle, [e[0], e[1]], dt),
                    None => [0.0; 2],
                };
                let moved = o[0].hypot(o[1]);
                if moved >= 0.05 && !cleared.0.contains_key(k) {
                    // Its body at the eye's height: the circle's radius and
                    // how far its centre lies from the place.
                    let (r, off) = circle.map_or((0.0, 0.0), |(c, r)| {
                        (r, (c[0] - place[0]).hypot(c[1] - place[1]))
                    });
                    println!(
                        "play: cast {} kept clear of the walker: drawn {:.1} units from its place at {:.3} s of the run (its body at the eye's height {:.1} units round, {:.1} from its place; play_cast_kept_clear_of_walker_v1)",
                        fo4_scene::timeline::key_text(k),
                        moved,
                        seen.t,
                        r,
                        off
                    );
                }
                now.insert(k.clone(), o);
                o
            }
        };
        // Game +X is Bevy +X, game +Y is Bevy -Z (`coords`).
        let (x, z) = (c.base.x + o[0] as f32, c.base.z - o[1] as f32);
        if t.translation.x != x || t.translation.z != z {
            t.translation.x = x;
            t.translation.z = z;
        }
    }
    now.retain(|_, o| o[0].hypot(o[1]) >= 0.05);
    *cleared = (now, Some(seen.t));
}

/// `FO4_VIEW_PLAY_WATCH=FILE` (measurement only, off by default): the
/// scripted play window writes, at each change, where each actor of the
/// drawn cast is drawn and whether it is in the cast, and the state of each
/// door the walker's held doors' reading holds within
/// [`WATCH_DOOR_REACH`] of the walker, each line with the play clock and
/// the walker's feet (spec/play.md, Watching the actors at a shut door);
/// and every [`WATCH_SAMPLE_SECONDS`] of the play clock, and with each door
/// change, a sample: the walker's feet and where the [`WATCH_NEAR`] actors
/// of the drawn cast nearest it are drawn, moved or not.
#[cfg(feature = "script-event")]
#[derive(Resource)]
struct PlayWatch {
    out: std::io::BufWriter<std::fs::File>,
    actors: std::collections::BTreeMap<fo4_plugin::FormKey, [f64; 3]>,
    doors: std::collections::BTreeMap<fo4_plugin::FormKey, Option<bool>>,
    feet: Option<[f64; 3]>,
    /// The play clock's second of the next sample.
    sample: f64,
    /// The prompt, the aim's label and the confirmation last written.
    prompt: Option<WatchedPrompt>,
    /// The viewport's where-to-go cue at the last change.
    cue: Option<Option<String>>,
    /// The objective aid at the last change (`--play-objective-aim`).
    aim: Option<Option<String>>,
}

/// What [`PlayWatch`] compares for its prompt lines: the prompt, the aim's
/// label and the last confirmation.
#[cfg(feature = "script-event")]
type WatchedPrompt = (Option<String>, Option<String>, Option<(u64, String)>);

/// Units from the walker within which [`PlayWatch`] writes the held doors.
#[cfg(feature = "script-event")]
const WATCH_DOOR_REACH: f64 = 2048.0;
/// An actor drawn this many units from where it was last written is
/// written again; the walker, when a line is written or it moved this far.
#[cfg(feature = "script-event")]
const WATCH_MOVE: f64 = 8.0;
/// Seconds of the play clock between two samples of [`PlayWatch`].
#[cfg(feature = "script-event")]
const WATCH_SAMPLE_SECONDS: f64 = 1.0;
/// How many of the drawn cast's actors nearest the walker a sample writes.
#[cfg(feature = "script-event")]
const WATCH_NEAR: usize = 8;

#[cfg(feature = "script-event")]
impl PlayWatch {
    /// The log the environment names, its header written; `None` without
    /// `FO4_VIEW_PLAY_WATCH`.
    fn from_env() -> Option<Self> {
        let path = std::env::var_os("FO4_VIEW_PLAY_WATCH")?;
        match std::fs::File::create(&path) {
            Ok(f) => {
                let mut out = std::io::BufWriter::new(f);
                use std::io::Write as _;
                let _ = writeln!(
                    out,
                    "# fo4-view play watch (measurement only): KIND\tRUN_SECONDS\tWHAT\t...\n# walker\tT\tX\tY\tZ\n# actor\tT\tREF\tdrawn|gone\tX\tY\tZ\tDISTANCE_TO_WALKER\n# door\tT\tREF\tclosed|open|not-held\tX\tY\tZ\tDISTANCE_TO_WALKER (X Y Z: its first drawn shape's place, - when not drawn)\n# sample\tT\tX\tY\tZ (the walker's feet; every {WATCH_SAMPLE_SECONDS} s of the play clock and at each door line, moved or not)\n# near\tT\tREF\tX\tY\tZ\tDISTANCE_TO_WALKER (after a sample: the {WATCH_NEAR} actors of the drawn cast nearest the walker, moved or not)\n# prompt\tT\tPROMPT|-\tAIM|-\tCONFIRM|- (at each change: the E prompt as the viewport shows it, what the activation key meets, the last activation's confirmation)"
                );
                Some(PlayWatch {
                    out,
                    actors: std::collections::BTreeMap::new(),
                    doors: std::collections::BTreeMap::new(),
                    feet: None,
                    sample: 0.0,
                    prompt: None,
                    cue: None,
                    aim: None,
                })
            }
            Err(e) => {
                eprintln!("play: FO4_VIEW_PLAY_WATCH: {e}");
                None
            }
        }
    }
}

/// Each frame of the scripted play window with [`PlayWatch`]: the changes
/// since the last frame written.
#[cfg(feature = "script-event")]
fn watch_play<F: bevy::ecs::query::QueryFilter>(
    seen: &crate::play::Seen,
    watch: &mut PlayWatch,
    casts: &Query<(Entity, &CastEntity, &mut Transform), F>,
    doors: Option<&PlayDoors>,
) {
    use std::io::Write as _;
    let t = seen.t;
    let feet = seen.feet;
    let dist = |p: [f64; 3]| -> Option<f64> {
        feet.map(|f| (0..3).map(|i| (p[i] - f[i]).powi(2)).sum::<f64>().sqrt())
    };
    let far = |p: [f64; 3]| -> String { dist(p).map_or("-".to_string(), |d| format!("{d:.1}")) };
    let mut lines: Vec<String> = Vec::new();
    let mut door_lines = false;
    // Where each actor of the cast is drawn: its place, raised by what
    // its draws were moved by (`ride_cast`).
    let mut now: std::collections::BTreeMap<fo4_plugin::FormKey, [f64; 3]> =
        std::collections::BTreeMap::new();
    for (_, c, tr) in casts.iter() {
        let Some((k, place)) = &c.place else {
            continue;
        };
        now.entry(k.clone()).or_insert_with(|| {
            let d = tr.translation - c.base;
            // Bevy (x, y, z) is game (x, -z, y) (`coords`).
            [
                place[0] + f64::from(d.x),
                place[1] - f64::from(d.z),
                place[2] + f64::from(d.y),
            ]
        });
    }
    for (k, p) in &now {
        let moved = watch.actors.get(k).is_none_or(|q| {
            (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>().sqrt() >= WATCH_MOVE
        });
        if moved {
            lines.push(format!(
                "actor\t{t:.3}\t{}\tdrawn\t{:.1}\t{:.1}\t{:.1}\t{}",
                fo4_scene::timeline::key_text(k),
                p[0],
                p[1],
                p[2],
                far(*p)
            ));
            watch.actors.insert(k.clone(), *p);
        }
    }
    let gone: Vec<fo4_plugin::FormKey> = watch
        .actors
        .keys()
        .filter(|k| !now.contains_key(*k))
        .cloned()
        .collect();
    for k in gone {
        if let Some(p) = watch.actors.remove(&k) {
            lines.push(format!(
                "actor\t{t:.3}\t{}\tgone\t{:.1}\t{:.1}\t{:.1}\t{}",
                fo4_scene::timeline::key_text(&k),
                p[0],
                p[1],
                p[2],
                far(p)
            ));
        }
    }
    // The held doors near the walker: closed while their box stands.
    let mut at: std::collections::BTreeMap<&fo4_plugin::FormKey, [f64; 3]> =
        std::collections::BTreeMap::new();
    for (_, d) in doors.map_or(&[][..], |d| &d.drawn[..]) {
        at.entry(&d.reference).or_insert(d.closed.translation);
    }
    for (k, held) in &seen.doors {
        let p = at.get(k).copied();
        if p.and_then(dist).is_some_and(|d| d > WATCH_DOOR_REACH) {
            continue;
        }
        let state = Some(*held);
        if watch.doors.get(k) == Some(&state) {
            continue;
        }
        watch.doors.insert(k.clone(), state);
        let (x, d) = match p {
            Some(p) => (format!("{:.1}\t{:.1}\t{:.1}", p[0], p[1], p[2]), far(p)),
            None => ("-\t-\t-".to_string(), "-".to_string()),
        };
        door_lines = true;
        lines.push(format!(
            "door\t{t:.3}\t{}\t{}\t{x}\t{d}",
            fo4_scene::timeline::key_text(k),
            if *held { "closed" } else { "open" }
        ));
    }
    let left: Vec<fo4_plugin::FormKey> = watch
        .doors
        .keys()
        .filter(|k| !seen.doors.contains_key(*k))
        .cloned()
        .collect();
    for k in left {
        watch.doors.remove(&k);
        door_lines = true;
        lines.push(format!(
            "door\t{t:.3}\t{}\tnot-held\t-\t-\t-\t-",
            fo4_scene::timeline::key_text(&k)
        ));
    }
    let walked = match (feet, watch.feet) {
        (Some(f), Some(w)) => {
            (0..3).map(|i| (f[i] - w[i]).powi(2)).sum::<f64>().sqrt() >= WATCH_MOVE
        }
        (Some(_), None) => true,
        _ => false,
    };
    if let (Some(f), true) = (feet, walked || !lines.is_empty()) {
        let _ = writeln!(
            watch.out,
            "walker\t{t:.3}\t{:.1}\t{:.1}\t{:.1}",
            f[0], f[1], f[2]
        );
        watch.feet = Some(f);
    }
    // The E prompt and what the key meets, at each change.
    let prompt = (
        seen.prompt.clone().filter(|_| seen.aim_usable),
        seen.aim.clone(),
        seen.confirm.clone(),
    );
    if watch.prompt.as_ref() != Some(&prompt) {
        lines.push(format!(
            "prompt\t{t:.3}\t{}\t{}\t{}",
            prompt.0.as_deref().unwrap_or("-"),
            prompt.1.as_deref().unwrap_or("-"),
            prompt.2.as_ref().map_or("-", |c| c.1.as_str())
        ));
        watch.prompt = Some(prompt);
    }
    if watch.cue.as_ref() != Some(&seen.cue) {
        lines.push(format!(
            "cue\t{t:.3}\t{}",
            seen.cue.as_deref().unwrap_or("-")
        ));
        watch.cue = Some(seen.cue.clone());
    }
    if watch.aim.as_ref() != Some(&seen.objective_aim) {
        lines.push(format!(
            "aim\t{t:.3}\t{}",
            seen.objective_aim.as_deref().unwrap_or("-")
        ));
        watch.aim = Some(seen.objective_aim.clone());
    }
    let mut wrote = !lines.is_empty() || walked;
    for l in lines {
        let _ = writeln!(watch.out, "{l}");
    }
    // A sample: the walker and the actors nearest it, moved or not, so a
    // reader tells one that stood from one not written.
    if let (Some(f), true) = (feet, t >= watch.sample || door_lines) {
        if t >= watch.sample {
            watch.sample = ((t / WATCH_SAMPLE_SECONDS).floor() + 1.0) * WATCH_SAMPLE_SECONDS;
        }
        let _ = writeln!(
            watch.out,
            "sample\t{t:.3}\t{:.1}\t{:.1}\t{:.1}",
            f[0], f[1], f[2]
        );
        let mut near: Vec<(f64, &fo4_plugin::FormKey, [f64; 3])> = now
            .iter()
            .filter_map(|(k, p)| dist(*p).map(|d| (d, k, *p)))
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(b.1)));
        for (d, k, p) in near.into_iter().take(WATCH_NEAR) {
            let _ = writeln!(
                watch.out,
                "near\t{t:.3}\t{}\t{:.1}\t{:.1}\t{:.1}\t{d:.1}",
                fo4_scene::timeline::key_text(k),
                p[0],
                p[1],
                p[2]
            );
        }
        wrote = true;
    }
    // The window may end by the process's exit: nothing waits in memory.
    if wrote {
        let _ = watch.out.flush();
    }
}

/// The drawn instances of the named platforms' models in the scripted play
/// window (`--play-input` with `--play-elevator`), and whether what they
/// follow was reported.
#[cfg(feature = "script-event")]
#[derive(Resource)]
struct PlayPlatforms {
    drawn: Vec<(Entity, crate::scene::PlatformInstance)>,
    reported: bool,
    /// The platforms traced this frame (`FO4_VIEW_PLATFORM_TRACE`).
    traced: Vec<(fo4_plugin::FormKey, usize)>,
}

/// `FO4_VIEW_PLATFORM_TRACE=FROM,TO` (measurement only): the run seconds
/// whose frames [`follow_platforms`] reports.
#[cfg(feature = "script-event")]
fn platform_trace() -> Option<(f64, f64)> {
    static TRACE: std::sync::OnceLock<Option<(f64, f64)>> = std::sync::OnceLock::new();
    *TRACE.get_or_init(|| {
        let v = std::env::var("FO4_VIEW_PLATFORM_TRACE").ok()?;
        let (a, b) = v.split_once(',')?;
        Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
    })
}

/// The drawn instances of the held doors' models in the scripted play
/// window (`--draw-held-doors`), and the state each door was last drawn in.
#[cfg(feature = "script-event")]
#[derive(Resource)]
struct PlayDoors {
    drawn: Vec<(Entity, crate::scene::DoorInstance)>,
    shown: std::collections::BTreeMap<fo4_plugin::FormKey, Option<bool>>,
    /// `--play-door-skin-posed` (`play_door_skin_posed_v1`): the doors'
    /// skinned draws, their mesh skinned again at rest or posed open as
    /// the held doors' reading turns.
    skins: Vec<DoorSkinTarget>,
}

/// A held door's skinned draw the scripted play window poses
/// (`play_door_skin_posed_v1`): its door, the mesh it draws with that
/// mesh's data at rest and posed open, and whether it is drawn open now.
#[cfg(feature = "script-event")]
struct DoorSkinTarget {
    reference: fo4_plugin::FormKey,
    handle: Handle<Mesh>,
    rest: GpuMesh,
    open_positions: Vec<[f32; 3]>,
    open_normals: Option<Vec<[f32; 3]>>,
    open: bool,
}

/// What the scripted play window's drawn doors, leaves, skins and terrain
/// read and write, for [`play_scripted`].
#[cfg(feature = "script-event")]
type FollowParams<'w> = (
    Option<ResMut<'w, PlayDoors>>,
    Option<ResMut<'w, PlayLeaves>>,
    Option<ResMut<'w, PlaySkins>>,
    ResMut<'w, Assets<Mesh>>,
    Option<ResMut<'w, PlayTerrain>>,
);

/// A terrain draw of the scripted play window with
/// `--draw-ride-cuts-terrain` (`play_ride_terrain_cut_v1`): its entity, its
/// mesh and that mesh's data as converted, and whether it is drawn cut now.
#[cfg(feature = "script-event")]
struct TerrainTarget {
    entity: Entity,
    handle: Handle<Mesh>,
    mesh: GpuMesh,
    cut: bool,
}

/// The scripted play window's terrain draws (`--draw-ride-cuts-terrain`)
/// and the cut box they were last drawn under.
#[cfg(feature = "script-event")]
#[derive(Resource)]
struct PlayTerrain {
    drawn: Vec<TerrainTarget>,
    cut: Option<[f64; 4]>,
}

/// A cut box moved less than this (units, each side) is not applied again:
/// a ride's turn rounds its box's sides each tick.
#[cfg(feature = "script-event")]
const TERRAIN_CUT_STEP: f64 = 1.0;

/// Each frame of the scripted play window with `--draw-ride-cuts-terrain`
/// (`play_ride_terrain_cut_v1`): while the walker stands on a named
/// platform's moving part, each terrain draw is drawn without its
/// triangles whose horizontal extent meets the part's box
/// ([`crate::scene::ride_cut`], [`crate::scene::terrain_kept`]), hidden when
/// none is left; whole again once it stands on none.
#[cfg(feature = "script-event")]
fn follow_terrain<F: bevy::ecs::query::QueryFilter>(
    seen: &crate::play::Seen,
    terrain: &mut PlayTerrain,
    meshes: &mut Assets<Mesh>,
    instances: &mut Query<CellInstance, F>,
) {
    let want = crate::scene::ride_cut(&seen.platforms);
    let same = match (want, terrain.cut) {
        (None, None) => true,
        (Some(a), Some(b)) => (0..4).all(|i| (a[i] - b[i]).abs() < TERRAIN_CUT_STEP),
        _ => false,
    };
    if same {
        return;
    }
    let (mut cut, mut hidden, mut whole) = (0usize, 0usize, 0usize);
    for d in &mut terrain.drawn {
        let kept = crate::scene::terrain_kept(&d.mesh.positions, &d.mesh.indices, want);
        let all = d.mesh.indices.len() - d.mesh.indices.len() % 3;
        let full = kept.len() == all;
        if full && !d.cut {
            continue;
        }
        d.cut = !full;
        let Ok((_, _, mut vis, _)) = instances.get_mut(d.entity) else {
            continue;
        };
        if kept.is_empty() {
            *vis = Visibility::Hidden;
            hidden += 1;
            continue;
        }
        *vis = Visibility::Inherited;
        let mesh = bevy_mesh(GpuMesh {
            positions: d.mesh.positions.clone(),
            uvs: d.mesh.uvs.clone(),
            colors: d.mesh.colors.clone(),
            normals: d.mesh.normals.clone(),
            indices: kept,
        });
        if let Err(e) = meshes.insert(d.handle.id(), mesh) {
            eprintln!("TerrainCutMesh: {e}");
            continue;
        }
        if full {
            whole += 1;
        } else {
            cut += 1;
        }
    }
    println!(
        "play: terrain cut at {:.3} s of the run: box {} ({cut} draws cut, {hidden} hidden, {whole} whole again; play_ride_terrain_cut_v1)",
        seen.t,
        want.map_or("none".to_string(), |b| format!(
            "({:.0}, {:.0}) to ({:.0}, {:.0})",
            b[0], b[1], b[2], b[3]
        )),
    );
    terrain.cut = want;
}

/// A named platform's skinned draw the scripted play window skins again
/// (`--draw-platform-skins`): its platform instance, its skin and the mesh
/// it draws with that mesh's other attributes, and the matrices it was
/// last skinned with.
#[cfg(feature = "script-event")]
struct SkinTarget {
    platform: crate::scene::PlatformInstance,
    skin: crate::scene::SkinInstance,
    handle: Handle<Mesh>,
    uvs: Vec<[f32; 2]>,
    colors: Option<Vec<[f32; 4]>>,
    normals: Option<Vec<[f32; 3]>>,
    indices: Vec<u16>,
    last: Option<Vec<fo4_scene::actor::pose::Affine>>,
    /// The faces as last skinned again, world (game) axes: what the
    /// exposure per view measures in place of the load's.
    faces: Option<std::sync::Arc<Vec<[[f32; 3]; 3]>>>,
}

/// The scripted play window's skinned platform draws
/// (`play_platform_skin_follows_parts_v1`), whether the first frame that
/// skinned them was reported, and the positions' buffer.
#[cfg(feature = "script-event")]
#[derive(Resource)]
struct PlaySkins {
    drawn: Vec<SkinTarget>,
    reported: bool,
    positions: Vec<[f64; 3]>,
}

/// Each frame of the scripted play window with `--draw-platform-skins`
/// (`play_platform_skin_follows_parts_v1`): a named platform's skinned draw
/// whose bones go with more than one part, or some with none
/// ([`crate::scene::platform_part`]), is skinned again with each bone's
/// matrix moved by its part's motion ([`crate::scene::skin_matrices`]) and
/// its mesh replaced, when the matrices changed. A draw whose bones all go
/// with one part follows it as an instance ([`follow_platforms`]).
#[cfg(feature = "script-event")]
fn follow_skins(seen: &crate::play::Seen, skins: &mut PlaySkins, meshes: &mut Assets<Mesh>) {
    if seen.platforms.is_empty() {
        return;
    }
    let PlaySkins {
        drawn,
        reported,
        positions,
    } = skins;
    let mut moving = 0usize;
    for t in drawn.iter_mut() {
        let d = &t.platform;
        let Some(p) = seen
            .platforms
            .iter()
            .find(|p| fo4_scene::timeline::norm(&p.reference) == d.reference && p.model == d.model)
        else {
            continue;
        };
        if !crate::scene::platform_part(p, d).1 {
            continue;
        }
        let Some(m) = crate::scene::skin_matrices(p, d, &t.skin.rest) else {
            continue;
        };
        moving += 1;
        if t.last.as_ref() == Some(&m) {
            continue;
        }
        t.skin.shape.positions(&m, positions);
        // `FO4_VIEW_PLATFORM_TRACE` (measurement only): each skinned
        // draw skinned again, with the world height of its lowest and
        // highest vertex.
        if platform_trace().is_some_and(|(a, b)| (a..=b).contains(&seen.t)) {
            let (lo, hi) =
                positions
                    .iter()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| {
                        let z = d.world.apply(*v)[2];
                        (l.min(z), h.max(z))
                    });
            println!(
                "play: platform skin trace\t{:.3}\tfeet {:.1}\t{}\tinstance {}\tz {lo:.1} to {hi:.1}",
                seen.t,
                seen.feet.map_or(f64::NAN, |f| f[2]),
                fo4_scene::timeline::key_text(&d.reference),
                d.instance
            );
        }
        let mut mesh = Mesh::new(
            bevy::mesh::PrimitiveTopology::TriangleList,
            bevy::asset::RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            positions
                .iter()
                .map(|v| v.map(|x| x as f32))
                .collect::<Vec<[f32; 3]>>(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, t.uvs.clone())
        .with_inserted_indices(bevy::mesh::Indices::U16(t.indices.clone()));
        if let Some(c) = &t.colors {
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, c.clone());
        }
        if let Some(n) = &t.normals {
            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, n.clone());
        }
        if let Err(e) = meshes.insert(t.handle.id(), mesh) {
            eprintln!("PlatformSkinMesh: {e}");
            continue;
        }
        let world = d.world;
        let faces: Vec<[[f32; 3]; 3]> = t
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter_map(|tri| {
                let mut f = [[0f32; 3]; 3];
                for (k, i) in tri.iter().enumerate() {
                    f[k] = world
                        .apply(*positions.get(usize::from(*i))?)
                        .map(|x| x as f32);
                }
                Some(f)
            })
            .collect();
        t.faces = Some(std::sync::Arc::new(faces));
        t.last = Some(m);
    }
    if !*reported && moving > 0 {
        *reported = true;
        println!(
            "play: platform skins at {:.3} s of the run: {moving} skinned draws with bones under more than one part skinned again by their parts (play_platform_skin_follows_parts_v1)",
            seen.t
        );
    }
}

/// The drawn instances the static leaves turn in the scripted play window
/// (`--draw-static-leaves`), and the pose each static was last drawn in.
#[cfg(feature = "script-event")]
#[derive(Resource)]
struct PlayLeaves {
    drawn: Vec<(Entity, crate::scene::LeafInstance)>,
    shown: std::collections::BTreeMap<fo4_plugin::FormKey, crate::scene::LeafPose>,
}

/// Each frame of the scripted play window with `--draw-static-leaves`
/// (`play_static_leaf_two_pose_v1`): each static's leaf is drawn in the pose
/// the walker's collision marker boxes give it
/// ([`crate::scene::LeafInstance::pose`]); a static the run disabled is
/// hidden.
#[cfg(feature = "script-event")]
fn follow_leaves<F: bevy::ecs::query::QueryFilter>(
    p: &crate::play::PlayRun,
    seen: &crate::play::Seen,
    leaves: &mut PlayLeaves,
    instances: &mut Query<CellInstance, F>,
) {
    let boxes: Vec<([f64; 3], [f64; 3], bool)> = seen
        .boxes
        .values()
        .map(|m| (m.min, m.max, m.standing))
        .collect();
    let mut poses = std::collections::BTreeMap::new();
    for (e, l) in &leaves.drawn {
        let pose = *poses
            .entry(l.reference.clone())
            .or_insert_with(|| l.pose(&boxes));
        let Ok((_, tag, mut vis, mut t)) = instances.get_mut(*e) else {
            continue;
        };
        if p.decision(tag.value) == Some(fo4_play::live::Decision::Absent) {
            *vis = Visibility::Hidden;
            continue;
        }
        let w = if pose.keyed() { l.keyed } else { l.stored };
        match crate::coords::instance_transform(&w) {
            Some((translation, rotation, scale)) => {
                *vis = Visibility::Inherited;
                *t = Transform {
                    translation,
                    rotation,
                    scale,
                };
            }
            None => *vis = Visibility::Hidden,
        }
    }
    for (k, pose) in poses {
        if leaves.shown.get(&k) != Some(&pose) {
            leaves.shown.insert(k.clone(), pose);
            let what = match pose {
                crate::scene::LeafPose::Stored => "as stored (no box meets it)",
                crate::scene::LeafPose::Holding { keyed: false } => {
                    "as stored, holding the way (a box meeting it stands)"
                }
                crate::scene::LeafPose::Holding { keyed: true } => {
                    "at its keyed pose, holding the way (a box meeting it stands)"
                }
                crate::scene::LeafPose::Let { keyed: false } => {
                    "as stored, letting the way (no box meeting it stands)"
                }
                crate::scene::LeafPose::Let { keyed: true } => {
                    "at its keyed pose, letting the way (no box meeting it stands)"
                }
            };
            println!(
                "play: static leaf {} drawn {what} at {:.3} s of the run",
                fo4_scene::timeline::key_text(&k),
                seen.t
            );
        }
    }
}

/// Each frame of the scripted play window with `--draw-held-doors`
/// (`play_door_drawn_as_held_v1`): a door whose box the walker's held
/// doors' reading holds is drawn as stored (closed); one it held and let go
/// is drawn posed open, or hidden when no open pose was read; one it never
/// held, or the run disabled, is hidden.
#[cfg(feature = "script-event")]
fn follow_doors<F: bevy::ecs::query::QueryFilter>(
    p: &crate::play::PlayRun,
    seen: &crate::play::Seen,
    doors: &mut PlayDoors,
    instances: &mut Query<CellInstance, F>,
    meshes: &mut Assets<Mesh>,
) {
    // `play_door_skin_posed_v1`: a door's skinned draw posed open once the
    // reading let the door go, at rest while it holds it (or before).
    for t in &mut doors.skins {
        let open = seen.doors.get(&t.reference) == Some(&false);
        if open == t.open {
            continue;
        }
        let mut m = t.rest.clone();
        if open {
            m.positions.clone_from(&t.open_positions);
            if t.open_normals.is_some() {
                m.normals.clone_from(&t.open_normals);
            }
        }
        if let Err(e) = meshes.insert(t.handle.id(), bevy_mesh(m)) {
            eprintln!("DoorSkinMesh: {e}");
            continue;
        }
        t.open = open;
        println!(
            "play: door {} skinned draw posed {} at {:.3} s of the run (play_door_skin_posed_v1)",
            fo4_scene::timeline::key_text(&t.reference),
            if open { "open" } else { "at rest" },
            seen.t
        );
    }
    for (e, d) in &doors.drawn {
        let Ok((_, tag, mut vis, mut t)) = instances.get_mut(*e) else {
            continue;
        };
        let state = seen.doors.get(&d.reference).copied();
        let gone = p.decision(tag.value) == Some(fo4_play::live::Decision::Absent);
        let world = match (gone, state) {
            (false, Some(true)) => Some(d.closed),
            (false, Some(false)) => d.open,
            _ => None,
        };
        match world.and_then(|w| crate::coords::instance_transform(&w)) {
            Some((translation, rotation, scale)) => {
                *vis = Visibility::Inherited;
                *t = Transform {
                    translation,
                    rotation,
                    scale,
                };
            }
            None => *vis = Visibility::Hidden,
        }
    }
    for (k, held) in &seen.doors {
        let now = Some(*held);
        if doors.shown.get(k) != Some(&now) {
            doors.shown.insert(k.clone(), now);
            println!(
                "play: door {} drawn {} at {:.3} s of the run",
                fo4_scene::timeline::key_text(k),
                if *held {
                    "closed (its box stands)"
                } else {
                    "open (its box left)"
                },
                seen.t
            );
        }
    }
}

/// Each frame of the scripted play window: each drawn shape of a named
/// platform whose node chain goes with a moving part
/// (`fo4_play::elevator::Platform::part_of`) is drawn where the part's
/// collision stands: its world transform as built, moved by the part's
/// rigid motion (the walker's, `play_elevator_rigid_v1` or the translation
/// reading; nothing of the drawing's own). Shapes under no moving part
/// stay as built.
#[cfg(feature = "script-event")]
fn follow_platforms<F: bevy::ecs::query::QueryFilter>(
    seen: &crate::play::Seen,
    platforms: &mut PlayPlatforms,
    instances: &mut Query<CellInstance, F>,
    skinned_again: bool,
) {
    if seen.platforms.is_empty() {
        return;
    }
    let (mut moved, mut still, mut unknown, mut split) = (0usize, 0usize, 0usize, 0usize);
    platforms.traced.clear();
    for (e, d) in &platforms.drawn {
        let Some(p) = seen
            .platforms
            .iter()
            .find(|p| fo4_scene::timeline::norm(&p.reference) == d.reference && p.model == d.model)
        else {
            unknown += 1;
            continue;
        };
        let (part, mixed) = crate::scene::platform_part(p, d);
        split += usize::from(mixed);
        let Some(k) = part else {
            still += 1;
            if !platforms.reported && d.bones.is_empty() {
                // Measurement: why a rigid shape stays (its chain's nodes
                // a sequence sets, the parts' nodes).
                let set: Vec<usize> = d
                    .chain
                    .iter()
                    .copied()
                    .filter(|b| p.set.binary_search(b).is_ok())
                    .collect();
                let parts: Vec<String> = p
                    .parts
                    .iter()
                    .map(|q| match &q.members {
                        fo4_play::elevator::Members::Deepest(b) => b.to_string(),
                        fo4_play::elevator::Members::Nodes(n) => format!("{n:?}"),
                    })
                    .collect();
                println!(
                    "play: platforms: instance {} of {} stays: its chain's set nodes {set:?}, the parts' nodes [{}]",
                    d.instance,
                    fo4_scene::timeline::key_text(&d.reference),
                    parts.join(", ")
                );
            }
            continue;
        };
        let world = fo4_play::elevator::transform(&p.parts[k].motion).compose(d.world);
        // `FO4_VIEW_PLATFORM_TRACE=FROM,TO` (measurement only): each frame
        // between those run seconds, the first followed shape of each
        // platform's part: the run's second, the platforms' second, the part's
        // motion of its stored place and the shape's world place.
        if let Some((a, b)) = platform_trace() {
            if (a..=b).contains(&seen.t) && !platforms.traced.contains(&(d.reference.clone(), k)) {
                platforms.traced.push((d.reference.clone(), k));
                let m = p.parts[k].motion.apply([0.0; 3]);
                println!(
                    "play: platform trace\t{:.3}\tfeet {:.1}\t{:.3}\t{}\tpart {k}\tmotion {:.1} {:.1} {:.1}\tshape at {:.1} {:.1} {:.1}",
                    seen.t,
                    seen.feet.map_or(f64::NAN, |f| f[2]),
                    p.second,
                    fo4_scene::timeline::key_text(&d.reference),
                    m[0],
                    m[1],
                    m[2],
                    world.translation[0],
                    world.translation[1],
                    world.translation[2]
                );
            }
        }
        let Some((translation, rotation, scale)) = crate::coords::instance_transform(&world) else {
            continue;
        };
        if let Ok((_, _, _, mut t)) = instances.get_mut(*e) {
            *t = Transform {
                translation,
                rotation,
                scale,
            };
            moved += 1;
        }
    }
    if !platforms.reported {
        platforms.reported = true;
        println!(
            "play: platforms at {:.3} s of the run: {moved} drawn instances follow their parts, {still} under no moving part, {unknown} of no named platform's model{}",
            seen.t,
            if split > 0 {
                format!(
                    ", {split} skinned with bones under more than one part ({})",
                    if skinned_again {
                        "skinned again by their parts, --draw-platform-skins"
                    } else {
                        "still"
                    }
                )
            } else {
                String::new()
            }
        );
    }
}

/// The scripted play window's exposure measured per view
/// (`crate::scene::ViewExposure`, with `--exposure-eye`), with each draw's
/// instance and spawned transform (`None`: the draw has no instance) and
/// when what is drawn was last read.
#[cfg(feature = "script-event")]
#[derive(Resource)]
struct PlayExposure {
    view: crate::scene::ViewExposure,
    by_draw: Vec<Option<(Entity, Transform)>>,
    /// The draw of each spawned instance (`GpuScene::draws`).
    draw_of: Vec<usize>,
    checked: Option<std::time::Instant>,
}

/// What the window draws apart from its load ([`crate::scene::DrawnNow`]):
/// a draw whose instance is hidden or missing, or whose transform is not
/// the one it was spawned with (by the motion between them, game axes).
/// A named platform's skinned draw skinned again
/// ([`follow_skins`]) is measured by its faces as last skinned.
#[cfg(feature = "script-event")]
fn drawn_now<F: bevy::ecs::query::QueryFilter>(
    exposure: &PlayExposure,
    skins: Option<&PlaySkins>,
    instances: &Query<CellInstance, F>,
) -> crate::scene::DrawnNow {
    let by_draw = &exposure.by_draw;
    let mut now = crate::scene::DrawnNow::default();
    for t in skins.map_or(&[][..], |s| &s.drawn[..]) {
        if let (Some(f), Some(d)) = (&t.faces, exposure.draw_of.get(t.platform.instance)) {
            now.replaced
                .insert(u32::try_from(*d).unwrap_or(u32::MAX), f.clone());
        }
    }
    for (d, slot) in by_draw.iter().enumerate() {
        let d = u32::try_from(d).unwrap_or(u32::MAX);
        let Some((e, spawned)) = slot else {
            now.hidden.insert(d);
            continue;
        };
        let Ok((_, _, vis, t)) = instances.get(*e) else {
            now.hidden.insert(d);
            continue;
        };
        if *vis == Visibility::Hidden {
            now.hidden.insert(d);
        } else if *t != *spawned && !now.replaced.contains_key(&d) {
            now.moved.insert(d, game_motion(spawned, t));
        }
    }
    now
}

/// The motion taking what was drawn at `from` to `to` (Bevy transforms),
/// as three rows of a game-axes affine map.
#[cfg(feature = "script-event")]
fn game_motion(from: &Transform, to: &Transform) -> [[f64; 4]; 3] {
    let a = to.compute_affine() * from.compute_affine().inverse();
    let b = crate::coords::GAME_TO_BEVY;
    let l: [[f64; 3]; 3] =
        std::array::from_fn(|r| std::array::from_fn(|c| f64::from(a.matrix3.col(c)[r])));
    let t = [
        f64::from(a.translation.x),
        f64::from(a.translation.y),
        f64::from(a.translation.z),
    ];
    // game = B^T bevy: rows B^T L B, translation B^T t.
    std::array::from_fn(|r| {
        let mut row = [0.0; 4];
        for (c, x) in row.iter_mut().take(3).enumerate() {
            *x = (0..3)
                .map(|i| (0..3).map(|j| b[i][r] * l[i][j] * b[j][c]).sum::<f64>())
                .sum();
        }
        row[3] = (0..3).map(|i| b[i][r] * t[i]).sum();
        row
    })
}

/// What [`expose_view`] reads and writes, for [`play_scripted`].
#[cfg(feature = "script-event")]
type ExposureParams<'w> = (
    Option<ResMut<'w, PlayExposure>>,
    Option<Res<'w, LightBuffer>>,
    ResMut<'w, Assets<ShaderBuffer>>,
);

/// With `--exposure-eye` in the scripted play window: when the walker's
/// view changed enough ([`crate::scene::ViewExposure::due`]) the exposure is
/// measured from it and the light buffer every material binds is replaced
/// by one with the new row 14 (a viewer policy; the rule is
/// `frame_exposure_seen_light_v1`, with `--exposure-eye-floor` its floor).
/// What the window draws is read again at most once a measure's period
/// ([`crate::scene::ViewExposure::PERIOD`]): a draw hidden, shown or moved
/// since the last measure makes the view due again, and the measure leaves
/// out what is hidden and takes what moved where it is drawn.
#[cfg(feature = "script-event")]
fn expose_view<F: bevy::ecs::query::QueryFilter>(
    seen: &crate::play::Seen,
    exposure: &mut PlayExposure,
    skins: Option<&PlaySkins>,
    instances: &Query<CellInstance, F>,
    lights: &LightBuffer,
    buffers: &mut Assets<ShaderBuffer>,
) {
    let Some((eye, look)) = crate::play::eye_look(seen) else {
        return;
    };
    let now = std::time::Instant::now();
    let period = std::time::Duration::from_secs_f64(crate::scene::ViewExposure::PERIOD);
    if exposure
        .checked
        .is_none_or(|at| now.duration_since(at) >= period)
    {
        exposure.checked = Some(now);
        let d = drawn_now(exposure, skins, instances);
        exposure.view.set_drawn(d);
    }
    let Some(line) = exposure.view.step(eye, look, now) else {
        return;
    };
    let d = &exposure.view.drawn;
    println!(
        "play: exposure at {:.3} s of the run: {line} (as drawn: {} draws hidden, {} moved, {} skinned again)",
        seen.t,
        d.hidden.len(),
        d.moved.len(),
        d.replaced.len()
    );
    let words = exposure.view.words.clone();
    if let Err(e) = buffers.insert(
        lights.0.id(),
        ShaderBuffer::new(words, RenderAssetUsages::RENDER_WORLD),
    ) {
        eprintln!("play: the light buffer: {e:?}");
    }
}

/// The person's mode (`--play-keys`): what the person does at the window,
/// and the synthetic person (`--play-keys-from`, test and measurement only)
/// with the walking speed it steers at and the last frame's run seconds.
#[cfg(feature = "script-event")]
#[derive(Resource)]
struct PersonInput {
    person: crate::person::Person,
    synthetic: Option<(crate::person::Synthetic, f64)>,
    last_dt: f64,
    /// The synthetic person's end was logged.
    synthetic_done: bool,
    /// The left button's drags by the window's cursor.
    drag: crate::person::Drag,
    /// Shift is on as the movement key's modifier.
    shift_modifier: bool,
}

/// A finished input has a stationary view. Leave the window responsive
/// during saving while yielding CPU time to the run and its rows worker.
#[cfg(all(feature = "script-event", windows))]
fn pace_saving_window(
    input: Res<PersonInput>,
    mut settings: ResMut<bevy::winit::WinitSettings>,
    mut paced: Local<bool>,
) {
    if !*paced && input.person.ended {
        *paced = true;
        let mode =
            bevy::winit::UpdateMode::reactive_low_power(std::time::Duration::from_millis(100));
        settings.focused_mode = mode;
        settings.unfocused_mode = mode;
        println!("play: saving: the window waits between updates while saving");
    }
}

/// The pad read with the keys (`--play-pad`, or a synthetic person's
/// `pad` lines): its source, its state between frames, and its presence as
/// last told. Dropped with the app, after the run is closed (the device's
/// reader may take seconds to let go).
#[cfg(feature = "script-event")]
#[derive(Resource)]
struct PadInput {
    source: Box<dyn crate::pad::PadSource>,
    state: crate::person::PadState,
    status: crate::pad::Status,
    /// Whether the window had the focus at the last frame (told at each
    /// change: without it the pad reads as let go).
    focused: Option<bool>,
}

/// `--play-keys`, each frame: the keys held, E, Escape and P, the arrow
/// keys, and the mouse's motion while the left button is held, as the
/// person's state (`crate::person`: the key map). The look reads the raw
/// device motion, or when there is none the window's cursor between its
/// positions while the button is down, in the order the window's events
/// came (`person::Drag`: a tool's drag carries its motion on the release,
/// or presses and lets go within one frame); Shift counts as a key of its
/// own or as the movement key's modifier (`person::shift_of_modifiers`).
/// With a pad (`PadInput`), its held keys are added to the keyboard's,
/// its right stick looks after the arrow keys, and A, Menu and View or B
/// press as E, P and Escape do; a window without the focus reads the pad
/// as let go (`person::PadState`). The scripted window's system sends the
/// commands when the run's clock moves.
#[cfg(feature = "script-event")]
#[allow(clippy::too_many_arguments)]
fn person_keys(
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    mut window_events: MessageReader<bevy::window::WindowEvent>,
    mut modifiers: MessageReader<bevy::winit::RawWinitWindowEvent>,
    time: Res<Time>,
    mut input: ResMut<PersonInput>,
    pad: Option<ResMut<PadInput>>,
    windows: Query<&Window, With<PrimaryWindow>>,
) {
    use crate::person::Pointer;
    use bevy::window::WindowEvent;
    for e in window_events.read() {
        let p = match e {
            WindowEvent::CursorMoved(m) => {
                Pointer::Moved([f64::from(m.position.x), f64::from(m.position.y)])
            }
            WindowEvent::CursorLeft(_) => Pointer::Left,
            WindowEvent::MouseButtonInput(b) if b.button == MouseButton::Left => {
                Pointer::Button(b.state.is_pressed())
            }
            _ => continue,
        };
        input.drag.feed(p);
    }
    for e in modifiers.read() {
        if let Some(on) = crate::person::shift_of_modifiers(&format!("{:?}", e.event)) {
            input.shift_modifier = on;
        }
    }
    let (cursor, dragged) = input.drag.take();
    let held = crate::person::Held {
        forward: keys.pressed(KeyCode::KeyW),
        back: keys.pressed(KeyCode::KeyS),
        left: keys.pressed(KeyCode::KeyA),
        right: keys.pressed(KeyCode::KeyD),
        run: false,
    };
    if !(held.forward || held.back || held.left || held.right) {
        input.shift_modifier = false;
    }
    let shift_key = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let run = crate::person::run_held(shift_key, input.shift_modifier, held);
    let dt = time.delta_secs_f64();
    let (pad_held, presses, stick) = match pad {
        Some(mut pad) => {
            let pad = &mut *pad;
            let poll = pad.source.poll(input.person.clock);
            let why = if poll.connected {
                None
            } else {
                pad.source.absent()
            };
            if let Some(line) = pad.status.update(poll.connected, why) {
                println!("{line} at {:.3} s of the play clock", input.person.clock);
            }
            let focused = windows.iter().next().is_none_or(|w| w.focused);
            if pad.focused.replace(focused) != Some(focused) {
                println!(
                    "play: pad: the window {} the focus at {:.3} s of the play clock{}",
                    if focused { "has" } else { "lost" },
                    input.person.clock,
                    if focused {
                        ""
                    } else {
                        " (the pad reads as let go)"
                    }
                );
            }
            let presses = pad.state.frame(&poll, focused, dt);
            let stick = if focused && poll.connected {
                poll.right
            } else {
                [0.0; 2]
            };
            (pad.state.held, presses, stick)
        }
        None => Default::default(),
    };
    let p = &mut input.person;
    if keys.just_pressed(KeyCode::KeyP) || presses.pause {
        p.toggle_pause();
        println!(
            "play: person: {} at {:.3} s of the play clock",
            if p.paused { "paused" } else { "resumed" },
            p.clock
        );
    }
    if keys.just_pressed(KeyCode::Escape) || presses.end {
        p.press_quit();
    }
    if keys.just_pressed(KeyCode::KeyE) || presses.activate {
        p.press_activate();
    }
    p.held = crate::person::held_either(crate::person::Held { run, ..held }, pad_held);
    p.arrows(
        keys.pressed(KeyCode::ArrowLeft),
        keys.pressed(KeyCode::ArrowRight),
        keys.pressed(KeyCode::ArrowUp),
        keys.pressed(KeyCode::ArrowDown),
        dt,
    );
    p.stick_look(stick, dt);
    if dragged || buttons.pressed(MouseButton::Left) || buttons.just_released(MouseButton::Left) {
        let raw = [f64::from(motion.delta.x), f64::from(motion.delta.y)];
        p.look(crate::person::look_motion(raw, cursor));
    }
}

/// The window's ordered events of a drag by the cursor alone by `d`
/// pixels: the cursor at a point, the left button pressed, the cursor moved
/// and the button let go (`person::Act::Drag`).
#[cfg(feature = "script-event")]
fn synthetic_drag(window: Entity, d: [f64; 2]) -> Vec<bevy::window::WindowEvent> {
    use bevy::input::mouse::MouseButtonInput;
    use bevy::input::ButtonState;
    use bevy::window::{CursorMoved, WindowEvent};
    let at = Vec2::new(400.0, 300.0);
    let to = at + Vec2::new(d[0] as f32, d[1] as f32);
    let button = |state| {
        WindowEvent::MouseButtonInput(MouseButtonInput {
            button: MouseButton::Left,
            state,
            window,
        })
    };
    vec![
        WindowEvent::CursorMoved(CursorMoved {
            window,
            position: at,
            delta: None,
        }),
        button(ButtonState::Pressed),
        WindowEvent::CursorMoved(CursorMoved {
            window,
            position: to,
            delta: Some(to - at),
        }),
        button(ButtonState::Released),
    ]
}

/// `--play-keys-from` (test and measurement only), each frame before the
/// input systems: the synthetic person's events due at the play clock,
/// written as the key, button and motion messages a real keyboard and
/// mouse send, so the key map reads them as it reads a person's.
#[cfg(feature = "script-event")]
fn person_inject(
    mut input: ResMut<PersonInput>,
    playing: Res<Playing>,
    windows: Query<Entity, With<PrimaryWindow>>,
    mut keyboard: MessageWriter<bevy::input::keyboard::KeyboardInput>,
    mut mouse_buttons: MessageWriter<bevy::input::mouse::MouseButtonInput>,
    mut mouse_motion: MessageWriter<bevy::input::mouse::MouseMotion>,
    mut window_events: MessageWriter<bevy::window::WindowEvent>,
) {
    use crate::person::KeyName;
    use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
    use bevy::input::ButtonState;
    let Some(window) = windows.iter().next() else {
        return;
    };
    let PersonInput {
        person,
        synthetic,
        last_dt,
        synthetic_done,
        ..
    } = &mut *input;
    let Some((s, speed)) = synthetic.as_mut() else {
        return;
    };
    let seen = playing.0.seen();
    let feet = seen
        .as_ref()
        .and_then(|x| x.feet)
        .map(|f| (f, fo4_walk::Params::PROVISIONAL.eye_height));
    let walker_t = seen.as_ref().map_or(person.clock, |x| x.t);
    // Let W go early enough that the walker, a frame or two behind the
    // window, stops near the point.
    let lead = (person.clock - walker_t).max(0.0) + *last_dt;
    let arrive = *speed * lead + 1.0;
    let f = s.frame(
        person.clock,
        (person.heading, person.pitch),
        person.degrees_per_pixel,
        feet,
        arrive,
    );
    let code = |k: KeyName| match k {
        KeyName::W => KeyCode::KeyW,
        KeyName::A => KeyCode::KeyA,
        KeyName::S => KeyCode::KeyS,
        KeyName::D => KeyCode::KeyD,
        KeyName::E => KeyCode::KeyE,
        KeyName::P => KeyCode::KeyP,
        KeyName::Escape => KeyCode::Escape,
        KeyName::Shift => KeyCode::ShiftLeft,
        KeyName::Left => KeyCode::ArrowLeft,
        KeyName::Right => KeyCode::ArrowRight,
        KeyName::Up => KeyCode::ArrowUp,
        KeyName::Down => KeyCode::ArrowDown,
    };
    for (keys, state) in [
        (&f.down, ButtonState::Pressed),
        (&f.up, ButtonState::Released),
    ] {
        for k in keys {
            keyboard.write(KeyboardInput {
                key_code: code(*k),
                logical_key: Key::Unidentified(NativeKey::Unidentified),
                state,
                text: None,
                repeat: false,
                window,
            });
        }
    }
    if let Some(b) = f.button {
        mouse_buttons.write(bevy::input::mouse::MouseButtonInput {
            button: MouseButton::Left,
            state: if b {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            },
            window,
        });
    }
    if f.motion != [0.0; 2] {
        mouse_motion.write(bevy::input::mouse::MouseMotion {
            delta: Vec2::new(f.motion[0] as f32, f.motion[1] as f32),
        });
    }
    // A drag by the cursor alone: the window's ordered events as the
    // window system sends a tool's drag (the cursor at a point, the press,
    // the release carrying the cursor's end), no raw motion.
    if let Some(d) = f.drag {
        window_events.write_batch(synthetic_drag(window, d));
    }
    if s.done() && !*synthetic_done {
        *synthetic_done = true;
        println!(
            "play: synthetic person: every event given at {:.3} s of the play clock; {} steered points reached",
            person.clock,
            s.arrived.len()
        );
    }
}

/// The play mode, each frame after the walker moved: the frame's seconds,
/// the walker's feet and, when E was pressed, what the eye's ray meets go
/// to the run; the run's second, last stage and spoken lines join the
/// title bar. While flying (Tab) the player stands where the walker left.
#[cfg(feature = "script-event")]
fn play_frame(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut walk: Option<ResMut<Walk>>,
    mut playing: ResMut<Playing>,
    mut readout: ResMut<Readout>,
    mut instances: Query<(Entity, &MeshTag, &mut Visibility, &mut Transform)>,
) {
    let dt = time.delta_secs_f64();
    let Playing(p, title, drawn) = &mut *playing;
    let walker = walk
        .as_deref()
        .and_then(|w| w.active.as_ref().map(|v| (w, v)));
    let (feet, activated) = match walker {
        Some((w, v)) => {
            let act = if keys.just_pressed(KeyCode::KeyE) {
                w.space
                    .get(&[0, 0])
                    .and_then(|world| p.pick(world, v.character.eye(), v.look.forward()))
            } else {
                None
            };
            (v.character.feet, act)
        }
        None => (p.frames.last(), None),
    };
    if let Some(t) = p.frame(dt, feet, activated) {
        *title = t;
    }
    play_live(p, drawn, walk.as_deref_mut(), &mut instances);
    if !title.is_empty() {
        readout.text.push_str(" | ");
        readout.text.push_str(title);
    }
}

/// A drawn instance of the cell, as the live world's decisions reach it.
#[cfg(feature = "script-event")]
type CellInstance = (
    Entity,
    &'static MeshTag,
    &'static mut Visibility,
    &'static mut Transform,
);

/// The cell's drawn instances the scripted play's per-frame work reads:
/// not the camera, the cast, or a cell leaving ([`Leaving`]).
#[cfg(feature = "script-event")]
type PlayCellFilter = (Without<FlyCamera>, Without<CastEntity>, Without<Leaving>);

/// The cast's drawn instances the scripted play's per-frame work reads.
#[cfg(feature = "script-event")]
type CastInstance = (Entity, &'static CastEntity, &'static mut Transform);
#[cfg(feature = "script-event")]
type PlayCastFilter = (Without<FlyCamera>, Without<Leaving>);

/// Run seconds one frame may add to the scripted run's clock at most: a
/// long frame (an upload) does not let the run pass far beyond what was
/// drawn.
#[cfg(feature = "script-event")]
const PLAY_FRAME_MAX: f64 = 0.25;

/// Whether the cell drawn goes as soon as another is asked: while a later
/// start's seek is behind its curtain (`crate::play::FromStage::Preparing`),
/// whose cell drawn the window never shows again (viewer policy since the
/// forty-eighth round).
#[cfg(feature = "script-event")]
fn curtain_drops(stage: Option<crate::play::FromStage>) -> bool {
    matches!(stage, Some(crate::play::FromStage::Preparing { .. }))
}

/// The scripted play mode (`--play-input`), each frame: a cell the
/// loading thread finished replaces the scene (its upload then follows as
/// at the start); while the scene is drawn and no cell loads, the window's
/// clock lets the run go on by the frame's seconds; the camera stands at
/// the walker's eye looking along its heading; a cell the walker's walking
/// world is about that the window does not draw is loaded (the run waits);
/// the frame is captured each time the run passes a multiple of the shot
/// period; the window closes when the run is done.
#[cfg(feature = "script-event")]
#[allow(clippy::too_many_arguments)]
fn play_scripted(
    mut commands: Commands,
    time: Res<Time>,
    mut playing: ResMut<Playing>,
    mut fly: ResMut<Fly>,
    mut readout: ResMut<Readout>,
    pending: Option<Res<PendingScene>>,
    mut cameras: Query<&mut Transform, With<FlyCamera>>,
    mut instances: Query<CellInstance, PlayCellFilter>,
    mut casts: Query<CastInstance, PlayCastFilter>,
    mut platforms: Option<ResMut<PlayPlatforms>>,
    (mut doors, mut leaves, mut skins, mut meshes, mut terrain): FollowParams,
    (mut exposure, lights, mut buffers): ExposureParams,
    mut exit: MessageWriter<AppExit>,
    mut person: Option<ResMut<PersonInput>>,
    mut watch: Option<ResMut<PlayWatch>>,
) {
    let Playing(p, title, drawn) = &mut *playing;
    match p.loaded() {
        Some(Ok(r)) => {
            // The cell before stays drawn until the new one is spawned
            // (`spawn_window_scene`); its cast too while the new cell lies
            // in the same worldspace, else it goes with its cell.
            // A cell before an earlier load still drawn goes now.
            for e in std::mem::take(&mut drawn.leaving) {
                commands.entity(e).try_despawn();
            }
            drawn.leaving_for = None;
            let n = instances.iter().count();
            drawn.old.extend(instances.iter().map(|x| x.0));
            if !r.keep_cast {
                drawn.old.extend(casts.iter().map(|x| x.0));
                commands.remove_resource::<PendingCast>();
                commands.remove_resource::<crate::clip::CastPlay>();
                // Another space: the cell before stays drawn past the new
                // one's spawn, until the walker stands in it (viewer
                // policy: the old view held, not an empty one).
                for e in &drawn.old {
                    commands.entity(*e).try_insert(Leaving);
                }
                drawn.leaving_for = Some((r.cell.clone(), std::time::Instant::now()));
            }
            println!(
                "play: cell {} loaded in {:.2} s (asked at {:.3} s of the run); {n} drawn instances of the cell before removed as it is drawn{}",
                fo4_scene::timeline::key_text(&r.cell),
                r.load_seconds,
                r.asked_at,
                if r.keep_cast {
                    ", the cast drawn kept until the new cell's (one worldspace)"
                } else {
                    ", the cast with them"
                }
            );
            let scene = PendingScene(r.gpu, r.clear, None);
            let loaded = crate::play::Loaded {
                cell: r.cell,
                load_seconds: r.load_seconds,
                started: std::time::Instant::now(),
            };
            drawn.spawned.clear();
            drawn.applied = None;
            if r.keep_cast || !p.casts() {
                commands.insert_resource(scene);
                drawn.uploading = Some((1, loaded));
            } else {
                drawn.held = Some((scene, loaded, std::time::Instant::now(), false));
            }
        }
        Some(Err(e)) => {
            eprintln!("play: loading the walker's cell: {e}");
            std::process::exit(2);
        }
        None => {}
    }
    // A cell of another space held for its cast: drawn once the cast came
    // or the wait is over.
    let release = drawn
        .held
        .as_ref()
        .is_some_and(|h| h.3 || h.2.elapsed().as_secs_f64() >= CAST_REVEAL_WAIT);
    if release {
        if let Some((scene, mut loaded, since, cast)) = drawn.held.take() {
            println!(
                "play: cell {} drawn {} after {:.2} s held for its cast",
                fo4_scene::timeline::key_text(&loaded.cell),
                if cast {
                    "with its cast"
                } else {
                    "without its cast"
                },
                since.elapsed().as_secs_f64()
            );
            loaded.started = std::time::Instant::now();
            commands.insert_resource(scene);
            drawn.uploading = Some((1, loaded));
        }
    }
    let mut ready = pending.is_none() && !p.loading() && drawn.held.is_none();
    let quiet_before = ready && drawn.uploading.is_none();
    if let Some((frames, l)) = drawn.uploading.as_mut() {
        ready = false;
        if *frames > 0 {
            *frames -= 1;
        } else if pending.is_none() {
            println!(
                "play: cell {} drawn: load {:.2} s, upload {:.2} s",
                fo4_scene::timeline::key_text(&l.cell),
                l.load_seconds,
                l.started.elapsed().as_secs_f64()
            );
            drawn.uploading = None;
            // The new scene's instances take the live world's decisions.
            drawn.applied = None;
            drawn.shots.after_load = true;
            ready = true;
        }
    }
    let Some(seen) = p.seen() else {
        return;
    };
    // The cell before a load of another space: despawned once the walker
    // stands in the new cell (the camera follows it there this frame), or
    // after LEAVING_MAX wall seconds.
    if let Some((cell, since)) = &drawn.leaving_for {
        if !drawn.leaving.is_empty()
            && leaving_done(seen.cell.as_ref(), cell, since.elapsed().as_secs_f64())
        {
            println!(
                "play: the cell before despawned at {:.3} s of the run, {:.2} s after the new cell spawned ({} entities; the walker {})",
                seen.t,
                since.elapsed().as_secs_f64(),
                drawn.leaving.len(),
                if seen.cell.as_ref() == Some(cell) {
                    "stands in the new cell"
                } else {
                    "not yet in the new cell: waited too long"
                }
            );
            for e in std::mem::take(&mut drawn.leaving) {
                commands.entity(e).try_despawn();
            }
            drawn.leaving_for = None;
        }
    }
    if std::mem::take(&mut drawn.shots.after_load) {
        drawn.shots.after_until = seen.t + 1.0;
    }
    // --play-from: no cell is loaded while the seek is short of its
    // second (`PlayRun::seek_skips_loads`).
    if ready && !p.seek_skips_loads(seen.t) {
        if let Some(cell) = p.cell_wanted(&seen) {
            // Behind a later start's curtain the cell drawn is never shown
            // again: it goes as the load is asked, not after the new cell
            // is drawn, so its drawing is not held beside the new cell's
            // load and upload (viewer policy since the forty-eighth round:
            // the 46th F's window peaked at 5285 MB at the hand-over,
            // round 47 measured that peak as the hand-over cell's load).
            if curtain_drops(p.play_from_stage(seen.t)) {
                let mut n = 0;
                for e in instances
                    .iter()
                    .map(|x| x.0)
                    .chain(casts.iter().map(|x| x.0))
                    .chain(std::mem::take(&mut drawn.leaving))
                {
                    commands.entity(e).try_despawn();
                    n += 1;
                }
                drawn.leaving_for = None;
                commands.remove_resource::<PendingCast>();
                commands.remove_resource::<crate::clip::CastPlay>();
                println!(
                    "play: behind the curtain at {:.3} s of the run: {n} drawn entities of the cell before despawned as the walker's cell is asked",
                    seen.t
                );
            }
            p.load(cell, seen.t, &seen);
            ready = false;
        }
    }
    // A ride's far cell drawn ahead of its crossing (since W2d).
    if ready && !p.seek_skips_loads(seen.t) {
        p.draw_ahead(&seen);
    }
    // The window draws the walker's own cell: the walker's space is the
    // space drawn.
    if ready && quiet_before && !seen.building && seen.space.is_some() {
        drawn.drawn_space = seen.space.clone();
    }
    let holds = drawing_holds(
        seen.space.as_ref(),
        drawn.drawn_space.as_ref(),
        drawn.held.is_some(),
    ) && !ready;
    // The window's clock starts once the walker stands somewhere (and
    // stops while the person pauses).
    let dt = time.delta_secs_f64().min(PLAY_FRAME_MAX);
    let paused = person.as_ref().is_some_and(|x| x.person.paused);
    // --play-from: the run goes there unpaced; the clock is held until
    // the window stands ready there.
    let held_from = p.play_from_holds(seen.t, ready && seen.feet.is_some());
    let go = !holds && seen.feet.is_some() && !paused && !held_from;
    drawn.stood_for = if go || paused || seen.feet.is_none() {
        "-"
    } else if held_from {
        "from"
    } else if drawn.held.is_some() {
        "held"
    } else {
        "space"
    };
    let given = if go { dt } else { 0.0 };
    let mut play_clock = seen.t;
    let changed = match person.as_deref_mut() {
        // --play-keys: the person's commands of the frame go with its
        // seconds.
        Some(x) => {
            // The person's commands of every frame but a paused one: made
            // while the play clock stands (a cell loading, the run busy),
            // the gate keeps them for when it runs again.
            let commands = if !paused && seen.feet.is_some() {
                x.person.commands()
            } else {
                Vec::new()
            };
            // --play-from: the person's first key lets the clock run at
            // the hand-over.
            if crate::play::has_key(&commands) {
                p.play_from_key();
            }
            let (title, clock) = p.person_frame(given, time.elapsed_secs_f64(), commands);
            play_clock = clock;
            // The play clock the walker goes by (it stands while a busy
            // run is owed its most), for the synthetic person's events.
            x.last_dt = (clock - x.person.clock).max(0.0);
            x.person.clock = clock;
            title
        }
        None => p.scripted_frame(given),
    };
    // The title's second is the play clock's (what the window draws), not
    // the run's last event's.
    let _ = changed;
    *title = match p.play_from_stage(seen.t) {
        // --play-from: the seek's progress, not the second it goes to.
        Some(stage @ crate::play::FromStage::Preparing { .. }) => crate::play::from_words(stage),
        _ => p.title_at(play_clock),
    };
    if play_clock != drawn.clock.0 || paused || seen.feet.is_none() {
        drawn.clock = (play_clock, None);
    } else if drawn.clock.1.is_none() {
        drawn.clock.1 = Some(std::time::Instant::now());
    }
    drawn.cast_second = Some(crate::clip::cast_second(
        play_clock,
        drawn.clock.1.map(|i| i.elapsed().as_secs_f64()),
        crate::clip::CAST_LEAD_MOST,
        go,
    ));
    if let Some(feet) = seen.feet {
        // --play-keys: the camera looks where the person looks (the walker
        // takes the look a frame or so later).
        let look = person.as_ref().map(|x| (x.person.heading, x.person.pitch));
        let state = FlyState {
            eye: [
                feet[0],
                feet[1],
                feet[2] + fo4_walk::Params::PROVISIONAL.eye_height,
            ],
            yaw: match look {
                Some((h, _)) => h.to_radians(),
                None => seen.heading.map_or(fly.state.yaw, f64::to_radians),
            },
            pitch: look
                .map_or(seen.pitch, |l| l.1)
                .to_radians()
                .clamp(-crate::fly::MAX_PITCH, crate::fly::MAX_PITCH),
        };
        if let Ok(pose) = fly_pose(&state) {
            fly.state = state;
            for mut t in &mut cameras {
                t.translation = pose.0;
                t.rotation = pose.1;
            }
            // The title names the eye this frame draws from.
            readout.text = readout_with_eye(&readout.text, state.eye);
        }
    }
    // Not while the old scene leaves and the new one uploads.
    if drawn.uploading.is_none() && drawn.held.is_none() {
        play_live(p, drawn, None, &mut instances);
        if let Some(pp) = platforms.as_deref_mut() {
            follow_platforms(&seen, pp, &mut instances, skins.is_some());
        }
        // `--draw-cast-settles`: the places whose ground the play thread
        // is asked for.
        let asks: std::collections::BTreeMap<fo4_plugin::FormKey, [f64; 3]> = casts
            .iter()
            .filter(|(_, c, _)| c.settle)
            .filter_map(|(_, c, _)| c.place.clone())
            .collect();
        // `--draw-cast-walk-ground`: a walking actor's ground is asked
        // where it stood on its way the frame before.
        let mut asks = asks;
        asks.extend(drawn.walk_asks.iter().map(|(k, q)| (k.clone(), *q)));
        let settles = !asks.is_empty();
        if settles || !seen.ground_asked.is_empty() {
            p.ask_ground(asks);
        }
        if !seen.platforms.is_empty() || settles {
            ride_cast(&seen, &mut drawn.feet, &mut drawn.settled, &mut casts);
        }
        clear_cast(&seen, &mut drawn.cleared, &mut casts);
        if let (false, Some(second)) = (
            drawn.walks.is_empty() && drawn.walking.is_empty(),
            drawn.cast_second,
        ) {
            let ground = drawn.walk_ground;
            walk_cast(&seen, drawn, second, ground, &mut casts);
        }
        if let Some(w) = watch.as_deref_mut() {
            watch_play(&seen, w, &casts, doors.as_deref());
        }
        if let Some(pd) = doors.as_deref_mut() {
            follow_doors(p, &seen, pd, &mut instances, &mut meshes);
        }
        if let Some(pl) = leaves.as_deref_mut() {
            follow_leaves(p, &seen, pl, &mut instances);
        }
        if let Some(ps) = skins.as_deref_mut() {
            follow_skins(&seen, ps, &mut meshes);
        }
        if let Some(pt) = terrain.as_deref_mut() {
            follow_terrain(&seen, pt, &mut meshes, &mut instances);
        }
        if let (Some(x), Some(l)) = (exposure.as_deref_mut(), lights.as_deref()) {
            expose_view(&seen, x, skins.as_deref(), &instances, l, &mut buffers);
        }
    }
    // --timeline-cast: the run's actors of the drawn cell, built again on
    // the cast's thread when what decides them changed.
    if ready {
        p.cast_ask(&seen);
    }
    // The first cell read again on the play data thread, once.
    p.prepare();
    if let Some(c) = p.cast_done() {
        println!("play: cast at {:.3} s of the run: {}", seen.t, c.line);
        for d in &c.details {
            println!("play: cast: {d}");
        }
        drawn.standins = c.standins;
        commands.insert_resource(PendingCast(
            c.gpu,
            None,
            std::time::Instant::now(),
            c.clips,
            c.walks,
        ));
        if let Some(h) = drawn.held.as_mut() {
            h.3 = true;
        }
    }
    // --play-shots: the frame each time the run passes a multiple of the
    // period, once the scene is drawn.
    let shots = &mut drawn.shots;
    if let Some((dir, every)) = p.shots() {
        if let Some((at, s)) = &shots.asked {
            let image = shots.captured.lock().ok().and_then(|mut c| c.take());
            if let Some(image) = image {
                let file = match shots.hold_name.take() {
                    Some(n) => format!("{dir}/{n}"),
                    None => format!("{dir}/t{at:07.1}.jpg"),
                };
                let root = p.data_root().map(std::path::PathBuf::from);
                let (at, s) = (*at, s.clone());
                // Encoded and written on a thread of its own (viewer
                // policy): a frame's PNG took 0.7 to 1.0 s on the window's
                // frame loop. JPEG at quality 80 (viewer policy: a person
                // looks at these frames; nothing compares them).
                let write = move || {
                    match capture_jpeg(image).and_then(|(bytes, size)| {
                        use std::io::Write;
                        crate::load::output_file(&file, root.as_deref())
                            .map_err(|e| e.to_string())?
                            .write_all(&bytes)
                            .map(|()| size)
                            .map_err(|e| format!("{file}: {e}"))
                    }) {
                        Ok(size) => println!(
                            "play: frame {file} ({}x{}) at {:.3} s of the run (asked {at} s): cell {}, feet {:?}, heading {:?}, pitch {}",
                            size[0],
                            size[1],
                            s.t,
                            s.cell.as_ref().map(fo4_scene::timeline::key_text).unwrap_or_default(),
                            s.feet,
                            s.heading,
                            s.pitch
                        ),
                        Err(e) => eprintln!("play: frame capture: {e}"),
                    }
                };
                match std::thread::Builder::new()
                    .name("fo4-view play shot".into())
                    .spawn(write)
                {
                    Ok(h) => shots.writing.push(h),
                    Err(e) => eprintln!("play: frame capture: {e}"),
                }
                shots.writing.retain(|h| !h.is_finished());
                shots.asked = None;
                shots.written += 1;
            }
        } else if let Some(from) = p.play_from_pending().filter(|_| seen.done.is_none()) {
            // --play-from: no frame before the window's pace takes over
            // (but the hold shots, measurement only: the seek's curtain
            // and the wait for a key).
            shots.next = p
                .next_shot(from - 1e-6)
                .unwrap_or(((from / every).floor() + 1.0) * every);
            if let Some(period) = hold_shot_every().filter(|_| seen.feet.is_some()) {
                if shots
                    .hold_last
                    .is_none_or(|l| l.elapsed().as_secs_f64() >= period)
                {
                    let slot = shots.captured.clone();
                    commands.spawn(Screenshot::primary_window()).observe(
                        move |shot: On<ScreenshotCaptured>| {
                            if let Ok(mut slot) = slot.lock() {
                                *slot = Some(shot.event().image.clone());
                            }
                        },
                    );
                    shots.hold_n += 1;
                    shots.hold_name =
                        Some(format!("t{:07.1}-h{:03}-from.jpg", seen.t, shots.hold_n));
                    shots.hold_last = Some(std::time::Instant::now());
                    shots.asked = Some((seen.t, seen.clone()));
                }
            }
        } else if ready
            && seen.feet.is_some()
            && (seen.t >= shots.next || seen.done.is_some() && !shots.last)
        {
            let slot = shots.captured.clone();
            commands.spawn(Screenshot::primary_window()).observe(
                move |shot: On<ScreenshotCaptured>| {
                    if let Ok(mut slot) = slot.lock() {
                        *slot = Some(shot.event().image.clone());
                    }
                },
            );
            let at = if seen.done.is_some() {
                shots.last = true;
                seen.t
            } else {
                shots.next
            };
            shots.asked = Some((at, seen.clone()));
            shots.next = p
                .next_shot(seen.t)
                .unwrap_or(((seen.t / every).floor() + 1.0) * every);
        } else if let Some(period) = hold_shot_every().filter(|_| {
            (!ready || seen.t < shots.after_until)
                && seen.feet.is_some()
                && seen.done.is_none()
                && p.play_from_pending().is_none()
        }) {
            if shots
                .hold_last
                .is_none_or(|l| l.elapsed().as_secs_f64() >= period)
            {
                let slot = shots.captured.clone();
                commands.spawn(Screenshot::primary_window()).observe(
                    move |shot: On<ScreenshotCaptured>| {
                        if let Ok(mut slot) = slot.lock() {
                            *slot = Some(shot.event().image.clone());
                        }
                    },
                );
                shots.hold_n += 1;
                shots.hold_name = Some(format!("t{:07.1}-h{:03}.jpg", seen.t, shots.hold_n));
                shots.hold_last = Some(std::time::Instant::now());
                shots.asked = Some((seen.t, seen.clone()));
            }
        }
    }
    if let Some(done) = &seen.done {
        let shot_due = p.shots().is_some() && (shots.asked.is_some() || !shots.last);
        if !shot_due && drawn.uploading.is_none() {
            // The frames being written are written before the window closes.
            for h in std::mem::take(&mut shots.writing) {
                let _ = h.join();
            }
            match done {
                Ok(()) => println!(
                    "play: the scripted run is done at {:.3} s; the window closes",
                    seen.t
                ),
                Err(e) => eprintln!("play: the scripted run failed: {e}"),
            }
            let _ = CLOSE_ASKED.set(std::time::Instant::now());
            // Since W2h: the run's outputs are written; the process exits
            // after this frame's last line without dropping its world
            // ([`exit_after_frame`]).
            if done.is_ok() && crate::play::leave_at_close() {
                commands.insert_resource(ExitAfterFrame);
            }
            exit.write(AppExit::Success);
        }
    }
    // --play-keys: what E would activate, and the clock's state.
    let aim = person
        .as_ref()
        .map(|_| seen.aim.as_deref().unwrap_or("nothing within reach"));
    let paused = person.as_ref().is_some_and(|x| x.person.paused);
    let ended = person.as_ref().is_some_and(|x| x.person.ended);
    readout.text = play_readout(&readout.text, p.jump(), title, aim, paused, ended);
}

/// What the title says while the run writes its outputs after the
/// person's Escape (it took up to 52 s on a two-core machine; Windows
/// step 3 and W2).
#[cfg(feature = "script-event")]
pub const SAVING_TITLE: &str =
    "input ended: saving the run's outputs (the window closes when they are written)";

/// The play window's title: the saving state once the input ended, then
/// the measured preset and the jump (`jump`), then the camera's readout
/// (`base`), the run's title (`run`), what E would activate (`aim`, with
/// `--play-keys`) and the pause. Viewer policy since W2: a title bar
/// shows its start, and at 960 by 540 the saving state, the preset and
/// the jump, last before, fell off its right edge; every part is kept.
#[cfg(feature = "script-event")]
fn play_readout(
    base: &str,
    jump: Option<&str>,
    run: &str,
    aim: Option<&str>,
    paused: bool,
    ended: bool,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if ended {
        parts.push(SAVING_TITLE.to_string());
    }
    parts.extend(jump.map(str::to_string));
    parts.push(base.to_string());
    if !run.is_empty() {
        parts.push(run.to_string());
    }
    if let Some(a) = aim {
        parts.push(format!("E: {a}"));
        if paused {
            parts.push("paused (P resumes)".to_string());
        }
    }
    parts.join(" | ")
}

/// Texture and mesh bytes uploaded per frame at most for streamed cells
/// (one item at least), as for the start-up scene.
const STREAM_BATCH_BYTES: u64 = UPLOAD_BATCH_BYTES as u64;

/// The moving grid, each frame: sends the cell under the player (the
/// walker's feet, or the eye when flying) when it changed, applies the
/// messages of the loading thread in order, as many cells as the waiting
/// list has room for ([`crate::cells::take_messages`]; a cell's collision becomes
/// walkable at once; a dropped cell is despawned and data no cell uses any
/// more is freed), then uploads the waiting cells' data, a bounded batch
/// per frame, and spawns each cell once its data is on the GPU.
fn stream_cells(world: &mut World) {
    let Some(mut stream) = world.remove_resource::<Stream>() else {
        return;
    };
    let result = stream_frame(world, &mut stream);
    world.insert_resource(stream);
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(2);
    }
}

fn mib(n: u64) -> f64 {
    n as f64 / f64::from(1u32 << 20)
}

fn stream_frame(world: &mut World, stream: &mut Stream) -> Result<(), String> {
    let point = match world.get_resource::<Walk>().and_then(|w| w.active.as_ref()) {
        Some(view) => view.character.feet,
        None => world.resource::<Fly>().state.eye,
    };
    if let Some(c) = crate::stream::cell_at(point[0], point[1]) {
        if stream.sent != Some(c) {
            println!("stream: centre {},{}", c[0], c[1]);
            // A closed channel means the loading thread stopped; its
            // message says why, or `take_messages` that it said nothing.
            let _ = stream.centres.send(c);
            stream.sent = Some(c);
        }
    }
    // No more cells than the waiting list has room for; a loading thread
    // that stopped without a message is an error.
    let room = crate::cells::WAITING.saturating_sub(stream.live.waiting.len());
    let messages: Vec<Message> = {
        let rx = stream.messages.lock().map_err(|_| "StreamChannelLock")?;
        crate::cells::take_messages(&rx, room)?
    };
    for m in messages {
        match m {
            Message::Load(piece) => {
                let r = &piece.report;
                println!(
                    "stream: cell {},{} {} loaded in {:.3} s (worker: {}): {} placements, {} omitted, terrain {}, {} triangles, {} new assets ({:.1} MiB), {} shared; credits {:.1} MiB",
                    piece.grid[0],
                    piece.grid[1],
                    r.outcome,
                    r.seconds,
                    crate::cells::Phases::line(&r.phases),
                    r.placements,
                    r.omitted,
                    r.terrain,
                    r.triangles,
                    r.new_assets,
                    mib(r.new_bytes),
                    r.shared_assets,
                    mib(r.credits),
                );
                let old = match world.get_resource_mut::<Walk>() {
                    Some(mut walk) => stream.live.receive(*piece, &mut walk.space)?,
                    None => stream
                        .live
                        .receive(*piece, &mut fo4_walk::WorldSet::new())?,
                };
                for e in old {
                    world.despawn(e);
                }
            }
            Message::Drop { grid, credits } => {
                let entities = match world.get_resource_mut::<Walk>() {
                    Some(mut walk) => stream.live.drop_cell(grid, &mut walk.space),
                    None => stream.live.drop_cell(grid, &mut fo4_walk::WorldSet::new()),
                };
                let n = entities.len();
                for e in entities {
                    world.despawn(e);
                }
                println!(
                    "stream: cell {},{} dropped ({n} entities); credits {:.1} MiB; {} meshes and {} textures held",
                    grid[0],
                    grid[1],
                    mib(credits),
                    stream.live.meshes.len(),
                    stream.live.textures.len(),
                );
            }
            Message::Failed(e) => return Err(e),
            Message::Ready(_) => {}
        }
    }
    upload_waiting(world, &mut stream.live)
}

fn handle_of<D, H>(slot: Option<&Slot<D, H>>) -> Result<&H, String> {
    match slot {
        Some(Slot::Ready(h)) => Ok(h),
        _ => Err("StreamDataNotUploaded".into()),
    }
}

/// Uploads the data of the waiting cells in arrival order, at most
/// [`STREAM_BATCH_BYTES`] per frame, and spawns each cell whose data is
/// all on the GPU.
fn upload_waiting(world: &mut World, live: &mut Live) -> Result<(), String> {
    let mut bytes = 0u64;
    while let Some(&grid) = live.waiting.front() {
        let Some(cell) = live.cells.get_mut(&grid) else {
            live.waiting.pop_front();
            continue;
        };
        cell.frames += 1;
        let (mesh_keys, texture_keys) = (cell.meshes.clone(), cell.textures.clone());
        for k in &texture_keys {
            let Some(slot) = live.textures.get_mut(k) else {
                return Err("StreamTextureNotHeld".into());
            };
            if let Slot::Waiting(t) = slot {
                if bytes > 0 && bytes + k.bytes > STREAM_BATCH_BYTES {
                    return Ok(());
                }
                if matches!(t.format, TexelFormat::Blocks(_)) && !samples_blocks(world) {
                    return Err("GpuWithoutBcTextures: this device cannot sample block-compressed textures; use --reference-textures".into());
                }
                bytes += k.bytes;
                let image = bevy_image(t);
                *slot = Slot::Ready(world.resource_mut::<Assets<Image>>().add(image));
            }
        }
        for k in &mesh_keys {
            let Some(slot) = live.meshes.get_mut(k) else {
                return Err("StreamMeshNotHeld".into());
            };
            if let Slot::Waiting(m) = slot {
                if bytes > 0 && bytes + k.bytes > STREAM_BATCH_BYTES {
                    return Ok(());
                }
                bytes += k.bytes;
                let mesh = bevy_mesh(std::mem::take(m));
                *slot = Slot::Ready(world.resource_mut::<Assets<Mesh>>().add(mesh));
            }
        }
        let meshes: Vec<Handle<Mesh>> = mesh_keys
            .iter()
            .map(|k| handle_of(live.meshes.get(k)).cloned())
            .collect::<Result<_, _>>()?;
        let images: Vec<Handle<Image>> = texture_keys
            .iter()
            .map(|k: &AssetKey| handle_of(live.textures.get(k)).cloned())
            .collect::<Result<_, _>>()?;
        let Live {
            cells, materials, ..
        } = &mut *live;
        let Some(cell) = cells.get_mut(&grid) else {
            continue;
        };
        // One material per surface identity, shared with every spawned
        // cell drawing the same surface, so that instances of different
        // cells batch as in one joined scene.
        let mut handles = Vec::with_capacity(cell.surfaces.len());
        for (surface, id) in cell.surfaces.iter().zip(&cell.surface_ids) {
            let handle = if materials.acquire(id) {
                materials.get(id).cloned().ok_or("StreamMaterialNotHeld")?
            } else {
                let image = images
                    .get(surface.texture)
                    .cloned()
                    .ok_or("StreamSurfaceTexture")?;
                let palette = match surface.palette {
                    Some(p) => Some(images.get(p).cloned().ok_or("StreamSurfaceTexture")?),
                    None => None,
                };
                let lights = match world.get_resource::<LightBuffer>() {
                    Some(b) => b.0.clone(),
                    None => insert_light_buffer(world, None),
                };
                let soft = soft_depth_buffer(world, None);
                let h = world
                    .resource_mut::<Assets<SurfaceMaterial>>()
                    .add(surface_material(
                        surface, image, palette, lights, soft, false, 0,
                    ));
                materials.insert(*id, h.clone());
                h
            };
            handles.push(handle);
        }
        let mut bundles = Vec::with_capacity(cell.instances.len());
        for i in &cell.instances {
            let (Some(mesh), Some(material)) = (meshes.get(i.mesh), handles.get(i.surface)) else {
                return Err("StreamInstanceIndex".into());
            };
            bundles.push(instance_bundle(mesh.clone(), material.clone(), i, 0));
        }
        cell.entities = world.spawn_batch(bundles).collect();
        cell.spawned = true;
        println!(
            "stream: cell {},{} drawn: {} instances, uploaded over {} frames, {:.0} ms after it arrived",
            grid[0],
            grid[1],
            cell.instances.len(),
            cell.frames,
            cell.received.elapsed().as_secs_f64() * 1e3,
        );
        live.waiting.pop_front();
    }
    Ok(())
}

/// Windowed viewer whose loaded grid follows the player: `stream` talks to
/// the loading thread ([`crate::cells::worker`]), which has already
/// answered that it is ready. Walking starts at once; the walker waits
/// over a cell that has not arrived yet.
pub fn window_stream(
    stream: Stream,
    start: FlyState,
    settings: FlySettings,
    clear: [f32; 4],
    aids: Aids,
) -> Result<(), String> {
    fly_pose(&start)?;
    let view = WalkView::from_fly(
        start,
        fo4_walk::Params::PROVISIONAL,
        fo4_walk::Settings::DEFAULT,
    )?;
    let mut app = App::new();
    app.insert_resource(Walk {
        space: fo4_walk::WorldSet::new(),
        active: Some(view),
    })
    .insert_resource(stream)
    .add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(primary_window()),
                ..default()
            })
            .set(render_plugin(false))
            .set(stream_pbr()),
    )
    .add_plugins(ViewerPlugin)
    .insert_resource(Fly {
        state: start,
        settings,
        start,
        start_walking: true,
    })
    .init_resource::<Readout>()
    // No scene to upload at start: the camera is spawned at once.
    .insert_resource(PendingScene(GpuScene::default(), clear, None))
    .add_systems(
        Update,
        (spawn_window_scene, stream_cells, fly_camera, show_readout).chain(),
    );
    aids.add_to(&mut app);
    app.run();
    window_ended()
}

/// `FO4_VIEW_CPU_INSTANCES=1` (measurement only): the window that loads
/// once builds its per-instance data on the CPU, as the moving grid's
/// does ([`stream_pbr`]). Measured on the Windows step's machine: that
/// window then drew none of its opaque surfaces (an offscreen frame of
/// synthetic cells on the Mac draws only the blended ones too), so it is
/// no way out of the GPU-built path's costs.
fn cpu_instances() -> bool {
    std::env::var("FO4_VIEW_CPU_INSTANCES").is_ok_and(|v| v == "1")
}

/// Whether the window's cameras draw without indirect draws
/// (`NoIndirectDrawing`, as the headless frames do; the per-instance data
/// is still built on the GPU) and, on Windows, without wgpu's
/// indirect-call validation ([`render_plugin`],
/// [`cameras_without_indirect`]): on Windows by default, elsewhere not;
/// `FO4_VIEW_NO_INDIRECT=1` or `0` says so on any system. Viewer policy,
/// measured on the Windows step's machine (an integrated GPU sharing 8 GB,
/// Direct3D 12), the free-fly window held still on the opening's start
/// cell at 960x540: with indirect draws the process's GPU shared memory
/// grew 7.9 MB/s (private bytes 10.0 MB/s) while wgpu's allocator held a
/// flat total and wgpu's objects held flat counts, and a play session lost
/// the device after about three minutes; with the scene's camera alone
/// drawing directly it still grew 1.2 MB/s (1.8 MB/s), and a replay lost
/// the device after 13 minutes; without the validation as well it held
/// within 0.1 MB/s, at 57 frames a second instead of 36
/// (`docs/next-steps.md`, Windows step 2).
fn no_indirect() -> bool {
    match std::env::var("FO4_VIEW_NO_INDIRECT").as_deref() {
        Ok("1") => true,
        Ok("0") => false,
        _ => cfg!(windows),
    }
}

/// The PBR plugin of the window that loads once: Bevy's default (the
/// per-instance data built on the GPU) unless [`cpu_instances`].
fn window_pbr() -> bevy::pbr::PbrPlugin {
    if cpu_instances() {
        println!("window: per-instance data built on the CPU (FO4_VIEW_CPU_INSTANCES)");
        return stream_pbr();
    }
    bevy::pbr::PbrPlugin::default()
}

/// The moving grid window's PBR plugin: per-instance data built on the
/// CPU (`use_gpu_instance_buffer_builder: false`). With Bevy's GPU-built
/// instance data and a material per cell, cells despawned and spawned
/// again were measured to draw wrongly, and the frame took more than
/// twice the GPU time of the same cells loaded once (`spec/scene.md`,
/// "Drawing the moving grid"); the window that loads once keeps Bevy's
/// default.
pub(crate) fn stream_pbr() -> bevy::pbr::PbrPlugin {
    bevy::pbr::PbrPlugin {
        use_gpu_instance_buffer_builder: false,
        ..default()
    }
}

/// Measurement aids of the window (`--frame-log`, `--script-path`,
/// `--script-shots`); nothing runs without them.
#[derive(Default)]
pub struct Aids {
    /// `--draw-soft-effects`: the window's soft depth buffer and copy
    /// ([`SoftDepthBuffer`], [`SOFT_DEPTH_MAX_VIEW`]).
    pub soft_effects: bool,
    /// `--view-near UNITS` ([`ViewNear`]).
    pub view_near: Option<u32>,
    pub frame_log: Option<std::fs::File>,
    pub script: Option<Script>,
}
impl Aids {
    fn add_to(self, app: &mut App) {
        if self.soft_effects {
            soft_depth_buffer(app.world_mut(), Some(SOFT_DEPTH_MAX_VIEW));
            app.insert_resource(SoftEffectsOn);
        }
        if let Some(near) = self.view_near {
            app.insert_resource(ViewNear(near));
        }
        if let Some(file) = self.frame_log {
            app.insert_resource(FrameLog::new(file))
                .add_systems(First, frame_begin)
                .add_systems(Last, frame_end.in_set(FrameLogged));
        }
        if let Some(script) = self.script {
            app.insert_resource(script)
                .add_systems(Update, script_frame.after(fly_camera));
        }
    }
}

/// The set of `--frame-log`'s line of each frame (since W2h: the window's
/// process exits after it, [`exit_after_frame`]).
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
struct FrameLogged;

/// `--frame-log`: one tab-separated line per frame.
#[derive(Resource)]
struct FrameLog {
    out: std::io::BufWriter<std::fs::File>,
    frame: u64,
    /// When this frame's and the previous frame's updates began.
    begin: Option<std::time::Instant>,
    previous: Option<std::time::Instant>,
}
impl FrameLog {
    fn new(file: std::fs::File) -> Self {
        let mut out = std::io::BufWriter::new(file);
        use std::io::Write;
        let _ = writeln!(
            out,
            "frame\tunix_s\tinterval_ms\tupdate_ms\tcells\tuploading\tentities\tphase\tx\ty\tz\tplay_clock\tstood_for"
        );
        Self {
            out,
            frame: 0,
            begin: None,
            previous: None,
        }
    }
}

fn frame_begin(mut log: ResMut<FrameLog>) {
    log.previous = log.begin;
    log.begin = Some(std::time::Instant::now());
}

/// Writes the frame's line: the interval since the previous frame's
/// update began, the time from this update's start to its end, and what
/// is loaded.
fn frame_end(world: &mut World) {
    let entities = world.entities().count_spawned();
    let (cells, uploading) = world
        .get_resource::<Stream>()
        .map_or((0, 0), |s| (s.live.cells.len(), s.live.waiting.len()));
    let phase = world
        .get_resource::<Script>()
        .map_or("-", |s| s.phase.name());
    let point = match world.get_resource::<Walk>().and_then(|w| w.active.as_ref()) {
        Some(view) => view.character.feet,
        None => world.resource::<Fly>().state.eye,
    };
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64());
    // The scripted play's clock and why the window stood it this frame
    // (`-` when it did not, or no scripted play).
    #[cfg(feature = "script-event")]
    let (clock, stood) = world
        .get_resource::<Playing>()
        .map_or(("-".to_string(), "-"), |p| {
            (format!("{:.3}", p.2.clock.0), p.2.stood_for)
        });
    #[cfg(not(feature = "script-event"))]
    let (clock, stood) = ("-".to_string(), "-");
    let mut log = world.resource_mut::<FrameLog>();
    let now = std::time::Instant::now();
    let ms = |a: Option<std::time::Instant>, b: Option<std::time::Instant>| match (a, b) {
        (Some(a), Some(b)) => format!("{:.3}", b.duration_since(a).as_secs_f64() * 1e3),
        _ => "-".into(),
    };
    let line = format!(
        "{}\t{unix:.3}\t{}\t{}\t{cells}\t{uploading}\t{entities}\t{phase}\t{:.1}\t{:.1}\t{:.1}\t{clock}\t{stood}",
        log.frame,
        ms(log.previous, log.begin),
        ms(log.begin, Some(now)),
        point[0],
        point[1],
        point[2],
    );
    log.frame += 1;
    use std::io::Write;
    let _ = writeln!(log.out, "{line}");
}

/// A scripted run (`--script-path`, [`crate::script`]).
#[derive(Resource)]
pub struct Script {
    steer: Steer,
    phase: Phase,
    /// Set for one frame: return to the start pose as R does.
    restart: bool,
    /// Seconds not yet walked in whole ticks.
    clock: fo4_walk::StepClock,
    /// The start and return frames' files (`--script-shots`).
    shots: Option<[std::fs::File; 2]>,
    /// The camera pose of the start frame, also used for the return frame.
    pose: Option<Transform>,
    captured: Arc<Mutex<Option<Image>>>,
    requested: bool,
}
impl Script {
    pub fn new(path: Vec<[f64; 2]>, shots: Option<[std::fs::File; 2]>) -> Self {
        Self {
            steer: Steer::new(path),
            phase: Phase::Loading,
            restart: false,
            clock: fo4_walk::StepClock::default(),
            shots,
            pose: None,
            captured: Arc::new(Mutex::new(None)),
            requested: false,
        }
    }

    /// One frame of the scripted walk: whole ticks of the controller, each
    /// with the input the steering gives; the view looks along the walk.
    fn walk(&mut self, view: &mut WalkView, space: &fo4_walk::WorldSet<[i32; 2]>, dt: f64) {
        let tick = view.character.settings.tick;
        let n = self.clock.take(dt, tick);
        let mut stepped = 0.0;
        for _ in 0..n {
            let c = &mut view.character;
            match self.steer.input(c.feet, c.params.run_speed, tick) {
                Some(input) => {
                    c.tick(space, input);
                    view.look.yaw = input.heading;
                    stepped += tick;
                }
                None => {
                    self.clock.reset();
                    break;
                }
            }
        }
        view.recover(space, stepped);
        view.look.eye = view.character.eye();
    }
}

/// Whether the scene is drawn: the start-up scene spawned and, with the
/// moving grid, every cell within the loaded steps of the cell under the
/// player received and spawned.
fn drawn_around(world: &World) -> bool {
    if world.contains_resource::<PendingScene>() {
        return false;
    }
    let Some(stream) = world.get_resource::<Stream>() else {
        return true;
    };
    let point = match world.get_resource::<Walk>().and_then(|w| w.active.as_ref()) {
        Some(view) => view.character.feet,
        None => world.resource::<Fly>().state.eye,
    };
    let Some(c) = crate::stream::cell_at(point[0], point[1]) else {
        return false;
    };
    if !stream.live.waiting.is_empty() {
        return false;
    }
    let r = i64::from(stream.load);
    (-r..=r).all(|dy| {
        (-r..=r).all(|dx| {
            let g = [i64::from(c[0]) + dx, i64::from(c[1]) + dy];
            let Ok(g) = g
                .map(i32::try_from)
                .into_iter()
                .collect::<Result<Vec<_>, _>>()
            else {
                return true;
            };
            stream
                .live
                .cells
                .get(&[g[0], g[1]])
                .is_some_and(|cell| cell.spawned)
        })
    })
}

fn script_frame(world: &mut World) {
    let Some(mut script) = world.remove_resource::<Script>() else {
        return;
    };
    let result = script_step(world, &mut script);
    world.insert_resource(script);
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(2);
    }
}

/// A window capture as PNG bytes, and its size.
fn capture_png(image: Image) -> Result<(Vec<u8>, [u32; 2]), String> {
    let (rgba, size) = capture_rgba(image)?;
    let png = crate::load::png_rgba8(size, &rgba).map_err(|e| e.to_string())?;
    Ok((png, size))
}

/// A captured frame as a JPEG file at [`crate::jpeg::SHOT_QUALITY`].
#[cfg(feature = "script-event")]
fn capture_jpeg(image: Image) -> Result<(Vec<u8>, [u32; 2]), String> {
    let (rgba, size) = capture_rgba(image)?;
    let jpeg = crate::jpeg::encode_rgba8(size, &rgba, crate::jpeg::SHOT_QUALITY)?;
    Ok((jpeg, size))
}

/// A captured frame's RGBA8 pixels and size.
fn capture_rgba(image: Image) -> Result<(Vec<u8>, [u32; 2]), String> {
    let size = [image.width(), image.height()];
    let bgra = match image.texture_descriptor.format {
        TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb => true,
        TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb => false,
        f => return Err(format!("UnexpectedCaptureFormat: {f:?}")),
    };
    let mut rgba = image.data.ok_or("EmptyCapture")?;
    if bgra {
        for p in rgba.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
        }
    }
    Ok((rgba, size))
}

fn script_step(world: &mut World, s: &mut Script) -> Result<(), String> {
    match s.phase {
        Phase::Loading => {
            if drawn_around(world) {
                println!("script: start drawn");
                s.phase = Phase::Start(0);
            }
        }
        Phase::Walking => {
            if s.steer.done() {
                println!(
                    "script: walked, {} waypoints given up; back to the start pose",
                    s.steer.missed
                );
                s.restart = true;
                s.phase = Phase::Returning;
            }
        }
        Phase::Returning => {
            if drawn_around(world) {
                println!("script: return drawn");
                s.phase = Phase::Return(0);
            }
        }
        Phase::Start(n) | Phase::Return(n) => {
            let start = matches!(s.phase, Phase::Start(_));
            if n < SETTLE_FRAMES {
                s.phase = if start {
                    Phase::Start(n + 1)
                } else {
                    Phase::Return(n + 1)
                };
                return Ok(());
            }
            // The same camera pose for both frames: the settled start pose.
            let mut cameras = world.query_filtered::<&mut Transform, With<FlyCamera>>();
            if s.pose.is_none() {
                s.pose = cameras.iter(world).next().copied();
            }
            if let Some(pose) = s.pose {
                for mut t in cameras.iter_mut(world) {
                    *t = pose;
                }
            }
            let next = if start { Phase::Walking } else { Phase::Done };
            let Some(files) = s.shots.as_mut() else {
                s.phase = next;
                return Ok(());
            };
            if !s.requested {
                let slot = s.captured.clone();
                world.spawn(Screenshot::primary_window()).observe(
                    move |shot: On<ScreenshotCaptured>| {
                        if let Ok(mut slot) = slot.lock() {
                            *slot = Some(shot.event().image.clone());
                        }
                    },
                );
                s.requested = true;
                return Ok(());
            }
            let Some(image) = s.captured.lock().map_err(|_| "ScreenshotLock")?.take() else {
                return Ok(());
            };
            s.requested = false;
            let (png, size) = capture_png(image)?;
            use std::io::Write;
            files[usize::from(!start)]
                .write_all(&png)
                .map_err(|e| e.to_string())?;
            println!(
                "script: {} frame captured ({}x{})",
                if start { "start" } else { "return" },
                size[0],
                size[1]
            );
            s.phase = next;
        }
        Phase::Done => {
            world.write_message(AppExit::Success);
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "gpu_churn_tests.rs"]
mod churn_tests;

#[cfg(test)]
mod tests {
    /// W3: the loading caption's wait is no shorter than the longest a
    /// session measured (4 min 29 s from launch to the keys on the
    /// two-core machine).
    #[test]
    fn the_loading_caption_says_no_less_than_the_longest_wait_seen() {
        let said = super::LOADING_TITLE;
        assert!(said.contains("up to five minutes"), "{said}");
        assert!(!said.contains('\u{2014}') && !said.contains('\u{2013}'));
    }

    #[test]
    fn the_soft_depth_header_keeps_every_backends_copy_alignment() {
        // Direct3D 12's placement alignment; the shader reads the same.
        assert_eq!(SOFT_DEPTH_HEADER_BYTES % 512, 0);
        let words = format!(
            "const SOFT_DEPTH_HEADER_WORDS: u32 = {}u;",
            SOFT_DEPTH_HEADER_BYTES / 4
        );
        assert!(include_str!("surface.wesl").contains(&words), "{words}");
    }

    #[test]
    fn the_window_setting_reads_a_size_and_novsync() {
        assert_eq!(window_setting("960x540"), Some((Some([960, 540]), false)));
        assert_eq!(
            window_setting("1280X720, novsync"),
            Some((Some([1280, 720]), true))
        );
        assert_eq!(window_setting("novsync"), Some((None, true)));
        for bad in ["", "960", "0x540", "960x540,1280x720", "fast"] {
            assert_eq!(window_setting(bad), None, "{bad}");
        }
    }

    /// W2h: wgpu's small blocks unless `large` is asked.
    #[test]
    fn the_gpu_blocks_are_small_unless_large_is_asked() {
        use bevy::render::settings::MemoryHints;
        assert!(matches!(super::gpu_blocks(None), MemoryHints::MemoryUsage));
        assert!(matches!(
            super::gpu_blocks(Some("small")),
            MemoryHints::MemoryUsage
        ));
        assert!(matches!(
            super::gpu_blocks(Some("large")),
            MemoryHints::Performance
        ));
    }

    #[test]
    fn the_render_size_reads_a_size_alone() {
        assert_eq!(render_size_setting("640x360"), Some([640, 360]));
        for bad in ["", "novsync", "640x360,novsync", "640", "0x360"] {
            assert_eq!(render_size_setting(bad), None, "{bad}");
        }
    }

    /// A render error's description on several lines (as wgpu gives a
    /// validation error) reads as one line in the log and the record.
    #[test]
    fn a_render_error_reads_on_one_line() {
        assert_eq!(
            one_line("Validation Error\n\nCaused by:\n  In Device::create_buffer\n    too small\n"),
            "Validation Error Caused by: In Device::create_buffer too small"
        );
        assert_eq!(one_line("  \n "), "");
    }
    use super::*;

    /// The surface shader takes no screen derivative of the f32 world
    /// position: far from the origin its rounding is a few hundredths of a
    /// pixel's span and drew the light in screen-column streaks (the GPU
    /// test `a_close_wall_far_from_the_origin_is_lit_without_column_streaks`
    /// draws it).
    #[test]
    fn the_surface_shader_takes_no_derivative_of_the_world_position() {
        let shader = include_str!("surface.wesl");
        for d in ["dpdx", "dpdy", "fwidth"] {
            for (i, _) in shader.match_indices(d) {
                let call = &shader[i..shader[i..].find(')').map_or(shader.len(), |e| i + e)];
                assert!(!call.contains("world_position"), "{call}");
            }
        }
    }

    /// The cell before a load of another space stays drawn until the
    /// walker stands in the loaded cell (the 24th session's A: for ten
    /// frames after the lower shaft spawned the camera still stood at the
    /// upper shaft's eye, with the upper shaft already gone: a black view),
    /// or until it waited two wall seconds.
    #[cfg(feature = "script-event")]
    #[test]
    fn the_cell_before_another_space_stays_until_the_walker_stands_in_the_new_one() {
        let k = |id: u32| fo4_plugin::FormKey {
            plugin: "a.esm".into(),
            object_id: id,
        };
        assert!(!leaving_done(Some(&k(1)), &k(2), 0.1));
        assert!(!leaving_done(None, &k(2), 0.1));
        assert!(leaving_done(Some(&k(2)), &k(2), 0.0));
        assert!(leaving_done(Some(&k(1)), &k(2), LEAVING_MAX));
    }

    /// The 46th F's window peaked at 5285 MB at the later start's
    /// hand-over, the cell drawn at the window's start held beside the
    /// hand-over cell's load: behind the curtain the cell drawn goes as the
    /// next is asked; at the hand-over or after, it stays until the walker
    /// stands in the new one (forty-eighth round).
    #[cfg(feature = "script-event")]
    #[test]
    fn behind_a_later_starts_curtain_the_cell_drawn_goes_as_the_next_is_asked() {
        use crate::play::FromStage;
        assert!(curtain_drops(Some(FromStage::Preparing {
            now: 3205.9,
            at: 3206.0
        })));
        assert!(!curtain_drops(Some(FromStage::Ready)));
        assert!(!curtain_drops(None));
    }

    /// A cell loading in the space drawn does not stand the play clock (the
    /// 35th session's A: the picture stood at each grid square's load in
    /// town); a walker in a space the window has not drawn yet, a cell of
    /// another space held for its cast, and the start do.
    #[cfg(feature = "script-event")]
    #[test]
    fn a_load_in_the_space_drawn_lets_the_play_clock_run() {
        let k = |id: u32| fo4_plugin::FormKey {
            plugin: "a.esm".into(),
            object_id: id,
        };
        assert!(!drawing_holds(Some(&k(1)), Some(&k(1)), false));
        assert!(drawing_holds(Some(&k(2)), Some(&k(1)), false));
        assert!(drawing_holds(Some(&k(1)), Some(&k(1)), true));
        assert!(drawing_holds(Some(&k(1)), None, false));
        assert!(drawing_holds(None, None, false));
    }

    /// A scene's meshes are added a batch a frame, one mesh at least, the
    /// batch within the budget.
    #[test]
    fn meshes_are_added_a_batch_a_frame() {
        let mesh = |n: usize| GpuMesh {
            positions: vec![[0.0; 3]; n],
            uvs: vec![[0.0; 2]; n],
            colors: None,
            normals: None,
            indices: vec![0; n],
        };
        // 22 bytes a vertex with its index.
        assert_eq!(mesh_bytes(&mesh(10)), 220);
        let scene = GpuScene {
            meshes: vec![mesh(10), mesh(10), mesh(100), mesh(1)],
            ..GpuScene::default()
        };
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(bevy::asset::AssetPlugin::default())
            .init_asset::<Mesh>();
        let mut up = Uploaded {
            meshes: Vec::new(),
            images: Vec::new(),
            kept: None,
            shared: (0, 0),
        };
        let mut scene = scene;
        let world = app.world_mut();
        assert!(!upload_mesh_batch(world, &mut scene, &mut up, 500));
        assert_eq!(up.meshes.len(), 2);
        // One mesh above the budget still goes, alone.
        assert!(!upload_mesh_batch(world, &mut scene, &mut up, 500));
        assert_eq!(up.meshes.len(), 3);
        assert!(upload_mesh_batch(world, &mut scene, &mut up, 500));
        assert_eq!(up.meshes.len(), 4);
        // Kept whole by default.
        assert!(scene.meshes.iter().all(|m| !m.positions.is_empty()));
    }

    /// The 37th A's town loads held the new cell's textures beside the
    /// drawn cell's, most of them the same: a texture whose content key
    /// matches one uploaded and still alive takes its image; one with no
    /// key, or a new content, is uploaded.
    #[test]
    fn a_texture_drawn_already_is_not_uploaded_again() {
        let texture = |byte: u8| GpuTexture {
            width: 4,
            height: 4,
            levels: 1,
            format: TexelFormat::Blocks(fo4_render::BlockFormat::Bc1),
            opaque: false,
            bytes: vec![byte; 8],
        };
        let scene = |bytes: &[u8], keyed: bool| {
            let textures: Vec<GpuTexture> = bytes.iter().map(|b| texture(*b)).collect();
            let texture_keys = if keyed {
                textures.iter().map(crate::stream::texture_key).collect()
            } else {
                Vec::new()
            };
            GpuScene {
                textures,
                texture_keys,
                ..GpuScene::default()
            }
        };
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(bevy::asset::AssetPlugin::default())
            .init_asset::<Image>();
        let world = app.world_mut();
        let empty = || Uploaded {
            meshes: Vec::new(),
            images: Vec::new(),
            kept: None,
            shared: (0, 0),
        };
        let mut a = scene(&[1, 2], true);
        let mut ua = empty();
        assert!(upload_textures(world, &mut a, &mut ua));
        let mut b = scene(&[2, 3], true);
        let mut ub = empty();
        assert!(upload_textures(world, &mut b, &mut ub));
        assert_eq!(ub.images[0].id(), ua.images[1].id());
        assert_ne!(ub.images[1].id(), ua.images[0].id());
        assert_eq!(ub.shared, (1, 8));
        assert_eq!(world.resource::<Assets<Image>>().len(), 3);
        // Without keys every texture is uploaded.
        let mut c = scene(&[2], false);
        let mut uc = empty();
        assert!(upload_textures(world, &mut c, &mut uc));
        assert_eq!(uc.shared, (0, 0));
        assert_eq!(world.resource::<Assets<Image>>().len(), 4);
    }

    /// The 37th A's town loads: a scene's mesh data was held twice while it
    /// uploaded. A mesh not read after the spawn moves into its upload; one
    /// a skinned platform or the kept terrain reads again stays.
    #[test]
    fn a_meshs_data_moves_into_its_upload_unless_read_after_the_spawn() {
        let mesh = |n: usize| GpuMesh {
            positions: vec![[0.0; 3]; n],
            uvs: vec![[0.0; 2]; n],
            colors: None,
            normals: None,
            indices: vec![0; n],
        };
        let mut scene = GpuScene {
            meshes: vec![mesh(10), mesh(20), mesh(30)],
            ..GpuScene::default()
        };
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(bevy::asset::AssetPlugin::default())
            .init_asset::<Mesh>();
        let mut up = Uploaded {
            meshes: Vec::new(),
            images: Vec::new(),
            kept: Some([1].into_iter().collect()),
            shared: (0, 0),
        };
        assert!(upload_mesh_batch(
            app.world_mut(),
            &mut scene,
            &mut up,
            usize::MAX
        ));
        assert_eq!(up.meshes.len(), 3);
        assert!(scene.meshes[0].positions.is_empty() && scene.meshes[2].indices.is_empty());
        assert_eq!(scene.meshes[1].positions.len(), 20);
        let meshes = app.world().resource::<Assets<Mesh>>();
        let n = |h: &Handle<Mesh>| meshes.get(h).map(|m| m.count_vertices());
        assert_eq!(n(&up.meshes[0]), Some(10));
        assert_eq!(n(&up.meshes[2]), Some(30));
    }

    /// The status line's causes are named in the log as they change (the
    /// 26th session's B: its last frame said loading with nothing loading).
    #[cfg(feature = "script-event")]
    #[test]
    fn the_status_lines_causes_are_named_in_order() {
        assert_eq!(status_causes(&[("a", false), ("b", false)]), "");
        assert_eq!(
            status_causes(&[("a", true), ("b", false), ("c", true)]),
            "a, c"
        );
    }

    #[test]
    fn projection_update_follows_reference_slopes_only_when_asked() {
        let frustum = fo4_scene::camera::reference_frustum([1280, 720]);
        let mut fixed = ViewerProjection {
            frustum,
            follow_aspect: false,
        };
        fixed.update(100., 100.);
        assert_eq!(fixed.frustum, frustum);
        let mut window = ViewerProjection {
            frustum,
            follow_aspect: true,
        };
        window.update(1280., 720.);
        assert_eq!(window.frustum, frustum);
        window.update(800., 600.);
        let (_, top) = fo4_scene::camera::reference_slopes([800, 600]);
        assert_eq!(window.frustum[2], top);
        assert_eq!(window.frustum[3], -top);
        assert_eq!(window.far(), 12000.);
    }

    #[test]
    fn fly_pose_matches_the_cpu_camera_pose() {
        let state = FlyState::from_eye_look([0., 153.6, 104.49], [70.7, 224.3, 104.49]).unwrap();
        let (t, r) = fly_pose(&state).unwrap();
        assert_eq!(t, Vec3::new(0., 104.49, -153.6));
        // Camera -Z (forward) in Bevy is the game look direction converted.
        let forward = r * Vec3::NEG_Z;
        let want = coords::game_to_bevy(state.forward());
        let want = Vec3::new(want[0] as f32, want[1] as f32, want[2] as f32);
        assert!(forward.abs_diff_eq(want, 1e-6), "{forward} {want}");
    }

    /// The windowed input system in an app without a window or renderer:
    /// input resources are set by hand and time advances by 1/60 s.
    struct InputApp(App);
    impl InputApp {
        fn new(walking: bool) -> Self {
            let b = fo4_core::Budget::new(16 << 20);
            let mut floor = fo4_walk::World::new();
            let (a, c, d, e) = (
                [-5000.0, -5000.0, 0.0],
                [5000.0, -5000.0, 0.0],
                [5000.0, 5000.0, 0.0],
                [-5000.0, 5000.0, 0.0],
            );
            floor
                .add_triangles(&[[a, c, d], [a, d, e]], "floor", &b)
                .unwrap();
            let eye = fo4_walk::Params::PROVISIONAL.eye_height;
            let start = FlyState::from_eye_look([0., 0., eye], [1., 0., eye]).unwrap();
            let mut app = App::new();
            app.init_resource::<ButtonInput<KeyCode>>()
                .init_resource::<ButtonInput<MouseButton>>()
                .init_resource::<AccumulatedMouseMotion>()
                .add_message::<CursorMoved>()
                .insert_resource(Time::<()>::default())
                .insert_resource(Fly {
                    state: start,
                    settings: crate::cli::DEFAULT_FLY,
                    start,
                    start_walking: walking,
                })
                .init_resource::<Readout>()
                .insert_resource(Walk {
                    space: {
                        let mut space = fo4_walk::WorldSet::new();
                        space.insert([0, 0], floor).unwrap();
                        space
                    },
                    active: walking.then(|| {
                        WalkView::from_fly(
                            start,
                            fo4_walk::Params::PROVISIONAL,
                            fo4_walk::Settings::DEFAULT,
                        )
                        .unwrap()
                    }),
                })
                .add_systems(Update, fly_camera);
            Self(app)
        }
        fn frame(&mut self) {
            let w = self.0.world_mut();
            w.resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f64(1. / 60.));
            self.0.update();
            let w = self.0.world_mut();
            w.resource_mut::<ButtonInput<KeyCode>>().clear();
            w.resource_mut::<ButtonInput<MouseButton>>().clear();
            w.resource_mut::<AccumulatedMouseMotion>().delta = Vec2::ZERO;
        }
        fn frames(&mut self, n: usize) {
            for _ in 0..n {
                self.frame();
            }
        }
        fn keys(&mut self) -> Mut<'_, ButtonInput<KeyCode>> {
            self.0.world_mut().resource_mut::<ButtonInput<KeyCode>>()
        }
        fn fly(&self) -> &Fly {
            self.0.world().resource::<Fly>()
        }
        fn walker(&self) -> &WalkView {
            self.0.world().resource::<Walk>().active.as_ref().unwrap()
        }
    }

    /// The person's key map in an app without a window: a drag by the
    /// cursor alone (no raw motion, press and release in one frame) turns
    /// the view; the arrow keys turn and pitch; raw motion and the cursor
    /// are never both counted.
    #[cfg(feature = "script-event")]
    #[test]
    fn the_cursor_and_the_arrow_keys_look_in_the_person_mode() {
        let mut app = App::new();
        let window = app.world_mut().spawn_empty().id();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<AccumulatedMouseMotion>()
            .add_message::<bevy::window::WindowEvent>()
            .add_message::<bevy::winit::RawWinitWindowEvent>()
            .insert_resource(Time::<()>::default())
            .insert_resource(PersonInput {
                person: crate::person::Person::new(90.0, 0.0, 0.1),
                synthetic: None,
                last_dt: 0.0,
                synthetic_done: false,
                drag: crate::person::Drag::default(),
                shift_modifier: false,
            })
            .add_systems(Update, person_keys);
        let frame = |app: &mut App| {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f64(1. / 60.));
            app.update();
            let w = app.world_mut();
            w.resource_mut::<ButtonInput<KeyCode>>().clear();
            w.resource_mut::<ButtonInput<MouseButton>>().clear();
            w.resource_mut::<AccumulatedMouseMotion>().delta = Vec2::ZERO;
        };
        let look = |app: &App| {
            let p = &app.world().resource::<PersonInput>().person;
            (p.heading, p.pitch)
        };
        frame(&mut app);
        // A tool's drag: 100 pixels right, 50 up, by the cursor alone.
        app.world_mut()
            .write_message_batch(synthetic_drag(window, [100.0, -50.0]));
        frame(&mut app);
        let (h, p) = look(&app);
        assert!((h - 80.0).abs() < 1e-4 && (p - 5.0).abs() < 1e-4, "{h} {p}");
        // Raw motion with the button held: the raw motion alone.
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::new(-20.0, 0.0);
        app.world_mut()
            .write_message_batch(synthetic_drag(window, [500.0, 0.0]));
        frame(&mut app);
        let (h, _) = look(&app);
        assert!((h - 82.0).abs() < 1e-4, "{h}");
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        frame(&mut app);
        // The left arrow for half a second (30 frames): 45 degrees left;
        // the up arrow for 15 frames: 15 degrees up.
        let (h0, p0) = look(&app);
        for k in 0..30 {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.press(KeyCode::ArrowLeft);
            if k < 15 {
                keys.press(KeyCode::ArrowUp);
            } else {
                keys.release(KeyCode::ArrowUp);
            }
            frame(&mut app);
        }
        let (h, p) = look(&app);
        assert!((h - h0 - 45.0).abs() < 1e-6, "{h} {h0}");
        assert!((p - p0 - 15.0).abs() < 1e-6, "{p} {p0}");
    }

    /// The pad in the person's mode, in an app without a device: a
    /// scripted pad's left stick holds the keys with the keyboard's, its
    /// right stick looks, A activates, View held a second ends; a window
    /// without the focus reads it as let go.
    #[cfg(feature = "script-event")]
    #[test]
    fn the_pad_walks_looks_and_ends_in_the_person_mode() {
        use crate::person::{Held, PadPoll};
        let up = PadPoll {
            connected: true,
            ..PadPoll::default()
        };
        let states = vec![
            (0.0, up),
            (
                1.0,
                PadPoll {
                    left: [0.0, 0.6],
                    right: [1.0, 0.0],
                    ..up
                },
            ),
            (
                2.0,
                PadPoll {
                    left: [0.0, 0.6],
                    activate: true,
                    ..up
                },
            ),
            (3.0, PadPoll { end: true, ..up }),
        ];
        let mut app = App::new();
        let window = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<AccumulatedMouseMotion>()
            .add_message::<bevy::window::WindowEvent>()
            .add_message::<bevy::winit::RawWinitWindowEvent>()
            .insert_resource(Time::<()>::default())
            .insert_resource(PersonInput {
                person: crate::person::Person::new(90.0, 0.0, 0.1),
                synthetic: None,
                last_dt: 0.0,
                synthetic_done: false,
                drag: crate::person::Drag::default(),
                shift_modifier: false,
            })
            .insert_resource(PadInput {
                source: crate::pad::open(crate::pad::Wanted::Fake(crate::pad::FakePad::new(
                    states,
                )))
                .unwrap(),
                state: crate::person::PadState::default(),
                status: crate::pad::Status::default(),
                focused: None,
            })
            .add_systems(Update, person_keys);
        // One frame at a second of the play clock (the scripted window's
        // system moves it; here the test does).
        let frame = |app: &mut App, clock: f64| {
            app.world_mut().resource_mut::<PersonInput>().person.clock = clock;
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f64(0.25));
            app.update();
            let w = app.world_mut();
            w.resource_mut::<ButtonInput<KeyCode>>().clear();
            let mut input = w.resource_mut::<PersonInput>();
            input.person.commands()
        };
        use fo4_play::input::{Command, Key};
        // The first frame tells the start's heading.
        assert_eq!(frame(&mut app, 0.0), [Command::Face(90.0)]);
        // Half tilt forward with the keyboard's D: forward and right held;
        // the right stick turns right at 120 degrees a second for 0.25 s.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyD);
        assert_eq!(
            frame(&mut app, 1.0),
            [
                Command::Face(60.0),
                Command::Key(Key::Forward, true),
                Command::Key(Key::Right, true),
            ]
        );
        // A: the activation, once; the look stopped with the stick.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::KeyD);
        assert_eq!(
            frame(&mut app, 2.0),
            [Command::Key(Key::Right, false), Command::Activate]
        );
        assert!(frame(&mut app, 2.25).is_empty());
        // The focus lost: the pad's keys let go.
        app.world_mut().get_mut::<Window>(window).unwrap().focused = false;
        assert_eq!(frame(&mut app, 2.5), [Command::Key(Key::Forward, false)]);
        app.world_mut().get_mut::<Window>(window).unwrap().focused = true;
        // Focused again with A still held: the stick walks, A waits for
        // its release.
        assert_eq!(frame(&mut app, 2.75), [Command::Key(Key::Forward, true)]);
        // View held: the end after a second (four frames of 0.25 s).
        assert_eq!(frame(&mut app, 3.0), [Command::Key(Key::Forward, false)]);
        for t in [3.25, 3.5] {
            assert!(frame(&mut app, t).is_empty(), "{t}");
        }
        assert_eq!(frame(&mut app, 3.75), [Command::End]);
        let p = &app.world().resource::<PersonInput>().person;
        assert!(p.ended && p.held == Held::default());
    }

    #[test]
    fn shift_runs_and_the_readout_says_so_in_the_input_system() {
        let mut app = InputApp::new(true);
        app.frames(10);
        assert!(app.walker().character.grounded);
        let p = fo4_walk::Params::PROVISIONAL;
        app.keys().press(KeyCode::KeyW);
        let x0 = app.fly().state.eye[0];
        app.frames(60);
        let walked = app.fly().state.eye[0] - x0;
        assert!((walked - p.walk_speed).abs() < 1e-3, "{walked}");
        let text = app.0.world().resource::<Readout>().text.clone();
        assert!(
            text.contains("| walk | walk 100 u/s, moving 100 u/s"),
            "{text}"
        );
        app.keys().press(KeyCode::ShiftLeft);
        let x1 = app.fly().state.eye[0];
        app.frames(60);
        let ran = app.fly().state.eye[0] - x1;
        assert!((ran - p.run_speed).abs() < 1e-3, "{ran}");
        let text = app.0.world().resource::<Readout>().text.clone();
        assert!(text.contains("run 350 u/s, moving 350 u/s"), "{text}");
        assert!(text.contains("on ground"), "{text}");
        // R returns to the start pose, walking.
        app.keys().release(KeyCode::KeyW);
        app.keys().release(KeyCode::ShiftLeft);
        app.keys().press(KeyCode::KeyR);
        app.frame();
        let eye = app.fly().state.eye;
        assert!(eye[0].abs() < 1e-9 && eye[1].abs() < 1e-9, "{eye:?}");
        assert!(app.0.world().resource::<Walk>().active.is_some());
        // Tab flies; Shift is then the fast fly speed.
        app.keys().press(KeyCode::Tab);
        app.frame();
        assert!(app.0.world().resource::<Walk>().active.is_none());
        app.keys().press(KeyCode::KeyW);
        app.keys().press(KeyCode::ShiftRight);
        let x2 = app.fly().state.eye[0];
        app.frames(30);
        let flown = app.fly().state.eye[0] - x2;
        assert!(
            (flown - 0.5 * crate::cli::DEFAULT_FLY.fast_speed).abs() < 1e-3,
            "{flown}"
        );
        let text = app.0.world().resource::<Readout>().text.clone();
        assert!(
            text.starts_with("fo4-view | fly | 1500 u/s (Shift)"),
            "{text}"
        );
    }

    /// W2 (the Windows sessions at 960 by 540): the saving state, the
    /// measured preset and the jump lead the title; every other part stays,
    /// in its order.
    #[test]
    #[cfg(feature = "script-event")]
    fn the_title_starts_with_saving_and_the_preset_and_keeps_every_part() {
        let base = "fo4-view | fly | 300 u/s | eye 1.0, 2.0, 3.0";
        let run = "fo4-view play | run 12.5 s | Q stage 10 at 3.0 s";
        // A played run without the preset: as before W2.
        assert_eq!(
            play_readout(base, None, run, Some("open Door"), false, false),
            format!("{base} | {run} | E: open Door")
        );
        let jump = "MEASURED preset: 33 measured rules on, 21 pending held | JUMP w1.situation (test aid, not game behaviour)";
        let shown = play_readout(base, Some(jump), run, Some("open Door"), true, false);
        assert_eq!(
            shown,
            format!("{jump} | {base} | {run} | E: open Door | paused (P resumes)")
        );
        let ending = play_readout(base, Some(jump), run, Some("open Door"), true, true);
        assert!(ending.starts_with(SAVING_TITLE), "{ending}");
        assert_eq!(ending, format!("{SAVING_TITLE} | {shown}"));
        // What a title bar of a 960 pixel window shows (about its first 90
        // characters) holds the saving state whole.
        assert!(ending
            .chars()
            .take(90)
            .collect::<String>()
            .contains(SAVING_TITLE));
        // No E with no person (a scripted input), no empty run title.
        assert_eq!(
            play_readout(base, None, "", None, false, true),
            format!("{SAVING_TITLE} | {base}")
        );
    }

    /// The 30th sessions: at the cut onto the rising surface deck the
    /// title read the eye of the frame before (the load door's place, Z
    /// 9041.5) over a picture of the shaft (the camera already on the
    /// deck). The play mode writes the eye it sets the camera to into the
    /// readout of the same frame.
    #[test]
    #[cfg(feature = "script-event")]
    fn the_title_names_the_eye_the_frame_draws_from() {
        let fly = |eye: [f64; 3]| {
            let state = FlyState {
                eye,
                yaw: 0.0,
                pitch: 0.0,
            };
            Fly {
                state,
                settings: crate::cli::DEFAULT_FLY,
                start: state,
                start_walking: false,
            }
        };
        let before = [-120.5, 340.5, 900.5];
        let now = [-120.5, 340.5, 700.5];
        let built = format!(
            "{} | run 1692.5 s | stage",
            readout(&fly(before), None, FlyInput::default())
        );
        let fixed = readout_with_eye(&built, now);
        assert_eq!(
            fixed,
            format!(
                "{} | run 1692.5 s | stage",
                readout(&fly(now), None, FlyInput::default())
            )
        );
        assert!(fixed.contains("eye -120.5, 340.5, 700.5 | run"));
        // The eye last in the text, and a text without one.
        assert!(
            readout_with_eye("fo4-view | fly | 300 u/s | eye 1.0, 2.0, 3.0", now)
                .ends_with("eye -120.5, 340.5, 700.5")
        );
        assert_eq!(
            readout_with_eye("fo4-view | walk | feet", now),
            "fo4-view | walk | feet"
        );
    }

    #[test]
    fn the_walker_waits_over_a_cell_that_has_not_arrived() {
        let mut app = InputApp::new(true);
        let (centres, sent) = std::sync::mpsc::channel();
        let (_messages, received) = std::sync::mpsc::channel();
        app.0.insert_resource(Stream::new(centres, received));
        app.keys().press(KeyCode::KeyW);
        let feet = app.walker().character.feet;
        app.frames(30);
        assert_eq!(app.walker().character.feet, feet);
        let text = app.0.world().resource::<Readout>().text.clone();
        assert!(text.contains("| waiting for cell 0,0"), "{text}");
        assert!(text.contains("| cells 0 (0 uploading)"), "{text}");
        // The cell arrives (here without collision; the floor is there).
        let piece = crate::cells::CellPiece {
            grid: [0, 0],
            collision: None,
            meshes: Vec::new(),
            textures: Vec::new(),
            new_meshes: Vec::new(),
            new_textures: Vec::new(),
            surfaces: Vec::new(),
            instances: Vec::new(),
            report: crate::cells::LoadReport::default(),
        };
        app.0
            .world_mut()
            .resource_scope(|world, mut stream: Mut<Stream>| {
                let mut walk = world.resource_mut::<Walk>();
                stream.live.receive(piece, &mut walk.space).unwrap();
            });
        app.frames(60);
        let moved = app.walker().character.feet[0] - feet[0];
        assert!(moved > 90.0, "{moved}");
        let text = app.0.world().resource::<Readout>().text.clone();
        assert!(!text.contains("waiting"), "{text}");
        drop(sent);
    }

    #[test]
    fn dragging_with_the_left_button_turns_the_walker_and_its_walk() {
        let rpp = crate::cli::DEFAULT_FLY.radians_per_pixel;
        let mut app = InputApp::new(true);
        app.frames(5);
        let yaw0 = app.fly().state.yaw;
        // Motion without the button does not turn.
        app.0
            .world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::new(100., 0.);
        app.frame();
        assert_eq!(app.fly().state.yaw, yaw0);
        // Raw device motion with the button held.
        app.0
            .world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.0
            .world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::new(100., 0.);
        app.frame();
        let turned = (yaw0 - app.fly().state.yaw).rem_euclid(std::f64::consts::TAU);
        assert!((turned - 100. * rpp).abs() < 1e-6, "{turned}");
        // Cursor motion alone (no raw motion), as synthetic drags produce.
        app.0.world_mut().write_message(CursorMoved {
            window: Entity::PLACEHOLDER,
            position: Vec2::new(10., 10.),
            delta: Some(Vec2::new(50., 0.)),
        });
        app.frame();
        let turned = (yaw0 - app.fly().state.yaw).rem_euclid(std::f64::consts::TAU);
        assert!((turned - 150. * rpp).abs() < 1e-6, "{turned}");
        assert_eq!(app.walker().look.yaw, app.fly().state.yaw);
        // The walk follows the new heading.
        let before = app.fly().state.eye;
        app.keys().press(KeyCode::KeyW);
        app.frames(60);
        let after = app.fly().state.eye;
        let yaw = app.fly().state.yaw;
        let moved = [after[0] - before[0], after[1] - before[1]];
        assert!((moved[0] - 100. * yaw.cos()).abs() < 1e-3, "{moved:?}");
        assert!((moved[1] - 100. * yaw.sin()).abs() < 1e-3, "{moved:?}");
        assert_eq!(look_delta(Vec2::new(1., 2.), Vec2::new(5., 5.)), [1., 2.]);
        assert_eq!(look_delta(Vec2::ZERO, Vec2::new(5., -5.)), [5., -5.]);
    }
}
