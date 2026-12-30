//! Télés et enceintes du réseau (UPnP / DLNA) : recherche, puis envoi du son en direct.
//! L'appareil vient chercher le son chez nous. Il n'est contacté que si la sortie est allumée, et rendu dès qu'elle ne sert plus.
use crate::backend::{nap, Fail, Run};
use crate::shared::{Slot, State};
use serde::Serialize;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq, Debug, Default, Serialize)]
pub struct Found { pub id: String, pub name: String, pub model: String, pub url: String, /** tv ou speaker */ pub kind: &'static str }

// ---- petits outils HTTP et XML ----------------------------------------------------------------

fn split(url: &str) -> Option<(String, String)> { let r = url.strip_prefix("http://")?; let i = r.find('/').unwrap_or(r.len()); Some((r[..i].to_string(), if i < r.len() { r[i..].to_string() } else { "/".into() })) }
fn address(host: &str) -> Option<SocketAddr> { (if host.contains(':') { host.to_string() } else { format!("{host}:80") }).to_socket_addrs().ok()?.find(|a| a.is_ipv4()) }
fn http(method: &str, url: &str, head: &str, body: &str, wait: Duration) -> Result<(u16, String), String> {
    let (host, path) = split(url).ok_or("adresse invalide")?;
    let mut c = TcpStream::connect_timeout(&address(&host).ok_or("adresse invalide")?, wait).map_err(|e| e.to_string())?;
    let _ = c.set_read_timeout(Some(wait)); let _ = c.set_write_timeout(Some(wait));
    c.write_all(format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nUser-Agent: Windows/10 UPnP/1.0 SamMix/1\r\n{head}Content-Length: {}\r\n\r\n{body}", body.len()).as_bytes()).map_err(|e| e.to_string())?;
    let mut r = BufReader::new(c); let (mut code, mut len, mut chunked, mut first) = (0, None, false, true);
    loop {
        let mut l = String::new(); if r.by_ref().take(8192).read_line(&mut l).map_err(|e| e.to_string())? == 0 { break; }
        let l = l.trim_end(); if l.is_empty() { break; }
        if first { code = l.split(' ').nth(1).and_then(|c| c.parse().ok()).unwrap_or(0); first = false; continue; }
        if let Some((k, v)) = l.split_once(':') { let v = v.trim(); match k.to_ascii_lowercase().as_str() { "content-length" => len = v.parse::<u64>().ok(), "transfer-encoding" => chunked = v.eq_ignore_ascii_case("chunked"), _ => {} } }
    }
    const MAX: u64 = 1 << 20; let mut b = vec![];
    if chunked {
        loop {
            let mut l = String::new(); if r.by_ref().take(64).read_line(&mut l).unwrap_or(0) == 0 { break; }
            let n = u64::from_str_radix(l.trim().split(';').next().unwrap_or("0"), 16).unwrap_or(0); if n == 0 || b.len() as u64 + n > MAX { break; }
            let _ = r.by_ref().take(n).read_to_end(&mut b); let mut end = String::new(); let _ = r.by_ref().take(4).read_line(&mut end);
        }
    } else { let _ = r.take(len.unwrap_or(MAX).min(MAX)).read_to_end(&mut b); }
    Ok((code, String::from_utf8_lossy(&b).into_owned()))
}
/// Contenu de la première balise `name`, avec ou sans préfixe.
fn tag<'a>(x: &'a str, name: &str) -> Option<&'a str> {
    let mut from = 0;
    while let Some(i) = x[from..].find('<') {
        let a = from + i + 1; let e = a + x[a..].find('>')?; let t = &x[a..e]; let n = t.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or(""); from = e + 1;
        if n.rsplit(':').next() == Some(name) && !t.ends_with('/') && !t.starts_with('/') { let end = format!("</{n}>"); return x[from..].find(&end).map(|k| x[from..from + k].trim()); }
    }
    None
}
fn plain(s: &str) -> String { s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&#39;", "'").replace("&amp;", "&") }
fn escape(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
fn join(base: &str, p: &str) -> String { if p.starts_with("http://") { return p.into(); } let h = split(base).map(|x| x.0).unwrap_or_default(); if p.starts_with('/') { format!("http://{h}{p}") } else { format!("http://{h}/{p}") } }

// ---- recherche --------------------------------------------------------------------------------

/// Adresses de ce PC : une carte VPN ou virtuelle ne doit pas cacher le Wi-Fi.
fn here() -> Vec<Ipv4Addr> {
    let mut v = vec![Ipv4Addr::UNSPECIFIED];
    if let Ok(h) = std::env::var("COMPUTERNAME") { if let Ok(l) = (h.as_str(), 0).to_socket_addrs() { for a in l { if let IpAddr::V4(i) = a.ip() { if !v.contains(&i) && !i.is_loopback() { v.push(i); } } } } }
    if std::env::var_os("SAM_MIX_NET").is_some() { v.push(Ipv4Addr::LOCALHOST); }
    v
}
/// Envoie la recherche par la carte réseau de `ip`, pas par celle que le système préfère.
fn through(s: &UdpSocket, ip: Ipv4Addr) {
    if ip.is_unspecified() { return; }
    let o = ip.octets();
    #[cfg(windows)] { #[link(name = "ws2_32")] extern "system" { fn setsockopt(s: usize, level: i32, name: i32, v: *const u8, n: i32) -> i32; } use std::os::windows::io::AsRawSocket; unsafe { setsockopt(s.as_raw_socket() as usize, 0, 9, o.as_ptr(), 4); } }
    #[cfg(not(windows))] { extern "C" { fn setsockopt(s: i32, level: i32, name: i32, v: *const u8, n: u32) -> i32; } use std::os::fd::AsRawFd; unsafe { setsockopt(s.as_raw_fd(), 0, 32, o.as_ptr(), 4); } }
}
/// Adresses des fiches d'appareils qui répondent en `wait`.
fn ask(target: &str, wait: Duration, direct: &[Ipv4Addr], stop: &AtomicBool) -> Vec<String> {
    let msg = format!("M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: {target}\r\n\r\n");
    let socks: Vec<UdpSocket> = here().into_iter().filter_map(|ip| { let s = UdpSocket::bind((ip, 0)).ok()?; let _ = s.set_multicast_ttl_v4(4); through(&s, ip); s.set_nonblocking(true).ok()?; Some(s) }).collect();
    // Certaines box ne laissent pas passer l'appel général entre le câble et le Wi-Fi : on demande aussi à chaque adresse.
    if let Some(s) = socks.first() { for ip in direct { let _ = s.send_to(msg.replace("239.255.255.250", &ip.to_string()).as_bytes(), (*ip, 1900)); } }
    let (t0, mut sent, mut out, mut b) = (Instant::now(), 0, vec![], [0u8; 4096]);
    while t0.elapsed() < wait && !stop.load(Relaxed) {
        if sent < 3 && t0.elapsed() > Duration::from_millis(sent * 350) { sent += 1; for s in &socks { let _ = s.send_to(msg.as_bytes(), "239.255.255.250:1900"); } }
        for s in &socks { loop { let n = match s.recv_from(&mut b) { Ok((n, _)) => n, Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => continue, Err(_) => break }; let t = String::from_utf8_lossy(&b[..n]).into_owned(); if let Some(u) = t.lines().find_map(|l| l.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case("location")).map(|(_, v)| v.trim().to_string())) { if !out.contains(&u) { out.push(u); } } } }
        std::thread::sleep(Duration::from_millis(30));
    }
    out
}
struct Desk { found: Found, play: String, volume: Option<String>, manager: Option<String> }
/// Lit la fiche d'un appareil. `None` s'il ne sait pas lire du son.
fn describe(url: &str) -> Option<Desk> {
    let (code, x) = http("GET", url, "", "", Duration::from_secs(3)).ok()?; if code != 200 { return None; }
    let base = tag(&x, "URLBase").filter(|b| b.starts_with("http://")).unwrap_or(url).to_string();
    let mut s: [Option<String>; 3] = Default::default(); let mut rest = x.as_str();
    while let Some(i) = rest.find("<service>") { let e = rest[i..].find("</service>").map_or(rest.len(), |k| i + k + 10); let b = &rest[i..e]; rest = &rest[e..];
        let t = tag(b, "serviceType").unwrap_or(""); if let Some(c) = tag(b, "controlURL") { for (k, n) in ["AVTransport", "RenderingControl", "ConnectionManager"].iter().enumerate() { if t.contains(&format!(":{n}:")) { s[k] = Some(join(&base, &plain(c))); } } } }
    let [play, volume, manager] = s; let g = |n: &str| plain(tag(&x, n).unwrap_or(""));
    let (name, model, maker) = (g("friendlyName"), g("modelName"), g("manufacturer")); let id = g("UDN"); if id.is_empty() { return None; }
    let all = format!("{name} {model} {maker} {}", g("modelDescription")).to_lowercase();
    let tv = ["tv", "samsung", "lg electronics", "bravia", "philips", "hisense", "tcl"].iter().any(|k| all.contains(k)) && !["soundbar", "speaker", "wireless audio"].iter().any(|k| all.contains(k));
    // Samsung écrit « [TV] Salon » : le nom choisi suffit.
    let name = name.trim_start_matches("[TV]").trim().to_string();
    Some(Desk { found: Found { id, name: if name.is_empty() { model.clone() } else { name }, model: if maker.is_empty() || model.to_lowercase().contains(&maker.to_lowercase()) { model } else { format!("{maker} {model}") }, url: url.into(), kind: if tv { "tv" } else { "speaker" } }, play: play?, volume, manager })
}
const RENDERER: &str = "urn:schemas-upnp-org:device:MediaRenderer:1";
/// Les autres adresses de la maison (réseaux privés, 254 par carte).
fn neighbours() -> Vec<Ipv4Addr> {
    let me = here(); let mut nets: Vec<[u8; 3]> = vec![];
    for ip in me.iter().filter(|i| i.is_private()) { let o = ip.octets(); let n = [o[0], o[1], o[2]]; if !nets.contains(&n) && nets.len() < 4 { nets.push(n); } }
    let mut v: Vec<Ipv4Addr> = nets.iter().flat_map(|n| (1..255).map(move |k| Ipv4Addr::new(n[0], n[1], n[2], k))).filter(|i| !me.contains(i)).collect();
    if let Some(l) = std::env::var("SAM_MIX_NET").ok().and_then(|l| l.parse().ok()) { v.push(l); } v
}
fn opens(ip: Ipv4Addr, port: u16, ms: u64) -> bool { TcpStream::connect_timeout(&SocketAddr::from((ip, port)), Duration::from_millis(ms)).is_ok() }
/// Fiches connues à l'avance : télés Samsung, enceintes Sonos.
const SHEETS: [(u16, &str); 2] = [(9197, "/dmr"), (1400, "/xml/device_description.xml")];
enum Seen { Device(Found), /** Télé présente, mais sans lecture par le réseau. */ Mute(String) }
/// Frappe à une adresse précise.
fn knock(ip: Ipv4Addr, ms: u64) -> Option<Seen> {
    for (port, path) in SHEETS { if opens(ip, port, ms) { if let Some(d) = describe(&format!("http://{ip}:{port}{path}")) { return Some(Seen::Device(d.found)); } } }
    if !opens(ip, 8001, ms) { return None; }
    let (code, x) = http("GET", &format!("http://{ip}:8001/api/v2/"), "", "", Duration::from_secs(3)).ok()?; if code != 200 { return None; }
    let v: serde_json::Value = serde_json::from_str(&x).ok()?; let d = &v["device"]; let n = d["name"].as_str().or(v["name"].as_str())?; if !d["modelName"].is_string() && !d["type"].as_str().is_some_and(|t| t.contains("Samsung")) { return None; }
    Some(Seen::Mute(format!("{} ({ip}) est bien là, mais elle refuse le son par le réseau", n.trim_start_matches("[TV]").trim())))
}
/// Tous les appareils du réseau capables de jouer du son, et ce qu'il faut dire à l'utilisateur. `deep` : frappe à chaque adresse de la maison.
pub fn scan(deep: bool, stop: &AtomicBool) -> (Vec<Found>, Vec<String>) {
    let near = if deep { neighbours() } else { vec![] }; let (out, notes, next) = (Mutex::new(Vec::<Found>::new()), Mutex::new(vec![]), std::sync::atomic::AtomicUsize::new(0));
    let keep = |f: Found| { let mut o = out.lock().unwrap_or_else(|e| e.into_inner()); if !o.iter().any(|x| x.id == f.id) { o.push(f); } };
    std::thread::scope(|s| {
        for _ in 0..if near.is_empty() { 0 } else { 48 } { let _ = std::thread::Builder::new().stack_size(256 << 10).spawn_scoped(s, || while !stop.load(Relaxed) { let Some(ip) = near.get(next.fetch_add(1, Relaxed)) else { break }; match knock(*ip, 350) { Some(Seen::Device(f)) => keep(f), Some(Seen::Mute(m)) => notes.lock().unwrap_or_else(|e| e.into_inner()).push(m), None => {} } }); }
        let l = ask(RENDERER, Duration::from_millis(2600), &near, stop); let keep = &keep; for u in l { s.spawn(move || if let Some(d) = describe(&u) { keep(d.found); }); }
    });
    let mut v = out.into_inner().unwrap_or_default(); v.sort_by_key(|f| (f.kind != "tv", f.name.to_lowercase())); (v, notes.into_inner().unwrap_or_default())
}
/// Cherche à l'adresse tapée par l'utilisateur.
pub fn probe(host: &str, stop: &AtomicBool) -> Result<Found, String> {
    let ip: Ipv4Addr = host.trim().trim_start_matches("http://").split([':', '/']).next().unwrap_or("").parse().map_err(|_| "Écris l'adresse comme ceci : 192.168.1.30")?;
    match knock(ip, 1500) { Some(Seen::Device(f)) => return Ok(f), Some(Seen::Mute(m)) => return Err(m), None => {} }
    if let Some(d) = ask(RENDERER, Duration::from_millis(2500), &[ip], stop).iter().filter(|u| u.contains(&ip.to_string())).find_map(|u| describe(u)) { return Ok(d.found); }
    Err(format!("Rien ne répond à l'adresse {ip}. Vérifie qu'elle est allumée et que c'est la bonne adresse."))
}

// ---- commandes de l'appareil --------------------------------------------------------------------

fn soap(url: &str, service: &str, action: &str, args: &str) -> Result<String, String> {
    let body = format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:{action} xmlns:u=\"urn:schemas-upnp-org:service:{service}:1\">{args}</u:{action}></s:Body></s:Envelope>");
    let (code, x) = http("POST", url, &format!("Content-Type: text/xml; charset=\"utf-8\"\r\nSOAPACTION: \"urn:schemas-upnp-org:service:{service}:1#{action}\"\r\n"), &body, Duration::from_secs(6))?;
    if code == 200 { Ok(x) } else { Err(format!("refus {}", tag(&x, "errorCode").map_or(code.to_string(), |c| c.to_string()))) }
}

// ---- formats ------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
enum Format { Flac, Wav, Lpcm }
impl Format {
    fn mime(self) -> &'static str { match self { Format::Flac => "audio/flac", Format::Wav => "audio/wav", Format::Lpcm => "audio/L16;rate=48000;channels=2" } }
    fn ext(self) -> &'static str { match self { Format::Flac => "flac", Format::Wav => "wav", Format::Lpcm => "pcm" } }
}
const DLNA: &str = "DLNA.ORG_OP=00;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=01700000000000000000000000000000";
/// Les formats que l'appareil annonce d'abord, les autres ensuite : certaines télés annoncent mal ce qu'elles savent lire.
fn order(sink: &str) -> Vec<Format> {
    let s = sink.to_lowercase(); let yes = |f: &Format| match f { Format::Flac => s.contains("flac"), Format::Wav => s.contains("audio/wav") || s.contains("audio/x-wav"), Format::Lpcm => s.contains("audio/l16") };
    let all = [Format::Flac, Format::Wav, Format::Lpcm]; all.iter().filter(|f| yes(f)).chain(all.iter().filter(|f| !yes(f))).copied().collect()
}
struct Bits { b: Vec<u8>, acc: u64, n: u32 }
impl Bits {
    fn put(&mut self, v: u64, n: u32) { if n == 0 { return; } self.acc = (self.acc << n) | (v & (!0u64 >> (64 - n))); self.n += n; while self.n >= 8 { self.n -= 8; self.b.push((self.acc >> self.n) as u8); } }
    fn unary(&mut self, mut q: u32) { while q >= 32 { self.put(0, 32); q -= 32; } self.put(1, q + 1); }
    fn align(&mut self) { if self.n > 0 { self.put(0, 8 - self.n); } }
}
/// Encodeur FLAC minimal, sans perte : 48 kHz, 16 bits, stéréo, blocs de 20 ms.
pub struct Flac { frame: u32 }
pub const FLAC_BLOCK: usize = 960;
impl Default for Flac { fn default() -> Self { Self::new() } }
impl Flac {
    pub fn new() -> Flac { Flac { frame: 0 } }
    pub fn head() -> Vec<u8> {
        let mut o = b"fLaC".to_vec(); o.extend([0x80, 0, 0, 34]); let mut b = Bits { b: vec![], acc: 0, n: 0 };
        b.put(FLAC_BLOCK as u64, 16); b.put(FLAC_BLOCK as u64, 16); b.put(0, 24); b.put(0, 24); b.put(48000, 20); b.put(1, 3); b.put(15, 5); b.put(0, 36); o.extend(b.b); o.extend([0; 16]); o
    }
    pub fn block(&mut self, x: &[i16], out: &mut Vec<u8>) {
        let mut b = Bits { b: Vec::with_capacity(4200), acc: 0, n: 0 };
        b.put(0xFFF8, 16); b.put(0b0111, 4); b.put(0b1010, 4); b.put(0b0001, 4); b.put(0b100, 3); b.put(0, 1);
        // Numéro du bloc, codé comme un caractère UTF-8.
        let f = self.frame; self.frame = (self.frame + 1) & 0x7FFF_FFFF;
        if f < 0x80 { b.put(f as u64, 8); } else { let n = (2..=6).find(|n| f < 1 << (5 * n + 1)).unwrap_or(6); b.put(((0xFF00u32 >> n) & 0xFF | f >> (6 * (n - 1))) as u64, 8); for i in (0..n - 1).rev() { b.put((0x80 | f >> (6 * i) & 0x3F) as u64, 8); } }
        b.put(FLAC_BLOCK as u64 - 1, 16); let c = crc8(&b.b); b.put(c as u64, 8);
        for ch in 0..2 {
            let mut s = [0i32; FLAC_BLOCK]; for (d, v) in s.iter_mut().zip(x[ch..].iter().step_by(2)) { *d = *v as i32; }
            if s.iter().all(|v| *v == s[0]) { b.put(0, 8); b.put(s[0] as u16 as u64, 16); continue; }
            let res = |o: usize, i: usize| match o { 0 => s[i], 1 => s[i] - s[i - 1], 2 => s[i] - 2 * s[i - 1] + s[i - 2], _ => s[i] - 3 * s[i - 1] + 3 * s[i - 2] - s[i - 3] };
            let (o, sum) = (0..4).map(|o| (o, (3..FLAC_BLOCK).map(|i| res(o, i).unsigned_abs() as u64).sum::<u64>())).min_by_key(|v| v.1).unwrap();
            let k = (sum * 2 / FLAC_BLOCK as u64 + 1).ilog2().min(14);
            b.put((0b001000 | o as u64) << 1, 8); for v in &s[..o] { b.put(*v as u16 as u64, 16); }
            b.put(0, 2); b.put(0, 4); b.put(k as u64, 4);
            for i in o..FLAC_BLOCK { let e = res(o, i); let u = ((e << 1) ^ (e >> 31)) as u32; b.unary(u >> k); b.put(u as u64, k); }
        }
        b.align(); let c = crc16(&b.b); b.put(c as u64, 16); out.extend_from_slice(&b.b);
    }
}
fn crc8(d: &[u8]) -> u8 { d.iter().fold(0u8, |c, v| (0..8).fold(c ^ v, |c, _| if c & 0x80 != 0 { c << 1 ^ 7 } else { c << 1 })) }
fn crc16(d: &[u8]) -> u16 {
    static T: std::sync::OnceLock<[u16; 256]> = std::sync::OnceLock::new();
    let t = T.get_or_init(|| std::array::from_fn(|i| (0..8).fold((i as u16) << 8, |c, _| if c & 0x8000 != 0 { c << 1 ^ 0x8005 } else { c << 1 })));
    d.iter().fold(0u16, |c, v| c << 8 ^ t[(c >> 8) as usize ^ *v as usize])
}
fn wav_head() -> Vec<u8> {
    let mut o = b"RIFF\xff\xff\xff\xffWAVEfmt ".to_vec(); o.extend(16u32.to_le_bytes()); o.extend(1u16.to_le_bytes()); o.extend(2u16.to_le_bytes()); o.extend(48000u32.to_le_bytes()); o.extend(192000u32.to_le_bytes()); o.extend(4u16.to_le_bytes()); o.extend(16u16.to_le_bytes()); o.extend(b"data\xff\xff\xff\xff"); o
}

// ---- envoi --------------------------------------------------------------------------------------

/// Ce que partagent le fil qui commande l'appareil et ceux qui lui donnent le son.
struct Live { gen: AtomicU32, one: Mutex<()>, asked: AtomicBool, bytes: AtomicU64, open: AtomicU32, /** Dernière fois qu'il y a eu du son, en ms depuis le départ. */ heard: AtomicU64, t0: Instant, end: AtomicBool }

/// Adresse du son. `long` : certains appareils veulent une longueur annoncée, même pour un direct.
fn name(path: &str, f: Format, long: bool) -> String { format!("{path}{}.{}", if long { "-long" } else { "" }, f.ext()) }
/// Ce qui a marché la dernière fois avec chaque appareil : le prochain départ est immédiat.
static KNOWN: Mutex<Vec<(String, Format, bool)>> = Mutex::new(Vec::new());
/// Répond à l'appareil et lui envoie le son tant qu'il écoute. La demande la plus récente gagne.
fn serve(mut c: TcpStream, slot: &Slot, live: &Live, path: &str, from: IpAddr) {
    if c.peer_addr().map(|a| a.ip()).ok() != Some(from) { return; }
    let _ = c.set_read_timeout(Some(Duration::from_secs(4))); let _ = c.set_write_timeout(Some(Duration::from_millis(1500))); let _ = c.set_nodelay(true);
    let mut r = BufReader::new(match c.try_clone() { Ok(c) => c, Err(_) => return }); let (mut line, mut n) = (String::new(), 0); if r.by_ref().take(4096).read_line(&mut line).is_err() { return; }
    loop { let mut l = String::new(); match r.by_ref().take(4096).read_line(&mut l) { Ok(k) if k > 0 && !l.trim().is_empty() && n < 60 => n += 1, _ => break } }
    let mut w = line.split(' '); let (method, at) = (w.next().unwrap_or(""), w.next().unwrap_or("")); let at = at.split_once("://").map_or(at, |x| x.1.find('/').map_or("/", |i| &x.1[i..]));
    let long = at.contains("-long.");
    let Some(f) = [Format::Flac, Format::Wav, Format::Lpcm].into_iter().find(|f| at == name(path, *f, long)) else { let _ = c.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"); return };
    let head = format!("HTTP/1.1 200 OK\r\nContent-Type: {}\r\nServer: Windows/10 UPnP/1.0 SamMix/1\r\nAccept-Ranges: none\r\nCache-Control: no-cache\r\ntransferMode.dlna.org: Streaming\r\ncontentFeatures.dlna.org: {DLNA}\r\n{}Connection: close\r\n\r\n", f.mime(), if long { "Content-Length: 4294967295\r\n" } else { "" });
    live.asked.store(true, Relaxed); if c.write_all(head.as_bytes()).is_err() || method != "GET" { return; }
    let me = live.gen.fetch_add(1, Relaxed) + 1; let _one = live.one.lock().unwrap_or_else(|e| e.into_inner());
    if live.gen.load(Relaxed) != me { return; }
    live.open.fetch_add(1, Relaxed); slot.ring.clear();
    let mut out: Vec<u8> = match f { Format::Flac => Flac::head(), Format::Wav => wav_head(), Format::Lpcm => vec![] };
    let (mut enc, mut x, mut pcm, mut late) = (Flac::new(), [0.0f32; FLAC_BLOCK * 2], [0i16; FLAC_BLOCK * 2], 0);
    while !live.end.load(Relaxed) && live.gen.load(Relaxed) == me {
        if slot.ring.len() < FLAC_BLOCK { std::thread::sleep(Duration::from_millis(4)); late += 1; if late < 250 { continue; } late = 245; x.fill(0.0); } else { late = 0; slot.ring.pop(&mut x); }
        // L'appareil a pris du retard : on saute au présent plutôt que de l'accumuler.
        if slot.ring.len() > 12_000 { slot.ring.skip(slot.ring.len() - FLAC_BLOCK); }
        if x.iter().any(|v| v.abs() > 1e-4) { live.heard.store(live.t0.elapsed().as_millis() as u64, Relaxed); }
        for (d, v) in pcm.iter_mut().zip(&x) { *d = (v.clamp(-1.0, 1.0) * 32767.0).round() as i16; }
        match f { Format::Flac => enc.block(&pcm, &mut out), Format::Wav => out.extend(pcm.iter().flat_map(|v| v.to_le_bytes())), Format::Lpcm => out.extend(pcm.iter().flat_map(|v| v.to_be_bytes())) }
        if c.write_all(&out).is_err() { break; }
        live.bytes.fetch_add(out.len() as u64, Relaxed); out.clear();
    }
    live.open.fetch_sub(1, Relaxed); let _ = c.shutdown(std::net::Shutdown::Both);
}
/// Rend l'appareil : la sortie s'endort, et ne reviendra que si l'utilisateur le demande.
fn rest(slot: &Slot, why: &str) -> Run { slot.flowing.store(false, Relaxed); slot.set(State::Waiting, why); slot.tired.store(true, Relaxed); Ok(()) }

pub fn run(slot: &Slot, id: &str, url: &str, stop: &AtomicBool) -> Run {
    // Déjà rendu : on attend sans rien contacter.
    if slot.tired.load(Relaxed) { nap(stop, 1000); return Ok(()); }
    // Rien ne joue : inutile de prendre la télé pour du silence.
    let (t, mut io, mut heard) = (Instant::now(), [0.0f32; FLAC_BLOCK * 2], false); slot.set(State::Waiting, "Prête, attend du son"); slot.flowing.store(true, Relaxed);
    while !heard && !stop.load(Relaxed) {
        while slot.ring.len() >= FLAC_BLOCK { slot.ring.pop(&mut io); heard |= io.iter().any(|v| v.abs() > 1e-4); }
        let idle = f32::from_bits(slot.idle.load(Relaxed)); if idle > 0.0 && t.elapsed().as_secs_f32() > idle * 60.0 { return rest(slot, &format!("Rendue : aucun son depuis {:.0} min. Rallume la sortie pour y retourner.", idle.round())); }
        std::thread::sleep(Duration::from_millis(20));
    }
    if stop.load(Relaxed) { slot.flowing.store(false, Relaxed); return Ok(()); }
    slot.set(State::Waiting, "Connexion…"); slot.volume.store(-1, Relaxed); slot.ask.store(-1, Relaxed);
    // Son adresse a pu changer : on le cherche alors par son identifiant.
    let d = match describe(url).filter(|d| d.found.id == id).or_else(|| ask(id, Duration::from_millis(2600), &[], stop).iter().find_map(|u| describe(u).filter(|d| d.found.id == id))).or_else(|| scan(true, stop).0.into_iter().find(|f| f.id == id).and_then(|f| describe(&f.url))) { Some(d) => d, None => return if stop.load(Relaxed) { Ok(()) } else { rest(slot, "Introuvable : allume l'appareil, puis rallume cette sortie") } };
    let peer = split(&d.play).and_then(|h| address(&h.0)).ok_or(Fail(State::Error, "Adresse de l'appareil illisible".into()))?;
    let me = UdpSocket::bind("0.0.0.0:0").and_then(|s| { s.connect(peer)?; s.local_addr() }).map_err(|_| Fail(State::Error, "Réseau indisponible".into()))?.ip();
    let door = TcpListener::bind((me, 0)).map_err(|e| Fail(State::Error, format!("Port refusé : {e}")))?; let _ = door.set_nonblocking(true);
    let port = door.local_addr().map(|a| a.port()).unwrap_or(0); let path = format!("/{}{}/sammix", crate::config::new_id(), crate::config::new_id());
    let sink = d.manager.as_deref().and_then(|m| soap(m, "ConnectionManager", "GetProtocolInfo", "").ok()).and_then(|x| tag(&x, "Sink").map(str::to_string)).unwrap_or_default();
    let live = Live { gen: AtomicU32::new(0), one: Mutex::new(()), asked: AtomicBool::new(false), bytes: AtomicU64::new(0), open: AtomicU32::new(0), heard: AtomicU64::new(0), t0: Instant::now(), end: AtomicBool::new(false) };
    let act = |a: &str, x: &str| soap(&d.play, "AVTransport", a, &format!("<InstanceID>0</InstanceID>{x}"));
    std::thread::scope(|s| {
        let (l, p) = (&live, path.as_str());
        s.spawn(move || while !l.end.load(Relaxed) { match door.accept() { Ok((c, _)) => { let _ = c.set_nonblocking(false); s.spawn(move || serve(c, slot, l, p, peer.ip())); } Err(_) => std::thread::sleep(Duration::from_millis(20)) } });
        let r = (|| {
            let mut ok = false; let mut why = String::new();
            let known = KNOWN.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|k| k.0 == id).map(|k| (k.1, k.2));
            let (l, all) = (order(&sink), [false, true]); let tries: Vec<(Format, bool)> = known.into_iter().chain(all.iter().flat_map(|g| l.iter().map(move |f| (*f, *g))).filter(|t| Some(*t) != known && !(t.1 && t.0 == Format::Lpcm))).collect();
            for (f, long) in tries {
                if stop.load(Relaxed) { return Ok(()); }
                let u = format!("http://{me}:{port}{}", name(&path, f, long)); let before = live.bytes.load(Relaxed); live.asked.store(false, Relaxed);
                let didl = format!("<DIDL-Lite xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\"><item id=\"1\" parentID=\"0\" restricted=\"1\"><dc:title>Sam Mix</dc:title><dc:creator>Sam Mix</dc:creator><dc:date>2026-01-01</dc:date><upnp:class>object.item.audioItem.musicTrack</upnp:class><res protocolInfo=\"http-get:*:{}:{DLNA}\">{u}</res></item></DIDL-Lite>", f.mime());
                let _ = act("Stop", "");
                if let Err(e) = act("SetAVTransportURI", &format!("<CurrentURI>{u}</CurrentURI><CurrentURIMetaData>{}</CurrentURIMetaData>", escape(&didl))) { why = e; continue; }
                nap(stop, 200); if let Err(e) = act("Play", "<Speed>1</Speed>") { why = e; if !live.asked.load(Relaxed) { continue; } }
                // Accepté quand l'appareil avale le son et dit qu'il joue.
                let t = Instant::now();
                while t.elapsed() < Duration::from_secs(if live.asked.load(Relaxed) { 7 } else { 9 }) && !stop.load(Relaxed) {
                    nap(stop, 400);
                    // Venu, puis reparti : ce format ne lui plaît pas.
                    if live.asked.load(Relaxed) && live.open.load(Relaxed) == 0 && t.elapsed() > Duration::from_millis(2200) { break; }
                    if live.open.load(Relaxed) == 0 || live.bytes.load(Relaxed) - before < 60_000 && f != Format::Flac { continue; }
                    let st = act("GetTransportInfo", "").ok().and_then(|x| tag(&x, "CurrentTransportState").map(str::to_string)).unwrap_or_default();
                    if st == "PLAYING" || (st.is_empty() && t.elapsed() > Duration::from_secs(4)) { ok = true; break; }
                }
                if ok { let mut k = KNOWN.lock().unwrap_or_else(|e| e.into_inner()); k.retain(|k| k.0 != id); k.push((id.to_string(), f, long)); break; }
                // Il n'a même pas essayé de venir chercher le son : un autre format n'y changera rien.
                if !live.asked.load(Relaxed) && why.is_empty() { break; }
            }
            if stop.load(Relaxed) { return Ok(()); }
            if !ok { return rest(slot, &if !live.asked.load(Relaxed) && why.is_empty() { "L'appareil n'arrive pas à joindre ce PC : autorise Sam Mix dans le pare-feu de Windows".to_string() } else { format!("L'appareil n'a pas accepté le son{}", if why.is_empty() { String::new() } else { format!(" ({why})") }) }); }
            slot.set(State::Running, ""); slot.flowing.store(true, Relaxed); slot.latency.store(20_000, Relaxed);
            let vol = |a: &str, x: &str| d.volume.as_deref().and_then(|v| soap(v, "RenderingControl", a, &format!("<InstanceID>0</InstanceID><Channel>Master</Channel>{x}")).ok());
            let read = || if let Some(v) = vol("GetVolume", "").and_then(|x| tag(&x, "CurrentVolume").and_then(|v| v.parse::<i32>().ok())) { slot.volume.store(v.clamp(0, 100), Relaxed); };
            read(); live.heard.store(live.t0.elapsed().as_millis() as u64, Relaxed); let (mut look, mut gone) = (Instant::now(), None::<Instant>);
            while !stop.load(Relaxed) {
                nap(stop, 150);
                let v = slot.ask.swap(-1, Relaxed); if v >= 0 { vol("SetVolume", &format!("<DesiredVolume>{}</DesiredVolume>", v.min(100))); slot.volume.store(v.min(100), Relaxed); look = Instant::now(); }
                if look.elapsed() > Duration::from_secs(5) { look = Instant::now(); if d.volume.is_some() { read(); } }
                // Quelqu'un a changé de chaîne ou éteint la télé : on n'insiste pas.
                if live.open.load(Relaxed) > 0 { gone = None; } else if gone.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(5) { return rest(slot, "Arrêtée depuis l'appareil. Rallume la sortie pour y retourner."); }
                let idle = f32::from_bits(slot.idle.load(Relaxed));
                if idle > 0.0 && live.t0.elapsed().as_millis() as u64 - live.heard.load(Relaxed) > (idle * 60_000.0) as u64 { let _ = act("Stop", ""); return rest(slot, &format!("Rendue : aucun son depuis {:.0} min. Rallume la sortie pour y retourner.", idle.round())); }
            }
            let _ = act("Stop", ""); Ok(())
        })();
        live.end.store(true, Relaxed); slot.flowing.store(false, Relaxed); slot.volume.store(-1, Relaxed); r
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_a_device_sheet() {
        let x = "<?xml?><root><device><friendlyName>[TV] Salon &amp; co</friendlyName><u:UDN>uuid:1</u:UDN><empty/><list><service><serviceType>a</serviceType></service></list></device></root>";
        assert_eq!(tag(x, "friendlyName"), Some("[TV] Salon &amp; co")); assert_eq!(tag(x, "UDN"), Some("uuid:1")); assert_eq!(tag(x, "absent"), None); assert_eq!(plain("a &amp;lt; b"), "a &lt; b");
        assert_eq!(join("http://1.2.3.4:9197/dmr/desc.xml", "/upnp/x"), "http://1.2.3.4:9197/upnp/x");
        assert_eq!(order("http-get:*:audio/L16:*,http-get:*:audio/mpeg:*"), [Format::Lpcm, Format::Flac, Format::Wav]);
        for bad in ["", "<", "<a", "<a>", "</", "<é>", "<a/><b"] { let _ = tag(bad, "a"); }
    }
    /// Le FLAC envoyé doit redonner exactement les mêmes échantillons.
    #[test]
    fn flac_is_lossless() {
        let mut x = vec![0i16; FLAC_BLOCK * 2 * 300]; let mut s = 1u32;
        for (i, f) in x.chunks_exact_mut(2).enumerate() { s = s.wrapping_mul(1664525).wrapping_add(1013904223); let k = i / FLAC_BLOCK; let t = i as f32 * 0.05; let v = match k % 4 { 0 => 0.0, 1 => t.sin() * 20000.0, 2 => (s >> 16) as i16 as f32, _ => if i % 2 == 0 { 32767.0 } else { -32768.0 } }; f[0] = v as i16; f[1] = (v * 0.5) as i16; }
        let mut o = Flac::head(); let mut e = Flac::new(); for b in x.chunks_exact(FLAC_BLOCK * 2) { e.block(b, &mut o); }
        let p = std::env::temp_dir().join("sammix-essai.flac"); std::fs::write(&p, &o).unwrap();
        let f = std::fs::File::open(&p).unwrap();
        let mut r = symphonia::default::get_probe().format(&Default::default(), symphonia::core::io::MediaSourceStream::new(Box::new(f), Default::default()), &Default::default(), &Default::default()).unwrap().format;
        let mut d = symphonia::default::get_codecs().make(&r.tracks()[0].codec_params, &Default::default()).unwrap(); let mut y: Vec<i16> = vec![];
        while let Ok(k) = r.next_packet() { let b = d.decode(&k).unwrap(); let mut t = symphonia::core::audio::SampleBuffer::<i16>::new(b.capacity() as u64, *b.spec()); t.copy_interleaved_ref(b); y.extend(t.samples()); } assert_eq!(y.len(), x.len()); assert!(x.iter().zip(&y).all(|(a, b)| a == b), "échantillons différents");
        println!("FLAC : {} % de la taille", o.len() * 100 / (x.len() * 2));
    }
}
