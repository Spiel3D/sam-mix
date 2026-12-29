//! VBAN : son par le réseau local (protocole ouvert de VB-Audio, UDP 6980). Compatible Voicemeeter.
use crate::backend::{fail, Feeder, Run};
use crate::shared::{Slot, State};
use std::collections::HashMap;
use std::net::{ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

pub const PORT: u16 = 6980;
const RATES: [u32; 21] = [6000, 12000, 24000, 48000, 96000, 192000, 384000, 8000, 16000, 32000, 64000, 128000, 256000, 512000, 11025, 22050, 44100, 88200, 176400, 352800, 705600];

pub struct Packet { pub stream: String, pub rate: u32, pub audio: Vec<f32> }

pub fn encode(stream: &str, counter: u32, stereo: &[f32], out: &mut Vec<u8>) {
    out.clear();
    out.extend_from_slice(b"VBAN");
    out.extend_from_slice(&[3, (stereo.len() / 2 - 1) as u8, 1, 1]);
    let mut name = [0u8; 16];
    for (d, s) in name.iter_mut().zip(stream.bytes().filter(u8::is_ascii)) { *d = s; }
    out.extend_from_slice(&name);
    out.extend_from_slice(&counter.to_le_bytes());
    for v in stereo { out.extend_from_slice(&((v.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes()); }
}
pub fn decode(p: &[u8]) -> Option<Packet> {
    if p.len() < 28 || &p[..4] != b"VBAN" || p[4] >> 5 != 0 || p[7] & 0xf0 != 0 { return None; }
    let rate = *RATES.get((p[4] & 31) as usize)?;
    let (n, ch) = (p[5] as usize + 1, p[6] as usize + 1);
    let size = [1, 2, 3, 4, 4, 8].get((p[7] & 7) as usize).copied()?;
    let d = p.get(28..28 + n * ch * size)?;
    let f = |b: &[u8]| -> f32 {
        match p[7] & 7 {
            0 => (b[0] as f32 - 128.0) / 128.0,
            1 => i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0,
            2 => (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0,
            3 => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_648.0,
            4 => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            _ => f64::from_le_bytes(b.try_into().unwrap_or_default()) as f32,
        }
    };
    let mut audio = Vec::with_capacity(n * 2);
    crate::backend::to_stereo(d.chunks_exact(size).map(f), ch, 0, 1.0, &mut audio);
    let e = p[8..24].iter().position(|c| *c == 0).unwrap_or(16);
    Some(Packet { stream: String::from_utf8_lossy(&p[8..8 + e]).into_owned(), rate, audio })
}

type Subs = Mutex<HashMap<String, Sender<(u32, Vec<f32>)>>>;
static HUB: OnceLock<Subs> = OnceLock::new();
static ON: AtomicBool = AtomicBool::new(false);

fn hub() -> std::io::Result<&'static Subs> {
    let subs = HUB.get_or_init(Subs::default);
    if !ON.swap(true, Relaxed) {
        let s = UdpSocket::bind(("0.0.0.0", PORT)).inspect_err(|_| ON.store(false, Relaxed))?;
        std::thread::spawn(move || {
            let mut b = [0u8; 2048];
            loop {
                let Ok((n, _)) = s.recv_from(&mut b) else { std::thread::sleep(Duration::from_millis(5)); continue };
                if let Some(p) = decode(&b[..n]) { if let Some(tx) = subs.lock().unwrap_or_else(|e| e.into_inner()).get(&p.stream) { let _ = tx.send((p.rate, p.audio)); } }
            }
        });
    }
    Ok(subs)
}

pub fn receive(slot: &Slot, stream: &str, margin: usize, stop: &AtomicBool) -> Run {
    if stream.is_empty() { return fail(State::Missing, "Indique le nom du flux"); }
    let subs = match hub() { Ok(s) => s, Err(_) => return fail(State::Error, "Le port 6980 est déjà pris (Voicemeeter ouvert ?)") };
    let (tx, rx) = channel();
    subs.lock().unwrap_or_else(|e| e.into_inner()).insert(stream.into(), tx);
    slot.set(State::Waiting, "En attente du flux");
    let mut feed: Option<(u32, Feeder)> = None;
    let mut quiet = 0;
    while !stop.load(Relaxed) {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok((rate, mut x)) => {
                while let Ok((r, more)) = rx.try_recv() { if r == rate { x.extend(more) } }
                if feed.as_ref().is_none_or(|f| f.0 != rate) { feed = Some((rate, Feeder::new(slot, rate as f64, margin + 960))); }
                if quiet != 0 || slot.get().0 != State::Running as u8 { slot.set(State::Running, ""); }
                quiet = 0;
                if let Some(f) = &mut feed { f.1.push(&x); }
            }
            Err(RecvTimeoutError::Timeout) => { if let Some(f) = &mut feed { f.1.idle(); } quiet += 1; if quiet == 40 { slot.set(State::Waiting, "En attente du flux"); } }
            Err(_) => return fail(State::Error, "Ce flux est déjà utilisé par une autre tranche"),
        }
    }
    subs.lock().unwrap_or_else(|e| e.into_inner()).remove(stream);
    Ok(())
}

pub fn send(slot: &Slot, host: &str, stream: &str, stop: &AtomicBool) -> Run {
    let target = if host.contains(':') { host.to_string() } else { format!("{host}:{PORT}") };
    let Some(addr) = target.to_socket_addrs().ok().and_then(|mut a| a.find(|a| a.is_ipv4())) else { return fail(State::Missing, "Adresse introuvable") };
    let s = match UdpSocket::bind("0.0.0.0:0") { Ok(s) => s, Err(e) => return fail(State::Error, e.to_string()) };
    slot.ring.clear();
    slot.set(State::Running, "");
    let (mut n, mut io, mut pk) = (0u32, [0.0f32; 480], Vec::new());
    while !stop.load(Relaxed) {
        std::thread::sleep(Duration::from_millis(2));
        if slot.ring.len() > 9600 { slot.ring.clear(); }
        while slot.ring.len() >= 240 {
            slot.ring.pop(&mut io);
            encode(stream, n, &io, &mut pk);
            n = n.wrapping_add(1);
            if s.send_to(&pk, addr).is_err() { return fail(State::Error, "Réseau indisponible"); }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip_and_garbage() {
        let x: Vec<f32> = (0..480).map(|i| (i as f32 / 77.0).sin()).collect();
        let mut p = vec![];
        encode("Studio", 9, &x, &mut p);
        assert_eq!(p.len(), 28 + 960);
        let d = decode(&p).unwrap();
        assert_eq!((d.stream.as_str(), d.rate), ("Studio", 48000));
        assert!(d.audio.iter().zip(&x).all(|(a, b)| (a - b).abs() < 1e-3));
        for n in 0..p.len() { let _ = decode(&p[..n]); }
        for v in 0..=255u8 { for i in 4..8 { let mut q = p.clone(); q[i] = v; let _ = decode(&q); } }
    }
}
