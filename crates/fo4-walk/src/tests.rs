//! Synthetic geometry only: every primitive is written here.
use super::*;
use crate::geometry::V3;
use fo4_core::Budget;
use fo4_scene::hypotheses::{self, Status};

const P: Params = Params::PROVISIONAL;

fn budget() -> Budget {
    Budget::new(256 << 20)
}
fn quad(a: V3, b: V3, c: V3, d: V3) -> [[V3; 3]; 2] {
    [[a, b, c], [a, c, d]]
}
/// Horizontal rectangle at height z over [x0, x1] x [y0, y1].
fn rect(x0: f64, x1: f64, y0: f64, y1: f64, z: f64) -> [[V3; 3]; 2] {
    quad([x0, y0, z], [x1, y0, z], [x1, y1, z], [x0, y1, z])
}
fn floor(w: &mut World, b: &Budget) -> u32 {
    w.add_triangles(&rect(-1000.0, 1000.0, -1000.0, 1000.0, 0.0), "floor", b)
        .unwrap()
}
fn cuboid(min: V3, max: V3) -> Vec<V3> {
    (0..8)
        .map(|i| {
            [
                if i & 1 == 0 { min[0] } else { max[0] },
                if i & 2 == 0 { min[1] } else { max[1] },
                if i & 4 == 0 { min[2] } else { max[2] },
            ]
        })
        .collect()
}
fn character(feet: V3) -> Character {
    Character::new(P, Settings::DEFAULT, feet).unwrap()
}
fn ahead(heading: f64) -> Input {
    Input {
        forward: 1.0,
        heading,
        ..Input::default()
    }
}
/// Runs `ticks` ticks of `input`; returns every state.
fn run(c: &mut Character, w: &World, input: Input, ticks: usize) -> Vec<State> {
    (0..ticks).map(|_| c.tick(w, input)).collect()
}
fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn settles_on_a_flat_floor_and_walks_at_the_set_speeds() {
    let b = budget();
    let mut w = World::new();
    let f = floor(&mut w, &b);
    let mut c = character([0.0, 0.0, 50.0]);
    let ticks = c.settle(&w, 600);
    assert!(ticks < 60, "{ticks}");
    assert!(c.grounded);
    assert!(near(c.feet[2], 0.0, 1e-6), "{:?}", c.feet);
    assert_eq!(c.ground.map(|g| g.source), Some(f));
    assert!(near(c.eye()[2], P.eye_height, 1e-6));
    let states = run(&mut c, &w, ahead(0.0), 60);
    assert!(states
        .iter()
        .all(|s| s.grounded && !s.blocked && !s.stepped));
    assert!(near(c.feet[0], P.walk_speed, 1e-6), "{:?}", c.feet);
    assert!(near(c.feet[2], 0.0, 1e-6));
    let input = Input {
        run: true,
        ..ahead(std::f64::consts::FRAC_PI_2)
    };
    let start = c.feet;
    run(&mut c, &w, input, 60);
    assert!(near(c.feet[1] - start[1], P.run_speed, 1e-6));
    // D (right) while facing +X moves towards -Y.
    let start = c.feet;
    let right = Input {
        right: 1.0,
        ..Input::default()
    };
    run(&mut c, &w, right, 30);
    assert!(near(c.feet[1] - start[1], -P.walk_speed / 2.0, 1e-6));
}

#[test]
fn climbs_a_ramp_below_the_slope_limit_and_not_one_above() {
    let b = budget();
    let ramp = |degrees: f64| {
        let rise = 200.0 * degrees.to_radians().tan();
        let mut w = World::new();
        w.add_triangles(&rect(-500.0, 0.0, -300.0, 300.0, 0.0), "low", &b)
            .unwrap();
        w.add_triangles(
            &quad(
                [0.0, -300.0, 0.0],
                [200.0, -300.0, rise],
                [200.0, 300.0, rise],
                [0.0, 300.0, 0.0],
            ),
            "ramp",
            &b,
        )
        .unwrap();
        w.add_triangles(&rect(200.0, 900.0, -300.0, 300.0, rise), "top", &b)
            .unwrap();
        (w, rise)
    };
    let (w, rise) = ramp(30.0);
    let mut c = character([-100.0, 0.0, 0.0]);
    c.settle(&w, 600);
    let states = run(&mut c, &w, ahead(0.0), 300);
    assert!(c.grounded);
    assert!(c.feet[0] > 300.0, "{:?}", c.feet);
    assert!(near(c.feet[2], rise, 1e-6), "{:?}", c.feet);
    assert!(states.iter().all(|s| !s.blocked));
    // Walking back down, ground snapping keeps the character on the ramp.
    let states = run(&mut c, &w, ahead(std::f64::consts::PI), 300);
    assert!(states.iter().all(|s| s.grounded));
    assert!(
        c.feet[0] < 0.0 && near(c.feet[2], 0.0, 1e-6),
        "{:?}",
        c.feet
    );
    let (w, _) = ramp(60.0);
    let mut c = character([-100.0, 0.0, 0.0]);
    c.settle(&w, 600);
    let states = run(&mut c, &w, ahead(0.0), 300);
    assert!(c.feet[2] < 1.0, "{:?}", c.feet);
    assert!(c.feet[0] < 10.0, "{:?}", c.feet);
    assert!(states.last().is_some_and(|s| s.blocked && s.grounded));
}

#[test]
fn a_wall_blocks_at_the_radius_and_the_character_slides_along_it() {
    let b = budget();
    for mesh in [false, true] {
        let mut w = World::new();
        floor(&mut w, &b);
        let wall = if mesh {
            let t = quad(
                [100.0, -500.0, 0.0],
                [100.0, 500.0, 0.0],
                [100.0, 500.0, 300.0],
                [100.0, -500.0, 300.0],
            );
            w.add_triangles(&t, "wall", &b).unwrap()
        } else {
            w.add_hull(
                &cuboid([100.0, -500.0, 0.0], [120.0, 500.0, 300.0]),
                0.0,
                "wall",
                &b,
            )
            .unwrap()
        };
        let mut c = character([0.0, 0.0, 0.0]);
        c.settle(&w, 600);
        let states = run(&mut c, &w, ahead(0.0), 120);
        assert!(near(c.feet[0], 100.0 - P.radius, 1e-5), "{:?}", c.feet);
        assert!(states.last().is_some_and(|s| s.blocked && s.grounded));
        assert_eq!(
            states.last().and_then(|s| s.wall).map(|g| g.source),
            Some(wall)
        );
        assert!(states[0].wall.is_none());
        let start = c.feet;
        run(&mut c, &w, ahead(std::f64::consts::FRAC_PI_4), 60);
        assert!(near(c.feet[0], 100.0 - P.radius, 1e-5), "{:?}", c.feet);
        let along = P.walk_speed * std::f64::consts::FRAC_PI_4.sin();
        assert!(near(c.feet[1] - start[1], along, 1e-3), "{:?}", c.feet);
    }
}

#[test]
fn steps_onto_a_ledge_lower_than_the_step_height_only() {
    let b = budget();
    for (height, climbs) in [(10.0, true), (P.step_height - 1.0, true), (30.0, false)] {
        let mut w = World::new();
        floor(&mut w, &b);
        w.add_hull(
            &cuboid([50.0, -300.0, 0.0], [400.0, 300.0, height]),
            0.0,
            "ledge",
            &b,
        )
        .unwrap();
        let mut c = character([0.0, 0.0, 0.0]);
        c.settle(&w, 600);
        let states = run(&mut c, &w, ahead(0.0), 120);
        if climbs {
            assert!(states.iter().any(|s| s.stepped), "{height}");
            assert!(near(c.feet[2], height, 1e-6), "{height} {:?}", c.feet);
            assert!(c.feet[0] > 150.0, "{height} {:?}", c.feet);
        } else {
            assert!(near(c.feet[2], 0.0, 1e-6), "{height} {:?}", c.feet);
            assert!(near(c.feet[0], 50.0 - P.radius, 1e-5), "{:?}", c.feet);
            assert!(states.last().is_some_and(|s| s.blocked));
        }
    }
}

/// The 28th session's stop on open road, in synthetic boxes: a slab 8
/// units high (below the step) with a curb 24 high (above it) beside the
/// line, met at a slant. The tick's own step-up retry lands back on the
/// floor a little further along the slab's face and is taken every tick,
/// so the retry one radius ahead (which would land too high, on the curb)
/// is never tried and the walker never climbs. Under
/// `walk_step_lookahead_unless_climbed_v1` the own retry is held back, a
/// shorter retry ahead climbs within the step height, and the walker goes
/// on.
#[test]
fn a_step_up_that_does_not_climb_tries_shorter_retries_ahead_first() {
    let b = budget();
    let mut w = World::new();
    floor(&mut w, &b);
    // Each box as a mesh: its top and four sides.
    let mesh = |lo: V3, hi: V3| {
        let p = |x: f64, y: f64, z: f64| [x, y, z];
        [
            quad(
                p(lo[0], lo[1], hi[2]),
                p(hi[0], lo[1], hi[2]),
                p(hi[0], hi[1], hi[2]),
                p(lo[0], hi[1], hi[2]),
            ),
            quad(
                p(hi[0], lo[1], lo[2]),
                p(hi[0], hi[1], lo[2]),
                p(hi[0], hi[1], hi[2]),
                p(hi[0], lo[1], hi[2]),
            ),
            quad(
                p(lo[0], lo[1], lo[2]),
                p(lo[0], lo[1], hi[2]),
                p(lo[0], hi[1], hi[2]),
                p(lo[0], hi[1], lo[2]),
            ),
            quad(
                p(lo[0], hi[1], lo[2]),
                p(lo[0], hi[1], hi[2]),
                p(hi[0], hi[1], hi[2]),
                p(hi[0], hi[1], lo[2]),
            ),
            quad(
                p(lo[0], lo[1], lo[2]),
                p(hi[0], lo[1], lo[2]),
                p(hi[0], lo[1], hi[2]),
                p(lo[0], lo[1], hi[2]),
            ),
        ]
        .concat()
    };
    w.add_triangles(
        &mesh([-200.0, -200.0, 0.0], [-10.0, 200.0, 8.0]),
        "slab",
        &b,
    )
    .unwrap();
    w.add_triangles(&mesh([-200.0, 6.0, 0.0], [-12.0, 300.0, 24.0]), "curb", &b)
        .unwrap();
    let walk = |on: bool| {
        let p = Params {
            walk_speed: 300.0,
            ..P
        };
        let s = Settings {
            step_lookahead_unless_climbed: on,
            ..Settings::DEFAULT
        };
        let mut c = Character::new(p, s, [6.0, 0.0, 0.0]).unwrap();
        c.settle(&w, 60);
        let states = run(&mut c, &w, ahead(170f64.to_radians()), 40);
        (c.feet, states)
    };
    // Off (as before): held on the floor before the slab's face.
    let (feet, states) = walk(false);
    assert!(feet[0] > -10.0 && near(feet[2], 0.0, 1e-6), "{feet:?}");
    assert!(states.iter().skip(5).all(|s| s.blocked), "{feet:?}");
    // On: the first tick climbs, within the step height, and the walker
    // goes on past the slab's face.
    let (feet, states) = walk(true);
    assert!(states[0].stepped, "{:?}", states[0]);
    assert!(states[0].feet[2] > 1.0 && states[0].feet[2] <= P.step_height + 1e-6);
    assert!(feet[0] < -100.0, "{feet:?}");
}

#[test]
fn stands_on_a_box_and_falls_off_its_edge_to_the_floor() {
    let b = budget();
    let mut w = World::new();
    floor(&mut w, &b);
    let bx = w
        .add_hull(
            &cuboid([-50.0, -50.0, 0.0], [50.0, 50.0, 40.0]),
            0.0,
            "box",
            &b,
        )
        .unwrap();
    let mut c = character([0.0, 0.0, 100.0]);
    c.settle(&w, 600);
    assert!(near(c.feet[2], 40.0, 1e-6), "{:?}", c.feet);
    assert_eq!(c.ground.map(|g| g.source), Some(bx));
    let states = run(&mut c, &w, ahead(0.0), 120);
    assert!(states.iter().any(|s| !s.grounded));
    assert!(c.grounded && near(c.feet[2], 0.0, 1e-6), "{:?}", c.feet);
    // No air control: the fall keeps the walking velocity.
    assert!(c.feet[0] > 100.0);
}

#[test]
fn falls_through_a_gap_onto_the_floor_below() {
    let b = budget();
    let mut w = World::new();
    w.add_triangles(&rect(-500.0, -50.0, -500.0, 500.0, 0.0), "left", &b)
        .unwrap();
    w.add_triangles(&rect(50.0, 500.0, -500.0, 500.0, 0.0), "right", &b)
        .unwrap();
    let below = w
        .add_triangles(&rect(-500.0, 500.0, -500.0, 500.0, -200.0), "below", &b)
        .unwrap();
    let mut c = character([0.0, 0.0, 10.0]);
    c.settle(&w, 600);
    assert!(near(c.feet[2], -200.0, 1e-6), "{:?}", c.feet);
    assert_eq!(c.ground.map(|g| g.source), Some(below));
    // Walking off the edge of the upper floor ends on the lower one too.
    let mut c = character([-100.0, 0.0, 0.0]);
    c.settle(&w, 600);
    assert!(near(c.feet[2], 0.0, 1e-6));
    run(&mut c, &w, ahead(0.0), 180);
    assert!(c.grounded && near(c.feet[2], -200.0, 1e-6), "{:?}", c.feet);
}

#[test]
fn spheres_carry_and_block_the_character() {
    let b = budget();
    let mut w = World::new();
    floor(&mut w, &b);
    let s = w.add_sphere([0.0, 0.0, 0.0], 50.0, "dome", &b).unwrap();
    let mut c = character([0.0, 0.0, 200.0]);
    c.settle(&w, 600);
    assert!(near(c.feet[2], 50.0, 1e-6), "{:?}", c.feet);
    assert_eq!(c.ground.map(|g| g.source), Some(s));
    let mut w = World::new();
    floor(&mut w, &b);
    w.add_sphere([100.0, 0.0, 50.0], 50.0, "ball", &b).unwrap();
    let mut c = character([0.0, 0.0, 0.0]);
    c.settle(&w, 600);
    run(&mut c, &w, ahead(0.0), 120);
    assert!(
        near(c.feet[0], 100.0 - 50.0 - P.radius, 1e-4),
        "{:?}",
        c.feet
    );
    assert!(near(c.feet[2], 0.0, 1e-6));
}

#[test]
fn capsules_block_as_pillars_and_low_logs_are_stepped_over() {
    let b = budget();
    let mut w = World::new();
    floor(&mut w, &b);
    w.add_capsule([[100.0, 0.0, 0.0], [100.0, 0.0, 200.0]], 10.0, "pillar", &b)
        .unwrap();
    let mut c = character([0.0, 0.0, 0.0]);
    c.settle(&w, 600);
    run(&mut c, &w, ahead(0.0), 120);
    assert!(
        near(c.feet[0], 100.0 - 10.0 - P.radius, 1e-4),
        "{:?}",
        c.feet
    );
    let mut w = World::new();
    floor(&mut w, &b);
    w.add_capsule([[100.0, -300.0, 6.0], [100.0, 300.0, 6.0]], 6.0, "log", &b)
        .unwrap();
    let mut c = character([0.0, 0.0, 0.0]);
    c.settle(&w, 600);
    run(&mut c, &w, ahead(0.0), 180);
    assert!(c.feet[0] > 200.0, "{:?}", c.feet);
    assert!(c.grounded && near(c.feet[2], 0.0, 1e-6), "{:?}", c.feet);
}

fn mixed_world(b: &Budget) -> World {
    let mut w = World::new();
    floor(&mut w, b);
    w.add_hull(
        &cuboid([80.0, -40.0, 0.0], [160.0, 40.0, 12.0]),
        2.0,
        "slab",
        b,
    )
    .unwrap();
    w.add_sphere([250.0, 30.0, 0.0], 40.0, "ball", b).unwrap();
    w.add_capsule([[300.0, -200.0, 0.0], [300.0, 200.0, 0.0]], 5.0, "rail", b)
        .unwrap();
    w.add_triangles(
        &quad(
            [400.0, -500.0, 0.0],
            [400.0, 500.0, 0.0],
            [400.0, 500.0, 300.0],
            [400.0, -500.0, 300.0],
        ),
        "wall",
        b,
    )
    .unwrap();
    w
}

#[test]
fn the_trace_is_deterministic() {
    let b = budget();
    let trace = || {
        let w = mixed_world(&b);
        let mut c = character([0.0, 0.0, 30.0]);
        let mut out = Vec::new();
        for k in 0..400u32 {
            let input = Input {
                forward: 1.0,
                right: if k % 97 < 30 { 0.5 } else { 0.0 },
                heading: 0.002 * f64::from(k),
                run: k % 150 > 100,
            };
            out.push(c.tick(&w, input));
        }
        out
    };
    let a = trace();
    let bb = trace();
    assert_eq!(a, bb);
    assert_eq!(
        serde_json::to_string(&a).unwrap(),
        serde_json::to_string(&bb).unwrap()
    );
    assert!(a.iter().any(|s| s.stepped));
    assert!(a.iter().any(|s| s.blocked));
}

#[test]
fn ray_down_finds_the_highest_surface_below_a_point() {
    let b = budget();
    let mut w = World::new();
    let f = floor(&mut w, &b);
    let bx = w
        .add_hull(
            &cuboid([-50.0, -50.0, 0.0], [50.0, 50.0, 40.0]),
            0.0,
            "box",
            &b,
        )
        .unwrap();
    let s = w.add_sphere([300.0, 0.0, 0.0], 50.0, "ball", &b).unwrap();
    let cap = w
        .add_capsule(
            [[-300.0, -50.0, 20.0], [-300.0, 50.0, 20.0]],
            10.0,
            "log",
            &b,
        )
        .unwrap();
    let h = w.ray_down(0.0, 0.0, 1000.0).unwrap();
    assert_eq!(h.source, bx);
    assert!(near(h.z, 40.0, 1e-5), "{h:?}");
    let h = w.ray_down(0.0, 0.0, 30.0).unwrap();
    assert_eq!(h.source, f);
    assert_eq!((h.z, h.normal), (0.0, [0.0, 0.0, 1.0]));
    let h = w.ray_down(330.0, 0.0, 1000.0).unwrap();
    assert_eq!(h.source, s);
    assert!(near(h.z, 40.0, 1e-5), "{h:?}");
    assert!(near(h.normal[0], 0.6, 1e-4) && near(h.normal[2], 0.8, 1e-4));
    let h = w.ray_down(-300.0, 10.0, 1000.0).unwrap();
    assert_eq!(h.source, cap);
    assert!(near(h.z, 30.0, 1e-5), "{h:?}");
    assert!(w.ray_down(5000.0, 0.0, 1000.0).is_none());
    // A triangle wound downwards is still a top surface.
    let mut w = World::new();
    w.add_triangles(
        &[[[0.0, 0.0, 5.0], [0.0, 10.0, 5.0], [10.0, 0.0, 5.0]]],
        "down",
        &b,
    )
    .unwrap();
    let h = w.ray_down(1.0, 1.0, 10.0).unwrap();
    assert_eq!((h.z, h.normal), (5.0, [0.0, 0.0, 1.0]));
}

#[test]
fn surfaces_lists_every_primitive_on_the_line_highest_first() {
    let b = budget();
    let mut w = World::new();
    let f = floor(&mut w, &b);
    let bx = w
        .add_hull(
            &cuboid([-50.0, -50.0, 10.0], [50.0, 50.0, 40.0]),
            2.0,
            "box",
            &b,
        )
        .unwrap();
    let up = w
        .add_triangles(&rect(-20.0, 20.0, -20.0, 20.0, 100.0), "slab", &b)
        .unwrap();
    let all = w.surfaces(0.0, 0.0);
    let order: Vec<u32> = all.iter().map(|h| h.source).collect();
    // The slab is two triangles; the line crosses their shared edge, so
    // both report it.
    assert_eq!(order, vec![up, up, bx, f, f]);
    assert!(all.windows(2).all(|p| p[0].z >= p[1].z));
    assert!(near(all[2].z, 42.0, 1e-5), "{:?}", all[2]);
    assert_eq!(all[3].z, 0.0);
    // ray_down is the first surface at or below its start.
    for z in [1000.0, 99.0, 41.0, 5.0] {
        let first = all.iter().find(|h| h.z <= z + 1e-9).copied();
        assert_eq!(w.ray_down(0.0, 0.0, z), first, "{z}");
    }
    assert_eq!(
        w.surfaces(30.0, 0.0)
            .iter()
            .map(|h| h.source)
            .collect::<Vec<_>>(),
        vec![bx, f]
    );
    assert!(w.surfaces(5000.0, 0.0).is_empty());
}

#[test]
fn the_world_is_built_from_a_placed_cell() {
    use fo4_scene::collision::{
        BodyCollision, BodyPlacement, CellCollision, CollisionInstance, Leaf, ModelCollision,
        ModelPlacement, Shape, ShapeClass, UNITS,
    };
    use fo4_scene::transform::Transform;
    let key = fo4_plugin::FormKey {
        plugin: "Synthetic.esp".into(),
        object_id: 0x800,
    };
    let leaf = |shape: Shape, class: ShapeClass| Leaf {
        object: 0,
        path: vec![class],
        steps: Vec::new(),
        shape,
    };
    // A 2 x 2 collision-unit floor at z = 0 and a sphere of radius 0.5.
    let mesh = Shape::Mesh {
        vertices: vec![
            [-1.0, -1.0, 0.0],
            [1.0, -1.0, 0.0],
            [1.0, 1.0, 0.0],
            [-1.0, 1.0, 0.0],
        ],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        records: Vec::new(),
        record_vertices: Vec::new(),
        placeholders: 0,
    };
    let sphere = Shape::Sphere {
        center: [0.5, 0.5, 0.0],
        radius: 0.25,
    };
    let body = BodyCollision {
        collision_object: 1,
        target: 0,
        target_name: None,
        flags: 0,
        system: 2,
        body_id: 0,
        body: fo4_havok::Body {
            index: 0,
            shape: 0,
            shape_slot: 0,
            translation: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
        },
        target_local: Transform::IDENTITY,
        below_root: Transform::IDENTITY,
        root_moves: false,
        chain: vec![0],
        hidden_chain: false,
        leaves: vec![
            leaf(mesh, ShapeClass::CompressedMesh),
            leaf(sphere, ShapeClass::Sphere),
        ],
        render: Vec::new(),
    };
    let frame = Transform {
        translation: [1000.0, 2000.0, 300.0],
        ..Transform::IDENTITY
    };
    let rules = vec![hypotheses::COLLISION_UNITS, hypotheses::MESH_TRIANGLES];
    let c = CellCollision {
        level: RuleLevel::Hypotheses,
        body_placement: Some(BodyPlacement::Ignored),
        models: vec![ModelCollision {
            asset: 0,
            path: "synthetic.nif".into(),
            collision_objects: 1,
            systems: 1,
            bodies: vec![body],
            refusals: Vec::new(),
            error: None,
            render_points: Vec::new(),
            render: Vec::new(),
            render_error: None,
            reads: Default::default(),
        }],
        placements: vec![ModelPlacement {
            reference: key.clone(),
            base: key,
            model: 0,
            frame,
            scene_rules: Vec::new(),
        }],
        instances: [ShapeClass::CompressedMesh, ShapeClass::Sphere]
            .into_iter()
            .enumerate()
            .map(|(k, kind)| CollisionInstance {
                placement: 0,
                body: 0,
                leaf: k,
                kind,
                world: frame,
                rules: rules.clone(),
            })
            .collect(),
        unplaced: Vec::new(),
        without_collision: Vec::new(),
    };
    let b = budget();
    let w = World::build(&c, BodyPlacement::Ignored, &b).unwrap();
    assert_eq!(w.stats.instances, 2);
    assert_eq!(w.stats.triangles, 2);
    assert_eq!(w.stats.spheres, 1);
    assert_eq!(w.sources[0].instance, Some(0));
    assert_eq!(w.sources[1].class, Some(ShapeClass::Sphere));
    assert_eq!(
        w.rules,
        [
            hypotheses::COLLISION_UNITS,
            hypotheses::MESH_TRIANGLES,
            rules::TRIANGLE_SIDES
        ]
    );
    let h = w.ray_down(1000.0 - 0.9 * UNITS, 2000.0, 1000.0).unwrap();
    assert_eq!((h.source, h.z), (0, 300.0));
    let h = w
        .ray_down(1000.0 + 0.5 * UNITS, 2000.0 + 0.5 * UNITS, 1000.0)
        .unwrap();
    assert_eq!(h.source, 1);
    assert!(near(h.z, 300.0 + 0.25 * UNITS, 1e-5), "{h:?}");
    let mut ch = character([1000.0 - 0.5 * UNITS, 2000.0 - 0.5 * UNITS, 400.0]);
    ch.settle(&w, 600);
    assert!(near(ch.feet[2], 300.0, 1e-6), "{:?}", ch.feet);
    assert_eq!(ch.ground.map(|g| g.source), Some(0));
    // Later triangle sets (terrain) join the same broad phase.
    let mut w = w;
    let t = w
        .add_triangles(&rect(500.0, 600.0, 2000.0, 2100.0, 250.0), "terrain", &b)
        .unwrap();
    assert_eq!(w.ray_down(550.0, 2050.0, 1000.0).map(|h| h.source), Some(t));
    // A budget too small for the world is an error, not a partial world.
    assert!(World::build(&c, BodyPlacement::Ignored, &Budget::new(64)).is_err());
}

#[test]
fn step_runs_whole_fixed_ticks() {
    let b = budget();
    let mut w = World::new();
    floor(&mut w, &b);
    let mut c = character([0.0, 0.0, 0.0]);
    let s = c.step(&w, Input::default(), 0.05);
    assert_eq!(s.tick, 3);
    let s = c.step(&w, Input::default(), 0.01);
    assert_eq!(s.tick, 3);
    let s = c.step(&w, Input::default(), 0.01);
    assert_eq!(s.tick, 4);
    let s = c.step(&w, Input::default(), 10.0);
    assert_eq!(s.tick, 4 + u64::from(controller::MAX_TICKS_PER_STEP));
    assert_eq!(c.step(&w, Input::default(), f64::NAN).tick, s.tick);
}

#[test]
fn every_controller_rule_is_registered_and_pending() {
    for r in rules::PARAMS
        .iter()
        .chain([&rules::TRIANGLE_SIDES, &rules::STEP_LOOKAHEAD])
    {
        assert_eq!(hypotheses::status(r), Some(Status::Pending), "{r}");
    }
    let mut all: Vec<&str> = rules::PARAMS.to_vec();
    all.push(rules::TRIANGLE_SIDES);
    assert!(accept(&all, RuleLevel::Hypotheses, hypotheses::status).is_ok());
    let e = accept(&all, RuleLevel::Measured, hypotheses::status).unwrap_err();
    assert_eq!(e.code, "WalkRuleNotAccepted");
    assert!(e.found.contains(rules::STEP_HEIGHT));
    let refuted = |name: &str| {
        if name == rules::GRAVITY {
            Some(Status::Refuted)
        } else {
            hypotheses::status(name)
        }
    };
    let e = accept(&all, RuleLevel::Hypotheses, refuted).unwrap_err();
    assert_eq!(e.found, rules::GRAVITY);
    assert_eq!(P.provenance().len(), rules::PARAMS.len());
    assert!(P
        .provenance()
        .iter()
        .all(|(_, _, _, o)| *o == Origin::Provisional));
}

#[test]
fn parameters_and_settings_are_validated() {
    assert!(P.validate().is_ok());
    for bad in [
        Params { radius: 0.0, ..P },
        Params { height: 20.0, ..P },
        Params {
            eye_height: 500.0,
            ..P
        },
        Params {
            step_height: 120.0,
            ..P
        },
        Params {
            max_slope_degrees: 90.0,
            ..P
        },
        Params {
            gravity: f64::NAN,
            ..P
        },
    ] {
        assert!(Character::new(bad, Settings::DEFAULT, [0.0; 3]).is_err());
    }
    let s = Settings {
        tick: 0.0,
        ..Settings::DEFAULT
    };
    assert!(Character::new(P, s, [0.0; 3]).is_err());
    assert!(Character::new(P, Settings::DEFAULT, [f64::INFINITY, 0.0, 0.0]).is_err());
    let custom = Params {
        walk_speed: 90.0,
        ..P
    };
    assert!(custom
        .provenance()
        .iter()
        .any(|(n, _, _, o)| *n == "walk_speed" && *o == Origin::Caller));
}

/// A box 100 x 100 x 40 on the floor, as one convex hull or as triangles
/// (top and the four sides).
fn box_world(triangles: bool, b: &Budget) -> (World, u32) {
    let mut w = World::new();
    floor(&mut w, b);
    let source = if triangles {
        let (lo, hi, top) = (-50.0, 50.0, 40.0);
        let mut t = rect(lo, hi, lo, hi, top).to_vec();
        for (a, c) in [
            ([lo, lo], [hi, lo]),
            ([hi, lo], [hi, hi]),
            ([hi, hi], [lo, hi]),
            ([lo, hi], [lo, lo]),
        ] {
            t.extend(quad(
                [a[0], a[1], 0.0],
                [c[0], c[1], 0.0],
                [c[0], c[1], top],
                [a[0], a[1], top],
            ));
        }
        w.add_triangles(&t, "box", b).unwrap()
    } else {
        w.add_hull(
            &cuboid([-50.0, -50.0, 0.0], [50.0, 50.0, 40.0]),
            0.0,
            "box",
            b,
        )
        .unwrap()
    };
    (w, source)
}

#[test]
fn rests_on_an_edge_within_the_slope_limit_and_stays_grounded() {
    let b = budget();
    for triangles in [false, true] {
        let (w, bx) = box_world(triangles, &b);
        // The axis 10 units outside the edge: the lower sphere touches the
        // edge with a normal 38.7 degrees from vertical, inside the limit.
        let mut c = character([60.0, 0.0, 200.0]);
        let ticks = c.settle(&w, 600);
        assert!(ticks < 600, "{triangles} {ticks}");
        let on_edge = 40.0 - P.radius + (P.radius * P.radius - 10.0 * 10.0).sqrt();
        assert!(near(c.feet[2], on_edge, 1e-6), "{triangles} {:?}", c.feet);
        assert!(near(c.feet[0], 60.0, 1e-9));
        assert_eq!(c.ground.map(|g| g.source), Some(bx));
        let rest = c.feet;
        let states = run(&mut c, &w, Input::default(), 300);
        assert!(
            states.iter().all(|s| s.grounded && s.feet == rest),
            "{triangles}"
        );
        // From the edge it walks off to the floor...
        let mut off = c.clone();
        run(&mut off, &w, ahead(0.0), 120);
        assert!(
            off.grounded && near(off.feet[2], 0.0, 1e-6),
            "{:?}",
            off.feet
        );
        // ...or onto the top.
        run(&mut c, &w, ahead(std::f64::consts::PI), 30);
        assert!(c.grounded && near(c.feet[2], 40.0, 1e-6), "{:?}", c.feet);
        // 12 units out the touching normal is steeper than the limit: it
        // slides off the edge to the floor.
        let mut c = character([62.0, 0.0, 200.0]);
        c.settle(&w, 600);
        assert!(c.grounded && near(c.feet[2], 0.0, 1e-6), "{:?}", c.feet);
        assert!(c.feet[0] >= 50.0 + P.radius - 1e-6);
    }
}

#[test]
fn a_set_of_one_world_walks_exactly_as_the_world() {
    let b = budget();
    let w = mixed_world(&b);
    let mut set = WorldSet::new();
    set.insert(7, mixed_world(&b)).unwrap();
    let inputs: Vec<Input> = (0..400u32)
        .map(|k| Input {
            forward: 1.0,
            right: if k % 97 < 30 { 0.5 } else { 0.0 },
            heading: 0.002 * f64::from(k),
            run: k % 150 > 100,
        })
        .collect();
    let mut a = character([0.0, 0.0, 30.0]);
    let mut c = character([0.0, 0.0, 30.0]);
    for input in &inputs {
        assert_eq!(a.tick(&w, *input), c.tick(&set, *input));
    }
    assert_eq!(Space::bounds(&set), w.bounds);
}

/// Two 2,000-unit floors side by side along x, as two keyed worlds.
fn two_floors(b: &Budget) -> WorldSet<[i32; 2]> {
    let mut set = WorldSet::new();
    for k in [0, 1] {
        let x0 = 2000.0 * f64::from(k);
        let mut w = World::new();
        w.add_triangles(&rect(x0, x0 + 2000.0, 0.0, 2000.0, 0.0), "floor", b)
            .unwrap();
        w.add_sphere([x0 + 1000.0, 1500.0, 0.0], 40.0, "ball", b)
            .unwrap();
        set.insert([k, 0], w).unwrap();
    }
    set
}

#[test]
fn a_set_numbers_entries_across_its_worlds_in_key_order() {
    let b = budget();
    let set = two_floors(&b);
    // Inserted in the other order: the same numbering.
    let mut other = WorldSet::new();
    let mut pieces: Vec<_> = set.keys().copied().collect();
    pieces.reverse();
    for k in pieces {
        other.insert(k, set.get(&k).unwrap().clone()).unwrap();
    }
    assert_eq!(set.entries(), 6);
    let (mut scratch, mut a, mut c) = (Vec::new(), Vec::new(), Vec::new());
    // A capsule standing across the shared edge touches both floors.
    let seg = [[2000.0, 500.0, 15.0], [2000.0, 500.0, 111.0]];
    Space::contacts(&set, seg, 16.0, 0.0, &mut scratch, &mut a);
    Space::contacts(&other, seg, 16.0, 0.0, &mut scratch, &mut c);
    assert_eq!(a, c);
    let entries: Vec<u32> = a.iter().map(|x| x.entry).collect();
    assert!(entries.iter().any(|e| *e < 3) && entries.iter().any(|e| *e >= 3));
    // Entry 3 is the second floor's first triangle, of source 2 (its first).
    assert_eq!(set.source_of(3), 2);
    assert_eq!(
        set.source(2).map(|(k, s)| (*k, s.label.clone())),
        Some(([1, 0], Some("floor".into())))
    );
    assert_eq!(set.source(3).map(|(k, _)| *k), Some([1, 0]));
    assert!(set.source(4).is_none());
    let hit = set.ray_down(3000.0, 1500.0, 500.0).unwrap();
    assert!(near(hit.z, 40.0, 1e-6), "{hit:?}");
    assert_eq!(
        set.source(hit.source).map(|(k, s)| (*k, s.label.clone())),
        Some(([1, 0], Some("ball".into())))
    );
}

#[test]
fn a_walker_crosses_from_one_world_of_a_set_to_the_next_and_falls_when_one_is_removed() {
    let b = budget();
    let mut set = two_floors(&b);
    let mut c = character([1900.0, 500.0, 10.0]);
    c.settle(&set, 600);
    assert!(c.grounded);
    let states: Vec<State> = (0..120).map(|_| c.tick(&set, ahead(0.0))).collect();
    assert!(states.iter().all(|s| s.grounded), "{:?}", c.feet);
    assert!(c.feet[0] > 2000.0 + 90.0, "{:?}", c.feet);
    let ground = c.ground.unwrap();
    assert_eq!(set.source(ground.source).map(|(k, _)| *k), Some([1, 0]));
    // The world under the walker goes: it falls; back, it stands again.
    let floor = set.remove(&[1, 0]).unwrap();
    assert!(!set.contains(&[1, 0]) && set.len() == 1);
    assert!(!c.tick(&set, Input::default()).grounded);
    set.insert([1, 0], floor).unwrap();
    let mut d = character([2500.0, 500.0, 10.0]);
    d.settle(&set, 600);
    assert!(d.grounded && near(d.feet[2], 0.0, 1e-6));
}

#[test]
fn a_hidden_source_is_passed_through_and_shown_again_it_blocks() {
    let b = budget();
    // A floor and a wall across x = 100 (one source each).
    let mut w = World::new();
    w.add_triangles(&rect(-500.0, 500.0, -500.0, 500.0, 0.0), "floor", &b)
        .unwrap();
    let wall = w
        .add_triangles(
            &[
                [
                    [100.0, -200.0, 0.0],
                    [100.0, 200.0, 0.0],
                    [100.0, 200.0, 300.0],
                ],
                [
                    [100.0, -200.0, 0.0],
                    [100.0, 200.0, 300.0],
                    [100.0, -200.0, 300.0],
                ],
            ],
            "wall",
            &b,
        )
        .unwrap();
    let mut set = WorldSet::new();
    set.insert(0u8, w).unwrap();
    let walk = |set: &WorldSet<u8>| {
        let mut c = character([0.0, 0.0, 10.0]);
        c.settle(set, 600);
        for _ in 0..240 {
            c.tick(set, ahead(0.0));
        }
        c.feet[0]
    };
    let blocked = walk(&set);
    assert!(blocked < 100.0 - P.radius + 1e-6, "{blocked}");
    assert!(set.set_hidden(&0, wall, true));
    assert!(set.is_hidden(&0, wall) && set.hidden_count() == 1);
    assert!(walk(&set) > 100.0 + P.radius, "{}", walk(&set));
    // The floor stays under a hidden wall's source; a source that does not
    // exist is refused.
    assert!(set.ray_down(0.0, 0.0, 50.0).is_some());
    assert!(!set.set_hidden(&0, 9, true) && !set.set_hidden(&1, 0, true));
    assert!(set.set_hidden(&0, wall, false));
    assert_eq!(walk(&set), blocked);
    // A hidden floor: the ray passes, the walker falls.
    set.set_hidden(&0, 0, true);
    assert!(set.ray_down(0.0, 0.0, 50.0).is_none());
}

#[test]
fn copied_sources_move_with_their_primitives() {
    let b = budget();
    let w = mixed_world(&b);
    let n = w.sources.len() as u32;
    let all: Vec<u32> = (0..n).collect();
    let d = [300.0, -40.0, 25.0];
    let moved = w.copy_sources(&all, d, &b).unwrap();
    assert_eq!(moved.entries.len(), w.entries.len());
    assert_eq!(moved.sources, w.sources);
    for (a, m) in w.entries.iter().zip(&moved.entries) {
        assert_eq!(a.source, m.source);
        for (k, dk) in d.iter().enumerate() {
            assert!(near(m.bounds.min[k], a.bounds.min[k] + dk, 1e-9));
            assert!(near(m.bounds.max[k], a.bounds.max[k] + dk, 1e-9));
        }
    }
    let at = w.ray_down(0.0, 0.0, 500.0).unwrap();
    let to = moved.ray_down(d[0], d[1], 500.0 + d[2]).unwrap();
    assert!(near(to.z, at.z + d[2], 1e-9));
    // One source only, renumbered from zero; an unknown one is refused.
    let one = w.copy_sources(&[n - 1], [0.0; 3], &b).unwrap();
    assert_eq!(one.sources.len(), 1);
    assert!(one.entries.iter().all(|e| e.source == 0));
    assert!(w.copy_sources(&[n], [0.0; 3], &b).is_err());
}

#[test]
fn an_appended_world_stands_as_stored_under_new_labelled_sources() {
    let b = budget();
    let w = mixed_world(&b);
    let mut into = World::new();
    into.add_triangles(
        &[[[2000.0, 0.0, 0.0], [2100.0, 0.0, 0.0], [2000.0, 100.0, 0.0]]],
        "floor",
        &b,
    )
    .unwrap();
    let added = into.append(&w, "frame", &b).unwrap();
    let n = w.sources.len();
    assert_eq!(added, (1..=n as u32).collect::<Vec<_>>());
    assert_eq!(into.sources.len(), n + 1);
    assert_eq!(into.entries.len(), w.entries.len() + 1);
    for (k, s) in w.sources.iter().enumerate() {
        let a = &into.sources[added[k] as usize];
        assert_eq!(a.label.as_deref(), Some("frame"));
        assert_eq!((a.class, a.instance), (s.class, None));
    }
    // Every primitive as stored: the same surface under the same column.
    let at = w.ray_down(0.0, 0.0, 500.0).unwrap();
    let got = into.ray_down(0.0, 0.0, 500.0).unwrap();
    assert!(near(got.z, at.z, 1e-9));
    assert!(added.contains(&got.source));
    assert!(into.ray_down(2010.0, 10.0, 50.0).is_some());
    assert_eq!(into.stats.hulls, w.stats.hulls);
}

/// A collision marker's box is a hull of its eight corners, rotated and
/// scaled by its placement (`walk_collision_marker_box_v1`); a walker
/// stands on its top.
#[test]
fn a_collision_marker_box_is_a_solid_box_a_walker_stands_on() {
    use crate::platform::{add_boxes, corners, MarkerBox};
    let b = budget();
    let m = MarkerBox {
        reference: fo4_plugin::FormKey {
            plugin: "base.esm".into(),
            object_id: 0x900,
        },
        placement: [100., 0., 50., 0., 0., std::f32::consts::FRAC_PI_2],
        scale: 2.,
        half: [10., 20., 5.],
        enable_parent: false,
        initially_disabled: false,
        layer: None,
    };
    let c = corners(&m).unwrap();
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &c {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    // A quarter turn swaps the horizontal extents; the scale doubles them.
    for (got, want) in lo.iter().zip([60., -20., 40.]) {
        assert!(near(*got, want, 1e-4), "{lo:?}");
    }
    for (got, want) in hi.iter().zip([140., 20., 60.]) {
        assert!(near(*got, want, 1e-4), "{hi:?}");
    }
    let mut w = World::new();
    let s = add_boxes(&mut w, &[m], &b).unwrap();
    assert_eq!(s.len(), 1);
    assert!(w.sources[s[0] as usize]
        .label
        .as_deref()
        .is_some_and(|l| l.contains(crate::platform::rules::COLLISION_MARKER_BOX)));
    let mut ch = character([100., 0., 200.]);
    ch.settle(&w, 600);
    assert!(ch.grounded);
    assert!(near(ch.feet[2], 60., 0.5), "{:?}", ch.feet);
}

/// A ride moves its piece along its track and carries a walker grounded on
/// it by the same amount; a walker standing elsewhere stays
/// (`walk_platform_sequence_ride_v1`).
#[test]
fn a_ride_carries_the_walker_standing_on_it_and_no_one_else() {
    use crate::platform::Ride;
    let b = budget();
    let mut ground = World::new();
    floor(&mut ground, &b);
    let mut deck = World::new();
    deck.add_hull(
        &cuboid([-100., -100., 490.], [100., 100., 500.]),
        0.,
        "deck",
        &b,
    )
    .unwrap();
    let track = vec![(1., [0., 0., 0.]), (3., [0., 0., -400.])];
    let dt = Settings::DEFAULT.tick;
    for (start, carried) in [([0., 0., 600.], true), ([500., 500., 50.], false)] {
        let mut set: WorldSet<u32> = WorldSet::new();
        set.insert(0, ground.clone()).unwrap();
        // Down 400 units between 1 s and 3 s; before 1 s at its first offset.
        let mut ride = Ride::new(&mut set, 1, deck.clone(), track.clone(), 0., &b).unwrap();
        assert_eq!(ride.offset_at(2.), [0., 0., -200.]);
        let mut ch = character(start);
        ch.settle(&set, 600);
        assert!(ch.grounded);
        let z0 = ch.feet[2];
        let mut t = 0.;
        while t < 4. {
            ride.advance(&mut set, &mut ch, t + dt, &b).unwrap();
            ch.tick(&set, Input::default());
            t += dt;
        }
        assert!(ch.grounded, "{:?}", ch.feet);
        if carried {
            assert!(near(z0, 500., 0.5), "{z0}");
            assert!(near(ch.feet[2], 100., 0.5), "{:?}", ch.feet);
            assert!(near(ride.carried, -400., 1e-6), "{}", ride.carried);
        } else {
            assert!(near(ch.feet[2], z0, 1e-9), "{:?}", ch.feet);
            assert_eq!(ride.carried, 0.);
        }
    }
}

/// A motion read between a stored and a posed transform turns about the
/// stored origin and moves it to the posed one; `unapply` undoes `apply`;
/// unequal scales or words that are not a rotation are refused
/// (`walk_platform_rigid_motion_v1`).
#[test]
fn a_motion_between_two_placements_turns_about_the_stored_origin() {
    use crate::Motion;
    use fo4_scene::transform::Transform;
    // Stored: at (100, 0, 50), a quarter turn about z (words transposed in
    // `Transform`), scale 2. Posed: the same place turned back to the axes
    // and raised by 10.
    let quarter = [[0., -1., 0.], [1., 0., 0.], [0., 0., 1.]];
    let stored = Transform {
        rotation: quarter,
        translation: [100., 0., 50.],
        scale: 2.,
    };
    let posed = Transform {
        rotation: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        translation: [100., 0., 60.],
        scale: 2.,
    };
    let m = Motion::between(&stored, &posed).unwrap();
    assert_eq!(m.pivot, [100., 0., 50.]);
    assert_eq!(m.translation, [0., 0., 10.]);
    assert!(near(m.angle_degrees(), 90., 1e-9), "{m:?}");
    // Every local point goes where the posed transform puts it.
    for p in [[0., 0., 0.], [1., 0., 0.], [3., -2., 7.]] {
        let (a, z) = (stored.apply(p), posed.apply(p));
        let got = m.apply(a);
        assert!((0..3).all(|i| near(got[i], z[i], 1e-9)), "{got:?} {z:?}");
        let back = m.unapply(got);
        assert!((0..3).all(|i| near(back[i], a[i], 1e-9)), "{back:?}");
    }
    // The same placement: no motion.
    assert!(Motion::between(&stored, &stored).unwrap().is_identity());
    // Refused: another scale, a shear.
    assert_eq!(
        Motion::between(&stored, &Transform { scale: 3., ..posed }),
        None
    );
    let shear = Transform {
        rotation: [[1., 0.5, 0.], [0., 1., 0.], [0., 0., 1.]],
        ..posed
    };
    assert_eq!(Motion::between(&stored, &shear), None);
    // Halfway: half the turn about the same pivot, half the rise.
    let h = Motion::lerp(&Motion::IDENTITY, &m, 0.5);
    assert!(near(h.angle_degrees(), 45., 1e-9), "{h:?}");
    assert!(near(h.translation[2], 5., 1e-12));
}

/// A piece copied under a motion has every point moved and its radii
/// kept; a translation-only motion copies as `copy_sources` does
/// (`walk_platform_rigid_motion_v1`).
#[test]
fn a_piece_copied_under_a_turn_moves_its_points_and_keeps_its_radii() {
    use crate::Motion;
    let b = budget();
    let mut w = World::new();
    w.add_hull(&cuboid([0., -10., 0.], [200., 10., 4.]), 2., "plank", &b)
        .unwrap();
    w.add_sphere([200., 0., 0.], 5., "knob", &b).unwrap();
    // A turn of 30 degrees about +y through the origin (right-hand sense)
    // takes (200, 0, 0) to (173.2, 0, -100): the plank's far end goes down.
    let a = 30f64.to_radians() / 2.;
    let m = Motion {
        rotation: [a.cos(), 0., a.sin(), 0.],
        pivot: [0.; 3],
        translation: [0.; 3],
    };
    let c = w.copy_sources_moved(&[0, 1], &m, &b).unwrap();
    assert_eq!(c.sources, w.sources);
    let far = c.hull_points(0, 8)[1];
    assert!(
        near(far[0], 200. * 30f64.to_radians().cos(), 1e-9),
        "{far:?}"
    );
    assert!(
        near(far[2], -200. * 30f64.to_radians().sin(), 1e-9),
        "{far:?}"
    );
    match (c.entries[0].prim, c.entries[1].prim) {
        (Prim::Hull { radius, .. }, Prim::Sphere { center, radius: r }) => {
            assert_eq!((radius, r), (2., 5.));
            assert!(near(center[2], -100., 1e-9), "{center:?}");
        }
        other => panic!("{other:?}"),
    }
    // A pure translation lands where `copy_sources` puts the piece.
    let t = w
        .copy_sources_moved(&[0, 1], &Motion::translation([1., 2., 3.]), &b)
        .unwrap();
    let u = w.copy_sources(&[0, 1], [1., 2., 3.], &b).unwrap();
    assert_eq!(t.points, u.points);
    assert_eq!(t.entries, u.entries);
}

/// A ramp hinged at one end that turns down to the floor carries a walker
/// standing on it by the change of the motion, and lets one walk up it
/// from the floor once it lies low; a walker elsewhere stays
/// (`walk_platform_rigid_motion_v1` with `walk_platform_sequence_ride_v1`).
#[test]
fn a_rigid_ride_turns_a_ramp_down_to_the_floor_and_carries_its_rider() {
    use crate::platform::RigidRide;
    use crate::Motion;
    let b = budget();
    let mut ground = World::new();
    floor(&mut ground, &b);
    // A ramp 400 long, 48 to 50 above the floor, hinged at x = 0.
    let mut ramp = World::new();
    ramp.add_hull(&cuboid([0., -60., 48.], [400., 60., 50.]), 0., "ramp", &b)
        .unwrap();
    // Turned by asin(48 / 400) about +y through the hinge: the far end
    // goes down to the floor.
    let angle = (48f64 / 400.).asin();
    let down = Motion {
        rotation: [(angle / 2.).cos(), 0., (angle / 2.).sin(), 0.],
        pivot: [0., 0., 49.],
        translation: [0.; 3],
    };
    let track = vec![(1., Motion::IDENTITY), (2., down)];
    let dt = Settings::DEFAULT.tick;
    // A rider at the middle of the ramp goes down by about half the drop.
    let mut set: WorldSet<u32> = WorldSet::new();
    set.insert(0, ground.clone()).unwrap();
    let mut ride = RigidRide::new(&mut set, 1, ramp.clone(), track.clone(), 0., &b).unwrap();
    let mut ch = character([200., 0., 100.]);
    ch.settle(&set, 600);
    assert!(ch.grounded && near(ch.feet[2], 50., 0.5), "{:?}", ch.feet);
    let mut t = 0.;
    while t < 3. {
        ride.advance(&mut set, &mut ch, t + dt, &b).unwrap();
        ch.tick(&set, Input::default());
        t += dt;
    }
    assert!(ch.grounded, "{:?}", ch.feet);
    assert!(near(ch.feet[2], 50. - 24., 1.5), "{:?}", ch.feet);
    assert!(
        near(ride.carried, ch.feet[2] - 50., 1.5),
        "{}",
        ride.carried
    );
    // From the floor beyond the far end the walker walks up the lowered
    // ramp (its end below the step height); with the ramp unturned the
    // 50-unit edge stops it.
    for (second, climbs) in [(3., true), (0., false)] {
        let mut set: WorldSet<u32> = WorldSet::new();
        set.insert(0, ground.clone()).unwrap();
        let r = RigidRide::new(&mut set, 1, ramp.clone(), track.clone(), second, &b).unwrap();
        assert_eq!(r.motion, if climbs { down } else { Motion::IDENTITY });
        let mut ch = character([480., 0., 5.]);
        ch.settle(&set, 600);
        for _ in 0..240 {
            ch.tick(&set, ahead(std::f64::consts::PI));
        }
        if climbs {
            assert!(ch.feet[0] < 300. && ch.feet[2] > 10., "{:?}", ch.feet);
        } else {
            assert!(ch.feet[0] > 400. && ch.feet[2] < 1., "{:?}", ch.feet);
        }
    }
}

#[test]
fn the_rigid_motion_rule_is_registered_and_pending() {
    assert_eq!(
        hypotheses::status(crate::platform::rules::RIGID_MOTION),
        Some(Status::Pending)
    );
    assert_eq!(
        hypotheses::status(hypotheses::SEQUENCE_CHAIN_POSE),
        Some(Status::Pending)
    );
}

/// A probe walked by the character itself says where it stopped, why and
/// what wall held it, and goes on from there along the next leg.
#[test]
fn a_walk_probe_says_where_and_why_it_stopped() {
    use crate::controller::ProbeStop;
    let b = budget();
    let mut w = World::new();
    floor(&mut w, &b);
    let wall = w
        .add_hull(
            &cuboid([140.0, -60.0, 0.0], [170.0, 60.0, 60.0]),
            0.0,
            "cabinet",
            &b,
        )
        .unwrap();
    let mut c = character([0.0, 0.0, 0.0]);
    c.settle(&w, 600);
    let p = c.clone().walk_toward(&w, [300.0, 0.0, 0.0]);
    assert!(!p.reached);
    assert_eq!(p.stop, Some(ProbeStop::Blocked));
    assert!(p.feet[0] > 60.0 && p.feet[0] < 140.0, "{:?}", p.feet);
    assert_eq!(p.wall.map(|g| g.source), Some(wall));
    // Two legs round it: the second starts where the first ended.
    let first = c.walk_toward(&w, [100.0, 150.0, 0.0]);
    assert!(first.reached && first.stop.is_none());
    let second = c.walk_toward(&w, [300.0, 150.0, 0.0]);
    assert!(second.reached);
    assert!(c.feet[0] > 280.0);
}

#[test]
fn a_walk_probe_is_stopped_by_low_furniture_a_sight_line_passes_over() {
    let b = budget();
    let mut w = World::new();
    floor(&mut w, &b);
    // A cabinet 60 units high across the line from (0,0) to (300,0): the
    // eye (above 60) sees over it, the walker cannot cross it.
    w.add_hull(
        &cuboid([140.0, -60.0, 0.0], [170.0, 60.0, 60.0]),
        0.0,
        "cabinet",
        &b,
    )
    .unwrap();
    let mut c = character([0.0, 0.0, 0.0]);
    c.settle(&w, 600);
    let before = c.feet;
    assert!(!c.walks_to(&w, [300.0, 0.0, 0.0]));
    // Beside the cabinet the line is open, and the probe left the
    // character where it stood.
    assert!(c.walks_to(&w, [300.0, 200.0, 0.0]));
    assert!(c.walks_to(&w, [100.0, 0.0, 0.0]));
    assert_eq!(c.feet, before);
    // A wall the line meets at a shallow angle: sliding along it is
    // not walking the line.
    let mut w2 = World::new();
    floor(&mut w2, &b);
    w2.add_hull(
        &cuboid([0.0, 40.0, 0.0], [600.0, 60.0, 300.0]),
        0.0,
        "wall",
        &b,
    )
    .unwrap();
    assert!(!c.walks_to(&w2, [600.0, 120.0, 0.0]));
    // A step below the step height is walked.
    let mut w3 = World::new();
    floor(&mut w3, &b);
    w3.add_hull(
        &cuboid([150.0, -300.0, 0.0], [600.0, 300.0, P.step_height - 2.0]),
        0.0,
        "ledge",
        &b,
    )
    .unwrap();
    assert!(c.walks_to(&w3, [300.0, 0.0, P.step_height - 2.0]));
}

#[test]
fn a_walk_probe_climbs_porch_steps_the_walker_climbs() {
    // Porch steps: risers of 8 units, treads of 12, five of them, then a
    // landing. The walker climbs them at its tick; the probe, from the
    // foot or from a tread, walks the line up them too.
    let b = budget();
    for (rise, tread) in [(8.0, 12.0), (8.0, 10.0), (7.5, 14.0), (10.0, 11.0)] {
        let mut w = World::new();
        floor(&mut w, &b);
        for i in 0..5 {
            let x0 = 100.0 + tread * f64::from(i);
            let top = rise * f64::from(i + 1);
            w.add_hull(
                &cuboid([x0, -200.0, 0.0], [400.0, 200.0, top]),
                0.0,
                "step",
                &b,
            )
            .unwrap();
        }
        let p = Params {
            walk_speed: 300.0,
            ..P
        };
        let mut walker = Character::new(p, Settings::DEFAULT, [0.0, 0.0, 0.0]).unwrap();
        walker.settle(&w, 600);
        let top = 5.0 * rise;
        // The walker climbs them at its own tick.
        let mut climbed = false;
        for _ in 0..600 {
            let s = walker.tick(
                &w,
                Input {
                    run: true,
                    ..ahead(0.0)
                },
            );
            if s.feet[0] > 220.0 && (s.feet[2] - top).abs() < 1.0 {
                climbed = true;
                break;
            }
        }
        assert!(
            climbed,
            "rise {rise} tread {tread}: the walker does not climb"
        );
        // The probe: from the foot to the landing, and from each tread a
        // short way up (a trail point 8 to 30 units on).
        let mut c = Character::new(p, Settings::DEFAULT, [60.0, 0.0, 0.0]).unwrap();
        c.settle(&w, 600);
        assert!(
            c.walks_to(&w, [260.0, 0.0, top]),
            "rise {rise} tread {tread}: the probe does not walk up from the foot"
        );
        for i in 0..4 {
            let x = 100.0 + tread * (f64::from(i) + 0.5);
            let mut c = Character::new(
                p,
                Settings::DEFAULT,
                [x, 0.0, rise * f64::from(i + 1) + 1.0],
            )
            .unwrap();
            c.settle(&w, 600);
            for d in [9.0, 16.0, 30.0] {
                assert!(
                    c.walks_to(&w, [x + d, 0.0, c.feet[2] + rise]),
                    "rise {rise} tread {tread}: the probe from tread {i} at {:?} does not walk {d} units up",
                    c.feet
                );
            }
        }
    }
}

#[test]
fn a_huge_finite_extent_grows_the_grid_cell_instead_of_overflowing() {
    let b = Budget::new(1 << 24);
    let mut w = World::new();
    w.add_sphere([0.0, 0.0, 0.0], 1.0, "near", &b).unwrap();
    // Far enough that extent / cell saturates a u64.
    w.add_sphere([1e30, 1e30, 0.0], 1.0, "far", &b).unwrap();
    assert!(w.add_sphere([2.0, 0.0, 0.0], 1.0, "next", &b).is_ok());
}

/// An entry numbered across the set gives its own world's box (the window's
/// held cue reads the top of what blocked the walker).
#[test]
fn an_entry_numbered_across_the_set_gives_its_box() {
    let b = budget();
    let set = two_floors(&b);
    let mut boxes = Vec::new();
    for (_, w, (entry0, _)) in set.pieces() {
        for (i, e) in w.entries.iter().enumerate() {
            boxes.push((entry0 + i as u32, e.bounds));
        }
    }
    assert!(boxes.len() >= 4);
    for (n, bx) in &boxes {
        assert_eq!(set.entry_bounds(*n), Some(*bx));
    }
    let past = boxes.iter().map(|(n, _)| *n).max().unwrap() + 1;
    assert_eq!(set.entry_bounds(past), None);
    // The ball of the second floor stands 40 units above its floor.
    let tops: Vec<f64> = boxes.iter().map(|(_, bx)| bx.max[2]).collect();
    assert!(tops.iter().any(|t| (t - 40.0).abs() < 1e-9));
}

/// How high the shapes holding a character reach (the play window's held
/// cue, round 34): a wall of stacked mesh strips taller than the capsule
/// reaches the top of its core, however low the strip the tick met last; a
/// curb above the step height reaches its own top, within a sample's step;
/// the floor under the feet never counts, and nothing touches in the open.
#[test]
fn the_highest_steep_touch_is_how_high_the_holding_shapes_reach() {
    let b = budget();
    let cos = P.max_slope_degrees.to_radians().cos();
    let top = |c: &Character, w: &World| {
        w.highest_steep_touch(
            c.segment(c.feet),
            P.radius,
            1.0,
            cos,
            &|_| true,
            &mut Vec::new(),
        )
        .map(|z| z - c.feet[2])
    };
    // A wall of thirty-unit strips, one entry each, 300 units high.
    let mut w = World::new();
    floor(&mut w, &b);
    let strips: Vec<[V3; 3]> = (0..10)
        .flat_map(|k| {
            let (z0, z1) = (30.0 * f64::from(k), 30.0 * f64::from(k + 1));
            quad(
                [100.0, -500.0, z0],
                [100.0, 500.0, z0],
                [100.0, 500.0, z1],
                [100.0, -500.0, z1],
            )
        })
        .collect();
    w.add_triangles(&strips, "wall", &b).unwrap();
    let mut c = character([0.0, 0.0, 0.0]);
    c.settle(&w, 600);
    assert_eq!(top(&c, &w), None);
    let states = run(&mut c, &w, ahead(0.0), 120);
    assert!(states.last().is_some_and(|s| s.blocked));
    let t = top(&c, &w).unwrap();
    // A wall beside the core touches its top sample's sphere at that
    // sample's height: the top of the core.
    assert!(near(t, P.height - P.radius, 1e-6), "{t}");
    // A curb 10 units above the step height: held, and reaching its top.
    let h = P.step_height + 10.0;
    let mut w = World::new();
    floor(&mut w, &b);
    w.add_hull(
        &cuboid([100.0, -500.0, 0.0], [160.0, 500.0, h]),
        0.0,
        "curb",
        &b,
    )
    .unwrap();
    let mut c = character([0.0, 0.0, 0.0]);
    c.settle(&w, 600);
    let states = run(&mut c, &w, ahead(0.0), 120);
    assert!(states.last().is_some_and(|s| s.blocked));
    let t = top(&c, &w).unwrap();
    assert!(t <= h + 1e-6 && t > h - crate::world::TOUCH_STEP, "{t} {h}");
}

/// Two solids close: walking into a corner mostly toward one wall, the
/// tick's recorded wall contact is the wall that holds the walk (its
/// normal most against the wished direction), whichever of the two the
/// last push came out of.
#[test]
fn the_recorded_wall_is_the_one_that_holds_the_walk() {
    let b = budget();
    for order in [false, true] {
        let mut w = World::new();
        floor(&mut w, &b);
        let add = |w: &mut World, name: &str, min: V3, max: V3| {
            w.add_hull(&cuboid(min, max), 0.0, name, &b).unwrap()
        };
        // A front wall across +X and a side wall along +Y, meeting in a
        // corner; added in either order.
        let (front, side) = if order {
            let f = add(&mut w, "front", [100.0, -500.0, 0.0], [120.0, 500.0, 300.0]);
            let s = add(&mut w, "side", [-500.0, 60.0, 0.0], [120.0, 80.0, 300.0]);
            (f, s)
        } else {
            let s = add(&mut w, "side", [-500.0, 60.0, 0.0], [120.0, 80.0, 300.0]);
            let f = add(&mut w, "front", [100.0, -500.0, 0.0], [120.0, 500.0, 300.0]);
            (f, s)
        };
        let mut c = character([0.0, 0.0, 0.0]);
        c.settle(&w, 600);
        // Heading 20 degrees off +X toward +Y: into the corner, mostly at
        // the front wall.
        let states = run(&mut c, &w, ahead(20f64.to_radians()), 240);
        let last = states.last().unwrap();
        assert!(last.blocked, "{last:?}");
        assert_eq!(last.wall.map(|g| g.source), Some(front), "order {order}");
        assert_ne!(front, side);
    }
}

/// A walk probe that begins in the air (a leg after one that ended over a
/// drop, the 37th A's hillside below the lift yard) falls before it walks:
/// with a budget of the flat's ticks and eight more it was refused as too
/// far although the character, landed, walks on to the corner.
#[test]
fn a_walk_probe_begun_in_the_air_is_not_refused_as_too_far() {
    use crate::controller::ProbeStop;
    let b = budget();
    let mut w = World::new();
    floor(&mut w, &b);
    let c = character([0.0, 0.0, 120.0]);
    let p = c.clone().walk_toward(&w, [200.0, 0.0, 0.0]);
    assert!(p.reached, "{p:?}");
    assert_ne!(p.stop, Some(ProbeStop::TooFar));
    // A leg that is walked whole but much longer than any slack: still
    // refused when it cannot get there (a wall across it).
    let mut walled = World::new();
    floor(&mut walled, &b);
    walled
        .add_hull(
            &cuboid([100.0, -500.0, 0.0], [120.0, 500.0, 300.0]),
            0.0,
            "wall",
            &b,
        )
        .unwrap();
    let mut c = character([0.0, 0.0, 0.0]);
    c.settle(&walled, 600);
    assert!(!c.clone().walk_toward(&walled, [400.0, 0.0, 0.0]).reached);
}

/// A leg off a deck to a point on the ground below it: the plain probe
/// walks it (the target is low, the drop no lower than it), a probe with a
/// fall limit refuses it as dropped (forty-eighth round: the play mode's
/// way led off a deck's approach to the ground under the deck).
#[test]
fn a_walk_probe_with_a_fall_limit_refuses_a_leg_off_a_deck() {
    use crate::controller::ProbeStop;
    let b = budget();
    let mut w = World::new();
    floor(&mut w, &b);
    w.add_hull(
        &cuboid([-500.0, -100.0, 0.0], [100.0, 100.0, 300.0]),
        0.0,
        "deck",
        &b,
    )
    .unwrap();
    w.rebuild(256.0, &b).unwrap();
    let mut c = character([0.0, 0.0, 305.0]);
    c.settle(&w, 600);
    assert!(c.grounded && near(c.feet[2], 300.0, 1.0), "{:?}", c.feet);
    let to = [400.0, 0.0, 0.0];
    let plain = c.clone().walk_toward_within(&w, to, 1e9);
    assert!(plain.reached, "{plain:?}");
    let limited = c.clone().walk_toward_falls(&w, to, 1e9, 150.0);
    assert!(!limited.reached, "{limited:?}");
    assert_eq!(limited.stop, Some(ProbeStop::Dropped));
    // On the deck itself: walked.
    let on = c
        .clone()
        .walk_toward_falls(&w, [-400.0, 0.0, 300.0], 1e9, 150.0);
    assert!(on.reached, "{on:?}");
}

/// A probe walk spread over several calls of a few ticks each ends where
/// and as the walk made at once does (W2c: the viewer's cue walks a few
/// ticks a slice): blocked by a wall, reached on the floor, dropped off a
/// deck with a fall limit, reached on the deck, refused too far, and
/// `walks_to`'s answer from `walks_to_steps`.
#[test]
fn a_probe_walk_in_steps_ends_as_the_walk_at_once() {
    let b = budget();
    let mut w = World::new();
    floor(&mut w, &b);
    w.add_hull(
        &cuboid([-500.0, -100.0, 0.0], [100.0, 100.0, 300.0]),
        0.0,
        "deck",
        &b,
    )
    .unwrap();
    w.add_hull(
        &cuboid([-300.0, 300.0, 0.0], [-280.0, 900.0, 300.0]),
        0.0,
        "wall",
        &b,
    )
    .unwrap();
    // A long strip on from the floor: far enough to run out of ticks.
    w.add_triangles(&rect(1000.0, 120_000.0, 400.0, 800.0, 0.0), "strip", &b)
        .unwrap();
    w.rebuild(256.0, &b).unwrap();
    let mut on_deck = character([0.0, 0.0, 305.0]);
    on_deck.settle(&w, 600);
    let mut below = character([-100.0, 600.0, 5.0]);
    below.settle(&w, 600);
    let cases: [(&Character, V3, f64, f64); 7] = [
        (&on_deck, [400.0, 0.0, 0.0], 1e9, 150.0),
        (&on_deck, [130.0, 0.0, 0.0], 1e9, 150.0),
        (&on_deck, [-400.0, 0.0, 300.0], 1e9, 150.0),
        (&on_deck, [400.0, 0.0, 0.0], 1e9, f64::INFINITY),
        (&below, [-600.0, 600.0, 0.0], 16.0, f64::INFINITY),
        (&below, [600.0, 600.0, 0.0], 16.0, f64::INFINITY),
        (&below, [100_000.0, 600.0, 0.0], 16.0, f64::INFINITY),
    ];
    let mut stops = Vec::new();
    for (c, to, slide, fall) in cases {
        let mut whole = c.clone();
        let at_once = whole.walk_toward_falls(&w, to, slide, fall);
        stops.push((at_once.reached, at_once.stop));
        for most in [1, 3, 7, 64] {
            let mut steps = controller::WalkSteps::begin_for_tests(c.clone(), to, slide, fall);
            let mut calls = 0;
            let got = loop {
                calls += 1;
                if let Some(p) = steps.on(&w, most) {
                    break p;
                }
            };
            assert_eq!(got, at_once, "{to:?} by {most}");
            assert!(
                calls > steps.walked() as usize / (most as usize + 1),
                "{calls}"
            );
            // Asked again once ended: the same answer, no tick more.
            let walked = steps.walked();
            assert_eq!(steps.on(&w, most), Some(at_once));
            assert_eq!(steps.walked(), walked);
        }
    }
    use crate::controller::ProbeStop;
    assert_eq!(
        stops,
        vec![
            (false, Some(ProbeStop::Dropped)),
            (false, Some(ProbeStop::Dropped)),
            (true, None),
            (true, None),
            (false, Some(ProbeStop::Blocked)),
            (true, None),
            (false, Some(ProbeStop::TooFar)),
        ]
    );
    for to in [[-600.0, 600.0, 0.0], [600.0, 600.0, 0.0]] {
        let mut steps = below.walks_to_steps(to);
        let got = loop {
            if let Some(p) = steps.on(&w, 5) {
                break p;
            }
        };
        assert_eq!(got.reached, below.walks_to(&w, to), "{to:?}");
    }
}

/// One step for everything that moves (AGENTS.md): frames of any length
/// give whole steps of the same length, the rest kept for the next frame;
/// over the same seconds 30, 60 and 144 frames a second give the same
/// steps, and a frame longer than the cap runs the cap's steps.
#[test]
fn frames_of_any_length_give_whole_steps() {
    let tick = 1.0 / 60.0;
    for fps in [30.0, 60.0, 144.0] {
        let mut c = StepClock::default();
        let mut n = 0;
        for _ in 0..(2.0 * fps) as u32 {
            n += c.take(1.0 / fps, tick);
        }
        assert_eq!((n, c.steps), (120, 120), "{fps}");
    }
    let mut c = StepClock::default();
    assert_eq!(c.take(1.0, tick), controller::MAX_TICKS_PER_STEP);
    assert_eq!(c.take(0.0, tick), 0);
    assert_eq!(c.take(f64::NAN, tick), 0);
    assert_eq!(c.take(1.0, 0.0), 0);
    // A walker stepped by frames of 30 and 144 a second stands at the same
    // feet after the same steps.
    let b = budget();
    let mut w = World::new();
    floor(&mut w, &b);
    w.rebuild(256.0, &b).unwrap();
    let input = Input {
        forward: 1.0,
        right: 0.25,
        heading: 30.0,
        run: false,
    };
    let walk = |fps: f64| {
        let mut ch = Character::new(P, Settings::DEFAULT, [0.0, 0.0, 0.0]).unwrap();
        for _ in 0..(3.0 * fps) as u32 {
            ch.step(&w, input, 1.0 / fps);
        }
        (ch.ticks, ch.feet)
    };
    assert_eq!(walk(30.0), walk(144.0));
}
