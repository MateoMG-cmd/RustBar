//! Opciones de la barra que Windows guarda en el registro, e inicio con Windows.

use std::ffi::c_void;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD, REG_SZ,
    RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};
use windows::Win32::UI::WindowsAndMessaging::{SendNotifyMessageW, HWND_BROADCAST, WM_SETTINGCHANGE};
use windows_core::{w, PCWSTR};

#[derive(Clone, Copy)]
pub enum Setting {
    Alignment,
    TaskView,
    Search,
}

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

impl Setting {
    fn location(self) -> (PCWSTR, PCWSTR) {
        const ADVANCED: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced");
        match self {
            Setting::Alignment => (ADVANCED, w!("TaskbarAl")),
            Setting::TaskView => (ADVANCED, w!("ShowTaskViewButton")),
            Setting::Search => (w!("Software\\Microsoft\\Windows\\CurrentVersion\\Search"), w!("SearchboxTaskbarMode")),
        }
    }
}

/// Si el valor no existe, Windows usa centrado y botones visibles: 1.
pub fn get(setting: Setting) -> u32 {
    let (key, name) = setting.location();
    let mut value = 0u32;
    let mut size = 4u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None,
            Some((&mut value as *mut u32).cast::<c_void>()), Some(&mut size),
        )
    };
    if status.is_ok() { value } else { 1 }
}

pub fn set(setting: Setting, value: u32) {
    let (key, name) = setting.location();
    unsafe {
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_DWORD.0, Some((&value as *const u32).cast()), 4);
        let _ = SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("TraySettings").as_ptr() as isize));
    }
}

pub fn autostart() -> bool {
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, RUN, w!("RustBar"), RRF_RT_REG_SZ, None, None, None).is_ok()
    }
}

pub fn set_autostart(on: bool) {
    unsafe {
        if !on {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("RustBar"));
            return;
        }
        let Ok(exe) = std::env::current_exe() else { return };
        let command: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain([0]).collect();
        let _ = RegSetKeyValueW(
            HKEY_CURRENT_USER, RUN, w!("RustBar"), REG_SZ.0,
            Some(command.as_ptr().cast()), (command.len() * 2) as u32,
        );
    }
}
