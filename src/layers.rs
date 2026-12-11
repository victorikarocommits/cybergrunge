// Camadas: struct Layer + LayerKind (filtro Tipo do painel).

use crate::blend::BlendMode;
use crate::text::TextData;
use image::{Rgba, RgbaImage};

#[derive(Clone)]
pub(crate) struct Layer {
    pub(crate) name: String,
    pub(crate) image: RgbaImage,
    pub(crate) visible: bool,
    pub(crate) opacity: f32,
    pub(crate) fill: f32,
    pub(crate) blend: BlendMode,
    /// Posição do canto superior esquerdo da imagem da camada em
    /// coordenadas da tela. Uma camada pode ser arrastada para fora da
    /// tela e voltar sem perder pixels (como no Photoshop: a camada não é
    /// recortada pela tela, só fica parcialmente fora de vista).
    /// A imagem sempre cobre a tela inteira: offset <= (0,0) e
    /// offset + tamanho >= tamanho da tela (garantido por shift_active_layer).
    pub(crate) offset: (i32, i32),
    /// Camada trancada: não aceita desenho nem deslocamento.
    pub(crate) locked: bool,
    /// Dados do texto, quando a camada é uma camada de texto viva
    /// (v12): enquanto for Some, o texto é editável e a imagem é
    /// renderizada a partir destes dados. None = camada normal ou
    /// texto já rasterizado (imagem fixa).
    pub(crate) text: Option<TextData>,
}

impl Layer {
    pub(crate) fn new(name: &str, w: u32, h: u32, fill: Option<Rgba<u8>>) -> Self {
        let mut image = RgbaImage::new(w, h);
        let c = fill.unwrap_or(Rgba([0, 0, 0, 0]));
        for px in image.pixels_mut() {
            *px = c;
        }
        Self {
            name: name.to_string(),
            image,
            visible: true,
            opacity: 1.0,
            fill: 1.0,
            blend: BlendMode::Normal,
            offset: (0, 0),
            locked: false,
            text: None,
        }
    }
    /// Tipo da camada p/ o filtro "Tipo" do painel (como no Photoshop):
    /// derivado do nome — camadas de ajuste se chamam "Ajuste".
    pub(crate) fn kind(&self) -> LayerKind {
        if self.name == "Ajuste" {
            LayerKind::Ajuste
        } else if self.name.starts_with("Texto") {
            LayerKind::Texto
        } else {
            LayerKind::Imagem
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LayerKind {
    Imagem,
    Ajuste,
    Texto,
    Forma,
    Objeto,
}

impl LayerKind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            LayerKind::Imagem => "Imagem",
            LayerKind::Ajuste => "Ajuste",
            LayerKind::Texto => "Texto",
            LayerKind::Forma => "Forma",
            LayerKind::Objeto => "Objeto inteligente",
        }
    }
}
