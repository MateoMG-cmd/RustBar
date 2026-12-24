//! Interfaces de `xamlOM.h` (SDK de Windows) que el crate `windows` no incluye.
//! El orden de los métodos es el de la vtable: no reordenar.
#![allow(non_snake_case, clippy::missing_safety_doc)]

use std::ffi::c_void;
use std::mem::ManuallyDrop;
use windows_core::{interface, IUnknown, IUnknown_Vtbl, BSTR, HRESULT, PCWSTR};

pub type InstanceHandle = u64;
pub const MUTATION_ADD: i32 = 0;

#[repr(C)]
pub struct ParentChildRelation {
    pub parent: InstanceHandle,
    pub child: InstanceHandle,
    pub child_index: u32,
}

/// Las cadenas pertenecen a quien llama: no se liberan.
#[repr(C)]
pub struct SourceInfo {
    pub file_name: ManuallyDrop<BSTR>,
    pub line: u32,
    pub column: u32,
    pub position: u32,
    pub hash: ManuallyDrop<BSTR>,
}

#[repr(C)]
pub struct VisualElement {
    pub handle: InstanceHandle,
    pub source: SourceInfo,
    pub type_name: ManuallyDrop<BSTR>,
    pub name: ManuallyDrop<BSTR>,
    pub num_children: u32,
}

#[interface("AA7A8931-80E4-4FEC-8F3B-553F87B4966E")]
pub unsafe trait IVisualTreeServiceCallback: IUnknown {
    pub unsafe fn OnVisualTreeChange(
        &self,
        relation: ParentChildRelation,
        element: VisualElement,
        mutation: i32,
    ) -> HRESULT;
}

#[interface("BAD9EB88-AE77-4397-B948-5FA2DB0A19EA")]
pub unsafe trait IVisualTreeServiceCallback2: IVisualTreeServiceCallback {
    pub unsafe fn OnElementStateChanged(
        &self,
        element: InstanceHandle,
        state: i32,
        context: PCWSTR,
    ) -> HRESULT;
}

#[interface("A593B11A-D17F-48BB-8F66-83910731C8A5")]
pub unsafe trait IVisualTreeService: IUnknown {
    pub unsafe fn AdviseVisualTreeChange(&self, callback: *mut c_void) -> HRESULT;
    pub unsafe fn UnadviseVisualTreeChange(&self, callback: *mut c_void) -> HRESULT;
    pub unsafe fn GetEnums(&self, count: *mut u32, enums: *mut *mut c_void) -> HRESULT;
    pub unsafe fn CreateInstance(
        &self,
        type_name: *const c_void,
        value: *const c_void,
        handle: *mut InstanceHandle,
    ) -> HRESULT;
    pub unsafe fn GetPropertyValuesChain(
        &self,
        handle: InstanceHandle,
        source_count: *mut u32,
        sources: *mut *mut c_void,
        property_count: *mut u32,
        values: *mut *mut c_void,
    ) -> HRESULT;
    pub unsafe fn SetProperty(&self, handle: InstanceHandle, value: InstanceHandle, index: u32) -> HRESULT;
    pub unsafe fn ClearProperty(&self, handle: InstanceHandle, index: u32) -> HRESULT;
    pub unsafe fn GetCollectionCount(&self, handle: InstanceHandle, size: *mut u32) -> HRESULT;
    pub unsafe fn GetCollectionElements(
        &self,
        handle: InstanceHandle,
        start: u32,
        count: *mut u32,
        values: *mut *mut c_void,
    ) -> HRESULT;
    pub unsafe fn AddChild(&self, parent: InstanceHandle, child: InstanceHandle, index: u32) -> HRESULT;
    pub unsafe fn RemoveChild(&self, parent: InstanceHandle, index: u32) -> HRESULT;
    pub unsafe fn ClearChildren(&self, parent: InstanceHandle) -> HRESULT;
}

#[interface("18C9E2B6-3F43-4116-9F2B-FF935D7770D2")]
pub unsafe trait IXamlDiagnostics: IUnknown {
    pub unsafe fn GetDispatcher(&self, dispatcher: *mut *mut c_void) -> HRESULT;
    pub unsafe fn GetUiLayer(&self, layer: *mut *mut c_void) -> HRESULT;
    pub unsafe fn GetApplication(&self, application: *mut *mut c_void) -> HRESULT;
    pub unsafe fn GetIInspectableFromHandle(&self, handle: InstanceHandle, instance: *mut *mut c_void) -> HRESULT;
    pub unsafe fn GetHandleFromIInspectable(&self, instance: *mut c_void, handle: *mut InstanceHandle) -> HRESULT;
    pub unsafe fn HitTest(&self, rect: [i32; 4], count: *mut u32, handles: *mut *mut InstanceHandle) -> HRESULT;
    pub unsafe fn RegisterInstance(&self, instance: *mut c_void, handle: *mut InstanceHandle) -> HRESULT;
}

#[interface("130F5136-EC43-4F61-89C7-9801A36D2E95")]
pub unsafe trait IVisualTreeService2: IVisualTreeService {
    pub unsafe fn GetPropertyIndex(&self, object: InstanceHandle, name: PCWSTR, index: *mut u32) -> HRESULT;
    pub unsafe fn GetProperty(&self, object: InstanceHandle, index: u32, value: *mut InstanceHandle) -> HRESULT;
}
