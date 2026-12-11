// Área de transferência: download de imagem por URL (Windows) +
// módulo win_clipboard (leitura nativa PNG/DIB/DIBV5/HTML).

#[cfg(windows)]
use image::RgbaImage;

// Baixa uma imagem pela URL usando a API nativa do Windows
// (URLDownloadToFile, do Internet Explorer/Edge — usa o TLS do sistema).
// Sem dependência extra. Só existe no Windows — o fallback por URL só
// é usado lá mesmo.
#[cfg(windows)]
pub(crate) fn download_image(url: &str) -> Result<RgbaImage, String> {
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
pub(crate) mod win_clipboard {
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

    pub(crate) fn register_format(name: &str) -> u32 {
        let c = std::ffi::CString::new(name).unwrap();
        unsafe { RegisterClipboardFormatA(c.as_ptr() as *const u8) }
    }

    pub(crate) fn read_format(fmt: u32) -> Option<Vec<u8>> {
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

    pub(crate) fn decode_dib(dib: &[u8]) -> Result<RgbaImage, String> {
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
