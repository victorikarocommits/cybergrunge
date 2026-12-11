// Controle de versões: FileVersion + formato .cgr + helpers.

use image::RgbaImage;

// ================= CONTROLE DE VERSÕES (v9) =================
// Cada Salvar (Ctrl+S) guarda uma cópia do arquivo salvo + um
// instantâneo das camadas (.cgr) numa pasta "<nome>.versoes/" ao lado
// do arquivo. A lista é lida do disco, então as versões sobrevivem
// a fechar e reabrir o app — e restaurar traz as camadas de volta.
#[derive(Clone, Debug)]
pub(crate) struct FileVersion {
    pub(crate) number: u32,
    pub(crate) file_name: String,
    pub(crate) path: std::path::PathBuf,
    pub(crate) project_path: Option<std::path::PathBuf>,
    pub(crate) timestamp: String,
    pub(crate) size_bytes: u64,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

pub(crate) fn format_bytes(n: u64) -> String {
    if n < 1024 {
        format!("{} B", n)
    } else if n < 1024 * 1024 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else {
        format!("{:.1} MB", n as f64 / (1024.0 * 1024.0))
    }
}

/// Hash FNV-1a (só p/ detectar "nada mudou desde a última versão").
pub(crate) fn hash_bytes(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in data {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub(crate) fn png_bytes_of(img: &RgbaImage) -> Option<Vec<u8>> {
    let mut buf = Vec::new();
    image::DynamicImage::ImageRgba8(img.clone())
        .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
        .ok()?;
    Some(buf)
}

/// Formato .cgr v2 (v11): magic "CGR2" + versão do formato (u32) +
/// o layout antigo (tela + camadas, cada camada com um PNG embutido).
/// Arquivos v10 ("CGR1", sem campo de versão) continuam abrindo.
pub(crate) const CGR_MAGIC_V1: &[u8; 4] = b"CGR1";
pub(crate) const CGR_MAGIC_V2: &[u8; 4] = b"CGR2";
pub(crate) const CGR_FORMAT_VERSION: u32 = 2;

/// (data/hora p/ mostrar, carimbo p/ o nome do arquivo), em horário
/// de Brasília (UTC-3; o Brasil não tem horário de verão desde 2019).
pub(crate) fn version_timestamp() -> (String, String) {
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
pub(crate) fn parse_version_filename(name: &str) -> Option<(u32, String)> {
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

pub(crate) fn rd_u32(b: &[u8], cur: &mut usize) -> Result<u32, String> {
    if *cur + 4 > b.len() {
        return Err("arquivo .cgr truncado".into());
    }
    let v = u32::from_le_bytes(b[*cur..*cur + 4].try_into().unwrap());
    *cur += 4;
    Ok(v)
}
pub(crate) fn rd_i32(b: &[u8], cur: &mut usize) -> Result<i32, String> {
    Ok(rd_u32(b, cur)? as i32)
}
pub(crate) fn rd_f32(b: &[u8], cur: &mut usize) -> Result<f32, String> {
    Ok(f32::from_bits(rd_u32(b, cur)?))
}
pub(crate) fn rd_bytes<'a>(b: &'a [u8], cur: &mut usize, n: usize) -> Result<&'a [u8], String> {
    if *cur + n > b.len() {
        return Err("arquivo .cgr truncado".into());
    }
    let out = &b[*cur..*cur + n];
    *cur += n;
    Ok(out)
}
