use std::collections::HashMap as Map;
use std::path::Path as P;

use crate::ainb::Ainb;
use crate::romfs::Romfs as Rf;
use crate::sarc::{self, Entry};

pub struct Game {
    rf: Rf,
    packs: Map<String, Vec<Entry>>,
}

pub fn open() -> Option<Game> {
    let Ok(root) = std::env::var("OOTRR_ROMFS") else {
        eprintln!("OOTRR_ROMFS is not set: this game-file test is skipped");
        return None;
    };
    Some(Game { rf: Rf::open(P::new(&root)).unwrap(), packs: Map::new() })
}

impl Game {
    pub fn graph(&mut self, pack: &str, graph: &str) -> Ainb {
        if !self.packs.contains_key(pack) {
            let raw: Vec<u8> = self.rf.read_zs(&format!("Pack/{pack}.pack.zs")).unwrap();
            self.packs.insert(pack.to_string(), sarc::parse(&raw).unwrap());
        }
        let e: &Entry = self.packs[pack].iter().find(|e| e.name == graph).unwrap_or_else(|| panic!("{graph} is not in {pack}"));
        Ainb::parse(&e.data).unwrap()
    }

    pub fn asb(&mut self, enemy: &str) -> Vec<u8> {
        self.rf.read_zs(&format!("AS/{enemy}.root.asb.zs")).unwrap()
    }
}
