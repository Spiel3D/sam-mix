//! Pré-écoute : joue un son pour toi seul, directement sur tes enceintes et ton casque.
//! Ce chemin ne passe pas par le mixeur : rien ne part vers Discord.
use crate::backend::{nap, platform, Fail, Timing};
use crate::shared::{Slot, State};
use crate::sounds::{Bank, Board, Pcm};
use crate::BLOCK;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Outs = Vec<(String, String)>;
struct Run { outs: Outs, slots: Arc<Vec<Slot>>, stop: Arc<AtomicBool>, done: Arc<AtomicBool> }
pub struct Preview { pub board: Arc<Board>, gain: Arc<AtomicU32>, run: Mutex<Option<Run>> }

impl Preview {
    pub fn new(bank: Arc<Bank>) -> Preview { Preview { board: Arc::new(Board::on(bank)), gain: Arc::new(AtomicU32::new(1.0f32.to_bits())), run: Mutex::default() } }
    pub fn volume(&self, g: f32) { self.gain.store(g.to_bits(), Relaxed); }
    /// Joue un son de la banque. Un deuxième appel l'arrête.
    pub fn listen(&self, id: &str, outs: Outs) -> Result<(), String> {
        if outs.is_empty() { return Err("Choisis d'abord où tu veux écouter".into()); }
        if self.board.listen(id)? { self.open(outs); }
        Ok(())
    }
    pub fn play(&self, id: &str, pcm: Pcm, outs: Outs) -> Result<(), String> {
        if outs.is_empty() { return Err("Choisis d'abord où tu veux écouter, dans la page Sons".into()); }
        self.board.play(id, pcm); self.open(outs); Ok(())
    }
    pub fn stop(&self) { self.board.stop(""); }
    /// Périphériques qui n'ont pas pu s'ouvrir.
    pub fn trouble(&self) -> Vec<String> {
        self.run.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|r| r.slots.iter().zip(&r.outs).filter_map(|(s, o)| { let (st, m) = s.get(); (st != State::Running as u8 && !m.is_empty()).then(|| format!("{} : {m}", o.1)) }).collect()).unwrap_or_default()
    }
    pub fn close(&self) { if let Some(r) = self.run.lock().unwrap_or_else(|e| e.into_inner()).take() { r.stop.store(true, Relaxed); } }

    fn open(&self, outs: Outs) {
        let mut cur = self.run.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(r) = &*cur { if r.outs == outs && !r.done.load(Relaxed) { return; } r.stop.store(true, Relaxed); }
        let slots: Arc<Vec<Slot>> = Arc::new(outs.iter().map(|_| Slot::new()).collect());
        let (stop, done) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        for (n, (id, name)) in outs.iter().cloned().enumerate() {
            let (sl, st) = (slots.clone(), stop.clone());
            std::thread::spawn(move || while !st.load(Relaxed) {
                if let Err(Fail(s, m)) = platform::run_output(&sl[n], &id, &name, Timing::of("balanced"), &st) { sl[n].set(s, &m); nap(&st, 1000); }
            });
        }
        let (b, sl, st, dn, g) = (self.board.clone(), slots.clone(), stop.clone(), done.clone(), self.gain.clone());
        std::thread::spawn(move || {
            // On attend que les appareils soient ouverts : le début du son ne doit pas être mangé.
            let t = Instant::now();
            while t.elapsed() < Duration::from_millis(900) && !sl.iter().all(|s| s.get().0 != State::Off as u8) { std::thread::sleep(Duration::from_millis(3)); }
            let (t0, mut n, mut quiet) = (Instant::now(), 0u64, Instant::now());
            let mut io = [0.0f32; BLOCK * 2];
            while !st.load(Relaxed) {
                while t0.elapsed().as_micros() as u64 >= n * 2500 {
                    if b.mix(&mut io) { quiet = Instant::now(); }
                    let g = f32::from_bits(g.load(Relaxed)); io.iter_mut().for_each(|v| *v = (*v * g).clamp(-1.0, 1.0));
                    for s in sl.iter() { s.ring.push(&io); }
                    n += 1;
                }
                // Rien à jouer depuis 5 s : les appareils sont rendus à Windows.
                if quiet.elapsed() > Duration::from_secs(5) { dn.store(true, Relaxed); if b.idle() { break; } dn.store(false, Relaxed); quiet = Instant::now(); }
                std::thread::sleep(Duration::from_micros(1500));
            }
            dn.store(true, Relaxed); st.store(true, Relaxed);
        });
        *cur = Some(Run { outs, slots, stop, done });
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;
    #[test]
    fn plays_then_releases_the_devices() {
        let p = Preview::new(Default::default());
        let outs = vec![("o1".to_string(), "Casque".to_string()), ("o2".to_string(), "SC3".to_string())];
        assert!(p.play("x", Arc::new(crate::sounds::Audio::Ram(vec![100; 9600])), vec![]).is_err());
        p.play("x", Arc::new(crate::sounds::Audio::Ram(vec![100; 96_000])), outs.clone()).unwrap();
        std::thread::sleep(Duration::from_millis(300)); assert!(!p.board.idle() && p.trouble().is_empty());
        std::thread::sleep(Duration::from_millis(1300)); assert!(p.board.idle());
        p.play("y", Arc::new(crate::sounds::Audio::Ram(vec![100; 9600])), outs).unwrap(); // reprise sans rouvrir
        std::thread::sleep(Duration::from_millis(5800)); assert!(p.run.lock().unwrap_or_else(|e| e.into_inner()).as_ref().unwrap().done.load(Relaxed));
    }
}
