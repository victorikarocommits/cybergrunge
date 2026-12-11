// Modos de sobreposição do Photoshop (27) + cor/HSL.

use eframe::egui::Color32;
use image::Rgba;

pub(crate) fn rgba(c: Color32) -> Rgba<u8> {
    Rgba([c.r(), c.g(), c.b(), 255])
}

// Modos de sobreposição (blend modes) do Photoshop, com os nomes em
// português exatamente como no menu do print: Luz suave, Luz direta,
// Luz brilhante, Luz linear, Luz do pino, Mistura sólida, Diferença,
// Exclusão, Subtrair, Divisão, Matiz, Saturação, Cor, Luminosidade...
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BlendMode {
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
    pub(crate) fn name(&self) -> &'static str {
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
    pub(crate) fn all() -> [BlendMode; 27] {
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
    pub(crate) fn to_u8(self) -> u8 {
        Self::all().iter().position(|m| *m == self).unwrap_or(0) as u8
    }
    pub(crate) fn from_u8(v: u8) -> Self {
        Self::all().get(v as usize).copied().unwrap_or(BlendMode::Normal)
    }
}

// --- HSL (para Matiz / Saturação / Cor / Luminosidade) ---
pub(crate) fn rgb_to_hsl(rgb: [f32; 3]) -> (f32, f32, f32) {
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

pub(crate) fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [f32; 3] {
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

pub(crate) fn lum(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

// Mistura um pixel inteiro (dst = camada de baixo, src = camada de cima).
// d e s estão em 0.0..1.0 por canal. x/y só são usados pelo Dissolver.
pub(crate) fn blend_rgb(mode: BlendMode, dst: [f32; 3], src: [f32; 3], x: u32, y: u32) -> [f32; 3] {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(got: [f32; 3], want: [f32; 3], mode: BlendMode) {
        for i in 0..3 {
            assert!(
                (got[i] - want[i]).abs() < 1e-5,
                "{:?} canal {}: got {} want {}",
                mode,
                i,
                got[i],
                want[i]
            );
        }
    }

    /// Golden test (v11): cada um dos 27 modos de sobreposição, com dois
    /// pares fixos de cores, tem que devolver exatamente estes valores.
    /// Se um modo mudar de resultado, este teste quebra de propósito.
    #[test]
    fn blend_modes_match_golden() {
        // (modo, dst=[0.2,0.5,0.8] src=[0.9,0.1,0.4] em (3,7),
        //        dst=[0,1,0.5] src=[0,1,0.5] em (0,0))
        let golden: [(BlendMode, [f32; 3], [f32; 3]); 27] = [
            (BlendMode::Normal, [0.9, 0.1, 0.4], [0.0, 1.0, 0.5]),
            (BlendMode::Dissolve, [0.9, 0.1, 0.4], [0.0, 1.0, 0.5]),
            (BlendMode::Darken, [0.2, 0.1, 0.4], [0.0, 1.0, 0.5]),
            (BlendMode::Multiply, [0.18, 0.05, 0.32], [0.0, 1.0, 0.25]),
            (BlendMode::ColorBurn, [0.111111, 0.0, 0.5], [0.0, 1.0, 0.0]),
            (BlendMode::LinearBurn, [0.1, 0.0, 0.2], [0.0, 1.0, 0.0]),
            (BlendMode::DarkerColor, [0.9, 0.1, 0.4], [0.0, 1.0, 0.5]),
            (BlendMode::Lighten, [0.9, 0.5, 0.8], [0.0, 1.0, 0.5]),
            (BlendMode::Screen, [0.92, 0.55, 0.88], [0.0, 1.0, 0.75]),
            (BlendMode::ColorDodge, [1.0, 0.555556, 1.0], [0.0, 1.0, 1.0]),
            (BlendMode::LinearDodge, [1.0, 0.6, 1.0], [0.0, 1.0, 1.0]),
            (BlendMode::LighterColor, [0.2, 0.5, 0.8], [0.0, 1.0, 0.5]),
            (BlendMode::Overlay, [0.36, 0.1, 0.76], [0.0, 1.0, 0.5]),
            (BlendMode::SoftLight, [0.050323, 0.3, 0.768], [0.0, 1.0, 0.5]),
            (BlendMode::HardLight, [0.84, 0.1, 0.64], [0.0, 1.0, 0.5]),
            (BlendMode::VividLight, [1.0, 0.0, 0.75], [0.0, 1.0, 0.5]),
            (BlendMode::LinearLight, [1.0, 0.0, 0.6], [0.0, 1.0, 0.5]),
            (BlendMode::PinLight, [0.8, 0.2, 0.8], [0.0, 1.0, 0.5]),
            (BlendMode::HardMix, [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]),
            (BlendMode::Difference, [0.7, 0.4, 0.4], [0.0, 0.0, 0.0]),
            (BlendMode::Exclusion, [0.74, 0.5, 0.56], [0.0, 0.0, 0.5]),
            (BlendMode::Subtract, [0.0, 0.4, 0.4], [0.0, 0.0, 0.0]),
            (BlendMode::Divide, [0.222222, 1.0, 1.0], [1.0, 1.0, 1.0]),
            (BlendMode::Hue, [0.8, 0.2, 0.425], [0.0, 1.0, 0.5]),
            (BlendMode::Saturation, [0.1, 0.5, 0.9], [0.0, 1.0, 0.5]),
            (BlendMode::Color, [0.9, 0.1, 0.4], [0.0, 1.0, 0.5]),
            (BlendMode::Luminosity, [0.2, 0.5, 0.8], [0.0, 1.0, 0.5]),
        ];
        assert_eq!(golden.len(), BlendMode::all().len());
        for (mode, want1, want2) in golden {
            let got1 = blend_rgb(mode, [0.2, 0.5, 0.8], [0.9, 0.1, 0.4], 3, 7);
            assert_close(got1, want1, mode);
            let got2 = blend_rgb(mode, [0.0, 1.0, 0.5], [0.0, 1.0, 0.5], 0, 0);
            assert_close(got2, want2, mode);
        }
    }
}
