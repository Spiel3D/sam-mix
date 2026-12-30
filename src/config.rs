//! Modèle de réglages, enregistré en JSON. Tout champ absent prend sa valeur par défaut,
//! ce qui permet de relire les sauvegardes des anciennes versions.
use crate::dsp::{aec::AecP, db_to_lin, dynamics::*, eq::{BandP, EqP, Kind, Side}, fx::*, howl::HowlP, shift::ShiftP, voicefx::VoiceP};
use crate::engine::{BusP, Chan, DuckP, EngineP, StripP};
use crate::{MAX_BANDS, MAX_BUSES, MAX_STRIPS};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const FADER_MIN: f32 = -60.0;

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceKind { #[default] None, Device, Loopback, App, File, Vban, Gen, Sounds, /** Toutes les applis d'un type : `id` = games, chat, music, web, video, other. */ Group }

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Source {
    pub kind: SourceKind,
    /// Device / Loopback : identifiant Windows ou "default". App : nom du .exe. File : chemin. Vban : nom du flux.
    pub id: String,
    pub name: String,
    /// Appli : couper son direct pour ne garder que le son qui passe par le mixeur.
    pub silence: bool,
    pub looped: bool,
    /// Générateur : forme d'onde et fréquence.
    pub wave: String,
    pub freq: f32,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Band { pub on: bool, pub kind: BandKind, pub freq: f32, pub gain: f32, pub q: f32, pub slope: u8, pub side: String, pub dynamic: f32, pub thr: f32 }
impl Default for Band { fn default() -> Self { Band { on: true, kind: BandKind::Bell, freq: 1000.0, gain: 0.0, q: 1.0, slope: 12, side: "both".into(), dynamic: 0.0, thr: -30.0 } } }
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BandKind { Bell, LowShelf, HighShelf, LowCut, HighCut, Notch, BandPass }

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EqC { pub on: bool, pub bands: Vec<Band> }
impl Default for EqC { fn default() -> Self { EqC { on: true, bands: vec![] } } }

macro_rules! block { ($n:ident { $($f:ident : $t:ty = $v:expr),* $(,)? }) => {
    #[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    pub struct $n { $(pub $f: $t),* }
    impl Default for $n { fn default() -> Self { $n { $($f: $v),* } } }
}; }
block!(Denoise { on: bool = false, amount: f32 = 100.0 });
block!(Gate { on: bool = false, threshold: f32 = -45.0, range: f32 = -40.0, attack: f32 = 2.0, hold: f32 = 120.0, release: f32 = 150.0 });
block!(Comp { on: bool = false, threshold: f32 = -22.0, ratio: f32 = 3.0, knee: f32 = 6.0, attack: f32 = 8.0, release: f32 = 120.0, makeup: f32 = 0.0, mix: f32 = 100.0 });
block!(Deess { on: bool = false, freq: f32 = 6000.0, threshold: f32 = -32.0, range: f32 = -10.0 });
block!(Level { on: bool = false, target: f32 = -20.0, max: f32 = 12.0, speed: f32 = 1500.0 });
block!(Pitch { on: bool = false, semis: f32 = 0.0 });
block!(Sat { on: bool = false, drive: f32 = 25.0 });
block!(Width { on: bool = false, amount: f32 = 100.0 });
block!(Echo { on: bool = false, time: f32 = 320.0, feedback: f32 = 30.0, tone: f32 = 6000.0, mix: f32 = 25.0, ping: bool = false });
block!(Reverb { on: bool = false, size: f32 = 50.0, damp: f32 = 40.0, pre: f32 = 15.0, mix: f32 = 20.0 });
block!(Limiter { on: bool = true, ceiling: f32 = -1.0, release: f32 = 80.0 });
block!(Duck { threshold: f32 = -38.0, attack: f32 = 40.0, hold: f32 = 350.0, release: f32 = 500.0 });
block!(DuckTo { on: bool = false, amount: f32 = -12.0 });
// Une flèche : le son (niveau, balance, coupure) puis son apparence dans la page Branchements.
block!(SendTo { on: bool = true, mute: bool = false, gain: f32 = 0.0, pan: f32 = 0.0, color: i8 = -1, width: f32 = 4.0, dash: String = "solid".into(), shape: String = "curve".into(), label: String = String::new(), bend: [f32; 2] = [0.0; 2] });
/// Position d'un bloc dans la page Branchements. Absente : rangement automatique.
pub type Pos = Option<[f32; 2]>;
fn clean_pos(p: &mut Pos) { if let Some(v) = p { if v.iter().any(|x| !x.is_finite()) { *p = None; } else { for x in v { *x = x.clamp(0.0, 6000.0); } } } }
// Anti-écho : `from` est la sortie jouée par les enceintes. Vide : la première sortie d'écoute.
block!(AecC { on: bool = false, from: String = String::new(), amount: f32 = 70.0 });
block!(Howl { on: bool = false, sense: f32 = 50.0 });
block!(Voice {
    id: String = String::new(), name: String = "Ma voix".into(), color: u8 = 6,
    semis: f32 = 0.0, formant: f32 = 0.0, mono: f32 = 0.0, double: f32 = 0.0, double_mix: f32 = 0.0, vib_rate: f32 = 5.0, vib: f32 = 0.0,
    ring: f32 = 60.0, ring_mix: f32 = 0.0, crush: f32 = 0.0, chorus: f32 = 0.0, low: f32 = 20.0, high: f32 = 20000.0, presence: f32 = 0.0, drive: f32 = 0.0,
    echo_time: f32 = 250.0, echo_back: f32 = 30.0, echo_mix: f32 = 0.0, verb_size: f32 = 50.0, verb_mix: f32 = 0.0, gain: f32 = 0.0,
});
block!(AppRule { exe: String = String::new(), name: String = String::new(), kind: String = "other".into(), chosen: bool = false });
block!(Frame { id: String = String::new(), name: String = "Zone".into(), color: u8 = 5, pos: [f32; 2] = [40.0, 40.0], size: [f32; 2] = [320.0, 220.0] });
block!(Strip {
    id: String = String::new(), pos: Pos = None, name: String = "Source".into(), color: u8 = 0,
    source: Source = Source::default(), chan: String = "stereo".into(), invert: bool = false, trim: f32 = 0.0,
    denoise: Denoise = Denoise::default(), gate: Gate = Gate::default(), eq: EqC = EqC::default(),
    deess: Deess = Deess::default(), comp: Comp = Comp::default(), comp_first: bool = false,
    aec: AecC = AecC::default(), howl: Howl = Howl::default(), voice: String = String::new(), pitch: Pitch = Pitch::default(), level: Level = Level::default(), sat: Sat = Sat::default(), width: Width = Width::default(), echo: Echo = Echo::default(), reverb: Reverb = Reverb::default(),
    pan: f32 = 0.0, fader: f32 = 0.0, mute: bool = false, solo: bool = false,
    sends: BTreeMap<String, SendTo> = BTreeMap::new(), duck_key: bool = false, duck: DuckTo = DuckTo::default(),
});
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OutKind { #[default] None, Device, Vban, /** Nœud : regroupe des entrées et les envoie vers d'autres sorties. */ Node, /** Toutes les enceintes d'un type : `id` = bluetooth. */ Group, /** Télé ou enceinte du réseau : `id` = son identifiant, `url` = sa dernière adresse. */ Net }
block!(Output { kind: OutKind = OutKind::None, id: String = String::new(), name: String = String::new(), stream: String = "SamMix".into(), url: String = String::new() });
block!(Bus {
    id: String = String::new(), pos: Pos = None, name: String = "Sortie".into(), color: u8 = 0, output: Output = Output::default(),
    chan: String = "stereo".into(), eq: EqC = EqC::default(), comp: Comp = Comp { threshold: -18.0, ratio: 2.0, attack: 20.0, release: 200.0, ..Comp::default() }, width: Width = Width::default(), pan: f32 = 0.0, limiter: Limiter = Limiter::default(),
    fader: f32 = 0.0, mute: bool = false, delay: f32 = 0.0, listen: bool = false,
    // Éteinte : l'appareil est rendu, les réglages et les flèches restent. `idle` : minutes de silence avant de rendre une télé, 0 = jamais.
    on: bool = true, idle: f32 = 5.0, sends: BTreeMap<String, SendTo> = BTreeMap::new(),
});
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Mix { pub strips: Vec<Strip>, pub buses: Vec<Bus>, pub frames: Vec<Frame>, pub duck: Duck }

block!(Hotkey { id: String = String::new(), label: String = String::new(), keys: Vec<String> = vec![], action: String = "mute".into(), target: String = String::new(), bus: String = String::new(), value: f32 = 3.0 });
// Effets d'un son. `tape` : la hauteur suit la vitesse, comme une bande. `v` : saturation, écho, réverbération, coupures. `voice` : une voix en plus.
block!(SoundFx { on: bool = true, name: String = String::new(), speed: f32 = 1.0, tape: bool = false, semis: f32 = 0.0, reverse: bool = false, bass: f32 = 0.0, treble: f32 = 0.0, voice: String = String::new(), v: Voice = Voice::default() });
block!(Sound { id: String = String::new(), name: String = String::new(), path: String = String::new(), group: String = String::new(), color: u8 = 0, gain: f32 = 0.0, start: f32 = 0.0, end: f32 = 0.0, fade_in: f32 = 0.0, fade_out: f32 = 0.0, looped: bool = false, mode: String = "restart".into(), alone: bool = false, origin: String = String::new(), fx: Option<SoundFx> = None });
block!(Sink { id: String = String::new(), name: String = String::new() });
// Apparence : fond, 12 couleurs, largeur des tranches, parties masquées, ordre du rack.
block!(Look {
    theme: String = "ardoise".into(), palette: Vec<String> = vec![], strip_width: f32 = 112.0, hide: Vec<String> = vec![],
    rack: Vec<String> = vec![], hidden_mods: Vec<String> = vec![], locked: Vec<String> = vec![], sizes: BTreeMap<String, [f32; 2]> = BTreeMap::new(), folded: Vec<String> = vec![], wheel: f32 = 1.0,
});
// Pré-écoute des sons : pour toi seul, sans passer par le mixeur.
block!(Listen { on: bool = true, auto: bool = true, ready: bool = false, outs: Vec<Sink> = vec![], volume: f32 = 0.0 });
// Touche « Baisser tout ». `all` : baisse aussi ce qui part vers Discord.
block!(Dim { amount: f32 = -20.0, all: bool = false });
// 30 dernières secondes gardées en mémoire. `from` vide : la sortie d'écoute et le micro.
block!(ReplayC { on: bool = true, from: Vec<String> = vec![] });
// Préréglage enregistré par l'utilisateur. `kind` : mic, app ou out.
block!(Preset { id: String = String::new(), name: String = "Mon préréglage".into(), kind: String = "mic".into(), v: serde_json::Value = serde_json::Value::Null });
block!(Settings {
    listen: Listen = Listen::default(), dim: Dim = Dim::default(), replay: ReplayC = ReplayC::default(), fade: f32 = 800.0,
    latency: String = "balanced".into(), autostart: bool = false, start_hidden: bool = false, close_to_tray: bool = true, gpu: bool = false,
    // `home` : sortie de Windows à garder. Une enceinte Bluetooth ou une télé qui se connecte la prend souvent d'office.
    sink: Sink = Sink::default(), home: Sink = Sink::default(), rec_folder: String = String::new(), scale: f32 = 100.0, guide_seen: bool = false,
    ducking: bool = true, raw: bool = false, look: Look = Look::default(), split: f32 = 54.0,
});
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config { pub version: u32, #[serde(flatten)] pub mix: Mix, pub hotkeys: Vec<Hotkey>, pub sounds: Vec<Sound>, pub voices: Vec<Voice>, pub apps: Vec<AppRule>, pub presets: Vec<Preset>, pub settings: Settings }

pub fn new_id() -> String {
    let mut b = [0u8; 5];
    let _ = getrandom::fill(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn lim(v: &mut f32, lo: f32, hi: f32, def: f32) { *v = if v.is_finite() { v.clamp(lo, hi) } else { def }; }
fn text(s: &mut String, max: usize) { if s.chars().count() > max { *s = s.chars().take(max).collect(); } }

/// Vrai si la sortie `a` et l'entrée `b` sont les deux bouts du même câble virtuel.
/// Ex. « CABLE Input (VB-Audio Virtual Cable) » et « CABLE Output (VB-Audio Virtual Cable) ».
pub fn same_cable(a: &str, b: &str) -> bool {
    let inner = |s: &str| s.rfind('(').map(|i| s[i + 1..].trim_end_matches(')').to_lowercase());
    match (inner(a), inner(b)) {
        (Some(x), Some(y)) => x == y && (x.contains("vb-audio") || x.contains("virtual") || x.contains("cable")),
        _ => false,
    }
}
/// Cet envoi créerait-il un larsen (la source réécoute la sortie) ?
pub fn feeds_back(s: &Strip, b: &Bus) -> bool {
    if b.output.kind != OutKind::Device { return false; }
    match s.source.kind {
        SourceKind::Loopback => s.source.id == b.output.id || (!s.source.name.is_empty() && s.source.name == b.output.name),
        SourceKind::Device => same_cable(&b.output.name, &s.source.name),
        _ => false,
    }
}

impl Comp {
    fn clean(&mut self) { let c = self; lim(&mut c.threshold, -60.0, 0.0, -22.0); lim(&mut c.ratio, 1.0, 20.0, 3.0); lim(&mut c.knee, 0.0, 24.0, 6.0); lim(&mut c.attack, 0.1, 200.0, 8.0); lim(&mut c.release, 5.0, 2000.0, 120.0); lim(&mut c.makeup, 0.0, 24.0, 0.0); lim(&mut c.mix, 0.0, 100.0, 100.0); }
    fn params(&self) -> CompP { CompP { on: self.on, threshold: self.threshold, ratio: self.ratio, knee: self.knee, attack: self.attack, release: self.release, makeup: self.makeup, mix: self.mix / 100.0 } }
}
impl SoundFx {
    pub fn active(&self) -> bool { self.on && *self != SoundFx { name: self.name.clone(), v: Voice { id: self.v.id.clone(), name: self.v.name.clone(), color: self.v.color, ..Default::default() }, ..Default::default() } }
    fn clean(&mut self) { text(&mut self.name, 40); lim(&mut self.speed, 0.25, 4.0, 1.0); lim(&mut self.semis, -24.0, 24.0, 0.0); lim(&mut self.bass, -18.0, 18.0, 0.0); lim(&mut self.treble, -18.0, 18.0, 0.0); self.v.clean(); }
}
impl Voice {
    fn clean(&mut self) {
        let v = self; text(&mut v.name, 40);
        lim(&mut v.semis, -24.0, 24.0, 0.0); lim(&mut v.formant, -12.0, 12.0, 0.0); lim(&mut v.mono, 0.0, 400.0, 0.0); if v.mono > 0.0 { v.mono = v.mono.max(50.0); }
        lim(&mut v.double, -24.0, 24.0, 0.0); lim(&mut v.vib_rate, 0.1, 12.0, 5.0); lim(&mut v.vib, 0.0, 4.0, 0.0); lim(&mut v.ring, 5.0, 2000.0, 60.0);
        for x in [&mut v.double_mix, &mut v.ring_mix, &mut v.crush, &mut v.chorus, &mut v.drive, &mut v.echo_mix, &mut v.verb_size, &mut v.verb_mix] { lim(x, 0.0, 100.0, 0.0); }
        lim(&mut v.low, 20.0, 2000.0, 20.0); lim(&mut v.high, 200.0, 20000.0, 20000.0); lim(&mut v.presence, -12.0, 12.0, 0.0); lim(&mut v.echo_time, 1.0, 1900.0, 250.0); lim(&mut v.echo_back, 0.0, 95.0, 30.0); lim(&mut v.gain, -24.0, 24.0, 0.0);
    }
    pub fn params(&self) -> VoiceP {
        let v = self;
        VoiceP {
            on: true, shift: ShiftP { semis: v.semis, formant: v.formant, mono: v.mono, double: v.double, double_mix: v.double_mix / 100.0, vib_rate: v.vib_rate, vib: v.vib },
            ring: v.ring, ring_mix: v.ring_mix / 100.0, crush: v.crush / 100.0, chorus: v.chorus / 100.0, low: v.low, high: v.high, presence: v.presence, drive: v.drive / 100.0,
            echo: EchoP { on: v.echo_mix > 0.0, time: v.echo_time, feedback: v.echo_back / 100.0, tone: 5000.0, mix: v.echo_mix / 100.0, ping: false },
            verb: VerbP { on: v.verb_mix > 0.0, size: v.verb_size / 100.0, damp: 0.4, pre: 10.0, mix: v.verb_mix / 100.0 }, gain: db_to_lin(v.gain),
        }
    }
}
impl Width { fn get(&self) -> f32 { if self.on { self.amount / 100.0 } else { 1.0 } } }
fn wave(s: &str) -> Wave { match s { "square" => Wave::Square, "saw" => Wave::Saw, "pink" => Wave::Pink, "white" => Wave::White, "sweep" => Wave::Sweep, _ => Wave::Sine } }

impl EqC {
    fn clean(&mut self) {
        self.bands.truncate(MAX_BANDS);
        for b in &mut self.bands { lim(&mut b.freq, 20.0, 20000.0, 1000.0); lim(&mut b.gain, -24.0, 24.0, 0.0); lim(&mut b.q, 0.1, 30.0, 1.0); lim(&mut b.dynamic, -24.0, 24.0, 0.0); lim(&mut b.thr, -80.0, 0.0, -30.0); b.slope = match b.slope { 0..=12 => 12, 13..=24 => 24, 25..=36 => 36, _ => 48 }; }
    }
    fn params(&self) -> EqP {
        let mut p = EqP { on: self.on, ..Default::default() };
        for (d, b) in p.bands.iter_mut().zip(&self.bands) {
            let kind = match b.kind { BandKind::Bell => Kind::Bell, BandKind::LowShelf => Kind::LowShelf, BandKind::HighShelf => Kind::HighShelf, BandKind::LowCut => Kind::LowCut, BandKind::HighCut => Kind::HighCut, BandKind::Notch => Kind::Notch, BandKind::BandPass => Kind::BandPass };
            let side = match b.side.as_str() { "left" => Side::Left, "right" => Side::Right, "mid" => Side::Mid, "sides" => Side::Sides, _ => Side::Both };
            *d = BandP { on: b.on, kind, freq: b.freq, gain: b.gain, q: b.q, slope: b.slope, side, dynamic: b.dynamic, thr: b.thr };
        }
        p
    }
}
fn chan(s: &str) -> Chan { match s { "left" => Chan::Left, "right" => Chan::Right, "mono" => Chan::Mono, "swap" => Chan::Swap, _ => Chan::Stereo } }
fn fader(db: f32) -> f32 { if db <= FADER_MIN { 0.0 } else { db_to_lin(db) } }

impl SendTo {
    fn clean(&mut self) {
        let v = self; lim(&mut v.gain, FADER_MIN, 12.0, 0.0); lim(&mut v.pan, -1.0, 1.0, 0.0); lim(&mut v.width, 2.0, 12.0, 4.0); text(&mut v.label, 40);
        v.color = v.color.clamp(-1, 11); for b in &mut v.bend { lim(b, -4000.0, 4000.0, 0.0); }
    }
    pub fn live(&self) -> bool { self.on && !self.mute }
}
impl Bus {
    pub fn is_node(&self) -> bool { self.output.kind == OutKind::Node }
    /// Sortie sans fil : rendue dès que plus rien d'allumé ne s'y dirige.
    pub fn wireless(&self) -> bool { matches!(self.output.kind, OutKind::Net | OutKind::Group) }
}
impl Mix {
    /// Cette entrée arriverait-elle dans sa propre source, directement ou par un nœud ?
    pub fn loops(&self, s: &Strip, b: &Bus) -> bool { if b.is_node() { self.buses.iter().any(|t| feeds_back(s, t) && b.sends.get(&t.id).is_some_and(SendTo::live)) } else { feeds_back(s, b) } }
    /// Quelque chose d'allumé se dirige-t-il vers cette sortie ?
    pub fn fed(&self, b: &Bus) -> bool {
        let direct = |id: &str| self.strips.iter().any(|s| s.sends.get(id).is_some_and(SendTo::live));
        direct(&b.id) || self.buses.iter().any(|n| n.is_node() && n.on && !n.mute && n.sends.get(&b.id).is_some_and(SendTo::live) && direct(&n.id))
    }
    /// Remet toute valeur dans ses bornes : une sauvegarde abîmée ne peut pas casser le son.
    pub fn clean(&mut self) {
        self.strips.truncate(MAX_STRIPS);
        self.buses.truncate(MAX_BUSES);
        let mut seen = std::collections::HashSet::new();
        for id in self.strips.iter_mut().map(|s| &mut s.id).chain(self.buses.iter_mut().map(|b| &mut b.id)) {
            if id.is_empty() || !seen.insert(id.clone()) { *id = new_id(); seen.insert(id.clone()); }
        }
        let ids: Vec<String> = self.buses.iter().map(|b| b.id.clone()).collect();
        for s in &mut self.strips {
            text(&mut s.name, 40);
            lim(&mut s.trim, -24.0, 24.0, 0.0); lim(&mut s.pan, -1.0, 1.0, 0.0); lim(&mut s.fader, FADER_MIN, 12.0, 0.0);
            lim(&mut s.denoise.amount, 0.0, 100.0, 100.0);
            let g = &mut s.gate; lim(&mut g.threshold, -80.0, 0.0, -45.0); lim(&mut g.range, -80.0, 0.0, -40.0); lim(&mut g.attack, 0.1, 100.0, 2.0); lim(&mut g.hold, 0.0, 2000.0, 120.0); lim(&mut g.release, 5.0, 3000.0, 150.0);
            s.comp.clean(); lim(&mut s.howl.sense, 0.0, 100.0, 50.0); lim(&mut s.aec.amount, 0.0, 100.0, 70.0);
            lim(&mut s.source.freq, 20.0, 20000.0, 440.0); if s.source.kind == SourceKind::Gen && s.source.wave.is_empty() { s.source.wave = "sine".into(); }
            lim(&mut s.pitch.semis, -12.0, 12.0, 0.0); lim(&mut s.sat.drive, 0.0, 100.0, 25.0); lim(&mut s.width.amount, 0.0, 200.0, 100.0);
            let v = &mut s.level; lim(&mut v.target, -40.0, -6.0, -20.0); lim(&mut v.max, 0.0, 24.0, 12.0); lim(&mut v.speed, 100.0, 10000.0, 1500.0);
            let e = &mut s.echo; lim(&mut e.time, 1.0, 1900.0, 320.0); lim(&mut e.feedback, 0.0, 95.0, 30.0); lim(&mut e.tone, 200.0, 20000.0, 6000.0); lim(&mut e.mix, 0.0, 100.0, 25.0);
            let r = &mut s.reverb; lim(&mut r.size, 0.0, 100.0, 50.0); lim(&mut r.damp, 0.0, 100.0, 40.0); lim(&mut r.pre, 0.0, 190.0, 15.0); lim(&mut r.mix, 0.0, 100.0, 20.0);
            let d = &mut s.deess; lim(&mut d.freq, 2000.0, 12000.0, 6000.0); lim(&mut d.threshold, -60.0, 0.0, -32.0); lim(&mut d.range, -24.0, 0.0, -10.0);
            lim(&mut s.duck.amount, -60.0, 0.0, -12.0);
            s.eq.clean();
            s.sends.retain(|k, _| ids.contains(k));
            clean_pos(&mut s.pos);
            for v in s.sends.values_mut() { v.clean(); }
        }
        let real: Vec<String> = self.buses.iter().filter(|b| !b.is_node()).map(|b| b.id.clone()).collect();
        for b in &mut self.buses {
            if b.is_node() { b.sends.retain(|k, _| real.contains(k)); b.listen = false; b.delay = 0.0; } else { b.sends.clear(); }
            for v in b.sends.values_mut() { v.clean(); } lim(&mut b.idle, 0.0, 240.0, 5.0); text(&mut b.output.url, 300);
            text(&mut b.name, 40); clean_pos(&mut b.pos);
            lim(&mut b.fader, FADER_MIN, 12.0, 0.0); lim(&mut b.delay, 0.0, 490.0, 0.0);
            lim(&mut b.limiter.ceiling, -24.0, 0.0, -1.0); lim(&mut b.limiter.release, 5.0, 1000.0, 80.0);
            b.eq.clean(); b.comp.clean(); lim(&mut b.width.amount, 0.0, 200.0, 100.0); lim(&mut b.pan, -1.0, 1.0, 0.0);
        }
        self.frames.truncate(30);
        for f in &mut self.frames { if f.id.is_empty() { f.id = new_id(); } text(&mut f.name, 40); for v in &mut f.pos { lim(v, 0.0, 6000.0, 40.0); } for v in &mut f.size { lim(v, 80.0, 4000.0, 220.0); } }
        let d = &mut self.duck; lim(&mut d.threshold, -70.0, 0.0, -38.0); lim(&mut d.attack, 5.0, 1000.0, 40.0); lim(&mut d.hold, 0.0, 5000.0, 350.0); lim(&mut d.release, 10.0, 5000.0, 500.0);
    }
    /// Convertit vers les paramètres du moteur. `slot` donne l'emplacement fixe de chaque tranche / sortie.
    pub fn params(&self, voices: &[Voice], set: &Settings, slot: impl Fn(&str) -> Option<usize>) -> EngineP {
        let mut p = EngineP { duck: DuckP { threshold: self.duck.threshold, attack: self.duck.attack, hold: self.duck.hold, release: self.duck.release }, ..Default::default() };
        for s in &self.strips {
            let Some(i) = slot(&s.id) else { continue };
            let (mut sends, mut pans) = ([0.0; MAX_BUSES], [0.0; MAX_BUSES]);
            for b in &self.buses {
                if let (Some(j), Some(x)) = (slot(&b.id), s.sends.get(&b.id)) { if x.live() && !self.loops(s, b) { sends[j] = fader(x.gain); pans[j] = x.pan; } }
            }
            p.strips[i] = StripP {
                active: true, trim: db_to_lin(s.trim), chan: chan(&s.chan), invert: s.invert,
                denoise: s.denoise.on, denoise_amt: s.denoise.amount / 100.0,
                gate: GateP { on: s.gate.on, threshold: s.gate.threshold, range: s.gate.range, attack: s.gate.attack, hold: s.gate.hold, release: s.gate.release },
                deess: DeessP { on: s.deess.on, freq: s.deess.freq, threshold: s.deess.threshold, range: s.deess.range },
                comp: s.comp.params(),
                gen: (s.source.kind == SourceKind::Gen).then(|| GenP { wave: wave(&s.source.wave), freq: s.source.freq }),
                aec: { let from = slot(&s.aec.from).or_else(|| self.buses.iter().find(|b| b.listen).and_then(|b| slot(&b.id))); AecP { on: s.aec.on && from.is_some(), from: from.unwrap_or(0), amount: s.aec.amount / 100.0 } }, howl: HowlP { on: s.howl.on, sense: s.howl.sense / 100.0 }, voice: crate::voices::find(voices, &s.voice).map(|v| v.params()).unwrap_or_default(),
                pitch: if s.pitch.on { s.pitch.semis } else { 0.0 }, level: LevelP { on: s.level.on, target: s.level.target, max: s.level.max, speed: s.level.speed },
                sat: if s.sat.on { s.sat.drive / 100.0 } else { 0.0 }, width: s.width.get(),
                echo: EchoP { on: s.echo.on, time: s.echo.time, feedback: s.echo.feedback / 100.0, tone: s.echo.tone, mix: s.echo.mix / 100.0, ping: s.echo.ping },
                verb: VerbP { on: s.reverb.on, size: s.reverb.size / 100.0, damp: s.reverb.damp / 100.0, pre: s.reverb.pre, mix: s.reverb.mix / 100.0 },
                eq: s.eq.params(), comp_first: s.comp_first, gain: fader(s.fader), pan: s.pan, mute: s.mute, solo: s.solo, sends, pans,
                duck_key: s.duck_key, duck: if s.duck.on && set.ducking { s.duck.amount } else { 0.0 },
            };
            if set.raw {
                let p = &mut p.strips[i];
                *p = p.bare();
            }
        }
        for b in &self.buses {
            let Some(j) = slot(&b.id) else { continue };
            let (mut nsends, mut npans) = ([0.0; MAX_BUSES], [0.0; MAX_BUSES]);
            for (k, x) in &b.sends { if let (Some(t), true) = (slot(k).filter(|t| *t < MAX_BUSES), x.live()) { nsends[t] = fader(x.gain); npans[t] = x.pan; } }
            p.buses[j] = BusP { active: true, eq: b.eq.params(), comp: b.comp.params(), width: b.width.get(), pan: b.pan, lim: LimP { on: b.limiter.on, ceiling: b.limiter.ceiling, release: b.limiter.release }, gain: fader(b.fader), mute: b.mute || !b.on, node: b.is_node(), sends: nsends, pans: npans, chan: chan(&b.chan), delay: (b.delay * 48.0) as usize, listen: b.listen };
            if set.raw { let b = &mut p.buses[j]; b.eq = EqP::default(); b.comp = CompP::default(); b.width = 1.0; }
        }
        p
    }
}
fn glide_sends(a: &BTreeMap<String, SendTo>, b: &BTreeMap<String, SendTo>, t: f32) -> BTreeMap<String, SendTo> {
    let mid = |x: f32, y: f32| x + (y - x) * t; let g = |x: &BTreeMap<String, SendTo>, k: &str| x.get(k).map_or((FADER_MIN, 0.0), |v| (if v.live() { v.gain } else { FADER_MIN }, v.pan));
    a.keys().chain(b.keys()).map(|k| { let ((x, p), (y, q)) = (g(a, k), g(b, k)); (k.clone(), SendTo { gain: mid(x, y), pan: mid(p, q), ..Default::default() }) }).collect()
}
/// Mélange de deux réglages, `t` de 0 à 1 : sert au passage en douceur d'une sauvegarde à l'autre.
/// Les volumes glissent, ce qui disparaît descend jusqu'au silence, ce qui arrive en part.
pub fn blend(a: &Mix, b: &Mix, t: f32) -> Mix {
    use serde_json::Value as V;
    fn go(k: &str, a: &V, b: &V, t: f64) -> V {
        match (a, b) {
            (V::Number(_), V::Number(_)) if ["color", "slope", "width", "wheel"].contains(&k) => b.clone(),
            (V::Number(x), V::Number(y)) => { let (x, y) = (x.as_f64().unwrap_or(0.0), y.as_f64().unwrap_or(0.0)); serde_json::json!(if k == "freq" && x > 0.0 && y > 0.0 { x * (y / x).powf(t) } else { x + (y - x) * t }) }
            (V::Bool(_), V::Bool(_)) => if t < 0.5 { a.clone() } else { b.clone() },
            (V::String(_), V::String(_)) if k == "kind" => if t < 0.5 { a.clone() } else { b.clone() },
            (V::Object(x), V::Object(y)) => V::Object(y.iter().map(|(k, v)| (k.clone(), if ["source", "output", "pos", "name", "id"].contains(&k.as_str()) { v.clone() } else { x.get(k).map_or(v.clone(), |w| go(k, w, v, t)) })).collect()),
            (V::Array(x), V::Array(y)) if x.len() == y.len() => V::Array(x.iter().zip(y).map(|(x, y)| go(k, x, y, t)).collect()),
            (V::Array(_), V::Array(_)) => if t < 0.5 { a.clone() } else { b.clone() },
            _ => b.clone(),
        }
    }
    fn mixed<T: Serialize + serde::de::DeserializeOwned + Clone>(a: &T, b: &T, t: f32) -> T { serde_json::from_value(go("", &serde_json::to_value(a).unwrap_or_default(), &serde_json::to_value(b).unwrap_or_default(), t as f64)).unwrap_or_else(|_| b.clone()) }
    let lvl = |mute: bool, f: f32| if mute { FADER_MIN } else { f };
    let mid = |x: f32, y: f32| x + (y - x) * t;
    let mut m = b.clone();
    for s in &mut m.strips {
        let Some(o) = a.strips.iter().find(|o| o.id == s.id) else { s.fader = mid(FADER_MIN, s.fader); continue };
        let new = s.clone(); *s = mixed(o, &new, t);
        s.fader = mid(lvl(o.mute, o.fader), lvl(new.mute, new.fader)); s.mute = o.mute && new.mute;
        s.sends = glide_sends(&o.sends, &new.sends, t);
    }
    for s in &mut m.buses {
        let Some(o) = a.buses.iter().find(|o| o.id == s.id) else { s.fader = mid(FADER_MIN, s.fader); continue };
        let new = s.clone(); *s = mixed(o, &new, t);
        s.fader = mid(lvl(o.mute || !o.on, o.fader), lvl(new.mute || !new.on, new.fader)); s.mute = o.mute && new.mute; s.on = new.on;
        s.sends = glide_sends(&o.sends, &new.sends, t);
    }
    for o in &a.strips { if m.strips.len() < MAX_STRIPS && !b.strips.iter().any(|s| s.id == o.id) { let mut o = o.clone(); o.fader = mid(o.fader, FADER_MIN); m.strips.push(o); } }
    for o in &a.buses { if m.buses.len() < MAX_BUSES && !b.buses.iter().any(|s| s.id == o.id) { let mut o = o.clone(); o.fader = mid(o.fader, FADER_MIN); m.buses.push(o); } }
    m
}
impl Config {
    pub fn rules(&self) -> crate::apps::Rules {
        crate::apps::Rules {
            chosen: self.apps.iter().filter(|a| a.chosen).map(|a| (a.exe.to_lowercase(), a.kind.clone())).collect(),
            alone: self.mix.strips.iter().filter(|s| s.source.kind == SourceKind::App).map(|s| s.source.id.to_lowercase()).collect(),
            groups: self.mix.strips.iter().filter(|s| s.source.kind == SourceKind::Group && s.source.id != crate::apps::PC).map(|s| s.source.id.clone()).collect(),
            outs: self.mix.buses.iter().filter(|b| b.output.kind == OutKind::Device).map(|b| b.output.id.clone()).collect(),
        }
    }
    pub fn board(&self) -> Vec<crate::sounds::SoundP> { self.sounds.iter().map(|s| self.sound(s)).collect() }
    /// Un son prêt à jouer. Avec des effets, la coupe est déjà faite dans le son préparé.
    pub fn sound(&self, s: &Sound) -> crate::sounds::SoundP {
        use crate::sounds::{frames, gain, key, Mode, SoundP};
        let p = SoundP { id: s.id.clone(), path: s.path.clone(), gain: gain(s.gain), start: frames(s.start), end: frames(s.end), fade_in: frames(s.fade_in), fade_out: frames(s.fade_out), looped: s.looped, alone: s.alone, mode: match s.mode.as_str() { "toggle" => Mode::Toggle, "overlap" => Mode::Overlap, "hold" => Mode::Hold, _ => Mode::Restart }, map: [0.0, 1.0] };
        let Some(fx) = s.fx.as_ref().filter(|f| f.active()) else { return p };
        let r = crate::render::Recipe { voice: crate::voices::find(&self.voices, &fx.voice), fx: fx.clone(), start: p.start, end: p.end, tail: !s.looped };
        SoundP { path: key(&s.path, &r), start: 0, end: 0, map: if fx.reverse { [if s.end > 0.0 { s.end } else { -1.0 }, -fx.speed] } else { [s.start, fx.speed] }, ..p }
    }
    pub fn clean(&mut self) {
        if self.version < 2 {
            // La 1.1 allumait la baisse automatique toute seule sur « Musique » : c'est maintenant à l'utilisateur de choisir.
            for s in &mut self.mix.strips { if s.source.kind == SourceKind::Group { s.duck.on = false; } }
        }
        self.version = 3;
        self.presets.truncate(200);
        for p in &mut self.presets { if p.id.is_empty() { p.id = new_id(); } text(&mut p.name, 40); }
        self.mix.clean();
        self.hotkeys.truncate(64);
        for h in &mut self.hotkeys { if h.id.is_empty() { h.id = new_id(); } lim(&mut h.value, -60.0, 60.0, 3.0); h.keys.truncate(4); }
        self.voices.truncate(60);
        for v in &mut self.voices { v.clean(); if v.id.is_empty() || v.id.starts_with("v-") { v.id = new_id(); } }
        self.apps.truncate(300);
        for a in &mut self.apps { if !crate::apps::TYPES.iter().any(|t| t.0 == a.kind) { a.kind = "other".into(); } }
        self.sounds.truncate(500);
        let mut seen = std::collections::HashSet::new();
        for s in &mut self.sounds {
            if s.id.is_empty() || !seen.insert(s.id.clone()) { s.id = new_id(); seen.insert(s.id.clone()); }
            text(&mut s.name, 60); text(&mut s.group, 40);
            lim(&mut s.gain, -40.0, 24.0, 0.0); lim(&mut s.start, 0.0, 6e5, 0.0); lim(&mut s.end, 0.0, 6e5, 0.0); lim(&mut s.fade_in, 0.0, 10000.0, 0.0); lim(&mut s.fade_out, 0.0, 10000.0, 0.0);
            if let Some(f) = &mut s.fx { f.clean(); }
            if s.end > 0.0 && s.end < s.start + 20.0 { s.end = s.start + 20.0; }
        }
        let s = &mut self.settings;
        lim(&mut s.listen.volume, FADER_MIN, 12.0, 0.0); s.listen.outs.truncate(6); lim(&mut s.dim.amount, FADER_MIN, 0.0, -20.0); lim(&mut s.fade, 0.0, 5000.0, 800.0); s.replay.from.truncate(24);
        let l = &mut s.look;
        lim(&mut l.strip_width, 88.0, 190.0, 112.0); lim(&mut l.wheel, 0.1, 6.0, 1.0); l.locked.truncate(40); l.folded.truncate(300); l.sizes.retain(|_, v| v.iter().all(|x| x.is_finite() && (0.0..=6000.0).contains(x))); while l.sizes.len() > 600 { l.sizes.pop_first(); } l.palette.truncate(12); l.hide.truncate(20); l.rack.truncate(20); l.hidden_mods.truncate(30);
        l.palette.iter_mut().for_each(|c| if c.len() != 7 || !c.starts_with('#') || !c.bytes().skip(1).all(|b| b.is_ascii_hexdigit()) { *c = String::new(); });
        lim(&mut s.split, 25.0, 80.0, 54.0);
        lim(&mut s.scale, 80.0, 160.0, 100.0);
        if !["low", "balanced", "safe"].contains(&s.latency.as_str()) { s.latency = "balanced".into(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn broken_save_is_repaired() {
        let mut c: Config = serde_json::from_str(r#"{"strips":[{"id":"a","fader":9999,"eq":{"bands":[{"freq":-5,"q":0,"slope":17}]},"sends":{"zz":{}}},{"id":"a"}],"buses":[{"id":"b"}],"inconnu":3}"#).unwrap();
        c.clean();
        let s = &c.mix.strips;
        assert_eq!(s[0].fader, 12.0);
        assert_ne!(s[0].id, s[1].id);
        assert!(s[0].sends.is_empty());
        assert_eq!((s[0].eq.bands[0].freq, s[0].eq.bands[0].slope), (20.0, 24));
        let again: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(c, again);
    }
    #[test]
    fn raw_mode_and_ducking_switch() {
        let mut c = Config::default();
        c.version = 1;
        c.mix.strips.push(Strip { id: "s".into(), voice: "v-robot".into(), source: Source { kind: SourceKind::Group, id: "music".into(), ..Default::default() }, duck: DuckTo { on: true, amount: -12.0 }, comp: Comp { on: true, ..Default::default() }, fader: -6.0, ..Default::default() });
        c.clean();
        assert!(!c.mix.strips[0].duck.on, "la baisse allumée d'office est retirée");
        c.mix.strips[0].duck.on = true; c.clean();
        assert!(c.mix.strips[0].duck.on, "un choix de l'utilisateur est respecté ensuite");
        let go = |c: &Config| c.mix.params(&[], &c.settings, |_| Some(0)).strips[0];
        assert_eq!(go(&c).duck, -12.0);
        c.settings.ducking = false; assert_eq!(go(&c).duck, 0.0);
        assert!(go(&c).comp.on && go(&c).voice.on);
        c.settings.raw = true; let r = go(&c);
        assert!(!r.comp.on && !r.voice.on && !r.eq.on && (r.gain - 0.501).abs() < 0.01);
    }
    #[test]
    fn saves_glide_into_each_other() {
        let send = |on| [("b".to_string(), SendTo { on, gain: 0.0, ..Default::default() })].into();
        let bus = Bus { id: "b".into(), ..Default::default() };
        let a = Mix { strips: vec![Strip { id: "s".into(), fader: 0.0, sends: send(true), ..Default::default() }, Strip { id: "vieux".into(), ..Default::default() }], buses: vec![bus.clone()], ..Default::default() };
        let b = Mix { strips: vec![Strip { id: "s".into(), fader: -20.0, mute: false, sends: send(false), comp: Comp { on: true, ..Default::default() }, ..Default::default() }, Strip { id: "neuf".into(), ..Default::default() }], buses: vec![Bus { mute: true, ..bus }], ..Default::default() };
        let m = blend(&a, &b, 0.5);
        assert_eq!((m.strips[0].fader, m.strips[0].sends["b"].gain, m.strips[0].comp.on), (-10.0, -30.0, true));
        assert_eq!((m.strips[1].id.as_str(), m.strips[1].fader, m.strips[2].id.as_str(), m.strips[2].fader), ("neuf", -30.0, "vieux", -30.0));
        assert!(!m.buses[0].mute && m.buses[0].fader == -30.0);
        assert!((blend(&a, &b, 0.0).strips[0].fader - 0.0).abs() < 1e-3 && blend(&a, &b, 0.0).strips[1].fader == FADER_MIN);
    }
    #[test]
    fn feedback_loops_are_blocked() {
        assert!(same_cable("CABLE Input (VB-Audio Virtual Cable)", "CABLE Output (VB-Audio Virtual Cable)"));
        assert!(!same_cable("CABLE Input (VB-Audio Virtual Cable)", "Hi-Fi Cable Output (VB-Audio Hi-Fi Cable)"));
        assert!(!same_cable("Haut-parleurs (Realtek)", "Microphone (Realtek)"));
        let mut m = Mix { strips: vec![Strip { id: "s".into(), source: Source { kind: SourceKind::Device, name: "CABLE Output (VB-Audio Virtual Cable)".into(), ..Default::default() }, ..Default::default() }], buses: vec![Bus { id: "b".into(), output: Output { kind: OutKind::Device, name: "CABLE Input (VB-Audio Virtual Cable)".into(), ..Default::default() }, ..Default::default() }], ..Default::default() };
        m.strips[0].sends.insert("b".into(), SendTo::default());
        assert_eq!(m.params(&[], &Settings::default(), |_| Some(0)).strips[0].sends[0], 0.0);
        m.buses[0].output.name = "Casque (USB)".into();
        assert_eq!(m.params(&[], &Settings::default(), |_| Some(0)).strips[0].sends[0], 1.0);
    }
}
