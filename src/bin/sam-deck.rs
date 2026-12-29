//! Plugin Stream Deck : petit relais entre le logiciel Elgato et Sam Mix. Lancé par Stream Deck.
//! Peut aussi servir en ligne de commande : sam-deck.exe --play "Nom du son"
#![cfg_attr(windows, windows_subsystem = "windows")]
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};
use tungstenite::{protocol::{Role, WebSocket}, Error, Message};

type Ws = WebSocket<TcpStream>;

fn connect(port: u16, path: &str) -> Option<Ws> {
    let mut s = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(800)).ok()?;
    s.set_nodelay(true).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    write!(s, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n").ok()?;
    let (mut h, mut b) = (Vec::new(), [0u8; 1]);
    while !h.ends_with(b"\r\n\r\n") { if h.len() > 8192 || s.read(&mut b).ok()? == 0 { return None; } h.push(b[0]); }
    if !h.starts_with(b"HTTP/1.1 101") { return None; }
    s.set_read_timeout(Some(Duration::from_millis(5))).ok()?;
    Some(WebSocket::from_raw_socket(s, Role::Client, None))
}
fn mixer() -> Option<Ws> {
    let dir = std::env::var_os("SAM_MIX_DIR").map(std::path::PathBuf::from).unwrap_or(std::path::PathBuf::from(std::env::var_os("APPDATA")?).join("Sam Mix"));
    let v: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("liaison.json")).ok()?).ok()?;
    let mut w = connect(v["port"].as_u64()? as u16, &format!("/ws?t={}", v["token"].as_str()?))?;
    tell(&mut w, json!({"c":"visible","v":false}));
    Some(w)
}
fn tell(w: &mut Ws, v: Value) -> bool { w.send(Message::text(v.to_string())).is_ok() }
/// Prochain message. `Err` : liaison coupée. `Ok(None)` : rien pour l'instant.
fn next(w: &mut Ws) -> Result<Option<Value>, ()> {
    match w.read() {
        Ok(Message::Text(t)) => Ok(serde_json::from_str(&t).ok()),
        Ok(Message::Close(_)) => Err(()),
        Ok(_) => Ok(None),
        Err(Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => Ok(None),
        Err(_) => Err(()),
    }
}

struct Key { action: String, set: Value, shown: (String, i32) }

/// Titre et état (0 = normal, 1 = actif) d'une touche.
fn look(k: &Key, cfg: &Value, playing: &[String], rec: bool) -> (String, i32) {
    let id = k.set["id"].as_str().unwrap_or("");
    let find = |l: &str| cfg[l].as_array().and_then(|a| a.iter().find(|e| e["id"] == id));
    let name = |v: Option<&Value>| v.and_then(|v| v["name"].as_str()).unwrap_or("").to_string();
    match k.action.rsplit('.').next().unwrap_or("") {
        "sound" => (name(find("sounds")), playing.iter().any(|p| p == id) as i32),
        "mute" => { let v = find("strips").or(find("buses")); (name(v), v.is_some_and(|v| v["mute"] == true) as i32) }
        "voice" => { let on = cfg["strips"].as_array().is_some_and(|a| a.iter().any(|s| s["voice"] == id && (k.set["strip"].as_str().unwrap_or("").is_empty() || s["id"] == k.set["strip"]))); (if id.is_empty() { "Voix".into() } else { k.set["name"].as_str().unwrap_or("").into() }, (on && !id.is_empty()) as i32) }
        "volume" => {
            let to = k.set["to"].as_str().unwrap_or("");
            let c = find("strips").or(find("buses"));
            let v = if to.is_empty() { c.and_then(|c| c["fader"].as_f64()) } else { c.and_then(|c| c["sends"][to]["gain"].as_f64()) };
            let sign = match k.set["mode"].as_str() { Some("down") => "−", Some("set") => "=", _ => "+" };
            let db = v.map_or("?".into(), |v| if v <= -60.0 { "coupé".into() } else { format!("{:.0} dB", v + 0.0).replace("-0 dB", "0 dB").replace('-', "−") });
            (if id.is_empty() { "Volume".into() } else { format!("{sign} {}\n{db}", k.set["name"].as_str().unwrap_or("")) }, 0)
        }
        "load" => (k.set["name"].as_str().unwrap_or("").into(), 0),
        "record" => ("Enreg.".into(), rec as i32),
        _ => ("Stop".into(), 0),
    }
}

/// Commande de volume d'une touche. Pas de 2 dB si rien n'est précisé.
fn vol(s: &Value) -> Value {
    let n = s["step"].as_f64().or(s["step"].as_str().and_then(|v| v.replace(',', ".").parse().ok()));
    let mut c = json!({"c":"volume","id":s["id"],"to":s["to"]});
    match s["mode"].as_str() { Some("set") => c["set"] = json!(n.unwrap_or(0.0)), Some("down") => c["step"] = json!(-n.unwrap_or(2.0).abs()), _ => c["step"] = json!(n.unwrap_or(2.0).abs()) }
    c
}
fn plugin(port: u16, uuid: &str, event: &str) {
    let Some(mut deck) = connect(port, "/") else { return };
    tell(&mut deck, json!({"event":event,"uuid":uuid}));
    let mut keys: HashMap<String, Key> = HashMap::new();
    let (mut mix, mut cfg, mut saves, mut base) = (None::<Ws>, Value::Null, Value::Null, Value::Null);
    let (mut playing, mut rec) = (Vec::<String>::new(), false);
    let mut retry = Instant::now() - Duration::from_secs(9);
    let mut inspector: Option<(String, String)> = None;
    let mut held: HashMap<String, Instant> = HashMap::new();
    loop {
        if mix.is_none() && retry.elapsed() > Duration::from_secs(2) { retry = Instant::now(); mix = mixer(); }
        let mut changed = false;
        loop {
            let m = match next(&mut deck) { Ok(Some(m)) => m, Ok(None) => break, Err(()) => return };
            let ctx = m["context"].as_str().unwrap_or("").to_string();
            let act = m["action"].as_str().unwrap_or("").to_string();
            match m["event"].as_str().unwrap_or("") {
                "willAppear" | "didReceiveSettings" => { keys.insert(ctx, Key { action: act, set: m["payload"]["settings"].clone(), shown: (String::new(), -1) }); changed = true; }
                "willDisappear" => { keys.remove(&ctx); held.remove(&ctx); }
                e @ ("keyDown" | "keyUp") => {
                    let down = e == "keyDown";
                    let id = m["payload"]["settings"]["id"].as_str().unwrap_or("").to_string();
                    let kind = act.rsplit('.').next().unwrap_or("");
                    let cmd = match (kind, down) {
                        ("sound", _) => json!({"c":"sound","id":id,"down":down}),
                        ("voice", _) if m["payload"]["settings"]["hold"] == true => json!({"c":"voice","id":id,"strip":m["payload"]["settings"]["strip"],"on":down}),
                        ("voice", true) => json!({"c":"voice","id":id,"strip":m["payload"]["settings"]["strip"]}),
                        ("volume", true) => vol(&m["payload"]["settings"]),
                        ("volume", false) => { held.remove(&ctx); continue; }
                        ("stop", true) => json!({"c":"soundStop"}),
                        ("load", true) => json!({"c":"load","file":id}),
                        ("record", true) => json!({"c": if rec { "recStop" } else { "recStart" }}),
                        ("mute", true) => { let l = if cfg["buses"].as_array().is_some_and(|a| a.iter().any(|b| b["id"] == id.as_str())) { "buses" } else { "strips" }; let on = cfg[l].as_array().and_then(|a| a.iter().find(|e| e["id"] == id.as_str())).is_some_and(|e| e["mute"] == true); json!({"c":"set","p":[l, id, "mute"],"v":!on}) }
                        _ => continue,
                    };
                    let needs = matches!(kind, "sound" | "mute" | "load" | "voice" | "volume");
                    let ok = !(needs && id.is_empty()) && mix.as_mut().is_some_and(|w| tell(w, cmd));
                    if !ok { mix = if id.is_empty() && needs { mix } else { None }; if down { tell(&mut deck, json!({"event":"showAlert","context":ctx})); } }
                    if ok && kind == "volume" && m["payload"]["settings"]["mode"] != "set" { held.insert(ctx.clone(), Instant::now() + Duration::from_millis(400)); }
                    // Notre propre changement ne nous est pas renvoyé : on met l'affichage à jour nous-mêmes.
                    if ok && kind == "mute" { for l in ["strips", "buses"] { if let Some(e) = cfg[l].as_array_mut().and_then(|a| a.iter_mut().find(|e| e["id"] == id.as_str())) { e["mute"] = json!(e["mute"] != true); } } changed = true; }
                }
                "sendToPlugin" => { if let (Some(k), false) = (keys.get_mut(&ctx), m["payload"]["set"].is_null()) { k.set = m["payload"]["set"].clone(); } inspector = Some((ctx, act)); changed = true; }
                "propertyInspectorDidDisappear" => inspector = None,
                _ => {}
            }
        }
        // Touche de volume maintenue : on continue de monter ou de baisser.
        for (c, t) in &mut held { if Instant::now() >= *t { *t = Instant::now() + Duration::from_millis(110); if let (Some(k), Some(w)) = (keys.get(c), mix.as_mut()) { tell(w, vol(&k.set)); } } }
        let mut lost = false;
        if let Some(w) = &mut mix {
            loop {
                match next(w) {
                    Ok(Some(m)) => match m["t"].as_str().unwrap_or("") {
                        "state" => { cfg = m["cfg"].clone(); saves = m["saves"].clone(); base = m["voices"].clone(); rec = !m["rec"].is_null(); changed = true; }
                        "deck" => { playing = m["pl"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default(); changed = true; }
                        "patch" => {
                            // Suit le chemin modifié ; un élément de liste est désigné par son `id`.
                            let mut o = Some(&mut cfg);
                            for p in m["p"].as_array().into_iter().flatten() { o = o.and_then(|v| match v { Value::Array(a) => a.iter_mut().find(|e| e["id"] == *p), Value::Object(x) => p.as_str().and_then(|k| x.get_mut(k)), _ => None }); }
                            if let Some(v) = o { *v = m["v"].clone(); changed = true; }
                        }
                        _ => {}
                    },
                    Ok(None) => break,
                    Err(()) => { lost = true; break; }
                }
            }
        }
        if lost { mix = None; cfg = Value::Null; playing.clear(); rec = false; changed = true; }
        if changed {
            for (ctx, k) in &mut keys {
                let (t, s) = look(k, &cfg, &playing, rec);
                if t != k.shown.0 && !cfg.is_null() { tell(&mut deck, json!({"event":"setTitle","context":ctx,"payload":{"title":if t.contains('\n') { t.clone() } else { wrap(&t) },"target":0}})); }
                if s != k.shown.1 && !matches!(k.action.rsplit('.').next(), Some("load" | "stop" | "volume")) { tell(&mut deck, json!({"event":"setState","context":ctx,"payload":{"state":s}})); }
                k.shown = (t, s);
            }
            if let Some((ctx, act)) = &inspector {
                let pick = |l: &str| cfg[l].as_array().map(|a| a.iter().map(|e| json!({"id":e["id"],"name":e["name"],"group":e["group"]})).collect::<Vec<_>>()).unwrap_or_default();
                let items = match act.rsplit('.').next().unwrap_or("") {
                    "sound" => pick("sounds"),
                    "voice" => { let mut v = pick("voices"); v.extend(base.as_array().map(|a| a.iter().map(|e| json!({"id":e["id"],"name":e["name"],"group":"Voix toutes prêtes"})).collect::<Vec<_>>()).unwrap_or_default()); v }
                    "volume" => {
                        let tag = |v: Vec<Value>, g: &str| v.into_iter().map(|mut e| { e["group"] = json!(g); e }).collect::<Vec<_>>();
                        let mut v = tag(pick("strips"), "Entrées"); v.extend(tag(pick("buses"), "Sorties"));
                        for s in cfg["strips"].as_array().into_iter().flatten() { for b in cfg["buses"].as_array().into_iter().flatten() { if s["sends"][b["id"].as_str().unwrap_or("")]["on"] == true { v.push(json!({"id":s["id"],"to":b["id"],"name":format!("{} → {}", s["name"].as_str().unwrap_or(""), b["name"].as_str().unwrap_or("")),"group":"Une seule flèche"})); } } }
                        v
                    }
                    "mute" => { let mut v = pick("strips"); v.extend(pick("buses")); v }
                    "load" => saves.as_array().map(|a| a.iter().filter(|e| e["auto"] != true).map(|e| json!({"id":e["file"],"name":e["name"]})).collect()).unwrap_or_default(),
                    _ => vec![],
                };
                tell(&mut deck, json!({"event":"sendToPropertyInspector","context":ctx,"action":act,"payload":{"online":!cfg.is_null(),"items":items,"strips":pick("strips")}}));
            }
        }
        if mix.is_none() { std::thread::sleep(Duration::from_millis(5)); }
    }
}
/// Coupe un nom long en lignes de 9 caractères environ, lisibles sur une touche.
fn wrap(s: &str) -> String {
    let mut out: Vec<String> = vec![];
    for w in s.split_whitespace() { match out.last_mut() { Some(l) if l.chars().count() + w.chars().count() < 10 => { l.push(' '); l.push_str(w); } _ => out.push(w.into()) } }
    out.truncate(3);
    out.join("\n")
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let get = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    if let (Some(p), Some(u), Some(e)) = (get("-port").and_then(|p| p.parse().ok()), get("-pluginUUID"), get("-registerEvent")) { return plugin(p, &u, &e); }
    let Some(mut w) = mixer() else { std::process::exit(1) };
    if a.iter().any(|x| x == "--stop") { tell(&mut w, json!({"c":"soundStop"})); }
    if let Some(n) = get("--play") {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(2) {
            let Ok(m) = next(&mut w) else { std::process::exit(1) };
            let Some(m) = m.filter(|m| m["t"] == "state") else { continue };
            let id = m["cfg"]["sounds"].as_array().and_then(|a| a.iter().find(|s| s["name"].as_str().is_some_and(|x| x.to_lowercase() == n.to_lowercase()))).map(|s| s["id"].clone());
            let Some(id) = id else { std::process::exit(2) };
            tell(&mut w, json!({"c":"sound","id":id,"down":true}));
            break;
        }
    }
    let _ = w.close(None);
    let _ = w.flush();
    std::thread::sleep(Duration::from_millis(150));
}
