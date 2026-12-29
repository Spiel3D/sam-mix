//! Rééchantillonnage à rapport variable + asservissement du remplissage.
//!
//! Chaque carte son a sa propre horloge. Sans correction, deux cartes « à 48 kHz » finissent par
//! se décaler et craquer. On mesure donc le remplissage minimal de la file et on ajuste très
//! légèrement la vitesse de lecture (quelques dizaines de ppm, inaudible).

const PHASES: usize = 256;

pub struct Resampler {
    base: f64,
    step: f64,
    pos: f64,
    taps: usize,
    table: Vec<f32>,
    buf: Vec<f32>,
}

fn bessel_i0(x: f64) -> f64 {
    let (mut s, mut t, mut k) = (1.0, 1.0, 1.0);
    while t > 1e-12 * s {
        t *= (x / (2.0 * k)).powi(2);
        s += t;
        k += 1.0;
    }
    s
}

impl Resampler {
    pub fn new(in_rate: f64, out_rate: f64) -> Self {
        let base = in_rate / out_rate;
        let widen = base.max(1.0);
        let taps = ((48.0 * widen).ceil() as usize + 1) & !1;
        let cutoff = 0.955 / widen;
        let half = taps as f64 / 2.0;
        let beta = 8.6;
        let i0b = bessel_i0(beta);
        let mut table = vec![0.0f32; (PHASES + 1) * taps];
        for p in 0..=PHASES {
            let frac = p as f64 / PHASES as f64;
            let row = &mut table[p * taps..(p + 1) * taps];
            let mut sum = 0.0;
            for (i, v) in row.iter_mut().enumerate() {
                let x = i as f64 - (half - 1.0) - frac;
                let s = if x.abs() < 1e-9 { cutoff } else { (std::f64::consts::PI * x * cutoff).sin() / (std::f64::consts::PI * x) };
                let w = (1.0 - (x / half).powi(2)).max(0.0).sqrt();
                let y = s * bessel_i0(beta * w) / i0b;
                *v = y as f32;
                sum += y;
            }
            row.iter_mut().for_each(|v| *v = (*v as f64 / sum) as f32);
        }
        let mut buf = Vec::with_capacity(65536);
        buf.resize((taps / 2) * 2, 0.0);
        Resampler { base, step: base, pos: 0.0, taps, table, buf }
    }
    pub fn set_correction(&mut self, c: f64) {
        self.step = self.base * (1.0 + c);
    }
    pub fn push(&mut self, stereo: &[f32]) {
        self.buf.extend_from_slice(stereo);
    }
    /// Trames d'entrée encore nécessaires pour produire `n` trames.
    pub fn needed(&self, n: usize) -> usize {
        if n == 0 {
            return 0;
        }
        let last = (self.pos + (n - 1) as f64 * self.step).floor() as usize + self.taps;
        last.saturating_sub(self.buf.len() / 2)
    }
    /// Produit autant de trames que possible dans `out` (stéréo entrelacé).
    pub fn produce(&mut self, out: &mut [f32]) -> usize {
        let have = self.buf.len() / 2;
        let want = out.len() / 2;
        let mut n = 0;
        while n < want {
            let i = self.pos as usize;
            if i + self.taps > have {
                break;
            }
            let ph = (self.pos - i as f64) * PHASES as f64;
            let p = ph as usize;
            let f = (ph - p as f64) as f32;
            let a = &self.table[p * self.taps..(p + 1) * self.taps];
            let b = &self.table[(p + 1) * self.taps..(p + 2) * self.taps];
            let src = &self.buf[i * 2..(i + self.taps) * 2];
            let (mut l, mut r) = (0.0f32, 0.0f32);
            for ((s, &ka), &kb) in src.chunks_exact(2).zip(a).zip(b) {
                let k = ka + (kb - ka) * f;
                l += s[0] * k;
                r += s[1] * k;
            }
            out[n * 2] = l;
            out[n * 2 + 1] = r;
            n += 1;
            self.pos += self.step;
        }
        let used = (self.pos as usize).min(have);
        if used > 0 {
            self.buf.copy_within(used * 2.., 0);
            self.buf.truncate((have - used) * 2);
            self.pos -= used as f64;
        }
        n
    }
}

/// Maintient le remplissage minimal d'une file proche de `margin` trames.
///
/// La vitesse ne varie jamais de plus de 500 ppm (moins d'un centième de ton). Un gros écart, au démarrage
/// ou après un blocage du PC, est rattrapé une seule fois en sautant les trames en trop.
///
/// Après une vingtaine de secondes sans histoire, le réglage devient très lent : le retard total ne bouge
/// presque plus. L'anti-écho en a besoin, il apprend ce retard au quart de milliseconde près.
pub struct Drift {
    margin: f64,
    min: f64,
    frames: usize,
    settled: bool,
    integ: f64,
    pub corr: f64,
    sum: f64, count: f64, good: u32, mean: f64, corrs: f64, goal: f64, slow: f64, calm: bool,
}

impl Drift {
    const WINDOW: usize = 48_000;
    /// Mesures tranquilles d'affilée avant de passer au réglage lent.
    const CALM: u32 = 20;
    pub fn new(margin: usize) -> Self {
        Drift { margin: margin as f64, min: f64::MAX, frames: 0, settled: false, integ: 0.0, corr: 0.0, sum: 0.0, count: 0.0, good: 0, mean: 0.0, corrs: 0.0, goal: 0.0, slow: 0.0, calm: false }
    }
    /// À appeler après un trou : la prochaine mesure recale d'un coup.
    pub fn restart(&mut self) {
        self.min = f64::MAX;
        self.frames = 0;
        self.settled = false; self.sum = 0.0; self.count = 0.0; self.good = 0; self.calm = false;
    }
    /// `low` : remplissage observé au point bas du cycle ; `fine` : le même, corrigé du temps écoulé depuis le dernier
    /// bloc du moteur ; `frames` : durée écoulée (trames à 48 kHz).
    /// Renvoie le nombre de trames à sauter (presque toujours 0) et met à jour `corr`.
    pub fn observe(&mut self, low: usize, fine: f64, frames: usize) -> usize {
        self.min = self.min.min(low as f64); self.sum += fine; self.count += 1.0;
        self.frames += frames;
        if self.frames < if self.settled { Self::WINDOW } else { Self::WINDOW / 2 } { return 0; }
        let (min, mean) = (self.min, self.sum / self.count); let err = min - self.margin;
        self.min = f64::MAX; self.sum = 0.0; self.count = 0.0;
        self.frames = 0;
        let limit = if self.settled { 960.0 } else { 96.0 };
        self.settled = true;
        if err > limit { self.good = 0; self.calm = false; return err as usize; }
        if self.calm {
            // Trop près du trou, ou trop loin : on repasse au réglage rapide.
            if min < self.margin * 0.3 || err > 200.0 { self.calm = false; self.good = 0; }
            else {
                self.slow += (mean - self.goal - self.slow) * 0.25;
                self.integ = (self.integ + self.slow / (48_000.0 * 2_500.0)).clamp(-3e-4, 3e-4);
                self.corr = (self.slow / (48_000.0 * 40.0) + self.integ).clamp(-5e-4, 5e-4);
                return 0;
            }
        }
        self.integ = (self.integ + err / (48_000.0 * 100.0)).clamp(-3e-4, 3e-4);
        self.corr = (err / (48_000.0 * 8.0) + self.integ).clamp(-5e-4, 5e-4);
        if err.abs() < 150.0 { if self.good == 0 { self.mean = mean; self.corrs = 0.0; } self.good += 1; self.corrs += self.corr; } else { self.good = 0; }
        if self.good >= Self::CALM { // Écart réel des deux horloges : la correction moyenne, plus ce que la file a gagné ou perdu pendant ce temps.
            let (n, last) = (self.good as f64 - 1.0, self.corr); self.calm = true; self.goal = mean; self.integ = ((self.corrs - last + (mean - self.mean) / 48_000.0) / n).clamp(-3e-4, 3e-4); self.corr = self.integ; self.slow = 0.0; self.good = 0; }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(in_rate: f64, out_rate: f64, f: f64) -> f64 {
        // rapport signal / erreur d'un sinus après rééchantillonnage
        let mut rs = Resampler::new(in_rate, out_rate);
        let input: Vec<f32> = (0..48000).flat_map(|i| {
            let s = (2.0 * std::f64::consts::PI * f * i as f64 / in_rate).sin() as f32;
            [s, s]
        }).collect();
        rs.push(&input);
        let mut out = vec![0.0; 40000];
        let n = rs.produce(&mut out);
        let y: Vec<f64> = (4000..n.min(18000)).map(|i| out[i * 2] as f64).collect();
        // projection sur sin/cos
        let w = 2.0 * std::f64::consts::PI * f / out_rate;
        let (mut ss, mut cc, mut sc, mut ys, mut yc) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for (i, v) in y.iter().enumerate() {
            let (s, c) = (w * i as f64).sin_cos();
            ss += s * s; cc += c * c; sc += s * c; ys += v * s; yc += v * c;
        }
        let det = ss * cc - sc * sc;
        let (a, b) = ((ys * cc - yc * sc) / det, (yc * ss - ys * sc) / det);
        let mut e = 0.0;
        for (i, v) in y.iter().enumerate() {
            let (s, c) = (w * i as f64).sin_cos();
            e += (v - a * s - b * c).powi(2);
        }
        let amp = (a * a + b * b).sqrt();
        assert!((20.0 * amp.log10()).abs() < 0.2, "gain {} dB à {f}", 20.0 * amp.log10());
        10.0 * ((amp * amp / 2.0 * y.len() as f64) / e).log10()
    }
    #[test]
    fn quality() {
        for (a, b, f) in [(44100.0, 48000.0, 1000.0), (48000.0, 44100.0, 1000.0), (96000.0, 48000.0, 1000.0), (48000.0 * 1.0001, 48000.0, 10000.0), (48000.0, 48000.0 * 1.0002, 16000.0)] {
            let snr = run(a, b, f);
            assert!(snr > 80.0, "{a}->{b} {f} Hz : {snr:.1} dB");
        }
    }
    #[test]
    fn drift_converges_without_dropout() {
        // carte d'entrée 250 ppm plus rapide, paquets de 10 ms, lecture par blocs de 2,5 ms
        for ppm in [-250.0, 250.0] {
            let mut rs = Resampler::new(48000.0, 48000.0);
            let ring = crate::dsp::ring::Ring::new(16384);
            let mut d = Drift::new(240);
            ring.push_silence(240);
            let (mut t_in, mut t_out) = (0.0f64, 0.0025 * 0.3);
            let (mut under, mut worst) = (0, 0usize);
            let mut tmp = vec![0.0; 4096];
            while t_in < 180.0 {
                if t_in <= t_out {
                    let low = ring.len();
                    assert!(d.observe(low, low as f64 - (t_in - (t_out - 0.0025)).max(0.0) * 48000.0, 480) == 0 || t_in < 2.0); rs.set_correction(d.corr);
                    rs.push(&[0.1; 960]);
                    let n = rs.produce(&mut tmp);
                    ring.push(&tmp[..n * 2]);
                    t_in += 480.0 / (48000.0 * (1.0 + ppm * 1e-6));
                    if t_in > 60.0 { worst = worst.max(ring.len()); }
                } else {
                    let mut o = [0.0; 240];
                    if ring.pop(&mut o) < 120 { under += 1; }
                    t_out += 0.0025;
                }
            }
            assert_eq!(under, 0, "{ppm} ppm");
            assert!(worst < 240 + 480 + 150, "remplissage {worst}");
        }
    }
    /// Réveils irréguliers et horloges différentes : une fois calmé, le retard ne doit presque plus bouger.
    #[test]
    fn delay_holds_still() {
        for ppm in [-120.0, 0.0, 60.0] {
            let mut d = Drift::new(384); let mut seed = 9u32; let mut rnd = || { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); seed as f64 / u32::MAX as f64 };
            // Écart réel entre les deux horloges, en trames ; le moteur lit par blocs de 120.
            let (mut fill, mut t) = (500.0f64, 0.0f64); let (mut lo, mut hi, mut step, mut was) = (f64::MAX, f64::MIN, 0.0f64, 0.0);
            for n in 0..40_000 {
                t += 480.0; fill += 480.0 * (ppm * 1e-6 - d.corr); let late = rnd() * 40.0; let at = t + late;
                let phase = at % 120.0; let low = fill + phase - late; let _ = d.observe(low.max(0.0) as usize, low - phase, 480);
                if n > 20_000 { lo = lo.min(fill); hi = hi.max(fill); if n % 100 == 0 { if was != 0.0 { step = step.max((fill - was).abs()); } was = fill; } }
            }
            println!("{ppm} ppm : le retard varie de {:.2} trames, {step:.2} par seconde au plus", hi - lo); assert!(hi - lo < 40.0 && step < 0.3);
        }
    }
}
