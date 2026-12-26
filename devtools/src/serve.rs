use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use ootrr_core::error::Res;
use ootrr_web::error::Fail;
use ootrr_web::req::{Limits, Req, read_req};
use ootrr_web::resp::reason;

use crate::api::{Answer, Api};

pub const PORT: u16 = 47822;
pub const HELLO: &str = "OOTRR stdio";
pub const TOKEN_ENV: &str = "OOTRR_STDIO_TOKEN";
const CSP: &str = "default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; object-src 'none'; base-uri 'none'; form-action 'none'";
const WAIT: Duration = Duration::from_secs(10);
const QUEUE_WAIT: Duration = Duration::from_secs(5);
const MAX: usize = 128;

pub trait Site: Send + Sync + 'static {
    fn answer(&self, r: &Req) -> Answer;
    fn frames(&self) -> String;
}

impl Site for Api {
    fn answer(&self, r: &Req) -> Answer {
        Api::answer(self, r)
    }

    fn frames(&self) -> String {
        match self.score_port() {
            Some(p) => format!("frame-ancestors 'self'; frame-src 'self' http://127.0.0.1:{p} http://localhost:{p}"),
            None => "frame-ancestors 'self'".to_string(),
        }
    }
}

fn bytes(a: &Answer, frames: &str) -> Vec<u8> {
    let open: &str = if a.open {
        "Access-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET\r\nAccess-Control-Allow-Headers: *\r\nAccess-Control-Allow-Private-Network: true\r\n"
    } else {
        ""
    };
    let mut out: Vec<u8> = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nContent-Security-Policy: {CSP}; {frames}\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n{open}Connection: close\r\n\r\n",
        a.status,
        reason(a.status),
        a.kind,
        a.body.len()
    )
    .into_bytes();
    out.extend_from_slice(&a.body);
    out
}

fn one<R: Read, S: Site>(inp: &mut R, site: &S) -> Vec<u8> {
    match read_req(inp, &Limits::DEFAULT) {
        Ok(r) => bytes(&site.answer(&r), &site.frames()),
        Err(f) => bytes(&Answer::fail(&f), &site.frames()),
    }
}

fn client<S: Site>(mut s: TcpStream, site: &S) -> Res<()> {
    s.set_read_timeout(Some(WAIT))?;
    s.set_write_timeout(Some(WAIT))?;
    let out: Vec<u8> = one(&mut s.try_clone()?, site);
    s.write_all(&out)?;
    s.flush()?;
    Ok(())
}

struct Pool {
    busy: Mutex<usize>,
    wake: Condvar,
    max: usize,
}

struct Slot(Arc<Pool>);

impl Drop for Slot {
    fn drop(&mut self) {
        let mut g: MutexGuard<usize> = self.0.busy.lock().unwrap_or_else(PoisonError::into_inner);
        *g = g.saturating_sub(1);
        self.0.wake.notify_one();
    }
}

impl Pool {
    fn new(max: usize) -> Arc<Pool> {
        Arc::new(Pool { busy: Mutex::new(0), wake: Condvar::new(), max })
    }

    fn acquire(self: &Arc<Self>, wait: Duration) -> Option<Slot> {
        let deadline: Instant = Instant::now() + wait;
        let mut g: MutexGuard<usize> = self.busy.lock().unwrap_or_else(PoisonError::into_inner);
        while *g >= self.max {
            let left: Duration = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return None;
            }
            let (next, _): (MutexGuard<usize>, std::sync::WaitTimeoutResult) =
                self.wake.wait_timeout(g, left).unwrap_or_else(PoisonError::into_inner);
            g = next;
        }
        *g += 1;
        Some(Slot(Arc::clone(self)))
    }
}

fn send_busy(mut s: TcpStream, frames: &str) {
    let _ = s.set_read_timeout(Some(Duration::from_millis(50)));
    let _ = s.set_write_timeout(Some(WAIT));
    let mut drain: [u8; 4096] = [0; 4096];
    let _ = s.read(&mut drain);
    let out: Vec<u8> = bytes(&Answer::fail(&Fail::new(503, "too many connections")), frames);
    let _ = s.write_all(&out);
    let _ = s.flush();
    let _ = s.shutdown(std::net::Shutdown::Write);
}

pub fn listen(port: u16) -> Res<TcpListener> {
    Ok(TcpListener::bind((Ipv4Addr::LOCALHOST, port))?)
}

fn run_with<S: Site>(l: TcpListener, site: Arc<S>, max: usize, queue_wait: Duration) -> Res<()> {
    let pool: Arc<Pool> = Pool::new(max);
    for s in l.incoming().flatten() {
        let Some(slot) = pool.acquire(queue_wait) else {
            send_busy(s, &site.frames());
            continue;
        };
        let site: Arc<S> = Arc::clone(&site);
        if thread::Builder::new().spawn(move || {
            let _slot: Slot = slot;
            let _ = client(s, &*site);
        }).is_err() {
            continue;
        }
    }
    Ok(())
}

pub fn run<S: Site>(l: TcpListener, site: Arc<S>) -> Res<()> {
    run_with(l, site, MAX, QUEUE_WAIT)
}

pub fn stdio<R: Read, W: Write>(inp: R, out: &mut W, api: &Api, token: &str) -> Res<()> {
    let mut r: BufReader<R> = BufReader::new(inp);
    out.write_all(format!("{HELLO} {token}\r\n").as_bytes())?;
    out.flush()?;
    while !r.fill_buf()?.is_empty() {
        let b: Vec<u8> = one(&mut r, api);
        out.write_all(&b)?;
        out.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GET: &str = "GET /api/info HTTP/1.1\r\nHost: 127.0.0.1:1\r\n\r\n";

    #[test]
    fn a_request_on_stdin_is_answered_on_stdout() {
        let api: Api = Api::new(false, false);
        let mut out: Vec<u8> = Vec::new();
        stdio(GET.as_bytes(), &mut out, &api, "t").unwrap();
        let t: String = String::from_utf8(out).unwrap();
        assert!(t.starts_with("OOTRR stdio t\r\nHTTP/1.1 200 "), "{t}");
        assert!(!t.contains("Access-Control"));
    }

    #[test]
    fn only_an_open_answer_names_other_sites() {
        let a = |open: bool| String::from_utf8(bytes(&Answer { status: 200, kind: "text/plain", body: b"x".to_vec(), open }, "")).unwrap();
        assert!(a(true).contains("Access-Control-Allow-Origin: *\r\n"));
        assert!(a(true).contains("Access-Control-Allow-Private-Network: true\r\n"));
        assert!(!a(false).contains("Access-Control"));
        assert!(a(false).ends_with("\r\n\r\nx"));
    }

    #[test]
    fn every_page_file_is_sent_uncacheable() {
        let api: Api = Api::new(false, false);
        for p in ["/", "/index.html", "/app.js", "/graph/node-graph.css", "/graph/logic-graphs.html"] {
            let req: String = format!("GET {p} HTTP/1.1\r\nHost: 127.0.0.1:1\r\n\r\n");
            let t: String = String::from_utf8(one(&mut req.as_bytes(), &api)).unwrap();
            assert!(t.starts_with("HTTP/1.1 200 "), "{p}: {t}");
            assert!(t.contains("\r\nCache-Control: no-store\r\n"), "{p}");
        }
    }

    #[test]
    fn devtools_may_show_only_its_own_score_page_in_a_frame() {
        let page = |api: &Api| String::from_utf8(one(&mut GET.as_bytes(), api)).unwrap();
        let off: String = page(&Api::new(false, false));
        assert!(off.contains("frame-ancestors 'self'\r\n") && off.contains("\"score_port\":null"), "{off}");
        let on: String = page(&Api::new(false, false).with_score_port(Some(5)));
        assert!(on.contains("frame-src 'self' http://127.0.0.1:5 http://localhost:5\r\n") && on.contains("\"score_port\":5"), "{on}");
    }

    #[test]
    fn the_server_answers_on_this_computer() {
        let l: TcpListener = listen(0).unwrap();
        let port: u16 = l.local_addr().unwrap().port();
        assert!(l.local_addr().unwrap().ip().is_loopback());
        let api: Arc<Api> = Arc::new(Api::new(false, false));
        thread::spawn(move || run(l, api));
        let mut s: TcpStream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        s.write_all(GET.as_bytes()).unwrap();
        let mut t: String = String::new();
        s.read_to_string(&mut t).unwrap();
        assert!(t.starts_with("HTTP/1.1 200 "), "{t}");
    }

    struct SlowSite {
        delay: Duration,
        panic_first: std::sync::atomic::AtomicBool,
    }

    impl Site for SlowSite {
        fn answer(&self, _r: &Req) -> Answer {
            if self.panic_first.swap(false, std::sync::atomic::Ordering::SeqCst) {
                panic!("simulated handler panic");
            }
            if !self.delay.is_zero() {
                thread::sleep(self.delay);
            }
            Answer::bytes("text/plain", b"ok".to_vec())
        }

        fn frames(&self) -> String {
            "frame-ancestors 'self'".to_string()
        }
    }

    fn fetch(port: u16) -> String {
        let mut s: TcpStream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        s.write_all(GET.as_bytes()).unwrap();
        let mut t: String = String::new();
        s.read_to_string(&mut t).unwrap();
        t
    }

    #[test]
    fn bug_burst_connections_wait_instead_of_dropping() {
        let l: TcpListener = listen(0).unwrap();
        let port: u16 = l.local_addr().unwrap().port();
        let site: Arc<SlowSite> = Arc::new(SlowSite {
            delay: Duration::from_millis(80),
            panic_first: std::sync::atomic::AtomicBool::new(false),
        });
        thread::spawn(move || run_with(l, site, 1, Duration::from_secs(2)));
        let h1: thread::JoinHandle<String> = thread::spawn(move || fetch(port));
        let h2: thread::JoinHandle<String> = thread::spawn(move || fetch(port));
        let r1: String = h1.join().unwrap();
        let r2: String = h2.join().unwrap();
        assert!(r1.starts_with("HTTP/1.1 200 "), "{r1}");
        assert!(r2.starts_with("HTTP/1.1 200 "), "{r2}");
    }

    #[test]
    fn bug_saturated_server_returns_503_instead_of_dropping() {
        let l: TcpListener = listen(0).unwrap();
        let port: u16 = l.local_addr().unwrap().port();
        let site: Arc<SlowSite> = Arc::new(SlowSite {
            delay: Duration::from_millis(250),
            panic_first: std::sync::atomic::AtomicBool::new(false),
        });
        thread::spawn(move || run_with(l, site, 1, Duration::from_millis(30)));
        let h1: thread::JoinHandle<String> = thread::spawn(move || fetch(port));
        thread::sleep(Duration::from_millis(30));
        let r2: String = fetch(port);
        let r1: String = h1.join().unwrap();
        assert!(r1.starts_with("HTTP/1.1 200 "), "{r1}");
        assert!(r2.starts_with("HTTP/1.1 503 "), "{r2}");
        assert!(r2.contains("too many connections"), "{r2}");
    }

    #[test]
    fn bug_panic_in_handler_releases_slot() {
        let l: TcpListener = listen(0).unwrap();
        let port: u16 = l.local_addr().unwrap().port();
        let site: Arc<SlowSite> = Arc::new(SlowSite {
            delay: Duration::ZERO,
            panic_first: std::sync::atomic::AtomicBool::new(true),
        });
        thread::spawn(move || run_with(l, site, 1, Duration::from_secs(2)));
        let _ = fetch(port);
        let r2: String = fetch(port);
        assert!(r2.starts_with("HTTP/1.1 200 "), "{r2}");
    }
}
