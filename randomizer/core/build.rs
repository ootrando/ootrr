use std::env;
use std::error::Error;
use std::fs;
use std::io::Result as IoRes;
use std::path::{Path as P, PathBuf as PB};
use std::process::{Command, Output};

const SRC: &str = "../../data/enemy_placements.json";
const OUT: &str = "enemy_placements.min.json";

fn git_dir(root: &P) -> Option<PB> {
    for d in root.ancestors() {
        let dot: PB = d.join(".git");
        if dot.is_dir() {
            return Some(dot);
        }
        if dot.is_file() {
            let text: String = fs::read_to_string(&dot).ok()?;
            let rel: &str = text.trim().strip_prefix("gitdir:")?.trim();
            let p: PB = PB::from(rel);
            return Some(if p.is_absolute() { p } else { d.join(p) });
        }
    }
    None
}

fn watch_git_head(root: &P) {
    let gd: PB = match git_dir(root) {
        Some(p) => p,
        None => return,
    };
    let head: PB = gd.join("HEAD");
    if !head.is_file() {
        return;
    }
    println!("cargo:rerun-if-changed={}", head.display());
    let text: String = match fs::read_to_string(&head) {
        Ok(s) => s,
        Err(_) => return,
    };
    let ref_name: &str = match text.trim().strip_prefix("ref:") {
        Some(r) => r.trim(),
        None => return,
    };
    let common_file: PB = gd.join("commondir");
    let common: PB = match fs::read_to_string(&common_file) {
        Ok(c) => {
            let cp: PB = PB::from(c.trim());
            if cp.is_absolute() { cp } else { gd.join(cp) }
        }
        Err(_) => gd,
    };
    let ref_path: PB = common.join(ref_name);
    if ref_path.is_file() {
        println!("cargo:rerun-if-changed={}", ref_path.display());
    } else {
        let packed: PB = common.join("packed-refs");
        if packed.is_file() {
            println!("cargo:rerun-if-changed={}", packed.display());
        }
    }
}

fn git_sha(root: &P) -> String {
    let out: IoRes<Output> = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .current_dir(root)
        .output();
    match out {
        Ok(o) if o.status.success() => {
            let s: String = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if s.is_empty() { "unknown".to_string() } else { s }
        }
        _ => "unknown".to_string(),
    }
}

fn minify(text: &str) -> String {
    let mut out: String = String::with_capacity(text.len() / 2);
    let mut quoted: bool = false;
    let mut escaped: bool = false;
    for c in text.chars() {
        if quoted {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                quoted = false;
            }
        } else if c == '"' {
            quoted = true;
            out.push(c);
        } else if !c.is_whitespace() {
            out.push(c);
        }
    }
    out
}

fn main() -> Result<(), Box<dyn Error>> {
    let root: PB = PB::from(env::var("CARGO_MANIFEST_DIR")?);
    let src: PB = root.join(SRC);
    println!("cargo:rerun-if-changed={}", src.display());
    println!("cargo:rerun-if-changed=build.rs");
    watch_git_head(&root);
    println!("cargo:rustc-env=OOTRR_GIT_SHA={}", git_sha(&root));
    let text: String = fs::read_to_string(&src)?;
    let out: PB = PB::from(env::var("OUT_DIR")?).join(OUT);
    fs::write(out, minify(&text))?;
    Ok(())
}
