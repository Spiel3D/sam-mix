//! Lanceur de sons : les fichiers sont décodés à l'avance en mémoire, un appui joue le son immédiatement.
use crate::backend::Run;
use crate::dsp::{db_to_lin, fx::Lufs};
use crate::shared::{Slot, State};
use crate::{BLOCK, RATE};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// Mémoire maximale pour les sons préchargés.
/// Les petits sons restent en mémoire. Les autres sont décodés une fois dans un fichier, que Windows lit au fur et à mesure : ils partent aussi vite, sans prendre de RAM.
const CACHE: usize = 32 << 20;
const SMALL: usize = 512 << 10;
/// Place maximale sur le disque pour les sons préparés d'avance.
const DISK: usize = 2 << 30;
pub static SPOOL: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
pub enum Audio { Ram(Vec<i16>), Disk(memmap2::Mmap) }
impl std::ops::Deref for Audio {
    type Target = [i16];
    fn deref(&self) -> &[i16] { match self { Audio::Ram(v) => v, Audio::Disk(m) => unsafe { std::slice::from_raw_parts(m.as_ptr() as *const i16, m.len() / 2) } } }
}
impl Audio { fn ram(&self) -> usize { match self { Audio::Ram(v) => v.len() * 2, Audio::Disk(_) => 0 } } }
pub type Pcm = Arc<Audio>;
/// Nom d'un son avec effets : son fichier, puis la recette.
pub fn key(path: &str, r: &crate::render::Recipe) -> String { format!("{path}\u{1}{}", serde_json::to_string(r).unwrap_or_default()) }
fn file(key: &str) -> &str { key.split('\u{1}').next().unwrap_or(key) }
/// Fichier préparé pour ce son. Il change de nom si l'original est modifié.
fn spool(path: &str) -> Option<std::path::PathBuf> {
    use std::hash::{Hash, Hasher};
    let m = std::fs::metadata(file(path)).ok()?;
    let mut h = std::hash::DefaultHasher::new(); if path.contains('\u{1}') { crate::render::VERSION.hash(&mut h); } (1u8, path, m.len(), m.modified().ok()).hash(&mut h);
    Some(SPOOL.get()?.join(format!("{:016x}.pcm", h.finish())))
}
fn map(f: &std::path::Path) -> Option<Audio> {
    let m = unsafe { memmap2::Mmap::map(&std::fs::File::open(f).ok()?) }.ok()?;
    (m.len() > 4 && m.len() % 4 == 0).then_some(Audio::Disk(m))
}
fn read(path: &str) -> Result<Audio, String> {
    let f = spool(path);
    if let Some(a) = f.as_deref().and_then(map) { return Ok(a); }
    let mut w = Keep { path: f, v: vec![], out: None };
    if let Some((src, r)) = path.split_once('\u{1}') {
        let r: crate::render::Recipe = serde_json::from_str(r).map_err(|_| "Effets illisibles")?;
        // Seulement 30 min : un son étiré ne doit pas remplir le disque.
        let (src, mut n) = (read(src)?, 0usize); crate::render::render(&src, &r, &mut |x| { n += x.len(); if n < 48000 * 2 * 1800 { w.put(x); } });
    } else { let v = crate::player::decode(path)?; if v.len() * 2 <= SMALL { return Ok(Audio::Ram(v)); } w.put(&v); }
    w.done()
}
/// Garde un petit son en mémoire, écrit un gros au fur et à mesure dans son fichier.
struct Keep { path: Option<std::path::PathBuf>, v: Vec<i16>, out: Option<(std::fs::File, std::path::PathBuf)> }
impl Keep {
    fn put(&mut self, x: &[i16]) { self.v.extend_from_slice(x); if self.v.len() * 2 > SMALL { self.flush(); } }
    fn flush(&mut self) {
        use std::io::Write; static N: AtomicU64 = AtomicU64::new(0);
        if self.out.is_none() { self.out = self.path.as_ref().and_then(|f| { let t = f.with_extension(format!("{}.tmp", N.fetch_add(1, Relaxed))); std::fs::create_dir_all(f.parent()?).ok()?; Some((std::fs::File::create(&t).ok()?, t)) }); }
        let Some((f, t)) = &mut self.out else { return };
        if f.write_all(unsafe { std::slice::from_raw_parts(self.v.as_ptr() as *const u8, self.v.len() * 2) }).is_ok() { self.v.clear(); } else { let _ = std::fs::remove_file(t); self.path = None; }
    }
    fn done(mut self) -> Result<Audio, String> {
        if self.out.is_some() && !self.v.is_empty() { self.flush(); }
        let Some((f, t)) = self.out else { self.v.shrink_to_fit(); return if self.v.is_empty() { Err("Aucun son lisible".into()) } else { Ok(Audio::Ram(self.v)) } };
        drop(f); let p = self.path.ok_or("Disque plein : ce son ne peut pas être préparé")?;
        if std::fs::rename(&t, &p).is_err() { let _ = std::fs::remove_file(&t); }
        map(&p).ok_or_else(|| "Ce son n'a pas pu être préparé".into())
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct SoundP { pub id: String, pub path: String, pub gain: f32, pub start: usize, pub end: usize, pub fade_in: usize, pub fade_out: usize, pub looped: bool, pub mode: Mode, pub alone: bool, /** Son modifié : position dans l'original = map[0] + position × map[1], en ms (-1 : depuis la fin). */ pub map: [f32; 2] }
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Mode { #[default] Restart, Toggle, Overlap, Hold }

struct Voice { p: SoundP, pcm: Pcm, pos: usize, end: usize, age: usize, g: f32, stop: Option<(usize, usize)> }
/// Les fichiers, communs à l'envoi et à la pré-écoute.
#[derive(Default)]
pub struct Bank {
    sounds: Mutex<HashMap<String, SoundP>>,
    cache: Mutex<HashMap<String, (Pcm, u64)>>,
    /// Durée en ms et forme du son, gardées même quand le son sort de la mémoire.
    waves: Mutex<HashMap<String, (usize, Vec<u8>)>>,
    clock: AtomicU64,
    epoch: AtomicU64,
}
/// Ce qui joue en ce moment vers une destination.
#[derive(Default)]
pub struct Board {
    pub bank: Arc<Bank>,
    /// Pré-écoute : jamais de boucle.
    once: bool,
    voices: Mutex<Vec<Voice>>,
    wake: Condvar,
    /// Relâchements arrivés pendant le décodage d'un son en mode « tant que j'appuie ».
    held: Mutex<HashMap<String, bool>>,
}

impl Bank {
    pub fn load(&self, path: &str) -> Result<Pcm, String> {
        let t = self.clock.fetch_add(1, Relaxed);
        if let Some(c) = self.cache.lock().unwrap_or_else(|e| e.into_inner()).get_mut(path) { c.1 = t; return Ok(c.0.clone()); }
        let pcm: Pcm = Arc::new(read(path)?);
        let mut c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        c.insert(path.into(), (pcm.clone(), t));
        while c.values().map(|v| v.0.ram()).sum::<usize>() > CACHE && c.len() > 1 { let k = c.iter().filter(|v| v.1 .0.ram() > 0).min_by_key(|v| v.1 .1).map(|v| v.0.clone()).unwrap(); c.remove(&k); }
        Ok(pcm)
    }
    pub fn wave(&self, path: &str) -> Result<(usize, Vec<u8>), String> {
        if let Some(w) = self.waves.lock().unwrap_or_else(|e| e.into_inner()).get(path) { return Ok(w.clone()); }
        let p = self.load(path)?;
        let w = (p.len() / 96, outline(&p, 600));
        self.waves.lock().unwrap_or_else(|e| e.into_inner()).insert(path.into(), w.clone());
        Ok(w)
    }
    /// Efface les sons préparés qui ne servent plus.
    fn sweep(&self) {
        let used: std::collections::HashSet<_> = self.sounds.lock().unwrap_or_else(|e| e.into_inner()).values().flat_map(|s| [spool(&s.path), spool(file(&s.path))]).flatten().collect();
        self.cache.lock().unwrap_or_else(|e| e.into_inner()).retain(|k, _| spool(k).is_some_and(|f| used.contains(&f)) || std::fs::metadata(file(k)).is_err());
        for f in SPOOL.get().and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten() { if !used.contains(&f.path()) { let _ = std::fs::remove_file(f.path()); } }
    }
    /// Nouvelle liste. Les sons sont décodés en arrière-plan, les plus petits fichiers d'abord.
    pub fn set(self: &Arc<Self>, list: Vec<SoundP>) {
        let paths: Vec<String> = { let c = self.cache.lock().unwrap_or_else(|e| e.into_inner()); list.iter().filter(|s| !c.contains_key(&s.path)).map(|s| s.path.clone()).collect() };
        *self.sounds.lock().unwrap_or_else(|e| e.into_inner()) = list.into_iter().map(|s| (s.id.clone(), s)).collect();
        if paths.is_empty() { return; }
        let (me, e) = (self.clone(), self.epoch.fetch_add(1, Relaxed) + 1);
        std::thread::spawn(move || {
            // Pendant qu'on tourne un bouton, seule la dernière position est calculée.
            std::thread::sleep(Duration::from_millis(250)); if me.epoch.load(Relaxed) != e { return; }
            me.sweep();
            let mut v: Vec<(u64, String)> = paths.into_iter().filter_map(|p| std::fs::metadata(file(&p)).ok().map(|m| (m.len(), p))).collect();
            v.sort();
            for (_, p) in v {
                if me.epoch.load(Relaxed) != e || me.cache.lock().unwrap_or_else(|e| e.into_inner()).values().map(|v| v.0.len() * 2).sum::<usize>() > DISK { return; }
                let _ = me.load(&p);
            }
        });
    }
}
/// Courbe de fondu : part et arrive en douceur.
fn bell(v: f32) -> f32 { v * v * (3.0 - 2.0 * v) }

impl Board {
    pub fn on(bank: Arc<Bank>) -> Board { Board { bank, once: true, ..Default::default() } }
    /// Pré-écoute : un seul son à la fois, une seule lecture. Faux si le son jouait déjà et vient d'être arrêté.
    pub fn listen(&self, id: &str) -> Result<bool, String> {
        let p = self.bank.sounds.lock().unwrap_or_else(|e| e.into_inner()).get(id).cloned().ok_or("Son introuvable")?;
        if self.voices.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|v| v.p.id == id && v.stop.is_none()) { self.stop(""); return Ok(false); }
        let pcm = self.bank.load(&p.path)?;
        self.start(SoundP { mode: Mode::Restart, looped: false, alone: true, ..p }, pcm);
        Ok(true)
    }
    pub fn play(&self, id: &str, pcm: Pcm) { self.start(SoundP { id: id.into(), gain: 1.0, alone: true, ..Default::default() }, pcm); }
    pub fn idle(&self) -> bool { self.voices.lock().unwrap_or_else(|e| e.into_inner()).is_empty() }
    fn start(&self, p: SoundP, pcm: Pcm) {
        let frames = pcm.len() / 2;
        let end = if p.end == 0 { frames } else { p.end.min(frames) };
        let start = p.start.min(end.saturating_sub(1));
        let mut v = self.voices.lock().unwrap_or_else(|e| e.into_inner());
        if p.alone { v.iter_mut().for_each(Voice::release); } else if p.mode != Mode::Overlap { v.iter_mut().filter(|x| x.p.id == p.id).for_each(Voice::cut); }
        if v.len() >= 32 { v.remove(0); }
        v.push(Voice { g: p.gain, pos: start, end, age: 0, stop: None, pcm, p });
        self.wake.notify_all();
    }
    pub fn press(self: &Arc<Self>, id: &str) -> Result<(), String> {
        let p = self.bank.sounds.lock().unwrap_or_else(|e| e.into_inner()).get(id).cloned().ok_or("Son introuvable")?;
        {
            let mut v = self.voices.lock().unwrap_or_else(|e| e.into_inner());
            let on = v.iter().any(|x| x.p.id == id && x.stop.is_none());
            if on && p.mode == Mode::Toggle { v.iter_mut().filter(|x| x.p.id == id).for_each(Voice::release); return Ok(()); }
        }
        self.held.lock().unwrap_or_else(|e| e.into_inner()).insert(id.into(), true);
        let pcm = self.bank.load(&p.path)?;
        if p.mode == Mode::Hold && self.held.lock().unwrap_or_else(|e| e.into_inner()).get(id) != Some(&true) { return Ok(()); }
        self.start(p, pcm);
        Ok(())
    }
    pub fn release(&self, id: &str) {
        self.held.lock().unwrap_or_else(|e| e.into_inner()).insert(id.into(), false);
        self.voices.lock().unwrap_or_else(|e| e.into_inner()).iter_mut().filter(|v| v.p.id == id && v.p.mode == Mode::Hold).for_each(Voice::release);
    }
    /// Arrête un son, ou tous si `id` est vide.
    pub fn stop(&self, id: &str) { self.voices.lock().unwrap_or_else(|e| e.into_inner()).iter_mut().filter(|v| id.is_empty() || v.p.id == id).for_each(Voice::release); }
    /// Sons en cours : (id, position en ms).
    pub fn playing(&self) -> Vec<(String, u32)> { self.voices.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|v| v.stop.is_none()).map(|v| (v.p.id.clone(), { let t = v.pos as f32 / 48.0; if v.p.map[1] == 0.0 { t } else { let len = v.pcm.len() as f32 / 96.0; let a = if v.p.map[0] < 0.0 { -len * v.p.map[1] } else { v.p.map[0] }; (a + t * v.p.map[1]).max(0.0) } } as u32)).collect() }

    pub fn mix(&self, out: &mut [f32]) -> bool {
        out.fill(0.0);
        let live = self.bank.sounds.lock().unwrap_or_else(|e| e.into_inner());
        let mut v = self.voices.lock().unwrap_or_else(|e| e.into_inner());
        for x in v.iter_mut() {
            if let Some(s) = live.get(&x.p.id) { x.p.gain = s.gain; x.p.looped = s.looped && !self.once; if s.end > 0 && s.path == x.p.path { x.end = s.end.min(x.pcm.len() / 2); } }
            let dg = (x.p.gain - x.g) / (out.len() / 2) as f32;
            for f in out.chunks_exact_mut(2) {
                if x.pos >= x.end { if x.p.looped && x.p.start < x.end { x.pos = x.p.start } else { x.stop = Some((0, 1)); break } }
                x.g += dg;
                let mut g = x.g;
                if x.age < x.p.fade_in { g *= bell(x.age as f32 / x.p.fade_in as f32); }
                if !x.p.looped && x.end - x.pos < x.p.fade_out { g *= bell((x.end - x.pos) as f32 / x.p.fade_out as f32); }
                if let Some((left, all)) = &mut x.stop { if *left == 0 { break; } g *= *left as f32 / *all as f32; *left -= 1; }
                f[0] += x.pcm[x.pos * 2] as f32 / 32768.0 * g;
                f[1] += x.pcm[x.pos * 2 + 1] as f32 / 32768.0 * g;
                x.pos += 1; x.age += 1;
            }
        }
        v.retain(|x| !matches!(x.stop, Some((0, _))));
        !v.is_empty()
    }
}
impl Voice {
    fn release(&mut self) { if self.stop.is_none() { let n = self.p.fade_out.clamp(720, 48000 * 5); self.stop = Some((n, n)); } }
    fn cut(&mut self) { self.stop = Some((240, 240)); }
}

pub fn run(slot: &Slot, b: &Arc<Board>, stop: &AtomicBool) -> Run {
    slot.set(State::Running, "");
    let mut io = [0.0f32; BLOCK * 2];
    while !stop.load(Relaxed) {
        {
            // Aucun son : le fil dort et ne consomme rien.
            let v = b.voices.lock().unwrap_or_else(|e| e.into_inner());
            if v.is_empty() { slot.flowing.store(false, Relaxed); let _ = b.wake.wait_timeout(v, Duration::from_millis(200)); continue; }
        }
        while slot.ring.len() < BLOCK * 5 { let more = b.mix(&mut io); slot.ring.push(&io); if !more { break; } }
        slot.flowing.store(b.voices.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|v| v.stop.is_none()), Relaxed);
        std::thread::sleep(Duration::from_millis(3));
    }
    Ok(())
}

/// (volume perçu en LUFS, crête en dB) de la partie jouée.
pub fn loudness(pcm: &[i16]) -> (f32, f32) {
    let mut m = Lufs::default();
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let mut pk = 0.0f32;
    let mut e = vec![];
    for c in pcm.chunks(BLOCK * 2) {
        l.fill(0.0); r.fill(0.0);
        for (i, f) in c.chunks_exact(2).enumerate() { l[i] = f[0] as f32 / 32768.0; r[i] = f[1] as f32 / 32768.0; pk = pk.max(l[i].abs()).max(r[i].abs()); }
        e.push(m.energy(&l, &r));
    }
    // Fenêtres de 400 ms, silences ignorés : porte absolue à -70 puis relative à -10, comme dans la norme.
    let w = 160.min(e.len().max(1));
    let win: Vec<f64> = (0..=e.len().saturating_sub(w)).step_by((w / 4).max(1)).map(|i| e[i..i + w.min(e.len() - i)].iter().sum::<f64>() / w as f64).collect();
    let lufs = |x: f64| -0.691 + 10.0 * x.max(1e-10).log10();
    let mean = |t: f64| { let v: Vec<f64> = win.iter().copied().filter(|x| lufs(*x) > t).collect(); if v.is_empty() { 1e-10 } else { v.iter().sum::<f64>() / v.len() as f64 } };
    (lufs(mean(lufs(mean(-70.0)) - 10.0)) as f32, crate::dsp::lin_to_db(pk))
}
/// Gain qui amène le son à `target` LUFS sans jamais saturer.
pub fn level_gain(pcm: &[i16], target: f32) -> f32 { let (l, p) = loudness(pcm); if l < -65.0 { 0.0 } else { (target - l).min(-1.0 - p).clamp(-24.0, 24.0) } }
pub fn outline(pcm: &[i16], n: usize) -> Vec<u8> { let k = (pcm.len() / n).max(1); pcm.chunks(k).take(n).map(|c| (c.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0) / 129) as u8).collect() }
pub fn frames(ms: f32) -> usize { (ms.max(0.0) as f64 * RATE / 1000.0) as usize }
pub fn gain(db: f32) -> f32 { db_to_lin(db) }

#[cfg(test)]
mod tests {
    use super::*;
    fn board(p: SoundP) -> (Arc<Board>, Vec<i16>) {
        let b = Arc::new(Board::default());
        let pcm: Vec<i16> = (0..48000).flat_map(|i| { let v = ((i as f32 * 0.0576).sin() * 8000.0) as i16; [v, v] }).collect();
        b.bank.cache.lock().unwrap_or_else(|e| e.into_inner()).insert("x".into(), (Arc::new(Audio::Ram(pcm.clone())), 0));
        b.bank.sounds.lock().unwrap_or_else(|e| e.into_inner()).insert("s".into(), SoundP { id: "s".into(), path: "x".into(), gain: 1.0, ..p });
        (b, pcm)
    }
    fn play(b: &Board, blocks: usize) -> usize { let mut io = [0.0; 240]; (0..blocks).take_while(|_| b.mix(&mut io)).count() }
    #[test]
    fn trim_modes_and_polyphony() {
        let (b, _) = board(SoundP { start: 12000, end: 24000, ..Default::default() });
        b.press("s").unwrap(); assert_eq!(play(&b, 999), 100); // 12000 trames = 100 blocs
        let (b, _) = board(SoundP { mode: Mode::Overlap, ..Default::default() });
        b.press("s").unwrap(); b.press("s").unwrap(); assert_eq!(b.playing().len(), 2);
        let (b, _) = board(SoundP { mode: Mode::Toggle, ..Default::default() });
        b.press("s").unwrap(); b.press("s").unwrap(); assert!(b.playing().is_empty()); assert!(play(&b, 999) < 10);
        let (b, _) = board(SoundP { mode: Mode::Hold, looped: true, ..Default::default() });
        b.press("s").unwrap(); assert_eq!(play(&b, 2000), 2000); b.release("s"); assert!(play(&b, 999) < 10);
        assert!(b.press("rien").is_err());
    }
    #[test]
    fn preview_is_separate_from_what_others_hear() {
        let (b, _) = board(SoundP { looped: true, ..Default::default() });
        let me = Board::on(b.bank.clone());
        assert!(me.listen("s").unwrap()); assert!(b.playing().is_empty(), "rien ne part vers les autres");
        assert_eq!(play(&me, 9999), 400, "une seule lecture, même pour un son en boucle");
        me.listen("s").unwrap(); assert!(!me.listen("s").unwrap()); assert!(play(&me, 999) < 10);
        b.press("s").unwrap(); assert!(me.idle());
    }
    #[test]
    fn same_loudness_for_everyone() {
        let mk = |a: f32| -> Vec<i16> { (0..96000).flat_map(|i| { let v = ((i as f32 * 0.1309).sin() * a) as i16; [v, v] }).collect() };
        for a in [500.0, 4000.0, 30000.0] {
            let x = mk(a); let g = db_to_lin(level_gain(&x, -20.0));
            let y: Vec<i16> = x.iter().map(|v| (*v as f32 * g) as i16).collect();
            let want = if a == 500.0 { (24.0 + loudness(&x).0).min(-20.0) } else { -20.0 };
            assert!((loudness(&y).0 - want).abs() < 0.5, "{a}: {:?}", loudness(&y));
        }
    }
}

#[cfg(test)]
#[test]
fn ten_different_sounds_play_together() {
    let bank = Arc::new(Bank::default()); let b = Board { bank: bank.clone(), ..Default::default() };
    for i in 0..10 { b.start(SoundP { id: format!("s{i}"), gain: 1.0, ..Default::default() }, Arc::new(Audio::Ram(vec![1000; 96000]))); }
    let mut o = [0.0f32; 480]; b.mix(&mut o);
    assert_eq!(b.playing().len(), 10); assert!((o[100] - 10.0 * 1000.0 / 32768.0).abs() < 1e-3, "les dix s'additionnent : {}", o[100]);
}
