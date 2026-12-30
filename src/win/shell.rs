//! Fenêtre, icône près de l'horloge, boîtes de dialogue, instance unique.
use super::wide;
use crate::app::{App, Host};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tao::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop, EventLoopBuilder, EventLoopProxy};
use tao::platform::run_return::EventLoopExtRunReturn;
use tao::platform::windows::{EventLoopBuilderExtWindows, WindowExtWindows};
use tao::window::{Icon, Window, WindowBuilder};
use tray_icon::{menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem}, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, SetForegroundWindow, MB_ICONERROR, SW_SHOWNORMAL};
use wry::{MemoryUsageLevel, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};
use std::time::{Duration, Instant};

/// Edge ouvre beaucoup de choses inutiles ici : page de rechange, traduction, extensions, réseau et son à part.
const LIGHT: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,SpareRendererForSitePerProcess,Translate,OptimizationHints,MediaRouter,BackForwardCache,AudioServiceOutOfProcess,UseEcoQoSForBackgroundProcess,IntensiveWakeUpThrottling --disable-renderer-backgrounding --disable-background-timer-throttling --enable-features=NetworkServiceInProcess2 --renderer-process-limit=1 --disable-extensions --disable-component-update --disable-background-networking --disable-sync --disable-domain-reliability --js-flags=\"--max-semi-space-size=1 --optimize-for-size\"";
/// Fenêtre fermée ou réduite depuis ce temps : l'affichage quitte la mémoire, seul le moteur audio reste.
const LEAVE_TRAY: Duration = Duration::from_secs(15);
const LEAVE_MIN: Duration = Duration::from_secs(60);
const ICON: &[u8] = include_bytes!("../../assets/icon-64.rgba");

pub fn error_box(t: &str) { unsafe { MessageBoxW(None, PCWSTR(wide(t).as_ptr()), windows::core::w!("Sam Mix"), MB_ICONERROR); } }
pub fn open(target: &str) { unsafe { ShellExecuteW(None, windows::core::w!("open"), PCWSTR(wide(target).as_ptr()), None, None, SW_SHOWNORMAL); } }

/// Instance unique. Faux si Sam Mix tourne déjà : on lui demande alors de s'afficher (ou de se fermer).
pub fn single(quit: bool) -> bool {
    unsafe {
        let m = CreateMutexW(None, false, windows::core::w!("SamMix-instance"));
        let first = GetLastError() != ERROR_ALREADY_EXISTS;
        if first && !quit { std::mem::forget(m); return true; }
        // Notre propre poignée ne doit pas faire croire que l'autre instance tourne encore.
        if let Ok(m) = m { let _ = CloseHandle(m); }
        if !first { if let Ok(e) = OpenEventW(EVENT_MODIFY_STATE, false, if quit { windows::core::w!("SamMix-quit") } else { windows::core::w!("SamMix-show") }) { let _ = SetEvent(e); } }
        false
    }
}
/// Attend (10 s au plus) que l'autre instance soit fermée. Sert à l'installateur.
pub fn wait_gone() -> bool {
    for _ in 0..100 {
        unsafe { match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, windows::core::w!("SamMix-instance")) { Ok(h) => { let _ = CloseHandle(h); } Err(_) => return true } }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

pub struct Ui { ev: EventLoop<Host>, proxy: EventLoopProxy<Host> }
impl Ui {
    pub fn new() -> Ui {
        let ev = EventLoopBuilder::<Host>::with_user_event().with_theme(Some(tao::window::Theme::Dark)).build();
        let proxy = ev.create_proxy();
        Ui { ev, proxy }
    }
    pub fn host(&self) -> crate::app::HostFn {
        let p = Mutex::new(self.proxy.clone());
        let q = p.lock().unwrap_or_else(|e| e.into_inner()).clone();
        std::thread::spawn(move || unsafe {
            let (Ok(s), Ok(e)) = (CreateEventW(None, false, false, windows::core::w!("SamMix-show")), CreateEventW(None, false, false, windows::core::w!("SamMix-quit"))) else { return };
            loop { let r = WaitForMultipleObjects(&[s, e], false, INFINITE); if q.send_event(if r == WAIT_OBJECT_0 { Host::Show } else { Host::Quit }).is_err() { return; } }
        });
        Box::new(move |h| { let _ = p.lock().unwrap_or_else(|e| e.into_inner()).send_event(h); })
    }

    pub fn run(mut self, ready: crate::server::Ready, url: String, dir: PathBuf, hidden: bool) {
        let wait = |r: &crate::server::Ready| -> Arc<App> { loop { if let Some(a) = r.get() { return a.clone(); } std::thread::sleep(std::time::Duration::from_millis(2)); } };
        let icon = Icon::from_rgba(ICON.to_vec(), 64, 64).ok();
        let win = match WindowBuilder::new().with_title("Sam Mix").with_inner_size(LogicalSize::new(1320.0, 820.0)).with_min_inner_size(LogicalSize::new(980.0, 640.0)).with_window_icon(icon).with_visible(false).with_background_color((32, 36, 43, 255)).build(&self.ev) {
            Ok(w) => w,
            Err(e) => { error_box(&format!("Impossible d'ouvrir la fenêtre : {e}")); wait(&ready).shutdown(); return; }
        };
        restore(&win, &dir);
        unsafe {
            let h = HWND(win.hwnd() as *mut _);
            let (dark, col) = (1i32, 0x002B2420u32);
            let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as *const _, 4);
            let _ = DwmSetWindowAttribute(h, DWMWA_CAPTION_COLOR, &col as *const _ as *const _, 4);
        }
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or(dir.clone()).join("Sam Mix");
        let base = url.split("/?").next().unwrap_or("").to_string() + "/";
        let make = { let (r, url, dir) = (ready.clone(), url.clone(), dir.clone()); move |win: &Window| {
            let gpu = dir.join(crate::app::GPU_FLAG).exists();
            // Deux modes, deux dossiers : Edge refuse d'ouvrir le même avec d'autres options.
            let mut ctx = WebContext::new(Some(local.join(if gpu { "affichage" } else { "affichage-leger" })));
            let (r, base) = (r.clone(), base.clone());
            let args = if gpu { LIGHT.to_string() } else { format!("{LIGHT} --disable-gpu") };
            WebViewBuilder::new_with_web_context(&mut ctx).with_additional_browser_args(args).with_url(&url).with_background_color((32, 36, 43, 255)).with_devtools(false).with_drag_drop_handler(move |e| { if let wry::DragDropEvent::Drop { paths, .. } = e { if let Some(a) = r.get().cloned() { std::thread::spawn(move || a.dropped(paths)); } } true }).with_browser_accelerator_keys(false).with_navigation_handler(move |u| u.starts_with(&base)).build(win).ok()
        } };
        let hidden = hidden;
        // Démarrage caché : l'affichage n'est même pas chargé.
        let mut view: Option<WebView> = if hidden { None } else { make(&win) };
        // Composant d'affichage de Windows absent : l'interface s'ouvre dans une fenêtre Edge, le son marche pareil.
        let mut edge = view.is_none() && !hidden;
        if edge { open(&format!("microsoft-edge:{url}")); }
        let tray = tray(&self.proxy);
        // Le moteur s'est préparé pendant que la fenêtre se construisait.
        let app = wait(&ready);
        if !hidden && app.settings().start_hidden { view = None; } else if view.is_some() { win.set_visible(true); win.set_focus(); }
        // Fenêtre cachée ou réduite : l'affichage s'arrête tout de suite, puis quitte la mémoire. Le son continue.
        let mut away: Option<Instant> = None;
        let a = app.clone();
        self.ev.run_return(move |e, _, flow| {
            let _keep = &tray;
            if away.is_some_and(|t| Instant::now() >= t) { away = None; view = None; }
            *flow = away.map_or(ControlFlow::Wait, ControlFlow::WaitUntil);
            let mut sleep = |v: &Option<WebView>, after: Duration| { if let Some(v) = v { let _ = v.set_visible(false); let _ = v.set_memory_usage_level(MemoryUsageLevel::Low); away = Some(Instant::now() + after); *flow = ControlFlow::WaitUntil(Instant::now() + after); } };
            match e {
                Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => { remember(&win, &dir); if a.settings().close_to_tray && tray.is_some() { sleep(&view, LEAVE_TRAY); win.set_visible(false); } else { *flow = ControlFlow::Exit; } }
                Event::WindowEvent { event: WindowEvent::Resized(_), .. } => if win.is_visible() && !edge {
                    if win.is_minimized() { sleep(&view, LEAVE_MIN); }
                    else { away = None; *flow = ControlFlow::Wait; if view.is_none() { view = make(&win); } if let Some(v) = &view { let _ = v.set_visible(true); let _ = v.set_memory_usage_level(MemoryUsageLevel::Normal); } }
                },
                Event::UserEvent(Host::Show) => {
                    if !edge && view.is_none() { view = make(&win); if view.is_none() { std::thread::sleep(Duration::from_millis(700)); view = make(&win); } edge = view.is_none(); }
                    if edge { open(&format!("microsoft-edge:{url}")); return; }
                    away = None; *flow = ControlFlow::Wait; win.set_visible(true); win.set_minimized(false);
                    if let Some(v) = &view { let _ = v.set_visible(true); let _ = v.set_memory_usage_level(MemoryUsageLevel::Normal); }
                    win.set_focus(); unsafe { let _ = SetForegroundWindow(HWND(win.hwnd() as *mut _)); }
                }
                Event::UserEvent(Host::Redraw) => if view.is_some() { view = None; view = make(&win); },
                Event::UserEvent(Host::Lost) => if !edge && away.is_none() && win.is_visible() && !win.is_minimized() { view = None; view = make(&win); },
                Event::UserEvent(Host::Quit) => { if win.is_visible() { remember(&win, &dir); } *flow = ControlFlow::Exit; }
                Event::UserEvent(h) => dialog(h, win.hwnd()),
                _ => {}
            }
        });
        app.shutdown();
    }
}

fn tray(p: &EventLoopProxy<Host>) -> Option<TrayIcon> {
    let menu = Menu::new();
    let (show, quit) = (MenuItem::new("Ouvrir Sam Mix", true, None), MenuItem::new("Quitter", true, None));
    menu.append_items(&[&show, &PredefinedMenuItem::separator(), &quit]).ok()?;
    let (q, id) = (p.clone(), quit.id().clone());
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| { let _ = q.send_event(if e.id == id { Host::Quit } else { Host::Show }); }));
    let q = p.clone();
    TrayIconEvent::set_event_handler(Some(move |e| if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e { let _ = q.send_event(Host::Show); }));
    TrayIconBuilder::new().with_menu(Box::new(menu)).with_menu_on_left_click(false).with_tooltip("Sam Mix").with_icon(tray_icon::Icon::from_rgba(ICON.to_vec(), 64, 64).ok()?).build().ok()
}

struct Owner(isize);
impl raw_window_handle::HasWindowHandle for Owner {
    fn window_handle(&self) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        let h = raw_window_handle::Win32WindowHandle::new(std::num::NonZeroIsize::new(self.0).ok_or(raw_window_handle::HandleError::Unavailable)?);
        Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(h.into()) })
    }
}
impl raw_window_handle::HasDisplayHandle for Owner { fn display_handle(&self) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> { Ok(raw_window_handle::DisplayHandle::windows()) } }

fn dialog(h: Host, hwnd: isize) {
    std::thread::spawn(move || {
        let d = rfd::FileDialog::new().set_parent(&Owner(hwnd));
        match h {
            Host::PickOpen(dir, ext, tx) => { let _ = tx.send(d.set_directory(dir).add_filter("Fichiers compatibles", &ext).pick_file()); }
            Host::PickMany(dir, ext, tx) => { let _ = tx.send(d.set_directory(dir).add_filter("Fichiers audio", &ext).pick_files()); }
            Host::PickSave(name, label, ext, tx) => { let _ = tx.send(d.set_file_name(name).add_filter(label, &[ext]).save_file()); }
            Host::PickFolder(tx) => { let _ = tx.send(d.pick_folder()); }
            Host::Reveal(p) => open(&p.to_string_lossy()),
            Host::Url(u) => open(u),
            Host::Show | Host::Quit | Host::Redraw | Host::Lost => {}
        }
    });
}

fn remember(w: &Window, dir: &Path) {
    let (s, p) = (w.inner_size(), w.outer_position().unwrap_or_default());
    let max = w.is_maximized();
    if w.is_minimized() { return; }
    let _ = std::fs::write(dir.join("fenetre.json"), serde_json::json!([s.width, s.height, p.x, p.y, max]).to_string());
}
fn restore(w: &Window, dir: &Path) {
    let Some(v) = std::fs::read_to_string(dir.join("fenetre.json")).ok().and_then(|s| serde_json::from_str::<(u32, u32, i32, i32, bool)>(&s).ok()) else { return };
    if v.4 { w.set_maximized(true); return; }
    // Position gardée seulement si elle tombe encore sur un écran branché.
    if w.available_monitors().any(|m| { let (p, s) = (m.position(), m.size()); v.2 + 100 > p.x && v.2 + 100 < p.x + s.width as i32 && v.3 >= p.y - 8 && v.3 + 40 < p.y + s.height as i32 }) {
        w.set_inner_size(PhysicalSize::new(v.0, v.1));
        w.set_outer_position(PhysicalPosition::new(v.2, v.3));
    }
}
