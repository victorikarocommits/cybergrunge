// Ajustes estilo Photoshop (menu Ajustes): enum + sliders.

// ================= AJUSTES (menu do Photoshop do print) =================
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Adjustment {
    BrightnessContrast,
    Levels,
    Curves,
    Exposure,
    Vibrance,
    HueSaturation,
    ColorBalance,
    BlackWhite,
    PhotoFilter,
    ChannelMixer,
    ColorLookup,
    Invert,
    Posterize,
    Threshold,
    GradientMap,
    SelectiveColor,
    ShadowsHighlights,
    HdrTonize,
    Desaturate,
    MatchColor,
    ReplaceColor,
    Equalize,
}

impl Adjustment {
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Adjustment::BrightnessContrast => "Brilho/contraste",
            Adjustment::Levels => "Níveis",
            Adjustment::Curves => "Curvas",
            Adjustment::Exposure => "Exposição",
            Adjustment::Vibrance => "Vibração",
            Adjustment::HueSaturation => "Matiz/saturação",
            Adjustment::ColorBalance => "Equilíbrio de cores",
            Adjustment::BlackWhite => "Preto e branco",
            Adjustment::PhotoFilter => "Filtro de fotos",
            Adjustment::ChannelMixer => "Misturador de canais",
            Adjustment::ColorLookup => "Pesquisa de cores",
            Adjustment::Invert => "Inverter",
            Adjustment::Posterize => "Posterizar",
            Adjustment::Threshold => "Limiar",
            Adjustment::GradientMap => "Mapa de degradê",
            Adjustment::SelectiveColor => "Cor seletiva",
            Adjustment::ShadowsHighlights => "Sombras/realces",
            Adjustment::HdrTonize => "Tonalização HDR",
            Adjustment::Desaturate => "Dessaturar",
            Adjustment::MatchColor => "Corresponder cores",
            Adjustment::ReplaceColor => "Substituir cor",
            Adjustment::Equalize => "Equalizar",
        }
    }

    // Sliders do diálogo: (rótulo, mínimo, máximo)
    pub(crate) fn sliders(&self) -> &'static [(&'static str, f32, f32)] {
        match self {
            Adjustment::BrightnessContrast => &[("Brilho", -100.0, 100.0), ("Contraste", -100.0, 100.0)],
            Adjustment::Levels => &[("Pretos", 0.0, 255.0), ("Gama", 0.1, 3.0), ("Brancos", 0.0, 255.0)],
            Adjustment::Curves => &[("Gama", 0.1, 3.0), ("Curva em S", -100.0, 100.0)],
            Adjustment::Exposure => &[("Exposição (stops)", -3.0, 3.0), ("Deslocamento", -50.0, 50.0)],
            Adjustment::Vibrance => &[("Vibração", -100.0, 100.0), ("Saturação", -100.0, 100.0)],
            Adjustment::HueSaturation => &[("Matiz", -180.0, 180.0), ("Saturação", -100.0, 100.0), ("Luminosidade", -100.0, 100.0)],
            Adjustment::ColorBalance => &[("Vermelho", -100.0, 100.0), ("Verde", -100.0, 100.0), ("Azul", -100.0, 100.0)],
            Adjustment::BlackWhite => &[("Vermelho", 0.0, 100.0), ("Verde", 0.0, 100.0), ("Azul", 0.0, 100.0)],
            Adjustment::PhotoFilter => &[("Densidade", 0.0, 100.0)],
            Adjustment::ChannelMixer => &[("Canal de saída (0=R, 1=G, 2=B)", 0.0, 2.0), ("Vermelho", -100.0, 200.0), ("Verde", -100.0, 200.0), ("Azul", -100.0, 200.0)],
            Adjustment::ColorLookup => &[("Predefinição (0=Noite, 1=Sépia, 2=Frio, 3=Quente)", 0.0, 3.0)],
            Adjustment::Posterize => &[("Níveis", 2.0, 16.0)],
            Adjustment::Threshold => &[("Limiar", 0.0, 255.0)],
            Adjustment::SelectiveColor => &[("Família (0=Verm, 1=Amar, 2=Verd, 3=Ciano, 4=Azul, 5=Magen)", 0.0, 5.0), ("Ciano", -100.0, 100.0), ("Magenta", -100.0, 100.0), ("Amarelo", -100.0, 100.0)],
            Adjustment::ShadowsHighlights => &[("Sombras", -100.0, 100.0), ("Realces", -100.0, 100.0)],
            Adjustment::HdrTonize => &[("Força", 0.0, 100.0), ("Saturação", -100.0, 100.0)],
            Adjustment::ReplaceColor => &[("Tolerância", 0.0, 100.0)],
            _ => &[],
        }
    }

    // (precisa da cor A?, precisa da cor B?)
    pub(crate) fn needs_colors(&self) -> (bool, bool) {
        match self {
            Adjustment::PhotoFilter => (true, false),
            Adjustment::GradientMap => (true, true),
            Adjustment::ReplaceColor => (true, true),
            _ => (false, false),
        }
    }

    // Dá para mostrar a prévia ao vivo na tela (por pixel)?
    pub(crate) fn is_live(&self) -> bool {
        !matches!(self, Adjustment::Equalize | Adjustment::MatchColor)
    }
}
