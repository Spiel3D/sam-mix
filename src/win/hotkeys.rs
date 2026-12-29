//! Raccourcis globaux. On regarde l'état des touches 100 fois par seconde au lieu d'installer un crochet clavier :
//! les touches restent utilisables dans les jeux et le relâchement est détecté (appuyer pour parler).
use crate::app::App;
use std::collections::HashSet;
use std::sync::{atomic::Ordering::Relaxed, Arc};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, MapVirtualKeyW, MAPVK_VSC_TO_VK_EX};

/// Code physique (norme des navigateurs) -> touche Windows, selon la disposition du clavier (AZERTY compris).
fn vk(code: &str) -> Option<i32> {
    let sc = |s: u32| { let v = unsafe { MapVirtualKeyW(s, MAPVK_VSC_TO_VK_EX) }; (v != 0).then_some(v as i32) };
    if let Some(l) = code.strip_prefix("Key") { const R: &str = "QWERTYUIOP..ASDFGHJKL.....ZXCVBNM"; let i = R.find(l)?; return sc(if i < 12 { 0x10 + i as u32 } else { 0x1E + i as u32 - 12 }); }
    if let Some(d) = code.strip_prefix("Digit") { let d: u32 = d.parse().ok()?; return sc(if d == 0 { 0x0B } else { d + 1 }); }
    if let Some(n) = code.strip_prefix("Numpad") {
        if let Ok(d) = n.parse::<i32>() { return Some(0x60 + d); }
        return Some(match n { "Multiply" => 0x6A, "Add" => 0x6B, "Subtract" => 0x6D, "Decimal" => 0x6E, "Divide" => 0x6F, "Enter" => 0x0D, _ => return None });
    }
    if let Some(n) = code.strip_prefix('F').and_then(|n| n.parse::<i32>().ok()) { return (1..=24).contains(&n).then_some(0x6F + n); }
    Some(match code {
        "ControlLeft" => 0xA2, "ControlRight" => 0xA3, "ShiftLeft" => 0xA0, "ShiftRight" => 0xA1, "AltLeft" => 0xA4, "AltRight" => 0xA5, "MetaLeft" => 0x5B, "MetaRight" => 0x5C,
        "Space" => 0x20, "Tab" => 9, "CapsLock" => 0x14, "Escape" => 0x1B, "Backspace" => 8, "Enter" => 0x0D, "Insert" => 0x2D, "Delete" => 0x2E, "Home" => 0x24, "End" => 0x23, "PageUp" => 0x21, "PageDown" => 0x22,
        "ArrowUp" => 0x26, "ArrowDown" => 0x28, "ArrowLeft" => 0x25, "ArrowRight" => 0x27, "Pause" => 0x13, "ScrollLock" => 0x91, "PrintScreen" => 0x2C, "ContextMenu" => 0x5D,
        "MediaPlayPause" => 0xB3, "MediaTrackNext" => 0xB0, "MediaTrackPrevious" => 0xB1, "MediaStop" => 0xB2, "AudioVolumeUp" => 0xAF, "AudioVolumeDown" => 0xAE, "AudioVolumeMute" => 0xAD,
        "Mouse3" => 4, "Mouse4" => 5, "Mouse5" => 6,
        "Backquote" => return sc(0x29), "Minus" => return sc(0x0C), "Equal" => return sc(0x0D), "BracketLeft" => return sc(0x1A), "BracketRight" => return sc(0x1B), "Semicolon" => return sc(0x27), "Quote" => return sc(0x28), "Backslash" => return sc(0x2B), "Comma" => return sc(0x33), "Period" => return sc(0x34), "Slash" => return sc(0x35), "IntlBackslash" => return sc(0x56),
        _ => return None,
    })
}
const MODS: [i32; 8] = [0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0x5B, 0x5C];

pub fn run(app: Arc<App>) {
    let mut held: HashSet<String> = HashSet::new();
    let mut n = 0u32;
    let mut keys: Vec<(crate::config::Hotkey, Vec<i32>)> = vec![];
    while !app.stopping.load(Relaxed) {
        if n % 25 == 0 || keys.is_empty() { keys = app.hotkeys().into_iter().filter_map(|h| { let v: Option<Vec<i32>> = h.keys.iter().map(|k| vk(k)).collect(); v.filter(|v| !v.is_empty()).map(|v| (h, v)) }).collect(); held.retain(|id| keys.iter().any(|k| k.0.id == *id)); }
        n = n.wrapping_add(1);
        let down = |k: i32| unsafe { GetAsyncKeyState(k) } < 0;
        for (h, v) in &keys {
            let talk = h.action == "talk" || h.action == "hush";
            // Ctrl+M ne doit pas déclencher un raccourci « M » seul ; « appuyer pour parler » marche en courant dans un jeu.
            let on = v.iter().all(|k| down(*k)) && (talk || MODS.iter().all(|m| v.contains(m) || !down(*m)));
            let was = held.contains(&h.id);
            if on && !was { held.insert(h.id.clone()); app.trigger(h, true); }
            if was && !v.iter().all(|k| down(*k)) { held.remove(&h.id); app.trigger(h, false); }
        }
        std::thread::sleep(std::time::Duration::from_millis(if keys.is_empty() { 60 } else { 10 }));
    }
}
#[cfg(test)]
mod tests { #[test] fn codes() { assert_eq!(super::vk("F13"), Some(0x7C)); assert_eq!(super::vk("Numpad0"), Some(0x60)); assert!(super::vk("KeyM").is_some()); assert!(super::vk("KeyZ").is_some()); assert_eq!(super::vk("Bidon"), None); } }
