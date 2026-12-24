//! RustBar: icono de bandeja que manda el estilo al componente de Explorer.
//! No sondea: todo llega como mensaje o aviso de Windows.
#![windows_subsystem = "windows"]

mod inject;
mod maximized;
mod menu;
mod settings;
mod system;
mod tray;

use maximized::Hooks;
use rustbar_core::{encode, Command, Config, IPC_CLASS};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use system::Setting;
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Accessibility::HWINEVENTHOOK;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_core::{w, Result, HSTRING, PCWSTR};

const TIMER_SEND: usize = 1;
const TIMER_MAXIMIZED: usize = 2;

#[derive(Default)]
struct App {
    config: Config,
    hooks: Option<Hooks>,
    has_maximized: bool,
    tries: u32,
    /// XAML Diagnostics ya aceptó la carga: no hay que repetirla.
    injected: bool,
    icon: bool,
    error: Option<String>,
}

thread_local! {
    static APP: RefCell<App> = RefCell::default();
}
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static CHECK_PENDING: AtomicBool = AtomicBool::new(false);

fn config_path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("RustBar").join("config.toml"))
}

fn save(config: &Config) {
    if let Some(path) = config_path() {
        let _ = path.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(path, config.to_toml());
    }
}

/// Envía la orden al componente. `false` si aún no está cargado.
fn send(command: Command) -> bool {
    let class = HSTRING::from(IPC_CLASS);
    let bytes = encode(command);
    let data = COPYDATASTRUCT {
        dwData: std::process::id() as usize,
        cbData: bytes.len() as u32,
        lpData: bytes.as_ptr() as *mut _,
    };
    unsafe {
        let Ok(target) = FindWindowExW(Some(HWND_MESSAGE), None, PCWSTR(class.as_ptr()), None) else {
            return false;
        };
        SendMessageTimeoutW(
            target, WM_COPYDATA, WPARAM(0), LPARAM(&data as *const _ as isize),
            SMTO_ABORTIFHUNG, 2000, None,
        )
        .0 != 0
    }
}

fn loaded() -> bool {
    let class = HSTRING::from(IPC_CLASS);
    unsafe { FindWindowExW(Some(HWND_MESSAGE), None, PCWSTR(class.as_ptr()), None) }.is_ok()
}

/// Deja todo como debe estar: icono, componente cargado y estilo enviado. Lo que
/// falle se reintenta con un temporizador.
fn refresh(window: HWND) {
    let (icon, injected, command) =
        APP.with_borrow(|a| (a.icon, a.injected, a.config.command(a.has_maximized)));
    let icon = icon || tray::add(window);
    let mut error = None;
    let injected = injected
        || loaded()
        || match inject::staged_dll().map_err(windows_core::Error::from).and_then(|d| inject::inject(&d)) {
            Ok(()) => true,
            Err(e) => {
                error = Some(e.message());
                false
            }
        };
    let sent = send(command);
    let tries = APP.with_borrow_mut(|a| {
        a.icon = icon;
        a.injected = injected;
        a.error = error.or(a.error.take());
        a.tries += 1;
        a.tries
    });
    unsafe {
        let _ = KillTimer(Some(window), TIMER_SEND);
        if icon && sent {
            return;
        }
        if let Some(delay) = menu::retry_delay(tries) {
            SetTimer(Some(window), TIMER_SEND, delay, None);
        } else if let Some(error) = APP.with_borrow(|a| a.error.clone()).filter(|_| !injected) {
            let text = HSTRING::from(format!("No se pudo cargar el componente en Explorer: {error}"));
            MessageBoxW(None, &text, w!("RustBar"), MB_ICONERROR);
        }
    }
}

/// Empieza de cero: al arrancar y cuando Explorer se reinicia.
fn connect(window: HWND) {
    APP.with_borrow_mut(|a| {
        a.tries = 0;
        a.injected = false;
        a.icon = false;
        a.error = None;
    });
    refresh(window);
}

/// Los avisos de ventanas solo se piden si hay un estilo para maximizadas.
fn update_hooks() {
    APP.with_borrow_mut(|a| {
        if a.config.maximized.is_none() {
            a.hooks = None;
            a.has_maximized = false;
        } else {
            if a.hooks.is_none() {
                a.hooks = Some(Hooks::install(Some(window_event)));
            }
            a.has_maximized = maximized::any_maximized();
        }
    });
}

unsafe extern "system" fn window_event(
    _hook: HWINEVENTHOOK, _event: u32, _window: HWND, object: i32, child: i32, _thread: u32, _time: u32,
) {
    // Se descartan cursor, cursor de texto y elementos internos.
    if object == OBJID_WINDOW.0 && child == 0 && !CHECK_PENDING.swap(true, Ordering::Relaxed) {
        let window = HWND(WINDOW.load(Ordering::Relaxed) as *mut _);
        SetTimer(Some(window), TIMER_MAXIMIZED, 100, None);
    }
}

/// La configuración actual, para la ventana.
pub(crate) fn config() -> Config {
    APP.with_borrow(|a| a.config)
}

/// Guarda y aplica.
fn store(window: HWND, config: Config) {
    save(&config);
    APP.with_borrow_mut(|a| {
        a.config = config;
        a.tries = 0;
    });
    update_hooks();
    refresh(window);
}

/// Tamaño o espacio en píxeles; `None` es "como Windows".
pub(crate) fn set_px(window: HWND, id: u32, value: Option<u8>) {
    let mut config = config();
    if id == menu::ICON_SIZE {
        config.icon_px = value;
    } else {
        config.gap_px = value;
    }
    store(window, config);
}

pub(crate) fn command(window: HWND, id: u32) {
    let toggle = |s: Setting, on: u32| system::set(s, if system::get(s) == 0 { on } else { 0 });
    match id {
        0 => return,
        menu::ALIGN_LEFT => return toggle(Setting::Alignment, 1),
        menu::SEARCH => {
            let saved = APP.with_borrow(|a| a.config.search_mode);
            let (mode, saved) = menu::toggle_search(system::get(Setting::Search), saved);
            let config = APP.with_borrow_mut(|a| {
                a.config.search_mode = saved;
                a.config
            });
            save(&config);
            return system::set(Setting::Search, mode);
        }
        menu::TASK_VIEW => return toggle(Setting::TaskView, 1),
        menu::AUTOSTART => return system::set_autostart(!system::autostart()),
        menu::EXIT => {
            let _ = unsafe { DestroyWindow(window) };
            return;
        }
        _ => {}
    }
    let mut config = config();
    if id % 100 == menu::COLOR {
        let maximized = id == menu::MAXIMIZED + menu::COLOR;
        let current = if maximized { config.maximized.unwrap_or(config.desktop) } else { config.desktop };
        let owner = settings::window().unwrap_or(window);
        let Some(chosen) = tray::choose_color(owner, current) else { return };
        if maximized {
            config.maximized = Some(chosen);
        } else {
            config.desktop = chosen;
        }
    } else if !menu::apply(&mut config, id) {
        return;
    }
    store(window, config);
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        tray::WM_TRAY => {
            let event = lparam.0 as u32;
            if event == WM_LBUTTONUP {
                settings::open(window);
            } else if event == WM_RBUTTONUP {
                // Sin préstamo abierto: el menú tiene su propio bucle de mensajes.
                match tray::show(window) {
                    menu::OPEN => settings::open(window),
                    id => command(window, id),
                }
                settings::sync();
            }
        }
        WM_TIMER if wparam.0 == TIMER_SEND => {
            // Se para antes de seguir: cargar el componente puede tardar.
            let _ = KillTimer(Some(window), TIMER_SEND);
            refresh(window);
        }
        WM_TIMER if wparam.0 == TIMER_MAXIMIZED => {
            let _ = KillTimer(Some(window), TIMER_MAXIMIZED);
            CHECK_PENDING.store(false, Ordering::Relaxed);
            let found = maximized::any_maximized();
            if APP.with_borrow_mut(|a| std::mem::replace(&mut a.has_maximized, found) != found) {
                APP.with_borrow_mut(|a| a.tries = 0);
                refresh(window);
            }
        }
        WM_DESTROY => {
            send(Command::NORMAL);
            tray::remove(window);
            PostQuitMessage(0);
        }
        // Explorer se ha reiniciado: hay que volver a empezar.
        m if m == TASKBAR_CREATED.load(Ordering::Relaxed) => {
            connect(window);
        }
        _ => return DefWindowProcW(window, message, wparam, lparam),
    }
    LRESULT(0)
}

fn run() -> Result<()> {
    unsafe {
        // El manejador se conserva hasta salir: es lo que marca "ya estoy abierta".
        let _instance = CreateMutexW(None, false, w!("Local\\RustBar"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::Relaxed);
        let module = GetModuleHandleW(None)?;
        let class = w!("RustBarApp");
        let wc = WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: module.into(), lpszClassName: class, ..Default::default() };
        RegisterClassW(&wc);
        // Ventana oculta pero de nivel superior: las de solo mensajes no reciben difusiones.
        let window = CreateWindowExW(
            Default::default(), class, w!("RustBar"), Default::default(), 0, 0, 0, 0,
            None, None, Some(module.into()), None,
        )?;
        WINDOW.store(window.0 as isize, Ordering::Relaxed);
        let text = config_path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        APP.with_borrow_mut(|a| a.config = Config::parse(&text));
        update_hooks();
        connect(window);

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            if !settings::pre_translate(&message) {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        unsafe {
            MessageBoxW(None, &HSTRING::from(error.message()), w!("RustBar"), MB_ICONERROR);
        }
    }
}
