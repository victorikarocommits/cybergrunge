// Guias inteligentes com snap / softlock (v12): igual ao Photoshop e
// ao Illustrator — ao arrastar uma camada (ferramenta Mover) ou na
// transformação livre (Ctrl+T), as bordas e o centro do retângulo
// arrastado travam nas bordas/centros do canvas e das outras camadas
// quando estão perto, e linhas-guia magenta aparecem na tela enquanto
// arrasta. Tudo aqui é função pura (sem egui, sem estado do app) para
// poder ser testado sem abrir a janela.

use crate::layers::Layer;

/// Limiar do snap em pixels de TELA (como no Photoshop, ~8 px): a
/// distância na tela em que a borda/centro "gruda" no alvo. Em pixels
/// do canvas ele vira `ceil(8 / zoom)` (veja `snap_threshold_canvas`).
pub(crate) const SNAP_THRESHOLD_SCREEN: f32 = 8.0;

/// Limiar em pixels do canvas p/ um zoom dado (8 px de tela).
pub(crate) fn snap_threshold_canvas(zoom: f32) -> i32 {
    ((SNAP_THRESHOLD_SCREEN / zoom.max(0.25)).ceil() as i32).max(1)
}

/// Um ponto de snap de um retângulo num eixo: borda inicial, centro ou
/// borda final. Na transformação livre, só as bordas que estão sendo
/// arrastadas participam (ex.: alça E trava só a borda direita).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SnapEdge {
    Min,
    Center,
    Max,
}

/// Uma linha-guia a desenhar na tela, em coords do canvas.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct SmartGuide {
    /// true = linha vertical (posição x), false = horizontal (posição y).
    pub(crate) vertical: bool,
    pub(crate) pos: i32,
}

/// Resultado do snap: quanto deslocar o retângulo em cada eixo e quais
/// guias mostrar (uma por eixo que travou).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SnapResult {
    pub(crate) dx: i32,
    pub(crate) dy: i32,
    pub(crate) guides: Vec<SmartGuide>,
}

/// Trava um retângulo nos candidatos de cada eixo. O retângulo usa
/// bordas exclusivas (right/bottom = 1 px após o último pixel, como o
/// retângulo da transformação livre); a bbox de conteúdo é inclusiva,
/// então passe `(x0, y0, x1 + 1, y1 + 1)`.
///
/// `x_edges` / `y_edges` dizem quais pontos do retângulo podem travar
/// em cada eixo (no Mover são os 3; na transformação livre, só as
/// bordas que a alça move). Em cada eixo trava no candidato mais
/// próximo dentro do limiar; em empate, o centro ganha da borda.
pub(crate) fn snap_rect(
    rect: (i32, i32, i32, i32),
    candidates_x: &[i32],
    candidates_y: &[i32],
    threshold: i32,
    x_edges: &[SnapEdge],
    y_edges: &[SnapEdge],
) -> SnapResult {
    let mut out = SnapResult::default();
    if let Some((d, pos)) = snap_axis(rect.0, rect.2, candidates_x, threshold, x_edges) {
        out.dx = d;
        out.guides.push(SmartGuide { vertical: true, pos });
    }
    if let Some((d, pos)) = snap_axis(rect.1, rect.3, candidates_y, threshold, y_edges) {
        out.dy = d;
        out.guides.push(SmartGuide { vertical: false, pos });
    }
    out
}

/// Trava um eixo: devolve (deslocamento, posição da guia) do melhor
/// candidato, ou None se nada estiver dentro do limiar.
fn snap_axis(
    min: i32,
    max: i32,
    candidates: &[i32],
    threshold: i32,
    edges: &[SnapEdge],
) -> Option<(i32, i32)> {
    // (deslocamento, posição, prioridade do ponto: centro < borda)
    let mut best: Option<(i32, i32, u8)> = None;
    for &edge in edges {
        let p = match edge {
            SnapEdge::Min => min,
            SnapEdge::Center => (min + max) / 2,
            SnapEdge::Max => max,
        };
        let prio = match edge {
            SnapEdge::Center => 0,
            SnapEdge::Min => 1,
            SnapEdge::Max => 2,
        };
        for &c in candidates {
            let d = c - p;
            if d.abs() <= threshold {
                let better = match best {
                    None => true,
                    Some((bd, _, bp)) => d.abs() < bd.abs() || (d.abs() == bd.abs() && prio < bp),
                };
                if better {
                    best = Some((d, c, prio));
                }
            }
        }
    }
    best.map(|(d, pos, _)| (d, pos))
}

/// Bbox do conteúdo (pixels opacos) de uma camada, em coords do canvas,
/// bordas inclusivas — o mesmo cálculo do `update_texture`.
pub(crate) fn layer_content_bbox(layer: &Layer) -> Option<(i32, i32, i32, i32)> {
    let (mut x0, mut y0) = (i32::MAX, i32::MAX);
    let (mut x1, mut y1) = (i32::MIN, i32::MIN);
    for (x, y, px) in layer.image.enumerate_pixels() {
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
        Some((x0 + layer.offset.0, y0 + layer.offset.1, x1 + layer.offset.0, y1 + layer.offset.1))
    }
}

/// Candidatos de snap: bordas e centro do canvas + bordas e centros do
/// conteúdo das outras camadas visíveis (a camada ativa fica de fora).
/// Os valores são posições em coords do canvas, sem duplicatas.
pub(crate) fn collect_candidates(
    canvas_w: i32,
    canvas_h: i32,
    layers: &[Layer],
    active: usize,
) -> (Vec<i32>, Vec<i32>) {
    let mut xs = vec![0, canvas_w / 2, canvas_w];
    let mut ys = vec![0, canvas_h / 2, canvas_h];
    for (i, l) in layers.iter().enumerate() {
        if i == active || !l.visible {
            continue;
        }
        if let Some((x0, y0, x1, y1)) = layer_content_bbox(l) {
            xs.extend([x0, (x0 + x1 + 1) / 2, x1 + 1]);
            ys.extend([y0, (y0 + y1 + 1) / 2, y1 + 1]);
        }
    }
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();
    (xs, ys)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blend::BlendMode;
    use image::{Rgba, RgbaImage};

    fn layer_with_pixels(name: &str, w: u32, h: u32, offset: (i32, i32), pixels: &[(u32, u32)]) -> Layer {
        let mut img = RgbaImage::new(w, h);
        for &(x, y) in pixels {
            img.put_pixel(x, y, Rgba([255, 255, 255, 255]));
        }
        Layer {
            name: name.to_string(),
            image: img,
            visible: true,
            opacity: 1.0,
            fill: 1.0,
            blend: BlendMode::Normal,
            offset,
            locked: false,
            text: None,
        }
    }

    const ALL: &[SnapEdge] = &[SnapEdge::Min, SnapEdge::Center, SnapEdge::Max];

    #[test]
    fn snap_threshold_canvas_scales_with_zoom() {
        assert_eq!(snap_threshold_canvas(1.0), 8);
        assert_eq!(snap_threshold_canvas(0.25), 32);
        assert_eq!(snap_threshold_canvas(8.0), 1);
        assert_eq!(snap_threshold_canvas(2.0), 4);
    }

    #[test]
    fn snap_to_canvas_center_horizontal_and_vertical() {
        // Retângulo 20x20 com centro em (405, 305); centro da tela 800x600
        // é (400, 300): trava -5 em cada eixo e mostra as duas guias.
        let res = snap_rect((395, 295, 415, 315), &[0, 400, 800], &[0, 300, 600], 8, ALL, ALL);
        assert_eq!(res.dx, -5);
        assert_eq!(res.dy, -5);
        assert_eq!(res.guides.len(), 2);
        assert!(res.guides.contains(&SmartGuide { vertical: true, pos: 400 }));
        assert!(res.guides.contains(&SmartGuide { vertical: false, pos: 300 }));
    }

    #[test]
    fn snap_to_canvas_edge() {
        // Borda esquerda a 5 px da borda da tela: trava -5, guia em 0.
        let res = snap_rect((5, 100, 25, 120), &[0, 400, 800], &[0, 300, 600], 8, ALL, ALL);
        assert_eq!(res.dx, -5);
        assert_eq!(res.dy, 0);
        assert_eq!(res.guides, vec![SmartGuide { vertical: true, pos: 0 }]);
        // Borda direita encostando na direita da tela.
        let res = snap_rect((780, 100, 795, 120), &[0, 400, 800], &[0, 300, 600], 8, ALL, ALL);
        assert_eq!(res.dx, 5);
        assert_eq!(res.guides, vec![SmartGuide { vertical: true, pos: 800 }]);
    }

    #[test]
    fn snap_to_other_layer_edge() {
        // Outra camada com borda esquerda em 200: o retângulo a 3 px trava.
        let res = snap_rect((197, 50, 217, 70), &[0, 200, 400, 800], &[0, 300, 600], 8, ALL, ALL);
        assert_eq!(res.dx, 3);
        assert_eq!(res.guides, vec![SmartGuide { vertical: true, pos: 200 }]);
    }

    #[test]
    fn no_snap_when_far_from_threshold() {
        let res = snap_rect((100, 100, 120, 120), &[0, 400, 800], &[0, 300, 600], 8, ALL, ALL);
        assert_eq!(res, SnapResult::default());
        // Borda esquerda a exatamente 8 px do alvo (limiar 8) trava;
        // a 9 px não trava. O retângulo é largo (40 px) p/ o centro
        // (412/411) também ficar fora do limiar — com ALL, o centro
        // também participaria do snap.
        let res = snap_rect((392, 100, 432, 120), &[0, 400, 800], &[0, 300, 600], 8, ALL, ALL);
        assert_eq!(res.dx, 8);
        assert_eq!(res.guides, vec![SmartGuide { vertical: true, pos: 400 }]);
        let res = snap_rect((391, 100, 431, 120), &[0, 400, 800], &[0, 300, 600], 8, ALL, ALL);
        assert_eq!(res.dx, 0);
        assert!(res.guides.is_empty());
    }

    #[test]
    fn resize_snaps_only_the_moving_edge() {
        // Alça E (só a borda direita): a borda esquerda perto de 0 não
        // pode travar; a direita a 2 px de 400 trava.
        let res = snap_rect((5, 100, 398, 120), &[0, 400, 800], &[0, 300, 600], 8, &[SnapEdge::Max], &[]);
        assert_eq!(res.dx, 2);
        assert_eq!(res.guides, vec![SmartGuide { vertical: true, pos: 400 }]);
        let res = snap_rect((5, 100, 390, 120), &[0, 400, 800], &[0, 300, 600], 8, &[SnapEdge::Max], &[]);
        assert_eq!(res.dx, 0);
        assert!(res.guides.is_empty());
    }

    #[test]
    fn layer_content_bbox_ignores_transparent_pixels() {
        let l = layer_with_pixels("A", 10, 10, (5, 7), &[(2, 3), (8, 9)]);
        assert_eq!(layer_content_bbox(&l), Some((7, 10, 13, 16)));
        let empty = layer_with_pixels("B", 10, 10, (0, 0), &[]);
        assert_eq!(layer_content_bbox(&empty), None);
    }

    #[test]
    fn collect_candidates_includes_canvas_and_other_layers() {
        let active = layer_with_pixels("Ativa", 4, 4, (0, 0), &[(0, 0)]);
        let other = layer_with_pixels("Outra", 10, 10, (100, 50), &[(0, 0), (9, 9)]);
        // Camada oculta numa posição que NÃO coincide com o centro do
        // canvas (300 em y, 400 em x) — senão o teste não prova nada.
        let hidden = layer_with_pixels("Oculta", 10, 10, (300, 200), &[(0, 0), (9, 9)]);
        let mut hidden = hidden;
        hidden.visible = false;
        let layers = vec![active, other, hidden];
        let (xs, ys) = collect_candidates(800, 600, &layers, 0);
        // Canvas: 0, 400, 800. Outra camada: 100, 105, 110. Oculta: fora.
        assert!(xs.contains(&0) && xs.contains(&400) && xs.contains(&800));
        assert!(xs.contains(&100) && xs.contains(&105) && xs.contains(&110));
        assert!(!xs.contains(&300));
        assert!(ys.contains(&50) && ys.contains(&55) && ys.contains(&60));
        assert!(!ys.contains(&200));
    }
}
