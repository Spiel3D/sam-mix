//! Liaison entre la fenêtre et le moteur : petit serveur réservé à ce PC (127.0.0.1) et protégé par un jeton.
use crate::app::App;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::channel;
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tungstenite::{handshake::derive_accept_key, protocol::{Role, WebSocket}, Message};

const FILES: &[(&str, &str, &[u8])] = &[
    ("/", "text/html; charset=utf-8", include_bytes!("../ui/index.html")),
    ("/style.css", "text/css; charset=utf-8", include_bytes!("../ui/style.css")),
    ("/core.js", "text/javascript; charset=utf-8", include_bytes!("../ui/core.js")),
    ("/links.js", "text/javascript; charset=utf-8", include_bytes!("../ui/links.js")),
    ("/layout.js", "text/javascript; charset=utf-8", include_bytes!("../ui/layout.js")),
    ("/presets.js", "text/javascript; charset=utf-8", include_bytes!("../ui/presets.js")),
    ("/sounds.js", "text/javascript; charset=utf-8", include_bytes!("../ui/sounds.js")),
    ("/app.js", "text/javascript; charset=utf-8", include_bytes!("../ui/app.js")),
    ("/eq.js", "text/javascript; charset=utf-8", include_bytes!("../ui/eq.js")),
    ("/panels.js", "text/javascript; charset=utf-8", include_bytes!("../ui/panels.js")),
    ("/pages.js", "text/javascript; charset=utf-8", include_bytes!("../ui/pages.js")),
    ("/add.js", "text/javascript; charset=utf-8", include_bytes!("../ui/add.js")),
    ("/editor.js", "text/javascript; charset=utf-8", include_bytes!("../ui/editor.js")),
    ("/voix.js", "text/javascript; charset=utf-8", include_bytes!("../ui/voix.js")),
    ("/logo.svg", "image/svg+xml", include_bytes!("../ui/logo.svg")),
    ("/font.woff2", "font/woff2", include_bytes!("../ui/fonts/font.woff2")),
    ("/font-ext.woff2", "font/woff2", include_bytes!("../ui/fonts/font-ext.woff2")),
];
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self'; img-src 'self' data:; connect-src 'self' ws://127.0.0.1:*; base-uri 'none'; frame-ancestors 'none'";

pub fn token() -> String { let mut b = [0u8; 24]; getrandom::fill(&mut b).expect("hasard système"); b.iter().map(|x| format!("{x:02x}")).collect() }

pub type Ready = Arc<OnceLock<Arc<App>>>;
/// Ouvre le serveur avant même que le moteur soit prêt : la fenêtre peut charger l'interface pendant ce temps.
pub fn start(app: Ready, token: String) -> std::io::Result<u16> {
    let l = TcpListener::bind("127.0.0.1:0")?;
    let port = l.local_addr()?.port();
    std::thread::spawn(move || for c in l.incoming().flatten() { let (a, t) = (app.clone(), token.clone()); std::thread::spawn(move || { let _ = serve(c, &a, &t, port); }); });
    Ok(port)
}

fn serve(mut c: TcpStream, app: &Ready, token: &str, port: u16) -> std::io::Result<()> {
    c.set_read_timeout(Some(Duration::from_secs(5)))?;
    c.set_nodelay(true)?;
    let mut req = Vec::new();
    let mut b = [0u8; 2048];
    // Le navigateur n'envoie rien d'autre avant notre réponse : tout ce qui arrive ici est l'en-tête.
    while !req.ends_with(b"\r\n\r\n") { let n = c.read(&mut b)?; if req.len() > 16384 || n == 0 { return Ok(()); } req.extend_from_slice(&b[..n]); }
    let text = String::from_utf8_lossy(&req);
    let mut lines = text.lines();
    let mut first = lines.next().unwrap_or("").split(' ');
    let (method, target) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
    let head = |k: &str| text.lines().skip(1).find_map(|l| { let (a, v) = l.split_once(':')?; a.eq_ignore_ascii_case(k).then(|| v.trim()) }).unwrap_or("");
    let mut reply = |code: &str, ty: &str, body: &[u8]| -> std::io::Result<()> {
        write!(c, "HTTP/1.1 {code}\r\nContent-Type: {ty}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: {CSP}\r\nConnection: close\r\n\r\n", body.len())?;
        c.write_all(body)
    };
    // Un site web ne peut ni lire ni commander le mixeur : nom d'hôte, origine et jeton sont vérifiés.
    if head("host") != format!("127.0.0.1:{port}") || method != "GET" { return reply("403 Forbidden", "text/plain", b""); }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != "/ws" {
        return match FILES.iter().find(|f| f.0 == path) { Some(f) => reply("200 OK", f.1, f.2), None => reply("404 Not Found", "text/plain", b"") };
    }
    // Le plugin Stream Deck n'est pas une page web : il n'envoie pas d'origine, seulement le jeton.
    let origin = head("origin");
    if query != format!("t={token}") || !(origin.is_empty() || origin == format!("http://127.0.0.1:{port}")) { return reply("403 Forbidden", "text/plain", b""); }
    let t0 = std::time::Instant::now();
    let app = loop { if let Some(a) = app.get() { break a; } if t0.elapsed().as_secs() > 20 { return Ok(()); } std::thread::sleep(Duration::from_millis(2)); };
    let key = derive_accept_key(head("sec-websocket-key").as_bytes());
    write!(c, "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {key}\r\n\r\n")?;
    c.set_read_timeout(None)?;
    c.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut out = c.try_clone()?;
    let end = c.try_clone()?;
    let mut ws = WebSocket::from_raw_socket(c, Role::Server, None);
    let (tx, rx) = channel::<String>();
    let id = app.join(tx.clone());
    let _guard = Guard(app.clone(), id);
    // Un fil écrit, l'autre lit : chacun dort tant qu'il n'a rien à faire.
    std::thread::spawn(move || {
        let mut f = Vec::with_capacity(8192);
        for m in rx {
            f.clear(); f.push(0x81);
            match m.len() { n @ 0..=125 => f.push(n as u8), n @ 126..=65535 => { f.push(126); f.extend_from_slice(&(n as u16).to_be_bytes()); } n => { f.push(127); f.extend_from_slice(&(n as u64).to_be_bytes()); } }
            f.extend_from_slice(m.as_bytes());
            if out.write_all(&f).is_err() { break; }
        }
        let _ = end.shutdown(std::net::Shutdown::Both);
    });
    loop {
        match ws.read() {
            Ok(Message::Text(t)) => {
                let Ok(m) = serde_json::from_str::<Value>(&t) else { continue };
                // Les boîtes de dialogue et les gros calculs tournent à part pour ne pas figer l'interface.
                if matches!(m["c"].as_str(), Some("pickFile" | "addSounds" | "levelSounds" | "wave" | "sound" | "pickRecFolder" | "exportSave" | "importSave" | "recStop" | "listen" | "capStop" | "replay" | "exportAll" | "importAll" | "relinkSound" | "removeSound" | "restart" | "installDeck" | "scan" | "keepHome" | "probe" | "power" | "powerAll" | "btLink")) {
                    let (a, tx) = (app.clone(), tx.clone());
                    std::thread::spawn(move || if let Err(e) = a.command(id, &m) { let _ = tx.send(json!({"t":"toast","kind":"error","text":e}).to_string()); });
                } else if let Err(e) = app.command(id, &m) { let _ = tx.send(json!({"t":"toast","kind":"error","text":e}).to_string()); }
            }
            Ok(Message::Close(_)) | Err(_) => return Ok(()),
            Ok(_) => {}
        }
    }
}
struct Guard(Arc<App>, u64);
impl Drop for Guard { fn drop(&mut self) { self.0.leave(self.1); } }
