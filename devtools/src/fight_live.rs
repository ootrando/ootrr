use std::path::Path as P;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration as Dur;

use ootrr_core::json::Json;
use ootrr_web::body;
use ootrr_web::error::{Fail, Hr};

use crate::recolor;
use crate::warp;

pub const MAX_STEP_FRAMES: u32 = 60;
pub const MAX_VERB_ID: u32 = 281;
pub const DEFAULT_INVOKE_FLAGS: u16 = 0x0501;

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Ai {
        key: String,
    },
    Freeze {
        key: String,
        on: bool,
    },
    Step {
        key: String,
        frames: u32,
    },
    InvokeVerb {
        key: String,
        verb: u32,
        flags: u16,
        cont: bool,
    },
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn parse_key(j: &Json) -> Hr<String> {
    let raw: &str = body::text(j, "key")?;
    let trimmed: &str = raw.trim();
    if !recolor::valid_key(trimmed) {
        return Err(Fail::bad("key must be 'target' or digits.digits"));
    }
    Ok(trimmed.to_string())
}

fn parse_u32_range(v: &Json, name: &str, min: u32, max: u32) -> Hr<u32> {
    let n: i64 = v.as_i64().ok_or_else(|| Fail::bad(&format!("{name} must be an integer between {min} and {max}")))?;
    if n < i64::from(min) || n > i64::from(max) {
        return Err(Fail::bad(&format!("{name} must be between {min} and {max}")));
    }
    Ok(n as u32)
}

pub fn parse(j: &Json) -> Hr<Op> {
    let op: &str = body::text(j, "op")?;
    match op {
        "ai" => Ok(Op::Ai { key: parse_key(j)? }),
        "freeze" => {
            let key: String = parse_key(j)?;
            let on: bool = j.get("on").and_then(Json::as_bool).ok_or_else(|| Fail::bad("on must be a boolean"))?;
            Ok(Op::Freeze { key, on })
        }
        "step" => {
            let key: String = parse_key(j)?;
            let frames: u32 = match j.get("frames") {
                None | Some(Json::Null) => 1,
                Some(v) => parse_u32_range(v, "frames", 1, MAX_STEP_FRAMES)?,
            };
            Ok(Op::Step { key, frames })
        }
        "invoke_verb" => {
            let key: String = parse_key(j)?;
            let verb_v: &Json = j.get("verb").ok_or_else(|| Fail::bad("verb is missing"))?;
            let verb: u32 = parse_u32_range(verb_v, "verb", 0, MAX_VERB_ID)?;
            let flags: u16 = match j.get("flags") {
                None | Some(Json::Null) => DEFAULT_INVOKE_FLAGS,
                Some(v) => parse_u32_range(v, "flags", 0, u32::from(u16::MAX))? as u16,
            };
            let cont: bool = match j.get("continue") {
                None | Some(Json::Null) => false,
                Some(v) => v.as_bool().ok_or_else(|| Fail::bad("continue must be a boolean"))?,
            };
            Ok(Op::InvokeVerb { key, verb, flags, cont })
        }
        _ => Err(Fail::bad("op must be ai, freeze, step, or invoke_verb")),
    }
}

pub fn timeout_for(op: &Op) -> Dur {
    match op {
        Op::Ai { .. } | Op::Freeze { .. } => Dur::from_secs(5),
        Op::Step { .. } | Op::InvokeVerb { .. } => Dur::from_secs(8),
    }
}

pub fn op_args(op: &Op) -> Vec<String> {
    match op {
        Op::Ai { key } => vec!["actor".to_string(), "ai".to_string(), "--key".to_string(), key.clone()],
        Op::Freeze { key, on } => vec!["recolor".to_string(), "freeze".to_string(), key.clone(), if *on { "on" } else { "off" }.to_string()],
        Op::Step { key, frames } => vec!["actor".to_string(), "step".to_string(), "--key".to_string(), key.clone(), "--frames".to_string(), frames.to_string()],
        Op::InvokeVerb { key, verb, flags, cont } => {
            let mut v: Vec<String> = vec![
                "actor".to_string(),
                "invoke_verb".to_string(),
                "--key".to_string(),
                key.clone(),
                "--verb".to_string(),
                verb.to_string(),
                "--flags".to_string(),
                flags.to_string(),
            ];
            if *cont {
                v.push("--continue".to_string());
            }
            v
        }
    }
}

pub fn is_unsupported(out: &str) -> bool {
    let low: String = out.to_ascii_lowercase();
    low.contains("unknown_cmd")
        || low.contains("unknown command")
        || low.contains("unknown subcommand")
        || low.contains("unrecognized subcommand")
        || low.contains("unrecognized arguments")
        || low.contains("invalid choice")
        || low.contains("no command")
        || low.contains("not supported")
}

pub fn unwrap_result(doc: Json) -> Json {
    if let Some(res) = doc.get("result")
        && res.as_obj().is_some()
    {
        return res.clone();
    }
    doc
}

fn unsupported_msg(op: &Op) -> &'static str {
    match op {
        Op::Ai { .. } => "the running game does not support live AI inspection",
        Op::Freeze { .. } => "the running game does not support freezing actors",
        Op::Step { .. } => "the running game does not support frame stepping",
        Op::InvokeVerb { .. } => "the running game does not support invoking action verbs",
    }
}

pub fn execute(tools: &P, target: &str, op: &Op) -> Hr<Json> {
    let extra: Vec<String> = op_args(op);
    let argv: Vec<String> = recolor::build_argv(recolor::python_bin(), tools, target, &extra);
    let text: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
    let sink: Arc<Mutex<String>> = Arc::clone(&text);
    let got: Result<Option<i32>, String> = warp::run(
        &argv,
        timeout_for(op),
        Arc::new(move |l: &str| lock(&sink).push_str(&format!("{l}\n"))),
    );
    let out: String = lock(&text).clone();
    match got {
        Ok(Some(0)) => {
            let doc: Json = recolor::reply(&out).map_err(|e| Fail::new(502, &e))?;
            Ok(unwrap_result(doc))
        }
        Ok(Some(code)) => {
            if is_unsupported(&out) {
                return Err(Fail::new(501, unsupported_msg(op)));
            }
            let msg: String = match recolor::last_line(&out) {
                Some(l) => format!("behavior live command failed (code {code}): {l}"),
                None => format!("behavior live command failed (code {code})"),
            };
            Err(Fail::new(502, &msg))
        }
        Ok(None) => Err(Fail::new(504, "the live behavior tool did not finish in time")),
        Err(e) => Err(Fail::new(500, &e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ootrr_core::json::parse as jp;

    #[test]
    fn parse_accepts_all_four_live_ops_and_rejects_bad_inputs() {
        assert_eq!(parse(&jp(r#"{"op":"ai","key":"103.1"}"#).unwrap()).unwrap(), Op::Ai { key: "103.1".to_string() });
        assert_eq!(parse(&jp(r#"{"op":"freeze","key":"103.1","on":true}"#).unwrap()).unwrap(), Op::Freeze { key: "103.1".to_string(), on: true });
        assert_eq!(parse(&jp(r#"{"op":"step","key":"103.1"}"#).unwrap()).unwrap(), Op::Step { key: "103.1".to_string(), frames: 1 });
        assert_eq!(parse(&jp(r#"{"op":"step","key":"103.1","frames":5}"#).unwrap()).unwrap(), Op::Step { key: "103.1".to_string(), frames: 5 });
        assert_eq!(
            parse(&jp(r#"{"op":"invoke_verb","key":"103.1","verb":112}"#).unwrap()).unwrap(),
            Op::InvokeVerb { key: "103.1".to_string(), verb: 112, flags: DEFAULT_INVOKE_FLAGS, cont: false }
        );
        assert_eq!(
            parse(&jp(r#"{"op":"invoke_verb","key":"103.1","verb":40,"flags":1280,"continue":true}"#).unwrap()).unwrap(),
            Op::InvokeVerb { key: "103.1".to_string(), verb: 40, flags: 1280, cont: true }
        );
        for bad in [
            r#"{}"#,
            r#"{"op":"unknown","key":"103.1"}"#,
            r#"{"op":"ai","key":"bad-key"}"#,
            r#"{"op":"freeze","key":"103.1"}"#,
            r#"{"op":"step","key":"103.1","frames":0}"#,
            r#"{"op":"step","key":"103.1","frames":61}"#,
            r#"{"op":"invoke_verb","key":"103.1"}"#,
            r#"{"op":"invoke_verb","key":"103.1","verb":-1}"#,
            r#"{"op":"invoke_verb","key":"103.1","verb":282}"#,
            r#"{"op":"invoke_verb","key":"103.1","verb":40,"continue":"yes"}"#,
        ] {
            assert!(parse(&jp(bad).unwrap()).is_err(), "expected err for {bad}");
        }
    }

    #[test]
    fn op_args_formats_expected_ls4ctl_arguments() {
        assert_eq!(op_args(&Op::Ai { key: "103.1".to_string() }), ["actor", "ai", "--key", "103.1"]);
        assert_eq!(op_args(&Op::Freeze { key: "103.1".to_string(), on: true }), ["recolor", "freeze", "103.1", "on"]);
        assert_eq!(op_args(&Op::Step { key: "103.1".to_string(), frames: 5 }), ["actor", "step", "--key", "103.1", "--frames", "5"]);
        assert_eq!(
            op_args(&Op::InvokeVerb { key: "103.1".to_string(), verb: 112, flags: 1281, cont: false }),
            ["actor", "invoke_verb", "--key", "103.1", "--verb", "112", "--flags", "1281"]
        );
        assert_eq!(
            op_args(&Op::InvokeVerb { key: "103.1".to_string(), verb: 40, flags: 1281, cont: true }),
            ["actor", "invoke_verb", "--key", "103.1", "--verb", "40", "--flags", "1281", "--continue"]
        );
    }

    #[test]
    fn unwrap_result_handles_both_native_envelope_and_flat_reply() {
        let env: Json = jp(r#"{"ok":true,"command":"actor","result":{"ok":true,"key":"103.1","action_verb":{"id":40,"name":"Wait"}}}"#).unwrap();
        let flat: Json = jp(r#"{"ok":true,"key":"103.1","action_verb":{"id":40,"name":"Wait"}}"#).unwrap();
        assert_eq!(unwrap_result(env).get("key").and_then(Json::as_str), Some("103.1"));
        assert_eq!(unwrap_result(flat).get("key").and_then(Json::as_str), Some("103.1"));
    }

    #[test]
    fn is_unsupported_matches_old_longshot_and_ls4ctl_errors() {
        assert!(is_unsupported("error: unrecognized subcommand 'ai'"));
        assert!(is_unsupported("unknown_cmd: no command step"));
        assert!(is_unsupported("invalid choice: 'invoke_verb'"));
        assert!(!is_unsupported("actor 103.1 not found"));
    }
}
