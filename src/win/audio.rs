//! Son sous Windows : WASAPI en mode partagé, piloté par événements.
use super::{take, wide};
use crate::backend::*;
use crate::engine::Engine;
use crate::shared::{Shared, Slot, State};
use std::collections::{HashMap, HashSet};
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::{implement, Interface, Ref, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Com::StructuredStorage::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::Variant::VT_BLOB;

const FLOAT: u16 = 3;
const EXT: u16 = 0xFFFE;

/// Faux si le fil avait déjà son propre mode COM : dans ce cas, rien à défaire à la fin (sinon la fenêtre perdrait COM et planterait).
pub struct Com(bool);
impl Com { pub fn new() -> Com { Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() }) } }
impl Default for Com { fn default() -> Self { Self::new() } }
impl Drop for Com { fn drop(&mut self) { if self.0 { unsafe { CoUninitialize() } } } }

struct Event(HANDLE);
impl Event { fn new() -> windows::core::Result<Event> { unsafe { Ok(Event(CreateEventW(None, false, false, PCWSTR::null())?)) } } }
impl Drop for Event { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.0); } } }

/// Priorité « audio pro » pour le fil courant.
struct Mmcss(HANDLE);
impl Mmcss { fn new() -> Mmcss { let mut i = 0; unsafe { Mmcss(AvSetMmThreadCharacteristicsW(windows::core::w!("Pro Audio"), &mut i).unwrap_or_default()) } } }
impl Drop for Mmcss { fn drop(&mut self) { if !self.0.is_invalid() { unsafe { let _ = AvRevertMmThreadCharacteristics(self.0); } } } }

fn explain(e: windows::core::Error) -> Fail {
    let c = e.code();
    match c {
        AUDCLNT_E_DEVICE_INVALIDATED | AUDCLNT_E_RESOURCES_INVALIDATED => Fail(State::Missing, "Périphérique débranché, reprise automatique".into()),
        AUDCLNT_E_DEVICE_IN_USE | AUDCLNT_E_EXCLUSIVE_MODE_ONLY => Fail(State::Error, "Pris en mode exclusif par une autre appli".into()),
        AUDCLNT_E_SERVICE_NOT_RUNNING => Fail(State::Error, "Le service audio de Windows est arrêté".into()),
        E_ACCESSDENIED => Fail(State::Error, "Accès refusé. Vérifie Paramètres > Confidentialité > Microphone".into()),
        AUDCLNT_E_ENDPOINT_CREATE_FAILED => Fail(State::Missing, "Le périphérique ne répond pas, nouvel essai chaque seconde".into()),
        _ => Fail(State::Error, format!("Erreur Windows {:08X}", c.0)),
    }
}

fn enumerator() -> windows::core::Result<IMMDeviceEnumerator> { unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) } }
fn dev_id(d: &IMMDevice) -> String { unsafe { d.GetId().map(|p| take(p)).unwrap_or_default() } }
fn dev_name(d: &IMMDevice) -> String {
    unsafe {
        let Ok(s) = d.OpenPropertyStore(STGM_READ) else { return String::new() };
        let Ok(v) = s.GetValue(&PKEY_Device_FriendlyName) else { return String::new() };
        PropVariantToStringAlloc(&v).map(|p| take(p)).unwrap_or_default()
    }
}
fn list(en: &IMMDeviceEnumerator, flow: EDataFlow) -> Vec<IMMDevice> {
    unsafe {
        let Ok(c) = en.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else { return vec![] };
        (0..c.GetCount().unwrap_or(0)).filter_map(|i| c.Item(i).ok()).collect()
    }
}
pub fn devices() -> Vec<DeviceInfo> {
    let _c = Com::new();
    let Ok(en) = enumerator() else { return vec![] };
    let mut v = vec![];
    for (flow, output) in [(eRender, true), (eCapture, false)] {
        let def = unsafe { en.GetDefaultAudioEndpoint(flow, eConsole).map(|d| dev_id(&d)).unwrap_or_default() };
        for d in list(&en, flow) { let id = dev_id(&d); let name = dev_name(&d); let kind = if output { let (b, f) = traits(&d); sort_output(&name, &b, f).to_string() } else { String::new() }; v.push(DeviceInfo { default: id == def, name, id, output, kind }); }
    }
    v
}
/// Façon dont l'appareil est branché (BTHENUM, USB, HDAUDIO…) et forme annoncée.
fn traits(d: &IMMDevice) -> (String, u32) {
    let key = |g: u128, pid: u32| windows::Win32::Foundation::PROPERTYKEY { fmtid: windows::core::GUID::from_u128(g), pid };
    unsafe {
        let Ok(s) = d.OpenPropertyStore(STGM_READ) else { return Default::default() };
        let bus = s.GetValue(&key(0xa45c254e_df1c_4efd_8020_67d146a850e0, 24)).and_then(|v| PropVariantToStringAlloc(&v)).map(|p| take(p)).unwrap_or_default();
        let form = s.GetValue(&key(0x1da5d803_d492_4edd_8c23_e0c0ffee7f0e, 0)).and_then(|v| PropVariantToUInt32(&v)).unwrap_or(10);
        (bus, form)
    }
}
/// Enceintes et casques Bluetooth déjà jumelés avec ce PC, mais pas connectés.
pub fn paired() -> Vec<DeviceInfo> {
    let _c = Com::new();
    let Ok(en) = enumerator() else { return vec![] };
    unsafe {
        let Ok(c) = en.EnumAudioEndpoints(eRender, DEVICE_STATE_UNPLUGGED) else { return vec![] };
        (0..c.GetCount().unwrap_or(0)).filter_map(|i| c.Item(i).ok()).filter(|d| traits(d).0.to_uppercase().starts_with("BTH")).map(|d| DeviceInfo { id: dev_id(&d), name: dev_name(&d), output: true, default: false, kind: "bluetooth".into() }).collect()
    }
}
/// Demande à Windows de connecter ou de libérer une enceinte jumelée. Comme un clic dans les réglages Bluetooth.
pub fn bt_link(id: &str, on: bool) -> Result<(), String> {
    use windows::Win32::Media::KernelStreaming::{IKsControl, KSIDENTIFIER, KSIDENTIFIER_0, KSIDENTIFIER_0_0};
    let _c = Com::new();
    unsafe {
        (|| -> windows::core::Result<()> {
            let en = enumerator()?; let w = wide(id); let dev = en.GetDevice(PCWSTR(w.as_ptr()))?;
            let topo: IDeviceTopology = dev.Activate(CLSCTX_ALL, None)?;
            let far = topo.GetConnector(0)?.GetDeviceIdConnectedTo()?; let far = take(far); let w = wide(&far);
            let ks: IKsControl = en.GetDevice(PCWSTR(w.as_ptr()))?.Activate(CLSCTX_ALL, None)?;
            // KSPROPSETID_BtAudio : 0 = se connecter une fois, 1 = se déconnecter une fois. 1 = lecture d'une propriété.
            let k = KSIDENTIFIER { Anonymous: KSIDENTIFIER_0 { Anonymous: KSIDENTIFIER_0_0 { Set: windows::core::GUID::from_u128(0x7fa06c40_b8f6_4c7e_8556_e8c33a12e54d), Id: if on { 0 } else { 1 }, Flags: 1 } } };
            let mut n = 0u32; ks.KsProperty(&k, std::mem::size_of::<KSIDENTIFIER>() as u32, std::ptr::null_mut(), 0, &mut n)
        })().map_err(|e| format!("Windows n'a pas pu {} cette enceinte : {}", if on { "connecter" } else { "libérer" }, e.message()))
    }
}
/// Choisit la sortie par défaut de Windows, comme un clic dans ses réglages de son. Dans un petit processus à part : cette interface n'est pas documentée.
pub fn set_default(id: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let ok = std::env::current_exe().and_then(|e| std::process::Command::new(e).args(["--default", id]).creation_flags(0x0800_0000).status()).is_ok_and(|s| s.success());
    if ok { Ok(()) } else { Err("Windows a refusé de changer sa sortie. Choisis-la dans ses réglages de son.".into()) }
}
pub fn set_default_here(id: &str) -> Result<(), String> {
    use windows::core::{IUnknown, GUID};
    type Set = unsafe extern "system" fn(*mut core::ffi::c_void, PCWSTR, i32) -> HRESULT;
    let _c = Com::new();
    unsafe {
        (|| -> windows::core::Result<()> {
            let u: IUnknown = CoCreateInstance(&GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9), None, CLSCTX_ALL)?;
            let mut p: *mut core::ffi::c_void = std::ptr::null_mut(); u.query(&GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8), &mut p).ok()?; if p.is_null() { return Err(E_NOINTERFACE.into()); }
            let keep = IUnknown::from_raw(p); let w = wide(id);
            // SetDefaultEndpoint est la 14e méthode de cette interface ; elle n'a pas bougé depuis Windows 7.
            let f: Set = std::mem::transmute(*(*(p as *const *const usize)).add(13));
            for role in 0..3 { f(keep.as_raw(), PCWSTR(w.as_ptr()), role).ok()?; } Ok(())
        })().map_err(|e| format!("Windows a refusé de changer sa sortie : {}", e.message()))
    }
}
pub fn run_out_group(slot: &Slot, rules: &Mutex<Arc<crate::apps::Rules>>, _: &str, t: Timing, stop: &AtomicBool) -> Run {
    fan_out(slot, stop, || {
        let _c = Com::new(); let r = rules.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let Ok(en) = enumerator() else { return vec![] };
        list(&en, eRender).iter().filter(|d| traits(d).0.to_uppercase().starts_with("BTH")).map(|d| (dev_id(d), dev_name(d))).filter(|d| !r.outs.contains(&d.0)).collect()
    }, |q, id, name, end| run_output(q, id, name, t, end))
}
/// Par identifiant, sinon par nom : un appareil USB rebranché sur un autre port change d'identifiant.
fn find(en: &IMMDeviceEnumerator, flow: EDataFlow, id: &str, name: &str) -> Result<IMMDevice, Fail> {
    if id == "default" { return unsafe { en.GetDefaultAudioEndpoint(flow, eConsole) }.map_err(|_| Fail(State::Missing, "Aucun périphérique par défaut".into())); }
    let all = list(en, flow);
    if let Some(d) = all.iter().find(|d| dev_id(d) == id) { return Ok(d.clone()); }
    if !name.is_empty() { if let Some(d) = all.iter().find(|d| dev_name(d) == name) { return Ok(d.clone()); } }
    fail(State::Missing, "Périphérique débranché, reprise automatique")
}

#[derive(Clone, Copy)]
struct Fmt { rate: u32, ch: usize, bits: u16, float: bool, mask: u32 }
unsafe fn read_fmt(p: *const WAVEFORMATEX) -> Fmt {
    let f = std::ptr::read_unaligned(p);
    let float = if f.wFormatTag == EXT { let e = std::ptr::read_unaligned(p as *const WAVEFORMATEXTENSIBLE); let g = e.SubFormat; g.data1 == FLOAT as u32 } else { f.wFormatTag == FLOAT };
    Fmt { rate: f.nSamplesPerSec, ch: (f.nChannels as usize).max(1), bits: f.wBitsPerSample, float, mask: if f.wFormatTag == EXT { std::ptr::read_unaligned(p as *const WAVEFORMATEXTENSIBLE).dwChannelMask } else { 0 } }
}
unsafe fn read_samples(p: *const u8, n: usize, f: Fmt, out: &mut Vec<f32>) {
    let k = n * f.ch;
    match (f.float, f.bits) {
        (true, 32) => to_stereo(std::slice::from_raw_parts(p as *const f32, k).iter().copied(), f.ch, f.mask, 1.0, out),
        (false, 16) => to_stereo(std::slice::from_raw_parts(p as *const i16, k).iter().map(|v| *v as f32 / 32768.0), f.ch, f.mask, 1.0, out),
        (false, 24) => to_stereo(std::slice::from_raw_parts(p, k * 3).chunks_exact(3).map(|b| (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0), f.ch, f.mask, 1.0, out),
        (false, 32) => to_stereo(std::slice::from_raw_parts(p as *const i32, k).iter().map(|v| *v as f32 / 2_147_483_648.0), f.ch, f.mask, 1.0, out),
        _ => out.resize(out.len() + n * 2, 0.0),
    }
}
unsafe fn write_samples(p: *mut u8, st: &[f32], f: Fmt) {
    // Au-delà de 2 canaux, on n'alimente que l'avant gauche et l'avant droit.
    for (i, s) in st.chunks_exact(2).enumerate() {
        for c in 0..f.ch {
            let v = match (f.ch, c) { (1, _) => (s[0] + s[1]) * 0.5, (_, 0) => s[0], (_, 1) => s[1], _ => 0.0 };
            let k = i * f.ch + c;
            match (f.float, f.bits) {
                (true, 32) => (p as *mut f32).add(k).write_unaligned(v),
                (false, 16) => (p as *mut i16).add(k).write_unaligned((v.clamp(-1.0, 1.0) * 32767.0) as i16),
                (false, 24) => { let b = ((v.clamp(-1.0, 1.0) * 8_388_607.0) as i32).to_le_bytes(); for (j, x) in b[..3].iter().enumerate() { p.add(k * 3 + j).write(*x); } }
                (false, 32) => (p as *mut i32).add(k).write_unaligned((v.clamp(-1.0, 1.0) as f64 * 2_147_483_647.0) as i32),
                _ => {}
            }
        }
    }
}

struct Stream { client: IAudioClient, fmt: Fmt, event: Event, frames: usize, period: usize }
/// Ouvre un périphérique au format natif de Windows. En mode « faible latence », demande la plus petite période.
fn open(dev: &IMMDevice, flags: u32, low: bool) -> windows::core::Result<Stream> {
    unsafe {
        let event = Event::new()?;
        if low {
            let r = (|| -> windows::core::Result<Stream> {
                let c: IAudioClient3 = dev.Activate(CLSCTX_ALL, None)?;
                let wf = c.GetMixFormat()?;
                let fmt = read_fmt(wf);
                let (mut d, mut f, mut mn, mut mx) = (0, 0, 0, 0);
                let r = c.GetSharedModeEnginePeriod(wf, &mut d, &mut f, &mut mn, &mut mx).and_then(|_| c.InitializeSharedAudioStream(flags | AUDCLNT_STREAMFLAGS_EVENTCALLBACK, mn, wf, None));
                CoTaskMemFree(Some(wf as *const _));
                r?;
                c.SetEventHandle(event.0)?;
                let frames = c.GetBufferSize()? as usize;
                Ok(Stream { client: c.cast()?, fmt, event: Event(HANDLE::default()), frames, period: mn as usize })
            })();
            if let Ok(mut s) = r { s.event = event; return Ok(s); }
        }
        let c: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
        let wf = c.GetMixFormat()?;
        let fmt = read_fmt(wf);
        let r = c.Initialize(AUDCLNT_SHAREMODE_SHARED, flags | AUDCLNT_STREAMFLAGS_EVENTCALLBACK, 200_000, 0, wf, None);
        CoTaskMemFree(Some(wf as *const _));
        r?;
        c.SetEventHandle(event.0)?;
        let frames = c.GetBufferSize()? as usize;
        let mut p = 0i64;
        let _ = c.GetDevicePeriod(Some(&mut p), None);
        let period = if p > 0 { (p as f64 * 1e-7 * fmt.rate as f64).round() as usize } else { frames / 2 };
        Ok(Stream { client: c, fmt, event, frames, period })
    }
}

fn capture(s: &Stream, slot: &Slot, t: Timing, stop: &AtomicBool, mut alive: impl FnMut() -> bool) -> Run {
    unsafe {
        let cap: IAudioCaptureClient = s.client.GetService().map_err(explain)?;
        let mut feed = Feeder::new(slot, s.fmt.rate as f64, t.margin);
        let mut buf: Vec<f32> = Vec::with_capacity(65536);
        s.client.Start().map_err(explain)?;
        slot.set(State::Running, "");
        let _m = Mmcss::new();
        let mut check = Instant::now();
        let r = (|| {
            while !stop.load(Relaxed) {
                WaitForSingleObject(s.event.0, 40);
                buf.clear();
                loop {
                    let n = cap.GetNextPacketSize().map_err(explain)?;
                    if n == 0 { break; }
                    let (mut p, mut n, mut fl) = (std::ptr::null_mut(), 0, 0);
                    cap.GetBuffer(&mut p, &mut n, &mut fl, None, None).map_err(explain)?;
                    if fl & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || p.is_null() { buf.resize(buf.len() + n as usize * 2, 0.0); } else { read_samples(p, n as usize, s.fmt, &mut buf); }
                    cap.ReleaseBuffer(n).map_err(explain)?;
                }
                if buf.is_empty() { feed.idle(); } else { feed.push(&buf); }
                if check.elapsed() > Duration::from_secs(1) { check = Instant::now(); if !alive() { break; } }
            }
            Ok(())
        })();
        let _ = s.client.Stop();
        r
    }
}

pub fn run_input(slot: &Slot, spec: &InSpec, t: Timing, stop: &AtomicBool) -> Run {
    let _c = Com::new();
    match spec {
        InSpec::Device { id, name } | InSpec::Loopback { id, name } => {
            let lb = matches!(spec, InSpec::Loopback { .. });
            let en = enumerator().map_err(explain)?;
            let flow = if lb { eRender } else { eCapture };
            let dev = find(&en, flow, id, name)?;
            let cur = dev_id(&dev);
            let s = open(&dev, if lb { AUDCLNT_STREAMFLAGS_LOOPBACK } else { 0 }, t.low && !lb).map_err(explain)?;
            // « Par défaut » suit le choix fait dans Windows.
            capture(&s, slot, t, stop, || id != "default" || unsafe { en.GetDefaultAudioEndpoint(flow, eConsole) }.map(|d| dev_id(&d) == cur).unwrap_or(true))
        }
        InSpec::App { exe } => {
            let Some(pid) = root_pid(exe) else { return fail(State::Waiting, "En attente de l'appli") };
            let s = open_app(pid, false).map_err(|e| if e.code() == E_NOTIMPL || e.code() == HRESULT(0x80070002u32 as i32) { Fail(State::Error, "Capture par appli indisponible sur ce Windows".into()) } else { explain(e) })?;
            capture(&s, slot, t, stop, || root_pid(exe) == Some(pid))
        }
        _ => Ok(()),
    }
}

pub fn run_output(slot: &Slot, id: &str, name: &str, t: Timing, stop: &AtomicBool) -> Run {
    let _c = Com::new();
    let en = enumerator().map_err(explain)?;
    // Enceinte Bluetooth jumelée mais éteinte ou ailleurs : une seule demande à l'allumage de la sortie, pour ne pas la voler au téléphone en boucle.
    let knock = slot.knock.swap(false, Relaxed);
    let dev = match find(&en, eRender, id, name) { Ok(d) => d, Err(e) => { if let Some(p) = paired().into_iter().find(|p| p.id == id || p.name == name) { if knock { slot.set(State::Waiting, "Connexion Bluetooth…"); let _ = bt_link(&p.id, true); } return fail(State::Missing, "Enceinte Bluetooth non connectée. Allume-la : le son partira tout seul."); } return Err(e); } };
    let cur = dev_id(&dev);
    let s = open(&dev, 0, t.low).map_err(explain)?;
    unsafe {
        let ren: IAudioRenderClient = s.client.GetService().map_err(explain)?;
        // Windows ne doit pas baisser le mixeur quand un appel Discord commence.
        if let Ok(c) = s.client.GetService::<IAudioSessionControl>().and_then(|c| c.cast::<IAudioSessionControl2>()) { let _ = c.SetDuckingPreference(true); }
        let mut pull = Puller::new(slot, s.fmt.rate as f64, t.margin);
        let mut st = vec![0.0f32; s.frames * 2];
        let target = (s.period * 2).min(s.frames).max(1);
        ren.GetBuffer(target as u32).map_err(explain)?;
        ren.ReleaseBuffer(target as u32, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32).map_err(explain)?;
        s.client.Start().map_err(explain)?;
        slot.set(State::Running, "");
        slot.latency.store(((t.margin as f64 / 48.0 + target as f64 / s.fmt.rate as f64 * 1000.0) * 10.0) as u32, Relaxed);
        slot.flowing.store(true, Relaxed);
        let _m = Mmcss::new();
        let mut check = Instant::now();
        let r = (|| {
            while !stop.load(Relaxed) {
                WaitForSingleObject(s.event.0, 40);
                let pad = s.client.GetCurrentPadding().map_err(explain)? as usize;
                let n = target.saturating_sub(pad);
                if n > 0 {
                    pull.pull(&mut st[..n * 2]);
                    let p = ren.GetBuffer(n as u32).map_err(explain)?;
                    write_samples(p, &st[..n * 2], s.fmt);
                    ren.ReleaseBuffer(n as u32, 0).map_err(explain)?;
                }
                if id == "default" && check.elapsed() > Duration::from_secs(1) {
                    check = Instant::now();
                    if en.GetDefaultAudioEndpoint(eRender, eConsole).is_ok_and(|d| dev_id(&d) != cur) { break; }
                }
            }
            Ok(())
        })();
        let _ = s.client.Stop();
        r
    }
}

// ---- capture d'une appli ----------------------------------------------------------------------

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Done(HANDLE);
impl IActivateAudioInterfaceCompletionHandler_Impl for Done_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> windows::core::Result<()> { unsafe { SetEvent(self.0) } }
}
/// `all` : tout le son du PC sauf celui de ce processus, quelle que soit la sortie choisie dans Windows.
fn open_app(pid: u32, all: bool) -> windows::core::Result<Stream> {
    unsafe {
        // Sur le tas : si Windows répond trop tard, il lira encore ces paramètres après notre départ.
        let mut par = Box::new(AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 { ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: pid, ProcessLoopbackMode: if all { PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE } else { PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE } } },
        });
        // ManuallyDrop : sinon Windows tenterait de libérer `par`, qui est sur la pile.
        let pv = Box::new(ManuallyDrop::new(PROPVARIANT { Anonymous: PROPVARIANT_0 { Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 { vt: VT_BLOB, wReserved1: 0, wReserved2: 0, wReserved3: 0, Anonymous: PROPVARIANT_0_0_0 { blob: BLOB { cbSize: size_of_val(&*par) as u32, pBlobData: &mut *par as *mut _ as *mut u8 } } }) } }));
        let done = Event::new()?;
        let h: IActivateAudioInterfaceCompletionHandler = Done(done.0).into();
        let op = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&**pv), &h)?;
        if WaitForSingleObject(done.0, 5000) != WAIT_OBJECT_0 {
            // Windows peut encore signaler plus tard : on garde l'événement et les paramètres en vie.
            std::mem::forget(done); std::mem::forget(par); std::mem::forget(pv);
            return Err(windows::core::Error::from(E_FAIL));
        }
        let (mut hr, mut unk) = (HRESULT(0), None);
        op.GetActivateResult(&mut hr, &mut unk)?;
        hr.ok()?;
        let client: IAudioClient = unk.ok_or(E_FAIL)?.cast()?;
        let wf = WAVEFORMATEX { wFormatTag: FLOAT, nChannels: 2, nSamplesPerSec: 48000, nAvgBytesPerSec: 48000 * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 2_000_000, 0, &wf, None)?;
        let event = Event::new()?;
        client.SetEventHandle(event.0)?;
        Ok(Stream { client, fmt: Fmt { rate: 48000, ch: 2, bits: 32, float: true, mask: 3 }, event, frames: 0, period: 480 })
    }
}

fn processes() -> Vec<(u32, u32, String)> {
    let mut v = vec![];
    unsafe {
        let Ok(h) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(h, &mut e).is_ok();
        while ok {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            v.push((e.th32ProcessID, e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..n])));
            ok = Process32NextW(h, &mut e).is_ok();
        }
        let _ = CloseHandle(h);
    }
    v
}
/// Processus racine de l'appli : la capture prend aussi ses enfants (Chrome et Discord en ont plusieurs).
fn root_pid(exe: &str) -> Option<u32> {
    let all = processes();
    let same: Vec<_> = all.iter().filter(|p| p.2.eq_ignore_ascii_case(exe)).collect();
    let ids: HashSet<u32> = same.iter().map(|p| p.0).collect();
    let kids = |id: u32| same.iter().filter(|p| p.1 == id).count();
    same.iter().filter(|p| !ids.contains(&p.1)).max_by_key(|p| (kids(p.0), std::cmp::Reverse(p.0))).map(|p| p.0)
}
#[derive(Clone)]
struct Session { pid: u32, exe: String, path: String, /** Processus parents, du plus proche au plus lointain. */ ups: Vec<u32> }
/// Processus qui ont une session audio. Le résultat sert à tout le monde pendant 0,9 s : la recherche est coûteuse.
fn audio_sessions() -> Vec<Session> {
    static LAST: Mutex<Option<(Instant, Vec<Session>)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((t, v)) = last.as_ref() { if t.elapsed() < Duration::from_millis(900) { return v.clone(); } }
    let v = find_sessions();
    *last = Some((Instant::now(), v.clone()));
    v
}
fn exe_path(pid: u32) -> String {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut b = [0u16; 1024]; let mut n = 1024;
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        if r.is_ok() { String::from_utf16_lossy(&b[..n as usize]) } else { String::new() }
    }
}
fn find_sessions() -> Vec<Session> {
    let _c = Com::new();
    let me = std::process::id();
    let mut pids = HashSet::new();
    unsafe {
        let Ok(en) = enumerator() else { return vec![] };
        for d in list(&en, eRender) {
            let Ok(m) = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
            let Ok(l) = m.GetSessionEnumerator() else { continue };
            for i in 0..l.GetCount().unwrap_or(0) {
                let Ok(c) = l.GetSession(i) else { continue };
                if c.GetState().is_ok_and(|s| s == AudioSessionStateExpired) { continue; }
                if let Ok(p) = c.cast::<IAudioSessionControl2>().and_then(|c| c.GetProcessId()) { if p != 0 && p != me { pids.insert(p); } }
            }
        }
    }
    let all = processes();
    let up: HashMap<u32, u32> = all.iter().map(|p| (p.0, p.1)).collect();
    let ups = |mut id: u32| { let mut v = vec![]; while let Some(p) = up.get(&id).copied().filter(|p| *p != 0 && *p != id && v.len() < 12) { v.push(p); id = p; } v };
    all.iter().filter(|p| pids.contains(&p.0)).map(|p| Session { pid: p.0, exe: p.2.clone(), path: exe_path(p.0), ups: ups(p.0) }).collect()
}
fn nice_name(exe: &str, path: &str) -> String {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    let mut c = CACHE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    c.entry(exe.to_lowercase()).or_insert_with(|| {
        let base = exe.strip_suffix(".exe").or(exe.strip_suffix(".EXE")).unwrap_or(exe).to_string();
        unsafe {
            (|| {
                if path.is_empty() { return None; }
                let file = wide(path);
                let path = PCWSTR(file.as_ptr());
                let size = GetFileVersionInfoSizeW(path, None);
                if size == 0 { return None; }
                let mut info = vec![0u8; size as usize];
                GetFileVersionInfoW(path, None, size, info.as_mut_ptr() as *mut _).ok()?;
                let (mut p, mut len) = (std::ptr::null_mut(), 0);
                if !VerQueryValueW(info.as_ptr() as *const _, windows::core::w!("\\VarFileInfo\\Translation"), &mut p, &mut len).as_bool() || len < 4 { return None; }
                let t = std::slice::from_raw_parts(p as *const u16, 2);
                let q = wide(&format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", t[0], t[1]));
                if !VerQueryValueW(info.as_ptr() as *const _, PCWSTR(q.as_ptr()), &mut p, &mut len).as_bool() || len < 2 { return None; }
                let s = String::from_utf16_lossy(std::slice::from_raw_parts(p as *const u16, len as usize)).trim_end_matches('\0').trim().to_string();
                (!s.is_empty() && s.chars().count() <= 32).then_some(s)
            })()
        }.unwrap_or(base)
    }).clone()
}
pub fn apps() -> Vec<AppInfo> {
    let mut v: Vec<AppInfo> = vec![];
    for s in audio_sessions() { if !v.iter().any(|a| a.exe.eq_ignore_ascii_case(&s.exe)) { v.push(AppInfo { name: nice_name(&s.exe, &s.path), kind: crate::apps::guess(&s.exe, &s.path).into(), exe: s.exe }); } }
    v.sort_by_key(|a| a.name.to_lowercase());
    v
}
/// `None` : l'appli ne tourne pas. Sinon, vrai si Windows a accepté de changer sa sortie.
pub fn route_app(exe: &str, device: Option<&str>) -> Option<bool> {
    static DONE: OnceLock<Mutex<HashMap<u32, (String, bool)>>> = OnceLock::new();
    let mut done = DONE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    let want = device.unwrap_or("");
    let mut pids: Vec<u32> = audio_sessions().into_iter().filter(|p| p.exe.eq_ignore_ascii_case(exe)).map(|p| p.pid).collect();
    if pids.is_empty() { pids.extend(root_pid(exe)); }
    if pids.is_empty() { return None; }
    let mut ok = false;
    for p in pids {
        if let Some(d) = done.get(&p).filter(|d| d.0 == want) { ok |= d.1; continue; }
        let Ok(me) = std::env::current_exe() else { continue };
        let r = std::process::Command::new(me).args(["--route", &p.to_string(), want]).status().is_ok_and(|s| s.success());
        ok |= r;
        // Un seul essai par processus : inutile d'insister toutes les 2 s si Windows refuse.
        done.insert(p, (want.into(), r));
    }
    Some(ok)
}

/// Entrée « type d'applis » : chaque appli du type qui joue du son reçoit sa propre capture, ajoutée et retirée toute seule.
pub fn run_group(slot: &Slot, rules: &Mutex<Arc<crate::apps::Rules>>, kind: &str, t: Timing, stop: &AtomicBool) -> Run {
    struct Live { pid: u32, name: String, end: Arc<AtomicBool>, n: usize, /** Windows a refusé cette capture. */ no: Arc<AtomicBool> }
    let (refused, me) = (AtomicBool::new(false), std::process::id());
    std::thread::scope(|sc| {
        let mut live: Vec<Live> = vec![];
        let mut jobs: HashMap<usize, std::thread::ScopedJoinHandle<()>> = HashMap::new();
        while !stop.load(Relaxed) {
            let r = rules.lock().unwrap_or_else(|e| e.into_inner()).clone();
            // « Son du PC » sans aucune autre appli à part : une seule capture prend tout, sons de Windows compris.
            let whole = kind == crate::apps::PC && r.alone.is_empty() && r.groups.is_empty() && !refused.load(Relaxed);
            // Sinon on vise le processus qui joue le son, pas son parent : capturer Steam prendrait aussi les jeux qu'il lance.
            let want: Vec<Session> = if whole { vec![Session { pid: me, exe: String::new(), path: String::new(), ups: vec![] }] } else {
                let all = audio_sessions();
                let mine: Vec<Session> = all.iter().filter(|s| crate::apps::belongs(&r, kind, &s.exe, &s.path)).cloned().collect();
                let ids: HashSet<u32> = mine.iter().map(|s| s.pid).collect();
                // Une capture prend aussi les processus enfants : on ne garde ni l'enfant d'une appli déjà prise, ni le parent d'une appli qui a sa propre entrée.
                mine.into_iter().filter(|s| !s.ups.iter().any(|p| ids.contains(p)) && !all.iter().any(|o| !ids.contains(&o.pid) && o.ups.contains(&s.pid) && crate::apps::taken(&r, &o.exe, &o.path))).collect()
            };
            live.retain(|l| { let ok = want.iter().any(|w| w.pid == l.pid) && !jobs.get(&l.n).is_some_and(|j| j.is_finished()); if !ok { l.end.store(true, Relaxed); } ok });
            for w in want {
                if live.iter().any(|l| l.pid == w.pid) { continue; }
                let Some(n) = (0..slot.subs.len()).find(|n| !live.iter().any(|l| l.n == *n) && jobs.get(n).is_none_or(|j| j.is_finished())) else { break };
                let end = Arc::new(AtomicBool::new(false));
                let no = Arc::new(AtomicBool::new(false));
                let (e, q, bad, refused, all) = (end.clone(), &slot.subs[n], no.clone(), &refused, w.pid == me);
                let name = if all { "Tout le son du PC".to_string() } else { nice_name(&w.exe, &w.path) };
                jobs.insert(n, sc.spawn(move || {
                    let _c = Com::new();
                    match open_app(w.pid, all) { Ok(s) => { bad.store(false, Relaxed); let _ = capture(&s, q, t, &e, || true); } Err(_) if all => refused.store(true, Relaxed), Err(_) => { bad.store(true, Relaxed); nap(&e, 3000); } }
                    q.flowing.store(false, Relaxed);
                }));
                live.push(Live { pid: w.pid, name, end, n, no });
            }
            let mut names: Vec<&str> = live.iter().filter(|l| !l.no.load(Relaxed)).map(|l| l.name.as_str()).collect(); names.sort(); names.dedup();
            if names.is_empty() && !live.is_empty() { slot.set(State::Error, "Capture par appli refusée par Windows"); }
            else if names.is_empty() { slot.set(State::Waiting, if kind == crate::apps::PC { "Rien d'autre ne joue" } else { "Aucune appli de ce type" }); }
            else { slot.set(State::Running, &names.join(", ")); }
            nap(stop, 1000);
        }
        for l in &live { l.end.store(true, Relaxed); }
    });
    Ok(())
}

// ---- divers -----------------------------------------------------------------------------------

pub fn set_autostart(on: bool) {
    let Ok(me) = std::env::current_exe() else { return };
    unsafe {
        let mut k = HKEY::default();
        if RegCreateKeyW(HKEY_CURRENT_USER, windows::core::w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"), &mut k).is_err() { return; }
        if on {
            let v: Vec<u8> = wide(&format!("\"{}\" --hidden", me.display())).iter().flat_map(|c| c.to_le_bytes()).collect();
            let _ = RegSetValueExW(k, windows::core::w!("Sam Mix"), None, REG_SZ, Some(&v));
        } else { let _ = RegDeleteValueW(k, windows::core::w!("Sam Mix")); }
        let _ = RegCloseKey(k);
    }
}

/// Fil du moteur : un bloc toutes les 2,5 ms, sur l'horloge précise du PC.
pub fn dsp_loop(sh: Arc<Shared>) {
    let _m = Mmcss::new();
    unsafe {
        // Les nombres minuscules (queues de filtres) sont arrondis à zéro : sinon le calcul ralentit fortement.
        #[allow(deprecated)]
        std::arch::x86_64::_mm_setcsr(std::arch::x86_64::_mm_getcsr() | 0x8040);
        let timer = CreateWaitableTimerExW(None, PCWSTR::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0).or_else(|_| CreateWaitableTimerExW(None, PCWSTR::null(), 0, TIMER_ALL_ACCESS.0));
        while !sh.stop.load(Relaxed) {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut e = Engine::new(sh.clone());
                let t0 = Instant::now();
                let mut n = 0u64;
                while !sh.stop.load(Relaxed) {
                    let now = t0.elapsed().as_nanos() as u64;
                    let due = n * 2_500_000;
                    if now < due {
                        match &timer { Ok(t) => { let d = -(((due - now) / 100).max(1) as i64); if SetWaitableTimer(*t, &d, 0, None, None, false).is_ok() { WaitForSingleObject(*t, 50); } } Err(_) => std::thread::sleep(Duration::from_millis(1)) }
                        continue;
                    }
                    // Retour de veille ou gros blocage : on repart de maintenant.
                    if now - due > 200_000_000 { n = now / 2_500_000; sh.late.fetch_add(1, Relaxed); }
                    let a = Instant::now();
                    e.process();
                    sh.load.put(a.elapsed().as_secs_f32() / 0.0025);
                    n += 1;
                }
            }));
            // Erreur dans un effet : le moteur repart à neuf en 20 ms, sans boucler à vide si elle revient.
            if r.is_err() { sh.late.fetch_add(1, Relaxed); std::thread::sleep(Duration::from_millis(20)); }
        }
        if let Ok(t) = timer { let _ = CloseHandle(t); }
    }
}

/// Copie le plugin fourni avec l'appli dans le dossier du logiciel Stream Deck.
pub fn install_deck() -> Result<(), String> {
    const N: &str = "fr.novamix.deck.sdPlugin";
    let src = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("stream-deck").join(N))).filter(|d| d.is_dir()).ok_or("Le plugin manque dans le dossier de Sam Mix. Réinstalle l'appli.")?;
    let base = std::path::PathBuf::from(std::env::var_os("APPDATA").ok_or("Dossier utilisateur introuvable")?).join("Elgato").join("StreamDeck");
    if !base.is_dir() { return Err("Le logiciel Stream Deck n'est pas installé sur ce PC".into()); }
    fn copy(a: &std::path::Path, b: &std::path::Path) -> std::io::Result<()> { std::fs::create_dir_all(b)?; for e in std::fs::read_dir(a)? { let e = e?; let t = b.join(e.file_name()); if e.path().is_dir() { copy(&e.path(), &t)? } else { std::fs::copy(e.path(), t)?; } } Ok(()) }
    copy(&src, &base.join("Plugins").join(N)).map_err(|_| "Ferme d'abord le logiciel Stream Deck, puis réessaie".into())
}

/// Empêche Windows 11 de ralentir l'appli quand elle est en arrière-plan.
pub fn full_speed() {
    unsafe {
        let s = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, StateMask: 0 };
        let _ = SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, &s as *const _ as *const _, size_of_val(&s) as u32);
        let _ = SetPriorityClass(GetCurrentProcess(), HIGH_PRIORITY_CLASS);
    }
}
