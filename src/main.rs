// MS Paint do Windows XP — clone em Rust (egui / eframe)
// ---------------------------------------------------------
// Ferramentas: seleção, lápis, pincel, borracha, balde,
// conta-gotas, spray, linha, retângulo e elipse.
// Cores no estilo XP, desfazer/refazer, zoom, abrir/salvar PNG/JPG/BMP.

use eframe::egui::{self, Color32, TextureHandle, TextureOptions};
use image::{Rgba, RgbaImage};
use std::collections::VecDeque;

const DEFAULT_W: u32 = 800;
const DEFAULT_H: u32 = 600;
const MAX_UNDO: usize = 25;

// ================= ATUALIZAÇÃO AUTOMÁTICA (v10) =================
// Versão embutida no .exe. SEMPRE subir junto com o arquivo VERSION
// na raiz do repo quando o main.rs mudar — o teste
// `app_version_matches_version_file` quebra se divergirem.
// Ao abrir, o .exe compara essa versão com a do GitHub e avisa se
// saiu versão nova. Ele NÃO consegue se substituir sozinho no
// Windows (o arquivo fica travado enquanto roda), por isso só avisa
// e oferece o download — a troca do .exe é manual.
const APP_VERSION: u32 = 10;
const UPDATE_VERSION_URL: &str =
    "https://raw.githubusercontent.com/victorikarocommits/cybergrunge/main/VERSION";
const UPDATE_RELEASES_URL: &str =
    "https://github.com/victorikarocommits/cybergrunge/releases";

/// "10", "v10" ou "10 # comentário" -> Some(10). Qualquer outra coisa -> None.
fn parse_remote_version(text: &str) -> Option<u32> {
    let t = text.trim().trim_start_matches('v').trim_start_matches('V');
    let num: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
    if num.is_empty() {
        None
    } else {
        num.parse().ok()
    }
}

/// Procura o src/main.rs do projeto perto do .exe (pasta do dev) ou
/// na pasta atual. Nada encontrado -> None (exe avulso, sem fonte).
fn find_local_main_rs() -> Option<std::path::PathBuf> {
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("src/main.rs"));
            candidates.push(dir.join("main.rs"));
            candidates.push(dir.join("../src/main.rs"));
            candidates.push(dir.join("../../src/main.rs"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("src/main.rs"));
        candidates.push(cwd.join("main.rs"));
    }
    candidates.into_iter().find(|c| c.is_file())
}

/// true quando o main.rs local foi modificado depois que este .exe
/// foi compilado — ou seja, o .exe aberto é mais velho que o fonte.
/// É assim que o app "percebe" que o main.rs mudou no PC do dev.
fn local_main_rs_newer_than_exe() -> bool {
    let Some(src) = find_local_main_rs() else {
        return false;
    };
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let (Ok(src_meta), Ok(exe_meta)) = (std::fs::metadata(&src), std::fs::metadata(&exe)) else {
        return false;
    };
    let (Ok(src_mtime), Ok(exe_mtime)) = (src_meta.modified(), exe_meta.modified()) else {
        return false;
    };
    src_mtime > exe_mtime
}

/// Baixa um texto curto pela URL, sem dependência nova.
fn download_text(url: &str) -> Result<String, String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Com::Urlmon::URLDownloadToFileW;
        let url_w: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
        let tmp = std::env::temp_dir()
            .join(format!("cybergrunge-update-{}.tmp", std::process::id()));
        let tmp_w: Vec<u16> = tmp
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let hr = unsafe {
            URLDownloadToFileW(
                std::ptr::null_mut(),
                url_w.as_ptr(),
                tmp_w.as_ptr(),
                0,
                std::ptr::null_mut(),
            )
        };
        if hr != 0 {
            return Err(format!("download falhou (código {:#x})", hr));
        }
        let text = std::fs::read_to_string(&tmp).map_err(|e| e.to_string());
        let _ = std::fs::remove_file(&tmp);
        text
    }
    #[cfg(not(windows))]
    {
        let out = std::process::Command::new("curl")
            .args(["-fsSL", "--max-time", "10", url])
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err("download falhou (curl)".to_string());
        }
        String::from_utf8(out.stdout).map_err(|e| e.to_string())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tool {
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
enum GradientType {
    Linear,
    Radial,
    Reflected,
    Angle,
    Diamond,
}

impl GradientType {
    fn name(self) -> &'static str {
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
enum ShapeKind {
    Retangulo,
    Elipse,
    Triangulo,
    Losango,
    Estrela,
}

impl ShapeKind {
    fn name(self) -> &'static str {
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
enum TextMode {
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
    fn name(&self) -> &'static str {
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
    fn name(&self) -> &'static str {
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

// ================= AJUSTES (menu do Photoshop do print) =================
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Adjustment {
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
    fn name(&self) -> &'static str {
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
    fn sliders(&self) -> &'static [(&'static str, f32, f32)] {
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
    fn needs_colors(&self) -> (bool, bool) {
        match self {
            Adjustment::PhotoFilter => (true, false),
            Adjustment::GradientMap => (true, true),
            Adjustment::ReplaceColor => (true, true),
            _ => (false, false),
        }
    }

    // Dá para mostrar a prévia ao vivo na tela (por pixel)?
    fn is_live(&self) -> bool {
        !matches!(self, Adjustment::Equalize | Adjustment::MatchColor)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum DitherMode {
    FloydSteinberg,
    Atkinson,
    Jarvis,
    Stucki,
    Burkes,
    Sierra3,
    Sierra2,
    SierraLite,
    Bayer2,
    Bayer4,
    Bayer8,
    Bayer16,
    Clustered,
    RandomNoise,
    Threshold,
}

impl DitherMode {
    fn name(&self) -> &'static str {
        match self {
            DitherMode::FloydSteinberg => "Floyd–Steinberg",
            DitherMode::Atkinson => "Atkinson",
            DitherMode::Jarvis => "Jarvis-Judice-Ninke",
            DitherMode::Stucki => "Stucki",
            DitherMode::Burkes => "Burkes",
            DitherMode::Sierra3 => "Sierra 3 fileiras",
            DitherMode::Sierra2 => "Sierra 2 fileiras",
            DitherMode::SierraLite => "Sierra Lite",
            DitherMode::Bayer2 => "Bayer 2×2",
            DitherMode::Bayer4 => "Bayer 4×4",
            DitherMode::Bayer8 => "Bayer 8×8",
            DitherMode::Bayer16 => "Bayer 16×16",
            DitherMode::Clustered => "Ponto aglomerado",
            DitherMode::RandomNoise => "Ruído aleatório",
            DitherMode::Threshold => "Limiar (sem erro)",
        }
    }
}

// Matriz de Bayer gerada por recursão (vale para 2, 4, 8, 16, ...)
fn bayer_matrix(size: usize) -> Vec<Vec<u32>> {
    let mut m = vec![vec![0u32]];
    let mut n = 1;
    while n < size {
        let mut next = vec![vec![0u32; n * 2]; n * 2];
        for y in 0..n {
            for x in 0..n {
                let v = m[y][x];
                next[y][x] = 4 * v;
                next[y][x + n] = 4 * v + 2;
                next[y + n][x] = 4 * v + 3;
                next[y + n][x + n] = 4 * v + 1;
            }
        }
        m = next;
        n *= 2;
    }
    m
}

fn nearest_palette(p: [f32; 3], pal: &[[f32; 3]]) -> [f32; 3] {
    let mut best = pal[0];
    let mut best_d = f32::MAX;
    for c in pal {
        let d = (p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2) + (p[2] - c[2]).powi(2);
        if d < best_d {
            best_d = d;
            best = *c;
        }
    }
    best
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum DitherPalette {
    Cores,
    Cinza,
    PretoBranco,
    PaletaXP,
    GameBoy,
    Cga,
    Pico8,
    Commodore64,
    ZxSpectrum,
    Sepia,
    Vaporwave,
    Matrix,
    Fire,
    Ansi,
}

impl DitherPalette {
    fn name(&self) -> &'static str {
        match self {
            DitherPalette::Cores => "Cores (níveis)",
            DitherPalette::Cinza => "Cinza",
            DitherPalette::PretoBranco => "Preto e branco (1-bit)",
            DitherPalette::PaletaXP => "Paleta XP (16 cores)",
            DitherPalette::GameBoy => "Game Boy (4 tons)",
            DitherPalette::Cga => "CGA (16 cores)",
            DitherPalette::Pico8 => "PICO-8 (16 cores)",
            DitherPalette::Commodore64 => "Commodore 64 (16)",
            DitherPalette::ZxSpectrum => "ZX Spectrum (15)",
            DitherPalette::Sepia => "Sépia",
            DitherPalette::Vaporwave => "Vaporwave",
            DitherPalette::Matrix => "Matrix (verde)",
            DitherPalette::Fire => "Fogo",
            DitherPalette::Ansi => "ANSI (16 cores)",
        }
    }
}

fn xp_palette() -> [Color32; 28] {
    [
        Color32::BLACK,
        Color32::from_rgb(127, 127, 127),
        Color32::from_rgb(136, 0, 21),
        Color32::from_rgb(237, 28, 36),
        Color32::from_rgb(255, 127, 39),
        Color32::from_rgb(255, 242, 0),
        Color32::from_rgb(34, 177, 76),
        Color32::from_rgb(0, 162, 232),
        Color32::from_rgb(63, 72, 204),
        Color32::from_rgb(163, 73, 164),
        Color32::WHITE,
        Color32::from_rgb(195, 195, 195),
        Color32::from_rgb(185, 122, 87),
        Color32::from_rgb(255, 174, 201),
        Color32::from_rgb(255, 201, 14),
        Color32::from_rgb(239, 228, 176),
        Color32::from_rgb(181, 230, 29),
        Color32::from_rgb(153, 217, 234),
        Color32::from_rgb(112, 146, 190),
        Color32::from_rgb(57, 255, 20),
        Color32::from_rgb(255, 0, 229),
        Color32::from_rgb(0, 255, 249),
        Color32::from_rgb(64, 64, 64),
        Color32::from_rgb(128, 0, 0),
        Color32::from_rgb(128, 64, 0),
        Color32::from_rgb(128, 128, 0),
        Color32::from_rgb(0, 128, 0),
        Color32::from_rgb(0, 0, 128),
    ]
}

fn rgba(c: Color32) -> Rgba<u8> {
    Rgba([c.r(), c.g(), c.b(), 255])
}

// Modos de sobreposição (blend modes) do Photoshop, com os nomes em
// português exatamente como no menu do print: Luz suave, Luz direta,
// Luz brilhante, Luz linear, Luz do pino, Mistura sólida, Diferença,
// Exclusão, Subtrair, Divisão, Matiz, Saturação, Cor, Luminosidade...
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum BlendMode {
    Normal,
    Dissolve,
    Darken,
    Multiply,
    ColorBurn,
    LinearBurn,
    DarkerColor,
    Lighten,
    Screen,
    ColorDodge,
    LinearDodge,
    LighterColor,
    Overlay,
    SoftLight,
    HardLight,
    VividLight,
    LinearLight,
    PinLight,
    HardMix,
    Difference,
    Exclusion,
    Subtract,
    Divide,
    Hue,
    Saturation,
    Color,
    Luminosity,
}

impl BlendMode {
    fn name(&self) -> &'static str {
        match self {
            BlendMode::Normal => "Normal",
            BlendMode::Dissolve => "Dissolver",
            BlendMode::Darken => "Escurecer",
            BlendMode::Multiply => "Multiplicar",
            BlendMode::ColorBurn => "Subexpor cor",
            BlendMode::LinearBurn => "Subexpor linear",
            BlendMode::DarkerColor => "Cor mais escura",
            BlendMode::Lighten => "Clarear",
            BlendMode::Screen => "Tela",
            BlendMode::ColorDodge => "Superexpor cor",
            BlendMode::LinearDodge => "Superexpor linear",
            BlendMode::LighterColor => "Cor mais clara",
            BlendMode::Overlay => "Sobrepor",
            BlendMode::SoftLight => "Luz suave",
            BlendMode::HardLight => "Luz direta",
            BlendMode::VividLight => "Luz brilhante",
            BlendMode::LinearLight => "Luz linear",
            BlendMode::PinLight => "Luz do pino",
            BlendMode::HardMix => "Mistura sólida",
            BlendMode::Difference => "Diferença",
            BlendMode::Exclusion => "Exclusão",
            BlendMode::Subtract => "Subtrair",
            BlendMode::Divide => "Divisão",
            BlendMode::Hue => "Matiz",
            BlendMode::Saturation => "Saturação",
            BlendMode::Color => "Cor",
            BlendMode::Luminosity => "Luminosidade",
        }
    }
    fn all() -> [BlendMode; 27] {
        [
            BlendMode::Normal,
            BlendMode::Dissolve,
            BlendMode::Darken,
            BlendMode::Multiply,
            BlendMode::ColorBurn,
            BlendMode::LinearBurn,
            BlendMode::DarkerColor,
            BlendMode::Lighten,
            BlendMode::Screen,
            BlendMode::ColorDodge,
            BlendMode::LinearDodge,
            BlendMode::LighterColor,
            BlendMode::Overlay,
            BlendMode::SoftLight,
            BlendMode::HardLight,
            BlendMode::VividLight,
            BlendMode::LinearLight,
            BlendMode::PinLight,
            BlendMode::HardMix,
            BlendMode::Difference,
            BlendMode::Exclusion,
            BlendMode::Subtract,
            BlendMode::Divide,
            BlendMode::Hue,
            BlendMode::Saturation,
            BlendMode::Color,
            BlendMode::Luminosity,
        ]
    }
    fn to_u8(self) -> u8 {
        Self::all().iter().position(|m| *m == self).unwrap_or(0) as u8
    }
    fn from_u8(v: u8) -> Self {
        Self::all().get(v as usize).copied().unwrap_or(BlendMode::Normal)
    }
}

// --- HSL (para Matiz / Saturação / Cor / Luminosidade) ---
fn rgb_to_hsl(rgb: [f32; 3]) -> (f32, f32, f32) {
    let (r, g, b) = (rgb[0], rgb[1], rgb[2]);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    if (max - min).abs() < 1e-6 {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let sat = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let hue = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } / 6.0;
    (hue, sat, l)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [f32; 3] {
    if s < 1e-6 {
        return [l, l, l];
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let hk = h.rem_euclid(1.0);
    let f = |t: f32| {
        let t = t.rem_euclid(1.0);
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    [f(hk + 1.0 / 3.0), f(hk), f(hk - 1.0 / 3.0)]
}

fn lum(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

// Mistura um pixel inteiro (dst = camada de baixo, src = camada de cima).
// d e s estão em 0.0..1.0 por canal. x/y só são usados pelo Dissolver.
fn blend_rgb(mode: BlendMode, dst: [f32; 3], src: [f32; 3], x: u32, y: u32) -> [f32; 3] {
    let per = |f: fn(f32, f32) -> f32| [f(dst[0], src[0]), f(dst[1], src[1]), f(dst[2], src[2])];
    match mode {
        BlendMode::Normal => src,
        BlendMode::Dissolve => {
            // Hash determinístico da posição: alguns pixels pegam a cor de
            // cima, outros ficam com a de baixo (efeito granulado).
            let h = (x.wrapping_mul(374761393).wrapping_add(y.wrapping_mul(668265263)) ^ 0x5bf03635).wrapping_mul(2246822519);
            if (h >> 24) % 2 == 0 { src } else { dst }
        }
        BlendMode::Darken => per(|d, s| d.min(s)),
        BlendMode::Multiply => per(|d, s| d * s),
        BlendMode::ColorBurn => per(|d, s| {
            if s <= 0.0 { 0.0 } else { (1.0 - (1.0 - d) / s).max(0.0) }
        }),
        BlendMode::LinearBurn => per(|d, s| (d + s - 1.0).max(0.0)),
        BlendMode::DarkerColor => {
            if lum(src) < lum(dst) { src } else { dst }
        }
        BlendMode::Lighten => per(|d, s| d.max(s)),
        BlendMode::Screen => per(|d, s| 1.0 - (1.0 - d) * (1.0 - s)),
        BlendMode::ColorDodge => per(|d, s| {
            if s >= 1.0 { 1.0 } else { (d / (1.0 - s)).min(1.0) }
        }),
        BlendMode::LinearDodge => per(|d, s| (d + s).min(1.0)),
        BlendMode::LighterColor => {
            if lum(src) > lum(dst) { src } else { dst }
        }
        BlendMode::Overlay => per(|d, s| {
            if d < 0.5 { 2.0 * d * s } else { 1.0 - 2.0 * (1.0 - d) * (1.0 - s) }
        }),
        BlendMode::SoftLight => per(|d, s| {
            // Fórmula W3C (a do Photoshop): D(d) com raiz quadrada
            let dd = if d <= 0.25 {
                ((16.0 * d - 12.0) * d.sqrt() + 4.0) * d
            } else {
                d.sqrt()
            };
            if s <= 0.5 {
                d - (1.0 - 2.0 * s) * d * (1.0 - d)
            } else {
                d + (2.0 * s - 1.0) * (dd - d)
            }
        }),
        BlendMode::HardLight => per(|d, s| {
            if s < 0.5 { 2.0 * d * s } else { 1.0 - 2.0 * (1.0 - d) * (1.0 - s) }
        }),
        BlendMode::VividLight => per(|d, s| {
            if s < 0.5 {
                if s <= 0.0 { 0.0 } else { (1.0 - (1.0 - d) / (2.0 * s)).max(0.0) }
            } else if s >= 1.0 {
                1.0
            } else {
                (d / (2.0 * (1.0 - s))).min(1.0)
            }
        }),
        BlendMode::LinearLight => per(|d, s| (d + 2.0 * s - 1.0).clamp(0.0, 1.0)),
        BlendMode::PinLight => per(|d, s| {
            if s < 0.5 { d.min(2.0 * s) } else { d.max(2.0 * (s - 0.5)) }
        }),
        BlendMode::HardMix => per(|d, s| {
            let v = if s < 0.5 {
                if s <= 0.0 { 0.0 } else { (1.0 - (1.0 - d) / (2.0 * s)).max(0.0) }
            } else if s >= 1.0 {
                1.0
            } else {
                (d / (2.0 * (1.0 - s))).min(1.0)
            };
            if v < 0.5 { 0.0 } else { 1.0 }
        }),
        BlendMode::Difference => per(|d, s| (d - s).abs()),
        BlendMode::Exclusion => per(|d, s| d + s - 2.0 * d * s),
        BlendMode::Subtract => per(|d, s| (d - s).max(0.0)),
        BlendMode::Divide => per(|d, s| {
            if s <= 0.0 { 1.0 } else { (d / s).min(1.0) }
        }),
        BlendMode::Hue => {
            let (hs, _, _) = rgb_to_hsl(src);
            let (_, sd, ld) = rgb_to_hsl(dst);
            hsl_to_rgb(hs, sd, ld)
        }
        BlendMode::Saturation => {
            let (hd, _, ld) = rgb_to_hsl(dst);
            let (_, ss, _) = rgb_to_hsl(src);
            hsl_to_rgb(hd, ss, ld)
        }
        BlendMode::Color => {
            let (hs, ss, _) = rgb_to_hsl(src);
            let (_, _, ld) = rgb_to_hsl(dst);
            hsl_to_rgb(hs, ss, ld)
        }
        BlendMode::Luminosity => {
            let (hd, sd, _) = rgb_to_hsl(dst);
            let (_, _, ls) = rgb_to_hsl(src);
            hsl_to_rgb(hd, sd, ls)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TransformHandle {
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

#[derive(Clone)]
struct Layer {
    name: String,
    image: RgbaImage,
    visible: bool,
    opacity: f32,
    fill: f32,
    blend: BlendMode,
    /// Posição do canto superior esquerdo da imagem da camada em
    /// coordenadas da tela. Uma camada pode ser arrastada para fora da
    /// tela e voltar sem perder pixels (como no Photoshop: a camada não é
    /// recortada pela tela, só fica parcialmente fora de vista).
    /// A imagem sempre cobre a tela inteira: offset <= (0,0) e
    /// offset + tamanho >= tamanho da tela (garantido por shift_active_layer).
    offset: (i32, i32),
    /// Camada trancada: não aceita desenho nem deslocamento.
    locked: bool,
}

impl Layer {
    fn new(name: &str, w: u32, h: u32, fill: Option<Rgba<u8>>) -> Self {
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
        }
    }
    /// Tipo da camada p/ o filtro "Tipo" do painel (como no Photoshop):
    /// derivado do nome — camadas de ajuste se chamam "Ajuste".
    fn kind(&self) -> LayerKind {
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
enum LayerKind {
    Imagem,
    Ajuste,
    Texto,
    Forma,
    Objeto,
}

impl LayerKind {
    fn label(self) -> &'static str {
        match self {
            LayerKind::Imagem => "Imagem",
            LayerKind::Ajuste => "Ajuste",
            LayerKind::Texto => "Texto",
            LayerKind::Forma => "Forma",
            LayerKind::Objeto => "Objeto inteligente",
        }
    }
}

// ================= CONTROLE DE VERSÕES (v9) =================
// Cada Salvar (Ctrl+S) guarda uma cópia do arquivo salvo + um
// instantâneo das camadas (.cgr) numa pasta "<nome>.versoes/" ao lado
// do arquivo. A lista é lida do disco, então as versões sobrevivem
// a fechar e reabrir o app — e restaurar traz as camadas de volta.
#[derive(Clone, Debug)]
struct FileVersion {
    number: u32,
    file_name: String,
    path: std::path::PathBuf,
    project_path: Option<std::path::PathBuf>,
    timestamp: String,
    size_bytes: u64,
    width: u32,
    height: u32,
}

fn format_bytes(n: u64) -> String {
    if n < 1024 {
        format!("{} B", n)
    } else if n < 1024 * 1024 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else {
        format!("{:.1} MB", n as f64 / (1024.0 * 1024.0))
    }
}

/// Hash FNV-1a (só p/ detectar "nada mudou desde a última versão").
fn hash_bytes(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in data {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn png_bytes_of(img: &RgbaImage) -> Option<Vec<u8>> {
    let mut buf = Vec::new();
    image::DynamicImage::ImageRgba8(img.clone())
        .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
        .ok()?;
    Some(buf)
}

/// (data/hora p/ mostrar, carimbo p/ o nome do arquivo), em horário
/// de Brasília (UTC-3; o Brasil não tem horário de verão desde 2019).
fn version_timestamp() -> (String, String) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
        - 3 * 3600;
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (hh, mm, ss) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // Algoritmo civil (Howard Hinnant): dias desde 1970-01-01 -> a/m/d.
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (
        format!("{:02}/{:02}/{} {:02}:{:02}", d, m, y, hh, mm),
        format!("{}-{:02}-{:02}_{:02}-{:02}-{:02}", y, m, d, hh, mm, ss),
    )
}

/// "v003_2026-12-10_16-57-00.png" -> (3, "10/12/2026 16:57").
fn parse_version_filename(name: &str) -> Option<(u32, String)> {
    let stem = name.rsplit_once('.')?.0;
    let mut parts = stem.split('_');
    let v = parts.next()?;
    let date = parts.next()?;
    let time = parts.next()?;
    let number: u32 = v.strip_prefix('v')?.parse().ok()?;
    let mut dp = date.split('-');
    let (y, m, d) = (dp.next()?, dp.next()?, dp.next()?);
    let mut tp = time.split('-');
    let (hh, mm) = (tp.next()?, tp.next()?);
    Some((number, format!("{}/{}/{} {}:{}", d, m, y, hh, mm)))
}

fn rd_u32(b: &[u8], cur: &mut usize) -> Result<u32, String> {
    if *cur + 4 > b.len() {
        return Err("arquivo .cgr truncado".into());
    }
    let v = u32::from_le_bytes(b[*cur..*cur + 4].try_into().unwrap());
    *cur += 4;
    Ok(v)
}
fn rd_i32(b: &[u8], cur: &mut usize) -> Result<i32, String> {
    Ok(rd_u32(b, cur)? as i32)
}
fn rd_f32(b: &[u8], cur: &mut usize) -> Result<f32, String> {
    Ok(f32::from_bits(rd_u32(b, cur)?))
}
fn rd_bytes<'a>(b: &'a [u8], cur: &mut usize, n: usize) -> Result<&'a [u8], String> {
    if *cur + n > b.len() {
        return Err("arquivo .cgr truncado".into());
    }
    let out = &b[*cur..*cur + n];
    *cur += n;
    Ok(out)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PanelTab {
    Camadas,
    Canais,
}

struct PaintApp {
    canvas: RgbaImage,
    texture: Option<TextureHandle>,
    texture_dirty: bool,
    tool: Tool,
    fg: Color32,
    bg: Color32,
    brush_size: i32,
    filled: bool,
    zoom: f32,
    undo: Vec<Vec<Layer>>,
    redo: Vec<Vec<Layer>>,
    drag_snapshot: Option<Vec<Layer>>,
    drag_start: Option<(i32, i32)>,
    last_pos: Option<(i32, i32)>,
    dragging: bool,
    selection: Option<(i32, i32, i32, i32)>,
    selection_img: Option<RgbaImage>,
    selection_origin: Option<(i32, i32)>,
    selection_moving: bool,
    status: String,
    file_path: Option<std::path::PathBuf>,
    dirty: bool,
    // --- Controle de versões (v9) ---
    versions: Vec<FileVersion>,
    show_versions: bool,
    last_version_hash: Option<u64>,
    // --- Atualização automática (v10) ---
    update_check_started: bool,
    update_rx: Option<std::sync::mpsc::Receiver<Result<u32, String>>>,
    update_remote: Option<u32>,
    update_error: Option<String>,
    show_update: bool,
    show_source_warning: bool,
    // Estado do arrastar de camadas (reordenar no painel, feito à mão p/
    // ser preciso como no Photoshop: linha de inserção segue o mouse).
    layer_drag: Option<usize>,
    layer_drag_target: Option<usize>,
    layer_row_rects: Vec<(usize, egui::Rect)>,
    /// Miniaturas das camadas (36px) e prévia da camada ativa (200px),
    /// refeitas quando a textura da tela é refeita.
    layer_thumbs: Vec<TextureHandle>,
    layer_preview_tex: Option<TextureHandle>,
    /// Miniaturas dos canais (RGB, R, G, B) da aba Canais.
    channel_thumbs: Vec<TextureHandle>,
    /// Camada ativa p/ a qual as miniaturas foram geradas (p/ saber quando
    /// a prévia da camada ativa precisa ser refeita sem redesenhar a tela).
    preview_active: usize,
    /// Aba ativa do painel direito (Camadas/Canais).
    panel_tab: PanelTab,
    /// Canal em prévia na tela (None = RGB normal). Só afeta a exibição.
    channel_preview: Option<usize>,
    /// Filtro "Tipo" do painel de camadas (None = todas).
    layer_filter: Option<LayerKind>,
    /// Contorno ciano + alças ao redor do conteúdo da camada ativa.
    show_layer_outline: bool,
    /// Bbox do conteúdo da camada ativa, em coords da tela (cache).
    active_layer_bbox: Option<(i32, i32, i32, i32)>,
    /// Gradiente: tipo, paradas (None = cor 2 -> cor 1, ao vivo) e diálogo.
    gradient_type: GradientType,
    gradient_stops: Option<Vec<(f32, Rgba<u8>)>>,
    show_gradient_editor: bool,
    /// Forma da ferramenta Formas.
    shape_kind: ShapeKind,
    /// Pontos do Laço Poligonal (clique a clique, Esc/Enter fecha).
    poly_points: Vec<(i32, i32)>,
    /// Fontes do sistema p/ a ferramenta de texto (carregadas na 1ª vez).
    fonts: Vec<(String, Vec<u8>)>,
    fonts_loaded: bool,
    /// Fonte do texto: "Pixel (3×5)" ou o nome do arquivo da fonte.
    text_font: String,
    show_about: bool,
    show_resize: bool,
    resize_w: i32,
    resize_h: i32,
    show_color_editor: bool,
    rng: u64,
    // --- Camadas ---
    layers: Vec<Layer>,
    active_layer: usize,
    blend_preview: Option<BlendMode>,
    prev_paste_keys: bool,
    // --- Ajustes (Photoshop) ---
    adjust_dialog: Option<Adjustment>,
    adjust_params: [f32; 4],
    adjust_color_a: Color32,
    adjust_color_b: Color32,
    adjust_live: Option<(Adjustment, [f32; 4], Color32, Color32)>,
    // --- Novo arquivo (tamanho em px) ---
    show_new_file: bool,
    new_w: i32,
    new_h: i32,
    new_bg: Color32,
    // --- Glitch Lab / Dithering ---
    show_glitch: bool,
    glitch_rgb: i32,
    glitch_slices: i32,
    glitch_noise: i32,
    glitch_blocks: i32,
    dither_mode: DitherMode,
    dither_palette: DitherPalette,
    dither_levels: i32,
    show_scanlines: bool,
    live_glitch: bool,
    // --- Transformação livre (Ctrl+T) ---
    transform_active: bool,
    transform_rect: (i32, i32, i32, i32),
    transform_snapshot: Option<Vec<Layer>>,
    transform_base: Option<Vec<Layer>>,
    transform_crop: Option<RgbaImage>,
    transform_crop_rect: (i32, i32, i32, i32),
    transform_handle: Option<TransformHandle>,
    transform_drag_rect: (i32, i32, i32, i32),
    transform_drag_pos: (i32, i32),
    // --- Ferramentas novas ---
    clone_src: Option<(i32, i32)>,
    lasso_path: Vec<(i32, i32)>,
    selection_masked: bool,
    smudge_color: Option<Rgba<u8>>,
    pen_points: Vec<(i32, i32)>,
    gradient_start: Option<(i32, i32)>,
    move_last: Option<(i32, i32)>,
    // --- Texto ---
    show_text_dialog: bool,
    text_pos: (i32, i32),
    text_input: String,
    text_size: i32,
    text_mode: TextMode,
}

impl Default for PaintApp {
    fn default() -> Self {
        let mut canvas = RgbaImage::new(DEFAULT_W, DEFAULT_H);
        for p in canvas.pixels_mut() {
            *p = Rgba([255, 255, 255, 255]);
        }
        Self {
            canvas,
            texture: None,
            texture_dirty: true,
            tool: Tool::Pencil,
            fg: Color32::BLACK,
            bg: Color32::WHITE,
            brush_size: 3,
            filled: false,
            zoom: 1.0,
            undo: Vec::new(),
            redo: Vec::new(),
            drag_snapshot: None,
            drag_start: None,
            last_pos: None,
            dragging: false,
            selection: None,
            selection_img: None,
            selection_origin: None,
            selection_moving: false,
            status: "Pronto. Escolha uma ferramenta e desenhe na tela.".to_string(),
            file_path: None,
            dirty: false,
            versions: Vec::new(),
            show_versions: false,
            last_version_hash: None,
            update_check_started: false,
            update_rx: None,
            update_remote: None,
            update_error: None,
            show_update: false,
            show_source_warning: false,
            layer_drag: None,
            layer_drag_target: None,
            layer_row_rects: Vec::new(),
            layer_thumbs: Vec::new(),
            layer_preview_tex: None,
            channel_thumbs: Vec::new(),
            preview_active: usize::MAX,
            panel_tab: PanelTab::Camadas,
            channel_preview: None,
            layer_filter: None,
            show_layer_outline: true,
            active_layer_bbox: None,
            gradient_type: GradientType::Linear,
            gradient_stops: None,
            show_gradient_editor: false,
            shape_kind: ShapeKind::Retangulo,
            poly_points: Vec::new(),
            fonts: Vec::new(),
            fonts_loaded: false,
            text_font: "Pixel (3×5)".to_string(),
            show_about: false,
            show_resize: false,
            resize_w: DEFAULT_W as i32,
            resize_h: DEFAULT_H as i32,
            show_color_editor: false,
            rng: 0x9E3779B97F4A7C15,
            layers: vec![Layer::new("Fundo", DEFAULT_W, DEFAULT_H, Some(Rgba([255, 255, 255, 255])))],
            active_layer: 0,
            show_new_file: false,
            new_w: DEFAULT_W as i32,
            new_h: DEFAULT_H as i32,
            new_bg: Color32::WHITE,
            show_glitch: false,
            glitch_rgb: 8,
            glitch_slices: 12,
            glitch_noise: 25,
            glitch_blocks: 8,
            dither_mode: DitherMode::FloydSteinberg,
            dither_palette: DitherPalette::Cores,
            dither_levels: 4,
            show_scanlines: false,
            live_glitch: false,
            transform_active: false,
            transform_rect: (0, 0, 0, 0),
            transform_snapshot: None,
            transform_base: None,
            blend_preview: None,
            prev_paste_keys: false,
            adjust_dialog: None,
            adjust_params: [0.0; 4],
            adjust_color_a: Color32::from_rgb(255, 128, 0),
            adjust_color_b: Color32::from_rgb(0, 0, 0),
            adjust_live: None,
            transform_crop: None,
            transform_crop_rect: (0, 0, 0, 0),
            transform_handle: None,
            transform_drag_rect: (0, 0, 0, 0),
            transform_drag_pos: (0, 0),
            clone_src: None,
            lasso_path: Vec::new(),
            selection_masked: false,
            smudge_color: None,
            pen_points: Vec::new(),
            gradient_start: None,
            move_last: None,
            show_text_dialog: false,
            text_pos: (0, 0),
            text_input: "CYBERGRUNGE".to_string(),
            text_size: 3,
            text_mode: TextMode::Normal,
        }
    }
}

impl PaintApp {
    fn title(&self) -> String {
        let name = self
            .file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Sem título".to_string());
        format!("{}{} - cybergrunge", name, if self.dirty { "*" } else { "" })
    }

    /// Dispara a verificação de atualização (só 1x por abertura).
    /// A checagem local é imediata; a do GitHub roda numa thread p/
    /// não travar a abertura do app.
    fn start_update_check(&mut self) {
        if self.update_check_started {
            return;
        }
        self.update_check_started = true;
        if local_main_rs_newer_than_exe() {
            self.show_source_warning = true;
            self.status = "main.rs foi alterado depois que este .exe foi compilado — recompile com cargo build --release.".to_string();
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.update_rx = Some(rx);
        std::thread::spawn(move || {
            let r = download_text(UPDATE_VERSION_URL).and_then(|t| {
                parse_remote_version(&t)
                    .ok_or_else(|| "VERSION do GitHub não tem número válido".to_string())
            });
            let _ = tx.send(r);
        });
    }

    /// Lê o resultado da thread (sem bloquear) e mostra o aviso 1x.
    fn poll_update_check(&mut self) {
        if let Some(rx) = &self.update_rx {
            if let Ok(result) = rx.try_recv() {
                match result {
                    Ok(remote) if remote > APP_VERSION => {
                        self.update_remote = Some(remote);
                        self.show_update = true;
                        self.status = format!(
                            "Nova versão disponível: v{} (esta é a v{}).",
                            remote, APP_VERSION
                        );
                    }
                    Ok(remote) => {
                        self.update_remote = Some(remote);
                    }
                    Err(e) => {
                        self.update_error = Some(e);
                    }
                }
                self.update_rx = None;
            }
        }
    }

    /// Botão "Verificar atualizações": permite repetir a checagem.
    fn check_update_now(&mut self) {
        self.update_check_started = false;
        self.update_remote = None;
        self.update_error = None;
        self.show_update = false;
        self.start_update_check();
    }

    fn push_undo(&mut self) {
        self.dirty = true;
        self.undo.push(self.layers.clone());
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.redo.push(self.layers.clone());
            self.layers = prev;
            self.active_layer = self.active_layer.min(self.layers.len().saturating_sub(1));
            self.texture_dirty = true;
            self.status = "Desfeito.".to_string();
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(self.layers.clone());
            self.layers = next;
            self.active_layer = self.active_layer.min(self.layers.len().saturating_sub(1));
            self.texture_dirty = true;
            self.status = "Refeito.".to_string();
        }
    }

    fn active_image(&self) -> &RgbaImage {
        &self.layers[self.active_layer.min(self.layers.len() - 1)].image
    }

    /// Offset da camada ativa (posição da imagem dela na tela).
    fn active_offset(&self) -> (i32, i32) {
        if self.layers.is_empty() {
            return (0, 0);
        }
        self.layers[self.active_layer.min(self.layers.len() - 1)].offset
    }

    /// Coordenada da tela -> coordenada da imagem da camada ativa.
    /// Usado por tudo que escreve direto na imagem da camada (pincéis
    /// locais, carimbo, texto, transformação) — sem isso, depois de mover
    /// a camada, o desenho caía no lugar errado.
    fn layer_coords(&self, x: i32, y: i32) -> (i32, i32) {
        if self.layers.is_empty() {
            return (x, y);
        }
        let l = &self.layers[self.active_layer.min(self.layers.len() - 1)];
        (x - l.offset.0, y - l.offset.1)
    }

    /// true se (x, y) está dentro da imagem (em coordenadas da imagem).
    fn img_in_bounds(img: &RgbaImage, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as u32) < img.width() && (y as u32) < img.height()
    }

    /// Garante que a imagem da camada cubra a tela inteira: se o offset
    /// ficou positivo (faltam pixels à esquerda/cima) ou a imagem não
    /// alcança a borda direita/inferior, a imagem cresce com pixels
    /// transparentes. O conteúdo nunca é perdido.
    fn grow_layer_to_cover(layer: &mut Layer, cw: i32, ch: i32) {
        let (lw, lh) = (layer.image.width() as i32, layer.image.height() as i32);
        let (mut new_w, mut new_h) = (lw, lh);
        let (mut new_ox, mut new_oy) = layer.offset;
        let (mut paste_x, mut paste_y) = (0i32, 0i32);
        if layer.offset.0 > 0 {
            new_w += layer.offset.0;
            paste_x = layer.offset.0;
            new_ox = 0;
        }
        if layer.offset.1 > 0 {
            new_h += layer.offset.1;
            paste_y = layer.offset.1;
            new_oy = 0;
        }
        if layer.offset.0 + lw < cw {
            new_w += cw - (layer.offset.0 + lw);
        }
        if layer.offset.1 + lh < ch {
            new_h += ch - (layer.offset.1 + lh);
        }
        if new_w != lw || new_h != lh {
            let mut grown = RgbaImage::new(new_w as u32, new_h as u32);
            image::imageops::overlay(&mut grown, &layer.image, paste_x as i64, paste_y as i64);
            layer.image = grown;
        }
        layer.offset = (new_ox, new_oy);
    }

    fn active_pixel(&self, x: i32, y: i32) -> Rgba<u8> {
        if self.in_bounds(x, y) && !self.layers.is_empty() {
            let layer = &self.layers[self.active_layer.min(self.layers.len() - 1)];
            // Coordenada da tela -> coordenada da imagem da camada.
            let (lx, ly) = (x - layer.offset.0, y - layer.offset.1);
            if lx >= 0
                && ly >= 0
                && (lx as u32) < layer.image.width()
                && (ly as u32) < layer.image.height()
            {
                return *layer.image.get_pixel(lx as u32, ly as u32);
            }
        }
        Rgba([0, 0, 0, 0])
    }

    fn erase_px(&mut self, x: i32, y: i32) {
        // Apaga na camada ativa: branco no Fundo, transparente nas outras
        let c = if self.active_layer == 0 {
            Rgba([255, 255, 255, 255])
        } else {
            Rgba([0, 0, 0, 0])
        };
        self.set_px(x, y, c);
    }

    fn flatten(&self) -> RgbaImage {
        self.flatten_with(None)
    }

    fn flatten_with(&self, preview: Option<BlendMode>) -> RgbaImage {
        // Saída = tamanho da TELA (o documento). Camadas com offset são
        // amostradas em (x + offset) e recortadas pela tela só na exibição
        // e no salvar — o conteúdo fora da tela continua guardado na camada
        // (é o que permite arrastar pra fora e voltar sem cortar).
        let (w, h) = (self.canvas.width(), self.canvas.height());
        let mut out = RgbaImage::new(w, h);
        for p in out.pixels_mut() {
            *p = Rgba([255, 255, 255, 255]);
        }
        for (li, layer) in self.layers.iter().enumerate() {
            if !layer.visible || layer.opacity * layer.fill <= 0.0 {
                continue;
            }
            for (x, y, src) in layer.image.enumerate_pixels() {
                if src[3] == 0 {
                    continue;
                }
                let (cx, cy) = (x as i32 + layer.offset.0, y as i32 + layer.offset.1);
                if cx < 0 || cy < 0 || cx as u32 >= w || cy as u32 >= h {
                    continue;
                }
                let (cx, cy) = (cx as u32, cy as u32);
                let dst = *out.get_pixel(cx, cy);
                let a = (src[3] as f32 / 255.0) * layer.opacity * layer.fill;
                let d = [dst[0] as f32 / 255.0, dst[1] as f32 / 255.0, dst[2] as f32 / 255.0];
                let s = [src[0] as f32 / 255.0, src[1] as f32 / 255.0, src[2] as f32 / 255.0];
                let mode = if li == self.active_layer {
                    preview.unwrap_or(layer.blend)
                } else {
                    layer.blend
                };
                let mut b = blend_rgb(mode, d, s, cx, cy);
                // Prévia ao vivo do diálogo de Ajustes (só na tela;
                // salvar/copiar usam flatten() sem prévia)
                if li == self.active_layer {
                    if let Some((adj, params, ca, cb)) = self.adjust_live {
                        if adj.is_live() {
                            let caf = [ca.r() as f32 / 255.0, ca.g() as f32 / 255.0, ca.b() as f32 / 255.0];
                            let cbf = [cb.r() as f32 / 255.0, cb.g() as f32 / 255.0, cb.b() as f32 / 255.0];
                            b = Self::apply_adjustment_pixel(b, adj, params, caf, cbf);
                        }
                    }
                }
                let mut rgb = [0u8; 3];
                for i in 0..3 {
                    rgb[i] = ((b[i] * a + d[i] * (1.0 - a)) * 255.0).round().clamp(0.0, 255.0) as u8;
                }
                out.put_pixel(cx, cy, Rgba([rgb[0], rgb[1], rgb[2], 255]));
            }
        }
        out
    }

    fn sync_canvas(&mut self) {
        self.canvas = self.flatten();
    }

    fn add_layer(&mut self) {
        self.push_undo();
        let (w, h) = (self.canvas.width(), self.canvas.height());
        let n = self.layers.len() + 1;
        self.layers.push(Layer::new(&format!("Camada {}", n), w, h, None));
        self.active_layer = self.layers.len() - 1;
        self.texture_dirty = true;
        self.status = format!("Nova camada criada ({} camadas).", self.layers.len());
    }

    fn duplicate_layer(&mut self) {
        if self.layers.is_empty() {
            return;
        }
        self.push_undo();
        let mut copy = self.layers[self.active_layer].clone();
        copy.name = format!("{} cópia", copy.name);
        let idx = self.active_layer + 1;
        self.layers.insert(idx, copy);
        self.active_layer = idx;
        self.texture_dirty = true;
    }

    fn delete_layer(&mut self) {
        if self.layers.len() <= 1 {
            self.status = "Não dá para excluir a última camada.".to_string();
            return;
        }
        self.push_undo();
        self.layers.remove(self.active_layer);
        self.active_layer = self.active_layer.min(self.layers.len() - 1);
        self.texture_dirty = true;
    }

    fn move_layer(&mut self, up: bool) {
        let i = self.active_layer;
        let j = if up { i + 1 } else { i.saturating_sub(1) };
        if j >= self.layers.len() || i == j {
            return;
        }
        self.push_undo();
        self.layers.swap(i, j);
        self.active_layer = j;
        self.texture_dirty = true;
    }

    /// `to` = índice FINAL da camada (posição que ela vai ocupar na lista).
    fn reorder_layer(&mut self, from: usize, to: usize) {
        if from == to || from >= self.layers.len() || to >= self.layers.len() {
            return;
        }
        self.push_undo();
        let layer = self.layers.remove(from);
        self.layers.insert(to, layer);
        self.active_layer = to;
        self.texture_dirty = true;
        self.status = format!("Camada movida para a posição {}.", to + 1);
    }

    fn merge_down(&mut self) {
        if self.active_layer == 0 {
            self.status = "Não há camada abaixo para mesclar.".to_string();
            return;
        }
        self.push_undo();
        let top = self.layers.remove(self.active_layer);
        self.active_layer -= 1;
        // Achata a camada de cima sobre a de baixo (modo Normal, respeitando opacidade).
        // Cada camada tem seu offset: o pixel (x, y) da de cima está na tela
        // em (x + top.offset) e na de baixo em (tela - below.offset).
        let (cw, ch) = (self.canvas.width() as i32, self.canvas.height() as i32);
        let below = &mut self.layers[self.active_layer];
        Self::grow_layer_to_cover(below, cw, ch);
        let (box_, boy) = below.offset;
        for (x, y, src) in top.image.enumerate_pixels() {
            if src[3] == 0 {
                continue;
            }
            let (bx, by) = (x as i32 + top.offset.0 - box_, y as i32 + top.offset.1 - boy);
            if !Self::img_in_bounds(&below.image, bx, by) {
                continue;
            }
            let dst = *below.image.get_pixel(bx as u32, by as u32);
            let eff = top.opacity * top.fill;
            let a = (src[3] as f32 / 255.0) * eff;
            let mut rgb = [0u8; 3];
            for i in 0..3 {
                rgb[i] = ((src[i] as f32 * a + dst[i] as f32 * (1.0 - a)).round() as u8).min(255);
            }
            let na = ((src[3] as f32 * eff + dst[3] as f32 * (1.0 - eff)).round() as u8).min(255);
            below.image.put_pixel(bx as u32, by as u32, Rgba([rgb[0], rgb[1], rgb[2], na.max(dst[3])]));
        }
        self.texture_dirty = true;
        self.status = "Camadas mescladas.".to_string();
    }

    fn flatten_layers(&mut self) {
        self.push_undo();
        let flat = self.flatten();
        self.layers = vec![Layer {
            name: "Fundo".to_string(),
            image: flat,
            visible: true,
            opacity: 1.0,
            fill: 1.0,
            blend: BlendMode::Normal,
            offset: (0, 0),
            locked: false,
        }];
        self.active_layer = 0;
        self.texture_dirty = true;
        self.status = "Imagem achatada em uma camada só.".to_string();
    }

    fn new_canvas(&mut self, w: u32, h: u32) {
        self.push_undo();
        let bg = rgba(self.new_bg);
        self.layers = vec![Layer::new("Fundo", w, h, Some(bg))];
        self.active_layer = 0;
        self.canvas = RgbaImage::new(w, h);
        self.file_path = None;
        self.dirty = false;
        self.selection = None;
        self.selection_img = None;
        self.texture_dirty = true;
        self.status = format!("Novo desenho {}x{}.", w, h);
    }

    fn clear(&mut self) {
        self.push_undo();
        let idx = self.active_layer;
        let fill = if idx == 0 {
            Rgba([255, 255, 255, 255])
        } else {
            Rgba([0, 0, 0, 0])
        };
        for p in self.layers[idx].image.pixels_mut() {
            *p = fill;
        }
        self.selection = None;
        self.selection_img = None;
        self.texture_dirty = true;
        self.status = "Camada ativa limpa.".to_string();
    }

    fn next_rand(&mut self) -> u64 {
        // xorshift64* — sem depender de outra crate só para o spray
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        x.wrapping_mul(0x2545F4914F6CDD1D)
    }

    fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as u32) < self.canvas.width() && (y as u32) < self.canvas.height()
    }

    fn set_px(&mut self, x: i32, y: i32, c: Rgba<u8>) {
        if self.in_bounds(x, y) && !self.layers.is_empty() {
            let idx = self.active_layer.min(self.layers.len() - 1);
            let layer = &mut self.layers[idx];
            if layer.locked {
                return;
            }
            let (lx, ly) = (x - layer.offset.0, y - layer.offset.1);
            if lx >= 0
                && ly >= 0
                && (lx as u32) < layer.image.width()
                && (ly as u32) < layer.image.height()
            {
                layer.image.put_pixel(lx as u32, ly as u32, c);
            }
        }
    }

    fn stamp(&mut self, x: i32, y: i32, size: i32, c: Rgba<u8>) {
        let r = size / 2;
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy <= r * r + r {
                    self.set_px(x + dx, y + dy, c);
                }
            }
        }
    }

    fn draw_line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, size: i32, c: Rgba<u8>) {
        // Bresenham
        let (mut x, mut y) = (x0, y0);
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            self.stamp(x, y, size, c);
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    fn draw_rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: Rgba<u8>, filled: bool) {
        let (xa, xb) = (x0.min(x1), x0.max(x1));
        let (ya, yb) = (y0.min(y1), y0.max(y1));
        if filled {
            for y in ya..=yb {
                for x in xa..=xb {
                    self.set_px(x, y, c);
                }
            }
        } else {
            let t = self.brush_size.max(1);
            for x in xa..=xb {
                for k in 0..t {
                    self.set_px(x, ya + k, c);
                    self.set_px(x, yb - k, c);
                }
            }
            for y in ya..=yb {
                for k in 0..t {
                    self.set_px(xa + k, y, c);
                    self.set_px(xb - k, y, c);
                }
            }
        }
    }

    fn draw_ellipse(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: Rgba<u8>, filled: bool) {
        let (xa, xb) = (x0.min(x1), x0.max(x1));
        let (ya, yb) = (y0.min(y1), y0.max(y1));
        let cx = (xa + xb) as f64 / 2.0;
        let cy = (ya + yb) as f64 / 2.0;
        let rx = (xb - xa) as f64 / 2.0;
        let ry = (yb - ya) as f64 / 2.0;
        if rx < 0.5 || ry < 0.5 {
            return;
        }
        let t = self.brush_size.max(1) as f64;
        for y in ya..=yb {
            for x in xa..=xb {
                let v = ((x as f64 - cx) / rx).powi(2) + ((y as f64 - cy) / ry).powi(2);
                if filled {
                    if v <= 1.0 {
                        self.set_px(x, y, c);
                    }
                } else if (v - 1.0).abs() <= (t / rx.max(ry)) * 1.5 + 0.04 {
                    self.set_px(x, y, c);
                }
            }
        }
    }

    fn flood_fill(&mut self, sx: i32, sy: i32, new_color: Rgba<u8>) {
        if !self.in_bounds(sx, sy) {
            return;
        }
        let target = self.active_pixel(sx, sy);
        if target == new_color {
            return;
        }
        let mut stack: VecDeque<(i32, i32)> = VecDeque::new();
        stack.push_back((sx, sy));
        while let Some((x, y)) = stack.pop_back() {
            if !self.in_bounds(x, y) {
                continue;
            }
            if self.active_pixel(x, y) != target {
                continue;
            }
            self.set_px(x, y, new_color);
            stack.push_back((x + 1, y));
            stack.push_back((x - 1, y));
            stack.push_back((x, y + 1));
            stack.push_back((x, y - 1));
        }
        self.texture_dirty = true;
    }


    // ================= GLITCH / DITHERING (proposital, experimental) =================
    fn glitch_stamp(&mut self, x: i32, y: i32, c: Rgba<u8>) {
        // Pincel glitch: traço principal + cópias deslocadas em vermelho/ciano (RGB split)
        self.stamp(x, y, self.brush_size, c);
        let dx = (self.next_rand() % 7) as i32 - 3;
        let dy = (self.next_rand() % 5) as i32 - 2;
        self.stamp(x + dx, y + dy, 1, Rgba([255, 0, 60, 255]));
        self.stamp(x - dx, y - dy, 1, Rgba([0, 255, 255, 255]));
        // De vez em quando, corrompe um pixel aleatório por perto
        if self.next_rand() % 5 == 0 {
            let rx = x + (self.next_rand() % 21) as i32 - 10;
            let ry = y + (self.next_rand() % 21) as i32 - 10;
            let rr = (self.next_rand() % 256) as u8;
            let gg = (self.next_rand() % 256) as u8;
            let bb = (self.next_rand() % 256) as u8;
            self.set_px(rx, ry, Rgba([rr, gg, bb, 255]));
        }
    }

    fn glitch_line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        let c = rgba(self.fg);
        self.draw_line(x0, y0, x1, y1, self.brush_size, c);
        self.draw_line(x0 + 3, y0, x1 + 3, y1, 1, Rgba([255, 0, 60, 255]));
        self.draw_line(x0 - 3, y0, x1 - 3, y1, 1, Rgba([0, 255, 255, 255]));
        if self.next_rand() % 4 == 0 {
            self.slice_glitch_rows(y0.min(y1), y0.max(y1));
        }
    }

    fn active_clone(&self) -> RgbaImage {
        self.active_image().clone()
    }

    fn set_active(&mut self, img: RgbaImage) {
        let idx = self.active_layer.min(self.layers.len() - 1);
        self.layers[idx].image = img;
        self.texture_dirty = true;
    }

    fn rgb_shift(&mut self, dx: i32) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let mut out = src.clone();
        for y in 0..h {
            for x in 0..w {
                let g = src.get_pixel(x as u32, y as u32);
                let r = if x - dx >= 0 && x - dx < w { src.get_pixel((x - dx) as u32, y as u32)[0] } else { g[0] };
                let b = if x + dx >= 0 && x + dx < w { src.get_pixel((x + dx) as u32, y as u32)[2] } else { g[2] };
                out.put_pixel(x as u32, y as u32, Rgba([r, g[1], b, g[3]]));
            }
        }
        self.set_active(out);
        self.status = format!("RGB shift de {}px aplicado.", dx);
    }

    fn slice_glitch_rows(&mut self, y0: i32, y1: i32) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let mut out = src.clone();
        let mut y = y0.max(0);
        while y <= y1.min(h - 1) {
            let band = 2 + (self.next_rand() % 14) as i32;
            let dx = (self.next_rand() % 41) as i32 - 20;
            for yy in y..(y + band).min(h) {
                for x in 0..w {
                    let sx = (x - dx).rem_euclid(w);
                    out.put_pixel(x as u32, yy as u32, *src.get_pixel(sx as u32, yy as u32));
                }
            }
            y += band + (self.next_rand() % 30) as i32;
        }
        self.set_active(out);
    }

    fn slice_glitch(&mut self, amount: i32) {
        let h = self.canvas.height() as i32;
        let mut y = 0;
        while y < h {
            let band = 2 + (self.next_rand() % 16) as i32;
            if (self.next_rand() % 100) < amount as u64 {
                self.slice_glitch_rows(y, y + band);
            }
            y += band + (self.next_rand() % 40) as i32;
        }
        self.texture_dirty = true;
        self.status = "Fatias deslocadas (tearing).".to_string();
    }

    fn add_noise(&mut self, amount: i32) {
        let mut img = self.active_clone();
        for px in img.pixels_mut() {
            for i in 0..3 {
                let n = (self.next_rand() % (amount as u64 * 2 + 1)) as i32 - amount;
                px[i] = (px[i] as i32 + n).clamp(0, 255) as u8;
            }
        }
        self.set_active(img);
        self.status = "Ruído / estática aplicado.".to_string();
    }

    fn scanlines_effect(&mut self) {
        let mut img = self.active_clone();
        for (y, row) in img.rows_mut().enumerate() {
            if y % 3 == 0 {
                for px in row {
                    for i in 0..3 {
                        px[i] = (px[i] as u16 * 3 / 5) as u8;
                    }
                }
            }
        }
        self.set_active(img);
        self.status = "Scanlines aplicadas.".to_string();
    }

    fn wave_effect(&mut self, amp: i32) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let mut out = src.clone();
        for y in 0..h {
            let dx = ((y as f64 * 0.08).sin() * amp as f64) as i32;
            for x in 0..w {
                let sx = (x - dx).rem_euclid(w);
                out.put_pixel(x as u32, y as u32, *src.get_pixel(sx as u32, y as u32));
            }
        }
        self.set_active(out);
        self.status = "Onda aplicada.".to_string();
    }

    fn block_glitch(&mut self, n: i32) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let mut out = src.clone();
        for _ in 0..n {
            let bw = 20 + (self.next_rand() % 120) as i32;
            let bh = 4 + (self.next_rand() % 40) as i32;
            let sx = (self.next_rand() % (w.max(1) as u64)) as i32;
            let sy = (self.next_rand() % (h.max(1) as u64)) as i32;
            let dx = (self.next_rand() % (w.max(1) as u64)) as i32;
            let dy = (self.next_rand() % (h.max(1) as u64)) as i32;
            for yy in 0..bh {
                for xx in 0..bw {
                    if sy + yy < h && sx + xx < w && dy + yy < h && dx + xx < w {
                        let px = *src.get_pixel((sx + xx) as u32, (sy + yy) as u32);
                        out.put_pixel((dx + xx) as u32, (dy + yy) as u32, px);
                    }
                }
            }
        }
        self.set_active(out);
        self.status = "Blocos corrompidos.".to_string();
    }

    fn pixel_sort(&mut self) {
        let mut img = self.active_clone();
        let (w, h) = (img.width() as usize, img.height() as usize);
        // Ordena trechos de 48px de cada linha por luminosidade — o clássico pixel sort
        for y in 0..h {
            let mut x = 0;
            while x < w {
                let end = (x + 48).min(w);
                let mut pxs: Vec<Rgba<u8>> = (x..end).map(|xx| *img.get_pixel(xx as u32, y as u32)).collect();
                pxs.sort_by_key(|p| p[0] as u32 + p[1] as u32 + p[2] as u32);
                for (i, px) in pxs.into_iter().enumerate() {
                    img.put_pixel((x + i) as u32, y as u32, px);
                }
                x = end;
            }
        }
        self.set_active(img);
        self.status = "Pixel sort aplicado.".to_string();
    }

    fn invert_active(&mut self) {
        let mut img = self.active_clone();
        for px in img.pixels_mut() {
            px[0] = 255 - px[0];
            px[1] = 255 - px[1];
            px[2] = 255 - px[2];
        }
        self.set_active(img);
        self.status = "Cores invertidas.".to_string();
    }

    fn posterize_active(&mut self, levels: i32) {
        let step = 256 / levels.max(2);
        let mut img = self.active_clone();
        for px in img.pixels_mut() {
            for i in 0..3 {
                px[i] = ((px[i] as i32 / step) * step) as u8;
            }
        }
        self.set_active(img);
        self.status = format!("Posterizado em {} níveis.", levels);
    }

    fn corrupt_random(&mut self) {
        let mut img = self.active_clone();
        let (w, h) = (img.width(), img.height());
        for _ in 0..(w * h / 200).max(50) {
            let x = (self.next_rand() % w as u64) as u32;
            let y = (self.next_rand() % h as u64) as u32;
            img.put_pixel(x, y, Rgba([(self.next_rand() % 256) as u8, (self.next_rand() % 256) as u8, (self.next_rand() % 256) as u8, 255]));
        }
        // "Bit flip": inverte bits aleatórios de alguns pixels
        for _ in 0..200 {
            let x = (self.next_rand() % w as u64) as u32;
            let y = (self.next_rand() % h as u64) as u32;
            let mut px = *img.get_pixel(x, y);
            px[0] ^= 0b1010_1010;
            px[1] ^= 0b0101_0101;
            img.put_pixel(x, y, px);
        }
        self.set_active(img);
        self.status = "Pixels corrompidos (bit flip).".to_string();
    }

    // ================= DISTORÇÕES FAMOSAS =================
    fn sample_clamp(src: &RgbaImage, x: i32, y: i32) -> Rgba<u8> {
        let (w, h) = (src.width() as i32, src.height() as i32);
        *src.get_pixel(x.clamp(0, w - 1) as u32, y.clamp(0, h - 1) as u32)
    }

    fn pixelate(&mut self, block: i32) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let mut out = src.clone();
        let b = block.max(2);
        let mut y = 0;
        while y < h {
            let mut x = 0;
            while x < w {
                let px = Self::sample_clamp(&src, x + b / 2, y + b / 2);
                for yy in y..(y + b).min(h) {
                    for xx in x..(x + b).min(w) {
                        out.put_pixel(xx as u32, yy as u32, px);
                    }
                }
                x += b;
            }
            y += b;
        }
        self.set_active(out);
        self.status = format!("Pixelado em blocos de {}px.", b);
    }

    fn swirl(&mut self, degrees: f32) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
        let max_r = (cx * cx + cy * cy).sqrt();
        let mut out = src.clone();
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = (x as f32 - cx, y as f32 - cy);
                let r = (dx * dx + dy * dy).sqrt();
                let ang = dy.atan2(dx) + degrees.to_radians() * (1.0 - r / max_r);
                let sx = cx + r * ang.cos();
                let sy = cy + r * ang.sin();
                out.put_pixel(x as u32, y as u32, Self::sample_clamp(&src, sx as i32, sy as i32));
            }
        }
        self.set_active(out);
        self.status = "Redemoinho aplicado.".to_string();
    }

    fn fisheye(&mut self, amount: f32) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
        let max_r = (cx * cx + cy * cy).sqrt();
        let mut out = src.clone();
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = ((x as f32 - cx) / max_r, (y as f32 - cy) / max_r);
                let r = (dx * dx + dy * dy).sqrt();
                let f = if r < 1e-6 { 1.0 } else { (r + amount * r * r * r) / r };
                let sx = cx + dx * f * max_r;
                let sy = cy + dy * f * max_r;
                out.put_pixel(x as u32, y as u32, Self::sample_clamp(&src, sx as i32, sy as i32));
            }
        }
        self.set_active(out);
        self.status = "Olho de peixe aplicado.".to_string();
    }

    fn ripple(&mut self, amp: f32, freq: f32) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let mut out = src.clone();
        for y in 0..h {
            for x in 0..w {
                let sx = x + ((y as f32 * freq).sin() * amp) as i32;
                let sy = y + ((x as f32 * freq).sin() * amp) as i32;
                out.put_pixel(x as u32, y as u32, Self::sample_clamp(&src, sx, sy));
            }
        }
        self.set_active(out);
        self.status = "Ondulação aplicada.".to_string();
    }

    fn kaleidoscope(&mut self) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let mut out = src.clone();
        for y in 0..h {
            for x in 0..w {
                let sx = if x < w / 2 { x } else { w - 1 - x };
                let sy = if y < h / 2 { y } else { h - 1 - y };
                out.put_pixel(x as u32, y as u32, *src.get_pixel(sx as u32, sy as u32));
            }
        }
        self.set_active(out);
        self.status = "Caleidoscópio (espelho 4x) aplicado.".to_string();
    }

    fn melt(&mut self) {
        // Derreter: cada coluna escorre para baixo uma quantidade aleatória
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let mut out = RgbaImage::new(src.width(), src.height());
        for x in 0..w {
            let drop = (self.next_rand() % (h as u64 / 2 + 1)) as i32;
            for y in 0..h {
                let sy = (y - drop).rem_euclid(h);
                out.put_pixel(x as u32, y as u32, *src.get_pixel(x as u32, sy as u32));
            }
        }
        self.set_active(out);
        self.status = "Derretido. 🫠".to_string();
    }

    fn echo_trails(&mut self) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let mut out = src.clone();
        for (dx, dy, a) in [(18, 0, 0.35), (-24, 6, 0.25), (40, -8, 0.18)] {
            for y in 0..h {
                for x in 0..w {
                    let sx = x - dx;
                    let sy = y - dy;
                    if sx >= 0 && sx < w && sy >= 0 && sy < h {
                        let s = *src.get_pixel(sx as u32, sy as u32);
                        let d = *out.get_pixel(x as u32, y as u32);
                        let mut rgb = [0u8; 3];
                        for i in 0..3 {
                            rgb[i] = (s[i] as f32 * a + d[i] as f32 * (1.0 - a)) as u8;
                        }
                        out.put_pixel(x as u32, y as u32, Rgba([rgb[0], rgb[1], rgb[2], 255]));
                    }
                }
            }
        }
        self.set_active(out);
        self.status = "Rastros / eco aplicados.".to_string();
    }

    fn solarize(&mut self, threshold: u8) {
        let mut img = self.active_clone();
        for px in img.pixels_mut() {
            for i in 0..3 {
                if px[i] > threshold {
                    px[i] = 255 - px[i];
                }
            }
        }
        self.set_active(img);
        self.status = "Solarizado.".to_string();
    }

    fn sobel_edge(&mut self) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let lum = |x: i32, y: i32| {
            let p = Self::sample_clamp(&src, x, y);
            (p[0] as f32 + p[1] as f32 + p[2] as f32) / 3.0
        };
        let mut out = src.clone();
        for y in 0..h {
            for x in 0..w {
                let gx = -lum(x - 1, y - 1) - 2.0 * lum(x - 1, y) - lum(x - 1, y + 1)
                    + lum(x + 1, y - 1) + 2.0 * lum(x + 1, y) + lum(x + 1, y + 1);
                let gy = -lum(x - 1, y - 1) - 2.0 * lum(x, y - 1) - lum(x + 1, y - 1)
                    + lum(x - 1, y + 1) + 2.0 * lum(x, y + 1) + lum(x + 1, y + 1);
                let v = ((gx * gx + gy * gy).sqrt() / 4.0).clamp(0.0, 255.0) as u8;
                out.put_pixel(x as u32, y as u32, Rgba([v, v, v, 255]));
            }
        }
        self.set_active(out);
        self.status = "Detecção de bordas (Sobel).".to_string();
    }

    fn emboss(&mut self) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let lum = |x: i32, y: i32| {
            let p = Self::sample_clamp(&src, x, y);
            (p[0] as f32 + p[1] as f32 + p[2] as f32) / 3.0
        };
        let mut out = src.clone();
        for y in 0..h {
            for x in 0..w {
                let v = (128.0 + (-2.0 * lum(x - 1, y - 1) - lum(x - 1, y) - lum(x, y - 1)
                    + lum(x, y + 1) + lum(x + 1, y) + 2.0 * lum(x + 1, y + 1)) / 2.0)
                    .clamp(0.0, 255.0) as u8;
                out.put_pixel(x as u32, y as u32, Rgba([v, v, v, 255]));
            }
        }
        self.set_active(out);
        self.status = "Relevo aplicado.".to_string();
    }

    fn hue_shift_rows(&mut self) {
        let mut img = self.active_clone();
        let h = img.height();
        for y in 0..h {
            let shift = ((y * 37) % 360) as f32 / 360.0;
            for x in 0..img.width() {
                let p = *img.get_pixel(x, y);
                let (hh, ss, ll) = rgb_to_hsl([p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0]);
                let rgb = hsl_to_rgb((hh + shift).rem_euclid(1.0), ss, ll);
                img.put_pixel(x, y, Rgba([(rgb[0] * 255.0) as u8, (rgb[1] * 255.0) as u8, (rgb[2] * 255.0) as u8, p[3]]));
            }
        }
        self.set_active(img);
        self.status = "Matiz embaralhado por linha (efeito ácido).".to_string();
    }

    fn acid_trip(&mut self) {
        let mut img = self.active_clone();
        for px in img.pixels_mut() {
            let (h, s, l) = rgb_to_hsl([px[0] as f32 / 255.0, px[1] as f32 / 255.0, px[2] as f32 / 255.0]);
            let rgb = hsl_to_rgb((h + 0.33).rem_euclid(1.0), (s * 1.6).min(1.0), l);
            px[0] = (rgb[0] * 255.0) as u8;
            px[1] = (rgb[1] * 255.0) as u8;
            px[2] = (rgb[2] * 255.0) as u8;
        }
        self.set_active(img);
        self.status = "Ácido. 🌈".to_string();
    }

    fn channel_swap(&mut self) {
        let mut img = self.active_clone();
        for px in img.pixels_mut() {
            let (r, g, b) = (px[0], px[1], px[2]);
            *px = Rgba([g, b, r, px[3]]);
        }
        self.set_active(img);
        self.status = "Canais trocados (R→G→B).".to_string();
    }

    fn halftone(&mut self, cell: i32) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let mut out = RgbaImage::new(src.width(), src.height());
        for p in out.pixels_mut() {
            *p = Rgba([255, 255, 255, 255]);
        }
        let c = cell.max(3);
        let mut cy = 0;
        while cy < h {
            let mut cx = 0;
            while cx < w {
                let mut sum = 0f32;
                let mut n = 0f32;
                for yy in cy..(cy + c).min(h) {
                    for xx in cx..(cx + c).min(w) {
                        let px = *src.get_pixel(xx as u32, yy as u32);
                        sum += (px[0] as f32 + px[1] as f32 + px[2] as f32) / 3.0;
                        n += 1.0;
                    }
                }
                let lum = sum / n.max(1.0) / 255.0;
                let r = ((1.0 - lum) * c as f32 / 2.0) as i32;
                let (ccx, ccy) = (cx + c / 2, cy + c / 2);
                for yy in (ccy - r)..=(ccy + r) {
                    for xx in (ccx - r)..=(ccx + r) {
                        if (xx - ccx) * (xx - ccx) + (yy - ccy) * (yy - ccy) <= r * r && xx >= 0 && yy >= 0 && xx < w && yy < h {
                            out.put_pixel(xx as u32, yy as u32, Rgba([0, 0, 0, 255]));
                        }
                    }
                }
                cx += c;
            }
            cy += c;
        }
        self.set_active(out);
        self.status = "Meio-tom (jornal) aplicado.".to_string();
    }

    fn datamosh(&mut self) {
        self.block_glitch(14);
        self.slice_glitch(35);
        self.pixelate(6);
        self.add_noise(20);
        self.status = "DATAMOSH. 📼💥".to_string();
    }

    fn glitch_bars(&mut self) {
        let mut img = self.active_clone();
        let h = img.height() as i32;
        let mut y = 0;
        while y < h {
            let bh = 3 + (self.next_rand() % 18) as i32;
            if self.next_rand() % 3 == 0 {
                for yy in y..(y + bh).min(h) {
                    for px in img.rows_mut().nth(yy as usize).unwrap() {
                        px[0] = 255 - px[0];
                        px[1] = 255 - px[1];
                        px[2] = 255 - px[2];
                    }
                }
            }
            y += bh + (self.next_rand() % 40) as i32;
        }
        self.set_active(img);
        self.rgb_shift(10);
        self.status = "Barras glitch aplicadas.".to_string();
    }

    fn shuffle_rows(&mut self) {
        let mut img = self.active_clone();
        let h = img.height() as usize;
        let mut order: Vec<usize> = (0..h).collect();
        for i in (1..h).rev() {
            let j = (self.next_rand() % (i as u64 + 1)) as usize;
            order.swap(i, j);
        }
        let src = img.clone();
        for (new_y, old_y) in order.iter().enumerate() {
            for x in 0..img.width() {
                img.put_pixel(x, new_y as u32, *src.get_pixel(x, *old_y as u32));
            }
        }
        self.set_active(img);
        self.status = "Linhas embaralhadas.".to_string();
    }

    fn radial_aberration(&mut self) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
        let max_r = (cx * cx + cy * cy).sqrt();
        let mut out = src.clone();
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = (x as f32 - cx, y as f32 - cy);
                let r = (dx * dx + dy * dy).sqrt() / max_r;
                let shift = (r * r * 24.0) as i32;
                let g = Self::sample_clamp(&src, x, y);
                let rr = if x - shift >= 0 { src.get_pixel((x - shift) as u32, y as u32)[0] } else { g[0] };
                let bb = if x + shift < w { src.get_pixel((x + shift) as u32, y as u32)[2] } else { g[2] };
                out.put_pixel(x as u32, y as u32, Rgba([rr, g[1], bb, g[3]]));
            }
        }
        self.set_active(out);
        self.status = "Aberração cromática radial.".to_string();
    }

    // ================= FONTE PIXEL 3x5 (p/ ferramenta Texto e ASCII) =================
    fn font_glyph(ch: char) -> [u8; 5] {
        match ch.to_ascii_uppercase() {
            'A' => [0b010, 0b101, 0b111, 0b101, 0b101],
            'B' => [0b110, 0b101, 0b110, 0b101, 0b110],
            'C' => [0b011, 0b100, 0b100, 0b100, 0b011],
            'D' => [0b110, 0b101, 0b101, 0b101, 0b110],
            'E' => [0b111, 0b100, 0b110, 0b100, 0b111],
            'F' => [0b111, 0b100, 0b110, 0b100, 0b100],
            'G' => [0b011, 0b100, 0b101, 0b101, 0b011],
            'H' => [0b101, 0b101, 0b111, 0b101, 0b101],
            'I' => [0b111, 0b010, 0b010, 0b010, 0b111],
            'J' => [0b001, 0b001, 0b001, 0b101, 0b010],
            'K' => [0b101, 0b101, 0b110, 0b101, 0b101],
            'L' => [0b100, 0b100, 0b100, 0b100, 0b111],
            'M' => [0b101, 0b111, 0b111, 0b101, 0b101],
            'N' => [0b101, 0b111, 0b101, 0b101, 0b101],
            'O' => [0b010, 0b101, 0b101, 0b101, 0b010],
            'P' => [0b110, 0b101, 0b110, 0b100, 0b100],
            'Q' => [0b010, 0b101, 0b101, 0b110, 0b011],
            'R' => [0b110, 0b101, 0b110, 0b101, 0b101],
            'S' => [0b011, 0b100, 0b010, 0b001, 0b110],
            'T' => [0b111, 0b010, 0b010, 0b010, 0b010],
            'U' => [0b101, 0b101, 0b101, 0b101, 0b111],
            'V' => [0b101, 0b101, 0b101, 0b101, 0b010],
            'W' => [0b101, 0b101, 0b111, 0b111, 0b101],
            'X' => [0b101, 0b101, 0b010, 0b101, 0b101],
            'Y' => [0b101, 0b101, 0b010, 0b010, 0b010],
            'Z' => [0b111, 0b001, 0b010, 0b100, 0b111],
            '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
            '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
            '2' => [0b110, 0b001, 0b010, 0b100, 0b111],
            '3' => [0b110, 0b001, 0b010, 0b001, 0b110],
            '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
            '5' => [0b111, 0b100, 0b110, 0b001, 0b110],
            '6' => [0b011, 0b100, 0b110, 0b101, 0b010],
            '7' => [0b111, 0b001, 0b010, 0b010, 0b010],
            '8' => [0b010, 0b101, 0b010, 0b101, 0b010],
            '9' => [0b010, 0b101, 0b011, 0b001, 0b110],
            '!' => [0b010, 0b010, 0b010, 0b000, 0b010],
            '?' => [0b110, 0b001, 0b010, 0b000, 0b010],
            '.' => [0b000, 0b000, 0b000, 0b000, 0b010],
            ',' => [0b000, 0b000, 0b000, 0b010, 0b100],
            '-' => [0b000, 0b000, 0b111, 0b000, 0b000],
            '+' => [0b000, 0b010, 0b111, 0b010, 0b000],
            ':' => [0b000, 0b010, 0b000, 0b010, 0b000],
            '/' => [0b001, 0b001, 0b010, 0b100, 0b100],
            '*' => [0b000, 0b101, 0b010, 0b101, 0b000],
            '#' => [0b101, 0b101, 0b111, 0b101, 0b101],
            '@' => [0b011, 0b101, 0b111, 0b100, 0b011],
            '%' => [0b101, 0b001, 0b010, 0b100, 0b101],
            _ => [0b000, 0b000, 0b000, 0b000, 0b000],
        }
    }

    fn draw_text_px(img: &mut RgbaImage, x0: i32, y0: i32, text: &str, scale: i32, color: Rgba<u8>) {
        let s = scale.max(1);
        let mut cx = x0;
        for ch in text.chars() {
            let g = Self::font_glyph(ch);
            for (ry, row) in g.iter().enumerate() {
                for bx in 0..3 {
                    if row & (1 << (2 - bx)) != 0 {
                        for dy in 0..s {
                            for dx in 0..s {
                                let (px, py) = (cx + bx * s + dx, y0 + ry as i32 * s + dy);
                                if px >= 0 && py >= 0 && (px as u32) < img.width() && (py as u32) < img.height() {
                                    img.put_pixel(px as u32, py as u32, color);
                                }
                            }
                        }
                    }
                }
            }
            cx += 4 * s;
        }
    }

    fn box_blur_img(src: &RgbaImage, r: i32) -> RgbaImage {
        let (w, h) = (src.width() as i32, src.height() as i32);
        let mut out = src.clone();
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0u32; 4];
                let mut n = 0u32;
                for dy in -r..=r {
                    for dx in -r..=r {
                        let p = Self::sample_clamp(src, x + dx, y + dy);
                        for i in 0..4 {
                            sum[i] += p[i] as u32;
                        }
                        n += 1;
                    }
                }
                out.put_pixel(
                    x as u32,
                    y as u32,
                    Rgba([(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8, (sum[3] / n) as u8]),
                );
            }
        }
        out
    }

    // ================= FILTROS CYBER / GLITCH (novos) =================
    fn glitch_displace(&mut self) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let mut out = src.clone();
        for y in 0..h {
            let shift = ((y as f32 * 0.11).sin() * 18.0 + self.next_rand() as f32 % 7.0 - 3.0) as i32;
            for x in 0..w {
                let sx = (x + shift).rem_euclid(w);
                out.put_pixel(x as u32, y as u32, *src.get_pixel(sx as u32, y as u32));
            }
        }
        self.set_active(out);
        self.status = "Deslocamento glitch aplicado.".to_string();
    }

    fn crt_effect(&mut self) {
        let mut img = self.active_clone();
        let (w, h) = (img.width() as i32, img.height() as i32);
        for y in 0..h {
            for x in 0..w {
                let p = img.get_pixel_mut(x as u32, y as u32);
                if y % 3 == 0 {
                    for i in 0..3 {
                        p[i] = (p[i] as f32 * 0.55) as u8;
                    }
                }
                let dx = (x - w / 2) as f32 / (w as f32 / 2.0);
                let dy = (y - h / 2) as f32 / (h as f32 / 2.0);
                let v = (dx * dx + dy * dy).sqrt();
                let dark = (1.0 - (v * v * 0.45)).max(0.0);
                for i in 0..3 {
                    p[i] = (p[i] as f32 * dark) as u8;
                }
            }
        }
        self.set_active(img);
        self.rgb_shift(3);
        self.status = "Efeito CRT (TV de tubo) aplicado.".to_string();
    }

    fn signal_corruption(&mut self) {
        self.block_glitch(12);
        self.slice_glitch(40);
        self.add_noise(35);
        self.rgb_shift(12);
        self.status = "Sinal corrompido. 📺".to_string();
    }

    fn digital_tear(&mut self) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let mut out = src.clone();
        let mut y = 0;
        while y < h {
            let bh = 4 + (self.next_rand() % 30) as i32;
            let shift = if self.next_rand() % 2 == 0 {
                (self.next_rand() % 120) as i32
            } else {
                -((self.next_rand() % 120) as i32)
            };
            for yy in y..(y + bh).min(h) {
                for x in 0..w {
                    let sx = (x + shift).rem_euclid(w);
                    out.put_pixel(x as u32, yy as u32, *src.get_pixel(sx as u32, yy as u32));
                }
            }
            y += bh + (self.next_rand() % 60) as i32;
        }
        self.set_active(out);
        self.status = "Rasgo digital aplicado.".to_string();
    }

    fn holographic(&mut self) {
        let mut img = self.active_clone();
        let (w, h) = (img.width() as i32, img.height() as i32);
        for y in 0..h {
            for x in 0..w {
                let hue = (x as f32 / w.max(1) as f32 + y as f32 / h.max(1) as f32 * 0.3).rem_euclid(1.0);
                let rgb = hsl_to_rgb(hue, 0.85, 0.6);
                let p = img.get_pixel_mut(x as u32, y as u32);
                for i in 0..3 {
                    p[i] = ((p[i] as f32 * 0.6 + rgb[i] * 255.0 * 0.4) as u8).min(255);
                }
                if y % 4 == 0 {
                    for i in 0..3 {
                        p[i] = (p[i] as f32 * 0.8) as u8;
                    }
                }
            }
        }
        self.set_active(img);
        self.status = "Distorção holográfica aplicada.".to_string();
    }

    fn compression_artifacts(&mut self) {
        self.pixelate(8);
        self.posterize_active(3);
        self.add_noise(12);
        self.status = "Artefatos de compressão aplicados.".to_string();
    }

    fn chromatic_aberration(&mut self) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
        let max_r = (cx * cx + cy * cy).sqrt();
        let mut out = src.clone();
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = (x as f32 - cx, y as f32 - cy);
                let r = (dx * dx + dy * dy).sqrt() / max_r;
                let shift = (r * 18.0) as i32;
                let g = Self::sample_clamp(&src, x, y);
                let rr = if x - shift >= 0 { src.get_pixel((x - shift) as u32, y as u32)[0] } else { g[0] };
                let bb = if x + shift < w { src.get_pixel((x + shift) as u32, y as u32)[2] } else { g[2] };
                out.put_pixel(x as u32, y as u32, Rgba([rr, g[1], bb, g[3]]));
            }
        }
        self.set_active(out);
        self.status = "Aberração cromática aplicada.".to_string();
    }

    // ================= TEXTURAS GRUNGE =================
    fn grunge_overlay(&mut self) {
        let mut img = self.active_clone();
        let (w, h) = (img.width() as i32, img.height() as i32);
        for _ in 0..(w * h / 400).max(20) {
            let (bx, by) = ((self.next_rand() % w as u64) as i32, (self.next_rand() % h as u64) as i32);
            let r = 4 + (self.next_rand() % 26) as i32;
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx * dx + dy * dy <= r * r && self.in_bounds(bx + dx, by + dy) {
                        let p = img.get_pixel_mut((bx + dx) as u32, (by + dy) as u32);
                        for i in 0..3 {
                            p[i] = (p[i] as f32 * 0.55) as u8;
                        }
                    }
                }
            }
        }
        self.set_active(img);
        self.scratches();
        self.status = "Overlay grunge aplicado.".to_string();
    }

    fn concrete_texture(&mut self) {
        let mut img = self.active_clone();
        let (w, h) = (img.width() as i32, img.height() as i32);
        for y in 0..h {
            for x in 0..w {
                let n = (self.next_rand() % 40) as i32 - 20;
                let p = img.get_pixel_mut(x as u32, y as u32);
                let g = ((p[0] as i32 + p[1] as i32 + p[2] as i32) / 3).clamp(0, 255) as u8;
                *p = Rgba([g.saturating_add_signed(n as i8), g.saturating_add_signed(n as i8), g.saturating_add_signed(n as i8), p[3]]);
            }
        }
        self.set_active(img);
        self.scratches();
        self.status = "Textura de concreto aplicada.".to_string();
    }

    fn dirty_paper(&mut self) {
        let mut img = self.active_clone();
        let (w, h) = (img.width() as i32, img.height() as i32);
        for y in 0..h {
            for x in 0..w {
                let p = img.get_pixel_mut(x as u32, y as u32);
                let warm = [235u8, 220, 185];
                for i in 0..3 {
                    p[i] = ((p[i] as f32 * 0.75 + warm[i] as f32 * 0.25) as u8).min(255);
                }
            }
        }
        self.set_active(img);
        self.grunge_overlay();
        self.status = "Papel sujo aplicado.".to_string();
    }

    fn scratches(&mut self) {
        let mut img = self.active_clone();
        let (w, h) = (img.width() as i32, img.height() as i32);
        for _ in 0..(w / 8).max(6) {
            let (mut x, mut y) = ((self.next_rand() % w as u64) as i32, (self.next_rand() % h as u64) as i32);
            let len = 20 + (self.next_rand() % 120) as i32;
            let light = self.next_rand() % 2 == 0;
            let (dx, dy) = if self.next_rand() % 2 == 0 { (1, 0) } else { (0, 1) };
            for _ in 0..len {
                if self.in_bounds(x, y) {
                    let c = if light { 235 } else { 20 };
                    img.put_pixel(x as u32, y as u32, Rgba([c, c, c, 255]));
                }
                x += dx + (self.next_rand() % 3) as i32 - 1;
                y += dy + (self.next_rand() % 3) as i32 - 1;
            }
        }
        self.set_active(img);
        self.status = "Arranhões aplicados.".to_string();
    }

    fn dust_debris(&mut self) {
        let mut img = self.active_clone();
        let (w, h) = (img.width() as i32, img.height() as i32);
        for _ in 0..(w * h / 150).max(30) {
            let (x, y) = ((self.next_rand() % w as u64) as i32, (self.next_rand() % h as u64) as i32);
            let c = if self.next_rand() % 2 == 0 { 255 } else { 0 };
            let r = 1 + (self.next_rand() % 2) as i32;
            for dy in 0..r {
                for dx in 0..r {
                    if self.in_bounds(x + dx, y + dy) {
                        img.put_pixel((x + dx) as u32, (y + dy) as u32, Rgba([c, c, c, 255]));
                    }
                }
            }
        }
        self.set_active(img);
        self.status = "Poeira e detritos aplicados.".to_string();
    }

    fn rust_texture(&mut self) {
        let mut img = self.active_clone();
        let (w, h) = (img.width() as i32, img.height() as i32);
        for _ in 0..(w * h / 300).max(20) {
            let (bx, by) = ((self.next_rand() % w as u64) as i32, (self.next_rand() % h as u64) as i32);
            let r = 3 + (self.next_rand() % 18) as i32;
            let tint = [(120u8, 50, 10), (160, 70, 20), (90, 40, 15)][(self.next_rand() % 3) as usize];
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx * dx + dy * dy <= r * r && self.in_bounds(bx + dx, by + dy) {
                        let p = img.get_pixel_mut((bx + dx) as u32, (by + dy) as u32);
                        for i in 0..3 {
                            let t = [tint.0, tint.1, tint.2][i];
                            p[i] = ((p[i] as f32 * 0.5 + t as f32 * 0.5) as u8).min(255);
                        }
                    }
                }
            }
        }
        self.set_active(img);
        self.status = "Ferrugem aplicada.".to_string();
    }

    fn film_grain(&mut self) {
        let mut img = self.active_clone();
        for px in img.pixels_mut() {
            let n = (self.next_rand() % 24) as i32 - 12;
            for i in 0..3 {
                px[i] = (px[i] as i32 + n).clamp(0, 255) as u8;
            }
        }
        self.set_active(img);
        self.status = "Grão de filme aplicado.".to_string();
    }

    fn xerox_effect(&mut self) {
        let src = Self::box_blur_img(&self.active_clone(), 1);
        let mut img = src;
        for px in img.pixels_mut() {
            let lum = (px[0] as f32 + px[1] as f32 + px[2] as f32) / 3.0;
            let v = if lum > 128.0 { 255 } else { 0 };
            let n = (self.next_rand() % 30) as i32 - 15;
            let c = (v as i32 + n).clamp(0, 255) as u8;
            *px = Rgba([c, c, c, px[3]]);
        }
        self.set_active(img);
        self.status = "Efeito xerox aplicado.".to_string();
    }

    fn photocopy(&mut self) {
        self.threshold_effect(140);
        self.dust_debris();
        self.status = "Fotocópia aplicada.".to_string();
    }

    fn ink_bleed(&mut self) {
        let src = Self::box_blur_img(&self.active_clone(), 1);
        let mut img = src;
        for px in img.pixels_mut() {
            for i in 0..3 {
                px[i] = (px[i] as f32 * 0.85) as u8;
            }
        }
        self.set_active(img);
        self.status = "Tinta borrada aplicada.".to_string();
    }

    fn distressed_edges(&mut self) {
        let mut img = self.active_clone();
        let (w, h) = (img.width() as i32, img.height() as i32);
        for y in 0..h {
            for x in 0..w {
                let edge = x.min(w - 1 - x).min(y).min(h - 1 - y);
                if edge < 24 && (self.next_rand() % (edge as u64 + 2)) == 0 {
                    img.put_pixel(x as u32, y as u32, Rgba([255, 255, 255, 255]));
                }
            }
        }
        self.set_active(img);
        self.status = "Bordas desgastadas aplicadas.".to_string();
    }

    fn vintage_print(&mut self) {
        // Sépia + meio-tom + grão
        let mut img = self.active_clone();
        for px in img.pixels_mut() {
            let lum = (px[0] as f32 * 0.3 + px[1] as f32 * 0.59 + px[2] as f32 * 0.11) / 255.0;
            px[0] = (lum * 210.0) as u8;
            px[1] = (lum * 180.0) as u8;
            px[2] = (lum * 140.0) as u8;
        }
        self.set_active(img);
        self.halftone(8);
        self.film_grain();
        self.status = "Impressão vintage aplicada.".to_string();
    }

    fn paper_burn(&mut self) {
        let mut img = self.active_clone();
        let (w, h) = (img.width() as i32, img.height() as i32);
        for y in 0..h {
            for x in 0..w {
                let dx = (x - w / 2) as f32 / (w as f32 / 2.0);
                let dy = (y - h / 2) as f32 / (h as f32 / 2.0);
                let v = (dx * dx + dy * dy).sqrt();
                if v > 0.75 {
                    let t = ((v - 0.75) / 0.65).min(1.0);
                    let p = img.get_pixel_mut(x as u32, y as u32);
                    for i in 0..3 {
                        let burnt = [60u8, 30, 10][i];
                        p[i] = ((p[i] as f32 * (1.0 - t) + burnt as f32 * t) as u8).min(255);
                    }
                }
            }
        }
        self.set_active(img);
        self.status = "Papel queimado aplicado.".to_string();
    }

    // ================= DISTORCER — EXPERIMENTAL =================
    fn warp(&mut self) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let mut out = src.clone();
        for y in 0..h {
            for x in 0..w {
                let sx = x + ((y as f32 * 0.03).sin() * 24.0 + (x as f32 * 0.01).cos() * 10.0) as i32;
                let sy = y + ((x as f32 * 0.03).cos() * 24.0 + (y as f32 * 0.01).sin() * 10.0) as i32;
                out.put_pixel(x as u32, y as u32, Self::sample_clamp(&src, sx, sy));
            }
        }
        self.set_active(out);
        self.status = "Warp aplicado.".to_string();
    }

    fn liquify(&mut self) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
        let mut out = src.clone();
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = (x as f32 - cx, y as f32 - cy);
                let r = (dx * dx + dy * dy).sqrt();
                let pull = 1.0 + 0.35 * (-r / (w as f32 * 0.4)).exp();
                let sx = cx + dx * pull;
                let sy = cy + dy * pull;
                out.put_pixel(x as u32, y as u32, Self::sample_clamp(&src, sx as i32, sy as i32));
            }
        }
        self.set_active(out);
        self.status = "Liquify aplicado.".to_string();
    }

    fn fragment(&mut self) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let tile = 16;
        let mut tiles = Vec::new();
        let mut ty = 0;
        while ty < h {
            let mut tx = 0;
            while tx < w {
                tiles.push((tx, ty));
                tx += tile;
            }
            ty += tile;
        }
        let mut order: Vec<usize> = (0..tiles.len()).collect();
        for i in (1..order.len()).rev() {
            let j = (self.next_rand() % (i as u64 + 1)) as usize;
            order.swap(i, j);
        }
        let mut out = RgbaImage::new(src.width(), src.height());
        for (dst_i, src_i) in order.iter().enumerate() {
            let (dx, dy) = tiles[dst_i];
            let (sx, sy) = tiles[*src_i];
            for yy in 0..tile {
                for xx in 0..tile {
                    if dx + xx < w && dy + yy < h && sx + xx < w && sy + yy < h {
                        out.put_pixel((dx + xx) as u32, (dy + yy) as u32, *src.get_pixel((sx + xx) as u32, (sy + yy) as u32));
                    }
                }
            }
        }
        self.set_active(out);
        self.status = "Fragmentado.".to_string();
    }

    fn shatter(&mut self) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let (cx, cy) = (w / 2, h / 2);
        let mut out = src.clone();
        let shards = 12;
        for y in 0..h {
            for x in 0..w {
                let ang = ((y - cy) as f32).atan2((x - cx) as f32);
                let sector = ((ang + std::f32::consts::PI) / (2.0 * std::f32::consts::PI) * shards as f32) as i32;
                let shift = ((sector * 37) % 25) - 12;
                let r = (((x - cx).pow(2) + (y - cy).pow(2)) as f32).sqrt();
                let sx = x + (shift as f32 * r / (w as f32 * 0.5)) as i32;
                let sy = y + (shift as f32 * r / (h as f32 * 0.5)) as i32;
                out.put_pixel(x as u32, y as u32, Self::sample_clamp(&src, sx, sy));
            }
        }
        self.set_active(out);
        self.status = "Estilhaçado.".to_string();
    }

    fn stretch(&mut self) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let mut out = src.clone();
        for y in 0..h {
            for x in 0..w {
                let sx = (x as f32 * 0.75) as i32;
                out.put_pixel(x as u32, y as u32, Self::sample_clamp(&src, sx, y));
            }
        }
        self.set_active(out);
        self.status = "Esticado horizontalmente.".to_string();
    }

    fn perspective_glitch(&mut self) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let mut out = src.clone();
        for y in 0..h {
            let skew = ((y as f32 / h as f32) * 60.0) as i32 - 30;
            let slice_shift = if (y / 24) % 2 == 0 { 14 } else { -14 };
            for x in 0..w {
                let sx = (x + skew + slice_shift).rem_euclid(w);
                out.put_pixel(x as u32, y as u32, *src.get_pixel(sx as u32, y as u32));
            }
        }
        self.set_active(out);
        self.status = "Perspectiva glitch aplicada.".to_string();
    }

    fn databending(&mut self) {
        let mut img = self.active_clone();
        let (w, h) = (img.width() as i32, img.height() as i32);
        for _ in 0..(w * h / 200).max(20) {
            let (x, y) = ((self.next_rand() % w as u64) as i32, (self.next_rand() % h as u64) as i32);
            let p = img.get_pixel_mut(x as u32, y as u32);
            let ch = (self.next_rand() % 3) as usize;
            p[ch] ^= 0b1000_0000 | (self.next_rand() % 64) as u8;
        }
        self.set_active(img);
        self.block_glitch(8);
        self.status = "Databending aplicado.".to_string();
    }

    // ================= IMAGEM — cor e estética =================
    fn duotone(&mut self) {
        let (c0, c1) = (rgba(self.bg), rgba(self.fg));
        let mut img = self.active_clone();
        for px in img.pixels_mut() {
            let lum = (px[0] as f32 * 0.3 + px[1] as f32 * 0.59 + px[2] as f32 * 0.11) / 255.0;
            for i in 0..3 {
                px[i] = (c0[i] as f32 * (1.0 - lum) + c1[i] as f32 * lum) as u8;
            }
        }
        self.set_active(img);
        self.status = "Duotone aplicado (cor 2 → cor 1).".to_string();
    }

    fn tritone(&mut self) {
        let (c0, c1, c2) = (rgba(self.bg), Rgba([196, 74, 255, 255]), rgba(self.fg));
        let mut img = self.active_clone();
        for px in img.pixels_mut() {
            let lum = (px[0] as f32 * 0.3 + px[1] as f32 * 0.59 + px[2] as f32 * 0.11) / 255.0;
            let (a, b, t) = if lum < 0.5 {
                (c0, c1, lum * 2.0)
            } else {
                (c1, c2, (lum - 0.5) * 2.0)
            };
            for i in 0..3 {
                px[i] = (a[i] as f32 * (1.0 - t) + b[i] as f32 * t) as u8;
            }
        }
        self.set_active(img);
        self.status = "Tritone aplicado.".to_string();
    }

    fn threshold_effect(&mut self, level: u8) {
        let mut img = self.active_clone();
        for px in img.pixels_mut() {
            let lum = (px[0] as f32 + px[1] as f32 + px[2] as f32) / 3.0;
            let v = if lum > level as f32 { 255 } else { 0 };
            *px = Rgba([v, v, v, px[3]]);
        }
        self.set_active(img);
        self.status = format!("Limiar ({}).", level);
    }

    fn color_quantize(&mut self, levels: i32) {
        let mut img = self.active_clone();
        let step = 255.0 / (levels as f32 - 1.0).max(1.0);
        for px in img.pixels_mut() {
            for i in 0..3 {
                px[i] = ((px[i] as f32 / step).round() * step).clamp(0.0, 255.0) as u8;
            }
        }
        self.set_active(img);
        self.status = format!("Quantização de cores ({} níveis).", levels);
    }

    fn gradient_map(&mut self) {
        let (c0, c1) = (rgba(self.bg), rgba(self.fg));
        let mut img = self.active_clone();
        for px in img.pixels_mut() {
            let lum = (px[0] as f32 * 0.3 + px[1] as f32 * 0.59 + px[2] as f32 * 0.11) / 255.0;
            for i in 0..3 {
                px[i] = (c0[i] as f32 * (1.0 - lum) + c1[i] as f32 * lum) as u8;
            }
        }
        self.set_active(img);
        self.status = "Mapa de degradê aplicado (cor 2 → cor 1).".to_string();
    }

    fn rgb_channels(&mut self, channel: usize) {
        let mut img = self.active_clone();
        for px in img.pixels_mut() {
            for i in 0..3 {
                if i != channel {
                    px[i] = 0;
                }
            }
        }
        self.set_active(img);
        self.status = format!("Só o canal {}.", ["R", "G", "B"][channel]);
    }

    fn palette_reduction(&mut self) {
        let pal = xp_palette();
        let mut img = self.active_clone();
        for px in img.pixels_mut() {
            let mut best = pal[0];
            let mut best_d = u32::MAX;
            for c in &pal {
                let d = (px[0] as i32 - c.r() as i32).pow(2)
                    + (px[1] as i32 - c.g() as i32).pow(2)
                    + (px[2] as i32 - c.b() as i32).pow(2);
                if (d as u32) < best_d {
                    best_d = d as u32;
                    best = *c;
                }
            }
            *px = Rgba([best.r(), best.g(), best.b(), px[3]]);
        }
        self.set_active(img);
        self.status = "Paleta reduzida (28 cores).".to_string();
    }

    fn color_indexing(&mut self) {
        // Tons de verde Game Boy (indexação de cor clássica)
        let tones = [15u8, 56, 120, 155];
        let mut img = self.active_clone();
        for px in img.pixels_mut() {
            let lum = ((px[0] as f32 + px[1] as f32 + px[2] as f32) / 3.0 / 255.0 * 3.0).round() as usize;
            let t = tones[lum.min(3)];
            *px = Rgba([t, (t as f32 * 1.4).min(255.0) as u8, t / 2, px[3]]);
        }
        self.set_active(img);
        self.status = "Indexação de cor (Game Boy).".to_string();
    }

    fn ascii_effect(&mut self) {
        let src = self.active_clone();
        let (w, h) = (src.width() as i32, src.height() as i32);
        let ramp = " .:-=+*#%@";
        let cw = 8;
        let chh = 10;
        let mut out = RgbaImage::new(src.width(), src.height());
        for p in out.pixels_mut() {
            *p = Rgba([0, 0, 0, 255]);
        }
        let mut cy = 0;
        while cy < h {
            let mut cx = 0;
            while cx < w {
                let mut sum = 0f32;
                let mut n = 0f32;
                for yy in cy..(cy + chh).min(h) {
                    for xx in cx..(cx + cw).min(w) {
                        let px = *src.get_pixel(xx as u32, yy as u32);
                        sum += (px[0] as f32 + px[1] as f32 + px[2] as f32) / 3.0;
                        n += 1.0;
                    }
                }
                let lum = sum / n.max(1.0) / 255.0;
                let idx = (lum * (ramp.len() - 1) as f32).round() as usize;
                let ch = ramp.chars().nth(idx).unwrap_or(' ');
                if ch != ' ' {
                    let col = Rgba([53, 221, 235, 255]);
                    Self::draw_text_px(&mut out, cx, cy, &ch.to_string(), 2, col);
                }
                cx += cw;
            }
            cy += chh;
        }
        self.set_active(out);
        self.status = "Texto ASCII aplicado.".to_string();
    }

    // ================= CAMADA — operações grunge/glitch =================
    fn add_pattern_layer(&mut self, name: &str, fill: impl Fn(i32, i32, i32, i32, u64) -> Rgba<u8>) {
        let (w, h) = (self.canvas.width() as i32, self.canvas.height() as i32);
        let mut img = RgbaImage::new(w as u32, h as u32);
        for y in 0..h {
            for x in 0..w {
                img.put_pixel(x as u32, y as u32, fill(x, y, w, h, self.rng.wrapping_add((x as u64) * 31 + (y as u64) * 57)));
            }
        }
        self.push_undo();
        self.layers.push(Layer {
            name: name.to_string(),
            image: img,
            visible: true,
            opacity: 0.5,
            fill: 1.0,
            blend: BlendMode::Normal,
            offset: (0, 0),
            locked: false,
        });
        self.active_layer = self.layers.len() - 1;
        self.texture_dirty = true;
        self.status = format!("Camada {} criada.", name);
    }

    fn glitch_layer(&mut self) {
        self.duplicate_layer();
        self.layers[self.active_layer].name = "Glitch".to_string();
        self.random_glitch();
        self.status = "Camada Glitch criada.".to_string();
    }

    fn texture_layer(&mut self) {
        self.add_pattern_layer("Textura", |_x, _y, _w, _h, seed| {
            let n = ((seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407) >> 33) % 120) as u8;
            let v = 100u8.saturating_add(n);
            Rgba([v, v, v, 255])
        });
    }

    fn noise_layer(&mut self) {
        self.add_pattern_layer("Ruído", |_x, _y, _w, _h, seed| {
            let n = ((seed.wrapping_mul(2862933555777941757) >> 40) % 256) as u8;
            Rgba([n, n, n, 255])
        });
        self.layers[self.active_layer].opacity = 0.35;
    }

    fn displacement_layer(&mut self) {
        self.add_pattern_layer("Deslocamento", |x, _y, w, _h, _seed| {
            let t = (x as f32 / w.max(1) as f32 * 255.0) as u8;
            Rgba([t, t, t, 255])
        });
        self.layers[self.active_layer].blend = BlendMode::Overlay;
    }

    fn scanline_layer(&mut self) {
        self.add_pattern_layer("Scanlines", |_x, y, _w, _h, _seed| {
            if y % 3 == 0 {
                Rgba([0, 0, 0, 255])
            } else {
                Rgba([0, 0, 0, 0])
            }
        });
    }

    fn layer_corruption(&mut self) {
        self.push_undo();
        let mut img = self.active_clone();
        let (w, h) = (img.width() as i32, img.height() as i32);
        for _ in 0..(w * h / 500).max(10) {
            let (x, y) = ((self.next_rand() % w as u64) as i32, (self.next_rand() % h as u64) as i32);
            let p = img.get_pixel_mut(x as u32, y as u32);
            p[0] = 255 - p[0];
            p[1] = 255 - p[1];
            p[2] = 255 - p[2];
        }
        self.set_active(img);
        self.block_glitch(6);
        self.status = "Camada corrompida.".to_string();
    }

    fn merge_glitch(&mut self) {
        self.flatten_layers();
        self.random_glitch();
        self.status = "Camadas mescladas com glitch.".to_string();
    }

    fn adjustment_layer(&mut self) {
        let (w, h) = (self.canvas.width() as i32, self.canvas.height() as i32);
        let c = rgba(self.fg);
        let mut img = RgbaImage::new(w as u32, h as u32);
        for p in img.pixels_mut() {
            *p = c;
        }
        self.push_undo();
        self.layers.push(Layer {
            name: "Ajuste".to_string(),
            image: img,
            visible: true,
            opacity: 0.25,
            fill: 1.0,
            blend: BlendMode::Overlay,
            offset: (0, 0),
            locked: false,
        });
        self.active_layer = self.layers.len() - 1;
        self.texture_dirty = true;
        self.status = "Camada de ajuste criada (cor 1, Sobrepor, 25%).".to_string();
    }

    // ================= AJUSTES — matemática por pixel =================
    fn apply_adjustment_pixel(px: [f32; 3], adj: Adjustment, p: [f32; 4], ca: [f32; 3], cb: [f32; 3]) -> [f32; 3] {
        let clamp = |v: f32| v.clamp(0.0, 1.0);
        match adj {
            Adjustment::BrightnessContrast => {
                let b = p[0] / 100.0;
                let c = p[1] / 100.0;
                let f = (1.0 + c) / (1.0 - c).max(0.01);
                [clamp((px[0] - 0.5) * f + 0.5 + b), clamp((px[1] - 0.5) * f + 0.5 + b), clamp((px[2] - 0.5) * f + 0.5 + b)]
            }
            Adjustment::Levels => {
                let (black, gamma, white) = (p[0] / 255.0, p[1].max(0.05), p[2] / 255.0);
                px.map(|v| {
                    let t = ((v - black) / (white - black).max(0.01)).clamp(0.0, 1.0);
                    t.powf(1.0 / gamma)
                })
            }
            Adjustment::Curves => {
                let (gamma, s) = (p[0].max(0.05), p[1] / 100.0);
                px.map(|v| {
                    let g = v.powf(1.0 / gamma);
                    clamp(g + s * (g * (1.0 - g) * (g - 0.5)) * 4.0)
                })
            }
            Adjustment::Exposure => {
                let e = 2f32.powf(p[0]);
                px.map(|v| clamp(v * e + p[1] / 100.0))
            }
            Adjustment::Vibrance => {
                let (vib, sat) = (p[0] / 100.0, p[1] / 100.0);
                let max = px[0].max(px[1]).max(px[2]);
                let min = px[0].min(px[1]).min(px[2]);
                let sat_px = if max > 0.0 { (max - min) / max } else { 0.0 };
                let boost = vib * (1.0 - sat_px) + sat;
                let avg = (px[0] + px[1] + px[2]) / 3.0;
                px.map(|v| clamp(avg + (v - avg) * (1.0 + boost)))
            }
            Adjustment::HueSaturation => {
                let (h, s, l) = rgb_to_hsl(px);
                hsl_to_rgb(
                    (h + p[0] / 360.0).rem_euclid(1.0),
                    (s * (1.0 + p[1] / 100.0)).clamp(0.0, 1.0),
                    (l + p[2] / 100.0).clamp(0.0, 1.0),
                )
            }
            Adjustment::ColorBalance => {
                [clamp(px[0] + p[0] / 100.0), clamp(px[1] + p[1] / 100.0), clamp(px[2] + p[2] / 100.0)]
            }
            Adjustment::BlackWhite => {
                let w = [p[0] / 100.0, p[1] / 100.0, p[2] / 100.0];
                let g = (px[0] * w[0] + px[1] * w[1] + px[2] * w[2]).clamp(0.0, 1.0);
                [g, g, g]
            }
            Adjustment::PhotoFilter => {
                let d = p[0] / 100.0;
                [clamp(px[0] * (1.0 - d) + ca[0] * d), clamp(px[1] * (1.0 - d) + ca[1] * d), clamp(px[2] * (1.0 - d) + ca[2] * d)]
            }
            Adjustment::ChannelMixer => {
                let out = (p[0] as usize).min(2);
                let mix = [p[1] / 100.0, p[2] / 100.0, p[3] / 100.0];
                let v = clamp(px[0] * mix[0] + px[1] * mix[1] + px[2] * mix[2]);
                let mut o = px;
                o[out] = v;
                o
            }
            Adjustment::ColorLookup => match p[0] as i32 {
                1 => {
                    let lum = px[0] * 0.3 + px[1] * 0.59 + px[2] * 0.11;
                    [clamp(lum * 1.1), clamp(lum * 0.85), clamp(lum * 0.6)]
                }
                2 => [clamp(px[0] * 0.9), clamp(px[1] * 0.95), clamp(px[2] * 1.1)],
                3 => [clamp(px[0] * 1.1), clamp(px[1] * 0.95), clamp(px[2] * 0.9)],
                _ => [clamp(px[0] * 0.9), clamp(px[1] * 0.9), clamp(px[2] * 1.15)],
            },
            Adjustment::Posterize => {
                let levels = p[0].max(2.0);
                let step = 1.0 / (levels - 1.0);
                px.map(|v| (v / step).round() * step)
            }
            Adjustment::Threshold => {
                let t = p[0] / 255.0;
                let lum = (px[0] + px[1] + px[2]) / 3.0;
                let v = if lum > t { 1.0 } else { 0.0 };
                [v, v, v]
            }
            Adjustment::GradientMap => {
                let lum = px[0] * 0.3 + px[1] * 0.59 + px[2] * 0.11;
                [ca[0] * (1.0 - lum) + cb[0] * lum, ca[1] * (1.0 - lum) + cb[1] * lum, ca[2] * (1.0 - lum) + cb[2] * lum]
            }
            Adjustment::SelectiveColor => {
                let (h, _s, _l) = rgb_to_hsl(px);
                let fam = (h * 6.0) as i32 % 6;
                if fam == p[0] as i32 {
                    [clamp(px[0] - p[1] / 100.0), clamp(px[1] - p[2] / 100.0), clamp(px[2] - p[3] / 100.0)]
                } else {
                    px
                }
            }
            Adjustment::ShadowsHighlights => {
                let lum = (px[0] + px[1] + px[2]) / 3.0;
                let sh = p[0] / 100.0 * (1.0 - lum) * 0.5;
                let hi = p[1] / 100.0 * lum * 0.3;
                px.map(|v| clamp(v + sh - hi))
            }
            Adjustment::HdrTonize => {
                let strength = p[0] / 100.0;
                let avg = (px[0] + px[1] + px[2]) / 3.0;
                px.map(|v| {
                    let t = 0.5 + (v - 0.5) * (1.0 - strength * 0.5);
                    clamp(avg + (t - avg) * (1.0 + strength * 0.5))
                })
            }
            Adjustment::ReplaceColor => {
                let dist = ((px[0] - ca[0]).powi(2) + (px[1] - ca[1]).powi(2) + (px[2] - ca[2]).powi(2)).sqrt();
                let tol = p[0] / 100.0 * 1.732;
                if dist < tol { cb } else { px }
            }
            _ => px,
        }
    }

    fn apply_adjustment(&mut self, adj: Adjustment, params: [f32; 4], ca: Color32, cb: Color32) {
        let caf = [ca.r() as f32 / 255.0, ca.g() as f32 / 255.0, ca.b() as f32 / 255.0];
        let cbf = [cb.r() as f32 / 255.0, cb.g() as f32 / 255.0, cb.b() as f32 / 255.0];
        match adj {
            Adjustment::Equalize => {
                // Equalização de histograma por canal
                let src = self.active_clone();
                let mut hist = [[0u32; 256]; 3];
                for px in src.pixels() {
                    for i in 0..3 {
                        hist[i][px[i] as usize] += 1;
                    }
                }
                let total = (src.width() * src.height()) as f32;
                let mut lut = [[0u8; 256]; 3];
                for i in 0..3 {
                    let mut cum = 0u32;
                    for v in 0..256 {
                        cum += hist[i][v];
                        lut[i][v] = ((cum as f32 / total) * 255.0).round() as u8;
                    }
                }
                let mut img = src;
                for px in img.pixels_mut() {
                    for i in 0..3 {
                        px[i] = lut[i][px[i] as usize];
                    }
                }
                self.set_active(img);
            }
            Adjustment::MatchColor => {
                // Casa a média/desvio da camada ativa com a camada de baixo
                if self.active_layer == 0 {
                    self.status = "Não há camada abaixo para corresponder.".to_string();
                    return;
                }
                let src = self.active_clone();
                let dst = self.layers[self.active_layer - 1].image.clone();
                let stats = |img: &RgbaImage| -> ([f32; 3], [f32; 3]) {
                    let n = (img.width() * img.height()) as f32;
                    let mut mean = [0f32; 3];
                    for px in img.pixels() {
                        for i in 0..3 {
                            mean[i] += px[i] as f32 / n;
                        }
                    }
                    let mut var = [0f32; 3];
                    for px in img.pixels() {
                        for i in 0..3 {
                            var[i] += (px[i] as f32 - mean[i]).powi(2) / n;
                        }
                    }
                    (mean, [var[0].sqrt().max(1.0), var[1].sqrt().max(1.0), var[2].sqrt().max(1.0)])
                };
                let (ms, ss) = stats(&src);
                let (md, sd) = stats(&dst);
                let mut img = src;
                for px in img.pixels_mut() {
                    for i in 0..3 {
                        px[i] = (((px[i] as f32 - ms[i]) * (sd[i] / ss[i]) + md[i]).round() as u8).min(255);
                    }
                }
                self.set_active(img);
            }
            Adjustment::Invert => {
                let mut img = self.active_clone();
                for px in img.pixels_mut() {
                    for i in 0..3 {
                        px[i] = 255 - px[i];
                    }
                }
                self.set_active(img);
            }
            Adjustment::Desaturate => {
                let mut img = self.active_clone();
                for px in img.pixels_mut() {
                    let g = (px[0] as f32 * 0.3 + px[1] as f32 * 0.59 + px[2] as f32 * 0.11) as u8;
                    px[0] = g;
                    px[1] = g;
                    px[2] = g;
                }
                self.set_active(img);
            }
            _ => {
                let mut img = self.active_clone();
                for px in img.pixels_mut() {
                    let f = [px[0] as f32 / 255.0, px[1] as f32 / 255.0, px[2] as f32 / 255.0];
                    let out = Self::apply_adjustment_pixel(f, adj, params, caf, cbf);
                    px[0] = (out[0] * 255.0) as u8;
                    px[1] = (out[1] * 255.0) as u8;
                    px[2] = (out[2] * 255.0) as u8;
                }
                self.set_active(img);
            }
        }
        self.texture_dirty = true;
    }

    fn open_adjustment(&mut self, adj: Adjustment, params: [f32; 4]) {
        self.adjust_dialog = Some(adj);
        self.adjust_params = params;
        self.adjust_live = None;
        self.status = format!("Ajuste: {} — mexa nos sliders e veja a prévia.", adj.name());
    }

    fn apply_adjustment_dialog(&mut self) {
        if let Some(adj) = self.adjust_dialog {
            self.push_undo();
            let (params, ca, cb) = (self.adjust_params, self.adjust_color_a, self.adjust_color_b);
            self.apply_adjustment(adj, params, ca, cb);
            self.adjust_dialog = None;
            self.adjust_live = None;
            self.texture_dirty = true;
            self.status = format!("Ajuste aplicado: {}.", adj.name());
        }
    }

    // ================= NOVAS FERRAMENTAS =================
    fn shift_active_layer(&mut self, dx: i32, dy: i32) {
        if (dx == 0 && dy == 0) || self.layers.is_empty() {
            return;
        }
        let idx = self.active_layer.min(self.layers.len() - 1);
        if self.layers[idx].locked {
            self.status = "Camada trancada — destrave para mover.".to_string();
            return;
        }
        // Mover a camada muda só o OFFSET — os pixels não são recortados
        // nem reescritos. A imagem cresce nas bordas p/ continuar cobrindo
        // a tela, então arrastar pra fora e voltar traz tudo de volta.
        let (cw, ch) = (self.canvas.width() as i32, self.canvas.height() as i32);
        self.layers[idx].offset.0 += dx;
        self.layers[idx].offset.1 += dy;
        Self::grow_layer_to_cover(&mut self.layers[idx], cw, ch);
        self.texture_dirty = true;
    }

    fn grunge_stamp(&mut self, x: i32, y: i32) {
        let r = self.brush_size.max(3);
        let mut img = self.active_clone();
        let (x, y) = self.layer_coords(x, y);
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy <= r * r && Self::img_in_bounds(&img, x + dx, y + dy) {
                    let p = img.get_pixel_mut((x + dx) as u32, (y + dy) as u32);
                    for i in 0..3 {
                        p[i] = (p[i] as f32 * 0.6) as u8;
                    }
                }
            }
        }
        for _ in 0..r * 2 {
            let sx = x + (self.next_rand() % (r as u64 * 2 + 1)) as i32 - r;
            let sy = y + (self.next_rand() % (r as u64 * 2 + 1)) as i32 - r;
            if Self::img_in_bounds(&img, sx, sy) {
                img.put_pixel(sx as u32, sy as u32, Rgba([20, 20, 20, 255]));
            }
        }
        self.set_active(img);
        self.texture_dirty = true;
    }

    fn blur_at(&mut self, x: i32, y: i32) {
        let src = self.active_clone();
        let (x, y) = self.layer_coords(x, y);
        let r = self.brush_size.max(2);
        let mut img = src.clone();
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy > r * r {
                    continue;
                }
                let (px, py) = (x + dx, y + dy);
                if !Self::img_in_bounds(&img, px, py) {
                    continue;
                }
                let mut sum = [0u32; 3];
                let mut n = 0u32;
                for oy in -1..=1 {
                    for ox in -1..=1 {
                        let p = Self::sample_clamp(&src, px + ox, py + oy);
                        for i in 0..3 {
                            sum[i] += p[i] as u32;
                        }
                        n += 1;
                    }
                }
                img.put_pixel(px as u32, py as u32, Rgba([(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8, 255]));
            }
        }
        self.set_active(img);
        self.texture_dirty = true;
    }

    fn sharpen_at(&mut self, x: i32, y: i32) {
        let blurred = Self::box_blur_img(&self.active_clone(), 1);
        let src = self.active_clone();
        let (x, y) = self.layer_coords(x, y);
        let r = self.brush_size.max(2);
        let mut img = src.clone();
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy > r * r {
                    continue;
                }
                let (px, py) = (x + dx, y + dy);
                if !Self::img_in_bounds(&img, px, py) {
                    continue;
                }
                let o = *src.get_pixel(px as u32, py as u32);
                let b = *blurred.get_pixel(px as u32, py as u32);
                let mut out = [0u8; 3];
                for i in 0..3 {
                    out[i] = (o[i] as f32 + (o[i] as f32 - b[i] as f32) * 1.5).clamp(0.0, 255.0) as u8;
                }
                img.put_pixel(px as u32, py as u32, Rgba([out[0], out[1], out[2], o[3]]));
            }
        }
        self.set_active(img);
        self.texture_dirty = true;
    }

    fn smudge_at(&mut self, x: i32, y: i32) {
        let held = match self.smudge_color {
            Some(c) => c,
            None => {
                let c = self.active_pixel(x, y);
                self.smudge_color = Some(c);
                c
            }
        };
        let (x, y) = self.layer_coords(x, y);
        let r = self.brush_size.max(2);
        let mut img = self.active_clone();
        let mut new_held = held;
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy > r * r {
                    continue;
                }
                let (px, py) = (x + dx, y + dy);
                if !Self::img_in_bounds(&img, px, py) {
                    continue;
                }
                let d = *img.get_pixel(px as u32, py as u32);
                let m = [
                    (held[0] as f32 * 0.5 + d[0] as f32 * 0.5) as u8,
                    (held[1] as f32 * 0.5 + d[1] as f32 * 0.5) as u8,
                    (held[2] as f32 * 0.5 + d[2] as f32 * 0.5) as u8,
                    (held[3] as f32 * 0.5 + d[3] as f32 * 0.5) as u8,
                ];
                img.put_pixel(px as u32, py as u32, Rgba(m));
                new_held = Rgba(m);
            }
        }
        self.smudge_color = Some(new_held);
        self.set_active(img);
        self.texture_dirty = true;
    }

    fn dodge_at(&mut self, x: i32, y: i32) {
        let r = self.brush_size.max(2);
        let mut img = self.active_clone();
        let (x, y) = self.layer_coords(x, y);
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy > r * r {
                    continue;
                }
                let (px, py) = (x + dx, y + dy);
                if !Self::img_in_bounds(&img, px, py) {
                    continue;
                }
                let p = img.get_pixel_mut(px as u32, py as u32);
                for i in 0..3 {
                    p[i] = (p[i] as f32 + (255.0 - p[i] as f32) * 0.15) as u8;
                }
            }
        }
        self.set_active(img);
        self.texture_dirty = true;
    }

    fn burn_at(&mut self, x: i32, y: i32) {
        let r = self.brush_size.max(2);
        let mut img = self.active_clone();
        let (x, y) = self.layer_coords(x, y);
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy > r * r {
                    continue;
                }
                let (px, py) = (x + dx, y + dy);
                if !Self::img_in_bounds(&img, px, py) {
                    continue;
                }
                let p = img.get_pixel_mut(px as u32, py as u32);
                for i in 0..3 {
                    p[i] = (p[i] as f32 * 0.85) as u8;
                }
            }
        }
        self.set_active(img);
        self.texture_dirty = true;
    }

    /// Paradas do gradiente: as escolhidas no editor, ou cor 2 -> cor 1
    /// (ao vivo, segue as cores atuais).
    fn gradient_stops(&self) -> Vec<(f32, Rgba<u8>)> {
        match &self.gradient_stops {
            Some(stops) => stops.clone(),
            None => vec![(0.0, rgba(self.bg)), (1.0, rgba(self.fg))],
        }
    }

    /// Interpola uma cor nas paradas do gradiente (inclui o alfa).
    fn sample_gradient(stops: &[(f32, Rgba<u8>)], t: f32) -> Rgba<u8> {
        let t = t.clamp(0.0, 1.0);
        if stops.is_empty() {
            return Rgba([0, 0, 0, 255]);
        }
        if stops.len() == 1 {
            return stops[0].1;
        }
        for w in stops.windows(2) {
            let (t0, c0) = w[0];
            let (t1, c1) = w[1];
            if t >= t0 && t <= t1 {
                let f = if t1 > t0 { (t - t0) / (t1 - t0) } else { 0.0 };
                let mut out = [0u8; 4];
                for i in 0..4 {
                    out[i] = (c0[i] as f32 * (1.0 - f) + c1[i] as f32 * f).round() as u8;
                }
                return Rgba(out);
            }
        }
        if t <= stops[0].0 {
            stops[0].1
        } else {
            stops.last().unwrap().1
        }
    }

    /// Gradiente com o tipo escolhido no editor (linear, radial,
    /// refletido, ângulo ou diamante) e as paradas atuais.
    fn gradient_fill(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        let stops = self.gradient_stops();
        let ty = self.gradient_type;
        let (x0, y0) = self.layer_coords(x0, y0);
        let (x1, y1) = self.layer_coords(x1, y1);
        let (dx, dy) = ((x1 - x0) as f32, (y1 - y0) as f32);
        let len2 = dx * dx + dy * dy;
        let len = len2.sqrt();
        let mut img = self.active_clone();
        for (x, y, px) in img.enumerate_pixels_mut() {
            let (fx, fy) = (x as f32, y as f32);
            let t = match ty {
                GradientType::Linear => {
                    if len2 < 1.0 {
                        0.5
                    } else {
                        (((fx - x0 as f32) * dx + (fy - y0 as f32) * dy) / len2).clamp(0.0, 1.0)
                    }
                }
                GradientType::Radial => {
                    if len < 1.0 {
                        0.5
                    } else {
                        (((fx - x0 as f32).powi(2) + (fy - y0 as f32).powi(2)).sqrt() / len).clamp(0.0, 1.0)
                    }
                }
                GradientType::Reflected => {
                    if len2 < 1.0 {
                        0.5
                    } else {
                        ((((fx - x0 as f32) * dx + (fy - y0 as f32) * dy) / len2).abs()).clamp(0.0, 1.0)
                    }
                }
                GradientType::Angle => {
                    ((((fy - y0 as f32).atan2(fx - x0 as f32)) + std::f32::consts::PI)
                        / (2.0 * std::f32::consts::PI))
                        .clamp(0.0, 1.0)
                }
                GradientType::Diamond => {
                    if len < 1.0 {
                        0.5
                    } else {
                        (((fx - x0 as f32).abs() + (fy - y0 as f32).abs()) / len).clamp(0.0, 1.0)
                    }
                }
            };
            *px = Self::sample_gradient(&stops, t);
        }
        self.set_active(img);
        self.texture_dirty = true;
        self.status = format!("Gradiente {} aplicado.", ty.name());
    }

    /// Máscara de flood-fill (varinha) com tolerância — usada pela
    /// Varinha, Seleção Rápida e Seleção de Objeto.
    fn wand_mask(&self, x: i32, y: i32, tol: i32) -> Vec<bool> {
        let (w, h) = (self.canvas.width() as i32, self.canvas.height() as i32);
        let mut mask = vec![false; (w * h) as usize];
        if !self.in_bounds(x, y) {
            return mask;
        }
        let target = self.active_pixel(x, y);
        let mut stack = vec![(x, y)];
        while let Some((cx, cy)) = stack.pop() {
            if cx < 0 || cy < 0 || cx >= w || cy >= h || mask[(cy * w + cx) as usize] {
                continue;
            }
            let p = self.active_pixel(cx, cy);
            let d = (p[0] as i32 - target[0] as i32).abs()
                + (p[1] as i32 - target[1] as i32).abs()
                + (p[2] as i32 - target[2] as i32).abs();
            if d > tol * 3 {
                continue;
            }
            mask[(cy * w + cx) as usize] = true;
            stack.push((cx + 1, cy));
            stack.push((cx - 1, cy));
            stack.push((cx, cy + 1));
            stack.push((cx, cy - 1));
        }
        mask
    }

    /// Dilata a máscara em 1px (pega as bordas do objeto).
    fn dilate_mask(mask: &[bool], w: i32, h: i32) -> Vec<bool> {
        let mut out = mask.to_vec();
        for y in 0..h {
            for x in 0..w {
                if mask[(y * w + x) as usize] {
                    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let (nx, ny) = (x + dx, y + dy);
                        if nx >= 0 && ny >= 0 && nx < w && ny < h {
                            out[(ny * w + nx) as usize] = true;
                        }
                    }
                }
            }
        }
        out
    }

    /// Seleção a partir de um polígono (Laço Poligonal).
    fn finish_polygon_selection(&mut self, path: &[(i32, i32)]) {
        if path.len() < 3 {
            return;
        }
        let (w, h) = (self.canvas.width() as i32, self.canvas.height() as i32);
        let (mut x0, mut y0) = (w, h);
        let (mut x1, mut y1) = (-1, -1);
        for (x, y) in path {
            x0 = x0.min(*x);
            x1 = x1.max(*x);
            y0 = y0.min(*y);
            y1 = y1.max(*y);
        }
        let mut mask = vec![false; (w * h) as usize];
        for y in y0.max(0)..=y1.min(h - 1) {
            for x in x0.max(0)..=x1.min(w - 1) {
                if Self::point_in_polygon(x, y, path) {
                    mask[(y * w + x) as usize] = true;
                }
            }
        }
        self.finish_masked_selection(mask, w, h);
    }

    /// Seleção elíptica dentro do retângulo arrastado.
    fn ellipse_selection(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        let (xa, xb) = (x0.min(x1), x0.max(x1));
        let (ya, yb) = (y0.min(y1), y0.max(y1));
        let (w, h) = (self.canvas.width() as i32, self.canvas.height() as i32);
        let cx = (xa + xb) as f64 / 2.0;
        let cy = (ya + yb) as f64 / 2.0;
        let rx = (xb - xa) as f64 / 2.0;
        let ry = (yb - ya) as f64 / 2.0;
        if rx < 1.0 || ry < 1.0 {
            return;
        }
        let mut mask = vec![false; (w * h) as usize];
        for y in ya.max(0)..=yb.min(h - 1) {
            for x in xa.max(0)..=xb.min(w - 1) {
                let v = ((x as f64 - cx) / rx).powi(2) + ((y as f64 - cy) / ry).powi(2);
                if v <= 1.0 {
                    mask[(y * w + x) as usize] = true;
                }
            }
        }
        self.finish_masked_selection(mask, w, h);
    }

    /// Carimbo de cura: copia da origem misturando 50% com o destino
    /// (como o Pincel de Recuperação do Photoshop).
    fn healing_stamp_at(&mut self, x: i32, y: i32, sx0: i32, sy0: i32) {
        let r = self.brush_size.max(2);
        let src_img = self.active_clone();
        let mut img = src_img.clone();
        let (offx, offy) = self.active_offset();
        for ddy in -r..=r {
            for ddx in -r..=r {
                if ddx * ddx + ddy * ddy > r * r {
                    continue;
                }
                let (tx, ty) = (x + ddx - offx, y + ddy - offy);
                let (sx, sy) = (sx0 + ddx - offx, sy0 + ddy - offy);
                if Self::img_in_bounds(&img, tx, ty) && Self::img_in_bounds(&src_img, sx, sy) {
                    let s = *src_img.get_pixel(sx as u32, sy as u32);
                    let d = *img.get_pixel(tx as u32, ty as u32);
                    let mut out = [0u8; 4];
                    for i in 0..3 {
                        out[i] = ((s[i] as f32 + d[i] as f32) / 2.0) as u8;
                    }
                    out[3] = d[3].max(s[3]);
                    img.put_pixel(tx as u32, ty as u32, Rgba(out));
                }
            }
        }
        self.set_active(img);
        self.texture_dirty = true;
    }

    /// Clone Glitch: copia da origem com RGB split e corrupção aleatória.
    fn clone_glitch_stamp_at(&mut self, x: i32, y: i32, sx0: i32, sy0: i32) {
        let r = self.brush_size.max(2);
        let src_img = self.active_clone();
        let mut img = src_img.clone();
        let (offx, offy) = self.active_offset();
        for ddy in -r..=r {
            for ddx in -r..=r {
                if ddx * ddx + ddy * ddy > r * r {
                    continue;
                }
                let (tx, ty) = (x + ddx - offx, y + ddy - offy);
                let (sx, sy) = (sx0 + ddx - offx, sy0 + ddy - offy);
                if Self::img_in_bounds(&img, tx, ty) && Self::img_in_bounds(&src_img, sx, sy) {
                    let s = *src_img.get_pixel(sx as u32, sy as u32);
                    let rr = Self::sample_clamp(&src_img, sx - 2, sy)[0];
                    let bb = Self::sample_clamp(&src_img, sx + 2, sy)[2];
                    let mut out = [rr, s[1], bb, s[3]];
                    if self.next_rand() % 7 == 0 {
                        out[0] = (self.next_rand() % 256) as u8;
                    }
                    img.put_pixel(tx as u32, ty as u32, Rgba(out));
                }
            }
        }
        self.set_active(img);
        self.texture_dirty = true;
    }

    /// Pincel de História: pinta de volta o estado de antes da última
    /// edição (o topo da pilha de desfazer).
    fn history_brush_at(&mut self, x: i32, y: i32) {
        let Some(snap) = self.undo.last() else {
            self.status = "Sem histórico para restaurar (edite algo primeiro).".to_string();
            return;
        };
        let idx = self.active_layer.min(snap.len().saturating_sub(1));
        let src_img = snap[idx].image.clone();
        let src_off = snap[idx].offset;
        let r = self.brush_size.max(2);
        let mut img = self.active_clone();
        let (offx, offy) = self.active_offset();
        for ddy in -r..=r {
            for ddx in -r..=r {
                if ddx * ddx + ddy * ddy > r * r {
                    continue;
                }
                let (tx, ty) = (x + ddx - offx, y + ddy - offy);
                let (sx, sy) = (x + ddx - src_off.0, y + ddy - src_off.1);
                if Self::img_in_bounds(&img, tx, ty) && Self::img_in_bounds(&src_img, sx, sy) {
                    img.put_pixel(tx as u32, ty as u32, *src_img.get_pixel(sx as u32, sy as u32));
                }
            }
        }
        self.set_active(img);
        self.texture_dirty = true;
    }

    /// Esponja: aumenta (ou diminui, com Alt) a saturação local.
    fn sponge_at(&mut self, x: i32, y: i32, saturate: bool) {
        let r = self.brush_size.max(2);
        let mut img = self.active_clone();
        let (lx, ly) = self.layer_coords(x, y);
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy > r * r {
                    continue;
                }
                let (px, py) = (lx + dx, ly + dy);
                if !Self::img_in_bounds(&img, px, py) {
                    continue;
                }
                let p = *img.get_pixel(px as u32, py as u32);
                let (h, s, l) = rgb_to_hsl([p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0]);
                let ns = if saturate { (s + 0.15).min(1.0) } else { (s - 0.15).max(0.0) };
                let rgb = hsl_to_rgb(h, ns, l);
                img.put_pixel(
                    px as u32,
                    py as u32,
                    Rgba([(rgb[0] * 255.0) as u8, (rgb[1] * 255.0) as u8, (rgb[2] * 255.0) as u8, p[3]]),
                );
            }
        }
        self.set_active(img);
        self.texture_dirty = true;
    }

    /// Pincel RGB Split: separa o canal vermelho p/ a esquerda e o azul
    /// p/ a direita dentro do pincel.
    fn rgb_split_brush_at(&mut self, x: i32, y: i32) {
        let r = self.brush_size.max(2);
        let src = self.active_clone();
        let mut img = src.clone();
        let (lx, ly) = self.layer_coords(x, y);
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy > r * r {
                    continue;
                }
                let (px, py) = (lx + dx, ly + dy);
                if !Self::img_in_bounds(&img, px, py) {
                    continue;
                }
                let g = *src.get_pixel(px as u32, py as u32);
                let rr = Self::sample_clamp(&src, px - 2, py)[0];
                let bb = Self::sample_clamp(&src, px + 2, py)[2];
                img.put_pixel(px as u32, py as u32, Rgba([rr, g[1], bb, g[3]]));
            }
        }
        self.set_active(img);
        self.texture_dirty = true;
    }

    /// Pincel Pixel Sort: ordena os pixels de cada linha dentro do
    /// pincel por brilho (do escuro p/ o claro).
    fn pixel_sort_brush_at(&mut self, x: i32, y: i32) {
        let r = self.brush_size.max(2);
        let mut img = self.active_clone();
        let (lx, ly) = self.layer_coords(x, y);
        for dy in -r..=r {
            let py = ly + dy;
            if py < 0 || py >= img.height() as i32 {
                continue;
            }
            let mut xs: Vec<i32> = vec![];
            let mut pixels: Vec<Rgba<u8>> = vec![];
            for dx in -r..=r {
                let px = lx + dx;
                if px < 0 || px >= img.width() as i32 {
                    continue;
                }
                xs.push(px);
                pixels.push(*img.get_pixel(px as u32, py as u32));
            }
            pixels.sort_by_key(|p| p[0] as u32 * 3 + p[1] as u32 * 6 + p[2] as u32);
            for (i, p) in pixels.iter().enumerate() {
                img.put_pixel(xs[i] as u32, py as u32, *p);
            }
        }
        self.set_active(img);
        self.texture_dirty = true;
    }

    /// Pincel Displacement: desloca os pixels com uma onda senoidal.
    fn displace_brush_at(&mut self, x: i32, y: i32) {
        let r = self.brush_size.max(2);
        let src = self.active_clone();
        let mut img = src.clone();
        let (lx, ly) = self.layer_coords(x, y);
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy > r * r {
                    continue;
                }
                let (px, py) = (lx + dx, ly + dy);
                if !Self::img_in_bounds(&img, px, py) {
                    continue;
                }
                let d = ((dx * dx + dy * dy) as f32).sqrt() / r as f32;
                let amp = ((1.0 - d) * 4.0) as i32;
                let sx = px + ((py as f32 * 0.3).sin() * amp as f32) as i32;
                let sy = py + ((px as f32 * 0.3).cos() * amp as f32) as i32;
                img.put_pixel(px as u32, py as u32, Self::sample_clamp(&src, sx, sy));
            }
        }
        self.set_active(img);
        self.texture_dirty = true;
    }

    /// Pincel de ruído: soma ruído aleatório (±30) dentro do pincel.
    fn noise_brush_at(&mut self, x: i32, y: i32) {
        let r = self.brush_size.max(2);
        let mut img = self.active_clone();
        let (lx, ly) = self.layer_coords(x, y);
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy > r * r {
                    continue;
                }
                let (px, py) = (lx + dx, ly + dy);
                if !Self::img_in_bounds(&img, px, py) {
                    continue;
                }
                let mut p = *img.get_pixel(px as u32, py as u32);
                let n = (self.next_rand() % 61) as i32 - 30;
                for i in 0..3 {
                    p[i] = (p[i] as i32 + n).clamp(0, 255) as u8;
                }
                img.put_pixel(px as u32, py as u32, p);
            }
        }
        self.set_active(img);
        self.texture_dirty = true;
    }

    /// Pincel de dithering: quantiza a área com a matriz de Bayer 4×4.
    fn dither_brush_at(&mut self, x: i32, y: i32) {
        const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
        let r = self.brush_size.max(2);
        let mut img = self.active_clone();
        let (lx, ly) = self.layer_coords(x, y);
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy > r * r {
                    continue;
                }
                let (px, py) = (lx + dx, ly + dy);
                if !Self::img_in_bounds(&img, px, py) {
                    continue;
                }
                let p = *img.get_pixel(px as u32, py as u32);
                let mut out = [0u8; 4];
                for i in 0..3 {
                    let t = BAYER[py as usize & 3][px as usize & 3] as f32 / 16.0;
                    out[i] = if (p[i] as f32 / 255.0) > t { 255 } else { 0 };
                }
                out[3] = p[3];
                img.put_pixel(px as u32, py as u32, Rgba(out));
            }
        }
        self.set_active(img);
        self.texture_dirty = true;
    }

    /// Pincel Warp: empurra os pixels na direção do arrastar (Liquify).
    fn warp_brush_at(&mut self, x: i32, y: i32, dx: i32, dy: i32) {
        if dx == 0 && dy == 0 {
            return;
        }
        let r = self.brush_size.max(4);
        let src = self.active_clone();
        let mut img = src.clone();
        let (lx, ly) = self.layer_coords(x, y);
        for ddy in -r..=r {
            for ddx in -r..=r {
                let dist2 = ddx * ddx + ddy * ddy;
                if dist2 > r * r {
                    continue;
                }
                let (px, py) = (lx + ddx, ly + ddy);
                if !Self::img_in_bounds(&img, px, py) {
                    continue;
                }
                let falloff = 1.0 - (dist2 as f32).sqrt() / r as f32;
                let sx = px - (dx as f32 * falloff) as i32;
                let sy = py - (dy as f32 * falloff) as i32;
                img.put_pixel(px as u32, py as u32, Self::sample_clamp(&src, sx, sy));
            }
        }
        self.set_active(img);
        self.texture_dirty = true;
    }

    /// Desenha uma forma (Retângulo, Elipse, Triângulo, Losango, Estrela).
    fn draw_shape(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, kind: ShapeKind, c: Rgba<u8>, filled: bool) {
        match kind {
            ShapeKind::Retangulo => self.draw_rect(x0, y0, x1, y1, c, filled),
            ShapeKind::Elipse => self.draw_ellipse(x0, y0, x1, y1, c, filled),
            ShapeKind::Triangulo | ShapeKind::Losango | ShapeKind::Estrela => {
                let (xa, xb) = (x0.min(x1), x0.max(x1));
                let (ya, yb) = (y0.min(y1), y0.max(y1));
                let pts: Vec<(i32, i32)> = match kind {
                    ShapeKind::Triangulo => vec![((xa + xb) / 2, ya), (xb, yb), (xa, yb)],
                    ShapeKind::Losango => vec![
                        ((xa + xb) / 2, ya),
                        (xb, (ya + yb) / 2),
                        ((xa + xb) / 2, yb),
                        (xa, (ya + yb) / 2),
                    ],
                    ShapeKind::Estrela => {
                        let cx = (xa + xb) as f64 / 2.0;
                        let cy = (ya + yb) as f64 / 2.0;
                        let rx = (xb - xa) as f64 / 2.0;
                        let ry = (yb - ya) as f64 / 2.0;
                        let mut v = vec![];
                        for i in 0..10 {
                            let ang = -std::f64::consts::FRAC_PI_2 + i as f64 * std::f64::consts::PI / 5.0;
                            let rr = if i % 2 == 0 { 1.0 } else { 0.45 };
                            v.push(((cx + rx * rr * ang.cos()) as i32, (cy + ry * rr * ang.sin()) as i32));
                        }
                        v
                    }
                    _ => unreachable!(),
                };
                if filled {
                    for y in ya..=yb {
                        for x in xa..=xb {
                            if Self::point_in_polygon(x, y, &pts) {
                                self.set_px(x, y, c);
                            }
                        }
                    }
                } else {
                    let t = self.brush_size.max(1);
                    for w in pts.windows(2) {
                        self.draw_line(w[0].0, w[0].1, w[1].0, w[1].1, t, c);
                    }
                    if let (Some(f), Some(l)) = (pts.first(), pts.last()) {
                        self.draw_line(l.0, l.1, f.0, f.1, t, c);
                    }
                }
            }
        }
    }

    fn point_in_polygon(px: i32, py: i32, path: &[(i32, i32)]) -> bool {
        let mut inside = false;
        let n = path.len();
        let mut j = n - 1;
        for i in 0..n {
            let (xi, yi) = path[i];
            let (xj, yj) = path[j];
            if (yi > py) != (yj > py) {
                let x_int = xi as f32 + (py - yi) as f32 * (xj - xi) as f32 / (yj - yi) as f32;
                if (px as f32) < x_int {
                    inside = !inside;
                }
            }
            j = i;
        }
        inside
    }

    fn finish_masked_selection(&mut self, mask: Vec<bool>, w: i32, h: i32) {
        let mut x0 = w;
        let mut y0 = h;
        let mut x1 = -1;
        let mut y1 = -1;
        for y in 0..h {
            for x in 0..w {
                if mask[(y * w + x) as usize] {
                    x0 = x0.min(x);
                    x1 = x1.max(x);
                    y0 = y0.min(y);
                    y1 = y1.max(y);
                }
            }
        }
        if x1 < 0 {
            self.status = "Nada selecionado.".to_string();
            return;
        }
        let (sw, sh) = (x1 - x0 + 1, y1 - y0 + 1);
        let mut img = RgbaImage::new(sw as u32, sh as u32);
        for yy in 0..sh {
            for xx in 0..sw {
                if mask[((y0 + yy) * w + (x0 + xx)) as usize] {
                    img.put_pixel(xx as u32, yy as u32, self.active_pixel(x0 + xx, y0 + yy));
                }
            }
        }
        self.push_undo();
        for yy in 0..sh {
            for xx in 0..sw {
                if mask[((y0 + yy) * w + (x0 + xx)) as usize] {
                    self.erase_px(x0 + xx, y0 + yy);
                }
            }
        }
        for (px, py, pix) in img.enumerate_pixels() {
            let (tx, ty) = (x0 + px as i32, y0 + py as i32);
            if self.in_bounds(tx, ty) && pix[3] > 0 {
                self.set_px(tx, ty, *pix);
            }
        }
        self.selection = Some((x0, y0, x1, y1));
        self.selection_img = Some(img);
        self.selection_masked = true;
        self.texture_dirty = true;
        self.status = "Seleção pronta — arraste para mover.".to_string();
    }

    fn magic_wand_select(&mut self, x: i32, y: i32) {
        if !self.in_bounds(x, y) {
            return;
        }
        let (w, h) = (self.canvas.width() as i32, self.canvas.height() as i32);
        let mask = self.wand_mask(x, y, 32);
        self.finish_masked_selection(mask, w, h);
    }

    fn finish_lasso(&mut self) {
        if self.lasso_path.len() < 3 {
            self.lasso_path.clear();
            return;
        }
        let path = std::mem::take(&mut self.lasso_path);
        self.finish_polygon_selection(&path);
    }

    fn crop_canvas(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        let (w, h) = ((x1 - x0 + 1).max(1), (y1 - y0 + 1).max(1));
        self.push_undo();
        for layer in &mut self.layers {
            let mut img = RgbaImage::new(w as u32, h as u32);
            for yy in 0..h {
                for xx in 0..w {
                    // Tela nova (xx, yy) = tela velha (x0+xx, y0+yy);
                    // na imagem da camada isso é (tela - offset).
                    let (sx, sy) = (x0 + xx - layer.offset.0, y0 + yy - layer.offset.1);
                    if Self::img_in_bounds(&layer.image, sx, sy) {
                        img.put_pixel(xx as u32, yy as u32, *layer.image.get_pixel(sx as u32, sy as u32));
                    }
                }
            }
            layer.image = img;
            layer.offset = (0, 0);
        }
        self.canvas = RgbaImage::new(w as u32, h as u32);
        self.selection = None;
        self.selection_img = None;
        self.selection_masked = false;
        self.texture_dirty = true;
        self.status = format!("Cortado para {}x{}.", w, h);
    }

    // ================= TEXTO (ferramenta Tipo) =================
    fn render_text_image(&self, text: &str, scale: i32, color: Rgba<u8>) -> RgbaImage {
        let w = (text.chars().count() as i32 * 4 * scale).max(1);
        let h = 5 * scale;
        let mut img = RgbaImage::new(w as u32, h as u32);
        Self::draw_text_px(&mut img, 0, 0, text, scale, color);
        img
    }

    /// Carrega as fontes do sistema (Windows: C:\Windows\Fonts; Linux:
    /// /usr/share/fonts e ~/.fonts), na primeira vez que o texto é usado.
    /// Guarda só o nome do arquivo + os bytes; a fonte é parseada na
    /// hora de renderizar (ab_glyph).
    fn load_system_fonts(&mut self) {
        if self.fonts_loaded {
            return;
        }
        self.fonts_loaded = true;
        let mut dirs: Vec<std::path::PathBuf> = vec![];
        #[cfg(windows)]
        {
            if let Ok(windir) = std::env::var("WINDIR") {
                dirs.push(std::path::PathBuf::from(windir).join("Fonts"));
            }
            dirs.push(std::path::PathBuf::from("C:\\Windows\\Fonts"));
        }
        #[cfg(not(windows))]
        {
            dirs.push(std::path::PathBuf::from("/usr/share/fonts"));
            if let Ok(home) = std::env::var("HOME") {
                dirs.push(std::path::PathBuf::from(home).join(".fonts"));
            }
        }
        fn scan(dir: &std::path::Path, depth: u32, found: &mut Vec<(String, Vec<u8>)>) {
            if depth > 2 || found.len() >= 40 {
                return;
            }
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        scan(&p, depth + 1, found);
                        continue;
                    }
                    let is_font = p.extension().map(|x| {
                        let s = x.to_string_lossy().to_lowercase();
                        s == "ttf" || s == "otf"
                    }).unwrap_or(false);
                    if !is_font {
                        continue;
                    }
                    if let Ok(bytes) = std::fs::read(&p) {
                        if ab_glyph::FontArc::try_from_vec(bytes.clone()).is_ok() {
                            let name = p
                                .file_stem()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_else(|| "Fonte".to_string());
                            found.push((name, bytes));
                        }
                    }
                    if found.len() >= 40 {
                        return;
                    }
                }
            }
        }
        let mut found: Vec<(String, Vec<u8>)> = vec![];
        for d in &dirs {
            scan(d, 0, &mut found);
        }
        found.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
        found.dedup_by(|a, b| a.0 == b.0);
        self.fonts = found;
    }

    /// Renderiza o texto numa imagem com a fonte escolhida: fonte do
    /// sistema (ab_glyph) ou a fonte pixel 3x5 embutida.
    fn render_text_image_font(&self, text: &str, scale: i32, color: Rgba<u8>) -> RgbaImage {
        if self.text_font == "Pixel (3×5)" {
            return self.render_text_image(text, scale, color);
        }
        let Some(bytes) = self.fonts.iter().find(|(n, _)| n == &self.text_font).map(|(_, b)| b.clone()) else {
            return self.render_text_image(text, scale, color);
        };
        let Ok(font) = ab_glyph::FontArc::try_from_vec(bytes) else {
            return self.render_text_image(text, scale, color);
        };
        use ab_glyph::{Font, ScaleFont};
        let px = (scale * 8).max(8) as f32;
        let scale_px = ab_glyph::PxScale::from(px);
        let scaled = font.as_scaled(scale_px);
        let ascent = scaled.ascent();
        let descent = scaled.descent();
        let height = (ascent - descent).ceil().max(1.0) as u32;
        let mut width = 0f32;
        let mut prev: Option<ab_glyph::GlyphId> = None;
        for ch in text.chars() {
            let id = scaled.glyph_id(ch);
            if let Some(p) = prev {
                width += scaled.kern(p, id);
            }
            width += scaled.h_advance(id);
            prev = Some(id);
        }
        let width = width.ceil().max(1.0) as u32;
        let mut img = RgbaImage::new(width, height);
        let mut pen_x = 0f32;
        let mut prev: Option<ab_glyph::GlyphId> = None;
        for ch in text.chars() {
            let id = scaled.glyph_id(ch);
            if let Some(p) = prev {
                pen_x += scaled.kern(p, id);
            }
            let glyph = id.with_scale_and_position(scale_px, ab_glyph::point(pen_x, ascent));
            if let Some(outlined) = scaled.outline_glyph(glyph) {
                let bounds = outlined.px_bounds();
                outlined.draw(|x, y, cov| {
                    let (dx, dy) = (bounds.min.x as i32 + x as i32, bounds.min.y as i32 + y as i32);
                    if dx >= 0 && dy >= 0 && (dx as u32) < width && (dy as u32) < height {
                        let a = cov.clamp(0.0, 1.0);
                        let dst = *img.get_pixel(dx as u32, dy as u32);
                        let mut out = [0u8; 4];
                        for i in 0..3 {
                            out[i] = (color[i] as f32 * a + dst[i] as f32 * (1.0 - a)).round() as u8;
                        }
                        out[3] = ((cov * 255.0) + dst[3] as f32 * (1.0 - a)).round() as u8;
                        img.put_pixel(dx as u32, dy as u32, Rgba(out));
                    }
                });
            }
            pen_x += scaled.h_advance(id);
            prev = Some(id);
        }
        img
    }

    /// Cola uma imagem com alfa sobre outra (coords da imagem de destino).
    fn blit_rgba(dst: &mut RgbaImage, src: &RgbaImage, dx: i32, dy: i32) {
        for (x, y, pix) in src.enumerate_pixels() {
            if pix[3] == 0 {
                continue;
            }
            let (tx, ty) = (dx + x as i32, dy + y as i32);
            if tx >= 0 && ty >= 0 && (tx as u32) < dst.width() && (ty as u32) < dst.height() {
                let d = *dst.get_pixel(tx as u32, ty as u32);
                let a = pix[3] as f32 / 255.0;
                let mut out = [0u8; 4];
                for i in 0..3 {
                    out[i] = (pix[i] as f32 * a + d[i] as f32 * (1.0 - a)).round() as u8;
                }
                out[3] = (pix[3] as f32 + d[3] as f32 * (1.0 - a)).round() as u8;
                dst.put_pixel(tx as u32, ty as u32, Rgba(out));
            }
        }
    }

    fn draw_text_mode(&mut self, x: i32, y: i32, text: &str, scale: i32, mode: TextMode) {
        let fg = rgba(self.fg);
        let (x, y) = self.layer_coords(x, y);
        match mode {
            TextMode::Normal | TextMode::Pixel => {
                let tmp = self.render_text_image_font(text, scale, fg);
                let mut img = self.active_clone();
                Self::blit_rgba(&mut img, &tmp, x, y);
                self.set_active(img);
            }
            TextMode::Glitch => {
                let mut img = self.active_clone();
                let red = self.render_text_image_font(text, scale, Rgba([255, 0, 60, 255]));
                let cyan = self.render_text_image_font(text, scale, Rgba([53, 221, 235, 255]));
                let main = self.render_text_image_font(text, scale, fg);
                Self::blit_rgba(&mut img, &red, x - 2, y);
                Self::blit_rgba(&mut img, &cyan, x + 2, y);
                Self::blit_rgba(&mut img, &main, x, y);
                self.set_active(img);
            }
            TextMode::Liquid => {
                let tmp = self.render_text_image_font(text, scale, fg);
                let mut img = self.active_clone();
                for (px, py, pix) in tmp.enumerate_pixels() {
                    if pix[3] > 0 {
                        let oy = ((px as f32 * 0.2).sin() * 3.0) as i32;
                        let (tx, ty) = (x + px as i32, y + py as i32 + oy);
                        if Self::img_in_bounds(&img, tx, ty) {
                            img.put_pixel(tx as u32, ty as u32, *pix);
                        }
                    }
                }
                self.set_active(img);
            }
            TextMode::Outline => {
                let tmp = self.render_text_image_font(text, scale, fg);
                let mut img = self.active_clone();
                for (px, py, pix) in tmp.enumerate_pixels() {
                    if pix[3] > 0 {
                        let edge = [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().any(|(dx, dy)| {
                            let (nx, ny) = (px as i32 + dx, py as i32 + dy);
                            nx < 0 || ny < 0 || nx >= tmp.width() as i32 || ny >= tmp.height() as i32
                                || tmp.get_pixel(nx as u32, ny as u32)[3] == 0
                        });
                        if edge {
                            let (tx, ty) = (x + px as i32, y + py as i32);
                            if Self::img_in_bounds(&img, tx, ty) {
                                img.put_pixel(tx as u32, ty as u32, *pix);
                            }
                        }
                    }
                }
                self.set_active(img);
            }
            TextMode::Noise => {
                let tmp = self.render_text_image_font(text, scale, fg);
                let mut img = self.active_clone();
                for (px, py, pix) in tmp.enumerate_pixels() {
                    if pix[3] > 0 {
                        let c = Rgba([
                            (self.next_rand() % 256) as u8,
                            (self.next_rand() % 256) as u8,
                            (self.next_rand() % 256) as u8,
                            255,
                        ]);
                        let (tx, ty) = (x + px as i32, y + py as i32);
                        if Self::img_in_bounds(&img, tx, ty) {
                            img.put_pixel(tx as u32, ty as u32, c);
                        }
                    }
                }
                self.set_active(img);
            }
            TextMode::Displace => {
                let tmp = self.render_text_image_font(text, scale, fg);
                let mut img = self.active_clone();
                for (px, py, pix) in tmp.enumerate_pixels() {
                    if pix[3] > 0 {
                        let jx = (self.next_rand() % 5) as i32 - 2;
                        let (tx, ty) = (x + px as i32 + jx, y + py as i32);
                        if Self::img_in_bounds(&img, tx, ty) {
                            img.put_pixel(tx as u32, ty as u32, *pix);
                        }
                    }
                }
                self.set_active(img);
            }
            TextMode::Vertical => {
                let mut img = self.active_clone();
                let mut cy = y;
                for ch in text.chars() {
                    let ch_img = self.render_text_image_font(&ch.to_string(), scale, fg);
                    Self::blit_rgba(&mut img, &ch_img, x, cy);
                    cy += ch_img.height() as i32 + scale;
                }
                self.set_active(img);
            }
            TextMode::Broken => {
                let tmp = self.render_text_image_font(text, scale, fg);
                let mut img = self.active_clone();
                Self::blit_rgba(&mut img, &tmp, x, y);
                let (tw, th) = (tmp.width() as i32, tmp.height() as i32);
                for _ in 0..(tw * 2) {
                    let bx = x + (self.next_rand() % (tw as u64 + 1)) as i32;
                    let by = y + (self.next_rand() % (th as u64 + 1)) as i32;
                    for dy in 0..3 {
                        for dx in 0..3 {
                            if Self::img_in_bounds(&img, bx + dx, by + dy) {
                                img.put_pixel((bx + dx) as u32, (by + dy) as u32, Rgba([0, 0, 0, 0]));
                            }
                        }
                    }
                }
                self.set_active(img);
            }
            TextMode::Distressed => {
                let tmp = self.render_text_image_font(text, scale, fg);
                let mut img = self.active_clone();
                Self::blit_rgba(&mut img, &tmp, x, y);
                let (tw, th) = (tmp.width() as i32, tmp.height() as i32);
                for _ in 0..(tw * 2) {
                    let bx = x + (self.next_rand() % (tw as u64 + 1)) as i32;
                    let by = y + (self.next_rand() % (th as u64 + 1)) as i32;
                    if Self::img_in_bounds(&img, bx, by) {
                        img.put_pixel(bx as u32, by as u32, Rgba([0, 0, 0, 0]));
                    }
                }
                self.set_active(img);
            }
        }
        self.texture_dirty = true;
        self.status = format!("Texto aplicado ({}).", mode.name());
    }

    fn vhs_effect(&mut self) {
        self.rgb_shift(6);
        self.scanlines_effect();
        self.add_noise(18);
        self.slice_glitch(25);
        self.status = "Efeito VHS aplicado. 📼".to_string();
    }

    fn random_glitch(&mut self) {
        let roll = self.next_rand() % 14;
        match roll {
            0 => {
                let dx = 4 + (self.next_rand() % 16) as i32;
                self.rgb_shift(dx);
            }
            1 => self.slice_glitch(30),
            2 => self.add_noise(30),
            3 => self.block_glitch(10),
            4 => self.pixel_sort(),
            5 => self.corrupt_random(),
            6 => self.datamosh(),
            7 => self.melt(),
            8 => self.shuffle_rows(),
            9 => self.acid_trip(),
            10 => self.hue_shift_rows(),
            11 => self.glitch_bars(),
            12 => self.swirl(90.0),
            _ => self.vhs_effect(),
        }
    }

    fn quantize_pixel(p: [f32; 3], palette: DitherPalette, levels: i32) -> [f32; 3] {
        match palette {
            DitherPalette::PretoBranco => {
                let l = (p[0] + p[1] + p[2]) / 3.0;
                let v = if l >= 128.0 { 255.0 } else { 0.0 };
                [v, v, v]
            }
            DitherPalette::Cinza => {
                let l = (p[0] + p[1] + p[2]) / 3.0;
                let step = 255.0 / (levels as f32 - 1.0).max(1.0);
                let v = (l / step).round() * step;
                [v, v, v]
            }
            DitherPalette::GameBoy => {
                let l = (p[0] + p[1] + p[2]) / 3.0;
                let tones = [15.0, 83.0, 151.0, 224.0];
                let v = *tones.iter().min_by(|a, b| (l - **a).abs().partial_cmp(&(l - **b).abs()).unwrap()).unwrap();
                [v, v, v]
            }
            DitherPalette::PaletaXP => {
                let pal: [[f32; 3]; 16] = [
                    [0.0, 0.0, 0.0], [127.0, 127.0, 127.0], [136.0, 0.0, 21.0], [237.0, 28.0, 36.0],
                    [255.0, 127.0, 39.0], [255.0, 242.0, 0.0], [34.0, 177.0, 76.0], [0.0, 162.0, 232.0],
                    [63.0, 72.0, 204.0], [163.0, 73.0, 164.0], [255.0, 255.0, 255.0], [195.0, 195.0, 195.0],
                    [185.0, 122.0, 87.0], [255.0, 174.0, 201.0], [255.0, 201.0, 14.0], [181.0, 230.0, 29.0],
                ];
                let mut best = pal[0];
                let mut best_d = f32::MAX;
                for c in pal {
                    let d = (p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2) + (p[2] - c[2]).powi(2);
                    if d < best_d {
                        best_d = d;
                        best = c;
                    }
                }
                best
            }
            DitherPalette::Cga => nearest_palette(p, &[
                [0.0, 0.0, 0.0], [0.0, 0.0, 170.0], [0.0, 170.0, 0.0], [0.0, 170.0, 170.0],
                [170.0, 0.0, 0.0], [170.0, 0.0, 170.0], [170.0, 85.0, 0.0], [170.0, 170.0, 170.0],
                [85.0, 85.0, 85.0], [85.0, 85.0, 255.0], [85.0, 255.0, 85.0], [85.0, 255.0, 255.0],
                [255.0, 85.0, 85.0], [255.0, 85.0, 255.0], [255.0, 255.0, 85.0], [255.0, 255.0, 255.0],
            ]),
            DitherPalette::Pico8 => nearest_palette(p, &[
                [0.0, 0.0, 0.0], [29.0, 43.0, 83.0], [126.0, 37.0, 83.0], [0.0, 135.0, 81.0],
                [171.0, 82.0, 54.0], [95.0, 87.0, 79.0], [194.0, 195.0, 199.0], [255.0, 241.0, 232.0],
                [255.0, 0.0, 77.0], [255.0, 163.0, 0.0], [255.0, 236.0, 39.0], [0.0, 228.0, 54.0],
                [41.0, 173.0, 255.0], [131.0, 118.0, 156.0], [255.0, 119.0, 168.0], [255.0, 204.0, 170.0],
            ]),
            DitherPalette::Commodore64 => nearest_palette(p, &[
                [0.0, 0.0, 0.0], [255.0, 255.0, 255.0], [136.0, 0.0, 0.0], [170.0, 255.0, 238.0],
                [204.0, 68.0, 204.0], [0.0, 204.0, 85.0], [0.0, 0.0, 170.0], [238.0, 238.0, 119.0],
                [221.0, 136.0, 85.0], [102.0, 68.0, 0.0], [255.0, 119.0, 119.0], [51.0, 51.0, 51.0],
                [119.0, 119.0, 119.0], [170.0, 255.0, 102.0], [0.0, 136.0, 255.0], [187.0, 187.0, 187.0],
            ]),
            DitherPalette::ZxSpectrum => nearest_palette(p, &[
                [0.0, 0.0, 0.0], [0.0, 0.0, 215.0], [215.0, 0.0, 0.0], [215.0, 0.0, 215.0],
                [0.0, 215.0, 0.0], [0.0, 215.0, 215.0], [215.0, 215.0, 0.0], [215.0, 215.0, 215.0],
                [0.0, 0.0, 255.0], [255.0, 0.0, 0.0], [255.0, 0.0, 255.0], [0.0, 255.0, 0.0],
                [0.0, 255.0, 255.0], [255.0, 255.0, 0.0], [255.0, 255.0, 255.0],
            ]),
            DitherPalette::Sepia => nearest_palette(p, &[
                [0.0, 0.0, 0.0], [64.0, 48.0, 32.0], [112.0, 66.0, 20.0],
                [162.0, 122.0, 60.0], [210.0, 180.0, 140.0], [255.0, 240.0, 200.0],
            ]),
            DitherPalette::Vaporwave => nearest_palette(p, &[
                [255.0, 113.0, 206.0], [1.0, 205.0, 254.0], [185.0, 103.0, 255.0],
                [255.0, 251.0, 0.0], [0.0, 255.0, 159.0], [255.0, 0.0, 110.0],
                [0.0, 0.0, 0.0], [255.0, 255.0, 255.0],
            ]),
            DitherPalette::Matrix => nearest_palette(p, &[
                [0.0, 0.0, 0.0], [0.0, 40.0, 0.0], [0.0, 90.0, 0.0],
                [0.0, 160.0, 0.0], [0.0, 255.0, 65.0], [180.0, 255.0, 180.0],
            ]),
            DitherPalette::Fire => nearest_palette(p, &[
                [0.0, 0.0, 0.0], [60.0, 0.0, 0.0], [140.0, 20.0, 0.0],
                [220.0, 80.0, 0.0], [255.0, 160.0, 0.0], [255.0, 240.0, 120.0],
            ]),
            DitherPalette::Ansi => nearest_palette(p, &[
                [0.0, 0.0, 0.0], [170.0, 0.0, 0.0], [0.0, 170.0, 0.0], [170.0, 85.0, 0.0],
                [0.0, 0.0, 170.0], [170.0, 0.0, 170.0], [0.0, 170.0, 170.0], [170.0, 170.0, 170.0],
                [85.0, 85.0, 85.0], [255.0, 85.0, 85.0], [85.0, 255.0, 85.0], [255.0, 255.0, 85.0],
                [85.0, 85.0, 255.0], [255.0, 85.0, 255.0], [85.0, 255.0, 255.0], [255.0, 255.0, 255.0],
            ]),
            DitherPalette::Cores => {
                let step = 255.0 / (levels as f32 - 1.0).max(1.0);
                [
                    (p[0] / step).round() * step,
                    (p[1] / step).round() * step,
                    (p[2] / step).round() * step,
                ]
            }
        }
    }

    fn apply_dither(&mut self, mode: DitherMode, palette: DitherPalette, levels: i32) {
        let src = self.active_clone();
        let (w, h) = (src.width() as usize, src.height() as usize);
        let mut buf: Vec<[f32; 3]> = src.pixels().map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]).collect();
        let mut out = src.clone();
        // Kernels de difusão de erro: (dx, dy, peso). Soma dos pesos = 1.
        let kernel: &[(isize, isize, f32)] = match mode {
            DitherMode::FloydSteinberg => &[(1, 0, 7.0 / 16.0), (-1, 1, 3.0 / 16.0), (0, 1, 5.0 / 16.0), (1, 1, 1.0 / 16.0)],
            DitherMode::Atkinson => &[(1, 0, 1.0 / 8.0), (2, 0, 1.0 / 8.0), (-1, 1, 1.0 / 8.0), (0, 1, 1.0 / 8.0), (1, 1, 1.0 / 8.0), (0, 2, 1.0 / 8.0)],
            DitherMode::Jarvis => &[
                (1, 0, 7.0 / 48.0), (2, 0, 5.0 / 48.0),
                (-2, 1, 3.0 / 48.0), (-1, 1, 5.0 / 48.0), (0, 1, 7.0 / 48.0), (1, 1, 5.0 / 48.0), (2, 1, 3.0 / 48.0),
                (-2, 2, 1.0 / 48.0), (-1, 2, 3.0 / 48.0), (0, 2, 5.0 / 48.0), (1, 2, 3.0 / 48.0), (2, 2, 1.0 / 48.0),
            ],
            DitherMode::Stucki => &[
                (1, 0, 8.0 / 42.0), (2, 0, 4.0 / 42.0),
                (-2, 1, 2.0 / 42.0), (-1, 1, 4.0 / 42.0), (0, 1, 8.0 / 42.0), (1, 1, 4.0 / 42.0), (2, 1, 2.0 / 42.0),
                (-2, 2, 1.0 / 42.0), (-1, 2, 2.0 / 42.0), (0, 2, 4.0 / 42.0), (1, 2, 2.0 / 42.0), (2, 2, 1.0 / 42.0),
            ],
            DitherMode::Burkes => &[
                (1, 0, 8.0 / 32.0), (2, 0, 4.0 / 32.0),
                (-2, 1, 2.0 / 32.0), (-1, 1, 4.0 / 32.0), (0, 1, 8.0 / 32.0), (1, 1, 4.0 / 32.0), (2, 1, 2.0 / 32.0),
            ],
            DitherMode::Sierra3 => &[
                (1, 0, 5.0 / 32.0), (2, 0, 3.0 / 32.0),
                (-2, 1, 2.0 / 32.0), (-1, 1, 4.0 / 32.0), (0, 1, 5.0 / 32.0), (1, 1, 4.0 / 32.0), (2, 1, 2.0 / 32.0),
                (-1, 2, 2.0 / 32.0), (0, 2, 3.0 / 32.0), (1, 2, 2.0 / 32.0),
            ],
            DitherMode::Sierra2 => &[
                (1, 0, 4.0 / 16.0), (2, 0, 3.0 / 16.0),
                (-2, 1, 1.0 / 16.0), (-1, 1, 2.0 / 16.0), (0, 1, 3.0 / 16.0), (1, 1, 2.0 / 16.0), (2, 1, 1.0 / 16.0),
            ],
            DitherMode::SierraLite => &[(1, 0, 2.0 / 4.0), (-1, 1, 1.0 / 4.0), (0, 1, 1.0 / 4.0)],
            _ => &[],
        };
        let bayer_size = match mode {
            DitherMode::Bayer2 => 2,
            DitherMode::Bayer4 => 4,
            DitherMode::Bayer8 => 8,
            DitherMode::Bayer16 => 16,
            _ => 0,
        };
        let bayer = if bayer_size > 0 { bayer_matrix(bayer_size) } else { Vec::new() };
        for y in 0..h {
            for x in 0..w {
                let idx = y * w + x;
                let old = buf[idx];
                let new = match mode {
                    DitherMode::Bayer2 | DitherMode::Bayer4 | DitherMode::Bayer8 | DitherMode::Bayer16 => {
                        let n = bayer_size as f32;
                        let t = (bayer[y % bayer_size][x % bayer_size] as f32 / (n * n) - 0.5) * (255.0 / levels as f32);
                        Self::quantize_pixel([old[0] + t, old[1] + t, old[2] + t], palette, levels)
                    }
                    DitherMode::Clustered => {
                        // Ponto aglomerado: o limiar cresce com a distância ao centro da célula 8x8
                        let dx = (x % 8) as f32 - 3.5;
                        let dy = (y % 8) as f32 - 3.5;
                        let dist = (dx * dx + dy * dy).sqrt() / 4.95;
                        let t = (dist - 0.5) * (255.0 / levels as f32);
                        Self::quantize_pixel([old[0] + t, old[1] + t, old[2] + t], palette, levels)
                    }
                    DitherMode::RandomNoise => {
                        let hh = (x.wrapping_mul(374761393).wrapping_add(y.wrapping_mul(668265263)) ^ 0x5bf03635).wrapping_mul(2246822519);
                        let t = ((hh >> 24) as f32 / 255.0 - 0.5) * (255.0 / levels as f32);
                        Self::quantize_pixel([old[0] + t, old[1] + t, old[2] + t], palette, levels)
                    }
                    _ => Self::quantize_pixel(old, palette, levels),
                };
                out.put_pixel(x as u32, y as u32, Rgba([new[0].clamp(0.0, 255.0) as u8, new[1].clamp(0.0, 255.0) as u8, new[2].clamp(0.0, 255.0) as u8, src.get_pixel(x as u32, y as u32)[3]]));
                let err = [old[0] - new[0], old[1] - new[1], old[2] - new[2]];
                for (dx, dy, div) in kernel {
                    let (nx, ny) = (x as isize + dx, y as isize + dy);
                    if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                        let nidx = ny as usize * w + nx as usize;
                        for i in 0..3 {
                            buf[nidx][i] += err[i] * div;
                        }
                    }
                }
            }
        }
        self.set_active(out);
        self.status = format!("Dithering {} aplicado.", mode.name());
    }

    // ================= TRANSFORMAÇÃO LIVRE (Ctrl+T) =================
    fn start_transform(&mut self) {
        if self.layers.is_empty() {
            return;
        }
        self.push_undo();
        let img = self.active_image().clone();
        let (w, h) = (img.width() as i32, img.height() as i32);
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, -1, -1);
        for (x, y, px) in img.enumerate_pixels() {
            if px[3] > 0 {
                x0 = x0.min(x as i32);
                y0 = y0.min(y as i32);
                x1 = x1.max(x as i32);
                y1 = y1.max(y as i32);
            }
        }
        // bbox em coordenadas da IMAGEM da camada (p/ recortar o conteúdo);
        // o retângulo de transformação fica em coordenadas da TELA.
        let (lx0, ly0, lx1, ly1) = if x1 < 0 { (0, 0, w, h) } else { (x0, y0, x1 + 1, y1 + 1) };
        let mut crop = RgbaImage::new((lx1 - lx0).max(1) as u32, (ly1 - ly0).max(1) as u32);
        for y in ly0..ly1 {
            for x in lx0..lx1 {
                crop.put_pixel((x - lx0) as u32, (y - ly0) as u32, *img.get_pixel(x as u32, y as u32));
            }
        }
        let (ox, oy) = self.active_offset();
        let bbox = (lx0 + ox, ly0 + oy, lx1 + ox, ly1 + oy);
        self.transform_snapshot = Some(self.layers.clone());
        // Base p/ aplicar: TUDO igual, menos a camada ativa apagada.
        // Sem isso a imagem original ficava no fundo e a redimensionada
        // aparecia por cima dela (o "coiso no fundo" do print).
        let mut base = self.layers.clone();
        let bidx = self.active_layer.min(base.len() - 1);
        for px in base[bidx].image.pixels_mut() {
            *px = Rgba([0, 0, 0, 0]);
        }
        self.transform_base = Some(base);
        self.transform_crop = Some(crop);
        self.transform_crop_rect = bbox;
        self.transform_rect = bbox;
        self.transform_active = true;
        self.status = "Transformação livre: arraste para mover, puxe os cantos para redimensionar, Shift mantém a proporção, Enter confirma, Esc cancela.".to_string();
    }

    fn apply_transform_rect(&mut self, rect: (i32, i32, i32, i32)) {
        let (Some(snap), Some(crop)) = (self.transform_base.clone(), self.transform_crop.clone()) else {
            return;
        };
        self.layers = snap;
        let (x0, y0, x1, y1) = rect;
        let (rw, rh) = ((x1 - x0).max(1), (y1 - y0).max(1));
        let (cw, ch) = (crop.width() as i32, crop.height() as i32);
        let idx = self.active_layer.min(self.layers.len() - 1);
        // A camada cresce p/ caber o retângulo (ele pode sair da tela);
        // sem isso, escalar pra fora da tela cortava o conteúdo.
        {
            let layer = &mut self.layers[idx];
            let (lw, lh) = (layer.image.width() as i32, layer.image.height() as i32);
            let (mut rx0, mut ry0) = (layer.offset.0, layer.offset.1);
            let (mut rx1, mut ry1) = (layer.offset.0 + lw, layer.offset.1 + lh);
            rx0 = rx0.min(x0);
            ry0 = ry0.min(y0);
            rx1 = rx1.max(x1);
            ry1 = ry1.max(y1);
            let mut grown = RgbaImage::new((rx1 - rx0).max(1) as u32, (ry1 - ry0).max(1) as u32);
            image::imageops::overlay(&mut grown, &layer.image, (layer.offset.0 - rx0) as i64, (layer.offset.1 - ry0) as i64);
            layer.image = grown;
            layer.offset = (rx0, ry0);
        }
        let (ox, oy) = self.layers[idx].offset;
        for y in 0..rh {
            for x in 0..rw {
                let sx = (x * cw / rw).clamp(0, cw - 1);
                let sy = (y * ch / rh).clamp(0, ch - 1);
                let px = *crop.get_pixel(sx as u32, sy as u32);
                let (tx, ty) = (x0 + x - ox, y0 + y - oy);
                if Self::img_in_bounds(&self.layers[idx].image, tx, ty) {
                    self.layers[idx].image.put_pixel(tx as u32, ty as u32, px);
                }
            }
        }
        self.transform_rect = rect;
        self.texture_dirty = true;
    }

    fn commit_transform(&mut self) {
        self.transform_active = false;
        self.transform_snapshot = None;
        self.transform_base = None;
        self.transform_crop = None;
        self.transform_handle = None;
        self.texture_dirty = true;
        self.status = "Transformação aplicada.".to_string();
    }

    fn cancel_transform(&mut self) {
        if let Some(snap) = self.transform_snapshot.take() {
            self.layers = snap;
        }
        self.transform_base = None;
        self.transform_active = false;
        self.transform_crop = None;
        self.transform_handle = None;
        self.texture_dirty = true;
        self.status = "Transformação cancelada.".to_string();
    }

    // ================= COPIAR / COLAR IMAGEM (área de transferência) =================
    fn copy_to_clipboard(&mut self) {
        self.sync_canvas();
        let img: RgbaImage = if let Some((x0, y0, x1, y1)) = self.selection {
            let (w, h) = ((x1 - x0 + 1).max(1), (y1 - y0 + 1).max(1));
            let mut out = RgbaImage::new(w as u32, h as u32);
            for y in 0..h {
                for x in 0..w {
                    if self.in_bounds(x0 + x, y0 + y) {
                        out.put_pixel(x as u32, y as u32, *self.canvas.get_pixel((x0 + x) as u32, (y0 + y) as u32));
                    }
                }
            }
            out
        } else {
            self.canvas.clone()
        };
        let mut cb = match arboard::Clipboard::new() {
            Ok(c) => c,
            Err(e) => {
                self.status = format!("Não consegui abrir a área de transferência: {}", e);
                return;
            }
        };
        let data = arboard::ImageData {
            width: img.width() as usize,
            height: img.height() as usize,
            bytes: std::borrow::Cow::Owned(img.into_raw()),
        };
        match cb.set_image(data) {
            Ok(()) => self.status = "Imagem copiada para a área de transferência.".to_string(),
            Err(e) => self.status = format!("Não consegui copiar: {}", e),
        }
    }

    fn paste_from_clipboard(&mut self) {
        let mut cb = match arboard::Clipboard::new() {
            Ok(c) => c,
            Err(e) => {
                self.status = format!("Não consegui abrir a área de transferência: {}", e);
                return;
            }
        };
        // 1) Imagem em si (Print Screen, "Copiar imagem" do navegador, Ctrl+C no Paint)
        match cb.get_image() {
            Ok(img) if img.width > 0 && img.height > 0 => {
                let n = img.width * img.height;
                if img.bytes.len() >= n * 4 {
                    let mut pasted = RgbaImage::new(img.width as u32, img.height as u32);
                    for (i, px) in pasted.pixels_mut().enumerate() {
                        let o = i * 4;
                        *px = Rgba([img.bytes[o], img.bytes[o + 1], img.bytes[o + 2], img.bytes[o + 3]]);
                    }
                    self.paste_rgba(pasted);
                    return;
                }
                if img.bytes.len() >= n * 3 {
                    // Alguns programas entregam RGB sem alfa
                    let mut pasted = RgbaImage::new(img.width as u32, img.height as u32);
                    for (i, px) in pasted.pixels_mut().enumerate() {
                        let o = i * 3;
                        *px = Rgba([img.bytes[o], img.bytes[o + 1], img.bytes[o + 2], 255]);
                    }
                    self.paste_rgba(pasted);
                    return;
                }
            }
            Ok(_) => {}
            Err(e) => {
                // Guarda o erro para mostrar se nada mais funcionar
                self.status = format!("clipboard imagem: {}", e);
            }
        }
        // 2) [Windows] Leitura nativa da área de transferência: PNG, DIBV5 e
        //    DIB. O arboard desiste se o PNG estiver presente mas inválido e
        //    nem olha para o DIB (formato que o Firefox entrega). Aqui a gente
        //    tenta todos, um por um — é o que faz o "Copiar imagem" do
        //    Pinterest funcionar no Chrome, Edge e Firefox.
        #[cfg(windows)]
        {
            match win_clipboard::read_image() {
                Ok(img) => {
                    self.paste_rgba(img);
                    return;
                }
                Err(e) => {
                    self.status = format!("clipboard windows: {}", e);
                }
            }
            // 3) [Windows] O navegador também coloca o HTML com o <img> da
            //    imagem copiada (ex.: https://i.pinimg.com/...). Se o bitmap
            //    falhou, baixa a imagem direto da URL e cola.
            if let Some(url) = win_clipboard::read_html_image_url() {
                self.status = format!("Baixando imagem do Pinterest: {}", url);
                match download_image(&url) {
                    Ok(img) => {
                        self.paste_rgba(img);
                        return;
                    }
                    Err(e) => {
                        self.status = format!("Achei a imagem do Pinterest ({}), mas o download falhou: {}. Salve a imagem e arraste o arquivo para dentro da janela.", url, e);
                        return;
                    }
                }
            }
        }
        // 4) Arquivo copiado no Explorer (Ctrl+C num .jpg/.png): vem um caminho, não a imagem
        if let Ok(text) = cb.get_text() {
            for line in text.lines() {
                let clean = line.trim().trim_matches('"').trim_start_matches("file://").trim_start_matches("file:");
                let path = std::path::Path::new(clean);
                if path.is_file() {
                    self.paste_image_file(path);
                    return;
                }
            }
        }
        self.status = "Não achei imagem para colar. No Pinterest: botão direito na imagem > Copiar imagem, depois Ctrl+V aqui. Se não colar, salve a imagem e arraste o arquivo para dentro da janela.".to_string();
    }

    fn commit_selection_move(&mut self) {
        // Cola a seleção flutuante na posição atual e limpa o estado.
        if let (Some(img), Some((x0, y0, _, _))) = (self.selection_img.take(), self.selection) {
            for (dx, dy, p) in img.enumerate_pixels() {
                let x = x0 + dx as i32;
                let y = y0 + dy as i32;
                if self.in_bounds(x, y) && (!self.selection_masked || p[3] > 0) {
                    self.set_px(x, y, *p);
                }
            }
        }
        self.selection = None;
        self.selection_origin = None;
        self.selection_moving = false;
        self.selection_masked = false;
        self.texture_dirty = true;
    }

    fn canvas_pos(&self, rect: egui::Rect, pointer: egui::Pos2) -> (i32, i32) {
        let p = pointer - rect.min;
        (
            (p.x / self.zoom).floor() as i32,
            (p.y / self.zoom).floor() as i32,
        )
    }

    /// Um botão quadrado 32x32 da barra de ferramentas (ícone vetorial).
    fn tool_button(&mut self, ui: &mut egui::Ui, t: Tool) {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::click());
        let painter = ui.painter_at(rect);
        let selected = self.tool == t;
        let bg = if selected {
            Color32::from_rgb(0x8B, 0x35, 0xC8)
        } else if resp.hovered() {
            Color32::from_rgb(0x48, 0x48, 0x48)
        } else {
            Color32::TRANSPARENT
        };
        painter.rect_filled(rect, 2.0, bg);
        let icon_color = if selected {
            Color32::WHITE
        } else {
            match t {
                Tool::Glitch | Tool::RgbSplitBrush | Tool::PixelSortBrush | Tool::DisplaceBrush | Tool::CloneGlitch | Tool::WarpBrush => {
                    Color32::from_rgb(0xC4, 0x4A, 0xFF)
                }
                Tool::GrungeBrush | Tool::NoiseBrush | Tool::DitherBrush => {
                    Color32::from_rgb(0x35, 0xDD, 0xEB)
                }
                _ => Color32::from_rgb(0xD4, 0xD4, 0xD4),
            }
        };
        Self::draw_tool_icon(&painter, rect, t, icon_color);
        if resp.clicked() {
            self.tool = t;
            self.status = format!("Ferramenta: {}.", t.name());
        }
        let _ = resp.on_hover_text(t.name());
    }

    /// Um grupo da barra de ferramentas (título + grade 2 colunas).
    fn tool_group(&mut self, ui: &mut egui::Ui, id: &str, label: Option<&str>, tools: &[Tool]) {
        if let Some(l) = label {
            ui.label(l);
        }
        egui::Grid::new(id).num_columns(2).spacing([4.0, 4.0]).show(ui, |ui| {
            for (i, t) in tools.iter().enumerate() {
                self.tool_button(ui, *t);
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
    }

    /// Desenha o ícone de uma ferramenta com o painter (vetor, estilo
    /// Photoshop — nada de emoji). `rect` é a área do botão (32x32).
    fn draw_tool_icon(painter: &egui::Painter, rect: egui::Rect, tool: Tool, color: egui::Color32) {
        let r = rect.shrink(6.0);
        let c = r.center();
        let s = egui::Stroke::new(1.5_f32, color);
        let v = |dx: f32, dy: f32| egui::Pos2::new(c.x + dx, c.y + dy);
        let arrow = |p: &egui::Painter, from: egui::Pos2, to: egui::Pos2| {
            p.line_segment([from, to], s);
            let d = (to - from).normalized();
            let perp = egui::Vec2::new(-d.y, d.x);
            p.line_segment([to, to - d * 3.0 + perp * 2.5], s);
            p.line_segment([to, to - d * 3.0 - perp * 2.5], s);
        };
        match tool {
            Tool::Select => Self::draw_dashed_rect(painter, r, s),
            Tool::Lasso => {
                painter.circle_stroke(v(-2.0, -2.0), 6.0, s);
                painter.line_segment([v(3.0, 3.0), v(8.0, 8.0)], s);
            }
            Tool::MagicWand => {
                painter.line_segment([v(-6.0, 6.0), v(3.0, -3.0)], s);
                painter.line_segment([v(2.0, -5.0), v(8.0, -5.0)], s);
                painter.line_segment([v(5.0, -8.0), v(5.0, -2.0)], s);
            }
            Tool::Move => {
                arrow(painter, c, v(0.0, -9.0));
                arrow(painter, c, v(0.0, 9.0));
                arrow(painter, c, v(-9.0, 0.0));
                arrow(painter, c, v(9.0, 0.0));
            }
            Tool::Crop => {
                for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                    let (x0, y0) = (c.x + sx * 9.0, c.y + sy * 9.0);
                    painter.line_segment(
                        [egui::Pos2::new(x0 - sx * 6.0, y0), egui::Pos2::new(x0, y0)],
                        s,
                    );
                    painter.line_segment(
                        [egui::Pos2::new(x0, y0 - sy * 6.0), egui::Pos2::new(x0, y0)],
                        s,
                    );
                }
            }
            Tool::Pencil => {
                painter.line_segment([v(-7.0, 7.0), v(6.0, -6.0)], egui::Stroke::new(2.0_f32, color));
                painter.circle_filled(v(-7.0, 7.0), 2.0, color);
            }
            Tool::Brush => {
                painter.circle_filled(v(0.0, 4.0), 4.5, color);
                painter.line_segment([v(0.0, -8.0), v(-4.0, 2.0)], s);
                painter.line_segment([v(0.0, -8.0), v(4.0, 2.0)], s);
            }
            Tool::Eraser => {
                painter.add(egui::Shape::convex_polygon(
                    vec![v(-6.0, -2.0), v(2.0, -8.0), v(8.0, -1.0), v(0.0, 5.0)],
                    Color32::TRANSPARENT,
                    s,
                ));
            }
            Tool::Fill => {
                painter.add(egui::Shape::convex_polygon(
                    vec![v(-7.0, -1.0), v(7.0, -1.0), v(4.0, 8.0), v(-4.0, 8.0)],
                    Color32::TRANSPARENT,
                    s,
                ));
                painter.circle_filled(v(5.0, -6.0), 2.0, color);
            }
            Tool::Picker => {
                painter.line_segment([v(3.0, -3.0), v(-7.0, 7.0)], s);
                painter.circle_stroke(v(5.0, -5.0), 3.0, s);
            }
            Tool::NoiseBrush => {
                for (dx, dy) in [(-7.0, -6.0), (-3.0, -7.0), (1.0, -6.0), (5.0, -7.0), (-6.0, -2.0), (-2.0, -3.0), (2.0, -2.0), (6.0, -3.0), (-7.0, 2.0), (-3.0, 1.0), (1.0, 2.0), (5.0, 1.0), (-5.0, 6.0), (0.0, 6.0), (6.0, 6.0)] {
                    painter.circle_filled(v(dx, dy), 1.0, color);
                }
            }
            Tool::Line => {
                painter.line_segment([v(-8.0, 8.0), v(8.0, -8.0)], egui::Stroke::new(2.0_f32, color));
            }
            Tool::Shapes => {
                // Estrela de 5 pontas
                let mut pts = vec![];
                for i in 0..10 {
                    let ang = -std::f64::consts::FRAC_PI_2 + i as f64 * std::f64::consts::PI / 5.0;
                    let rr = if i % 2 == 0 { 8.0 } else { 3.5 };
                    pts.push(egui::Pos2::new(c.x + rr as f32 * ang.cos() as f32, c.y + rr as f32 * ang.sin() as f32));
                }
                for w in pts.windows(2) {
                    painter.line_segment([w[0], w[1]], s);
                }
                painter.line_segment([pts[9], pts[0]], s);
            }
            Tool::EllipseSelect => {
                painter.add(egui::Shape::ellipse_stroke(c, egui::vec2(8.0, 6.0), s));
                painter.line_segment([v(-8.0, 0.0), v(-5.0, 0.0)], s);
                painter.line_segment([v(5.0, 0.0), v(8.0, 0.0)], s);
            }
            Tool::PolyLasso => {
                painter.add(egui::Shape::convex_polygon(
                    vec![v(0.0, -8.0), v(8.0, 6.0), v(-8.0, 6.0)],
                    Color32::TRANSPARENT,
                    s,
                ));
                painter.circle_filled(v(0.0, -8.0), 1.8, color);
            }
            Tool::QuickSelect => {
                painter.circle_stroke(c, 7.0, s);
                painter.circle_filled(c, 2.0, color);
            }
            Tool::ObjectSelect => {
                painter.rect_stroke(egui::Rect::from_min_max(v(-7.0, -7.0), v(7.0, 7.0)), 0.0, s, egui::StrokeKind::Middle);
                painter.circle_filled(c, 2.0, color);
            }
            Tool::HealingBrush => {
                painter.circle_stroke(c, 7.0, s);
                painter.line_segment([v(-3.0, 0.0), v(3.0, 0.0)], s);
                painter.line_segment([v(0.0, -3.0), v(0.0, 3.0)], s);
            }
            Tool::HistoryBrush => {
                let pts = [v(-7.0, 5.0), v(-7.0, -4.0), v(7.0, -4.0)];
                for w in pts.windows(2) {
                    painter.line_segment([w[0], w[1]], s);
                }
                painter.line_segment([v(7.0, -4.0), v(4.0, -4.0)], s);
                painter.line_segment([v(7.0, -4.0), v(7.0, -1.0)], s);
                painter.circle_filled(v(0.0, 5.0), 2.0, color);
            }
            Tool::Sponge => {
                painter.rect_stroke(egui::Rect::from_min_max(v(-7.0, -5.0), v(7.0, 6.0)), 2.0, s, egui::StrokeKind::Middle);
                for (dx, dy) in [(-3.0, -1.0), (3.0, -2.0), (0.0, 3.0)] {
                    painter.circle_filled(v(dx, dy), 1.2, color);
                }
            }
            Tool::VerticalText => {
                painter.text(v(-2.0, -3.0), egui::Align2::CENTER_CENTER, "T", egui::FontId::new(13.0, egui::FontFamily::Proportional), color);
                painter.line_segment([v(5.0, -7.0), v(5.0, 7.0)], s);
                painter.line_segment([v(5.0, 7.0), v(2.5, 4.5)], s);
                painter.line_segment([v(5.0, 7.0), v(7.5, 4.5)], s);
            }
            Tool::PathSelect => {
                painter.line_segment([v(-7.0, 6.0), v(0.0, -6.0)], s);
                painter.line_segment([v(0.0, -6.0), v(7.0, 6.0)], s);
                painter.rect_stroke(egui::Rect::from_center_size(v(-7.0, 6.0), egui::vec2(4.0, 4.0)), 0.0, s, egui::StrokeKind::Middle);
                painter.rect_stroke(egui::Rect::from_center_size(v(7.0, 6.0), egui::vec2(4.0, 4.0)), 0.0, s, egui::StrokeKind::Middle);
            }
            Tool::RgbSplitBrush => {
                for dx in [-4.0, 0.0, 4.0] {
                    painter.rect_stroke(egui::Rect::from_min_max(v(dx - 2.0, -7.0), v(dx + 2.0, 7.0)), 0.0, s, egui::StrokeKind::Middle);
                }
            }
            Tool::PixelSortBrush => {
                for (i, len) in [3.0, 6.0, 9.0, 12.0].iter().enumerate() {
                    let y = -6.0 + i as f32 * 4.0;
                    painter.line_segment([v(-8.0, y), v(-8.0 + *len, y)], s);
                }
            }
            Tool::DisplaceBrush => {
                let pts = [v(-8.0, 3.0), v(-4.0, -3.0), v(0.0, 3.0), v(4.0, -3.0), v(8.0, 3.0)];
                for w in pts.windows(2) {
                    painter.line_segment([w[0], w[1]], s);
                }
            }
            Tool::DitherBrush => {
                painter.rect_stroke(egui::Rect::from_min_max(v(-7.0, -7.0), v(7.0, 7.0)), 0.0, s, egui::StrokeKind::Middle);
                painter.rect_filled(egui::Rect::from_min_max(v(-7.0, -7.0), v(0.0, 0.0)), 0.0, color);
                painter.rect_filled(egui::Rect::from_min_max(v(0.0, 0.0), v(7.0, 7.0)), 0.0, color);
            }
            Tool::CloneGlitch => {
                painter.circle_stroke(v(-2.0, 2.0), 5.0, s);
                let pts = [v(3.0, -8.0), v(0.0, -2.0), v(4.0, -2.0), v(1.0, 4.0)];
                for w in pts.windows(2) {
                    painter.line_segment([w[0], w[1]], s);
                }
            }
            Tool::WarpBrush => {
                let pts = [v(-8.0, -5.0), v(-3.0, -7.0), v(3.0, -5.0), v(8.0, 0.0)];
                for w in pts.windows(2) {
                    painter.line_segment([w[0], w[1]], s);
                }
                painter.line_segment([v(8.0, 0.0), v(5.0, -1.0)], s);
                painter.line_segment([v(8.0, 0.0), v(5.5, 2.5)], s);
            }
            Tool::Glitch => {
                let pts = [v(2.0, -9.0), v(-4.0, 1.0), v(0.0, 1.0), v(-2.0, 9.0), v(5.0, -2.0), v(1.0, -2.0)];
                for w in pts.windows(2) {
                    painter.line_segment([w[0], w[1]], s);
                }
            }
            Tool::GrungeBrush => {
                painter.circle_filled(c, 4.0, color);
                for (dx, dy) in [(-7.0, -5.0), (5.0, -7.0), (8.0, 2.0), (-6.0, 6.0), (2.0, 8.0)] {
                    painter.circle_filled(v(dx, dy), 1.5, color);
                }
            }
            Tool::Pen => {
                painter.add(egui::Shape::convex_polygon(
                    vec![v(0.0, -8.0), v(5.0, -1.0), v(0.0, 6.0), v(-5.0, -1.0)],
                    Color32::TRANSPARENT,
                    s,
                ));
                painter.line_segment([v(2.0, -6.0), v(8.0, -8.0)], s);
            }
            Tool::CloneStamp => {
                painter.circle_stroke(v(-3.0, 3.0), 5.0, s);
                painter.line_segment([v(1.0, -1.0), v(7.0, -7.0)], s);
                painter.circle_filled(v(7.0, -7.0), 1.5, color);
            }
            Tool::Gradient => {
                painter.rect_stroke(r, 0.0, s, egui::StrokeKind::Middle);
                for i in 0..3 {
                    let x0 = r.left() + 1.0 + i as f32 * (r.width() - 2.0) / 3.0;
                    let x1 = r.left() + 1.0 + (i + 1) as f32 * (r.width() - 2.0) / 3.0;
                    painter.rect_filled(
                        egui::Rect::from_min_max(
                            egui::Pos2::new(x0, r.top() + 1.0),
                            egui::Pos2::new(x1, r.bottom() - 1.0),
                        ),
                        0.0,
                        Color32::from_gray((80 + i * 70) as u8),
                    );
                }
            }
            Tool::Blur => {
                painter.circle_stroke(c, 7.0, s);
                painter.circle_stroke(c, 3.0, s);
            }
            Tool::Sharpen => {
                painter.add(egui::Shape::convex_polygon(
                    vec![v(0.0, -8.0), v(7.0, 0.0), v(0.0, 8.0), v(-7.0, 0.0)],
                    Color32::TRANSPARENT,
                    s,
                ));
                painter.circle_filled(c, 1.5, color);
            }
            Tool::Smudge => {
                let pts = [v(-8.0, 4.0), v(-4.0, -3.0), v(0.0, 4.0), v(4.0, -3.0), v(8.0, 4.0)];
                for w in pts.windows(2) {
                    painter.line_segment([w[0], w[1]], s);
                }
            }
            Tool::Dodge => {
                painter.circle_stroke(c, 5.0, s);
                for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                    painter.line_segment([v(sx * 7.0, sy * 7.0), v(sx * 9.5, sy * 9.5)], s);
                }
            }
            Tool::Burn => {
                painter.circle_stroke(c, 7.0, s);
                painter.circle_filled(v(3.0, 3.0), 3.0, color);
            }
            Tool::Text => {
                painter.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    "T",
                    egui::FontId::new(17.0, egui::FontFamily::Proportional),
                    color,
                );
            }
            Tool::Hand => {
                for (dx, top) in [(-6.0, -6.0), (-2.0, -8.0), (2.0, -7.0), (6.0, -5.0)] {
                    painter.line_segment([v(dx, top), v(dx, 1.0)], s);
                }
                painter.rect_stroke(
                    egui::Rect::from_min_max(v(-7.0, 1.0), v(7.0, 8.0)),
                    2.0,
                    s,
                    egui::StrokeKind::Middle,
                );
            }
            Tool::ZoomTool => {
                painter.circle_stroke(v(-2.0, -2.0), 6.0, s);
                painter.line_segment([v(2.5, 2.5), v(8.0, 8.0)], egui::Stroke::new(2.0_f32, color));
            }
        }
    }

    /// Retângulo tracejado (ícone da Seleção).
    fn draw_dashed_rect(painter: &egui::Painter, r: egui::Rect, s: egui::Stroke) {
        let (dash, gap) = (3.0, 2.0);
        let mut x = r.left();
        while x < r.right() {
            let x2 = (x + dash).min(r.right());
            painter.line_segment([egui::Pos2::new(x, r.top()), egui::Pos2::new(x2, r.top())], s);
            painter.line_segment([egui::Pos2::new(x, r.bottom()), egui::Pos2::new(x2, r.bottom())], s);
            x += dash + gap;
        }
        let mut y = r.top();
        while y < r.bottom() {
            let y2 = (y + dash).min(r.bottom());
            painter.line_segment([egui::Pos2::new(r.left(), y), egui::Pos2::new(r.left(), y2)], s);
            painter.line_segment([egui::Pos2::new(r.right(), y), egui::Pos2::new(r.right(), y2)], s);
            y += dash + gap;
        }
    }

    fn update_texture(&mut self, ctx: &egui::Context) {
        // A textura da tela usa a prévia de sobreposição (se houver);
        // salvar/copiar usam flatten() sem prévia.
        let flat = self.flatten_with(self.blend_preview);
        self.canvas = flat.clone();
        // Prévia de canal (aba Canais): só na exibição, nunca no salvar.
        if let Some(c) = self.channel_preview {
            for px in self.canvas.pixels_mut() {
                let v = px[c];
                px[0] = v;
                px[1] = v;
                px[2] = v;
            }
        }
        let (w, h) = (self.canvas.width(), self.canvas.height());
        let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], self.canvas.as_raw());
        match &mut self.texture {
            Some(t) => t.set(img, TextureOptions::NEAREST),
            None => {
                self.texture = Some(ctx.load_texture("canvas", img, TextureOptions::NEAREST));
            }
        }
        // Contorno da camada ativa: bbox do conteúdo (pixels opacos),
        // em coords da tela (imagem + offset). Recalculado só quando a
        // textura é refeita (edições, troca de camada, mover).
        self.active_layer_bbox = {
            let idx = self.active_layer.min(self.layers.len().saturating_sub(1));
            self.layers.get(idx).and_then(|l| {
                let (mut x0, mut y0) = (i32::MAX, i32::MAX);
                let (mut x1, mut y1) = (i32::MIN, i32::MIN);
                for (x, y, px) in l.image.enumerate_pixels() {
                    if px[3] > 0 {
                        x0 = x0.min(x as i32);
                        y0 = y0.min(y as i32);
                        x1 = x1.max(x as i32);
                        y1 = y1.max(y as i32);
                    }
                }
                if x1 == i32::MIN {
                    None
                } else {
                    Some((x0 + l.offset.0, y0 + l.offset.1, x1 + l.offset.0, y1 + l.offset.1))
                }
            })
        };
        self.rebuild_layer_thumbs(ctx, &flat);
        self.texture_dirty = false;
    }

    /// Reduz uma imagem p/ no máximo `max_side` px no lado maior
    /// (amostragem nearest — barato, pois itera só os pixels de saída).
    fn downscale_thumb(img: &RgbaImage, max_side: u32) -> egui::ColorImage {
        let (w, h) = (img.width().max(1), img.height().max(1));
        let scale = (max_side as f32 / w.max(h) as f32).min(1.0);
        let (tw, th) = (((w as f32 * scale) as u32).max(1), ((h as f32 * scale) as u32).max(1));
        let mut px = Vec::with_capacity((tw * th * 4) as usize);
        for y in 0..th {
            for x in 0..tw {
                let sx = ((x as f32 / scale) as u32).min(w - 1);
                let sy = ((y as f32 / scale) as u32).min(h - 1);
                px.extend_from_slice(&img.get_pixel(sx, sy).0);
            }
        }
        egui::ColorImage::from_rgba_unmultiplied([tw as usize, th as usize], &px)
    }

    /// Refaz as miniaturas das camadas, a prévia da camada ativa e as
    /// miniaturas dos canais. Roda junto com a textura da tela (barato:
    /// as miniaturas são pequenas).
    fn rebuild_layer_thumbs(&mut self, ctx: &egui::Context, flat: &RgbaImage) {
        self.layer_thumbs = self
            .layers
            .iter()
            .enumerate()
            .map(|(i, l)| {
                ctx.load_texture(
                    format!("layer_thumb_{}", i),
                    Self::downscale_thumb(&l.image, 36),
                    egui::TextureOptions::NEAREST,
                )
            })
            .collect();
        let idx = self.active_layer.min(self.layers.len().saturating_sub(1));
        self.layer_preview_tex = self.layers.get(idx).map(|l| {
            ctx.load_texture(
                "layer_preview",
                Self::downscale_thumb(&l.image, 200),
                egui::TextureOptions::NEAREST,
            )
        });
        // Canais: RGB + R, G, B em cinza (do achatado).
        self.channel_thumbs = (0..4)
            .map(|c| {
                let mut thumb = Self::downscale_thumb(flat, 48);
                if c < 3 {
                    for p in thumb.pixels.iter_mut() {
                        *p = egui::Color32::from_gray(p[c]);
                    }
                }
                ctx.load_texture(
                    format!("channel_thumb_{}", c),
                    thumb,
                    egui::TextureOptions::NEAREST,
                )
            })
            .collect();
        self.preview_active = self.active_layer;
    }

    /// Índice final p/ onde a camada arrastada vai cair, pela posição do
    /// mouse sobre as linhas do painel (a linha é o "vazio" entre duas
    /// linhas: a camada cai ACIMA da primeira linha cujo centro está
    /// abaixo do mouse). None = soltar no mesmo lugar.
    fn layer_drop_target(&self, from: usize, pointer_y: f32) -> Option<usize> {
        let rows = &self.layer_row_rects;
        if rows.is_empty() {
            return None;
        }
        let mut b: Option<usize> = None;
        for (idx, r) in rows {
            if pointer_y < r.center().y {
                b = Some(*idx);
                break;
            }
        }
        let n = self.layers.len();
        let f = match b {
            None => 0,
            Some(bi) if bi == from => return None,
            Some(bi) if from < bi => (bi + 1).min(n - 1),
            Some(bi) => bi,
        };
        if f == from {
            None
        } else {
            Some(f)
        }
    }

    /// Altura (y) da linha de inserção p/ o mouse atual.
    fn layer_drop_line_y(&self, pointer_y: f32) -> Option<f32> {
        let rows = &self.layer_row_rects;
        if rows.is_empty() {
            return None;
        }
        for (_, r) in rows {
            if pointer_y < r.center().y {
                return Some(r.top());
            }
        }
        Some(rows.last().unwrap().1.bottom())
    }

    fn open_image_path(&mut self, path: &std::path::Path) {
        match image::open(path) {
            Ok(img) => {
                let rgba = img.to_rgba8();
                if rgba.width() > 8000 || rgba.height() > 8000 {
                    self.status = "Imagem muito grande (máx. 8000x8000).".to_string();
                    return;
                }
                self.push_undo();
                // A tela passa a ter o tamanho da imagem — sem isso o flatten
                // lia pixels fora da tela e o app crashava (o bug do .jpg).
                self.canvas = RgbaImage::new(rgba.width(), rgba.height());
                self.dirty = false;
                self.layers = vec![Layer {
                    name: "Fundo".to_string(),
                    image: rgba,
                    visible: true,
                    opacity: 1.0,
                    fill: 1.0,
                    blend: BlendMode::Normal,
                    offset: (0, 0),
                    locked: false,
                }];
                self.active_layer = 0;
                self.selection = None;
                self.selection_img = None;
                self.file_path = Some(path.to_path_buf());
                self.texture_dirty = true;
                self.refresh_versions();
                self.status = format!("Aberto: {}", path.display());
            }
            Err(e) => self.status = format!("Não consegui abrir {}: {}", path.display(), e),
        }
    }

    fn open_file(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter(
                "Imagens",
                &["png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "tga", "qoi", "pnm", "pbm", "pgm", "ppm", "dds"],
            )
            .pick_file()
        {
            self.open_image_path(&path);
        }
    }

    // Cola uma imagem já decodificada como camada nova "Colado", centralizada
    // (reduz mantendo a proporção se for maior que a tela) e já em Ctrl+T.
    fn paste_rgba(&mut self, pasted_in: RgbaImage) {
        self.push_undo();
        let (cw, ch) = (self.canvas.width() as i32, self.canvas.height() as i32);
        let mut pasted = pasted_in;
        let (mut pw, mut ph) = (pasted.width() as i32, pasted.height() as i32);
        if pw > cw || ph > ch {
            let s = ((cw as f32 * 0.9) / pw as f32).min((ch as f32 * 0.9) / ph as f32);
            pw = (pw as f32 * s).max(1.0) as i32;
            ph = (ph as f32 * s).max(1.0) as i32;
            pasted = image::imageops::resize(&pasted, pw as u32, ph as u32, image::imageops::FilterType::Triangle);
        }
        let mut layer_img = RgbaImage::new(cw as u32, ch as u32);
        let (ox, oy) = ((cw - pw) / 2, (ch - ph) / 2);
        image::imageops::overlay(&mut layer_img, &pasted, ox as i64, oy as i64);
        self.layers.push(Layer {
            name: "Colado".to_string(),
            image: layer_img,
            visible: true,
            opacity: 1.0,
            fill: 1.0,
            blend: BlendMode::Normal,
            offset: (0, 0),
            locked: false,
        });
        self.active_layer = self.layers.len() - 1;
        self.texture_dirty = true;
        self.start_transform();
        self.status = format!(
            "Imagem colada ({}x{}). Arraste para mover, puxe os cantos para redimensionar, Shift mantém a proporção, Enter confirma.",
            pw, ph
        );
    }

    fn paste_image_file(&mut self, path: &std::path::Path) {
        match image::open(path) {
            Ok(img) => self.paste_rgba(img.to_rgba8()),
            Err(e) => self.status = format!("Não consegui colar {}: {}", path.display(), e),
        }
    }

    fn save_file(&mut self, save_as: bool) {
        let path = if !save_as {
            self.file_path.clone()
        } else {
            None
        };
        let path = match path {
            Some(p) => Some(p),
            None => rfd::FileDialog::new()
                .add_filter("PNG", &["png"])
                .add_filter("JPEG", &["jpg", "jpeg"])
                .add_filter("BMP", &["bmp"])
                .add_filter("GIF", &["gif"])
                .add_filter("WebP", &["webp"])
                .add_filter("TIFF", &["tif", "tiff"])
                .add_filter("TGA", &["tga"])
                .add_filter("QOI", &["qoi"])
                .set_file_name("desenho.png")
                .save_file(),
        };
        self.sync_canvas();
        if let Some(path) = path {
            match self.canvas.save(&path) {
                Ok(()) => {
                    self.file_path = Some(path.clone());
                    self.dirty = false;
                    let ver_msg = self.record_version(&path);
                    self.status = format!("Salvo: {}{}", path.display(), ver_msg);
                }
                Err(e) => self.status = format!("Não consegui salvar: {}", e),
            }
        }
    }

    // ================= CONTROLE DE VERSÕES (v9) =================
    fn versions_dir_for(path: &std::path::Path) -> std::path::PathBuf {
        let parent = path.parent().unwrap_or(std::path::Path::new("."));
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "arquivo".to_string());
        parent.join(format!("{}.versoes", stem))
    }

    fn refresh_versions(&mut self) {
        self.versions.clear();
        self.last_version_hash = None;
        let Some(path) = self.file_path.clone() else {
            return;
        };
        let dir = Self::versions_dir_for(&path);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return;
        };
        let mut list: Vec<FileVersion> = Vec::new();
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let Some(fname) = p.file_name().map(|n| n.to_string_lossy().to_string()) else {
                continue;
            };
            if fname.ends_with(".cgr") {
                continue;
            }
            let Some((number, timestamp)) = parse_version_filename(&fname) else {
                continue;
            };
            let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let project_path = {
                let pp = dir.join(format!("{}.cgr", stem));
                if pp.is_file() { Some(pp) } else { None }
            };
            let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
            let (width, height) = match image::ImageReader::open(&p) {
                Ok(r) => r.into_dimensions().unwrap_or((0, 0)),
                Err(_) => (0, 0),
            };
            list.push(FileVersion {
                number,
                file_name: fname,
                path: p,
                project_path,
                timestamp,
                size_bytes,
                width,
                height,
            });
        }
        list.sort_by_key(|v| v.number);
        if let Some(last) = list.last() {
            if let Ok(bytes) = std::fs::read(&last.path) {
                self.last_version_hash = Some(hash_bytes(&bytes));
            }
        }
        self.versions = list;
    }

    /// Cria a versão do arquivo que acabou de ser salvo. Devolve o
    /// trecho a acrescentar na barra de status. Não duplica quando o
    /// arquivo salvo é idêntico à última versão.
    fn record_version(&mut self, saved_path: &std::path::Path) -> String {
        let Ok(saved_bytes) = std::fs::read(saved_path) else {
            return " (não consegui ler o arquivo p/ versionar)".to_string();
        };
        let hash = hash_bytes(&saved_bytes);
        if self.last_version_hash == Some(hash) {
            if let Some(last) = self.versions.last() {
                return format!(" (sem mudanças desde a v{:03})", last.number);
            }
        }
        let dir = Self::versions_dir_for(saved_path);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            return format!(" (não consegui criar a pasta de versões: {})", e);
        }
        let next = self.versions.iter().map(|v| v.number).max().unwrap_or(0) + 1;
        let (timestamp, stamp) = version_timestamp();
        let ext = saved_path
            .extension()
            .map(|e| e.to_string_lossy().to_string())
            .unwrap_or_else(|| "png".to_string());
        let file_name = format!("v{:03}_{}.{}", next, stamp, ext);
        let version_path = dir.join(&file_name);
        if std::fs::copy(saved_path, &version_path).is_err() {
            return " (não consegui copiar a versão)".to_string();
        }
        // Instantâneo das camadas, p/ restaurar editável depois.
        let stem = version_path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let project_path = dir.join(format!("{}.cgr", stem));
        match self.serialize_project() {
            Ok(bytes) => {
                let _ = std::fs::write(&project_path, bytes);
            }
            Err(_) => {
                let _ = std::fs::remove_file(&project_path);
            }
        }
        let _ = timestamp;
        self.refresh_versions();
        format!(" — versão v{:03} criada", next)
    }

    fn snapshot_version_now(&mut self) {
        match self.file_path.clone() {
            None => {
                self.status = "Salve o arquivo primeiro (Ctrl+S) para criar versões.".to_string();
            }
            Some(p) => {
                if self.dirty {
                    // Salvar já cria a versão.
                    self.save_file(false);
                } else {
                    let msg = self.record_version(&p);
                    self.status = format!("Versão atual{}.", msg);
                }
            }
        }
    }

    fn restore_version(&mut self, idx: usize) {
        let Some(v) = self.versions.get(idx).cloned() else {
            return;
        };
        self.push_undo();
        if let Some(pp) = &v.project_path {
            if let Ok(bytes) = std::fs::read(pp) {
                if let Ok((layers, active, cw, ch)) = Self::deserialize_project(&bytes) {
                    self.layers = layers;
                    self.active_layer = active.min(self.layers.len().saturating_sub(1));
                    self.canvas = RgbaImage::new(cw, ch);
                    self.selection = None;
                    self.selection_img = None;
                    self.dirty = true;
                    self.texture_dirty = true;
                    self.status = format!(
                        "Versão v{:03} restaurada ({}), com camadas. O arquivo atual não foi sobrescrito — o próximo Ctrl+S cria uma versão nova.",
                        v.number, v.timestamp
                    );
                    return;
                }
            }
        }
        // Sem .cgr: volta como imagem única (sem camadas), sem trocar
        // o caminho do arquivo atual.
        let saved = self.file_path.clone();
        let path = v.path.clone();
        self.open_image_path(&path);
        self.file_path = saved;
        self.dirty = true;
        self.status = format!(
            "Versão v{:03} restaurada como imagem única (sem camadas). O arquivo atual não foi sobrescrito.",
            v.number
        );
    }

    fn delete_version(&mut self, idx: usize) {
        if let Some(v) = self.versions.get(idx).cloned() {
            let _ = std::fs::remove_file(&v.path);
            if let Some(pp) = &v.project_path {
                let _ = std::fs::remove_file(pp);
            }
            self.refresh_versions();
            self.status = format!("Versão v{:03} excluída.", v.number);
        }
    }

    fn open_versions_folder(dir: &std::path::Path) {
        #[cfg(windows)]
        {
            let _ = std::process::Command::new("explorer").arg(dir).status();
        }
        #[cfg(target_os = "linux")]
        {
            let _ = std::process::Command::new("xdg-open").arg(dir).status();
        }
        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("open").arg(dir).status();
        }
        let _ = dir;
    }

    /// Formato .cgr (só p/ as versões): cabeçalho + tela + camadas,
    /// cada camada com um PNG embutido. Sem dependência nova.
    fn serialize_project(&self) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        out.extend_from_slice(b"CGR1");
        out.extend_from_slice(&self.canvas.width().to_le_bytes());
        out.extend_from_slice(&self.canvas.height().to_le_bytes());
        out.extend_from_slice(&(self.active_layer as u32).to_le_bytes());
        out.extend_from_slice(&(self.layers.len() as u32).to_le_bytes());
        for layer in &self.layers {
            let name = layer.name.as_bytes();
            out.extend_from_slice(&(name.len() as u32).to_le_bytes());
            out.extend_from_slice(name);
            out.extend_from_slice(&layer.offset.0.to_le_bytes());
            out.extend_from_slice(&layer.offset.1.to_le_bytes());
            out.extend_from_slice(&layer.opacity.to_le_bytes());
            out.extend_from_slice(&layer.fill.to_le_bytes());
            out.push(layer.blend.to_u8());
            out.push(layer.visible as u8);
            out.push(layer.locked as u8);
            let png = png_bytes_of(&layer.image).ok_or("não consegui codificar a camada em PNG")?;
            out.extend_from_slice(&(png.len() as u32).to_le_bytes());
            out.extend_from_slice(&png);
        }
        Ok(out)
    }

    fn deserialize_project(bytes: &[u8]) -> Result<(Vec<Layer>, usize, u32, u32), String> {
        let mut cur = 0usize;
        if rd_bytes(bytes, &mut cur, 4)? != b"CGR1" {
            return Err("arquivo .cgr inválido".into());
        }
        let cw = rd_u32(bytes, &mut cur)?;
        let ch = rd_u32(bytes, &mut cur)?;
        let active = rd_u32(bytes, &mut cur)? as usize;
        let count = rd_u32(bytes, &mut cur)?;
        if count > 512 {
            return Err("arquivo .cgr com camadas demais".into());
        }
        let mut layers = Vec::new();
        for _ in 0..count {
            let name_len = rd_u32(bytes, &mut cur)? as usize;
            let name = String::from_utf8_lossy(rd_bytes(bytes, &mut cur, name_len)?).to_string();
            let ox = rd_i32(bytes, &mut cur)?;
            let oy = rd_i32(bytes, &mut cur)?;
            let opacity = rd_f32(bytes, &mut cur)?;
            let fill = rd_f32(bytes, &mut cur)?;
            let blend = BlendMode::from_u8(rd_bytes(bytes, &mut cur, 1)?[0]);
            let visible = rd_bytes(bytes, &mut cur, 1)?[0] != 0;
            let locked = rd_bytes(bytes, &mut cur, 1)?[0] != 0;
            let png_len = rd_u32(bytes, &mut cur)? as usize;
            let png = rd_bytes(bytes, &mut cur, png_len)?;
            let image = image::load_from_memory(png)
                .map_err(|e| e.to_string())?
                .to_rgba8();
            layers.push(Layer {
                name,
                image,
                visible,
                opacity,
                fill,
                blend,
                offset: (ox, oy),
                locked,
            });
        }
        if layers.is_empty() {
            return Err("arquivo .cgr sem camadas".into());
        }
        Ok((layers, active, cw, ch))
    }

    /// Redimensionar a tela (Imagem > Redimensionar...). O conteúdo
    /// velho entra deslocado pelo offset — o pixel (0,0) da imagem
    /// estava na tela em offset, então na tela nova ele continua em
    /// offset (o sinal antigo, -offset, empurrava tudo p/ o lado
    /// errado quando a camada estava fora da moldura).
    fn resize_canvas_to(&mut self, w: u32, h: u32) {
        self.push_undo();
        for layer in &mut self.layers {
            let mut img = RgbaImage::new(w, h);
            let fill = if layer.name == "Fundo" {
                Rgba([255, 255, 255, 255])
            } else {
                Rgba([0, 0, 0, 0])
            };
            for p in img.pixels_mut() {
                *p = fill;
            }
            let old = layer.image.clone();
            image::imageops::overlay(&mut img, &old, layer.offset.0 as i64, layer.offset.1 as i64);
            layer.image = img;
            layer.offset = (0, 0);
        }
        self.canvas = RgbaImage::new(w, h);
        self.selection = None;
        self.selection_img = None;
        self.texture_dirty = true;
        self.status = format!("Imagem redimensionada para {}x{}.", w, h);
    }
}

impl eframe::App for PaintApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Prévia de sobreposição: zerada a cada quadro; o painel de
        // camadas a preenche de novo se o mouse estiver sobre um modo.
        let old_preview = std::mem::take(&mut self.blend_preview);
        // Atualização automática (v10): na 1ª abertura, verifica se o
        // main.rs local mudou e se saiu versão nova no GitHub.
        self.start_update_check();
        self.poll_update_check();
        // --- Visual PHOTOSHOP CLÁSSICO: cinza escuro, cantos quadrados ---
        // Paleta: fundo #252525, painel #303030, borda #484848,
        // título #383838, roxo #8B35C8, neon #C44AFF, ciano glitch #35DDEB.
        // Roxo é o destaque principal (com moderação); ciano e magenta
        // só aparecem em ferramentas e efeitos glitch. Nada de cantos
        // arredondados de app moderno: raio máximo de 2px, bordas de 1px.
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
        ctx.set_visuals(visuals);
        ctx.set_pixels_per_point(1.0);
        // Scrollbars finas, industriais
        let mut style = (*ctx.style()).clone();
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.scroll.bar_inner_margin = 1.0;
        style.spacing.scroll.bar_outer_margin = 1.0;
        ctx.set_style(style);

        // --- Ctrl + scroll do mouse = zoom ---
        // O egui desvia o scroll com Ctrl para `zoom_delta()` (não vai para
        // smooth_scroll_delta, por isso a versão anterior não fazia nada).
        let zoom_factor = ctx.input(|i| i.zoom_delta());
        if (zoom_factor - 1.0).abs() > f32::EPSILON {
            self.zoom = (self.zoom * zoom_factor).clamp(0.25, 8.0);
            self.status = format!("Zoom: {:.0}%  (Ctrl+scroll para mudar)", self.zoom * 100.0);
        }

        // --- Arrastar arquivo de imagem para dentro da janela = colar como camada ---
        let dropped = ctx.input_mut(|i| std::mem::take(&mut i.raw.dropped_files));
        if !dropped.is_empty() {
            for file in dropped {
                if let Some(path) = &file.path {
                    let is_image = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|e| matches!(e.to_lowercase().as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "tga" | "qoi" | "pnm" | "pbm" | "pgm" | "ppm" | "dds"))
                        .unwrap_or(false);
                    if is_image {
                        self.paste_image_file(path);
                    } else {
                        self.status = format!("Arquivo arrastado não é imagem: {}", path.display());
                    }
                } else if let Some(bytes) = &file.bytes {
                    match image::load_from_memory(bytes) {
                        Ok(img) => self.paste_rgba(img.to_rgba8()),
                        Err(e) => self.status = format!("Não consegui ler a imagem arrastada: {}", e),
                    }
                }
            }
        }

        // --- Atalhos ---
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Z)) {
            self.undo();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Y)) {
            self.redo();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::S)) {
            self.save_file(false);
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::N)) {
            self.show_new_file = true;
            self.new_w = DEFAULT_W as i32;
            self.new_h = DEFAULT_H as i32;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::O)) {
            self.open_file();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::T)) {
            self.start_transform();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::V)) {
            self.paste_from_clipboard();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::C)) {
            self.copy_to_clipboard();
        }
        // Atalhos dos ajustes (Photoshop): Ctrl+L níveis, Ctrl+M curvas,
        // Ctrl+U matiz/saturação, Ctrl+B equilíbrio de cores, Ctrl+I inverter
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::L)) {
            self.open_adjustment(Adjustment::Levels, [0.0, 1.0, 255.0, 0.0]);
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::M)) {
            self.open_adjustment(Adjustment::Curves, [1.0, 0.0, 0.0, 0.0]);
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::U)) {
            self.open_adjustment(Adjustment::HueSaturation, [0.0, 0.0, 0.0, 0.0]);
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::B)) {
            self.open_adjustment(Adjustment::ColorBalance, [0.0, 0.0, 0.0, 0.0]);
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::I)) {
            self.push_undo();
            self.apply_adjustment(Adjustment::Invert, [0.0; 4], self.adjust_color_a, self.adjust_color_b);
            self.status = "Cores invertidas.".to_string();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::U)) {
            self.push_undo();
            self.apply_adjustment(Adjustment::Desaturate, [0.0; 4], self.adjust_color_a, self.adjust_color_b);
            self.status = "Dessaturado.".to_string();
        }
        // --- Ctrl+C / Ctrl+V: o egui-winit ENGole esses atalhos ---
        // Ele transforma Ctrl+C em Event::Copy e Ctrl+V em Event::Paste e
        // NUNCA entrega o Event::Key — por isso o consume_key(Key::V)
        // nunca disparava, e só o menu Editar > Colar funcionava.
        // Com uma IMAGEM na área de transferência, nem o Event::Paste
        // chega (o egui só empurra Paste quando há TEXTO) — aí o Ctrl+V
        // não gera evento nenhum. No Windows, a gente lê o teclado
        // direto com GetAsyncKeyState para cobrir esse caso.
        let text_focused = ctx.memory(|m| m.focused()).is_some();
        let mut do_copy = false;
        let mut do_paste = false;
        ctx.input(|i| {
            for e in &i.events {
                match e {
                    egui::Event::Copy => do_copy = true,
                    egui::Event::Paste(_) => do_paste = true,
                    _ => {}
                }
            }
        });
        if do_copy && !text_focused {
            self.copy_to_clipboard();
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
                GetAsyncKeyState, VK_CONTROL, VK_V,
            };
            let keys_down = unsafe { GetAsyncKeyState(VK_CONTROL as i32) } < 0
                && unsafe { GetAsyncKeyState(VK_V as i32) } < 0;
            if !text_focused && (do_paste || (keys_down && !self.prev_paste_keys)) {
                self.paste_from_clipboard();
            }
            self.prev_paste_keys = keys_down;
        }
        #[cfg(not(windows))]
        {
            if do_paste && !text_focused {
                self.paste_from_clipboard();
            }
        }
        if self.transform_active {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
                self.commit_transform();
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.cancel_transform();
            }
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.pen_points.clear();
            // Laço Poligonal: Esc fecha o polígono e vira seleção
            if self.poly_points.len() >= 3 {
                let path = std::mem::take(&mut self.poly_points);
                self.finish_polygon_selection(&path);
            } else {
                self.poly_points.clear();
            }
        }
        // Enter fecha o Laço Poligonal (fora da transformação livre)
        if !self.transform_active && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
            if self.poly_points.len() >= 3 {
                let path = std::mem::take(&mut self.poly_points);
                self.finish_polygon_selection(&path);
            }
        }
        // Delete exclui a camada ativa (como o botão 🗑 do painel)
        if !text_focused
            && !self.transform_active
            && !self.show_text_dialog
            && !self.show_gradient_editor
            && !self.show_new_file
            && !self.show_resize
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Delete))
        {
            self.delete_layer();
        }

        let (cw, ch) = (self.canvas.width(), self.canvas.height());

        // --- Barra de menus (Arquivo / Editar / Exibir / Imagem / Ajuda) ---
        egui::TopBottomPanel::top("menu")
            .frame(egui::Frame::new().fill(Color32::from_rgb(0x38, 0x38, 0x38)))
            .show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("Arquivo", |ui| {
                    if ui.button("🗎  Novo...\t\tCtrl+N").clicked() {
                        self.show_new_file = true;
                        self.new_w = DEFAULT_W as i32;
                        self.new_h = DEFAULT_H as i32;
                        ui.close();
                    }
                    if ui.button("📂  Abrir...\t\tCtrl+O").clicked() {
                        self.open_file();
                        ui.close();
                    }
                    if ui.button("💾  Salvar\t\tCtrl+S").clicked() {
                        self.save_file(false);
                        ui.close();
                    }
                    if ui.button("💾  Salvar como...").clicked() {
                        self.save_file(true);
                        ui.close();
                    }
                    if ui.button("🕘  Versões do arquivo...").clicked() {
                        self.refresh_versions();
                        self.show_versions = true;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Sair").clicked() {
                        std::process::exit(0);
                    }
                });
                ui.menu_button("Editar", |ui| {
                    let can_undo = !self.undo.is_empty();
                    let can_redo = !self.redo.is_empty();
                    if ui.add_enabled(can_undo, egui::Button::new("↩  Desfazer\tCtrl+Z")).clicked() {
                        self.undo();
                        ui.close();
                    }
                    if ui.add_enabled(can_redo, egui::Button::new("↪  Refazer\tCtrl+Y")).clicked() {
                        self.redo();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("📋  Copiar imagem\tCtrl+C").clicked() {
                        self.copy_to_clipboard();
                        ui.close();
                    }
                    if ui.button("📌  Colar imagem (Pinterest / navegador)\tCtrl+V").clicked() {
                        self.paste_from_clipboard();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("🧹  Limpar desenho").clicked() {
                        self.clear();
                        ui.close();
                    }
                });
                ui.menu_button("Exibir", |ui| {
                    if ui.button("🔍  Zoom +").clicked() {
                        self.zoom = (self.zoom * 1.25).min(8.0);
                        ui.close();
                    }
                    if ui.button("🔍  Zoom −").clicked() {
                        self.zoom = (self.zoom / 1.25).max(0.25);
                        ui.close();
                    }
                    if ui.button("🔍  Zoom 100%").clicked() {
                        self.zoom = 1.0;
                        ui.close();
                    }
                });
                ui.menu_button("Imagem", |ui| {
                    if ui.button("↔  Redimensionar...").clicked() {
                        self.resize_w = cw as i32;
                        self.resize_h = ch as i32;
                        self.show_resize = true;
                        ui.close();
                    }
                    if ui.button("↔  Transformação livre\tCtrl+T").clicked() {
                        self.start_transform();
                        ui.close();
                    }
                    if ui.button("🔄  Inverter horizontal").clicked() {
                        self.push_undo();
                        for layer in &mut self.layers {
                            image::imageops::flip_horizontal_in_place(&mut layer.image);
                        }
                        self.texture_dirty = true;
                        ui.close();
                    }
                    if ui.button("🔃  Inverter vertical").clicked() {
                        self.push_undo();
                        for layer in &mut self.layers {
                            image::imageops::flip_vertical_in_place(&mut layer.image);
                        }
                        self.texture_dirty = true;
                        ui.close();
                    }
                    ui.separator();
                    ui.label("Estética visual — camada ativa:");
                    if ui.button("Duotone (cor 2 → cor 1)").clicked() {
                        self.push_undo();
                        self.duotone();
                        self.texture_dirty = true;
                        ui.close();
                    }
                    if ui.button("Tritone").clicked() {
                        self.push_undo();
                        self.tritone();
                        self.texture_dirty = true;
                        ui.close();
                    }
                    if ui.button("Posterizar").clicked() {
                        self.push_undo();
                        self.posterize_active(4);
                        self.texture_dirty = true;
                        ui.close();
                    }
                    if ui.button("Limiar").clicked() {
                        self.push_undo();
                        self.threshold_effect(128);
                        self.texture_dirty = true;
                        ui.close();
                    }
                    if ui.button("Quantização de cores").clicked() {
                        self.push_undo();
                        self.color_quantize(4);
                        self.texture_dirty = true;
                        ui.close();
                    }
                    if ui.button("Mapa de degradê (cor 2 → cor 1)").clicked() {
                        self.push_undo();
                        self.gradient_map();
                        self.texture_dirty = true;
                        ui.close();
                    }
                    if ui.button("Misturador de canais...").clicked() {
                        self.open_adjustment(Adjustment::ChannelMixer, [0.0, 100.0, 0.0, 0.0]);
                        ui.close();
                    }
                    if ui.button("Inversão de cor").clicked() {
                        self.push_undo();
                        self.invert_active();
                        self.texture_dirty = true;
                        ui.close();
                    }
                    ui.menu_button("Canais RGB", |ui| {
                        if ui.button("Só vermelho").clicked() {
                            self.push_undo();
                            self.rgb_channels(0);
                            self.texture_dirty = true;
                            ui.close();
                        }
                        if ui.button("Só verde").clicked() {
                            self.push_undo();
                            self.rgb_channels(1);
                            self.texture_dirty = true;
                            ui.close();
                        }
                        if ui.button("Só azul").clicked() {
                            self.push_undo();
                            self.rgb_channels(2);
                            self.texture_dirty = true;
                            ui.close();
                        }
                    });
                    if ui.button("Redução de paleta (28 cores)").clicked() {
                        self.push_undo();
                        self.palette_reduction();
                        self.texture_dirty = true;
                        ui.close();
                    }
                    if ui.button("Dithering...").clicked() {
                        self.show_glitch = true;
                        ui.close();
                    }
                    if ui.button("Indexação de cor (Game Boy)").clicked() {
                        self.push_undo();
                        self.color_indexing();
                        self.texture_dirty = true;
                        ui.close();
                    }
                });
                ui.menu_button("Efeitos", |ui| {
                    if ui.button("⚡  Abrir Glitch Lab...").clicked() {
                        self.show_glitch = true;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("RGB Shift (aberração cromática)").clicked() {
                        self.push_undo();
                        let dx = self.glitch_rgb;
                        self.rgb_shift(dx);
                        ui.close();
                    }
                    if ui.button("Fatias / Tearing").clicked() {
                        self.push_undo();
                        let a = self.glitch_slices;
                        self.slice_glitch(a);
                        ui.close();
                    }
                    if ui.button("Ruído / Estática de TV").clicked() {
                        self.push_undo();
                        let a = self.glitch_noise;
                        self.add_noise(a);
                        ui.close();
                    }
                    if ui.button("Scanlines (linhas de TV)").clicked() {
                        self.push_undo();
                        self.scanlines_effect();
                        ui.close();
                    }
                    if ui.button("Onda").clicked() {
                        self.push_undo();
                        self.wave_effect(8);
                        ui.close();
                    }
                    if ui.button("Blocos corrompidos").clicked() {
                        self.push_undo();
                        let n = self.glitch_blocks;
                        self.block_glitch(n);
                        ui.close();
                    }
                    if ui.button("Pixel Sort").clicked() {
                        self.push_undo();
                        self.pixel_sort();
                        ui.close();
                    }
                    if ui.button("Inverter cores").clicked() {
                        self.push_undo();
                        self.invert_active();
                        ui.close();
                    }
                    if ui.button("Posterizar").clicked() {
                        self.push_undo();
                        self.posterize_active(4);
                        ui.close();
                    }
                    if ui.button("🎲  Glitch aleatório").clicked() {
                        self.push_undo();
                        self.random_glitch();
                        ui.close();
                    }
                    if ui.button("📼  VHS (tudo junto)").clicked() {
                        self.push_undo();
                        self.vhs_effect();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("🌀  Pixelar").clicked() {
                        self.push_undo();
                        self.pixelate(8);
                        ui.close();
                    }
                    if ui.button("🌀  Redemoinho").clicked() {
                        self.push_undo();
                        self.swirl(120.0);
                        ui.close();
                    }
                    if ui.button("🌀  Olho de peixe").clicked() {
                        self.push_undo();
                        self.fisheye(0.6);
                        ui.close();
                    }
                    if ui.button("🌀  Derreter").clicked() {
                        self.push_undo();
                        self.melt();
                        ui.close();
                    }
                    if ui.button("🤪  DATAMOSH").clicked() {
                        self.push_undo();
                        self.datamosh();
                        ui.close();
                    }
                    if ui.button("🤪  Ácido").clicked() {
                        self.push_undo();
                        self.acid_trip();
                        ui.close();
                    }
                    if ui.button("📰  Meio-tom").clicked() {
                        self.push_undo();
                        self.halftone(6);
                        ui.close();
                    }
                    if ui.button("🌈  Solarizar").clicked() {
                        self.push_undo();
                        self.solarize(128);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Dithering: Floyd–Steinberg").clicked() {
                        self.push_undo();
                        let (pal, lv) = (self.dither_palette, self.dither_levels);
                        self.apply_dither(DitherMode::FloydSteinberg, pal, lv);
                        ui.close();
                    }
                    if ui.button("Dithering: Bayer 4×4").clicked() {
                        self.push_undo();
                        let (pal, lv) = (self.dither_palette, self.dither_levels);
                        self.apply_dither(DitherMode::Bayer4, pal, lv);
                        ui.close();
                    }
                    if ui.button("Dithering: Preto e branco 1-bit").clicked() {
                        self.push_undo();
                        let lv = self.dither_levels;
                        self.apply_dither(DitherMode::FloydSteinberg, DitherPalette::PretoBranco, lv);
                        ui.close();
                    }
                });
                ui.menu_button("Ajustes", |ui| {
                    ui.label("Ajustes da camada ativa (com prévia ao vivo):");
                    ui.separator();
                    let items: [(Adjustment, [f32; 4], &str); 19] = [
                        (Adjustment::BrightnessContrast, [0.0, 0.0, 0.0, 0.0], "Brilho/contraste..."),
                        (Adjustment::Levels, [0.0, 1.0, 255.0, 0.0], "Níveis...\t\tCtrl+L"),
                        (Adjustment::Curves, [1.0, 0.0, 0.0, 0.0], "Curvas...\t\tCtrl+M"),
                        (Adjustment::Exposure, [0.0, 0.0, 0.0, 0.0], "Exposição..."),
                        (Adjustment::Vibrance, [50.0, 0.0, 0.0, 0.0], "Vibração..."),
                        (Adjustment::HueSaturation, [0.0, 0.0, 0.0, 0.0], "Matiz/saturação...\t\tCtrl+U"),
                        (Adjustment::ColorBalance, [0.0, 0.0, 0.0, 0.0], "Equilíbrio de cores...\t\tCtrl+B"),
                        (Adjustment::BlackWhite, [30.0, 59.0, 11.0, 0.0], "Preto e branco...\t\tCtrl+Alt+Shift+B"),
                        (Adjustment::PhotoFilter, [50.0, 0.0, 0.0, 0.0], "Filtro de fotos..."),
                        (Adjustment::ChannelMixer, [0.0, 100.0, 0.0, 0.0], "Misturador de canais..."),
                        (Adjustment::ColorLookup, [0.0, 0.0, 0.0, 0.0], "Pesquisa de cores..."),
                        (Adjustment::Posterize, [4.0, 0.0, 0.0, 0.0], "Posterizar..."),
                        (Adjustment::Threshold, [128.0, 0.0, 0.0, 0.0], "Limiar..."),
                        (Adjustment::GradientMap, [0.0, 0.0, 0.0, 0.0], "Mapa de degradê..."),
                        (Adjustment::SelectiveColor, [0.0, 0.0, 0.0, 0.0], "Cor seletiva..."),
                        (Adjustment::ShadowsHighlights, [50.0, 50.0, 0.0, 0.0], "Sombras/realces..."),
                        (Adjustment::HdrTonize, [50.0, 0.0, 0.0, 0.0], "Tonalização HDR..."),
                        (Adjustment::ReplaceColor, [30.0, 0.0, 0.0, 0.0], "Substituir cor..."),
                        (Adjustment::Equalize, [0.0, 0.0, 0.0, 0.0], "Equalizar"),
                    ];
                    for (adj, params, label) in items {
                        if ui.button(label).clicked() {
                            if adj == Adjustment::Equalize {
                                self.push_undo();
                                self.apply_adjustment(adj, params, self.adjust_color_a, self.adjust_color_b);
                                self.status = "Histograma equalizado.".to_string();
                            } else {
                                self.open_adjustment(adj, params);
                            }
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui.button("Inverter\t\tCtrl+I").clicked() {
                        self.push_undo();
                        self.apply_adjustment(Adjustment::Invert, [0.0; 4], self.adjust_color_a, self.adjust_color_b);
                        self.status = "Cores invertidas.".to_string();
                        ui.close();
                    }
                    if ui.button("Dessaturar\t\tCtrl+Shift+U").clicked() {
                        self.push_undo();
                        self.apply_adjustment(Adjustment::Desaturate, [0.0; 4], self.adjust_color_a, self.adjust_color_b);
                        self.status = "Dessaturado.".to_string();
                        ui.close();
                    }
                    if ui.button("Corresponder cores...").clicked() {
                        self.push_undo();
                        self.apply_adjustment(Adjustment::MatchColor, [0.0; 4], self.adjust_color_a, self.adjust_color_b);
                        ui.close();
                    }
                });
                ui.menu_button("Filtros", |ui| {
                    ui.label("CYBER / GLITCH — camada ativa:");
                    ui.separator();
                    let items: [(&str, u8); 15] = [
                        ("RGB Split", 0),
                        ("Aberração cromática", 1),
                        ("Datamosh", 2),
                        ("Pixel Sort", 3),
                        ("VHS Distortion", 4),
                        ("Scanlines", 5),
                        ("Ruído digital", 6),
                        ("Deslocamento glitch", 7),
                        ("Efeito CRT", 8),
                        ("Corrupção de sinal", 9),
                        ("Rasgo digital", 10),
                        ("Distorção holográfica", 11),
                        ("Artefatos de compressão", 12),
                        ("Distorção de onda", 13),
                        ("Inverter cores", 14),
                    ];
                    for (label, id) in items {
                        if ui.button(label).clicked() {
                            self.push_undo();
                            match id {
                                0 => self.rgb_shift(self.glitch_rgb),
                                1 => self.chromatic_aberration(),
                                2 => self.datamosh(),
                                3 => self.pixel_sort(),
                                4 => self.vhs_effect(),
                                5 => self.scanlines_effect(),
                                6 => self.add_noise(self.glitch_noise),
                                7 => self.glitch_displace(),
                                8 => self.crt_effect(),
                                9 => self.signal_corruption(),
                                10 => self.digital_tear(),
                                11 => self.holographic(),
                                12 => self.compression_artifacts(),
                                13 => self.wave_effect(8),
                                _ => self.invert_active(),
                            }
                            self.texture_dirty = true;
                            ui.close();
                        }
                    }
                });
                ui.menu_button("Texturas", |ui| {
                    ui.label("GRUNGE — camada ativa:");
                    ui.separator();
                    let items: [(&str, u8); 15] = [
                        ("Grunge Overlay", 0),
                        ("Concreto", 1),
                        ("Papel sujo", 2),
                        ("Arranhões", 3),
                        ("Poeira e detritos", 4),
                        ("Ferrugem", 5),
                        ("Grão de filme", 6),
                        ("Xerox", 7),
                        ("Fotocópia", 8),
                        ("Tinta borrada", 9),
                        ("Meio-tom", 10),
                        ("Textura de ruído", 11),
                        ("Bordas desgastadas", 12),
                        ("Impressão vintage", 13),
                        ("Papel queimado", 14),
                    ];
                    for (label, id) in items {
                        if ui.button(label).clicked() {
                            self.push_undo();
                            match id {
                                0 => self.grunge_overlay(),
                                1 => self.concrete_texture(),
                                2 => self.dirty_paper(),
                                3 => self.scratches(),
                                4 => self.dust_debris(),
                                5 => self.rust_texture(),
                                6 => self.film_grain(),
                                7 => self.xerox_effect(),
                                8 => self.photocopy(),
                                9 => self.ink_bleed(),
                                10 => self.halftone(6),
                                11 => self.add_noise(40),
                                12 => self.distressed_edges(),
                                13 => self.vintage_print(),
                                _ => self.paper_burn(),
                            }
                            self.texture_dirty = true;
                            ui.close();
                        }
                    }
                });
                ui.menu_button("Distorcer", |ui| {
                    ui.label("EXPERIMENTAL — camada ativa:");
                    ui.separator();
                    let items: [(&str, u8); 14] = [
                        ("Warp", 0),
                        ("Liquify", 1),
                        ("Derreter", 2),
                        ("Redemoinho", 3),
                        ("Deslocar", 4),
                        ("Olho de peixe", 5),
                        ("Fragmentar", 6),
                        ("Estilhaçar", 7),
                        ("Esticar", 8),
                        ("Onda", 9),
                        ("Ondulação", 10),
                        ("Perspectiva glitch", 11),
                        ("Aleatório", 12),
                        ("Databending", 13),
                    ];
                    for (label, id) in items {
                        if ui.button(label).clicked() {
                            self.push_undo();
                            match id {
                                0 => self.warp(),
                                1 => self.liquify(),
                                2 => self.melt(),
                                3 => self.swirl(120.0),
                                4 => self.glitch_displace(),
                                5 => self.fisheye(0.6),
                                6 => self.fragment(),
                                7 => self.shatter(),
                                8 => self.stretch(),
                                9 => self.wave_effect(8),
                                10 => self.ripple(8.0, 0.05),
                                11 => self.perspective_glitch(),
                                12 => self.random_glitch(),
                                _ => self.databending(),
                            }
                            self.texture_dirty = true;
                            ui.close();
                        }
                    }
                });
                ui.menu_button("Camadas", |ui| {
                    if ui.button("＋  Nova camada").clicked() {
                        self.add_layer();
                        ui.close();
                    }
                    if ui.button("⧉  Duplicar camada").clicked() {
                        self.duplicate_layer();
                        ui.close();
                    }
                    if ui.button("🗑  Excluir camada").clicked() {
                        self.delete_layer();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("↑  Mover camada para cima").clicked() {
                        self.move_layer(true);
                        ui.close();
                    }
                    if ui.button("↓  Mover camada para baixo").clicked() {
                        self.move_layer(false);
                        ui.close();
                    }
                    if ui.button("⬇  Mesclar com a de baixo").clicked() {
                        self.merge_down();
                        ui.close();
                    }
                    if ui.button("⬤  Achatar imagem").clicked() {
                        self.flatten_layers();
                        ui.close();
                    }
                    ui.separator();
                    ui.checkbox(&mut self.show_layer_outline, "Mostrar contorno da camada ativa");
                    ui.separator();
                    ui.label("Camadas grunge / glitch:");
                    if ui.button("☠  Camada Glitch").clicked() {
                        self.glitch_layer();
                        ui.close();
                    }
                    if ui.button("🎚  Camada de ajuste").clicked() {
                        self.adjustment_layer();
                        ui.close();
                    }
                    if ui.button("▨  Camada de textura").clicked() {
                        self.texture_layer();
                        ui.close();
                    }
                    if ui.button("📺  Camada de ruído").clicked() {
                        self.noise_layer();
                        ui.close();
                    }
                    if ui.button("↔  Camada de deslocamento").clicked() {
                        self.displacement_layer();
                        ui.close();
                    }
                    if ui.button("📼  Camada de scanlines").clicked() {
                        self.scanline_layer();
                        ui.close();
                    }
                    ui.menu_button("Modos de sobreposição", |ui| {
                        for (mode, label) in [
                            (BlendMode::Normal, "Normal"),
                            (BlendMode::Dissolve, "Dissolver"),
                            (BlendMode::Darken, "Escurecer"),
                            (BlendMode::Multiply, "Multiplicar"),
                            (BlendMode::ColorBurn, "Subexpor cor"),
                            (BlendMode::LinearBurn, "Subexpor linear"),
                            (BlendMode::DarkerColor, "Cor mais escura"),
                            (BlendMode::Lighten, "Clarear"),
                            (BlendMode::Screen, "Tela"),
                            (BlendMode::ColorDodge, "Superexpor cor"),
                            (BlendMode::LinearDodge, "Superexpor linear"),
                            (BlendMode::LighterColor, "Cor mais clara"),
                            (BlendMode::Overlay, "Sobrepor"),
                            (BlendMode::SoftLight, "Luz suave"),
                            (BlendMode::HardLight, "Luz direta"),
                            (BlendMode::VividLight, "Luz brilhante"),
                            (BlendMode::LinearLight, "Luz linear"),
                            (BlendMode::PinLight, "Luz do pino"),
                            (BlendMode::HardMix, "Mistura sólida"),
                            (BlendMode::Difference, "Diferença"),
                            (BlendMode::Exclusion, "Exclusão"),
                            (BlendMode::Subtract, "Subtrair"),
                            (BlendMode::Divide, "Divisão"),
                            (BlendMode::Hue, "Matiz"),
                            (BlendMode::Saturation, "Saturação"),
                            (BlendMode::Color, "Cor"),
                            (BlendMode::Luminosity, "Luminosidade"),
                        ] {
                            if ui.button(label).clicked() {
                                self.push_undo();
                                self.layers[self.active_layer].blend = mode;
                                self.texture_dirty = true;
                                self.status = format!("Sobreposição: {}.", label);
                                ui.close();
                            }
                        }
                    });
                    if ui.button("💥  Corromper camada").clicked() {
                        self.layer_corruption();
                        ui.close();
                    }
                    if ui.button("🎲  Aleatorizar camada").clicked() {
                        self.push_undo();
                        self.random_glitch();
                        self.texture_dirty = true;
                        ui.close();
                    }
                    if ui.button("💥  Mesclar com glitch").clicked() {
                        self.merge_glitch();
                        ui.close();
                    }
                });
                ui.menu_button("Tipo", |ui| {
                    ui.label("Tipografia underground — clique na tela para digitar:");
                    ui.separator();
                    let items: [(TextMode, &str); 9] = [
                        (TextMode::Distressed, "Tipografia desgastada"),
                        (TextMode::Glitch, "Texto glitch"),
                        (TextMode::Pixel, "Tipografia pixel"),
                        (TextMode::Liquid, "Texto líquido"),
                        (TextMode::Outline, "Contorno"),
                        (TextMode::Noise, "Preenchimento com ruído"),
                        (TextMode::Displace, "Deslocamento de texto"),
                        (TextMode::Vertical, "Texto vertical"),
                        (TextMode::Broken, "Glifos quebrados"),
                    ];
                    for (mode, label) in items {
                        if ui.button(label).clicked() {
                            self.text_mode = mode;
                            self.tool = Tool::Text;
                            self.status = format!("Texto ({}): clique na tela para digitar.", mode.name());
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui.button("Texto ASCII (imagem vira caracteres)").clicked() {
                        self.push_undo();
                        self.ascii_effect();
                        self.texture_dirty = true;
                        ui.close();
                    }
                });
                ui.menu_button("Ajuda", |ui| {
                    if ui.button("ℹ  Sobre o Paint XP").clicked() {
                        self.show_about = true;
                        ui.close();
                    }
                    if ui.button("Verificar atualizações...").clicked() {
                        self.check_update_now();
                        ui.close();
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!("{}%  •  {}x{}", (self.zoom * 100.0) as i32, cw, ch));
                });
            });
        });

        // --- Barra de opções (estilo Photoshop, acima do canvas) ---
        // Tamanho, cores e preenchimento da ferramenta ativa moram aqui;
        // a barra lateral fica só com as ferramentas.
        egui::TopBottomPanel::top("options")
            .frame(egui::Frame::new().fill(Color32::from_rgb(0x30, 0x30, 0x30)).inner_margin(egui::Margin::symmetric(6, 2)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.colored_label(Color32::from_rgb(0xC4, 0x4A, 0xFF), self.tool.name());
                    ui.separator();
                    ui.label("Tamanho:");
                    ui.add(egui::Slider::new(&mut self.brush_size, 1..=20).text("px"));
                    ui.separator();
                    ui.label("Cor 1:");
                    ui.color_edit_button_srgba(&mut self.fg);
                    ui.label("Cor 2:");
                    ui.color_edit_button_srgba(&mut self.bg);
                    ui.separator();
                    ui.checkbox(&mut self.filled, "Preenchido");
                    ui.separator();
                    // Opções da ferramenta ativa (como no Photoshop)
                    if self.tool == Tool::Gradient {
                        if ui.button("🎨  Gradiente...").clicked() {
                            self.show_gradient_editor = true;
                        }
                        ui.separator();
                    }
                    if self.tool == Tool::Shapes {
                        ui.label("Forma:");
                        egui::ComboBox::from_id_salt("shape_kind")
                            .selected_text(self.shape_kind.name())
                            .show_ui(ui, |ui| {
                                for k in [
                                    ShapeKind::Retangulo,
                                    ShapeKind::Elipse,
                                    ShapeKind::Triangulo,
                                    ShapeKind::Losango,
                                    ShapeKind::Estrela,
                                ] {
                                    ui.selectable_value(&mut self.shape_kind, k, k.name());
                                }
                            });
                        ui.separator();
                    }
                    let mut zoom_pct = (self.zoom * 100.0) as i32;
                    ui.label("Zoom:");
                    if ui.add(egui::Slider::new(&mut zoom_pct, 25..=800).text("%")).changed() {
                        self.zoom = zoom_pct as f32 / 100.0;
                    }
                    ui.separator();
                    ui.label(match self.tool {
                        Tool::CloneStamp | Tool::HealingBrush | Tool::CloneGlitch => "Alt+clique define a origem.",
                        Tool::Text => "Clique na tela para digitar.",
                        Tool::VerticalText => "Clique na tela para digitar na vertical.",
                        Tool::Pen => "Clique para o próximo ponto (Esc termina).",
                        Tool::PolyLasso => "Clique para o próximo ponto (Esc/Enter fecha a seleção).",
                        Tool::PathSelect => "Clique num objeto para selecionar e arrastar.",
                        Tool::Hand => "Arraste para rolar a tela.",
                        Tool::ZoomTool => "Clique aproxima, Alt+clique afasta.",
                        Tool::Move => "Arraste para mover a camada ativa.",
                        Tool::Lasso => "Desenhe um laço ao redor da área.",
                        Tool::MagicWand => "Clique numa cor para selecionar áreas parecidas.",
                        Tool::QuickSelect => "Pinte sobre o objeto para selecionar.",
                        Tool::ObjectSelect => "Clique no objeto para selecionar.",
                        Tool::Crop => "Arraste um retângulo para cortar.",
                        Tool::Gradient => "Arraste na tela para aplicar o gradiente.",
                        Tool::Shapes => "Arraste na tela para desenhar a forma.",
                        Tool::HistoryBrush => "Pinte para restaurar o estado anterior.",
                        Tool::Sponge => "Pinte para saturar (Alt = dessaturar).",
                        Tool::WarpBrush => "Arraste para empurrar os pixels.",
                        Tool::EllipseSelect => "Arraste para selecionar uma elipse.",
                        Tool::Select => "Arraste para selecionar um retângulo.",
                        _ => "Botão esquerdo usa a cor 1, o direito usa a cor 2.",
                    });
                });
            });

        // --- Caixa de ferramentas (esquerda, como no XP) ---
        egui::SidePanel::left("tools")
            .resizable(false)
            .frame(egui::Frame::new().fill(Color32::from_rgb(0x2B, 0x2B, 0x2B)))
            .default_width(80.0)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(Color32::from_rgb(0x38, 0x38, 0x38))
                    .inner_margin(egui::Margin::symmetric(4, 2))
                    .show(ui, |ui| {
                        ui.colored_label(Color32::from_rgb(0x8B, 0x35, 0xC8), "☠  FERRAMENTAS");
                    });
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                self.tool_group(ui, "tool_grid_move", Some("Mover e seleção"), &[Tool::Move, Tool::Select, Tool::EllipseSelect, Tool::Lasso, Tool::PolyLasso, Tool::MagicWand, Tool::QuickSelect, Tool::ObjectSelect, Tool::Crop, Tool::PathSelect]);
                self.tool_group(ui, "tool_grid_paint", Some("Pintura"), &[Tool::Picker, Tool::Brush, Tool::Pencil, Tool::Eraser, Tool::HealingBrush, Tool::CloneStamp, Tool::HistoryBrush, Tool::Blur, Tool::Sharpen, Tool::Smudge, Tool::Gradient, Tool::Fill, Tool::Dodge, Tool::Burn, Tool::Sponge]);
                self.tool_group(ui, "tool_grid_draw", Some("Desenho e texto"), &[Tool::Pen, Tool::Text, Tool::VerticalText, Tool::Shapes, Tool::Line]);
                ui.colored_label(Color32::from_rgb(0xC4, 0x4A, 0xFF), "☠  Glitch / Cyber");
                self.tool_group(ui, "tool_grid_glitch", None, &[Tool::RgbSplitBrush, Tool::Glitch, Tool::PixelSortBrush, Tool::DisplaceBrush, Tool::NoiseBrush, Tool::GrungeBrush, Tool::DitherBrush, Tool::CloneGlitch, Tool::WarpBrush]);
                self.tool_group(ui, "tool_grid_view", Some("Vista"), &[Tool::ZoomTool, Tool::Hand]);
                ui.separator();
                // Amostras cor 1 / cor 2 no pé da barra, como no Photoshop
                ui.label("Cor 1 / Cor 2:");
                ui.horizontal(|ui| {
                    ui.color_edit_button_srgba(&mut self.fg);
                    ui.color_edit_button_srgba(&mut self.bg);
                });
                if ui.button("🎨 Editar cor...").clicked() {
                    self.show_color_editor = true;
                }
                // ---- GRUNGE RÁPIDO (pedido do Victor) ----
                ui.separator();
                ui.colored_label(Color32::from_rgb(0x8B, 0x35, 0xC8), "☠  GRUNGE RÁPIDO");
                ui.label("Um clique, um efeito
na camada ativa:");
                for g in ["Grunge", "Ferrugem", "Arranhões", "Poeira", "Papel sujo", "Xerox", "Rasgo", "Queimado"] {
                    if ui.button(g).clicked() {
                        self.push_undo();
                        match g {
                            "Grunge" => self.grunge_overlay(),
                            "Ferrugem" => self.rust_texture(),
                            "Arranhões" => self.scratches(),
                            "Poeira" => self.dust_debris(),
                            "Papel sujo" => self.dirty_paper(),
                            "Xerox" => self.xerox_effect(),
                            "Rasgo" => self.digital_tear(),
                            _ => self.paper_burn(),
                        }
                        self.texture_dirty = true;
                    }
                }
                ui.label("☠ Pincel Grunge
desenha manchas.");
                });
            });

        // --- Painel de camadas (direita, estilo Photoshop) ---
        // Abas Camadas/Canais, filtro Tipo, modo/opacidade/preenchimento,
        // miniatura em cada linha, prévia da camada ativa e arrastar
        // manual (linha de inserção segue o mouse).
        egui::SidePanel::right("layers")
            .resizable(false)
            .frame(egui::Frame::new().fill(Color32::from_rgb(0x30, 0x30, 0x30)))
            .default_width(240.0)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(Color32::from_rgb(0x38, 0x38, 0x38))
                    .inner_margin(egui::Margin::symmetric(4, 2))
                    .show(ui, |ui| {
                        ui.colored_label(Color32::from_rgb(0xD4, 0xD4, 0xD4), "CAMADAS");
                    });
                ui.separator();
                // Abas (como no Photoshop: Camadas | Canais | ...)
                ui.horizontal(|ui| {
                    if ui.selectable_label(self.panel_tab == PanelTab::Camadas, "Camadas").clicked() {
                        self.panel_tab = PanelTab::Camadas;
                    }
                    if ui.selectable_label(self.panel_tab == PanelTab::Canais, "Canais").clicked() {
                        self.panel_tab = PanelTab::Canais;
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    match self.panel_tab {
                        PanelTab::Canais => {
                            ui.colored_label(
                                Color32::from_rgb(0x8B, 0x35, 0xC8),
                                "CANAIS — clique p/ ver só um na tela",
                            );
                            ui.separator();
                            let chans: [(usize, &str, Option<usize>); 4] = [
                                (3, "RGB", None),
                                (0, "Vermelho", Some(0)),
                                (1, "Verde", Some(1)),
                                (2, "Azul", Some(2)),
                            ];
                            for (thumb_i, name, preview) in chans {
                                let selected = self.channel_preview == preview;
                                let row = ui.horizontal(|ui| {
                                    let eye = if selected { "👁" } else { "🚫" };
                                    ui.label(eye);
                                    if let Some(t) = self.channel_thumbs.get(thumb_i) {
                                        ui.add(egui::Image::new(t).max_size(egui::vec2(36.0, 36.0)));
                                    }
                                    let _ = ui.selectable_label(selected, name);
                                });
                                if row.response.clicked() {
                                    self.channel_preview = preview;
                                    self.texture_dirty = true;
                                    self.status = match preview {
                                        None => "Canal RGB (normal).".to_string(),
                                        Some(c) => format!("Vendo só o canal {}.", ["vermelho", "verde", "azul"][c]),
                                    };
                                }
                            }
                            ui.separator();
                            ui.label("A prévia de canal é só na tela —\nsalvar e copiar usam o RGB.");
                        }
                        PanelTab::Camadas => {
                            // Filtro por tipo (como no Photoshop)
                            ui.horizontal(|ui| {
                                ui.label("Tipo:");
                                let cur = match self.layer_filter {
                                    None => "Todas",
                                    Some(k) => k.label(),
                                };
                                egui::ComboBox::from_id_salt("layer_kind_filter")
                                    .selected_text(cur)
                                    .show_ui(ui, |ui| {
                                        if ui.selectable_label(self.layer_filter.is_none(), "Todas").clicked() {
                                            self.layer_filter = None;
                                        }
                                        for k in [LayerKind::Imagem, LayerKind::Ajuste, LayerKind::Texto, LayerKind::Forma, LayerKind::Objeto] {
                                            if ui.selectable_label(self.layer_filter == Some(k), k.label()).clicked() {
                                                self.layer_filter = Some(k);
                                            }
                                        }
                                    });
                                for (k, icon) in [
                                    (LayerKind::Imagem, "🖼"),
                                    (LayerKind::Ajuste, "🎚"),
                                    (LayerKind::Texto, "T"),
                                    (LayerKind::Forma, "▭"),
                                    (LayerKind::Objeto, "◈"),
                                ] {
                                    let sel = self.layer_filter == Some(k);
                                    if ui
                                        .add(egui::Button::new(icon).selected(sel).min_size(egui::vec2(20.0, 20.0)))
                                        .on_hover_text(k.label())
                                        .clicked()
                                    {
                                        self.layer_filter = if sel { None } else { Some(k) };
                                    }
                                }
                            });
                            if !self.layers.is_empty() {
                                let idx = self.active_layer.min(self.layers.len() - 1);
                                // Modo de sobreposição + Opacidade.
                                // Menu com rolagem em vez de ComboBox: a lista
                                // tem 27 modos e o ComboBox não deixava clicar
                                // nos itens de baixo (sem rolagem).
                                ui.horizontal(|ui| {
                                    let mut blend = self.layers[idx].blend;
                                    ui.menu_button(blend.name(), |ui| {
                                        egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                                            for m in BlendMode::all() {
                                                let resp = ui.selectable_value(&mut blend, m, m.name());
                                                if resp.hovered() && self.blend_preview != Some(m) {
                                                    self.blend_preview = Some(m);
                                                    self.texture_dirty = true;
                                                }
                                                if resp.clicked() {
                                                    ui.close();
                                                }
                                            }
                                        });
                                    });
                                    if blend != self.layers[idx].blend {
                                        self.layers[idx].blend = blend;
                                        self.texture_dirty = true;
                                    }
                                    ui.label("Opacidade:");
                                    let mut pct = (self.layers[idx].opacity * 100.0).round() as i32;
                                    if ui.add(egui::DragValue::new(&mut pct).range(0..=100).suffix("%")).changed() {
                                        self.layers[idx].opacity = pct as f32 / 100.0;
                                        self.texture_dirty = true;
                                    }
                                });
                                // Cadeado + Preenchimento
                                ui.horizontal(|ui| {
                                    let locked = self.layers[idx].locked;
                                    if ui
                                        .small_button(if locked { "🔒" } else { "🔓" })
                                        .on_hover_text(if locked { "Camada trancada — clique p/ destravar" } else { "Trancar camada" })
                                        .clicked()
                                    {
                                        self.layers[idx].locked = !locked;
                                        self.status = if locked { "Camada destravada.".to_string() } else { "Camada trancada (não desenha nem move).".to_string() };
                                    }
                                    ui.label("Preenchimento:");
                                    let mut fpct = (self.layers[idx].fill * 100.0).round() as i32;
                                    if ui.add(egui::DragValue::new(&mut fpct).range(0..=100).suffix("%")).changed() {
                                        self.layers[idx].fill = fpct as f32 / 100.0;
                                        self.texture_dirty = true;
                                    }
                                });
                                if let Some(m) = self.blend_preview {
                                    ui.colored_label(
                                        Color32::from_rgb(0x35, 0xDD, 0xEB),
                                        format!("👁 Prévia ao vivo: {} — clique para aplicar.", m.name()),
                                    );
                                }
                            }
                            ui.separator();
                            // Lista: de cima para baixo (a última da lista é o Fundo).
                            // Arrastar pela alça ⠿ ou pela miniatura reordena; a linha
                            // neon mostra onde a camada vai cair. Com o filtro Tipo
                            // ativo, o arrastar fica desligado (a ordem ficaria ambígua).
                            self.layer_row_rects.clear();
                            let n = self.layers.len();
                            let filtering = self.layer_filter.is_some();
                            for rev in 0..n {
                                let i = n - 1 - rev;
                                if let Some(f) = self.layer_filter {
                                    if self.layers[i].kind() != f {
                                        continue;
                                    }
                                }
                                let (name, visible, is_active, blend) = (
                                    self.layers[i].name.clone(),
                                    self.layers[i].visible,
                                    i == self.active_layer,
                                    self.layers[i].blend,
                                );
                                let frame = egui::Frame::new()
                                    .fill(if is_active {
                                        Color32::from_rgb(0x5A, 0x2A, 0x7A)
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .inner_margin(egui::Margin::same(1));
                                let inner = frame.show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        // Alça de arrastar
                                        let (hrect, hresp) = ui.allocate_exact_size(egui::vec2(12.0, 36.0), egui::Sense::click_and_drag());
                                        ui.painter().text(
                                            hrect.center(),
                                            egui::Align2::CENTER_CENTER,
                                            "⠿",
                                            egui::FontId::default(),
                                            Color32::from_gray(150),
                                        );
                                        let eye = if visible { "👁" } else { "🚫" };
                                        if ui.small_button(eye).clicked() {
                                            self.layers[i].visible = !visible;
                                            self.texture_dirty = true;
                                        }
                                        let tresp = if let Some(t) = self.layer_thumbs.get(i) {
                                            ui.add(
                                                egui::Image::new(t)
                                                    .max_size(egui::vec2(36.0, 36.0))
                                                    .sense(egui::Sense::click_and_drag()),
                                            )
                                        } else {
                                            ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::hover()).1
                                        };
                                        if ui.selectable_label(is_active, &name).clicked() {
                                            self.active_layer = i;
                                            self.status = format!("Camada ativa: {}.", name);
                                        }
                                        // Modo de sobreposição (só quando não é Normal, como no Photoshop)
                                        if blend != BlendMode::Normal {
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                ui.colored_label(Color32::from_gray(150), blend.name());
                                            });
                                        }
                                        (hresp, tresp)
                                    })
                                });
                                let row_rect = inner.response.rect;
                                self.layer_row_rects.push((i, row_rect));
                                let (hresp, tresp) = inner.inner.inner;
                                if !filtering && (hresp.drag_started() || tresp.drag_started()) {
                                    self.layer_drag = Some(i);
                                }
                            }
                            if filtering {
                                ui.label("Filtro ativo — limpe o Tipo\npara reordenar as camadas.");
                            }
                            // Linha de inserção + destaque da camada arrastada
                            if let Some(from) = self.layer_drag {
                                if let Some(y) = ctx.input(|i| i.pointer.hover_pos()).map(|p| p.y) {
                                    if let Some(line_y) = self.layer_drop_line_y(y) {
                                        let x0 = self.layer_row_rects.first().map(|(_, r)| r.left()).unwrap_or(0.0);
                                        let x1 = self.layer_row_rects.first().map(|(_, r)| r.right()).unwrap_or(0.0);
                                        ui.painter().line_segment(
                                            [egui::Pos2::new(x0, line_y), egui::Pos2::new(x1, line_y)],
                                            egui::Stroke::new(2.0_f32, Color32::from_rgb(0xC4, 0x4A, 0xFF)),
                                        );
                                    }
                                    if let Some((_, r)) = self.layer_row_rects.iter().find(|(idx, _)| *idx == from) {
                                        ui.painter().rect_stroke(
                                            *r,
                                            1.0,
                                            egui::Stroke::new(1.0_f32, Color32::from_rgb(0xC4, 0x4A, 0xFF)),
                                            egui::StrokeKind::Middle,
                                        );
                                    }
                                    self.layer_drag_target = self.layer_drop_target(from, y);
                                }
                            }
                            ui.separator();
                            // Barra de botões embaixo (como no Photoshop)
                            ui.horizontal(|ui| {
                                if ui.button("＋ Nova").clicked() {
                                    self.add_layer();
                                }
                                if ui.button("⧉").on_hover_text("Duplicar camada").clicked() {
                                    self.duplicate_layer();
                                }
                                if ui.button("🗑").on_hover_text("Excluir camada").clicked() {
                                    self.delete_layer();
                                }
                                if ui.button("↑").on_hover_text("Mover para cima").clicked() {
                                    self.move_layer(true);
                                }
                                if ui.button("↓").on_hover_text("Mover para baixo").clicked() {
                                    self.move_layer(false);
                                }
                                if ui.button("Mesclar ↓").clicked() {
                                    self.merge_down();
                                }
                                if ui.button("Achatar").clicked() {
                                    self.flatten_layers();
                                }
                            });
                            ui.separator();
                            // Prévia da camada ativa (a imagem dela, maior)
                            if !self.layers.is_empty() {
                                let idx = self.active_layer.min(self.layers.len() - 1);
                                ui.colored_label(Color32::from_rgb(0x8B, 0x35, 0xC8), "PRÉVIA DA CAMADA ATIVA");
                                if let Some(tex) = &self.layer_preview_tex {
                                    let (lw, lh) = (self.layers[idx].image.width(), self.layers[idx].image.height());
                                    egui::Frame::new()
                                        .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(0x48, 0x48, 0x48)))
                                        .inner_margin(egui::Margin::same(2))
                                        .show(ui, |ui| {
                                            ui.add(egui::Image::new(tex).max_size(egui::vec2(200.0, 140.0)));
                                        });
                                    ui.label(format!("{} — {}x{} px", self.layers[idx].name, lw, lh));
                                }
                                ui.label("Camada ativa:");
                                let mut name = self.layers[idx].name.clone();
                                if ui.text_edit_singleline(&mut name).changed() {
                                    self.layers[idx].name = name;
                                }
                                ui.label(format!("{} camada(s) — a de cima desenha por último.", n));
                            }
                        }
                    }
                });
                // Soltar o botão do mouse confirma o arrastar de camada.
                if let Some(from) = self.layer_drag {
                    if ctx.input(|i| i.pointer.any_released()) {
                        if let Some(to) = self.layer_drag_target {
                            if to != from {
                                self.reorder_layer(from, to);
                            }
                        }
                        self.layer_drag = None;
                        self.layer_drag_target = None;
                    }
                }
            });

        // --- Paleta de cores + barra de status (embaixo) ---
        egui::TopBottomPanel::bottom("palette_status")
            .frame(egui::Frame::new().fill(Color32::from_rgb(0x30, 0x30, 0x30)))
            .show(ctx, |ui| {
            ui.horizontal(|ui| {
                // Caixinhas cor 1 / cor 2, como no Paint original
                let (fg_rect, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
                ui.painter().rect_filled(fg_rect, 2.0, self.fg);
                ui.painter().rect_stroke(fg_rect, 2.0, egui::Stroke::new(1.0_f32, Color32::BLACK), egui::StrokeKind::Middle);
                let (bg_rect, _) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::hover());
                ui.painter().rect_filled(bg_rect, 2.0, self.bg);
                ui.painter().rect_stroke(bg_rect, 2.0, egui::Stroke::new(1.0_f32, Color32::BLACK), egui::StrokeKind::Middle);
                ui.separator();
                for c in xp_palette() {
                    let btn = egui::Button::new("").fill(c).min_size(egui::vec2(20.0, 20.0));
                    if ui.add(btn).clicked() {
                        self.fg = c;
                    }
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(&self.status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!("{} — {}x{} — {:.0}%", self.tool.name(), cw, ch, self.zoom * 100.0));
                });
            });
        });

        // Se a prévia acabou (o menu de modos fechou ou o mouse saiu),
        // volta a mostrar o modo real da camada.
        if old_preview.is_some() && self.blend_preview.is_none() {
            self.texture_dirty = true;
        }
        if self.texture_dirty || self.texture.is_none() || self.preview_active != self.active_layer || self.layer_thumbs.len() != self.layers.len() {
            self.update_texture(ctx);
        }
        let tex_id = self.texture.as_ref().map(|t| t.id());

        // --- Tela de desenho (centro) ---
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::from_rgb(0x25, 0x25, 0x25)))
            .show(ctx, |ui| {
            egui::ScrollArea::both().scroll_source(egui::containers::scroll_area::ScrollSource { drag: self.tool == Tool::Hand, ..Default::default() }).show(ui, |ui| {
                let size = egui::vec2(cw as f32 * self.zoom, ch as f32 * self.zoom);
                // Prancheta centralizada (como no Photoshop): quando a tela
                // cabe no painel, ela fica no meio; quando é maior, rola a
                // partir do topo/esquerda como antes.
                let avail = ui.available_size();
                let pad_x = ((avail.x - size.x) / 2.0).max(0.0);
                let pad_y = ((avail.y - size.y) / 2.0).max(0.0);
                if pad_y > 0.0 {
                    ui.add_space(pad_y);
                }
                let (rect, response) = ui
                    .horizontal(|ui| {
                        if pad_x > 0.0 {
                            ui.add_space(pad_x);
                        }
                        ui.allocate_exact_size(size, egui::Sense::click_and_drag())
                    })
                    .inner;
                if let Some(id) = tex_id {
                    ui.painter().image(
                        id,
                        rect,
                        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                ui.painter().rect_stroke(rect, 0.0, egui::Stroke::new(1.0_f32, Color32::from_gray(140)), egui::StrokeKind::Middle);

                // --- Contorno do objeto selecionado (camada ativa) ---
                // Retângulo ciano ao redor do conteúdo + alças nos cantos
                // e no meio das bordas, como os controles de transformação
                // do Photoshop.
                if self.show_layer_outline {
                    if let Some((bx0, by0, bx1, by1)) = self.active_layer_bbox {
                        let cyan = Color32::from_rgb(0x35, 0xDD, 0xEB);
                        let p0 = rect.min + egui::vec2(bx0 as f32 * self.zoom, by0 as f32 * self.zoom);
                        let p1 = rect.min + egui::vec2((bx1 + 1) as f32 * self.zoom, (by1 + 1) as f32 * self.zoom);
                        let outline_rect = egui::Rect::from_min_max(p0, p1);
                        ui.painter().rect_stroke(outline_rect, 0.0, egui::Stroke::new(1.0_f32, cyan), egui::StrokeKind::Middle);
                        for hx in [0.0, 0.5, 1.0] {
                            for hy in [0.0, 0.5, 1.0] {
                                if (hx - 0.5_f32).abs() < 0.01 && (hy - 0.5_f32).abs() < 0.01 {
                                    continue;
                                }
                                let hp = egui::Pos2::new(
                                    outline_rect.min.x + outline_rect.width() * hx,
                                    outline_rect.min.y + outline_rect.height() * hy,
                                );
                                let hr = egui::Rect::from_center_size(hp, egui::vec2(6.0, 6.0));
                                ui.painter().rect_filled(hr, 1.0, Color32::WHITE);
                                ui.painter().rect_stroke(hr, 1.0, egui::Stroke::new(1.0_f32, cyan), egui::StrokeKind::Middle);
                            }
                        }
                    }
                }

                // Sobreposição visual: scanlines + barra de glitch animada (não grava na imagem)
                if self.show_scanlines || self.live_glitch {
                    for y in (0..ch).step_by(3) {
                        ui.painter().line_segment(
                            [
                                rect.min + egui::vec2(0.0, y as f32 * self.zoom),
                                rect.min + egui::vec2(cw as f32 * self.zoom, y as f32 * self.zoom),
                            ],
                            egui::Stroke::new(1.0_f32, Color32::from_black_alpha(50)),
                        );
                    }
                }
                if self.live_glitch {
                    ctx.request_repaint();
                    let t = ctx.input(|i| i.time);
                    let gy = ((t * 0.37) % 1.0) as f32 * ch as f32;
                    let bar = egui::Rect::from_min_max(
                        rect.min + egui::vec2(0.0, gy * self.zoom),
                        rect.min + egui::vec2(cw as f32 * self.zoom, (gy + 14.0) * self.zoom),
                    );
                    ui.painter().rect_filled(bar, 0.0, Color32::from_rgba_premultiplied(255, 0, 120, 40));
                    ui.painter().rect_filled(
                        egui::Rect::from_min_max(
                            rect.min + egui::vec2(0.0, ((gy + 200.0) % ch as f32) * self.zoom),
                            rect.min + egui::vec2(cw as f32 * self.zoom, ((gy + 206.0) % ch as f32) * self.zoom),
                        ),
                        0.0,
                        Color32::from_rgba_premultiplied(0, 255, 255, 35),
                    );
                }

                // Seleção: retângulo tracejado azul
                if let Some((x0, y0, x1, y1)) = self.selection {
                    let r = egui::Rect::from_min_max(
                        rect.min + egui::vec2(x0 as f32 * self.zoom, y0 as f32 * self.zoom),
                        rect.min + egui::vec2((x1 + 1) as f32 * self.zoom, (y1 + 1) as f32 * self.zoom),
                    );
                    ui.painter().rect_stroke(r, 0.0, egui::Stroke::new(1.0_f32, Color32::from_rgb(49, 106, 197)), egui::StrokeKind::Middle);
                }

                if response.hovered() {
                    if let Some(p) = response.hover_pos() {
                        let (x, y) = self.canvas_pos(rect, p);
                        if self.in_bounds(x, y) {
                            self.status = format!("{} — x: {}  y: {}  •  {}x{}", self.tool.name(), x, y, cw, ch);
                        }
                    }
                }

                // --- Caixa da transformação livre (Ctrl+T) ---
                if self.transform_active {
                    let (tx0, ty0, tx1, ty1) = self.transform_rect;
                    let tr = egui::Rect::from_min_max(
                        rect.min + egui::vec2(tx0 as f32 * self.zoom, ty0 as f32 * self.zoom),
                        rect.min + egui::vec2(tx1 as f32 * self.zoom, ty1 as f32 * self.zoom),
                    );
                    ui.painter().rect_stroke(tr, 0.0, egui::Stroke::new(1.0_f32, Color32::from_rgb(49, 106, 197)), egui::StrokeKind::Middle);
                    for hx in [tr.min.x, tr.center().x, tr.max.x] {
                        for hy in [tr.min.y, tr.center().y, tr.max.y] {
                            if (hx - tr.center().x).abs() < 0.01 && (hy - tr.center().y).abs() < 0.01 {
                                continue;
                            }
                            let h = egui::Rect::from_center_size(egui::pos2(hx, hy), egui::vec2(8.0, 8.0));
                            ui.painter().rect_filled(h, 1.0, Color32::WHITE);
                            ui.painter().rect_stroke(h, 1.0, egui::Stroke::new(1.0_f32, Color32::from_rgb(49, 106, 197)), egui::StrokeKind::Middle);
                        }
                    }
                    // Arrastar cantos / bordas / mover (Shift = manter proporção)
                    if response.drag_started() {
                        if let Some(p) = response.interact_pointer_pos() {
                            let (x, y) = self.canvas_pos(rect, p);
                            let tol = (10.0 / self.zoom) as i32;
                            let near = |v: i32, t: i32| (v - t).abs() <= tol;
                            if x < tx0 - tol || x > tx1 + tol || y < ty0 - tol || y > ty1 + tol {
                                self.transform_handle = None;
                            } else {
                                let handle = if near(x, tx0) && near(y, ty0) {
                                    TransformHandle::NW
                                } else if near(x, tx1) && near(y, ty0) {
                                    TransformHandle::NE
                                } else if near(x, tx0) && near(y, ty1) {
                                    TransformHandle::SW
                                } else if near(x, tx1) && near(y, ty1) {
                                    TransformHandle::SE
                                } else if near(y, ty0) && x > tx0 && x < tx1 {
                                    TransformHandle::N
                                } else if near(y, ty1) && x > tx0 && x < tx1 {
                                    TransformHandle::S
                                } else if near(x, tx0) && y > ty0 && y < ty1 {
                                    TransformHandle::W
                                } else if near(x, tx1) && y > ty0 && y < ty1 {
                                    TransformHandle::E
                                } else {
                                    TransformHandle::Move
                                };
                                self.transform_handle = Some(handle);
                                self.transform_drag_rect = self.transform_rect;
                                self.transform_drag_pos = (x, y);
                            }
                        }
                    }
                    if response.dragged() {
                        if let (Some(handle), Some(p)) = (self.transform_handle, response.interact_pointer_pos()) {
                            let (x, y) = self.canvas_pos(rect, p);
                            let shift = ctx.input(|i| i.modifiers.shift);
                            let (sx, sy) = self.transform_drag_pos;
                            let (mut rx0, mut ry0, mut rx1, mut ry1) = self.transform_drag_rect;
                            let (ow, oh) = (
                                self.transform_crop_rect.2 - self.transform_crop_rect.0,
                                self.transform_crop_rect.3 - self.transform_crop_rect.1,
                            );
                            let aspect = if oh > 0 { ow as f32 / oh as f32 } else { 1.0 };
                            match handle {
                                TransformHandle::Move => {
                                    let (dx, dy) = (x - sx, y - sy);
                                    rx0 += dx;
                                    ry0 += dy;
                                    rx1 += dx;
                                    ry1 += dy;
                                }
                                TransformHandle::SE => {
                                    rx1 = x;
                                    ry1 = y;
                                    if shift {
                                        ry1 = ry0 + ((rx1 - rx0) as f32 / aspect) as i32;
                                    }
                                }
                                TransformHandle::NW => {
                                    rx0 = x;
                                    ry0 = y;
                                    if shift {
                                        ry0 = ry1 - ((rx1 - rx0) as f32 / aspect) as i32;
                                    }
                                }
                                TransformHandle::NE => {
                                    rx1 = x;
                                    ry0 = y;
                                    if shift {
                                        ry0 = ry1 - ((rx1 - rx0) as f32 / aspect) as i32;
                                    }
                                }
                                TransformHandle::SW => {
                                    rx0 = x;
                                    ry1 = y;
                                    if shift {
                                        ry1 = ry0 + ((rx1 - rx0) as f32 / aspect) as i32;
                                    }
                                }
                                TransformHandle::E => {
                                    rx1 = x;
                                    if shift {
                                        let nh = ((rx1 - rx0) as f32 / aspect) as i32;
                                        let cy = (ry0 + ry1) / 2;
                                        ry0 = cy - nh / 2;
                                        ry1 = cy + nh / 2;
                                    }
                                }
                                TransformHandle::W => {
                                    rx0 = x;
                                    if shift {
                                        let nh = ((rx1 - rx0) as f32 / aspect) as i32;
                                        let cy = (ry0 + ry1) / 2;
                                        ry0 = cy - nh / 2;
                                        ry1 = cy + nh / 2;
                                    }
                                }
                                TransformHandle::N => {
                                    ry0 = y;
                                    if shift {
                                        let nw = ((ry1 - ry0) as f32 * aspect) as i32;
                                        let cx = (rx0 + rx1) / 2;
                                        rx0 = cx - nw / 2;
                                        rx1 = cx + nw / 2;
                                    }
                                }
                                TransformHandle::S => {
                                    ry1 = y;
                                    if shift {
                                        let nw = ((ry1 - ry0) as f32 * aspect) as i32;
                                        let cx = (rx0 + rx1) / 2;
                                        rx0 = cx - nw / 2;
                                        rx1 = cx + nw / 2;
                                    }
                                }
                            }
                            // Sem limite da tela: o retângulo pode sair da
                            // moldura (parte da imagem fora da tela) — era
                            // esse clamp que impedia redimensionar/mover
                            // com parte fora. Só o tamanho mínimo de 4px;
                            // o conteúdo fora é guardado pela camada, que
                            // cresce em apply_transform_rect.
                            if rx1 - rx0 < 4 {
                                if matches!(handle, TransformHandle::W | TransformHandle::NW | TransformHandle::SW) {
                                    rx0 = rx1 - 4;
                                } else if !matches!(handle, TransformHandle::Move) {
                                    rx1 = rx0 + 4;
                                }
                            }
                            if ry1 - ry0 < 4 {
                                if matches!(handle, TransformHandle::N | TransformHandle::NW | TransformHandle::NE) {
                                    ry0 = ry1 - 4;
                                } else if !matches!(handle, TransformHandle::Move) {
                                    ry1 = ry0 + 4;
                                }
                            }
                            if rx1 - rx0 >= 4 && ry1 - ry0 >= 4 {
                                self.apply_transform_rect((rx0, ry0, rx1, ry1));
                            }
                        }
                    }
                    if response.drag_stopped() {
                        self.transform_handle = None;
                    }
                }

                // --- Início do arrastar ---
                if !self.transform_active && response.drag_started() {
                    if let Some(p) = response.interact_pointer_pos() {
                        let (x, y) = self.canvas_pos(rect, p);
                        self.dragging = true;
                        self.drag_start = Some((x, y));
                        self.last_pos = Some((x, y));
                        match self.tool {
                            Tool::Select => {
                                if let Some((sx0, sy0, sx1, sy1)) = self.selection {
                                    if x >= sx0 && x <= sx1 && y >= sy0 && y <= sy1 && self.selection_img.is_some() {
                                        self.selection_moving = true;
                                        self.selection_origin = Some((sx0, sy0));
                                        self.drag_snapshot = Some(self.layers.clone());
                                    } else {
                                        self.commit_selection_move();
                                        self.drag_snapshot = Some(self.layers.clone());
                                    }
                                } else {
                                    self.drag_snapshot = Some(self.layers.clone());
                                }
                            }
                            Tool::Fill | Tool::Picker => {}
                            Tool::Move => {
                                self.push_undo();
                                self.drag_snapshot = Some(self.layers.clone());
                                self.move_last = Some((x, y));
                            }
                            Tool::Lasso => {
                                self.lasso_path = vec![(x, y)];
                                self.drag_snapshot = Some(self.layers.clone());
                            }
                            Tool::Crop => {
                                self.drag_snapshot = Some(self.layers.clone());
                                self.selection = None;
                                self.selection_img = None;
                                self.selection_masked = false;
                            }
                            Tool::CloneStamp => {
                                let alt = ctx.input(|i| i.modifiers.alt);
                                if alt {
                                    self.clone_src = Some((x, y));
                                    self.status = "Origem do carimbo definida.".to_string();
                                } else {
                                    self.push_undo();
                                    self.drag_snapshot = Some(self.layers.clone());
                                }
                            }
                            Tool::Gradient => {
                                self.gradient_start = Some((x, y));
                                self.last_pos = Some((x, y));
                                self.push_undo();
                                self.drag_snapshot = Some(self.layers.clone());
                            }
                            Tool::Blur | Tool::Sharpen | Tool::Smudge | Tool::Dodge | Tool::Burn => {
                                self.push_undo();
                                self.drag_snapshot = Some(self.layers.clone());
                                match self.tool {
                                    Tool::Blur => self.blur_at(x, y),
                                    Tool::Sharpen => self.sharpen_at(x, y),
                                    Tool::Smudge => self.smudge_at(x, y),
                                    Tool::Dodge => self.dodge_at(x, y),
                                    Tool::Burn => self.burn_at(x, y),
                                    _ => {}
                                }
                            }
                            Tool::GrungeBrush => {
                                self.push_undo();
                                self.drag_snapshot = Some(self.layers.clone());
                                self.grunge_stamp(x, y);
                            }
                            Tool::EllipseSelect => {
                                self.commit_selection_move();
                                self.drag_snapshot = Some(self.layers.clone());
                            }
                            Tool::PathSelect => {
                                // Seleciona o objeto sob o cursor e já começa a movê-lo
                                let (w, h) = (self.canvas.width() as i32, self.canvas.height() as i32);
                                let mask = Self::dilate_mask(&self.wand_mask(x, y, 48), w, h);
                                self.finish_masked_selection(mask, w, h);
                                if let Some((sx0, sy0, _, _)) = self.selection {
                                    if self.selection_img.is_some() {
                                        self.selection_moving = true;
                                        self.selection_origin = Some((sx0, sy0));
                                        self.drag_snapshot = Some(self.layers.clone());
                                    }
                                }
                            }
                            Tool::HealingBrush | Tool::CloneGlitch => {
                                let alt = ctx.input(|i| i.modifiers.alt);
                                if alt {
                                    self.clone_src = Some((x, y));
                                    self.status = "Origem definida.".to_string();
                                } else {
                                    self.push_undo();
                                    self.drag_snapshot = Some(self.layers.clone());
                                }
                            }
                            Tool::HistoryBrush | Tool::Sponge | Tool::RgbSplitBrush | Tool::PixelSortBrush | Tool::DisplaceBrush | Tool::NoiseBrush | Tool::DitherBrush | Tool::WarpBrush => {
                                self.push_undo();
                                self.drag_snapshot = Some(self.layers.clone());
                                match self.tool {
                                    Tool::HistoryBrush => self.history_brush_at(x, y),
                                    Tool::Sponge => self.sponge_at(x, y, !ctx.input(|i| i.modifiers.alt)),
                                    Tool::RgbSplitBrush => self.rgb_split_brush_at(x, y),
                                    Tool::PixelSortBrush => self.pixel_sort_brush_at(x, y),
                                    Tool::DisplaceBrush => self.displace_brush_at(x, y),
                                    Tool::NoiseBrush => self.noise_brush_at(x, y),
                                    Tool::DitherBrush => self.dither_brush_at(x, y),
                                    _ => {}
                                }
                            }
                            Tool::Shapes => {
                                self.drag_snapshot = Some(self.layers.clone());
                            }
                            Tool::QuickSelect | Tool::ObjectSelect | Tool::PolyLasso | Tool::VerticalText => {}
                            Tool::MagicWand | Tool::Pen | Tool::Text | Tool::Hand | Tool::ZoomTool => {}
                            _ => {
                                self.push_undo();
                                self.drag_snapshot = Some(self.layers.clone());
                                match self.tool {
                                    Tool::Pencil => self.stamp(x, y, 1, rgba(self.fg)),
                                    Tool::Brush => self.stamp(x, y, self.brush_size, rgba(self.fg)),
                                    Tool::Eraser => self.stamp(x, y, self.brush_size * 2, rgba(self.bg)),
                                    Tool::Glitch => self.glitch_stamp(x, y, rgba(self.fg)),
                                    _ => {}
                                }
                                self.texture_dirty = true;
                            }
                        }
                    }
                }

                // --- Arrastar ---
                if !self.transform_active && response.dragged() {
                    if let Some(p) = response.interact_pointer_pos() {
                        let (x, y) = self.canvas_pos(rect, p);
                        match self.tool {
                            Tool::Pencil => {
                                if let Some((lx, ly)) = self.last_pos {
                                    self.draw_line(lx, ly, x, y, 1, rgba(self.fg));
                                }
                                self.last_pos = Some((x, y));
                                self.texture_dirty = true;
                            }
                            Tool::Brush => {
                                if let Some((lx, ly)) = self.last_pos {
                                    self.draw_line(lx, ly, x, y, self.brush_size, rgba(self.fg));
                                }
                                self.last_pos = Some((x, y));
                                self.texture_dirty = true;
                            }
                            Tool::Eraser => {
                                if let Some((lx, ly)) = self.last_pos {
                                    self.draw_line(lx, ly, x, y, self.brush_size * 2, rgba(self.bg));
                                }
                                self.last_pos = Some((x, y));
                                self.texture_dirty = true;
                            }
                            Tool::RgbSplitBrush => {
                                self.rgb_split_brush_at(x, y);
                            }
                            Tool::PixelSortBrush => {
                                self.pixel_sort_brush_at(x, y);
                            }
                            Tool::DisplaceBrush => {
                                self.displace_brush_at(x, y);
                            }
                            Tool::NoiseBrush => {
                                self.noise_brush_at(x, y);
                            }
                            Tool::DitherBrush => {
                                self.dither_brush_at(x, y);
                            }
                            Tool::HistoryBrush => {
                                self.history_brush_at(x, y);
                            }
                            Tool::Sponge => {
                                self.sponge_at(x, y, !ctx.input(|i| i.modifiers.alt));
                            }
                            Tool::WarpBrush => {
                                if let Some((lx, ly)) = self.last_pos {
                                    let (dx, dy) = (x - lx, y - ly);
                                    self.warp_brush_at(x, y, dx, dy);
                                }
                                self.last_pos = Some((x, y));
                            }
                            Tool::HealingBrush => {
                                if let (Some((sx0, sy0)), Some((dx0, dy0))) = (self.clone_src, self.drag_start) {
                                    let (ox, oy) = (x - dx0, y - dy0);
                                    self.healing_stamp_at(x, y, sx0 + ox, sy0 + oy);
                                }
                            }
                            Tool::CloneGlitch => {
                                if let (Some((sx0, sy0)), Some((dx0, dy0))) = (self.clone_src, self.drag_start) {
                                    let (ox, oy) = (x - dx0, y - dy0);
                                    self.clone_glitch_stamp_at(x, y, sx0 + ox, sy0 + oy);
                                }
                            }
                            Tool::QuickSelect => {
                                // Só re-seleciona quando o ponto está fora da seleção atual
                                let inside = self
                                    .selection
                                    .map(|(x0, y0, x1, y1)| x >= x0 && x <= x1 && y >= y0 && y <= y1)
                                    .unwrap_or(false);
                                if !inside {
                                    let (w, h) = (self.canvas.width() as i32, self.canvas.height() as i32);
                                    let mask = self.wand_mask(x, y, 32);
                                    self.finish_masked_selection(mask, w, h);
                                }
                            }
                            Tool::EllipseSelect => {
                                if let Some((sx, sy)) = self.drag_start {
                                    self.selection = Some((sx.min(x), sy.min(y), sx.max(x), sy.max(y)));
                                }
                            }
                            Tool::Glitch => {
                                if let Some((lx, ly)) = self.last_pos {
                                    self.glitch_line(lx, ly, x, y);
                                }
                                self.last_pos = Some((x, y));
                                self.texture_dirty = true;
                            }
                            Tool::Line | Tool::Shapes => {
                                if let (Some(snap), Some((sx, sy))) = (&self.drag_snapshot, self.drag_start) {
                                    self.layers = snap.clone();
                                    match self.tool {
                                        Tool::Line => self.draw_line(sx, sy, x, y, self.brush_size.max(1), rgba(self.fg)),
                                        Tool::Shapes => self.draw_shape(sx, sy, x, y, self.shape_kind, rgba(self.fg), self.filled),
                                        _ => {}
                                    }
                                    self.texture_dirty = true;
                                }
                            }
                            Tool::Move => {
                                if let Some((lx, ly)) = self.move_last {
                                    self.shift_active_layer(x - lx, y - ly);
                                    self.move_last = Some((x, y));
                                }
                            }
                            Tool::Lasso => {
                                if self.lasso_path.last() != Some(&(x, y)) {
                                    self.lasso_path.push((x, y));
                                }
                            }
                            Tool::Crop => {
                                if let Some((sx, sy)) = self.drag_start {
                                    self.selection = Some((sx.min(x), sy.min(y), sx.max(x), sy.max(y)));
                                }
                            }
                            Tool::CloneStamp => {
                                if let (Some((sx0, sy0)), Some((dx0, dy0))) = (self.clone_src, self.drag_start) {
                                    let (ox, oy) = (x - dx0, y - dy0);
                                    let r = self.brush_size.max(2);
                                    let src_img = self.active_clone();
                                    let mut img = src_img.clone();
                                    let (offx, offy) = self.active_offset();
                                    for ddy in -r..=r {
                                        for ddx in -r..=r {
                                            if ddx * ddx + ddy * ddy > r * r {
                                                continue;
                                            }
                                            let (tx, ty) = (x + ddx - offx, y + ddy - offy);
                                            let (sx, sy) = (sx0 + ox + ddx - offx, sy0 + oy + ddy - offy);
                                            if Self::img_in_bounds(&img, tx, ty)
                                                && Self::img_in_bounds(&src_img, sx, sy)
                                            {
                                                img.put_pixel(tx as u32, ty as u32, *src_img.get_pixel(sx as u32, sy as u32));
                                            }
                                        }
                                    }
                                    self.set_active(img);
                                    self.texture_dirty = true;
                                }
                            }
                            Tool::Gradient => {
                                self.last_pos = Some((x, y));
                            }
                            Tool::Blur => {
                                self.blur_at(x, y);
                            }
                            Tool::Sharpen => {
                                self.sharpen_at(x, y);
                            }
                            Tool::Smudge => {
                                self.smudge_at(x, y);
                            }
                            Tool::Dodge => {
                                self.dodge_at(x, y);
                            }
                            Tool::Burn => {
                                self.burn_at(x, y);
                            }
                            Tool::GrungeBrush => {
                                self.grunge_stamp(x, y);
                            }
                            Tool::Select | Tool::PathSelect => {
                                if self.selection_moving {
                                    if let (Some(snap), Some((ox, oy)), Some((sx, sy))) =
                                        (&self.drag_snapshot, self.selection_origin, self.drag_start)
                                    {
                                        let dx = x - sx;
                                        let dy = y - sy;
                                        if let (Some(img), Some((_, _, ex, ey))) = (&self.selection_img, self.selection) {
                                            let (sw, sh) = (ex - ox + 1, ey - oy + 1);
                                            let _ = (sw, sh);
                                            let sel_w = img.width() as i32;
                                            let sel_h = img.height() as i32;
                                            let sel_pixels: Vec<(i32, i32, Rgba<u8>)> = img
                                                .enumerate_pixels()
                                                .map(|(px, py, pix)| (px as i32, py as i32, *pix))
                                                .collect();
                                            self.layers = snap.clone();
                                            let nx = ox + dx;
                                            let ny = oy + dy;
                                            for (px, py, pix) in sel_pixels {
                                                let tx = nx + px;
                                                let ty = ny + py;
                                                if self.in_bounds(tx, ty) && (!self.selection_masked || pix[3] > 0) {
                                                    self.set_px(tx, ty, pix);
                                                }
                                            }
                                            self.selection = Some((nx, ny, nx + sel_w - 1, ny + sel_h - 1));
                                            self.texture_dirty = true;
                                        }
                                    }
                                } else if self.tool == Tool::Select {
                                    if let Some((sx, sy)) = self.drag_start {
                                        self.selection = Some((sx.min(x), sy.min(y), sx.max(x), sy.max(y)));
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }

                // --- Fim do arrastar ---
                if !self.transform_active && response.drag_stopped() {
                    self.dragging = false;
                    match self.tool {
                        Tool::Lasso => {
                            self.finish_lasso();
                            self.drag_snapshot = None;
                        }
                        Tool::Crop => {
                            if let Some((x0, y0, x1, y1)) = self.selection {
                                if x1 - x0 > 4 && y1 - y0 > 4 {
                                    self.crop_canvas(x0, y0, x1, y1);
                                } else {
                                    self.selection = None;
                                }
                            }
                            self.drag_snapshot = None;
                        }
                        Tool::Gradient => {
                            if let (Some((sx, sy)), Some((ex, ey))) = (self.gradient_start, self.last_pos) {
                                if (ex - sx).abs() > 2 || (ey - sy).abs() > 2 {
                                    self.gradient_fill(sx, sy, ex, ey);
                                }
                            }
                            self.gradient_start = None;
                            self.drag_snapshot = None;
                        }
                        Tool::Move => {
                            self.move_last = None;
                            self.drag_snapshot = None;
                        }
                        Tool::Smudge => {
                            self.smudge_color = None;
                            self.drag_snapshot = None;
                        }
                        Tool::EllipseSelect => {
                            if let Some((x0, y0, x1, y1)) = self.selection {
                                if x1 - x0 > 4 && y1 - y0 > 4 {
                                    self.ellipse_selection(x0, y0, x1, y1);
                                } else {
                                    self.selection = None;
                                }
                            }
                            self.drag_snapshot = None;
                        }
                        Tool::Select | Tool::PathSelect => {
                            if self.selection_moving {
                                self.selection_moving = false;
                                self.drag_snapshot = None;
                                self.status = "Seleção movida. Clique fora dela para fixar.".to_string();
                            } else if self.tool == Tool::Select {
                                if let Some((x0, y0, x1, y1)) = self.selection {
                                let (w, h) = ((x1 - x0 + 1).max(1), (y1 - y0 + 1).max(1));
                                if w > 2 && h > 2 {
                                    self.push_undo();
                                    let mut img = RgbaImage::new(w as u32, h as u32);
                                    for yy in 0..h {
                                        for xx in 0..w {
                                            if self.in_bounds(x0 + xx, y0 + yy) {
                                                img.put_pixel(xx as u32, yy as u32, self.active_pixel(x0 + xx, y0 + yy));
                                            }
                                        }
                                    }
                                    // Recorta: apaga a área na camada ativa
                                    for yy in y0..=y1 {
                                        for xx in x0..=x1 {
                                            self.erase_px(xx, yy);
                                        }
                                    }
                                    // Cola de volta na mesma posição (flutuante)
                                    for (px, py, pix) in img.enumerate_pixels() {
                                        let tx = x0 + px as i32;
                                        let ty = y0 + py as i32;
                                        if self.in_bounds(tx, ty) {
                                            self.set_px(tx, ty, *pix);
                                        }
                                    }
                                    self.selection_img = Some(img);
                                    self.texture_dirty = true;
                                    self.status = "Seleção pronta — arraste para mover.".to_string();
                                } else {
                                    self.selection = None;
                                }
                                }
                            }
                            self.drag_snapshot = None;
                        }
                        _ => {
                            self.drag_snapshot = None;
                        }
                    }
                    self.drag_start = None;
                    self.last_pos = None;
                }

                // --- Clique simples: balde, conta-gotas, ponto ---
                if !self.transform_active && response.clicked() {
                    if let Some(p) = response.interact_pointer_pos() {
                        let (x, y) = self.canvas_pos(rect, p);
                        match self.tool {
                            Tool::Fill => {
                                if self.in_bounds(x, y) {
                                    self.push_undo();
                                    self.flood_fill(x, y, rgba(self.fg));
                                    self.status = "Área preenchida.".to_string();
                                }
                            }
                            Tool::Picker => {
                                if self.in_bounds(x, y) {
                                    let px = *self.canvas.get_pixel(x as u32, y as u32);
                                    self.fg = Color32::from_rgb(px[0], px[1], px[2]);
                                    self.status = "Cor capturada como cor 1.".to_string();
                                }
                            }
                            Tool::Select => {
                                // Clique fora da seleção fixa ela
                                if let Some((sx0, sy0, sx1, sy1)) = self.selection {
                                    if !(x >= sx0 && x <= sx1 && y >= sy0 && y <= sy1) {
                                        self.selection = None;
                                        self.selection_img = None;
                                        self.selection_masked = false;
                                        self.texture_dirty = true;
                                    }
                                }
                            }
                            Tool::Pencil => {
                                self.push_undo();
                                self.stamp(x, y, 1, rgba(self.fg));
                                self.texture_dirty = true;
                            }
                            Tool::Brush => {
                                self.push_undo();
                                self.stamp(x, y, self.brush_size, rgba(self.fg));
                                self.texture_dirty = true;
                            }
                            Tool::Eraser => {
                                self.push_undo();
                                self.stamp(x, y, self.brush_size * 2, rgba(self.bg));
                                self.texture_dirty = true;
                            }
                            Tool::RgbSplitBrush => {
                                self.push_undo();
                                self.rgb_split_brush_at(x, y);
                            }
                            Tool::PixelSortBrush => {
                                self.push_undo();
                                self.pixel_sort_brush_at(x, y);
                            }
                            Tool::DisplaceBrush => {
                                self.push_undo();
                                self.displace_brush_at(x, y);
                            }
                            Tool::NoiseBrush => {
                                self.push_undo();
                                self.noise_brush_at(x, y);
                            }
                            Tool::DitherBrush => {
                                self.push_undo();
                                self.dither_brush_at(x, y);
                            }
                            Tool::HistoryBrush => {
                                self.push_undo();
                                self.history_brush_at(x, y);
                            }
                            Tool::Sponge => {
                                self.push_undo();
                                self.sponge_at(x, y, !ctx.input(|i| i.modifiers.alt));
                            }
                            Tool::QuickSelect => {
                                self.magic_wand_select(x, y);
                            }
                            Tool::ObjectSelect | Tool::PathSelect => {
                                if self.in_bounds(x, y) {
                                    let (w, h) = (self.canvas.width() as i32, self.canvas.height() as i32);
                                    let mask = Self::dilate_mask(&self.wand_mask(x, y, 48), w, h);
                                    self.finish_masked_selection(mask, w, h);
                                }
                            }
                            Tool::PolyLasso => {
                                if self.poly_points.is_empty() {
                                    self.push_undo();
                                }
                                self.poly_points.push((x, y));
                                self.status = "Laço Poligonal: clique para o próximo ponto (Esc/Enter fecha).".to_string();
                            }
                            Tool::HealingBrush => {
                                let alt = ctx.input(|i| i.modifiers.alt);
                                if alt {
                                    self.clone_src = Some((x, y));
                                    self.status = "Origem da cura definida.".to_string();
                                } else if let Some((sx0, sy0)) = self.clone_src {
                                    self.push_undo();
                                    self.healing_stamp_at(x, y, sx0, sy0);
                                } else {
                                    self.status = "Pincel de Recuperação: segure Alt e clique para definir a origem.".to_string();
                                }
                            }
                            Tool::CloneGlitch => {
                                let alt = ctx.input(|i| i.modifiers.alt);
                                if alt {
                                    self.clone_src = Some((x, y));
                                    self.status = "Origem do clone definida.".to_string();
                                } else if let Some((sx0, sy0)) = self.clone_src {
                                    self.push_undo();
                                    self.clone_glitch_stamp_at(x, y, sx0, sy0);
                                } else {
                                    self.status = "Clone Glitch: segure Alt e clique para definir a origem.".to_string();
                                }
                            }
                            Tool::Glitch => {
                                self.push_undo();
                                self.glitch_stamp(x, y, rgba(self.fg));
                                self.texture_dirty = true;
                            }
                            Tool::MagicWand => {
                                self.magic_wand_select(x, y);
                            }
                            Tool::CloneStamp => {
                                let alt = ctx.input(|i| i.modifiers.alt);
                                if alt {
                                    self.clone_src = Some((x, y));
                                    self.status = "Origem do carimbo definida.".to_string();
                                } else if let Some((sx0, sy0)) = self.clone_src {
                                    self.push_undo();
                                    let r = self.brush_size.max(2);
                                    let src_img = self.active_clone();
                                    let mut img = src_img.clone();
                                    let (offx, offy) = self.active_offset();
                                    for ddy in -r..=r {
                                        for ddx in -r..=r {
                                            if ddx * ddx + ddy * ddy > r * r {
                                                continue;
                                            }
                                            let (tx, ty) = (x + ddx - offx, y + ddy - offy);
                                            let (sx, sy) = (sx0 + ddx - offx, sy0 + ddy - offy);
                                            if Self::img_in_bounds(&img, tx, ty)
                                                && Self::img_in_bounds(&src_img, sx, sy)
                                            {
                                                img.put_pixel(tx as u32, ty as u32, *src_img.get_pixel(sx as u32, sy as u32));
                                            }
                                        }
                                    }
                                    self.set_active(img);
                                    self.texture_dirty = true;
                                } else {
                                    self.status = "Carimbo: segure Alt e clique para definir a origem.".to_string();
                                }
                            }
                            Tool::ZoomTool => {
                                let alt = ctx.input(|i| i.modifiers.alt);
                                if alt {
                                    self.zoom = (self.zoom / 1.25).clamp(0.25, 8.0);
                                } else {
                                    self.zoom = (self.zoom * 1.25).clamp(0.25, 8.0);
                                }
                            }
                            Tool::Text | Tool::VerticalText => {
                                self.text_pos = (x, y);
                                self.load_system_fonts();
                                match self.tool {
                                    Tool::Text => {
                                        if self.text_mode == TextMode::Vertical {
                                            self.text_mode = TextMode::Normal;
                                        }
                                    }
                                    Tool::VerticalText => self.text_mode = TextMode::Vertical,
                                    _ => {}
                                }
                                self.show_text_dialog = true;
                            }
                            Tool::Pen => {
                                if self.pen_points.is_empty() {
                                    self.push_undo();
                                }
                                if let Some(&(lx, ly)) = self.pen_points.last() {
                                    self.draw_line(lx, ly, x, y, self.brush_size.max(1), rgba(self.fg));
                                    self.texture_dirty = true;
                                }
                                self.pen_points.push((x, y));
                                self.status = "Caneta: clique para o próximo ponto (Esc para terminar).".to_string();
                            }
                            Tool::GrungeBrush => {
                                self.push_undo();
                                self.grunge_stamp(x, y);
                            }
                            Tool::Blur => {
                                self.push_undo();
                                self.blur_at(x, y);
                            }
                            Tool::Sharpen => {
                                self.push_undo();
                                self.sharpen_at(x, y);
                            }
                            Tool::Smudge => {
                                self.push_undo();
                                self.smudge_at(x, y);
                                self.smudge_color = None;
                            }
                            Tool::Dodge => {
                                self.push_undo();
                                self.dodge_at(x, y);
                            }
                            Tool::Burn => {
                                self.push_undo();
                                self.burn_at(x, y);
                            }
                            _ => {}
                        }
                    }
                }
                if !self.transform_active && response.secondary_clicked() {
                    if let Some(p) = response.interact_pointer_pos() {
                        let (x, y) = self.canvas_pos(rect, p);
                        match self.tool {
                            Tool::ZoomTool => {
                                self.zoom = (self.zoom / 1.25).clamp(0.25, 8.0);
                            }
                            Tool::CloneStamp => {
                                self.clone_src = Some((x, y));
                                self.status = "Origem do carimbo definida.".to_string();
                            }
                            Tool::Fill => {
                                if self.in_bounds(x, y) {
                                    self.push_undo();
                                    self.flood_fill(x, y, rgba(self.bg));
                                }
                            }
                            Tool::Picker => {
                                if self.in_bounds(x, y) {
                                    let px = *self.canvas.get_pixel(x as u32, y as u32);
                                    self.bg = Color32::from_rgb(px[0], px[1], px[2]);
                                    self.status = "Cor capturada como cor 2.".to_string();
                                }
                            }
                            _ => {}
                        }
                    }
                }
            });
        });

        // --- Janela do diálogo de Ajustes ---
        if let Some(adj) = self.adjust_dialog {
            egui::Window::new(format!("Ajuste — {}", adj.name()))
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.colored_label(
                        Color32::from_rgb(0x35, 0xDD, 0xEB),
                        "Mexa nos sliders e veja a prévia ao vivo na tela.",
                    );
                    for (i, (label, min, max)) in adj.sliders().iter().enumerate() {
                        ui.add(egui::Slider::new(&mut self.adjust_params[i], *min..=*max).text(*label));
                    }
                    let (need_a, need_b) = adj.needs_colors();
                    if need_a {
                        ui.horizontal(|ui| {
                            ui.label("Cor A:");
                            ui.color_edit_button_srgba(&mut self.adjust_color_a);
                        });
                    }
                    if need_b {
                        ui.horizontal(|ui| {
                            ui.label("Cor B:");
                            ui.color_edit_button_srgba(&mut self.adjust_color_b);
                        });
                    }
                    if adj.is_live() {
                        let live = (adj, self.adjust_params, self.adjust_color_a, self.adjust_color_b);
                        if self.adjust_live != Some(live) {
                            self.adjust_live = Some(live);
                            self.texture_dirty = true;
                        }
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("✔  Aplicar").clicked() {
                            self.apply_adjustment_dialog();
                        }
                        if ui.button("Cancelar").clicked() {
                            self.adjust_dialog = None;
                            self.adjust_live = None;
                            self.texture_dirty = true;
                        }
                    });
                });
        }

        // --- Janela de texto ---
        if self.show_text_dialog {
            egui::Window::new("Texto — digite e aplique")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(format!("Estilo: {}", self.text_mode.name()));
                    ui.horizontal(|ui| {
                        ui.label("Fonte:");
                        egui::ComboBox::from_id_salt("text_font")
                            .selected_text(&self.text_font)
                            .width(180.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.text_font, "Pixel (3×5)".to_string(), "Pixel (3×5)");
                                for (name, _) in &self.fonts {
                                    ui.selectable_value(&mut self.text_font, name.clone(), name);
                                }
                            });
                    });
                    if self.fonts.is_empty() {
                        ui.label("Nenhuma fonte do sistema encontrada — só a pixel.");
                    } else {
                        ui.label(format!("{} fontes do sistema. Tamanho = nº × 8 px.", self.fonts.len()));
                    }
                    ui.text_edit_singleline(&mut self.text_input);
                    ui.add(egui::Slider::new(&mut self.text_size, 1..=8).text("Tamanho"));
                    ui.horizontal(|ui| {
                        if ui.button("✔  Aplicar texto").clicked() {
                            self.push_undo();
                            let (pos, txt, size, mode) = (self.text_pos, self.text_input.clone(), self.text_size, self.text_mode);
                            self.draw_text_mode(pos.0, pos.1, &txt, size, mode);
                            self.show_text_dialog = false;
                            self.texture_dirty = true;
                        }
                        if ui.button("Cancelar").clicked() {
                            self.show_text_dialog = false;
                        }
                    });
                });
        }

        // --- Janela do editor de gradiente ---
        if self.show_gradient_editor {
            egui::Window::new("Gradiente — editor")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Tipo:");
                        egui::ComboBox::from_id_salt("gradient_type")
                            .selected_text(self.gradient_type.name())
                            .show_ui(ui, |ui| {
                                for t in [
                                    GradientType::Linear,
                                    GradientType::Radial,
                                    GradientType::Reflected,
                                    GradientType::Angle,
                                    GradientType::Diamond,
                                ] {
                                    ui.selectable_value(&mut self.gradient_type, t, t.name());
                                }
                            });
                    });
                    // Prévia do gradiente atual
                    let stops = self.gradient_stops();
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(240.0, 24.0), egui::Sense::hover());
                    let painter = ui.painter_at(rect);
                    for i in 0..240 {
                        let t = i as f32 / 239.0;
                        let c = Self::sample_gradient(&stops, t);
                        painter.rect_filled(
                            egui::Rect::from_min_max(
                                egui::Pos2::new(rect.min.x + i as f32, rect.min.y),
                                egui::Pos2::new(rect.min.x + i as f32 + 1.0, rect.max.y),
                            ),
                            0.0,
                            egui::Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]),
                        );
                    }
                    ui.label("Pré-definições:");
                    egui::Grid::new("gradient_presets").num_columns(2).spacing([4.0, 4.0]).show(ui, |ui| {
                        if ui.button("Cor 1 → Cor 2").clicked() {
                            self.gradient_stops = None;
                            self.status = "Gradiente: cor 2 → cor 1.".to_string();
                        }
                        if ui.button("Preto → Branco").clicked() {
                            self.gradient_stops = Some(vec![(0.0, Rgba([0, 0, 0, 255])), (1.0, Rgba([255, 255, 255, 255]))]);
                        }
                        if ui.button("Arco-íris").clicked() {
                            self.gradient_stops = Some(vec![
                                (0.0, Rgba([255, 0, 0, 255])),
                                (0.2, Rgba([255, 165, 0, 255])),
                                (0.4, Rgba([255, 255, 0, 255])),
                                (0.6, Rgba([0, 200, 0, 255])),
                                (0.8, Rgba([0, 0, 255, 255])),
                                (1.0, Rgba([139, 53, 200, 255])),
                            ]);
                        }
                        if ui.button("Fogo").clicked() {
                            self.gradient_stops = Some(vec![
                                (0.0, Rgba([255, 255, 0, 255])),
                                (0.5, Rgba([255, 120, 0, 255])),
                                (1.0, Rgba([255, 0, 0, 255])),
                            ]);
                        }
                        if ui.button("Oceano").clicked() {
                            self.gradient_stops = Some(vec![
                                (0.0, Rgba([53, 221, 235, 255])),
                                (0.5, Rgba([0, 80, 255, 255])),
                                (1.0, Rgba([0, 0, 90, 255])),
                            ]);
                        }
                        if ui.button("Vaporwave").clicked() {
                            self.gradient_stops = Some(vec![
                                (0.0, Rgba([255, 0, 229, 255])),
                                (0.5, Rgba([139, 53, 200, 255])),
                                (1.0, Rgba([53, 221, 235, 255])),
                            ]);
                        }
                        if ui.button("Neon").clicked() {
                            self.gradient_stops = Some(vec![
                                (0.0, Rgba([0, 0, 0, 255])),
                                (0.5, Rgba([196, 74, 255, 255])),
                                (1.0, Rgba([53, 221, 235, 255])),
                            ]);
                        }
                        if ui.button("Transparente → Cor 1").clicked() {
                            let mut c0 = rgba(self.fg);
                            c0[3] = 0;
                            self.gradient_stops = Some(vec![(0.0, c0), (1.0, rgba(self.fg))]);
                        }
                    });
                    ui.label("Arraste na tela com a ferramenta Gradiente para aplicar.");
                    if ui.button("Fechar").clicked() {
                        self.show_gradient_editor = false;
                    }
                });
        }

        // --- Janela Sobre ---
        if self.show_about {
            egui::Window::new("Sobre o cybergrunge")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("☠  cybergrunge — clone do MS Paint do Windows XP, modo cyber grunge");
                    ui.label("Feito em Rust com egui / eframe.");
                    ui.label("Desenhe, salve em PNG/JPG/BMP e divirta-se.");
                    ui.label("Dica: botão esquerdo usa a cor 1, o direito usa a cor 2.");
                    ui.label(format!("Versão: v{} (Ajuda > Verificar atualizações...)", APP_VERSION));
                    if let Some(e) = &self.update_error {
                        ui.label(format!("Não consegui verificar atualização: {}", e));
                    }
                    if ui.button("Fechar").clicked() {
                        self.show_about = false;
                    }
                });
        }

        // --- Janela Atualização disponível (v10) ---
        if self.show_update {
            let remote = self.update_remote.unwrap_or(APP_VERSION);
            egui::Window::new("Atualização disponível")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "Saiu a versão v{} no GitHub (esta é a v{}).",
                        remote, APP_VERSION
                    ));
                    ui.label("O .exe não consegue se substituir sozinho enquanto está rodando, então baixa a nova versão e troca o arquivo com o programa fechado.");
                    ui.horizontal(|ui| {
                        if ui.button("Baixar nova versão").clicked() {
                            ctx.open_url(egui::OpenUrl::new_tab(UPDATE_RELEASES_URL));
                            self.show_update = false;
                        }
                        if ui.button("Depois").clicked() {
                            self.show_update = false;
                        }
                    });
                });
        }

        // --- Aviso: main.rs local mais novo que o .exe (v10) ---
        if self.show_source_warning {
            egui::Window::new("main.rs alterado")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("O arquivo src/main.rs foi alterado depois que este .exe foi compilado.");
                    ui.label("Este .exe ainda é a versão antiga. Para atualizar, recompile:");
                    ui.label("cargo build --release");
                    ui.label("e abra o novo cybergrunge.exe gerado em target/release.");
                    if ui.button("Entendi").clicked() {
                        self.show_source_warning = false;
                    }
                });
        }

        // --- Janela Redimensionar ---
        if self.show_resize {
            egui::Window::new("Redimensionar imagem")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Largura:");
                        ui.add(egui::DragValue::new(&mut self.resize_w).range(16..=3000));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Altura:");
                        ui.add(egui::DragValue::new(&mut self.resize_h).range(16..=3000));
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Aplicar").clicked() {
                            let (w, h) = (self.resize_w as u32, self.resize_h as u32);
                            self.resize_canvas_to(w, h);
                            self.show_resize = false;
                        }
                        if ui.button("Cancelar").clicked() {
                            self.show_resize = false;
                        }
                    });
                });
        }

        // --- Janela Versões do arquivo (v9) ---
        if self.show_versions {
            let mut close = false;
            let mut restore_idx: Option<usize> = None;
            let mut delete_idx: Option<usize> = None;
            let mut snapshot_now = false;
            let mut open_folder = false;
            egui::Window::new("Versões do arquivo")
                .collapsible(false)
                .resizable(true)
                .default_size([520.0, 380.0])
                .show(ctx, |ui| {
                    let title = match &self.file_path {
                        Some(p) => p
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| "arquivo".to_string()),
                        None => "Sem título — salve o arquivo primeiro".to_string(),
                    };
                    ui.label(format!("Arquivo: {}", title));
                    if let Some(p) = &self.file_path {
                        ui.label(format!("Pasta: {}", Self::versions_dir_for(p).display()));
                    }
                    ui.horizontal(|ui| {
                        if ui.button("📸  Criar versão agora").clicked() {
                            snapshot_now = true;
                        }
                        if ui.button("📂  Abrir pasta de versões").clicked() {
                            open_folder = true;
                        }
                        if ui.button("Fechar").clicked() {
                            close = true;
                        }
                    });
                    ui.separator();
                    if self.file_path.is_none() {
                        ui.label("Salve o arquivo (Ctrl+S) para começar o histórico de versões.");
                    } else if self.versions.is_empty() {
                        ui.label("Nenhuma versão ainda. A primeira é criada no próximo Salvar (Ctrl+S).");
                    } else {
                        ui.label(format!(
                            "{} versão(ões) — cada Salvar cria uma nova, sem duplicar quando nada mudou.",
                            self.versions.len()
                        ));
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for (i, v) in self.versions.iter().enumerate().rev() {
                                ui.horizontal(|ui| {
                                    ui.label(format!(
                                        "v{:03}  •  {}  •  {}x{}  •  {}",
                                        v.number,
                                        v.timestamp,
                                        v.width,
                                        v.height,
                                        format_bytes(v.size_bytes)
                                    ));
                                    if ui.button("Restaurar").clicked() {
                                        restore_idx = Some(i);
                                    }
                                    if ui.button("Excluir").clicked() {
                                        delete_idx = Some(i);
                                    }
                                });
                                ui.label(format!(
                                    "    {} — {}",
                                    if v.project_path.is_some() { "com camadas" } else { "só imagem" },
                                    v.file_name
                                ));
                            }
                        });
                    }
                    ui.separator();
                    ui.label("Restaurar traz a versão de volta com as camadas — o arquivo atual não é sobrescrito; o próximo Ctrl+S cria uma versão nova a partir dela.");
                });
            if snapshot_now {
                self.snapshot_version_now();
            }
            if open_folder {
                if let Some(p) = self.file_path.clone() {
                    Self::open_versions_folder(&Self::versions_dir_for(&p));
                }
            }
            if let Some(i) = restore_idx {
                self.restore_version(i);
            }
            if let Some(i) = delete_idx {
                self.delete_version(i);
            }
            if close {
                self.show_versions = false;
            }
        }

        // --- Editor de cor ---
        if self.show_color_editor {
            egui::Window::new("Editar cor")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("Cor 1 (primeiro plano):");
                    ui.color_edit_button_srgba(&mut self.fg);
                    ui.label("Cor 2 (segundo plano):");
                    ui.color_edit_button_srgba(&mut self.bg);
                    if ui.button("Fechar").clicked() {
                        self.show_color_editor = false;
                    }
                });
        }

        // --- Janela Novo arquivo: define o tamanho em px ANTES de criar ---
        if self.show_new_file {
            egui::Window::new("Novo arquivo")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("Defina o tamanho da tela em pixels:");
                    ui.horizontal(|ui| {
                        ui.label("Largura:");
                        ui.add(egui::DragValue::new(&mut self.new_w).range(16..=3000).suffix(" px"));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Altura:");
                        ui.add(egui::DragValue::new(&mut self.new_h).range(16..=3000).suffix(" px"));
                    });
                    ui.label(format!("= {} × {} px  ({} megapixels)", self.new_w, self.new_h, (self.new_w as f32 * self.new_h as f32 / 1_000_000.0)));
                    ui.separator();
                    ui.label("Tamanhos prontos:");
                    ui.horizontal(|ui| {
                        for (label, w, h) in [
                            ("640×480", 640, 480),
                            ("800×600", 800, 600),
                            ("1024×768", 1024, 768),
                        ] {
                            if ui.button(label).clicked() {
                                self.new_w = w;
                                self.new_h = h;
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        for (label, w, h) in [
                            ("1280×720", 1280, 720),
                            ("1920×1080", 1920, 1080),
                            ("512×512", 512, 512),
                            ("256×256", 256, 256),
                        ] {
                            if ui.button(label).clicked() {
                                self.new_w = w;
                                self.new_h = h;
                            }
                        }
                    });
                    ui.separator();
                    ui.label("Cor de fundo:");
                    ui.horizontal(|ui| {
                        ui.color_edit_button_srgba(&mut self.new_bg);
                        if ui.button("Branco").clicked() {
                            self.new_bg = Color32::WHITE;
                        }
                        if ui.button("Preto").clicked() {
                            self.new_bg = Color32::BLACK;
                        }
                        if ui.button("Bege XP").clicked() {
                            self.new_bg = Color32::from_rgb(236, 233, 216);
                        }
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("✅  Criar").clicked() {
                            let (w, h) = (self.new_w as u32, self.new_h as u32);
                            self.new_canvas(w, h);
                            self.show_new_file = false;
                        }
                        if ui.button("Cancelar").clicked() {
                            self.show_new_file = false;
                        }
                    });
                });
        }

        // --- Janela Glitch Lab (com rolagem: cabe em qualquer tela) ---
        if self.show_glitch {
            egui::Window::new("⚡ Glitch Lab — experimental (de propósito!)")
                .collapsible(false)
                .resizable(true)
                .default_size([360.0, 560.0])
                .max_width(420.0)
                .show(ctx, |ui| {
                    ui.colored_label(
                        Color32::from_rgb(0xC4, 0x4A, 0xFF),
                        "Tudo aqui é aplicado na camada ativa. Desfaça com Ctrl+Z.",
                    );
                    egui::ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
                        ui.label("Intensidade dos efeitos:");
                        ui.add(egui::Slider::new(&mut self.glitch_rgb, 0..=40).text("RGB shift (px)"));
                        ui.add(egui::Slider::new(&mut self.glitch_slices, 0..=60).text("Fatias (%)"));
                        ui.add(egui::Slider::new(&mut self.glitch_noise, 0..=100).text("Ruído"));
                        ui.add(egui::Slider::new(&mut self.glitch_blocks, 0..=30).text("Blocos"));
                        egui::CollapsingHeader::new(
                            egui::RichText::new("⚡ Efeitos clássicos").color(Color32::from_rgb(0xC4, 0x4A, 0xFF)).strong(),
                        )
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if ui.button("RGB Shift").clicked() {
                                    self.push_undo();
                                    let dx = self.glitch_rgb;
                                    self.rgb_shift(dx);
                                }
                                if ui.button("Fatias").clicked() {
                                    self.push_undo();
                                    let a = self.glitch_slices;
                                    self.slice_glitch(a);
                                }
                                if ui.button("Ruído").clicked() {
                                    self.push_undo();
                                    let a = self.glitch_noise;
                                    self.add_noise(a);
                                }
                            });
                            ui.horizontal(|ui| {
                                if ui.button("Scanlines").clicked() {
                                    self.push_undo();
                                    self.scanlines_effect();
                                }
                                if ui.button("Onda").clicked() {
                                    self.push_undo();
                                    self.wave_effect(8);
                                }
                                if ui.button("Blocos").clicked() {
                                    self.push_undo();
                                    let n = self.glitch_blocks;
                                    self.block_glitch(n);
                                }
                                if ui.button("Pixel Sort").clicked() {
                                    self.push_undo();
                                    self.pixel_sort();
                                }
                            });
                            ui.horizontal(|ui| {
                                if ui.button("🎲 Glitch aleatório").clicked() {
                                    self.push_undo();
                                    self.random_glitch();
                                }
                                if ui.button("📼 VHS").clicked() {
                                    self.push_undo();
                                    self.vhs_effect();
                                }
                                if ui.button("Inverter").clicked() {
                                    self.push_undo();
                                    self.invert_active();
                                }
                                if ui.button("Corromper").clicked() {
                                    self.push_undo();
                                    self.corrupt_random();
                                }
                            });
                        });
                        egui::CollapsingHeader::new(
                            egui::RichText::new("🌀 Distorções famosas").color(Color32::from_rgb(0x35, 0xDD, 0xEB)).strong(),
                        )
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if ui.button("Pixelar").clicked() {
                                    self.push_undo();
                                    self.pixelate(8);
                                }
                                if ui.button("Redemoinho").clicked() {
                                    self.push_undo();
                                    self.swirl(120.0);
                                }
                                if ui.button("Olho de peixe").clicked() {
                                    self.push_undo();
                                    self.fisheye(0.6);
                                }
                                if ui.button("Ondulação").clicked() {
                                    self.push_undo();
                                    self.ripple(10.0, 0.05);
                                }
                            });
                            ui.horizontal(|ui| {
                                if ui.button("Caleidoscópio").clicked() {
                                    self.push_undo();
                                    self.kaleidoscope();
                                }
                                if ui.button("Derreter 🫠").clicked() {
                                    self.push_undo();
                                    self.melt();
                                }
                                if ui.button("Eco / Rastros").clicked() {
                                    self.push_undo();
                                    self.echo_trails();
                                }
                                if ui.button("Aberração radial").clicked() {
                                    self.push_undo();
                                    self.radial_aberration();
                                }
                            });
                        });
                        egui::CollapsingHeader::new(
                            egui::RichText::new("🤪 Glitch absurdo / bizarro").color(Color32::from_rgb(57, 255, 20)).strong(),
                        )
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if ui.button("DATAMOSH").clicked() {
                                    self.push_undo();
                                    self.datamosh();
                                }
                                if ui.button("Barras glitch").clicked() {
                                    self.push_undo();
                                    self.glitch_bars();
                                }
                                if ui.button("Embaralhar linhas").clicked() {
                                    self.push_undo();
                                    self.shuffle_rows();
                                }
                                if ui.button("Ácido 🌈").clicked() {
                                    self.push_undo();
                                    self.acid_trip();
                                }
                            });
                            ui.horizontal(|ui| {
                                if ui.button("Matiz por linha").clicked() {
                                    self.push_undo();
                                    self.hue_shift_rows();
                                }
                                if ui.button("Trocar canais").clicked() {
                                    self.push_undo();
                                    self.channel_swap();
                                }
                                if ui.button("Solarizar").clicked() {
                                    self.push_undo();
                                    self.solarize(128);
                                }
                                if ui.button("Bordas (Sobel)").clicked() {
                                    self.push_undo();
                                    self.sobel_edge();
                                }
                            });
                            ui.horizontal(|ui| {
                                if ui.button("Relevo").clicked() {
                                    self.push_undo();
                                    self.emboss();
                                }
                                if ui.button("Meio-tom").clicked() {
                                    self.push_undo();
                                    self.halftone(6);
                                }
                            });
                        });
                        egui::CollapsingHeader::new(
                            egui::RichText::new("👁 Só visual (não grava na imagem)").color(Color32::from_rgb(255, 235, 0)).strong(),
                        )
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.checkbox(&mut self.show_scanlines, "Mostrar scanlines na tela");
                            ui.checkbox(&mut self.live_glitch, "Glitch ao vivo na tela (animado)");
                        });
                        egui::CollapsingHeader::new(
                            egui::RichText::new("🎨 Dithering").color(Color32::from_rgb(185, 103, 255)).strong(),
                        )
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.label("Modo (difusão de erro / ordenado):");
                            for chunk in [
                                [DitherMode::FloydSteinberg, DitherMode::Atkinson, DitherMode::Jarvis, DitherMode::Stucki].as_slice(),
                                [DitherMode::Burkes, DitherMode::Sierra3, DitherMode::Sierra2, DitherMode::SierraLite].as_slice(),
                                [DitherMode::Bayer2, DitherMode::Bayer4, DitherMode::Bayer8, DitherMode::Bayer16].as_slice(),
                                [DitherMode::Clustered, DitherMode::RandomNoise, DitherMode::Threshold].as_slice(),
                            ] {
                                ui.horizontal(|ui| {
                                    for m in chunk {
                                        ui.selectable_value(&mut self.dither_mode, *m, m.name());
                                    }
                                });
                            }
                            ui.label("Paleta:");
                            for chunk in [
                                [DitherPalette::Cores, DitherPalette::Cinza, DitherPalette::PretoBranco, DitherPalette::PaletaXP].as_slice(),
                                [DitherPalette::GameBoy, DitherPalette::Cga, DitherPalette::Pico8, DitherPalette::Commodore64].as_slice(),
                                [DitherPalette::ZxSpectrum, DitherPalette::Sepia, DitherPalette::Vaporwave, DitherPalette::Matrix].as_slice(),
                                [DitherPalette::Fire, DitherPalette::Ansi].as_slice(),
                            ] {
                                ui.horizontal(|ui| {
                                    for pal in chunk {
                                        ui.selectable_value(&mut self.dither_palette, *pal, pal.name());
                                    }
                                });
                            }
                            ui.add(egui::Slider::new(&mut self.dither_levels, 2..=8).text("Níveis de cor"));
                            if ui.button("🎨  Aplicar dithering na camada ativa").clicked() {
                                self.push_undo();
                                let (m, pal, lv) = (self.dither_mode, self.dither_palette, self.dither_levels);
                                self.apply_dither(m, pal, lv);
                            }
                        });
                    });
                    ui.separator();
                    if ui.button("Fechar Glitch Lab").clicked() {
                        self.show_glitch = false;
                    }
                });
        }

        ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.title()));
    }
}

// Baixa uma imagem pela URL usando a API nativa do Windows
// (URLDownloadToFile, do Internet Explorer/Edge — usa o TLS do sistema).
// Sem dependência extra. Só existe no Windows — o fallback por URL só
// é usado lá mesmo.
#[cfg(windows)]
fn download_image(url: &str) -> Result<RgbaImage, String> {
    use windows_sys::Win32::System::Com::Urlmon::URLDownloadToFileW;
    let url_w: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
    let tmp = std::env::temp_dir()
        .join(format!("cybergrunge-paste-{}.tmp", std::process::id()));
    let tmp_w: Vec<u16> = tmp
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let hr = unsafe {
        URLDownloadToFileW(
            std::ptr::null_mut(),
            url_w.as_ptr(),
            tmp_w.as_ptr(),
            0,
            std::ptr::null_mut(),
        )
    };
    if hr != 0 {
        return Err(format!("download falhou (código {:#x})", hr));
    }
    let bytes = std::fs::read(&tmp).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&tmp);
    image::load_from_memory(&bytes)
        .map(|i| i.to_rgba8())
        .map_err(|e| e.to_string())
}

// ================= ÁREA DE TRANSFERÊNCIA NATIVA DO WINDOWS =================
// O arboard só lê PNG e DIBV5 no Windows. Este módulo lê os mesmos
// formatos direto da API do Windows (e ainda o CF_DIB do Firefox),
// sem desistir no primeiro formato que falhar, e extrai a URL da
// imagem do "HTML Format" que o navegador coloca junto.
#[cfg(windows)]
mod win_clipboard {
    use image::RgbaImage;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
        RegisterClipboardFormatA,
    };
    use windows_sys::Win32::System::Ole::{CF_DIB, CF_DIBV5};
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    struct ClipboardGuard;
    impl ClipboardGuard {
        fn open() -> Option<Self> {
            unsafe {
                if OpenClipboard(std::ptr::null_mut()) == 0 {
                    None
                } else {
                    Some(ClipboardGuard)
                }
            }
        }
    }
    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            unsafe {
                CloseClipboard();
            }
        }
    }

    fn register_format(name: &str) -> u32 {
        let c = std::ffi::CString::new(name).unwrap();
        unsafe { RegisterClipboardFormatA(c.as_ptr() as *const u8) }
    }

    fn read_format(fmt: u32) -> Option<Vec<u8>> {
        let _guard = ClipboardGuard::open()?;
        unsafe {
            if IsClipboardFormatAvailable(fmt) == 0 {
                return None;
            }
            let h = GetClipboardData(fmt);
            if h.is_null() {
                return None;
            }
            let ptr = GlobalLock(h as HANDLE);
            if ptr.is_null() {
                return None;
            }
            let size = GlobalSize(h as HANDLE);
            let bytes = std::slice::from_raw_parts(ptr as *const u8, size).to_vec();
            GlobalUnlock(h as HANDLE);
            Some(bytes)
        }
    }

    pub fn read_image() -> Result<RgbaImage, String> {
        // 1) PNG (Chrome/Edge colocam a imagem em PNG)
        let png_fmt = register_format("PNG");
        if png_fmt != 0 {
            if let Some(bytes) = read_format(png_fmt) {
                if let Ok(img) = image::load_from_memory(&bytes) {
                    return Ok(img.to_rgba8());
                }
                // PNG presente mas inválido: NÃO desiste, cai para o DIB.
            }
        }
        // 2) DIBV5 (Chrome/Edge) e DIB (Firefox)
        for fmt in [CF_DIBV5 as u32, CF_DIB as u32] {
            if let Some(bytes) = read_format(fmt) {
                if let Ok(img) = decode_dib(&bytes) {
                    return Ok(img);
                }
            }
        }
        Err("nenhum formato de imagem (PNG/DIBV5/DIB) na área de transferência".to_string())
    }

    fn decode_dib(dib: &[u8]) -> Result<RgbaImage, String> {
        if dib.len() < 4 {
            return Err("DIB curto demais".into());
        }
        let header_size = u32::from_le_bytes(dib[0..4].try_into().unwrap()) as usize;
        if header_size == 0 || dib.len() < header_size {
            return Err("DIB inválido".into());
        }
        // O DIB é um BMP sem o cabeçalho de arquivo de 14 bytes: monta um.
        let mut bmp = Vec::with_capacity(14 + dib.len());
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&((14 + dib.len()) as u32).to_le_bytes());
        bmp.extend_from_slice(&[0u8; 4]);
        bmp.extend_from_slice(&((14 + header_size) as u32).to_le_bytes());
        bmp.extend_from_slice(dib);
        image::load_from_memory(&bmp)
            .map(|i| i.to_rgba8())
            .map_err(|e| e.to_string())
    }

    // Extrai a primeira URL de imagem (src="https://...") do "HTML Format"
    // que o navegador coloca na área de transferência junto com a imagem.
    pub fn read_html_image_url() -> Option<String> {
        let fmt = register_format("HTML Format");
        if fmt == 0 {
            return None;
        }
        let bytes = read_format(fmt)?;
        let text = String::from_utf8_lossy(&bytes);
        let b = text.as_bytes();
        let mut i = 0;
        while i + 4 <= b.len() {
            if (b[i] | 32) == b's' && (b[i + 1] | 32) == b'r' && (b[i + 2] | 32) == b'c' && b[i + 3] == b'=' {
                let mut j = i + 4;
                while j < b.len() && (b[j] == b' ' || b[j] == b'\t' || b[j] == b'\n' || b[j] == b'\r') {
                    j += 1;
                }
                if j < b.len() && (b[j] == b'"' || b[j] == b'\'') {
                    let q = b[j];
                    let start = j + 1;
                    let mut k = start;
                    while k < b.len() && b[k] != q {
                        k += 1;
                    }
                    let url = &text[start..k];
                    if url.starts_with("http://") || url.starts_with("https://") {
                        return Some(url.to_string());
                    }
                }
                i = j + 1;
            } else {
                i += 1;
            }
        }
        None
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1024.0, 720.0])
            .with_min_inner_size([640.0, 480.0])
            .with_title("Sem título - cybergrunge"),
        ..Default::default()
    };
    eframe::run_native(
        "cybergrunge",
        options,
        Box::new(|_cc| Ok(Box::new(PaintApp::default()))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flatten_layer_larger_than_canvas_does_not_panic() {
        // Reprodução do crash ao abrir .jpg: camada maior que a tela.
        // O achatado agora tem sempre o tamanho da TELA (o documento);
        // a camada maior é recortada só na exibição/salvar — sem pânico.
        let mut app = PaintApp::default();
        app.layers = vec![Layer::new("Fundo", 2000, 1500, Some(Rgba([255, 0, 0, 255])))];
        let flat = app.flatten();
        assert_eq!(flat.width(), app.canvas.width());
        assert_eq!(flat.height(), app.canvas.height());
        assert_eq!(*flat.get_pixel(799, 599), Rgba([255, 0, 0, 255]));
    }

    #[test]
    fn blend_modes_do_not_panic_or_nan() {
        for mode in BlendMode::all() {
            let b = blend_rgb(mode, [0.2, 0.5, 0.8], [0.9, 0.1, 0.4], 3, 7);
            assert!(b.iter().all(|v| v.is_finite()), "{:?} gerou NaN/infinito", mode);
            // Divisão por zero e afins não podem explodir:
            let b2 = blend_rgb(mode, [0.0, 1.0, 0.5], [0.0, 1.0, 0.5], 0, 0);
            assert!(b2.iter().all(|v| v.is_finite()), "{:?} com 0/1 gerou NaN", mode);
        }
    }

    #[test]
    fn dither_quantize_stays_in_range() {
        for pal in [
            DitherPalette::Cores,
            DitherPalette::Cinza,
            DitherPalette::PretoBranco,
            DitherPalette::PaletaXP,
            DitherPalette::GameBoy,
        ] {
            let q = PaintApp::quantize_pixel([200.0, 30.0, 130.0], pal, 4);
            assert!(q.iter().all(|v| (0.0..=255.0).contains(v)), "{:?} fora do range", pal);
        }
    }
}

#[cfg(test)]
mod tests_transform {
    use super::*;

    #[test]
    fn transform_does_not_leave_ghost_behind() {
        // Reprodução do bug do print: redimensionar deixava a imagem
        // original no fundo. Depois de mover/escalar, o lugar original
        // tem que estar vazio (transparente) na camada ativa.
        let mut app = PaintApp::default();
        // Camada 2 com um quadrado vermelho em (10,10)-(19,19)
        let mut layer = Layer::new("Teste", 100, 100, None);
        for y in 10..20 {
            for x in 10..20 {
                layer.image.put_pixel(x, y, Rgba([255, 0, 0, 255]));
            }
        }
        app.layers.push(layer);
        app.active_layer = 1;
        app.start_transform();
        assert_eq!(app.transform_rect, (10, 10, 20, 20));
        app.apply_transform_rect((50, 50, 60, 60));
        assert_eq!(app.active_pixel(15, 15), Rgba([0, 0, 0, 0]));
        assert_eq!(app.active_pixel(55, 55), Rgba([255, 0, 0, 255]));
        // Esc cancela e traz a original de volta
        app.cancel_transform();
        assert_eq!(app.active_pixel(15, 15), Rgba([255, 0, 0, 255]));
        assert_eq!(app.active_pixel(55, 55), Rgba([0, 0, 0, 0]));
    }

    #[test]
    fn bayer_matrix_is_a_permutation() {
        for size in [2, 4, 8, 16] {
            let m = bayer_matrix(size);
            let mut vals: Vec<u32> = m.iter().flatten().copied().collect();
            vals.sort();
            assert_eq!(vals, (0..(size * size) as u32).collect::<Vec<_>>());
        }
    }

    #[test]
    fn new_dither_modes_do_not_panic() {
        let mut app = PaintApp::default();
        for mode in [
            DitherMode::Jarvis,
            DitherMode::Stucki,
            DitherMode::Burkes,
            DitherMode::Sierra3,
            DitherMode::Sierra2,
            DitherMode::SierraLite,
            DitherMode::Bayer2,
            DitherMode::Bayer16,
            DitherMode::Clustered,
            DitherMode::RandomNoise,
        ] {
            app.apply_dither(mode, DitherPalette::Pico8, 4);
        }
    }
}

#[cfg(test)]
mod tests_layers {
    use super::*;

    #[test]
    fn reorder_layer_moves_and_keeps_active_on_dragged() {
        let mut app = PaintApp::default();
        app.layers = vec![
            Layer::new("Fundo", 10, 10, None),
            Layer::new("Meio", 10, 10, None),
            Layer::new("Topo", 10, 10, None),
        ];
        app.active_layer = 0;
        app.reorder_layer(0, 1);
        assert_eq!(app.layers[0].name, "Meio");
        assert_eq!(app.layers[1].name, "Fundo");
        assert_eq!(app.layers[2].name, "Topo");
        assert_eq!(app.active_layer, 1);
        app.reorder_layer(2, 0);
        assert_eq!(app.layers[0].name, "Topo");
    }

    #[test]
    fn blend_preview_changes_flatten_but_not_save() {
        let mut app = PaintApp::default();
        // Fundo branco + camada ativa vermelha por cima
        app.layers = vec![
            Layer::new("Fundo", 4, 4, Some(Rgba([255, 255, 255, 255]))),
            Layer::new("Vermelha", 4, 4, Some(Rgba([255, 0, 0, 255]))),
        ];
        app.active_layer = 1;
        let normal = app.flatten();
        let preview = app.flatten_with(Some(BlendMode::Difference));
        assert_ne!(normal.get_pixel(0, 0), preview.get_pixel(0, 0));
        // flatten() (o que salvar/copiar usam) ignora a prévia
        app.blend_preview = Some(BlendMode::Difference);
        assert_eq!(app.flatten().get_pixel(0, 0), normal.get_pixel(0, 0));
    }
}

#[cfg(test)]
mod tests_v5 {
    use super::*;

    fn test_app(w: u32, h: u32) -> PaintApp {
        let mut app = PaintApp::default();
        app.layers = vec![Layer::new("Fundo", w, h, Some(Rgba([128, 128, 128, 255])))];
        app.canvas = RgbaImage::new(w, h);
        app.active_layer = 0;
        app
    }

    #[test]
    fn font_glyphs_render_pixels() {
        for ch in "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789".chars() {
            let g = PaintApp::font_glyph(ch);
            assert!(g.iter().any(|row| *row != 0), "glifo vazio: {}", ch);
        }
        let mut img = RgbaImage::new(200, 20);
        PaintApp::draw_text_px(&mut img, 0, 0, "CYBER", 2, Rgba([255, 255, 255, 255]));
        assert!(img.pixels().any(|p| p[0] == 255));
    }

    #[test]
    fn point_in_polygon_square() {
        let path = vec![(0, 0), (10, 0), (10, 10), (0, 10)];
        assert!(PaintApp::point_in_polygon(5, 5, &path));
        assert!(!PaintApp::point_in_polygon(15, 5, &path));
    }

    #[test]
    fn adjustment_pixel_stays_in_range() {
        for adj in [
            Adjustment::BrightnessContrast,
            Adjustment::Levels,
            Adjustment::Curves,
            Adjustment::Exposure,
            Adjustment::Vibrance,
            Adjustment::HueSaturation,
            Adjustment::ColorBalance,
            Adjustment::BlackWhite,
            Adjustment::PhotoFilter,
            Adjustment::ChannelMixer,
            Adjustment::ColorLookup,
            Adjustment::Posterize,
            Adjustment::Threshold,
            Adjustment::GradientMap,
            Adjustment::SelectiveColor,
            Adjustment::ShadowsHighlights,
            Adjustment::HdrTonize,
            Adjustment::ReplaceColor,
        ] {
            let out = PaintApp::apply_adjustment_pixel(
                [0.2, 0.5, 0.8],
                adj,
                [50.0, 50.0, 50.0, 50.0],
                [1.0, 0.5, 0.0],
                [0.0, 0.0, 1.0],
            );
            assert!(out.iter().all(|v| (0.0..=1.0).contains(v)), "{:?} fora do range: {:?}", adj, out);
        }
    }

    #[test]
    fn new_effects_do_not_panic() {
        let mut app = test_app(64, 48);
        app.glitch_displace();
        app.crt_effect();
        app.signal_corruption();
        app.digital_tear();
        app.holographic();
        app.compression_artifacts();
        app.chromatic_aberration();
        app.grunge_overlay();
        app.concrete_texture();
        app.dirty_paper();
        app.scratches();
        app.dust_debris();
        app.rust_texture();
        app.film_grain();
        app.xerox_effect();
        app.photocopy();
        app.ink_bleed();
        app.distressed_edges();
        app.vintage_print();
        app.paper_burn();
        app.warp();
        app.liquify();
        app.fragment();
        app.shatter();
        app.stretch();
        app.perspective_glitch();
        app.databending();
        app.duotone();
        app.tritone();
        app.threshold_effect(128);
        app.color_quantize(4);
        app.gradient_map();
        app.rgb_channels(1);
        app.palette_reduction();
        app.color_indexing();
        app.ascii_effect();
        app.layer_corruption();
        app.merge_glitch();
        assert_eq!(app.active_image().width(), 64);
        assert_eq!(app.active_image().height(), 48);
    }

    #[test]
    fn layer_generators_create_layers() {
        let mut app = test_app(32, 32);
        let n = app.layers.len();
        app.texture_layer();
        app.noise_layer();
        app.displacement_layer();
        app.scanline_layer();
        app.adjustment_layer();
        assert_eq!(app.layers.len(), n + 5);
        app.glitch_layer();
        assert_eq!(app.layers.len(), n + 6);
    }

    #[test]
    fn shift_and_crop_work() {
        let mut app = test_app(32, 32);
        for y in 4..8 {
            for x in 4..8 {
                app.layers[0].image.put_pixel(x, y, Rgba([255, 0, 0, 255]));
            }
        }
        app.shift_active_layer(4, 0);
        assert_eq!(app.active_pixel(8, 5), Rgba([255, 0, 0, 255]));
        // o lugar original volta a ser o cinza do fundo
        assert_eq!(app.active_pixel(4, 5), Rgba([128, 128, 128, 255]));
        app.crop_canvas(4, 0, 15, 15);
        assert_eq!(app.canvas.width(), 12);
        assert_eq!(app.canvas.height(), 16);
    }

    #[test]
    fn magic_wand_selects_uniform_area() {
        let mut app = test_app(32, 32);
        for y in 10..20 {
            for x in 10..20 {
                app.layers[0].image.put_pixel(x, y, Rgba([255, 0, 0, 255]));
            }
        }
        app.magic_wand_select(15, 15);
        assert!(app.selection.is_some());
        let (x0, y0, x1, y1) = app.selection.unwrap();
        assert_eq!((x0, y0, x1, y1), (10, 10, 19, 19));
    }

    #[test]
    fn equalize_match_and_invert() {
        let mut app = test_app(32, 32);
        app.apply_adjustment(Adjustment::Equalize, [0.0; 4], Color32::BLACK, Color32::WHITE);
        app.layers.push(Layer::new("Topo", 32, 32, Some(Rgba([200, 100, 50, 255]))));
        app.active_layer = 1;
        app.apply_adjustment(Adjustment::MatchColor, [0.0; 4], Color32::BLACK, Color32::WHITE);
        // Equalizar o cinza uniforme virou a camada de baixo em branco (255),
        // então a camada uniforme casa com 255 e depois inverte para preto
        assert_eq!(app.active_pixel(0, 0), Rgba([255, 255, 255, 255]));
        app.apply_adjustment(Adjustment::Invert, [0.0; 4], Color32::BLACK, Color32::WHITE);
        assert_eq!(app.active_pixel(0, 0), Rgba([0, 0, 0, 255]));
    }

    #[test]
    fn text_modes_render() {
        let mut app = test_app(64, 32);
        for mode in [
            TextMode::Normal,
            TextMode::Glitch,
            TextMode::Pixel,
            TextMode::Liquid,
            TextMode::Outline,
            TextMode::Noise,
            TextMode::Displace,
            TextMode::Vertical,
            TextMode::Broken,
            TextMode::Distressed,
        ] {
            app.draw_text_mode(2, 2, "AB", 2, mode);
        }
        assert!(app.active_image().pixels().any(|p| p[3] > 0));
    }

    #[test]
    fn retouch_brushes_do_not_panic() {
        let mut app = test_app(32, 32);
        app.blur_at(16, 16);
        app.sharpen_at(16, 16);
        app.smudge_at(16, 16);
        app.dodge_at(16, 16);
        app.burn_at(16, 16);
        app.grunge_stamp(16, 16);
        app.gradient_fill(0, 0, 31, 31);
    }
}

#[cfg(test)]
mod tests_v6 {
    use super::*;

    #[test]
    fn fill_multiplies_opacity_in_flatten() {
        let mut app = PaintApp::default();
        app.layers = vec![
            Layer::new("Fundo", 4, 4, Some(Rgba([255, 255, 255, 255]))),
            Layer::new("Topo", 4, 4, Some(Rgba([0, 0, 0, 255]))),
        ];
        app.active_layer = 1;
        app.layers[1].opacity = 1.0;
        app.layers[1].fill = 0.5;
        let flat = app.flatten();
        // preto a 50% sobre branco = cinza ~128
        let px = *flat.get_pixel(0, 0);
        assert!((120..=135).contains(&px[0]), "fill 50% deveria dar cinza, deu {:?}", px);
        app.layers[1].fill = 0.0;
        let flat2 = app.flatten();
        assert_eq!(*flat2.get_pixel(0, 0), Rgba([255, 255, 255, 255]));
    }

    #[test]
    fn dirty_flag_and_title_star() {
        let mut app = PaintApp::default();
        assert!(!app.dirty);
        assert!(!app.title().contains('*'));
        app.push_undo();
        assert!(app.dirty);
        assert!(app.title().contains('*'));
        assert!(app.title().starts_with("Sem título*"));
    }

    #[test]
    fn merge_down_respects_fill() {
        let mut app = PaintApp::default();
        app.layers = vec![
            Layer::new("Fundo", 4, 4, Some(Rgba([255, 255, 255, 255]))),
            Layer::new("Topo", 4, 4, Some(Rgba([0, 0, 0, 255]))),
        ];
        app.active_layer = 1;
        app.layers[1].fill = 0.5;
        app.merge_down();
        assert_eq!(app.layers.len(), 1);
        let px = app.active_pixel(0, 0);
        assert!((120..=135).contains(&px[0]), "mesclar com fill 50% deveria dar cinza, deu {:?}", px);
    }
}

#[cfg(test)]
mod tests_v7 {
    use super::*;

    fn small_app() -> PaintApp {
        let mut app = PaintApp::default();
        app.canvas = RgbaImage::new(10, 10);
        app.layers = vec![
            Layer::new("Fundo", 10, 10, Some(Rgba([255, 255, 255, 255]))),
            Layer::new("Topo", 10, 10, None),
        ];
        app.active_layer = 1;
        app
    }

    #[test]
    fn move_layer_out_and_back_keeps_pixels() {
        let mut app = small_app();
        // Pixel vermelho em (2, 2) da camada Topo
        app.set_px(2, 2, Rgba([255, 0, 0, 255]));
        assert_eq!(app.active_pixel(2, 2), Rgba([255, 0, 0, 255]));
        // Arrasta 5px p/ a direita (sai da tela) e volta
        app.shift_active_layer(5, 0);
        assert_eq!(app.active_pixel(7, 2), Rgba([255, 0, 0, 255]));
        assert_eq!(app.active_pixel(2, 2), Rgba([0, 0, 0, 0]));
        app.shift_active_layer(-5, 0);
        // O pixel voltou inteiro — nada foi cortado
        assert_eq!(app.active_pixel(2, 2), Rgba([255, 0, 0, 255]));
        assert_eq!(app.active_pixel(7, 2), Rgba([0, 0, 0, 0]));
    }

    #[test]
    fn flatten_stays_canvas_sized_with_offset_layer() {
        let mut app = small_app();
        app.set_px(9, 9, Rgba([255, 0, 0, 255]));
        app.shift_active_layer(5, 5);
        let flat = app.flatten();
        assert_eq!((flat.width(), flat.height()), (10, 10));
        // O pixel saiu da tela (não aparece no achatado)...
        assert_eq!(*flat.get_pixel(9, 9), Rgba([255, 255, 255, 255]));
        // ...mas continua na camada
        app.shift_active_layer(-5, -5);
        assert_eq!(app.active_pixel(9, 9), Rgba([255, 0, 0, 255]));
    }

    #[test]
    fn drawing_after_move_lands_in_the_right_place() {
        let mut app = small_app();
        app.shift_active_layer(5, 0);
        app.set_px(7, 2, Rgba([0, 0, 255, 255]));
        assert_eq!(app.active_pixel(7, 2), Rgba([0, 0, 255, 255]));
        assert_eq!(*app.flatten().get_pixel(7, 2), Rgba([0, 0, 255, 255]));
        // Desenhar na área que ficou transparente (à esquerda) também funciona
        app.set_px(1, 1, Rgba([0, 255, 0, 255]));
        assert_eq!(app.active_pixel(1, 1), Rgba([0, 255, 0, 255]));
    }

    #[test]
    fn merge_down_respects_layer_offsets() {
        let mut app = small_app();
        app.set_px(0, 0, Rgba([0, 0, 0, 255]));
        app.shift_active_layer(2, 0);
        app.merge_down();
        assert_eq!(app.layers.len(), 1);
        // O preto estava na tela em (2, 0) e caiu na camada de baixo lá
        assert_eq!(app.active_pixel(2, 0), Rgba([0, 0, 0, 255]));
        assert_eq!(app.active_pixel(0, 0), Rgba([255, 255, 255, 255]));
    }

    #[test]
    fn layer_drop_target_follows_pointer() {
        let mut app = small_app();
        app.layers.push(Layer::new("Terceira", 10, 10, None));
        // Linhas na ordem de exibição (topo -> fundo): 2, 1, 0
        let r = |y0: f32, y1: f32| egui::Rect::from_min_max(egui::Pos2::new(0.0, y0), egui::Pos2::new(100.0, y1));
        app.layer_row_rects = vec![(2, r(0.0, 40.0)), (1, r(40.0, 80.0)), (0, r(80.0, 120.0))];
        // Mouse no topo -> vai p/ o topo
        assert_eq!(app.layer_drop_target(1, 10.0), Some(2));
        // Mouse sobre a própria linha -> não muda
        assert_eq!(app.layer_drop_target(1, 50.0), None);
        // Mouse abaixo da própria linha -> desce uma
        assert_eq!(app.layer_drop_target(1, 70.0), Some(0));
        // Mouse abaixo de tudo -> vai p/ o fundo
        assert_eq!(app.layer_drop_target(1, 110.0), Some(0));
        // Já no fundo, mouse embaixo -> não muda
        assert_eq!(app.layer_drop_target(0, 110.0), None);
        // Linha de inserção: acima da primeira linha = topo dela
        assert_eq!(app.layer_drop_line_y(10.0), Some(0.0));
        assert_eq!(app.layer_drop_line_y(50.0), Some(40.0));
        assert_eq!(app.layer_drop_line_y(130.0), Some(120.0));
    }

    #[test]
    fn crop_canvas_resets_offsets() {
        let mut app = small_app();
        app.set_px(5, 5, Rgba([255, 0, 0, 255]));
        app.shift_active_layer(2, 0);
        app.crop_canvas(0, 0, 4, 4);
        assert_eq!(app.layers[1].offset, (0, 0));
        // O vermelho estava na tela em (7, 5) — fora do corte, sumiu
        // (o corte é o único lugar onde perder pixel é esperado)
        assert_eq!(app.active_pixel(4, 4), Rgba([0, 0, 0, 0]));
    }
}

#[cfg(test)]
mod tests_v8 {
    use super::*;

    fn test_app(w: u32, h: u32) -> PaintApp {
        let mut app = PaintApp::default();
        app.layers = vec![Layer::new("Fundo", w, h, Some(Rgba([128, 128, 128, 255])))];
        app.canvas = RgbaImage::new(w, h);
        app.active_layer = 0;
        app
    }

    #[test]
    fn gradient_types_do_not_panic_and_differ() {
        let mut app = test_app(32, 32);
        app.fg = egui::Color32::WHITE;
        app.bg = egui::Color32::BLACK;
        let mut outs = vec![];
        for ty in [
            GradientType::Linear,
            GradientType::Radial,
            GradientType::Reflected,
            GradientType::Angle,
            GradientType::Diamond,
        ] {
            app.gradient_type = ty;
            app.gradient_fill(0, 16, 31, 16);
            outs.push(app.active_pixel(16, 16));
        }
        // Todos os tipos produzem um pixel válido no meio
        for p in &outs {
            assert!(p[3] == 255, "gradiente deixou alfa estranho: {:?}", p);
        }
        // Linear no meio do vetor (0->31, x=16) dá ~cinza médio
        let lin = outs[0];
        assert!((120..=140).contains(&lin[0]), "linear no meio deveria ser cinza, deu {:?}", lin);
        // Radial: o centro é o início do arrastar (0,16) — lá é quase preto
        app.gradient_type = GradientType::Radial;
        app.gradient_fill(0, 16, 31, 16);
        let rad_center = app.active_pixel(0, 16);
        assert!(rad_center[0] < 100, "radial no centro deveria ser escuro, deu {:?}", rad_center);
        let rad_mid = outs[1];
        assert!((120..=145).contains(&rad_mid[0]), "radial na metade do raio deveria ser cinza, deu {:?}", rad_mid);
    }

    #[test]
    fn sample_gradient_interpolates_stops() {
        let stops = vec![(0.0, Rgba([0, 0, 0, 255])), (1.0, Rgba([255, 255, 255, 255]))];
        assert_eq!(PaintApp::sample_gradient(&stops, 0.0), Rgba([0, 0, 0, 255]));
        assert_eq!(PaintApp::sample_gradient(&stops, 1.0), Rgba([255, 255, 255, 255]));
        let mid = PaintApp::sample_gradient(&stops, 0.5);
        assert!((120..=135).contains(&mid[0]), "meio deveria ser cinza, deu {:?}", mid);
        // Arco-íris: 6 paradas, sem pânico em nenhum t
        let rainbow = vec![
            (0.0, Rgba([255, 0, 0, 255])),
            (0.2, Rgba([255, 165, 0, 255])),
            (0.4, Rgba([255, 255, 0, 255])),
            (0.6, Rgba([0, 200, 0, 255])),
            (0.8, Rgba([0, 0, 255, 255])),
            (1.0, Rgba([139, 53, 200, 255])),
        ];
        for t in [0.0, 0.1, 0.33, 0.5, 0.77, 0.99, 1.0] {
            let c = PaintApp::sample_gradient(&rainbow, t);
            assert_eq!(c[3], 255);
        }
    }

    #[test]
    fn wand_mask_respects_tolerance() {
        let mut app = test_app(32, 32);
        // Quadrado vermelho 10x10 no meio do cinza
        for y in 10..20 {
            for x in 10..20 {
                app.layers[0].image.put_pixel(x, y, Rgba([255, 0, 0, 255]));
            }
        }
        let tight = app.wand_mask(15, 15, 10);
        let loose = app.wand_mask(15, 15, 200);
        let count = |m: &Vec<bool>| m.iter().filter(|v| **v).count();
        assert_eq!(count(&tight), 100, "tolerância baixa deveria pegar só o quadrado");
        assert!(count(&loose) > 100, "tolerância alta deveria vazar para o cinza");
    }

    #[test]
    fn dilate_mask_grows_by_one_pixel() {
        let mut mask = vec![false; 25];
        mask[12] = true; // centro de 5x5
        let d = PaintApp::dilate_mask(&mask, 5, 5);
        assert_eq!(d.iter().filter(|v| **v).count(), 5, "dilatação deveria dar uma cruz de 5");
    }

    #[test]
    fn ellipse_selection_cuts_ellipse_not_rect() {
        let mut app = test_app(32, 32);
        app.ellipse_selection(6, 6, 25, 25);
        assert!(app.selection.is_some());
        let (x0, y0, x1, y1) = app.selection.unwrap();
        // A elipse discreta não toca as bordas do retângulo: fica dentro
        assert!(x0 > 6 && y0 > 6 && x1 < 25 && y1 < 25, "bbox {:?} deveria estar dentro do retângulo", (x0, y0, x1, y1));
        // Os cantos do retângulo NÃO foram selecionados (ficaram no fundo)
        let img = app.selection_img.unwrap();
        assert_eq!(img.get_pixel(0, 0)[3], 0, "canto da elipse deveria estar vazio");
        assert_eq!(img.get_pixel(10, 10)[3], 255, "centro da elipse deveria estar cheio");
    }

    #[test]
    fn polygon_selection_cuts_triangle() {
        let mut app = test_app(32, 32);
        app.finish_polygon_selection(&[(5, 5), (25, 5), (15, 25)]);
        assert!(app.selection.is_some());
        let img = app.selection_img.unwrap();
        // Topo do triângulo cheio, canto inferior esquerdo vazio
        assert_eq!(img.get_pixel(10, 2)[3], 255);
        assert_eq!(img.get_pixel(1, 18)[3], 0);
    }

    #[test]
    fn delete_layer_guards_last_layer() {
        let mut app = test_app(16, 16);
        app.delete_layer();
        assert_eq!(app.layers.len(), 1, "não pode excluir a última camada");
        app.layers.push(Layer::new("Topo", 16, 16, None));
        app.active_layer = 1;
        app.delete_layer();
        assert_eq!(app.layers.len(), 1);
        assert_eq!(app.active_layer, 0);
    }

    #[test]
    fn rgb_split_brush_shifts_channels() {
        let mut app = test_app(32, 32);
        // Gradiente horizontal vermelho: R cresce com x
        for x in 0..32 {
            for y in 0..32 {
                app.layers[0].image.put_pixel(x, y, Rgba([(x * 8) as u8, 100, 200, 255]));
            }
        }
        app.brush_size = 3;
        let before = app.active_pixel(16, 16);
        app.rgb_split_brush_at(16, 16);
        let after = app.active_pixel(16, 16);
        assert_ne!(after[0], before[0], "canal R deveria mudar (amostrado 2px à esquerda)");
        assert_eq!(after[1], before[1], "canal G não deveria mudar");
    }

    #[test]
    fn pixel_sort_brush_sorts_row_by_brightness() {
        let mut app = test_app(32, 32);
        // Linha y=16 com brilho decrescente da esquerda p/ a direita
        for x in 0..32 {
            let v = (255 - x * 8) as u8;
            app.layers[0].image.put_pixel(x, 16, Rgba([v, v, v, 255]));
        }
        app.brush_size = 16;
        app.pixel_sort_brush_at(16, 16);
        let row: Vec<u8> = (0..32).map(|x| app.active_pixel(x, 16)[0]).collect();
        let mut sorted = row.clone();
        sorted.sort();
        assert_eq!(row, sorted, "a linha deveria estar ordenada do escuro p/ o claro");
    }

    #[test]
    fn dither_brush_produces_binary_values() {
        let mut app = test_app(32, 32);
        app.brush_size = 4;
        app.dither_brush_at(16, 16);
        for y in 12..20 {
            for x in 12..20 {
                let (dx, dy) = (x - 16, y - 16);
                if dx * dx + dy * dy > 16 {
                    continue; // fora do círculo do pincel, não foi tocado
                }
                let p = app.active_pixel(x, y);
                for i in 0..3 {
                    assert!(p[i] == 0 || p[i] == 255, "dither deveria dar só 0 ou 255, deu {:?}", p);
                }
            }
        }
    }

    #[test]
    fn sponge_increases_saturation() {
        let mut app = test_app(16, 16);
        // Cinza avermelhado (saturação baixa)
        for y in 0..16 {
            for x in 0..16 {
                app.layers[0].image.put_pixel(x, y, Rgba([150, 120, 120, 255]));
            }
        }
        app.brush_size = 3;
        let (h0, s0, _) = rgb_to_hsl([150.0 / 255.0, 120.0 / 255.0, 120.0 / 255.0]);
        app.sponge_at(8, 8, true);
        let p = app.active_pixel(8, 8);
        let (_, s1, _) = rgb_to_hsl([p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0]);
        let _ = h0;
        assert!(s1 > s0, "saturação deveria subir: {} -> {}", s0, s1);
        app.sponge_at(8, 8, false);
        let p2 = app.active_pixel(8, 8);
        let (_, s2, _) = rgb_to_hsl([p2[0] as f32 / 255.0, p2[1] as f32 / 255.0, p2[2] as f32 / 255.0]);
        assert!(s2 < s1, "dessaturar deveria baixar: {} -> {}", s1, s2);
    }

    #[test]
    fn draw_shape_paints_triangle_and_star() {
        let mut app = test_app(64, 64);
        app.fg = egui::Color32::WHITE;
        app.draw_shape(5, 5, 30, 30, ShapeKind::Triangulo, Rgba([255, 255, 255, 255]), true);
        assert_eq!(app.active_pixel(17, 20), Rgba([255, 255, 255, 255]), "meio do triângulo deveria estar cheio");
        assert_eq!(app.active_pixel(5, 28), Rgba([128, 128, 128, 255]), "canto fora do triângulo deveria ser o fundo cinza");
        app.draw_shape(35, 35, 60, 60, ShapeKind::Estrela, Rgba([255, 0, 0, 255]), false);
        // A estrela (só contorno) pinta pelo menos alguns pixels
        let mut painted = 0;
        for y in 35..60 {
            for x in 35..60 {
                if app.active_pixel(x, y)[0] == 255 && app.active_pixel(x, y)[1] == 0 {
                    painted += 1;
                }
            }
        }
        assert!(painted > 5, "estrela deveria ter pintado o contorno, pintou {}", painted);
    }

    #[test]
    fn history_brush_restores_previous_state() {
        let mut app = test_app(16, 16);
        app.push_undo();
        // Pinta tudo de branco
        for y in 0..16 {
            for x in 0..16 {
                app.layers[0].image.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        app.brush_size = 3;
        app.history_brush_at(8, 8);
        assert_eq!(app.active_pixel(8, 8), Rgba([128, 128, 128, 255]), "deveria restaurar o cinza anterior");
    }

    #[test]
    fn text_with_pixel_font_renders() {
        let app = test_app(64, 64);
        let img = app.render_text_image_font("ABC", 2, Rgba([255, 255, 255, 255]));
        assert!(img.width() > 0 && img.height() == 10);
        assert!(img.pixels().any(|p| p[3] > 0), "texto deveria ter pixels opacos");
    }
}

#[cfg(test)]
mod tests_v9 {
    use super::*;

    fn test_app_v9() -> PaintApp {
        let mut app = PaintApp::default();
        app.layers = vec![Layer::new("Fundo", 32, 32, Some(Rgba([128, 128, 128, 255])))];
        app.canvas = RgbaImage::new(32, 32);
        app.active_layer = 0;
        app
    }

    fn tmp_dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!(
            "cybergrunge-v9-{}-{}",
            tag,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn transform_rect_can_go_outside_canvas() {
        // Reprodução do bug: Ctrl+T não deixava redimensionar com parte
        // da imagem fora da moldura. apply_transform_rect já crescia a
        // camada p/ fora da tela; o clamp da UI é que travava tudo em
        // [0, tela]. Com o retângulo fora, o conteúdo tem que continuar
        // guardado na camada (offset negativo) e voltar ao mover p/ dentro.
        let mut app = test_app_v9();
        let mut layer = Layer::new("Teste", 32, 32, None);
        for y in 10..20 {
            for x in 10..20 {
                layer.image.put_pixel(x, y, Rgba([255, 0, 0, 255]));
            }
        }
        app.layers.push(layer);
        app.active_layer = 1;
        app.start_transform();
        assert_eq!(app.transform_rect, (10, 10, 20, 20));
        // Redimensionar p/ fora da tela à esquerda/cima e à direita/baixo.
        app.apply_transform_rect((-20, -10, 40, 30));
        assert_eq!(app.transform_rect, (-20, -10, 40, 30));
        // O conteúdo fora da tela continua na camada (não foi cortado):
        // active_pixel só lê dentro da tela, então confere direto na
        // imagem da camada (pixel da tela (-10, 0) = imagem (10, 10)).
        assert_eq!(*app.layers[1].image.get_pixel(10, 10), Rgba([255, 0, 0, 255]));
        assert_eq!(app.layers[1].offset, (-20, -10));
        assert_eq!(app.active_pixel(0, 0), Rgba([255, 0, 0, 255]));
        // E o flatten (o que é salvo) continua do tamanho da tela.
        assert_eq!(app.flatten().width(), 32);
    }

    #[test]
    fn resize_canvas_keeps_offset_content_in_place() {
        // Reprodução do bug do Redimensionar: o overlay usava -offset
        // e empurrava o conteúdo p/ o lado errado quando a camada
        // estava deslocada (fora da moldura).
        let mut app = test_app_v9();
        app.layers[0].offset = (5, 0);
        // Pixel da imagem em (0,0) aparece na tela em (5,0).
        app.layers[0].image.put_pixel(0, 0, Rgba([255, 0, 0, 255]));
        assert_eq!(app.active_pixel(5, 0), Rgba([255, 0, 0, 255]));
        app.resize_canvas_to(32, 32);
        assert_eq!(app.layers[0].offset, (0, 0));
        assert_eq!(app.active_pixel(5, 0), Rgba([255, 0, 0, 255]));
        assert_eq!(app.canvas.width(), 32);
    }

    #[test]
    fn project_snapshot_roundtrip_keeps_layers() {
        let mut app = test_app_v9();
        let mut top = Layer::new("Topo", 16, 16, None);
        top.offset = (-4, 2);
        top.blend = BlendMode::Multiply;
        top.opacity = 0.5;
        for y in 0..16 {
            for x in 0..16 {
                top.image.put_pixel(x, y, Rgba([10, 20, 30, 255]));
            }
        }
        app.layers.push(top);
        app.active_layer = 1;
        let bytes = app.serialize_project().expect("serializar");
        let (layers, active, cw, ch) = PaintApp::deserialize_project(&bytes).expect("ler");
        assert_eq!((cw, ch), (32, 32));
        assert_eq!(active, 1);
        assert_eq!(layers.len(), 2);
        assert_eq!(layers[1].name, "Topo");
        assert_eq!(layers[1].offset, (-4, 2));
        assert_eq!(layers[1].blend, BlendMode::Multiply);
        assert!((layers[1].opacity - 0.5).abs() < 1e-6);
        assert_eq!(*layers[1].image.get_pixel(3, 3), Rgba([10, 20, 30, 255]));
        assert!(PaintApp::deserialize_project(b"lixo").is_err());
    }

    #[test]
    fn version_filename_parses() {
        let (n, ts) = parse_version_filename("v003_2026-12-10_16-57-00.png").unwrap();
        assert_eq!(n, 3);
        assert_eq!(ts, "10/12/2026 16:57");
        assert!(parse_version_filename("foto.png").is_none());
        let (d, f) = version_timestamp();
        assert!(d.len() >= 15 && f.len() == 19, "{} / {}", d, f);
    }

    #[test]
    fn remote_version_parses() {
        assert_eq!(parse_remote_version("10\n"), Some(10));
        assert_eq!(parse_remote_version("v11"), Some(11));
        assert_eq!(parse_remote_version("  12 # nova\n"), Some(12));
        assert_eq!(parse_remote_version("sem numero"), None);
        assert_eq!(parse_remote_version(""), None);
    }

    #[test]
    fn app_version_matches_version_file() {
        // O arquivo VERSION do repo e a constante do .exe têm que andar
        // juntos — é ele que o .exe baixa do GitHub p/ saber se atualizou.
        let v = parse_remote_version(include_str!("../VERSION")).expect("VERSION inválido");
        assert_eq!(v, APP_VERSION, "suba APP_VERSION e VERSION juntos");
    }

    #[test]
    fn update_check_does_not_panic_without_network() {
        // Só garante que a checagem local não explode sem main.rs por perto.
        let _ = local_main_rs_newer_than_exe();
    }

    #[test]
    fn record_version_creates_and_dedupes() {
        let dir = tmp_dir("record");
        let saved = dir.join("capa.png");
        let mut app = test_app_v9();
        app.file_path = Some(saved.clone());
        // Simula um arquivo salvo: grava o achatado no caminho.
        app.sync_canvas();
        app.canvas.save(&saved).unwrap();
        let msg1 = app.record_version(&saved);
        assert!(msg1.contains("v001"), "primeira versão: {}", msg1);
        assert_eq!(app.versions.len(), 1);
        assert!(app.versions[0].project_path.is_some(), "versão guarda o .cgr com camadas");
        // Salvar de novo sem mudar nada não duplica.
        let msg2 = app.record_version(&saved);
        assert!(msg2.contains("sem mudanças"), "dedupe: {}", msg2);
        assert_eq!(app.versions.len(), 1);
        // Mudou a imagem -> v002.
        app.layers[0].image.put_pixel(0, 0, Rgba([1, 2, 3, 255]));
        app.sync_canvas();
        app.canvas.save(&saved).unwrap();
        let msg3 = app.record_version(&saved);
        assert!(msg3.contains("v002"), "segunda versão: {}", msg3);
        assert_eq!(app.versions.len(), 2);
        // Restaurar a v001 traz o pixel original de volta, com camadas.
        app.restore_version(0);
        assert_eq!(app.layers[0].image.get_pixel(0, 0), &Rgba([128, 128, 128, 255]));
        assert!(app.dirty, "restaurar marca como alterado");
        // Excluir a v002 deixa só a v001.
        app.delete_version(1);
        assert_eq!(app.versions.len(), 1);
        assert_eq!(app.versions[0].number, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
