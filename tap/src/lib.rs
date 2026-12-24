//! DLL que Explorer carga a través de XAML Diagnostics.
#![cfg(windows)]

mod blur;
mod brush;
mod ipc;
mod visual_tree;
mod xamlom;

use std::ffi::c_void;
use visual_tree::{log, Watcher};
use windows::Win32::Foundation::{CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, S_FALSE};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows::Win32::System::Ole::{IObjectWithSite, IObjectWithSite_Impl};
use windows_core::{implement, IUnknown, Interface, Ref, BOOL, GUID, HRESULT};
use xamlom::{IVisualTreeService2, IVisualTreeServiceCallback2, IXamlDiagnostics};

#[implement(IObjectWithSite)]
struct Tap;

impl IObjectWithSite_Impl for Tap_Impl {
    fn SetSite(&self, site: Ref<'_, IUnknown>) -> windows_core::Result<()> {
        let Some(site) = site.as_ref() else { return Ok(()) };
        let service: IVisualTreeService2 = site.cast()?;
        let diagnostics: IXamlDiagnostics = site.cast()?;
        let raw = service.into_raw() as usize;
        let raw_diagnostics = diagnostics.into_raw() as usize;
        // Desde otro hilo: llamar aquí mismo bloquea Explorer.
        std::thread::spawn(move || unsafe {
            let service = IVisualTreeService2::from_raw(raw as *mut c_void);
            let diagnostics = IXamlDiagnostics::from_raw(raw_diagnostics as *mut c_void);
            let watcher: IVisualTreeServiceCallback2 = Watcher { service: service.clone(), diagnostics }.into();
            let hr = service.AdviseVisualTreeChange(watcher.into_raw());
            log(&format!("advise={hr:?}"));
        });
        Ok(())
    }

    fn GetSite(&self, _riid: *const GUID, _site: *mut *mut c_void) -> windows_core::Result<()> {
        Err(E_FAIL.into())
    }
}

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<'_, IUnknown>,
        riid: *const GUID,
        object: *mut *mut c_void,
    ) -> windows_core::Result<()> {
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let tap: IObjectWithSite = Tap.into();
        unsafe { tap.query(riid, object).ok() }
    }

    fn LockServer(&self, _lock: BOOL) -> windows_core::Result<()> {
        Ok(())
    }
}

#[no_mangle]
pub unsafe extern "system" fn DllGetClassObject(
    clsid: *const GUID,
    riid: *const GUID,
    object: *mut *mut c_void,
) -> HRESULT {
    if clsid.is_null() || *clsid != GUID::from_u128(rustbar_core::CLSID_RUSTBAR_TAP) {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    let factory: IClassFactory = Factory.into();
    factory.query(riid, object)
}

/// La DLL se queda cargada mientras viva Explorer.
#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}
