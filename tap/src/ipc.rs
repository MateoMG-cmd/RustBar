//! Ventana oculta que recibe el estilo desde la app y vigila que siga viva.

use crate::visual_tree::{log, set_command};
use rustbar_core::{Command, IPC_CLASS};
use std::cell::Cell;
use std::ffi::c_void;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::{
    GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN,
};
use windows::Win32::System::Threading::{
    OpenProcess, RegisterWaitForSingleObject, UnregisterWait, INFINITE, PROCESS_SYNCHRONIZE,
    WT_EXECUTEONLYONCE,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_core::{HSTRING, PCWSTR};

const WM_APP_EXITED: u32 = WM_APP + 1;

thread_local! {
    static CREATED: Cell<bool> = const { Cell::new(false) };
    /// PID, proceso y espera registrada de la app que manda ahora.
    static OWNER: Cell<(u32, isize, isize)> = const { Cell::new((0, 0, 0)) };
}

pub fn ensure_window() {
    // Crear la ventana puede dejar entrar otro aviso del árbol: solo se intenta una vez.
    if !CREATED.replace(true) {
        unsafe { create() };
    }
}

unsafe fn create() -> Option<HWND> {
    let mut module = Default::default();
    GetModuleHandleExW(
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN,
        PCWSTR(window_proc as *const () as *const u16),
        &mut module,
    )
    .ok()?;
    let instance = HINSTANCE::from(module);
    let class = HSTRING::from(IPC_CLASS);
    let class = PCWSTR(class.as_ptr());
    let wc = WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: instance, lpszClassName: class, ..Default::default() };
    RegisterClassW(&wc);
    let window = CreateWindowExW(
        Default::default(), class, None, Default::default(), 0, 0, 0, 0,
        Some(HWND_MESSAGE), None, Some(instance), None,
    );
    log(&format!("ventana={window:?}"));
    window.ok()
}

unsafe extern "system" fn app_exited(context: *mut c_void, _timed_out: bool) {
    let (window, pid) = *Box::from_raw(context as *mut (isize, u32));
    let _ = PostMessageW(Some(HWND(window as *mut c_void)), WM_APP_EXITED, WPARAM(pid as usize), LPARAM(0));
}

unsafe fn watch(window: HWND, pid: u32) {
    let (old_pid, process, wait) = OWNER.get();
    if old_pid == pid {
        return;
    }
    if wait != 0 {
        let _ = UnregisterWait(HANDLE(wait as *mut c_void));
        let _ = CloseHandle(HANDLE(process as *mut c_void));
    }
    OWNER.set((0, 0, 0));
    let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { return };
    let context = Box::into_raw(Box::new((window.0 as isize, pid)));
    let mut wait = HANDLE::default();
    if RegisterWaitForSingleObject(&mut wait, process, Some(app_exited), Some(context as *const c_void), INFINITE, WT_EXECUTEONLYONCE).is_ok() {
        OWNER.set((pid, process.0 as isize, wait.0 as isize));
    } else {
        drop(Box::from_raw(context));
        let _ = CloseHandle(process);
    }
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_COPYDATA => {
            let data = &*(lparam.0 as *const COPYDATASTRUCT);
            if data.lpData.is_null() {
                return LRESULT(0);
            }
            let bytes = std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize);
            let Some(command) = rustbar_core::decode(bytes) else { return LRESULT(0) };
            watch(window, data.dwData as u32);
            set_command(command);
            LRESULT(1)
        }
        WM_APP_EXITED => {
            if wparam.0 as u32 == OWNER.get().0 {
                set_command(Command::NORMAL);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(window, message, wparam, lparam),
    }
}
