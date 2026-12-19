use std::fs;
use std::path::{Path as P, PathBuf as PB};

use ootrr_cosmetics::title_logo;
use ootrr_game::tex::astc::encode::{self, Shape};
use ootrr_game::tex::astc::recolor::Tables;
use ootrr_game::tex::image::Img;
use ootrr_game::tex::{bntx, swizzle};

use crate::error::{Error as E, Res};
use crate::flair::buil::{self, NullPaneSpec as Nps, PictureSpec as Pic, TextBoxSpec as Tbs, VisAnimSpec as Vas};
use crate::flair::layout::{Layout, Place, Screen};
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::staging::Out;

pub const BLARC_PATH: &str = "UI/Layout2Archive/Common.Product.100.Nin_Ounce_NVN2.blarc.zs";
pub const BNTX_PATH: &str = "UI/Layout2Archive/Common.Product.100.Nin_Ounce_NVN2.bntx.zs";
pub const BUIL_NAME: &str = "PaItemBtn_00.buil";
pub const PLAYER_STATUS_BUIL: &str = "PlayerStatus_00.buil";
pub const MENU_OVERLAY_BUIL: &str = "MenuOverlay_00.buil";
pub const GAME_OVER_BUIL: &str = "GameOver_00.buil";
pub const STAFF_ROLL_END_BUIL: &str = "StaffRollEnd_00.buil";
pub const TEX_NAME: &str = "SelectItemBase_00";

pub const NUM_PANE: (&str, u64) = ("T_Num_00", 0xc458783355f6daf2);
pub const TOTAL_PANE: (&str, u64) = ("T_Total_00", 0x65e5ab7ff2b66ba9);
pub const NAME_PANE: (&str, u64) = ("T_Name_00", 0x8832325e367d40f0);
pub const TIME_PANE: (&str, u64) = ("T_Time_00", 0x0022f8494175e976);
const ICON_PANES: [(&str, u64); 3] = [("P_Icon_01", 0x196ea1ef5d79f285), ("P_Icon_02", 0x8d3de810f8012958), ("P_Icon_03", 0x19d88e38dc27e643)];
pub const NUMBER_PANES: [(&str, u64); 3] = [NUM_PANE, TOTAL_PANE, NAME_PANE];
pub const HUD_GROUP_PANE: (&str, u64) = ("N_InOut_00", 0x9794f522c0e1971b);
const HUD_MAGIC_PANE: (&str, u64) = ("N_Pos_00", 0x0de1fda983bcd164);
pub const HUD_TOGGLE_ANIM: (&str, u64) = ("IsTitleMenu", 0x5beed1ac1a2d0c54);
pub const HUD_OWN_ANIM: (&str, u64) = ("IsVisibleInfo", 0x899e2ddeab88689e);
const HUD_OWN_PANE: &str = "N_ScaleL_00";
pub const HUD_TOGGLE_TEMPLATE: &str = "IsSubItemVisible";
pub const HUD_SHOWN_FRAME: f32 = 1.0;
pub const HUD_HIDDEN_FRAME: f32 = 0.0;

const EXPECTED_BUIL_COPIES: usize = 4;
const SLOT_UV_U1: f32 = 2.0 / 3.0;

const SLOT_PANES: [&str; 2] = ["P_HUDBg_00", "P_ShortcutBg_01"];

#[derive(Clone, Copy)]
struct Host<'a> {
    icon: &'a str,
    text: &'a str,
    parent: u32,
    ancestors: &'a [usize],
    time_text: &'a str,
}

const NUM_FONT: &str = "Number";
const NUM_TEXT: &str = "*";
const LIVE_TIME_TEXT: &str = "@T_Time_00";
const ICON_COLOR_MODE: u32 = 0x001c4bb1;

const PLAYER_STATUS_ALL: u32 = 2;
const PLAYER_STATUS_GROUP: Nps = Nps {
    template: "N_All_00",
    name: HUD_GROUP_PANE.0,
    hash: HUD_GROUP_PANE.1,
    parent: PLAYER_STATUS_ALL,
    ancestors: &[0, 2],
    pos: (0.0, -30.0),
};

const HEARTS_MOVE: (&str, &str) = ("HeartPos", "N_HeartPos_00");
const MAGIC_MOVE: (&str, &str) = ("IsMpGauge", "N_MpGauge_00");
const MAGIC_POS: (f32, f32) = (0.0, 60.0);
const STILL_POS: (f32, f32) = (0.0, -2.0);

const ICON_CUT: usize = 52;

const MENU_OVERLAY_HOST: Host = Host { icon: "P_Icon_00", text: "T_Slash_00", parent: 0, ancestors: &[0], time_text: NUM_TEXT };
const GAME_OVER_HOST: Host = Host { icon: "P_CaptureBG_00", text: "T_Text_00", parent: 9, ancestors: &[0, 9], time_text: NUM_TEXT };
const STAFF_ROLL_END_HOST: Host = Host { icon: "P_Fade_00", text: "T_SubTitle_00", parent: 1, ancestors: &[0, 1], time_text: NUM_TEXT };

const COMP_GRAY: [u8; 4] = [2, 2, 2, 5];
const COMP_RGBA: [u8; 4] = [2, 3, 4, 5];

const TEX_SIDE: usize = 253;
const ICON_SRC: usize = 64;
const ICON_SIZE: usize = 36;
const ICON_ROWS: [usize; 3] = [62, 126, 190];
const BADGE_X: usize = 264;

const fn virt_canvas_w(w: usize) -> usize {
    (w * 3).div_ceil(2)
}

const DICE_RGBA: &[u8] = include_bytes!("assets/dice.rgba");
const FLAME_RGBA: &[u8] = include_bytes!("assets/flame.rgba");
pub const SKULL_RGBA: &[u8] = include_bytes!("assets/skull.rgba");

fn read_u16(b: &[u8], off: usize) -> Res<u16> {
    let s: &[u8] = b.get(off..off + 2).ok_or(E::Format("flair hud: buffer too short for u16"))?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

fn read_u32(b: &[u8], off: usize) -> Res<u32> {
    let s: &[u8] = b.get(off..off + 4).ok_or(E::Format("flair hud: buffer too short for u32"))?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_u64(b: &[u8], off: usize) -> Res<u64> {
    let s: &[u8] = b.get(off..off + 8).ok_or(E::Format("flair hud: buffer too short for u64"))?;
    Ok(u64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
}

pub fn patch_buil(raw: &[u8]) -> Res<Vec<u8>> {
    let mut out: Vec<u8> = raw.to_vec();
    for pane in SLOT_PANES {
        buil::set_picture_uv_u1(&mut out, pane, 1.0, SLOT_UV_U1)?;
    }
    Ok(out)
}

fn add_screen(raw: &[u8], h: &Host, s: &Screen) -> Res<Vec<u8>> {
    let side: f32 = ICON_CUT as f32;
    let (w, h_px): (f32, f32) = (virt_canvas_w(TEX_SIDE) as f32, TEX_SIDE as f32);
    let half: f32 = side / 2.0;
    let mut out: Vec<u8> = raw.to_vec();
    for (((name, hash), cy), at) in ICON_PANES.into_iter().zip(ICON_ROWS).zip(s.icons) {
        let Some(p): Option<Place> = at else { continue };
        let shown: f32 = p.size * side / ICON_SIZE as f32;
        let spec: Pic = Pic {
            template: h.icon,
            name,
            hash,
            parent: h.parent,
            ancestors: h.ancestors,
            pos: (p.x + p.size / 2.0, p.y),
            wh: (shown, shown),
            tex: TEX_NAME,
            uv_scale: (side / w, side / h_px),
            uv_offset: (((BADGE_X + ICON_SIZE / 2) as f32 - half) / w, (cy as f32 - half) / h_px),
            color_mode: ICON_COLOR_MODE,
        };
        out = buil::append_picture(&out, &spec)?;
    }
    let numbers: Vec<((&str, u64), Option<Place>, f32, f32, &str)> =
        NUMBER_PANES.into_iter().zip(s.numbers).map(|(pane, at)| (pane, at, 96.0, 1.7, NUM_TEXT)).collect();
    for ((name, hash), at, least_w, wide, text) in numbers.into_iter().chain([(TIME_PANE, s.play_time, 0.0, 3.0, h.time_text)]) {
        let Some(p): Option<Place> = at else { continue };
        let spec: Tbs = Tbs {
            template: h.text,
            name,
            hash,
            parent: h.parent,
            ancestors: h.ancestors,
            pos: (p.x, p.y),
            wh: (f32::max(least_w, wide * p.size), f32::max(64.0, 1.1 * p.size)),
            font: Some(NUM_FONT),
            font_size: Some((p.size, p.size)),
            scale: Some((1.0, 1.0)),
            text: Some(text),
            alpha: None,
            left: true,
        };
        out = buil::append_textbox(&out, &spec)?;
    }
    Ok(out)
}

fn patch_player_status_buil(raw: &[u8], l: &Layout) -> Res<Vec<u8>> {
    let group: usize = buil::pane_names(raw)?.len();
    let (group_pos, magic_pos): ((f32, f32), (f32, f32)) = if l.follow { (PLAYER_STATUS_GROUP.pos, MAGIC_POS) } else { (STILL_POS, (0.0, 0.0)) };
    let grouped: Vec<u8> = buil::append_null_pane(raw, &Nps { pos: group_pos, ..PLAYER_STATUS_GROUP })?;
    let parent: u32 = u32::try_from(group).map_err(|_| E::Format("flair hud: group pane index overflow"))?;
    let magic: Nps = Nps {
        template: PLAYER_STATUS_GROUP.template,
        name: HUD_MAGIC_PANE.0,
        hash: HUD_MAGIC_PANE.1,
        parent,
        ancestors: &[0, PLAYER_STATUS_ALL as usize, group],
        pos: magic_pos,
    };
    let with_magic: Vec<u8> = buil::append_null_pane(&grouped, &magic)?;
    let ancestors: [usize; 4] = [0, PLAYER_STATUS_ALL as usize, group, group + 1];
    let host: Host = Host { icon: "P_SubItemBg_00", text: "T_ShortCut_00", parent: parent + 1, ancestors: &ancestors, time_text: LIVE_TIME_TEXT };
    let mut out: Vec<u8> = add_screen(&with_magic, &host, &l.play)?;
    if l.follow {
        for ((anim, like), pane) in [(HEARTS_MOVE, group), (MAGIC_MOVE, group + 1)] {
            out = buil::append_anim_target(&out, anim, like, buil::MOVE_Y_TARGET, pane)?;
        }
    }
    let own: usize = buil::pane_view(raw, HUD_OWN_PANE)?.idx;
    for ((name, hash), pane_idx) in [(HUD_OWN_ANIM, own), (HUD_TOGGLE_ANIM, group)] {
        out = buil::append_visibility_anim(&out, &Vas { template: HUD_TOGGLE_TEMPLATE, name, hash, pane_idx })?;
    }
    Ok(out)
}

const PATCHED_BUILS: [&str; 5] = [BUIL_NAME, PLAYER_STATUS_BUIL, MENU_OVERLAY_BUIL, GAME_OVER_BUIL, STAFF_ROLL_END_BUIL];

fn patch_blarc(raw: &[u8], l: &Layout) -> Res<Vec<u8>> {
    if raw.get(6..8) != Some([0xff, 0xfe].as_slice()) {
        return Err(E::Format("flair hud: Common.blarc is not little-endian SARC"));
    }
    let key: u32 = buil::sarc_hash_key(raw)?;
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let mut counts: [usize; 5] = [0; 5];
    for e in es.iter_mut() {
        let (slot, updated): (usize, Vec<u8>) = match e.name.as_str() {
            BUIL_NAME => (0, patch_buil(&e.data)?),
            PLAYER_STATUS_BUIL => (1, patch_player_status_buil(&e.data, l)?),
            MENU_OVERLAY_BUIL => (2, add_screen(&e.data, &MENU_OVERLAY_HOST, &l.pause)?),
            GAME_OVER_BUIL => (3, add_screen(&e.data, &GAME_OVER_HOST, &l.game_over)?),
            STAFF_ROLL_END_BUIL => (4, add_screen(&e.data, &STAFF_ROLL_END_HOST, &l.the_end)?),
            _ => continue,
        };
        e.data = updated;
        counts[slot] += 1;
    }
    for (name, count) in PATCHED_BUILS.into_iter().zip(counts) {
        if count != EXPECTED_BUIL_COPIES {
            return Err(E::Msg(format!("flair hud: expected {EXPECTED_BUIL_COPIES} copies of {name}, found {count}")));
        }
    }
    buil::write_sarc_aligned(&es, key, 16, 16)
}

pub(crate) fn stage_blarc(rf: &mut Romfs, work: &P, outs: &mut Vec<Out>, l: &Layout) -> Res<()> {
    crate::flair::edit_zs(rf, work, outs, BLARC_PATH, |raw: &[u8]| patch_blarc(raw, l))
}

fn blend_over(dst: [u8; 4], src: [u8; 4]) -> [u8; 4] {
    let sa: u32 = src[3] as u32;
    if sa == 0 {
        return dst;
    }
    if sa == 255 || dst[3] == 0 {
        return src;
    }
    let da: u32 = dst[3] as u32;
    let inv: u32 = 255 - sa;
    let oa: u32 = sa + (da * inv + 127) / 255;
    if oa == 0 {
        return [0, 0, 0, 0];
    }
    let mut out: [u8; 4] = [0, 0, 0, oa.min(255) as u8];
    for c in 0..3 {
        let num: u32 = src[c] as u32 * sa * 255 + dst[c] as u32 * da * inv;
        out[c] = ((num + oa * 127) / (oa * 255)).min(255) as u8;
    }
    out
}

fn resample_horiz(src: &Img, dst: &mut Img, dst_x0: usize, dst_w: usize) {
    let scale: f32 = src.w as f32 / dst_w as f32;
    for y in 0..dst.h.min(src.h) {
        for dx in 0..dst_w {
            let x0: f32 = dx as f32 * scale;
            let x1: f32 = (dx + 1) as f32 * scale;
            let s0: usize = x0.floor() as usize;
            let s1: usize = (x1.ceil() as usize).min(src.w);
            let mut r: f32 = 0.0;
            let mut g: f32 = 0.0;
            let mut b: f32 = 0.0;
            let mut a: f32 = 0.0;
            let mut wsum: f32 = 0.0;
            for sx in s0..s1 {
                let lo: f32 = x0.max(sx as f32);
                let hi: f32 = x1.min((sx + 1) as f32);
                let w: f32 = (hi - lo).max(0.0);
                if w == 0.0 {
                    continue;
                }
                let p: [u8; 4] = src.at(sx, y);
                let pa: f32 = p[3] as f32 / 255.0;
                r += p[0] as f32 * pa * w;
                g += p[1] as f32 * pa * w;
                b += p[2] as f32 * pa * w;
                a += pa * w;
                wsum += w;
            }
            if wsum <= 0.0 || a <= 0.0001 {
                dst.put(dst_x0 + dx, y, [0, 0, 0, 0]);
            } else {
                let oa: u8 = ((a / wsum) * 255.0).round().clamp(0.0, 255.0) as u8;
                let or: u8 = (r / a).round().clamp(0.0, 255.0) as u8;
                let og: u8 = (g / a).round().clamp(0.0, 255.0) as u8;
                let ob: u8 = (b / a).round().clamp(0.0, 255.0) as u8;
                dst.put(dst_x0 + dx, y, [or, og, ob, oa]);
            }
        }
    }
}

fn blit_rgba(dst: &mut Img, rgba: &[u8], src_w: usize, src_h: usize, x0: usize, y0: usize, dst_w: usize, dst_h: usize) {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return;
    }
    let scale_x: f32 = src_w as f32 / dst_w as f32;
    let scale_y: f32 = src_h as f32 / dst_h as f32;
    for dy in 0..dst_h {
        if y0 + dy >= dst.h {
            continue;
        }
        let sy0: f32 = dy as f32 * scale_y;
        let sy1: f32 = (dy + 1) as f32 * scale_y;
        let iy0: usize = sy0.floor() as usize;
        let iy1: usize = (sy1.ceil() as usize).min(src_h);
        for dx in 0..dst_w {
            if x0 + dx >= dst.w {
                continue;
            }
            let sx0: f32 = dx as f32 * scale_x;
            let sx1: f32 = (dx + 1) as f32 * scale_x;
            let ix0: usize = sx0.floor() as usize;
            let ix1: usize = (sx1.ceil() as usize).min(src_w);
            let mut r: f32 = 0.0;
            let mut g: f32 = 0.0;
            let mut b: f32 = 0.0;
            let mut a: f32 = 0.0;
            let mut wsum: f32 = 0.0;
            for sy in iy0..iy1 {
                let wy: f32 = (sy1.min((sy + 1) as f32) - sy0.max(sy as f32)).max(0.0);
                for sx in ix0..ix1 {
                    let wx: f32 = (sx1.min((sx + 1) as f32) - sx0.max(sx as f32)).max(0.0);
                    let w: f32 = wx * wy;
                    if w <= 0.0 {
                        continue;
                    }
                    let idx: usize = (sy * src_w + sx) * 4;
                    let pa: f32 = rgba[idx + 3] as f32 / 255.0;
                    r += rgba[idx] as f32 * pa * w;
                    g += rgba[idx + 1] as f32 * pa * w;
                    b += rgba[idx + 2] as f32 * pa * w;
                    a += pa * w;
                    wsum += w;
                }
            }
            if wsum > 0.0 && a > 0.001 {
                let px: [u8; 4] = [
                    (r / a).round().clamp(0.0, 255.0) as u8,
                    (g / a).round().clamp(0.0, 255.0) as u8,
                    (b / a).round().clamp(0.0, 255.0) as u8,
                    ((a / wsum) * 255.0).round().clamp(0.0, 255.0) as u8,
                ];
                let cur: [u8; 4] = dst.at(x0 + dx, y0 + dy);
                dst.put(x0 + dx, y0 + dy, blend_over(cur, px));
            }
        }
    }
}

fn gray_slot(src: &Img) -> Img {
    let mut out: Img = Img::new(src.w, src.h);
    for y in 0..src.h {
        for x in 0..src.w {
            let p: [u8; 4] = src.at(x, y);
            if p[3] != 0 {
                out.put(x, y, [p[0], p[0], p[0], p[3]]);
            }
        }
    }
    out
}

fn draw_icon(dst: &mut Img, icon: &[u8], x0: usize, cy: usize, size: usize) {
    blit_rgba(dst, icon, ICON_SRC, ICON_SRC, x0, cy.saturating_sub(size / 2), size, size);
}

pub fn compose_virtual(vanilla: &Img) -> Img {
    let virt_w: usize = virt_canvas_w(vanilla.w);
    let slot: Img = gray_slot(vanilla);
    let mut virt: Img = Img::new(virt_w, vanilla.h);
    for y in 0..vanilla.h {
        for x in 0..vanilla.w {
            virt.put(x, y, slot.at(x, y));
        }
    }
    let bx: usize = BADGE_X.min(virt_w.saturating_sub(1));
    for (icon, cy) in [DICE_RGBA, FLAME_RGBA, SKULL_RGBA].into_iter().zip(ICON_ROWS) {
        draw_icon(&mut virt, icon, bx, cy, ICON_SIZE);
    }
    virt
}

pub fn compose_canvas(vanilla: &Img) -> Img {
    let virt: Img = compose_virtual(vanilla);
    let mut out: Img = Img::new(vanilla.w, vanilla.h);
    resample_horiz(&virt, &mut out, 0, vanilla.w);
    out
}

fn find_brti_off(raw: &[u8], name: &str) -> Res<usize> {
    if raw.len() < 0x40 || &raw[..4] != b"BNTX" {
        return Err(E::Format("flair hud: bad BNTX header"));
    }
    let n: usize = read_u32(raw, 0x24)? as usize;
    let arr: usize = usize::try_from(read_u64(raw, 0x28)?).map_err(|_| E::Format("flair hud: BNTX array pointer overflow"))?;
    for i in 0..n {
        let o: usize = usize::try_from(read_u64(raw, arr + i * 8)?).map_err(|_| E::Format("flair hud: BRTI pointer overflow"))?;
        let np: usize = usize::try_from(read_u64(raw, o + 0x60)?).map_err(|_| E::Format("flair hud: BRTI name pointer overflow"))?;
        let nlen: usize = read_u16(raw, np)? as usize;
        let nb: &[u8] = raw.get(np + 2..np + 2 + nlen).ok_or(E::Format("flair hud: BRTI name out of bounds"))?;
        if nb == name.as_bytes() {
            return Ok(o);
        }
    }
    Err(E::Msg(format!("flair hud: {name} BRTI missing from Common.bntx")))
}

fn encode_block(img: &Img, bx: usize, by: usize, srgb: bool, shape: &Shape, tb: &Tables) -> [u8; 16] {
    let mut want: [[u8; 4]; 16] = [[0; 4]; 16];
    let mut all_clear: bool = true;
    for dy in 0..4 {
        let y: usize = (by * 4 + dy).min(img.h - 1);
        for dx in 0..4 {
            let x: usize = (bx * 4 + dx).min(img.w - 1);
            let p: [u8; 4] = img.at(x, y);
            if p[3] != 0 {
                all_clear = false;
            }
            want[dy * 4 + dx] = p;
        }
    }
    if all_clear {
        return encode::solid([0, 0, 0, 0]);
    }
    let first: [u8; 4] = want[0];
    if want.iter().all(|p| *p == first) {
        return encode::solid(first);
    }
    let seed: [u8; 16] = encode::solid(first);
    encode::encode(&want, &seed, &seed, srgb, shape, tb)
}

pub fn patch_bntx_raw(raw: &mut [u8]) -> Res<()> {
    let ts: Vec<bntx::Tex> = bntx::parse(raw)?;
    let tex: bntx::Tex = bntx::find(&ts, TEX_NAME).ok_or(E::Format("flair hud: SelectItemBase_00 missing from Common.bntx"))?.clone();
    if tex.fmt != bntx::ASTC_4X4_UNORM && tex.fmt != bntx::ASTC_4X4_SRGB {
        return Err(E::Format("flair hud: SelectItemBase_00 is not ASTC 4x4"));
    }
    let brti: usize = find_brti_off(raw, TEX_NAME)?;
    let comp_slice: &[u8] = raw.get(brti + 0x58..brti + 0x5c).ok_or(E::Format("flair hud: BRTI comp out of bounds"))?;
    if comp_slice != COMP_GRAY && comp_slice != COMP_RGBA {
        return Err(E::Format("flair hud: unexpected SelectItemBase_00 channel swizzle"));
    }

    let (img, _): (Img, usize) = bntx::decode(raw, &tex)?;
    let canvas: Img = compose_canvas(&img);
    let wb: usize = tex.w.div_ceil(4);
    let hb: usize = tex.h.div_ceil(4);
    let srgb: bool = tex.fmt == bntx::ASTC_4X4_SRGB;
    let shape: Shape = Shape::new(4, 4);
    let tb: Tables = Tables::new();

    for by in 0..hb {
        for bx in 0..wb {
            let blk: [u8; 16] = encode_block(&canvas, bx, by, srgb, &shape, &tb);
            let addr: usize = tex.off + swizzle::addr(bx, by, wb, tex.gobs);
            raw.get_mut(addr..addr + 16).ok_or(E::Format("flair hud: ASTC write out of bounds"))?.copy_from_slice(&blk);
        }
    }
    raw[brti + 0x58..brti + 0x5c].copy_from_slice(&COMP_RGBA);
    Ok(())
}

pub fn apply_bntx(mod_root: &P, romfs: &P) -> Res<()> {
    let mut rf: Romfs = Romfs::open(romfs)?;
    let out_path: PB = mod_root.join("romfs").join(BNTX_PATH);
    let src_z: Vec<u8> = if out_path.is_file() { fs::read(&out_path)? } else { rf.read(BNTX_PATH)? };
    let mut raw: Vec<u8> = rf.zs.decompress(&src_z)?;
    patch_bntx_raw(&mut raw)?;
    let z: Vec<u8> = match title_logo::splice(&src_z, &raw)? {
        Some(z) => z,
        None => title_logo::compress(&raw)?,
    };
    if let Some(par) = out_path.parent() {
        fs::create_dir_all(par)?;
    }
    fs::write(out_path, z)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::Ainb;
    use crate::flair::buil::{PaneView, PictureView, TextBoxView};
    use crate::flair::layout;
    use std::time::Instant;

    const END_TEX_NAME: &str = "StaffRollEndFade_00";
    const PAUSE_TEX_NAME: &str = "MenuHeader_00";
    const COLOR_TABLE: usize = 0x6940;
    const SLOT_COLORS: [(usize, [u32; 2]); 2] = [(0xf40, [5, 6]), (0xcd8, [2, 3])];
    const BC4_UNORM: u32 = 0x1d01;

    fn slot_tex_w(w: usize) -> usize {
        (w * 2 + 1) / 3
    }

    fn count_alpha_rect(im: &Img, x0: usize, x1: usize, y0: usize, y1: usize) -> usize {
        let mut n: usize = 0;
        for y in y0..y1 {
            for x in x0..x1 {
                if im.at(x, y)[3] > 32 {
                    n += 1;
                }
            }
        }
        n
    }

    fn romfs_path() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack/ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return None;
        }
        Some(p)
    }

    #[test]
    fn icons_and_canvas_layout_keep_transparent_backdrop_and_draw_only_icons() {
        assert_eq!(DICE_RGBA.len(), ICON_SRC * ICON_SRC * 4);
        assert_eq!(FLAME_RGBA.len(), ICON_SRC * ICON_SRC * 4);
        assert_eq!(SKULL_RGBA.len(), ICON_SRC * ICON_SRC * 4);

        let blank: Img = Img::new(253, 253);
        let slot_w: usize = slot_tex_w(blank.w);
        let canvas: Img = compose_canvas(&blank);
        let virt: Img = compose_virtual(&blank);
        assert_eq!(virt.w, virt_canvas_w(blank.w));

        assert_eq!(canvas.at(slot_w + 2, 10), [0, 0, 0, 0]);
        assert_eq!(canvas.at(slot_w + 2, 240), [0, 0, 0, 0]);

        let mut min_x: usize = usize::MAX;
        let mut max_x: usize = 0;
        for y in 0..virt.h {
            for x in 0..virt.w {
                if virt.at(x, y)[3] > 0 {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                }
            }
        }
        assert!(min_x >= BADGE_X && max_x < BADGE_X + ICON_SIZE, "play icons drawn outside their column: {min_x}..{max_x}");

        for cy in ICON_ROWS {
            let y0: usize = cy - ICON_SIZE / 2;
            assert!(count_alpha_rect(&virt, BADGE_X, BADGE_X + ICON_SIZE, y0, y0 + ICON_SIZE) > 100, "row {cy}");
        }
        assert_eq!(count_alpha_rect(&canvas, 0, slot_w, 0, canvas.h), 0);
        let bx0: usize = slot_w;
        assert!(count_alpha_rect(&canvas, bx0, canvas.w, 44, 80) > 100);
        assert!(count_alpha_rect(&canvas, bx0, canvas.w, 108, 144) > 100);
        assert!(count_alpha_rect(&canvas, bx0, canvas.w, 172, 208) > 100);

        let half: usize = ICON_CUT / 2;
        let cx: usize = BADGE_X + ICON_SIZE / 2;
        for cy in ICON_ROWS {
            let (all, icon): (usize, usize) =
                (count_alpha_rect(&virt, cx - half, cx + half, cy - half, cy + half), count_alpha_rect(&virt, BADGE_X, BADGE_X + ICON_SIZE, cy - ICON_SIZE / 2, cy + ICON_SIZE / 2));
            assert_eq!(all, icon, "the cut at {cy} holds part of another icon");
        }
    }

    fn copies<'a>(es: &'a [Entry], name: &str) -> Vec<&'a [u8]> {
        es.iter().filter(|e| e.name == name).map(|e| e.data.as_slice()).collect()
    }

    fn moved_layout() -> Layout {
        let mut n: f32 = 0.0;
        let mut next = || {
            n += 1.0;
            Some(Place { x: -1900.0 + 37.0 * n, y: 500.0 - 29.0 * n, size: 20.0 + 9.0 * n })
        };
        let mut screen = || Screen { icons: [next(), next(), next()], numbers: [next(), next(), next()], play_time: next() };
        let (mut play, mut pause, mut game_over, mut the_end): (Screen, Screen, Screen, Screen) = (screen(), screen(), screen(), screen());
        play.icons[0] = None;
        pause.numbers[1] = None;
        game_over.play_time = None;
        the_end.icons[2] = None;
        Layout { follow: true, play, pause, game_over, the_end }
    }

    fn parents_at(d: &[u8], pane: &str) -> (f32, f32) {
        let names: Vec<String> = buil::pane_names(d).unwrap();
        let mut at: PaneView = buil::pane_view(d, pane).unwrap();
        let mut sum: (f32, f32) = (0.0, 0.0);
        while at.idx != 0 {
            at = buil::pane_view(d, &names[at.parent as usize]).unwrap();
            assert_eq!(at.scale, (1.0, 1.0), "{}", names[at.idx]);
            sum = (sum.0 + at.pos.0, sum.1 + at.pos.1);
        }
        sum
    }

    fn check_screen(before: &[u8], after: &[u8], h: &Host, s: &Screen) {
        buil::verify_buil(after).unwrap();
        let (old, new): (Vec<String>, Vec<String>) = (buil::pane_names(before).unwrap(), buil::pane_names(after).unwrap());
        assert_eq!(&new[..old.len()], old.as_slice());
        assert_eq!(buil::textbox_view(after, h.text).unwrap(), buil::textbox_view(before, h.text).unwrap());
        assert_eq!(buil::picture_view(after, h.icon).unwrap(), buil::picture_view(before, h.icon).unwrap());
        let mut want: Vec<&str> = Vec::new();
        for ((name, _), at) in ICON_PANES.into_iter().zip(s.icons) {
            let Some(p): Option<Place> = at else { continue };
            want.push(name);
            let pv: PictureView = buil::picture_view(after, name).unwrap();
            assert_eq!((pv.tex.as_str(), pv.pane.parent, pv.color_mode), (TEX_NAME, h.parent, ICON_COLOR_MODE), "{name}");
            assert_eq!(pv.pane.pos, (p.x + p.size / 2.0, p.y), "{name}");
            let icon: f32 = pv.pane.wh.0 * ICON_SIZE as f32 / ICON_CUT as f32;
            assert!((icon - p.size).abs() < 0.01 && pv.pane.wh.0 == pv.pane.wh.1, "{name} is {icon} wide");
            assert_ne!(pv.uv_table, [0u8; 16], "{name}");
        }
        for ((name, _), at) in NUMBER_PANES.into_iter().zip(s.numbers).chain([(TIME_PANE, s.play_time)]) {
            let Some(p): Option<Place> = at else { continue };
            want.push(name);
            let tv: TextBoxView = buil::textbox_view(after, name).unwrap();
            assert_eq!((tv.pane.pos, tv.font_size, tv.pane.scale), ((p.x, p.y), (p.size, p.size), (1.0, 1.0)), "{name}");
            let text: &str = if name == TIME_PANE.0 { h.time_text } else { NUM_TEXT };
            assert_eq!((tv.pane.parent, tv.font.as_str(), tv.text.as_str()), (h.parent, NUM_FONT, text), "{name}");
            assert!(tv.left, "{name} is not left-aligned");
            let longest: f32 = if name == TIME_PANE.0 { 2.42 * p.size + 10.0 } else { 1.5 * p.size + 6.0 };
            assert!(tv.pane.wh.0 >= longest && tv.pane.wh.1 >= p.size, "{name} at size {}: the box {:?} is smaller than {longest} by {}", p.size, tv.pane.wh, p.size);
        }
        let added: Vec<&str> = new[old.len()..].iter().map(String::as_str).filter(|n| ![HUD_GROUP_PANE.0, HUD_MAGIC_PANE.0].contains(n)).collect();
        assert_eq!(added, want);
    }

    #[test]
    fn feat_real_romfs_every_screen_shows_each_piece_where_the_layout_puts_it() {
        let Some(p) = romfs_path() else { return };
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let raw: Vec<u8> = rf.read_zs(BLARC_PATH).unwrap();
        let before: Vec<Entry> = sarc::parse(&raw).unwrap();
        for l in [layout::shipped().unwrap(), moved_layout()] {
            let after: Vec<Entry> = sarc::parse(&patch_blarc(&raw, &l).unwrap()).unwrap();
            let group: usize = buil::pane_names(copies(&before, PLAYER_STATUS_BUIL)[0]).unwrap().len();
            let play: Host = Host { icon: "P_SubItemBg_00", text: "T_ShortCut_00", parent: group as u32 + 1, ancestors: &[], time_text: "@T_Time_00" };
            for (name, h, s) in [
                (PLAYER_STATUS_BUIL, &play, &l.play),
                (MENU_OVERLAY_BUIL, &MENU_OVERLAY_HOST, &l.pause),
                (GAME_OVER_BUIL, &GAME_OVER_HOST, &l.game_over),
                (STAFF_ROLL_END_BUIL, &STAFF_ROLL_END_HOST, &l.the_end),
            ] {
                for (b, a) in copies(&before, name).into_iter().zip(copies(&after, name)) {
                    check_screen(b, a, h, s);
                }
            }
        }
    }

    #[test]
    fn feat_real_romfs_every_text_written_in_play_has_one_box_and_a_label_and_no_play_time_has_neither_box_nor_write() {
        let Some(p) = romfs_path() else { return };
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let raw: Vec<u8> = rf.read_zs(BLARC_PATH).unwrap();
        let lang: String = crate::hints::languages(&rf).unwrap().remove(0);
        let texts: Vec<Entry> = sarc::parse(&crate::flair::ui::edit_language_sarc(&rf.read_zs(&lang).unwrap(), 49, 16).unwrap()).unwrap();
        let shipped: Layout = layout::shipped().unwrap();
        assert!(shipped.play.play_time.is_some());
        for play_time in [shipped.play.play_time, None] {
            let l: Layout = Layout { play: Screen { play_time, ..shipped.play }, ..shipped };
            let screens: Vec<Entry> = sarc::parse(&patch_blarc(&raw, &l).unwrap()).unwrap();
            let mut outs: Vec<Out> = Vec::new();
            crate::flair::gameover::stage(&mut rf, &mut outs, P::new("no work folder"), &l).unwrap();
            let mut writes: usize = 0;
            for o in outs.iter().filter(|o| o.path.ends_with(".ainb")) {
                let a: Ainb = Ainb::parse(&o.z).unwrap();
                for i in a.find_els("SeqOneShotSetMessageScreen") {
                    let [screen, text, file, label] = ["ScreenName", "TextID", "MessagePath", "LabelName"].map(|k| a.in_str(i, k).unwrap());
                    let layouts: Vec<&[u8]> = copies(&screens, &format!("{screen}.buil"));
                    assert_eq!(layouts.len(), EXPECTED_BUIL_COPIES, "{} {screen}", o.path);
                    for d in layouts {
                        let boxes: Vec<String> =
                            buil::pane_names(d).unwrap().into_iter().filter(|n| n.starts_with("T_") && buil::textbox_view(d, n).unwrap().text == format!("@{text}")).collect();
                        assert_eq!(boxes, [text], "{}", o.path);
                    }
                    let m: crate::msbt::Msbt = crate::msbt::parse(&sarc::get(&texts, &format!("{file}.msbt")).unwrap().data).unwrap();
                    assert!(m.find(label).is_some(), "{} {file} {label}", o.path);
                    writes += 1;
                }
            }
            let panes: Vec<bool> = copies(&screens, PLAYER_STATUS_BUIL).into_iter().map(|d| buil::pane_names(d).unwrap().iter().any(|n| n == TIME_PANE.0)).collect();
            assert_eq!((writes, panes), if play_time.is_some() { (4, vec![true; 4]) } else { (0, vec![false; 4]) });
        }
    }

    #[test]
    fn feat_real_romfs_the_play_row_follows_hearts_and_magic_or_stays_where_the_layout_puts_it() {
        let Some(p) = romfs_path() else { return };
        let es: Vec<Entry> = sarc::parse(&Romfs::open(&p).unwrap().read_zs(BLARC_PATH).unwrap()).unwrap();
        for (b, follow) in copies(&es, PLAYER_STATUS_BUIL).into_iter().flat_map(|b| [(b, true), (b, false)]) {
            let l: Layout = Layout { follow, ..layout::shipped().unwrap() };
            let patched: Vec<u8> = patch_player_status_buil(b, &l).unwrap();
            let a: &[u8] = &patched;
            let group: usize = buil::pane_names(b).unwrap().len();
            let gv: PaneView = buil::pane_view(a, HUD_GROUP_PANE.0).unwrap();
            assert_eq!((gv.idx, gv.parent), (group, PLAYER_STATUS_ALL));
            let mv: PaneView = buil::pane_view(a, HUD_MAGIC_PANE.0).unwrap();
            assert_eq!((mv.idx, mv.parent), (group + 1, group as u32));
            if follow {
                assert_eq!([gv.pos, mv.pos], [HEARTS_MOVE.1, MAGIC_MOVE.1].map(|like| buil::pane_view(b, like).unwrap().pos));
            }
            let pieces: Vec<(&str, u64)> = ICON_PANES.into_iter().chain(NUMBER_PANES).chain([TIME_PANE]).collect();
            for (piece, _) in &pieces {
                assert_eq!(parents_at(a, piece), (0.0, if follow { 32.0 } else { 0.0 }), "{piece} follow {follow}");
            }
            let end: usize = group + 2 + pieces.len();
            assert_eq!((gv.end as usize, mv.end as usize), (end, end));
            let mut moved: Vec<(&str, usize)> = if follow { vec![(HEARTS_MOVE.0, group), (MAGIC_MOVE.0, group + 1)] } else { Vec::new() };
            let added: Vec<String> = buil::anim_names(a).unwrap().split_off(buil::anim_names(b).unwrap().len());
            assert_eq!(added, [HUD_OWN_ANIM.0, HUD_TOGGLE_ANIM.0]);
            for (anim, pane) in added.iter().zip([buil::pane_view(b, HUD_OWN_PANE).unwrap().idx, group]) {
                assert_eq!(buil::anim_targets(a, anim).unwrap(), vec![buil::pane_anim_target(pane, buil::VIS_TARGET).unwrap().to_vec()], "{anim}");
                let keys: Vec<(f32, f32)> = buil::visibility_keys(a, anim).unwrap();
                assert_eq!(keys.first(), Some(&(HUD_HIDDEN_FRAME, 0.0)), "{anim}");
                assert_eq!(keys.last(), Some(&(HUD_SHOWN_FRAME, 1.0)), "{anim}");
            }
            for name in buil::anim_names(b).unwrap() {
                let mut want: Vec<Vec<u8>> = buil::anim_targets(b, &name).unwrap();
                if let Some(i) = moved.iter().position(|m| m.0 == name) {
                    want.push(buil::pane_anim_target(moved.remove(i).1, buil::MOVE_Y_TARGET).unwrap().to_vec());
                }
                assert_eq!(buil::anim_targets(a, &name).unwrap(), want, "{name} follow {follow}");
            }
            assert!(moved.is_empty(), "{moved:?}");
            assert!(patch_player_status_buil(a, &l).is_err());
        }
    }

    #[test]
    fn feat_real_romfs_hiding_the_games_own_parts_hides_hearts_magic_guide_and_agony_and_no_flair_piece() {
        let Some(p) = romfs_path() else { return };
        let es: Vec<Entry> = sarc::parse(&Romfs::open(&p).unwrap().read_zs(BLARC_PATH).unwrap()).unwrap();
        for b in copies(&es, PLAYER_STATUS_BUIL) {
            let a: Vec<u8> = patch_player_status_buil(b, &layout::shipped().unwrap()).unwrap();
            let names: Vec<String> = buil::pane_names(&a).unwrap();
            let hidden: usize = match buil::anim_targets(&a, HUD_OWN_ANIM.0).unwrap().as_slice() {
                [one] => buil::pane_of_target(one).unwrap().0,
                more => panic!("{} targets", more.len()),
            };
            let goes = |pane: &str| -> bool {
                let mut at: PaneView = buil::pane_view(&a, pane).unwrap();
                while at.idx != hidden && at.idx != 0 {
                    at = buil::pane_view(&a, &names[at.parent as usize]).unwrap();
                }
                at.idx == hidden
            };
            let parts: Vec<&str> = names.iter().map(String::as_str).filter(|n| n.starts_with("Pa_") && goes(n)).collect();
            assert_eq!(parts, ["Pa_HeartGauge_00", "Pa_MpGauge_00", "Pa_GuideCross_00", "Pa_AgonyStone_00"]);
            for (pane, _) in ICON_PANES.into_iter().chain(NUMBER_PANES).chain([TIME_PANE, HUD_GROUP_PANE, HUD_MAGIC_PANE]) {
                assert!(!goes(pane), "{pane}");
            }
        }
    }

    #[test]
    fn real_romfs_blarc_appends_number_panes_and_keeps_vanilla_panes() {
        let Some(p) = romfs_path() else { return };
        let mut rf: Romfs = Romfs::open(&p).unwrap();

        let shipped: Layout = layout::shipped().unwrap();
        let blarc_raw: Vec<u8> = rf.read_zs(BLARC_PATH).unwrap();
        let blarc_out: Vec<u8> = patch_blarc(&blarc_raw, &shipped).unwrap();
        assert_eq!(buil::sarc_hash_key(&blarc_out).unwrap(), buil::sarc_hash_key(&blarc_raw).unwrap());
        let before: Vec<Entry> = sarc::parse(&blarc_raw).unwrap();
        let after: Vec<Entry> = sarc::parse(&blarc_out).unwrap();
        assert_eq!(before.len(), after.len());
        for (b, a) in before.iter().zip(&after) {
            assert_eq!(b.name, a.name);
            if !PATCHED_BUILS.contains(&b.name.as_str()) {
                assert!(b.data == a.data, "{} changed", b.name);
            }
        }
        for name in PATCHED_BUILS {
            assert_eq!(copies(&after, name).len(), EXPECTED_BUIL_COPIES, "{name}");
        }

        for (b, a) in copies(&before, BUIL_NAME).into_iter().zip(copies(&after, BUIL_NAME)) {
            assert_eq!(a.len(), b.len());
            for pane in SLOT_PANES {
                let (bv, av): (PictureView, PictureView) = (buil::picture_view(b, pane).unwrap(), buil::picture_view(a, pane).unwrap());
                assert_eq!((bv.tex.as_str(), av.tex.as_str()), (TEX_NAME, TEX_NAME), "{pane}");
                assert_eq!((bv.uv_scale, av.uv_scale), ((1.0, 1.0), (SLOT_UV_U1, 1.0)), "{pane}");
                assert_eq!(av.uv_offset, (0.0, 0.0), "{pane}");
            }
            for (off, want) in SLOT_COLORS {
                assert_eq!([read_u32(a, off).unwrap(), read_u32(a, off + 4).unwrap()], want);
            }
            assert_eq!(a[COLOR_TABLE..], b[COLOR_TABLE..]);
            assert!(patch_buil(a).is_err());
        }
        for (b, a) in copies(&before, MENU_OVERLAY_BUIL).into_iter().zip(copies(&after, MENU_OVERLAY_BUIL)) {
            assert_eq!(buil::textbox_view(a, "T_BtnR_00").unwrap(), buil::textbox_view(b, "T_BtnR_00").unwrap());
            assert!(add_screen(a, &MENU_OVERLAY_HOST, &shipped.pause).is_err());
        }
        assert!(patch_blarc(&blarc_out, &shipped).is_err());

        let rst: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
        assert!(rst.get(BLARC_PATH).is_some(), "Common.blarc has no ResourceSizeTable entry");
    }

    #[test]
    fn real_romfs_bntx_astc_round_trip_draws_icons_and_leaves_end_fade_vanilla() {
        let Some(p) = romfs_path() else { return };
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let vanilla: Vec<u8> = rf.read_zs(BNTX_PATH).unwrap();
        let mut patched: Vec<u8> = vanilla.clone();
        let t0: Instant = Instant::now();
        patch_bntx_raw(&mut patched).unwrap();
        eprintln!("ASTC 4x4 encode of the flair HUD texture took {} ms", t0.elapsed().as_millis());
        assert_ne!(patched, vanilla);

        let ts: Vec<bntx::Tex> = bntx::parse(&patched).unwrap();
        let vts: Vec<bntx::Tex> = bntx::parse(&vanilla).unwrap();
        let end_v: &bntx::Tex = bntx::find(&vts, END_TEX_NAME).unwrap();
        let end_p: &bntx::Tex = bntx::find(&ts, END_TEX_NAME).unwrap();
        assert_eq!(end_p.fmt, BC4_UNORM);
        assert_eq!((end_p.w, end_p.h, end_p.comp), (end_v.w, end_v.h, end_v.comp));

        let tex: &bntx::Tex = bntx::find(&ts, TEX_NAME).unwrap();
        assert_eq!((tex.comp, tex.w, tex.h), (COMP_RGBA, TEX_SIDE, TEX_SIDE));
        let slot_w: usize = slot_tex_w(tex.w);
        let (dec, failed): (Img, usize) = bntx::decode(&patched, tex).unwrap();
        assert_eq!(failed, 0);
        assert_eq!(dec.at(slot_w + 4, 8), [0, 0, 0, 0]);
        assert_eq!(dec.at(slot_w + 4, tex.h - 8), [0, 0, 0, 0]);
        let badge_tex_x: usize = (BADGE_X * 2) / 3;
        let (van, _): (Img, usize) = bntx::decode(&vanilla, bntx::find(&vts, TEX_NAME).unwrap()).unwrap();
        let want: Img = compose_canvas(&van);
        let (mut off, mut n): (u64, u64) = (0, 0);
        for y in 0..tex.h {
            for x in 0..slot_w {
                let (px, w): ([u8; 4], [u8; 4]) = (dec.at(x, y), want.at(x, y));
                if w[3] > 32 {
                    off += (0..3).map(|c| px[c].abs_diff(w[c]) as u64).sum::<u64>();
                    n += 3;
                }
            }
        }
        assert!(n > 0 && off <= n * 4, "slot art is {off} off over {n} channels");
        for (y0, y1) in [(44, 80), (108, 144), (172, 208)] {
            assert!(count_alpha_rect(&dec, badge_tex_x, tex.w, y0, y1) > 100, "rows {y0}..{y1}");
        }

        let (head_v, head_p): (&bntx::Tex, &bntx::Tex) = (bntx::find(&vts, PAUSE_TEX_NAME).unwrap(), bntx::find(&ts, PAUSE_TEX_NAME).unwrap());
        assert_eq!((head_p.off, head_p.w, head_p.h, head_p.fmt), (head_v.off, head_v.w, head_v.h, head_v.fmt));
        let brti: usize = find_brti_off(&vanilla, TEX_NAME).unwrap() + 0x58;
        let end: usize = ts.iter().map(|t| t.off).filter(|o| *o > tex.off).min().unwrap_or(patched.len());
        let changed: Option<usize> =
            (0..vanilla.len()).find(|i| patched[*i] != vanilla[*i] && !(brti..brti + 4).contains(i) && !(tex.off..end).contains(i));
        assert_eq!(changed, None, "a byte outside {TEX_NAME} changed, so {PAUSE_TEX_NAME} or another texture did");
    }

    #[test]
    fn apply_bntx_layers_over_hud_icon_and_preserves_existing_out_path() {
        let Some(p) = romfs_path() else { return };
        let root: PB = std::env::temp_dir().join(format!("ootrr_flair_hud_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let hud_dir: PB = root.join("a").join("hud");
        let icon_dir: PB = root.join("b").join("icon_then_hud");
        fs::create_dir_all(&hud_dir).unwrap();
        fs::create_dir_all(&icon_dir).unwrap();

        apply_bntx(&hud_dir, &p).unwrap();
        let hud_out: PB = hud_dir.join("romfs").join(BNTX_PATH);
        assert!(hud_out.is_file());

        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let badge_tex_x: usize = (BADGE_X * 2) / 3;
        let hud_raw: Vec<u8> = rf.zs.decompress(&fs::read(&hud_out).unwrap()).unwrap();
        let ts: Vec<bntx::Tex> = bntx::parse(&hud_raw).unwrap();
        let tex: &bntx::Tex = bntx::find(&ts, TEX_NAME).unwrap();
        let (dec, failed): (Img, usize) = bntx::decode(&hud_raw, tex).unwrap();
        assert_eq!(failed, 0);
        assert!(count_alpha_rect(&dec, badge_tex_x, tex.w, 108, 144) > 100);

        let icon_notes: Vec<String> = crate::hud_icon::apply(&icon_dir, &p).unwrap();
        assert!(!icon_notes.is_empty());
        apply_bntx(&icon_dir, &p).unwrap();
        let icon_out: PB = icon_dir.join("romfs").join(BNTX_PATH);
        assert!(icon_out.is_file());
        let icon_raw: Vec<u8> = rf.zs.decompress(&fs::read(&icon_out).unwrap()).unwrap();
        assert!(crate::hud_icon::drawn(&icon_raw));
        let ts2: Vec<bntx::Tex> = bntx::parse(&icon_raw).unwrap();
        let tex2: &bntx::Tex = bntx::find(&ts2, TEX_NAME).unwrap();
        let (dec2, failed2): (Img, usize) = bntx::decode(&icon_raw, tex2).unwrap();
        assert_eq!(failed2, 0);
        assert!(count_alpha_rect(&dec2, badge_tex_x, tex2.w, 108, 144) > 100);

        let _ = fs::remove_dir_all(&root);
    }

    fn zero_rgba(_bx: usize, _by: usize) -> [u8; 4] {
        [0, 0, 0, 0]
    }

    #[test]
    fn patch_bntx_raw_rejects_a_texture_that_is_not_astc() {
        let bad_hud: Vec<u8> = bntx::fixture::build(&[
            bntx::fixture::Fake { name: TEX_NAME, fmt: 0x1d01, w: 8, h: 8, layout: 0, comp: COMP_RGBA, rgba: zero_rgba },
        ]);
        let mut raw_hud: Vec<u8> = bad_hud.clone();
        let err_hud: E = patch_bntx_raw(&mut raw_hud).unwrap_err();
        assert!(matches!(err_hud, E::Format(_)), "got {err_hud}");
        assert_eq!(raw_hud, bad_hud);
    }
}
