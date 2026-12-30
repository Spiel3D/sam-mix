//! Faux périphériques, uniquement pour développer et tester l'interface hors de Windows.
use crate::backend::*;
use crate::engine::Engine;
use crate::shared::{Shared, Slot, State};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub fn devices() -> Vec<DeviceInfo> {
    let d = |id: &str, name: &str, output, default| DeviceInfo { id: id.into(), name: name.into(), output, default, kind: if output { sort_output(name, if id.starts_with("bt") { "BTHENUM" } else { "" }, 0).into() } else { String::new() } };
    let mut v = vec![
        d("o1", "Casque (HyperX Cloud II)", true, true), d("o2", "Haut-parleurs (Realtek High Definition Audio)", true, false),
        d("o3", "CABLE Input (VB-Audio Virtual Cable)", true, false), d("o4", "Hi-Fi Cable Input (VB-Audio Hi-Fi Cable)", true, false),
        d("i1", "Microphone (Blue Yeti)", false, true), d("i2", "CABLE Output (VB-Audio Virtual Cable)", false, false), d("i3", "Hi-Fi Cable Output (VB-Audio Hi-Fi Cable)", false, false),
    ];
    // Essais : SAM_MIX_BT pointe vers un fichier texte, une enceinte Bluetooth connectée par ligne.
    if let Ok(p) = std::env::var("SAM_MIX_BT") { for (i, l) in std::fs::read_to_string(p).unwrap_or_default().lines().filter(|l| !l.is_empty()).enumerate() { v.push(d(&format!("bt{i}"), l, true, false)); } }
    if let Some(k) = DEFAULT.lock().unwrap().clone().filter(|k| v.iter().any(|d| d.id == *k)) { for d in v.iter_mut().filter(|d| d.output) { d.default = d.id == k; } }
    v
}
static DEFAULT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
pub fn set_default(id: &str) -> Result<(), String> { *DEFAULT.lock().unwrap() = Some(id.into()); Ok(()) }
pub fn paired() -> Vec<DeviceInfo> { if std::env::var_os("SAM_MIX_BT").is_none() { return vec![]; } vec![DeviceInfo { id: "btx".into(), name: "Écouteurs (Galaxy Buds)".into(), output: true, default: false, kind: "bluetooth".into() }] }
pub fn bt_link(_: &str, _: bool) -> Result<(), String> { Ok(()) }
pub fn run_out_group(slot: &Slot, rules: &std::sync::Mutex<Arc<crate::apps::Rules>>, _: &str, t: Timing, stop: &AtomicBool) -> Run {
    fan_out(slot, stop, || { let r = rules.lock().unwrap_or_else(|e| e.into_inner()).clone(); devices().into_iter().filter(|d| d.kind == "bluetooth" && !r.outs.contains(&d.id)).map(|d| (d.id, d.name)).collect() }, |q, id, name, end| run_output(q, id, name, t, end))
}
pub fn apps() -> Vec<AppInfo> { ["Discord", "Spotify", "chrome", "cod"].iter().map(|n| AppInfo { exe: format!("{n}.exe"), name: n.to_string(), kind: crate::apps::guess(&format!("{n}.exe"), "").into() }).collect() }
pub fn run_group(slot: &Slot, rules: &std::sync::Mutex<Arc<crate::apps::Rules>>, kind: &str, t: Timing, stop: &AtomicBool) -> Run {
    while !stop.load(Relaxed) {
        let r = rules.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let l: Vec<String> = apps().into_iter().filter(|a| crate::apps::belongs(&r, kind, &a.exe, "")).map(|a| a.exe).collect();
        if l.is_empty() { slot.set(State::Waiting, if kind == crate::apps::PC { "Rien d'autre ne joue" } else { "Aucune appli de ce type" }); nap(stop, 500); continue; }
        std::thread::scope(|s| { for (e, q) in l.iter().zip(&slot.subs) { s.spawn(|| run_input(q, &InSpec::App { exe: e.clone() }, t, stop)); } slot.set(State::Running, &l.join(", ")); });
    }
    Ok(())
}
pub fn route_app(_: &str, _: Option<&str>) -> Option<bool> { Some(true) }
pub fn install_deck() -> Result<(), String> { Err("Disponible seulement sous Windows".into()) }
pub fn set_autostart(_: bool) {}

pub fn run_input(slot: &Slot, spec: &InSpec, t: Timing, stop: &AtomicBool) -> Run {
    let seed0 = match spec { InSpec::Device { id, .. } if id == "absent" => return fail(State::Missing, "Périphérique débranché"), InSpec::App { exe } => exe.len() as u32 * 77, _ => 5 };
    slot.set(State::Running, "");
    let mut f = Feeder::new(slot, 48000.0, t.margin);
    let (mut seed, mut lp, mut n) = (seed0, 0.0f32, 0u64);
    let t0 = Instant::now();
    // Essais : SAM_MIX_MIC pointe vers un fichier texte qui contient le nom d'un son brut (f32, mono, 48 kHz) à jouer dans le micro.
    let (pick, mut raw, mut name, mut at) = (std::env::var("SAM_MIX_MIC").ok().filter(|_| matches!(spec, InSpec::Device { .. })), Vec::<f32>::new(), String::new(), 0usize);
    while !stop.load(Relaxed) {
        if let Some(p) = &pick { if n % 4800 == 0 { let w = std::fs::read_to_string(p).unwrap_or_default().trim().to_string(); if w != name { raw = std::fs::read(&w).unwrap_or_default().chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect(); name = w; at = 0; } } }
        let mut b = Vec::with_capacity(960);
        for _ in 0..480 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let w = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
            let s = n as f32 / 48000.0;
            let env = ((s * (1.3 + seed0 as f32 * 0.003)).sin() * (s * 0.37).cos()).abs().powi(2);
            lp += (w - lp) * 0.12;
            let v = (lp * 0.9 + (s * 6.283 * 180.0).sin() * 0.12 + w * 0.02) * env;
            if !raw.is_empty() { let v = raw[at % raw.len()]; at += 1; n += 1; b.push(v); b.push(v); continue; }
            b.push(v); b.push(v * 0.8);
            n += 1;
        }
        f.push(&b);
        let due = Duration::from_micros(n * 1_000_000 / 48000);
        if let Some(d) = due.checked_sub(t0.elapsed()) { std::thread::sleep(d); }
    }
    Ok(())
}
pub fn run_output(slot: &Slot, _: &str, _: &str, t: Timing, stop: &AtomicBool) -> Run {
    slot.set(State::Running, ""); slot.flowing.store(true, Relaxed);
    let mut p = Puller::new(slot, 48000.0, t.margin);
    let mut b = [0.0f32; 960];
    let t0 = Instant::now(); let mut n = 0u64;
    while !stop.load(Relaxed) { p.pull(&mut b); n += 10; if let Some(d) = Duration::from_millis(n).checked_sub(t0.elapsed()) { std::thread::sleep(d); } }
    Ok(())
}
pub fn dsp_loop(sh: Arc<Shared>) {
    let mut e = Engine::new(sh.clone());
    let t0 = Instant::now(); let mut n = 0u64;
    while !sh.stop.load(Relaxed) {
        while t0.elapsed().as_micros() as u64 >= n * 2500 { let a = Instant::now(); e.process(); sh.load.put(a.elapsed().as_secs_f32() / 0.0025); n += 1; }
        std::thread::sleep(Duration::from_micros(700));
    }
}
