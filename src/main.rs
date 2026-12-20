// MS Paint do Windows XP — clone em Rust (egui / eframe)
// ---------------------------------------------------------
// Ferramentas: seleção, lápis, pincel, borracha, balde,
// conta-gotas, spray, linha, retângulo e elipse.
// Cores no estilo XP, desfazer/refazer, zoom, abrir/salvar PNG/JPG/BMP.

// Sem janela de terminal no Windows (release): o app é só a janela
// dele (v13 — antes abria um terminal junto).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{self, Color32, TextureHandle, TextureOptions};
use image::{Rgba, RgbaImage};
use rayon::prelude::*;
use std::collections::VecDeque;

// Módulos (v11): o código foi quebrado a partir do main.rs monolítico.
// Os `pub(crate) use` abaixo re-exportam tudo na raiz, então o resto
// do código (PaintApp, testes) continua usando os nomes como antes.
pub(crate) mod blend;
pub(crate) mod tools;
pub(crate) mod adjustments;
pub(crate) mod dithering;
pub(crate) mod layers;
pub(crate) mod versions;
pub(crate) mod update;
pub(crate) mod clipboard;
pub(crate) mod config;
pub(crate) mod shortcuts;
pub(crate) mod themes;
pub(crate) mod smart_guides;
pub(crate) mod text;
pub(crate) mod fonts;
pub(crate) mod align;
pub(crate) mod ui;

pub(crate) use blend::*;
pub(crate) use tools::*;
pub(crate) use adjustments::*;
pub(crate) use dithering::*;
pub(crate) use layers::*;
pub(crate) use versions::*;
pub(crate) use update::*;
#[cfg(windows)]
pub(crate) use clipboard::*;
pub(crate) use config::*;
pub(crate) use shortcuts::*;
pub(crate) use smart_guides::*;
pub(crate) use text::*;
pub(crate) use fonts::*;
pub(crate) use align::*;

const DEFAULT_W: u32 = 800;
const DEFAULT_H: u32 = 600;
const MAX_UNDO: usize = 30;

// ================= ATUALIZAÇÃO AUTOMÁTICA (v10) =================
// Versão embutida no .exe. SEMPRE subir junto com o arquivo VERSION
// na raiz do repo quando o main.rs mudar — o teste
// `app_version_matches_version_file` quebra se divergirem.
// Ao abrir, o .exe compara essa versão com a do GitHub e avisa se
// saiu versão nova. O .exe não consegue se substituir sozinho no
// Windows (o arquivo fica travado enquanto roda), então o botão
// "Atualizar agora" fecha o app e lança o cybergrunge-updater, que
// baixa o código novo, recompila com cargo, troca o .exe (com
// backup) e relança o app — sem cmd manual (v12).
const APP_VERSION: crate::update::Version = (14, 1, 1);
#[derive(Clone, Copy, PartialEq, Eq)]
enum PanelTab {
    Camadas,
    Canais,
    /// Histórico de undo: lista os estados e permite pular entre eles.
    Historico,
    /// Ajustes rápidos: botões que abrem os diálogos de ajuste.
    Ajustes,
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
    // --- Configuração persistente (v11): tema, atalhos e layout ---
    config: AppConfig,
    // --- Autosave / recuperação de crash (v11) ---
    last_autosave: std::time::Instant,
    autosave_path: Option<std::path::PathBuf>,
    show_autosave_prompt: bool,
    autosave_prompt_path: Option<std::path::PathBuf>,
    autosave_prompt_info: String,
    // --- Diálogo de atalhos (v11) ---
    show_shortcuts_dialog: bool,
    shortcut_listening: Option<ShortcutAction>,
    // --- Controle de versões (v9) ---
    versions: Vec<FileVersion>,
    show_versions: bool,
    last_version_hash: Option<u64>,
    // --- Atualização automática (v10) ---
    update_check_started: bool,
    update_rx: Option<std::sync::mpsc::Receiver<UpdateCheck>>,
    update_remote: Option<crate::update::Version>,
    update_error: Option<String>,
    show_update: bool,
    /// Hash SHA256 esperado do artefato da nova versão (do SHA256SUMS
    /// do repo, v11) e o motivo quando não foi possível obtê-lo.
    update_sha256: Option<String>,
    update_sha256_error: Option<String>,
    show_source_warning: bool,
    /// "Salvar antes de atualizar?" (v12): aparece quando há
    /// alterações não salvas e o usuário clica em Atualizar agora.
    show_save_before_update: bool,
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
    /// Guias inteligentes (v12): linhas a desenhar neste quadro (só
    /// durante o arraste) e candidatos de snap (bordas/centros do
    /// canvas e das outras camadas), calculados no início do arraste.
    smart_guides: Vec<SmartGuide>,
    snap_candidates_x: Vec<i32>,
    snap_candidates_y: Vec<i32>,
    /// Fontes do sistema p/ a ferramenta de texto (carregadas na 1ª vez).
    /// Só nome + caminho (v12): os bytes são lidos na hora de renderizar.
    fonts: Vec<SystemFont>,
    fonts_loaded: bool,
    /// Fonte do texto: "Pixel (3×5)" ou o nome de exibição da fonte
    /// do sistema (ex.: "Arial Negrito").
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
    /// "Fundo transparente" marcado no diálogo de Novo arquivo.
    new_transparent: bool,
    /// O documento atual tem fundo transparente (v12): o flatten
    /// preserva o alfa e a tela mostra xadrez onde é transparente.
    transparent_bg: bool,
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
    /// Alinhamento do texto dentro da caixa (v12).
    text_align: TextAlign,
    /// Índice da camada de texto sendo editada (None = texto novo).
    editing_text_layer: Option<usize>,
    /// Prévia do texto no diálogo (textura + chave dos parâmetros).
    text_preview_tex: Option<TextureHandle>,
    text_preview_key: String,
    /// Prévia do nome da fonte selecionada, renderizado nela mesma.
    font_preview_tex: Option<TextureHandle>,
    font_preview_key: String,
    // --- Alinhamento de camadas (v12) ---
    /// Camadas selecionadas no painel (Ctrl+clique p/ várias).
    selected_layers: Vec<usize>,
    /// Alvo do alinhamento: Tela ou Seleção.
    align_target: AlignTarget,
    // --- Glitch Lab ---
    /// Prévia do dithering (textura + chave dos parâmetros).
    dither_preview_tex: Option<TextureHandle>,
    dither_preview_key: String,
}

impl Default for PaintApp {
    fn default() -> Self {
        let mut canvas = RgbaImage::new(DEFAULT_W, DEFAULT_H);
        for p in canvas.pixels_mut() {
            *p = Rgba([255, 255, 255, 255]);
        }
        let mut app = Self {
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
            config: AppConfig::load(),
            last_autosave: std::time::Instant::now(),
            autosave_path: None,
            show_autosave_prompt: false,
            autosave_prompt_path: None,
            autosave_prompt_info: String::new(),
            show_shortcuts_dialog: false,
            shortcut_listening: None,
            versions: Vec::new(),
            show_versions: false,
            last_version_hash: None,
            update_check_started: false,
            update_rx: None,
            update_remote: None,
            update_error: None,
            show_update: false,
            update_sha256: None,
            update_sha256_error: None,
            show_source_warning: false,
            show_save_before_update: false,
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
            smart_guides: Vec::new(),
            snap_candidates_x: Vec::new(),
            snap_candidates_y: Vec::new(),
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
            new_transparent: false,
            transparent_bg: false,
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
            text_align: TextAlign::Left,
            editing_text_layer: None,
            font_preview_tex: None,
            font_preview_key: String::new(),
            text_preview_tex: None,
            text_preview_key: String::new(),
            selected_layers: vec![0],
            align_target: AlignTarget::Canvas,
            dither_preview_tex: None,
            dither_preview_key: String::new(),
        };
        // Recuperação de crash (v11): se o último uso deixou um backup
        // automático sem salvar, oferece restaurar ao abrir.
        app.check_startup_autosave();
        app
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
            let _ = tx.send(check_update());
        });
    }

    /// Lê o resultado da thread (sem bloquear) e mostra o aviso 1x.
    fn poll_update_check(&mut self) {
        if let Some(rx) = &self.update_rx {
            if let Ok(result) = rx.try_recv() {
                self.update_sha256 = result.sha256;
                self.update_sha256_error = result.sha256_error;
                match result.version {
                    Ok(remote) if remote > APP_VERSION => {
                        self.update_remote = Some(remote);
                        self.show_update = true;
                        self.status = format!(
                            "Nova versão disponível: v{} (esta é a v{}).",
                            crate::update::fmt_version(remote),
                            crate::update::fmt_version(APP_VERSION)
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
        self.update_sha256 = None;
        self.update_sha256_error = None;
        self.show_update = false;
        self.start_update_check();
    }

    /// Lança o atualizador separado (v12) e fecha o app. O atualizador
    /// baixa o código novo, recompila com cargo, troca o .exe (com
    /// backup) e relança o app. Se o atualizador não estiver junto do
    /// .exe, avisa e não fecha o app.
    fn launch_updater_and_quit(&mut self) {
        let Ok(exe) = std::env::current_exe() else {
            self.status = "Não consegui localizar o .exe atual p/ atualizar.".to_string();
            return;
        };
        let exe_dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let updater_name = if cfg!(windows) {
            "cybergrunge-updater.exe"
        } else {
            "cybergrunge-updater"
        };
        let updater = exe_dir.join(updater_name);
        if !updater.is_file() {
            self.status = format!(
                "Atualizador não encontrado (o {} tem que estar junto do cybergrunge.exe). Baixe o zip da v12 em {}.",
                updater_name, UPDATE_RELEASES_URL
            );
            return;
        }
        let remote = self.update_remote.unwrap_or(APP_VERSION);
        match std::process::Command::new(&updater)
            .args([
                "--exe",
                &exe.to_string_lossy(),
                "--dir",
                &exe_dir.to_string_lossy(),
                "--version",
                &crate::update::fmt_version(remote),
            ])
            .spawn()
        {
            Ok(_) => std::process::exit(0),
            Err(e) => {
                self.status = format!("Não consegui abrir o atualizador: {}", e);
            }
        }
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
            self.fix_layer_selection();
            self.texture_dirty = true;
            self.status = "Desfeito.".to_string();
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(self.layers.clone());
            // O redo também empilha no undo: respeita o mesmo limite
            // (v11: 30 estados) para o histórico não crescer sem fim.
            if self.undo.len() > MAX_UNDO {
                self.undo.remove(0);
            }
            self.layers = next;
            self.active_layer = self.active_layer.min(self.layers.len().saturating_sub(1));
            self.fix_layer_selection();
            self.texture_dirty = true;
            self.status = "Refeito.".to_string();
        }
    }

    /// Pula para um estado do histórico (aba Histórico, v11): `index`
    /// conta os estados do undo (0 = mais antigo) e `undo.len()` é o
    /// estado atual. Desfaz/refaz o quanto for preciso para chegar lá.
    fn jump_to_history(&mut self, index: usize) {
        // undo.len() + redo.len() é o total de estados (não muda ao
        // desfazer/refazer: um estado só troca de pilha).
        let target = index.min(self.undo.len() + self.redo.len());
        while self.undo.len() > target {
            let prev_len = self.undo.len();
            self.undo();
            if self.undo.len() == prev_len {
                break;
            }
        }
        while self.undo.len() < target {
            if self.redo.is_empty() {
                break;
            }
            self.redo();
        }
        self.status = format!("Histórico: estado {}/{}.", target + 1, self.undo.len() + 1);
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
        // Apaga na camada ativa: branco no Fundo, transparente nas outras;
        // com fundo transparente (v12), apaga p/ transparente até no Fundo.
        let c = if self.active_layer == 0 && !self.transparent_bg {
            Rgba([255, 255, 255, 255])
        } else {
            Rgba([0, 0, 0, 0])
        };
        self.set_px(x, y, c);
    }

    /// Cor da borracha: a cor de fundo (como no Paint clássico) — ou
    /// transparente quando o documento tem fundo transparente (v12).
    fn eraser_color(&self) -> Rgba<u8> {
        if self.transparent_bg {
            Rgba([0, 0, 0, 0])
        } else {
            rgba(self.bg)
        }
    }

    /// Alterna o fundo do documento entre transparente e sólido (v12).
    /// Ligar: se a camada Fundo for uma cor sólida única, ela é limpa
    /// p/ transparente (o caso do canvas branco novo ou do JPG aberto);
    /// senão, só o modo muda e o branco existente continua lá — apague
    /// com a borracha p/ revelar a transparência. Desligar: os pixels
    /// transparentes do Fundo viram branco, p/ o documento voltar a
    /// ser opaco (a base do flatten volta a ser branca).
    fn toggle_transparent_bg(&mut self) {
        if self.layers.is_empty() {
            return;
        }
        self.push_undo();
        if !self.transparent_bg {
            let uniform = {
                let img = &self.layers[0].image;
                let first = *img.get_pixel(0, 0);
                first[3] == 255 && img.pixels().all(|p| *p == first)
            };
            if uniform {
                for p in self.layers[0].image.pixels_mut() {
                    *p = Rgba([0, 0, 0, 0]);
                }
                self.status = "Fundo transparente — o fundo sólido foi removido.".to_string();
            } else {
                self.status = "Fundo transparente — o conteúdo existente continua; apague o branco com a borracha p/ revelar a transparência.".to_string();
            }
            self.transparent_bg = true;
        } else {
            for p in self.layers[0].image.pixels_mut() {
                if p[3] == 0 {
                    *p = Rgba([255, 255, 255, 255]);
                }
            }
            self.transparent_bg = false;
            self.status = "Fundo sólido (branco) — áreas transparentes do Fundo viraram branco.".to_string();
        }
        self.texture_dirty = true;
    }

    fn flatten(&self) -> RgbaImage {
        self.flatten_with(None)
    }

    /// Achata uma imagem RGBA sobre branco opaco (p/ salvar JPG, que
    /// não tem canal alfa) — v12.
    fn flatten_over_white(img: &RgbaImage) -> RgbaImage {
        let mut out = img.clone();
        for p in out.pixels_mut() {
            let a = p[3] as f32 / 255.0;
            for i in 0..3 {
                p[i] = (p[i] as f32 * a + 255.0 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
            }
            p[3] = 255;
        }
        out
    }

    fn flatten_with(&self, preview: Option<BlendMode>) -> RgbaImage {
        // Saída = tamanho da TELA (o documento). Camadas com offset são
        // amostradas em (x + offset) e recortadas pela tela só na exibição
        // e no salvar — o conteúdo fora da tela continua guardado na camada
        // (é o que permite arrastar pra fora e voltar sem cortar).
        // Performance: linhas em paralelo (rayon) + caminho rápido pra
        // camada Normal opaca (cópia direta), que é o caso comum ao
        // arrastar imagem com muitas camadas.
        let (w, h) = (self.canvas.width(), self.canvas.height());
        let mut out = RgbaImage::new(w, h);
        let base = if self.transparent_bg {
            Rgba([0, 0, 0, 0])
        } else {
            Rgba([255, 255, 255, 255])
        };
        for p in out.pixels_mut() {
            *p = base;
        }
        let row_len = (w * 4) as usize;
        for (li, layer) in self.layers.iter().enumerate() {
            if !layer.visible || layer.opacity * layer.fill <= 0.0 {
                continue;
            }
            let mode = if li == self.active_layer {
                preview.unwrap_or(layer.blend)
            } else {
                layer.blend
            };
            let adjust_live = if li == self.active_layer {
                self.adjust_live.filter(|(adj, _, _, _)| adj.is_live())
            } else {
                None
            };
            let alpha_mul = layer.opacity * layer.fill;
            let (lw, lh) = (layer.image.width() as i32, layer.image.height() as i32);
            let (ox, oy) = layer.offset;
            let src_buf: &[u8] = layer.image.as_raw();
            let fast_normal = mode == BlendMode::Normal && alpha_mul >= 0.999 && adjust_live.is_none();
            out.as_mut()
                .par_chunks_mut(row_len)
                .enumerate()
                .for_each(|(cy, row)| {
                    let sy = cy as i32 - oy;
                    if sy < 0 || sy >= lh {
                        return;
                    }
                    let src_row = &src_buf[(sy as usize) * (lw as usize) * 4..(sy as usize + 1) * (lw as usize) * 4];
                    let x_start = (-ox).max(0);
                    let x_end = (lw + ox).min(w as i32);
                    if x_end <= 0 || x_start >= w as i32 {
                        return;
                    }
                    for cx in x_start.max(0)..x_end {
                        let sx = cx - ox;
                        if sx < 0 || sx >= lw {
                            continue;
                        }
                        let si = (sx as usize) * 4;
                        let src = [src_row[si], src_row[si + 1], src_row[si + 2], src_row[si + 3]];
                        if src[3] == 0 {
                            continue;
                        }
                        let di = (cx as usize) * 4;
                        if fast_normal && src[3] == 255 {
                            row[di..di + 4].copy_from_slice(&src);
                            continue;
                        }
                        let dst = [row[di], row[di + 1], row[di + 2], row[di + 3]];
                        let d_a = dst[3] as f32 / 255.0;
                        let a = (src[3] as f32 / 255.0) * alpha_mul;
                        let d = [dst[0] as f32 / 255.0, dst[1] as f32 / 255.0, dst[2] as f32 / 255.0];
                        let s = [src[0] as f32 / 255.0, src[1] as f32 / 255.0, src[2] as f32 / 255.0];
                        let mut b = if d_a <= 0.0 {
                            s
                        } else {
                            blend_rgb(mode, d, s, cx as u32, cy as u32)
                        };
                        if let Some((adj, params, ca, cb)) = adjust_live {
                            let caf = [ca.r() as f32 / 255.0, ca.g() as f32 / 255.0, ca.b() as f32 / 255.0];
                            let cbf = [cb.r() as f32 / 255.0, cb.g() as f32 / 255.0, cb.b() as f32 / 255.0];
                            b = Self::apply_adjustment_pixel(b, adj, params, caf, cbf);
                        }
                        let out_a = a + d_a * (1.0 - a);
                        if out_a > 0.0 {
                            for i in 0..3 {
                                row[di + i] = ((b[i] * a + d[i] * d_a * (1.0 - a)) / out_a * 255.0)
                                    .round()
                                    .clamp(0.0, 255.0) as u8;
                            }
                            row[di + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
                        }
                    }
                });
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
        self.fix_layer_selection();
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
        for x in &mut self.selected_layers {
            if *x >= idx {
                *x += 1;
            }
        }
        self.active_layer = idx;
        self.fix_layer_selection();
        self.texture_dirty = true;
    }

    fn delete_layer(&mut self) {
        if self.layers.len() <= 1 {
            self.status = "Não dá para excluir a última camada.".to_string();
            return;
        }
        self.push_undo();
        let removed = self.active_layer;
        self.layers.remove(removed);
        self.selected_layers.retain(|&x| x != removed);
        for x in &mut self.selected_layers {
            if *x > removed {
                *x -= 1;
            }
        }
        self.active_layer = self.active_layer.min(self.layers.len() - 1);
        self.fix_layer_selection();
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
        for x in &mut self.selected_layers {
            if *x == i {
                *x = j;
            } else if *x == j {
                *x = i;
            }
        }
        self.active_layer = j;
        self.fix_layer_selection();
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
        for x in &mut self.selected_layers {
            if *x == from {
                *x = to;
            } else if from < to && *x > from && *x <= to {
                *x -= 1;
            } else if to < from && *x >= to && *x < from {
                *x += 1;
            }
        }
        self.active_layer = to;
        self.fix_layer_selection();
        self.texture_dirty = true;
        self.status = format!("Camada movida para a posição {}.", to + 1);
    }

    fn merge_down(&mut self) {
        if self.active_layer == 0 {
            self.status = "Não há camada abaixo para mesclar.".to_string();
            return;
        }
        self.push_undo();
        let removed = self.active_layer;
        let top = self.layers.remove(removed);
        self.selected_layers.retain(|&x| x != removed);
        for x in &mut self.selected_layers {
            if *x > removed {
                *x -= 1;
            }
        }
        self.active_layer -= 1;
        self.fix_layer_selection();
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
            text: None,
        }];
        self.active_layer = 0;
        self.fix_layer_selection();
        self.texture_dirty = true;
        self.status = "Imagem achatada em uma camada só.".to_string();
    }

    fn new_canvas(&mut self, w: u32, h: u32) {
        self.push_undo();
        self.transparent_bg = self.new_transparent;
        let bg = if self.new_transparent {
            None
        } else {
            Some(rgba(self.new_bg))
        };
        self.layers = vec![Layer::new("Fundo", w, h, bg)];
        self.active_layer = 0;
        self.canvas = RgbaImage::new(w, h);
        self.file_path = None;
        self.dirty = false;
        self.selection = None;
        self.selection_img = None;
        self.texture_dirty = true;
        self.status = if self.transparent_bg {
            format!("Novo desenho {}x{} com fundo transparente.", w, h)
        } else {
            format!("Novo desenho {}x{}.", w, h)
        };
    }

    fn clear(&mut self) {
        self.push_undo();
        let idx = self.active_layer;
        let fill = if idx == 0 && !self.transparent_bg {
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
            text: None,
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
            text: None,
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

    /// Limiar do snap em pixels do canvas (8 px de tela, como no Photoshop).
    fn snap_threshold(&self) -> i32 {
        snap_threshold_canvas(self.zoom)
    }

    /// Recalcula os candidatos de snap: bordas/centros do canvas e das
    /// outras camadas visíveis (a ativa fica de fora).
    fn refresh_snap_candidates(&mut self) {
        let (cw, ch) = (self.canvas.width() as i32, self.canvas.height() as i32);
        let (xs, ys) = collect_candidates(cw, ch, &self.layers, self.active_layer);
        self.snap_candidates_x = xs;
        self.snap_candidates_y = ys;
    }

    /// Camadas alvo do painel Alinhamento (v12): as selecionadas
    /// (Ctrl+clique no painel), quando há mais de uma; senão, só a
    /// camada ativa.
    fn align_targets(&self) -> Vec<usize> {
        let mut targets: Vec<usize> = self
            .selected_layers
            .iter()
            .copied()
            .filter(|&i| i < self.layers.len())
            .collect();
        if targets.len() <= 1 {
            targets = vec![self.active_layer.min(self.layers.len().saturating_sub(1))];
        }
        targets.sort_unstable();
        targets.dedup();
        targets
    }

    /// Alinha as camadas alvo com a borda pedida do alvo (tela ou seleção).
    fn align_layers(&mut self, edge: AlignEdge, target: AlignTarget) {
        if self.layers.is_empty() {
            return;
        }
        let targets = self.align_targets();
        let target_rect = match target {
            AlignTarget::Canvas => (0, 0, self.canvas.width() as i32 - 1, self.canvas.height() as i32 - 1),
            AlignTarget::Selection => match self.selection {
                Some(s) => s,
                None => {
                    self.status = "Sem seleção — alinhe à Tela ou faça uma seleção.".to_string();
                    return;
                }
            },
        };
        let mut bboxes = Vec::new();
        for &i in &targets {
            match layer_content_bbox(&self.layers[i]) {
                Some(b) => bboxes.push(b),
                None => {
                    self.status = "Uma das camadas está vazia — não dá p/ alinhar.".to_string();
                    return;
                }
            }
        }
        let deltas = align_deltas(&bboxes, target_rect, edge);
        let skipped = self.apply_layer_deltas(&targets, &deltas);
        self.status = format!(
            "Alinhado: {} ({}).{}",
            edge.name(),
            target.name(),
            if skipped > 0 {
                format!(" {} camada(s) trancada(s) não foram movidas.", skipped)
            } else {
                String::new()
            }
        );
    }

    /// Distribui as camadas alvo com espaçamento igual no eixo.
    fn distribute_layers(&mut self, horizontal: bool) {
        if self.layers.is_empty() {
            return;
        }
        let targets = self.align_targets();
        if targets.len() < 3 {
            self.status = "Selecione 3 ou mais camadas p/ distribuir (Ctrl+clique).".to_string();
            return;
        }
        let mut bboxes = Vec::new();
        for &i in &targets {
            match layer_content_bbox(&self.layers[i]) {
                Some(b) => bboxes.push(b),
                None => {
                    self.status = "Uma das camadas está vazia — não dá p/ distribuir.".to_string();
                    return;
                }
            }
        }
        let deltas = distribute_deltas(&bboxes, horizontal);
        let skipped = self.apply_layer_deltas(&targets, &deltas);
        self.status = format!(
            "Distribuído: espaçamento igual {}.{}",
            if horizontal { "horizontal" } else { "vertical" },
            if skipped > 0 {
                format!(" {} camada(s) trancada(s) não foram movidas.", skipped)
            } else {
                String::new()
            }
        );
    }

    /// Aplica os deslocamentos às camadas (pulando as trancadas).
    /// Devolve quantas camadas trancadas foram puladas.
    fn apply_layer_deltas(&mut self, targets: &[usize], deltas: &[(i32, i32)]) -> usize {
        if targets.iter().zip(deltas.iter()).all(|(_, d)| *d == (0, 0)) {
            return 0;
        }
        self.push_undo();
        let (cw, ch) = (self.canvas.width() as i32, self.canvas.height() as i32);
        let mut skipped = 0;
        for (&idx, &(dx, dy)) in targets.iter().zip(deltas.iter()) {
            if self.layers[idx].locked {
                skipped += 1;
                continue;
            }
            self.layers[idx].offset.0 += dx;
            self.layers[idx].offset.1 += dy;
            Self::grow_layer_to_cover(&mut self.layers[idx], cw, ch);
        }
        self.texture_dirty = true;
        skipped
    }

    /// Mantém a seleção de camadas válida depois de excluir, duplicar,
    /// reordenar ou achatar: tira índices fora do range e garante que
    /// a camada ativa está selecionada.
    fn fix_layer_selection(&mut self) {
        self.selected_layers.retain(|&i| i < self.layers.len());
        if !self.layers.is_empty() && !self.selected_layers.contains(&self.active_layer) {
            self.selected_layers.push(self.active_layer);
        }
        self.selected_layers.sort_unstable();
        self.selected_layers.dedup();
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
    /// /usr/share/fonts, ~/.fonts e ~/.local/share/fonts), na primeira
    /// vez que o texto é usado. A lista traz o nome real da família
    /// (tabela `name` do arquivo) e o estilo, até 200 fontes — só nome
    /// + caminho, os bytes são lidos na hora de renderizar (v12: sem
    /// o limite de 40 da v8/v11, que cortava a lista no Windows).
    fn load_system_fonts(&mut self) {
        if self.fonts_loaded {
            return;
        }
        self.fonts_loaded = true;
        self.fonts = scan_system_fonts();
    }

    /// Renderiza o texto numa imagem com a fonte escolhida: fonte do
    /// sistema (ab_glyph) ou a fonte pixel 3x5 embutida.
    fn render_text_image_font(&self, text: &str, scale: i32, color: Rgba<u8>) -> RgbaImage {
        self.render_text_line(text, scale, color, &self.text_font)
    }

    /// Uma linha de texto com uma fonte explícita (p/ camadas de texto,
    /// que guardam a fonte nos próprios dados, não na fonte atual do
    /// diálogo). Os bytes da fonte são lidos do caminho na hora.
    fn render_text_line(&self, text: &str, scale: i32, color: Rgba<u8>, font_name: &str) -> RgbaImage {
        if font_name == "Pixel (3×5)" {
            return self.render_text_image(text, scale, color);
        }
        let Some(bytes) = self
            .fonts
            .iter()
            .find(|f| f.name == font_name)
            .and_then(|f| std::fs::read(&f.path).ok())
        else {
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

    /// Renderiza um texto de várias linhas num bloco, com alinhamento
    /// (v12): Esquerda/Centro/Direita alinham cada linha dentro da
    /// largura da linha mais larga; Justificado distribui o espaço
    /// extra entre as palavras de cada linha (menos a última).
    fn render_text_block(&self, text: &str, scale: i32, color: Rgba<u8>, align: TextAlign, font: &str) -> RgbaImage {
        let mut lines: Vec<&str> = text.lines().collect();
        if lines.is_empty() {
            lines.push("");
        }
        let rendered: Vec<RgbaImage> = lines.iter().map(|l| self.render_text_line(l, scale, color, font)).collect();
        let block_w = rendered.iter().map(|i| i.width()).max().unwrap_or(1);
        let gap = scale.max(1) as u32;
        let block_h: u32 = rendered.iter().map(|i| i.height()).sum::<u32>() + gap * (rendered.len().saturating_sub(1) as u32);
        let mut out = RgbaImage::new(block_w.max(1), block_h.max(1));
        let mut y = 0u32;
        let n = rendered.len();
        for (idx, line_img) in rendered.iter().enumerate() {
            let line = lines[idx];
            let lw = line_img.width();
            if align == TextAlign::Justify && idx + 1 < n && line.contains(' ') && lw < block_w {
                let words: Vec<&str> = line.split(' ').filter(|w| !w.is_empty()).collect();
                if words.len() > 1 {
                    let word_imgs: Vec<RgbaImage> = words.iter().map(|w| self.render_text_line(w, scale, color, font)).collect();
                    let words_w: u32 = word_imgs.iter().map(|i| i.width()).sum();
                    let extra = block_w.saturating_sub(words_w) as i32;
                    let gaps = (words.len() - 1) as i32;
                    let base = extra / gaps;
                    let rem = extra % gaps;
                    let mut x = 0i32;
                    for (wi, wimg) in word_imgs.iter().enumerate() {
                        Self::blit_rgba(&mut out, wimg, x, y as i32);
                        x += wimg.width() as i32;
                        if wi + 1 < word_imgs.len() {
                            x += base + if (wi as i32) < rem { 1 } else { 0 };
                        }
                    }
                } else {
                    Self::blit_rgba(&mut out, line_img, 0, y as i32);
                }
            } else {
                let xoff = ((block_w - lw) as f32 * align.factor()) as i32;
                Self::blit_rgba(&mut out, line_img, xoff, y as i32);
            }
            y += line_img.height() + gap;
        }
        out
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

    /// Renderiza o texto com o estilo (modo) aplicado e devolve só a
    /// imagem do texto (fundo transparente). Usado pelo `draw_text_mode`
    /// (texto direto na camada ativa) e pelas camadas de texto editáveis
    /// (v12), que redesenham a imagem a partir dos dados.
    fn render_text_block_image(&mut self, text: &str, scale: i32, color: Rgba<u8>, mode: TextMode, align: TextAlign, font: &str) -> RgbaImage {
        let fg = color;
        match mode {
            TextMode::Normal | TextMode::Pixel => {
                self.render_text_block(text, scale, fg, align, font)
            }
            TextMode::Glitch => {
                let red = self.render_text_block(text, scale, Rgba([255, 0, 60, 255]), align, font);
                let cyan = self.render_text_block(text, scale, Rgba([53, 221, 235, 255]), align, font);
                let main = self.render_text_block(text, scale, fg, align, font);
                let mut img = RgbaImage::new(main.width() + 4, main.height());
                Self::blit_rgba(&mut img, &red, 0, 0);
                Self::blit_rgba(&mut img, &cyan, 4, 0);
                Self::blit_rgba(&mut img, &main, 2, 0);
                img
            }
            TextMode::Liquid => {
                let tmp = self.render_text_block(text, scale, fg, align, font);
                let mut img = RgbaImage::new(tmp.width(), tmp.height());
                for (px, py, pix) in tmp.enumerate_pixels() {
                    if pix[3] > 0 {
                        let oy = ((px as f32 * 0.2).sin() * 3.0) as i32;
                        let (tx, ty) = (px as i32, py as i32 + oy);
                        if tx >= 0 && ty >= 0 && (tx as u32) < img.width() && (ty as u32) < img.height() {
                            img.put_pixel(tx as u32, ty as u32, *pix);
                        }
                    }
                }
                img
            }
            TextMode::Outline => {
                let tmp = self.render_text_block(text, scale, fg, align, font);
                let mut img = RgbaImage::new(tmp.width(), tmp.height());
                for (px, py, pix) in tmp.enumerate_pixels() {
                    if pix[3] > 0 {
                        let edge = [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().any(|(dx, dy)| {
                            let (nx, ny) = (px as i32 + dx, py as i32 + dy);
                            nx < 0 || ny < 0 || nx >= tmp.width() as i32 || ny >= tmp.height() as i32
                                || tmp.get_pixel(nx as u32, ny as u32)[3] == 0
                        });
                        if edge {
                            img.put_pixel(px, py, *pix);
                        }
                    }
                }
                img
            }
            TextMode::Noise => {
                let tmp = self.render_text_block(text, scale, fg, align, font);
                let mut img = RgbaImage::new(tmp.width(), tmp.height());
                for (px, py, pix) in tmp.enumerate_pixels() {
                    if pix[3] > 0 {
                        let c = Rgba([
                            (self.next_rand() % 256) as u8,
                            (self.next_rand() % 256) as u8,
                            (self.next_rand() % 256) as u8,
                            255,
                        ]);
                        img.put_pixel(px, py, c);
                    }
                }
                img
            }
            TextMode::Displace => {
                let tmp = self.render_text_block(text, scale, fg, align, font);
                let mut img = RgbaImage::new(tmp.width(), tmp.height());
                for (px, py, pix) in tmp.enumerate_pixels() {
                    if pix[3] > 0 {
                        let jx = (self.next_rand() % 5) as i32 - 2;
                        let (tx, ty) = (px as i32 + jx, py as i32);
                        if tx >= 0 && ty >= 0 && (tx as u32) < img.width() && (ty as u32) < img.height() {
                            img.put_pixel(tx as u32, ty as u32, *pix);
                        }
                    }
                }
                img
            }
            TextMode::Vertical => {
                // Vertical ignora o alinhamento (um glifo por linha).
                let mut imgs: Vec<RgbaImage> = vec![];
                let mut w = 0u32;
                let mut h = 0u32;
                for ch in text.chars() {
                    let ch_img = self.render_text_line(&ch.to_string(), scale, fg, font);
                    w = w.max(ch_img.width());
                    h += ch_img.height() + scale as u32;
                    imgs.push(ch_img);
                }
                let mut img = RgbaImage::new(w.max(1), h.max(1));
                let mut cy = 0i32;
                for ch_img in &imgs {
                    Self::blit_rgba(&mut img, ch_img, 0, cy);
                    cy += ch_img.height() as i32 + scale;
                }
                img
            }
            TextMode::Broken => {
                let tmp = self.render_text_block(text, scale, fg, align, font);
                let mut img = RgbaImage::new(tmp.width(), tmp.height());
                Self::blit_rgba(&mut img, &tmp, 0, 0);
                let (tw, th) = (tmp.width() as i32, tmp.height() as i32);
                for _ in 0..(tw * 2) {
                    let bx = (self.next_rand() % (tw as u64 + 1)) as i32;
                    let by = (self.next_rand() % (th as u64 + 1)) as i32;
                    for dy in 0..3 {
                        for dx in 0..3 {
                            if Self::img_in_bounds(&img, bx + dx, by + dy) {
                                img.put_pixel((bx + dx) as u32, (by + dy) as u32, Rgba([0, 0, 0, 0]));
                            }
                        }
                    }
                }
                img
            }
            TextMode::Distressed => {
                let tmp = self.render_text_block(text, scale, fg, align, font);
                let mut img = RgbaImage::new(tmp.width(), tmp.height());
                Self::blit_rgba(&mut img, &tmp, 0, 0);
                let (tw, th) = (tmp.width() as i32, tmp.height() as i32);
                for _ in 0..(tw * 2) {
                    let bx = (self.next_rand() % (tw as u64 + 1)) as i32;
                    let by = (self.next_rand() % (th as u64 + 1)) as i32;
                    if Self::img_in_bounds(&img, bx, by) {
                        img.put_pixel(bx as u32, by as u32, Rgba([0, 0, 0, 0]));
                    }
                }
                img
            }
        }
    }

    fn draw_text_mode(&mut self, x: i32, y: i32, text: &str, scale: i32, mode: TextMode) {
        let fg = rgba(self.fg);
        let font = self.text_font.clone();
        let align = self.text_align;
        let tmp = self.render_text_block_image(text, scale, fg, mode, align, &font);
        let (x, y) = self.layer_coords(x, y);
        let mut img = self.active_clone();
        Self::blit_rgba(&mut img, &tmp, x, y);
        self.set_active(img);
        self.texture_dirty = true;
        self.status = format!("Texto aplicado ({}).", mode.name());
    }

    /// Aplica (ou reaplica) os dados de uma camada de texto viva (v12):
    /// limpa a imagem da camada e redesenha o texto a partir dos dados
    /// (texto + fonte + tamanho + cor + estilo + alinhamento), na
    /// posição guardada. Editar o texto nunca perde qualidade, porque
    /// o desenho parte dos dados, não dos pixels antigos.
    fn apply_text_layer(&mut self, idx: usize, data: &TextData) {
        if idx >= self.layers.len() {
            return;
        }
        let (w, h) = (self.layers[idx].image.width(), self.layers[idx].image.height());
        let mut img = RgbaImage::new(w, h);
        let tmp = self.render_text_block_image(&data.text, data.size, Rgba(data.color), data.mode, data.align, &data.font.clone());
        let (x, y) = self.layer_coords(data.pos.0, data.pos.1);
        Self::blit_rgba(&mut img, &tmp, x, y);
        self.layers[idx].image = img;
        self.layers[idx].text = Some(data.clone());
        self.texture_dirty = true;
    }

    /// Cria uma camada de texto nova com os dados e a deixa ativa.
    fn create_text_layer(&mut self, data: &TextData) {
        let (w, h) = (self.canvas.width(), self.canvas.height());
        let n = self.layers.iter().filter(|l| l.name.starts_with("Texto")).count() + 1;
        let name = if n <= 1 { "Texto".to_string() } else { format!("Texto {}", n) };
        self.layers.push(Layer::new(&name, w, h, None));
        let idx = self.layers.len() - 1;
        self.active_layer = idx;
        self.fix_layer_selection();
        self.apply_text_layer(idx, data);
        self.status = format!("Camada de texto criada: {} (duplo clique na camada p/ editar).", name);
    }

    /// Abre o diálogo de texto p/ editar a camada de texto ativa.
    /// Devolve false quando a camada ativa não é uma camada de texto.
    fn edit_active_text_layer(&mut self) -> bool {
        let Some(data) = self.layers.get(self.active_layer).and_then(|l| l.text.clone()) else {
            return false;
        };
        self.load_system_fonts();
        self.editing_text_layer = Some(self.active_layer);
        self.text_input = data.text;
        self.text_font = data.font;
        self.text_size = data.size;
        self.text_mode = data.mode;
        self.text_align = data.align;
        self.text_pos = data.pos;
        self.show_text_dialog = true;
        true
    }

    /// Rasteriza a camada de texto ativa (v12): a imagem fica como
    /// está, mas os dados do texto são descartados — a camada vira
    /// uma camada normal e não dá mais p/ editar o texto.
    fn rasterize_text_layer(&mut self) {
        let Some(layer) = self.layers.get_mut(self.active_layer) else {
            return;
        };
        if layer.text.is_none() {
            self.status = "A camada ativa não é uma camada de texto.".to_string();
            return;
        }
        self.push_undo();
        self.layers[self.active_layer].text = None;
        self.texture_dirty = true;
        self.status = "Camada de texto rasterizada (virou imagem fixa).".to_string();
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



    fn apply_dither(&mut self, mode: DitherMode, palette: DitherPalette, levels: i32) {
        let src = self.active_clone();
        let out = dither_image(&src, mode, palette, levels);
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
        // Guias inteligentes (v12): candidatos de snap p/ o arraste.
        self.refresh_snap_candidates();
        self.smart_guides.clear();
        // Camada de texto: transformar escala/distorce os pixels, e os
        // dados do texto (tamanho/posição originais) não acompanham —
        // ao confirmar, o texto é rasterizado (vira imagem fixa). Esc
        // cancela e mantém o texto editável.
        let is_text = self.layers.get(self.active_layer).map(|l| l.text.is_some()).unwrap_or(false);
        self.status = if is_text {
            "Transformação livre numa camada de TEXTO: ao confirmar (Enter), o texto será rasterizado. Esc cancela e mantém editável.".to_string()
        } else {
            "Transformação livre: arraste para mover, puxe os cantos para redimensionar, Shift mantém a proporção, Enter confirma, Esc cancela.".to_string()
        };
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
        self.smart_guides.clear();
        // Texto transformado vira imagem fixa: os dados do texto
        // (tamanho/posição originais) não representam mais os pixels
        // escalados — manter os dados faria a próxima edição destruir
        // a transformação. O aviso aparece ao iniciar (Ctrl+T).
        if self.layers.get(self.active_layer).map(|l| l.text.is_some()).unwrap_or(false) {
            self.layers[self.active_layer].text = None;
            self.status = "Transformação aplicada — o texto foi rasterizado (virou imagem fixa).".to_string();
        } else {
            self.status = "Transformação aplicada.".to_string();
        }
        self.texture_dirty = true;
    }

    fn cancel_transform(&mut self) {
        if let Some(snap) = self.transform_snapshot.take() {
            self.layers = snap;
        }
        self.transform_base = None;
        self.transform_active = false;
        self.transform_crop = None;
        self.transform_handle = None;
        self.smart_guides.clear();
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
                let (lw, _) = (l.image.width() as usize, l.image.height());
                let (x0, y0, x1, y1) = l
                    .image
                    .as_raw()
                    .par_chunks(lw * 4)
                    .enumerate()
                    .map(|(y, row)| {
                        let (mut x0, mut x1) = (i32::MAX, i32::MIN);
                        for (x, px) in row.chunks_exact(4).enumerate() {
                            if px[3] > 0 {
                                x0 = x0.min(x as i32);
                                x1 = x1.max(x as i32);
                            }
                        }
                        if x1 == i32::MIN {
                            (i32::MAX, i32::MAX, i32::MIN, i32::MIN)
                        } else {
                            (x0, y as i32, x1, y as i32)
                        }
                    })
                    .reduce(
                        || (i32::MAX, i32::MAX, i32::MIN, i32::MIN),
                        |a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)),
                    );
                if x1 == i32::MIN {
                    None
                } else {
                    Some((x0 + l.offset.0, y0 + l.offset.1, x1 + l.offset.0, y1 + l.offset.1))
                }
            })
        };
        // Durante arrasto, miniaturas esperam: só a tela atualiza
        // (é o que mantém o mover responsivo com muitas camadas).
        let dragging = ctx.input(|i| i.pointer.any_down());
        if !dragging {
            self.rebuild_layer_thumbs(ctx, &flat);
        }
        self.texture_dirty = false;
    }

    /// Reduz um RgbaImage p/ no máximo `max_side` px no lado maior
    /// (nearest), p/ a prévia ao vivo do Glitch Lab (v12).
    fn downscale_rgba(img: &RgbaImage, max_side: u32) -> RgbaImage {
        let (w, h) = (img.width().max(1), img.height().max(1));
        let scale = (max_side as f32 / w.max(h) as f32).min(1.0);
        let (tw, th) = (((w as f32 * scale) as u32).max(1), ((h as f32 * scale) as u32).max(1));
        let mut out = RgbaImage::new(tw, th);
        for y in 0..th {
            for x in 0..tw {
                let sx = ((x as f32 / scale) as u32).min(w - 1);
                let sy = ((y as f32 / scale) as u32).min(h - 1);
                out.put_pixel(x, y, *img.get_pixel(sx, sy));
            }
        }
        out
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
        // Projeto cybergrunge photo (.cgp; legado .cgr também abre)
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if ext == "cgp" || ext == "cgr" {
            match std::fs::read(path)
                .map_err(|e| e.to_string())
                .and_then(|b| Self::deserialize_project(&b))
            {
                Ok((layers, active, cw, ch)) => {
                    self.push_undo();
                    self.layers = layers;
                    self.active_layer = active.min(self.layers.len().saturating_sub(1));
                    self.fix_layer_selection();
                    self.canvas = RgbaImage::new(cw, ch);
                    self.sync_canvas();
                    self.texture_dirty = true;
                    self.dirty = false;
                    self.file_path = Some(path.to_path_buf());
                    self.status = format!("Projeto aberto: {}", path.display());
                }
                Err(e) => {
                    self.status = format!("Não consegui abrir o projeto {}: {}", path.display(), e)
                }
            }
            return;
        }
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
                // Se a imagem tem algum pixel transparente, o documento
                // passa a ter fundo transparente (v12) p/ o alfa
                // sobreviver ao salvar (PNG) e aparecer o xadrez.
                self.transparent_bg = rgba.pixels().any(|p| p[3] < 255);
                self.layers = vec![Layer {
                    name: "Fundo".to_string(),
                    image: rgba,
                    visible: true,
                    opacity: 1.0,
                    fill: 1.0,
                    blend: BlendMode::Normal,
                    offset: (0, 0),
                    locked: false,
                    text: None,
                }];
                self.active_layer = 0;
                self.selection = None;
                self.selection_img = None;
                self.file_path = Some(path.to_path_buf());
                self.texture_dirty = true;
                self.refresh_versions();
                // Backup mais novo que o arquivo? Oferece restaurar (v11).
                self.check_file_autosave(path);
                self.status = format!("Aberto: {}", path.display());
            }
            Err(e) => self.status = format!("Não consegui abrir {}: {}", path.display(), e),
        }
    }

    fn open_file(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Projeto cybergrunge photo (.cgp)", &["cgp", "cgr"])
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
            text: None,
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
                .add_filter("Projeto cybergrunge photo (.cgp)", &["cgp"])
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
            // JPG não tem alfa: achata com branco por baixo (v12). Os
            // outros formatos (PNG, WebP...) guardam o alfa do flatten.
            let is_jpeg = path
                .extension()
                .map(|e| {
                    let s = e.to_string_lossy().to_lowercase();
                    s == "jpg" || s == "jpeg"
                })
                .unwrap_or(false);
            let img = if is_jpeg && self.transparent_bg {
                Self::flatten_over_white(&self.canvas)
            } else {
                self.canvas.clone()
            };
            let is_project = path
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase() == "cgp")
                .unwrap_or(false);
            let save_result = if is_project {
                self.serialize_project()
                    .and_then(|bytes| std::fs::write(&path, bytes).map_err(|e| e.to_string()))
            } else {
                img.save(&path).map_err(|e| e.to_string())
            };
            match save_result {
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

    // ================= AUTOSAVE / RECUPERAÇÃO DE CRASH (v11) =================
    // Backup automático do projeto (.cgp, formato v2) a cada 5 minutos
    // e ao fechar, se houver alterações não salvas. O backup fica ao
    // lado do arquivo atual ("<nome>.autosave.cgp") ou, se o trabalho
    // ainda não foi salvo nenhuma vez, na pasta temporária. O arquivo
    // do usuário NUNCA é sobrescrito sem ele confirmar.
    const AUTOSAVE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(300);

    /// Caminho do backup para um arquivo (irmão dele) ou p/ o trabalho
    /// sem nome (pasta temporária).
    fn autosave_path_for(file: Option<&std::path::Path>) -> std::path::PathBuf {
        match file {
            Some(p) => {
                let stem = p
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "desenho".to_string());
                p.with_file_name(format!("{}.autosave.cgp", stem))
            }
            None => std::env::temp_dir().join("cybergrunge-autosave.cgp"),
        }
    }

    /// Grava o backup agora (só se houver alterações não salvas).
    fn do_autosave(&mut self) {
        if !self.dirty {
            return;
        }
        let path = Self::autosave_path_for(self.file_path.as_deref());
        match self.serialize_project() {
            Ok(bytes) => match std::fs::write(&path, bytes) {
                Ok(()) => {
                    self.autosave_path = Some(path);
                    self.last_autosave = std::time::Instant::now();
                    self.status = "Backup automático salvo.".to_string();
                }
                Err(e) => self.status = format!("Não consegui salvar o backup automático: {}", e),
            },
            Err(e) => self.status = format!("Não consegui gerar o backup automático: {}", e),
        }
    }

    /// Chamada a cada quadro: grava o backup quando passou o intervalo.
    fn maybe_autosave(&mut self) {
        if self.dirty && self.last_autosave.elapsed() >= Self::AUTOSAVE_INTERVAL {
            self.do_autosave();
        }
    }

    /// Ao abrir o app: se existe backup temporário de um trabalho sem
    /// nome (crash/fechamento sem salvar), oferece restaurar.
    fn check_startup_autosave(&mut self) {
        let path = Self::autosave_path_for(None);
        if path.is_file() {
            let info = match std::fs::metadata(&path) {
                Ok(m) => format!("{} ({} bytes)", path.display(), m.len()),
                Err(_) => format!("{}", path.display()),
            };
            self.autosave_prompt_path = Some(path);
            self.autosave_prompt_info = info;
            self.show_autosave_prompt = true;
        }
    }

    /// Ao abrir um arquivo: se o backup dele é mais novo que o arquivo,
    /// oferece restaurar (o trabalho pode ter fechado sem salvar).
    fn check_file_autosave(&mut self, path: &std::path::Path) {
        let backup = Self::autosave_path_for(Some(path));
        if !backup.is_file() {
            return;
        }
        let (Ok(bm), Ok(fm)) = (
            std::fs::metadata(&backup).and_then(|m| m.modified()),
            std::fs::metadata(path).and_then(|m| m.modified()),
        ) else {
            return;
        };
        if bm > fm {
            self.autosave_prompt_path = Some(backup);
            self.autosave_prompt_info = format!(
                "Backup automático de {} mais novo que o arquivo salvo.",
                path.display()
            );
            self.show_autosave_prompt = true;
        }
    }

    /// Restaura as camadas de um backup .cgp (sem tocar no arquivo do
    /// usuário: marca como alterado para ele salvar quando quiser).
    fn restore_autosave(&mut self, path: &std::path::Path) {
        match std::fs::read(path).map_err(|e| e.to_string()).and_then(|b| {
            Self::deserialize_project(&b)
        }) {
            Ok((layers, active, cw, ch)) => {
                self.push_undo();
                self.layers = layers;
                self.active_layer = active.min(self.layers.len().saturating_sub(1));
                self.fix_layer_selection();
                self.canvas = RgbaImage::new(cw, ch);
                self.sync_canvas();
                self.texture_dirty = true;
                self.dirty = true;
                self.status = "Backup automático restaurado — salve para confirmar.".to_string();
                let _ = std::fs::remove_file(path);
            }
            Err(e) => self.status = format!("Não consegui restaurar o backup: {}", e),
        }
        self.show_autosave_prompt = false;
        self.autosave_prompt_path = None;
    }

    /// Descarta o backup oferecido (apaga o arquivo).
    fn discard_autosave(&mut self) {
        if let Some(p) = self.autosave_prompt_path.take() {
            let _ = std::fs::remove_file(&p);
        }
        self.show_autosave_prompt = false;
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
            if fname.ends_with(".cgp") || fname.ends_with(".cgr") {
                continue;
            }
            let Some((number, timestamp)) = parse_version_filename(&fname) else {
                continue;
            };
            let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let project_path = {
                let pp = dir.join(format!("{}.cgp", stem));
                let legacy = dir.join(format!("{}.cgr", stem));
                if pp.is_file() {
                    Some(pp)
                } else if legacy.is_file() {
                    Some(legacy)
                } else {
                    None
                }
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
        let project_path = dir.join(format!("{}.cgp", stem));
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
                    self.fix_layer_selection();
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
        // Sem .cgp: volta como imagem única (sem camadas), sem trocar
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

    /// Formato .cgp v2 (v11, só p/ as versões): magic "CGR2" + versão do
    /// formato (u32) + tela + camadas, cada camada com um PNG embutido.
    /// Sem dependência nova.
    fn serialize_project(&self) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        out.extend_from_slice(CGR_MAGIC_V2);
        out.extend_from_slice(&CGR_FORMAT_VERSION.to_le_bytes());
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
        // Seção opcional "TEXT" (v12): dados das camadas de texto vivas,
        // p/ o texto continuar editável ao restaurar a versão. Fica no
        // fim do arquivo, então leitores antigos (v10/v11) ignoram o
        // resto sem quebrar.
        let text_layers: Vec<(usize, &TextData)> = self
            .layers
            .iter()
            .enumerate()
            .filter_map(|(i, l)| l.text.as_ref().map(|t| (i, t)))
            .collect();
        if !text_layers.is_empty() {
            out.extend_from_slice(b"TEXT");
            out.extend_from_slice(&(text_layers.len() as u32).to_le_bytes());
            for (idx, t) in text_layers {
                out.extend_from_slice(&(idx as u32).to_le_bytes());
                let tb = t.text.as_bytes();
                out.extend_from_slice(&(tb.len() as u32).to_le_bytes());
                out.extend_from_slice(tb);
                let fb = t.font.as_bytes();
                out.extend_from_slice(&(fb.len() as u32).to_le_bytes());
                out.extend_from_slice(fb);
                out.extend_from_slice(&t.size.to_le_bytes());
                out.push(t.mode.to_u8());
                out.extend_from_slice(&t.color);
                out.push(match t.align {
                    TextAlign::Left => 0,
                    TextAlign::Center => 1,
                    TextAlign::Right => 2,
                    TextAlign::Justify => 3,
                });
                out.extend_from_slice(&t.pos.0.to_le_bytes());
                out.extend_from_slice(&t.pos.1.to_le_bytes());
            }
        }
        Ok(out)
    }

    fn deserialize_project(bytes: &[u8]) -> Result<(Vec<Layer>, usize, u32, u32), String> {
        let mut cur = 0usize;
        let magic = rd_bytes(bytes, &mut cur, 4)?;
        if magic == CGR_MAGIC_V2 {
            // Formato v2: lê a versão do formato e recusa o que não conhece.
            let fmt = rd_u32(bytes, &mut cur)?;
            if fmt != CGR_FORMAT_VERSION {
                return Err(format!(
                    "arquivo .cgp de formato v{} (este app lê até v{})",
                    fmt, CGR_FORMAT_VERSION
                ));
            }
        } else if magic != CGR_MAGIC_V1 {
            return Err("arquivo .cgp inválido".into());
        }
        // A partir daqui o layout é o mesmo nas duas versões: o v1 não
        // tinha o campo de versão, o v2 já o consumiu acima.
        let cw = rd_u32(bytes, &mut cur)?;
        let ch = rd_u32(bytes, &mut cur)?;
        let active = rd_u32(bytes, &mut cur)? as usize;
        let count = rd_u32(bytes, &mut cur)?;
        if count > 512 {
            return Err("arquivo .cgp com camadas demais".into());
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
                text: None,
            });
        }
        // Seção "TEXT" (v12, opcional): restaura os dados das camadas
        // de texto vivas. Arquivos sem a seção (v10/v11) continuam
        // abrindo, com o texto como imagem fixa.
        if cur + 4 <= bytes.len() && &bytes[cur..cur + 4] == b"TEXT" {
            cur += 4;
            let count = rd_u32(bytes, &mut cur)?;
            if count > 512 {
                return Err("arquivo .cgp com textos demais".into());
            }
            for _ in 0..count {
                let idx = rd_u32(bytes, &mut cur)? as usize;
                let tlen = rd_u32(bytes, &mut cur)? as usize;
                let text = String::from_utf8_lossy(rd_bytes(bytes, &mut cur, tlen)?).to_string();
                let flen = rd_u32(bytes, &mut cur)? as usize;
                let font = String::from_utf8_lossy(rd_bytes(bytes, &mut cur, flen)?).to_string();
                let size = rd_i32(bytes, &mut cur)?;
                let mode = TextMode::from_u8(rd_bytes(bytes, &mut cur, 1)?[0]);
                let color = rd_bytes(bytes, &mut cur, 4)?;
                let color = [color[0], color[1], color[2], color[3]];
                let align = match rd_bytes(bytes, &mut cur, 1)?[0] {
                    1 => TextAlign::Center,
                    2 => TextAlign::Right,
                    3 => TextAlign::Justify,
                    _ => TextAlign::Left,
                };
                let px = rd_i32(bytes, &mut cur)?;
                let py = rd_i32(bytes, &mut cur)?;
                if let Some(layer) = layers.get_mut(idx) {
                    layer.text = Some(TextData { text, font, size, mode, color, align, pos: (px, py) });
                }
            }
        }
        if layers.is_empty() {
            return Err("arquivo .cgp sem camadas".into());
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

fn main() -> eframe::Result<()> {
    // Atualizador novo deixado pelo updater (.new): o updater não
    // consegue substituir o próprio .exe enquanto roda, então deixa o
    // novo como `.new` e o app principal troca na próxima abertura (v12).
    swap_pending_updater();
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1024.0, 720.0])
        .with_min_inner_size([640.0, 480.0])
        .with_title("Sem título - cybergrunge");
    // Ícone da janela/barra de tarefas (v12): a maior imagem PNG de
    // dentro do assets/icon.ico (embutido no .exe).
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "cybergrunge",
        options,
        Box::new(|_cc| Ok(Box::new(PaintApp::default()))),
    )
}

/// Troca o atualizador novo (`.new`, deixado pelo updater) pelo
/// atual, se houver um esperando (v12). Não falha se não houver.
fn swap_pending_updater() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(dir) = exe.parent() else {
        return;
    };
    for (new_name, old_name) in [
        ("cybergrunge-updater.exe.new", "cybergrunge-updater.exe"),
        ("cybergrunge-updater.new", "cybergrunge-updater"),
    ] {
        let new_path = dir.join(new_name);
        if new_path.is_file() {
            let _ = std::fs::rename(&new_path, dir.join(old_name));
        }
    }
}

/// Ícone do app (v12): as imagens dentro de um .ico são PNG (ou BMP);
/// aqui lemos a maior imagem PNG do `assets/icon.ico` (embutido com
/// include_bytes!) e devolvemos os pixels RGBA p/ o eframe usar na
/// janela/barra de tarefas. Devolve None se o .ico não tiver PNG.
fn ico_largest_png(ico: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if ico.len() < 6 {
        return None;
    }
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    // (largura, altura, offset, tamanho) da maior imagem PNG.
    let mut best: Option<(u32, u32, usize, usize)> = None;
    for i in 0..count {
        let e = 6 + i * 16;
        if e + 16 > ico.len() {
            break;
        }
        let w = if ico[e] == 0 { 256 } else { ico[e] as u32 };
        let h = if ico[e + 1] == 0 { 256 } else { ico[e + 1] as u32 };
        let size = u32::from_le_bytes(ico[e + 8..e + 12].try_into().ok()?) as usize;
        let off = u32::from_le_bytes(ico[e + 12..e + 16].try_into().ok()?) as usize;
        if off + size > ico.len() || size < 8 {
            continue;
        }
        // PNG: assinatura 89 50 4E 47.
        if ico[off..off + 4] != [0x89, 0x50, 0x4E, 0x47] {
            continue;
        }
        let area = w * h;
        if best.map(|(bw, bh, _, _)| area > bw * bh).unwrap_or(true) {
            best = Some((w, h, off, size));
        }
    }
    let (w, h, off, size) = best?;
    let img = image::load_from_memory_with_format(&ico[off..off + size], image::ImageFormat::Png).ok()?;
    let rgba = img.to_rgba8();
    if rgba.width() != w || rgba.height() != h {
        return None;
    }
    Some((w, h, rgba.into_raw()))
}

fn load_app_icon() -> Option<egui::IconData> {
    let (w, h, rgba) = ico_largest_png(include_bytes!("../assets/icon.ico"))?;
    Some(egui::IconData { rgba, width: w, height: h })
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
            let q = quantize_pixel([200.0, 30.0, 130.0], pal, 4);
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
    fn app_icon_decodes_largest_png() {
        // O assets/icon.ico tem 7 imagens PNG (16–256 px); a janela usa
        // a maior (256x256).
        let ico = include_bytes!("../assets/icon.ico");
        assert!(ico.len() > 1000);
        let (w, h, rgba) = ico_largest_png(ico).expect("o .ico tem que ter uma imagem PNG");
        assert_eq!((w, h), (256, 256));
        assert_eq!(rgba.len(), 256 * 256 * 4);
        assert!(rgba.chunks_exact(4).any(|p| p[3] > 0), "o ícone tem que ter pixels visíveis");
        assert!(load_app_icon().is_some());
        // Lixo não é .ico.
        assert!(ico_largest_png(b"nem .ico").is_none());
        assert!(ico_largest_png(&[]).is_none());
    }

    #[test]
    fn flatten_preserves_alpha_with_transparent_background() {
        // Fundo transparente (v12): o flatten preserva o alfa — o
        // fundo fica transparente de verdade e o pixel semi-transparente
        // mantém o alfa. Com fundo opaco (padrão), tudo vira opaco.
        let mut app = PaintApp::default();
        app.canvas = RgbaImage::new(4, 4);
        app.layers = vec![
            Layer::new("Fundo", 4, 4, None),
            Layer::new("Topo", 4, 4, None),
        ];
        app.active_layer = 1;
        app.layers[1].image.put_pixel(1, 1, Rgba([255, 0, 0, 128]));
        app.transparent_bg = true;
        let flat = app.flatten();
        assert_eq!(flat.get_pixel(0, 0)[3], 0, "fundo transparente fica transparente no flatten");
        assert_eq!(flat.get_pixel(1, 1)[3], 128);
        assert_eq!(flat.get_pixel(1, 1)[0], 255);
        app.transparent_bg = false;
        let flat2 = app.flatten();
        assert_eq!(*flat2.get_pixel(0, 0), Rgba([255, 255, 255, 255]));
        assert_eq!(flat2.get_pixel(1, 1)[3], 255);
        // Achatar p/ JPG: branco por baixo, tudo opaco.
        let jpg = PaintApp::flatten_over_white(&flat);
        assert_eq!(*jpg.get_pixel(0, 0), Rgba([255, 255, 255, 255]));
        assert_eq!(*jpg.get_pixel(1, 1), Rgba([255, 127, 127, 255]));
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
        assert_eq!(parse_remote_version("14\n"), Some((14, 0, 0)));
        assert_eq!(parse_remote_version("v14.1.0"), Some((14, 1, 0)));
        assert_eq!(parse_remote_version("  14.0.01 # correção\n"), Some((14, 0, 1)));
        assert!(parse_remote_version("14.0.03").unwrap() > parse_remote_version("14.0.01").unwrap());
        assert!(parse_remote_version("14.1.0").unwrap() > parse_remote_version("14.0.99").unwrap());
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
        assert!(app.versions[0].project_path.is_some(), "versão guarda o .cgp com camadas");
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

#[cfg(test)]
mod tests_v11 {
    use super::*;

    fn test_app_4x4() -> PaintApp {
        let mut app = PaintApp::default();
        // Gradiente 4x4 conhecido, para o dithering ter o que difundir.
        let mut img = RgbaImage::new(4, 4);
        for y in 0..4 {
            for x in 0..4 {
                let v = (x * 64 + y * 16) as u8;
                img.put_pixel(x, y, Rgba([v, 200u8.saturating_sub(v), 100, 255]));
            }
        }
        app.layers = vec![Layer {
            name: "Fundo".to_string(),
            image: img,
            visible: true,
            opacity: 1.0,
            fill: 1.0,
            blend: BlendMode::Normal,
            offset: (0, 0),
            locked: false,
            text: None,
        }];
        app.canvas = RgbaImage::new(4, 4);
        app.active_layer = 0;
        app
    }

    fn pixels_joined(app: &PaintApp) -> String {
        app.layers[0]
            .image
            .pixels()
            .map(|p| format!("{},{},{}", p[0], p[1], p[2]))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Golden test (v11): quantização de um pixel fixo em cada paleta.
    #[test]
    fn quantize_pixel_matches_golden() {
        let golden: [(DitherPalette, [f32; 3]); 14] = [
            (DitherPalette::Cores, [170.0, 0.0, 170.0]),
            (DitherPalette::Cinza, [85.0, 85.0, 85.0]),
            (DitherPalette::PretoBranco, [0.0, 0.0, 0.0]),
            (DitherPalette::PaletaXP, [163.0, 73.0, 164.0]),
            (DitherPalette::GameBoy, [151.0, 151.0, 151.0]),
            (DitherPalette::Cga, [170.0, 0.0, 170.0]),
            (DitherPalette::Pico8, [255.0, 0.0, 77.0]),
            (DitherPalette::Commodore64, [204.0, 68.0, 204.0]),
            (DitherPalette::ZxSpectrum, [215.0, 0.0, 215.0]),
            (DitherPalette::Sepia, [162.0, 122.0, 60.0]),
            (DitherPalette::Vaporwave, [255.0, 0.0, 110.0]),
            (DitherPalette::Matrix, [180.0, 255.0, 180.0]),
            (DitherPalette::Fire, [220.0, 80.0, 0.0]),
            (DitherPalette::Ansi, [170.0, 0.0, 170.0]),
        ];
        for (pal, want) in golden {
            let got = quantize_pixel([200.0, 30.0, 130.0], pal, 4);
            assert_eq!(got, want, "paleta {:?}", pal);
        }
    }

    /// Golden test (v11): cada modo de dithering aplicado numa imagem
    /// 4x4 fixa (paleta Cores, 4 níveis) tem que devolver estes pixels.
    #[test]
    fn dither_modes_match_golden() {
        let golden: [(DitherMode, &str); 15] = [
            (DitherMode::FloydSteinberg, "0,170,85 85,170,85 85,85,85 170,0,85 0,170,85 85,85,85 170,85,170 255,0,85 0,170,85 85,85,85 170,85,85 170,0,85 85,170,85 85,85,170 170,0,85 255,0,85"),
            (DitherMode::Atkinson, "0,170,85 85,170,85 85,85,85 170,0,85 0,170,85 85,85,85 170,85,85 255,0,85 0,170,85 85,85,85 170,85,85 255,0,85 85,170,85 85,85,85 170,0,85 255,0,85"),
            (DitherMode::Jarvis, "0,170,85 85,170,85 85,85,85 170,0,85 0,170,85 85,85,85 170,85,85 170,0,85 0,170,85 85,85,85 170,0,85 255,0,85 85,170,85 85,85,85 170,0,170 255,0,85"),
            (DitherMode::Stucki, "0,170,85 85,170,85 85,85,85 170,0,85 0,170,85 85,85,85 170,85,85 255,0,85 0,170,85 85,85,85 170,0,85 255,0,85 85,170,85 85,85,85 170,0,170 255,0,85"),
            (DitherMode::Burkes, "0,170,85 85,170,85 85,85,85 170,0,85 0,170,85 85,85,85 170,85,85 255,0,85 0,170,85 85,85,85 170,85,170 170,0,85 85,170,85 85,85,85 170,0,85 255,0,85"),
            (DitherMode::Sierra3, "0,170,85 85,170,85 85,85,85 170,0,85 0,170,85 85,85,85 170,85,85 255,0,85 0,170,85 85,85,85 170,0,85 255,0,85 85,170,85 85,85,85 170,0,170 255,0,85"),
            (DitherMode::Sierra2, "0,170,85 85,170,85 85,85,85 170,0,85 0,170,85 85,85,85 170,85,85 255,0,85 0,170,85 85,85,85 170,85,170 255,0,85 85,170,85 85,85,85 170,0,85 255,0,85"),
            (DitherMode::SierraLite, "0,170,85 85,170,85 85,85,85 170,0,85 0,170,85 85,85,85 170,85,170 255,0,85 0,170,85 85,85,85 170,85,85 170,0,85 85,170,85 85,85,170 170,0,85 255,0,85"),
            (DitherMode::Bayer2, "0,170,85 85,170,85 85,0,85 170,0,85 0,170,85 85,85,85 170,85,85 170,0,85 0,170,85 85,85,85 170,0,85 255,0,85 85,170,85 85,85,85 170,0,85 255,0,85"),
            (DitherMode::Bayer4, "0,170,85 85,170,85 85,85,85 170,0,85 0,170,85 85,85,85 170,85,85 170,0,85 0,170,85 85,85,85 170,0,85 255,0,85 85,170,170 85,85,85 170,85,85 255,0,85"),
            (DitherMode::Bayer8, "0,170,85 85,170,85 85,85,85 170,0,85 0,170,85 85,85,85 170,85,85 170,0,85 0,170,85 85,85,85 170,0,85 255,0,85 85,170,170 85,85,85 170,85,85 255,0,85"),
            (DitherMode::Bayer16, "0,170,85 85,170,85 85,85,85 170,0,85 0,170,85 85,85,85 170,85,85 170,0,85 0,170,85 85,85,85 170,0,85 255,0,85 85,170,170 85,85,85 170,85,85 255,0,85"),
            (DitherMode::Clustered, "0,255,170 85,170,85 170,85,85 170,0,85 0,170,85 85,170,85 170,85,85 170,0,85 85,170,85 85,85,85 170,0,85 170,0,85 85,170,85 85,85,85 170,0,85 255,0,85"),
            (DitherMode::RandomNoise, "0,170,85 85,170,85 170,85,170 170,0,85 0,170,85 85,170,85 85,0,85 170,0,85 85,170,170 85,170,85 170,85,170 255,0,85 85,170,85 85,85,85 170,0,85 255,0,85"),
            (DitherMode::Threshold, "0,170,85 85,170,85 170,85,85 170,0,85 0,170,85 85,85,85 170,85,85 170,0,85 0,170,85 85,85,85 170,0,85 255,0,85 85,170,85 85,85,85 170,0,85 255,0,85"),
        ];
        for (mode, want) in golden {
            let mut app = test_app_4x4();
            app.apply_dither(mode, DitherPalette::Cores, 4);
            assert_eq!(pixels_joined(&app), want, "modo {:?}", mode);
        }
    }

    /// Undo com limite (v11): 35 estados empilhados -> ficam 30.
    #[test]
    fn undo_history_is_capped_at_30() {
        let mut app = PaintApp::default();
        for _ in 0..35 {
            app.push_undo();
        }
        assert_eq!(app.undo.len(), MAX_UNDO);
        assert_eq!(MAX_UNDO, 30);
        // O redo também respeita o limite.
        for _ in 0..35 {
            app.undo();
        }
        assert_eq!(app.undo.len(), 0);
        for _ in 0..35 {
            app.redo();
        }
        assert_eq!(app.undo.len(), MAX_UNDO);
    }

    /// Formato .cgp v2 (v11): roundtrip guarda camadas, arquivo v10
    /// ("CGR1", sem versão) continua abrindo e versão desconhecida erra.
    #[test]
    fn cgp_v2_roundtrip_and_legacy_v1_load() {
        let mut app = PaintApp::default();
        app.layers[0].image.put_pixel(0, 0, Rgba([9, 8, 7, 255]));
        let bytes = app.serialize_project().unwrap();
        assert_eq!(&bytes[..4], b"CGR2");
        assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()), CGR_FORMAT_VERSION);
        let (layers, active, cw, ch) = PaintApp::deserialize_project(&bytes).unwrap();
        assert_eq!(layers.len(), 1);
        assert_eq!(layers[0].image.get_pixel(0, 0), &Rgba([9, 8, 7, 255]));
        assert_eq!((active, cw, ch), (0, 800, 600));

        // Arquivo legado v10: mesmo layout, mas magic CGR1 sem versão.
        let mut legacy = Vec::new();
        legacy.extend_from_slice(b"CGR1");
        legacy.extend_from_slice(&32u32.to_le_bytes());
        legacy.extend_from_slice(&32u32.to_le_bytes());
        legacy.extend_from_slice(&0u32.to_le_bytes());
        legacy.extend_from_slice(&1u32.to_le_bytes());
        let layer = Layer::new("Fundo", 32, 32, Some(Rgba([1, 2, 3, 255])));
        let name = layer.name.as_bytes();
        legacy.extend_from_slice(&(name.len() as u32).to_le_bytes());
        legacy.extend_from_slice(name);
        legacy.extend_from_slice(&0i32.to_le_bytes());
        legacy.extend_from_slice(&0i32.to_le_bytes());
        legacy.extend_from_slice(&1.0f32.to_le_bytes());
        legacy.extend_from_slice(&1.0f32.to_le_bytes());
        legacy.push(0u8);
        legacy.push(1u8);
        legacy.push(0u8);
        let png = png_bytes_of(&layer.image).unwrap();
        legacy.extend_from_slice(&(png.len() as u32).to_le_bytes());
        legacy.extend_from_slice(&png);
        let (layers, _, cw, ch) = PaintApp::deserialize_project(&legacy).unwrap();
        assert_eq!((layers.len(), cw, ch), (1, 32, 32));
        assert_eq!(layers[0].image.get_pixel(0, 0), &Rgba([1, 2, 3, 255]));

        // Versão de formato desconhecida -> erro, não pânico.
        let mut future = bytes.clone();
        future[4..8].copy_from_slice(&99u32.to_le_bytes());
        assert!(PaintApp::deserialize_project(&future).is_err());
    }

    /// Autosave (v11): grava o backup, restaurar traz os pixels de
    /// volta e apaga o backup; sem alterações não grava nada.
    #[test]
    fn autosave_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "cybergrunge-v11-autosave-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("capa.png");
        let mut app = PaintApp::default();
        app.file_path = Some(file.clone());
        app.layers[0].image.put_pixel(0, 0, Rgba([11, 22, 33, 255]));
        app.dirty = true;
        app.do_autosave();
        let backup = PaintApp::autosave_path_for(Some(&file));
        assert!(backup.is_file(), "backup não foi criado");
        // Muda tudo e restaura: volta o pixel do backup.
        app.layers[0].image.put_pixel(0, 0, Rgba([0, 0, 0, 255]));
        app.restore_autosave(&backup);
        assert_eq!(app.layers[0].image.get_pixel(0, 0), &Rgba([11, 22, 33, 255]));
        assert!(app.dirty, "restaurar marca como alterado");
        assert!(!backup.exists(), "backup é apagado após restaurar");
        // Sem alterações, não grava backup.
        let mut app2 = PaintApp::default();
        app2.file_path = Some(file.clone());
        app2.dirty = false;
        app2.do_autosave();
        assert!(!backup.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Histórico (v11): pular para um estado antigo e voltar ao atual.
    #[test]
    fn history_jump_moves_between_states() {
        let mut app = PaintApp::default();
        app.push_undo();
        app.layers[0].image.put_pixel(0, 0, Rgba([1, 0, 0, 255]));
        app.push_undo();
        app.layers[0].image.put_pixel(0, 0, Rgba([2, 0, 0, 255]));
        app.push_undo();
        app.layers[0].image.put_pixel(0, 0, Rgba([3, 0, 0, 255]));
        // undo = [orig, [1], [2]], atual = [3].
        app.jump_to_history(0);
        assert_eq!(app.layers[0].image.get_pixel(0, 0), &Rgba([255, 255, 255, 255]));
        app.jump_to_history(2);
        assert_eq!(app.layers[0].image.get_pixel(0, 0), &Rgba([2, 0, 0, 255]));
        app.jump_to_history(3);
        assert_eq!(app.layers[0].image.get_pixel(0, 0), &Rgba([3, 0, 0, 255]));
    }

    /// SHA-256 (v11): vetores conhecidos + parse do SHA256SUMS.
    #[test]
    fn sha256_known_vectors_and_sums_parse() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        let sums = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  cybergrunge-v11-windows.zip
                    aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  outro.txt
";
        assert_eq!(
            parse_sha256sums(sums).as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert!(parse_sha256sums("sem hash aqui
").is_none());
        // Verificação de arquivo: confere e não confere.
        let dir = std::env::temp_dir().join("cybergrunge-v11-sha");
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.bin");
        std::fs::write(&f, b"abc").unwrap();
        assert!(verify_file_sha256(&f, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad").unwrap());
        assert!(!verify_file_sha256(&f, "0000000000000000000000000000000000000000000000000000000000000000").unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
