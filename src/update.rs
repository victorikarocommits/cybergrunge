// Atualização automática: checagem de versão no GitHub.

pub(crate) const UPDATE_VERSION_URL: &str =
    "https://raw.githubusercontent.com/victorikarocommits/cybergrunge/main/VERSION";
pub(crate) const UPDATE_RELEASES_URL: &str =
    "https://github.com/victorikarocommits/cybergrunge/releases";
/// Hashes SHA256 dos artefatos publicados (gerado junto com o zip da
/// versão e subido no repo). O app baixa este arquivo junto com o
/// VERSION e mostra o hash esperado no aviso de atualização.
pub(crate) const UPDATE_SHA256_URL: &str =
    "https://raw.githubusercontent.com/victorikarocommits/cybergrunge/main/SHA256SUMS";

/// Resultado completo da checagem de atualização (v11): a versão
/// remota e, quando o repo publica o SHA256SUMS, o hash esperado do
/// artefato da nova versão (para o usuário conferir após baixar).
/// Versão (maior, funcionalidade, correção). Regra do Victor:
/// super mega atualização sobe o primeiro (3.0.0), funcionalidade nova sobe o meio (2.1.0), correção de bug sobe
/// o fim (2.0.01, 2.0.02...).
pub(crate) type Version = (u32, u32, u32);

/// "14.0.01" — correção sempre com dois dígitos.
pub(crate) fn fmt_version(v: Version) -> String {
    format!("{}.{}.{:02}", v.0, v.1, v.2)
}

pub(crate) struct UpdateCheck {
    pub(crate) version: Result<Version, String>,
    pub(crate) sha256: Option<String>,
    pub(crate) sha256_error: Option<String>,
}

/// Roda a checagem inteira (VERSION + SHA256SUMS) — chamada na thread
/// de fundo, para não travar a abertura do app.
pub(crate) fn check_update() -> UpdateCheck {
    let version = download_text(UPDATE_VERSION_URL).and_then(|t| {
        parse_remote_version(&t)
            .ok_or_else(|| "VERSION do GitHub não tem número válido".to_string())
    });
    let (sha256, sha256_error) = match download_text(UPDATE_SHA256_URL) {
        Ok(text) => match parse_sha256sums(&text) {
            Some(h) => (Some(h), None),
            None => (
                None,
                Some("SHA256SUMS do GitHub não tem hash para o artefato desta versão".to_string()),
            ),
        },
        Err(e) => (
            None,
            Some(format!("não consegui baixar o SHA256SUMS do GitHub: {}", e)),
        ),
    };
    UpdateCheck { version, sha256, sha256_error }
}

/// Extrai o hash SHA256 do artefato cybergrunge de um arquivo no
/// formato `sha256sum`: "<hash>  <nome-do-arquivo>" por linha.
/// Prefere o .zip da versão; aceita qualquer arquivo cybergrunge.
pub(crate) fn parse_sha256sums(text: &str) -> Option<String> {
    let mut fallback: Option<String> = None;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let (Some(hash), Some(name)) = (parts.next(), parts.next()) else {
            continue;
        };
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        if !name.contains("cybergrunge") {
            continue;
        }
        let hash = hash.to_lowercase();
        if name.ends_with(".zip") {
            return Some(hash);
        }
        if fallback.is_none() {
            fallback = Some(hash);
        }
    }
    fallback
}

/// SHA-256 puro em Rust (sem dependência nova), para verificar o
/// arquivo baixado contra o hash publicado no SHA256SUMS.
pub(crate) fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bitlen = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bitlen.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = String::with_capacity(64);
    for v in h {
        out.push_str(&format!("{:08x}", v));
    }
    out
}

/// Verifica o hash SHA256 de um arquivo baixado contra o esperado.
/// Ok(true) = confere; Ok(false) = NÃO confere; Err = não consegui ler.
pub(crate) fn verify_file_sha256(path: &std::path::Path, expected: &str) -> Result<bool, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    Ok(sha256_hex(&data) == expected.to_lowercase())
}

/// "14", "v14.1.0", "14.0.01 # comentário" -> Some((14,0,1)).
/// Formato antigo (só o maior) continua valendo: "14" -> (14,0,0).
pub(crate) fn parse_remote_version(text: &str) -> Option<Version> {
    let t = text.trim().trim_start_matches('v').trim_start_matches('V');
    let token: String = t
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let mut parts = token.split('.').filter(|p| !p.is_empty());
    let major: u32 = parts.next()?.parse().ok()?;
    let minor: u32 = parts.next().map(|p| p.parse().ok()).unwrap_or(Some(0))?;
    let patch: u32 = parts.next().map(|p| p.parse().ok()).unwrap_or(Some(0))?;
    Some((major, minor, patch))
}

/// Procura o src/main.rs do projeto perto do .exe (pasta do dev) ou
/// na pasta atual. Nada encontrado -> None (exe avulso, sem fonte).
pub(crate) fn find_local_main_rs() -> Option<std::path::PathBuf> {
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
pub(crate) fn local_main_rs_newer_than_exe() -> bool {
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
pub(crate) fn download_text(url: &str) -> Result<String, String> {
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
