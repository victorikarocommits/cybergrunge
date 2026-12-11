// Dithering: modos, matrizes de Bayer, paletas e paleta XP.

use eframe::egui::Color32;
use image::{Rgba, RgbaImage};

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

/// Quantiza um pixel p/ a paleta (função pura; era método do
/// PaintApp — movida p/ cá na v12 p/ a prévia do Glitch Lab usar).
pub(crate) fn quantize_pixel(p: [f32; 3], palette: DitherPalette, levels: i32) -> [f32; 3] {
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

/// Aplica o dithering numa imagem e devolve a nova imagem (função
/// pura, sem `&mut self`): usada pelo `apply_dither` e pela prévia ao
/// vivo do Glitch Lab (v12).
pub(crate) fn dither_image(src: &RgbaImage, mode: DitherMode, palette: DitherPalette, levels: i32) -> RgbaImage {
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
                        quantize_pixel([old[0] + t, old[1] + t, old[2] + t], palette, levels)
                    }
                    DitherMode::Clustered => {
                        // Ponto aglomerado: o limiar cresce com a distância ao centro da célula 8x8
                        let dx = (x % 8) as f32 - 3.5;
                        let dy = (y % 8) as f32 - 3.5;
                        let dist = (dx * dx + dy * dy).sqrt() / 4.95;
                        let t = (dist - 0.5) * (255.0 / levels as f32);
                        quantize_pixel([old[0] + t, old[1] + t, old[2] + t], palette, levels)
                    }
                    DitherMode::RandomNoise => {
                        // Hash determinístico de (x, y). O hash é usize
                        // (64 bits): máscara de 8 bits depois do shift,
                        // senão `hh >> 24` passa de 255 e o limiar explode
                        // (bug da v10: o modo devolvia tudo branco).
                        let hh = (x.wrapping_mul(374761393).wrapping_add(y.wrapping_mul(668265263)) ^ 0x5bf03635).wrapping_mul(2246822519);
                        let t = (((hh >> 24) & 0xFF) as f32 / 255.0 - 0.5) * (255.0 / levels as f32);
                        quantize_pixel([old[0] + t, old[1] + t, old[2] + t], palette, levels)
                    }
                    _ => quantize_pixel(old, palette, levels),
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
    out
}
