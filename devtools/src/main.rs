mod actor_index;
mod actors;
mod air;
mod age;
mod api;
mod args;
mod attach;
mod ask;
mod audit;
mod audit_facts;
#[cfg(test)]
mod audit_probe;
mod bin;
mod body;
mod boxes;
mod byml_json;
mod check_actor;
mod check_retarget;
mod chest_gates;
mod cli;
mod cross;
mod crowd;
mod cut;
mod data_lock;
mod deps;
mod diff;
mod difficulty;
mod drops;
mod ear;
mod editor;
mod editor_live;
mod enemies;
mod export;
mod eventflow;
mod fight;
mod fight_live;
mod fight_mod;
mod fight_try;
mod files;
mod fills;
mod flag_watch;
mod flags;
mod flights;
mod gate_try;
mod graph;
mod graph_live;
mod gs;
mod gs_map;
mod hazard_try;
mod hazards;
mod help;
mod horde;
mod human;
mod land;
mod library;
mod lighting;
mod links;
mod live;
mod logic_win;
mod maps;
mod mat;
mod mesh;
mod minimap;
mod mods;
mod movers;
mod names;
mod need;
mod one_spot;
mod opts;
mod origin;
#[cfg(test)]
mod oracle;
mod page;
mod patch;
mod pit;
mod copy_age;
mod place;
mod gates;
mod goals;
mod placements;
mod ray;
mod recolor;
mod skin_live;
mod skin_mod;
mod skin_recipes;
mod skins;
mod ui_editor;
mod records;
mod reshuffle;
mod respot;
mod romfs_tree;
mod rules;
mod save_build;
mod score_page;
mod scores;
mod search;
mod seeds;
mod seek;
mod seen;
mod serve;
mod shape;
mod show;
mod silver_live;
mod silver_rooms;
mod sizes;
mod solid;
mod spots;
mod surf;
mod tables;
mod tag;
mod target;
mod tile;
mod told;
mod tree;
mod try_launch;
mod verify_placements;
mod version_flag;
mod versions;
mod warp;
mod water;
mod words;
mod zone;

use std::io::Write as W;
use std::net::TcpListener;
use std::process::ExitCode;
use std::sync::Arc;

use ootrr_core::error::{Error, Res};

use crate::api::Api;
use crate::args::Args;
use crate::score_page::ScorePage;

fn run(a: &Args) -> Res<()> {
    if let Some(p) = &a.page {
        page::check(p).map_err(Error::Msg)?;
        println!("page folder {}", p.display());
    }
    let api: Api = Api::new(!a.stdio, !a.stdio && !a.no_live).with_longshot_mod(a.longshot_mod.clone()).with_data_dir(a.data.clone()).with_page_dir(a.page.clone());
    if let Some(g) = &a.game
        && let Err(e) = api.open(g, a.update.as_deref(), &a.mods)
    {
        if !a.stdio {
            return Err(e);
        }
        api.note(&e.to_string());
    }
    let api: Api = api.with_fight_mod(a.fight_mod.as_deref())?.with_fight_play(a.fight_play.as_deref())?;
    if a.stdio {
        let token: String = std::env::var(serve::TOKEN_ENV).unwrap_or_default();
        return serve::stdio(std::io::stdin().lock(), &mut std::io::stdout().lock(), &api, &token);
    }
    let l: TcpListener = serve::listen(a.port)?;
    let port: u16 = l.local_addr()?.port();
    let side: Option<(TcpListener, u16)> = score_page::listen(port).and_then(|s| s.local_addr().ok().map(|a| (s, a.port())));
    let api: Arc<Api> = Arc::new(api.with_score_port(side.as_ref().map(|s| s.1)));
    if let Some((s, p)) = side {
        let page: Arc<ScorePage> = Arc::new(ScorePage::new(Arc::clone(&api), p, port));
        std::thread::spawn(move || serve::run(s, page));
    }
    let url: String = format!("http://127.0.0.1:{port}/");
    println!("{url}");
    if !a.quiet {
        ootrr_web::opener::browser(&url);
    }
    serve::run(l, api)
}

fn is_help(v: &[String]) -> bool {
    v.is_empty() || v.iter().any(|x| x == "--help" || x == "-h")
}

fn help_text() -> String {
    format!("{}\n{}\n", help::all(), args::USAGE)
}

enum Action {
    Command,
    Help,
    Serve(Args),
}

fn dispatch(v: &[String]) -> Res<Action> {
    if opts::is_command(v) {
        return Ok(Action::Command);
    }
    if is_help(v) {
        return Ok(Action::Help);
    }
    let a: Args = Args::parse(v.iter().cloned())?;
    if a.serve || !v.is_empty() {
        return Ok(Action::Serve(a));
    }
    Ok(Action::Help)
}

fn run_args(v: &[String], mut serve: impl FnMut(&Args) -> Res<()>, mut cli_run: impl FnMut(&[String]) -> ExitCode, out: &mut dyn W) -> ExitCode {
    match dispatch(v) {
        Ok(Action::Command) => cli_run(v),
        Ok(Action::Help) => {
            let _ = out.write_all(help_text().as_bytes());
            ExitCode::SUCCESS
        }
        Ok(Action::Serve(a)) => match serve(&a) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        },
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let v: Vec<String> = std::env::args().skip(1).collect();
    run_args(&v, run, cli::run, &mut std::io::stdout())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(t: &str) -> Vec<String> {
        t.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn main_empty_and_help_flags_print_help_without_serving() {
        for t in ["", "--help", "-h", "--port 47840 --help", "--serve -h"] {
            let v: Vec<String> = words(t);
            let mut buf: Vec<u8> = Vec::new();
            let code: ExitCode = run_args(&v, |_: &Args| panic!("must not serve: {t}"), |_: &[String]| panic!("must not cli: {t}"), &mut buf);
            assert_eq!(format!("{code:?}"), format!("{:?}", ExitCode::SUCCESS), "{t}");
            let got: String = String::from_utf8(buf).unwrap();
            assert!(got.contains(&help::all()) && got.contains(args::USAGE), "{t}: {got}");
        }
    }

    #[test]
    fn main_serve_and_game_args_reach_server_and_commands_reach_cli() {
        for t in ["--serve", "--port 47840 --no-browser", "--stdio", "some/game --port 47840 --no-browser"] {
            let v: Vec<String> = words(t);
            let mut served: Option<bool> = None;
            let mut buf: Vec<u8> = Vec::new();
            let code: ExitCode = run_args(
                &v,
                |a: &Args| {
                    served = Some(a.serve);
                    Ok(())
                },
                |_: &[String]| panic!("must not cli: {t}"),
                &mut buf,
            );
            assert_eq!(format!("{code:?}"), format!("{:?}", ExitCode::SUCCESS), "{t}");
            assert_eq!(served, Some(t.contains("--serve")), "{t}");
            assert!(buf.is_empty(), "{t}");
        }
        let mut buf: Vec<u8> = Vec::new();
        let bad: ExitCode = run_args(&words("--bogus"), |_: &Args| panic!("must not serve"), |_: &[String]| panic!("must not cli"), &mut buf);
        assert_eq!(format!("{bad:?}"), format!("{:?}", ExitCode::FAILURE));
        let mut ran_cli: bool = false;
        let cmd: ExitCode = run_args(
            &words("actors HyruleField_Child --all"),
            |_: &Args| panic!("must not serve"),
            |_: &[String]| {
                ran_cli = true;
                ExitCode::SUCCESS
            },
            &mut buf,
        );
        assert_eq!(format!("{cmd:?}"), format!("{:?}", ExitCode::SUCCESS));
        assert!(ran_cli);
    }
}
