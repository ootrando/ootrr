use super::attach::{BASE, COUNT};
use super::node::guid;
use super::tab::{INSZ, OUTSZ, PSZ};
use super::{Ainb, Param, EL};
use crate::error::{Error, Res};

const FLAG: u32 = 0x8000_0000;
const LINKS: usize = 0x24;
const STR: usize = 3;
const PTR: usize = 5;

fn r32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn w32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

fn r16(b: &[u8], o: usize) -> i16 {
    i16::from_le_bytes([b[o], b[o + 1]])
}

fn w16(b: &mut [u8], o: usize, v: i16) {
    b[o..o + 2].copy_from_slice(&v.to_le_bytes());
}

fn pool(src: &Ainb, dst: &mut Ainb, v: u32) -> Res<u32> {
    let s: &str = src.pool.get(v & !FLAG).ok_or(Error::Format("ainb graft: string outside the pool"))?;
    Ok(dst.pool.add(s) | (v & FLAG))
}

fn slice(v: &[u8], b: u32, n: u32, sz: usize) -> Res<Vec<u8>> {
    let (b, n): (usize, usize) = (b as usize, n as usize);
    Ok(v.get(b * sz..(b + n) * sz).ok_or(Error::Format("ainb graft: entry range out of bounds"))?.to_vec())
}

pub fn graft(dst: &mut Ainb, src: &Ainb, ids: &[usize], seed: &str) -> Res<Vec<usize>> {
    let first: usize = dst.els.len();
    if first + ids.len() >= 0xffff || ids.iter().any(|&i| i >= src.els.len()) {
        return Err(Error::Format("ainb graft: bad element list"));
    }
    let map = |i: usize| ids.iter().position(|&x| x == i).map(|p| first + p);
    let mut links: usize = dst.qids.len() / 4;
    let mut fresh: Vec<usize> = Vec::new();
    let mut copied: Vec<(usize, usize)> = Vec::new();
    for (n, &t) in ids.iter().enumerate() {
        let mut e: [u8; EL] = src.els[t];
        w16(&mut e, 2, (first + n) as i16);
        let nm: u32 = pool(src, dst, r32(&e, 8))?;
        w32(&mut e, 8, nm);
        e[0x2c..0x3c].copy_from_slice(&guid(&format!("{seed}#{n}")));
        let mut p = src.params[t].clone();
        let consumes: usize = u16::from_le_bytes([e[0x26], e[0x27]]) as usize;
        if consumes > 0 {
            if links > 0xffff {
                return Err(Error::Format("ainb graft: query list too long"));
            }
            w16(&mut e, LINKS, links as i16);
            links += consumes;
            for _ in 0..consumes {
                dst.qids.extend_from_slice(&0u32.to_le_bytes());
            }
        }
        for k in 0..6 {
            let mut pr: Vec<u8> = slice(&src.props[k], p.pe[k][0], p.pe[k][1], PSZ[k])?;
            for c in pr.chunks_mut(PSZ[k]) {
                let a: u32 = pool(src, dst, r32(c, 0))?;
                w32(c, 0, a);
                if k == STR {
                    let v: u32 = pool(src, dst, r32(c, 8))?;
                    w32(c, 8, v);
                }
            }
            p.pe[k][0] = dst.put_props(k, &pr)?;
            let mut ins: Vec<u8> = slice(&src.ins[k], p.ioe[k][0], p.ioe[k][1], INSZ[k])?;
            for c in ins.chunks_mut(INSZ[k]) {
                let a: u32 = pool(src, dst, r32(c, 0))?;
                w32(c, 0, a);
                let at: usize = if k == PTR { 8 } else { 4 };
                let from: i16 = r16(c, at);
                if from >= 0 {
                    let to: usize = map(from as usize).ok_or(Error::Format("ainb graft: an input reads from outside the copied nodes"))?;
                    w16(c, at, to as i16);
                } else if k == STR {
                    let v: u32 = pool(src, dst, r32(c, 12))?;
                    w32(c, 12, v);
                }
                if k == PTR {
                    let v: u32 = pool(src, dst, r32(c, 4))?;
                    w32(c, 4, v);
                }
            }
            p.ioe[k][0] = (dst.ins[k].len() / INSZ[k]) as u32;
            dst.ins[k].extend(ins);
            let mut outs: Vec<u8> = slice(&src.outs[k], p.ioe[k][2], p.ioe[k][3], OUTSZ[k])?;
            for c in outs.chunks_mut(OUTSZ[k]) {
                let a: u32 = pool(src, dst, r32(c, 0))?;
                w32(c, 0, a);
                if k == PTR {
                    let v: u32 = pool(src, dst, r32(c, 4))?;
                    w32(c, 4, v);
                }
            }
            p.ioe[k][2] = (dst.outs[k].len() / OUTSZ[k]) as u32;
            dst.outs[k].extend(outs);
        }
        for g in p.plugs.iter_mut() {
            g.a = map(g.a as usize).ok_or(Error::Format("ainb graft: a plug leaves the copied nodes"))? as u32;
            g.b = pool(src, dst, g.b)?;
        }
        let had: Vec<usize> = src.el_atts(t);
        e[COUNT..COUNT + 2].copy_from_slice(&[0; 2]);
        w32(&mut e, BASE, (dst.att_idx.len() / 4) as u32);
        dst.els.push(e);
        dst.params.push(p);
        if !had.is_empty() {
            let mut mine: Vec<usize> = Vec::new();
            for j in had {
                let to: usize = match copied.iter().find(|c| c.0 == j) {
                    Some(c) => c.1,
                    None => {
                        let x: usize = dst.copy_att(src, j)?;
                        copied.push((j, x));
                        x
                    }
                };
                mine.push(to);
            }
            dst.set_el_atts(first + n, &mine)?;
        }
        fresh.push(first + n);
    }
    for &id in &fresh {
        dst.sync_queries(id)?;
    }
    Ok(fresh)
}

impl Ainb {
    pub fn twin(&mut self, t: usize, seed: &str) -> Res<usize> {
        let id: usize = self.els.len();
        if id >= 0xffff || t >= id || !self.el_atts(t).is_empty() || !self.params[t].group(2).is_empty() {
            return Err(Error::Format("ainb twin: only a plain leaf can be copied"));
        }
        let mut e: [u8; EL] = self.els[t];
        let (from, reads): (usize, usize) = (r16(&e, LINKS) as u16 as usize, r16(&e, LINKS + 2) as u16 as usize);
        w16(&mut e, 2, id as i16);
        e[0x2c..0x3c].copy_from_slice(&guid(seed));
        w32(&mut e, BASE, (self.att_idx.len() / 4) as u32);
        if reads > 0 {
            let base: u16 = u16::try_from(self.qids.len() / 4).map_err(|_| Error::Format("ainb twin: query list too long"))?;
            let list: Vec<u8> = slice(&self.qids, from as u32, reads as u32, 4)?;
            self.qids.extend(list);
            w16(&mut e, LINKS, base as i16);
        }
        let mut sources: Vec<usize> = Vec::new();
        let mut p: super::Param = self.params[t].clone();
        for k in 0..6 {
            for g in self.input_ids(t, k) {
                let src: i16 = self.input(k, g).ok_or(Error::Format("ainb twin: input out of range"))?.src;
                if src <= -100 {
                    return Err(Error::Format("ainb twin: an input reads from several places"));
                }
                if let Ok(s) = usize::try_from(src)
                    && !sources.contains(&s)
                {
                    sources.push(s);
                }
            }
            let props: Vec<u8> = slice(&self.props[k], p.pe[k][0], p.pe[k][1], PSZ[k])?;
            let ins: Vec<u8> = slice(&self.ins[k], p.ioe[k][0], p.ioe[k][1], INSZ[k])?;
            let outs: Vec<u8> = slice(&self.outs[k], p.ioe[k][2], p.ioe[k][3], OUTSZ[k])?;
            p.pe[k][0] = self.put_props(k, &props)?;
            p.ioe[k][0] = (self.ins[k].len() / INSZ[k]) as u32;
            p.ioe[k][2] = (self.outs[k].len() / OUTSZ[k]) as u32;
            self.ins[k].extend(ins);
            self.outs[k].extend(outs);
        }
        self.els.push(e);
        self.params.push(p);
        for s in sources {
            let mine: Vec<super::Plug> = self.params[s].group(0).iter().filter(|g| g.a as usize == t).cloned().collect();
            for mut g in mine {
                g.a = id as u32;
                let at: usize = self.params[s].group(0).len();
                self.params[s].add_plug(0, at, g)?;
            }
        }
        Ok(id)
    }
}

pub fn copy_sharing_sources(a: &mut Ainb, i: usize, seed: &str) -> Res<usize> {
    let mut lone: Ainb = a.clone();
    let mut links: Vec<(usize, usize, i16)> = Vec::new();
    for k in 0..6 {
        let at: usize = if k == PTR { 8 } else { 4 };
        for (n, g) in a.input_ids(i, k).into_iter().enumerate() {
            let o: usize = g * INSZ[k] + at;
            let from: i16 = r16(&lone.ins[k], o);
            if from >= 0 {
                links.push((k, n, from));
                w16(&mut lone.ins[k], o, -1);
            }
        }
    }
    let copy: usize = graft(a, &lone, &[i], seed)?[0];
    for (k, n, from) in links {
        let at: usize = if k == PTR { 8 } else { 4 };
        let o: usize = a.input_ids(copy, k)[n] * INSZ[k] + at;
        w16(&mut a.ins[k], o, from);
    }
    a.sync_queries(copy)?;
    Ok(copy)
}

pub fn clone_leaf(a: &mut Ainb, t: usize, seed: &str) -> Res<usize> {
    let first: usize = a.els.len();
    if first >= 0xffff || t >= first {
        return Err(Error::Format("ainb clone_leaf: bad element index"));
    }
    if !a.params[t].group(2).is_empty() {
        return Err(Error::Format("ainb clone_leaf: element has children"));
    }
    let snap: Ainb = a.clone();
    let mut e: [u8; EL] = snap.els[t];
    w16(&mut e, 2, first as i16);
    e[0x2c..0x3c].copy_from_slice(&guid(seed));
    let consumes: usize = u16::from_le_bytes([e[0x26], e[0x27]]) as usize;
    if consumes > 0 {
        let orig_base: usize = u16::from_le_bytes([e[0x24], e[0x25]]) as usize;
        let new_base: usize = a.qids.len() / 4;
        if new_base > 0xffff {
            return Err(Error::Format("ainb clone_leaf: query list too long"));
        }
        let qslice: &[u8] = snap
            .qids
            .get(orig_base * 4..(orig_base + consumes) * 4)
            .ok_or(Error::Format("ainb clone_leaf: qids out of range"))?;
        a.qids.extend_from_slice(qslice);
        w16(&mut e, LINKS, new_base as i16);
    }
    let mut p: Param = snap.params[t].clone();
    for k in 0..6 {
        let pr: Vec<u8> = slice(&snap.props[k], p.pe[k][0], p.pe[k][1], PSZ[k])?;
        p.pe[k][0] = a.put_props(k, &pr)?;
        let ins: Vec<u8> = slice(&snap.ins[k], p.ioe[k][0], p.ioe[k][1], INSZ[k])?;
        p.ioe[k][0] = (a.ins[k].len() / INSZ[k]) as u32;
        a.ins[k].extend(ins);
        let outs: Vec<u8> = slice(&snap.outs[k], p.ioe[k][2], p.ioe[k][3], OUTSZ[k])?;
        p.ioe[k][2] = (a.outs[k].len() / OUTSZ[k]) as u32;
        a.outs[k].extend(outs);
    }
    let had: Vec<usize> = snap.el_atts(t);
    e[COUNT..COUNT + 2].copy_from_slice(&[0; 2]);
    w32(&mut e, BASE, (a.att_idx.len() / 4) as u32);
    a.els.push(e);
    a.params.push(p);
    if !had.is_empty() {
        let mut mine: Vec<usize> = Vec::with_capacity(had.len());
        for j in had {
            mine.push(a.copy_att(&snap, j)?);
        }
        a.set_el_atts(first, &mine)?;
    }
    Ok(first)
}
pub const SEQUENTIAL: u16 = 2;
pub const SIMULTANEOUS: u16 = 3;
const ROOT_AT: usize = 0x14;
const CMD: usize = 0x18;
const ENTRY_AT: usize = 6;
pub(crate) const ENTRY: u8 = 4;
const MAX_CMD_LEN: usize = 40;

pub fn valid_command_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_CMD_LEN && name.bytes().all(|b| (0x20..=0x7e).contains(&b))
}

pub fn add_command(a: &mut Ainb, name: &str, i: usize, seed: &str) -> Res<usize> {
    if !valid_command_name(name) {
        return Err(Error::Format("ainb: invalid command name"));
    }
    if i >= a.els.len() {
        return Err(Error::Format("ainb: invalid command target"));
    }
    if a.cmds.len() % CMD != 0 {
        return Err(Error::Format("ainb: bad command table size"));
    }
    if a.cmd_root(name).is_some() {
        return Err(Error::Format("ainb: command already exists"));
    }
    let idx: usize = a.cmds.len() / CMD;
    let off: u32 = a.pool.add(name);
    let mut row: [u8; CMD] = [0; CMD];
    w32(&mut row, 0, off);
    row[4..20].copy_from_slice(&guid(seed));
    w32(&mut row, ROOT_AT, i as u32);
    a.cmds.extend_from_slice(&row);
    a.els[i][ENTRY_AT] |= ENTRY;
    Ok(idx)
}

pub fn root(a: &Ainb) -> Option<usize> {
    let c: &[u8] = a.cmds.get(ROOT_AT..ROOT_AT + 4)?;
    let i: usize = u32::from_le_bytes([c[0], c[1], c[2], c[3]]) as usize;
    (i < a.els.len()).then_some(i)
}

pub(crate) fn set_command(a: &mut Ainb, name: &str, i: usize) -> Res<()> {
    let old: usize = a.cmd_root(name).ok_or(Error::Format("ainb: missing command root"))?;
    let row: usize = a.cmds.chunks_exact(CMD).position(|c| a.s(r32(c, 0)) == name)
        .ok_or(Error::Format("ainb: missing command"))?;
    if i >= a.els.len() {
        return Err(Error::Format("ainb: invalid command target"));
    }
    w32(&mut a.cmds, row * CMD + ROOT_AT, i as u32);
    if !a.cmds.chunks_exact(CMD).any(|c| r32(c, ROOT_AT) as usize == old) {
        a.els[old][ENTRY_AT] &= !ENTRY;
    }
    a.els[i][ENTRY_AT] |= ENTRY;
    Ok(())
}

pub fn set_root(a: &mut Ainb, i: usize) -> Res<()> {
    let old: usize = root(a).ok_or(Error::Format("ainb: the graph has no root"))?;
    if i >= a.els.len() || a.cmds.len() != CMD {
        return Err(Error::Format("ainb: cannot move the root"));
    }
    a.cmds[ROOT_AT..ROOT_AT + 4].copy_from_slice(&(i as u32).to_le_bytes());
    a.els[old][ENTRY_AT] &= !ENTRY;
    a.els[i][ENTRY_AT] |= ENTRY;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::audit;
    use super::*;

    fn pair() -> (Ainb, Ainb) {
        (super::super::tests::synth(), super::super::tests::synth())
    }

    #[test]
    fn a_copied_node_lands_at_the_end_and_the_graph_stays_whole() {
        let (mut d, s) = pair();
        let before: usize = d.els.len();
        let ids: Vec<usize> = vec![1, 2];
        let out: Vec<usize> = graft(&mut d, &s, &ids, "t").unwrap();
        assert_eq!(out, vec![before, before + 1]);
        assert!(audit(&d).is_empty());
        let b: Vec<u8> = d.write().unwrap();
        let c: Ainb = Ainb::parse(&b).unwrap();
        assert_eq!(c.els.len(), before + 2);
        assert_eq!(c.el_name(before), d.el_name(before));
        assert!(audit(&c).is_empty());
    }

    #[test]
    fn a_node_that_reads_from_a_left_out_node_is_refused() {
        let (mut d, mut s) = pair();
        let x: usize = super::super::tests::node(&mut s, "Reader", 0, &[(0, "In", 1i32.to_le_bytes().to_vec())]);
        let g: usize = s.find_in(x, 0, "In").unwrap();
        s.ins[0][g * INSZ[0] + 4..g * INSZ[0] + 6].copy_from_slice(&1i16.to_le_bytes());
        assert!(graft(&mut d, &s, &[x], "t").is_err());
    }

    #[test]
    fn feat_add_command_appends_row_updates_header_0x0c_and_round_trips() {
        let mut a: Ainb = super::super::tests::synth();
        let before: usize = a.cmds.len() / CMD;
        let idx: usize = add_command(&mut a, "BasicAttack:Feint", 1, "t08:feint").unwrap();
        assert_eq!(idx, before);
        assert_eq!(a.cmd_root("BasicAttack:Feint"), Some(1));
        assert_ne!(a.els[1][ENTRY_AT] & ENTRY, 0);
        assert!(audit(&a).is_empty());
        let raw: Vec<u8> = a.write().unwrap();
        let hdr_nc: u32 = r32(&raw, 0x0c);
        assert_eq!(hdr_nc as usize, before + 1);
        let back: Ainb = Ainb::parse(&raw).unwrap();
        assert!(audit(&back).is_empty());
        assert_eq!(back.cmd_root("BasicAttack:Feint"), Some(1));
        assert_eq!(back.write().unwrap(), raw);
        let mut a2: Ainb = super::super::tests::synth();
        add_command(&mut a2, "BasicAttack:Feint", 1, "t08:feint").unwrap();
        assert_eq!(a2.write().unwrap(), raw);
    }

    #[test]
    fn feat_add_command_refuses_invalid_names_and_bad_targets() {
        let mut a: Ainb = super::super::tests::synth();
        let too_long: String = "A".repeat(41);
        let exact_max: String = "B".repeat(40);
        assert!(add_command(&mut a, "", 1, "s").is_err());
        assert!(add_command(&mut a, &too_long, 1, "s").is_err());
        assert!(add_command(&mut a, "Bad\x1fName", 1, "s").is_err());
        assert!(add_command(&mut a, "Bad\x7fName", 1, "s").is_err());
        assert!(add_command(&mut a, "Bad\nName", 1, "s").is_err());
        assert!(add_command(&mut a, "Bad\u{00e9}", 1, "s").is_err());
        let n: usize = a.els.len();
        assert!(add_command(&mut a, "Valid", n, "s").is_err());
        assert!(add_command(&mut a, &exact_max, 1, "s").is_ok());
        assert!(add_command(&mut a, &exact_max, 1, "s2").is_err());
    }

    #[test]
    fn feat_add_command_romfs_iron_knuckle_action_root_round_trips() {
        let Some(dir) = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from).filter(|p| p.is_dir()) else {
            return;
        };
        let mut rf: crate::romfs::Romfs = crate::romfs::Romfs::open(&dir).unwrap();
        let raw_pack: Vec<u8> = rf.read_zs("Pack/Actor/Enemy_IronKnuckle_White.pack.zs").unwrap();
        let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&raw_pack).unwrap();
        let orig: &[u8] = &es.iter().find(|e| e.name == "AI/Enemy_IronKnuckle.action.root.ainb").unwrap().data;
        let mut a: Ainb = Ainb::parse(orig).unwrap();
        assert_eq!(a.write().unwrap(), orig);
        let before: usize = a.cmds.len() / CMD;
        let basic: usize = a.cmd_root("BasicAttack").unwrap();
        let idx: usize = add_command(&mut a, "BasicAttack:Feint", basic, "t08:ik:feint").unwrap();
        assert_eq!(idx, before);
        let out: Vec<u8> = a.write().unwrap();
        assert_eq!(r32(&out, 0x0c) as usize, before + 1);
        let back: Ainb = Ainb::parse(&out).unwrap();
        assert!(audit(&back).is_empty(), "{:?}", audit(&back));
        assert_eq!(back.cmd_root("BasicAttack:Feint"), Some(basic));
        assert_eq!(back.write().unwrap(), out);
    }

    #[test]
    fn bug_graft_writes_query_pos_not_list_index() {
        let mut src: Ainb = super::super::tests::synth();
        let mut q0_spec: crate::ainb::build::Spec = crate::ainb::build::Spec::node("Q0", "gq0").out(1, "Out");
        q0_spec.role = crate::ainb::build::QUERY;
        let q0: usize = src.add_node(&q0_spec).unwrap();
        let mut u0_spec: crate::ainb::build::Spec = crate::ainb::build::Spec::node("U0", "gu0").linked(1, "In", q0, 0);
        u0_spec.role = crate::ainb::build::QUERY;
        let u0: usize = src.add_node(&u0_spec).unwrap();
        let mut dst: Ainb = super::super::tests::synth();
        let mut pq1: crate::ainb::build::Spec = crate::ainb::build::Spec::node("PreQ", "preq").out(1, "Out");
        pq1.role = crate::ainb::build::QUERY;
        let _: usize = dst.add_node(&pq1).unwrap();
        let mut pq2: crate::ainb::build::Spec = crate::ainb::build::Spec::node("PreQ2", "preq2").out(1, "Out");
        pq2.role = crate::ainb::build::QUERY;
        let _: usize = dst.add_node(&pq2).unwrap();
        let fresh: Vec<usize> = graft(&mut dst, &src, &[q0, u0], "graft-qpos").unwrap();
        let new_q: usize = fresh[0];
        let new_u: usize = fresh[1];
        let want_qpos: u32 = dst.query_pos(new_q).unwrap() as u32;
        let base: usize = u16::from_le_bytes([dst.els[new_u][LINKS], dst.els[new_u][LINKS + 1]]) as usize;
        let count: usize = u16::from_le_bytes([dst.els[new_u][LINKS + 2], dst.els[new_u][LINKS + 3]]) as usize;
        assert_eq!(count, 1);
        let got_qpos: u32 = r32(&dst.qids, base * 4);
        assert_eq!(got_qpos, want_qpos);
    }
}
