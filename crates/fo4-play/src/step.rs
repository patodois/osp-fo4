//! Where the run waits for the walker to stand, for a viewer's aid
//! (`--play-objective-distance`; `spec/play.md`, On screen): a distance
//! registration the run holds (`RegisterForDistanceLessThanEvent`, kept as
//! `fo4_vm::track::DistanceReg` under `world_distance_events_v1`) between
//! the player and a placed reference, not raised yet, is read as a place
//! the run waits for the walker to come within, and the aid gives the way
//! into it: the distance left to the threshold and the side
//! (`play_objective_distance_registration_v1`). Nothing here reaches the
//! run.
use fo4_plugin::FormKey;
use fo4_vm::world::World;

/// A place the run waits for the walker to come within.
#[derive(Debug, Clone, PartialEq)]
pub struct Wait {
    /// The reference the registration names beside the player.
    pub reference: FormKey,
    /// The reference's place in the walker's space.
    pub at: [f64; 3],
    /// The registration's threshold (game units, in three dimensions as the
    /// run measures it).
    pub within: f64,
    /// The second the registration was made.
    pub since: f64,
}

/// One registration as [`waited`] reads it: whether one side is the
/// player, the other side's record, the threshold, whether it is a
/// less-than registration, whether it was raised, its second.
#[derive(Debug, Clone, PartialEq)]
pub struct Reg {
    pub player: bool,
    pub other: Option<FormKey>,
    pub threshold: f64,
    pub less: bool,
    pub fired: bool,
    pub since: f64,
}

/// One side of a registration as the run holds it now: the player, a
/// placed record, or neither known (an alias the run has not filled, an
/// opaque handle).
#[derive(Debug, Clone, PartialEq)]
enum Side {
    Player,
    Record(FormKey),
    Unknown,
}

/// What object `o` of the run stands for, read without changing the run:
/// an alias handle (`QUEST#alias:N`) by what the alias holds now
/// (`fo4_vm::quest::Quests::alias_holds` with the quest record the run has
/// read), else the object's own record.
fn side(w: &World, o: usize) -> Side {
    if Some(o) == w.player {
        return Side::Player;
    }
    let Some(key) = w.objects.get(o).and_then(|x| x.key.as_deref()) else {
        return Side::Unknown;
    };
    if let Some((q, id)) = key.split_once("#alias:") {
        let (Some(info), Ok(id)) = (w.quests.infos.get(q).cloned().flatten(), id.parse::<u32>())
        else {
            return Side::Unknown;
        };
        return match w.quests.alias_holds(w, &info, id) {
            Ok(Some(fo4_vm::quest::Fill::Record(k))) => Side::Record(k),
            Ok(Some(fo4_vm::quest::Fill::Player)) => Side::Player,
            _ => Side::Unknown,
        };
    }
    fo4_vm::data::key_record(key).map_or(Side::Unknown, Side::Record)
}

/// The run's distance registrations as [`Reg`]s, read without changing the
/// run (an alias side by what it holds now).
pub fn registrations(w: &World) -> Vec<Reg> {
    w.place
        .registrations
        .iter()
        .map(|r| {
            let (a, b) = (side(w, r.a), side(w, r.b));
            let (player, other) = match (&a, &b) {
                (Side::Player, Side::Record(k)) | (Side::Record(k), Side::Player) => {
                    (true, Some(k.clone()))
                }
                (Side::Record(k), _) => (false, Some(k.clone())),
                _ => (false, None),
            };
            Reg {
                player,
                other,
                threshold: r.threshold,
                less: r.less,
                fired: r.fired,
                since: r.since,
            }
        })
        .collect()
}

/// Of `regs`, the less-than registrations between the player and a placed
/// reference not raised yet whose reference stands in the walker's space
/// (`place` gives a reference's space and place, `space` the walker's),
/// the latest made: what the run waits for the walker to do last.
pub fn waited(
    regs: &[Reg],
    space: &FormKey,
    mut place: impl FnMut(&FormKey) -> Option<(FormKey, [f64; 3])>,
) -> Option<Wait> {
    let space = fo4_scene::timeline::norm(space);
    regs.iter()
        .filter(|r| r.player && r.less && !r.fired && r.threshold.is_finite())
        .filter_map(|r| {
            let k = r.other.clone()?;
            let (s, at) = place(&k)?;
            (fo4_scene::timeline::norm(&s) == space).then_some(Wait {
                reference: k,
                at,
                within: r.threshold,
                since: r.since,
            })
        })
        .max_by(|a, b| a.since.total_cmp(&b.since))
}

/// How far (game units) the feet are from coming within the wait's
/// threshold of its reference, as the run measures it (three dimensions):
/// 0 when inside.
pub fn left(feet: [f64; 3], w: &Wait) -> f64 {
    let d =
        ((feet[0] - w.at[0]).powi(2) + (feet[1] - w.at[1]).powi(2) + (feet[2] - w.at[2]).powi(2))
            .sqrt();
    (d - w.within).max(0.0)
}

/// The point on the ground the aid points at to step inside: the
/// reference's place (the threshold's ball is about it).
pub fn toward(w: &Wait) -> [f64; 3] {
    w.at
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(n: u32) -> FormKey {
        FormKey {
            plugin: "t.esm".into(),
            object_id: n,
        }
    }

    /// The 38th session's person stood 28 minutes on a lift whose quest
    /// waited for the player to come within a distance of a mark on it,
    /// and nothing said so: the latest player registration not raised in
    /// the walker's space is the wait, and the distance left counts down
    /// to zero inside, also a few units short of it.
    #[test]
    fn the_latest_player_distance_registration_not_raised_is_the_wait() {
        let room = k(1);
        let reg = |other: u32, less: bool, fired: bool, since: f64, player: bool| Reg {
            player,
            other: Some(k(other)),
            threshold: 100.0,
            less,
            fired,
            since,
        };
        let regs = [
            reg(10, true, false, 5.0, true),
            reg(11, true, false, 9.0, true),
            reg(12, true, true, 20.0, true),
            reg(13, false, false, 30.0, true),
            reg(14, true, false, 40.0, false),
            reg(15, true, false, 50.0, true),
        ];
        let place = |r: &FormKey| match r.object_id {
            10 => Some((room.clone(), [0.0, 0.0, 0.0])),
            11 => Some((room.clone(), [500.0, 0.0, 0.0])),
            15 => Some((k(2), [0.0, 0.0, 0.0])),
            _ => Some((room.clone(), [9.0, 9.0, 9.0])),
        };
        // 12 raised, 13 a greater-than, 14 without the player, 15 in
        // another space: 11, the latest left.
        let w = waited(&regs, &room, place).unwrap();
        assert_eq!((w.reference.clone(), w.at), (k(11), [500.0, 0.0, 0.0]));
        assert_eq!(left([100.0, 0.0, 0.0], &w), 300.0);
        assert_eq!(left([397.0, 0.0, 0.0], &w), 3.0);
        assert_eq!(left([450.0, 0.0, 0.0], &w), 0.0);
        assert_eq!(toward(&w), [500.0, 0.0, 0.0]);
        assert!(waited(&regs[2..5], &room, |_| None).is_none());
    }
}
