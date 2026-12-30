//! Fils des périphériques : démarrage, arrêt, reprise automatique. La partie propre à Windows est dans `win::audio`.
use crate::dsp::resample::{Drift, Resampler};
use crate::shared::{Shared, Slot, State};
use crate::{MAX_BUSES, MAX_STRIPS, RATE};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[cfg(not(windows))]
pub use crate::sim as platform;
#[cfg(windows)]
pub use crate::win::audio as platform;

#[derive(Clone, PartialEq, Debug)]
pub enum InSpec { None, Device { id: String, name: String }, Loopback { id: String, name: String }, App { exe: String }, File { path: String, looped: bool }, Vban { stream: String }, Gen, Sounds, Group { kind: String } }
#[derive(Clone, PartialEq, Debug)]
pub enum OutSpec { None, Device { id: String, name: String }, Vban { host: String, stream: String }, Group { kind: String }, Net { id: String, url: String } }
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Timing { pub margin: usize, pub low: bool }
impl Timing {
    pub fn of(mode: &str) -> Timing {
        match mode { "low" => Timing { margin: 168, low: true }, "safe" => Timing { margin: 1200, low: false }, _ => Timing { margin: 384, low: false } }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct DeviceInfo { pub id: String, pub name: String, pub output: bool, pub default: bool, /** Sortie : bluetooth, screen, headphones, speakers, cable ou autre. */ pub kind: String }
#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct AppInfo { pub exe: String, pub name: String, pub kind: String }

pub struct Fail(pub State, pub String);
pub type Run = Result<(), Fail>;
pub fn fail<T>(s: State, m: impl Into<String>) -> Result<T, Fail> { Err(Fail(s, m.into())) }

/// Côté entrée : adapte le débit du périphérique puis remplit la file.
pub struct Feeder<'a> { slot: &'a Slot, rs: Resampler, drift: Drift, margin: usize, rate: f64, out: Vec<f32>, last: Instant }
impl<'a> Feeder<'a> {
    pub fn new(slot: &'a Slot, rate: f64, margin: usize) -> Self {
        Feeder { slot, rs: Resampler::new(rate, RATE), drift: Drift::new(margin), margin, rate, out: vec![0.0; 32768], last: Instant::now() }
    }
    /// `x` : tout ce que le périphérique a livré à ce réveil, en stéréo entrelacé.
    pub fn push(&mut self, x: &[f32]) {
        let frames = (x.len() as f64 / 2.0 * RATE / self.rate) as usize;
        if frames == 0 { return; }
        let low = self.slot.ring.len();
        let mut x = x;
        if low == 0 {
            self.slot.ring.push_silence(self.margin);
            self.drift.restart();
        } else {
            let skip = self.drift.observe(low, low as f64 - crate::shared::since_beat(), frames);
            self.rs.set_correction(self.drift.corr);
            // En cas d'embouteillage soudain, on n'attend pas la fin de la mesure.
            let skip = if low > self.margin + 4800 { self.drift.restart(); low - self.margin } else { skip };
            if skip > 0 { x = &x[((skip as f64 * self.rate / RATE) as usize * 2).min(x.len())..]; }
        }
        for part in x.chunks(16384) {
            self.rs.push(part);
            loop {
                let n = self.rs.produce(&mut self.out);
                if n == 0 { break; }
                self.slot.ring.push(&self.out[..n * 2]);
            }
        }
        self.last = Instant::now();
        self.slot.flowing.store(true, Relaxed);
        self.slot.latency.store(((self.margin + frames) as f64 / 4.8) as u32, Relaxed);
    }
    pub fn idle(&mut self) {
        if self.last.elapsed() > Duration::from_millis(45) { self.slot.flowing.store(false, Relaxed); }
    }
}

/// Côté sortie : lit la file à la vitesse exacte de la carte son.
pub struct Puller<'a> { slot: &'a Slot, rs: Resampler, drift: Drift, margin: usize, rate: f64, tmp: Vec<f32>, primed: bool }
impl<'a> Puller<'a> {
    pub fn new(slot: &'a Slot, rate: f64, margin: usize) -> Self {
        slot.ring.clear();
        Puller { slot, rs: Resampler::new(RATE, rate), drift: Drift::new(margin), margin, rate, tmp: vec![0.0; 32768], primed: false }
    }
    pub fn pull(&mut self, out: &mut [f32]) {
        let n = out.len() / 2;
        let need = self.rs.needed(n);
        let have = self.slot.ring.len();
        if !self.primed {
            if have < need + self.margin { out.fill(0.0); return; }
            self.slot.ring.skip(have - need - self.margin);
            self.primed = true;
            self.drift.restart();
        } else if have < need {
            self.slot.drops.fetch_add(1, Relaxed);
            self.primed = false;
        } else if have > need + self.margin + 4800 {
            self.slot.ring.skip(have - need - self.margin);
            self.drift.restart();
        }
        let take = need.min(self.slot.ring.len()).min(16384);
        self.slot.ring.pop(&mut self.tmp[..take * 2]);
        self.rs.push(&self.tmp[..take * 2]);
        let got = self.rs.produce(out);
        out[got * 2..].fill(0.0);
        if self.primed {
            let len = self.slot.ring.len(); let skip = self.drift.observe(len, len as f64 + crate::shared::since_beat(), (n as f64 * RATE / self.rate) as usize);
            if skip > 0 { self.slot.ring.skip(skip); }
            self.rs.set_correction(self.drift.corr);
        }
    }
}

pub fn nap(stop: &AtomicBool, ms: u64) { for _ in 0..ms.div_ceil(25) { if stop.load(Relaxed) { return; } std::thread::sleep(Duration::from_millis(25)); } }

struct Worker<S> { spec: S, timing: Timing, stop: Arc<AtomicBool>, join: Option<JoinHandle<()>> }
/// Fait correspondre les fils en cours aux périphériques demandés.
pub struct Supervisor { sh: Arc<Shared>, ins: Vec<Worker<InSpec>>, outs: Vec<Worker<OutSpec>> }

fn swap<S: Clone + PartialEq + Send + 'static>(w: &mut Worker<S>, spec: S, timing: Timing, none: S, sh: &Arc<Shared>, name: String, run: impl Fn(&Shared, &S, Timing, &AtomicBool) -> Run + Send + 'static, slot: impl Fn(&Shared) -> &Slot + Send + 'static) {
    if w.spec == spec && (w.timing == timing || spec == none) { return; }
    w.stop.store(true, Relaxed);
    let old = w.join.take();
    let stop = Arc::new(AtomicBool::new(false));
    *w = Worker { spec: spec.clone(), timing, stop: stop.clone(), join: None };
    let sh = sh.clone();
    w.join = std::thread::Builder::new().name(name).spawn(move || {
        // L'ancien fil doit avoir fini : une file n'a qu'un seul producteur à la fois.
        if let Some(j) = old { let _ = j.join(); }
        let slot = slot(&sh);
        slot.drops.store(0, Relaxed); slot.latency.store(0, Relaxed); slot.tired.store(false, Relaxed); slot.knock.store(AWAKE.load(Relaxed), Relaxed); slot.volume.store(-1, Relaxed);
        if spec == none { slot.set(State::Off, ""); return; }
        while !stop.load(Relaxed) {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&sh, &spec, timing, &stop)));
            match r {
                Ok(Ok(())) => {}
                Ok(Err(Fail(s, m))) => slot.set(s, &m),
                Err(_) => slot.set(State::Error, "Erreur interne, nouvel essai"),
            }
            nap(&stop, 1000);
        }
        slot.flowing.store(false, Relaxed);
    }).ok();
}

impl Supervisor {
    pub fn new(sh: Arc<Shared>) -> Self {
        fn w<S>(spec: S) -> Worker<S> { Worker { spec, timing: Timing::of(""), stop: Arc::default(), join: None } }
        Supervisor { sh, ins: (0..MAX_STRIPS).map(|_| w(InSpec::None)).collect(), outs: (0..MAX_BUSES).map(|_| w(OutSpec::None)).collect() }
    }
    pub fn input(&mut self, i: usize, spec: InSpec, t: Timing) {
        swap(&mut self.ins[i], spec, t, InSpec::None, &self.sh, format!("entree-{i}"), move |sh, s, t, stop| match s {
            InSpec::None => Ok(()),
            InSpec::Gen => { sh.inputs[i].set(State::Running, ""); while !stop.load(Relaxed) { nap(stop, 500); } Ok(()) }
            InSpec::Group { kind } => platform::run_group(&sh.inputs[i], &sh.rules, kind, t, stop),
            InSpec::Sounds => crate::sounds::run(&sh.inputs[i], &sh.board, stop),
            InSpec::File { path, looped } => crate::player::run(&sh.inputs[i], &sh.transport[i], path, *looped, stop),
            InSpec::Vban { stream } => crate::vban::receive(&sh.inputs[i], stream, t.margin, stop),
            s => platform::run_input(&sh.inputs[i], s, t, stop),
        }, move |sh| &sh.inputs[i]);
    }
    pub fn output(&mut self, j: usize, spec: OutSpec, t: Timing) {
        swap(&mut self.outs[j], spec, t, OutSpec::None, &self.sh, format!("sortie-{j}"), move |sh, s, t, stop| match s {
            OutSpec::None => Ok(()),
            OutSpec::Vban { host, stream } => crate::vban::send(&sh.outputs[j], host, stream, stop),
            OutSpec::Group { kind } => platform::run_out_group(&sh.outputs[j], &sh.rules, kind, t, stop),
            OutSpec::Net { id, url } => crate::net::run(&sh.outputs[j], id, url, stop),
            OutSpec::Device { id, name } => platform::run_output(&sh.outputs[j], id, name, t, stop),
        }, move |sh| &sh.outputs[j]);
    }
    pub fn stop_all(&mut self) {
        for w in &self.ins { w.stop.store(true, Relaxed); }
        for w in &self.outs { w.stop.store(true, Relaxed); }
        for j in self.ins.iter_mut().filter_map(|w| w.join.take()).chain(self.outs.iter_mut().filter_map(|w| w.join.take())) { let _ = j.join(); }
    }
}

/// Faux pendant le démarrage : Sam Mix ne connecte alors aucune enceinte Bluetooth de lui-même.
pub static AWAKE: AtomicBool = AtomicBool::new(false);
/// Range une sortie dans une catégorie. `bus` : façon dont elle est branchée, `form` : forme annoncée par Windows.
pub fn sort_output(name: &str, bus: &str, form: u32) -> &'static str {
    let n = name.to_lowercase();
    if bus.to_uppercase().starts_with("BTH") { "bluetooth" } else if n.contains("cable") || n.contains("voicemeeter") || n.contains("virtual") { "cable" }
    else if form == 9 || ["hdmi", "displayport", "nvidia high definition", "amd high definition"].iter().any(|k| n.contains(k)) { "screen" }
    else if matches!(form, 3 | 5) || ["casque", "headphone", "headset", "écouteur"].iter().any(|k| n.contains(k)) { "headphones" } else { "speakers" }
}
/// Sortie générale Bluetooth : joue sur chaque enceinte dès qu'elle se connecte, sans réglage.
/// `list` : enceintes connectées en ce moment ; `play` : joue sur l'une d'elles.
pub fn fan_out(slot: &Slot, stop: &AtomicBool, list: impl Fn() -> Vec<(String, String)>, play: impl Fn(&Slot, &str, &str, &AtomicBool) -> Run + Sync) -> Run {
    struct Live { id: String, name: String, end: Arc<AtomicBool>, n: usize }
    std::thread::scope(|sc| {
        let (play, mut live, mut jobs) = (&play, Vec::<Live>::new(), std::collections::HashMap::<usize, std::thread::ScopedJoinHandle<()>>::new());
        while !stop.load(Relaxed) {
            let want = list();
            live.retain(|l| { let ok = want.iter().any(|w| w.0 == l.id) && !jobs.get(&l.n).is_some_and(|j| j.is_finished()); if !ok { l.end.store(true, Relaxed); } ok });
            for (id, name) in want {
                if live.iter().any(|l| l.id == id) { continue; }
                let Some(n) = (0..slot.subs.len()).find(|n| !live.iter().any(|l| l.n == *n) && jobs.get(n).is_none_or(|j| j.is_finished())) else { break };
                let (end, q) = (Arc::new(AtomicBool::new(false)), &slot.subs[n]); let (e, i, m) = (end.clone(), id.clone(), name.clone());
                jobs.insert(n, sc.spawn(move || { let _ = play(q, &i, &m, &e); q.flowing.store(false, Relaxed); }));
                live.push(Live { id, name, end, n });
            }
            let names: Vec<&str> = live.iter().map(|l| l.name.as_str()).collect();
            if names.is_empty() { slot.set(State::Waiting, "Aucune enceinte connectée"); } else { slot.set(State::Running, &names.join(", ")); slot.flowing.store(true, Relaxed); }
            nap(stop, 1000);
        }
        for l in &live { l.end.store(true, Relaxed); }
    });
    Ok(())
}

/// Part de chaque canal dans la gauche et la droite. `mask` : positions Windows des haut-parleurs, 0 si inconnues.
/// Centre à −3 dB des deux côtés, arrière et côtés à −3 dB du leur, caisson à −6 dB : les dialogues d'un film restent entiers.
pub fn fold_down(ch: usize, mask: u32) -> [(f32, f32); 18] {
    const C: f32 = std::f32::consts::FRAC_1_SQRT_2;
    const POS: [(f32, f32); 18] = [(1.0, 0.0), (0.0, 1.0), (C, C), (0.5, 0.5), (C, 0.0), (0.0, C), (0.9, 0.35), (0.35, 0.9), (0.5, 0.5), (C, 0.0), (0.0, C), (0.5, 0.5), (0.5, 0.0), (0.35, 0.35), (0.0, 0.5), (0.5, 0.0), (0.35, 0.35), (0.0, 0.5)];
    let usual = [0, 0x4, 0x3, 0x7, 0x33, 0x37, 0x3F, 0x13F, 0x63F].get(ch).copied().unwrap_or(0x3);
    let mask = if (mask & 0x3FFFF).count_ones() as usize == ch && ch > 1 { mask } else { usual };
    let mut g = [(0.0, 0.0); 18];
    for (n, bit) in (0..18).filter(|b| mask >> b & 1 == 1).take(ch).enumerate() { g[n] = POS[bit]; }
    if ch == 1 { g[0] = (1.0, 1.0); }
    g
}
/// Convertit un tampon multicanal en stéréo.
pub fn to_stereo(x: impl Iterator<Item = f32>, ch: usize, mask: u32, gain: f32, out: &mut Vec<f32>) {
    if ch == 2 { out.extend(x); return; }
    let g = fold_down(ch, mask);
    let k = if ch > 2 { gain } else { 1.0 };
    let (mut l, mut r) = (0.0, 0.0);
    for (i, v) in x.enumerate() {
        let n = i % ch;
        if let Some((a, b)) = g.get(n) { l += v * a; r += v * b; }
        if n == ch - 1 { out.push(l * k); out.push(r * k); l = 0.0; r = 0.0; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn surround_keeps_every_channel() {
        let play = |ch: usize, mask: u32, on: usize| { let mut o = vec![]; to_stereo((0..ch).map(|i| if i == on { 1.0 } else { 0.0 }), ch, mask, 1.0, &mut o); (o[0], o[1]) };
        assert_eq!(play(1, 0, 0), (1.0, 1.0)); assert_eq!(play(2, 3, 1), (0.0, 1.0));
        let c = std::f32::consts::FRAC_1_SQRT_2;
        assert_eq!(play(6, 0x3F, 2), (c, c), "5.1 : le centre, donc les voix");
        assert_eq!(play(6, 0x60F, 4), (c, 0.0), "5.1 latéral"); assert_eq!(play(8, 0x63F, 7), (0.0, c), "7.1 : côté droit");
        for ch in 3..=8 { for on in 0..ch { let (l, r) = play(ch, 0, on); assert!(l + r > 0.4, "canal {on} perdu en {ch}"); } }
        let mut o = vec![]; to_stereo([0.5f32; 12].into_iter(), 6, 0x3F, 0.7071, &mut o); assert_eq!(o.len(), 4);
    }
}
