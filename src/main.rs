#![cfg_attr(windows, windows_subsystem = "windows")]
use sam_mix::{app::App, backend::platform, server, shared::Shared};
use std::path::PathBuf;
use std::sync::Arc;

fn env_dir(k: &str) -> PathBuf { std::env::var_os(k).map(PathBuf::from).unwrap_or_else(|| ".".into()) }

type Boot = (sam_mix::server::Ready, String);
/// Ouvre le serveur puis prépare le moteur en parallèle.
fn launch(dir: PathBuf, host: sam_mix::app::HostFn) -> std::io::Result<Boot> {
    let t0 = std::time::Instant::now();
    let ready = sam_mix::server::Ready::default();
    let t = server::token();
    let port = server::start(ready.clone(), t.clone())?;
    let url = format!("http://127.0.0.1:{port}/?t={t}");
    let slot = ready.clone();
    std::thread::Builder::new().name("depart".into()).spawn(move || {
        let sh = Arc::new(Shared::new());
        let e = sh.clone();
        std::thread::Builder::new().name("moteur".into()).stack_size(4 << 20).spawn(move || platform::dsp_loop(e)).expect("fil audio");
        let home = env_dir(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
        let app = App::new(sh, dir, home.join("Music"), host, t0);
        app.announce(port, &t);
        for f in [App::housekeeping as fn(&Arc<App>), App::meters, App::glide, App::remember_sound] { let a = app.clone(); std::thread::spawn(move || {
            // Une erreur dans une tâche de fond ne doit pas l'arrêter pour toujours.
            while std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&a))).is_err() { std::thread::sleep(std::time::Duration::from_millis(300)); }
        }); }
        #[cfg(windows)]
        { let a = app.clone(); std::thread::spawn(move || sam_mix::win::hotkeys::run(a)); }
        let _ = slot.set(app);
    })?;
    Ok((ready, url))
}

/// Mode de test sans fenêtre : l'adresse est écrite dans un fichier.
fn headless(dir: PathBuf) {
    let (tx, rx) = std::sync::mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let (ready, url) = launch(dir.clone(), Box::new(move |h| {
        use sam_mix::app::Host::*;
        // Pour les tests : les boîtes de dialogue répondent avec le contenu de SAM_MIX_PICK.
        let pick = || std::fs::read_to_string(std::env::var_os("SAM_MIX_PICK").unwrap_or_default()).ok().map(|s| s.lines().map(PathBuf::from).collect::<Vec<_>>());
        match h {
            Quit => { let _ = tx.lock().unwrap_or_else(|e| e.into_inner()).send(()); }
            PickOpen(_, _, t) | PickSave(_, _, _, t) | PickFolder(t) => { let _ = t.send(pick().and_then(|v| v.into_iter().next())); }
            PickMany(_, _, t) => { let _ = t.send(pick()); }
            _ => {}
        }
    })).expect("démarrage");
    let app = loop { if let Some(a) = ready.get() { break a.clone(); } std::thread::sleep(std::time::Duration::from_millis(2)); };
    std::fs::write(dir.join("url.txt"), url).unwrap();
    // Test de la relance automatique : SAM_MIX_FALL = secondes avant un vrai plantage.
    #[cfg(windows)]
    if let Some(n) = std::env::var("SAM_MIX_FALL").ok().and_then(|v| v.parse().ok()) { std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_secs(n)); sam_mix::win::crash::fall() }); }
    let _ = rx.recv();
    app.shutdown();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = std::env::var_os("SAM_MIX_DIR").map(PathBuf::from).unwrap_or_else(|| env_dir(if cfg!(windows) { "APPDATA" } else { "HOME" }).join("Sam Mix"));
    let _ = sam_mix::sounds::SPOOL.set(match std::env::var_os("LOCALAPPDATA") { Some(l) if std::env::var_os("SAM_MIX_DIR").is_none() => PathBuf::from(l).join("Sam Mix"), _ => dir.clone() }.join("sons-prets"));
    #[cfg(windows)]
    {
        use sam_mix::win::{audio, policy, shell};
        match args.first().map(String::as_str) {
            Some("--route") => { let ok = args.get(1).and_then(|p| p.parse().ok()).is_some_and(|p| policy::set_output(p, args.get(2).map_or("", |s| s)).is_ok()); std::process::exit(!ok as i32) }
            Some("--default") => { std::process::exit(!args.get(1).is_some_and(|d| audio::set_default_here(d).is_ok()) as i32) }
            Some("--quit") => { shell::single(true); std::process::exit(!shell::wait_gone() as i32) }
            Some("--no-autostart") => { audio::set_autostart(false); return; }
            _ => {}
        }
        let log = dir.join("journal.txt");
        if std::fs::metadata(&log).is_ok_and(|m| m.len() > 200_000) { let _ = std::fs::rename(&log, dir.join("journal ancien.txt")); }
        sam_mix::win::crash::guard(log.clone());
        let again = args.iter().any(|a| a == "--after-crash"); if again { shell::wait_gone(); }
        std::panic::set_hook(Box::new(move |i| { use std::io::Write; if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&log) { let _ = writeln!(f, "{} {i}", sam_mix::store::stamp()); } }));
        if args.iter().any(|a| a == "--headless") { audio::full_speed(); return headless(dir); }
        if !shell::single(false) { return; }
        audio::full_speed();
        let ui = shell::Ui::new();
        match launch(dir.clone(), ui.host()) {
            Ok((ready, url)) => ui.run(ready, url, dir, again || args.iter().any(|a| a == "--hidden")),
            Err(e) => shell::error_box(&format!("Sam Mix n'a pas pu démarrer : {e}")),
        }
    }
    #[cfg(not(windows))]
    { let _ = args; headless(dir); }
}
