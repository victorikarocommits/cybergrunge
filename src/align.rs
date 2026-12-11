// Painel Alinhamento (v12): alinhar e distribuir camadas, estilo
// Photoshop. Tudo aqui é função pura sobre bboxes (coords do canvas,
// bordas inclusivas, como `active_layer_bbox`) para poder ser testado
// sem abrir a janela.

/// Alvo do alinhamento: a tela inteira ou a seleção atual.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AlignTarget {
    Canvas,
    Selection,
}

impl AlignTarget {
    pub(crate) fn name(&self) -> &'static str {
        match self {
            AlignTarget::Canvas => "Tela",
            AlignTarget::Selection => "Seleção",
        }
    }
}

/// Uma das 6 operações de alinhar do painel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AlignEdge {
    Left,
    CenterH,
    Right,
    Top,
    CenterV,
    Bottom,
}

impl AlignEdge {
    pub(crate) fn name(&self) -> &'static str {
        match self {
            AlignEdge::Left => "Esquerda",
            AlignEdge::CenterH => "Centro horizontal",
            AlignEdge::Right => "Direita",
            AlignEdge::Top => "Topo",
            AlignEdge::CenterV => "Centro vertical",
            AlignEdge::Bottom => "Embaixo",
        }
    }
}

/// Bbox que engloba todas as bboxes (None se a lista estiver vazia).
pub(crate) fn union_bbox(bboxes: &[(i32, i32, i32, i32)]) -> Option<(i32, i32, i32, i32)> {
    let mut it = bboxes.iter();
    let first = *it.next()?;
    let mut out = first;
    for b in it {
        out.0 = out.0.min(b.0);
        out.1 = out.1.min(b.1);
        out.2 = out.2.max(b.2);
        out.3 = out.3.max(b.3);
    }
    Some(out)
}

/// Deslocamento (dx, dy) de cada bbox para alinhar a borda pedida com
/// a mesma borda do alvo. A ordem da saída é a da entrada.
pub(crate) fn align_deltas(
    bboxes: &[(i32, i32, i32, i32)],
    target: (i32, i32, i32, i32),
    edge: AlignEdge,
) -> Vec<(i32, i32)> {
    bboxes
        .iter()
        .map(|b| match edge {
            AlignEdge::Left => (target.0 - b.0, 0),
            AlignEdge::CenterH => ((target.0 + target.2) / 2 - (b.0 + b.2) / 2, 0),
            AlignEdge::Right => (target.2 - b.2, 0),
            AlignEdge::Top => (0, target.1 - b.1),
            AlignEdge::CenterV => (0, (target.1 + target.3) / 2 - (b.1 + b.3) / 2),
            AlignEdge::Bottom => (0, target.3 - b.3),
        })
        .collect()
}

/// Deslocamento (dx, dy) de cada bbox para distribuir com espaçamento
/// igual no eixo pedido: a primeira e a última ficam onde estão e as
/// do meio são espaçadas igualmente entre elas. A ordem da saída é a
/// da entrada. Com menos de 3 bboxes, não há o que distribuir.
pub(crate) fn distribute_deltas(bboxes: &[(i32, i32, i32, i32)], horizontal: bool) -> Vec<(i32, i32)> {
    let n = bboxes.len();
    if n < 3 {
        return vec![(0, 0); n];
    }
    // Ordem no eixo: pela borda inicial.
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&i| if horizontal { bboxes[i].0 } else { bboxes[i].1 });
    let (first, last) = (order[0], order[n - 1]);
    let (fmin, fmax, lmin, _lmax) = if horizontal {
        (bboxes[first].0, bboxes[first].2, bboxes[last].0, bboxes[last].2)
    } else {
        (bboxes[first].1, bboxes[first].3, bboxes[last].1, bboxes[last].3)
    };
    // Larguras (em px, bordas inclusivas) das do meio.
    let mid_widths: Vec<i32> = order[1..n - 1]
        .iter()
        .map(|&i| if horizontal { bboxes[i].2 - bboxes[i].0 + 1 } else { bboxes[i].3 - bboxes[i].1 + 1 })
        .collect();
    let span = lmin - fmax - 1; // espaço livre entre a primeira e a última
    let free = (span - mid_widths.iter().sum::<i32>()).max(0);
    let gaps = n - 1;
    let base_gap = free / gaps as i32;
    let extra = free % gaps as i32; // sobra vai para os primeiros intervalos
    let mut out = vec![(0, 0); n];
    let mut cursor = fmax + 1;
    for (k, &idx) in order[1..n - 1].iter().enumerate() {
        let gap = base_gap + if (k as i32) < extra { 1 } else { 0 };
        cursor += gap;
        let cur_min = if horizontal { bboxes[idx].0 } else { bboxes[idx].1 };
        let d = cursor - cur_min;
        out[idx] = if horizontal { (d, 0) } else { (0, d) };
        let w = mid_widths[k];
        cursor += w;
    }
    // A primeira e a última não se movem (delta 0); o resto foi calculado.
    let _ = (first, last, fmin);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn align_left_center_right_top_bottom() {
        let b = vec![(100, 100, 120, 140), (200, 300, 260, 340)];
        let target = (0, 0, 799, 599);
        assert_eq!(align_deltas(&b, target, AlignEdge::Left), vec![(-100, 0), (-200, 0)]);
        assert_eq!(align_deltas(&b, target, AlignEdge::Right), vec![(679, 0), (539, 0)]);
        // Centro horizontal da tela: 399. Centro da 1ª: 110 -> +289.
        assert_eq!(align_deltas(&b, target, AlignEdge::CenterH), vec![(289, 0), (169, 0)]);
        assert_eq!(align_deltas(&b, target, AlignEdge::Top), vec![(0, -100), (0, -300)]);
        assert_eq!(align_deltas(&b, target, AlignEdge::Bottom), vec![(0, 459), (0, 259)]);
        // Centro vertical da tela: 299. Centro da 1ª: 120 -> +179.
        assert_eq!(align_deltas(&b, target, AlignEdge::CenterV), vec![(0, 179), (0, -21)]);
    }

    #[test]
    fn union_bbox_covers_all() {
        assert_eq!(union_bbox(&[(10, 20, 30, 40), (5, 25, 50, 35)]), Some((5, 20, 50, 40)));
        assert_eq!(union_bbox(&[]), None);
    }

    #[test]
    fn distribute_horizontal_equal_gaps() {
        // Três caixas 10 px de largura em x=0, x=20 e x=100.
        // Espaço entre a 1ª e a última: 100 - 9 - 1 = 90; menos a largura
        // da do meio (10) = 80 livres, 2 intervalos -> 40 cada.
        // A do meio vai de 20 para 10 + 40 = 50.
        let b = vec![(0, 0, 9, 9), (20, 0, 29, 9), (100, 0, 109, 9)];
        let d = distribute_deltas(&b, true);
        assert_eq!(d[0], (0, 0));
        assert_eq!(d[2], (0, 0));
        assert_eq!(d[1], (30, 0));
        // Conferindo: depois do deslocamento, os intervalos são iguais.
        let moved: Vec<(i32, i32, i32, i32)> = b
            .iter()
            .zip(d.iter())
            .map(|(bb, dd)| (bb.0 + dd.0, bb.1 + dd.1, bb.2 + dd.0, bb.3 + dd.1))
            .collect();
        let gap1 = moved[1].0 - moved[0].2 - 1;
        let gap2 = moved[2].0 - moved[1].2 - 1;
        assert_eq!(gap1, gap2);
        assert_eq!(gap1, 40);
    }

    #[test]
    fn distribute_vertical_and_fewer_than_three() {
        // Caixas em y=0, y=30 e y=90: espaço entre 1ª e última = 80,
        // menos a altura da do meio (10) = 70 livres, 2 intervalos ->
        // 35 cada. A do meio vai de 30 para 10 + 35 = 45.
        let b = vec![(0, 0, 9, 9), (0, 30, 9, 39), (0, 90, 9, 99)];
        let d = distribute_deltas(&b, false);
        assert_eq!(d[1], (0, 15));
        let moved_y1 = b[1].1 + d[1].1;
        assert_eq!(moved_y1, 45);
        assert_eq!(distribute_deltas(&[(0, 0, 9, 9), (20, 0, 29, 9)], true), vec![(0, 0), (0, 0)]);
    }
}
