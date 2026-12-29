//! Prises de son : les 30 dernières secondes, l'enregistrement direct d'un son, le test du micro.
use crate::shared::Cap;
use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const REPLAY_S: usize = 30;
const LIMIT: usize = 600 * 96_000;

fn drain(c: &Cap, tmp: &mut [f32], mut put: impl FnMut(i16)) { loop { let n = c.ring.pop(tmp); if n == 0 { return; } for v in &tmp[..n * 2] { put((v.clamp(-1.0, 1.0) * 32767.0) as i16); } } }

/// Garde en mémoire vive les 30 dernières secondes. Rien n'est écrit sur le disque tant qu'on ne le demande pas.
#[derive(Default)]
pub struct Replay(Mutex<VecDeque<i16>>);
impl Replay {
    pub fn run(&self, c: &Cap, stop: &AtomicBool) {
        let mut tmp = vec![0.0; 16384];
        while !stop.load(Relaxed) {
            if c.post.load(Relaxed) == 0 { self.0.lock().unwrap_or_else(|e| e.into_inner()).clear(); c.ring.clear(); std::thread::sleep(Duration::from_millis(400)); continue; }
            { let mut b = self.0.lock().unwrap_or_else(|e| e.into_inner()); drain(c, &mut tmp, |v| b.push_back(v)); let extra = b.len().saturating_sub(REPLAY_S * 96_000); b.drain(..extra); }
            std::thread::sleep(Duration::from_millis(150));
        }
    }
    pub fn take(&self) -> Vec<i16> { self.0.lock().unwrap_or_else(|e| e.into_inner()).iter().copied().collect() }
}

/// Enregistrement en cours.
pub struct Take { stop: Arc<AtomicBool>, pub data: Arc<Mutex<Vec<i16>>>, join: Option<std::thread::JoinHandle<()>>, pub src: String }
impl Take {
    pub fn start(sh: Arc<crate::shared::Shared>, k: usize, src: &str) -> Take {
        let (stop, data) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(vec![])));
        let (s, d) = (stop.clone(), data.clone());
        sh.caps[k].ring.clear();
        let join = std::thread::spawn(move || {
            let mut tmp = vec![0.0; 16384];
            loop { let last = s.load(Relaxed); { let mut v = d.lock().unwrap_or_else(|e| e.into_inner()); let full = v.len() >= LIMIT; drain(&sh.caps[k], &mut tmp, |x| if !full { v.push(x) }); } if last { return; } std::thread::sleep(Duration::from_millis(40)); }
        });
        Take { stop, data, join: Some(join), src: src.into() }
    }
    pub fn finish(mut self) -> Vec<i16> { self.stop.store(true, Relaxed); if let Some(j) = self.join.take() { let _ = j.join(); } std::mem::take(&mut *self.data.lock().unwrap_or_else(|e| e.into_inner())) }
}

/// Enlève le silence au début et à la fin, en gardant 40 ms de marge.
pub fn trim(p: &[i16]) -> &[i16] {
    let loud = |f: &[i16]| f.iter().any(|v| v.unsigned_abs() > 160);
    let n = p.len() / 2;
    let Some(a) = p.chunks_exact(2).position(loud) else { return &[] };
    let b = n - p.chunks_exact(2).rev().position(loud).unwrap_or(0);
    &p[a.saturating_sub(1920) * 2..(b + 1920).min(n) * 2]
}

/// WAV 16 bits, 48 kHz, stéréo.
pub fn write_wav(path: &Path, p: &[i16]) -> std::io::Result<()> {
    let d = (p.len() * 2) as u32;
    let mut o = Vec::with_capacity(44 + p.len() * 2);
    o.extend_from_slice(b"RIFF"); o.extend_from_slice(&(36 + d).to_le_bytes()); o.extend_from_slice(b"WAVEfmt ");
    o.extend_from_slice(&16u32.to_le_bytes()); o.extend_from_slice(&1u16.to_le_bytes()); o.extend_from_slice(&2u16.to_le_bytes());
    o.extend_from_slice(&48_000u32.to_le_bytes()); o.extend_from_slice(&192_000u32.to_le_bytes()); o.extend_from_slice(&4u16.to_le_bytes()); o.extend_from_slice(&16u16.to_le_bytes());
    o.extend_from_slice(b"data"); o.extend_from_slice(&d.to_le_bytes());
    for v in p { o.extend_from_slice(&v.to_le_bytes()); }
    std::fs::write(path, o)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trims_silence_and_writes_a_readable_file() {
        let mut p = vec![0i16; 48_000 * 2];
        for (i, v) in p[48_000..52_800].iter_mut().enumerate() { *v = ((i as f32 * 0.1).sin() * 9000.0) as i16; }
        let t = trim(&p); assert!(t.len() / 2 > 6000 && t.len() / 2 <= 6240);
        assert!(trim(&[0; 400]).is_empty());
        let f = std::env::temp_dir().join(format!("cap-{}.wav", crate::config::new_id()));
        write_wav(&f, t).unwrap();
        let back = crate::player::decode(&f.to_string_lossy()).unwrap();
        assert!((back.len() as i64 - t.len() as i64).abs() < 400, "{} {}", back.len(), t.len());
        let _ = std::fs::remove_file(f);
    }
    #[test]
    fn replay_keeps_only_thirty_seconds() {
        let sh = Arc::new(crate::shared::Shared::new()); let r = Arc::new(Replay::default()); let stop = Arc::new(AtomicBool::new(false));
        sh.caps[0].post.store(1, Relaxed);
        let (a, b, c) = (sh.clone(), r.clone(), stop.clone());
        let j = std::thread::spawn(move || b.run(&a.caps[0], &c));
        let mut x = vec![0.0f32; 48_000]; 
        for i in 0..64 { x.fill(i as f32 / 100.0); while sh.caps[0].ring.capacity() - sh.caps[0].ring.len() < 24_000 { std::thread::sleep(Duration::from_millis(5)); } sh.caps[0].ring.push(&x); }
        std::thread::sleep(Duration::from_millis(400));
        let t = r.take(); assert_eq!(t.len(), REPLAY_S * 96_000); assert_eq!(*t.last().unwrap(), (0.63 * 32767.0) as i16);
        stop.store(true, Relaxed); j.join().unwrap();
    }
}
