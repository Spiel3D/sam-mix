//! Effets : hauteur de voix, niveau automatique, saturation, largeur stéréo, écho, réverbération, mesure LUFS.
use super::{coef, db_to_lin};
const SR: f32 = crate::RATE as f32;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct LevelP { pub on: bool, pub target: f32, pub max: f32, pub speed: f32 }
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct EchoP { pub on: bool, pub time: f32, pub feedback: f32, pub tone: f32, pub mix: f32, pub ping: bool }
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct VerbP { pub on: bool, pub size: f32, pub damp: f32, pub pre: f32, pub mix: f32 }

/// Suit le niveau moyen de la voix et le ramène doucement vers la cible. Ne remonte pas le silence.
#[derive(Default)]
pub struct Level { pow: f32, g: f32 }
impl Level {
    pub fn process(&mut self, p: &LevelP, l: &mut [f32], r: &mut [f32]) -> f32 {
        if !p.on && self.g.abs() < 0.01 { self.g = 0.0; return 0.0; }
        let e = l.iter().zip(r.iter()).map(|(a, b)| a * a + b * b).sum::<f32>() / (2.0 * l.len() as f32);
        let blk = SR / l.len() as f32;
        self.pow += (e - self.pow) * coef(200.0, blk);
        let lv = 10.0 * self.pow.max(1e-12).log10();
        let from = self.g;
        if !p.on { self.g += (0.0 - self.g) * coef(100.0, blk); }
        else if lv > -52.0 { let t = (p.target - lv).clamp(-p.max, p.max); self.g += (t - self.g) * coef(p.speed.max(50.0), blk); }
        let (a, b) = (db_to_lin(from), db_to_lin(self.g));
        let d = (b - a) / l.len() as f32;
        let mut g = a;
        for (x, y) in l.iter_mut().zip(r.iter_mut()) { g += d; *x *= g; *y *= g; }
        self.g
    }
}

pub fn saturate(drive: f32, l: &mut [f32], r: &mut [f32]) {
    if drive <= 0.0 { return; }
    let k = 1.0 + drive * 7.0;
    // Gain compensé pour un signal vers -12 dB : plus de grain, pas plus de volume.
    let c = 0.25 / (k * 0.25).tanh();
    let m = drive.min(1.0).sqrt();
    for x in l.iter_mut().chain(r.iter_mut()) { *x += ((*x * k).tanh() * c - *x) * m; }
}
pub fn width(w: f32, l: &mut [f32], r: &mut [f32]) {
    if (w - 1.0).abs() < 1e-4 { return; }
    for (a, b) in l.iter_mut().zip(r.iter_mut()) { let (m, s) = ((*a + *b) * 0.5, (*a - *b) * 0.5 * w); *a = m + s; *b = m - s; }
}

/// Change la hauteur sans changer la vitesse : deux têtes de lecture qui se relaient en fondu.
pub struct Pitch { buf: Vec<[f32; 2]>, w: usize, ph: f32, active: bool }
impl Default for Pitch { fn default() -> Self { Pitch { buf: vec![[0.0; 2]; 4096], w: 0, ph: 0.0, active: false } } }
impl Pitch {
    pub fn process(&mut self, on: bool, semis: f32, l: &mut [f32], r: &mut [f32]) {
        if !on || semis.abs() < 0.01 { self.active = false; return; }
        if !self.active { self.buf.fill([0.0; 2]); self.active = true; }
        const WIN: f32 = 1920.0; // 40 ms
        let step = (1.0 - 2f32.powf(semis / 12.0)) / WIN;
        let n = self.buf.len();
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            self.buf[self.w] = [*a, *b];
            let mut o = [0.0; 2];
            for k in 0..2 {
                let ph = (self.ph + k as f32 * 0.5).fract();
                let g = (ph * std::f32::consts::PI).sin().powi(2);
                let d = ph * WIN + 2.0;
                let i = d as usize; let f = d - i as f32;
                let (x, y) = (self.buf[(self.w + n - i) % n], self.buf[(self.w + n - i - 1) % n]);
                for c in 0..2 { o[c] += (x[c] + (y[c] - x[c]) * f) * g; }
            }
            *a = o[0]; *b = o[1];
            self.w = (self.w + 1) % n;
            self.ph = (self.ph + step).rem_euclid(1.0);
        }
    }
}

const ECHO: usize = 96_000;
pub struct Echo { buf: Vec<[f32; 2]>, w: usize, lp: [f32; 2], wet: f32, time: f32, tail: u32 }
impl Default for Echo { fn default() -> Self { Echo { buf: vec![[0.0; 2]; ECHO], w: 0, lp: [0.0; 2], wet: 0.0, time: 0.0, tail: 0 } } }
impl Echo {
    pub fn silence(&mut self) { if self.tail > 0 { self.buf.fill([0.0; 2]); self.tail = 0; } self.lp = [0.0; 2]; self.wet = 0.0; }
    pub fn process(&mut self, p: &EchoP, l: &mut [f32], r: &mut [f32]) {
        let t = if p.on { p.mix } else { 0.0 };
        if t == 0.0 && self.wet < 1e-4 { if self.tail > 0 { self.buf.fill([0.0; 2]); self.tail = 0; } self.wet = 0.0; return; }
        self.tail = 1;
        let want = (p.time * 0.001 * SR).clamp(48.0, ECHO as f32 - 4.0);
        if self.time == 0.0 { self.time = want; }
        let k = coef(1000.0 / (6.283 * p.tone.clamp(200.0, 20000.0)), SR);
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            self.time += (want - self.time) * 0.0004;
            self.wet += (t - self.wet) * 0.002;
            let i = self.time as usize; let f = self.time - i as f32;
            let (x, y) = (self.buf[(self.w + ECHO - i) % ECHO], self.buf[(self.w + ECHO - i - 1) % ECHO]);
            let d = [x[0] + (y[0] - x[0]) * f, x[1] + (y[1] - x[1]) * f];
            for c in 0..2 { self.lp[c] += (d[c] - self.lp[c]) * k; }
            let fb = p.feedback.clamp(0.0, 0.95);
            // Ping-pong : l'entrée arrive à gauche et rebondit d'un côté à l'autre.
            self.buf[self.w] = if p.ping { [(*a + *b) * 0.5 + self.lp[1] * fb, self.lp[0] * if fb > 0.0 { fb.max(0.7) } else { 0.7 }] } else { [*a + self.lp[0] * fb, *b + self.lp[1] * fb] };
            self.w = (self.w + 1) % ECHO;
            *a += self.lp[0] * self.wet; *b += self.lp[1] * self.wet;
        }
    }
}

/// Réverbération de Schroeder-Moorer (structure « Freeverb »).
struct Line { b: Vec<f32>, i: usize, lp: f32 }
impl Line {
    fn new(n: usize) -> Self { Line { b: vec![0.0; n], i: 0, lp: 0.0 } }
    #[inline] fn comb(&mut self, x: f32, fb: f32, damp: f32) -> f32 { let y = self.b[self.i]; self.lp = y + (self.lp - y) * damp; self.b[self.i] = x + self.lp * fb; self.i += 1; if self.i == self.b.len() { self.i = 0; } y }
    #[inline] fn pass(&mut self, x: f32) -> f32 { let y = self.b[self.i]; self.b[self.i] = x + y * 0.5; self.i += 1; if self.i == self.b.len() { self.i = 0; } y - x }
    fn clear(&mut self) { self.b.fill(0.0); self.lp = 0.0; }
}
pub struct Verb { combs: [Vec<Line>; 2], alls: [Vec<Line>; 2], pre: Vec<f32>, w: usize, wet: f32, dirty: bool }
impl Default for Verb {
    fn default() -> Self {
        let mk = |v: &[usize], s: usize| v.iter().map(|n| Line::new((n + s) * 480 / 441)).collect::<Vec<_>>();
        const C: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
        const A: [usize; 4] = [556, 441, 341, 225];
        Verb { combs: [mk(&C, 0), mk(&C, 23)], alls: [mk(&A, 0), mk(&A, 23)], pre: vec![0.0; 9600], w: 0, wet: 0.0, dirty: false }
    }
}
impl Verb {
    pub fn silence(&mut self) { if self.dirty { self.combs.iter_mut().chain(self.alls.iter_mut()).flatten().for_each(Line::clear); self.pre.fill(0.0); self.dirty = false; } self.wet = 0.0; }
    pub fn process(&mut self, p: &VerbP, l: &mut [f32], r: &mut [f32]) {
        let t = if p.on { p.mix } else { 0.0 };
        if t == 0.0 && self.wet < 1e-4 {
            if self.dirty { self.combs.iter_mut().chain(self.alls.iter_mut()).flatten().for_each(Line::clear); self.pre.fill(0.0); self.dirty = false; }
            self.wet = 0.0; return;
        }
        self.dirty = true;
        let (fb, damp) = (0.7 + p.size.clamp(0.0, 1.0) * 0.28, p.damp.clamp(0.0, 1.0) * 0.6);
        let n = self.pre.len(); let d = ((p.pre * 48.0) as usize).min(n - 1);
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            self.wet += (t - self.wet) * 0.002;
            self.pre[self.w] = (*a + *b) * 0.015;
            let x = self.pre[(self.w + n - d) % n];
            self.w = (self.w + 1) % n;
            for (c, o) in [&mut *a, &mut *b].into_iter().enumerate() {
                let mut y = 0.0;
                for k in &mut self.combs[c] { y += k.comb(x, fb, damp); }
                for k in &mut self.alls[c] { y = k.pass(y); }
                *o += y * self.wet * 3.0;
            }
        }
    }
}

/// Volume perçu « court terme » (3 s) selon la norme ITU-R BS.1770.
pub struct Lufs { s: [[f64; 4]; 2], e: Vec<f64>, i: usize, sum: f64 }
impl Default for Lufs { fn default() -> Self { Lufs { s: [[0.0; 4]; 2], e: vec![0.0; 1200], i: 0, sum: 0.0 } } }
impl Lufs {
    /// Énergie pondérée du bloc.
    pub fn energy(&mut self, l: &[f32], r: &[f32]) -> f64 {
        const A: [f64; 5] = [1.53512485958697, -2.69169618940638, 1.19839281085285, -1.69065929318241, 0.73248077421585];
        const B: [f64; 5] = [1.0, -2.0, 1.0, -1.99004745483398, 0.99007225036621];
        let mut e = 0.0;
        for (x, s) in [l, r].into_iter().zip(&mut self.s) {
            for v in x {
                let v = *v as f64;
                let y = A[0] * v + s[0]; s[0] = A[1] * v - A[3] * y + s[1]; s[1] = A[2] * v - A[4] * y;
                let z = B[0] * y + s[2]; s[2] = B[1] * y - B[3] * z + s[3]; s[3] = B[2] * y - B[4] * z;
                e += z * z;
            }
        }
        e / l.len() as f64
    }
    pub fn process(&mut self, l: &[f32], r: &[f32]) -> f32 {
        let e = self.energy(l, r);
        if !e.is_finite() { *self = Self::default(); return -99.0; }
        self.sum += e - self.e[self.i]; self.e[self.i] = e; self.i += 1;
        if self.i == self.e.len() { self.i = 0; self.sum = self.e.iter().sum(); }
        (-0.691 + 10.0 * (self.sum / self.e.len() as f64).max(1e-10).log10()) as f32
    }
}

/// Générateur de test.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Wave { #[default] Sine, Square, Saw, Pink, White, Sweep }
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct GenP { pub wave: Wave, pub freq: f32 }
pub struct Gen { ph: f64, f: f64, seed: u32, pk: [f32; 7], t: f64 }
impl Default for Gen { fn default() -> Self { Gen { ph: 0.0, f: 0.0, seed: 0x1234_5678, pk: [0.0; 7], t: 0.0 } } }
impl Gen {
    pub fn fill(&mut self, p: &GenP, out: &mut [f32]) {
        for f in out.chunks_exact_mut(2) {
            let want = if p.wave == Wave::Sweep { self.t = (self.t + 1.0 / (SR as f64 * 12.0)).fract(); 20.0 * 1000f64.powf(self.t) } else { p.freq as f64 };
            self.f = if self.f == 0.0 || p.wave == Wave::Sweep { want } else { self.f + (want - self.f) * 0.001 };
            let dt = self.f / SR as f64;
            self.ph = (self.ph + dt).fract();
            // Correction « polyBLEP » : adoucit les sauts du carré et de la dent de scie (moins de repliement).
            let blep = |t: f64| if t < dt { let x = t / dt; x + x - x * x - 1.0 } else if t > 1.0 - dt { let x = (t - 1.0) / dt; x * x + x + x + 1.0 } else { 0.0 };
            let mut noise = || { self.seed ^= self.seed << 13; self.seed ^= self.seed >> 17; self.seed ^= self.seed << 5; self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0 };
            // Niveau de référence : -18 dB environ, pour ne surprendre personne.
            let v = match p.wave {
                Wave::Sine | Wave::Sweep => (self.ph * std::f64::consts::TAU).sin() as f32 * 0.178,
                Wave::Square => (if self.ph < 0.5 { 1.0 } else { -1.0 } + blep(self.ph) - blep((self.ph + 0.5).fract())) as f32 * 0.126,
                Wave::Saw => (2.0 * self.ph - 1.0 - blep(self.ph)) as f32 * 0.2,
                Wave::White => noise() * 0.2,
                Wave::Pink => {
                    let w = noise(); let b = &mut self.pk;
                    b[0] = 0.99886 * b[0] + w * 0.0555179; b[1] = 0.99332 * b[1] + w * 0.0750759; b[2] = 0.969 * b[2] + w * 0.153852; b[3] = 0.8665 * b[3] + w * 0.3104856; b[4] = 0.55 * b[4] + w * 0.5329522; b[5] = -0.7616 * b[5] - w * 0.016898;
                    let y = b.iter().sum::<f32>() + w * 0.5362; b[6] = w * 0.115926; y * 0.06
                }
            };
            f[0] = v; f[1] = v;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sine(f: f32, a: f32, n: &mut usize) -> [f32; 120] { let mut b = [0.0; 120]; for s in &mut b { *s = a * (6.283_185_5 * ((f as f64 * *n as f64 / 48000.0).fract() as f32)).sin(); *n += 1; } b }
    fn rms_db(x: &[f32]) -> f32 { 10.0 * (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).log10() }
    #[test]
    fn lufs_matches_the_standard() {
        // Norme : sinus 997 Hz à pleine échelle sur un canal = -3,01 LUFS ; sur deux canaux = 0,00
        let mut m = Lufs::default(); let (mut n, mut v) = (0, 0.0);
        for _ in 0..2400 { let l = sine(997.0, 1.0, &mut n); v = m.process(&l, &[0.0; 120]); }
        assert!((v + 3.01).abs() < 0.05, "{v}");
    }
    #[test]
    fn auto_level_reaches_target() {
        for a in [0.02, 0.3] {
            let mut g = Level::default(); let p = LevelP { on: true, target: -20.0, max: 24.0, speed: 400.0 }; let mut n = 0; let mut out = 0.0;
            for _ in 0..4000 { let mut l = sine(300.0, a, &mut n); let mut r = l; g.process(&p, &mut l, &mut r); out = rms_db(&l); }
            let mut l = vec![]; for _ in 0..40 { let mut x = sine(300.0, a, &mut n); let mut r = x; g.process(&p, &mut x, &mut r); l.extend_from_slice(&x); }
            assert!((rms_db(&l) + 20.0).abs() < 0.7, "{a} : {} ({out})", rms_db(&l));
        }
    }
    #[test]
    fn pitch_moves_the_frequency() {
        for (s, want) in [(12.0, 880.0), (-12.0, 220.0), (7.0, 659.3)] {
            let mut p = Pitch::default(); let mut n = 0; let mut y = vec![];
            for _ in 0..1600 { let mut l = sine(440.0, 0.5, &mut n); let mut r = l; p.process(true, s, &mut l, &mut r); y.extend_from_slice(&l); }
            let y = &y[96000..192000];
            let e = |f: f32| { let (mut a, mut b) = (0.0f64, 0.0f64); for (i, v) in y.iter().enumerate() { let (s, c) = (std::f64::consts::TAU * f as f64 * i as f64 / 48000.0).sin_cos(); a += *v as f64 * s; b += *v as f64 * c; } a.hypot(b) };
            let peak = (100..1200).max_by(|a, b| e(*a as f32).total_cmp(&e(*b as f32))).unwrap() as f32;
            assert!((peak - want).abs() < 30.0, "{s} demi-tons : {peak} Hz");
        }
    }
    #[test]
    fn echo_time_and_reverb_decay() {
        let mut e = Echo::default(); let p = EchoP { on: true, time: 100.0, feedback: 0.5, tone: 20000.0, mix: 1.0, ping: false }; let mut y = vec![];
        for b in 0..400 { let mut l = [0.0; 120]; if b == 100 { l[0] = 1.0; } let mut r = l; e.process(&p, &mut l, &mut r); y.extend_from_slice(&l); }
        let at = (12100..20000).max_by(|a, b| y[*a].total_cmp(&y[*b])).unwrap(); assert!((at as i32 - 16800).abs() <= 2, "{at}");
        for size in [0.0, 0.5, 1.0] {
            let mut v = Verb::default(); let p = VerbP { on: true, size, damp: 0.3, pre: 10.0, mix: 1.0 }; let (mut early, mut late) = (0.0f32, 0.0f32);
            for b in 0..4000 { let mut l = [0.0; 120]; if b == 50 { l = [0.5; 120]; } let mut r = l; v.process(&p, &mut l, &mut r); let e: f32 = l.iter().map(|x| x * x).sum(); if (60..100).contains(&b) { early += e } if b > 3900 { late += e } assert!(l.iter().all(|x| x.abs() < 4.0)); }
            assert!(early > 1e-6 && late < early * 0.2, "{size}: {early} {late}");
        }
    }
    #[test]
    fn saturation_keeps_level() { let mut n = 0; let mut l = vec![]; for _ in 0..40 { let mut x = sine(300.0, 0.25, &mut n); let mut r = x; saturate(1.0, &mut x, &mut r); l.extend_from_slice(&x); } assert!((rms_db(&l) - (-15.05)).abs() < 3.0, "{}", rms_db(&l)); }
}
