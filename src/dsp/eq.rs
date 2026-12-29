//! Égaliseur paramétrique stéréo : filtres SVF (Simper), stables même pendant un balayage rapide.
use crate::{MAX_BANDS, RATE};

#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(u8)]
pub enum Kind { Bell, LowShelf, HighShelf, LowCut, HighCut, Notch, BandPass }

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Side { #[default] Both, Left, Right, Mid, Sides }

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct BandP { pub on: bool, pub kind: Kind, pub freq: f32, pub gain: f32, pub q: f32, pub slope: u8, pub side: Side, /** Gain ajouté quand la bande dépasse `thr` (0 = bande fixe). */ pub dynamic: f32, pub thr: f32 }
impl Default for BandP {
    fn default() -> Self { BandP { on: false, kind: Kind::Bell, freq: 1000.0, gain: 0.0, q: 1.0, slope: 12, side: Side::Both, dynamic: 0.0, thr: -30.0 } }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct EqP { pub on: bool, pub bands: [BandP; MAX_BANDS] }

#[derive(Clone, Copy, Default)]
struct Coef { a1: f32, a2: f32, a3: f32, m0: f32, m1: f32, m2: f32 }

fn svf(kind: Kind, freq: f64, gain: f64, q: f64) -> Coef {
    let a = 10f64.powf(gain / 40.0);
    let mut g = (std::f64::consts::PI * freq.clamp(10.0, RATE * 0.49) / RATE).tan();
    let mut k = 1.0 / q.max(0.05);
    let (m0, m1, m2);
    match kind {
        Kind::Bell => { k /= a; m0 = 1.0; m1 = k * (a * a - 1.0); m2 = 0.0; }
        Kind::LowShelf => { g /= a.sqrt(); m0 = 1.0; m1 = k * (a - 1.0); m2 = a * a - 1.0; }
        Kind::HighShelf => { g *= a.sqrt(); m0 = a * a; m1 = k * (1.0 - a) * a; m2 = 1.0 - a * a; }
        Kind::LowCut => { m0 = 1.0; m1 = -k; m2 = -1.0; }
        Kind::HighCut => { m0 = 0.0; m1 = 0.0; m2 = 1.0; }
        Kind::Notch => { m0 = 1.0; m1 = -k; m2 = 0.0; }
        Kind::BandPass => { m0 = 0.0; m1 = k; m2 = 0.0; }
    }
    let a1 = 1.0 / (1.0 + g * (g + k));
    let a2 = g * a1;
    Coef { a1: a1 as f32, a2: a2 as f32, a3: (g * a2) as f32, m0: m0 as f32, m1: m1 as f32, m2: m2 as f32 }
}

/// Q de chaque étage d'un coupe-bas / coupe-haut. La dernière résonance suit le Q choisi.
pub fn stage_q(slope: u8, q: f64) -> ([f64; 4], usize) {
    let r = q / std::f64::consts::FRAC_1_SQRT_2;
    match slope {
        0..=12 => ([q, 0.0, 0.0, 0.0], 1),
        13..=24 => ([0.5412, 1.3066 * r, 0.0, 0.0], 2),
        25..=36 => ([0.5176, 0.7071, 1.9319 * r, 0.0], 3),
        _ => ([0.5098, 0.6013, 0.9000, 2.5629 * r], 4),
    }
}

#[derive(Clone, Copy, Default)]
pub struct Svf { c: Coef, ic1: [f32; 2], ic2: [f32; 2] }
impl Svf {
    pub fn set(&mut self, kind: Kind, freq: f32, gain: f32, q: f32) { self.c = svf(kind, freq as f64, gain as f64, q as f64); }
    pub fn reset(&mut self) { self.ic1 = [0.0; 2]; self.ic2 = [0.0; 2]; }
    #[inline]
    pub fn tick(&mut self, ch: usize, x: f32) -> f32 {
        let c = &self.c;
        let v3 = x - self.ic2[ch];
        let v1 = c.a1 * self.ic1[ch] + c.a2 * v3;
        let v2 = self.ic2[ch] + c.a2 * self.ic1[ch] + c.a3 * v3;
        self.ic1[ch] = 2.0 * v1 - self.ic1[ch];
        self.ic2[ch] = 2.0 * v2 - self.ic2[ch];
        c.m0 * x + c.m1 * v1 + c.m2 * v2
    }
}

#[derive(Clone, Copy)]
struct Band { cur: BandP, lf: f32, stages: [Svf; 4], n: usize, mix: f32, settled: bool, det: Svf, env: f32, dg: f32 }

pub struct Eq { bands: [Band; MAX_BANDS] }
impl Default for Eq {
    fn default() -> Self {
        Eq { bands: [Band { cur: BandP::default(), lf: 1000f32.ln(), stages: [Svf::default(); 4], n: 1, mix: 0.0, settled: false, det: Svf::default(), env: 0.0, dg: 0.0 }; MAX_BANDS] }
    }
}

impl Eq {
    /// Gain dynamique en cours de chaque bande, pour l'affichage.
    pub fn dynamics(&self) -> [f32; MAX_BANDS] { std::array::from_fn(|i| if self.bands[i].mix > 0.0 { self.bands[i].dg } else { 0.0 }) }
    pub fn reset(&mut self) { for b in &mut self.bands { b.stages.iter_mut().for_each(Svf::reset); } }
    pub fn process(&mut self, p: &EqP, l: &mut [f32], r: &mut [f32]) {
        for (b, t) in self.bands.iter_mut().zip(&p.bands) {
            let want = p.on && t.on;
            if !want && b.mix == 0.0 { continue; }
            // Changement de type ou de pente : on fond vers le signal direct, puis on repart à neuf.
            let swap = b.cur.kind != t.kind || b.cur.slope != t.slope || b.cur.side != t.side;
            if swap && b.mix == 0.0 {
                b.cur = *t; b.lf = t.freq.ln(); b.settled = false;
                b.stages.iter_mut().for_each(Svf::reset);
            } else if b.mix == 0.0 && want {
                b.cur = BandP { on: true, ..*t }; b.lf = t.freq.ln(); b.settled = false;
                b.stages.iter_mut().for_each(Svf::reset);
            }
            let target = if want && !swap { 1.0 } else { 0.0 };
            if !swap {
                let lt = t.freq.ln();
                // Bande dynamique : on écoute la zone de fréquence avant filtrage.
                let live = t.dynamic != 0.0 && matches!(b.cur.kind, Kind::Bell | Kind::LowShelf | Kind::HighShelf);
                if live || b.dg != 0.0 {
                    let mut pk = 0.0f32;
                    for (x, y) in l.iter().zip(r.iter()) {
                        let v = match t.side { Side::Left => *x, Side::Right => *y, Side::Sides => (*x - *y) * 0.5, _ => (*x + *y) * 0.5 };
                        pk = pk.max(b.det.tick(0, v).abs());
                    }
                    b.env = if pk > b.env { b.env + (pk - b.env) * 0.45 } else { b.env + (pk - b.env) * 0.03 };
                    let over = super::lin_to_db(b.env) - t.thr;
                    let dg = if live { (over * 0.8).clamp(0.0, t.dynamic.abs()) * t.dynamic.signum() } else { 0.0 };
                    if (dg - b.dg).abs() > 0.01 { b.dg = dg; b.settled = false; }
                    if !live && b.dg.abs() < 0.02 { b.dg = 0.0; }
                }
                let far = (b.lf - lt).abs() > 1e-4 || (b.cur.gain - t.gain).abs() > 1e-3 || (b.cur.q - t.q).abs() > 1e-4;
                if far {
                    const A: f32 = 0.2;
                    b.lf += (lt - b.lf) * A; b.cur.gain += (t.gain - b.cur.gain) * A; b.cur.q += (t.q - b.cur.q) * A;
                    b.settled = false;
                } else if !b.settled { b.lf = lt; b.cur.gain = t.gain; b.cur.q = t.q; }
                if !b.settled {
                    let f = b.lf.exp();
                    match b.cur.kind {
                        Kind::LowCut | Kind::HighCut => {
                            let (qs, n) = stage_q(b.cur.slope, b.cur.q as f64);
                            b.n = n;
                            for i in 0..n { b.stages[i].set(b.cur.kind, f, 0.0, qs[i] as f32); }
                        }
                        k => {
                            b.n = 1; b.stages[0].set(k, f, (b.cur.gain + b.dg).clamp(-36.0, 36.0), b.cur.q);
                            let dk = match k { Kind::LowShelf => Kind::HighCut, Kind::HighShelf => Kind::LowCut, _ => Kind::BandPass };
                            b.det.set(dk, f, 0.0, if k == Kind::Bell { b.cur.q.max(0.5) } else { 0.7071 });
                        }
                    }
                    b.settled = !far;
                }
            }
            let n = b.n;
            let dm = (target - b.mix) / l.len() as f32;
            let steady = dm == 0.0 && b.mix == 1.0;
            let mix = b.mix;
            let mut run = |ch: usize, buf: &mut [f32]| {
                let mut m = mix;
                for s in buf.iter_mut() {
                    let x = *s;
                    let mut y = x;
                    for st in &mut b.stages[..n] { y = st.tick(ch, y); }
                    if steady { *s = y } else { m += dm; *s = x + (y - x) * m }
                }
            };
            match b.cur.side {
                Side::Both => { run(0, l); run(1, r); }
                Side::Left => run(0, l),
                Side::Right => run(1, r),
                side => {
                    for (x, y) in l.iter_mut().zip(r.iter_mut()) { let (m, s) = ((*x + *y) * 0.5, (*x - *y) * 0.5); *x = m; *y = s; }
                    if side == Side::Mid { run(0, l) } else { run(1, r) }
                    for (x, y) in l.iter_mut().zip(r.iter_mut()) { let (m, s) = (*x, *y); *x = m + s; *y = m - s; }
                }
            }
            b.mix = target;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Module théorique d'un biquad RBJ : c'est la formule utilisée par la courbe affichée.
    pub fn rbj_db(b: &BandP, f: f64) -> f64 {
        let one = |kind: Kind, q: f64| {
            let a = 10f64.powf(b.gain as f64 / 40.0);
            let w0 = 2.0 * std::f64::consts::PI * b.freq as f64 / RATE;
            let (sn, cs) = w0.sin_cos();
            let al = sn / (2.0 * q);
            let sq = 2.0 * a.sqrt() * al;
            let (b0, b1, b2, a0, a1, a2) = match kind {
                Kind::Bell => (1.0 + al * a, -2.0 * cs, 1.0 - al * a, 1.0 + al / a, -2.0 * cs, 1.0 - al / a),
                Kind::LowShelf => (a * ((a + 1.0) - (a - 1.0) * cs + sq), 2.0 * a * ((a - 1.0) - (a + 1.0) * cs), a * ((a + 1.0) - (a - 1.0) * cs - sq), (a + 1.0) + (a - 1.0) * cs + sq, -2.0 * ((a - 1.0) + (a + 1.0) * cs), (a + 1.0) + (a - 1.0) * cs - sq),
                Kind::HighShelf => (a * ((a + 1.0) + (a - 1.0) * cs + sq), -2.0 * a * ((a - 1.0) + (a + 1.0) * cs), a * ((a + 1.0) + (a - 1.0) * cs - sq), (a + 1.0) - (a - 1.0) * cs + sq, 2.0 * ((a - 1.0) - (a + 1.0) * cs), (a + 1.0) - (a - 1.0) * cs - sq),
                Kind::LowCut => ((1.0 + cs) / 2.0, -(1.0 + cs), (1.0 + cs) / 2.0, 1.0 + al, -2.0 * cs, 1.0 - al),
                Kind::HighCut => ((1.0 - cs) / 2.0, 1.0 - cs, (1.0 - cs) / 2.0, 1.0 + al, -2.0 * cs, 1.0 - al),
                Kind::Notch => (1.0, -2.0 * cs, 1.0, 1.0 + al, -2.0 * cs, 1.0 - al),
                Kind::BandPass => (al, 0.0, -al, 1.0 + al, -2.0 * cs, 1.0 - al),
            };
            let w = 2.0 * std::f64::consts::PI * f / RATE;
            let m = |c0: f64, c1: f64, c2: f64| ((c0 + c1 * w.cos() + c2 * (2.0 * w).cos()).powi(2) + (c1 * w.sin() + c2 * (2.0 * w).sin()).powi(2)).sqrt();
            20.0 * (m(b0, b1, b2) / m(a0, a1, a2)).log10()
        };
        match b.kind {
            Kind::LowCut | Kind::HighCut => { let (q, n) = stage_q(b.slope, b.q as f64); q[..n].iter().map(|&q| one(b.kind, q)).sum() }
            k => one(k, b.q as f64),
        }
    }
    fn measure(b: BandP, f: f64) -> f64 {
        let mut p = EqP { on: true, ..Default::default() };
        p.bands[0] = b;
        let mut eq = Eq::default();
        let (mut pw_in, mut pw) = (0.0f64, 0.0f64);
        let mut n = 0usize;
        for blk in 0..800 {
            let mut l = [0.0f32; 120]; let mut r = [0.0f32; 120];
            for i in 0..120 { l[i] = (2.0 * std::f64::consts::PI * f * n as f64 / RATE).sin() as f32; r[i] = l[i]; n += 1; }
            let x = l;
            eq.process(&p, &mut l, &mut r);
            assert_eq!(l, r);
            if blk >= 400 { for i in 0..120 { pw_in += (x[i] as f64).powi(2); pw += (l[i] as f64).powi(2); } }
        }
        10.0 * (pw / pw_in).log10()
    }
    #[test]
    fn curve_shown_is_the_curve_heard() {
        for kind in [Kind::Bell, Kind::LowShelf, Kind::HighShelf, Kind::LowCut, Kind::HighCut, Kind::Notch, Kind::BandPass] {
            for (freq, gain, q, slope) in [(100.0, 9.0, 0.9, 12), (3000.0, -12.0, 3.0, 24), (9000.0, 6.0, 0.7071, 48)] {
                let b = BandP { on: true, kind, freq, gain, q, slope, ..Default::default() };
                for f in [60.0, 200.0, 1000.0, 4000.0, 12000.0] {
                    let want = rbj_db(&b, f);
                    if want < -60.0 { continue; }
                    let got = measure(b, f);
                    assert!((want - got).abs() < 0.1, "{b:?} à {f} Hz : affiché {want:.2}, mesuré {got:.2}");
                }
            }
        }
    }
    #[test]
    fn violent_sweep_stays_bounded() {
        let mut eq = Eq::default();
        let mut p = EqP { on: true, ..Default::default() };
        let mut n = 0u32; let mut peak = 0.0f32;
        for blk in 0..4000u32 {
            for (i, b) in p.bands.iter_mut().enumerate() {
                let k = [Kind::Bell, Kind::LowShelf, Kind::HighCut, Kind::LowCut, Kind::Notch][((blk / 40) as usize + i) % 5];
                *b = BandP { on: (blk / 7 + i as u32) % 3 != 0, kind: k, freq: if blk % 2 == 0 { 30.0 } else { 18000.0 }, gain: if blk % 3 == 0 { 6.0 } else { -6.0 }, q: 1.0, slope: 48, side: [Side::Both, Side::Mid, Side::Left][i % 3], dynamic: if i % 4 == 0 { -12.0 } else { 0.0 }, thr: -30.0 };
            }
            let mut l = [0.0; 120]; let mut r = [0.0; 120];
            for i in 0..120 { l[i] = ((n * 7919) % 2000) as f32 / 1000.0 - 1.0; r[i] = -l[i]; n += 1; }
            eq.process(&p, &mut l, &mut r);
            peak = l.iter().chain(&r).fold(peak, |a, x| a.max(x.abs()));
        }
        assert!(peak.is_finite() && peak < 200.0, "{peak}");
    }
    #[test]
    fn mid_side_and_dynamic_bands() {
        let mut p = EqP { on: true, ..Default::default() };
        p.bands[0] = BandP { on: true, freq: 1000.0, gain: -12.0, side: Side::Mid, ..Default::default() };
        let go = |p: &EqP, a: f32, inv: f32| { let mut e = Eq::default(); let (mut n, mut pk) = (0, 0.0f32); for b in 0..600 { let mut l = [0.0f32; 120]; for s in &mut l { *s = a * (2.0 * std::f32::consts::PI * 1000.0 * (n % 48) as f32 / 48000.0).sin(); n += 1; } let mut r = l.map(|x| x * inv); e.process(p, &mut l, &mut r); if b > 400 { pk = l.iter().fold(pk, |m, x| m.max(x.abs())); } } 20.0 * (pk / a).log10() };
        assert!((go(&p, 0.1, 1.0) + 12.0).abs() < 0.2);   // centre : baissé
        assert!(go(&p, 0.1, -1.0).abs() < 0.2);           // côtés : intacts
        p.bands[0] = BandP { on: true, freq: 1000.0, gain: 0.0, dynamic: -10.0, thr: -30.0, ..Default::default() };
        assert!(go(&p, 0.01, 1.0).abs() < 0.2);           // sous le seuil : rien
        assert!((go(&p, 0.5, 1.0) + 10.0).abs() < 0.5, "{}", go(&p, 0.5, 1.0));
    }
}
