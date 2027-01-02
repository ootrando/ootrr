use std::path::{Path as P, PathBuf as PB};

const FILES: [(&str, &str, &str); 48] = [
    ("/", "text/html; charset=utf-8", include_str!("../page/index.html")),
    ("/dom.js", "text/javascript; charset=utf-8", include_str!("../page/dom.js")),
    ("/table.js", "text/javascript; charset=utf-8", include_str!("../page/table.js")),
    ("/kinds.js", "text/javascript; charset=utf-8", include_str!("../page/kinds.js")),
    ("/query.js", "text/javascript; charset=utf-8", include_str!("../page/query.js")),
    ("/app.js", "text/javascript; charset=utf-8", include_str!("../page/app.js")),
    ("/api.js", "text/javascript; charset=utf-8", include_str!("../page/api.js")),
    ("/human.js", "text/javascript; charset=utf-8", include_str!("../page/human.js")),
    ("/panel.js", "text/javascript; charset=utf-8", include_str!("../page/panel.js")),
    ("/start.js", "text/javascript; charset=utf-8", include_str!("../page/start.js")),
    ("/live.js", "text/javascript; charset=utf-8", include_str!("../page/live.js")),
    ("/deps.js", "text/javascript; charset=utf-8", include_str!("../page/deps.js")),
    ("/side.js", "text/javascript; charset=utf-8", include_str!("../page/side.js")),
    ("/difficulty.js", "text/javascript; charset=utf-8", include_str!("../page/difficulty.js")),
    ("/data.js", "text/javascript; charset=utf-8", include_str!("../page/data.js")),
    ("/files.js", "text/javascript; charset=utf-8", include_str!("../page/files.js")),
    ("/groups.js", "text/javascript; charset=utf-8", include_str!("../page/groups.js")),
    ("/flags.js", "text/javascript; charset=utf-8", include_str!("../page/flags.js")),
    ("/editor.js", "text/javascript; charset=utf-8", include_str!("../page/editor.js")),
    ("/editor_modes.js", "text/javascript; charset=utf-8", include_str!("../page/editor_modes.js")),
    ("/shell.js", "text/javascript; charset=utf-8", include_str!("../page/shell.js")),
    ("/enemies.js", "text/javascript; charset=utf-8", include_str!("../page/enemies.js")),
    ("/gate-edit.js", "text/javascript; charset=utf-8", include_str!("../page/gate-edit.js")),
    ("/undo.js", "text/javascript; charset=utf-8", include_str!("../page/undo.js")),
    ("/move.js", "text/javascript; charset=utf-8", include_str!("../page/move.js")),
    ("/hazard-edit.js", "text/javascript; charset=utf-8", include_str!("../page/hazard-edit.js")),
    ("/copy.js", "text/javascript; charset=utf-8", include_str!("../page/copy.js")),
    ("/flights.js", "text/javascript; charset=utf-8", include_str!("../page/flights.js")),
    ("/gs.js", "text/javascript; charset=utf-8", include_str!("../page/gs.js")),
    ("/logic-win.js", "text/javascript; charset=utf-8", include_str!("../page/logic-win.js")),
    ("/silver.js", "text/javascript; charset=utf-8", include_str!("../page/silver.js")),
    ("/recolor.js", "text/javascript; charset=utf-8", include_str!("../page/recolor.js")),
    ("/lighting.js", "text/javascript; charset=utf-8", include_str!("../page/lighting.js")),
    ("/skin.js", "text/javascript; charset=utf-8", include_str!("../page/skin.js")),
    ("/scale.js", "text/javascript; charset=utf-8", include_str!("../page/scale.js")),
    ("/score_frame.js", "text/javascript; charset=utf-8", include_str!("../page/score_frame.js")),
    ("/ui_editor.js", "text/javascript; charset=utf-8", include_str!("../page/ui_editor.js")),
    ("/fight.js", "text/javascript; charset=utf-8", include_str!("../page/fight.js")),
    ("/actors_view.js", "text/javascript; charset=utf-8", include_str!("../page/actors_view.js")),
    ("/graph/logic-graphs.html", "text/html; charset=utf-8", include_str!("../page/graph/logic-graphs.html")),
    ("/graph/logic-graphs.js", "text/javascript; charset=utf-8", include_str!("../page/graph/logic-graphs.js")),
    ("/graph/node-graph.js", "text/javascript; charset=utf-8", include_str!("../page/graph/node-graph.js")),
    ("/graph/live-graph.js", "text/javascript; charset=utf-8", include_str!("../page/graph/live-graph.js")),
    ("/graph/node-graph.css", "text/css; charset=utf-8", include_str!("../page/graph/node-graph.css")),
    ("/graph/packview.js", "text/javascript; charset=utf-8", include_str!("../page/graph/packview.js")),
    ("/graph/palette.js", "text/javascript; charset=utf-8", include_str!("../page/graph/palette.js")),
    ("/graph/palette.css", "text/css; charset=utf-8", include_str!("../page/graph/palette.css")),
    ("/graph/shell.css", "text/css; charset=utf-8", include_str!("../page/graph/shell.css")),
];

pub fn check(dir: &P) -> Result<(), String> {
    if dir.join("index.html").is_file() { Ok(()) } else { Err(format!("--page {}: no index.html in that folder", dir.display())) }
}

fn kind_of(f: &P) -> Option<&'static str> {
    match f.extension()?.to_str()? {
        "html" => Some("text/html; charset=utf-8"),
        "js" => Some("text/javascript; charset=utf-8"),
        "css" => Some("text/css; charset=utf-8"),
        "svg" => Some("image/svg+xml"),
        _ => None,
    }
}

fn from_dir(dir: &P, path: &str) -> Option<(&'static str, Vec<u8>)> {
    let rel: &str = if path == "/" || path == "/index.html" { "index.html" } else { path.strip_prefix('/')? };
    let root: PB = dir.canonicalize().ok()?;
    let file: PB = root.join(rel).canonicalize().ok()?;
    if !file.starts_with(&root) {
        return None;
    }
    let kind: &'static str = kind_of(&file)?;
    Some((kind, std::fs::read(&file).ok()?))
}

pub fn get(dir: Option<&P>, path: &str) -> Option<(&'static str, Vec<u8>)> {
    if let Some(d) = dir {
        return from_dir(d, path);
    }
    let path: &str = if path == "/index.html" { "/" } else { path };
    FILES.iter().find(|f| f.0 == path).map(|f| (f.1, f.2.as_bytes().to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(t: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-page-{t}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_page_holds_every_file_it_names() {
        let html: &str = FILES[0].2;
        for s in html.split("src=\"").skip(1) {
            let f: &str = s.split('"').next().unwrap();
            assert!(get(None, &format!("/{f}")).is_some(), "{f}");
        }
        assert!(get(None, "/graph/logic-graphs.html").is_some());
        assert!(get(None, "/../Cargo.toml").is_none());
        assert_eq!(get(None, "/index.html"), get(None, "/"));
        assert_eq!(get(None, "/app.js").unwrap().1, include_str!("../page/app.js").as_bytes());
    }

    #[test]
    fn feat_every_file_of_the_page_folder_is_built_in() {
        let root: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("page");
        let mut todo: Vec<PB> = vec![root.clone()];
        let mut seen: usize = 0;
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(&d).unwrap() {
                let p: PB = e.unwrap().path();
                if p.is_dir() {
                    if p != root.join("test") {
                        todo.push(p);
                    }
                    continue;
                }
                let rel: String = p.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
                if ["score_overlay.css", "score_overlay.js"].contains(&rel.as_str()) {
                    continue;
                }
                let at: String = if rel == "index.html" { "/".to_string() } else { format!("/{rel}") };
                assert!(FILES.iter().any(|f| f.0 == at), "{rel} is not in FILES");
                seen += 1;
            }
        }
        assert_eq!(seen, FILES.len());
    }

    #[test]
    fn feat_a_page_folder_is_read_at_each_request() {
        let d: PB = folder("live");
        std::fs::write(d.join("index.html"), "one").unwrap();
        assert_eq!(get(Some(&d), "/").unwrap().1, b"one");
        std::fs::write(d.join("index.html"), "two").unwrap();
        assert_eq!(get(Some(&d), "/index.html").unwrap().1, b"two");
        std::fs::write(d.join("new.js"), "x").unwrap();
        assert_eq!(get(Some(&d), "/new.js"), Some(("text/javascript; charset=utf-8", b"x".to_vec())));
        std::fs::create_dir_all(d.join("graph")).unwrap();
        std::fs::write(d.join("graph/a.css"), "c").unwrap();
        assert_eq!(get(Some(&d), "/graph/a.css").unwrap().0, "text/css; charset=utf-8");
        assert_eq!(get(Some(&d), "/app.js"), None);
        assert_eq!(get(Some(&d), "/new.txt"), None);
        assert!(check(&d).is_ok());
        assert!(check(&d.join("nope")).is_err());
    }

    #[test]
    fn feat_a_path_out_of_the_page_folder_is_not_served() {
        let d: PB = folder("out");
        std::fs::create_dir_all(d.join("page")).unwrap();
        std::fs::write(d.join("page/index.html"), "i").unwrap();
        std::fs::write(d.join("secret.js"), "s").unwrap();
        let p: PB = d.join("page");
        assert!(get(Some(&p), "/index.html").is_some());
        for bad in ["/../secret.js", "/%2e%2e/secret.js", "/..%2fsecret.js", "/graph/../../secret.js", "//secret.js", "/C:/Windows/win.ini", "/..\\secret.js"] {
            assert_eq!(get(Some(&p), bad), None, "{bad}");
        }
        let abs: String = format!("/{}", d.join("secret.js").display());
        assert_eq!(get(Some(&p), &abs), None);
    }
}
