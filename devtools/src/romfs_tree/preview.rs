use ootrr_core::ap::pack::base64;
use ootrr_core::bfevfl::Bf;
use ootrr_core::byml::{Byml, Node};
use ootrr_core::error::{Error, Res};
use ootrr_core::json::Json;
use ootrr_core::msbt::{self, Msbt};
use ootrr_core::sarc;
use ootrr_core::tex::bntx::{self, Tex};
use ootrr_core::tex::image::Img;
use ootrr_core::tex::{png, surface};

use crate::byml_json::tree;
use crate::graph::parse_ainb;

fn decoded(raw: &[u8], t: &Tex, name: &str) -> Result<Img, String> {
    let mut im: Img = surface::decode(raw, t).map_err(|e| format!("{name} can't be read as a picture: {e}"))?;
    im.pick(t.comp);
    Ok(im)
}

const MAX_JSON: usize = 2 << 20;
const TOP: usize = 2;
const HEX: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Format {
    Byml,
    Sarc,
    Msbt,
    Bntx,
    Ainb,
    Bfevfl,
    Other,
}

pub(super) fn format(name: &str) -> Format {
    let plain: &str = name.strip_suffix(".zs").unwrap_or(name);
    match plain.rsplit('.').next().unwrap_or("") {
        "byml" | "bgyml" => Format::Byml,
        "pack" | "sarc" | "blarc" => Format::Sarc,
        "msbt" => Format::Msbt,
        "bntx" => Format::Bntx,
        "ainb" => Format::Ainb,
        "bfevfl" => Format::Bfevfl,
        _ => Format::Other,
    }
}

pub fn of(name: &str, b: &[u8]) -> Json {
    let got: Res<Option<Json>> = match format(name) {
        Format::Byml => byml(b, MAX_JSON).map(Some),
        Format::Sarc => members(b).map(Some),
        Format::Msbt => texts(b).map(Some),
        Format::Bntx => image(b).map(Some),
        Format::Ainb => parse_ainb(b).map(|els| Some(Json::obj().with("kind", "graph".into()).with("nodes", Json::Int(els.len() as i64)))),
        Format::Bfevfl => flows(b).map(Some),
        Format::Other => Ok(None),
    };
    match got {
        Ok(Some(j)) => j,
        Ok(None) => hex(b, None),
        Err(e) => hex(b, Some(e.to_string())),
    }
}

fn byml(b: &[u8], max: usize) -> Res<Json> {
    let n: Node = Byml::parse(b)?.root;
    let whole: Json = tree(&n, usize::MAX);
    let cut: bool = whole.to_string().len() > max;
    let root: Json = if cut { tree(&n, TOP) } else { whole };
    Ok(Json::obj().with("kind", "byml".into()).with("root", root).with("truncated", cut.into()))
}

fn members(b: &[u8]) -> Res<Json> {
    let es: Vec<sarc::Entry> = sarc::parse(b)?;
    let rows: Vec<Json> = es.iter().map(|e| Json::obj().with("name", e.name.as_str().into()).with("size", Json::Int(e.data.len() as i64))).collect();
    Ok(Json::obj().with("kind", "sarc".into()).with("members", Json::Arr(rows)))
}

pub(super) fn labels(b: &[u8]) -> Res<Vec<(String, String)>> {
    let m: Msbt = msbt::parse(b)?;
    let mut out: Vec<(String, String)> = Vec::new();
    for (l, _) in m.names() {
        out.push((l.to_string(), msbt::to_markup(&m.text(l)?)));
    }
    Ok(out)
}

fn texts(b: &[u8]) -> Res<Json> {
    let rows: Vec<Json> = labels(b)?.into_iter().map(|(l, t)| Json::obj().with("label", l.into()).with("text", t.into())).collect();
    Ok(Json::obj().with("kind", "msbt".into()).with("labels", Json::Arr(rows)))
}

fn image(b: &[u8]) -> Res<Json> {
    let ts: Vec<Tex> = bntx::parse(b)?;
    let t: &Tex = ts.first().ok_or(Error::Format("bntx: no texture"))?;
    let png: Vec<u8> = png::encode(&decoded(b, t, &t.name).map_err(Error::Msg)?);
    Ok(Json::obj()
        .with("kind", "image".into())
        .with("name", t.name.as_str().into())
        .with("w", Json::Int(t.w as i64))
        .with("h", Json::Int(t.h as i64))
        .with("png", base64(&png).into()))
}

fn flows(b: &[u8]) -> Res<Json> {
    let f: Bf = Bf::parse(b)?;
    let count = |n: usize| Json::Int(n as i64);
    Ok(Json::obj()
        .with("kind", "graph".into())
        .with("flows", count(f.flows.len()))
        .with("entries", count(f.flows.iter().map(|x| x.entries.len()).sum()))
        .with("nodes", count(f.flows.iter().map(|x| x.events.len()).sum())))
}

fn hex(b: &[u8], note: Option<String>) -> Json {
    let s: String = b.iter().take(HEX).map(|x| format!("{x:02x}")).collect();
    Json::obj().with("kind", "hex".into()).with("bytes", s.into()).with("note", note.map_or(Json::Null, Json::from))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ootrr_core::bfevfl::{Entry, Event, Flow, Kind};
    use ootrr_core::msbt::{Label, Sec, Tok};
    use ootrr_game::tex::bntx::fixture::{Fake, build};
    use std::path::PathBuf as PB;

    use crate::files::Files;
    use crate::romfs_tree::tree::tests::game;

    fn get<'a>(j: &'a Json, k: &str) -> &'a Json {
        j.get(k).unwrap_or_else(|| panic!("no {k} in {j:?}"))
    }

    fn kind(j: &Json) -> &str {
        get(j, "kind").as_str().unwrap()
    }

    fn map(rows: Vec<(&str, Node)>) -> Node {
        Node::Map(rows.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }

    fn put(out: &mut [u8], o: usize, v: u32) {
        out[o..o + 4].copy_from_slice(&v.to_le_bytes());
    }

    fn ainb(nodes: u32) -> Vec<u8> {
        let mut b: Vec<u8> = vec![0; 0x300];
        b[..4].copy_from_slice(b"AIB ");
        put(&mut b, 4, 0x408);
        put(&mut b, 0x10, nodes);
        put(&mut b, 0x24, 0x2f0);
        put(&mut b, 0x2c, 0x200);
        put(&mut b, 0x34, 0x200);
        for i in 0..nodes as usize {
            put(&mut b, 0x74 + 0x3c * i + 0x14, 0x200);
        }
        b
    }

    fn ask(fs: &mut Files, p: &str) -> Json {
        let b: Vec<u8> = fs.read_zs(p).unwrap();
        of(p, &b)
    }

    fn blue(_: usize, _: usize) -> [u8; 4] {
        [0, 0, 255, 255]
    }

    #[test]
    fn feat_a_byml_file_shows_as_a_json_tree() {
        let n: Node = map(vec![("Hp", Node::I32(4)), ("Rows", Node::Arr(vec![map(vec![("Id", Node::Str("a".into()))])]))]);
        let b: Vec<u8> = Byml { root: n, version: 7, big: false }.write().unwrap();
        let p: Json = of("Actor/x.engine__actor__ActorParam.bgyml", &b);
        assert_eq!((kind(&p), get(&p, "truncated")), ("byml", &Json::Bool(false)));
        let want: Json = Json::Obj(vec![("Hp".into(), Json::Int(4)), ("Rows".into(), Json::Arr(vec![Json::Obj(vec![("Id".into(), Json::from("a"))])]))]);
        assert_eq!(get(&p, "root"), &want);
        assert_eq!(kind(&of("Banc/a.bcett.byml.zs", &b)), "byml");
    }

    #[test]
    fn feat_a_byml_too_big_for_json_sends_its_top_two_levels() {
        let n: Node = map(vec![("Data", map(vec![("Bool", Node::Arr((0..3000).map(|i| map(vec![("Name", Node::Str(format!("{i:01000}")))])).collect()))]))]);
        let b: Vec<u8> = Byml { root: n, version: 7, big: false }.write().unwrap();
        let p: Json = of("GameData/List.byml", &b);
        assert_eq!(get(&p, "truncated"), &Json::Bool(true));
        assert_eq!(get(&p, "root"), &Json::Obj(vec![("Data".into(), Json::Obj(vec![("Bool".into(), Json::from("..."))]))]));
        assert!(get(&p, "root").to_string().len() < 100);
    }

    #[test]
    fn feat_a_broken_byml_falls_back_to_hex_with_the_codec_error() {
        let mut b: Vec<u8> = Byml { root: map(vec![("A", Node::I32(1))]), version: 7, big: false }.write().unwrap();
        let at: usize = u32::from_le_bytes([b[12], b[13], b[14], b[15]]) as usize;
        b[at + 7] = 0x29;
        let p: Json = of("x.byml", &b);
        assert_eq!(kind(&p), "hex");
        assert_eq!(get(&p, "note").as_str(), Some("byml: unsupported node type 0x29"));
        assert!(get(&p, "bytes").as_str().unwrap().starts_with("5942"));
    }

    #[test]
    fn feat_an_archive_lists_its_members_with_sizes() {
        let b: Vec<u8> = sarc::write(&[sarc::Entry { name: "A/b.bgyml".into(), data: vec![1, 2, 3] }, sarc::Entry { name: "c.ainb".into(), data: vec![] }]).unwrap();
        let p: Json = of("Pack/Actor/X.pack.zs", &b);
        let rows: Vec<(&str, i64)> = get(&p, "members").as_arr().unwrap().iter().map(|r| (get(r, "name").as_str().unwrap(), get(r, "size").as_i64().unwrap())).collect();
        assert_eq!((kind(&p), rows), ("sarc", vec![("c.ainb", 0), ("A/b.bgyml", 3)]));
    }

    #[test]
    fn feat_a_text_file_lists_labels_and_text_with_tags_in_braces() {
        let toks: Vec<Tok> = vec![Tok::Text("Hi ".into()), Tok::Code { grp: 0, kind: 3, args: vec![0xff] }, Tok::Text("you".into())];
        let lbl: Vec<Vec<Label>> = vec![vec![Label { name: "B".into(), idx: 1 }, Label { name: "A".into(), idx: 0 }]];
        let m: Msbt = Msbt { be: false, unk_a: [0, 0], enc: 0, ver: 3, unk_b: [0, 0], pad: [0; 10], secs: vec![Sec::Lbl(lbl), Sec::Txt(vec![b"plain".to_vec(), msbt::encode(&toks, false).unwrap()])] };
        let p: Json = of("EventFlowMsg/Npc.msbt", &m.write().unwrap());
        let rows: Vec<(&str, &str)> = get(&p, "labels").as_arr().unwrap().iter().map(|r| (get(r, "label").as_str().unwrap(), get(r, "text").as_str().unwrap())).collect();
        assert_eq!((kind(&p), rows), ("msbt", vec![("A", "plain"), ("B", "Hi {0.3:ff}you")]));
    }

    #[test]
    fn feat_a_texture_file_shows_its_first_picture_as_png() {
        let b: Vec<u8> = build(&[Fake { name: "First", fmt: bntx::ASTC_4X4_UNORM, w: 8, h: 4, layout: 0, comp: [2, 3, 4, 5], rgba: blue }, Fake { name: "Second", fmt: bntx::ASTC_4X4_UNORM, w: 4, h: 4, layout: 0, comp: [2, 3, 4, 5], rgba: blue }]);
        let p: Json = of("UI/Tex/x.bntx.zs", &b);
        assert_eq!((kind(&p), get(&p, "name").as_str(), get(&p, "w").as_i64(), get(&p, "h").as_i64()), ("image", Some("First"), Some(8), Some(4)));
        assert!(get(&p, "png").as_str().unwrap().starts_with("iVBORw0KGgo"));
    }

    #[test]
    fn feat_an_ai_graph_shows_its_node_count() {
        assert_eq!(of("AI/x.module.ainb", &ainb(2)), Json::obj().with("kind", "graph".into()).with("nodes", Json::Int(2)));
    }

    #[test]
    fn feat_an_event_flow_shows_its_flow_entry_and_node_counts() {
        let ev = |n: &str| Event { name: n.into(), kind: Kind::Join { next: 0xFFFF } };
        let en = |n: &str| Entry { name: n.into(), subs: vec![], vars: vec![], main: 0, pad: 0 };
        let f: Flow = Flow { name: "F".into(), actors: vec![], events: vec![ev("E0"), ev("E1"), ev("E2")], entries: vec![en("A"), en("B")] };
        let b: Vec<u8> = Bf { ver: [0, 4, 0, 0], bom: 0xFEFF, shift: 3, pad: 0, name: "F".into(), flows: vec![f], tls: vec![] }.write().unwrap();
        let p: Json = of("Event/EventFlow/F.bfevfl.zs", &b);
        assert_eq!((kind(&p), get(&p, "flows").as_i64(), get(&p, "entries").as_i64(), get(&p, "nodes").as_i64()), ("graph", Some(1), Some(2), Some(3)));
    }

    #[test]
    fn feat_other_files_show_their_first_256_bytes_as_hex() {
        let b: Vec<u8> = (0..300u32).map(|i| i as u8).collect();
        let p: Json = of("Phive/Shape/Dcc/x.phsh.zs", &b);
        assert_eq!((kind(&p), get(&p, "note")), ("hex", &Json::Null));
        let s: &str = get(&p, "bytes").as_str().unwrap();
        assert_eq!((s.len(), &s[..6], &s[510..]), (512, "000102", "ff"));
        assert_eq!(get(&of("x.ainb", b"junk"), "note").as_str(), Some("format: not an ainb 0x408"));
    }

    #[test]
    fn feat_the_real_game_gets_a_preview_of_each_kind() {
        let Some(root): Option<PB> = game() else {
            println!("SKIPPED: OOTRR_ROMFS is not set");
            return;
        };
        let mut fs: Files = Files::folder(&root).unwrap();
        let g: Json = ask(&mut fs, "GameData/GameDataList.Product.110.byml.zs");
        assert_eq!((kind(&g), get(&g, "truncated")), ("byml", &Json::Bool(true)));
        let t: Json = ask(&mut fs, "Mals/USen.Product.110.sarc.zs");
        let ms: &[Json] = get(&t, "members").as_arr().unwrap();
        assert_eq!((kind(&t), ms.len()), ("sarc", 540));
        let name: &str = get(&ms[0], "name").as_str().unwrap();
        let es: Vec<sarc::Entry> = sarc::parse(&fs.read_zs("Mals/USen.Product.110.sarc.zs").unwrap()).unwrap();
        let m: Json = of(name, &sarc::get(&es, name).unwrap().data);
        println!("{name}: {} labels", get(&m, "labels").as_arr().unwrap().len());
        assert_eq!(kind(&m), "msbt");
        let i: Json = ask(&mut fs, "UI/Tex/Icon/Animal_Fish_Bass.bntx.zs");
        assert_eq!(kind(&i), "image", "{:?}", i.get("note"));
        let dcc: String = fs.list("Phive/Shape/Dcc").unwrap().into_iter().next().unwrap();
        let d: Json = ask(&mut fs, &dcc);
        assert_eq!((kind(&d), get(&d, "note")), ("hex", &Json::Null));
    }
}
