//! Carga `rustbar_tap.dll` dentro de Explorer con XAML Diagnostics.

use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{ERROR_NOT_FOUND, E_FAIL};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowThreadProcessId};
use windows_core::{s, w, Error, Result, GUID, HRESULT, HSTRING, PCWSTR};

type Initialize = unsafe extern "system" fn(PCWSTR, u32, PCWSTR, PCWSTR, GUID, PCWSTR) -> HRESULT;

/// Explorer bloquea la DLL que carga, así que se le da una copia con nombre
/// propio de cada compilación.
pub fn staged_dll() -> std::io::Result<PathBuf> {
    let source = std::env::current_exe()?.with_file_name("rustbar_tap.dll");
    let stamp = std::fs::metadata(&source)?
        .modified()?
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let copy = source.with_file_name(format!("rustbar_tap-{stamp}.dll"));
    if !copy.exists() {
        std::fs::copy(&source, &copy)?;
    }
    Ok(copy)
}

pub fn inject(dll: &Path) -> Result<()> {
    unsafe {
        let taskbar = FindWindowW(w!("Shell_TrayWnd"), None)?;
        let mut pid = 0;
        GetWindowThreadProcessId(taskbar, Some(&mut pid));

        let xaml = LoadLibraryW(w!("Windows.UI.Xaml.dll"))?;
        let proc = GetProcAddress(xaml, s!("InitializeXamlDiagnosticsEx")).ok_or_else(|| Error::from(E_FAIL))?;
        let initialize: Initialize = std::mem::transmute(proc);

        let dll = HSTRING::from(dll.as_os_str());
        let mut result = HRESULT::from_win32(ERROR_NOT_FOUND.0);
        for n in 1..=100 {
            let endpoint = HSTRING::from(format!("VisualDiagConnection{n}"));
            result = initialize(
                PCWSTR(endpoint.as_ptr()),
                pid,
                PCWSTR::null(),
                PCWSTR(dll.as_ptr()),
                GUID::from_u128(rustbar_core::CLSID_RUSTBAR_TAP),
                PCWSTR::null(),
            );
            if result != HRESULT::from_win32(ERROR_NOT_FOUND.0) {
                break;
            }
        }
        result.ok()
    }
}
