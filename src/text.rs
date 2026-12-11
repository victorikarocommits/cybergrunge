// Texto editável (v12): dados de uma camada de texto + alinhamento.
// Uma camada de texto guarda estes dados e sua imagem é renderizada
// a partir deles — editar o texto redesenha a imagem a partir dos
// dados (sem perder qualidade), e só vira imagem fixa quando o
// usuário rasteriza a camada (aí `text` vira None).

use crate::tools::TextMode;

/// Alinhamento do texto dentro da caixa (bloco) do texto.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TextAlign {
    Left,
    Center,
    Right,
    Justify,
}

impl TextAlign {
    pub(crate) fn all() -> [TextAlign; 4] {
        [TextAlign::Left, TextAlign::Center, TextAlign::Right, TextAlign::Justify]
    }

    pub(crate) fn name(&self) -> &'static str {
        match self {
            TextAlign::Left => "Esquerda",
            TextAlign::Center => "Centro",
            TextAlign::Right => "Direita",
            TextAlign::Justify => "Justificado",
        }
    }

    /// Fator de deslocamento da linha dentro do bloco: 0 = colada na
    /// esquerda, 0.5 = centrada, 1 = colada na direita. Justificado
    /// usa 0 na última linha e distribui o espaço nas outras.
    pub(crate) fn factor(&self) -> f32 {
        match self {
            TextAlign::Left | TextAlign::Justify => 0.0,
            TextAlign::Center => 0.5,
            TextAlign::Right => 1.0,
        }
    }

    pub(crate) fn id(&self) -> &'static str {
        match self {
            TextAlign::Left => "left",
            TextAlign::Center => "center",
            TextAlign::Right => "right",
            TextAlign::Justify => "justify",
        }
    }

    pub(crate) fn from_id(s: &str) -> TextAlign {
        match s {
            "center" => TextAlign::Center,
            "right" => TextAlign::Right,
            "justify" => TextAlign::Justify,
            _ => TextAlign::Left,
        }
    }
}

/// Os dados de uma camada de texto viva (não rasterizada).
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct TextData {
    /// O texto (pode ter várias linhas, separadas por \n).
    pub(crate) text: String,
    /// Nome da fonte ("Pixel (3×5)" ou o nome de exibição da fonte
    /// do sistema, ex.: "Arial Negrito").
    pub(crate) font: String,
    /// Tamanho (1..=8; nº × 8 px na fonte do sistema).
    pub(crate) size: i32,
    /// Estilo (Normal, Glitch, Pixel, Líquido, ...).
    pub(crate) mode: TextMode,
    /// Cor RGBA do texto.
    pub(crate) color: [u8; 4],
    /// Alinhamento dentro da caixa de texto.
    pub(crate) align: TextAlign,
    /// Posição do texto na tela (coords do canvas).
    pub(crate) pos: (i32, i32),
}

impl TextData {
    pub(crate) fn new(text: &str, font: &str, size: i32, mode: TextMode, color: [u8; 4], align: TextAlign, pos: (i32, i32)) -> Self {
        TextData {
            text: text.to_string(),
            font: font.to_string(),
            size,
            mode,
            color,
            align,
            pos,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn align_factors_and_ids_roundtrip() {
        assert_eq!(TextAlign::Left.factor(), 0.0);
        assert_eq!(TextAlign::Center.factor(), 0.5);
        assert_eq!(TextAlign::Right.factor(), 1.0);
        for a in TextAlign::all() {
            assert_eq!(TextAlign::from_id(a.id()), a);
        }
        assert_eq!(TextAlign::from_id("nada"), TextAlign::Left);
    }
}
