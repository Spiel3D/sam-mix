//! Choix de la sortie d'une appli précise (ce que fait la page « Mélangeur de volume » de Windows).
//! Cette interface n'est pas documentée par Microsoft ; elle est décrite par le projet libre EarTrumpet.
//! Elle est toujours appelée depuis un petit processus séparé : si elle change un jour, le mixeur ne plante pas.
use std::ffi::c_void;
use windows::core::{IInspectable_Vtbl, IUnknown, Interface, GUID, HRESULT, HSTRING};
use windows::Win32::System::WinRT::RoGetActivationFactory;

#[repr(transparent)]
#[derive(Clone)]
struct Policy(IUnknown);
#[repr(C)]
struct PolicyVtbl {
    base: IInspectable_Vtbl,
    skipped: [usize; 19],
    set: unsafe extern "system" fn(this: *mut c_void, pid: u32, flow: i32, role: i32, device: *mut c_void) -> HRESULT,
}
unsafe impl Interface for Policy {
    type Vtable = PolicyVtbl;
    const IID: GUID = GUID::from_u128(0xab3d4648_e242_459f_b02f_541c70306324);
}

/// `device` vide : l'appli reprend la sortie par défaut de Windows.
pub fn set_output(pid: u32, device: &str) -> windows::core::Result<()> {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        let p: Policy = RoGetActivationFactory(&HSTRING::from("Windows.Media.Internal.AudioPolicyConfig"))?;
        let id = if device.is_empty() { HSTRING::new() } else { HSTRING::from(format!(r"\\?\SWD#MMDEVAPI#{device}#{{e6327cad-dcec-4949-ae8a-991e976a79d2}}")) };
        let raw: *mut c_void = std::mem::transmute_copy(&id);
        for role in [1, 0] { (p.vtable().set)(p.as_raw(), pid, 0, role, raw).ok()?; }
        Ok(())
    }
}
