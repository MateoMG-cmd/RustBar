//! Icono junto al reloj, su menú y el selector de color.

use crate::menu::*;
use rustbar_core::{Appearance, Style};
use windows::Win32::Foundation::{COLORREF, HWND, POINT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::Dialogs::{ChooseColorW, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_core::{Result, HSTRING, PCWSTR};

pub const WM_TRAY: u32 = WM_APP + 1;

/// El icono incrustado, al tamaño que pide Windows para `metric`.
pub fn app_icon(metric: SYSTEM_METRICS_INDEX) -> HICON {
    unsafe {
        let size = GetSystemMetrics(metric);
        let module = GetModuleHandleW(None).unwrap_or_default();
        // 1 es el número del recurso (ver build.rs); compartido: no hay que liberarlo.
        LoadImageW(Some(module.into()), PCWSTR(1 as *const u16), IMAGE_ICON, size, size, LR_SHARED)
            .map_or_else(|_| HICON::default(), |h| HICON(h.0))
    }
}

fn icon(window: HWND) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: app_icon(SM_CXSMICON),
        ..Default::default()
    };
    for (to, from) in data.szTip.iter_mut().zip("RustBar".encode_utf16()) {
        *to = from;
    }
    data
}

pub fn add(window: HWND) -> bool {
    unsafe { Shell_NotifyIconW(NIM_ADD, &icon(window)) }.as_bool()
}

pub fn remove(window: HWND) {
    let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &icon(window)) };
}

unsafe fn item(menu: HMENU, id: u32, text: &str) -> Result<()> {
    AppendMenuW(menu, MF_STRING, id as usize, &HSTRING::from(text))
}

/// El menú del clic derecho; todo lo demás está en la ventana.
unsafe fn build() -> Result<HMENU> {
    let menu = CreatePopupMenu()?;
    item(menu, OPEN, "Configuración")?;
    item(menu, EXIT, "Salir")?;
    Ok(menu)
}
/// Muestra el menú y devuelve la orden elegida, o 0.
pub fn show(window: HWND) -> u32 {
    unsafe {
        let Ok(menu) = build() else { return 0 };
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        // Sin esto el menú no se cierra al hacer clic fuera.
        let _ = SetForegroundWindow(window);
        let choice = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, at.x, at.y, None, window, None);
        let _ = DestroyMenu(menu);
        choice.0 as u32
    }
}

/// Selector de color de Windows. Con el estilo en normal o transparente no se
/// vería, así que pasa a `Color`.
pub fn choose_color(window: HWND, mut a: Appearance) -> Option<Appearance> {
    let [r, g, b] = a.color;
    let mut custom = [COLORREF(0x00FF_FFFF); 16];
    let mut dialog = CHOOSECOLORW {
        lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: window,
        rgbResult: COLORREF(u32::from_le_bytes([r, g, b, 0])),
        lpCustColors: custom.as_mut_ptr(),
        Flags: CC_RGBINIT | CC_FULLOPEN,
        ..Default::default()
    };
    if !unsafe { ChooseColorW(&mut dialog) }.as_bool() {
        return None;
    }
    let [r, g, b, _] = dialog.rgbResult.0.to_le_bytes();
    a.color = [r, g, b];
    if matches!(a.style, Style::Normal | Style::Transparent | Style::Blur) {
        a.style = Style::Color;
    }
    Some(a)
}
