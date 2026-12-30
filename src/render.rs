//! Effets d'un son de la banque : vitesse, hauteur, à l'envers, graves, aigus, voix, écho, réverbération.
//! Le résultat est calculé une fois puis gardé tout prêt : jouer un son modifié ne coûte rien de plus.
use crate::config::{SoundFx, Voice};
use crate::dsp::{dynamics::{LimP, Limiter}, eq::{Kind, Svf}, resample::Resampler, voicefx::VoiceFx};
use crate::{BLOCK, RATE};
use serde::{Deserialize, Serialize};

/// À augmenter quand le calcul change : les anciens fichiers préparés sont alors refaits.
pub const VERSION: u8 = 1;
/// Tout ce qu'il faut pour refaire le son. Écrit tel quel dans sa clé.
#[derive(Clone, Serialize, Deserialize)]
pub struct Recipe { pub fx: SoundFx, pub voice: Option<Voice>, pub start: usize, pub end: usize, /** Laisse l'écho et la réverbération finir. */ pub tail: bool }

const HOP: usize = 1024;
const REACH: isize = 512;
/// Change la durée de `n` trames d'un facteur `k` sans toucher à la hauteur (WSOLA) : chaque morceau est recalé pour prolonger le précédent.
fn stretch(at: &dyn Fn(isize) -> [f32; 2], n: usize, k: f64, mut out: impl FnMut(&[f32]) -> bool) {
    let mut o = [0.0f32; HOP * 2];
    if (k - 1.0).abs() < 1e-3 {
        let mut i = 0; while i < n { let m = HOP.min(n - i); for j in 0..m { let f = at((i + j) as isize); o[j * 2] = f[0]; o[j * 2 + 1] = f[1]; } if !out(&o[..m * 2]) { return; } i += m; } return;
    }
    let (total, step) = ((n as f64 * k) as usize, HOP as f64 / k); let mono = |i: isize| { let f = at(i); f[0] + f[1] };
    let (mut prev, mut done, mut t) = (-(HOP as isize), 0usize, 0.0f64);
    let (mut want, mut zone) = (vec![0.0f32; HOP / 4], vec![0.0f32; (HOP + 2 * REACH as usize) / 4]);
    while done < total {
        let (p, next) = (t as isize, prev + HOP as isize); let mut best = (f32::MIN, 0isize);
        if done > 0 && next != p {
            for (i, v) in want.iter_mut().enumerate() { *v = mono(next + i as isize * 4); } for (i, v) in zone.iter_mut().enumerate() { *v = mono(p - REACH + i as isize * 4); }
            let mut e: f32 = zone[..want.len()].iter().map(|v| v * v).sum();
            for d in 0..=zone.len() - want.len() {
                let c: f32 = want.iter().zip(&zone[d..]).map(|(a, b)| a * b).sum(); let s = c / (e + 1e-6).sqrt(); if s > best.0 { best = (s, d as isize * 4 - REACH); }
                if d + want.len() < zone.len() { e = (e + zone[d + want.len()].powi(2) - zone[d].powi(2)).max(0.0); }
            }
            // Réglage fin, à l'échantillon près.
            let c = best.1; best.0 = f32::MIN;
            for d in c - 3..=c + 3 { let (mut s, mut e) = (0.0f32, 1e-6f32); for i in (0..HOP as isize).step_by(2) { let (a, b) = (mono(next + i), mono(p + d + i)); s += a * b; e += b * b; } let s = s / e.sqrt(); if s > best.0 { best = (s, d); } }
        }
        let cand = p + best.1; let m = HOP.min(total - done);
        for j in 0..m { let w = 0.5 - 0.5 * (std::f32::consts::PI * (j as f32 + 0.5) / HOP as f32).cos(); let (a, b) = (at(next + j as isize), at(cand + j as isize)); for c in 0..2 { o[j * 2 + c] = a[c] * (1.0 - w) + b[c] * w; } }
        if !out(&o[..m * 2]) { return; }
        prev = cand; done += m; t += step;
    }
}

/// Fabrique le son modifié. `put` reçoit des morceaux stéréo 16 bits.
pub fn render(src: &[i16], r: &Recipe, put: &mut dyn FnMut(&[i16])) {
    let all = src.len() / 2; let e = if r.end == 0 { all } else { r.end.min(all) }; let a = r.start.min(e); let n = e - a; if n == 0 { return; }
    let fx = &r.fx; let rev = fx.reverse;
    let at = |i: isize| -> [f32; 2] { if i < 0 || i as usize >= n { return [0.0; 2]; } let k = if rev { e - 1 - i as usize } else { a + i as usize }; [src[k * 2] as f32 / 32768.0, src[k * 2 + 1] as f32 / 32768.0] };
    let speed = fx.speed as f64; let pitch = 2f64.powf(fx.semis as f64 / 12.0) * if fx.tape { speed } else { 1.0 };
    let mut chain = Chain::new(r);
    if (pitch - 1.0).abs() < 1e-4 { stretch(&at, n, 1.0 / speed, |x| { chain.push(x, put); true }); }
    else {
        let mut rs = Resampler::new(RATE * pitch, RATE); let mut o = vec![0.0f32; 8192];
        // Le filtre commence par quelques trames vides : elles sont retirées pour partir pile au début.
        let mut skip = rs.needed(1) / 2; let total = (n as f64 / speed) as usize; let mut made = 0usize;
        rs.push(&vec![0.0; skip * 2]); skip = 0;
        let mut feed = |rs: &mut Resampler, chain: &mut Chain, x: &[f32]| { rs.push(x); loop { let k = rs.produce(&mut o); if k == 0 { break; } let s = skip.min(k); skip -= s; let k2 = (k - s).min(total - made); made += k2; chain.push(&o[s * 2..(s + k2) * 2], put); } };
        stretch(&at, n, pitch / speed, |x| { feed(&mut rs, &mut chain, x); true });
        feed(&mut rs, &mut chain, &[0.0; 2048]);
    }
    chain.finish(r.tail, put);
}

struct Chain { voice: Option<(crate::dsp::voicefx::VoiceP, VoiceFx)>, fx: Option<(crate::dsp::voicefx::VoiceP, VoiceFx)>, shelf: [(f32, Svf); 2], lim: Limiter, buf: Vec<f32>, late: usize, long: bool }
impl Chain {
    fn new(r: &Recipe) -> Chain {
        let warm = |v: &Voice| { let p = v.params(); let mut f = VoiceFx::default(); for _ in 0..80 { f.process(&p, &mut [0.0; BLOCK], &mut [0.0; BLOCK]); } (p, f) };
        let mut shelf = [(r.fx.bass, Svf::default()), (r.fx.treble, Svf::default())]; shelf[0].1.set(Kind::LowShelf, 150.0, r.fx.bass, 0.7); shelf[1].1.set(Kind::HighShelf, 4500.0, r.fx.treble, 0.7);
        let v = &r.fx.v; let long = |v: &Voice| v.echo_mix > 0.0 || v.verb_mix > 0.0;
        Chain { voice: r.voice.as_ref().map(warm), fx: (*v != Voice { id: v.id.clone(), name: v.name.clone(), color: v.color, ..Default::default() }).then(|| warm(v)), shelf, lim: Limiter::default(), buf: vec![], late: 71, long: long(v) || r.voice.as_ref().is_some_and(long) }
    }
    fn push(&mut self, x: &[f32], put: &mut dyn FnMut(&[i16])) { self.buf.extend_from_slice(x); let n = self.buf.len() / (BLOCK * 2) * BLOCK * 2; let b: Vec<f32> = self.buf.drain(..n).collect(); for c in b.chunks_exact(BLOCK * 2) { self.block(c, put); } }
    /// Un bloc. Rend sa crête.
    fn block(&mut self, x: &[f32], put: &mut dyn FnMut(&[i16])) -> f32 {
        let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]); for (i, f) in x.chunks_exact(2).enumerate() { l[i] = f[0]; r[i] = f[1]; }
        if let Some((p, f)) = &mut self.voice { f.process(p, &mut l, &mut r); }
        for (g, f) in &mut self.shelf { if *g != 0.0 { for v in &mut l { *v = f.tick(0, *v); } for v in &mut r { *v = f.tick(1, *v); } } }
        if let Some((p, f)) = &mut self.fx { f.process(p, &mut l, &mut r); }
        self.lim.process(&LimP { on: true, ceiling: -0.3, release: 80.0 }, &mut l, &mut r);
        let mut o = [0i16; BLOCK * 2]; let mut pk = 0.0f32; for i in 0..BLOCK { pk = pk.max(l[i].abs()).max(r[i].abs()); o[i * 2] = (l[i] * 32767.0) as i16; o[i * 2 + 1] = (r[i] * 32767.0) as i16; }
        let s = self.late.min(BLOCK); self.late -= s; put(&o[s * 2..]); pk
    }
    fn finish(&mut self, tail: bool, put: &mut dyn FnMut(&[i16])) {
        self.buf.resize(self.buf.len().div_ceil(BLOCK * 2) * BLOCK * 2, 0.0); let b = std::mem::take(&mut self.buf); for c in b.chunks_exact(BLOCK * 2) { self.block(c, put); }
        self.block(&[0.0; BLOCK * 2], put); if !(tail && self.long) { return; }
        // L'écho et la réverbération se terminent seuls, en 8 s au plus.
        let mut calm = 0; for _ in 0..3200 { if self.block(&[0.0; BLOCK * 2], put) < 0.0015 { calm += 1; if calm > 300 { break; } } else { calm = 0; } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn go(src: &[i16], fx: SoundFx) -> Vec<i16> { let mut o = vec![]; render(src, &Recipe { fx, voice: None, start: 0, end: 0, tail: true }, &mut |x| o.extend_from_slice(x)); o }
    fn sine(f: f32, n: usize) -> Vec<i16> { (0..n).flat_map(|i| { let v = ((i as f32 * f / 48000.0 * std::f32::consts::TAU).sin() * 12000.0) as i16; [v, v] }).collect() }
    /// Fréquence par passages à zéro, au milieu du son.
    fn freq(x: &[i16]) -> f32 { let m: Vec<i16> = x.chunks_exact(2).map(|f| f[0]).collect(); let q = &m[m.len() / 4..m.len() * 3 / 4]; q.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count() as f32 * 48000.0 / q.len() as f32 }
    #[test]
    fn untouched_when_nothing_is_set() { let x = sine(440.0, 48000); let y = go(&x, SoundFx::default()); assert!((y.len() as i64 - x.len() as i64).abs() < 500); assert!(x[2000..90000].iter().zip(&y[2000..]).all(|(a, b)| (a - b).abs() <= 1)); }
    #[test]
    fn speed_and_pitch_are_independent() {
        for f in [110.0, 440.0, 1500.0] {
            let x = sine(f, 96000);
            for (speed, semis, tape, len, hz) in [(2.0, 0.0, false, 0.5, 1.0), (0.5, 0.0, false, 2.0, 1.0), (1.0, 12.0, false, 1.0, 2.0), (1.0, -12.0, false, 1.0, 0.5), (1.5, -5.0, false, 1.0 / 1.5, 0.749), (0.5, 0.0, true, 2.0, 0.5), (1.5, 0.0, true, 1.0 / 1.5, 1.5)] {
                let y = go(&x, SoundFx { speed, semis, tape, ..Default::default() });
                assert!((y.len() as f32 / x.len() as f32 / len - 1.0).abs() < 0.01, "durée {f} {speed} {semis} {tape} : {}", y.len()); assert!((freq(&y) / f / hz - 1.0).abs() < 0.02, "hauteur {f} {speed} {semis} {tape} : {}", freq(&y));
                // Le volume reste régulier : pas de trous ni de battements entre les morceaux.
                let e: Vec<f32> = y[9600..y.len() - 9600].chunks_exact(4800).map(|c| (c.iter().map(|v| (*v as f32).powi(2)).sum::<f32>() / c.len() as f32).sqrt()).collect(); let (lo, hi) = e.iter().fold((f32::MAX, 0.0f32), |m, v| (m.0.min(*v), m.1.max(*v))); assert!(lo / hi > 0.85, "volume irrégulier {f} {speed} {semis} : {lo} {hi}");
            }
        }
    }
    #[test]
    fn reverse_and_trim() {
        let x: Vec<i16> = (0..48000).flat_map(|i| [(i / 4) as i16, 0]).collect(); let mut o = vec![];
        render(&x, &Recipe { fx: SoundFx { reverse: true, ..Default::default() }, voice: None, start: 12000, end: 24000, tail: false }, &mut |b| o.extend_from_slice(b));
        assert!((o[0] - 23999 / 4).abs() <= 2, "{}", o[0]); assert!((o[11990 * 2] - 12009 / 4).abs() <= 2); assert!(o.len() / 2 < 12300);
    }
    #[test]
    fn echo_rings_out_and_never_clips() {
        let mut x = vec![0i16; 9600]; x[..2000].fill(32000); let mut fx = SoundFx::default(); fx.v.verb_mix = 60.0; fx.v.verb_size = 95.0; fx.v.echo_mix = 60.0; fx.v.echo_back = 60.0; fx.bass = 12.0;
        let y = go(&x, fx); assert!(y.len() > 96000 * 2, "la queue est coupée : {}", y.len()); assert!(y.iter().all(|v| v.unsigned_abs() < 32700));
    }
    #[test]
    fn strange_values_and_tiny_sounds() { for n in [0usize, 1, 2, 60, 1500] { for speed in [0.25, 1.0, 4.0] { for semis in [-24.0, 0.0, 24.0] { let _ = go(&sine(300.0, n), SoundFx { speed, semis, reverse: n % 2 == 0, ..Default::default() }); } } } }
}
