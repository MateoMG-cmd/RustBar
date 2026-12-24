//! Sigue los elementos del árbol XAML de la barra. Todo corre en el hilo de la interfaz.

use crate::blur;
use crate::brush;
use crate::ipc;
use crate::xamlom::*;
use rustbar_core::{icon_scale, side_margin, Appearance, Command, Style};
use std::cell::RefCell;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
use windows_core::{implement, w, IUnknown, Interface, BSTR, HRESULT, PCWSTR};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Background,
    /// El borde superior de la barra.
    Stroke,
    Icon,
    /// El botón que contiene un icono; su margen fija el espacio.
    Button,
}

impl Kind {
    fn of(type_name: &str, name: &str) -> Option<Kind> {
        match (type_name, name) {
            ("Windows.UI.Xaml.Shapes.Rectangle", "BackgroundFill") => Some(Kind::Background),
            ("Windows.UI.Xaml.Shapes.Rectangle", "BackgroundStroke") => Some(Kind::Stroke),
            // Las aplicaciones usan una imagen; Inicio, un reproductor animado.
            ("Windows.UI.Xaml.Controls.Image", "Icon")
            | ("Microsoft.UI.Xaml.Controls.AnimatedVisualPlayer", "Icon") => Some(Kind::Icon),
            ("Taskbar.TaskListButton", _) | ("Taskbar.ExperienceToggleButton", _) => Some(Kind::Button),
            _ => None,
        }
    }

    /// La única propiedad que se toca en cada tipo de elemento.
    fn property(self) -> PCWSTR {
        match self {
            Kind::Background | Kind::Stroke => w!("Windows.UI.Xaml.Shapes.Shape.Fill"),
            Kind::Icon => w!("Windows.UI.Xaml.UIElement.RenderTransform"),
            Kind::Button => w!("Windows.UI.Xaml.FrameworkElement.Margin"),
        }
    }
}

#[derive(Clone)]
struct Element {
    handle: InstanceHandle,
    kind: Kind,
    property: u32,
    /// Valor que tenía. Con referencia propia: sin ella XAML lo libera al sustituirlo.
    original: Option<IUnknown>,
}

struct State {
    service: Option<IVisualTreeService2>,
    diagnostics: Option<IXamlDiagnostics>,
    elements: Vec<Element>,
    current: Command,
}

thread_local! {
    static STATE: RefCell<State> = const { RefCell::new(State {
        service: None,
        diagnostics: None,
        elements: Vec::new(),
        current: Command::NORMAL,
    }) };
}

/// Registro de diagnóstico, solo en compilaciones de depuración.
pub fn log(text: &str) {
    if cfg!(debug_assertions) {
        use std::io::Write;
        let path = std::env::temp_dir().join("rustbar_tap.log");
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{text}");
        }
    }
}

/// Cambia el estilo de todas las barras conocidas.
pub fn set_command(command: Command) {
    // Nunca se llama a Explorer ni a XAML con `STATE` prestado: pueden volver a
    // entrar aquí, y un préstamo doble cerraría Explorer (`panic = "abort"`).
    let previous = STATE.with_borrow_mut(|s| std::mem::replace(&mut s.current, command));
    blur::set(command.appearance.blurs());
    let (service, diagnostics, elements, current) = STATE.with_borrow(|s| {
        (s.service.clone(), s.diagnostics.clone(), s.elements.clone(), s.current)
    });
    let (Some(service), Some(diagnostics)) = (service, diagnostics) else { return };
    for e in &elements {
        if changes(e.kind, previous, current) {
            apply(&service, &diagnostics, e, current);
        }
    }
}

/// Si pasar de `old` a `new` afecta a un elemento de este tipo. Lo que no se ha
/// cambiado nunca no se toca.
fn changes(kind: Kind, old: Command, new: Command) -> bool {
    match kind {
        Kind::Background | Kind::Stroke => old.appearance != new.appearance,
        Kind::Icon => old.icon_px != new.icon_px,
        // El margen depende también del tamaño del icono.
        Kind::Button => old.gap_px != new.gap_px || (new.gap_px.is_some() && old.icon_px != new.icon_px),
    }
}

fn apply(service: &IVisualTreeService2, diagnostics: &IXamlDiagnostics, e: &Element, command: Command) {
    let register = |object: &IUnknown| {
        let mut handle = 0;
        unsafe { diagnostics.RegisterInstance(object.as_raw(), &mut handle) }.is_ok().then_some(handle)
    };
    let a = command.appearance;
    // `None` significa "quitar nuestro valor".
    let (restore, value) = match e.kind {
        Kind::Background | Kind::Stroke => {
            let brush = match a.style {
                Style::Normal => None,
                // El borde superior desaparece con cualquier estilo.
                _ if e.kind == Kind::Stroke => brush::transparent(),
                _ => brush::create(a),
            };
            (a.style == Style::Normal, brush.as_ref().and_then(register))
        }
        Kind::Icon => {
            let factor = icon_scale(command.icon_px, dpi());
            (factor.is_none(), factor.and_then(brush::scale).as_ref().and_then(register))
        }
        Kind::Button => {
            let margin = side_margin(command.gap_px, command.icon_px, dpi());
            (margin.is_none(), margin.and_then(|m| thickness(service, m)))
        }
    };
    let value = if restore { e.original.as_ref().and_then(register) } else { value };
    let hr = unsafe {
        match value {
            Some(value) => service.SetProperty(e.handle, value, e.property),
            None if restore => service.ClearProperty(e.handle, e.property),
            None => return,
        }
    };
    if hr.is_err() {
        log(&format!("poner propiedad {} -> {hr:?}", e.property));
    }
}

/// Puntos por pulgada de la barra, para pasar de píxeles a unidades XAML.
fn dpi() -> u32 {
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None).map_or(96, |w| GetDpiForWindow(w)) }
}

fn thickness(service: &IVisualTreeService2, side: f64) -> Option<InstanceHandle> {
    let type_name = BSTR::from("Windows.UI.Xaml.Thickness");
    let value = BSTR::from(format!("{side},0,{side},0"));
    let mut handle = 0;
    // Las BSTR se prestan: `as_ptr` no transfiere la propiedad.
    unsafe { service.CreateInstance(type_name.as_ptr().cast(), value.as_ptr().cast(), &mut handle) }
        .is_ok()
        .then_some(handle)
}

/// El objeto del valor actual de la propiedad, con su propia referencia.
unsafe fn current_value(
    service: &IVisualTreeService2,
    diagnostics: &IXamlDiagnostics,
    element: InstanceHandle,
    property: u32,
) -> Option<IUnknown> {
    let mut handle = 0;
    service.GetProperty(element, property, &mut handle).ok().ok()?;
    let mut object = std::ptr::null_mut();
    diagnostics.GetIInspectableFromHandle(handle, &mut object).ok().ok()?;
    (!object.is_null()).then(|| IUnknown::from_raw(object))
}

fn add(watcher: &Watcher, handle: InstanceHandle, kind: Kind) {
    let (service, diagnostics) = (&watcher.service, &watcher.diagnostics);
    if STATE.with_borrow(|s| s.elements.iter().any(|e| e.handle == handle)) {
        return;
    }
    let mut property = 0;
    if unsafe { service.GetPropertyIndex(handle, kind.property(), &mut property) }.is_err() {
        return log("elemento sin la propiedad esperada");
    }
    // El margen es un valor, no un objeto: se restaura quitando el nuestro.
    let original = (kind != Kind::Button)
        .then(|| unsafe { current_value(service, diagnostics, handle, property) })
        .flatten();
    let element = Element { handle, kind, property, original };
    let current = STATE.with_borrow_mut(|s| {
        s.service = Some(service.clone());
        s.diagnostics = Some(diagnostics.clone());
        s.elements.push(element.clone());
        s.current
    });
    if changes(kind, Command::NORMAL, current) {
        // Una barra nueva (otro monitor) también necesita el desenfoque.
        if kind == Kind::Background && current.appearance.blurs() {
            blur::set(true);
        }
        apply(service, diagnostics, &element, current);
    }
}

#[implement(IVisualTreeServiceCallback2, IVisualTreeServiceCallback)]
pub struct Watcher {
    pub service: IVisualTreeService2,
    pub diagnostics: IXamlDiagnostics,
}

impl IVisualTreeServiceCallback_Impl for Watcher_Impl {
    unsafe fn OnVisualTreeChange(
        &self,
        _relation: ParentChildRelation,
        element: VisualElement,
        mutation: i32,
    ) -> HRESULT {
        if mutation == MUTATION_ADD {
            let type_name = element.type_name.to_string();
            if let Some(kind) = Kind::of(&type_name, &element.name.to_string()) {
                ipc::ensure_window();
                add(&self.this, element.handle, kind);
            }
        } else {
            let removed = STATE.with_borrow_mut(|s| {
                let at = s.elements.iter().position(|e| e.handle == element.handle)?;
                Some(s.elements.swap_remove(at))
            });
            // Sus referencias COM se sueltan ya sin el préstamo.
            drop(removed);
        }
        HRESULT(0)
    }
}

impl IVisualTreeServiceCallback2_Impl for Watcher_Impl {
    unsafe fn OnElementStateChanged(&self, _e: InstanceHandle, _s: i32, _c: PCWSTR) -> HRESULT {
        HRESULT(0)
    }
}

/// El aspecto "transparente", para el borde de la barra.
pub fn transparent_appearance() -> Appearance {
    Appearance { style: Style::Transparent, color: [0, 0, 0], opacity: 0 }
}
