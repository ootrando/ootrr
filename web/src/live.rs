use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ootrr_core::error::Res;
use ootrr_core::murmur::murmur3_32;
use ootrr_mem::reader::Reader;
use ootrr_mem::snap::Snap;

use crate::tracker::Tracker;
use crate::tracker::peek::{Peek, Place};
use crate::watch::Handle;

pub const TICK: Duration = Duration::from_millis(100);

pub fn peek_of(s: &Snap) -> Peek {
    let mut p: Peek = Peek { rows: s.rows.clone(), keys: s.keys.clone(), len: s.rows.len(), place: Place { map: None, child: false, room: None, pos: None, door: false } };
    p.place.child = p.on(murmur3_32(b"Sequence_IsChildhood", 0));
    p.place.door = p.on(murmur3_32(ootrr_core::door_gate::OPENED.as_bytes(), 0));
    p
}

pub fn spawn(me: Arc<Tracker>) -> Res<Handle> {
    let stop: Arc<AtomicBool> = Arc::new(AtomicBool::new(false));
    let flag: Arc<AtomicBool> = Arc::clone(&stop);
    let join: JoinHandle<()> = thread::Builder::new().name("ootrr-tracker-live".to_string()).spawn(move || {
        let mut r: Reader = Reader::new();
        let mut last: Option<Snap> = None;
        let mut down: Option<String> = None;
        while !flag.load(Ordering::SeqCst) {
            let now: Instant = Instant::now();
            match r.poll(now) {
                Ok(s) => {
                    if last.as_ref() != Some(&s) {
                        me.live_snap(&peek_of(&s), r.attached().unwrap_or(0));
                        last = Some(s);
                    }
                    down = None;
                }
                Err(e) => {
                    let m: String = e.to_string();
                    if down.as_deref() != Some(m.as_str()) {
                        me.live_down(&m);
                        down = Some(m);
                    }
                    last = None;
                }
            }
            let spent: Duration = now.elapsed();
            if spent < TICK {
                thread::sleep(TICK - spent);
            }
        }
    })?;
    Ok(Handle::new(stop, join))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_memory_snapshot_with_the_door_of_time_opened_flag_marks_the_door_open() {
        let d: u32 = murmur3_32(b"Market_Child_TimeTempleDoor_Opened", 0);
        assert!(peek_of(&Snap::new(vec![(d, 1)], Vec::new())).place.door);
        assert!(!peek_of(&Snap::new(vec![(d, 0)], Vec::new())).place.door);
        assert!(!peek_of(&Snap::new(vec![(murmur3_32(b"Sequence_IsChildhood", 0), 1)], Vec::new())).place.door);
    }
}
