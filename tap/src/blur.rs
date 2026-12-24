//! Desenfoque de las ventanas de la barra (una por monitor).

use crate::visual_tree::log;
use std::cell::Cell;
use std::ffi::c_void;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetWindowThreadProcessId, SendMessageW, WM_DWMCOMPOSITIONCHANGED,
};
use windows_core::{s, w, BOOL, PCWSTR};

#[repr(C)]
struct AccentPolicy {
    state: u32,
    flags: u32,
    color: u32,
    animation: u32,
}

#[repr(C)]
struct CompositionData {
    attribute: u32,
    data: *mut c_void,
    size: usize,
}

const WCA_ACCENT_POLICY: u32 = 19;
const ACCENT_ENABLE_BLURBEHIND: u32 = 3;

type SetAttribute = unsafe extern "system" fn(HWND, *mut CompositionData) -> BOOL;

thread_local! {
    static BLURRED: Cell<bool> = const { Cell::new(false) };
}

/// Las ventanas de la barra de este proceso.
fn taskbars() -> Vec<HWND> {
    let mut found = Vec::new();
    for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut after = None;
        while let Ok(window) = unsafe { FindWindowExW(None, after, class, PCWSTR::null()) } {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
            if pid == std::process::id() {
                found.push(window);
            }
            after = Some(window);
        }
    }
    found
}

pub fn set(on: bool) {
    // Sin desenfoque previo no se toca la ventana: su estado original se respeta.
    if !on && !BLURRED.get() {
        return;
    }
    BLURRED.set(on);
    for window in taskbars() {
        unsafe {
            if on {
                apply(window);
            } else {
                // Explorer vuelve a poner sus propios atributos.
                SendMessageW(window, WM_DWMCOMPOSITIONCHANGED, Some(WPARAM(1)), Some(LPARAM(0)));
            }
        }
    }
}

unsafe fn apply(window: HWND) {
    let Ok(user32) = GetModuleHandleW(w!("user32.dll")) else { return };
    let Some(proc) = GetProcAddress(user32, s!("SetWindowCompositionAttribute")) else {
        return log("sin SetWindowCompositionAttribute");
    };
    let set_attribute: SetAttribute = std::mem::transmute(proc);
    let mut policy = AccentPolicy { state: ACCENT_ENABLE_BLURBEHIND, flags: 0, color: 0, animation: 0 };
    let mut data = CompositionData {
        attribute: WCA_ACCENT_POLICY,
        data: (&mut policy as *mut AccentPolicy).cast(),
        size: std::mem::size_of::<AccentPolicy>(),
    };
    let ok = set_attribute(window, &mut data);
    log(&format!("desenfoque -> {}", ok.as_bool()));
}
