<div align="center">

<img src="app/assets/rustbar.png" width="96" alt="Icono de RustBar">

# RustBar

**Personaliza la barra de tareas de Windows 11 gastando lo mínimo. Escrito en Rust.**

[![CI](https://github.com/MateoMG-cmd/RustBar/actions/workflows/ci.yml/badge.svg)](https://github.com/MateoMG-cmd/RustBar/actions/workflows/ci.yml)
[![Licencia: MIT](https://img.shields.io/badge/licencia-MIT-blue.svg)](LICENSE)
![Windows 11](https://img.shields.io/badge/Windows-11-0078D4)
![Rust](https://img.shields.io/badge/Rust-stable-CE422B)

<img src="docs/img/configuracion.png" width="420" alt="Ventana de configuración de RustBar">

</div>

## Funciones

- **Aspecto de la barra:** normal, transparente, difuminado, acrílico o color, con opacidad.
- **Otro estilo al maximizar:** la barra cambia cuando hay una ventana maximizada.
- **Iconos a medida:** tamaño (16–60 px) y espacio entre ellos (0–60 px).
- **Opciones de Windows:** iconos a la izquierda, búsqueda y vista de tareas.
- **Inicio con Windows**, configuración al momento y tema claro u oscuro.

## Consumo

RustBar no sondea: solo se despierta cuando Windows avisa de un cambio.

| Medida | Valor aproximado |
|---|---|
| `rustbar.exe` | 490 KB |
| `rustbar_tap.dll` | 250 KB |
| Memoria privada de la app | 2,5–2,7 MB |

Medido en un solo equipo; los valores pueden variar.

## Instalación

Necesitas Windows 11 de 64 bits, [Rust](https://rustup.rs) (toolchain MSVC) y las Build Tools de C++.

```powershell
git clone https://github.com/MateoMG-cmd/RustBar.git
cd RustBar
cargo build --release
```

Copia `target\release\rustbar.exe` y `target\release\rustbar_tap.dll` a una misma carpeta y ejecuta `rustbar.exe`.

## Uso

- **Clic** en el icono junto al reloj: abre la configuración.
- **Clic derecho:** Configuración o Salir. Al salir, la barra vuelve a la normalidad.

La configuración se guarda en `%APPDATA%\RustBar\config.toml`.

## Cómo funciona

Windows 11 dibuja la barra con XAML dentro de `explorer.exe`. RustBar carga ahí una DLL pequeña mediante la API oficial de diagnóstico de XAML (`InitializeXamlDiagnosticsEx`), que ajusta los elementos de la barra. La app le envía las órdenes por un mensaje de ventana.

| Carpeta | Contenido |
|---|---|
| `app/` | Icono, ventana de configuración y carga del componente |
| `tap/` | DLL que vive en Explorer |
| `core/` | Configuración y protocolo, sin Win32 |

## Límites y avisos

- Probado solo en Windows 11, compilación 26300, con un monitor y escala del 150 %. Una actualización de Windows puede romperlo.
- Carga código dentro de Explorer y los binarios no están firmados: algún antivirus podría marcarlo. Úsalo bajo tu responsabilidad.
- El estilo de ventana maximizada se aplica a las barras de todos los monitores.
- El componente queda en Explorer, sin hacer nada, hasta que este se reinicie. Tras actualizar RustBar, reinicia Explorer.

## Desinstalar

1. Desactiva **Iniciar con Windows** y elige **Salir**.
2. Reinicia Explorer o cierra sesión.
3. Borra la carpeta del programa y `%APPDATA%\RustBar`.

## Licencia y marcas

El código está bajo licencia [MIT](LICENSE).

El logo de Rust, que aparece modificado en el icono, es una marca de la Rust Foundation y **no** está cubierto por esa licencia ([política de marcas](https://rustfoundation.org/policy/rust-trademark-policy/)). RustBar es un proyecto independiente, sin relación ni respaldo de la Rust Foundation ni de Microsoft.
