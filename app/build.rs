//! Incrusta `assets/rustbar.ico` en el ejecutable (recurso de icono número 1).
//! Escribe el archivo `.res` a mano para no depender de `rc.exe` ni de otra caja.

use std::{env, fs, path::PathBuf};

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;

/// Una entrada de un `.res`: cabecera de 32 bytes y datos alineados a 4.
fn entry(out: &mut Vec<u8>, kind: u16, name: u16, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes());
    for id in [kind, name] {
        out.extend([0xFF, 0xFF]);
        out.extend(id.to_le_bytes());
    }
    // Versión de datos, atributos, idioma, versión y características.
    out.extend([0; 16]);
    out.extend(data);
    out.resize(out.len().next_multiple_of(4), 0);
}

fn main() {
    println!("cargo:rerun-if-changed=assets/rustbar.ico");
    let ico = fs::read("assets/rustbar.ico").expect("falta assets/rustbar.ico");
    let count = u16::from_le_bytes([ico[4], ico[5]]);

    let mut res = Vec::new();
    // La primera entrada de un .res está vacía.
    entry(&mut res, 0, 0, &[]);
    let mut group = ico[..6].to_vec();
    for i in 0..usize::from(count) {
        let dir = &ico[6 + 16 * i..22 + 16 * i];
        let size = u32::from_le_bytes(dir[8..12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(dir[12..16].try_into().unwrap()) as usize;
        let id = i as u16 + 1;
        entry(&mut res, RT_ICON, id, &ico[offset..offset + size]);
        // En el grupo, el desplazamiento del archivo se sustituye por el número.
        group.extend(&dir[..12]);
        group.extend(id.to_le_bytes());
    }
    entry(&mut res, RT_GROUP_ICON, 1, &group);

    let path = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("icon.res");
    fs::write(&path, res).unwrap();
    println!("cargo:rustc-link-arg-bins={}", path.display());
}
