use super::{coef, db_to_lin, eq::{Kind, Svf}, lin_to_db};
const SR: f32 = crate::RATE as f32;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct GateP { pub on: bool, pub threshold: f32, pub range: f32, pub attack: f32, pub hold: f32, pub release: f32 }
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct CompP { pub on: bool, pub threshold: f32, pub ratio: f32, pub knee: f32, pub attack: f32, pub release: f32, pub makeup: f32, pub mix: f32 }
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct DeessP { pub on: bool, pub freq: f32, pub threshold: f32, pub range: f32 }
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct LimP { pub on: bool, pub ceiling: f32, pub release: f32 }

/// Porte de bruit avec hystérésis de 4 dB. Renvoie l'atténuation finale en dB (≤ 0).
#[derive(Default)]
pub struct Gate { env: f32, open: bool, hold: f32, g: f32 }
impl Gate {
    pub fn process(&mut self, p: &GateP, l: &mut [f32], r: &mut [f32]) -> f32 {
        let floor = if p.on { db_to_lin(p.range.min(0.0)) } else { 1.0 };
        if !p.on && self.g >= 0.9999 { self.g = 1.0; self.open = true; return 0.0; }
        let (on, off) = (db_to_lin(p.threshold), db_to_lin(p.threshold - 4.0));
        let (ca, cr, ce) = (coef(p.attack, SR), coef(p.release, SR), coef(12.0, SR));
        let hold = p.hold * 0.001 * SR;
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            let x = a.abs().max(b.abs());
            self.env = if x > self.env { x } else { self.env + (x - self.env) * ce };
            if self.env > on { self.open = true; self.hold = hold; }
            else if self.env < off { if self.hold > 0.0 { self.hold -= 1.0 } else { self.open = false } }
            let t = if self.open || !p.on { 1.0 } else { floor };
            self.g += (t - self.g) * if t > self.g { ca } else { cr };
            *a *= self.g; *b *= self.g;
        }
        lin_to_db(self.g).min(0.0)
    }
}

/// Courbe statique du compresseur : réduction en dB (≤ 0) pour un niveau d'entrée en dB.
pub fn comp_curve(p: &CompP, x: f32) -> f32 {
    let s = 1.0 / p.ratio.max(1.0) - 1.0;
    let d = x - p.threshold;
    let k = p.knee.max(0.01);
    if 2.0 * d < -k { 0.0 } else if 2.0 * d > k { s * d } else { s * (d + k / 2.0).powi(2) / (2.0 * k) }
}

#[derive(Default)]
pub struct Comp { gr: f32, wet: f32 }
impl Comp {
    pub fn process(&mut self, p: &CompP, l: &mut [f32], r: &mut [f32]) -> f32 {
        let target = if p.on { p.mix.clamp(0.0, 1.0) } else { 0.0 };
        if target == 0.0 && self.wet < 1e-4 { self.wet = 0.0; self.gr = 0.0; return 0.0; }
        let (ca, cr, cw) = (coef(p.attack, SR), coef(p.release, SR), coef(8.0, SR));
        let mut lo = 0.0f32;
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            let t = comp_curve(p, lin_to_db(a.abs().max(b.abs())));
            self.gr += (t - self.gr) * if t < self.gr { ca } else { cr };
            self.wet += (target - self.wet) * cw;
            let g = 1.0 + (db_to_lin(self.gr + p.makeup) - 1.0) * self.wet;
            *a *= g; *b *= g;
            lo = lo.min(self.gr);
        }
        if p.on { lo } else { 0.0 }
    }
}

/// Dé-esseur : un plateau aigu dynamique, qui ne bouge que quand les « s » dépassent le seuil.
#[derive(Default)]
pub struct Deess { hp: Svf, shelf: Svf, f: f32, env: f32, gr: f32, set: f32 }
impl Deess {
    pub fn process(&mut self, p: &DeessP, l: &mut [f32], r: &mut [f32]) -> f32 {
        if !p.on && self.gr > -0.01 { self.gr = 0.0; self.f = 0.0; return 0.0; }
        if self.f != p.freq {
            if self.f == 0.0 { self.hp.reset(); self.shelf.reset(); self.env = 0.0; }
            self.f = p.freq; self.set = 1.0;
            self.hp.set(Kind::LowCut, p.freq, 0.0, 0.7071);
        }
        let (ce, ca, cr) = (coef(8.0, SR), coef(1.0, SR), coef(60.0, SR));
        let mut lo = 0.0f32;
        for (i, (a, b)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
            if i % 8 == 0 && (self.gr - self.set).abs() > 0.02 { self.set = self.gr; self.shelf.set(Kind::HighShelf, p.freq * 0.8, self.gr, 0.7071); }
            let x = self.hp.tick(0, *a).abs().max(self.hp.tick(1, *b).abs());
            self.env = if x > self.env { x } else { self.env + (x - self.env) * ce };
            let over = lin_to_db(self.env) - p.threshold;
            let t = if p.on && over > 0.0 { (-over * 0.75).max(p.range.min(0.0)) } else { 0.0 };
            self.gr += (t - self.gr) * if t < self.gr { ca } else { cr };
            *a = self.shelf.tick(0, *a); *b = self.shelf.tick(1, *b);
            lo = lo.min(self.gr);
        }
        lo
    }
}

/// Limiteur à anticipation (1,5 ms) : le plafond n'est jamais dépassé.
const LOOK: usize = 72;
pub struct Limiter { dl: [f32; LOOK], dr: [f32; LOOK], t: [f32; LOOK], h: [f32; LOOK], sum: f64, rel: f32, i: usize, busy: usize, #[cfg(test)] over: f32 }
impl Default for Limiter {
    fn default() -> Self { Limiter { dl: [0.0; LOOK], dr: [0.0; LOOK], t: [1.0; LOOK], h: [1.0; LOOK], sum: LOOK as f64, rel: 1.0, i: 0, busy: 0, #[cfg(test)] over: 0.0 } }
}
impl Limiter {
    pub fn process(&mut self, p: &LimP, l: &mut [f32], r: &mut [f32]) -> f32 {
        let c = db_to_lin(p.ceiling);
        let cr = coef(p.release, SR);
        let mut lo = 1.0f32;
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            let i = self.i;
            let x = a.abs().max(b.abs());
            self.t[i] = if p.on && x > c { c / x } else { 1.0 };
            // Balayage seulement si une crête est passée dans les 1,5 ms précédentes.
            if self.t[i] < 1.0 { self.busy = LOOK; }
            let m = if self.busy > 0 { self.busy -= 1; self.t.iter().fold(1.0f32, |m, v| m.min(*v)) } else { 1.0 };
            self.rel = if m < self.rel { m } else { self.rel + (m - self.rel) * cr };
            self.sum += self.rel as f64 - self.h[i] as f64;
            self.h[i] = self.rel;
            let n = (i + 1) % LOOK;
            // Lecture du plus ancien échantillon : retard LOOK-1.
            self.dl[i] = *a; self.dr[i] = *b;
            let g = (self.sum / LOOK as f64) as f32;
            *a = self.dl[n] * g; *b = self.dr[n] * g;
            #[cfg(test)] { self.over = self.over.max(a.abs().max(b.abs()) - c); }
            if p.on { *a = a.clamp(-c, c); *b = b.clamp(-c, c); }
            lo = lo.min(g);
            self.i = n;
            if n == 0 { self.sum = self.h.iter().map(|v| *v as f64).sum(); }
        }
        lin_to_db(lo).min(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sine(amp: f32, f: f32, n: &mut usize) -> [f32; 120] {
        let mut b = [0.0; 120];
        for s in &mut b { *s = amp * (2.0 * std::f32::consts::PI * f * (*n % 48000) as f32 / SR).sin(); *n += 1; }
        b
    }
    fn peak(b: &[f32]) -> f32 { b.iter().fold(0.0, |a, x| a.max(x.abs())) }

    #[test]
    fn limiter_never_exceeds_and_is_transparent_below() {
        let p = LimP { on: true, ceiling: -1.0, release: 80.0 };
        let mut lim = Limiter::default();
        let c = db_to_lin(-1.0);
        let mut seed = 1u32;
        for blk in 0..8000 {
            let amp = if (blk / 100) % 2 == 0 { 0.4 } else { 6.0 };
            let mut l = [0.0; 120]; let mut r = [0.0; 120];
            for i in 0..120 { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); l[i] = amp * (seed as f32 / u32::MAX as f32 * 2.0 - 1.0); r[i] = l[i] * 0.5; }
            lim.process(&p, &mut l, &mut r);
            assert!(peak(&l) <= c + 1e-6);
        }
        assert!(lim.over < 1e-5, "le calcul seul doit suffire, sans écrêtage : {}", lim.over);
        let mut lim = Limiter::default();
        let (mut n, mut hist) = (0, vec![]);
        let mut out = vec![];
        for _ in 0..50 { let mut l = sine(0.5, 440.0, &mut n); hist.extend_from_slice(&l); let mut r = l; lim.process(&p, &mut l, &mut r); out.extend_from_slice(&l); }
        for i in 200..5000 { assert!((out[i] - hist[i - (LOOK - 1)]).abs() < 1e-5); }
    }
    #[test]
    fn compressor_reaches_its_curve() {
        let p = CompP { on: true, threshold: -20.0, ratio: 4.0, knee: 0.0, attack: 0.05, release: 400.0, makeup: 0.0, mix: 1.0 };
        assert!((comp_curve(&p, -8.0) + 9.0).abs() < 1e-3);
        let mut c = Comp::default();
        let mut n = 0; let mut pk = 0.0;
        for b in 0..800 { let mut l = sine(db_to_lin(-8.0), 1000.0, &mut n); let mut r = l; c.process(&p, &mut l, &mut r); if b > 700 { pk = peak(&l).max(pk); } }
        assert!((lin_to_db(pk) + 17.0).abs() < 1.0, "{}", lin_to_db(pk));
    }
    #[test]
    fn gate_closes_and_opens() {
        let p = GateP { on: true, threshold: -40.0, range: -60.0, attack: 1.0, hold: 50.0, release: 80.0 };
        let mut g = Gate::default(); let mut n = 0;
        let mut gr = 0.0;
        for _ in 0..800 { let mut l = sine(db_to_lin(-55.0), 300.0, &mut n); let mut r = l; gr = g.process(&p, &mut l, &mut r); }
        assert!(gr < -50.0, "{gr}");
        for _ in 0..20 { let mut l = sine(db_to_lin(-12.0), 300.0, &mut n); let mut r = l; gr = g.process(&p, &mut l, &mut r); }
        assert!(gr > -0.1, "{gr}");
    }
    #[test]
    fn deesser_hits_s_not_voice() {
        let p = DeessP { on: true, freq: 5500.0, threshold: -30.0, range: -12.0 };
        for (f, lo, hi) in [(400.0, -0.3, 0.3), (8000.0, -13.0, -6.0)] {
            let mut d = Deess::default(); let mut n = 0; let mut pk = 0.0;
            for b in 0..400 { let mut l = sine(0.3, f, &mut n); let mut r = l; d.process(&p, &mut l, &mut r); if b > 300 { pk = peak(&l).max(pk); } }
            let g = lin_to_db(pk / 0.3);
            assert!(g > lo && g < hi, "{f} Hz : {g}");
        }
    }
}
