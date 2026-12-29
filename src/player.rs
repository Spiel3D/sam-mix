//! Lecteur de fichiers audio (MP3, WAV, FLAC, AAC/M4A, OGG).
use crate::backend::{fail, nap, Run};
use crate::dsp::resample::Resampler;
use crate::shared::{Slot, State, Transport};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use symphonia::core::{audio::SampleBuffer, codecs::{Decoder, DecoderOptions, CODEC_TYPE_NULL}, errors::Error, formats::{FormatOptions, FormatReader, SeekMode, SeekTo}, io::MediaSourceStream, meta::MetadataOptions, probe::Hint, units::Time};

/// Un film en 5.1 additionne beaucoup de canaux : 3 dB de marge évitent la saturation.
const FILE: f32 = std::f32::consts::FRAC_1_SQRT_2;
struct Open { fmt: Box<dyn FormatReader>, dec: Box<dyn Decoder>, track: u32, len_ms: u32, rate: u32 }
fn open(path: &str) -> Result<Open, String> {
    let f = std::fs::File::open(path).map_err(|_| "Fichier introuvable".to_string())?;
    let mut hint = Hint::new();
    if let Some(e) = std::path::Path::new(path).extension().and_then(|e| e.to_str()) { hint.with_extension(e); }
    let p = symphonia::default::get_probe().format(&hint, MediaSourceStream::new(Box::new(f), Default::default()), &FormatOptions { enable_gapless: true, ..Default::default() }, &MetadataOptions::default()).map_err(|_| "Format audio non reconnu".to_string())?;
    let t = p.format.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL && t.codec_params.sample_rate.is_some()).ok_or("Aucune piste audio")?;
    let rate = t.codec_params.sample_rate.unwrap_or(48000);
    let len_ms = t.codec_params.n_frames.map_or(0, |n| (n * 1000 / rate as u64) as u32);
    let dec = symphonia::default::get_codecs().make(&t.codec_params, &DecoderOptions::default()).map_err(|_| "Codec non pris en charge".to_string())?;
    let track = t.id;
    Ok(Open { fmt: p.format, dec, track, len_ms, rate })
}

/// Décode un fichier entier en 48 kHz stéréo 16 bits (10 minutes au plus).
pub fn decode(path: &str) -> Result<Vec<i16>, String> {
    let mut o = open(path)?;
    let mut rs = Resampler::new(o.rate as f64, crate::RATE);
    let mut out = vec![0.0f32; 16384];
    let (mut st, mut pcm) = (Vec::new(), Vec::with_capacity(o.len_ms as usize * 96 + 4096));
    let mut take = |rs: &mut Resampler, x: &[f32], pcm: &mut Vec<i16>| { rs.push(x); loop { let n = rs.produce(&mut out); if n == 0 { break; } pcm.extend(out[..n * 2].iter().map(|v| (v.clamp(-1.0, 1.0) * 32767.0) as i16)); } };
    while let Ok(pk) = o.fmt.next_packet() {
        if pk.track_id() != o.track { continue; }
        let Ok(b) = o.dec.decode(&pk) else { continue };
        let spec = *b.spec();
        let mut sb = SampleBuffer::<f32>::new(b.capacity() as u64, spec);
        sb.copy_interleaved_ref(b);
        st.clear();
        crate::backend::to_stereo(sb.samples().iter().copied(), spec.channels.count().max(1), spec.channels.bits(), FILE, &mut st);
        take(&mut rs, &st, &mut pcm);
        if pcm.len() > 48000 * 2 * 600 { break; }
    }
    take(&mut rs, &[0.0; 96], &mut pcm);
    if pcm.is_empty() { Err("Aucun son lisible dans ce fichier".into()) } else { pcm.shrink_to_fit(); Ok(pcm) }
}

pub fn run(slot: &Slot, tr: &Transport, path: &str, looped: bool, stop: &AtomicBool) -> Run {
    if path.is_empty() { return fail(State::Missing, "Aucun fichier choisi"); }
    let mut o = match open(path) { Ok(o) => o, Err(e) => return fail(State::Missing, e) };
    slot.set(State::Running, "");
    tr.len.store(o.len_ms, Relaxed);
    tr.pos.store(0, Relaxed);
    let mut rs = Resampler::new(o.rate as f64, crate::RATE);
    let mut out = vec![0.0f32; 16384];
    let mut st = Vec::new();
    while !stop.load(Relaxed) {
        let s = tr.seek.swap(-1, Relaxed);
        if s >= 0 {
            let ok = s > 0 && o.fmt.seek(SeekMode::Accurate, SeekTo::Time { time: Time::from(s as f64 / 1000.0), track_id: Some(o.track) }).is_ok();
            if ok { o.dec.reset(); tr.pos.store(s as u32, Relaxed); }
            else { o = match open(path) { Ok(o) => o, Err(e) => return fail(State::Missing, e) }; tr.pos.store(0, Relaxed); }
        }
        if !tr.playing.load(Relaxed) { slot.flowing.store(false, Relaxed); std::thread::sleep(std::time::Duration::from_millis(8)); continue; }
        if slot.ring.len() > 4800 { slot.flowing.store(true, Relaxed); std::thread::sleep(std::time::Duration::from_millis(5)); continue; }
        let pk = match o.fmt.next_packet() {
            Ok(p) => p,
            Err(Error::ResetRequired) => { o.dec.reset(); continue; }
            Err(_) => {
                if !looped { tr.playing.store(false, Relaxed); slot.flowing.store(false, Relaxed); }
                tr.seek.store(0, Relaxed);
                continue;
            }
        };
        if pk.track_id() != o.track { continue; }
        match o.dec.decode(&pk) {
            Ok(b) => {
                let spec = *b.spec();
                let mut sb = SampleBuffer::<f32>::new(b.capacity() as u64, spec);
                sb.copy_interleaved_ref(b);
                st.clear();
                crate::backend::to_stereo(sb.samples().iter().copied(), spec.channels.count().max(1), spec.channels.bits(), FILE, &mut st);
                tr.pos.store((pk.ts() * 1000 / o.rate.max(1) as u64) as u32, Relaxed);
                rs.push(&st);
                loop {
                    let n = rs.produce(&mut out);
                    if n == 0 { break; }
                    let mut done = 0;
                    while done < n && !stop.load(Relaxed) {
                        done += slot.ring.push(&out[done * 2..n * 2]);
                        if done < n { std::thread::sleep(std::time::Duration::from_millis(5)); }
                    }
                }
            }
            Err(Error::DecodeError(_)) => {}
            Err(_) => { nap(stop, 100); return fail(State::Error, "Lecture interrompue"); }
        }
    }
    Ok(())
}
