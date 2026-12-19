use crate::ainb::Ainb;
use crate::fight::cards::{node_class, Names};
use crate::fight::recipe::{label_of, Kind, Refusal};

pub const ALONE: &str = "Taking this card out leaves him nothing to run, so link past it instead.";
pub const PLAY: &str = "Common.ExecuteStopAndPlayAS.module";
pub const LOOPING: [&str; 4] = ["Walk", "Run", "WalkBackwards", "Strafe"];
pub const NO_CARD: usize = 0x7fff;
const CMD: usize = 0x18;
const ROOT_AT: usize = 0x14;
const ROWS: [u16; 2] = [2, 3];
const CHOICES: [u16; 5] = [1, 4, 5, 6, 7];

fn roots(a: &Ainb) -> Vec<usize> {
    (0..a.cmds.len() / CMD)
        .filter_map(|c| {
            let o: usize = c * CMD + ROOT_AT;
            let i: usize = u32::from_le_bytes([a.cmds[o], a.cmds[o + 1], a.cmds[o + 2], a.cmds[o + 3]]) as usize;
            (i < a.els.len()).then_some(i)
        })
        .collect()
}

fn kids(a: &Ainb, i: usize) -> Vec<usize> {
    a.params[i].group(2).iter().map(|q| q.a as usize).collect()
}

fn walk(a: &Ainb, next: &dyn Fn(usize) -> Vec<usize>) -> Vec<bool> {
    let mut seen: Vec<bool> = vec![false; a.els.len()];
    let mut todo: Vec<usize> = roots(a);
    while let Some(n) = todo.pop() {
        if n < seen.len() && !seen[n] {
            seen[n] = true;
            todo.extend(next(n));
        }
    }
    seen
}

pub fn reached(a: &Ainb) -> Vec<bool> {
    walk(a, &|n| kids(a, n))
}

pub fn does_something(a: &Ainb, names: &Names, el: usize) -> bool {
    a.el_type(el) != 0 || !a.params[el].group(2).is_empty() || names.is_named(&node_class(a, el))
}

pub fn runs(a: &Ainb, names: &Names, next: &dyn Fn(usize) -> Vec<usize>) -> bool {
    walk(a, next).iter().enumerate().any(|(n, &s)| s && !ROWS.contains(&a.el_type(n)) && does_something(a, names, n))
}

fn find_loop(a: &Ainb) -> Option<usize> {
    let n: usize = a.els.len();
    let mut state: Vec<u8> = vec![0; n];
    for s in roots(a) {
        if state[s] != 0 {
            continue;
        }
        let mut stack: Vec<(usize, usize)> = vec![(s, 0)];
        state[s] = 1;
        while let Some(&(v, k)) = stack.last() {
            let ks: Vec<usize> = kids(a, v);
            match ks.get(k) {
                None => {
                    state[v] = 2;
                    stack.pop();
                }
                Some(&c) => {
                    if let Some(top) = stack.last_mut() {
                        top.1 += 1;
                    }
                    if c >= n {
                        continue;
                    }
                    match state[c] {
                        1 => return Some(c),
                        0 => {
                            state[c] = 1;
                            stack.push((c, 0));
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    None
}

pub fn graph(a: &Ainb, what: &str) -> Result<(), Refusal> {
    if let Some(c) = find_loop(a) {
        return Err(Refusal::new(Kind::Loop, format!("{what}: the links lead back to {}: a fight cannot loop, the way to start again is to end", label_of(a, c))).at_card(label_of(a, c)));
    }
    let seen: Vec<bool> = reached(a);
    for i in (0..a.els.len()).filter(|&i| seen[i]) {
        let t: u16 = a.el_type(i);
        let ks: Vec<usize> = kids(a, i);
        if let Some(&c) = ks.iter().find(|&&c| c >= a.els.len() && c != NO_CARD) {
            return Err(Refusal::new(Kind::OpenExit, format!("{what}: {} has an exit that leads to no card (number {c})", label_of(a, i))).at_card(label_of(a, i)));
        }
        let choice: bool = CHOICES.contains(&t) || ROWS.contains(&t);
        if choice && ks.is_empty() {
            return Err(Refusal::new(Kind::OpenExit, format!("{what}: {} has no exit at all, so it has nothing to run", label_of(a, i))).at_card(label_of(a, i)));
        }
        if t == 7 {
            let names: Vec<&str> = a.params[i].group(2).iter().map(|q| a.s(q.b)).collect();
            for want in ["True", "False"] {
                if !names.contains(&want) {
                    return Err(Refusal::new(Kind::OpenExit, format!("{what}: {} has no {want} exit", label_of(a, i))).at_card(label_of(a, i)).at_exit(want));
                }
            }
        }
        if t == 0 && a.el_name(i) == PLAY && a.prop_bool(i, "BusyUntilFinish") == Some(true) {
            let cmd: &str = a.prop_str(i, "ASCommand").unwrap_or("");
            if LOOPING.contains(&cmd) {
                return Err(Refusal::new(Kind::Looping, format!("{what}: {} waits for the animation {cmd}, which loops and never ends", label_of(a, i))).at_card(label_of(a, i)));
            }
        }
    }
    Ok(())
}
