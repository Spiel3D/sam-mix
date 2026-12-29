//! Réduction de bruit (réseau RNNoise, version Rust `nnnoiseless`). Trames de 10 ms.
use nnnoiseless::DenoiseState;
const F: usize = DenoiseState::FRAME_SIZE;
/// Retard ajouté : une trame de mise en mémoire + une trame de recouvrement interne.
pub const LATENCY: usize = F * 2;

struct Chan { st: Box<DenoiseState<'static>>, inp: [f32; F], out: [f32; F], prev: [f32; F], dry: [f32; F] }
impl Chan {
    fn new() -> Self { Chan { st: DenoiseState::new(), inp: [0.0; F], out: [0.0; F], prev: [0.0; F], dry: [0.0; F] } }
}
pub struct Denoise { ch: [Chan; 2], pos: usize, active: bool, mix: f32 }
impl Default for Denoise { fn default() -> Self { Denoise { ch: [Chan::new(), Chan::new()], pos: 0, active: false, mix: 0.0 } } }

impl Denoise {
    /// `mono` : les deux canaux sont identiques, un seul calcul suffit.
    pub fn process(&mut self, on: bool, amount: f32, mono: bool, l: &mut [f32], r: &mut [f32]) {
        if !on { self.active = false; return; }
        if !self.active {
            for c in &mut self.ch { c.inp = [0.0; F]; c.out = [0.0; F]; c.prev = [0.0; F]; c.dry = [0.0; F]; }
            self.pos = 0; self.active = true; self.mix = amount;
        }
        for i in 0..l.len() {
            let p = self.pos;
            // Un nombre invalide ferait tomber la bibliothèque de débruitage.
            let safe = |v: f32| if v.is_finite() { v.clamp(-32.0, 32.0) * 32767.0 } else { 0.0 };
            self.ch[0].inp[p] = safe(l[i]); self.ch[1].inp[p] = safe(r[i]);
            self.mix += (amount - self.mix) * 0.002;
            let m = self.mix;
            let mix = |c: &Chan| (c.dry[p] + (c.out[p] - c.dry[p]) * m) / 32767.0;
            l[i] = mix(&self.ch[0]);
            r[i] = if mono { l[i] } else { mix(&self.ch[1]) };
            self.pos += 1;
            if self.pos == F {
                self.pos = 0;
                for c in &mut self.ch[..if mono { 1 } else { 2 }] {
                    c.st.process_frame(&mut c.out, &c.inp);
                    c.dry = c.prev; c.prev = c.inp;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn removes_steady_noise() {
        let mut d = Denoise::default();
        let mut seed = 7u32; let (mut a, mut b) = (0.0f64, 0.0f64);
        for blk in 0..2000 {
            let mut l = [0.0f32; 120];
            for s in &mut l { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); *s = 0.03 * (seed as f32 / u32::MAX as f32 * 2.0 - 1.0); }
            let x = l; let mut r = l;
            d.process(true, 1.0, true, &mut l, &mut r);
            if blk > 1200 { for i in 0..120 { a += (x[i] as f64).powi(2); b += (l[i] as f64).powi(2); } }
        }
        let g = 10.0 * (b / a).log10();
        assert!(g < -15.0, "bruit réduit de {g:.1} dB seulement");
    }
    #[test]
    fn dry_path_is_aligned_with_wet_path() {
        // impulsion : le chemin direct doit sortir exactement LATENCY échantillons plus tard
        let mut d = Denoise::default(); let mut out = vec![];
        for blk in 0..20 { let mut l = [0.0f32; 120]; if blk == 0 { l[5] = 0.5; } let mut r = l; d.process(true, 0.0, true, &mut l, &mut r); out.extend_from_slice(&l); }
        let i = out.iter().position(|x| *x > 0.4).unwrap();
        assert_eq!(i, 5 + LATENCY);
    }
    #[test]
    fn wet_delay_matches() {
        // signal vocal synthétique : la corrélation entrée / sortie est maximale au retard annoncé
        let mut d = Denoise::default(); let (mut x, mut y) = (vec![], vec![]); let mut n = 0usize;
        for _ in 0..1600 {
            let mut l = [0.0f32; 120];
            for s in &mut l { let t = n as f32 / 48000.0; let f0 = 140.0 + 20.0 * (t * 5.0).sin(); let e = (t * 3.0 * 6.283).sin().max(0.0); *s = (1..18).map(|h| (6.283 * f0 * h as f32 * t).sin() / h as f32).sum::<f32>() * 0.12 * e; n += 1; }
            x.extend_from_slice(&l); let mut r = l; d.process(true, 1.0, true, &mut l, &mut r); y.extend_from_slice(&l);
        }
        let best = (0..2000).step_by(4).max_by(|a, b| { let c = |k: usize| (100_000..160_000).map(|i| (x[i - k] * y[i]) as f64).sum::<f64>(); c(*a).total_cmp(&c(*b)) }).unwrap();
        assert!((best as i64 - LATENCY as i64).abs() <= 24, "retard mesuré {best}");
    }
}
