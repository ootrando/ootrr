use std::time::{Duration, Instant};

use ootrr_mem::place::Place;

use crate::ear::{Facts, Sample};

const SILENT: Duration = Duration::from_secs(5);
const NEAR: f32 = 2.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Link {
    Placed,
    Loading,
    #[default]
    Waiting,
}

impl Link {
    pub fn word(self) -> &'static str {
        match self {
            Link::Placed => "placed",
            Link::Loading => "loading",
            Link::Waiting => "waiting",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub link: Link,
    pub stopped: bool,
}

#[derive(Default)]
pub struct Seen {
    pid: Option<u32>,
    map: String,
    first: Option<[f32; 3]>,
    hopped: bool,
    floor: Option<i64>,
    newest: Option<i64>,
    placed: bool,
}

fn near(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() <= NEAR)
}

impl Seen {
    pub fn see(&mut self, now: Instant, pid: Option<u32>, p: Option<&Place>, facts: Option<&Facts>) -> Look {
        let Some(p): Option<&Place> = p else {
            *self = Seen::default();
            return Look::default();
        };
        if self.pid != pid {
            *self = Seen { pid, map: p.map.clone(), first: p.pos, ..Seen::default() };
        } else if self.map != p.map {
            *self = Seen { pid, map: p.map.clone(), first: p.pos, hopped: true, floor: self.newest, newest: self.newest, placed: false };
        }
        let facts: Option<&Facts> = facts.filter(|f| Some(f.pid) == pid);
        let sample: Option<&Sample> = facts.and_then(|f| f.sample.as_ref());
        self.newest = sample.map(|s| s.frame).or(self.newest);
        self.first = self.first.or(p.pos);
        let here: Option<&Sample> = sample.filter(|s| s.map == p.map && self.floor.is_none_or(|f| s.frame > f));
        let loads: bool = here.is_some_and(|s| s.loading);
        let moved: bool = (facts.is_none() || here.is_some()) && p.pos.zip(self.first).is_some_and(|(a, b)| a != b);
        let agrees: bool = here.and_then(|s| s.pos).zip(p.pos).is_some_and(|(a, b)| near(a, b));
        self.placed = !loads && (self.placed || moved || agrees);
        let link: Link = if self.placed && p.pos.is_some() {
            Link::Placed
        } else if loads || (self.hopped && facts.is_some() && here.is_none()) {
            Link::Loading
        } else {
            Link::Waiting
        };
        Look { link, stopped: facts.and_then(|f| f.heard).is_some_and(|t| now.saturating_duration_since(t) >= SILENT) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: f32 = 98.6;
    const NEW: f32 = -126.5;

    struct Run {
        t: Instant,
        s: Seen,
    }

    fn at(map: &str, x: f32) -> Place {
        Place { map: map.into(), child: None, pos: Some([x, 0.0, 0.0]), yaw: None }
    }

    impl Run {
        fn new() -> Run {
            Run { t: Instant::now(), s: Seen::default() }
        }

        fn bare(&mut self, map: &str, x: f32) -> Link {
            self.s.see(self.t, Some(1), Some(&at(map, x)), None).link
        }

        fn piped(&mut self, map: &str, x: f32, frame: i64, said: &str, sx: f32) -> Link {
            self.s.see(self.t, Some(1), Some(&at(map, x)), Some(&self.facts(frame, said, sx, false))).link
        }

        fn facts(&self, frame: i64, map: &str, x: f32, loading: bool) -> Facts {
            Facts { pid: 1, heard: Some(self.t), sample: Some(Sample { frame, map: map.into(), loading, pos: Some([x, 0.0, 0.0]) }) }
        }
    }

    #[test]
    fn link_stands_still_through_a_load_and_is_placed_when_it_ends() {
        let mut r: Run = Run::new();
        assert_eq!(r.piped("A", OLD, 10, "A", OLD), Link::Placed);
        assert_eq!([r.piped("B", OLD, 11, "A", OLD), r.piped("B", OLD, 11, "A", OLD)], [Link::Loading; 2]);
        assert_eq!([r.piped("B", NEW, 20, "B", NEW), r.piped("B", NEW, 24, "B", NEW)], [Link::Placed; 2]);
    }

    #[test]
    fn a_load_shorter_than_a_poll_needs_no_move() {
        let mut r: Run = Run::new();
        r.piped("A", OLD, 10, "A", OLD);
        assert_eq!(r.piped("B", NEW, 20, "B", NEW), Link::Placed);
    }

    #[test]
    fn the_old_map_s_position_is_never_placed_on_the_new_map() {
        let mut r: Run = Run::new();
        r.bare("A", OLD - 0.4);
        assert_eq!([r.bare("B", OLD), r.bare("B", OLD)], [Link::Waiting; 2]);
        assert_eq!(r.bare("B", NEW), Link::Placed);
        let mut r: Run = Run::new();
        r.piped("A", OLD - 0.4, 10, "A", OLD - 0.4);
        assert_eq!(r.piped("B", OLD, 20, "B", NEW), Link::Waiting);
        assert_eq!(r.piped("B", NEW, 20, "B", NEW), Link::Placed);
    }

    #[test]
    fn a_drift_before_the_load_ends_places_no_one_when_there_is_a_pipe() {
        let mut r: Run = Run::new();
        r.piped("A", OLD, 10, "A", OLD);
        assert_eq!([r.piped("B", OLD, 10, "A", OLD), r.piped("B", OLD + 5.0, 10, "A", OLD), r.piped("B", OLD + 5.0, 10, "A", OLD)], [Link::Loading; 3]);
        assert_eq!(r.piped("B", NEW, 20, "B", NEW), Link::Placed);
    }

    #[test]
    fn a_position_that_can_t_be_read_for_a_moment_is_no_move() {
        let none: Place = Place { pos: None, ..at("B", 0.0) };
        let mut r: Run = Run::new();
        r.bare("A", OLD);
        assert_eq!(r.bare("B", OLD), Link::Waiting);
        assert_eq!(r.s.see(r.t, Some(1), Some(&none), None).link, Link::Waiting);
        assert_eq!([r.bare("B", OLD), r.bare("B", NEW)], [Link::Waiting, Link::Placed]);
    }

    #[test]
    fn what_another_game_said_is_not_heard() {
        let mut r: Run = Run::new();
        let f: Facts = r.facts(10, "A", OLD, false);
        let late: Instant = r.t + Duration::from_secs(60);
        assert_eq!(r.s.see(late, Some(2), Some(&at("A", OLD)), Some(&f)), Look::default());
    }

    #[test]
    fn a_sample_from_an_earlier_visit_is_not_enough() {
        let mut r: Run = Run::new();
        r.piped("A", OLD, 10, "A", OLD);
        assert_eq!(r.piped("B", OLD, 10, "A", OLD), Link::Loading);
        assert_eq!(r.piped("A", OLD, 10, "A", OLD), Link::Loading);
        assert_eq!(r.piped("A", OLD, 11, "A", OLD), Link::Placed);
    }

    #[test]
    fn a_sample_that_says_loading_hides_link_until_the_next_one() {
        let mut r: Run = Run::new();
        r.piped("A", OLD, 10, "A", OLD);
        let f: Facts = r.facts(11, "A", OLD, true);
        assert_eq!(r.s.see(r.t, Some(1), Some(&at("A", OLD)), Some(&f)).link, Link::Loading);
        assert_eq!(r.piped("A", OLD, 12, "A", OLD), Link::Placed);
    }

    #[test]
    fn a_pause_keeps_link_and_warns_of_nothing() {
        let mut r: Run = Run::new();
        r.piped("A", OLD, 10, "A", OLD);
        let t: Instant = r.t + Duration::from_secs(60);
        let f: Facts = Facts { heard: Some(t), ..r.facts(10, "A", OLD, false) };
        assert_eq!(r.s.see(t, Some(1), Some(&at("A", OLD)), Some(&f)), Look { link: Link::Placed, stopped: false });
    }

    #[test]
    fn five_seconds_with_no_frame_is_stopped_until_the_next_one() {
        let mut r: Run = Run::new();
        let f: Facts = r.facts(10, "A", OLD, false);
        let mut see = |s: u64, f: &Facts| r.s.see(r.t + Duration::from_secs(s), Some(1), Some(&at("A", OLD)), Some(f));
        assert!(!see(4, &f).stopped);
        assert_eq!(see(5, &f), Look { link: Link::Placed, stopped: true });
        assert!(!see(9, &Facts { heard: f.heard.map(|t| t + Duration::from_secs(9)), ..f.clone() }).stopped);
        assert!(!see(99, &Facts { pid: 1, heard: None, sample: None }).stopped);
    }

    #[test]
    fn without_a_pipe_a_place_that_never_changes_is_not_sure() {
        let mut r: Run = Run::new();
        assert_eq!([r.bare("A", 5.0), r.bare("A", 5.0), r.bare("A", 5.0)], [Link::Waiting; 3]);
        assert_eq!([r.bare("A", 6.0), r.bare("A", 6.0)], [Link::Placed; 2]);
    }

    #[test]
    fn a_pipe_that_goes_away_leaves_link_where_he_is() {
        let mut r: Run = Run::new();
        r.piped("A", OLD, 10, "A", OLD);
        assert_eq!(r.bare("A", OLD), Link::Placed);
    }

    #[test]
    fn another_game_starts_again() {
        let mut r: Run = Run::new();
        r.bare("A", 1.0);
        assert_eq!(r.bare("A", 2.0), Link::Placed);
        assert_eq!(r.s.see(r.t, Some(2), Some(&at("A", 3.0)), None).link, Link::Waiting);
    }

    #[test]
    fn no_place_is_not_placed() {
        let mut r: Run = Run::new();
        let none: Place = Place { pos: None, ..at("A", 0.0) };
        assert_eq!(r.s.see(r.t, Some(1), Some(&none), None).link, Link::Waiting);
        assert_eq!([r.bare("A", 1.0), r.bare("A", 2.0)], [Link::Waiting, Link::Placed]);
        assert_eq!(r.s.see(r.t, Some(1), Some(&none), None).link, Link::Waiting);
        assert_eq!(r.s.see(r.t, Some(1), None, None), Look::default());
        assert_eq!(r.bare("A", 2.0), Link::Waiting);
    }
}
