//! Where the objective the run displays points, for a viewer's aid
//! (`--play-objective-aim`; `spec/play.md`, On screen): the objective's
//! targets as the quest record stores them (QSTA: an alias index of the
//! quest, flag bits, a keyword and the target's own conditions), the
//! reference each target's alias holds (read from the run by
//! `fo4_vm::quest::Quests::alias_holds`), that reference's stored space and
//! position, and, when it stands in another space, the load doors that
//! link the two spaces directly. Which of several targets is pointed at,
//! and that a target counts whatever its conditions say, are the pending
//! rule `play_objective_target_nearest_v1` ([`aim`]); nothing here reaches
//! the run.
use fo4_core::Budget;
use fo4_plugin::{
    typed::{CellKind, Store},
    FormKey,
};
use fo4_scene::timeline::norm;

/// One target of an objective as the record stores it (QSTA).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// The alias index of the quest it names (i32 at 0 of QSTA).
    pub alias: i32,
    /// QSTA's flag bits, kept as stored.
    pub flags: u32,
    /// How many conditions (CTDA) follow it.
    pub conditions: usize,
}

/// The targets of objective `objective` of quest `quest`, in stored order.
pub fn targets(
    store: &Store,
    quest: &FormKey,
    objective: i32,
    b: &Budget,
) -> Result<Vec<Target>, String> {
    let (r, plugin) = store
        .raw_with_plugin(quest, b)
        .map_err(|e| e.to_string())?
        .ok_or("no winning record of the quest")?;
    let ctx = fo4_plugin::actor::Context {
        order: store.order(),
        plugin,
    };
    let q = fo4_plugin::quest::Quest::read(&r, ctx, b).map_err(|e| e.to_string())?;
    let n = u16::try_from(objective).map_err(|_| "an objective index outside the record's")?;
    let o = q
        .objective(n)
        .ok_or("the record holds no objective of that index")?;
    Ok(o.targets
        .iter()
        .map(|t| Target {
            alias: t.alias,
            flags: t.flags,
            conditions: t.conditions.len(),
        })
        .collect())
}

/// Where a placed reference is stored: its space (an interior cell, or the
/// worldspace of an exterior cell) and position, through the placements'
/// index `cells`.
pub fn place_of(
    store: &Store,
    cells: &fo4_vm::track::Cells,
    k: &FormKey,
    b: &Budget,
) -> Result<(FormKey, [f64; 3]), String> {
    fo4_vm::track::stored_position_with(store, b.max(), k, Some(cells))
        .map(|(space, pos)| (norm(&space), pos))
        .map_err(String::from)
}

/// The places in space `from` of the load doors that lead straight into
/// space `to` (one door, no space between), from the doors' `XTEL`
/// (`world_load_door_xtel_v1`'s reading): when `to` is an interior cell,
/// the teleport positions of its doors whose `XTEL` door stands in `from`
/// (where a crossing from `to` puts the player in `from`, next to the door
/// that leads back in); else, when `from` is an interior cell, the
/// positions of its own doors whose `XTEL` door stands in `to`. Between two
/// worldspaces, none.
pub fn doors_toward(
    store: &Store,
    cells: &fo4_vm::track::Cells,
    from: &FormKey,
    to: &FormKey,
    b: &Budget,
) -> Vec<[f64; 3]> {
    let interior = |k: &FormKey| store.kind(k) == Some(CellKind::Interior);
    let (cell, other, own) = if interior(to) {
        (to, from, false)
    } else if interior(from) {
        (from, to, true)
    } else {
        return Vec::new();
    };
    let Ok(ch) = store.children(cell, b) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for kid in ch.active.iter().chain(&ch.disabled) {
        if kid.signature != *b"REFR" {
            continue;
        }
        let rb = b.child();
        let Ok(Some((r, plugin))) = store.raw_with_plugin(&kid.key, &rb) else {
            continue;
        };
        let Ok(Some(tp)) = fo4_vm::track::teleport_of(store, &r, plugin) else {
            continue;
        };
        if cells.space(store, &tp.door).map(|s| norm(&s)) != Some(norm(other)) {
            continue;
        }
        if own {
            if let Ok((_, at)) = place_of(store, cells, &kid.key, &rb) {
                out.push(at);
            }
        } else {
            out.push(tp.pos);
        }
    }
    out
}

/// What the objective aid points at.
#[derive(Debug, Clone, PartialEq)]
pub enum Aim {
    /// A target in the walker's space, at this place.
    Target([f64; 3]),
    /// No target in the walker's space: the nearest load door of this
    /// space that leads straight into a target's space.
    Door([f64; 3]),
    /// Targets, none in this space and no door of it leading to one.
    Elsewhere,
}

/// Ground distance.
fn ground(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The objective aid under `play_objective_target_nearest_v1`: of the
/// targets' places `at` (each target whose alias holds a placed reference,
/// whatever the target's conditions say), the nearest on the ground to
/// `feet` among those in `space`; else the nearest of the doors `doors`
/// gives for each other space a target stands in; else
/// [`Aim::Elsewhere`]. `None`: no target has a place.
pub fn aim(
    space: &FormKey,
    feet: [f64; 3],
    at: &[(FormKey, [f64; 3])],
    mut doors: impl FnMut(&FormKey) -> Vec<[f64; 3]>,
) -> Option<Aim> {
    if at.is_empty() {
        return None;
    }
    let space = norm(space);
    let nearest = |ps: &mut dyn Iterator<Item = [f64; 3]>| {
        ps.min_by(|a, b| ground(*a, feet).total_cmp(&ground(*b, feet)))
    };
    if let Some(p) = nearest(&mut at.iter().filter(|(s, _)| norm(s) == space).map(|t| t.1)) {
        return Some(Aim::Target(p));
    }
    let mut others: Vec<FormKey> = at.iter().map(|t| norm(&t.0)).collect();
    others.sort_by(|a, b| (a.plugin.as_str(), a.object_id).cmp(&(b.plugin.as_str(), b.object_id)));
    others.dedup();
    let all: Vec<[f64; 3]> = others.iter().flat_map(&mut doors).collect();
    Some(match nearest(&mut all.into_iter()) {
        Some(p) => Aim::Door(p),
        None => Aim::Elsewhere,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use fo4_core::{Limits, ReadAt, SliceSource};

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
    fn group(kind: u32, label: [u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = b"GRUP".to_vec();
        out.extend(((24 + data.len()) as u32).to_le_bytes());
        out.extend(label);
        out.extend(kind.to_le_bytes());
        out.extend([0; 8]);
        out.extend(data);
        out
    }
    fn w(v: u32) -> Vec<u8> {
        v.to_le_bytes().to_vec()
    }
    fn data(pos: [f32; 3]) -> Vec<u8> {
        pos.into_iter()
            .chain([0.0; 3])
            .flat_map(f32::to_le_bytes)
            .collect()
    }
    fn xtel(door: u32, pos: [f32; 3]) -> Vec<u8> {
        let mut d = w(door);
        d.extend(pos.into_iter().chain([0.0; 3]).flat_map(f32::to_le_bytes));
        d.extend([0; 8]);
        d
    }
    struct Owned(Vec<u8>);
    impl ReadAt for Owned {
        fn name(&self) -> &str {
            "t.esm"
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

    const WRLD: u32 = 0x800;
    const EXT: u32 = 0x801;
    const DOOR: u32 = 0x803;
    const OUT_DOOR: u32 = 0x811;
    const ROOM: u32 = 0x830;
    const IN_DOOR: u32 = 0x831;
    const MARK: u32 = 0x832;
    const QUEST: u32 = 0x840;

    /// A worldspace with one exterior cell holding a door at
    /// (1000, 1100, 0) that leads into a room; the room's door leads out to
    /// (1000, 1000, 0) and a marker stands at (40, 50, 0) in the room. A
    /// quest whose objective 10 has two targets: alias 0 (forced to the
    /// marker, two conditions) and alias 1 (no fill in the records).
    fn store() -> Store {
        let outside = record(
            b"REFR",
            OUT_DOOR,
            &[
                sub(b"NAME", &w(DOOR)),
                sub(b"XTEL", &xtel(IN_DOOR, [0.0, 40.0, 0.0])),
                sub(b"DATA", &data([1000.0, 1100.0, 0.0])),
            ]
            .concat(),
        );
        let mut xclc = w(0);
        xclc.extend(w(0));
        xclc.extend(w(0));
        let ext = record(
            b"CELL",
            EXT,
            &[sub(b"DATA", &2u16.to_le_bytes()), sub(b"XCLC", &xclc)].concat(),
        );
        let world = [
            record(b"WRLD", WRLD, &sub(b"EDID", b"W\0")),
            group(
                1,
                WRLD.to_le_bytes(),
                &[
                    ext,
                    group(6, EXT.to_le_bytes(), &group(9, EXT.to_le_bytes(), &outside)),
                ]
                .concat(),
            ),
        ]
        .concat();
        let inside = [
            record(
                b"REFR",
                IN_DOOR,
                &[
                    sub(b"NAME", &w(DOOR)),
                    sub(b"XTEL", &xtel(OUT_DOOR, [1000.0, 1000.0, 0.0])),
                    sub(b"DATA", &data([0.0, 0.0, 0.0])),
                ]
                .concat(),
            ),
            record(
                b"REFR",
                MARK,
                &[
                    sub(b"NAME", &w(DOOR)),
                    sub(b"DATA", &data([40.0, 50.0, 0.0])),
                ]
                .concat(),
            ),
        ]
        .concat();
        let room = [
            record(b"CELL", ROOM, &sub(b"DATA", &1u16.to_le_bytes())),
            group(
                6,
                ROOM.to_le_bytes(),
                &group(9, ROOM.to_le_bytes(), &inside),
            ),
        ]
        .concat();
        let mut dnam = 0u16.to_le_bytes().to_vec();
        dnam.extend([30, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let target = |alias: i32| {
            let mut d = alias.to_le_bytes().to_vec();
            d.extend([0; 8]);
            sub(b"QSTA", &d)
        };
        let quest = [
            sub(b"EDID", b"Q\0"),
            sub(b"DNAM", &dnam),
            sub(b"QOBJ", &10u16.to_le_bytes()),
            sub(b"FNAM", &[0; 4]),
            target(0),
            sub(b"CTDA", &[0; 32]),
            sub(b"CTDA", &[0; 32]),
            target(1),
            sub(b"ANAM", &2u32.to_le_bytes()),
            sub(b"ALST", &w(0)),
            sub(b"ALID", b"A\0"),
            sub(b"FNAM", &[0; 4]),
            sub(b"ALFR", &w(MARK)),
            sub(b"ALED", &[]),
            sub(b"ALST", &w(1)),
            sub(b"ALID", b"B\0"),
            sub(b"FNAM", &[0; 4]),
            sub(b"ALED", &[]),
        ]
        .concat();
        let mut hedr = 0.95f32.to_le_bytes().to_vec();
        hedr.extend(8u32.to_le_bytes());
        hedr.extend(0x900u32.to_le_bytes());
        let mut plugin = record(b"TES4", 0, &sub(b"HEDR", &hedr));
        plugin[8..12].copy_from_slice(&fo4_plugin::MASTER.to_le_bytes());
        plugin.extend(group(
            0,
            *b"DOOR",
            &record(b"DOOR", DOOR, &sub(b"EDID", b"D\0")),
        ));
        plugin.extend(group(0, *b"QUST", &record(b"QUST", QUEST, &quest)));
        plugin.extend(group(0, *b"CELL", &group(2, [0; 4], &room)));
        plugin.extend(group(0, *b"WRLD", &world));
        let sources: Vec<(String, Box<dyn ReadAt>)> =
            vec![("t.esm".into(), Box::new(Owned(plugin)))];
        Store::from_sources(
            fo4_core::Game::Fallout4,
            sources,
            Limits::default(),
            &Budget::new(8 << 20),
        )
        .unwrap()
    }

    /// A synthetic quest: the objective's targets as stored, the forced
    /// reference's stored place, and the doors that link the room and the
    /// worldspace in both directions.
    #[test]
    fn an_objectives_targets_places_and_doors_come_from_the_records() {
        let store = store();
        let b = Budget::new(8 << 20);
        let t = targets(&store, &k(QUEST), 10, &b).unwrap();
        assert_eq!(
            t,
            [
                Target {
                    alias: 0,
                    flags: 0,
                    conditions: 2
                },
                Target {
                    alias: 1,
                    flags: 0,
                    conditions: 0
                }
            ]
        );
        assert!(targets(&store, &k(QUEST), 11, &b).is_err());
        let cells = fo4_vm::track::Cells::read(&store);
        let (space, at) = place_of(&store, &cells, &k(MARK), &b).unwrap();
        assert_eq!((space.clone(), at), (k(ROOM), [40.0, 50.0, 0.0]));
        // From the worldspace into the room: where its door puts the
        // player outside; from the room out: the room's own door.
        assert_eq!(
            doors_toward(&store, &cells, &k(WRLD), &k(ROOM), &b),
            [[1000.0, 1000.0, 0.0]]
        );
        assert_eq!(
            doors_toward(&store, &cells, &k(ROOM), &k(WRLD), &b),
            [[0.0, 0.0, 0.0]]
        );
        // Walking outside, the aid points at the door toward the room.
        let aim = aim(&k(WRLD), [0.0; 3], &[(space, at)], |to| {
            doors_toward(&store, &cells, &k(WRLD), to, &b)
        });
        assert_eq!(aim, Some(Aim::Door([1000.0, 1000.0, 0.0])));
    }

    fn k(n: u32) -> FormKey {
        FormKey {
            plugin: "t.esm".into(),
            object_id: n,
        }
    }

    #[test]
    fn the_aim_is_the_nearest_target_of_the_walkers_space() {
        let at = [
            (k(1), [1000.0, 0.0, 0.0]),
            (k(2), [10.0, 0.0, 0.0]),
            (k(1), [0.0, 300.0, 0.0]),
        ];
        let none = |_: &FormKey| -> Vec<[f64; 3]> { panic!("no door asked") };
        assert_eq!(
            aim(&k(1), [0.0; 3], &at, none),
            Some(Aim::Target([0.0, 300.0, 0.0]))
        );
    }

    #[test]
    fn a_target_in_another_space_is_reached_by_its_door_or_said_to_be_elsewhere() {
        let at = [(k(2), [10.0, 0.0, 0.0]), (k(3), [0.0, 0.0, 0.0])];
        let doors = |s: &FormKey| match s.object_id {
            2 => vec![[500.0, 0.0, 0.0], [90.0, 0.0, 0.0]],
            _ => vec![[-200.0, 0.0, 0.0]],
        };
        assert_eq!(
            aim(&k(1), [0.0; 3], &at, doors),
            Some(Aim::Door([90.0, 0.0, 0.0]))
        );
        assert_eq!(
            aim(&k(1), [0.0; 3], &at, |_| Vec::new()),
            Some(Aim::Elsewhere)
        );
        assert_eq!(aim(&k(1), [0.0; 3], &[], |_| Vec::new()), None);
    }
}
