//! Enregistrement d'une sortie en WAV 24 bits. L'en-tête est mis à jour chaque seconde :
//! même après une coupure de courant, le fichier reste lisible.
use crate::shared::Shared;
use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Arc;

const MAX_DATA: u64 = 4_000_000_000 / 6 * 6;

pub struct Recorder { pub bus: String, pub path: PathBuf, stop: Arc<AtomicBool>, pub frames: Arc<AtomicU64>, failed: Arc<AtomicBool>, join: Option<std::thread::JoinHandle<()>> }

fn header(f: &mut BufWriter<File>, data: u64) -> std::io::Result<()> {
    let end = f.stream_position()?;
    f.seek(SeekFrom::Start(0))?;
    let d = data as u32;
    f.write_all(b"RIFF")?; f.write_all(&(36 + d).to_le_bytes())?; f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?; f.write_all(&1u16.to_le_bytes())?; f.write_all(&2u16.to_le_bytes())?;
    f.write_all(&48000u32.to_le_bytes())?; f.write_all(&(48000u32 * 6).to_le_bytes())?; f.write_all(&6u16.to_le_bytes())?; f.write_all(&24u16.to_le_bytes())?;
    f.write_all(b"data")?; f.write_all(&d.to_le_bytes())?;
    if end > 44 { f.seek(SeekFrom::Start(end))?; }
    f.flush()
}

fn free_name(dir: &Path, base: &str) -> PathBuf {
    (1..).map(|i| dir.join(if i == 1 { format!("{base}.wav") } else { format!("{base} ({i}).wav") })).find(|p| !p.exists()).unwrap()
}

impl Recorder {
    pub fn start(sh: Arc<Shared>, slot: usize, bus: &str, dir: &Path, base: &str) -> Result<Recorder, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("Dossier d'enregistrement inaccessible : {e}"))?;
        let path = free_name(dir, base);
        let mut f = BufWriter::with_capacity(1 << 18, File::create(&path).map_err(|e| format!("Impossible de créer le fichier : {e}"))?);
        header(&mut f, 0).map_err(|e| e.to_string())?;
        sh.rec.clear();
        sh.rec_lost.store(0, Relaxed);
        sh.rec_bus.store(slot as i32, Relaxed);
        let (stop, frames, failed) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU64::new(0)), Arc::new(AtomicBool::new(false)));
        let (s, fr, fa, dir, base) = (stop.clone(), frames.clone(), failed.clone(), dir.to_path_buf(), base.to_string());
        let join = std::thread::spawn(move || {
            let mut buf = vec![0.0f32; 8192];
            let mut bytes = Vec::with_capacity(8192 * 3);
            let (mut data, mut since) = (0u64, 0u64);
            let mut go = || -> std::io::Result<()> {
                loop {
                    let last = s.load(Relaxed);
                    let n = sh.rec.pop(&mut buf);
                    if n == 0 { if last { return header(&mut f, data); } std::thread::sleep(std::time::Duration::from_millis(20)); continue; }
                    bytes.clear();
                    for v in &buf[..n * 2] { bytes.extend_from_slice(&((v.clamp(-1.0, 1.0) * 8_388_607.0).round() as i32).to_le_bytes()[..3]); }
                    f.write_all(&bytes)?;
                    data += bytes.len() as u64; since += n as u64; fr.fetch_add(n as u64, Relaxed);
                    if since >= 48000 { since = 0; header(&mut f, data)?; }
                    if data >= MAX_DATA { header(&mut f, data)?; f = BufWriter::with_capacity(1 << 18, File::create(free_name(&dir, &base))?); header(&mut f, 0)?; data = 0; }
                }
            };
            if go().is_err() { fa.store(true, Relaxed); }
        });
        Ok(Recorder { bus: bus.into(), path, stop, frames, failed, join: Some(join) })
    }
    pub fn failed(&self) -> bool { self.failed.load(Relaxed) }
    pub fn finish(mut self, sh: &Shared) -> PathBuf {
        sh.rec_bus.store(-1, Relaxed);
        std::thread::sleep(std::time::Duration::from_millis(10));
        self.stop.store(true, Relaxed);
        if let Some(j) = self.join.take() { let _ = j.join(); }
        self.path.clone()
    }
}
