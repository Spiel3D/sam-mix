//! Anti-larsen : repère un sifflement qui s'installe et le coupe avec un filtre très étroit.
//!
//! Un larsen est une seule fréquence, sans harmonique, qui tient ou qui monte. Une voix ou un instrument a des
//! harmoniques et bouge : c'est ce qui les distingue. Les coupures s'effacent d'elles-mêmes après un moment.
use super::eq::{Kind, Svf};
use rustfft::{num_complex::Complex, Fft};
use std::sync::Arc;

const N: usize = 4096;
const HOP: usize = 1200; // 25 ms
pub const CUTS: usize = 8;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct HowlP { pub on: bool, /** 0 (prudent) à 1 (rapide). */ pub sense: f32 }

#[derive(Clone, Copy, Default)]
struct Cut { f: f32, gain: f32, cur: f32, age: u32, svf: Svf }
#[derive(Clone, Copy, Default)]
struct Seen { f: f32, hits: u32, miss: u32, first: f32, last: f32 }

pub struct Howl { fft: Arc<dyn Fft<f32>>, scratch: Vec<Complex<f32>>, buf: Vec<Complex<f32>>, win: Vec<f32>, x: Vec<f32>, w: usize, hop: usize, mag: Vec<f32>, cuts: [Cut; CUTS], seen: [Seen; 6], on: bool }
impl Default for Howl {
    fn default() -> Self {
        // Une seule table de calcul pour les 16 entrées.
        static PLAN: std::sync::OnceLock<Arc<dyn Fft<f32>>> = std::sync::OnceLock::new();
        let fft = PLAN.get_or_init(|| rustfft::FftPlanner::new().plan_fft_forward(N)).clone();
        Howl { scratch: vec![Complex::default(); fft.get_inplace_scratch_len()], fft, buf: vec![Complex::default(); N], win: (0..N).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos()).collect(), x: vec![0.0; N], w: 0, hop: 0, mag: vec![0.0; N / 2], cuts: Default::default(), seen: Default::default(), on: false }
    }
}
impl Howl {
    /// Coupures en cours : (fréquence, atténuation en dB).
    pub fn cuts(&self) -> [(f32, f32); CUTS] { std::array::from_fn(|i| (self.cuts[i].f, self.cuts[i].cur)) }
    pub fn forget(&mut self) { self.cuts = Default::default(); self.seen = Default::default(); }

    pub fn process(&mut self, p: &HowlP, l: &mut [f32], r: &mut [f32]) {
        if !p.on { if self.on { self.forget(); self.on = false; } return; }
        self.on = true;
        for (a, b) in l.iter().zip(r.iter()) { self.x[self.w] = (a + b) * 0.5; self.w = (self.w + 1) % N; }
        self.hop += l.len();
        if self.hop >= HOP { self.hop = 0; self.look(p.sense.clamp(0.0, 1.0)); }
        for c in &mut self.cuts {
            if c.f == 0.0 { continue; }
            if (c.cur - c.gain).abs() > 0.05 { c.cur += (c.gain - c.cur) * 0.25; c.svf.set(Kind::Bell, c.f, c.cur, 18.0); }
            else if c.gain == 0.0 { *c = Cut::default(); continue; }
            for (a, b) in l.iter_mut().zip(r.iter_mut()) { *a = c.svf.tick(0, *a); *b = c.svf.tick(1, *b); }
        }
    }

    fn look(&mut self, sense: f32) {
        for i in 0..N { self.buf[i] = Complex::new(self.x[(self.w + i) % N] * self.win[i], 0.0); }
        self.fft.process_with_scratch(&mut self.buf, &mut self.scratch);
        for (m, b) in self.mag.iter_mut().zip(&self.buf) { *m = 10.0 * (b.norm_sqr() * 16.0 / (N * N) as f32).max(1e-12).log10(); }
        let m = &self.mag;
        let bin = 48000.0 / N as f32;
        // Le sommet le plus fort entre 80 Hz et 14 kHz.
        let k = (7..1195).max_by(|a, b| m[*a].total_cmp(&m[*b])).unwrap();
        let lv = m[k];
        let around = (5..=14).flat_map(|d| [k.saturating_sub(d), k + d]).map(|i| m[i.min(N / 2 - 1)]).sum::<f32>() / 20.0;
        let near = |i: usize| (i.saturating_sub(2)..=(i + 2).min(N / 2 - 1)).map(|j| m[j]).fold(-120.0, f32::max);
        let harm = [2, 3].iter().map(|h| near(k * h)).fold(near(k / 2), f32::max);
        let need = 26.0 - 8.0 * sense;
        let d = m[k - 1] - 2.0 * lv + m[k + 1];
        let f = (k as f32 + if d.abs() > 1e-6 { 0.5 * (m[k - 1] - m[k + 1]) / d } else { 0.0 }) * bin;
        let suspect = lv > -50.0 && lv - around > need && lv - harm > need - 6.0;

        for c in self.cuts.iter_mut().filter(|c| c.f > 0.0) {
            c.age += 1;
            // Après 45 s de calme, la coupure remonte par paliers ; si le sifflement revient, elle redescend.
            if c.age > 1800 && c.age % 80 == 0 { c.gain = (c.gain + 3.0).min(0.0); }
        }
        for s in &mut self.seen { if s.f > 0.0 { s.miss += 1; if s.miss > 3 { *s = Seen::default(); } } }
        if !suspect { return; }
        let i = match self.seen.iter().position(|s| s.f > 0.0 && (s.f - f).abs() < bin * 1.2) { Some(i) => i, None => { let i = self.seen.iter().position(|s| s.f == 0.0).unwrap_or(0); self.seen[i] = Seen { f, first: lv, ..Default::default() }; i } };
        let s = &mut self.seen[i];
        s.hits += 1; s.miss = 0; s.f = f; s.last = lv;
        // Une note qui s'éteint n'est pas un larsen. Un sifflement qui monte vite est coupé plus tôt.
        let rise = s.last - s.first;
        let wait = if rise > 6.0 { 6 } else { 20 - (8.0 * sense) as u32 };
        if s.hits < wait || rise < -4.0 { if rise < -4.0 { *s = Seen::default(); } return; }
        *s = Seen::default();
        if let Some(c) = self.cuts.iter_mut().find(|c| c.f > 0.0 && (c.f / f - 1.0).abs() < 0.025) { c.gain = (c.gain - 8.0).max(-36.0); c.age = 0; return; }
        let i = self.cuts.iter().position(|c| c.f == 0.0).unwrap_or_else(|| (0..CUTS).max_by_key(|i| self.cuts[*i].age).unwrap());
        self.cuts[i] = Cut { f, gain: -14.0, ..Default::default() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Micro devant une enceinte : la sortie revient 12 ms plus tard avec une résonance à `fr`.
    fn room(p: HowlP, fr: f32, loop_gain: f32) -> (f32, usize) {
        let mut h = Howl::default(); let mut echo = vec![0.0f32; 576]; let mut w = 0;
        let (mut s1, mut s2) = (0.0f32, 0.0f32); let r = 0.997f32; let th = 6.2832 * fr / 48000.0;
        let norm = (1.0 - r) * (1.0 - 2.0 * r * (2.0 * th).cos() + r * r).sqrt();
        let mut seed = 1u32; let mut late = 0.0f32;
        for b in 0..4000 {
            let mut l = [0.0f32; 120];
            for v in &mut l {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let y = echo[w] * norm * loop_gain + 2.0 * r * th.cos() * s1 - r * r * s2; s2 = s1; s1 = y;
                *v = ((seed as f32 / u32::MAX as f32 - 0.5) * 0.01 + y).clamp(-1.0, 1.0);
                echo[w] = 0.0; w = (w + 1) % 576;
            }
            let mut rr = l; h.process(&p, &mut l, &mut rr);
            for (i, v) in l.iter().enumerate() { echo[(w + 576 - 120 + i) % 576] = *v; }
            if b > 3000 { late = l.iter().fold(late, |m, x| m.max(x.abs())); }
        }
        (late, h.cuts.iter().filter(|c| c.f > 0.0).count())
    }
    #[test]
    fn stops_a_real_loop() {
        for f in [450.0, 1200.0, 3100.0] {
            let (raw, _) = room(HowlP { on: false, sense: 0.5 }, f, 1.6);
            let (cut, n) = room(HowlP { on: true, sense: 0.5 }, f, 1.6);
            assert!(raw > 0.8, "le banc doit siffler sans protection : {raw}");
            assert!(cut < 0.15 && n >= 1, "{f} Hz : {cut} avec {n} coupures");
        }
    }
    #[test]
    fn leaves_voice_and_music_alone() {
        let mut h = Howl::default(); let p = HowlP { on: true, sense: 0.5 }; let mut n = 0usize;
        for b in 0..8000 {
            let mut l = [0.0f32; 120];
            for v in &mut l {
                let t = n as f32 / 48000.0; let e = ((t * 2.3).sin().max(0.0)).sqrt(); let f0 = 130.0 + 25.0 * (t * 1.7).sin();
                let voice: f32 = (1..14).map(|k| (6.2832 * f0 * k as f32 * t).sin() / k as f32).sum::<f32>() * 0.1 * e;
                let notes = [220.0, 277.2, 329.6, 440.0]; let i = (t * 2.0) as usize % 4; let d = (-3.0 * (t * 2.0).fract()).exp();
                let piano: f32 = (1..6).map(|k| (6.2832 * notes[i] * k as f32 * t).sin() / (k * k) as f32).sum::<f32>() * 0.15 * d;
                *v = if (b / 2000) % 2 == 0 { voice } else { piano }; n += 1;
            }
            let mut r = l; h.process(&p, &mut l, &mut r);
        }
        assert_eq!(h.cuts.iter().filter(|c| c.f > 0.0).count(), 0);
    }
}
