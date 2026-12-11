// Dithering: modos, matrizes de Bayer, paletas e paleta XP.

use eframe::egui::Color32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DitherMode {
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
    pub(crate) fn all() -> [DitherMode; 15] {
        [
            DitherMode::FloydSteinberg,
            DitherMode::Atkinson,
            DitherMode::Jarvis,
            DitherMode::Stucki,
            DitherMode::Burkes,
            DitherMode::Sierra3,
            DitherMode::Sierra2,
            DitherMode::SierraLite,
            DitherMode::Bayer2,
            DitherMode::Bayer4,
            DitherMode::Bayer8,
            DitherMode::Bayer16,
            DitherMode::Clustered,
            DitherMode::RandomNoise,
            DitherMode::Threshold,
        ]
    }

    pub(crate) fn name(&self) -> &'static str {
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
pub(crate) fn bayer_matrix(size: usize) -> Vec<Vec<u32>> {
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

pub(crate) fn nearest_palette(p: [f32; 3], pal: &[[f32; 3]]) -> [f32; 3] {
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
pub(crate) enum DitherPalette {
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
    pub(crate) fn all() -> [DitherPalette; 14] {
        [
            DitherPalette::Cores,
            DitherPalette::Cinza,
            DitherPalette::PretoBranco,
            DitherPalette::PaletaXP,
            DitherPalette::GameBoy,
            DitherPalette::Cga,
            DitherPalette::Pico8,
            DitherPalette::Commodore64,
            DitherPalette::ZxSpectrum,
            DitherPalette::Sepia,
            DitherPalette::Vaporwave,
            DitherPalette::Matrix,
            DitherPalette::Fire,
            DitherPalette::Ansi,
        ]
    }

    pub(crate) fn name(&self) -> &'static str {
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

pub(crate) fn xp_palette() -> [Color32; 28] {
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
