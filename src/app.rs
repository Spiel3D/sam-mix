//! Cœur de l'application : reçoit les commandes de l'interface, tient les réglages, pilote le moteur.
use crate::backend::{platform, AppInfo, DeviceInfo, InSpec, OutSpec, Supervisor, Timing};
use crate::capture::{self, Replay, Take};
use crate::config::*;
use crate::preview::Preview;
use crate::recorder::Recorder;
use crate::shared::{Shared, Tap};
use crate::store::{stamp, Store};
use crate::{MAX_BANDS, MAX_BUSES, MAX_STRIPS};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub enum Host { Show, Quit, /** Le mode d'affichage a changé : la fenêtre se recharge. */ Redraw, /** L'affichage ne répond plus : à recharger si la fenêtre est ouverte. */ Lost, PickOpen(PathBuf, Vec<&'static str>, Sender<Option<PathBuf>>), PickMany(PathBuf, Vec<&'static str>, Sender<Option<Vec<PathBuf>>>), PickSave(String, &'static str, &'static str, Sender<Option<PathBuf>>), PickFolder(Sender<Option<PathBuf>>), Reveal(PathBuf), Url(&'static str) }
/// Première couleur qu'aucune entrée n'utilise encore.
fn free_color(m: &crate::config::Mix) -> u8 { (0..12).find(|c| m.strips.iter().all(|s| s.color != *c)).unwrap_or((m.strips.len() % 12) as u8) }
pub const GPU_FLAG: &str = "carte-graphique";
pub type HostFn = Box<dyn Fn(Host) + Send + Sync>;

struct Client { id: u64, tx: Sender<String>, visible: bool }
struct Inner {
    cfg: Config,
    slots: HashMap<String, usize>,
    sup: Supervisor,
    undo: Vec<Mix>, redo: Vec<Mix>, last_key: String, last_at: Instant,
    dirty: Option<Instant>,
    devices: Vec<DeviceInfo>, apps: Vec<AppInfo>,
    rec: Option<Recorder>,
    tap: Option<(String, i32)>,
    routed: HashSet<String>,
    notice: Option<String>,
    /// Passage en douceur : ancien mixage, départ, durée.
    glide: Option<(Mix, Instant, f32)>,
    take: Option<Take>,
    missing: HashSet<String>,
    dim: bool,
    /// Sorties sans fil rendues (silence, arrêt depuis la télé) : elles attendent un clic. Identifiant -> raison.
    asleep: HashMap<String, String>,
}
pub struct App { pub pre: Preview, replay: Replay, wake: (Mutex<bool>, std::sync::Condvar), pub sh: Arc<Shared>, store: Store, inner: Mutex<Inner>, clients: Mutex<Vec<Client>>, next: AtomicU64, host: HostFn, pub stopping: AtomicBool, music: PathBuf, t0: Instant, refused: Mutex<HashSet<String>>, boot: std::sync::OnceLock<u32> }

const AUDIO: &[&str] = &["mp3", "wav", "flac", "m4a", "aac", "ogg", "aiff", "aif"];
type Res<T = ()> = Result<T, String>;
fn s<'a>(v: &'a Value, k: &str) -> &'a str { v[k].as_str().unwrap_or("") }

/// Suit un chemin dans le JSON. Dans une liste, un segment texte désigne l'élément portant cet `id`.
fn walk<'a>(mut v: &'a mut Value, path: &[Value]) -> Option<&'a mut Value> {
    for p in path {
        v = match v {
            Value::Array(a) => match p { Value::Number(n) => a.get_mut(n.as_u64()? as usize)?, p => { let id = p.as_str()?; a.iter_mut().find(|e| e["id"] == id)? } },
            Value::Object(o) => o.entry(p.as_str()?.to_string()).or_insert(Value::Null),
            Value::Null => { *v = json!({}); v.as_object_mut()?.entry(p.as_str()?.to_string()).or_insert(Value::Null) }
            _ => return None,
        };
    }
    Some(v)
}

impl Inner {
    /// Windows joue tout seul dans une sortie du mixeur : ses applis s'y entendent sans passer par Sam Mix. Rend (cette sortie, celle à remettre).
    fn stray(&self) -> Option<(String, Sink)> {
        let h = &self.cfg.settings.home; if h.id.is_empty() { return None; }
        let def = self.devices.iter().find(|d| d.output && d.default)?; let home = self.devices.iter().find(|d| d.output && (d.id == h.id || d.name == h.name))?;
        (home.id != def.id && self.cfg.mix.buses.iter().any(|b| b.output.kind == OutKind::Device && b.output.id == def.id || b.output.kind == OutKind::Group && def.kind == "bluetooth")).then(|| (def.name.clone(), Sink { id: home.id.clone(), name: home.name.clone() }))
    }
}
impl App {
    pub fn new(sh: Arc<Shared>, dir: PathBuf, music: PathBuf, host: HostFn, t0: Instant) -> Arc<App> {
        let store = Store::new(dir);
        if let Some(p) = store.dir.parent() { store.adopt(&p.join("Nova Mix")); }
        let _ = std::fs::create_dir_all(&store.dir);
        let devices = platform::devices();
        let (cfg, notice) = store.load();
        let mut cfg = cfg.unwrap_or_else(|| first_config(&devices));
        cfg.clean();
        if !cfg.settings.listen.ready { cfg.settings.listen.ready = true; cfg.settings.listen.outs = listen_guess(&cfg, &devices); }
        let routed = std::fs::read_to_string(store.dir.join("routage.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let app = Arc::new(App {
            pre: Preview::new(sh.board.bank.clone()), replay: Replay::default(), wake: Default::default(), t0, refused: Default::default(), boot: Default::default(), sh: sh.clone(), store, music, host, next: AtomicU64::new(1), stopping: AtomicBool::new(false), clients: Mutex::default(),
            inner: Mutex::new(Inner { cfg, slots: HashMap::new(), sup: Supervisor::new(sh), undo: vec![], redo: vec![], last_key: String::new(), last_at: Instant::now(), dirty: None, devices, apps: vec![], rec: None, tap: None, routed, notice, glide: None, take: None, missing: HashSet::new(), dim: false, asleep: HashMap::new() }),
        });
        { let mut i = app.inner.lock().unwrap_or_else(|e| e.into_inner()); // Au démarrage, la télé n'est pas prise : elle attend que tu rallumes sa sortie.
            i.asleep = i.cfg.mix.buses.iter().filter(|b| b.on && b.output.kind == OutKind::Net).map(|b| (b.id.clone(), "En veille depuis le démarrage. Rallume-la quand tu veux.".to_string())).collect();
            app.apply(&mut i); app.load_bank(&mut i); i.dirty = Some(Instant::now()); crate::backend::AWAKE.store(true, Relaxed); }
        app
    }

    /// Port et jeton du moment, pour le plugin Stream Deck. Le fichier est dans le dossier privé de l'utilisateur.
    pub fn announce(&self, port: u16, token: &str) { let _ = std::fs::write(self.store.dir.join("liaison.json"), json!({"port":port,"token":token}).to_string()); }

    // ---- moteur -------------------------------------------------------------------------------

    fn apply(&self, i: &mut Inner) {
        // Pendant un passage en douceur, ce qui s'en va reste branché jusqu'au silence.
        let mix = self.now(i);
        let live: HashSet<&String> = mix.strips.iter().map(|s| &s.id).chain(mix.buses.iter().map(|b| &b.id)).collect();
        i.slots.retain(|k, _| live.contains(k)); i.asleep.retain(|k, _| live.contains(k));
        for (ids, max) in [(mix.strips.iter().map(|s| s.id.clone()).collect::<Vec<_>>(), MAX_STRIPS), (mix.buses.iter().map(|b| b.id.clone()).collect(), MAX_BUSES)] {
            let mut used: HashSet<usize> = ids.iter().filter_map(|k| i.slots.get(k).copied()).collect();
            for k in ids { if !i.slots.contains_key(&k) { if let Some(n) = (0..max).find(|n| !used.contains(n)) { used.insert(n); i.slots.insert(k, n); } } }
        }
        *self.sh.rules.lock().unwrap_or_else(|e| e.into_inner()) = Arc::new(i.cfg.rules());
        let t = Timing::of(&i.cfg.settings.latency);
        let (mut ins, mut outs) = (vec![InSpec::None; MAX_STRIPS], vec![OutSpec::None; MAX_BUSES]);
        for s in &mix.strips {
            if let Some(&n) = i.slots.get(&s.id) {
                let (id, name) = (s.source.id.clone(), s.source.name.clone());
                ins[n] = match s.source.kind { SourceKind::None => InSpec::None, SourceKind::Device => InSpec::Device { id, name }, SourceKind::Loopback => InSpec::Loopback { id, name }, SourceKind::App => InSpec::App { exe: id }, SourceKind::File => InSpec::File { path: id, looped: s.source.looped }, SourceKind::Vban => InSpec::Vban { stream: id }, SourceKind::Gen => InSpec::Gen, SourceKind::Sounds => InSpec::Sounds, SourceKind::Group => InSpec::Group { kind: id } };
            }
        }
        for b in &mix.buses {
            if let Some(&n) = i.slots.get(&b.id) {
                outs[n] = match b.output.kind { OutKind::None => OutSpec::None, OutKind::Device => OutSpec::Device { id: b.output.id.clone(), name: b.output.name.clone() }, OutKind::Vban => OutSpec::Vban { host: b.output.id.clone(), stream: b.output.stream.clone() }, OutKind::Node => OutSpec::None, OutKind::Group => OutSpec::Group { kind: b.output.id.clone() }, OutKind::Net => OutSpec::Net { id: b.output.id.clone(), url: b.output.url.clone() } };
                self.sh.outputs[n].idle.store(b.idle.to_bits(), Relaxed);
                // Éteinte, ou sans fil et plus rien d'allumé ne s'y dirige : l'appareil est rendu.
                if !b.on || b.wireless() && !i.cfg.mix.fed(b) { outs[n] = OutSpec::None; i.asleep.remove(&b.id); }
                if i.asleep.contains_key(&b.id) { outs[n] = OutSpec::None; }
            }
        }
        for (n, x) in ins.into_iter().enumerate() { i.sup.input(n, x, t); }
        for (n, x) in outs.into_iter().enumerate() { i.sup.output(n, x, t); }
        self.push_params(i);
        let from = &i.cfg.settings.replay;
        let want = if !from.on { vec![] } else if from.from.is_empty() { replay_guess(&i.cfg.mix) } else { from.from.clone() };
        self.sh.caps[0].post.store(mask(i, &want), Relaxed);
        if let Some((id, _)) = &i.tap { if !i.slots.contains_key(id) { i.tap = None; self.sh.tap_sel.store(0, Relaxed); } }
    }
    /// Le mixage à jouer maintenant.
    fn now(&self, i: &Inner) -> Mix {
        match &i.glide { Some((old, at, ms)) => blend(old, &i.cfg.mix, (at.elapsed().as_secs_f32() * 1000.0 / ms).min(1.0)), None => i.cfg.mix.clone() }
    }
    fn push_params(&self, i: &Inner) {
        let mut p = self.now(i).params(&i.cfg.voices, &i.cfg.settings, |id| i.slots.get(id).copied());
        if i.dim {
            let (g, any) = (crate::dsp::db_to_lin(i.cfg.settings.dim.amount), p.buses.iter().any(|b| b.active && b.listen));
            for b in p.buses.iter_mut().filter(|b| i.cfg.settings.dim.all || !any || b.listen) { b.gain *= if i.cfg.settings.dim.amount <= FADER_MIN { 0.0 } else { g }; }
        }
        self.sh.send_params(&p);
    }
    /// Fait avancer le passage d'une sauvegarde à l'autre. Dort le reste du temps.
    pub fn glide(self: &Arc<App>) {
        while !self.stopping.load(Relaxed) {
            { let g = self.wake.0.lock().unwrap_or_else(|e| e.into_inner()); let (mut g, _) = self.wake.1.wait_timeout_while(g, Duration::from_millis(1000), |on| !*on).unwrap(); if !*g { continue; } *g = false; }
            loop {
                { let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); let Some((_, at, ms)) = &i.glide else { break }; if at.elapsed().as_secs_f32() * 1000.0 >= *ms { i.glide = None; self.apply(&mut i); break; } self.push_params(&i); }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
    pub fn remember_sound(self: &Arc<App>) { self.replay.run(&self.sh.caps[0], &self.stopping); }
    fn load_bank(&self, i: &mut Inner) { self.sh.board.bank.set(i.cfg.board()); i.missing = i.cfg.sounds.iter().filter(|s| !Path::new(&s.path).is_file()).map(|s| s.id.clone()).collect(); }
    /// Où sort la pré-écoute : chaque appareil une seule fois.
    fn ears(&self) -> Vec<(String, String)> {
        let i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        self.pre.volume(if i.cfg.settings.listen.volume <= FADER_MIN { 0.0 } else { crate::dsp::db_to_lin(i.cfg.settings.listen.volume) });
        let mut v: Vec<(String, String)> = vec![];
        for o in &i.cfg.settings.listen.outs {
            let d = i.devices.iter().filter(|d| d.output).find(|d| if o.id == "default" { d.default } else { d.id == o.id || d.name == o.name });
            let x = d.map_or((o.id.clone(), o.name.clone()), |d| (d.id.clone(), d.name.clone()));
            if !v.iter().any(|y| y.0 == x.0) { v.push(x); }
        }
        v
    }
    /// Range un son enregistré dans la banque.
    fn keep(&self, name: &str, group: &str, pcm: &[i16]) -> Res<String> {
        if pcm.is_empty() { return Err("Rien à garder : il n'y a eu que du silence".into()); }
        let dir = self.store.bank(); std::fs::create_dir_all(&dir).map_err(|e| format!("Dossier des sons inaccessible : {e}"))?;
        let p = crate::pack::free(&dir, &format!("{name}.wav"));
        capture::write_wav(&p, pcm).map_err(|e| format!("Son impossible à écrire : {e}"))?;
        self.ensure_board();
        let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); let id = new_id();
        let color = i.cfg.sounds.iter().find(|s| s.group == group).map(|s| s.color).unwrap_or(8);
        i.cfg.sounds.push(Sound { id: id.clone(), name: name.into(), path: p.to_string_lossy().into_owned(), group: group.into(), color, ..Default::default() });
        self.load_bank(&mut i); self.touch(&mut i); self.send_state(&i);
        self.send(&json!({"t":"new","ids":[id]}).to_string(), 0);
        Ok(id)
    }

    // ---- clients ------------------------------------------------------------------------------

    pub fn join(&self, tx: Sender<String>) -> u64 {
        let id = self.next.fetch_add(1, Relaxed);
        self.boot.get_or_init(|| self.t0.elapsed().as_millis() as u32);
        let st = { let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); let st = self.state(&i); if let Some(n) = i.notice.take() { let _ = tx.send(json!({"t":"toast","kind":"warn","text":n}).to_string()); } st };
        let _ = tx.send(st);
        self.clients.lock().unwrap_or_else(|e| e.into_inner()).push(Client { id, tx, visible: true });
        id
    }
    pub fn leave(&self, id: u64) { self.clients.lock().unwrap_or_else(|e| e.into_inner()).retain(|c| c.id != id); }
    fn send(&self, msg: &str, except: u64) { self.clients.lock().unwrap_or_else(|e| e.into_inner()).retain(|c| c.id == except || c.tx.send(msg.to_string()).is_ok()); }
    fn toast(&self, kind: &str, text: &str) { self.send(&json!({"t":"toast","kind":kind,"text":text}).to_string(), 0); }
    fn state(&self, i: &Inner) -> String {
        let m = &i.cfg.mix;
        let blocked: Vec<_> = m.strips.iter().flat_map(|s| m.buses.iter().filter(|b| m.loops(s, b)).map(|b| json!([s.id, b.id]))).collect();
        let cfg = serde_json::to_string(&i.cfg).unwrap_or_default();
        let rest = json!({"t":"state","dim":i.dim,"asleep":i.asleep,"missing":i.missing,"take":i.take.as_ref().map(|t| &t.src),"devices":i.devices,"apps":i.apps,"voices":crate::voices::builtin(),"types":crate::apps::TYPES,"blocked":blocked,"saves":self.store.list(),"rec":i.rec.as_ref().map(|r| json!({"bus":r.bus,"file":r.path.file_name().map(|f| f.to_string_lossy())})),
            "undo":!i.undo.is_empty(),"redo":!i.redo.is_empty(),"boot":self.boot.get(),"version":env!("CARGO_PKG_VERSION"),"recFolder":self.rec_dir(&i.cfg),"max":[MAX_STRIPS,MAX_BUSES,MAX_BANDS]}).to_string();
        // La configuration est insérée telle quelle pour garder des nombres courts (0.1 et non 0.10000000149).
        format!("{},\"cfg\":{cfg}}}", &rest[..rest.len() - 1])
    }
    fn send_state(&self, i: &Inner) { self.send(&self.state(i), 0); }
    fn rec_dir(&self, c: &Config) -> PathBuf { if c.settings.rec_folder.is_empty() { self.music.join("Sam Mix") } else { c.settings.rec_folder.clone().into() } }

    // ---- modifications ------------------------------------------------------------------------

    fn remember(&self, i: &mut Inner, key: &str) {
        if i.last_key != key || key.is_empty() || i.last_at.elapsed() > Duration::from_millis(1200) {
            i.undo.push(i.cfg.mix.clone());
            if i.undo.len() > 100 { i.undo.remove(0); }
            i.redo.clear();
        }
        i.last_key = key.into(); i.last_at = Instant::now();
    }
    fn touch(&self, i: &mut Inner) { i.dirty.get_or_insert_with(Instant::now); }
    /// Modification de structure : une étape d'annulation, puis tout le monde reçoit l'état complet.
    fn edit<T>(&self, f: impl FnOnce(&mut Mix) -> Res<T>) -> Res<T> {
        let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut m = i.cfg.mix.clone();
        let r = f(&mut m)?;
        m.clean();
        self.remember(&mut i, "");
        i.cfg.mix = m;
        self.apply(&mut i); self.touch(&mut i); self.send_state(&i);
        Ok(r)
    }
    fn set(&self, from: u64, path: &[Value], val: Value) -> Res {
        let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut v = serde_json::to_value(&i.cfg).map_err(|e| e.to_string())?;
        let known = matches!(path.first().and_then(Value::as_str), Some("strips" | "buses" | "frames" | "duck" | "hotkeys" | "sounds" | "voices" | "apps" | "presets" | "settings"));
        let d = if known { walk(&mut v, path) } else { None }.ok_or("Réglage inconnu")?;
        *d = val.clone();
        let c: Config = serde_json::from_value(v).map_err(|_| "Valeur refusée")?;
        let mut clean = c.clone();
        clean.clean();
        let tail = path.last().and_then(Value::as_str).unwrap_or("");
        let has = |k: &str| path.iter().any(|p| p == k);
        let structural = clean != c || has("source") || has("output") || (has("sends") && matches!(tail, "on" | "mute")) || has("hotkeys") || has("settings") || has("apps") || has("presets") || tail == "voice" || (has("buses") && matches!(tail, "on" | "mute" | "idle") && path.len() == 3) || (has("voices") && path.len() < 3);
        if has("sounds") {
            i.cfg = clean;
            self.load_bank(&mut i);
            self.touch(&mut i);
            if path.len() == 1 { self.send_state(&i); } else { self.send(&json!({"t":"patch","p":path,"v":val}).to_string(), from); }
            return Ok(());
        }
        if !has("settings") && !has("hotkeys") && !has("voices") && !has("apps") && !has("presets") { let k = Value::Array(path.to_vec()).to_string(); self.remember(&mut i, &k); }
        let (auto, gpu) = (clean.settings.autostart != i.cfg.settings.autostart, clean.settings.gpu != i.cfg.settings.gpu);
        i.cfg = clean;
        if auto { platform::set_autostart(i.cfg.settings.autostart); }
        // La fenêtre s'ouvre avant la lecture des réglages : ce choix est donc aussi noté dans un petit fichier.
        if gpu { let f = self.store.dir.join(GPU_FLAG); let _ = if i.cfg.settings.gpu { std::fs::write(f, "") } else { std::fs::remove_file(f) }; (self.host)(Host::Redraw); }
        if has("voices") && i.cfg.sounds.iter().any(|x| x.fx.as_ref().is_some_and(|f| !f.voice.is_empty())) { self.load_bank(&mut i); }
        if structural { self.apply(&mut i); } else { self.push_params(&i); }
        self.touch(&mut i);
        if structural { self.send_state(&i); } else { self.send(&json!({"t":"patch","p":path,"v":val,"undo":true}).to_string(), from); }
        Ok(())
    }
    fn get_bool(&self, list: &str, id: &str, k: &str) -> Option<bool> {
        let i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut v = serde_json::to_value(&i.cfg).ok()?;
        walk(&mut v, &[json!(list), json!(id), json!(k)])?.as_bool()
    }
    fn list_of(&self, id: &str) -> Option<&'static str> {
        let i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if i.cfg.mix.strips.iter().any(|s| s.id == id) { Some("strips") } else if i.cfg.mix.buses.iter().any(|b| b.id == id) { Some("buses") } else { None }
    }
    pub fn hotkeys(&self) -> Vec<Hotkey> { self.inner.lock().unwrap_or_else(|e| e.into_inner()).cfg.hotkeys.clone() }
    pub fn settings(&self) -> Settings { self.inner.lock().unwrap_or_else(|e| e.into_inner()).cfg.settings.clone() }

    fn power(&self, ids: &[String], on: bool) -> Res {
        let bt: Vec<String> = {
            let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            for id in ids { i.asleep.remove(id); }
            let paired = i.devices.iter().filter(|d| d.kind == "bluetooth").map(|d| d.id.clone()).collect::<HashSet<_>>();
            i.cfg.mix.buses.iter().filter(|b| ids.contains(&b.id) && b.on && !on && b.output.kind == OutKind::Device && paired.contains(&b.output.id)).map(|b| b.output.id.clone()).collect()
        };
        self.edit(|x| { for b in x.buses.iter_mut().filter(|b| ids.contains(&b.id)) { b.on = on; } Ok(()) })?;
        // Une enceinte Bluetooth éteinte ici doit pouvoir servir au téléphone.
        for id in bt { std::thread::sleep(Duration::from_millis(150)); let _ = platform::bt_link(&id, false); }
        Ok(())
    }

    /// Raccourci clavier. `down` : appui ou relâchement.
    pub fn trigger(&self, h: &Hotkey, down: bool) {
        let list = self.list_of(&h.target);
        let set = |p: Value, v: Value| { let _ = self.set(0, p.as_array().unwrap(), v); };
        let toggle = |k: &str| if let Some(l) = list { if let Some(b) = self.get_bool(l, &h.target, k) { set(json!([l, h.target, k]), json!(!b)); } };
        if matches!(h.action.as_str(), "talk" | "hush") {
            if let Some(l) = list { set(json!([l, h.target, "mute"]), json!((h.action == "talk") != down)); }
            return;
        }
        if h.action == "voice" { if down { let _ = self.command(0, &json!({"c":"voice","id":h.target})); } return; }
        if h.action == "voiceHold" { let _ = self.command(0, &json!({"c":"voice","id":h.target,"on":down})); return; }
        if h.action == "sound" { let _ = self.command(0, &json!({"c":"sound","id":h.target,"down":down})); return; }
        if !down { return; }
        match h.action.as_str() {
            "mute" => toggle("mute"),
            "solo" => toggle("solo"),
            "up" | "down" => if let Some(l) = list {
                let cur = { let i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); let m = &i.cfg.mix; m.strips.iter().find(|s| s.id == h.target).map(|s| s.fader).or(m.buses.iter().find(|b| b.id == h.target).map(|b| b.fader)) };
                if let Some(c) = cur { set(json!([l, h.target, "fader"]), json!((c + if h.action == "up" { h.value } else { -h.value }).clamp(FADER_MIN, 12.0))); }
            },
            "send" => { let on = { let i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); i.cfg.mix.strips.iter().find(|s| s.id == h.target).map(|s| s.sends.get(&h.bus).is_some_and(|x| x.on)) }; if let Some(on) = on { set(json!(["strips", h.target, "sends", h.bus, "on"]), json!(!on)); } }
            "record" => { let on = self.inner.lock().unwrap_or_else(|e| e.into_inner()).rec.is_some(); let _ = self.command(0, &json!({"c": if on { "recStop" } else { "recStart" }, "bus": h.target})); }
            "play" => { let _ = self.command(0, &json!({"c":"play","id":h.target,"do":"restart"})); }
            "load" => { if let Err(e) = self.command(0, &json!({"c":"load","file":h.target})) { self.toast("error", &e); } }
            "soundStop" => self.sh.board.stop(""),
            "dim" => { let _ = self.command(0, &json!({"c":"dim"})); }
            "replay" => { if let Err(e) = self.command(0, &json!({"c":"replay"})) { self.toast("error", &e); } }
            "show" => (self.host)(Host::Show),
            _ => {}
        }
    }

    /// Il faut une entrée « Sons » dans le mixeur pour entendre le lanceur : on la crée au besoin.
    fn ensure_board(&self) {
        if self.inner.lock().unwrap_or_else(|e| e.into_inner()).cfg.mix.strips.iter().any(|s| s.source.kind == SourceKind::Sounds) { return; }
        let _ = self.edit(|x| {
            if x.strips.len() >= MAX_STRIPS { return Err("Maximum de sources atteint".into()); }
            // Dans le casque et vers Discord.
            let sends = x.buses.iter().enumerate().filter(|(n, b)| *n < 2 || b.listen || same_cable(&b.output.name, &b.output.name)).map(|(_, b)| (b.id.clone(), SendTo::default())).collect();
            x.strips.push(Strip { id: new_id(), name: "Sons".into(), color: free_color(x), source: Source { kind: SourceKind::Sounds, name: "Lanceur de sons".into(), ..Default::default() }, sends, ..Default::default() });
            Ok(())
        });
    }
    /// Fichiers déposés sur la fenêtre.
    pub fn dropped(&self, paths: Vec<PathBuf>) { if let Err(e) = self.import_sounds(paths) { self.toast("error", &e); } }
    /// Ajoute des fichiers, ou tout le contenu de dossiers (le nom du sous-dossier devient la catégorie).
    pub fn import_sounds(&self, paths: Vec<PathBuf>) -> Res {
        fn walk(p: &Path, group: &str, depth: u32, out: &mut Vec<(PathBuf, String)>) {
            if p.is_dir() {
                if depth > 4 { return; }
                let mut v: Vec<_> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect();
                v.sort();
                let g = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                for c in v { walk(&c, &g, depth + 1, out); }
            } else if p.extension().and_then(|e| e.to_str()).is_some_and(|e| AUDIO.contains(&e.to_lowercase().as_str())) { out.push((p.into(), group.into())); }
        }
        let mut found = vec![];
        for p in &paths { walk(p, "", 0, &mut found); }
        if found.is_empty() { return Err("Aucun fichier audio trouvé (MP3, WAV, FLAC, M4A, AAC, OGG, AIFF)".into()); }
        self.ensure_board();
        // Chaque fichier est copié dans la banque : déplacer ou effacer l'original ne casse rien.
        let bank = self.store.bank(); std::fs::create_dir_all(&bank).map_err(|e| format!("Dossier des sons inaccessible : {e}"))?;
        let have: HashSet<String> = self.inner.lock().unwrap_or_else(|e| e.into_inner()).cfg.sounds.iter().flat_map(|s| [s.path.clone(), s.origin.clone()]).collect();
        let (mut new, mut same, mut bad) = (vec![], 0, 0);
        for (p, group) in found {
            let origin = p.to_string_lossy().into_owned();
            if have.contains(&origin) { same += 1; continue; }
            let to = if p.starts_with(&bank) { p.clone() } else { let to = crate::pack::free(&bank, &p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()); if std::fs::copy(&p, &to).is_err() { bad += 1; continue; } to };
            new.push(Sound { id: new_id(), name: p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), path: to.to_string_lossy().into_owned(), group, origin, ..Default::default() });
        }
        let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut ids = vec![];
        for mut s in new {
            if i.cfg.sounds.len() >= 500 { bad += 1; continue; }
            s.color = i.cfg.sounds.iter().find(|x| x.group == s.group).map(|x| x.color).unwrap_or_else(|| (i.cfg.sounds.iter().map(|x| x.group.clone()).collect::<HashSet<_>>().len() % 12) as u8);
            ids.push(s.id.clone()); i.cfg.sounds.push(s);
        }
        i.cfg.clean();
        self.load_bank(&mut i);
        self.touch(&mut i); self.send_state(&i);
        self.send(&json!({"t":"new","ids":ids}).to_string(), 0);
        let n = ids.len();
        if bad > 0 { self.toast("warn", &format!("{bad} fichier(s) impossibles à ajouter")); }
        else if n == 0 && same > 0 { self.toast("info", "Déjà dans ta banque de sons"); }
        else { self.toast("ok", &if n == 1 { "1 son ajouté à la banque".into() } else { format!("{n} sons ajoutés à la banque") }); }
        Ok(())
    }

    fn pick(&self, h: impl FnOnce(Sender<Option<PathBuf>>) -> Host) -> Option<PathBuf> {
        let (tx, rx) = std::sync::mpsc::channel();
        (self.host)(h(tx));
        rx.recv().ok().flatten()
    }

    pub fn command(self: &App, from: u64, m: &Value) -> Res {
        match s(m, "c") {
            "set" => self.set(from, m["p"].as_array().ok_or("Chemin manquant")?, m["v"].clone())?,
            "visible" => for c in self.clients.lock().unwrap_or_else(|e| e.into_inner()).iter_mut().filter(|c| c.id == from) { c.visible = m["v"] == true; },
            "tap" => {
                let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                let id = s(m, "id").to_string();
                let sel = i.slots.get(&id).map(|n| if i.cfg.mix.buses.iter().any(|b| b.id == id) { 100 + *n as i32 } else { 1 + *n as i32 });
                self.sh.tap_sel.store(sel.unwrap_or(0), Relaxed);
                i.tap = sel.map(|n| (id, n));
            }
            // Relie ou coupe une entrée et une sortie (flèche tirée à la souris).
            "link" => { let (a, b, on) = (s(m, "from"), s(m, "to"), m["on"].as_bool()); self.edit(|x| { if a == b { return Err("Un nœud ne peut pas s'envoyer à lui-même".into()); }
                let to_node = x.buses.iter().any(|t| t.id == b && t.is_node());
                let sends = if let Some(e) = x.strips.iter_mut().find(|s| s.id == a) { &mut e.sends } else { let e = x.buses.iter_mut().find(|n| n.id == a && n.is_node()).ok_or("Source introuvable")?; if to_node { return Err("Un nœud s'envoie vers une sortie, pas vers un autre nœud".into()); } &mut e.sends };
                let v = sends.entry(b.into()).or_insert(SendTo { on: false, ..Default::default() }); v.on = on.unwrap_or(!v.on || v.mute); v.mute = false; Ok(()) })? }
            // Plusieurs changements en une seule étape d'annulation (sélection multiple).
            // set : [[chemin, valeur]…], cut : [[entrée, sortie]…] flèches effacées, remove : blocs supprimés.
            "many" => {
                let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                let mut v = serde_json::to_value(&i.cfg).map_err(|e| e.to_string())?;
                for x in m["set"].as_array().into_iter().flatten() {
                    let p = x[0].as_array().filter(|p| matches!(p.first().and_then(Value::as_str), Some("strips" | "buses" | "frames"))).ok_or("Réglage inconnu")?;
                    *walk(&mut v, p).ok_or("Réglage inconnu")? = x[1].clone();
                }
                let mut c: Config = serde_json::from_value(v).map_err(|_| "Valeur refusée")?;
                for x in m["cut"].as_array().into_iter().flatten() { if let (Some(a), Some(b)) = (x[0].as_str(), x[1].as_str()) { if let Some(e) = c.mix.strips.iter_mut().find(|e| e.id == a) { e.sends.remove(b); } if let Some(e) = c.mix.buses.iter_mut().find(|e| e.id == a) { e.sends.remove(b); } } }
                for id in m["remove"].as_array().into_iter().flatten().filter_map(Value::as_str) { c.mix.strips.retain(|e| e.id != id); c.mix.buses.retain(|e| e.id != id); c.mix.frames.retain(|e| e.id != id); }
                if let Some(f) = m.get("frame") { if let Ok(f) = serde_json::from_value::<Frame>(f.clone()) { c.mix.frames.push(f); } }
                c.clean();
                self.remember(&mut i, "");
                i.cfg = c; self.apply(&mut i); self.touch(&mut i); self.send_state(&i);
            }
            // Remplace d'un coup tout un bloc de réglages (préréglage, coller).
            "merge" => {
                let (id, val) = (s(m, "id").to_string(), m["v"].clone());
                let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                let mut v = serde_json::to_value(&i.cfg).map_err(|e| e.to_string())?;
                for l in ["strips", "buses"] { if let (Some(o), Some(n)) = (v[l].as_array_mut().and_then(|a| a.iter_mut().find(|e| e["id"] == id.as_str())).and_then(Value::as_object_mut), val.as_object()) { for (k, x) in n.iter().filter(|(k, _)| *k != "id") { o.insert(k.clone(), x.clone()); } } }
                let mut c: Config = serde_json::from_value(v).map_err(|_| "Valeur refusée")?;
                c.clean();
                self.remember(&mut i, "");
                i.cfg = c; self.apply(&mut i); self.touch(&mut i); self.send_state(&i);
            }
            "addStrip" => {
                let mut src: Source = serde_json::from_value(m["source"].clone()).map_err(|_| "Source invalide")?;
                // Une appli s'entend déjà en direct. Sans sortie muette, l'envoyer aussi au casque la ferait entendre deux fois.
                let app = matches!(src.kind, SourceKind::App | SourceKind::Group);
                let sink = !self.inner.lock().unwrap_or_else(|e| e.into_inner()).cfg.settings.sink.id.is_empty();
                if app { src.silence = sink; }
                // Entendue en direct : seulement si une sortie du mixeur joue sur la sortie de Windows.
                let heard = { let i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); let d = i.devices.iter().find(|d| d.output && d.default); i.cfg.mix.buses.iter().any(|b| !b.mute && b.output.kind == OutKind::Device && (b.output.id == "default" || d.is_some_and(|d| d.id == b.output.id || d.name == b.output.name))) };
                let direct = app && !sink && heard;
                let name = s(m, "name").to_string();
                let pos: Pos = serde_json::from_value(m["pos"].clone()).unwrap_or(None);
                self.edit(|x| {
                    if x.strips.len() >= MAX_STRIPS { return Err(format!("Maximum atteint : {MAX_STRIPS} sources")); }
                    let first = x.buses.first().map(|b| b.id.clone());
                    // Un micro ne part pas dans le casque par défaut : on s'entendrait en décalé.
                    let mic = src.kind == SourceKind::Device && !same_cable(&src.name, &src.name);
                    let sends = first.filter(|_| !mic && !direct).map(|b| (b, SendTo::default())).into_iter().collect();
                    let color = free_color(x);
                    if src.kind == SourceKind::Group && x.strips.iter().any(|s| s.source.kind == SourceKind::Group && s.source.id == src.id) { return Err("Ce type d'applis a déjà son entrée".into()); }
                    x.strips.push(Strip { id: new_id(), pos, name: if name.is_empty() { "Source".into() } else { name }, color, source: src, sends, ..Default::default() });
                    Ok(())
                })?;
                if direct { self.toast("info", "Tu l'entends déjà en direct, donc je ne l'ai pas reliée au casque. Relie-la au micro virtuel pour l'envoyer sur Discord."); }
            }
            "addBus" => {
                let out: Output = serde_json::from_value(m["output"].clone()).map_err(|_| "Sortie invalide")?;
                let name = s(m, "name").to_string();
                let pos: Pos = serde_json::from_value(m["pos"].clone()).unwrap_or(None);
                self.edit(|x| {
                    if x.buses.len() >= MAX_BUSES { return Err(format!("Maximum atteint : {MAX_BUSES} sorties")); }
                    let color = (0..12).rev().find(|c| x.buses.iter().all(|b| b.color != *c)).unwrap_or(0);
                    if out.kind == OutKind::Group && x.buses.iter().any(|b| b.output.kind == OutKind::Group && b.output.id == out.id) { return Err("Cette sortie générale existe déjà".into()); }
                    if out.kind == OutKind::Net && x.buses.iter().any(|b| b.output.kind == OutKind::Net && b.output.id == out.id) { return Err("Cet appareil a déjà sa sortie".into()); }
                    let limiter = Limiter { on: out.kind != OutKind::Node, ..Default::default() };
                    x.buses.push(Bus { id: new_id(), limiter, pos, name: if name.is_empty() { "Sortie".into() } else { name }, color, output: out, ..Default::default() });
                    Ok(())
                })?
            }
            // Allume ou éteint une sortie. Éteinte, elle garde tout, mais l'appareil est rendu.
            "power" => { let id = s(m, "id").to_string(); let on = { let i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); let b = i.cfg.mix.buses.iter().find(|b| b.id == id).ok_or("Cette sortie n'existe plus")?; m["on"].as_bool().unwrap_or(!b.on || i.asleep.contains_key(&id)) }; self.power(&[id], on)?; }
            // Toutes les sorties d'un nœud, ou toutes les sorties sans fil.
            "powerAll" => {
                let l: Vec<String> = { let i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); let x = &i.cfg.mix; let n = x.buses.iter().find(|b| b.id == s(m, "id"));
                    x.buses.iter().filter(|b| !b.is_node() && match n { Some(n) => n.sends.get(&b.id).is_some_and(SendTo::live), None => b.wireless() || i.devices.iter().any(|d| d.kind == "bluetooth" && d.id == b.output.id) }).map(|b| b.id.clone()).collect() };
                if l.is_empty() { return Err("Aucune sortie à allumer : tire d'abord des flèches vers tes enceintes".into()); }
                self.power(&l, m["on"].as_bool().unwrap_or(true))?;
            }
            // Cherche les appareils du réseau et les enceintes jumelées. L'interface redemande tant que son panneau est ouvert.
            "scan" => { let (net, notes) = crate::net::scan(m["deep"] == true, &self.stopping); let paired = platform::paired(); let msg = json!({"t":"net","net":net,"notes":notes,"deep":m["deep"],"paired":paired}).to_string(); if let Some(c) = self.clients.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|c| c.id == from) { let _ = c.tx.send(msg); } }
            "probe" => { let f = crate::net::probe(s(m, "host"), &self.stopping)?; let msg = json!({"t":"net","net":[f],"one":true}).to_string(); if let Some(c) = self.clients.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|c| c.id == from) { let _ = c.tx.send(msg); } self.toast("ok", "Trouvé"); }
            // Remet la sortie de Windows, et la garde ensuite.
            "keepHome" => { let (id, name) = (s(m, "id").to_string(), s(m, "name").to_string()); platform::set_default(&id)?; self.set(0, &[json!("settings"), json!("home")], json!({"id":id,"name":name}))?; let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); i.devices = platform::devices(); self.send_state(&i); }
            "btLink" => { platform::bt_link(s(m, "id"), m["on"].as_bool().unwrap_or(true))?; }
            // Volume de la télé ou de l'enceinte elle-même.
            "netVol" => { let i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); if let Some(o) = i.slots.get(s(m, "id")).filter(|_| i.cfg.mix.buses.iter().any(|b| b.id == s(m, "id"))).and_then(|n| self.sh.outputs.get(*n)) { o.ask.store(m["v"].as_i64().unwrap_or(0).clamp(0, 100) as i32, Relaxed); } }
            "duplicate" => { let id = s(m, "id"); self.edit(|x| { let n = x.strips.iter().position(|s| s.id == id).ok_or("Source introuvable")?; if x.strips.len() >= MAX_STRIPS { return Err("Maximum de sources atteint".into()); } let mut c = x.strips[n].clone(); c.id = new_id(); c.name.push_str(" (2)"); if let Some(p) = &mut c.pos { p[0] += 30.0; p[1] += 30.0; } x.strips.insert(n + 1, c); Ok(()) })? }
            "remove" => { let id = s(m, "id"); self.edit(|x| { x.strips.retain(|s| s.id != id); x.buses.retain(|b| b.id != id); Ok(()) })? }
            "move" => {
                let (id, to) = (s(m, "id"), m["to"].as_u64().unwrap_or(0) as usize);
                self.edit(|x| {
                    if let Some(n) = x.strips.iter().position(|s| s.id == id) { let e = x.strips.remove(n); let l = x.strips.len(); x.strips.insert(to.min(l), e); }
                    else if let Some(n) = x.buses.iter().position(|b| b.id == id) { let e = x.buses.remove(n); let l = x.buses.len(); x.buses.insert(to.min(l), e); }
                    Ok(())
                })?
            }
            "undo" | "redo" => {
                let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                let back = s(m, "c") == "undo";
                let Some(p) = (if back { i.undo.pop() } else { i.redo.pop() }) else { return Ok(()) };
                let cur = std::mem::replace(&mut i.cfg.mix, p);
                if back { i.redo.push(cur) } else { i.undo.push(cur) }
                i.last_key.clear();
                self.apply(&mut i); self.touch(&mut i); self.send_state(&i);
            }
            // Allume une voix sur le micro ; la même commande l'éteint. `strip` vide : le premier micro.
            "voice" => {
                let id = s(m, "id").to_string();
                let (strip, cur) = {
                    let i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                    let l = &i.cfg.mix.strips;
                    let t = l.iter().find(|x| x.id == s(m, "strip")).or(l.iter().find(|x| x.duck_key)).or(l.iter().find(|x| x.source.kind == SourceKind::Device)).ok_or("Aucun micro dans le mixeur")?;
                    if !id.is_empty() && crate::voices::find(&i.cfg.voices, &id).is_none() { return Err("Cette voix n'existe plus".into()); }
                    (t.id.clone(), t.voice.clone())
                };
                let on = m["on"].as_bool().unwrap_or(cur != id);
                if !on && cur != id { return Ok(()); }
                self.set(0, &[json!("strips"), json!(strip), json!("voice")], json!(if on { id.as_str() } else { "" }))?;
            }
            // Copie une voix pour pouvoir la modifier.
            "copyVoice" => {
                let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                if i.cfg.voices.len() >= 60 { return Err("Maximum atteint : 60 voix".into()); }
                let mut v = crate::voices::find(&i.cfg.voices, s(m, "id")).unwrap_or_default();
                let old = std::mem::replace(&mut v.id, new_id());
                v.name = if s(m, "name").trim().is_empty() { format!("{} perso", v.name) } else { s(m, "name").into() };
                let id = v.id.clone();
                i.cfg.voices.push(v);
                if let Some(x) = i.cfg.mix.strips.iter_mut().find(|x| x.id == s(m, "strip")) { if x.voice == old || old.is_empty() { x.voice = id; } }
                i.cfg.clean(); self.push_params(&i); self.touch(&mut i); self.send_state(&i);
            }
            "removeVoice" => {
                let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); let id = s(m, "id").to_string();
                i.cfg.voices.retain(|v| v.id != id);
                for x in i.cfg.mix.strips.iter_mut().filter(|x| x.voice == id) { x.voice.clear(); }
                i.cfg.hotkeys.retain(|h| h.target != id);
                self.push_params(&i); self.touch(&mut i); self.send_state(&i);
            }
            "forgetHowl" => { let i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); if let Some(m) = i.slots.get(s(m, "id")).and_then(|n| self.sh.strip_m.get(*n)) { m.forget.store(true, Relaxed); for c in &m.cuts { c.store(0, Relaxed); } } }
            "sound" => { let id = s(m, "id"); if m["down"] == false { self.sh.board.release(id); } else { self.ensure_board(); self.sh.board.press(id)?; } }
            "soundStop" => self.sh.board.stop(s(m, "id")),
            "addSounds" => {
                let d = self.music.clone();
                let v = if m["folder"] == true { self.pick(Host::PickFolder).map(|p| vec![p]) } else { let (tx, rx) = std::sync::mpsc::channel(); (self.host)(Host::PickMany(d, AUDIO.to_vec(), tx)); rx.recv().ok().flatten() };
                if let Some(v) = v { self.import_sounds(v)?; }
            }
            "removeSound" => { let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); let id = s(m, "id"); self.sh.board.stop(id); self.pre.stop(); let gone = i.cfg.sounds.iter().find(|x| x.id == id).map(|x| x.path.clone()); i.cfg.sounds.retain(|x| x.id != id); i.cfg.hotkeys.retain(|h| h.target != id);
                // La copie est effacée seulement si plus rien ne s'en sert, sauvegardes comprises.
                if let Some(p) = gone.filter(|p| Path::new(p).starts_with(self.store.bank()) && !i.cfg.sounds.iter().any(|x| x.path == *p)) { if !self.store.list().iter().any(|s| self.store.read(&s.file).is_ok_and(|c| c.sounds.iter().any(|x| x.path == p))) { let _ = std::fs::remove_file(p); } }
                self.load_bank(&mut i); self.touch(&mut i); self.send_state(&i); }
            "dupSound" => { let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); let id = s(m, "id"); let n = i.cfg.sounds.iter().position(|x| x.id == id).ok_or("Son introuvable")?; if i.cfg.sounds.len() >= 500 { return Err("Maximum atteint : 500 sons".into()); } let mut c = i.cfg.sounds[n].clone(); c.id = new_id();
                // « Garder les deux » : la copie redevient le son d'origine, et la version modifiée prend le nom de son effet.
                if m["plain"] == true { let e = s(m, "name"); let e = if e.is_empty() { "modifié" } else { e }; c.fx = None; let x = &mut i.cfg.sounds[n]; let tag = format!(" ({e})"); if !x.name.ends_with(&tag) { x.name.push_str(&tag); } i.cfg.sounds.insert(n, c); }
                else { c.name.push_str(" (2)"); i.cfg.sounds.insert(n + 1, c); } self.load_bank(&mut i); self.touch(&mut i); self.send_state(&i); }
            // Le fichier a disparu : on en choisit un autre pour ce son.
            "relinkSound" => { let id = s(m, "id").to_string(); if let Some(p) = self.pick(|tx| Host::PickOpen(self.music.clone(), AUDIO.to_vec(), tx)) {
                let bank = self.store.bank(); let _ = std::fs::create_dir_all(&bank); let to = crate::pack::free(&bank, &p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
                std::fs::copy(&p, &to).map_err(|e| format!("Copie impossible : {e}"))?;
                let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); if let Some(x) = i.cfg.sounds.iter_mut().find(|x| x.id == id) { x.path = to.to_string_lossy().into_owned(); x.origin = p.to_string_lossy().into_owned(); } self.load_bank(&mut i); self.touch(&mut i); self.send_state(&i); } }
            "openBank" => { let d = self.store.bank(); let _ = std::fs::create_dir_all(&d); (self.host)(Host::Reveal(d)); }
            // Pré-écoute : pour l'utilisateur seul.
            "listen" => {
                if !self.settings().listen.on { return Err("La pré-écoute est éteinte. Allume-la en haut de la page Sons.".into()); }
                self.pre.listen(s(m, "id"), self.ears())?;
                std::thread::sleep(Duration::from_millis(1100));
                if let Some(t) = self.pre.trouble().first() { return Err(format!("Pré-écoute, {t}")); }
            }
            "listenStop" => self.pre.stop(),
            "capStart" => {
                let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                if i.take.is_some() { return Err("Un enregistrement est déjà en cours".into()); }
                let src = s(m, "src").to_string(); let k = mask(&i, std::slice::from_ref(&src));
                if k == 0 { return Err("Choisis ce que tu veux enregistrer".into()); }
                i.take = Some(Take::start(self.sh.clone(), 1, &src)); self.sh.caps[1].post.store(k, Relaxed); self.send_state(&i);
            }
            "capStop" => {
                let t = { let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); let t = i.take.take(); self.sh.caps[1].off(); self.send_state(&i); t };
                if let Some(t) = t { std::thread::sleep(Duration::from_millis(30)); let p = t.finish(); if m["drop"] != true { self.keep(&format!("Enregistrement {}", crate::store::stamp().split_off(11)), "Mes enregistrements", capture::trim(&p))?; self.toast("ok", "Son ajouté à la banque"); } }
            }
            "replay" => {
                if !self.settings().replay.on { return Err("La mémoire des 30 dernières secondes est éteinte. Allume-la dans la page Sons.".into()); }
                let p = self.replay.take(); self.keep(&format!("Moment {}", crate::store::stamp().split_off(11)), "Mes enregistrements", capture::trim(&p))?;
                self.toast("ok", "Les 30 dernières secondes sont dans ta banque de sons");
            }
            "dim" => { let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); i.dim = m["on"].as_bool().unwrap_or(!i.dim); self.push_params(&i); self.send_state(&i); }
            "exportAll" => if let Some(p) = self.pick(|tx| Host::PickSave(format!("Sam Mix {}.{}", crate::store::stamp().split_at(10).0, crate::pack::EXT), "Export complet Sam Mix", crate::pack::EXT, tx)) {
                let cfg = self.inner.lock().unwrap_or_else(|e| e.into_inner()).cfg.clone();
                let saves = self.store.list().into_iter().filter(|s| !s.auto).filter_map(|s| Some((s.name, self.store.read(&s.file).ok()?))).collect();
                let (n, bad) = crate::pack::export(&p, &cfg, saves)?;
                self.toast(if bad > 0 { "warn" } else { "ok" }, &if bad > 0 { format!("Exporté, mais {bad} fichier(s) son introuvables") } else { format!("Tout est exporté, avec {n} fichier(s) son") });
            },
            "importAll" => if let Some(p) = self.pick(|tx| Host::PickOpen(self.music.clone(), vec![crate::pack::EXT], tx)) {
                let (mut c, saves) = crate::pack::import(&p, &self.store.bank())?;
                let have: HashSet<String> = self.store.list().into_iter().filter(|s| !s.auto).map(|s| s.name).collect();
                for (n, c) in saves { let name = (1..).map(|i| if i == 1 { n.clone() } else { format!("{n} ({i})") }).find(|n| !have.contains(n)).unwrap(); self.store.save(&name, &c)?; }
                let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                self.store.backup("Avant import", &i.cfg);
                // Ce qui tient à ce PC reste celui de ce PC.
                let old = &i.cfg.settings; c.settings.rec_folder = old.rec_folder.clone(); c.settings.autostart = old.autostart; c.settings.guide_seen = true;
                self.remember(&mut i, ""); i.cfg = c; self.load_bank(&mut i); self.apply(&mut i); self.touch(&mut i); self.send_state(&i);
                self.toast("ok", "Import terminé. Vérifie tes micros et tes sorties : ils peuvent avoir changé de nom.");
            },
            "moveSound" => { let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); let id = s(m, "id"); if let Some(n) = i.cfg.sounds.iter().position(|x| x.id == id) { let e = i.cfg.sounds.remove(n); let to = (m["to"].as_u64().unwrap_or(0) as usize).min(i.cfg.sounds.len()); i.cfg.sounds.insert(to, e); } self.touch(&mut i); self.send_state(&i); }
            // Met les sons au même volume perçu. Sans `id`, tous.
            "levelSounds" => {
                let target = m["target"].as_f64().unwrap_or(-18.0) as f32;
                let list: Vec<crate::sounds::SoundP> = { let i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); i.cfg.sounds.iter().filter(|x| s(m, "id").is_empty() || x.id == s(m, "id")).map(|x| i.cfg.sound(x)).collect() };
                let (mut ok, mut bad) = (0, 0);
                for x in list {
                    let Ok(p) = self.sh.board.bank.load(&x.path) else { bad += 1; continue };
                    let n = p.len() / 2; let e = if x.end > 0 { x.end.min(n) } else { n }; let a = x.start.min(e);
                    let g = (crate::sounds::level_gain(&p[a * 2..e * 2], target) * 10.0).round() / 10.0;
                    if let Some(y) = self.inner.lock().unwrap_or_else(|e| e.into_inner()).cfg.sounds.iter_mut().find(|y| y.id == x.id) { y.gain = g; ok += 1; }
                }
                let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                self.load_bank(&mut i); self.touch(&mut i); self.send_state(&i);
                self.toast(if bad > 0 { "warn" } else { "ok" }, &if bad > 0 { format!("{ok} sons ajustés, {bad} illisibles") } else { format!("{ok} sons au même volume") });
            }
            "wave" => {
                let id = s(m, "id").to_string();
                let path = self.inner.lock().unwrap_or_else(|e| e.into_inner()).cfg.sounds.iter().find(|x| x.id == id).map(|x| x.path.clone()).ok_or("Son introuvable")?;
                let (ms, w) = self.sh.board.bank.wave(&path).unwrap_or_default();
                if let Some(cl) = self.clients.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|c| c.id == from) { let _ = cl.tx.send(json!({"t":"wave","id":id,"ms":ms,"w":w}).to_string()); }
            }
            // Volume d'une entrée, d'une sortie ou d'une flèche (`to`) : pas en dB, ou valeur exacte.
            "volume" => {
                let (id, to) = (s(m, "id").to_string(), s(m, "to").to_string());
                let (path, cur) = {
                    let i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); let x = &i.cfg.mix;
                    if !to.is_empty() { let l = if x.strips.iter().any(|e| e.id == id) { "strips" } else { "buses" }; let v = x.strips.iter().find(|e| e.id == id).map(|e| &e.sends).or(x.buses.iter().find(|e| e.id == id).map(|e| &e.sends)).and_then(|e| e.get(&to)).ok_or("Cette flèche n'existe plus")?; (vec![json!(l), json!(id), json!("sends"), json!(to), json!("gain")], v.gain) }
                    else if let Some(e) = x.strips.iter().find(|e| e.id == id) { (vec![json!("strips"), json!(id), json!("fader")], e.fader) }
                    else { (vec![json!("buses"), json!(id), json!("fader")], x.buses.iter().find(|e| e.id == id).ok_or("Ce canal n'existe plus")?.fader) }
                };
                let v = match (m["set"].as_f64(), m["step"].as_f64()) {
                    (Some(v), _) => v as f32,
                    // Tout en bas de la course, on passe directement de « coupé » à -50 dB et inversement.
                    (_, Some(d)) => { let v = cur + d as f32; if d > 0.0 { v.max(-50.0) } else if v < -50.0 { FADER_MIN } else { v } }
                    _ => return Err("Volume invalide".into()),
                };
                self.set(0, &path, json!((v.clamp(FADER_MIN, 12.0) * 10.0).round() / 10.0))?;
            }
            // Boucle d'essai de la voix : « rec » enregistre, « play » rejoue, « stop » rend le micro.
            "trial" => { let t = &self.sh.trial; match s(m, "do") {
                "rec" => { let n = { let i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); if !i.cfg.mix.strips.iter().any(|x| x.id == s(m, "id")) { return Err("Choisis un micro".into()); } i.slots.get(s(m, "id")).copied().ok_or("Choisis un micro")? }; t.start(n, m["ms"].as_u64().unwrap_or(5000).clamp(1000, 8000) as usize); }
                "play" => { if !self.inner.lock().unwrap_or_else(|e| e.into_inner()).cfg.mix.buses.iter().any(|b| b.listen && !b.mute) { return Err("Aucune sortie n'est en mode Écoute. Appuie sur « Écoute » sous ton casque.".into()); } if !t.play() { return Err("Enregistre d'abord ta voix".into()); } }
                "dry" => t.dry.store(m["on"].as_bool().unwrap_or(false), Relaxed),
                _ => t.stop(),
            } }
            "ticks" => self.sh.ticks.store(m["on"].as_bool().unwrap_or(false), Relaxed),
            "tone" => { let i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); if let Some(n) = i.slots.get(s(m, "id")) { if let Some(t) = self.sh.tone.get(*n) { t.store(28800, Relaxed); } } }
            "play" => {
                let i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                let Some(&n) = i.slots.get(s(m, "id")) else { return Err("Lecteur introuvable".into()) };
                let Some(t) = self.sh.transport.get(n) else { return Ok(()) };
                match s(m, "do") {
                    "toggle" => { t.playing.fetch_xor(true, Relaxed); }
                    "restart" => { t.seek.store(0, Relaxed); t.playing.store(true, Relaxed); }
                    "stop" => { t.playing.store(false, Relaxed); t.seek.store(0, Relaxed); }
                    "seek" => t.seek.store(m["ms"].as_i64().unwrap_or(0).clamp(0, i32::MAX as i64) as i32, Relaxed),
                    _ => {}
                }
            }
            "pickFile" => {
                let id = s(m, "id").to_string();
                let start = self.inner.lock().unwrap_or_else(|e| e.into_inner()).cfg.mix.strips.iter().find(|s| s.id == id).map(|s| PathBuf::from(&s.source.id)).and_then(|p| p.parent().map(Path::to_path_buf)).filter(|p| p.is_dir()).unwrap_or(self.music.clone());
                if let Some(p) = self.pick(|tx| Host::PickOpen(start, AUDIO.to_vec(), tx)) {
                    let name = p.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    self.edit(|x| { let e = x.strips.iter_mut().find(|s| s.id == id).ok_or("Source introuvable")?; e.source.id = p.to_string_lossy().into_owned(); e.source.name = name; Ok(()) })?;
                }
            }
            "recStart" => {
                let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                if i.rec.is_some() { return Ok(()); }
                let id = match s(m, "bus") { "" => i.cfg.mix.buses.iter().find(|b| !b.is_node()).or(i.cfg.mix.buses.first()).map(|b| b.id.clone()).unwrap_or_default(), b => b.to_string() };
                let Some(b) = i.cfg.mix.buses.iter().find(|b| b.id == id) else { return Err("Choisis la sortie à enregistrer".into()) };
                let base = format!("{} {}", crate::store::safe_name(&b.name), stamp());
                let n = *i.slots.get(&id).ok_or("Sortie introuvable")?;
                i.rec = Some(Recorder::start(self.sh.clone(), n, &id, &self.rec_dir(&i.cfg), &base)?);
                self.send_state(&i);
            }
            "recStop" => {
                let r = self.inner.lock().unwrap_or_else(|e| e.into_inner()).rec.take();
                if let Some(r) = r { let p = r.finish(&self.sh); self.toast("ok", &format!("Enregistré : {}", p.file_name().unwrap_or_default().to_string_lossy())); }
                self.send_state(&self.inner.lock().unwrap_or_else(|e| e.into_inner()));
            }
            "openRec" => { let d = self.rec_dir(&self.inner.lock().unwrap_or_else(|e| e.into_inner()).cfg); let _ = std::fs::create_dir_all(&d); (self.host)(Host::Reveal(d)); }
            "openSaves" => { let d = self.store.saves_dir().join("manuel"); let _ = std::fs::create_dir_all(&d); (self.host)(Host::Reveal(d)); }
            "pickRecFolder" => if let Some(p) = self.pick(Host::PickFolder) { self.set(0, &[json!("settings"), json!("recFolder")], json!(p.to_string_lossy()))? },
            "openUrl" => (self.host)(Host::Url(match s(m, "u") { "cable" => "https://vb-audio.com/Cable/", "hifi" => "https://vb-audio.com/Cable/#DownloadASIOBridge", "volume" => "ms-settings:apps-volume", _ => "ms-settings:sound" })),
            "save" => {
                let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                let name = s(m, "name");
                if name.trim().is_empty() { return Err("Donne un nom à la sauvegarde".into()); }
                self.store.save(name, &i.cfg)?;
                self.touch(&mut i); self.send_state(&i);
                self.toast("ok", "Sauvegarde enregistrée");
            }
            "peek" => {
                let c = self.store.read(s(m, "file"))?;
                if let Some(cl) = self.clients.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|c| c.id == from) { let _ = cl.tx.send(format!("{{\"t\":\"peek\",\"file\":{},\"cfg\":{}}}", json!(s(m, "file")), serde_json::to_string(&c).unwrap_or_default())); }
            }
            // Charge une sauvegarde. `map` : { id de tranche ou de sortie : nouvelle source / sortie }.
            "load" => {
                let mut c = self.store.read(s(m, "file"))?;
                if let Some(map) = m["map"].as_object() {
                    for (id, v) in map {
                        if let Some(x) = c.mix.strips.iter_mut().find(|s| s.id == *id) { x.source = serde_json::from_value(v.clone()).map_err(|_| "Source invalide")?; }
                        else if let Some(b) = c.mix.buses.iter_mut().find(|b| b.id == *id) { b.output = serde_json::from_value(v.clone()).map_err(|_| "Sortie invalide")?; }
                    }
                }
                { let i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); self.store.backup("Avant chargement", &i.cfg); }
                if m["all"] == true { let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); i.cfg.hotkeys = c.hotkeys.clone(); i.cfg.sounds = c.sounds.clone(); i.cfg.voices = c.voices.clone(); i.cfg.apps = c.apps.clone(); self.load_bank(&mut i); let dev = i.cfg.settings.listen.clone(); i.cfg.settings = c.settings.clone(); if i.cfg.settings.listen.outs.is_empty() { i.cfg.settings.listen = dev; } platform::set_autostart(c.settings.autostart); }
                { let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); let ms = i.cfg.settings.fade; let old = self.now(&i); i.glide = (ms > 0.0).then(|| (old, Instant::now(), ms)); }
                self.edit(|x| { *x = c.mix; Ok(()) })?;
                *self.wake.0.lock().unwrap_or_else(|e| e.into_inner()) = true; self.wake.1.notify_all();
                self.toast("ok", "Sauvegarde chargée");
            }
            "renameSave" => {
                let new = self.store.rename(s(m, "file"), s(m, "name"))?;
                let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                for h in i.cfg.hotkeys.iter_mut().filter(|h| h.action == "load" && h.target == s(m, "file")) { h.target = new.clone(); }
                self.touch(&mut i); self.send_state(&i);
            }
            "deleteSave" => { self.store.delete(s(m, "file"))?; self.send_state(&self.inner.lock().unwrap_or_else(|e| e.into_inner())); }
            "exportSave" => { let f = s(m, "file").to_string(); let n = f.rsplit('/').next().unwrap_or("").to_string(); if let Some(p) = self.pick(|tx| Host::PickSave(n, "Sauvegarde Sam Mix", crate::store::EXT, tx)) { self.store.export(&f, &p)?; self.toast("ok", "Sauvegarde exportée"); } }
            "importSave" => { let d = self.music.clone(); if let Some(p) = self.pick(|tx| Host::PickOpen(d, vec![crate::store::EXT, "novamix"], tx)) { self.store.import(&p)?; self.send_state(&self.inner.lock().unwrap_or_else(|e| e.into_inner())); self.toast("ok", "Sauvegarde importée"); } }
            "installDeck" => match platform::install_deck() { Ok(()) => self.toast("ok", "Plugin installé. Ferme puis rouvre le logiciel Stream Deck."), Err(e) => return Err(e) },
            "restart" => { let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); i.sup.stop_all(); i.sup = Supervisor::new(self.sh.clone()); self.apply(&mut i); self.toast("ok", "Moteur audio relancé"); }
            "quit" => (self.host)(Host::Quit),
            _ => return Err("Commande inconnue".into()),
        }
        Ok(())
    }

    // ---- fils de fond -------------------------------------------------------------------------

    /// Toutes les 2 s : périphériques, applis, son direct des applis, sauvegarde automatique.
    pub fn housekeeping(self: &Arc<App>) {
        // Fait après l'ouverture de la fenêtre pour ne pas la retarder.
        if self.settings().autostart { platform::set_autostart(true); }
        { let c = self.inner.lock().unwrap_or_else(|e| e.into_inner()).cfg.clone(); self.store.backup("Au démarrage", &c); let i = self.inner.lock().unwrap_or_else(|e| e.into_inner()); self.send_state(&i); }
        let mut last_backup = Instant::now(); let mut was_def = String::new();
        let (mut n, mut mute) = (0u32, 0u32);
        while !self.stopping.load(Relaxed) {
            let seen = self.clients.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|c| c.visible);
            if n % if seen { 4 } else { 8 } == 0 {
                let (d, a) = (platform::devices(), platform::apps());
                let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                // Chaque appli entendue une fois reste dans la liste à classer, même fermée.
                let mut seen = false;
                for x in &a { if !i.cfg.apps.iter().any(|r| r.exe.eq_ignore_ascii_case(&x.exe)) { i.cfg.apps.push(AppRule { exe: x.exe.clone(), name: x.name.clone(), kind: x.kind.clone(), chosen: false }); seen = true; } }
                if seen { self.touch(&mut i); if i.apps == a && i.devices == d { self.send_state(&i); } }
                if i.devices != d || i.apps != a { i.devices = d; i.apps = a; self.send_state(&i); }
                // Une seule tentative par changement : pas de bras de fer avec Windows ni avec toi.
                let now = i.devices.iter().find(|d| d.output && d.default).map(|d| d.id.clone()).unwrap_or_default(); let back = if now != was_def { i.stray() } else { None }; was_def = now;
                drop(i);
                if let Some((was, home)) = back { match platform::set_default(&home.id) { Ok(()) => self.toast("info", &format!("Windows était passé sur {was} : je l'ai remis sur {}", home.name)), Err(_) => self.toast("warn", &format!("Windows joue directement dans {was}. Choisis {} dans ses réglages de son.", home.name)) } }
                self.route_apps(false);
            }
            {
                let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                if i.dirty.is_some_and(|t| t.elapsed() > Duration::from_millis(900)) { i.dirty = None; if let Err(e) = self.store.save_current(&i.cfg) { self.toast("error", &format!("Réglages non enregistrés : {e}")); } }
                if last_backup.elapsed() > Duration::from_secs(1800) { last_backup = Instant::now(); self.store.backup("Automatique", &i.cfg); self.send_state(&i); }
                if i.rec.as_ref().is_some_and(Recorder::failed) { if let Some(r) = i.rec.take() { r.finish(&self.sh); } self.toast("error", "Enregistrement arrêté : le disque est plein ou inaccessible"); self.send_state(&i); }
            }
            {
                // Une sortie sans fil a rendu son appareil : elle ne repart qu'à la demande.
                let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                let l: Vec<(String, String, String)> = i.cfg.mix.buses.iter().filter_map(|b| { let o = self.sh.outputs.get(*i.slots.get(&b.id)?)?; (b.output.kind == OutKind::Net && o.tired.swap(false, Relaxed)).then(|| (b.id.clone(), b.name.clone(), o.get().1)) }).collect();
                if !l.is_empty() { for (id, name, why) in l { self.toast(if why.starts_with("Rendue") || why.starts_with("Arrêtée") { "info" } else { "warn" }, &format!("{name} : {why}")); i.asleep.insert(id, why); } self.apply(&mut i); self.send_state(&i); }
            }
            // Fenêtre ouverte mais page muette depuis 10 s : son affichage est tombé.
            // Plus personne devant : la boucle d'essai et les tics s'arrêtent, le micro revient aux autres.
            if mute == 6 { self.sh.trial.stop(); self.sh.ticks.store(false, Relaxed); }
            if seen { mute = 0; } else { mute += 1; if mute % 20 == 0 { (self.host)(Host::Lost); } }
            n += 1;
            crate::backend::nap(&self.stopping, 500);
        }
    }
    /// Envoie le son direct des applis marquées « couper le direct » vers la sortie muette, et le rend aux autres.
    fn route_apps(&self, release: bool) {
        let (want, mut routed, sink) = {
            let i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let sink = i.cfg.settings.sink.clone();
            let id = i.devices.iter().find(|d| d.output && d.id == sink.id).or(i.devices.iter().find(|d| d.output && !sink.name.is_empty() && d.name == sink.name)).map(|d| d.id.clone());
            let want: HashSet<String> = if release || id.is_none() { HashSet::new() } else {
                let rules = i.cfg.rules();
                let groups: HashSet<&str> = i.cfg.mix.strips.iter().filter(|s| s.source.kind == SourceKind::Group && s.source.silence).map(|s| s.source.id.as_str()).collect();
                let one = i.cfg.mix.strips.iter().filter(|s| s.source.kind == SourceKind::App && s.source.silence).map(|s| s.source.id.to_lowercase());
                one.chain(i.apps.iter().filter(|a| !rules.alone.contains(&a.exe.to_lowercase()) && { let k = rules.chosen.get(&a.exe.to_lowercase()).unwrap_or(&a.kind).as_str(); groups.contains(if rules.groups.contains(k) { k } else { crate::apps::PC }) }).map(|a| a.exe.to_lowercase())).collect()
            };
            (want, i.routed.clone(), id)
        };
        let before = routed.clone();
        for e in &want {
            match platform::route_app(e, sink.as_deref()) {
                Some(true) => { routed.insert(e.clone()); }
                Some(false) => { if self.refused.lock().unwrap_or_else(|e| e.into_inner()).insert(e.clone()) { self.toast("warn", &format!("Windows n'a pas voulu couper le son direct de {e}. Fais-le à la main : Paramètres > Son > Mélangeur de volume, puis choisis la sortie muette pour cette appli.")); } }
                None => {}
            }
        }
        let gone: Vec<String> = routed.difference(&want).cloned().collect();
        for e in gone { if platform::route_app(&e, None) == Some(true) { routed.remove(&e); } }
        if routed != before {
            let _ = std::fs::write(self.store.dir.join("routage.json"), serde_json::to_string(&routed).unwrap_or_default());
            self.inner.lock().unwrap_or_else(|e| e.into_inner()).routed = routed;
        }
    }

    /// 30 fois par seconde : vumètres et spectre. 2 fois par seconde : état des périphériques.
    pub fn meters(self: &Arc<App>) {
        const N: usize = 4096;
        let fft = rustfft::FftPlanner::<f32>::new().plan_fft_forward(N);
        let win: Vec<f32> = (0..N).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos()).collect();
        let mut hold = [vec![-120.0f32; 120], vec![-120.0f32; 120]];
        let db = |x: f32| if x < 1e-5 { -100.0 } else { (200.0 * x.log10()).round() / 10.0 };
        let r1 = |x: f32| (x * 10.0).round() / 10.0;
        let mut was_playing: Vec<String> = vec![];
        let (mut tick, mut tap_was) = (0u64, 0);
        let mut next = Instant::now();
        while !self.stopping.load(Relaxed) {
            // Personne ne regarde : 10 réveils par seconde suffisent pour les touches du Stream Deck.
            let seen = self.clients.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|c| c.visible);
            next += Duration::from_micros(if seen { 33_333 } else { 100_000 });
            match next.checked_duration_since(Instant::now()) { Some(d) => std::thread::sleep(d), None => next = Instant::now() }
            let now: Vec<String> = { let mut v: Vec<String> = self.sh.board.playing().into_iter().map(|p| p.0).collect(); v.sort(); v.dedup(); v };
            if now != was_playing { self.send(&json!({"t":"deck","pl":now}).to_string(), 0); was_playing = now; }
            if !self.clients.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|c| c.visible) { continue; }
            tick += 1;
            let (strips, buses, tap) = {
                let i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                let g = |id: &String| i.slots.get(id).map(|n| (id.clone(), *n));
                (i.cfg.mix.strips.iter().filter_map(|s| g(&s.id)).collect::<Vec<_>>(), i.cfg.mix.buses.iter().filter_map(|b| g(&b.id)).collect::<Vec<_>>(), i.tap.clone())
            };
            let ms: HashMap<_, _> = strips.iter().map(|(id, n)| { let m = &self.sh.strip_m[*n]; (id, [db(m.pre[0].take()), db(m.pre[1].take()), db(m.post[0].take()), db(m.post[1].take()), r1(m.gate.take()), r1(m.comp.take()), r1(m.deess.take()), r1(m.duck.take()), r1(f32::from_bits(m.level.load(Relaxed))), db(m.comp_in.take()), r1(f32::from_bits(m.aec.load(Relaxed)))]) }).collect();
            let mb: HashMap<_, _> = buses.iter().map(|(id, n)| { let m = &self.sh.bus_m[*n]; (id, [db(m.post[0].take()), db(m.post[1].take()), r1(m.lim.take()), r1(m.comp.take()), r1(f32::from_bits(m.lufs.load(Relaxed))), db(m.comp_in.take())]) }).collect();
            let mut o = json!({"t":"m","s":ms,"b":mb,"pl":self.sh.board.playing(),"pp":self.pre.board.playing()});
            { let t = &self.sh.trial; let (k, n) = (t.state.load(Relaxed), t.strip.load(Relaxed)); if k > 0 { if let Some((id, _)) = strips.iter().find(|x| x.1 == n) { o["tr"] = json!([k, id, t.pos.load(Relaxed) / 48, t.len.load(Relaxed) / 48, t.dry.load(Relaxed)]); } else { t.stop(); } } }
            if let Some((id, sel)) = tap {
                if sel != tap_was { hold.iter_mut().for_each(|h| h.fill(-120.0)); tap_was = sel; }
                let mut sp = vec![];
                for (t, h) in self.sh.taps.iter().zip(hold.iter_mut()) { sp.push(spectrum(t, &*fft, &win, h)); }
                o["fft"] = json!({"id":id,"pre":sp[0],"post":sp[1],"dyn":self.sh.dynamics.iter().map(|d| r1(f32::from_bits(d.load(Relaxed)))).collect::<Vec<_>>()});
            }
            self.pump(&o.to_string());
            if tick % 15 == 1 {
                let st = |s: &crate::shared::Slot| { let (a, b) = s.get(); json!([a, b, s.drops.load(Relaxed), s.latency.load(Relaxed) as f32 / 10.0]) };
                let mut dev = serde_json::Map::new();
                let mut play = serde_json::Map::new();
                let mut cuts = serde_json::Map::new();
                for (id, n) in &strips { dev.insert(id.clone(), st(&self.sh.inputs[*n])); let c = self.sh.strip_m[*n].read_cuts(); if !c.is_empty() { cuts.insert(id.clone(), json!(c)); } let t = &self.sh.transport[*n]; play.insert(id.clone(), json!([t.playing.load(Relaxed), t.pos.load(Relaxed), t.len.load(Relaxed)])); }
                for (id, n) in &buses { let o = &self.sh.outputs[*n]; let mut v = st(o); v.as_array_mut().unwrap().push(json!(o.volume.load(Relaxed))); dev.insert(id.clone(), v); }
                let rec = self.inner.lock().unwrap_or_else(|e| e.into_inner()).rec.as_ref().map(|r| r.frames.load(Relaxed) / 48000);
                self.pump(&json!({"t":"st","dev":dev,"play":play,"cuts":cuts,"rec":rec,"take":self.inner.lock().unwrap_or_else(|e| e.into_inner()).take.as_ref().map(|t| t.data.lock().unwrap_or_else(|e| e.into_inner()).len() / 96_000),"load":(self.sh.load.take() * 100.0).round(),"late":self.sh.late.load(Relaxed)}).to_string());
            }
        }
    }
    fn pump(&self, m: &str) { self.clients.lock().unwrap_or_else(|e| e.into_inner()).retain(|c| !c.visible || c.tx.send(m.to_string()).is_ok()); }

    pub fn shutdown(&self) {
        if self.stopping.swap(true, Relaxed) { return; }
        let _ = std::fs::remove_file(self.store.dir.join("liaison.json"));
        self.route_apps(true);
        self.pre.close();
        let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(r) = i.rec.take() { r.finish(&self.sh); }
        let _ = self.store.save_current(&i.cfg);
        i.sup.stop_all();
        self.sh.stop.store(true, Relaxed);
    }
}

/// Spectre en 120 points, de 20 Hz à 20 kHz, espacés comme l'oreille (échelle logarithmique).
fn spectrum(t: &Tap, fft: &dyn rustfft::Fft<f32>, win: &[f32], hold: &mut [f32]) -> Vec<i32> {
    use rustfft::num_complex::Complex;
    let n = win.len();
    let mut x = vec![0.0; n];
    t.read(&mut x);
    let mut b: Vec<Complex<f32>> = x.iter().zip(win).map(|(a, w)| Complex::new(a * w, 0.0)).collect();
    fft.process(&mut b);
    let mag = |k: usize| b[k.min(n / 2 - 1)].norm() * 4.0 / n as f32;
    let pts = hold.len();
    let f = |i: f32| 20.0 * 1000f32.powf(i / (pts - 1) as f32) / 48000.0 * n as f32;
    (0..pts).map(|i| {
        let (lo, hi, c) = (f(i as f32 - 0.5), f(i as f32 + 0.5), f(i as f32));
        let v = if hi - lo < 1.5 { let k = c.floor(); mag(k as usize) * (1.0 - (c - k)) + mag(k as usize + 1) * (c - k) } else { (lo.ceil() as usize..=hi.floor() as usize).map(mag).fold(0.0, f32::max) };
        let d = 20.0 * v.max(1e-6).log10();
        hold[i] = if d > hold[i] { hold[i] + (d - hold[i]) * 0.6 } else { (hold[i] - 1.6).max(d) };
        hold[i].round() as i32
    }).collect()
}

/// Tranches (bits 0 à 15) et sorties (bits 16 à 29) désignées par leurs identifiants.
fn mask(i: &Inner, ids: &[String]) -> u32 { ids.iter().filter_map(|id| i.slots.get(id).map(|n| 1u32 << if i.cfg.mix.buses.iter().any(|b| b.id == *id) { 16 + n } else { *n })).fold(0, |a, b| a | b) }
/// Ce que l'on entend, plus sa propre voix si elle n'y est pas déjà.
fn replay_guess(m: &Mix) -> Vec<String> {
    let bus = m.buses.iter().find(|b| b.listen).or(m.buses.iter().find(|b| !b.is_node())).or(m.buses.first());
    let mic = m.strips.iter().find(|s| s.source.kind == SourceKind::Device).filter(|s| !bus.is_some_and(|b| s.sends.get(&b.id).is_some_and(|x| x.on && !x.mute)));
    bus.map(|b| b.id.clone()).into_iter().chain(mic.map(|s| s.id.clone())).collect()
}
/// Au départ, la pré-écoute sort sur les sorties d'écoute et sur les enceintes SC3 si elles sont branchées.
fn listen_guess(c: &Config, dev: &[DeviceInfo]) -> Vec<Sink> {
    let mut v: Vec<Sink> = c.mix.buses.iter().filter(|b| b.listen && b.output.kind == OutKind::Device).map(|b| Sink { id: b.output.id.clone(), name: b.output.name.clone() }).collect();
    let sc3 = |n: &str| n.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>().contains("sc3");
    for d in dev.iter().filter(|d| d.output && sc3(&d.name)) { if !v.iter().any(|x| x.id == d.id || x.id == "default" && d.default) { v.push(Sink { id: d.id.clone(), name: d.name.clone() }); } }
    if v.is_empty() { v.push(Sink { id: "default".into(), name: "Sortie par défaut de Windows".into() }); }
    v
}

/// Premier lancement : le micro par défaut, une sortie d'écoute, et le micro virtuel si un câble est déjà là.
fn first_config(dev: &[DeviceInfo]) -> Config {
    let cable = dev.iter().find(|d| d.output && d.name.to_lowercase().contains("cable") && !d.name.to_lowercase().contains("hi-fi"));
    let mut buses = vec![Bus { id: new_id(), name: "Casque".into(), color: 5, listen: true, output: Output { kind: OutKind::Device, id: "default".into(), name: "Sortie par défaut de Windows".into(), ..Default::default() }, ..Default::default() }];
    buses.push(Bus { id: new_id(), name: "Micro virtuel".into(), color: 3, output: cable.map(|d| Output { kind: OutKind::Device, id: d.id.clone(), name: d.name.clone(), ..Default::default() }).unwrap_or_default(), ..Default::default() });
    let v = buses[1].id.clone();
    let band = |kind, freq, gain, q, slope| Band { on: true, kind, freq, gain, q, slope, ..Default::default() };
    let mic = Strip {
        id: new_id(), name: "Micro".into(), color: 0, duck_key: true,
        source: Source { kind: SourceKind::Device, id: "default".into(), name: "Micro par défaut de Windows".into(), ..Default::default() },
        sends: [(v, SendTo::default())].into(),
        eq: EqC { on: true, bands: vec![band(BandKind::LowCut, 80.0, 0.0, 0.707, 24), band(BandKind::Bell, 250.0, 0.0, 1.0, 12), band(BandKind::Bell, 3500.0, 0.0, 0.9, 12), band(BandKind::HighShelf, 10000.0, 0.0, 0.707, 12)] },
        ..Default::default()
    };
    let sink = dev.iter().find(|d| d.output && d.name.to_lowercase().contains("hi-fi cable")).map(|d| Sink { id: d.id.clone(), name: d.name.clone() }).unwrap_or_default();
    Config { version: 3, mix: Mix { strips: vec![mic], buses, ..Default::default() }, settings: Settings { sink, ..Default::default() }, ..Default::default() }
}
