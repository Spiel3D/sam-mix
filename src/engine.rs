//! Le moteur : tranches -> traitements -> matrice d'envois -> sorties. Aucune allocation pendant le calcul.
use crate::dsp::{aec::{Aec, AecP}, coef, db_to_lin, dynamics::*, eq::{Eq, EqP}, fx::*, howl::{Howl, HowlP}, voicefx::{VoiceFx, VoiceP}, lin_to_db, voice::Denoise};
use crate::shared::Shared;
use crate::{BLOCK, MAX_BUSES, MAX_STRIPS, RATE};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

/// 4 s de silence, en blocs.
const IDLE: u32 = 1600;
pub const MAX_DELAY: usize = 24_000;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Chan { #[default] Stereo, Left, Right, Mono, Swap }

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct StripP {
    pub active: bool, pub trim: f32, pub chan: Chan, pub invert: bool,
    pub denoise: bool, pub denoise_amt: f32,
    pub gate: GateP, pub deess: DeessP, pub comp: CompP, pub eq: EqP, pub comp_first: bool,
    pub gen: Option<GenP>, pub aec: AecP, pub howl: HowlP, pub voice: VoiceP, pub pitch: f32, pub level: LevelP, pub sat: f32, pub width: f32, pub echo: EchoP, pub verb: VerbP,
    pub gain: f32, pub pan: f32, pub mute: bool, pub solo: bool,
    pub sends: [f32; MAX_BUSES],
    /// Balance propre à chaque flèche.
    pub pans: [f32; MAX_BUSES],
    pub duck_key: bool, pub duck: f32,
}
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct BusP { pub active: bool, pub eq: EqP, pub comp: CompP, pub width: f32, pub pan: f32, pub lim: LimP, pub gain: f32, pub mute: bool, pub chan: Chan, pub delay: usize, pub listen: bool, /** Nœud : ne va vers aucun appareil, seulement vers d'autres sorties. */ pub node: bool, pub sends: [f32; MAX_BUSES], pub pans: [f32; MAX_BUSES] }
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct DuckP { pub threshold: f32, pub attack: f32, pub hold: f32, pub release: f32 }
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct EngineP { pub strips: [StripP; MAX_STRIPS], pub buses: [BusP; MAX_BUSES], pub duck: DuckP }

type Buf = [f32; BLOCK];
struct Strip { l: Buf, r: Buf, last: [f32; 2], trim: f32, den: Denoise, gate: Gate, eq: Eq, deess: Deess, comp: Comp, gen: Gen, howl: Howl, voice: VoiceFx, pitch: Pitch, level: Level, echo: Echo, verb: Verb, quiet: u32, g: [[f32; 2]; MAX_BUSES] }
impl Default for Strip {
    fn default() -> Self {
        Strip { l: [0.0; BLOCK], r: [0.0; BLOCK], last: [0.0; 2], trim: 1.0, den: Denoise::default(), gate: Gate::default(), eq: Eq::default(), deess: Deess::default(), comp: Comp::default(), gen: Gen::default(), howl: Howl::default(), voice: VoiceFx::default(), pitch: Pitch::default(), level: Level::default(), echo: Echo::default(), verb: Verb::default(), quiet: 0, g: [[0.0; 2]; MAX_BUSES] }
    }
}
struct Bus { l: Buf, r: Buf, eq: Eq, comp: Comp, lufs: Lufs, lim: Limiter, quiet: u32, g: f32, dl: Vec<f32>, dp: usize, tone: u32, ph: f32, sg: [[f32; 2]; MAX_BUSES] }

pub struct Engine { aec: Box<Aec>, aec_who: (usize, usize), far: [[Buf; 2]; MAX_BUSES], tick: u32, sh: Arc<Shared>, p: Box<EngineP>, strips: Vec<Strip>, buses: Vec<Bus>, duck_env: f32, duck_hold: f32, duck: f32 }

fn peak(b: &Buf) -> f32 { b.iter().fold(0.0f32, |a, x| a.max(x.abs())) }
fn chan(c: Chan, l: &mut Buf, r: &mut Buf) {
    match c {
        Chan::Stereo => {}
        Chan::Left => *r = *l,
        Chan::Right => *l = *r,
        Chan::Mono => for i in 0..BLOCK { let m = (l[i] + r[i]) * 0.5; l[i] = m; r[i] = m; },
        Chan::Swap => std::mem::swap(l, r),
    }
}

/// Ajoute un son à une sortie, avec un volume qui glisse jusqu'à sa nouvelle valeur.
fn mix_in(cur: &mut [f32; 2], to: [f32; 2], l: &Buf, r: &Buf, dl: &mut Buf, dr: &mut Buf) {
    if cur[0] + cur[1] + to[0] + to[1] < 1e-7 { *cur = [0.0; 2]; return; }
    for (c, (src, dst)) in [(l, dl), (r, dr)].into_iter().enumerate() {
        let mut end = cur[c] + (to[c] - cur[c]) * 0.4;
        if (to[c] - end).abs() < 1e-5 { end = to[c]; }
        let dv = (end - cur[c]) / BLOCK as f32;
        let mut v = cur[c];
        for k in 0..BLOCK { v += dv; dst[k] += src[k] * v; }
        cur[c] = end;
    }
}
/// Une sortie générale joue sur plusieurs appareils : chacun a sa file.
fn send_out(o: &crate::shared::Slot, io: &[f32]) { o.ring.push(io); for q in &o.subs { if q.flowing.load(Relaxed) { q.ring.push(io); } } }

impl Engine {
    pub fn new(sh: Arc<Shared>) -> Self {
        Engine {
            aec: Box::default(), aec_who: (usize::MAX, 0), far: [[[0.0; BLOCK]; 2]; MAX_BUSES], tick: 0, sh, p: Box::default(),
            strips: (0..MAX_STRIPS).map(|_| Strip::default()).collect(),
            buses: (0..MAX_BUSES).map(|_| Bus { l: [0.0; BLOCK], r: [0.0; BLOCK], eq: Eq::default(), comp: Comp::default(), lufs: Lufs::default(), lim: Limiter::default(), quiet: 0, g: 0.0, dl: vec![0.0; MAX_DELAY * 2], dp: 0, tone: 0, ph: 0.0, sg: [[0.0; 2]; MAX_BUSES] }).collect(),
            duck_env: 0.0, duck_hold: 0.0, duck: 0.0,
        }
    }

    pub fn process(&mut self) {
        crate::shared::beat();
        // Échange de boîtes : ni allocation ni libération dans le fil audio.
        if let Ok(mut n) = self.sh.params.try_lock() {
            if n.0 { std::mem::swap(&mut self.p, &mut n.1); n.0 = false; }
        }
        let Engine { sh, p, strips, buses, aec, aec_who, far, tick, .. } = self;
        // Une seule entrée à la fois retire l'écho : la première qui le demande.
        let who = p.strips.iter().position(|s| s.active && s.aec.on).map_or((usize::MAX, 0), |i| (i, p.strips[i].aec.from.min(MAX_BUSES - 1)));
        if who != *aec_who { aec.reset(); if aec_who.0 < MAX_STRIPS { sh.strip_m[aec_who.0].aec.store(0, Relaxed); } *aec_who = who; }
        let mut looped = usize::MAX;
        let tap = sh.tap_sel.load(Relaxed);
        let mut key = 0.0f32;
        let caps: [(u32, u32); 3] = std::array::from_fn(|k| (sh.caps[k].post.load(Relaxed), sh.caps[k].pre.load(Relaxed)));
        let mut took = [[0.0f32; BLOCK * 2]; 3];
        let add = |o: &mut [f32; BLOCK * 2], l: &Buf, r: &Buf| for k in 0..BLOCK { o[k * 2] += l[k]; o[k * 2 + 1] += r[k]; };

        for (i, s) in strips.iter_mut().enumerate() {
            let sp = &p.strips[i];
            if !sp.active { s.g = [[0.0; 2]; MAX_BUSES]; continue; }
            let slot = &sh.inputs[i];
            let mut io = [0.0f32; BLOCK * 2];
            let mut n = slot.ring.pop(&mut io);
            // Entrée « type d'applis » : chaque appli a sa propre file, on additionne ici.
            for q in &slot.subs {
                if q.ring.is_empty() { continue; }
                let mut x = [0.0f32; BLOCK * 2];
                let k = q.ring.pop(&mut x);
                if k < BLOCK && q.flowing.load(Relaxed) { slot.drops.fetch_add(1, Relaxed); }
                if n < BLOCK { io[n * 2..].fill(0.0); n = BLOCK; }
                for (a, b) in io.iter_mut().zip(&x[..k * 2]) { *a += b; }
            }
            if let Some(g) = &sp.gen { s.gen.fill(g, &mut io); n = BLOCK; }
            if n > 0 { s.last = [io[n * 2 - 2], io[n * 2 - 1]]; }
            if n < BLOCK {
                if slot.flowing.load(Relaxed) { slot.drops.fetch_add(1, Relaxed); }
                // Trou : on éteint le dernier échantillon en douceur au lieu de claquer.
                for f in io[n * 2..].chunks_exact_mut(2) { s.last[0] *= 0.93; s.last[1] *= 0.93; f[0] = s.last[0]; f[1] = s.last[1]; }
                if s.last[0].abs() + s.last[1].abs() < 1e-6 { s.last = [0.0; 2]; }
            }
            // Avant le gain : tourner le bouton Gain ne dérègle pas l'écoute des enceintes.
            if who.0 == i {
                for k in 0..BLOCK { let c = |v: f32| if v.is_finite() { v.clamp(-4.0, 4.0) } else { 0.0 }; s.l[k] = c(io[k * 2]); s.r[k] = c(io[k * 2 + 1]); }
                aec.process(&sp.aec, &far[who.1], &mut s.l, &mut s.r); sh.strip_m[i].aec.store(aec.cut.to_bits(), Relaxed);
                for k in 0..BLOCK { io[k * 2] = s.l[k]; io[k * 2 + 1] = s.r[k]; }
            }
            let bare; let mut sp = sp;
            if sh.trial.pass(i, &mut io) { looped = i; if sh.trial.dry.load(Relaxed) { bare = sp.bare(); sp = &bare; } }
            let t = if sp.invert { -sp.trim } else { sp.trim };
            let dt = (t - s.trim) / BLOCK as f32;
            for k in 0..BLOCK {
                s.trim += dt;
                s.l[k] = io[k * 2] * s.trim; s.r[k] = io[k * 2 + 1] * s.trim;
                // Borné à +24 dB : un son absurde venu d'une appli ferait tomber la suppression de bruit, et tout le programme avec.
                for v in [&mut s.l[k], &mut s.r[k]] { *v = if v.is_finite() { v.clamp(-16.0, 16.0) } else { 0.0 }; }
            }
            s.trim = t;
            chan(sp.chan, &mut s.l, &mut s.r);
            // Entrée muette depuis 4 s et queues d'effets éteintes : cette tranche ne coûte plus rien.
            let loud = peak(&s.l) + peak(&s.r) > 0.0;
            s.quiet = if loud { 0 } else { s.quiet.saturating_add(1) };
            if s.quiet > if sp.echo.on || sp.verb.on || sp.voice.on { 24_000 } else { IDLE } { s.l = [0.0; BLOCK]; s.r = [0.0; BLOCK]; if tap == 1 + i as i32 { sh.taps[0].write(&s.l, &s.r); sh.taps[1].write(&s.l, &s.r); } continue; }
            let m = &sh.strip_m[i];
            if m.forget.swap(false, Relaxed) { s.howl.forget(); }
            m.pre[0].put(peak(&s.l)); m.pre[1].put(peak(&s.r));
            if tap == 1 + i as i32 { sh.taps[0].write(&s.l, &s.r); }
            for (o, c) in took.iter_mut().zip(&caps) { if c.1 >> i & 1 == 1 { add(o, &s.l, &s.r); } }
            s.howl.process(&sp.howl, &mut s.l, &mut s.r);
            if sp.howl.on { m.put_cuts(&s.howl.cuts()); }
            let mono = s.l == s.r;
            s.den.process(sp.denoise, sp.denoise_amt, mono, &mut s.l, &mut s.r);
            m.gate.put(-s.gate.process(&sp.gate, &mut s.l, &mut s.r));
            s.voice.process(&sp.voice, &mut s.l, &mut s.r);
            s.pitch.process(sp.pitch != 0.0, sp.pitch, &mut s.l, &mut s.r);
            if sp.comp_first { m.comp_in.put(peak(&s.l).max(peak(&s.r))); m.comp.put(-s.comp.process(&sp.comp, &mut s.l, &mut s.r)); }
            s.eq.process(&sp.eq, &mut s.l, &mut s.r);
            if tap == 1 + i as i32 { sh.put_dynamics(s.eq.dynamics()); }
            m.deess.put(-s.deess.process(&sp.deess, &mut s.l, &mut s.r));
            if !sp.comp_first { m.comp_in.put(peak(&s.l).max(peak(&s.r))); m.comp.put(-s.comp.process(&sp.comp, &mut s.l, &mut s.r)); }
            m.level.store(s.level.process(&sp.level, &mut s.l, &mut s.r).to_bits(), Relaxed);
            saturate(sp.sat, &mut s.l, &mut s.r);
            width(sp.width, &mut s.l, &mut s.r);
            s.echo.process(&sp.echo, &mut s.l, &mut s.r);
            s.verb.process(&sp.verb, &mut s.l, &mut s.r);
            if !(peak(&s.l) + peak(&s.r)).is_finite() { *s = Strip::reset_like(s); }
            if tap == 1 + i as i32 { sh.taps[1].write(&s.l, &s.r); }
            for (o, c) in took.iter_mut().zip(&caps) { if c.0 >> i & 1 == 1 { add(o, &s.l, &s.r); } }
            if sp.duck_key && !sp.mute { key = key.max(peak(&s.l).max(peak(&s.r)) * sp.gain); }
        }

        // Baisse automatique des autres sources quand quelqu'un parle.
        let d = &p.duck;
        let block_rate = RATE as f32 / BLOCK as f32;
        self.duck_env = if key > self.duck_env { key } else { self.duck_env + (key - self.duck_env) * coef(30.0, block_rate) };
        if lin_to_db(self.duck_env) > d.threshold { self.duck_hold = d.hold } else { self.duck_hold = (self.duck_hold - 2.5).max(-1.0) }
        let t = if self.duck_hold > 0.0 { 1.0 } else { 0.0 };
        self.duck += (t - self.duck) * coef(if t > self.duck { d.attack } else { d.release }, block_rate);
        let duck = self.duck;

        let solo = p.strips.iter().any(|s| s.active && s.solo);
        for b in buses.iter_mut() { b.l = [0.0; BLOCK]; b.r = [0.0; BLOCK]; }
        for (i, s) in strips.iter_mut().enumerate() {
            let sp = &p.strips[i];
            if !sp.active { continue; }
            let m = &sh.strip_m[i];
            // Boucle d'essai : toi seul l'entends, sur tes sorties d'écoute.
            let trial = looped == i;
            let dg = if sp.duck < 0.0 && !sp.duck_key { let g = sp.duck * duck; m.duck.put(-g); db_to_lin(g) } else { 1.0 };
            let base = if trial { sp.gain.max(0.25) } else if sp.mute { 0.0 } else { sp.gain * dg };
            let (pl, pr) = ((1.0 - sp.pan).min(1.0), (1.0 + sp.pan).min(1.0));
            m.post[0].put(peak(&s.l) * base * pl); m.post[1].put(peak(&s.r) * base * pr);
            for (j, b) in buses.iter_mut().enumerate() {
                let bp = &p.buses[j];
                let on = bp.active && if trial { bp.listen } else { !(solo && bp.listen && !sp.solo) };
                let g = if on { base * if trial { 1.0 } else { sp.sends[j] } } else { 0.0 };
                let q = sp.pans[j];
                let to = [g * pl * (1.0 - q).min(1.0), g * pr * (1.0 + q).min(1.0)];
                mix_in(&mut s.g[j], to, &s.l, &s.r, &mut b.l, &mut b.r);
            }
        }

        let ticking = sh.ticks.load(Relaxed); if ticking { *tick = (*tick + 1) % 240; } else { *tick = 239; }
        let rec = sh.rec_bus.load(Relaxed);
        // Les nœuds d'abord : ce qu'ils envoient doit arriver aux sorties dans le même bloc.
        for pass in [true, false] {
        if !pass {
            for n in 0..MAX_BUSES {
                let np = &p.buses[n]; if !np.active || !np.node { continue; }
                let (l, r) = (buses[n].l, buses[n].r); let mut sg = buses[n].sg;
                for (j, b) in buses.iter_mut().enumerate().filter(|(j, _)| p.buses[*j].active && !p.buses[*j].node) { let (g, q) = (np.sends[j], np.pans[j]); mix_in(&mut sg[j], [g * (1.0 - q).min(1.0), g * (1.0 + q).min(1.0)], &l, &r, &mut b.l, &mut b.r); }
                buses[n].sg = sg;
            }
        }
        for (j, b) in buses.iter_mut().enumerate() {
            let bp = &p.buses[j];
            if !bp.active { b.g = 0.0; b.sg = [[0.0; 2]; MAX_BUSES]; continue; }
            if bp.node != pass { continue; }
            let m = &sh.bus_m[j];
            if b.tone == 0 && !(ticking && bp.listen) && sh.tone[j].load(Relaxed) == 0 && peak(&b.l) + peak(&b.r) == 0.0 { b.quiet = b.quiet.saturating_add(1); } else { b.quiet = 0; }
            if b.quiet > IDLE {
                // Silence : on garde le débit vers la carte son sans rien calculer.
                b.g = if bp.mute { 0.0 } else { bp.gain };
                let z = [0.0f32; BLOCK * 2]; far[j] = [[0.0; BLOCK]; 2];
                if rec == j as i32 { sh.rec.push(&z); }
                if tap == 100 + j as i32 { sh.taps[0].write(&b.l, &b.r); sh.taps[1].write(&b.l, &b.r); }
                if !bp.node { send_out(&sh.outputs[j], &z); }
                continue;
            }
            chan(bp.chan, &mut b.l, &mut b.r);
            if tap == 100 + j as i32 { sh.taps[0].write(&b.l, &b.r); }
            b.eq.process(&bp.eq, &mut b.l, &mut b.r);
            if tap == 100 + j as i32 { sh.put_dynamics(b.eq.dynamics()); }
            m.comp.put(-b.comp.process(&bp.comp, &mut b.l, &mut b.r));
            width(bp.width, &mut b.l, &mut b.r);
            if bp.pan != 0.0 { let (x, y) = ((1.0 - bp.pan).min(1.0), (1.0 + bp.pan).min(1.0)); b.l.iter_mut().for_each(|v| *v *= x); b.r.iter_mut().for_each(|v| *v *= y); }
            let t = if bp.mute { 0.0 } else { bp.gain };
            let end = b.g + (t - b.g) * 0.4;
            let end = if (t - end).abs() < 1e-5 { t } else { end };
            let dv = (end - b.g) / BLOCK as f32;
            for k in 0..BLOCK { b.g += dv; b.l[k] *= b.g; b.r[k] *= b.g; }
            b.g = end;
            let ask = sh.tone[j].swap(0, Relaxed);
            if ask > 0 { b.tone = ask; b.ph = 0.0; }
            if b.tone > 0 {
                for k in 0..BLOCK {
                    let left = b.tone as f32;
                    let e = (left / 6000.0).min(1.0) * 0.12;
                    b.ph = (b.ph + 660.0 / RATE as f32).fract();
                    let v = (b.ph * std::f32::consts::TAU).sin() * e;
                    b.l[k] += v; b.r[k] += v;
                    b.tone = b.tone.saturating_sub(1);
                }
            }
            // Un tic toutes les 0,6 s, au même instant dans chaque sortie : le retard réglé s'entend tout de suite.
            if ticking && bp.listen && *tick < 4 { for k in 0..BLOCK { let at = (*tick as usize * BLOCK + k) as f32; let v = (at * 0.26).sin() * (-at / 90.0).exp() * 0.5; b.l[k] += v; b.r[k] += v; } }
            m.lim.put(-b.lim.process(&bp.lim, &mut b.l, &mut b.r));
            if !(peak(&b.l) + peak(&b.r)).is_finite() { b.l = [0.0; BLOCK]; b.r = [0.0; BLOCK]; b.eq = Eq::default(); b.comp = Comp::default(); b.lim = Limiter::default(); }
            m.post[0].put(peak(&b.l)); m.post[1].put(peak(&b.r));
            m.lufs.store(b.lufs.process(&b.l, &b.r).to_bits(), Relaxed);
            if tap == 100 + j as i32 { sh.taps[1].write(&b.l, &b.r); }
            for (o, c) in took.iter_mut().zip(&caps) { if c.0 >> (16 + j) & 1 == 1 { add(o, &b.l, &b.r); } }
            let mut io = [0.0f32; BLOCK * 2];
            for k in 0..BLOCK { io[k * 2] = b.l[k]; io[k * 2 + 1] = b.r[k]; }
            // L'enregistrement est pris avant le retard d'alignement.
            if rec == j as i32 && sh.rec.push(&io) < BLOCK { sh.rec_lost.fetch_add(1, Relaxed); }
            if bp.node { continue; }
            for f in io.chunks_exact_mut(2) {
                let w = b.dp * 2;
                b.dl[w] = f[0]; b.dl[w + 1] = f[1];
                let r = ((b.dp + MAX_DELAY - bp.delay.min(MAX_DELAY - 1)) % MAX_DELAY) * 2;
                f[0] = b.dl[r]; f[1] = b.dl[r + 1];
                b.dp = (b.dp + 1) % MAX_DELAY;
            }
            if who.0 < MAX_STRIPS && who.1 == j { for k in 0..BLOCK { far[j][0][k] = io[k * 2]; far[j][1][k] = io[k * 2 + 1]; } }
            send_out(&sh.outputs[j], &io);
        }
        }
        for (k, c) in caps.iter().enumerate() { if c.0 | c.1 != 0 { sh.caps[k].ring.push(&took[k]); } }
    }
}
impl Strip {
    fn reset_like(s: &Strip) -> Strip { Strip { trim: s.trim, g: s.g, ..Strip::default() } }
}

impl StripP {
    /// La même entrée sans aucun effet : seuls restent le gain, le volume, la balance et les envois.
    pub fn bare(&self) -> StripP { StripP { active: true, trim: self.trim, chan: self.chan, invert: self.invert, gen: self.gen, gain: self.gain, pan: self.pan, mute: self.mute, solo: self.solo, sends: self.sends, pans: self.pans, width: 1.0, ..StripP::default() } }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> (Arc<Shared>, Engine, EngineP) {
        let sh = Arc::new(Shared::new());
        let e = Engine::new(sh.clone());
        let mut p = EngineP::default();
        for s in &mut p.strips { s.trim = 1.0; s.gain = 1.0; s.width = 1.0; }
        for b in &mut p.buses { b.gain = 1.0; b.width = 1.0; }
        (sh, e, p)
    }
    fn to(v: &[f32]) -> [f32; MAX_BUSES] { let mut a = [0.0; MAX_BUSES]; a[..v.len()].copy_from_slice(v); a }
    /// Entrée -> nœud -> deux sorties. Nœud éteint : plus rien, sans toucher à l'envoi direct.
    #[test]
    fn node_feeds_its_outputs() {
        let (sh, mut e, mut p) = setup(); p.strips[0].active = true; p.strips[0].sends = to(&[0.0, 0.0, 0.0, 1.0]); p.strips[1].active = true; p.strips[1].sends = to(&[1.0]);
        for b in [0, 1, 3] { p.buses[b].active = true; } p.buses[3].node = true; p.buses[3].sends = to(&[0.5, 1.0]);
        let o = run(&sh, &mut e, &p, &[0.4, 0.1], 80); near(o[0][0], 0.3); near(o[1][0], 0.4); near(o[3][0], 0.0);
        p.buses[3].mute = true; let o = run(&sh, &mut e, &p, &[0.4, 0.1], 80); near(o[0][0], 0.1); near(o[1][0], 0.0);
    }
    #[test]
    fn trial_loops_only_in_listen_outputs() {
        use crate::shared::Trial; let (sh, mut e, mut p) = setup(); let s = &mut p.strips[0]; s.active = true; s.sends[1] = 1.0;
        p.buses[0].active = true; p.buses[0].listen = true; p.buses[1].active = true;
        sh.trial.start(0, 100); run(&sh, &mut e, &p, &[0.5], 60); assert_eq!(sh.trial.state.load(Relaxed), Trial::READY);
        assert!(sh.trial.play()); let o = run(&sh, &mut e, &p, &[0.0], 22); assert!((o[0][0] - 0.5).abs() < 0.02, "tu t'entends : {}", o[0][0]); assert!(o[1][0].abs() < 1e-3, "les autres non : {}", o[1][0]);
        sh.trial.stop(); let o = run(&sh, &mut e, &p, &[0.25], 60); assert!((o[1][0] - 0.25).abs() < 0.01 && o[0][0].abs() < 1e-3, "retour au micro : {o:?}");
    }
    /// Le jeu sort sur les enceintes, le micro le reprend 20 ms plus tard : Discord ne doit plus l'entendre.
    #[test]
    fn speakers_leave_the_mic() {
        let mut left = [0.0f32; 2];
        for on in [false, true] {
            let (sh, mut e, mut p) = setup(); for b in 0..2 { p.buses[b].active = true; } p.buses[0].listen = true;
            p.strips[0].active = true; p.strips[0].sends[1] = 1.0; p.strips[0].aec = AecP { on, from: 0, amount: 0.7 }; p.strips[1].active = true; p.strips[1].sends[0] = 1.0; sh.send_params(&p);
            let (mut seed, mut lp, mut past, mut x) = (7u32, 0.0f32, std::collections::VecDeque::from(vec![0.0f32; 960]), [0.0f32; BLOCK * 2]);
            for n in 0..2400 {
                let mut mic = [0.0; BLOCK * 2]; for f in mic.chunks_exact_mut(2) { let v = past.pop_front().unwrap() * 0.4; f[0] = v; f[1] = v; } sh.inputs[0].ring.push(&mic);
                let mut game = [0.0; BLOCK * 2]; for f in game.chunks_exact_mut(2) { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); lp += (seed as f32 / u32::MAX as f32 * 2.0 - 1.0 - lp) * 0.3; f[0] = lp * 0.5; f[1] = f[0]; } sh.inputs[1].ring.push(&game);
                e.process(); sh.outputs[0].ring.pop(&mut x); for f in x.chunks_exact(2) { past.push_back(f[0]); } sh.outputs[1].ring.pop(&mut x); if n > 1600 { left[on as usize] += x.iter().map(|v| v * v).sum::<f32>(); }
            }
        }
        let db = 10.0 * (left[0] / left[1].max(1e-12)).log10(); println!("écho retiré dans le moteur : {db:.1} dB"); assert!(db > 25.0);
    }
    /// Injecte un niveau continu par tranche, renvoie le niveau final de chaque sortie.
    fn run(sh: &Shared, e: &mut Engine, p: &EngineP, lv: &[f32], blocks: usize) -> Vec<[f32; 2]> {
        sh.send_params(p);
        let mut out = vec![[0.0; 2]; MAX_BUSES];
        for _ in 0..blocks {
            for (i, v) in lv.iter().enumerate() { sh.inputs[i].ring.push(&[*v; BLOCK * 2]); }
            e.process();
            for (j, o) in out.iter_mut().enumerate() { let mut io = [0.0; BLOCK * 2]; if sh.outputs[j].ring.pop(&mut io) > 0 { *o = [io[238], io[239]]; } }
        }
        out
    }
    fn near(a: f32, b: f32) { assert!((a - b).abs() < 1e-3, "{a} au lieu de {b}"); }

    #[test]
    fn free_routing_matrix_with_send_levels() {
        let (sh, mut e, mut p) = setup();
        for i in 0..3 { p.strips[i].active = true; p.buses[i].active = true; }
        p.strips[0].sends = to(&[1.0, 0.0, 0.5]);
        p.strips[1].sends = to(&[0.0, 1.0]);
        p.strips[2].sends = to(&[0.25, 1.0]);
        p.strips[1].pans[1] = -1.0;
        let o = run(&sh, &mut e, &p, &[0.1, 0.2, 0.4], 60);
        near(o[1][1], 0.4); // la flèche tout à gauche ne laisse rien à droite
        near(o[0][0], 0.2); near(o[1][0], 0.6); near(o[2][0], 0.05); near(o[3][0], 0.0);
    }
    #[test]
    fn mute_pan_and_solo_only_on_listen_bus() {
        let (sh, mut e, mut p) = setup();
        for i in 0..2 { p.strips[i].active = true; p.buses[i].active = true; p.strips[i].sends = [1.0; MAX_BUSES]; }
        p.buses[0].listen = true;
        p.strips[1].solo = true; p.strips[1].pan = 1.0;
        let o = run(&sh, &mut e, &p, &[0.1, 0.2], 60);
        near(o[0][0], 0.0); near(o[0][1], 0.2); // casque : seulement la tranche en solo, à droite
        near(o[1][0], 0.1); near(o[1][1], 0.3); // micro virtuel : le mixage complet continue
        p.strips[1].mute = true; p.strips[1].solo = false;
        let o = run(&sh, &mut e, &p, &[0.1, 0.2], 60);
        near(o[0][0], 0.1); near(o[1][1], 0.1);
    }
    #[test]
    fn capture_before_and_after_effects() {
        let (sh, mut e, mut p) = setup();
        for i in 0..2 { p.strips[i].active = true; p.strips[i].sends[0] = 1.0; } p.buses[0].active = true;
        p.strips[0].chan = Chan::Stereo; p.strips[0].width = 1.0; p.strips[0].eq.on = true;
        p.strips[0].eq.bands[0] = crate::dsp::eq::BandP { on: true, kind: crate::dsp::eq::Kind::LowCut, freq: 200.0, gain: 0.0, q: 0.707, slope: 24, ..Default::default() };
        sh.caps[1].post.store(1, Relaxed); sh.caps[2].pre.store(1, Relaxed); sh.caps[0].post.store(1 << 16, Relaxed);
        run(&sh, &mut e, &p, &[0.4, 0.2], 200);
        let last = |k: usize| { let mut x = vec![0.0; 65536 * 2]; let n = sh.caps[k].ring.pop(&mut x); assert_eq!(n, 200 * BLOCK); x[n * 2 - 1] };
        near(last(2), 0.4); assert!(last(1).abs() < 0.01, "le coupe-bas a retiré le continu"); near(last(0), 0.2);
    }
    #[test]
    fn ducking_lowers_then_returns() {
        let (sh, mut e, mut p) = setup();
        p.buses[0].active = true;
        for i in 0..2 { p.strips[i].active = true; }
        p.strips[0].duck_key = true;
        p.strips[1].sends[0] = 1.0; p.strips[1].duck = -20.0;
        p.duck = DuckP { threshold: -30.0, attack: 20.0, hold: 200.0, release: 200.0 };
        near(run(&sh, &mut e, &p, &[0.5, 0.5], 400)[0][0], 0.05);
        near(run(&sh, &mut e, &p, &[0.0, 0.5], 1200)[0][0], 0.5);
    }
    #[test]
    fn bus_delay_is_exact() {
        let (sh, mut e, mut p) = setup();
        p.strips[0].active = true; p.strips[0].sends[0] = 1.0; p.buses[0].active = true;
        sh.send_params(&p);
        let go = |e: &mut Engine| { let mut y = vec![]; for b in 0..60 { let mut x = [0.0; 240]; if b == 30 { x[0] = 0.8; } sh.inputs[0].ring.push(&x); e.process(); let mut io = [0.0; 240]; sh.outputs[0].ring.pop(&mut io); y.extend(io.iter().step_by(2).copied()); } y.iter().position(|v| *v > 0.5).unwrap() };
        let a = go(&mut e);
        p.buses[0].delay = 480;
        sh.send_params(&p);
        assert_eq!(go(&mut e) - a, 480);
    }
    #[test]
    fn apps_of_a_group_are_added() {
        let (sh, mut e, mut p) = setup();
        p.strips[0].active = true; p.strips[0].sends[0] = 1.0; p.buses[0].active = true;
        sh.send_params(&p);
        let mut o = 0.0;
        for _ in 0..60 { for (k, v) in [(0, 0.1), (3, 0.25)] { sh.inputs[0].subs[k].ring.push(&[v; BLOCK * 2]); } e.process(); let mut io = [0.0; 240]; sh.outputs[0].ring.pop(&mut io); o = io[200]; }
        near(o, 0.35);
    }
    #[test]
    fn every_voice_is_bounded_and_switches_cleanly() {
        let own = vec![];
        let (sh, mut e, mut p) = setup();
        p.strips[0].active = true; p.strips[0].sends[0] = 1.0; p.buses[0].active = true;
        let (mut ph, mut n) = (0.0f32, 0u32);
        for v in crate::voices::builtin() {
            let mut m = crate::config::Mix::default(); m.strips.push(crate::config::Strip { id: "s".into(), voice: v.id.clone(), ..Default::default() });
            for on in [true, false] {
                p.strips[0].voice = if on { m.params(&own, &crate::config::Settings::default(), |_| Some(0)).strips[0].voice } else { VoiceP::default() };
                sh.send_params(&p);
                let (mut pk, mut sq) = (0.0f32, 0.0f64);
                for b in 0..600 {
                    let mut io = [0.0; 240];
                    for f in io.chunks_exact_mut(2) { ph = (ph + 140.0 / 48000.0).fract(); n += 1; let env = ((n as f32 / 9000.0).sin().abs()).min(1.0); let x = (1..12).map(|k| (std::f32::consts::TAU * ph * k as f32).sin() / k as f32).sum::<f32>() * 0.15 * env; f[0] = x; f[1] = x; }
                    sh.inputs[0].ring.push(&io); e.process(); let mut o = [0.0; 240]; sh.outputs[0].ring.pop(&mut o);
                    if b > 200 { pk = o.iter().fold(pk, |a, x| a.max(x.abs())); sq += o.iter().map(|x| (x * x) as f64).sum::<f64>(); }
                }
                let db = 10.0 * (sq / (399.0 * 240.0)).log10();
                if on { println!("{:16} {db:6.1} dB, crête {pk:.2}", v.name); }
                assert!(pk < 1.6 && db > -32.0 && db < -10.0, "{} ({on}) : {db} dB, crête {pk}", v.name);
            }
        }
    }
    #[test]
    fn nan_input_never_poisons_the_mix() {
        let (sh, mut e, mut p) = setup();
        p.strips[0].active = true; p.strips[0].sends[0] = 1.0; p.buses[0].active = true; p.strips[0].comp.on = true; p.strips[0].comp.ratio = 4.0;
        run(&sh, &mut e, &p, &[f32::NAN], 5);
        near(run(&sh, &mut e, &p, &[0.0], 60)[0][0], 0.0);
        p.strips[0].comp.on = false;
        near(run(&sh, &mut e, &p, &[0.3], 100)[0][0], 0.3);
    }
    #[test]
    fn full_load_is_far_below_real_time() {
        let (sh, mut e, mut p) = setup();
        for s in &mut p.strips { s.active = true; s.denoise = true; s.denoise_amt = 1.0; s.sends = [1.0; MAX_BUSES]; s.gate.on = true; s.howl = HowlP { on: true, sense: 0.5 }; s.pitch = 3.0; s.level.on = true; s.sat = 0.3; s.echo = EchoP { on: true, time: 300.0, feedback: 0.4, tone: 5000.0, mix: 0.3, ping: false }; s.verb = VerbP { on: true, size: 0.6, damp: 0.4, pre: 10.0, mix: 0.3 }; s.comp.on = true; s.comp.ratio = 3.0; s.deess = DeessP { on: true, freq: 6000.0, threshold: -30.0, range: -10.0 }; s.eq.on = true; for b in &mut s.eq.bands { b.on = true; b.gain = 2.0; } }
        for b in &mut p.buses { b.active = true; b.eq = p.strips[0].eq; b.lim = LimP { on: true, ceiling: -1.0, release: 80.0 }; }
        let t = std::time::Instant::now();
        run(&sh, &mut e, &p, &[0.01; 16], 800);
        let load = t.elapsed().as_secs_f64() / 2.0 * 100.0;
        println!("charge maximale (16 tranches, 8 sorties, tout allumé) : {load:.0} % d'un cœur");
        assert!(load < 90.0);
    }
}
#[cfg(test)]
mod perf {
    use super::*;
    #[test]
    fn everyday_load() {
        let sh = Arc::new(Shared::new()); let mut e = Engine::new(sh.clone()); let mut p = EngineP::default();
        for s in &mut p.strips[..5] { s.active = true; s.trim = 1.0; s.gain = 1.0; s.width = 1.0; s.sends = [1.0; MAX_BUSES]; s.eq.on = true; for b in &mut s.eq.bands[..4] { b.on = true; b.gain = 3.0; } }
        p.strips[0].denoise = true; p.strips[0].denoise_amt = 1.0; p.strips[0].gate.on = true; p.strips[0].gate.range = -40.0; p.strips[0].comp.on = true; p.strips[0].comp.ratio = 3.0;
        for b in &mut p.buses[..3] { b.active = true; b.gain = 1.0; b.width = 1.0; b.lim = LimP { on: true, ceiling: -1.0, release: 80.0 }; }
        sh.send_params(&p);
        let t = std::time::Instant::now();
        for _ in 0..4000 { for i in 0..5 { sh.inputs[i].ring.push(&[0.05; BLOCK * 2]); } e.process(); for o in &sh.outputs { o.ring.clear(); } }
        println!("charge courante (5 sources, 3 sorties, micro traité) : {:.1} % d'un cœur", t.elapsed().as_secs_f64() / 10.0 * 100.0);
    }
}
#[cfg(test)]
#[test]
fn silence_costs_nothing_and_wakes_up() {
    let sh = Arc::new(Shared::new()); let mut e = Engine::new(sh.clone()); let mut p = EngineP::default();
    for s in &mut p.strips { s.active = true; s.trim = 1.0; s.gain = 1.0; s.width = 1.0; s.sends = [1.0; MAX_BUSES]; s.eq.on = true; s.eq.bands[0].on = true; }
    for b in &mut p.buses { b.active = true; b.gain = 1.0; b.width = 1.0; b.lim = LimP { on: true, ceiling: -1.0, release: 80.0 }; }
    sh.send_params(&p);
    let mut go = |v: f32, n: usize| { let t = std::time::Instant::now(); let mut last = 0.0; for _ in 0..n { for i in &sh.inputs { i.ring.push(&[v; BLOCK * 2]); } e.process(); let mut io = [0.0; 240]; sh.outputs[0].ring.pop(&mut io); last = io[238]; for o in &sh.outputs { o.ring.clear(); } } (t.elapsed().as_secs_f64() / (n as f64 * 0.0025) * 100.0, last) };
    let busy = go(0.01, 2000).0; go(0.0, 4000); let idle = go(0.0, 2000);
    println!("charge au repos : {:.1} % contre {busy:.1} %", idle.0);
    assert!(idle.0 < busy * 0.7 && idle.1 == 0.0);
    assert!((go(0.01, 60).1 - 0.16).abs() < 0.01);
}
/// Réglages tirés au hasard, changés sans arrêt, avec des entrées absurdes : rien ne doit planter, sortir du nombre infini ni rester muet.
#[cfg(test)]
#[test]
fn torture() {
    use serde_json::Value;
    struct R(u64); impl R { fn n(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 } fn f(&mut self) -> f64 { (self.n() % 1_000_003) as f64 / 1_000_003.0 } }
    fn shake(v: &mut Value, r: &mut R) {
        match v {
            Value::Object(m) => for (k, x) in m.iter_mut() { if !["id", "source", "output", "kind", "version"].contains(&k.as_str()) { shake(x, r); } },
            Value::Array(a) => for x in a { shake(x, r); },
            Value::Bool(b) => *b = r.n() % 3 > 0,
            Value::Number(n) => { let o = n.as_f64().unwrap_or(0.0); let x = match r.n() % 8 { 0 => 0.0, 1 => o * 100.0, 2 => -o, 3 => r.f() * 24000.0, 4 => (r.f() - 0.5) * 120.0, 5 => o, 6 => 1e30, _ => r.f() }; *v = if n.is_f64() { serde_json::json!(x) } else { serde_json::json!(x.abs().min(100.0) as u64) }; }
            _ => {}
        }
    }
    let sh = Arc::new(Shared::new()); let mut e = Engine::new(sh.clone()); let mut r = R(0x9E37_79B9_7F4A_7C15);
    let mut base = crate::config::Config::default();
    for i in 0..3 { base.mix.buses.push(crate::config::Bus { id: format!("b{i}"), ..Default::default() }); }
    for i in 0..6 { let mut s = crate::config::Strip { id: format!("t{i}"), ..Default::default() }; for b in 0..3 { s.sends.insert(format!("b{b}"), crate::config::SendTo { on: true, ..Default::default() }); } base.mix.strips.push(s); }
    base.clean();
    let json = serde_json::to_value(&base).unwrap(); let (mut done, mut loud) = (0, 0);
    for round in 0..std::env::var("TOURS").ok().and_then(|v| v.parse().ok()).unwrap_or(150usize) {
        let mut j = json.clone(); shake(&mut j, &mut r);
        let mut c = match serde_json::from_value::<crate::config::Config>(j) { Ok(c) => c, Err(e) => { if round < 5 { println!("{e}"); } continue } }; c.clean(); done += 1;
        let ids: Vec<String> = c.mix.strips.iter().map(|s| s.id.clone()).collect(); let outs: Vec<String> = c.mix.buses.iter().map(|b| b.id.clone()).collect();
        let voices = crate::voices::builtin(); for s in &mut c.mix.strips { if r.n() % 2 == 0 { s.voice = voices[r.n() as usize % voices.len()].id.clone(); } }
        sh.send_params(&c.mix.params(&voices, &c.settings, |id| ids.iter().position(|x| x == id).or(outs.iter().position(|x| x == id))));
        for b in 0..200 {
            for (i, s) in sh.inputs.iter().enumerate().take(6) {
                let kind = (round + i + b / 50) % 7; let mut x = [0.0f32; BLOCK * 2];
                for v in &mut x { *v = match kind { 0 => 0.0, 1 => (r.f() * 2.0 - 1.0) as f32, 2 => f32::NAN, 3 => f32::INFINITY, 4 => 1e25, 5 => 1e-41, _ => (r.f() * 8.0 - 4.0) as f32 }; }
                if r.n() % 20 > 0 { s.ring.push(&x); } if b == 0 { s.flowing.store(r.n() % 2 == 0, Relaxed); }
            }
            e.process();
            for (k, o) in sh.outputs.iter().enumerate() { let mut io = [0.0; BLOCK * 2]; while o.ring.pop(&mut io) > 0 { assert!(io.iter().all(|v| v.is_finite()), "tour {round}, sortie {k} : nombre invalide"); if io.iter().any(|v| v.abs() > 1e-4) { loud += 1; } } }
        }
    }
    println!("{done} réglages, {loud} blocs audibles"); assert!(done > 100 && loud > 1000);
    // Retour au calme : le son normal repasse.
    let mut p = EngineP::default(); let s = &mut p.strips[0]; s.active = true; s.trim = 1.0; s.gain = 1.0; s.width = 1.0; s.sends = [1.0; MAX_BUSES]; let b = &mut p.buses[0]; b.active = true; b.gain = 1.0; b.width = 1.0;
    sh.send_params(&p); let mut last = 0.0; for _ in 0..2000 { sh.inputs[0].ring.push(&[0.25; BLOCK * 2]); e.process(); let mut io = [0.0; BLOCK * 2]; if sh.outputs[0].ring.pop(&mut io) > 0 { last = io[238]; } }
    assert!((last - 0.25).abs() < 0.01, "le son ne revient pas : {last}");
}
