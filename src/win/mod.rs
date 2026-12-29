pub mod audio;
pub mod crash;
pub mod hotkeys;
pub mod policy;
pub mod shell;

use windows::core::PWSTR;
pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }
/// Lit puis libère une chaîne allouée par Windows.
pub unsafe fn take(p: PWSTR) -> String {
    if p.is_null() { return String::new(); }
    let s = p.to_string().unwrap_or_default();
    windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
    s
}
