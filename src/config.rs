// Configuração persistente do app (v11): tema, atalhos e layout dos painéis.
// Arquivo `cybergrunge-config.json` ao lado do executável (ou na pasta
// atual, se não der para descobrir a pasta do .exe). JSON escrito e lido
// à mão, sem dependência nova — só o formato fixo que este módulo produz.

use crate::shortcuts::ShortcutMap;
use crate::themes::Theme;

pub(crate) const DEFAULT_TOOLBAR_WIDTH: f32 = 80.0;
pub(crate) const DEFAULT_LAYERS_WIDTH: f32 = 240.0;
pub(crate) const DEFAULT_OPTIONS_HEIGHT: f32 = 32.0;

#[derive(Clone, Debug)]
pub(crate) struct AppConfig {
    pub(crate) theme: Theme,
    pub(crate) shortcuts: ShortcutMap,
    // Largura da barra de ferramentas / do painel de camadas e altura
    // da barra de opções (painéis redimensionáveis, estilo Photoshop).
    pub(crate) toolbar_width: f32,
    pub(crate) layers_width: f32,
    pub(crate) options_height: f32,
    // Mostrar/ocultar cada painel (menu Janela).
    pub(crate) show_toolbar: bool,
    pub(crate) show_options_bar: bool,
    pub(crate) show_layers_panel: bool,
    // Painéis flutuantes (janelas do egui) em vez de fixos na lateral.
    pub(crate) layers_floating: bool,
    pub(crate) toolbar_floating: bool,
    // Guias inteligentes com snap (v12): ligadas por padrão.
    pub(crate) smart_guides: bool,
    // Painel Alinhamento (v12) aberto.
    pub(crate) align_panel_open: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        AppConfig {
            theme: Theme::PhotoshopClassic,
            shortcuts: ShortcutMap::default(),
            toolbar_width: DEFAULT_TOOLBAR_WIDTH,
            layers_width: DEFAULT_LAYERS_WIDTH,
            options_height: DEFAULT_OPTIONS_HEIGHT,
            show_toolbar: true,
            show_options_bar: true,
            show_layers_panel: true,
            layers_floating: false,
            toolbar_floating: false,
            smart_guides: true,
            align_panel_open: false,
        }
    }
}

impl AppConfig {
    /// Volta só o layout (tamanhos + visibilidade dos painéis) ao padrão.
    pub(crate) fn reset_layout(&mut self) {
        let d = AppConfig::default();
        self.toolbar_width = d.toolbar_width;
        self.layers_width = d.layers_width;
        self.options_height = d.options_height;
        self.show_toolbar = true;
        self.show_options_bar = true;
        self.show_layers_panel = true;
        self.layers_floating = false;
        self.toolbar_floating = false;
    }

    pub(crate) fn config_path() -> std::path::PathBuf {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                return dir.join("cybergrunge-config.json");
            }
        }
        std::path::PathBuf::from("cybergrunge-config.json")
    }

    pub(crate) fn load() -> AppConfig {
        let Ok(text) = std::fs::read_to_string(Self::config_path()) else {
            return AppConfig::default();
        };
        AppConfig::from_json(&text)
    }

    pub(crate) fn save(&self) {
        let _ = std::fs::write(Self::config_path(), self.to_json());
    }

    pub(crate) fn to_json(&self) -> String {
        format!(
            "{{\"theme\":\"{}\",\"shortcuts\":{},\"toolbar_width\":{},\"layers_width\":{},\"options_height\":{},\"show_toolbar\":{},\"show_options_bar\":{},\"show_layers_panel\":{},\"layers_floating\":{},\"toolbar_floating\":{},\"smart_guides\":{},\"align_panel_open\":{}}}",
            self.theme.id(),
            self.shortcuts.to_json(),
            self.toolbar_width as i32,
            self.layers_width as i32,
            self.options_height as i32,
            self.show_toolbar,
            self.show_options_bar,
            self.show_layers_panel,
            self.layers_floating,
            self.toolbar_floating,
            self.smart_guides,
            self.align_panel_open,
        )
    }

    pub(crate) fn from_json(text: &str) -> AppConfig {
        let mut cfg = AppConfig::default();
        if let Some(s) = json_string(text, "theme") {
            cfg.theme = Theme::from_str(&s);
        }
        cfg.shortcuts = ShortcutMap::from_json(text);
        if let Some(n) = json_number(text, "toolbar_width") {
            cfg.toolbar_width = n.clamp(48.0, 400.0);
        }
        if let Some(n) = json_number(text, "layers_width") {
            cfg.layers_width = n.clamp(120.0, 600.0);
        }
        if let Some(n) = json_number(text, "options_height") {
            cfg.options_height = n.clamp(24.0, 120.0);
        }
        if let Some(b) = json_bool(text, "show_toolbar") {
            cfg.show_toolbar = b;
        }
        if let Some(b) = json_bool(text, "show_options_bar") {
            cfg.show_options_bar = b;
        }
        if let Some(b) = json_bool(text, "show_layers_panel") {
            cfg.show_layers_panel = b;
        }
        if let Some(b) = json_bool(text, "layers_floating") {
            cfg.layers_floating = b;
        }
        if let Some(b) = json_bool(text, "toolbar_floating") {
            cfg.toolbar_floating = b;
        }
        if let Some(b) = json_bool(text, "smart_guides") {
            cfg.smart_guides = b;
        }
        if let Some(b) = json_bool(text, "align_panel_open") {
            cfg.align_panel_open = b;
        }
        cfg
    }
}

fn json_string(text: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\":\"", key);
    let pos = text.find(&needle)?;
    let rest = &text[pos + needle.len()..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn json_number(text: &str, key: &str) -> Option<f32> {
    let needle = format!("\"{}\":", key);
    let pos = text.find(&needle)?;
    let rest = &text[pos + needle.len()..];
    let end = rest.find(|c: char| c == ',' || c == '}')?;
    rest[..end].trim().parse().ok()
}

fn json_bool(text: &str, key: &str) -> Option<bool> {
    // Casa o literal booleano junto com a chave: procurar só
    // `"chave":` casaria primeiro com o atalho "smart_guides"
    // dentro do objeto de shortcuts ("smart_guides":"Ctrl+;").
    if text.contains(&format!("\"{}\":true", key)) {
        Some(true)
    } else if text.contains(&format!("\"{}\":false", key)) {
        Some(false)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_roundtrip_keeps_theme_layout_and_shortcuts() {
        let mut cfg = AppConfig::default();
        cfg.theme = Theme::Light;
        cfg.toolbar_width = 120.0;
        cfg.layers_width = 300.0;
        cfg.options_height = 48.0;
        cfg.layers_floating = true;
        cfg.show_options_bar = false;
        cfg.smart_guides = false;
        cfg.align_panel_open = true;
        cfg.shortcuts
            .set(crate::shortcuts::ShortcutAction::Undo, crate::shortcuts::Binding::ctrl_shift("Z"));
        let back = AppConfig::from_json(&cfg.to_json());
        assert_eq!(back.theme, Theme::Light);
        assert_eq!(back.toolbar_width, 120.0);
        assert_eq!(back.layers_width, 300.0);
        assert_eq!(back.options_height, 48.0);
        assert!(back.layers_floating);
        assert!(!back.show_options_bar);
        assert!(!back.smart_guides);
        assert!(back.align_panel_open);
        assert_eq!(
            back.shortcuts
                .get(crate::shortcuts::ShortcutAction::Undo)
                .display(),
            "Ctrl+Shift+Z"
        );
        // Arquivo vazio/quebrado -> padrão, sem pânico.
        let empty = AppConfig::from_json("");
        assert_eq!(empty.theme, Theme::PhotoshopClassic);
        assert_eq!(empty.toolbar_width, DEFAULT_TOOLBAR_WIDTH);
    }

    #[test]
    fn reset_layout_restores_defaults() {
        let mut cfg = AppConfig::default();
        cfg.toolbar_width = 200.0;
        cfg.layers_floating = true;
        cfg.show_toolbar = false;
        cfg.reset_layout();
        assert_eq!(cfg.toolbar_width, DEFAULT_TOOLBAR_WIDTH);
        assert!(!cfg.layers_floating);
        assert!(cfg.show_toolbar);
    }
}
