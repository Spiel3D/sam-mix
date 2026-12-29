//! Anti-écho : retire du micro ce qui sort des enceintes.
//! Un filtre apprend le trajet enceintes -> pièce -> micro, puis un masque léger efface ce qui reste.
//! Tout tient dans moins de 1 Mo, et une seule entrée à la fois l'utilise.
use crate::BLOCK;
#[cfg(test)]
use crate::RATE;
use rustfft::{num_complex::Complex, Fft, FftPlanner};
use std::sync::Arc;

type C = Complex<f32>;
const N: usize = BLOCK;
const F: usize = N * 2;
/// Fréquences utiles de la transformée (la moitié, plus une).
const K: usize = N + 1;
/// 250 ms de mémoire : le retard des cartes son plus l'écho de la pièce.
const P: usize = 100;
const Z: C = C { re: 0.0, im: 0.0 };

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct AecP { pub on: bool, /** Sortie écoutée sur les enceintes. */ pub from: usize, /** 0 à 1 : force du masque. */ pub amount: f32 }

pub struct Aec {
    fwd: Arc<dyn Fft<f32>>, inv: Arc<dyn Fft<f32>>, scratch: Vec<C>, buf: Vec<C>,
    /// Son des enceintes (gauche, droite), par bloc, le plus récent en `at`.
    x: Vec<C>, w: Vec<C>, at: usize, turn: usize,
    last: [[f32; N]; 2], prop: [f32; P],
    e2: [f32; K], y2: [f32; K], pey: f32, pyy: f32, leak: f32, learned: f32, bad: u32, slow: [f32; 2],
    win: [f32; F], ein: [[f32; N]; 2], yin: [f32; N], tail: [[f32; N]; 2], g: [f32; K], ys: [f32; K],
    run: bool,
    /// Atténuation de l'écho mesurée, en dB : pour l'affichage.
    pub cut: f32,
}
impl Default for Aec {
    fn default() -> Self {
        let mut p = FftPlanner::new(); let (fwd, inv) = (p.plan_fft_forward(F), p.plan_fft_inverse(F));
        let n = fwd.get_inplace_scratch_len().max(inv.get_inplace_scratch_len());
        Aec { fwd, inv, scratch: vec![Z; n], buf: vec![Z; F], x: vec![Z; P * K * 2], w: vec![Z; P * K * 2], at: 0, turn: 0, last: [[0.0; N]; 2], prop: [1.0 / P as f32; P], e2: [0.0; K], y2: [0.0; K], pey: 1.0, pyy: 1.0, leak: 0.0, learned: 0.0, bad: 0, slow: [0.0; 2],
            win: std::array::from_fn(|i| (std::f32::consts::PI * (i as f32 + 0.5) / F as f32).sin()), ein: [[0.0; N]; 2], yin: [0.0; N], tail: [[0.0; N]; 2], g: [1.0; K], ys: [0.0; K], run: false, cut: 0.0 }
    }
}
impl Aec {
    /// Oublie tout sans rien allouer.
    pub fn reset(&mut self) {
        self.x.fill(Z); self.w.fill(Z); self.last = [[0.0; N]; 2]; self.prop = [1.0 / P as f32; P]; self.e2 = [0.0; K]; self.y2 = [0.0; K]; self.pey = 1.0; self.pyy = 1.0; self.leak = 0.0; self.learned = 0.0; self.bad = 0; self.slow = [0.0; 2];
        self.ein = [[0.0; N]; 2]; self.yin = [0.0; N]; self.tail = [[0.0; N]; 2]; self.g = [1.0; K]; self.ys = [0.0; K]; self.cut = 0.0; self.run = false;
    }
    /// Réels -> spectre : `a` puis `b` bout à bout, laissés dans `buf`.
    fn ahead(&mut self, a: impl Iterator<Item = f32>) { for (c, v) in self.buf.iter_mut().zip(a) { *c = C { re: v, im: 0.0 }; } self.fwd.process_with_scratch(&mut self.buf, &mut self.scratch); }
    /// Spectre (moitié) -> réels, laissés dans `buf`.
    fn back(&mut self) {
        for k in 1..N { self.buf[F - k] = self.buf[k].conj(); } self.buf[0].im = 0.0; self.buf[N].im = 0.0;
        self.inv.process_with_scratch(&mut self.buf, &mut self.scratch); for c in &mut self.buf { *c = *c / F as f32; }
    }
    /// `far` : ce qui vient de partir vers les enceintes. `l`, `r` : le micro, nettoyé sur place (2,5 ms de retard).
    pub fn process(&mut self, p: &AecP, far: &[[f32; N]; 2], l: &mut [f32; N], r: &mut [f32; N]) {
        if !p.on { if self.run { self.reset(); } return; }
        self.run = true;
        // 1. Le son des enceintes entre dans la mémoire.
        self.at = (self.at + P - 1) % P;
        let mut sxx = 0.0;
        for c in 0..2 {
            let old = self.last[c]; self.ahead(old.into_iter().chain(far[c]));
            let o = (c * P + self.at) * K; self.x[o..o + K].copy_from_slice(&self.buf[..K]);
            sxx += far[c].iter().map(|v| v * v).sum::<f32>(); self.last[c] = far[c];
        }
        // 2. Écho prévu : la mémoire passée dans le trajet appris.
        let mut y = [Z; K];
        for c in 0..2 { for q in 0..P {
            let (o, u) = ((c * P + (self.at + q) % P) * K, (c * P + q) * K);
            for ((y, x), w) in y.iter_mut().zip(&self.x[o..o + K]).zip(&self.w[u..u + K]) { y.re += x.re * w.re - x.im * w.im; y.im += x.re * w.im + x.im * w.re; }
        } }
        self.buf[..K].copy_from_slice(&y); self.back();
        let echo: [f32; N] = std::array::from_fn(|i| self.buf[N + i].re);
        let mono = l == r; let d: [f32; N] = std::array::from_fn(|i| (l[i] + r[i]) * 0.5);
        let e: [f32; N] = std::array::from_fn(|i| d[i] - echo[i]);
        let (sdd, see, syy) = (en(&d), en(&e), en(&echo));
        // Le filtre ajoute au lieu d'enlever : il s'est trompé, on repart de zéro.
        for (a, v) in self.slow.iter_mut().zip([sdd, see]) { *a += (v - *a) * 0.02; }
        if self.slow[1] > self.slow[0] * 1.5 + 1e-6 { self.bad += 1; } else { self.bad = self.bad.saturating_sub(1); }
        if self.bad > 80 || !see.is_finite() { self.reset(); self.run = true; return; }
        // 3. Combien d'écho reste-t-il ? On compare les variations de l'écho prévu et du reste.
        self.ahead([0.0; N].into_iter().chain(e)); let err: [C; K] = std::array::from_fn(|k| self.buf[k]);
        self.ahead([0.0; N].into_iter().chain(echo)); let yf: [f32; K] = std::array::from_fn(|k| self.buf[k].norm_sqr());
        let (mut pey, mut pyy) = (0.0, 0.0);
        for k in 0..K { let ef = err[k].norm_sqr(); let (de, dy) = (ef - self.e2[k], yf[k] - self.y2[k]); pey += de * dy; pyy += dy * dy; self.e2[k] += (ef - self.e2[k]) * 0.02; self.y2[k] += (yf[k] - self.y2[k]) * 0.02; }
        let (pyy, pey) = (pyy.sqrt().max(1e-12), pey / pyy.sqrt().max(1e-12));
        let a = (0.02 * syy / (see + 1e-9)).min(0.01);
        self.pey += (pey - self.pey) * a; self.pyy += (pyy - self.pyy) * a; self.pyy = self.pyy.max(1e-9); self.pey = self.pey.clamp(0.005 * self.pyy, self.pyy); self.leak = self.pey / self.pyy;
        let rer = ((0.0001 * sxx + 3.0 * self.leak * syy) / (see + 1e-9)).min(0.5);
        // 4. Le trajet se corrige, d'autant plus vite que c'est bien l'écho qu'on entend et pas une voix.
        if sxx > 1e-6 {
            let early = self.learned < 1.0; if early { self.learned += (0.25 * sxx / (see + 1e-9)).min(0.25) * 0.01; }
            // Énergie entendue sur toute la mémoire, pondérée par l'importance de chaque moment du trajet : le pas est toujours juste.
            let mut pow = [0.0f32; K];
            for c in 0..2 { for q in 0..P { let o = (c * P + (self.at + q) % P) * K; let g = self.prop[q]; for (p, x) in pow.iter_mut().zip(&self.x[o..o + K]) { *p += g * x.norm_sqr(); } } }
            let floor = pow.iter().sum::<f32>() / K as f32 * 0.003 + 1e-7;
            let step: [C; K] = std::array::from_fn(|k| {
                let ef = err[k].norm_sqr() + 1e-9;
                let m = if early { (0.25 * sxx / (see + 1e-9)).min(0.25) } else { ((0.7 * (self.leak * yf[k]).min(0.5 * ef) + 0.3 * rer * ef) / ef).min(0.5) };
                err[k] * (m / (pow[k] + floor))
            });
            for c in 0..2 { for q in 0..P {
                let (o, u) = ((c * P + (self.at + q) % P) * K, (c * P + q) * K);
                let g = self.prop[q]; for ((w, x), s) in self.w[u..u + K].iter_mut().zip(&self.x[o..o + K]).zip(&step) { w.re += g * (x.re * s.re + x.im * s.im); w.im += g * (x.re * s.im - x.im * s.re); }
            } }
            // Les moments du trajet qui comptent apprennent plus vite. Recalculé de temps en temps.
            if self.turn % 32 == 0 {
                let e: [f32; P] = std::array::from_fn(|q| (0..2).map(|c| { let u = (c * P + q) * K; self.w[u..u + K].iter().map(|v| v.norm_sqr()).sum::<f32>() }).sum::<f32>().sqrt());
                let top = e.iter().cloned().fold(0.0, f32::max); let sum: f32 = e.iter().map(|v| v + 0.1 * top + 1e-6).sum(); for (p, v) in self.prop.iter_mut().zip(e) { *p = (v + 0.1 * top + 1e-6) / sum; }
            }
            // Chaque tranche du trajet doit rester un vrai morceau de 2,5 ms : on en remet quatre d'aplomb par bloc.
            for _ in 0..4 {
                self.turn = (self.turn + 1) % (P * 2); let u = self.turn * K;
                self.buf[..K].copy_from_slice(&self.w[u..u + K]); self.back(); self.buf[N..].fill(Z); for c in &mut self.buf { c.im = 0.0; }
                self.fwd.process_with_scratch(&mut self.buf, &mut self.scratch); self.w[u..u + K].copy_from_slice(&self.buf[..K]);
            }
        }
        // 5. Masque : baisse les fréquences où il reste surtout de l'écho.
        let el: [f32; N] = std::array::from_fn(|i| l[i] - echo[i]); let er: [f32; N] = std::array::from_fn(|i| r[i] - echo[i]);
        let win = self.win; let old = self.yin; self.ahead(old.into_iter().chain(echo).zip(win).map(|(v, w)| v * w)); self.yin = echo;
        let far_now: [f32; K] = std::array::from_fn(|k| self.buf[k].norm_sqr());
        let lowest = 10f32.powf(-p.amount * 1.8); let leak = (self.leak * 2.0).clamp(0.02 + 0.08 * p.amount, 1.0);
        let mut raw = [1.0f32; K];
        for c in 0..if mono { 1 } else { 2 } {
            let new = if c == 0 { el } else { er }; let old = self.ein[c];
            self.ahead(old.into_iter().chain(new).zip(win).map(|(v, w)| v * w)); self.ein[c] = new;
            if c == 0 {
                for k in 0..K { self.ys[k] = far_now[k].max(self.ys[k] * 0.86); let s = self.buf[k].norm_sqr(); raw[k] = if p.amount > 0.0 { (1.0 - 1.6 * leak * self.ys[k] / (s + 1e-10)).max(0.0).sqrt().max(lowest) } else { 1.0 }; }
                for k in 0..K { let t = (raw[k.saturating_sub(1)] + 2.0 * raw[k] + raw[(k + 1).min(K - 1)]) * 0.25; let g = &mut self.g[k]; *g += (t - *g) * if t < *g { 0.5 } else { 0.35 }; }
            }
            for k in 0..K { self.buf[k] = self.buf[k] * self.g[k]; }
            self.back();
            let o = if c == 0 { &mut *l } else { &mut *r };
            for i in 0..N { o[i] = self.tail[c][i] + self.buf[i].re * win[i]; self.tail[c][i] = self.buf[N + i].re * win[N + i]; }
        }
        if mono { *r = *l; self.ein[1] = self.ein[0]; self.tail[1] = self.tail[0]; }
        if sxx > 1e-5 { let out = en(l); let now = (10.0 * ((sdd + 1e-9) / (out + 1e-9)).log10()).clamp(0.0, 60.0); self.cut += (now - self.cut) * 0.02; } else { self.cut *= 0.99; }
    }
}
fn en(x: &[f32; N]) -> f32 { x.iter().map(|v| v * v).sum() }

#[cfg(test)]
mod tests {
    use super::*;
    struct Rng(u32); impl Rng { fn f(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 17; self.0 ^= self.0 << 5; self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0 } }
    /// Bruit coloré dont le volume bouge comme une voix ou une musique.
    struct Talk { r: Rng, a: f32, b: f32, t: f32, rate: f32 }
    impl Talk { fn next(&mut self) -> f32 { self.t += self.rate / RATE as f32; let e = (self.t * 6.283).sin().max(0.0) * (0.6 + 0.4 * (self.t * 2.3).sin()); self.a += (self.r.f() - self.a) * 0.25; self.b += (self.a - self.b) * 0.02; (self.a - self.b) * e * 0.9 } }
    /// Pièce : retard des cartes son, son direct, puis réverbération de 200 ms.
    fn room(seed: u32, late: usize) -> Vec<f32> { let mut r = Rng(seed); (0..9600).map(|i| if i < late { 0.0 } else if i == late { 0.5 } else { r.f() * 0.04 * (-((i - late) as f32) / 1500.0).exp() }).collect() }
    struct Bench { near: f32, echo: f32, out_echo: f32, out: f32 }
    fn bench(secs: usize, from: usize, voice: bool, music: bool, amount: f32) -> Bench {
        let mut a = Aec::default(); let p = AecP { on: true, from: 0, amount }; let (h1, h2) = (room(5, 2600), room(9, 2650));
        let (mut m1, mut m2) = (Talk { r: Rng(1), a: 0.0, b: 0.0, t: 0.0, rate: 2.1 }, Talk { r: Rng(2), a: 0.0, b: 0.0, t: 0.3, rate: 1.7 }); let mut v = Talk { r: Rng(77), a: 0.0, b: 0.0, t: 0.1, rate: 0.9 };
        let mut hist = [vec![0.0f32; 9600 + N], vec![0.0f32; 9600 + N]]; let mut o = Bench { near: 1e-9, echo: 1e-9, out_echo: 1e-9, out: 1e-9 }; let mut near_old = [0.0; N];
        for b in 0..secs * RATE as usize / N {
            let mut far = [[0.0f32; N]; 2]; if music { for i in 0..N { let c = m1.next(); far[0][i] = c + 0.4 * m2.next(); far[1][i] = c; } }
            for c in 0..2 { hist[c].copy_within(N.., 0); let n = hist[c].len(); hist[c][n - N..].copy_from_slice(&far[c]); }
            let mut near = [0.0f32; N]; if voice { for x in &mut near { *x = v.next() * 0.7; } }
            let echo: [f32; N] = std::array::from_fn(|i| { let n = 9600 + i; let (x, y) = (&hist[0][n + 1 - 9600..=n], &hist[1][n + 1 - 9600..=n]); x.iter().rev().zip(&h1).map(|(a, b)| a * b).sum::<f32>() + y.iter().rev().zip(&h2).map(|(a, b)| a * b).sum::<f32>() });
            let mut l: [f32; N] = std::array::from_fn(|i| near[i] + echo[i]); let mut r = l;
            a.process(&p, &far, &mut l, &mut r); assert!(l.iter().all(|x| x.is_finite()));
            if b * N >= from * RATE as usize { o.echo += en(&echo); o.near += en(&near_old); o.out += en(&l); let d: [f32; N] = std::array::from_fn(|i| l[i] - near_old[i]); o.out_echo += en(&d); }
            near_old = near;
        }
        o
    }
    fn db(a: f32, b: f32) -> f32 { 10.0 * (a / b).log10() }
    fn db2(b: Bench, f: impl Fn(Bench) -> (f32, f32)) -> f32 { let (x, y) = f(b); db(x, y) }
    #[test]
    fn echo_goes_and_voice_stays() {
        let a = db2(bench(12, 8, false, true, 0.0), |b| (b.echo, b.out)); let b = db2(bench(12, 8, false, true, 0.7), |b| (b.echo, b.out));
        let c = db2(bench(8, 2, true, false, 0.7), |b| (b.near, b.out_echo)); let d = bench(16, 8, true, true, 0.7); let (was, now, lvl) = (db(d.near, d.echo), db(d.near, d.out_echo), db(d.out, d.near));
        println!("écho : filtre −{a:.1} dB, avec masque −{b:.1} dB ; voix seule intacte à {c:.0} dB ; voix sur musique {was:.1} -> {now:.1} dB, niveau {lvl:+.1}");
        assert!(a > 15.0 && b > 25.0, "écho mal retiré"); assert!(c > 60.0, "voix abîmée sans écho"); assert!(now > was + 12.0 && lvl.abs() < 2.0, "voix abîmée pendant la musique");
    }
}
