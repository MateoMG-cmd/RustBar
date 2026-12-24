//! Identificadores del menú y su efecto sobre la configuración. Sin Win32.

use rustbar_core::{Appearance, Config, Style};

/// Bases de cada submenú: `+0..5` estilo, `+COLOR`, `+OPACITY+i`.
pub const DESKTOP: u32 = 100;
pub const MAXIMIZED: u32 = 200;
pub const COLOR: u32 = 10;
pub const OPACITY: u32 = 20;
pub const SAME_AS_DESKTOP: u32 = 250;
pub const ALIGN_LEFT: u32 = 300;
pub const SEARCH: u32 = 301;
pub const TASK_VIEW: u32 = 302;
pub const AUTOSTART: u32 = 303;
pub const EXIT: u32 = 399;
pub const OPEN: u32 = 398;
pub const ICON_SIZE: u32 = 400;
pub const GAP: u32 = 500;

pub const STYLES: [(Style, &str); 5] = [
    (Style::Normal, "Normal"),
    (Style::Transparent, "Transparente"),
    (Style::Blur, "Difuminado"),
    (Style::Acrylic, "Acrílico"),
    (Style::Color, "Color"),
];
pub const OPACITIES: [u8; 5] = [20, 40, 60, 80, 100];

/// Milisegundos hasta el reintento número `tries` de cargar el componente:
/// seguidos al principio y espaciados después, para un Explorer lento al iniciar
/// sesión. `None` cuando ya no merece la pena.
pub fn retry_delay(tries: u32) -> Option<u32> {
    match tries {
        0..=20 => Some(250),
        21..=60 => Some(2000),
        _ => None,
    }
}

/// `(modo nuevo, modo recordado)` al pulsar "Mostrar búsqueda". El modo puede ser
/// icono, cuadro o etiqueta: al volver se restaura el que había.
pub fn toggle_search(current: u32, saved: Option<u32>) -> (u32, Option<u32>) {
    if current != 0 {
        (0, Some(current))
    } else {
        (saved.unwrap_or(1), saved)
    }
}

/// Lo escrito en el cuadro de píxeles: vacío es "como Windows" y lo que se sale
/// del rango se ajusta. `None` si no es un número.
pub fn parse_px(text: &str, min: u8, max: u8) -> Option<Option<u8>> {
    let text = text.trim();
    if text.is_empty() {
        return Some(None);
    }
    let value: u32 = text.parse().ok()?;
    Some(Some(value.clamp(min.into(), max.into()) as u8))
}

/// El valor al pulsar `+` o `−`: sin elegir, se parte de lo que usa Windows.
pub fn stepped(current: Option<u8>, windows: u8, delta: i8, min: u8, max: u8) -> u8 {
    current.unwrap_or(windows).saturating_add_signed(delta).clamp(min, max)
}

/// Aplica una orden de aspecto. Devuelve `false` si el identificador no lo es.
/// El color se elige aparte, con el diálogo de Windows.
pub fn apply(config: &mut Config, id: u32) -> bool {
    if id == SAME_AS_DESKTOP {
        config.maximized = None;
        return true;
    }
    let (base, offset) = (id / 100 * 100, id % 100);
    if base != DESKTOP && base != MAXIMIZED {
        return false;
    }
    let style = STYLES.get(offset as usize).map(|s| s.0);
    let opacity = offset.checked_sub(OPACITY).and_then(|i| OPACITIES.get(i as usize)).copied();
    if style.is_none() && opacity.is_none() {
        return false;
    }
    let target: &mut Appearance = if base == DESKTOP {
        &mut config.desktop
    } else {
        config.maximized.get_or_insert(config.desktop)
    };
    target.style = style.unwrap_or(target.style);
    target.opacity = opacity.unwrap_or(target.opacity);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_command_changes_only_its_target() {
        let mut c = Config::default();
        assert!(apply(&mut c, DESKTOP + 3));
        assert_eq!(c.desktop.style, Style::Acrylic);
        assert_eq!(c.maximized, None);
    }

    #[test]
    fn maximized_starts_from_desktop_and_can_be_removed() {
        let mut c = Config::default();
        c.desktop.opacity = 80;
        assert!(apply(&mut c, MAXIMIZED + 4));
        assert_eq!(c.maximized.map(|m| (m.style, m.opacity)), Some((Style::Color, 80)));
        assert!(apply(&mut c, SAME_AS_DESKTOP));
        assert_eq!(c.maximized, None);
    }

    #[test]
    fn opacity_command() {
        let mut c = Config::default();
        assert!(apply(&mut c, DESKTOP + OPACITY));
        assert_eq!(c.desktop.opacity, 20);
    }

    #[test]
    fn plus_and_minus_start_from_what_windows_uses() {
        assert_eq!(stepped(None, 36, 1, 16, 60), 37);
        assert_eq!(stepped(Some(40), 36, -1, 16, 60), 39);
        assert_eq!(stepped(Some(60), 36, 1, 16, 60), 60);
        assert_eq!(stepped(Some(0), 30, -1, 0, 60), 0);
    }

    #[test]
    fn typed_pixels() {
        assert_eq!(parse_px(" 33 ", 16, 60), Some(Some(33)));
        // Fuera de rango se ajusta al límite.
        assert_eq!(parse_px("5", 16, 60), Some(Some(16)));
        assert_eq!(parse_px("99999", 0, 60), Some(Some(60)));
        // Vacío: como Windows.
        assert_eq!(parse_px("", 16, 60), Some(None));
        // Otra cosa (pegada) no cambia nada.
        assert_eq!(parse_px("-3", 16, 60), None);
        assert_eq!(parse_px("abc", 16, 60), None);
    }
    #[test]
    fn retries_are_quick_then_spaced_then_stop() {
        assert_eq!(retry_delay(1), Some(250));
        assert_eq!(retry_delay(20), Some(250));
        assert_eq!(retry_delay(21), Some(2000));
        assert_eq!(retry_delay(60), Some(2000));
        assert_eq!(retry_delay(61), None);
    }

    #[test]
    fn hiding_search_remembers_the_mode_it_had() {
        assert_eq!(toggle_search(2, None), (0, Some(2)));
        assert_eq!(toggle_search(0, Some(2)), (2, Some(2)));
        assert_eq!(toggle_search(0, None), (1, None));
    }

    #[test]
    fn other_commands_are_ignored() {
        let mut c = Config::default();
        assert!(!apply(&mut c, EXIT));
        assert!(!apply(&mut c, 0));
        assert_eq!(c, Config::default());
    }
}
