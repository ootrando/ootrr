use crate::error::{Error as E, Res};
use crate::fres::bin::{f32_at, get, ptr_at, put, put16, put_f32, u16_at, u32_at};

pub const SIZE: usize = 0x30;
const HEAD: usize = 8;
const STEPS: f64 = 65535.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    F32,
    U16,
    U8,
}

impl Kind {
    fn of(v: u16) -> Res<Kind> {
        match v & 3 {
            0 => Ok(Kind::F32),
            1 => Ok(Kind::U16),
            2 => Ok(Kind::U8),
            _ => Err(E::Format("fres curve: unknown number kind")),
        }
    }

    fn size(self) -> usize {
        match self {
            Kind::F32 => 4,
            Kind::U16 => 2,
            Kind::U8 => 1,
        }
    }

    fn top(self) -> f64 {
        match self {
            Kind::U8 => 255.0,
            _ => STEPS,
        }
    }

    fn read(self, b: &[u8], o: usize) -> Res<f64> {
        Ok(match self {
            Kind::F32 => f64::from(f32_at(b, o)?),
            Kind::U16 => f64::from(u16_at(b, o)?),
            Kind::U8 => f64::from(get::<1>(b, o)?[0]),
        })
    }

    fn write(self, b: &mut [u8], o: usize, v: f64) -> Res<()> {
        match self {
            Kind::F32 => put_f32(b, o, v as f32),
            Kind::U16 => put16(b, o, v.round().clamp(0.0, STEPS) as u16),
            Kind::U8 => put(b, o, &[v.round().clamp(0.0, 255.0) as u8]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    pub frame: f32,
    pub value: f64,
    pub slope: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub target: u32,
    pub keys: Vec<Key>,
}

struct Slot {
    frames: usize,
    keys: usize,
    time: Kind,
    data: Kind,
    n: usize,
    step: f64,
    scale: f64,
    offset: f64,
}

fn slot(b: &[u8], at: usize) -> Res<Slot> {
    let flags: u16 = u16_at(b, at + 0x10)?;
    if (flags >> 4) & 0xf != 0 {
        return Err(E::Format("fres curve: only cubic curves can be read"));
    }
    let time: Kind = Kind::of(flags)?;
    let data: Kind = Kind::of(flags >> 2)?;
    let raw_step: f32 = f32_at(b, at + 0x20)?;
    if !raw_step.is_finite() || raw_step < 0.0 {
        return Err(E::Format("fres curve: the frame scale is invalid"));
    }
    let n: usize = usize::from(u16_at(b, at + 0x12)?);
    if n == 0 {
        return Err(E::Format("fres curve: a curve has no keys"));
    }
    let s: Slot = Slot {
        frames: ptr_at(b, at)?,
        keys: ptr_at(b, at + 8)?,
        time,
        data,
        n,
        step: match time {
            Kind::U16 if raw_step == 0.0 => 1.0 / 32.0,
            Kind::U16 => f64::from(raw_step),
            Kind::U8 if raw_step != 0.0 => f64::from(raw_step),
            _ => 1.0,
        },
        scale: f64::from(f32_at(b, at + 0x24)?),
        offset: f64::from(f32_at(b, at + 0x28)?),
    };
    let f_end: usize = n.checked_mul(time.size()).and_then(|x| s.frames.checked_add(x)).ok_or(E::Format("fres curve: the keys leave the file"))?;
    let k_end: usize = n.checked_mul(2 * data.size()).and_then(|x| x.checked_add(s.head())).and_then(|x| s.keys.checked_add(x)).ok_or(E::Format("fres curve: the keys leave the file"))?;
    if f_end > b.len() || k_end > b.len() {
        return Err(E::Format("fres curve: the keys leave the file"));
    }
    Ok(s)
}

impl Slot {
    fn head(&self) -> usize {
        if self.data == Kind::F32 { 0 } else { HEAD }
    }

    fn spans(&self) -> [(usize, usize); 2] {
        [
            (self.frames, self.frames + self.n * self.time.size()),
            (self.keys, self.keys + self.head() + 2 * self.n * self.data.size()),
        ]
    }
}

pub fn spans(b: &[u8], at: usize) -> Res<[(usize, usize); 2]> {
    Ok(slot(b, at)?.spans())
}

pub fn read(b: &[u8], at: usize) -> Res<Curve> {
    let s: Slot = slot(b, at)?;
    let (rise, low): (f64, f64) = match s.data {
        Kind::F32 => (1.0, 0.0),
        _ => (f64::from(f32_at(b, s.keys)?), f64::from(f32_at(b, s.keys + 4)?)),
    };
    let (scale, offset): (f64, f64) = if s.data == Kind::F32 { (1.0, 0.0) } else { (s.scale, s.offset) };
    let w: usize = s.data.size();
    let mut keys: Vec<Key> = Vec::with_capacity(s.n);
    for i in 0..s.n {
        let o: usize = s.keys + s.head() + 2 * i * w;
        keys.push(Key {
            frame: (s.time.read(b, s.frames + i * s.time.size())? * s.step) as f32,
            value: s.data.read(b, o)? * scale + offset,
            slope: s.data.read(b, o + w)? * rise + low,
        });
    }
    if keys.iter().any(|k| !k.frame.is_finite() || !k.value.is_finite() || !k.slope.is_finite()) {
        return Err(E::Format("fres curve: a key is not a number"));
    }
    if keys.windows(2).any(|p| p[1].frame < p[0].frame) {
        return Err(E::Format("fres curve: the keys are out of order"));
    }
    Ok(Curve { target: u32_at(b, at + 0x14)?, keys })
}

pub fn eval(keys: &[Key], f: f32) -> f64 {
    let i: usize = keys.partition_point(|k| k.frame <= f);
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else { return 0.0 };
    if i == 0 {
        return first.value;
    }
    if i == keys.len() {
        return last.value;
    }
    let (a, c): (&Key, &Key) = (&keys[i - 1], &keys[i]);
    let d: f64 = f64::from(c.frame) - f64::from(a.frame);
    let t: f64 = (f64::from(f) - f64::from(a.frame)) / d;
    let (t2, t3): (f64, f64) = (t * t, t * t * t);
    let h: f64 = 2.0 * t3 - 3.0 * t2 + 1.0;
    a.value * h + c.value * (1.0 - h) + d * (a.slope * (t3 - 2.0 * t2 + t) + c.slope * (t3 - t2))
}

fn range(v: impl Iterator<Item = f64>, top: f64) -> (f64, f64) {
    let (lo, hi): (f64, f64) = v.fold((f64::MAX, f64::MIN), |(a, c), x| (a.min(x), c.max(x)));
    (((hi - lo) / top).max(1e-9), lo)
}

pub fn rewrite_curve(b: &mut [u8], at: usize, keys: &[Key]) -> Res<()> {
    let s: Slot = slot(b, at)?;
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
        return Err(E::Format("fres curve: a curve needs at least one key"));
    };
    if keys.len() > s.n {
        return Err(E::Msg(format!("fres curve: {} keys do not fit in a curve of {}", keys.len(), s.n)));
    }
    if keys.iter().any(|k| !k.frame.is_finite() || !k.value.is_finite() || !k.slope.is_finite()) {
        return Err(E::Format("fres curve: a key is not a number"));
    }
    if keys.windows(2).any(|p| p[1].frame < p[0].frame) {
        return Err(E::Format("fres curve: the new keys are out of order"));
    }
    let mut times: Vec<f64> = Vec::with_capacity(keys.len());
    for k in keys {
        let t: f64 = f64::from(k.frame) / s.step;
        if s.time != Kind::F32 && ((t - t.round()).abs() > 1e-3 || !(0.0..=s.time.top()).contains(&t.round())) {
            return Err(E::Msg(format!("fres curve: frame {} cannot be stored in this curve", k.frame)));
        }
        times.push(t);
    }
    if s.spans().iter().any(|x| x.1 > b.len()) {
        return Err(E::Format("fres curve: the keys leave the file"));
    }
    let top: f64 = s.data.top();
    let ((scale, offset), (rise, low)): ((f64, f64), (f64, f64)) = match s.data {
        Kind::F32 => ((1.0, 0.0), (1.0, 0.0)),
        _ => (range(keys.iter().map(|k| k.value), top), range(keys.iter().map(|k| k.slope), top)),
    };
    if s.data != Kind::F32 {
        put_f32(b, at + 0x24, scale as f32)?;
        put_f32(b, at + 0x28, offset as f32)?;
        put_f32(b, s.keys, rise as f32)?;
        put_f32(b, s.keys + 4, low as f32)?;
    }
    let w: usize = s.data.size();
    for (i, (k, t)) in keys.iter().zip(&times).enumerate() {
        let o: usize = s.keys + s.head() + 2 * i * w;
        s.time.write(b, s.frames + i * s.time.size(), *t)?;
        s.data.write(b, o, (k.value - offset) / scale)?;
        s.data.write(b, o + w, (k.slope - low) / rise)?;
    }
    put16(b, at + 0x12, keys.len() as u16)?;
    put_f32(b, at + 0x18, first.frame)?;
    put_f32(b, at + 0x1c, last.frame)
}

fn slope(v: &[f64], i: usize) -> f64 {
    let n: usize = v.len();
    if n < 2 {
        return 0.0;
    }
    if i == 0 {
        return if n > 2 { (4.0 * v[1] - v[2] - 3.0 * v[0]) / 2.0 } else { v[1] - v[0] };
    }
    if i == n - 1 {
        return if n > 2 { (3.0 * v[i] - 4.0 * v[i - 1] + v[i - 2]) / 2.0 } else { v[i] - v[i - 1] };
    }
    (v[i + 1] - v[i - 1]) / 2.0
}

fn worst(v: &[f64], a: &Key, c: &Key) -> (f64, usize) {
    let (i, j): (usize, usize) = (a.frame as usize, c.frame as usize);
    let pair: [Key; 2] = [*a, *c];
    let mut out: (f64, usize) = (0.0, i);
    for (f, x) in v.iter().enumerate().take(j).skip(i + 1) {
        let e: f64 = (eval(&pair, f as f32) - x).abs();
        if e > out.0 {
            out = (e, f);
        }
    }
    out
}

pub fn fit(v: &[f64], cap: usize, tol: f64) -> Res<Vec<Key>> {
    if !tol.is_finite() || tol < 0.0 || v.iter().any(|x| !x.is_finite()) {
        return Err(E::Format("fres curve: a curve value is not a number"));
    }
    let key = |i: usize| Key { frame: i as f32, value: v[i], slope: slope(v, i) };
    if v.is_empty() || cap == 0 || (v.len() > 1 && cap < 2) {
        return Err(E::Format("fres curve: no room for a curve"));
    }
    if v.len() == 1 {
        return Ok(vec![key(0)]);
    }
    let mut keys: Vec<Key> = vec![key(0), key(v.len() - 1)];
    let mut bad: Vec<(f64, usize)> = vec![worst(v, &keys[0], &keys[1])];
    while keys.len() < cap {
        let Some((at, &(e, _))) = bad.iter().enumerate().max_by(|a, c| a.1.0.total_cmp(&c.1.0)) else { break };
        if e <= tol {
            break;
        }
        let mid: usize = (keys[at].frame as usize + keys[at + 1].frame as usize) / 2;
        keys.insert(at + 1, key(mid));
        bad[at] = worst(v, &keys[at], &keys[at + 1]);
        bad.insert(at + 1, worst(v, &keys[at + 1], &keys[at + 2]));
    }
    Ok(keys)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fres::bin::put64;

    fn blank(flags: u16, n: usize) -> Vec<u8> {
        let mut b: Vec<u8> = vec![0xaa; 0x400];
        put64(&mut b, 0, 0x40).unwrap();
        put64(&mut b, 8, 0x100).unwrap();
        put16(&mut b, 0x10, flags).unwrap();
        put16(&mut b, 0x12, n as u16).unwrap();
        put(&mut b, 0x14, &0x10u32.to_le_bytes()).unwrap();
        put_f32(&mut b, 0x20, 0.0).unwrap();
        put(&mut b, 0x40, &[0; 0x3c0]).unwrap();
        b
    }

    fn some() -> Vec<Key> {
        vec![
            Key { frame: 0.0, value: -3.0, slope: 0.5 },
            Key { frame: 10.0, value: 4.0, slope: -0.25 },
            Key { frame: 40.0, value: 1.0, slope: 0.0 },
        ]
    }

    #[test]
    fn every_number_kind_reads_back_what_was_written() {
        for (flags, tol) in [(0x4c05u16, 1e-3), (0x4806, 1e-3), (0x480a, 0.05), (0x4001, 1e-6), (0x4000, 1e-6)] {
            let mut b: Vec<u8> = blank(flags, 5);
            rewrite_curve(&mut b, 0, &some()).unwrap();
            assert_eq!(b.len(), 0x400);
            let c: Curve = read(&b, 0).unwrap();
            assert_eq!((c.keys.len(), c.target), (3, 0x10));
            for f in 0..=40 {
                let e: f64 = eval(&c.keys, f as f32) - eval(&some(), f as f32);
                assert!(e.abs() < tol, "{flags:04x} at {f}: {e}");
            }
        }
    }

    #[test]
    fn a_curve_holds_its_ends_and_follows_its_slopes() {
        let k: Vec<Key> = some();
        assert_eq!(eval(&k, -5.0), -3.0);
        assert_eq!(eval(&k, 0.0), -3.0);
        assert_eq!(eval(&k, 10.0), 4.0);
        assert_eq!(eval(&k, 99.0), 1.0);
        let rise: f64 = (eval(&k, 0.01) - eval(&k, 0.0)) / 0.01;
        assert!((rise - 0.5).abs() < 0.01, "{rise}");
        let line: Vec<Key> = vec![Key { frame: 0.0, value: 0.0, slope: 2.0 }, Key { frame: 8.0, value: 16.0, slope: 2.0 }];
        assert!((eval(&line, 2.5) - 5.0).abs() < 1e-9);
    }

    #[test]
    fn a_cut_takes_the_later_of_two_keys_on_one_frame() {
        let k: Vec<Key> = [(0.0, 1.0), (4.0, 1.0), (4.0, 9.0), (8.0, 9.0)].map(|(frame, value)| Key { frame, value, slope: 0.0 }).to_vec();
        assert_eq!(eval(&k, 3.5), 1.0);
        assert_eq!(eval(&k, 4.0), 9.0);
    }

    #[test]
    fn keys_that_do_not_fit_are_refused_and_change_nothing() {
        let mut b: Vec<u8> = blank(0x4806, 2);
        let was: Vec<u8> = b.clone();
        assert!(rewrite_curve(&mut b, 0, &some()).is_err());
        assert!(rewrite_curve(&mut b, 0, &[]).is_err());
        for frame in [0.5, 256.0, -1.0] {
            assert!(rewrite_curve(&mut b, 0, &[Key { frame, value: 0.0, slope: 0.0 }]).is_err());
        }
        assert!(rewrite_curve(&mut b, 0, &[Key { frame: 0.0, value: f64::NAN, slope: 0.0 }]).is_err());
        assert_eq!(b, was);
        assert!(read(&blank(0x4815, 2), 0).is_err());
    }

    #[test]
    fn a_fit_stays_in_its_room_and_under_its_error() {
        let v: Vec<f64> = (0..1100).map(|i| (f64::from(i) / 90.0).sin() * 40.0).collect();
        let k: Vec<Key> = fit(&v, 187, 0.002).unwrap();
        assert!(k.len() <= 187);
        let e: f64 = v.iter().enumerate().map(|(i, x)| (eval(&k, i as f32) - x).abs()).fold(0.0, f64::max);
        assert!(e <= 0.002, "{e}");
        assert_eq!(fit(&v, 5, 0.0).unwrap().len(), 5);
        assert!(fit(&v, 1, 0.0).is_err());
        assert_eq!(fit(&[3.0], 1, 0.0).unwrap().len(), 1);
    }
}
