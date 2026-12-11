// Atalhos customizáveis (v11): ações, atalhos padrão (iguais aos da v10),
// troca de tecla pelo usuário e persistência em JSON (na config).
// Sem dependência nova: o JSON é escrito/lido à mão, só com o formato
// fixo que este módulo produz.

use eframe::egui::{self, Key};

/// Uma ação que tem atalho de teclado.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(crate) enum ShortcutAction {
    Undo,
    Redo,
    Save,
    New,
    Open,
    FreeTransform,
    Paste,
    Copy,
    Levels,
    Curves,
    HueSaturation,
    ColorBalance,
    Invert,
    Desaturate,
    DeleteLayer,
    SmartGuides,
}

impl ShortcutAction {
    pub(crate) fn all() -> [ShortcutAction; 16] {
        [
            ShortcutAction::Undo,
            ShortcutAction::Redo,
            ShortcutAction::Save,
            ShortcutAction::New,
            ShortcutAction::Open,
            ShortcutAction::FreeTransform,
            ShortcutAction::Paste,
            ShortcutAction::Copy,
            ShortcutAction::Levels,
            ShortcutAction::Curves,
            ShortcutAction::HueSaturation,
            ShortcutAction::ColorBalance,
            ShortcutAction::Invert,
            ShortcutAction::Desaturate,
            ShortcutAction::DeleteLayer,
            ShortcutAction::SmartGuides,
        ]
    }

    pub(crate) fn id(&self) -> &'static str {
        match self {
            ShortcutAction::Undo => "undo",
            ShortcutAction::Redo => "redo",
            ShortcutAction::Save => "save",
            ShortcutAction::New => "new",
            ShortcutAction::Open => "open",
            ShortcutAction::FreeTransform => "transform",
            ShortcutAction::Paste => "paste",
            ShortcutAction::Copy => "copy",
            ShortcutAction::Levels => "levels",
            ShortcutAction::Curves => "curves",
            ShortcutAction::HueSaturation => "huesat",
            ShortcutAction::ColorBalance => "colorbalance",
            ShortcutAction::Invert => "invert",
            ShortcutAction::Desaturate => "desaturate",
            ShortcutAction::DeleteLayer => "delete_layer",
            ShortcutAction::SmartGuides => "smart_guides",
        }
    }

    pub(crate) fn label(&self) -> &'static str {
        match self {
            ShortcutAction::Undo => "Desfazer",
            ShortcutAction::Redo => "Refazer",
            ShortcutAction::Save => "Salvar",
            ShortcutAction::New => "Novo arquivo",
            ShortcutAction::Open => "Abrir",
            ShortcutAction::FreeTransform => "Transformação livre",
            ShortcutAction::Paste => "Colar",
            ShortcutAction::Copy => "Copiar",
            ShortcutAction::Levels => "Níveis",
            ShortcutAction::Curves => "Curvas",
            ShortcutAction::HueSaturation => "Matiz/saturação",
            ShortcutAction::ColorBalance => "Equilíbrio de cores",
            ShortcutAction::Invert => "Inverter cores",
            ShortcutAction::Desaturate => "Dessaturar",
            ShortcutAction::DeleteLayer => "Excluir camada ativa",
            ShortcutAction::SmartGuides => "Guias inteligentes",
        }
    }

    /// Atalho padrão (igual ao da v10).
    pub(crate) fn default_binding(&self) -> Binding {
        match self {
            ShortcutAction::Undo => Binding::ctrl("Z"),
            ShortcutAction::Redo => Binding::ctrl("Y"),
            ShortcutAction::Save => Binding::ctrl("S"),
            ShortcutAction::New => Binding::ctrl("N"),
            ShortcutAction::Open => Binding::ctrl("O"),
            ShortcutAction::FreeTransform => Binding::ctrl("T"),
            ShortcutAction::Paste => Binding::ctrl("V"),
            ShortcutAction::Copy => Binding::ctrl("C"),
            ShortcutAction::Levels => Binding::ctrl("L"),
            ShortcutAction::Curves => Binding::ctrl("M"),
            ShortcutAction::HueSaturation => Binding::ctrl("U"),
            ShortcutAction::ColorBalance => Binding::ctrl("B"),
            ShortcutAction::Invert => Binding::ctrl("I"),
            ShortcutAction::Desaturate => Binding::ctrl_shift("U"),
            ShortcutAction::DeleteLayer => Binding::plain("Delete"),
            ShortcutAction::SmartGuides => Binding::ctrl("Semicolon"),
        }
    }
}

/// Um atalho: modificadores + tecla (nome no formato Debug do egui::Key,
/// ex.: "Z", "Delete", "Enter", "F5").
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Binding {
    pub(crate) ctrl: bool,
    pub(crate) shift: bool,
    pub(crate) alt: bool,
    pub(crate) key: String,
}

impl Binding {
    pub(crate) fn ctrl(key: &str) -> Binding {
        Binding { ctrl: true, shift: false, alt: false, key: key.to_string() }
    }
    pub(crate) fn ctrl_shift(key: &str) -> Binding {
        Binding { ctrl: true, shift: true, alt: false, key: key.to_string() }
    }
    pub(crate) fn plain(key: &str) -> Binding {
        Binding { ctrl: false, shift: false, alt: false, key: key.to_string() }
    }

    pub(crate) fn modifiers(&self) -> egui::Modifiers {
        let mut m = egui::Modifiers::NONE;
        if self.ctrl {
            m |= egui::Modifiers::CTRL;
        }
        if self.shift {
            m |= egui::Modifiers::SHIFT;
        }
        if self.alt {
            m |= egui::Modifiers::ALT;
        }
        m
    }

    pub(crate) fn key(&self) -> Option<Key> {
        key_from_name(&self.key)
    }

    /// "Ctrl+Shift+U", "Delete", ...
    pub(crate) fn display(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.alt {
            parts.push("Alt");
        }
        let key_label = match self.key.as_str() {
            "Delete" => "Delete",
            other => other,
        };
        parts.push(key_label);
        parts.join("+")
    }

    /// Formato salvo no JSON: "ctrl+shift+u", "delete".
    pub(crate) fn to_json_value(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.ctrl {
            parts.push("ctrl".to_string());
        }
        if self.shift {
            parts.push("shift".to_string());
        }
        if self.alt {
            parts.push("alt".to_string());
        }
        parts.push(self.key.to_lowercase());
        parts.join("+")
    }

    pub(crate) fn from_json_value(s: &str) -> Option<Binding> {
        let mut b = Binding::plain("");
        let mut key: Option<String> = None;
        for part in s.split('+') {
            match part.trim().to_lowercase().as_str() {
                "ctrl" | "control" => b.ctrl = true,
                "shift" => b.shift = true,
                "alt" => b.alt = true,
                "" => {}
                other => key = Some(other.to_string()),
            }
        }
        let key = key?;
        // Normaliza o nome da tecla para o formato Debug do egui::Key.
        b.key = key_display_name(&key);
        if b.key().is_none() {
            return None;
        }
        Some(b)
    }
}

/// "z" -> "Z", "delete" -> "Delete", "f5" -> "F5", "digit1" -> "Digit1".
fn key_display_name(lower: &str) -> String {
    match lower {
        "delete" => "Delete".to_string(),
        "enter" => "Enter".to_string(),
        "escape" | "esc" => "Escape".to_string(),
        "space" => "Space".to_string(),
        "tab" => "Tab".to_string(),
        "backspace" => "Backspace".to_string(),
        "insert" => "Insert".to_string(),
        "home" => "Home".to_string(),
        "end" => "End".to_string(),
        "pageup" => "PageUp".to_string(),
        "pagedown" => "PageDown".to_string(),
        "arrowup" => "ArrowUp".to_string(),
        "arrowdown" => "ArrowDown".to_string(),
        "arrowleft" => "ArrowLeft".to_string(),
        "arrowright" => "ArrowRight".to_string(),
        "minus" => "Minus".to_string(),
        "equals" => "Equals".to_string(),
        "comma" => "Comma".to_string(),
        "period" => "Period".to_string(),
        "slash" => "Slash".to_string(),
        "backslash" => "Backslash".to_string(),
        "semicolon" => "Semicolon".to_string(),
        "openbracket" => "OpenBracket".to_string(),
        "closebracket" => "CloseBracket".to_string(),
        "quote" => "Quote".to_string(),
        "backquote" => "Backtick".to_string(),
        other => {
            let mut c = other.chars();
            match c.next() {
                Some(f) => f.to_ascii_uppercase().to_string() + c.as_str(),
                None => String::new(),
            }
        }
    }
}

pub(crate) fn key_from_name(name: &str) -> Option<Key> {
    Some(match name {
        "A" => Key::A,
        "B" => Key::B,
        "C" => Key::C,
        "D" => Key::D,
        "E" => Key::E,
        "F" => Key::F,
        "G" => Key::G,
        "H" => Key::H,
        "I" => Key::I,
        "J" => Key::J,
        "K" => Key::K,
        "L" => Key::L,
        "M" => Key::M,
        "N" => Key::N,
        "O" => Key::O,
        "P" => Key::P,
        "Q" => Key::Q,
        "R" => Key::R,
        "S" => Key::S,
        "T" => Key::T,
        "U" => Key::U,
        "V" => Key::V,
        "W" => Key::W,
        "X" => Key::X,
        "Y" => Key::Y,
        "Z" => Key::Z,
        "Digit0" => Key::Num0,
        "Digit1" => Key::Num1,
        "Digit2" => Key::Num2,
        "Digit3" => Key::Num3,
        "Digit4" => Key::Num4,
        "Digit5" => Key::Num5,
        "Digit6" => Key::Num6,
        "Digit7" => Key::Num7,
        "Digit8" => Key::Num8,
        "Digit9" => Key::Num9,
        "F1" => Key::F1,
        "F2" => Key::F2,
        "F3" => Key::F3,
        "F4" => Key::F4,
        "F5" => Key::F5,
        "F6" => Key::F6,
        "F7" => Key::F7,
        "F8" => Key::F8,
        "F9" => Key::F9,
        "F10" => Key::F10,
        "F11" => Key::F11,
        "F12" => Key::F12,
        "Escape" => Key::Escape,
        "Enter" => Key::Enter,
        "Tab" => Key::Tab,
        "Backspace" => Key::Backspace,
        "Delete" => Key::Delete,
        "Insert" => Key::Insert,
        "Home" => Key::Home,
        "End" => Key::End,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        "ArrowUp" => Key::ArrowUp,
        "ArrowDown" => Key::ArrowDown,
        "ArrowLeft" => Key::ArrowLeft,
        "ArrowRight" => Key::ArrowRight,
        "Space" => Key::Space,
        "Minus" => Key::Minus,
        "Equals" => Key::Equals,
        "Comma" => Key::Comma,
        "Period" => Key::Period,
        "Slash" => Key::Slash,
        "Backslash" => Key::Backslash,
        "Semicolon" => Key::Semicolon,
        "OpenBracket" => Key::OpenBracket,
        "CloseBracket" => Key::CloseBracket,
        "Quote" => Key::Quote,
        "Backtick" => Key::Backtick,
        _ => return None,
    })
}

/// Nome de exibição de uma tecla do egui (p/ o diálogo de captura).
pub(crate) fn key_name(key: Key) -> String {
    format!("{:?}", key)
}

/// O mapa completo de atalhos do app.
#[derive(Clone, Debug)]
pub(crate) struct ShortcutMap {
    pub(crate) bindings: Vec<(ShortcutAction, Binding)>,
}

impl Default for ShortcutMap {
    fn default() -> Self {
        ShortcutMap {
            bindings: ShortcutAction::all()
                .iter()
                .map(|a| (*a, a.default_binding()))
                .collect(),
        }
    }
}

impl ShortcutMap {
    pub(crate) fn get(&self, action: ShortcutAction) -> &Binding {
        self.bindings
            .iter()
            .find(|(a, _)| *a == action)
            .map(|(_, b)| b)
            .expect("ação sem atalho")
    }

    pub(crate) fn set(&mut self, action: ShortcutAction, binding: Binding) {
        if let Some((_, b)) = self.bindings.iter_mut().find(|(a, _)| *a == action) {
            *b = binding;
        }
    }

    /// true quando o atalho da ação foi pressionado neste quadro
    /// (consome a tecla, igual ao consume_key direto da v10).
    pub(crate) fn pressed(&self, ctx: &egui::Context, action: ShortcutAction) -> bool {
        let b = self.get(action);
        let Some(key) = b.key() else {
            return false;
        };
        ctx.input_mut(|i| i.consume_key(b.modifiers(), key))
    }

    /// {"undo":"ctrl+z","redo":"ctrl+y",...}
    pub(crate) fn to_json(&self) -> String {
        let mut out = String::from("{");
        for (i, (a, b)) in self.bindings.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&format!("\"{}\":\"{}\"", a.id(), b.to_json_value()));
        }
        out.push('}');
        out
    }

    pub(crate) fn from_json(text: &str) -> ShortcutMap {
        let mut map = ShortcutMap::default();
        for action in ShortcutAction::all() {
            let needle = format!("\"{}\":\"", action.id());
            if let Some(pos) = text.find(&needle) {
                let rest = &text[pos + needle.len()..];
                if let Some(end) = rest.find('"') {
                    if let Some(b) = Binding::from_json_value(&rest[..end]) {
                        map.set(action, b);
                    }
                }
            }
        }
        map
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_bindings_match_v10() {
        let map = ShortcutMap::default();
        assert_eq!(map.get(ShortcutAction::Undo).display(), "Ctrl+Z");
        assert_eq!(map.get(ShortcutAction::Save).display(), "Ctrl+S");
        assert_eq!(map.get(ShortcutAction::Desaturate).display(), "Ctrl+Shift+U");
        assert_eq!(map.get(ShortcutAction::DeleteLayer).display(), "Delete");
        assert_eq!(map.get(ShortcutAction::SmartGuides).display(), "Ctrl+Semicolon");
    }

    #[test]
    fn json_roundtrip_keeps_custom_binding() {
        let mut map = ShortcutMap::default();
        map.set(ShortcutAction::Undo, Binding::ctrl_shift("Z"));
        map.set(ShortcutAction::Save, Binding::plain("F5"));
        let json = map.to_json();
        let back = ShortcutMap::from_json(&json);
        assert_eq!(back.get(ShortcutAction::Undo).display(), "Ctrl+Shift+Z");
        assert_eq!(back.get(ShortcutAction::Save).display(), "F5");
        assert_eq!(back.get(ShortcutAction::Redo).display(), "Ctrl+Y");
        // JSON quebrado não explode: volta o padrão na ação afetada.
        let broken = ShortcutMap::from_json("{\"undo\":\"ctrl+tecla_inexistente\"}");
        assert_eq!(broken.get(ShortcutAction::Undo).display(), "Ctrl+Z");
    }
}
