use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicBool, Ordering as Seq};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use ootrr_core::json::{self, Json};

const RETRY: Duration = Duration::from_secs(15);
const ASK: &str = "{\"id\":1,\"cmd\":\"subscribe\",\"events\":[\"present\",\"map\",\"game\"],\"every\":6}\n";

#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub frame: i64,
    pub map: String,
    pub loading: bool,
    pub pos: Option<[f32; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Facts {
    pub pid: u32,
    pub heard: Option<Instant>,
    pub sample: Option<Sample>,
}

struct Line {
    pid: u32,
    facts: Arc<Mutex<Facts>>,
    over: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct Ear {
    line: Option<Line>,
    tried: Option<(u32, Instant)>,
}

fn sample(g: &Json) -> Option<Sample> {
    let at: Option<Vec<f32>> = g.get("pos").and_then(Json::as_arr).and_then(|a| a.iter().map(|x| x.as_f64().map(|v| v as f32)).collect());
    Some(Sample { frame: g.get("frame")?.as_i64()?, map: g.get("map")?.as_str()?.to_string(), loading: g.get("loading")?.as_bool()?, pos: at.and_then(|v| v.try_into().ok()) })
}

fn heed(f: &mut Facts, now: Instant, line: &str) -> bool {
    let Ok(j): Result<Json, _> = json::parse(line) else {
        return true;
    };
    if j.get("ok").and_then(Json::as_bool) == Some(false) {
        return false;
    }
    let Some(kind): Option<&str> = j.get("event").and_then(Json::as_str) else {
        return true;
    };
    f.heard = Some(now);
    if kind == "game"
        && let Some(s) = j.get("game").and_then(sample)
    {
        f.sample = Some(s);
    }
    true
}

fn listen(r: impl BufRead, facts: &Mutex<Facts>, over: &AtomicBool) {
    for l in r.lines().map_while(Result::ok) {
        let more: bool = heed(&mut facts.lock().unwrap_or_else(PoisonError::into_inner), Instant::now(), &l);
        if !more || over.load(Seq::Relaxed) {
            break;
        }
    }
    over.store(true, Seq::Relaxed);
}

fn dial(pipe: &str) -> std::io::Result<File> {
    let mut f: File = File::options().read(true).write(true).open(pipe)?;
    f.write_all(ASK.as_bytes())?;
    Ok(f)
}

impl Line {
    fn open(pid: u32, pipe: String) -> Line {
        let l: Line = Line { pid, facts: Arc::new(Mutex::new(Facts { pid, heard: None, sample: None })), over: Arc::new(AtomicBool::new(false)) };
        let (facts, over): (Arc<Mutex<Facts>>, Arc<AtomicBool>) = (Arc::clone(&l.facts), Arc::clone(&l.over));
        thread::spawn(move || match dial(&pipe) {
            Ok(f) => listen(BufReader::new(f), &facts, &over),
            Err(_) => over.store(true, Seq::Relaxed),
        });
        l
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        self.over.store(true, Seq::Relaxed);
    }
}

impl Ear {
    pub fn facts(&mut self, now: Instant, pid: Option<u32>, pipe: &dyn Fn(u32) -> Option<String>) -> Option<Facts> {
        if self.line.as_ref().is_some_and(|l| Some(l.pid) != pid || l.over.load(Seq::Relaxed)) {
            self.line = None;
        }
        let pid: u32 = pid?;
        if self.line.is_none() && !self.tried.is_some_and(|(p, t)| p == pid && now.saturating_duration_since(t) < RETRY) {
            let at: String = pipe(pid)?;
            self.tried = Some((pid, now));
            self.line = Some(Line::open(pid, at));
        }
        self.line.as_ref().map(|l| l.facts.lock().unwrap_or_else(PoisonError::into_inner).clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const GAME: &str = r#"{"event":"game","sub":1,"frame":620,"game":{"frame":600,"t":1.5,"map":"KokiriForest_Child","pos":[1.5,-2.0,3.0],"facing":0.0,"event":false,"loading":false,"age":"child"}}"#;

    fn heard(text: &str) -> (Facts, bool) {
        let m: Mutex<Facts> = Mutex::new(Facts { pid: 7, heard: None, sample: None });
        let over: AtomicBool = AtomicBool::new(false);
        listen(text.as_bytes(), &m, &over);
        (m.into_inner().unwrap(), over.load(Seq::Relaxed))
    }

    #[test]
    fn a_game_event_tells_where_link_is() {
        let (f, over): (Facts, bool) = heard(&format!("{{\"id\":1,\"ok\":true,\"frame\":600}}\n{GAME}\n"));
        assert_eq!(f.sample, Some(Sample { frame: 600, map: "KokiriForest_Child".into(), loading: false, pos: Some([1.5, -2.0, 3.0]) }));
        assert!(over);
    }

    #[test]
    fn a_broken_line_and_a_sample_with_no_map_change_nothing() {
        let (f, _): (Facts, bool) = heard(&format!("{GAME}\n{{\"event\":\"ga\n\n{}\n", GAME.replace("\"KokiriForest_Child\"", "null")));
        assert_eq!(f.sample.map(|s| s.frame), Some(600));
        let (f, _): (Facts, bool) = heard(&GAME.replace("[1.5,-2.0,3.0]", "[1.5,null,3.0]"));
        assert_eq!(f.sample.map(|s| s.pos), Some(None));
    }

    #[test]
    fn only_an_event_is_a_sign_of_life() {
        let t: Instant = Instant::now();
        let mut f: Facts = Facts { pid: 7, heard: None, sample: None };
        assert!(heed(&mut f, t, "{\"id\":1,\"ok\":true,\"frame\":5}") && heed(&mut f, t, "nonsense"));
        assert_eq!(f.heard, None);
        assert!(heed(&mut f, t, "{\"event\":\"present\",\"sub\":1,\"frame\":6}"));
        assert_eq!(f.heard, Some(t));
    }

    #[test]
    fn a_refused_subscription_ends_the_line() {
        let (f, over): (Facts, bool) = heard(&format!("{{\"id\":1,\"ok\":false,\"error\":\"busy\"}}\n{GAME}\n"));
        assert!(f.sample.is_none() && over);
    }

    #[test]
    fn a_pipe_that_can_t_be_opened_is_tried_again_later() {
        let asked: Cell<u32> = Cell::new(0);
        let none = |_: u32| {
            asked.set(asked.get() + 1);
            Some(std::env::temp_dir().join("ootrr-devtools-no-such-pipe").to_string_lossy().into_owned())
        };
        let (mut e, t): (Ear, Instant) = (Ear::default(), Instant::now());
        assert!(e.facts(t, None, &none).is_none());
        assert_eq!(asked.get(), 0);
        e.facts(t, Some(7), &none);
        while e.line.as_ref().is_some_and(|l| !l.over.load(Seq::Relaxed)) {
            thread::yield_now();
        }
        assert!(e.facts(t + RETRY / 2, Some(7), &none).is_none());
        assert_eq!(asked.get(), 1);
        e.facts(t + RETRY, Some(7), &none);
        assert_eq!(asked.get(), 2);
        e.facts(t + RETRY, Some(8), &none);
        assert_eq!(asked.get(), 3);
    }

    #[test]
    fn without_a_pipe_there_are_no_facts() {
        let mut e: Ear = Ear::default();
        assert!(e.facts(Instant::now(), Some(7), &|_| None).is_none());
        assert!(e.tried.is_none());
    }
}
