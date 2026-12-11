// Temas da UI (v11): Cybergrunge, Photoshop Clássico, Affinity Escuro e Claro.
// v12: + Vaporwave e Matrix (6 no total).
// O tema padrão é o Photoshop Clássico, que reproduz exatamente o visual
// atual do app (cinza #252525/#303030 com roxo #8B35C8), para nada mudar
// para quem já usa o app.

use eframe::egui::{self, Color32};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Theme {
    Cybergrunge,
    PhotoshopClassic,
    AffinityDark,
    Light,
    Vaporwave,
    Matrix,
}

impl Theme {
    pub(crate) fn all() -> [Theme; 6] {
        [
            Theme::Cybergrunge,
            Theme::PhotoshopClassic,
            Theme::AffinityDark,
            Theme::Light,
            Theme::Vaporwave,
            Theme::Matrix,
        ]
    }

    pub(crate) fn name(&self) -> &'static str {
        match self {
            Theme::Cybergrunge => "Cybergrunge",
            Theme::PhotoshopClassic => "Photoshop Clássico",
            Theme::AffinityDark => "Affinity Escuro",
            Theme::Light => "Claro",
            Theme::Vaporwave => "Vaporwave",
            Theme::Matrix => "Matrix",
        }
    }

    pub(crate) fn from_str(s: &str) -> Theme {
        match s {
            "cybergrunge" => Theme::Cybergrunge,
            "affinity" => Theme::AffinityDark,
            "light" | "claro" => Theme::Light,
            "vaporwave" => Theme::Vaporwave,
            "matrix" => Theme::Matrix,
            _ => Theme::PhotoshopClassic,
        }
    }

    pub(crate) fn id(&self) -> &'static str {
        match self {
            Theme::Cybergrunge => "cybergrunge",
            Theme::PhotoshopClassic => "photoshop",
            Theme::AffinityDark => "affinity",
            Theme::Light => "light",
            Theme::Vaporwave => "vaporwave",
            Theme::Matrix => "matrix",
        }
    }

    /// Cor de fundo da barra de menus.
    pub(crate) fn menu_fill(&self) -> Color32 {
        match self {
            Theme::Cybergrunge => Color32::from_rgb(0x14, 0x0A, 0x18),
            Theme::PhotoshopClassic => Color32::from_rgb(0x38, 0x38, 0x38),
            Theme::AffinityDark => Color32::from_rgb(0x33, 0x33, 0x33),
            Theme::Light => Color32::from_rgb(0xE8, 0xE8, 0xE8),
            Theme::Vaporwave => Color32::from_rgb(0x2A, 0x10, 0x4A),
            Theme::Matrix => Color32::from_rgb(0x00, 0x1A, 0x00),
        }
    }

    /// Cor de fundo da barra de opções e do painel de camadas.
    pub(crate) fn panel_fill(&self) -> Color32 {
        match self {
            Theme::Cybergrunge => Color32::from_rgb(0x12, 0x12, 0x1A),
            Theme::PhotoshopClassic => Color32::from_rgb(0x30, 0x30, 0x30),
            Theme::AffinityDark => Color32::from_rgb(0x2B, 0x2B, 0x2B),
            Theme::Light => Color32::from_rgb(0xF2, 0xF2, 0xF2),
            Theme::Vaporwave => Color32::from_rgb(0x1E, 0x0B, 0x33),
            Theme::Matrix => Color32::from_rgb(0x00, 0x0D, 0x00),
        }
    }

    /// Cor de fundo da barra de ferramentas.
    pub(crate) fn toolbar_fill(&self) -> Color32 {
        match self {
            Theme::Cybergrunge => Color32::from_rgb(0x0E, 0x0E, 0x16),
            Theme::PhotoshopClassic => Color32::from_rgb(0x2B, 0x2B, 0x2B),
            Theme::AffinityDark => Color32::from_rgb(0x25, 0x25, 0x25),
            Theme::Light => Color32::from_rgb(0xE0, 0xE0, 0xE0),
            Theme::Vaporwave => Color32::from_rgb(0x18, 0x08, 0x29),
            Theme::Matrix => Color32::from_rgb(0x00, 0x08, 0x00),
        }
    }

    /// Cor de destaque (seleção, botões ativos, títulos de seção).
    pub(crate) fn accent(&self) -> Color32 {
        match self {
            Theme::Cybergrunge => Color32::from_rgb(0xFF, 0x00, 0xE5),
            Theme::PhotoshopClassic => Color32::from_rgb(0x8B, 0x35, 0xC8),
            Theme::AffinityDark => Color32::from_rgb(0x4A, 0x90, 0xD9),
            Theme::Light => Color32::from_rgb(0x8B, 0x35, 0xC8),
            Theme::Vaporwave => Color32::from_rgb(0xFF, 0x71, 0xCE),
            Theme::Matrix => Color32::from_rgb(0x00, 0xFF, 0x41),
        }
    }

    pub(crate) fn visuals(&self) -> egui::Visuals {
        match self {
            Theme::PhotoshopClassic => photoshop_classic_visuals(),
            Theme::Cybergrunge => cybergrunge_visuals(),
            Theme::AffinityDark => affinity_dark_visuals(),
            Theme::Light => light_visuals(),
            Theme::Vaporwave => vaporwave_visuals(),
            Theme::Matrix => matrix_visuals(),
        }
    }
}

/// Visual atual do app (v6, Photoshop Clássico): cinza escuro, cantos
/// quadrados (raio máx. 2px), roxo #8B35C8 como destaque.
fn photoshop_classic_visuals() -> egui::Visuals {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = Color32::from_rgb(0x30, 0x30, 0x30);
    visuals.panel_fill = Color32::from_rgb(0x25, 0x25, 0x25);
    visuals.extreme_bg_color = Color32::from_rgb(0x25, 0x25, 0x25);
    visuals.faint_bg_color = Color32::from_rgb(0x38, 0x38, 0x38);
    visuals.window_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x48, 0x48, 0x48));
    visuals.window_corner_radius = egui::CornerRadius::same(2);
    visuals.menu_corner_radius = egui::CornerRadius::same(2);
    visuals.window_shadow = egui::Shadow { offset: [0, 0], blur: 2, spread: 0, color: Color32::from_black_alpha(60) };
    visuals.popup_shadow = egui::Shadow { offset: [0, 0], blur: 2, spread: 0, color: Color32::from_black_alpha(60) };
    visuals.widgets.noninteractive.bg_fill = Color32::from_rgb(0x30, 0x30, 0x30);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x48, 0x48, 0x48));
    visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(2);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(0x38, 0x38, 0x38);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0xA3, 0xA3, 0xA3));
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(2);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x48, 0x48, 0x48);
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0xC4, 0x4A, 0xFF));
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(2);
    visuals.widgets.active.bg_fill = Color32::from_rgb(0x8B, 0x35, 0xC8);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(2);
    visuals.widgets.open.bg_fill = Color32::from_rgb(0x8B, 0x35, 0xC8);
    visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.open.corner_radius = egui::CornerRadius::same(2);
    visuals.selection.bg_fill = Color32::from_rgb(0x5A, 0x2A, 0x7A);
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0xC4, 0x4A, 0xFF));
    visuals.override_text_color = Some(Color32::from_rgb(0xD4, 0xD4, 0xD4));
    visuals.hyperlink_color = Color32::from_rgb(0x35, 0xDD, 0xEB);
    visuals
}

/// Cybergrunge: fundo quase preto, magenta #FF00E5 + ciano #00FFF9.
fn cybergrunge_visuals() -> egui::Visuals {
    let mut v = photoshop_classic_visuals();
    v.window_fill = Color32::from_rgb(0x12, 0x12, 0x1A);
    v.panel_fill = Color32::from_rgb(0x0D, 0x0D, 0x14);
    v.extreme_bg_color = Color32::from_rgb(0x0D, 0x0D, 0x14);
    v.faint_bg_color = Color32::from_rgb(0x1E, 0x12, 0x26);
    v.window_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0xFF, 0x00, 0xE5));
    v.widgets.noninteractive.bg_fill = Color32::from_rgb(0x12, 0x12, 0x1A);
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0xFF, 0x00, 0xE5));
    v.widgets.inactive.bg_fill = Color32::from_rgb(0x1E, 0x12, 0x26);
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x00, 0xFF, 0xF9));
    v.widgets.hovered.bg_fill = Color32::from_rgb(0x3A, 0x0A, 0x33);
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x00, 0xFF, 0xF9));
    v.widgets.active.bg_fill = Color32::from_rgb(0xFF, 0x00, 0xE5);
    v.widgets.open.bg_fill = Color32::from_rgb(0xFF, 0x00, 0xE5);
    v.selection.bg_fill = Color32::from_rgb(0x5A, 0x0A, 0x52);
    v.selection.stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x00, 0xFF, 0xF9));
    v.override_text_color = Some(Color32::from_rgb(0xEA, 0xEA, 0xFF));
    v.hyperlink_color = Color32::from_rgb(0x00, 0xFF, 0xF9);
    v
}

/// Affinity Escuro: cinza neutro com azul como destaque.
fn affinity_dark_visuals() -> egui::Visuals {
    let mut v = photoshop_classic_visuals();
    v.window_fill = Color32::from_rgb(0x2B, 0x2B, 0x2B);
    v.panel_fill = Color32::from_rgb(0x22, 0x22, 0x22);
    v.extreme_bg_color = Color32::from_rgb(0x22, 0x22, 0x22);
    v.faint_bg_color = Color32::from_rgb(0x33, 0x33, 0x33);
    v.window_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x3D, 0x3D, 0x3D));
    v.widgets.noninteractive.bg_fill = Color32::from_rgb(0x2B, 0x2B, 0x2B);
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x3D, 0x3D, 0x3D));
    v.widgets.inactive.bg_fill = Color32::from_rgb(0x33, 0x33, 0x33);
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0xB0, 0xB0, 0xB0));
    v.widgets.hovered.bg_fill = Color32::from_rgb(0x3D, 0x3D, 0x3D);
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x4A, 0x90, 0xD9));
    v.widgets.active.bg_fill = Color32::from_rgb(0x4A, 0x90, 0xD9);
    v.widgets.open.bg_fill = Color32::from_rgb(0x4A, 0x90, 0xD9);
    v.selection.bg_fill = Color32::from_rgb(0x2A, 0x4A, 0x6B);
    v.selection.stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x4A, 0x90, 0xD9));
    v.hyperlink_color = Color32::from_rgb(0x6B, 0xA8, 0xE8);
    v
}

/// Claro: Visuals::light com cantos quadrados e roxo de destaque.
fn light_visuals() -> egui::Visuals {
    let mut v = egui::Visuals::light();
    v.window_corner_radius = egui::CornerRadius::same(2);
    v.menu_corner_radius = egui::CornerRadius::same(2);
    v.widgets.noninteractive.corner_radius = egui::CornerRadius::same(2);
    v.widgets.inactive.corner_radius = egui::CornerRadius::same(2);
    v.widgets.hovered.corner_radius = egui::CornerRadius::same(2);
    v.widgets.active.corner_radius = egui::CornerRadius::same(2);
    v.widgets.open.corner_radius = egui::CornerRadius::same(2);
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x8B, 0x35, 0xC8));
    v.widgets.active.bg_fill = Color32::from_rgb(0x8B, 0x35, 0xC8);
    v.widgets.open.bg_fill = Color32::from_rgb(0x8B, 0x35, 0xC8);
    v.selection.bg_fill = Color32::from_rgb(0xD8, 0xB8, 0xF0);
    v.selection.stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x8B, 0x35, 0xC8));
    v.hyperlink_color = Color32::from_rgb(0x00, 0x7A, 0x8A);
    v
}

/// Vaporwave (v12): fundo escuro arroxeado, rosa #FF71CE como
/// destaque e ciano #01CDFE como cor secundária.
fn vaporwave_visuals() -> egui::Visuals {
    let mut v = photoshop_classic_visuals();
    v.window_fill = Color32::from_rgb(0x1E, 0x0B, 0x33);
    v.panel_fill = Color32::from_rgb(0x16, 0x08, 0x28);
    v.extreme_bg_color = Color32::from_rgb(0x16, 0x08, 0x28);
    v.faint_bg_color = Color32::from_rgb(0x2A, 0x10, 0x4A);
    v.window_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0xFF, 0x71, 0xCE));
    v.widgets.noninteractive.bg_fill = Color32::from_rgb(0x1E, 0x0B, 0x33);
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0xFF, 0x71, 0xCE));
    v.widgets.inactive.bg_fill = Color32::from_rgb(0x2A, 0x10, 0x4A);
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x01, 0xCD, 0xFE));
    v.widgets.hovered.bg_fill = Color32::from_rgb(0x3A, 0x16, 0x5E);
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x01, 0xCD, 0xFE));
    v.widgets.active.bg_fill = Color32::from_rgb(0xFF, 0x71, 0xCE);
    v.widgets.open.bg_fill = Color32::from_rgb(0xFF, 0x71, 0xCE);
    v.selection.bg_fill = Color32::from_rgb(0x5E, 0x2A, 0x6B);
    v.selection.stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x01, 0xCD, 0xFE));
    v.override_text_color = Some(Color32::from_rgb(0xF5, 0xE8, 0xFF));
    v.hyperlink_color = Color32::from_rgb(0x01, 0xCD, 0xFE);
    v
}

/// Matrix (v12): fundo quase preto com verde terminal #00FF41.
fn matrix_visuals() -> egui::Visuals {
    let mut v = photoshop_classic_visuals();
    v.window_fill = Color32::from_rgb(0x00, 0x0D, 0x00);
    v.panel_fill = Color32::from_rgb(0x00, 0x08, 0x00);
    v.extreme_bg_color = Color32::from_rgb(0x00, 0x08, 0x00);
    v.faint_bg_color = Color32::from_rgb(0x00, 0x1A, 0x00);
    v.window_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x00, 0xFF, 0x41));
    v.widgets.noninteractive.bg_fill = Color32::from_rgb(0x00, 0x0D, 0x00);
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x00, 0x80, 0x20));
    v.widgets.inactive.bg_fill = Color32::from_rgb(0x00, 0x1A, 0x00);
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x00, 0xFF, 0x41));
    v.widgets.hovered.bg_fill = Color32::from_rgb(0x00, 0x26, 0x00);
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x00, 0xFF, 0x41));
    v.widgets.active.bg_fill = Color32::from_rgb(0x00, 0x80, 0x20);
    v.widgets.open.bg_fill = Color32::from_rgb(0x00, 0x80, 0x20);
    v.selection.bg_fill = Color32::from_rgb(0x00, 0x33, 0x00);
    v.selection.stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x00, 0xFF, 0x41));
    v.override_text_color = Some(Color32::from_rgb(0xCC, 0xFF, 0xCC));
    v.hyperlink_color = Color32::from_rgb(0x00, 0xFF, 0x41);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_ids_roundtrip() {
        assert_eq!(Theme::all().len(), 6);
        for t in Theme::all() {
            assert_eq!(Theme::from_str(t.id()), t);
            assert!(!t.name().is_empty());
        }
        // Nome desconhecido -> padrão (Photoshop Clássico).
        assert_eq!(Theme::from_str("inexistente"), Theme::PhotoshopClassic);
    }

    #[test]
    fn theme_visuals_differ() {
        let cyber = Theme::Cybergrunge.visuals();
        let classic = Theme::PhotoshopClassic.visuals();
        assert_ne!(cyber.panel_fill, classic.panel_fill);
        assert_ne!(cyber.selection.bg_fill, classic.selection.bg_fill);
        let light = Theme::Light.visuals();
        assert_ne!(light.panel_fill, classic.panel_fill);
        let vapor = Theme::Vaporwave.visuals();
        assert_ne!(vapor.panel_fill, classic.panel_fill);
        assert_ne!(vapor.selection.bg_fill, cyber.selection.bg_fill);
        let matrix = Theme::Matrix.visuals();
        assert_ne!(matrix.panel_fill, classic.panel_fill);
        assert_eq!(Theme::Matrix.accent(), Color32::from_rgb(0x00, 0xFF, 0x41));
        assert_eq!(Theme::Vaporwave.accent(), Color32::from_rgb(0xFF, 0x71, 0xCE));
    }
}
