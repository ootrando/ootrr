use std::collections::BTreeMap as BM;
use std::path::{Path as P, PathBuf as PB};

use crate::byml::{Byml, Node};
use crate::cow_clone::rows::heap;
use crate::difficulty::extras::EXT;
use crate::difficulty::size_data::sized_names;
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::modpack::Pack;
use crate::pickup_pack::rows::{self, ACTOR_INFO, GAME_ACTOR_INFO, HEAP, ROW_ID};
use crate::pickup_pack::sizes::{file_size, pack_size};
use crate::pickup_pack::tag::{Table, TAG};
use crate::pickup_pack::PACK_DICT;
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::sarc::{self, Entry};
use crate::staging::{Out, MARGIN};
use crate::zs;

pub type Base = fn(&str) -> Option<&'static str>;
pub type Build = fn(&[Entry], &str, &str) -> Res<Vec<Entry>>;

#[derive(Clone, Debug, Default)]
pub struct Made {
    pub outs: Vec<Out>,
    pub sizes: Vec<(String, u32)>,
    pub grown: Vec<(String, usize, usize)>,
    pub records: Vec<crate::fight::apply::StageRecord>,
}

#[derive(Clone, Debug, Default)]
pub struct PackSnapshot {
    packs: BM<String, Vec<u8>>,
}

impl PackSnapshot {
    pub fn capture(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, actors: &[&str]) -> Res<PackSnapshot> {
        let mut packs: BM<String, Vec<u8>> = BM::new();
        for actor in actors {
            let p: String = pack_of(actor);
            if !packs.contains_key(&p) {
                let z: Vec<u8> = read_z(rf, have, &p)?;
                packs.insert(p, z);
            }
        }
        Ok(PackSnapshot { packs })
    }

    pub fn capture_work(rf: &mut Romfs, work_romfs: &P, actors: &[&str]) -> Res<PackSnapshot> {
        crate::staging::with_staged(work_romfs, |have| Self::capture(rf, have, actors))
    }

    pub fn overlay<'a>(&'a self, have: &'a dyn Fn(&str) -> Option<Vec<u8>>) -> impl Fn(&str) -> Option<Vec<u8>> + 'a {
        move |p: &str| -> Option<Vec<u8>> {
            if let Some(z) = self.packs.get(p) {
                return Some(z.clone());
            }
            have(p)
        }
    }

    pub fn get(&self, actor: &str) -> Option<&[u8]> {
        self.packs.get(&pack_of(actor)).map(Vec::as_slice)
    }

    pub fn len(&self) -> usize {
        self.packs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.packs.is_empty()
    }
}

pub fn pack_of(name: &str) -> String {
    format!("Pack/Actor/{name}.pack.zs")
}

pub fn actor_file(name: &str) -> String {
    format!("Actor/{name}.engine__actor__ActorParam.bgyml")
}

pub fn perception_file(name: &str) -> String {
    format!("Component/PerceptionReceiverParam/{name}.game__component__PerceptionReceiverParam.bgyml")
}

pub fn table_file(name: &str) -> String {
    format!("GameParameter/GameParameterTable/{name}.engine__actor__GameParameterTable.bgyml")
}

pub fn common_file(name: &str) -> String {
    format!("GameParameter/EnemyCommonParam/{name}.game__enemy__EnemyCommonParam.bgyml")
}

pub fn sched_file(name: &str) -> String {
    format!("BSA/SchedulerParam/{name}.game__bsa__SchedulerParam.bgyml")
}

pub fn bsa_file(name: &str) -> String {
    format!("Component/BSAParam/{name}.game__component__BSAParam.bgyml")
}

pub fn land_asc_file(name: &str) -> String {
    format!("Game/BSA/ActionSeqContainer/{name}_LandBattle.game__bsa__ActionSeqContainer.bgyml")
}

pub fn work(p: &str) -> String {
    match p.strip_suffix(".bgyml") {
        Some(s) => format!("Work/{s}.gyml"),
        None => format!("Work/{p}"),
    }
}

pub fn verb_id(n: &Node) -> Option<i64> {
    match n.get("BrainVerb") {
        Some(Node::I32(v)) => Some(i64::from(*v)),
        Some(Node::U32(v)) => Some(i64::from(*v)),
        Some(Node::I64(v)) => Some(*v),
        _ => None,
    }
}

pub fn set_int(root: &mut Node, key: &str, val: i32) {
    let v: Node = match root.get(key) {
        Some(Node::U32(_)) => Node::U32(val as u32),
        _ => Node::I32(val),
    };
    root.set(key, v);
}

pub fn actor_param(base: &str) -> Res<Vec<u8>> {
    let y: Byml = Byml { root: Node::Map(vec![("$parent".to_string(), Node::Str(work(&actor_file(base)))), ("Components".to_string(), Node::Map(Vec::new()))]), version: 7, big: false };
    y.write()
}

pub fn actor_param_with(base: &str, comps: &[(&str, String)]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(&actor_param(base)?)?;
    let c: &mut Node = y.root.get_mut("Components").ok_or(E::Format("custom enemy: the actor file has no Components"))?;
    for (k, v) in comps {
        c.set(k, Node::Str(v.clone()));
    }
    y.write()
}

pub fn read_z(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, p: &str) -> Res<Vec<u8>> {
    match have(p) {
        Some(z) => Ok(z),
        None => rf.read(p),
    }
}

pub fn current(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, p: &str) -> Res<(Vec<u8>, u32)> {
    let z: Vec<u8> = read_z(rf, have, p)?;
    let id: u32 = match dict_id(&z) {
        Some(i) => i,
        None => rf.read_opt(p)?.and_then(|b| dict_id(&b)).unwrap_or(crate::staging::BANC_DICT),
    };
    Ok((rf.zs.decompress(&z)?, id))
}

pub fn placed_of(rf: &mut Romfs, outs: &[Out], names: &[&'static str]) -> Res<Vec<&'static str>> {
    let mut found: Vec<&'static str> = Vec::new();
    for o in outs.iter().filter(|o| o.path.starts_with("Banc/") && o.path.ends_with(EXT)) {
        let raw: Vec<u8> = rf.zs.decompress(&o.z)?;
        for c in names {
            if found.contains(c) {
                continue;
            }
            let mut needles: Vec<String> = vec![c.to_string()];
            needles.extend(sized_names(c));
            if needles.iter().any(|n| raw.windows(n.len()).any(|w| w == n.as_bytes())) {
                found.push(c);
            }
        }
    }
    Ok(found)
}

fn get<'a>(es: &'a [Entry], p: &str) -> Res<&'a Entry> {
    es.iter().find(|e| e.name == p).ok_or_else(|| E::Msg(format!("custom enemy: the pack has no {p}, the game files differ")))
}

pub fn rows_by(who: &str, info: &mut Byml, game: &mut Byml, from: &str, class: &str, heap_of: impl FnOnce(i32) -> Res<i32>, more: &[(&str, Node)]) -> Res<usize> {
    let mut a: Node = rows::need(info, from, ACTOR_INFO)?.clone();
    let h: i32 = heap_of(rows::own_heap(info, from)?)?;
    let v: Node = match a.get(HEAP) {
        Some(Node::U32(_)) => Node::U32(h.max(0) as u32),
        _ => Node::I32(h),
    };
    a.set(HEAP, v);
    a.set(ROW_ID, Node::Str(class.to_string()));
    for (k, x) in more {
        a.set(k, x.clone());
    }
    let mut g: Node = rows::need(game, from, GAME_ACTOR_INFO)?.clone();
    g.set(ROW_ID, Node::Str(class.to_string()));
    if rows::find(info, class).is_some() || rows::find(game, class).is_some() {
        return Err(E::Msg(format!("{who}: the actor tables already hold {class}")));
    }
    let i: usize = rows::insert(info, a)?;
    let j: usize = rows::insert(game, g)?;
    if i != j {
        return Err(E::Msg(format!("{who}: {class} sits at {i} in the actor table and at {j} in the game actor table")));
    }
    Ok(i)
}

pub fn rows_as(who: &str, info: &mut Byml, game: &mut Byml, from: &str, class: &str, base_len: usize, len: usize) -> Res<usize> {
    rows_by(who, info, game, from, class, |own| heap(own, base_len, len), &[])
}

pub fn rows(info: &mut Byml, game: &mut Byml, from: &str, class: &str, base_len: usize, len: usize) -> Res<usize> {
    rows_as("custom enemy", info, game, from, class, base_len, len)
}

pub fn grow_heap(info: &mut Byml, class: &str, base_len: usize, len: usize, heap_extra: i32) -> Res<usize> {
    let own: i32 = rows::own_heap(info, class)?;
    let h: i32 = heap(own.saturating_add(heap_extra), base_len, len)?;
    let list: &mut Vec<Node> = info.root.as_arr_mut().ok_or(E::Format("custom enemy: ActorInfo is not an array"))?;
    let idx: usize = list
        .iter()
        .position(|r| rows::id(r) == Some(class))
        .ok_or_else(|| E::Msg(format!("custom enemy: {class} has no row in {ACTOR_INFO}")))?;
    let row: &mut Node = &mut list[idx];
    let v: Node = match row.get(HEAP) {
        Some(Node::U32(_)) => Node::U32(h.max(0) as u32),
        _ => Node::I32(h),
    };
    row.set(HEAP, v);
    Ok(idx)
}

pub fn tags_as(who: &str, t: &mut Table, from: &str, class: &str) -> Res<()> {
    let own: Vec<String> = t.tags_of(from);
    if own.is_empty() {
        return Err(E::Msg(format!("{who}: {from} has no tag row, the game files differ")));
    }
    if t.find(class).is_some() {
        return Err(E::Msg(format!("{who}: the tag table already holds {class}")));
    }
    t.insert(class, &own)?;
    Ok(())
}

fn sync_model_info(info: &mut Byml, idx: usize, class: &str, es: &[Entry]) -> Res<()> {
    let own: String = actor_file(class);
    let Some(ae) = es.iter().find(|e| e.name == own) else { return Ok(()) };
    let ay: Byml = Byml::parse(&ae.data)?;
    let Some(mref) = ay.root.get("Components").and_then(|c| c.get("ModelInfoRef")).and_then(Node::as_str) else {
        return Ok(());
    };
    let path: &str = mref.strip_prefix('?').unwrap_or(mref);
    let Some(me) = es.iter().find(|e| e.name == path) else { return Ok(()) };
    let my: Byml = Byml::parse(&me.data)?;
    let proj: Option<String> = my.root.get("ModelProjectName").and_then(Node::as_str).map(|s| s.to_string());
    let fmdb: Option<String> = my.root.get("FmdbName").and_then(Node::as_str).map(|s| s.to_string());
    if proj.is_none() && fmdb.is_none() {
        return Ok(());
    }
    let list: &mut Vec<Node> = info.root.as_arr_mut().ok_or(E::Format("custom enemy: ActorInfo is not an array"))?;
    let row: &mut Node = list.get_mut(idx).ok_or(E::Format("custom enemy: ActorInfo row out of range"))?;
    if let Some(p) = proj {
        row.set("ModelProjectName", Node::Str(p));
    }
    if let Some(f) = fmdb {
        row.set("FmdbName", Node::Str(f));
    }
    Ok(())
}

pub fn tags(t: &mut Table, from: &str, class: &str) -> Res<()> {
    tags_as("custom enemy", t, from, class)
}

pub struct Tables {
    pub info: Byml,
    pub game: Byml,
    pub tag: Table,
    old: [usize; 3],
    ids: [u32; 3],
}

impl Tables {
    pub fn load(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>) -> Res<Tables> {
        let (iraw, iid): (Vec<u8>, u32) = current(rf, have, ACTOR_INFO)?;
        let (graw, gid): (Vec<u8>, u32) = current(rf, have, GAME_ACTOR_INFO)?;
        let (traw, tid): (Vec<u8>, u32) = current(rf, have, TAG)?;
        let info: Byml = Byml::parse(&iraw)?;
        let game: Byml = Byml::parse(&graw)?;
        let tag: Table = Table::parse(&traw)?;
        Ok(Tables { info, game, tag, old: [iraw.len(), graw.len(), traw.len()], ids: [iid, gid, tid] })
    }

    pub fn outs(&self, outs: &mut Vec<Out>) -> Res<()> {
        for (p, y, old, id) in [(ACTOR_INFO, &self.info, self.old[0], self.ids[0]), (GAME_ACTOR_INFO, &self.game, self.old[1], self.ids[1])] {
            let out: Vec<u8> = y.write()?;
            outs.push(Out { path: p.to_string(), z: zs::compress_raw(&out, Some(id))?, old, new: out.len() });
        }
        let tout: Vec<u8> = self.tag.write()?;
        outs.push(Out { path: TAG.to_string(), z: zs::compress_raw(&tout, Some(self.ids[2]))?, old: self.old[2], new: tout.len() });
        Ok(())
    }
}

pub fn stage_one(
    rf: &mut Romfs,
    have: &dyn Fn(&str) -> Option<Vec<u8>>,
    rst: &Rst,
    class: &str,
    from: &str,
    build: impl FnOnce(&[Entry], &str, &str) -> Res<Vec<Entry>>,
) -> Res<Made> {
    let mut m: Made = Made::default();
    let mut t: Tables = Tables::load(rf, have)?;
    stage_entry(rf, have, rst, &mut m, &mut t, class, from, build)?;
    t.outs(&mut m.outs)?;
    Ok(m)
}

fn stage_entry(
    rf: &mut Romfs,
    have: &dyn Fn(&str) -> Option<Vec<u8>>,
    rst: &Rst,
    m: &mut Made,
    t: &mut Tables,
    class: &str,
    from: &str,
    build: impl FnOnce(&[Entry], &str, &str) -> Res<Vec<Entry>>,
) -> Res<()> {
    stage_entry_with_peers(rf, have, rst, m, t, class, from, &[], build)
}

pub fn stage_entry_with_peers(
    rf: &mut Romfs,
    have: &dyn Fn(&str) -> Option<Vec<u8>>,
    rst: &Rst,
    m: &mut Made,
    t: &mut Tables,
    class: &str,
    from: &str,
    extra_peers: &[(String, usize)],
    build: impl FnOnce(&[Entry], &str, &str) -> Res<Vec<Entry>>,
) -> Res<()> {
    stage_entry_with_peers_heap(rf, have, rst, m, t, class, from, extra_peers, 0, build)
}

pub fn stage_entry_with_peers_heap(
    rf: &mut Romfs,
    have: &dyn Fn(&str) -> Option<Vec<u8>>,
    rst: &Rst,
    m: &mut Made,
    t: &mut Tables,
    class: &str,
    from: &str,
    extra_peers: &[(String, usize)],
    heap_extra: i32,
    build: impl FnOnce(&[Entry], &str, &str) -> Res<Vec<Entry>>,
) -> Res<()> {
    if rf.has(&pack_of(class))? {
        return Err(E::Msg(format!("custom enemy: the game already ships {class}")));
    }
    let bz: Vec<u8> = read_z(rf, have, &pack_of(from))?;
    let braw: Vec<u8> = rf.zs.decompress(&bz)?;
    let base: Vec<Entry> = sarc::parse(&braw)?;
    let pid: u32 = dict_id(&bz).unwrap_or(PACK_DICT);
    let mut near: Vec<(String, usize)> = base.iter().map(|e| (e.name.clone(), e.data.len())).collect();
    near.extend_from_slice(extra_peers);
    let es: Vec<Entry> = build(&base, from, class)?;
    let raw: Vec<u8> = sarc::write(&es)?;
    let own: String = actor_file(class);
    m.sizes.push((own.clone(), file_size(rst, &near, &own, get(&es, &own)?.data.len())?));
    for e in es.iter().filter(|e| e.name != own && !base.iter().any(|b| b.name == e.name)) {
        match file_size(rst, &near, &e.name, e.data.len()) {
            Ok(sz) => m.sizes.push((e.name.clone(), sz)),
            Err(_) if rst.get(&e.name).is_some_and(|sz| sz as usize >= e.data.len()) => {}
            Err(err) => return Err(err),
        }
    }
    grown(m, rst, &es, &[&base]);
    packed(m, class, &raw, pid)?;
    let idx: usize = if heap_extra == 0 {
        rows(&mut t.info, &mut t.game, from, class, braw.len(), raw.len())?
    } else {
        rows_by("custom enemy", &mut t.info, &mut t.game, from, class, |own| heap(own.saturating_add(heap_extra), braw.len(), raw.len()), &[])?
    };
    sync_model_info(&mut t.info, idx, class, &es)?;
    tags(&mut t.tag, from, class)?;
    Ok(())
}

pub fn stage_in_place_with_peers_heap(
    rf: &mut Romfs,
    have: &dyn Fn(&str) -> Option<Vec<u8>>,
    rst: &Rst,
    m: &mut Made,
    t: &mut Tables,
    class: &str,
    extra_peers: &[(String, usize)],
    heap_extra: i32,
    build: impl FnOnce(&[Entry], &str) -> Res<Vec<Entry>>,
) -> Res<()> {
    let pack_path: String = pack_of(class);
    let bz: Vec<u8> = read_z(rf, have, &pack_path)?;
    let braw: Vec<u8> = rf.zs.decompress(&bz)?;
    let base: Vec<Entry> = sarc::parse(&braw)?;
    let pid: u32 = dict_id(&bz).unwrap_or(PACK_DICT);
    let mut near: Vec<(String, usize)> = base.iter().map(|e| (e.name.clone(), e.data.len())).collect();
    near.extend_from_slice(extra_peers);
    let es: Vec<Entry> = build(&base, class)?;
    let raw: Vec<u8> = sarc::write(&es)?;
    for e in es.iter().filter(|e| !base.iter().any(|b| b.name == e.name)) {
        match file_size(rst, &near, &e.name, e.data.len()) {
            Ok(sz) => m.sizes.push((e.name.clone(), sz)),
            Err(_) if rst.get(&e.name).is_some_and(|sz| sz as usize >= e.data.len()) => {}
            Err(err) => return Err(err),
        }
    }
    grown(m, rst, &es, &[&base]);
    let est: u32 = pack_size(raw.len())?;
    let cur: u32 = rst.get(&pack_path).unwrap_or(0);
    let grown_est: u32 = if raw.len() > braw.len() {
        cur.saturating_add((raw.len() - braw.len()) as u32).saturating_add(MARGIN)
    } else {
        cur
    };
    let want: u32 = cur.max(est).max(grown_est);
    if want > 0 {
        m.sizes.push((pack_path.clone(), want));
    }
    m.outs.push(Out { path: pack_path, z: zs::compress_raw(&raw, Some(pid))?, old: braw.len(), new: raw.len() });
    let idx: usize = grow_heap(&mut t.info, class, braw.len(), raw.len(), heap_extra)?;
    sync_model_info(&mut t.info, idx, class, &es)?;
    Ok(())
}

pub fn stage_with(
    rf: &mut Romfs,
    have: &dyn Fn(&str) -> Option<Vec<u8>>,
    rst: &Rst,
    classes: &[&str],
    base_of: impl Fn(&str) -> Option<&'static str>,
    build: impl Fn(&[Entry], &str, &str) -> Res<Vec<Entry>>,
) -> Res<Made> {
    let mut m: Made = Made::default();
    let mut t: Tables = Tables::load(rf, have)?;
    for class in classes {
        let from: &str = base_of(class).ok_or_else(|| E::Msg(format!("custom enemy: {class} is not one of the clones")))?;
        stage_entry(rf, have, rst, &mut m, &mut t, class, from, &build)?;
    }
    t.outs(&mut m.outs)?;
    Ok(m)
}

pub fn grown(m: &mut Made, rst: &Rst, es: &[Entry], from: &[&[Entry]]) {
    for e in es.iter().filter(|e| rst.get(&e.name).is_some()) {
        let was: usize = from.iter().flat_map(|l| l.iter()).find(|b| b.name == e.name).map(|b| b.data.len()).unwrap_or(e.data.len());
        if e.data.len() > was {
            m.grown.push((e.name.clone(), was, e.data.len()));
        }
    }
}

pub fn packed(m: &mut Made, class: &str, raw: &[u8], pid: u32) -> Res<()> {
    m.sizes.push((pack_of(class), pack_size(raw.len())?));
    m.outs.push(Out { path: pack_of(class), z: zs::compress_raw(raw, Some(pid))?, old: 0, new: raw.len() });
    Ok(())
}

pub fn size_new(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, m: &mut Made, from: &str, class: &str, paths: &[&str]) -> Res<()> {
    size_new_with_peers(rf, have, rst, m, from, class, &[], paths)
}

pub fn size_new_with_peers(
    rf: &mut Romfs,
    have: &dyn Fn(&str) -> Option<Vec<u8>>,
    rst: &Rst,
    m: &mut Made,
    from: &str,
    class: &str,
    extra_peers: &[(String, usize)],
    paths: &[&str],
) -> Res<()> {
    let bz: Vec<u8> = read_z(rf, have, &pack_of(from))?;
    let braw: Vec<u8> = rf.zs.decompress(&bz)?;
    let base: Vec<Entry> = sarc::parse(&braw)?;
    let mut near: Vec<(String, usize)> = base.iter().map(|e| (e.name.clone(), e.data.len())).collect();
    near.extend_from_slice(extra_peers);
    let out_pack: &Out = m.outs.iter().find(|o| o.path == pack_of(class)).ok_or_else(|| E::Msg(format!("custom enemy: missing staged pack for {class}")))?;
    let raw: Vec<u8> = rf.zs.decompress(&out_pack.z)?;
    let es: Vec<Entry> = sarc::parse(&raw)?;
    for p in paths {
        let len: usize = get(&es, p)?.data.len();
        let sz: u32 = file_size(rst, &near, p, len)?;
        if let Some(slot) = m.sizes.iter_mut().find(|(k, _)| k == *p) {
            slot.1 = sz;
        } else {
            m.sizes.push(((*p).to_string(), sz));
        }
    }
    Ok(())
}

pub fn sized(rf: &mut Romfs, t: &mut Rst, m: &Made) -> Res<usize> {
    let mut n: usize = 0;
    for (p, sz) in &m.sizes {
        t.set_size(p, *sz)?;
        n += 1;
    }
    for (p, was, now) in &m.grown {
        if t.grow(p, *was as u64, *now as u64, MARGIN)?.is_some() {
            n += 1;
        }
    }
    for o in m.outs.iter().filter(|o| !m.sizes.iter().any(|s| s.0 == o.path) && o.old > 0) {
        n += crate::staging::grow_out(rf, t, o)?;
    }
    Ok(n)
}

pub fn write_staged_with_snapshot_records(
    rf: &mut Romfs,
    pk: &Pack,
    rst: &mut Option<Rst>,
    snap: Option<&PackSnapshot>,
    none: &'static str,
    stage: impl FnOnce(&mut Romfs, &dyn Fn(&str) -> Option<Vec<u8>>, &Rst) -> Res<Made>,
) -> Res<(usize, Vec<crate::fight::apply::StageRecord>)> {
    let root: PB = pk.work.join("romfs");
    if rst.is_none() {
        *rst = Some(rsizetable::load(rf)?);
    }
    let t: &mut Rst = rst.as_mut().ok_or(E::Format(none))?;
    let m: Made = crate::staging::with_staged(&root, |have| match snap {
        Some(s) => stage(rf, &s.overlay(have), t),
        None => stage(rf, have, t),
    })?;
    for o in &m.outs {
        pk.write_romfs(&o.path, &o.z)?;
    }
    sized(rf, t, &m)?;
    Ok((m.outs.len(), m.records))
}

pub fn write_staged_with_snapshot(
    rf: &mut Romfs,
    pk: &Pack,
    rst: &mut Option<Rst>,
    snap: Option<&PackSnapshot>,
    none: &'static str,
    stage: impl FnOnce(&mut Romfs, &dyn Fn(&str) -> Option<Vec<u8>>, &Rst) -> Res<Made>,
) -> Res<usize> {
    write_staged_with_snapshot_records(rf, pk, rst, snap, none, stage).map(|x| x.0)
}

pub fn write_staged_records(
    rf: &mut Romfs,
    pk: &Pack,
    rst: &mut Option<Rst>,
    none: &'static str,
    stage: impl FnOnce(&mut Romfs, &dyn Fn(&str) -> Option<Vec<u8>>, &Rst) -> Res<Made>,
) -> Res<(usize, Vec<crate::fight::apply::StageRecord>)> {
    write_staged_with_snapshot_records(rf, pk, rst, None, none, stage)
}

pub fn write_staged(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, none: &'static str, stage: impl FnOnce(&mut Romfs, &dyn Fn(&str) -> Option<Vec<u8>>, &Rst) -> Res<Made>) -> Res<usize> {
    write_staged_with_snapshot(rf, pk, rst, None, none, stage)
}

pub fn write_with(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, classes: &[&str], base_of: Base, build: Build) -> Res<usize> {
    if classes.is_empty() {
        return Ok(0);
    }
    write_staged(rf, pk, rst, "custom enemy: no size table", |rf, have, t| stage_with(rf, have, t, classes, base_of, build))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::fs;

    use super::*;
    use crate::pickup_pack::rows::tests::{row, table};
    use crate::pickup_pack::tag::{HEAD, TAIL};

    fn test_romfs() -> Option<Romfs> {
        let p: PB = std::env::var_os("OOTRR_ROMFS").map(PB::from)?;
        if p.is_dir() { Some(Romfs::open(&p).unwrap()) } else { None }
    }

    #[test]
    fn sync_model_info_updates_actor_info_row_when_model_ref_present() {
        let mut info: Byml = Byml {
            root: Node::Arr(vec![Node::Map(vec![
                (ROW_ID.to_string(), Node::Str("Enemy_C_Test".to_string())),
                ("ModelProjectName".to_string(), Node::Str("OldProj".to_string())),
                ("FmdbName".to_string(), Node::Str("OldFmdb".to_string())),
            ])]),
            version: 7,
            big: false,
        };
        let model_path: &str = "Component/ModelInfo/Enemy_C_Test.engine__component__ModelInfo.bgyml";
        let actor_bytes: Vec<u8> = actor_param_with("Enemy_Tektite_Red", &[("ModelInfoRef", format!("?{model_path}"))]).unwrap();
        let model_bytes: Vec<u8> = Byml {
            root: Node::Map(vec![
                ("ModelProjectName".to_string(), Node::Str("NewProj".to_string())),
                ("FmdbName".to_string(), Node::Str("NewFmdb".to_string())),
            ]),
            version: 7,
            big: false,
        }
        .write()
        .unwrap();
        let es: Vec<Entry> = vec![
            Entry { name: actor_file("Enemy_C_Test"), data: actor_bytes },
            Entry { name: model_path.to_string(), data: model_bytes },
        ];
        sync_model_info(&mut info, 0, "Enemy_C_Test", &es).unwrap();
        let row: &Node = &info.root.as_arr().unwrap()[0];
        assert_eq!(row.get("ModelProjectName").and_then(Node::as_str), Some("NewProj"));
        assert_eq!(row.get("FmdbName").and_then(Node::as_str), Some("NewFmdb"));
    }

    #[test]
    fn sync_model_info_leaves_row_unchanged_without_model_ref() {
        let mut info: Byml = Byml {
            root: Node::Arr(vec![Node::Map(vec![
                (ROW_ID.to_string(), Node::Str("Enemy_C_Test".to_string())),
                ("ModelProjectName".to_string(), Node::Str("OrigProj".to_string())),
                ("FmdbName".to_string(), Node::Str("OrigFmdb".to_string())),
            ])]),
            version: 7,
            big: false,
        };
        let es: Vec<Entry> = vec![Entry { name: actor_file("Enemy_C_Test"), data: actor_param("Enemy_Tektite_Red").unwrap() }];
        sync_model_info(&mut info, 0, "Enemy_C_Test", &es).unwrap();
        let row: &Node = &info.root.as_arr().unwrap()[0];
        assert_eq!(row.get("ModelProjectName").and_then(Node::as_str), Some("OrigProj"));
        assert_eq!(row.get("FmdbName").and_then(Node::as_str), Some("OrigFmdb"));
    }

    #[test]
    fn stage_with_auto_sizes_new_subfiles_and_dedups_size_new() {
        let Some(mut rf) = test_romfs() else { return };
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let base_of: Base = |c: &str| if c == "Enemy_C_PackUnitTest" { Some("Enemy_Tektite_Red") } else { None };
        let perc_data: Vec<u8> = Byml { root: Node::Map(Vec::new()), version: 7, big: false }.write().unwrap();
        let build: Build = |base: &[Entry], from: &str, class: &str| -> Res<Vec<Entry>> {
            let mut es: Vec<Entry> = base.to_vec();
            let perc: String = perception_file(class);
            es.push(Entry { name: perc.clone(), data: Byml { root: Node::Map(Vec::new()), version: 7, big: false }.write()? });
            es.push(Entry { name: actor_file(class), data: actor_param_with(from, &[("PerceptionReceiverParamRef", format!("?{perc}"))])? });
            Ok(es)
        };
        let mut m: Made = stage_with(&mut rf, &none, &rst, &["Enemy_C_PackUnitTest"], base_of, build).unwrap();
        let perc: String = perception_file("Enemy_C_PackUnitTest");
        let braw: Vec<u8> = rf.read_zs(&pack_of("Enemy_Tektite_Red")).unwrap();
        let base: Vec<Entry> = sarc::parse(&braw).unwrap();
        let near: Vec<(String, usize)> = base.iter().map(|e| (e.name.clone(), e.data.len())).collect();
        let want: u32 = file_size(&rst, &near, &perc, perc_data.len()).unwrap();
        assert_eq!(m.sizes.iter().find(|(k, _)| k == &perc).map(|(_, sz)| *sz), Some(want));
        let before: usize = m.sizes.len();
        size_new(&mut rf, &none, &rst, &mut m, "Enemy_Tektite_Red", "Enemy_C_PackUnitTest", &[&perc]).unwrap();
        assert_eq!(m.sizes.len(), before);
        assert_eq!(m.sizes.iter().find(|(k, _)| k == &perc).map(|(_, sz)| *sz), Some(want));
        let bad_build: Build = |base: &[Entry], from: &str, class: &str| -> Res<Vec<Entry>> {
            let mut es: Vec<Entry> = base.to_vec();
            es.push(Entry { name: "Custom/UnknownExt.bin".to_string(), data: vec![0u8; 64] });
            es.push(Entry { name: actor_file(class), data: actor_param(from)? });
            Ok(es)
        };
        assert!(stage_with(&mut rf, &none, &rst, &["Enemy_C_PackUnitTest"], base_of, bad_build).is_err());
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn bare() -> Romfs {
        Romfs::bare(&std::env::temp_dir().join("ootrr_custom_enemy_pack_no_game"))
    }

    fn empty() -> Rst {
        Rst { version: 1, name_len: 160, crc: Vec::new(), names: Vec::new() }
    }

    fn pair() -> (Byml, Byml) {
        let info: Byml = table(vec![row("Enemy_A", &[(HEAP, Node::I32(1000)), ("FmdbName", Node::Str("A".to_string()))]), row("Enemy_Z", &[(HEAP, Node::U32(64))])]);
        let game: Byml = table(vec![row("Enemy_A", &[("X", Node::I32(1))]), row("Enemy_Z", &[])]);
        (info, game)
    }

    fn tag_table() -> Table {
        let actor = |n: &str| -> [String; 3] { [HEAD.to_string(), n.to_string(), TAIL.to_string()] };
        Table { version: 7, paths: vec![actor("Enemy_A"), actor("Enemy_B")], tags: vec!["Enemy".to_string(), "Fly".to_string()], bits: vec![true, true, false, false] }
    }

    fn entry(name: &str, len: usize) -> Entry {
        Entry { name: name.to_string(), data: vec![0; len] }
    }

    #[test]
    fn every_file_name_is_built_from_the_actor_name() {
        assert_eq!(pack_of("N"), "Pack/Actor/N.pack.zs");
        assert_eq!(actor_file("N"), "Actor/N.engine__actor__ActorParam.bgyml");
        assert_eq!(perception_file("N"), "Component/PerceptionReceiverParam/N.game__component__PerceptionReceiverParam.bgyml");
        assert_eq!(table_file("N"), "GameParameter/GameParameterTable/N.engine__actor__GameParameterTable.bgyml");
        assert_eq!(common_file("N"), "GameParameter/EnemyCommonParam/N.game__enemy__EnemyCommonParam.bgyml");
        assert_eq!(sched_file("N"), "BSA/SchedulerParam/N.game__bsa__SchedulerParam.bgyml");
        assert_eq!(bsa_file("N"), "Component/BSAParam/N.game__component__BSAParam.bgyml");
        assert_eq!(land_asc_file("N"), "Game/BSA/ActionSeqContainer/N_LandBattle.game__bsa__ActionSeqContainer.bgyml");
        assert_eq!(work("A/N.x.bgyml"), "Work/A/N.x.gyml");
        assert_eq!(work("AI/N.ainb"), "Work/AI/N.ainb");
    }

    #[test]
    fn a_brain_verb_is_read_from_any_whole_number_and_from_nothing_else() {
        let node = |v: Node| -> Node { Node::Map(vec![("BrainVerb".to_string(), v)]) };
        assert_eq!(verb_id(&node(Node::I32(-3))), Some(-3));
        assert_eq!(verb_id(&node(Node::U32(39))), Some(39));
        assert_eq!(verb_id(&node(Node::I64(1 << 40))), Some(1 << 40));
        assert_eq!(verb_id(&node(Node::F32(39.0))), None);
        assert_eq!(verb_id(&Node::Map(Vec::new())), None);
    }

    #[test]
    fn set_int_keeps_an_unsigned_field_unsigned_and_writes_a_signed_one_otherwise() {
        let mut n: Node = Node::Map(vec![("U".to_string(), Node::U32(1)), ("I".to_string(), Node::I32(1)), ("F".to_string(), Node::F32(1.0))]);
        for k in ["U", "I", "F", "New"] {
            set_int(&mut n, k, 7);
        }
        assert_eq!(n.get("U"), Some(&Node::U32(7)));
        assert_eq!(n.get("I"), Some(&Node::I32(7)));
        assert_eq!(n.get("F"), Some(&Node::I32(7)));
        assert_eq!(n.get("New"), Some(&Node::I32(7)));
    }

    #[test]
    fn read_z_takes_the_staged_file_first_and_the_game_file_otherwise() {
        let staged = |p: &str| -> Option<Vec<u8>> { (p == "A/x.zs").then(|| b"staged".to_vec()) };
        assert_eq!(read_z(&mut bare(), &staged, "A/x.zs").unwrap(), b"staged".to_vec());
        assert!(read_z(&mut bare(), &staged, "A/y.zs").is_err());
        assert!(read_z(&mut bare(), &none, "A/x.zs").is_err());
    }

    #[test]
    fn a_copied_row_lands_at_one_index_in_both_tables_with_a_grown_heap() {
        let (mut info, mut game): (Byml, Byml) = pair();
        assert_eq!(rows(&mut info, &mut game, "Enemy_A", "Enemy_C_M", 100, 150).unwrap(), 1);
        let a: &Node = rows::find(&info, "Enemy_C_M").unwrap();
        assert_eq!(a.get(HEAP), Some(&Node::I32(heap(1000, 100, 150).unwrap())));
        assert_eq!(a.get("FmdbName"), Some(&Node::Str("A".to_string())));
        assert_eq!(rows::find(&game, "Enemy_C_M").unwrap().get("X"), Some(&Node::I32(1)));
        assert_eq!(rows::find(&info, "Enemy_A").unwrap().get(HEAP), Some(&Node::I32(1000)));
        assert_eq!(rows_as("who", &mut info, &mut game, "Enemy_Z", "Enemy_C_Z", 10, 10).unwrap(), 2);
        assert_eq!(rows::find(&info, "Enemy_C_Z").unwrap().get(HEAP), Some(&Node::U32(64)));
    }

    #[test]
    fn rows_by_hands_the_base_heap_to_the_caller_and_sets_the_extra_fields_after_the_name() {
        let (mut info, mut game): (Byml, Byml) = pair();
        let seen: Cell<i32> = Cell::new(0);
        let at: usize = rows_by(
            "who",
            &mut info,
            &mut game,
            "Enemy_A",
            "Enemy_C_M",
            |own| {
                seen.set(own);
                Ok(4096)
            },
            &[("FmdbName", Node::Str("New".to_string())), (ROW_ID, Node::Str("Enemy_C_N".to_string()))],
        )
        .unwrap();
        assert_eq!((at, seen.get()), (1, 1000));
        let a: &Node = rows::find(&info, "Enemy_C_N").unwrap();
        assert_eq!((a.get(HEAP), a.get("FmdbName")), (Some(&Node::I32(4096)), Some(&Node::Str("New".to_string()))));
        let (mut info, mut game): (Byml, Byml) = pair();
        let e: String = rows_by("who", &mut info, &mut game, "Enemy_A", "Enemy_C_M", |_| Err(E::Format("no heap")), &[]).unwrap_err().to_string();
        assert_eq!(e, E::Format("no heap").to_string());
        assert!(rows::find(&info, "Enemy_C_M").is_none() && rows::find(&game, "Enemy_C_M").is_none());
    }

    #[test]
    fn a_row_that_is_already_there_or_has_no_base_is_refused_under_the_name_of_the_caller() {
        let (mut info, mut game): (Byml, Byml) = pair();
        assert_eq!(rows_as("who", &mut info, &mut game, "Enemy_A", "Enemy_Z", 1, 1).unwrap_err().to_string(), "who: the actor tables already hold Enemy_Z");
        assert_eq!(rows(&mut info, &mut game, "Enemy_A", "Enemy_Z", 1, 1).unwrap_err().to_string(), "custom enemy: the actor tables already hold Enemy_Z");
        assert!(rows(&mut info, &mut game, "Enemy_None", "Enemy_C_M", 1, 1).is_err());
        let mut short: Byml = table(vec![row("Enemy_A", &[]), row("Enemy_B", &[]), row("Enemy_Z", &[])]);
        assert_eq!(rows_as("who", &mut info, &mut short, "Enemy_A", "Enemy_C_M", 1, 1).unwrap_err().to_string(), "who: Enemy_C_M sits at 1 in the actor table and at 2 in the game actor table");
    }

    #[test]
    fn a_copy_gets_the_tags_of_its_base_and_the_refusals_name_the_caller() {
        let mut t: Table = tag_table();
        tags(&mut t, "Enemy_A", "Enemy_C_M").unwrap();
        assert_eq!(t.tags_of("Enemy_C_M"), t.tags_of("Enemy_A"));
        assert_eq!(t.tags_of("Enemy_C_M"), vec!["Enemy".to_string(), "Fly".to_string()]);
        assert_eq!(tags_as("who", &mut t, "Enemy_A", "Enemy_C_M").unwrap_err().to_string(), "who: the tag table already holds Enemy_C_M");
        assert_eq!(tags_as("who", &mut t, "Enemy_B", "Enemy_C_N").unwrap_err().to_string(), "who: Enemy_B has no tag row, the game files differ");
        assert_eq!(tags(&mut t, "Enemy_Q", "Enemy_C_N").unwrap_err().to_string(), "custom enemy: Enemy_Q has no tag row, the game files differ");
        assert!(t.find("Enemy_C_N").is_none());
    }

    #[test]
    fn grown_lists_the_sized_files_that_grew_against_the_first_source_that_has_them() {
        let mut rst: Rst = empty();
        for p in ["a", "b", "c", "new"] {
            rst.set_size(p, 1).unwrap();
        }
        let base: Vec<Entry> = vec![entry("a", 10), entry("b", 10), entry("unsized", 1)];
        let more: Vec<Entry> = vec![entry("b", 50), entry("c", 20)];
        let es: Vec<Entry> = vec![entry("a", 11), entry("b", 30), entry("c", 25), entry("new", 9), entry("unsized", 99), entry("same", 5)];
        let mut m: Made = Made::default();
        grown(&mut m, &rst, &es, &[&base, &more]);
        assert_eq!(m.grown, vec![("a".to_string(), 10, 11), ("b".to_string(), 10, 30), ("c".to_string(), 20, 25)]);
        let mut one: Made = Made::default();
        grown(&mut one, &rst, &es, &[&base]);
        assert_eq!(one.grown, vec![("a".to_string(), 10, 11), ("b".to_string(), 10, 30)]);
    }

    #[test]
    fn packed_stages_the_new_pack_with_its_size_and_its_dictionary() {
        let mut m: Made = Made::default();
        let raw: Vec<u8> = vec![7; 300];
        packed(&mut m, "Enemy_C_M", &raw, PACK_DICT).unwrap();
        assert_eq!(m.sizes, vec![(pack_of("Enemy_C_M"), pack_size(300).unwrap())]);
        assert_eq!(m.outs.len(), 1);
        assert_eq!((m.outs[0].path.as_str(), m.outs[0].old, m.outs[0].new), (pack_of("Enemy_C_M").as_str(), 0, 300));
        assert_eq!(m.outs[0].z, zs::compress_raw(&raw, Some(PACK_DICT)).unwrap());
        assert_eq!(dict_id(&m.outs[0].z), Some(PACK_DICT));
    }

    #[test]
    fn write_staged_writes_the_staged_files_and_their_sizes_and_passes_a_failure_on() {
        let dir: PB = std::env::temp_dir().join(format!("ootrr_custom_enemy_write_staged_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let pk: Pack = Pack { root: dir.join("root"), work: dir.join("work") };
        fs::create_dir_all(pk.work.join("romfs").join("Seen")).unwrap();
        fs::write(pk.work.join("romfs").join("Seen").join("old.zs"), b"old").unwrap();
        let mut rst: Option<Rst> = Some(empty());
        let n: usize = write_staged(&mut bare(), &pk, &mut rst, "who: no size table", |_rf, have, t| {
            assert!(t.get("Pack/Actor/N.pack.zs").is_none());
            let seen: Vec<u8> = have("Seen/old.zs").ok_or(E::Format("the staged file is not offered"))?;
            let mut m: Made = Made::default();
            m.outs.push(Out { path: "Pack/Actor/N.pack.zs".to_string(), z: seen, old: 0, new: 3 });
            m.outs.push(Out { path: "Seen/new.zs".to_string(), z: b"new".to_vec(), old: 0, new: 3 });
            m.sizes.push(("Pack/Actor/N.pack.zs".to_string(), 4096));
            m.grown.push(("Never/sized.bgyml".to_string(), 1, 2));
            Ok(m)
        })
        .unwrap();
        assert_eq!(n, 2);
        assert_eq!(fs::read(pk.work.join("romfs").join("Pack").join("Actor").join("N.pack.zs")).unwrap(), b"old".to_vec());
        assert_eq!(fs::read(pk.work.join("romfs").join("Seen").join("new.zs")).unwrap(), b"new".to_vec());
        let t: &Rst = rst.as_ref().unwrap();
        assert_eq!(t.get("Pack/Actor/N.pack.zs"), Some(4096));
        assert!(t.get("Seen/new.zs").is_none() && t.get("Never/sized.bgyml").is_none());
        let bad: Res<usize> = write_staged(&mut bare(), &pk, &mut rst, "who: no size table", |_rf, _have, _t| Err(E::Format("stage failed")));
        assert_eq!(bad.unwrap_err().to_string(), E::Format("stage failed").to_string());
        assert_eq!(write_with(&mut bare(), &pk, &mut None, &[], |_| None, |_, _, _| Ok(Vec::new())).unwrap(), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_three_tables_load_in_one_step_and_go_out_in_their_fixed_order() {
        let root: PB = ootrr_game::test_romfs::path();
        if !root.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", root.display());
            return;
        }
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut t: Tables = Tables::load(&mut rf, &none).unwrap();
        let mut same: Vec<Out> = Vec::new();
        t.outs(&mut same).unwrap();
        assert_eq!(same.iter().map(|o| o.path.as_str()).collect::<Vec<&str>>(), vec![ACTOR_INFO, GAME_ACTOR_INFO, TAG]);
        for o in &same {
            assert_eq!(o.old, o.new, "{}", o.path);
            assert_eq!(rf.zs.decompress(&o.z).unwrap(), rf.read_zs(&o.path).unwrap(), "{}", o.path);
            assert_eq!(dict_id(&o.z), Some(dict_id(&rf.read(&o.path).unwrap()).unwrap_or(crate::staging::BANC_DICT)), "{}", o.path);
        }
        rows(&mut t.info, &mut t.game, "Enemy_Keese", "Enemy_C_PackTest", 100, 228).unwrap();
        tags(&mut t.tag, "Enemy_Keese", "Enemy_C_PackTest").unwrap();
        let mut outs: Vec<Out> = Vec::new();
        t.outs(&mut outs).unwrap();
        for (o, was) in outs.iter().zip(&same) {
            assert_eq!((o.path.as_str(), o.old), (was.path.as_str(), was.old));
            assert!(o.new > o.old, "{}", o.path);
        }
        let staged = |p: &str| -> Option<Vec<u8>> { outs.iter().find(|o| o.path == p).map(|o| o.z.clone()) };
        let again: Tables = Tables::load(&mut rf, &staged).unwrap();
        assert!(rows::find(&again.info, "Enemy_C_PackTest").is_some() && rows::find(&again.game, "Enemy_C_PackTest").is_some());
        assert_eq!(again.tag.tags_of("Enemy_C_PackTest"), again.tag.tags_of("Enemy_Keese"));
        let mut third: Vec<Out> = Vec::new();
        again.outs(&mut third).unwrap();
        assert_eq!(third[0].old, outs[0].new);
    }

    #[test]
    fn feat_pack_snapshot_and_grow_heap_preserve_rows() {
        let (mut info, _game): (Byml, Byml) = pair();
        let before_len: usize = info.root.as_arr().unwrap().len();
        let idx: usize = grow_heap(&mut info, "Enemy_A", 100, 140, 0x2000).unwrap();
        assert_eq!(idx, 0);
        assert_eq!(info.root.as_arr().unwrap().len(), before_len);
        let want: i32 = heap(1000 + 0x2000, 100, 140).unwrap();
        assert_eq!(rows::find(&info, "Enemy_A").unwrap().get(HEAP), Some(&Node::I32(want)));
        let idx_z: usize = grow_heap(&mut info, "Enemy_Z", 50, 50, 0x100).unwrap();
        assert_eq!(idx_z, 1);
        assert_eq!(rows::find(&info, "Enemy_Z").unwrap().get(HEAP), Some(&Node::U32((64 + 0x100) as u32)));
        let mut packs: BM<String, Vec<u8>> = BM::new();
        packs.insert(pack_of("Enemy_A"), b"snap_a".to_vec());
        let snap: PackSnapshot = PackSnapshot { packs };
        assert_eq!(snap.len(), 1);
        assert!(!snap.is_empty());
        assert_eq!(snap.get("Enemy_A"), Some(b"snap_a".as_slice()));
        let live = |p: &str| -> Option<Vec<u8>> {
            if p == pack_of("Enemy_A") {
                Some(b"edited_a".to_vec())
            } else if p == ACTOR_INFO {
                Some(b"live_info".to_vec())
            } else {
                None
            }
        };
        let over: Box<dyn Fn(&str) -> Option<Vec<u8>> + '_> = Box::new(snap.overlay(&live));
        assert_eq!(over(&pack_of("Enemy_A")), Some(b"snap_a".to_vec()));
        assert_eq!(over(ACTOR_INFO), Some(b"live_info".to_vec()));
        assert_eq!(over(&pack_of("Enemy_Z")), None);
    }
}
