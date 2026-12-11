// Fontes do sistema (v12): lista as fontes instaladas no sistema
// (Windows: C:\Windows\Fonts; Linux: /usr/share/fonts, ~/.fonts e
// ~/.local/share/fonts) com o nome real da família, lido da tabela
// `name` do arquivo (TTF/OTF/TTC), sem dependência nova — a tabela é
// parseada à mão.
//
// Diferente da v8/v11, aqui só guardamos nome + caminho: os bytes são
// lidos só na hora de renderizar. Isso tira o limite de 40 fontes
// (que cortava a lista no Windows) sem explodir a memória.

/// Uma fonte instalada: nome de exibição + caminho do arquivo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SystemFont {
    /// Nome p/ mostrar no seletor, ex.: "Arial", "Arial Negrito".
    pub(crate) name: String,
    /// Família (tabela `name`, ID 16 ou 1), ex.: "Arial".
    pub(crate) family: String,
    /// Estilo (tabela `name`, ID 17 ou 2), ex.: "Regular", "Negrito".
    pub(crate) style: String,
    pub(crate) path: std::path::PathBuf,
}

impl SystemFont {
    /// Nome de exibição: família + estilo (sem repetir "Regular").
    pub(crate) fn display_name(family: &str, style: &str) -> String {
        let style = style.trim();
        if style.is_empty() || style.eq_ignore_ascii_case("regular") {
            family.to_string()
        } else {
            format!("{} {}", family, style)
        }
    }
}

/// Limite de fontes listadas (só p/ o seletor não virar uma lista
/// infinita; como só guardamos nome + caminho, 200 é barato).
pub(crate) const MAX_SYSTEM_FONTS: usize = 200;

/// Pastas de fontes do sistema p/ a plataforma atual.
pub(crate) fn system_font_dirs() -> Vec<std::path::PathBuf> {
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
            let home = std::path::PathBuf::from(home);
            dirs.push(home.join(".fonts"));
            dirs.push(home.join(".local/share/fonts"));
        }
    }
    dirs
}

fn is_font_file(p: &std::path::Path) -> bool {
    p.extension().map(|x| {
        let s = x.to_string_lossy().to_lowercase();
        s == "ttf" || s == "otf" || s == "ttc"
    }).unwrap_or(false)
}

/// Varre as pastas de fontes e devolve a lista ordenada por nome,
/// sem duplicatas (mesmo nome de exibição = uma só entrada).
pub(crate) fn scan_system_fonts() -> Vec<SystemFont> {
    let mut found: Vec<SystemFont> = vec![];
    fn scan(dir: &std::path::Path, depth: u32, found: &mut Vec<SystemFont>) {
        if depth > 2 || found.len() >= MAX_SYSTEM_FONTS {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                scan(&p, depth + 1, found);
                continue;
            }
            if !is_font_file(&p) || found.len() >= MAX_SYSTEM_FONTS {
                continue;
            }
            if let Ok(bytes) = std::fs::read(&p) {
                // Só entra na lista se o ab_glyph consegue parsear.
                if ab_glyph::FontArc::try_from_vec(bytes.clone()).is_ok() {
                    let (family, style) = parse_font_name(&bytes).unwrap_or_else(|| {
                        let stem = p
                            .file_stem()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| "Fonte".to_string());
                        (stem, "Regular".to_string())
                    });
                    found.push(SystemFont {
                        name: SystemFont::display_name(&family, &style),
                        family,
                        style,
                        path: p,
                    });
                }
            }
        }
    }
    for d in &system_font_dirs() {
        scan(d, 0, &mut found);
    }
    found.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    found.dedup_by(|a, b| a.name == b.name);
    found
}

/// Lê a família (nameID 16 ou 1) e o estilo (nameID 17 ou 2) da
/// tabela `name` de um TTF/OTF, ou do primeiro fonte de um TTC.
/// Devolve None se não der p/ parsear (aí usa-se o nome do arquivo).
pub(crate) fn parse_font_name(bytes: &[u8]) -> Option<(String, String)> {
    // TTC ("ttcf"): o diretório do 1º fonte está no offset em [12..16].
    let mut base: usize = 0;
    if bytes.len() >= 16 && &bytes[0..4] == b"ttcf" {
        base = u32::from_be_bytes(bytes[12..16].try_into().ok()?) as usize;
    }
    let b = bytes.get(base..)?;
    if b.len() < 12 {
        return None;
    }
    let num_tables = u16::from_be_bytes(b[4..6].try_into().ok()?) as usize;
    let mut name_off: Option<(usize, usize)> = None;
    for i in 0..num_tables {
        let rec = b.get(12 + i * 16..12 + i * 16 + 16)?;
        if &rec[0..4] == b"name" {
            let off = u32::from_be_bytes(rec[8..12].try_into().ok()?) as usize;
            let len = u32::from_be_bytes(rec[12..16].try_into().ok()?) as usize;
            name_off = Some((off, len));
            break;
        }
    }
    let (off, _len) = name_off?;
    let name = bytes.get(base + off..)?;
    if name.len() < 6 {
        return None;
    }
    let count = u16::from_be_bytes(name[2..4].try_into().ok()?) as usize;
    let str_off = u16::from_be_bytes(name[4..6].try_into().ok()?) as usize;
    // Melhor texto de um nameID: prefere o ID "want" (16/17) ao
    // fallback (1/2) e a plataforma Windows (3, UTF-16BE) à Mac (1).
    let decode = |platform: u16, raw: &[u8]| -> String {
        if platform == 3 || platform == 0 {
            let units: Vec<u16> = raw
                .chunks_exact(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16_lossy(&units)
        } else {
            raw.iter().map(|&c| c as char).collect()
        }
    };
    let best = |want: u16, fallback: u16| -> Option<String> {
        let mut out: Option<(u16, String)> = None; // (pontuação, texto)
        for i in 0..count {
            let rec = name.get(6 + i * 12..6 + i * 12 + 12)?;
            let platform = u16::from_be_bytes(rec[0..2].try_into().ok()?);
            let name_id = u16::from_be_bytes(rec[6..8].try_into().ok()?);
            if name_id != want && name_id != fallback {
                continue;
            }
            let len = u16::from_be_bytes(rec[8..10].try_into().ok()?) as usize;
            let off2 = u16::from_be_bytes(rec[10..12].try_into().ok()?) as usize;
            let raw = name.get(str_off + off2..str_off + off2 + len)?;
            let text = decode(platform, raw).trim().to_string();
            if text.is_empty() {
                continue;
            }
            let score = (if name_id == want { 2 } else { 0 }) + (if platform == 3 { 1 } else { 0 });
            if out.as_ref().map(|(p, _)| *p).unwrap_or(0) < score {
                out = Some((score, text));
            }
        }
        out.map(|(_, t)| t)
    };
    let family = best(16, 1)?;
    let style = best(17, 2).unwrap_or_else(|| "Regular".to_string());
    Some((family, style))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_name_skips_regular() {
        assert_eq!(SystemFont::display_name("Arial", "Regular"), "Arial");
        assert_eq!(SystemFont::display_name("Arial", "Negrito"), "Arial Negrito");
        assert_eq!(SystemFont::display_name("Arial", "Bold"), "Arial Bold");
    }

    #[test]
    fn parse_font_name_rejects_garbage() {
        assert_eq!(parse_font_name(b"nao e fonte"), None);
        assert_eq!(parse_font_name(b""), None);
    }

    #[test]
    fn scan_returns_sorted_unique_names() {
        // No Linux de build as fontes existem; no Windows também.
        // O teste só garante as invariantes, não uma fonte específica.
        let fonts = scan_system_fonts();
        let mut names: Vec<&str> = fonts.iter().map(|f| f.name.as_str()).collect();
        let sorted = {
            let mut s = names.clone();
            s.sort_by_key(|n| n.to_lowercase());
            s
        };
        assert_eq!(names, sorted);
        names.dedup();
        assert_eq!(names.len(), fonts.len());
        assert!(fonts.len() <= MAX_SYSTEM_FONTS);
    }
}
