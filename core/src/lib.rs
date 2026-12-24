//! Tipos compartidos entre la app y el componente de Explorer. Sin Win32.

use serde::{Deserialize, Serialize};

/// CLSID del componente que se carga en Explorer.
pub const CLSID_RUSTBAR_TAP: u128 = 0x7c1f3b2a_9d4e_4f6b_a1c8_52e0d9b7f314;

/// Clase de la ventana oculta del componente. Cambiarla si cambia el protocolo.
pub const IPC_CLASS: &str = "RustBarTap4";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Style {
    Normal,
    #[default]
    Transparent,
    Blur,
    Acrylic,
    Color,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub style: Style,
    pub color: [u8; 3],
    /// 0..=100
    pub opacity: u8,
}

impl Appearance {
    /// Color en el formato `#AARRGGBB` de XAML.
    pub fn argb(&self) -> String {
        let alpha = (u32::from(self.opacity.min(100)) * 255 + 50) / 100;
        let [r, g, b] = self.color;
        format!("#{alpha:02X}{r:02X}{g:02X}{b:02X}")
    }

    /// El pincel XAML de este aspecto; `None` en `Normal`. El desenfoque no lo
    /// pone el pincel sino la ventana (ver `blurs`).
    pub fn xaml(&self) -> Option<String> {
        let color = match self.style {
            Style::Normal => return None,
            Style::Transparent | Style::Blur => "#00000000".to_string(),
            Style::Color | Style::Acrylic => self.argb(),
        };
        Some(format!(
            "<SolidColorBrush xmlns=\"http://schemas.microsoft.com/winfx/2006/xaml/presentation\" \
             Color=\"{color}\"/>"
        ))
    }

    /// Si la ventana de la barra debe difuminar lo que tiene detrás.
    pub fn blurs(&self) -> bool {
        matches!(self.style, Style::Blur | Style::Acrylic)
    }
}

impl Default for Appearance {
    fn default() -> Self {
        Self { style: Style::Transparent, color: [0, 0, 0], opacity: 60 }
    }
}

/// Lo que la app pide al componente.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    pub appearance: Appearance,
    /// Tamaño de los iconos en píxeles de pantalla; None, el de Windows.
    pub icon_px: Option<u8>,
    /// Espacio entre iconos en píxeles de pantalla; None, el de Windows.
    pub gap_px: Option<u8>,
}

impl Command {
    /// La barra tal como la deja Windows.
    pub const NORMAL: Command = Command {
        appearance: Appearance { style: Style::Normal, color: [0, 0, 0], opacity: 0 },
        icon_px: None,
        gap_px: None,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Modo de búsqueda que había antes de ocultarla.
    pub search_mode: Option<u32>,
    pub icon_px: Option<u8>,
    pub gap_px: Option<u8>,
    pub desktop: Appearance,
    pub maximized: Option<Appearance>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            search_mode: None,
            icon_px: None,
            gap_px: None,
            desktop: Appearance::default(),
            maximized: None,
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Config {
        let mut c: Config = toml::from_str(text).unwrap_or_default();
        c.icon_px = c.icon_px.map(clamp_icon);
        c.gap_px = c.gap_px.map(|g| g.min(MAX_GAP_PX));
        c.desktop.opacity = c.desktop.opacity.min(100);
        if let Some(m) = &mut c.maximized {
            m.opacity = m.opacity.min(100);
        }
        c
    }

    pub fn to_toml(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }

    pub fn active(&self, has_maximized: bool) -> Appearance {
        match self.maximized {
            Some(m) if has_maximized => m,
            _ => self.desktop,
        }
    }

    pub fn command(&self, has_maximized: bool) -> Command {
        Command {
            appearance: self.active(has_maximized),
            icon_px: self.icon_px,
            gap_px: self.gap_px,
        }
    }
}

const MAX_GAP_PX: u8 = 60;
/// En el protocolo, "como lo deja Windows".
const UNSET: u8 = u8::MAX;
/// Medidas de la barra en unidades XAML (píxeles al 100 %).
const BUTTON: f64 = 44.0;
const ICON: f64 = 24.0;

fn clamp_icon(px: u8) -> u8 {
    px.clamp(16, 60)
}

/// Tamaño del icono en unidades XAML, sin salirse de la barra.
fn icon_units(icon_px: Option<u8>, dpi: u32) -> f64 {
    icon_px.map_or(ICON, |px| (f64::from(px) * 96.0 / f64::from(dpi.max(96))).clamp(12.0, 40.0))
}

/// Cuánto hay que ampliar el icono de Windows; `None` si no hay que tocarlo.
pub fn icon_scale(icon_px: Option<u8>, dpi: u32) -> Option<f64> {
    let factor = icon_units(icon_px, dpi) / ICON;
    (icon_px.is_some() && factor != 1.0).then_some(factor)
}

/// Margen de cada lado de un botón para que entre dos iconos queden `gap_px`
/// píxeles. Puede ser negativo.
pub fn side_margin(gap_px: Option<u8>, icon_px: Option<u8>, dpi: u32) -> Option<f64> {
    let gap = f64::from(gap_px?) * 96.0 / f64::from(dpi.max(96));
    Some((gap - (BUTTON - icon_units(icon_px, dpi))) / 2.0)
}

pub fn encode(c: Command) -> [u8; 7] {
    let a = c.appearance;
    let [r, g, b] = a.color;
    [a.style as u8, r, g, b, a.opacity, c.icon_px.unwrap_or(UNSET), c.gap_px.unwrap_or(UNSET)]
}

pub fn decode(bytes: &[u8]) -> Option<Command> {
    let [style, r, g, b, opacity, icon, gap] = *<&[u8; 7]>::try_from(bytes).ok()?;
    let style = [Style::Normal, Style::Transparent, Style::Blur, Style::Acrylic, Style::Color]
        .get(style as usize)
        .copied()?;
    Some(Command {
        appearance: Appearance { style, color: [r, g, b], opacity: opacity.min(100) },
        icon_px: (icon != UNSET).then(|| clamp_icon(icon)),
        gap_px: (gap != UNSET).then(|| gap.min(MAX_GAP_PX)),
    })
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let c = Config::default();
        assert_eq!(Config::parse(&c.to_toml()), c);
    }

    #[test]
    fn roundtrip_with_every_field() {
        let c = Config { search_mode: Some(2), maximized: Some(Appearance::default()), ..Config::default() };
        assert_eq!(Config::parse(&c.to_toml()), c);
    }

    #[test]
    fn corrupt_gives_default() {
        assert_eq!(Config::parse("{{{"), Config::default());
    }

    #[test]
    fn opacity_is_clamped() {
        assert_eq!(Config::parse("[desktop]\nopacity = 250").desktop.opacity, 100);
    }

    #[test]
    fn maximized_override() {
        let mut c = Config::default();
        assert_eq!(c.active(true), c.desktop);
        let m = Appearance { style: Style::Acrylic, ..c.desktop };
        c.maximized = Some(m);
        assert_eq!(c.active(true), m);
        assert_eq!(c.active(false), c.desktop);
    }

    #[test]
    fn encode_decode_every_style() {
        for style in [Style::Normal, Style::Transparent, Style::Blur, Style::Acrylic, Style::Color] {
            let appearance = Appearance { style, color: [1, 2, 3], opacity: 40 };
            for (icon_px, gap_px) in [(None, None), (Some(36), Some(0))] {
                let c = Command { appearance, icon_px, gap_px };
                assert_eq!(decode(&encode(c)), Some(c));
            }
        }
    }

    #[test]
    fn pixel_values_stay_in_range() {
        let c = Config::parse("icon_px = 200\ngap_px = 200");
        assert_eq!((c.icon_px, c.gap_px), (Some(60), Some(60)));
        assert_eq!(Config::parse("icon_px = 3").icon_px, Some(16));
        assert_eq!(Config::default().icon_px, None);
    }

    #[test]
    fn command_carries_the_options() {
        let c = Config { icon_px: Some(32), gap_px: Some(12), ..Config::default() };
        assert_eq!(c.command(false), Command { appearance: c.desktop, icon_px: Some(32), gap_px: Some(12) });
        assert_eq!(Config::parse(&c.to_toml()), c);
    }

    #[test]
    fn icon_scale_is_relative_to_screen_pixels() {
        // A 150 % (144 ppp) el icono de Windows mide 36 px.
        assert_eq!(icon_scale(Some(36), 144), None);
        assert_eq!(icon_scale(Some(45), 144), Some(1.25));
        assert_eq!(icon_scale(Some(24), 96), None);
        assert_eq!(icon_scale(None, 144), None);
    }

    #[test]
    fn side_margin_leaves_the_requested_gap() {
        // Botón de 44 unidades e icono de 24: Windows deja 20 (30 px a 144 ppp).
        assert_eq!(side_margin(Some(30), None, 144), Some(0.0));
        assert_eq!(side_margin(Some(0), None, 144), Some(-10.0));
        assert_eq!(side_margin(Some(12), Some(48), 96), Some(4.0));
        assert_eq!(side_margin(None, Some(48), 144), None);
    }
    #[test]
    fn xaml_color_uses_opacity_as_alpha() {
        let a = Appearance { style: Style::Color, color: [255, 0, 16], opacity: 50 };
        assert_eq!(a.argb(), "#80FF0010");
        assert_eq!(Appearance { opacity: 100, ..a }.argb(), "#FFFF0010");
    }

    #[test]
    fn xaml_brush_per_style() {
        let a = Appearance { style: Style::Normal, color: [0, 120, 215], opacity: 60 };
        let of = |style| Appearance { style, ..a }.xaml();
        assert_eq!(of(Style::Normal), None);
        assert!(of(Style::Transparent).unwrap().contains("Color=\"#00000000\""));
        assert!(of(Style::Color).unwrap().contains("Color=\"#990078D7\""));
        assert_eq!(of(Style::Acrylic), of(Style::Color));
        assert_eq!(of(Style::Blur), of(Style::Transparent));
    }

    #[test]
    fn only_blur_and_acrylic_blur_the_window() {
        let blurs = |style| Appearance { style, ..Appearance::default() }.blurs();
        assert!(blurs(Style::Blur) && blurs(Style::Acrylic));
        assert!(!blurs(Style::Normal) && !blurs(Style::Transparent) && !blurs(Style::Color));
    }

    #[test]
    fn decode_rejects_garbage() {
        assert_eq!(decode(&[9, 0, 0, 0, 0]), None);
        assert_eq!(decode(&[]), None);
    }
}
