use std::fs::{self, OpenOptions as OO};
use std::io::Write as _;
use std::path::{Path as P, PathBuf as PB};
use std::sync::{Mutex as Mx, MutexGuard as MG};
use std::time::{Duration as Dur, Instant as Inst, SystemTime as ST};

use ootrr_web::error::{Fail, Hr};

static LOCK: Mx<()> = Mx::new(());
const LOCK_NAME: &str = ".ootrr-devtools.lock";
const WAIT_MS: u64 = 10_000;
const STALE_SECS: u64 = 60;

pub fn hold() -> MG<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct FileLock {
    _in_proc: MG<'static, ()>,
    path: Option<PB>,
}

impl Drop for FileLock {
    fn drop(&mut self) {
        if let Some(p) = self.path.take() {
            let _ = fs::remove_file(p);
        }
    }
}

fn lock_dir(path: &P) -> PB {
    if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent().unwrap_or(path).to_path_buf()
    }
}

fn is_stale(p: &P) -> bool {
    let Ok(m) = fs::metadata(p) else {
        return false;
    };
    let Ok(t) = m.modified() else {
        return false;
    };
    ST::now().duration_since(t).is_ok_and(|d| d >= Dur::from_secs(STALE_SECS))
}

pub fn hold_for(path: &P) -> Hr<FileLock> {
    let in_proc: MG<'static, ()> = hold();
    let dir: PB = lock_dir(path);
    if !dir.is_dir() {
        return Ok(FileLock { _in_proc: in_proc, path: None });
    }
    let lp: PB = dir.join(LOCK_NAME);
    let start: Inst = Inst::now();
    loop {
        match OO::new().write(true).create_new(true).open(&lp) {
            Ok(mut f) => {
                let _ = writeln!(f, "{}", std::process::id());
                return Ok(FileLock { _in_proc: in_proc, path: Some(lp) });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if is_stale(&lp) {
                    let _ = fs::remove_file(&lp);
                    continue;
                }
                if start.elapsed() >= Dur::from_millis(WAIT_MS) {
                    return Err(Fail::new(409, "another DevTools process is saving to this data folder; try again"));
                }
                std::thread::sleep(Dur::from_millis(25));
            }
            Err(e) => {
                return Err(Fail::new(500, &format!("could not lock {}: {e}", lp.display())));
            }
        }
    }
}

#[cfg(test)]
pub fn waits<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let held: MG<'static, ()> = hold();
    let (tx, rx): (std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>) = std::sync::mpsc::channel();
    let t: std::thread::JoinHandle<T> = std::thread::spawn(move || {
        tx.send(()).unwrap();
        work()
    });
    rx.recv().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(200));
    let early: bool = t.is_finished();
    drop(held);
    let out: T = t.join().unwrap();
    assert!(!early, "the writer ended while another writer held the data lock");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_holder_waits_for_the_first() {
        let n: std::sync::Arc<std::sync::atomic::AtomicUsize> = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let m: std::sync::Arc<std::sync::atomic::AtomicUsize> = std::sync::Arc::clone(&n);
        waits(move || {
            let _g: MG<'static, ()> = hold();
            m.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        });
        assert_eq!(n.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[test]
    fn bug_hold_for_creates_and_removes_lock_file() {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-data-lock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let target: PB = dir.join("enemy_placements.json");
        let lock_file: PB = dir.join(LOCK_NAME);
        {
            let _g: FileLock = hold_for(&target).unwrap();
            assert!(lock_file.is_file());
        }
        assert!(!lock_file.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
