//! Dernier recours : si un pilote ou Windows fait tomber l'appli, on note où, puis on la relance cachée pour que le son revienne.
use super::wide;
use std::ffi::c_void;
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

#[repr(C)] struct Record { code: u32, flags: u32, next: *mut Record, addr: *mut c_void }
#[repr(C)] struct Pointers { rec: *mut Record, ctx: *mut c_void }
type Filter = unsafe extern "system" fn(*const Pointers) -> i32;
#[link(name = "kernel32")]
extern "system" {
    fn SetUnhandledExceptionFilter(f: Option<Filter>) -> *mut c_void;
    fn GetModuleHandleExW(flags: u32, addr: *const u16, m: *mut *mut c_void) -> i32;
    fn GetModuleFileNameW(m: *mut c_void, b: *mut u16, n: u32) -> u32;
}
static LOG: OnceLock<(PathBuf, Instant)> = OnceLock::new();
/// Relances au plus : au-delà, l'appli reste fermée au lieu de tourner en rond.
const CALM: Duration = Duration::from_secs(60);

unsafe extern "system" fn fell(p: *const Pointers) -> i32 {
    if let Some((log, t0)) = LOG.get() {
        let (mut code, mut addr) = (0, std::ptr::null_mut());
        if !p.is_null() && !(*p).rec.is_null() { code = (*(*p).rec).code; addr = (*(*p).rec).addr; }
        let (mut m, mut b) = (std::ptr::null_mut(), [0u16; 260]);
        // FROM_ADDRESS | UNCHANGED_REFCOUNT
        let n = if GetModuleHandleExW(6, addr as *const u16, &mut m) != 0 { GetModuleFileNameW(m, b.as_mut_ptr(), 260) as usize } else { 0 };
        let name = String::from_utf16_lossy(&b[..n]); let name = name.rsplit('\\').next().unwrap_or("?");
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(log) { let _ = writeln!(f, "{} arrêt brutal {code:08X} dans {name}+{:X}", crate::store::stamp(), addr as usize - m as usize); }
        if t0.elapsed() > CALM { if let Ok(me) = std::env::current_exe() { let _ = std::process::Command::new(me).arg("--after-crash").spawn(); } }
    }
    1 // l'appli se ferme sans la boîte de Windows
}
pub fn guard(log: PathBuf) { let _ = LOG.set((log, Instant::now())); unsafe { SetUnhandledExceptionFilter(Some(fell)); } }
/// Provoque un vrai plantage, pour vérifier la relance (tests seulement).
pub fn fall() -> ! { unsafe { std::ptr::write_volatile(wide("x").as_ptr().wrapping_sub(1 << 45) as *mut u8, 1); } std::process::abort() }
