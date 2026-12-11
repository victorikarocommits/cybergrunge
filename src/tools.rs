// Ferramentas, tipos de gradiente/forma/texto e alças de transformação.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Tool {
    Move,
    Select,
    EllipseSelect,
    Lasso,
    PolyLasso,
    MagicWand,
    QuickSelect,
    ObjectSelect,
    Crop,
    Picker,
    Brush,
    Pencil,
    Eraser,
    HealingBrush,
    CloneStamp,
    HistoryBrush,
    Blur,
    Sharpen,
    Smudge,
    Gradient,
    Fill,
    Dodge,
    Burn,
    Sponge,
    Pen,
    Text,
    VerticalText,
    PathSelect,
    Shapes,
    Line,
    RgbSplitBrush,
    Glitch,
    PixelSortBrush,
    DisplaceBrush,
    NoiseBrush,
    GrungeBrush,
    DitherBrush,
    CloneGlitch,
    WarpBrush,
    ZoomTool,
    Hand,
}

/// Tipo do gradiente (menu do gradiente).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GradientType {
    Linear,
    Radial,
    Reflected,
    Angle,
    Diamond,
}

impl GradientType {
    pub(crate) fn name(self) -> &'static str {
        match self {
            GradientType::Linear => "Linear",
            GradientType::Radial => "Radial",
            GradientType::Reflected => "Refletido",
            GradientType::Angle => "Ângulo",
            GradientType::Diamond => "Diamante",
        }
    }
}

/// Forma desenhada pela ferramenta Formas.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShapeKind {
    Retangulo,
    Elipse,
    Triangulo,
    Losango,
    Estrela,
}

impl ShapeKind {
    pub(crate) fn name(self) -> &'static str {
        match self {
            ShapeKind::Retangulo => "Retângulo",
            ShapeKind::Elipse => "Elipse",
            ShapeKind::Triangulo => "Triângulo",
            ShapeKind::Losango => "Losango",
            ShapeKind::Estrela => "Estrela",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TextMode {
    Normal,
    Glitch,
    Pixel,
    Liquid,
    Outline,
    Noise,
    Displace,
    Vertical,
    Broken,
    Distressed,
}

impl TextMode {
    pub(crate) fn name(&self) -> &'static str {
        match self {
            TextMode::Normal => "Normal",
            TextMode::Glitch => "Glitch",
            TextMode::Pixel => "Pixel",
            TextMode::Liquid => "Líquido",
            TextMode::Outline => "Contorno",
            TextMode::Noise => "Preenchimento com ruído",
            TextMode::Displace => "Deslocamento",
            TextMode::Vertical => "Vertical",
            TextMode::Broken => "Glifos quebrados",
            TextMode::Distressed => "Desgastada",
        }
    }
}

impl Tool {
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Tool::Move => "Mover",
            Tool::Select => "Seleção Retangular",
            Tool::EllipseSelect => "Seleção Elíptica",
            Tool::Lasso => "Laço",
            Tool::PolyLasso => "Laço Poligonal",
            Tool::MagicWand => "Varinha Mágica",
            Tool::QuickSelect => "Seleção Rápida",
            Tool::ObjectSelect => "Seleção de Objeto",
            Tool::Crop => "Cortar",
            Tool::Picker => "Conta-gotas",
            Tool::Brush => "Pincel",
            Tool::Pencil => "Lápis",
            Tool::Eraser => "Borracha",
            Tool::HealingBrush => "Pincel de Recuperação",
            Tool::CloneStamp => "Carimbo",
            Tool::HistoryBrush => "Pincel de História",
            Tool::Blur => "Desfoque",
            Tool::Sharpen => "Nitidez",
            Tool::Smudge => "Smudge (Borrar)",
            Tool::Gradient => "Gradiente",
            Tool::Fill => "Balde de Tinta",
            Tool::Dodge => "Clarear (Dodge)",
            Tool::Burn => "Escurecer (Burn)",
            Tool::Sponge => "Esponja",
            Tool::Pen => "Caneta",
            Tool::Text => "Texto Horizontal",
            Tool::VerticalText => "Texto Vertical",
            Tool::PathSelect => "Seleção de Demarcador",
            Tool::Shapes => "Formas",
            Tool::Line => "Linha",
            Tool::RgbSplitBrush => "RGB Split",
            Tool::Glitch => "Glitch Brush",
            Tool::PixelSortBrush => "Pixel Sort",
            Tool::DisplaceBrush => "Displacement",
            Tool::NoiseBrush => "Noise Brush",
            Tool::GrungeBrush => "Grunge Brush",
            Tool::DitherBrush => "Dithering Brush",
            Tool::CloneGlitch => "Clone Glitch",
            Tool::WarpBrush => "Warp",
            Tool::ZoomTool => "Lupa",
            Tool::Hand => "Mão",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TransformHandle {
    Move,
    NW,
    N,
    NE,
    E,
    SE,
    S,
    SW,
    W,
}

