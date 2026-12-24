//! Ventana de configuración dibujada a mano (GDI, y GDI+ para las esquinas).
//! Solo existe mientras está abierta: cerrada no gasta nada.

use crate::menu::*;
use crate::system::{self, Setting};
use rustbar_core::{Appearance, Config, Style};
use std::cell::RefCell;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetColorizationColor, DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::GdiPlus::{
    FillModeAlternate, GdipAddPathArc, GdipClosePathFigure, GdipCreateFromHDC, GdipCreatePath, GdipCreateSolidFill,
    GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath, GdipFillPath, GdipSetSmoothingMode, GdiplusShutdown,
    GdiplusStartup, GdiplusStartupInput, SmoothingModeAntiAlias,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow, SetThreadDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_core::{w, BOOL, HSTRING, PCWSTR};

/// Tamaño del contenido en unidades de 96 ppp.
const WIDTH: i32 = 400;
/// Alto al abrir; después se ajusta a lo que haya dibujado.
const HEIGHT: i32 = 500;
/// Ajustar el alto de la ventana (wparam: unidades de 96 ppp).
const WM_FIT: u32 = WM_APP + 3;
const WM_MOUSELEAVE: u32 = 0x02A3;
const EM_LIMITTEXT: u32 = 0x00C5;

/// Los dos campos de píxeles: orden, mínimo, máximo y fila.
const FIELDS: [(u32, u8, u8, i32, &str); 2] =
    [(ICON_SIZE, 16, 60, 52, "Tamaño"), (GAP, 0, 60, 90, "Espacio")];

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Command(u32),
    /// Activar o quitar el estilo propio de las ventanas maximizadas.
    OwnStyle,
    Step(usize, i8),
    /// Tamaño y espacio como los trae Windows.
    AsWindows,
}

struct State {
    window: isize,
    main: isize,
    edits: [isize; 2],
    zones: Vec<(RECT, Action)>,
    hover: Option<Action>,
    gdiplus: usize,
    edit_font: isize,
    edit_brush: isize,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn handle(value: isize) -> HWND {
    HWND(value as *mut _)
}

/// La ventana, si está abierta.
pub fn window() -> Option<HWND> {
    STATE.with_borrow(|s| s.as_ref().map(|s| handle(s.window)))
}

/// Enter confirma lo escrito y Escape cierra.
pub fn pre_translate(message: &MSG) -> bool {
    let Some(window) = window() else { return false };
    if message.message != WM_KEYDOWN || (message.hwnd != window && unsafe { GetParent(message.hwnd) }.ok() != Some(window)) {
        return false;
    }
    if message.wParam.0 == usize::from(VK_RETURN.0) {
        let _ = unsafe { SetFocus(Some(window)) };
        return true;
    }
    if message.wParam.0 == usize::from(VK_ESCAPE.0) {
        let _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        return true;
    }
    false
}

pub fn open(main: HWND) {
    if let Some(window) = window() {
        unsafe {
            let _ = ShowWindow(window, SW_RESTORE);
            let _ = SetForegroundWindow(window);
        }
        return;
    }
    unsafe {
        let previous = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        create(main);
        SetThreadDpiAwarenessContext(previous);
    }
}

unsafe fn create(main: HWND) {
    let Ok(module) = GetModuleHandleW(None) else { return };
    let class = w!("RustBarSettings");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        hInstance: module.into(),
        lpszClassName: class,
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        hIcon: crate::tray::app_icon(SM_CXICON),
        ..Default::default()
    };
    RegisterClassW(&wc);

    let mut gdiplus = 0;
    let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
    GdiplusStartup(&mut gdiplus, &input, std::ptr::null_mut());

    let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
    let dpi = GetDpiForSystem();
    let scale = |v: i32| v * dpi as i32 / 96;
    let mut frame = RECT { left: 0, top: 0, right: scale(WIDTH), bottom: scale(HEIGHT) };
    let _ = AdjustWindowRectExForDpi(&mut frame, style, false, Default::default(), dpi);
    let (width, height) = (frame.right - frame.left, frame.bottom - frame.top);
    let mut area = RECT::default();
    let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some((&mut area as *mut RECT).cast()), Default::default());
    let x = (area.left + area.right - width) / 2;
    let y = ((area.top + area.bottom - height) / 2).max(area.top);
    let Ok(window) = CreateWindowExW(
        Default::default(), class, w!("RustBar"), style, x, y, width, height,
        None, None, Some(module.into()), None,
    ) else {
        GdiplusShutdown(gdiplus);
        return;
    };

    let theme = theme();
    let dpi = GetDpiForWindow(window) as i32;
    let s = |v: i32| v * dpi / 96;
    let font = CreateFontW(
        -s(15), 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS,
        CLEARTYPE_QUALITY, 0, w!("Segoe UI"),
    );
    let mut edits = [0isize; 2];
    for (i, (_, _, _, row, _)) in FIELDS.iter().enumerate() {
        let edit = CreateWindowExW(
            Default::default(), w!("EDIT"), PCWSTR::null(),
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE((ES_NUMBER | ES_CENTER) as u32),
            s(278), s(row + 6), s(44), s(21), Some(window), None, Some(module.into()), None,
        )
        .unwrap_or_default();
        SendMessageW(edit, WM_SETFONT, Some(WPARAM(font.0 as usize)), None);
        SendMessageW(edit, EM_LIMITTEXT, Some(WPARAM(3)), None);
        edits[i] = edit.0 as isize;
    }
    let dark = BOOL::from(theme.dark);
    let _ = DwmSetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, (&dark as *const BOOL).cast(), 4);
    STATE.set(Some(State {
        window: window.0 as isize,
        main: main.0 as isize,
        edits,
        zones: Vec::new(),
        hover: None,
        gdiplus,
        edit_font: font.0 as isize,
        edit_brush: CreateSolidBrush(colorref(theme.control)).0 as isize,
    }));
    // El pequeño es el de la barra de título.
    let small = crate::tray::app_icon(SM_CXSMICON);
    SendMessageW(window, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(LPARAM(small.0 as isize)));
    sync();
    let _ = ShowWindow(window, SW_SHOW);
    let _ = SetForegroundWindow(window);
    // Sin foco en un campo al abrir.
    let _ = SetFocus(Some(window));
}

/// Lo que Windows usa a esta escala: icono de 24 y 20 unidades de separación.
fn windows_px(field: usize) -> u8 {
    let dpi = unsafe { GetDpiForSystem() };
    let units = if field == 0 { 24 } else { 20 };
    ((units * dpi + 48) / 96).min(60) as u8
}

fn chosen_px(config: &Config, field: usize) -> Option<u8> {
    if field == 0 { config.icon_px } else { config.gap_px }
}

/// Vuelve a leer la configuración en los campos y redibuja.
pub fn sync() {
    let Some((window, edits)) = STATE.with_borrow(|s| s.as_ref().map(|s| (handle(s.window), s.edits))) else {
        return;
    };
    let config = crate::config();
    for (i, edit) in edits.iter().enumerate() {
        let value = chosen_px(&config, i).unwrap_or_else(|| windows_px(i));
        // Sin préstamo: cambiar el texto envía mensajes a esta misma ventana.
        unsafe {
            let _ = SetWindowTextW(handle(*edit), &HSTRING::from(value.to_string()));
        }
    }
    let _ = unsafe { InvalidateRect(Some(window), None, false) };
}

/// Aplica lo escrito al salir del campo, si ha cambiado.
fn commit_edit(field: usize) {
    let Some((main, edit)) = STATE.with_borrow(|s| s.as_ref().map(|s| (handle(s.main), handle(s.edits[field])))) else {
        return;
    };
    let mut buffer = [0u16; 8];
    let length = unsafe { GetWindowTextW(edit, &mut buffer) } as usize;
    let (id, min, max, ..) = FIELDS[field];
    let config = crate::config();
    let shown = chosen_px(&config, field).unwrap_or_else(|| windows_px(field));
    match parse_px(&String::from_utf16_lossy(&buffer[..length]), min, max) {
        Some(value) if value != Some(shown) => crate::set_px(main, id, value),
        _ => {}
    }
    sync();
}

fn act(action: Action) {
    let Some((window, main)) = STATE.with_borrow(|s| s.as_ref().map(|s| (handle(s.window), handle(s.main)))) else {
        return;
    };
    // Primero se confirma lo que se estuviera escribiendo.
    let _ = unsafe { SetFocus(Some(window)) };
    let config = crate::config();
    match action {
        Action::Command(id) => crate::command(main, id),
        Action::OwnStyle if config.maximized.is_some() => crate::command(main, SAME_AS_DESKTOP),
        Action::OwnStyle => {
            let style = STYLES.iter().position(|s| s.0 == config.desktop.style).unwrap_or(1);
            crate::command(main, MAXIMIZED + style as u32);
        }
        Action::Step(field, delta) => {
            let (id, min, max, ..) = FIELDS[field];
            let value = stepped(chosen_px(&config, field), windows_px(field), delta, min, max);
            crate::set_px(main, id, Some(value));
        }
        Action::AsWindows => {
            for (id, ..) in FIELDS {
                crate::set_px(main, id, None);
            }
        }
    }
    sync();
}

struct Theme {
    dark: bool,
    background: u32,
    card: u32,
    control: u32,
    hover: u32,
    text: u32,
    muted: u32,
    accent: u32,
    on_accent: u32,
}

/// Claro u oscuro y color de énfasis según Windows. Colores en `0xRRGGBB`.
fn theme() -> Theme {
    let mut light = 0u32;
    let mut size = 4u32;
    let mut accent = 0u32;
    let mut opaque = BOOL::default();
    unsafe {
        let status = RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None,
            Some((&mut light as *mut u32).cast()), Some(&mut size),
        );
        if status.is_err() {
            light = 1;
        }
        if DwmGetColorizationColor(&mut accent, &mut opaque).is_err() {
            accent = 0x0078D4;
        }
    }
    let accent = accent & 0x00FF_FFFF;
    let [b, g, r, _] = accent.to_le_bytes();
    let bright = u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114 > 150_000;
    let on_accent = if bright { 0x101010 } else { 0xFFFFFF };
    if light == 0 {
        Theme { dark: true, background: 0x1C1C1E, card: 0x2A2A2D, control: 0x3A3A3E, hover: 0x46464B, text: 0xF5F5F7, muted: 0x9A9AA0, accent, on_accent }
    } else {
        Theme { dark: false, background: 0xF2F2F5, card: 0xFFFFFF, control: 0xE9E9EE, hover: 0xDDDDE4, text: 0x1C1C1E, muted: 0x6E6E76, accent, on_accent }
    }
}

fn colorref(rgb: u32) -> COLORREF {
    let [b, g, r, _] = rgb.to_le_bytes();
    COLORREF(u32::from_le_bytes([r, g, b, 0]))
}

/// Rectángulo redondeado con bordes suaves.
unsafe fn round(dc: HDC, r: RECT, radius: i32, rgb: u32) {
    let mut graphics = std::ptr::null_mut();
    GdipCreateFromHDC(dc, &mut graphics);
    GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
    let mut brush = std::ptr::null_mut();
    GdipCreateSolidFill(0xFF00_0000 | rgb, &mut brush);
    let mut path = std::ptr::null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    let (x, y, w, h) = (r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32);
    let d = ((radius * 2) as f32).min(w).min(h);
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    GdipFillPath(graphics, brush.cast(), path);
    GdipDeletePath(path);
    GdipDeleteBrush(brush.cast());
    GdipDeleteGraphics(graphics);
}

struct Painter {
    dc: HDC,
    dpi: i32,
    theme: Theme,
    hover: Option<Action>,
    zones: Vec<(RECT, Action)>,
}

impl Painter {
    fn rect(&self, x: i32, y: i32, w: i32, h: i32) -> RECT {
        let s = |v: i32| v * self.dpi / 96;
        RECT { left: s(x), top: s(y), right: s(x + w), bottom: s(y + h) }
    }

    unsafe fn round(&self, r: RECT, radius: i32, rgb: u32) {
        round(self.dc, r, radius * self.dpi / 96, rgb);
    }

    unsafe fn text(&self, mut r: RECT, text: &str, size: i32, weight: i32, rgb: u32, align: DRAW_TEXT_FORMAT) {
        let font = CreateFontW(
            -size * self.dpi / 96, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"),
        );
        let previous = SelectObject(self.dc, font.into());
        SetTextColor(self.dc, colorref(rgb));
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        DrawTextW(self.dc, &mut wide, &mut r, align | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX);
        SelectObject(self.dc, previous);
        let _ = DeleteObject(font.into());
    }

    fn fill_for(&self, action: Action, selected: bool) -> (u32, u32) {
        let t = &self.theme;
        if selected {
            (t.accent, t.on_accent)
        } else if self.hover == Some(action) {
            (t.hover, t.text)
        } else {
            (t.control, t.text)
        }
    }

    unsafe fn chip(&mut self, r: RECT, label: &str, selected: bool, action: Action) {
        let (fill, text) = self.fill_for(action, selected);
        self.round(r, 8, fill);
        self.text(r, label, 13, if selected { 600 } else { 400 }, text, DT_CENTER);
        self.zones.push((r, action));
    }

    unsafe fn switch(&mut self, y: i32, label: &str, on: bool, action: Action) {
        let t = &self.theme;
        let (track, knob) = if on { (t.accent, t.on_accent) } else { (t.control, t.muted) };
        let text = t.text;
        self.text(self.rect(28, y, 280, 28), label, 14, 400, text, DT_LEFT);
        self.round(self.rect(328, y + 3, 44, 22), 11, track);
        self.round(self.rect(if on { 353 } else { 331 }, y + 6, 16, 16), 8, knob);
        self.zones.push((self.rect(20, y, 360, 28), action));
    }

    unsafe fn card(&mut self, y: i32, height: i32, title: &str) {
        let (card, text) = (self.theme.card, self.theme.text);
        self.round(self.rect(12, y, 376, height), 12, card);
        self.text(self.rect(28, y + 8, 200, 24), title, 14, 700, text, DT_LEFT);
    }

    /// Estilos y, solo si el elegido lleva color, color y opacidad. Devuelve
    /// dónde acaba.
    unsafe fn look(&mut self, y: i32, base: u32, a: Appearance) -> i32 {
        let mut x = 28;
        for (i, ((style, name), width)) in STYLES.iter().zip([60, 90, 78, 56, 44]).enumerate() {
            let r = self.rect(x, y, width, 30);
            self.chip(r, name, a.style == *style, Action::Command(base + i as u32));
            x += width + 4;
        }
        if !matches!(a.style, Style::Color | Style::Acrylic) {
            return y + 30;
        }
        let y = y + 36;
        let [r, g, b] = a.color;
        let control = self.theme.control;
        self.round(self.rect(28, y, 40, 30), 8, control);
        self.round(self.rect(32, y + 4, 32, 22), 5, u32::from_be_bytes([0, r, g, b]));
        self.zones.push((self.rect(28, y, 40, 30), Action::Command(base + COLOR)));
        for (i, value) in OPACITIES.iter().enumerate() {
            let r = self.rect(76 + i as i32 * 60, y, 56, 30);
            self.chip(r, &format!("{value} %"), a.opacity == *value, Action::Command(base + OPACITY + i as u32));
        }
        y + 30
    }

    /// Dibuja todo y devuelve el alto que ocupa.
    unsafe fn draw(&mut self, config: &Config) -> i32 {
        let (text, muted, control) = (self.theme.text, self.theme.muted, self.theme.control);

        // Los iconos van primero: sus campos de texto quedan en un sitio fijo.
        self.card(12, 120, "Iconos");
        let windows = config.icon_px.is_none() && config.gap_px.is_none();
        let reset = self.rect(262, 18, 110, 26);
        self.chip(reset, "Como Windows", windows, Action::AsWindows);
        for (i, (_, _, _, row, label)) in FIELDS.iter().enumerate() {
            let row = *row;
            self.text(self.rect(28, row, 140, 32), label, 14, 400, text, DT_LEFT);
            let minus = self.rect(240, row + 1, 30, 30);
            self.chip(minus, "−", false, Action::Step(i, -1));
            self.round(self.rect(274, row + 1, 52, 30), 8, control);
            let plus = self.rect(330, row + 1, 30, 30);
            self.chip(plus, "+", false, Action::Step(i, 1));
            self.text(self.rect(364, row, 20, 32), "px", 12, 400, muted, DT_LEFT);
        }

        // El fondo de la tarjeta depende de lo que lleve: primero se mide.
        let tall = |a: Appearance| if matches!(a.style, Style::Color | Style::Acrylic) { 66 } else { 30 };
        let height = 36 + tall(config.desktop) + 8 + 28 + config.maximized.map_or(0, |m| 6 + tall(m)) + 10;
        let top = 142;
        self.card(top, height, "Aspecto de la barra");
        let y = self.look(top + 36, DESKTOP, config.desktop) + 8;
        self.switch(y, "Otro estilo al maximizar", config.maximized.is_some(), Action::OwnStyle);
        if let Some(maximized) = config.maximized {
            self.look(y + 34, MAXIMIZED, maximized);
        }

        let top = top + height + 10;
        let rows = [
            ("Iconos a la izquierda", system::get(Setting::Alignment) == 0, ALIGN_LEFT),
            ("Mostrar búsqueda", system::get(Setting::Search) != 0, SEARCH),
            ("Mostrar vista de tareas", system::get(Setting::TaskView) != 0, TASK_VIEW),
            ("Iniciar con Windows", system::autostart(), AUTOSTART),
        ];
        let height = 16 + 28 * rows.len() as i32;
        let card = self.theme.card;
        self.round(self.rect(12, top, 376, height), 12, card);
        for (i, (label, on, id)) in rows.into_iter().enumerate() {
            self.switch(top + 8 + i as i32 * 28, label, on, Action::Command(id));
        }
        top + height + 12
    }
}

/// Deja la ventana con el alto de su contenido, sin salirse de la pantalla.
unsafe fn fit(window: HWND, height: i32) {
    let dpi = GetDpiForWindow(window);
    let style = WINDOW_STYLE(GetWindowLongPtrW(window, GWL_STYLE) as u32);
    let mut frame = RECT { left: 0, top: 0, right: WIDTH * dpi as i32 / 96, bottom: height * dpi as i32 / 96 };
    let _ = AdjustWindowRectExForDpi(&mut frame, style, false, Default::default(), dpi);
    let mut at = RECT::default();
    let _ = GetWindowRect(window, &mut at);
    let mut area = RECT::default();
    let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some((&mut area as *mut RECT).cast()), Default::default());
    let (width, height) = (frame.right - frame.left, frame.bottom - frame.top);
    let y = at.top.min(area.bottom - height).max(area.top);
    let _ = SetWindowPos(window, None, at.left, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
}
unsafe fn paint(window: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let target = BeginPaint(window, &mut ps);
    let mut client = RECT::default();
    let _ = GetClientRect(window, &mut client);
    let dc = CreateCompatibleDC(Some(target));
    let bitmap = CreateCompatibleBitmap(target, client.right, client.bottom);
    let previous = SelectObject(dc, bitmap.into());

    let state = STATE.with_borrow(|s| s.as_ref().map(|s| s.hover));
    if let Some(hover) = state {
        let theme = theme();
        let background = CreateSolidBrush(colorref(theme.background));
        FillRect(dc, &client, background);
        let _ = DeleteObject(background.into());
        SetBkMode(dc, TRANSPARENT);
        let mut painter = Painter { dc, dpi: GetDpiForWindow(window) as i32, theme, hover, zones: Vec::new() };
        let height = painter.draw(&crate::config());
        let dpi = painter.dpi;
        if (client.bottom - height * dpi / 96).abs() > 1 {
            let _ = PostMessageW(Some(window), WM_FIT, WPARAM(height as usize), LPARAM(0));
        }
        STATE.with_borrow_mut(|s| {
            if let Some(s) = s {
                s.zones = painter.zones;
            }
        });
    }

    let _ = BitBlt(target, 0, 0, client.right, client.bottom, Some(dc), 0, 0, SRCCOPY);
    SelectObject(dc, previous);
    let _ = DeleteObject(bitmap.into());
    let _ = DeleteDC(dc);
    let _ = EndPaint(window, &ps);
}

fn action_at(lparam: LPARAM) -> Option<Action> {
    let at = POINT { x: (lparam.0 & 0xFFFF) as i16 as i32, y: (lparam.0 >> 16) as i16 as i32 };
    STATE.with_borrow(|s| {
        let zones = &s.as_ref()?.zones;
        zones.iter().find(|(r, _)| unsafe { PtInRect(r, at) }.as_bool()).map(|z| z.1)
    })
}

fn set_hover(window: HWND, hover: Option<Action>) {
    let changed = STATE.with_borrow_mut(|s| s.as_mut().is_some_and(|s| std::mem::replace(&mut s.hover, hover) != hover));
    if changed {
        let _ = unsafe { InvalidateRect(Some(window), None, false) };
    }
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_PAINT => paint(window),
        WM_ERASEBKGND => return LRESULT(1),
        WM_FIT => fit(window, wparam.0 as i32),
        WM_LBUTTONUP => match action_at(lparam) {
            Some(action) => act(action),
            // Pulsar fuera confirma lo escrito.
            None => {
                let _ = SetFocus(Some(window));
            }
        },
        WM_MOUSEMOVE => {
            let mut track = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: window,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut track);
            set_hover(window, action_at(lparam));
        }
        WM_MOUSELEAVE => set_hover(window, None),
        WM_COMMAND if (wparam.0 >> 16) as u32 == EN_KILLFOCUS => {
            let field = STATE.with_borrow(|s| s.as_ref().and_then(|s| s.edits.iter().position(|e| *e == lparam.0)));
            if let Some(field) = field {
                commit_edit(field);
            }
        }
        WM_CTLCOLOREDIT => {
            let theme = theme();
            let dc = HDC(wparam.0 as *mut _);
            SetTextColor(dc, colorref(theme.text));
            SetBkColor(dc, colorref(theme.control));
            return LRESULT(STATE.with_borrow(|s| s.as_ref().map_or(0, |s| s.edit_brush)));
        }
        WM_SETTINGCHANGE => {
            let _ = InvalidateRect(Some(window), None, false);
        }
        WM_CLOSE => {
            if !GetFocus().is_invalid() {
                let _ = SetFocus(Some(window));
            }
            let _ = DestroyWindow(window);
        }
        WM_DESTROY => {
            if let Some(state) = STATE.take() {
                let _ = DeleteObject(HGDIOBJ(state.edit_font as *mut _));
                let _ = DeleteObject(HGDIOBJ(state.edit_brush as *mut _));
                GdiplusShutdown(state.gdiplus);
            }
        }
        _ => return DefWindowProcW(window, message, wparam, lparam),
    }
    LRESULT(0)
}
