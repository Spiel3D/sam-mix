//! État partagé entre le fil audio, les périphériques et l'interface. Aucun verrou bloquant côté audio.
use crate::dsp::ring::Ring;
use crate::engine::EngineP;
use crate::{MAX_BANDS, MAX_BUSES, MAX_STRIPS};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering::*};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(u8)]
pub enum State { Off = 0, Running = 1, Waiting = 2, Missing = 3, Error = 4 }

/// File + état d'un périphérique branché sur une tranche ou une sortie.
pub struct Slot {
    pub ring: Ring,
    state: AtomicU8,
    error: Mutex<String>,
    pub flowing: AtomicBool,
    pub drops: AtomicU32,
    /// Latence estimée, en dixièmes de ms.
    pub latency: AtomicU32,
    /// Files annexes d'une entrée « type d'applis », une par appli.
    pub subs: Vec<Slot>,
    /// Sortie sans fil qui rend l'appareil : plus aucun son, ou arrêt demandé depuis la télé.
    pub tired: AtomicBool,
    /// Vient d'être allumée : une seule demande de connexion Bluetooth.
    pub knock: AtomicBool,
    /// Volume de l'appareil lui-même, de 0 à 100 ; -1 s'il ne le donne pas. `ask` : volume demandé.
    pub volume: AtomicI32, pub ask: AtomicI32,
    /// Minutes sans aucun son avant de rendre l'appareil (f32) ; 0 = jamais.
    pub idle: AtomicU32,
}
impl Slot {
    pub const SUBS: usize = 12;
    pub fn new() -> Self { Self::sized(16384, 0) }
    fn sized(n: usize, subs: usize) -> Self {
        Slot { subs: (0..subs).map(|_| Slot::sized(4096, 0)).collect(), ring: Ring::new(n), state: AtomicU8::new(0), error: Mutex::default(), flowing: AtomicBool::new(false), drops: AtomicU32::new(0), latency: AtomicU32::new(0), tired: AtomicBool::new(false), knock: AtomicBool::new(false), volume: AtomicI32::new(-1), ask: AtomicI32::new(-1), idle: AtomicU32::new(0) }
    }
    pub fn set(&self, s: State, msg: &str) {
        self.state.store(s as u8, Relaxed);
        if s != State::Running { self.flowing.store(false, Relaxed); }
        let mut e = self.error.lock().unwrap_or_else(|e| e.into_inner());
        if *e != msg { *e = msg.to_string(); }
    }
    pub fn get(&self) -> (u8, String) { (self.state.load(Relaxed), self.error.lock().unwrap_or_else(|e| e.into_inner()).clone()) }
}

/// Maximum depuis la dernière lecture. Les bits d'un f32 positif s'ordonnent comme des entiers.
#[derive(Default)]
pub struct Peak(AtomicU32);
impl Peak {
    pub fn put(&self, v: f32) { if v > 0.0 { self.0.fetch_max(v.to_bits(), Relaxed); } }
    pub fn take(&self) -> f32 { f32::from_bits(self.0.swap(0, Relaxed)) }
}
#[derive(Default)]
pub struct StripMeter { pub pre: [Peak; 2], pub post: [Peak; 2], pub gate: Peak, pub comp: Peak, pub deess: Peak, pub comp_in: Peak, pub aec: AtomicU32, pub duck: Peak, pub level: AtomicU32, pub forget: AtomicBool, pub cuts: [AtomicU32; crate::dsp::howl::CUTS] }
impl StripMeter {
    /// Coupures anti-larsen : fréquence en Hz (16 bits hauts) et atténuation en dixièmes de dB.
    pub fn put_cuts(&self, c: &[(f32, f32)]) { for (a, (f, g)) in self.cuts.iter().zip(c) { a.store(((*f as u32) << 16) | ((-g * 10.0) as u32 & 0xffff), Relaxed); } }
    pub fn read_cuts(&self) -> Vec<(u32, f32)> { self.cuts.iter().map(|a| a.load(Relaxed)).filter(|v| *v >> 16 > 0).map(|v| (v >> 16, (v & 0xffff) as f32 / 10.0)).collect() }
}
#[derive(Default)]
pub struct BusMeter { pub comp_in: Peak, pub post: [Peak; 2], pub lim: Peak, pub comp: Peak, pub lufs: AtomicU32 }

pub struct Tap { buf: Box<[AtomicU32]>, w: AtomicUsize }
impl Tap {
    pub const LEN: usize = 8192;
    fn new() -> Self { Tap { buf: (0..Self::LEN).map(|_| AtomicU32::new(0)).collect(), w: AtomicUsize::new(0) } }
    pub fn write(&self, l: &[f32], r: &[f32]) {
        let w = self.w.load(Relaxed);
        for (i, (a, b)) in l.iter().zip(r).enumerate() { self.buf[(w + i) % Self::LEN].store(((a + b) * 0.5).to_bits(), Relaxed); }
        self.w.store((w + l.len()) % Self::LEN, Release);
    }
    pub fn read(&self, out: &mut [f32]) {
        let w = self.w.load(Acquire);
        let n = out.len();
        for (i, v) in out.iter_mut().enumerate() { *v = f32::from_bits(self.buf[(w + Self::LEN - n + i) % Self::LEN].load(Relaxed)); }
    }
}

/// Commandes du lecteur de fichiers d'une tranche. Temps en millisecondes.
#[derive(Default)]
pub struct Transport { pub playing: AtomicBool, pub seek: AtomicI32, pub pos: AtomicU32, pub len: AtomicU32 }

/// Prise de son : somme des tranches et des sorties choisies. `post` : tranches après effets (bits 0 à 15) et sorties (16 à 23).
/// `pre` : tranches avant effets.
pub struct Cap { pub post: AtomicU32, pub pre: AtomicU32, pub ring: Ring }
impl Cap { fn new() -> Self { Cap { post: AtomicU32::new(0), pre: AtomicU32::new(0), ring: Ring::new(65536) } } pub fn off(&self) { self.post.store(0, Relaxed); self.pre.store(0, Relaxed); } }

static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
static BEAT: AtomicU64 = AtomicU64::new(0);
fn now_us() -> u64 { T0.get_or_init(std::time::Instant::now).elapsed().as_micros() as u64 }
/// Le moteur commence un bloc.
pub fn beat() { BEAT.store(now_us(), Relaxed); }
/// Trames écoulées depuis le dernier bloc du moteur.
pub fn since_beat() -> f64 { (now_us().saturating_sub(BEAT.load(Relaxed)) as f64 * 0.048).min(480.0) }

/// Boucle d'essai : quelques secondes du micro brut, rejouées à sa place pendant qu'on règle ses effets.
pub struct Trial { pub state: AtomicU8, pub strip: AtomicUsize, pub pos: AtomicUsize, pub len: AtomicUsize, pub dry: AtomicBool, buf: Box<[AtomicU32]> }
impl Trial {
    pub const OFF: u8 = 0; pub const REC: u8 = 1; pub const PLAY: u8 = 2; pub const READY: u8 = 3;
    /// 8 s au plus : 1,5 Mo, occupés seulement si la boucle sert.
    pub const MAX: usize = 384_000;
    fn new() -> Self { let v: Vec<AtomicU32> = unsafe { let l = std::alloc::Layout::array::<AtomicU32>(Self::MAX).unwrap(); let p = std::alloc::alloc_zeroed(l) as *mut AtomicU32; if p.is_null() { std::alloc::handle_alloc_error(l) } Vec::from_raw_parts(p, Self::MAX, Self::MAX) }; Trial { state: AtomicU8::new(0), strip: AtomicUsize::new(usize::MAX), pos: AtomicUsize::new(0), len: AtomicUsize::new(0), dry: AtomicBool::new(false), buf: v.into_boxed_slice() } }
    pub fn start(&self, strip: usize, ms: usize) { self.state.store(Self::OFF, SeqCst); self.dry.store(false, SeqCst); self.strip.store(strip, SeqCst); self.pos.store(0, SeqCst); self.len.store((ms * 48).min(Self::MAX) / crate::BLOCK * crate::BLOCK, SeqCst); self.state.store(Self::REC, SeqCst); }
    pub fn play(&self) -> bool { if self.len.load(SeqCst) == 0 || self.state.load(SeqCst) == Self::REC { return false; } self.pos.store(0, SeqCst); self.state.store(Self::PLAY, SeqCst); true }
    pub fn stop(&self) { self.state.store(Self::OFF, SeqCst); self.strip.store(usize::MAX, SeqCst); }
    /// Côté moteur, un bloc entrelacé. Vrai si le bloc vient de la boucle.
    pub fn pass(&self, strip: usize, io: &mut [f32]) -> bool {
        if self.strip.load(Relaxed) != strip { return false; }
        let (st, p, n) = (self.state.load(Relaxed), self.pos.load(Relaxed), self.len.load(Relaxed)); let k = io.len() / 2;
        match st {
            Self::REC => {
                for (f, a) in io.chunks_exact(2).zip(&self.buf[p..p + k]) { let c = |v: f32| (v.clamp(-1.0, 1.0) * 32767.0) as i16 as u16 as u32; a.store(c(f[0]) << 16 | c(f[1]), Relaxed); }
                self.pos.store(p + k, Relaxed); if p + k >= n { self.pos.store(0, Relaxed); let _ = self.state.compare_exchange(Self::REC, Self::READY, SeqCst, SeqCst); } false
            }
            Self::PLAY if n > 0 => {
                for (i, (f, a)) in io.chunks_exact_mut(2).zip(&self.buf[p..p + k]).enumerate() {
                    // 10 ms de fondu à chaque bout : pas de claquement quand la boucle repart.
                    let at = p + i; let g = (at.min(n - 1 - at) as f32 / 480.0).min(1.0) / 32767.0; let v = a.load(Relaxed); f[0] = (v >> 16) as u16 as i16 as f32 * g; f[1] = v as u16 as i16 as f32 * g;
                }
                self.pos.store((p + k) % n, Relaxed); true
            }
            _ => false,
        }
    }
}

pub struct Shared {
    pub trial: Trial,
    /// Tics envoyés en même temps dans toutes les sorties d'écoute, pour les caler à l'oreille.
    pub ticks: AtomicBool,
    pub caps: [Cap; 3],
    pub rules: Mutex<Arc<crate::apps::Rules>>,
    pub board: Arc<crate::sounds::Board>,
    pub transport: Vec<Transport>,
    pub inputs: Vec<Slot>,
    pub outputs: Vec<Slot>,
    /// Nouveaux réglages à prendre ; le fil audio fait un `try_lock`, jamais d'attente.
    pub params: Mutex<(bool, Box<EngineP>)>,
    pub strip_m: Vec<StripMeter>,
    pub bus_m: Vec<BusMeter>,
    pub tap_sel: AtomicI32,
    pub taps: [Tap; 2],
    pub dynamics: Vec<AtomicU32>,
    pub rec_bus: AtomicI32,
    pub rec: Ring,
    pub rec_lost: AtomicU64,
    pub tone: Vec<AtomicU32>,
    pub load: Peak,
    pub late: AtomicU32,
    pub stop: AtomicBool,
}
impl Default for Shared { fn default() -> Self { Self::new() } }
impl Shared {
    pub fn put_dynamics(&self, d: [f32; MAX_BANDS]) { for (a, v) in self.dynamics.iter().zip(d) { a.store(v.to_bits(), Relaxed); } }
    pub fn send_params(&self, p: &EngineP) {
        let mut g = self.params.lock().unwrap_or_else(|e| e.into_inner());
        *g.1 = *p;
        g.0 = true;
    }
    pub fn new() -> Self {
        Shared {
            caps: [Cap::new(), Cap::new(), Cap::new()],
            board: Arc::default(),
            rules: Mutex::default(),
            transport: (0..MAX_STRIPS).map(|_| Transport { seek: AtomicI32::new(-1), ..Default::default() }).collect(),
            inputs: (0..MAX_STRIPS).map(|_| Slot::sized(16384, Slot::SUBS)).collect(),
            outputs: (0..MAX_BUSES).map(|_| Slot::sized(16384, 6)).collect(),
            params: Mutex::new((false, Box::default())),
            strip_m: (0..MAX_STRIPS).map(|_| StripMeter::default()).collect(),
            bus_m: (0..MAX_BUSES).map(|_| BusMeter::default()).collect(),
            tap_sel: AtomicI32::new(0),
            taps: [Tap::new(), Tap::new()],
            dynamics: (0..MAX_BANDS).map(|_| AtomicU32::new(0)).collect(),
            rec_bus: AtomicI32::new(-1),
            rec: Ring::new(131072),
            rec_lost: AtomicU64::new(0),
            trial: Trial::new(), ticks: AtomicBool::new(false),
            tone: (0..MAX_BUSES).map(|_| AtomicU32::new(0)).collect(),
            load: Peak::default(),
            late: AtomicU32::new(0),
            stop: AtomicBool::new(false),
        }
    }
}
