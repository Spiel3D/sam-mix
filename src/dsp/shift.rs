//! Modificateur de voix : hauteur et timbre réglables séparément (méthode PSOLA de Lent).
//!
//! La voix est découpée en grains calés sur sa propre période. Rapprocher les grains la rend plus aiguë ;
//! étirer chaque grain change le timbre (taille apparente de la personne). Les deux sont indépendants :
//! on évite l'effet « souris » d'un simple changement de vitesse.
const RING: usize = 8192;
const OUT: usize = 8192;
const DEC: usize = 4;
const WIN: usize = 512;
/// Périodes acceptées, en échantillons à 48 kHz : de 65 à 600 Hz.
const PMIN: usize = 80;
const PMAX: usize = 738;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct ShiftP {
    /// Demi-tons.
    pub semis: f32,
    /// Timbre en demi-tons : négatif = grande personne, positif = petite.
    pub formant: f32,
    /// Hauteur forcée en Hz (voix de robot). 0 = suit la voix.
    pub mono: f32,
    /// Deuxième voix : décalage en demi-tons et niveau (0 = absente).
    pub double: f32,
    pub double_mix: f32,
    /// Ondulation : vitesse en Hz, profondeur en demi-tons.
    pub vib_rate: f32,
    pub vib: f32,
}
impl ShiftP {
    pub fn active(&self) -> bool { self.semis != 0.0 || self.formant != 0.0 || self.mono > 0.0 || self.double_mix > 0.0 || self.vib != 0.0 }
}

#[derive(Clone, Copy, Default)]
struct Head { mark: f64, next: f64, synced: bool }

pub struct Shift {
    x: Vec<f32>, n: u64,
    dec: [f32; WIN], di: usize, acc: f32, since: usize,
    period: f32, voiced: bool,
    out: Vec<f32>, heads: [Head; 2], active: bool, vib: f32,
}
impl Default for Shift {
    fn default() -> Self { Shift { x: vec![0.0; RING], n: 0, dec: [0.0; WIN], di: 0, acc: 0.0, since: 0, period: 400.0, voiced: false, out: vec![0.0; OUT], heads: [Head::default(); 2], active: false, vib: 0.0 } }
}

impl Shift {
    /// Période de la voix par autocorrélation normalisée sur 43 ms (signal réduit à 12 kHz).
    fn track(&mut self) {
        let mut w = [0.0f32; WIN];
        for (i, v) in w.iter_mut().enumerate() { *v = self.dec[(self.di + i) % WIN]; }
        const LAGS: usize = PMAX / DEC + 2;
        let len = WIN - LAGS;
        let e0: f32 = w[..len].iter().map(|v| v * v).sum();
        if e0 < 1e-6 * len as f32 { self.voiced = false; return; }
        let mut r = [0.0f32; LAGS];
        let mut e: f32 = w[PMIN / DEC - 1..PMIN / DEC - 1 + len].iter().map(|v| v * v).sum();
        let mut best = 0.0f32;
        for k in PMIN / DEC - 1..LAGS {
            let c: f32 = w[..len].iter().zip(&w[k..k + len]).map(|(a, b)| a * b).sum();
            r[k] = 2.0 * c / (e0 + e + 1e-9);
            best = best.max(r[k]);
            if k + len < WIN { e += w[k + len] * w[k + len] - w[k] * w[k]; }
        }
        self.voiced = best > 0.55;
        if !self.voiced { return; }
        // Premier sommet assez haut : évite de tomber une octave trop bas.
        for k in PMIN / DEC..LAGS - 1 {
            if r[k] > best * 0.88 && r[k] >= r[k - 1] && r[k] >= r[k + 1] {
                let d = r[k - 1] - 2.0 * r[k] + r[k + 1];
                let f = if d.abs() > 1e-9 { 0.5 * (r[k - 1] - r[k + 1]) / d } else { 0.0 };
                let p = (k as f32 + f.clamp(-0.5, 0.5)) * DEC as f32;
                // Une vraie voix ne saute pas d'une octave en 10 ms : on lisse les petits écarts.
                self.period = if (p / self.period - 1.0).abs() < 0.12 { self.period + (p - self.period) * 0.6 } else { p };
                return;
            }
        }
    }
    /// Endroit le plus énergique (sur 1 ms) autour de `t`.
    fn pulse(&self, t: f64, reach: f64) -> f64 {
        let n = (reach / 4.0) as i64;
        let e = |k: i64| -> f32 { let c = t as i64 + k * 4; (-6..=6).map(|j| { let v = self.x[(c + j * 4).rem_euclid(RING as i64) as usize]; v * v }).sum() };
        let (mut best, mut at) = (e(0) * 1.05, 0);
        for k in -n..=n { let v = e(k); if v > best { best = v; at = k; } }
        t + at as f64 * 4.0
    }
    fn at(&self, t: f64) -> f32 {
        let i = t.floor(); let f = (t - i) as f32; let i = i as i64;
        let g = |k: i64| self.x[k.rem_euclid(RING as i64) as usize];
        let (a, b, c, d) = (g(i - 1), g(i), g(i + 1), g(i + 2));
        b + 0.5 * f * (c - a + f * (2.0 * a - 5.0 * b + 4.0 * c - d + f * (3.0 * (b - c) + d - a)))
    }
    pub fn process(&mut self, p: &ShiftP, l: &mut [f32], r: &mut [f32]) {
        if !p.active() { self.active = false; return; }
        if !self.active {
            self.x.fill(0.0); self.out.fill(0.0); self.dec = [0.0; WIN]; self.active = true;
            self.heads = [Head { mark: self.n as f64, next: self.n as f64, synced: false }; 2];
        }
        let f = 2f32.powf(p.formant / 12.0) as f64;
        for i in 0..l.len() {
            let v = (l[i] + r[i]) * 0.5;
            self.x[(self.n % RING as u64) as usize] = v;
            self.acc += v;
            self.n += 1;
            if self.n % DEC as u64 == 0 { self.dec[self.di] = self.acc / DEC as f32; self.di = (self.di + 1) % WIN; self.acc = 0.0; }
            self.since += 1;
            if self.since >= 480 { self.since = 0; self.track(); }
        }
        let (start, end) = (self.n - l.len() as u64, self.n);
        self.vib = (self.vib + p.vib_rate * l.len() as f32 / 48000.0).fract();
        let wob = (self.vib * std::f32::consts::TAU).sin() * p.vib;
        for h in 0..2 {
            let (semis, amp) = if h == 0 { (p.semis, 1.0) } else { (p.double, p.double_mix) };
            if amp <= 0.0 { self.heads[1] = self.heads[0]; continue; }
            // Sans hauteur nette (souffle, « s », « ch »), on ne change que le timbre.
            let per = if self.voiced { self.period as f64 } else { 300.0 };
            let ratio = if self.voiced { 2f64.powf((semis + wob) as f64 / 12.0) } else { 1.0 };
            let step = if p.mono > 0.0 { 48000.0 / p.mono as f64 } else { per / ratio };
            let half = (per / f).min(1400.0);
            // Un grain est posé dès que sa source est entièrement arrivée.
            let mut hd = self.heads[h];
            while hd.next < end as f64 {
                let want = hd.next - per - 4.0;
                if hd.mark < want - 4000.0 { hd.mark = want - per; }
                let mut moved = false;
                while hd.mark + per <= want { hd.mark += per; moved = true; }
                // Le grain doit être centré sur le « coup » des cordes vocales, sinon le timbre se creuse.
                if moved && self.voiced { hd.mark = self.pulse(hd.mark, if hd.synced { per * 0.1 } else { per * 0.5 }).min(want); hd.synced = true; } else if !self.voiced { hd.synced = false; }
                // Resserrer les grains les superpose davantage : on compense pour garder le volume.
                let gain = amp * (step / half).min(1.4) as f32;
                let c = hd.next + half;
                let (a, b) = ((c - half).ceil() as i64, (c + half).floor() as i64);
                for t in a..=b {
                    let u = (t as f64 - c) / half;
                    let w = 0.5 + 0.5 * (std::f64::consts::PI * u).cos();
                    let s = self.at(hd.mark + (t as f64 - c) * f);
                    self.out[t.rem_euclid(OUT as i64) as usize] += s * w as f32 * gain;
                }
                hd.next += step.max(24.0);
            }
            self.heads[h] = hd;
        }
        for (i, t) in (start..end).enumerate() {
            let k = (t % OUT as u64) as usize;
            // La sortie démarre au début du bloc courant ; les grains suivants n'écrivent jamais dans le passé.
            l[i] = self.out[k]; r[i] = self.out[k]; self.out[k] = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Voix de synthèse : impulsions à `f0` filtrées par deux résonances (700 et 1800 Hz).
    fn voice(f0: f32, n: usize) -> Vec<f32> {
        let mut st = [[0.0f32; 2]; 2]; let mut ph = 0.0;
        (0..n).map(|_| {
            ph += f0 / 48000.0; let mut x = 0.0; if ph >= 1.0 { ph -= 1.0; x = 1.0; }
            let mut y = 0.0;
            for (s, f) in st.iter_mut().zip([700.0f32, 1800.0]) { let r = 0.985f32; let v = x + 2.0 * r * (6.2832 * f / 48000.0).cos() * s[0] - r * r * s[1]; s[1] = s[0]; s[0] = v; y += v; }
            y * 0.08
        }).collect()
    }
    fn go(p: ShiftP, x: &[f32]) -> Vec<f32> { let mut s = Shift::default(); let mut y = vec![]; for c in x.chunks_exact(120) { let mut l: [f32; 120] = c.try_into().unwrap(); let mut r = l; s.process(&p, &mut l, &mut r); y.extend_from_slice(&l); } y }
    fn f0(y: &[f32]) -> f32 { let y = &y[y.len() - 24000..]; let c = |k: usize| -> f32 { (0..16000).map(|i| y[i] * y[i + k]).sum() }; let m = (60..1200).map(c).fold(0.0, f32::max); 48000.0 / (60..1200).find(|k| { let v = c(*k); v > 0.85 * m && v >= c(k - 1) && v >= c(k + 1) }).unwrap() as f32 }
    /// Centre de gravité du spectre entre 300 et 1300 Hz : suit la première résonance (700 Hz).
    fn formant(y: &[f32]) -> f32 {
        let y = &y[y.len() - 24000..];
        let (mut n, mut d) = (0.0, 0.0);
        for k in 30..130 { let f = k as f64 * 10.0; let (mut a, mut b) = (0.0f64, 0.0f64); for (i, v) in y.iter().enumerate() { let (s, c) = (std::f64::consts::TAU * f * i as f64 / 48000.0).sin_cos(); let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / 24000.0).cos(); a += *v as f64 * s * w; b += *v as f64 * c * w; } let e = a * a + b * b; n += e * f; d += e; }
        (n / d) as f32
    }
    fn rms(y: &[f32]) -> f32 { let y = &y[y.len() - 24000..]; 10.0 * (y.iter().map(|v| v * v).sum::<f32>() / y.len() as f32).log10() }

    #[test]
    fn pitch_moves_and_timbre_stays() {
        for base in [95.0, 130.0, 220.0] {
            let x = voice(base, 96000);
            for s in [-7.0f32, -4.0, 5.0, 12.0] {
                let y = go(ShiftP { semis: s, ..Default::default() }, &x);
                let want = base * 2f32.powf(s / 12.0);
                assert!((f0(&y) / want - 1.0).abs() < 0.03, "{base} Hz {s:+} : {} au lieu de {want}", f0(&y));
                assert!((rms(&y) - rms(&x)).abs() < 5.0, "volume {base} {s} : {} -> {}", rms(&x), rms(&y));
            }
            let y = go(ShiftP { semis: 5.0, ..Default::default() }, &x);
            // Référence : la même personne qui parlerait vraiment plus haut.
            let real = formant(&voice(base * 2f32.powf(5.0 / 12.0), 96000));
            println!("{base} Hz +5 : timbre {:.0} Hz, voix réelle {real:.0} Hz", formant(&y));
            assert!((formant(&y) - real).abs() < 90.0);
        }
    }
    #[test]
    fn timbre_moves_and_pitch_stays() {
        let x = voice(130.0, 96000);
        let y = go(ShiftP { formant: 5.0, ..Default::default() }, &x);
        assert!((f0(&y) / 130.0 - 1.0).abs() < 0.03);
        println!("timbre +5 : {:.0} -> {:.0} Hz", formant(&x), formant(&y));
        assert!(formant(&y) > formant(&x) * 1.12, "{} -> {}", formant(&x), formant(&y));
    }
    #[test]
    fn robot_is_monotone() {
        let mut x = voice(110.0, 48000); x.extend(voice(170.0, 48000));
        assert!((f0(&go(ShiftP { mono: 100.0, ..Default::default() }, &x)) / 100.0 - 1.0).abs() < 0.03);
    }
    #[test]
    fn noise_and_silence_are_safe() {
        let mut s = 7u32; let x: Vec<f32> = (0..96000).map(|i| { s = s.wrapping_mul(1664525).wrapping_add(1013904223); if i % 20000 < 9000 { 0.0 } else { s as f32 / u32::MAX as f32 - 0.5 } }).collect();
        for p in [ShiftP { semis: 12.0, formant: 8.0, ..Default::default() }, ShiftP { semis: -12.0, formant: -8.0, double: 12.0, double_mix: 1.0, vib: 3.0, vib_rate: 6.0, ..Default::default() }] {
            let y = go(p, &x); assert!(y.iter().all(|v| v.is_finite() && v.abs() < 4.0));
        }
    }
}
