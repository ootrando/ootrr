use super::tab::{INSZ, OUTSZ, PSZ, VALSZ};
use super::Ainb;
use crate::error::{Error, Res};

#[derive(Clone, Debug, PartialEq)]
pub struct Input {
    pub name: u32,
    pub src: i16,
    pub plug: i16,
    pub flags: u32,
    pub val: Vec<u8>,
}

fn rd32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn rd16(b: &[u8], o: usize) -> i16 {
    i16::from_le_bytes([b[o], b[o + 1]])
}

impl Ainb {
    pub fn s(&self, o: u32) -> &str {
        self.pool.get(o).unwrap_or("?")
    }

    pub fn el_type(&self, i: usize) -> u16 {
        u16::from_le_bytes([self.els[i][0], self.els[i][1]])
    }

    pub fn el_name(&self, i: usize) -> &str {
        self.s(rd32(&self.els[i], 8))
    }

    pub fn el_hash(&self, i: usize) -> u32 {
        rd32(&self.els[i], 0xc)
    }

    pub fn find_els(&self, name: &str) -> Vec<usize> {
        (0..self.els.len()).filter(|&i| self.el_type(i) == 0 && self.el_name(i) == name).collect()
    }

    pub fn input_ids(&self, i: usize, k: usize) -> Vec<usize> {
        let b: usize = self.params[i].ioe[k][0] as usize;
        let n: usize = self.params[i].ioe[k][1] as usize;
        (b..b + n).collect()
    }

    pub fn output_ids(&self, i: usize, k: usize) -> Vec<usize> {
        let b: usize = self.params[i].ioe[k][2] as usize;
        let n: usize = self.params[i].ioe[k][3] as usize;
        (b..b + n).collect()
    }

    pub fn out_name(&self, k: usize, g: usize) -> Option<&str> {
        let e: &[u8] = self.outs[k].get(g * OUTSZ[k]..(g + 1) * OUTSZ[k])?;
        Some(self.s(rd32(e, 0) & 0x3fff_ffff))
    }

    pub fn input(&self, k: usize, g: usize) -> Option<Input> {
        let e: &[u8] = self.ins[k].get(g * INSZ[k]..(g + 1) * INSZ[k])?;
        if k == 5 {
            return Some(Input { name: rd32(e, 0), src: rd16(e, 8), plug: rd16(e, 10), flags: rd32(e, 12), val: Vec::new() });
        }
        Some(Input { name: rd32(e, 0), src: rd16(e, 4), plug: rd16(e, 6), flags: rd32(e, 8), val: e[12..12 + VALSZ[k]].to_vec() })
    }

    pub fn find_in(&self, i: usize, k: usize, name: &str) -> Option<usize> {
        self.input_ids(i, k).into_iter().find(|&g| self.input(k, g).is_some_and(|x| self.s(x.name) == name))
    }

    pub fn in_key(&self, i: usize, k: usize, name: &str) -> Option<u32> {
        let x: Input = self.input(k, self.find_in(i, k, name)?)?;
        (x.src == -1 && x.flags & !0xffff == super::build::LINKED).then_some(x.flags & 0xffff)
    }

    pub fn s32_key_name(&self, key: u32) -> Option<&str> {
        let head: &[u8] = self.bb.get(8..12)?;
        let n: u32 = u32::from(u16::from_le_bytes([head[0], head[1]]));
        let first: u32 = u32::from(u16::from_le_bytes([head[2], head[3]]));
        if key >= n {
            return None;
        }
        let o: usize = 0x38 + 8 * (first + key) as usize;
        Some(self.s(rd32(self.bb.get(o..o + 4)?, 0) & 0x3f_ffff))
    }

    pub fn in_s32(&self, i: usize, name: &str) -> Option<i32> {
        let x: Input = self.input(0, self.find_in(i, 0, name)?)?;
        Some(i32::from_le_bytes([x.val[0], x.val[1], x.val[2], x.val[3]]))
    }

    pub fn in_str(&self, i: usize, name: &str) -> Option<&str> {
        let x: Input = self.input(3, self.find_in(i, 3, name)?)?;
        Some(self.s(rd32(&x.val, 0)))
    }

    pub fn set_in_name(&mut self, k: usize, g: usize, name: &str) -> Res<()> {
        if k >= 6 {
            return Err(Error::Format("ainb: bad input kind"));
        }
        let o: usize = g * INSZ[k];
        if o + INSZ[k] > self.ins[k].len() {
            return Err(Error::Format("ainb: input out of range"));
        }
        let s: u32 = self.pool.add(name);
        self.ins[k][o..o + 4].copy_from_slice(&s.to_le_bytes());
        Ok(())
    }

    pub fn set_out_name(&mut self, k: usize, g: usize, name: &str) -> Res<()> {
        if k >= 6 {
            return Err(Error::Format("ainb: bad output kind"));
        }
        let o: usize = g * OUTSZ[k];
        if o + OUTSZ[k] > self.outs[k].len() {
            return Err(Error::Format("ainb: output out of range"));
        }
        let flags: u32 = rd32(&self.outs[k], o) & !0x3fff_ffff;
        let s: u32 = self.pool.add(name);
        self.outs[k][o..o + 4].copy_from_slice(&(s | flags).to_le_bytes());
        Ok(())
    }

    pub fn set_in_val(&mut self, k: usize, g: usize, v: &[u8]) -> Res<()> {
        if k >= 5 || v.len() != VALSZ[k] {
            return Err(Error::Format("ainb: bad input value"));
        }
        let o: usize = g * INSZ[k] + 12;
        let d: &mut [u8] = self.ins[k].get_mut(o..o + v.len()).ok_or(Error::Format("ainb: input out of range"))?;
        d.copy_from_slice(v);
        Ok(())
    }

    pub fn set_in_flags(&mut self, k: usize, g: usize, flags: u32) -> Res<()> {
        if k >= 5 {
            return Err(Error::Format("ainb: bad input kind"));
        }
        let o: usize = g * INSZ[k] + 8;
        let d: &mut [u8] = self.ins[k].get_mut(o..o + 4).ok_or(Error::Format("ainb: input out of range"))?;
        d.copy_from_slice(&flags.to_le_bytes());
        Ok(())
    }

    pub fn set_in_link(&mut self, k: usize, g: usize, src: i16, plug: i16) -> Res<()> {
        if k >= 5 {
            return Err(Error::Format("ainb: bad input kind"));
        }
        let o: usize = g * INSZ[k] + 4;
        let d: &mut [u8] = self.ins[k].get_mut(o..o + 4).ok_or(Error::Format("ainb: input out of range"))?;
        d[0..2].copy_from_slice(&src.to_le_bytes());
        d[2..4].copy_from_slice(&plug.to_le_bytes());
        Ok(())
    }

    pub fn prop_name(&self, k: usize, g: usize) -> Option<&str> {
        let e: &[u8] = self.props[k].get(g * PSZ[k]..(g + 1) * PSZ[k])?;
        Some(self.s(rd32(e, 0)))
    }

    pub fn cmd_root(&self, name: &str) -> Option<usize> {
        let mut o: usize = 0;
        while o + 0x18 <= self.cmds.len() {
            if self.s(rd32(&self.cmds, o)) == name {
                let i: usize = rd32(&self.cmds, o + 0x14) as usize;
                return (i < self.els.len()).then_some(i);
            }
            o += 0x18;
        }
        None
    }
}
