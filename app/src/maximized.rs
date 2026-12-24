//! ¿Hay alguna ventana maximizada a la vista?

use std::ffi::c_void;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK, WINEVENTPROC};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_core::BOOL;

pub fn counts(visible: bool, zoomed: bool, minimized: bool, cloaked: bool) -> bool {
    visible && zoomed && !minimized && !cloaked
}

pub fn any_maximized() -> bool {
    unsafe extern "system" fn check(window: HWND, found: LPARAM) -> BOOL {
        let visible = IsWindowVisible(window).as_bool();
        let zoomed = IsZoomed(window).as_bool();
        if !visible || !zoomed {
            return true.into();
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast::<c_void>(), 4);
        if counts(visible, zoomed, IsIconic(window).as_bool(), cloaked != 0) {
            *(found.0 as *mut bool) = true;
            return false.into();
        }
        true.into()
    }
    let mut found = false;
    // EnumWindows devuelve error cuando se corta la enumeración; no importa.
    let _ = unsafe { EnumWindows(Some(check), LPARAM(&mut found as *mut bool as isize)) };
    found
}

/// Los avisos de Windows que pueden cambiar la respuesta. Al soltarlo se quitan.
pub struct Hooks(Vec<HWINEVENTHOOK>);

impl Hooks {
    pub fn install(callback: WINEVENTPROC) -> Self {
        let ranges = [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ];
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        Self(
            ranges
                .iter()
                .map(|&(from, to)| unsafe { SetWinEventHook(from, to, None, callback, 0, 0, flags) })
                .filter(|h| !h.is_invalid())
                .collect(),
        )
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        for hook in &self.0 {
            let _ = unsafe { UnhookWinEvent(*hook) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_visible_maximized_window_counts() {
        assert!(counts(true, true, false, false));
        assert!(!counts(false, true, false, false));
        assert!(!counts(true, false, false, false));
        assert!(!counts(true, true, true, false));
        assert!(!counts(true, true, false, true));
    }
}
