//! Chaîne « modificateur de voix ». Elle s'ajoute aux réglages du micro sans les toucher.
use super::{coef, eq::{Kind, Svf}, fx::{saturate, Echo, EchoP, Verb, VerbP}, shift::{Shift, ShiftP}};
const SR: f32 = crate::RATE as f32;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct VoiceP {
    pub on: bool, pub shift: ShiftP,
    pub ring: f32, pub ring_mix: f32, /** 0 à 1 : son « 8 bits ». */ pub crush: f32, pub chorus: f32,
    pub low: f32, pub high: f32, pub presence: f32, pub drive: f32,
    pub echo: EchoP, pub verb: VerbP, pub gain: f32,
}
pub struct VoiceFx { shift: Shift, lo: [Svf; 2], hi: [Svf; 2], pr: Svf, set: [f32; 3], ph: f32, held: [f32; 2], cnt: f32, line: Vec<f32>, w: usize, lfo: f32, echo: Echo, verb: Verb, wet: f32, last: VoiceP }
impl Default for VoiceFx { fn default() -> Self { VoiceFx { shift: Shift::default(), lo: Default::default(), hi: Default::default(), pr: Svf::default(), set: [0.0; 3], ph: 0.0, held: [0.0; 2], cnt: 0.0, line: vec![0.0; 2048], w: 0, lfo: 0.0, echo: Echo::default(), verb: Verb::default(), wet: 0.0, last: VoiceP::default() } } }

impl VoiceFx {
    pub fn process(&mut self, p: &VoiceP, l: &mut [f32], r: &mut [f32]) {
        if !p.on && self.wet == 0.0 { return; }
        // À l'extinction, l'ancienne voix se termine en fondu.
        if p.on { self.last = *p; }
        let (t, p) = (if p.on { 1.0 } else { 0.0 }, self.last);
        let mut dry = [[0.0f32; crate::BLOCK]; 2];
        dry[0][..l.len()].copy_from_slice(l); dry[1][..r.len()].copy_from_slice(r);
        self.shift.process(&p.shift, l, r);
        if self.set != [p.low, p.high, p.presence] {
            self.set = [p.low, p.high, p.presence];
            for (f, q) in self.lo.iter_mut().zip([0.5412, 1.3066]) { f.set(Kind::LowCut, p.low.max(20.0), 0.0, q); }
            for (f, q) in self.hi.iter_mut().zip([0.5412, 1.3066]) { f.set(Kind::HighCut, p.high.clamp(100.0, 20000.0), 0.0, q); }
            self.pr.set(Kind::Bell, 2400.0, p.presence, 0.9);
        }
        for i in 0..l.len() {
            for (c, v) in [&mut l[i], &mut r[i]].into_iter().enumerate() {
                let mut y = *v;
                if p.low > 25.0 { for f in &mut self.lo { y = f.tick(c, y); } }
                if p.high < 19000.0 { for f in &mut self.hi { y = f.tick(c, y); } }
                if p.presence != 0.0 { y = self.pr.tick(c, y); }
                *v = y;
            }
        }
        saturate(p.drive, l, r);
        if p.crush > 0.0 {
            let hold = 1.0 + p.crush * 11.0; let q = 2f32.powf(14.0 - p.crush * 9.0);
            for (a, b) in l.iter_mut().zip(r.iter_mut()) { self.cnt += 1.0; if self.cnt >= hold { self.cnt -= hold; self.held = [(*a * q).round() / q, (*b * q).round() / q]; } *a = self.held[0]; *b = self.held[1]; }
        }
        if p.ring_mix > 0.0 {
            for (a, b) in l.iter_mut().zip(r.iter_mut()) { self.ph = (self.ph + p.ring / SR).fract(); let m = 1.0 - p.ring_mix + p.ring_mix * 1.4 * (self.ph * std::f32::consts::TAU).sin(); *a *= m; *b *= m; }
        }
        if p.chorus > 0.0 {
            let n = self.line.len();
            for (a, b) in l.iter_mut().zip(r.iter_mut()) {
                self.line[self.w] = (*a + *b) * 0.5;
                self.lfo = (self.lfo + 0.6 / SR).fract();
                let rd = |ph: f32| { let d = 900.0 + 240.0 * ((self.lfo + ph).fract() * std::f32::consts::TAU).sin(); let i = d as usize; let f = d - i as f32; let (x, y) = (self.line[(self.w + n - i) % n], self.line[(self.w + n - i - 1) % n]); x + (y - x) * f };
                let k = 1.0 / (1.0 + 0.5 * p.chorus);
                *a = (*a + rd(0.0) * p.chorus) * k; *b = (*b + rd(0.37) * p.chorus) * k;
                self.w = (self.w + 1) % n;
            }
        }
        self.echo.process(&p.echo, l, r);
        self.verb.process(&p.verb, l, r);
        let k = coef(12.0, SR);
        for i in 0..l.len() {
            self.wet += (t - self.wet) * k;
            l[i] = dry[0][i] + (l[i] * p.gain - dry[0][i]) * self.wet; r[i] = dry[1][i] + (r[i] * p.gain - dry[1][i]) * self.wet;
        }
        if t == 0.0 && self.wet < 1e-3 {
            self.wet = 0.0;
            // Rien ne doit ressortir de l'ancienne voix au prochain allumage.
            let off = VoiceP::default();
            let (mut a, mut b) = ([0.0f32; crate::BLOCK], [0.0f32; crate::BLOCK]);
            self.shift.process(&off.shift, &mut a, &mut b); self.echo.silence(); self.verb.silence(); self.line.fill(0.0); self.held = [0.0; 2];
        }
    }
}
