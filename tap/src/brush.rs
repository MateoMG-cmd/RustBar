//! Crea objetos XAML (pinceles y transformaciones) con `XamlReader`.
//! Solo se puede llamar desde el hilo de la interfaz.

use crate::visual_tree::{log, transparent_appearance};
use rustbar_core::Appearance;
use std::ffi::c_void;
use windows::Win32::System::WinRT::RoGetActivationFactory;
use windows_core::{interface, IUnknown, IUnknown_Vtbl, Interface, HRESULT, HSTRING};

/// `windows.ui.xaml.markup.h`. Las tres primeras ranuras son las de `IInspectable`.
#[interface("9891C6BD-534F-4955-B85A-8A8DC0DCA602")]
unsafe trait IXamlReaderStatics: IUnknown {
    unsafe fn GetIids(&self, count: *mut u32, iids: *mut *mut c_void) -> HRESULT;
    unsafe fn GetRuntimeClassName(&self, name: *mut *mut c_void) -> HRESULT;
    unsafe fn GetTrustLevel(&self, level: *mut i32) -> HRESULT;
    unsafe fn Load(&self, xaml: *mut c_void, result: *mut *mut c_void) -> HRESULT;
}

fn load(xaml: &str) -> Option<IUnknown> {
    let xaml = HSTRING::from(xaml);
    let class = HSTRING::from("Windows.UI.Xaml.Markup.XamlReader");
    let result = unsafe {
        RoGetActivationFactory::<IXamlReaderStatics>(&class).and_then(|reader| {
            let mut object = std::ptr::null_mut();
            // El HSTRING se presta: es un puntero transparente.
            reader.Load(std::mem::transmute_copy(&xaml), &mut object).ok()?;
            Ok(IUnknown::from_raw(object))
        })
    };
    result.inspect_err(|e| log(&format!("crear objeto XAML -> {e:?}"))).ok()
}

pub fn create(appearance: Appearance) -> Option<IUnknown> {
    load(&appearance.xaml()?)
}

pub fn transparent() -> Option<IUnknown> {
    create(transparent_appearance())
}

/// Escala un icono sin cambiar el hueco que ocupa. Al crecer lo hace sobre todo
/// hacia arriba, para no tapar el indicador de aplicación abierta.
pub fn scale(factor: f64) -> Option<IUnknown> {
    let center_y = if factor > 1.0 { 21 } else { 12 };
    load(&format!(
        "<ScaleTransform xmlns=\"http://schemas.microsoft.com/winfx/2006/xaml/presentation\" \
         ScaleX=\"{factor}\" ScaleY=\"{factor}\" CenterX=\"12\" CenterY=\"{center_y}\"/>"
    ))
}
