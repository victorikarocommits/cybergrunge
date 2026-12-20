// Interface: `impl eframe::App for PaintApp` — menus, painéis,
// barra de opções, tela e todas as janelas/diálogos.

use crate::*;
use crate::shortcuts::{key_name, Binding, ShortcutAction, ShortcutMap};
use crate::smart_guides::{snap_rect, SnapEdge};
use crate::themes::Theme;
use eframe::egui::{self, Color32};
use image::{Rgba, RgbaImage};

impl eframe::App for PaintApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Prévia de sobreposição: zerada a cada quadro; o painel de
        // camadas a preenche de novo se o mouse estiver sobre um modo.
        let old_preview = std::mem::take(&mut self.blend_preview);
        // Atualização automática (v10): na 1ª abertura, verifica se o
        // main.rs local mudou e se saiu versão nova no GitHub.
        self.start_update_check();
        self.poll_update_check();
        // Backup automático (v11): grava de 5 em 5 min se houver mudanças.
        self.maybe_autosave();
        // --- Tema (v11): o visual vem do tema escolhido (Exibir > Tema).
        // O padrão é o Photoshop Clássico, que reproduz exatamente o
        // visual da v10 (cinza #252525/#303030, roxo #8B35C8).
        ctx.set_visuals(self.config.theme.visuals());
        ctx.set_pixels_per_point(1.0);
        // Scrollbars finas, industriais
        let mut style = (*ctx.style()).clone();
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.scroll.bar_inner_margin = 1.0;
        style.spacing.scroll.bar_outer_margin = 1.0;
        ctx.set_style(style);

        // --- Ctrl + scroll do mouse = zoom ---
        // O egui desvia o scroll com Ctrl para `zoom_delta()` (não vai para
        // smooth_scroll_delta, por isso a versão anterior não fazia nada).
        let zoom_factor = ctx.input(|i| i.zoom_delta());
        if (zoom_factor - 1.0).abs() > f32::EPSILON {
            self.zoom = (self.zoom * zoom_factor).clamp(0.25, 8.0);
            self.status = format!("Zoom: {:.0}%  (Ctrl+scroll para mudar)", self.zoom * 100.0);
        }

        // --- Arrastar arquivo de imagem para dentro da janela = colar como camada ---
        let dropped = ctx.input_mut(|i| std::mem::take(&mut i.raw.dropped_files));
        if !dropped.is_empty() {
            for file in dropped {
                if let Some(path) = &file.path {
                    let is_image = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|e| matches!(e.to_lowercase().as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "tga" | "qoi" | "pnm" | "pbm" | "pgm" | "ppm" | "dds"))
                        .unwrap_or(false);
                    if is_image {
                        self.paste_image_file(path);
                    } else {
                        self.status = format!("Arquivo arrastado não é imagem: {}", path.display());
                    }
                } else if let Some(bytes) = &file.bytes {
                    match image::load_from_memory(bytes) {
                        Ok(img) => self.paste_rgba(img.to_rgba8()),
                        Err(e) => self.status = format!("Não consegui ler a imagem arrastada: {}", e),
                    }
                }
            }
        }

        // --- Atalhos (v11: configuráveis em Editar > Atalhos de teclado) ---
        // Os atalhos padrão são os mesmos da v10; a troca fica salva em
        // cybergrunge-config.json e volta ao abrir o app.
        if self.config.shortcuts.pressed(ctx, ShortcutAction::Undo) {
            self.undo();
        }
        if self.config.shortcuts.pressed(ctx, ShortcutAction::Redo) {
            self.redo();
        }
        if self.config.shortcuts.pressed(ctx, ShortcutAction::Save) {
            self.save_file(false);
        }
        if self.config.shortcuts.pressed(ctx, ShortcutAction::New) {
            self.show_new_file = true;
            self.new_w = DEFAULT_W as i32;
            self.new_h = DEFAULT_H as i32;
        }
        if self.config.shortcuts.pressed(ctx, ShortcutAction::Open) {
            self.open_file();
        }
        if self.config.shortcuts.pressed(ctx, ShortcutAction::FreeTransform) {
            self.start_transform();
        }
        if self.config.shortcuts.pressed(ctx, ShortcutAction::Paste) {
            self.paste_from_clipboard();
        }
        if self.config.shortcuts.pressed(ctx, ShortcutAction::Copy) {
            self.copy_to_clipboard();
        }
        // Atalhos dos ajustes (Photoshop): Níveis, Curvas,
        // Matiz/saturação, Equilíbrio de cores, Inverter, Dessaturar.
        if self.config.shortcuts.pressed(ctx, ShortcutAction::Levels) {
            self.open_adjustment(Adjustment::Levels, [0.0, 1.0, 255.0, 0.0]);
        }
        if self.config.shortcuts.pressed(ctx, ShortcutAction::Curves) {
            self.open_adjustment(Adjustment::Curves, [1.0, 0.0, 0.0, 0.0]);
        }
        if self.config.shortcuts.pressed(ctx, ShortcutAction::HueSaturation) {
            self.open_adjustment(Adjustment::HueSaturation, [0.0, 0.0, 0.0, 0.0]);
        }
        if self.config.shortcuts.pressed(ctx, ShortcutAction::ColorBalance) {
            self.open_adjustment(Adjustment::ColorBalance, [0.0, 0.0, 0.0, 0.0]);
        }
        if self.config.shortcuts.pressed(ctx, ShortcutAction::Invert) {
            self.push_undo();
            self.apply_adjustment(Adjustment::Invert, [0.0; 4], self.adjust_color_a, self.adjust_color_b);
            self.status = "Cores invertidas.".to_string();
        }
        if self.config.shortcuts.pressed(ctx, ShortcutAction::Desaturate) {
            self.push_undo();
            self.apply_adjustment(Adjustment::Desaturate, [0.0; 4], self.adjust_color_a, self.adjust_color_b);
            self.status = "Dessaturado.".to_string();
        }
        // Guias inteligentes (v12): Ctrl+; liga/desliga guias e snap.
        if self.config.shortcuts.pressed(ctx, ShortcutAction::SmartGuides) {
            self.config.smart_guides = !self.config.smart_guides;
            self.config.save();
            self.status = if self.config.smart_guides {
                "Guias inteligentes ligadas (Ctrl+; desliga).".to_string()
            } else {
                "Guias inteligentes desligadas (Ctrl+; liga).".to_string()
            };
        }
        // --- Ctrl+C / Ctrl+V: o egui-winit ENGole esses atalhos ---
        // Ele transforma Ctrl+C em Event::Copy e Ctrl+V em Event::Paste e
        // NUNCA entrega o Event::Key — por isso o consume_key(Key::V)
        // nunca disparava, e só o menu Editar > Colar funcionava.
        // Com uma IMAGEM na área de transferência, nem o Event::Paste
        // chega (o egui só empurra Paste quando há TEXTO) — aí o Ctrl+V
        // não gera evento nenhum. No Windows, a gente lê o teclado
        // direto com GetAsyncKeyState para cobrir esse caso.
        let text_focused = ctx.memory(|m| m.focused()).is_some();
        let mut do_copy = false;
        let mut do_paste = false;
        ctx.input(|i| {
            for e in &i.events {
                match e {
                    egui::Event::Copy => do_copy = true,
                    egui::Event::Paste(_) => do_paste = true,
                    _ => {}
                }
            }
        });
        if do_copy && !text_focused {
            self.copy_to_clipboard();
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
                GetAsyncKeyState, VK_CONTROL, VK_V,
            };
            let keys_down = unsafe { GetAsyncKeyState(VK_CONTROL as i32) } < 0
                && unsafe { GetAsyncKeyState(VK_V as i32) } < 0;
            if !text_focused && (do_paste || (keys_down && !self.prev_paste_keys)) {
                self.paste_from_clipboard();
            }
            self.prev_paste_keys = keys_down;
        }
        #[cfg(not(windows))]
        {
            if do_paste && !text_focused {
                self.paste_from_clipboard();
            }
        }
        if self.transform_active {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
                self.commit_transform();
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.cancel_transform();
            }
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.pen_points.clear();
            // Laço Poligonal: Esc fecha o polígono e vira seleção
            if self.poly_points.len() >= 3 {
                let path = std::mem::take(&mut self.poly_points);
                self.finish_polygon_selection(&path);
            } else {
                self.poly_points.clear();
            }
        }
        // Enter fecha o Laço Poligonal (fora da transformação livre)
        if !self.transform_active && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
            if self.poly_points.len() >= 3 {
                let path = std::mem::take(&mut self.poly_points);
                self.finish_polygon_selection(&path);
            }
        }
        // Delete exclui a camada ativa (como o botão 🗑 do painel)
        if !text_focused
            && !self.transform_active
            && !self.show_text_dialog
            && !self.show_gradient_editor
            && !self.show_new_file
            && !self.show_resize
            && self.config.shortcuts.pressed(ctx, ShortcutAction::DeleteLayer)
        {
            self.delete_layer();
        }

        let (cw, ch) = (self.canvas.width(), self.canvas.height());

        // --- Barra de menus (Arquivo / Editar / Exibir / Imagem / Ajuda) ---
        egui::TopBottomPanel::top("menu")
            .frame(egui::Frame::new().fill(self.config.theme.menu_fill()))
            .show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("Arquivo", |ui| {
                    if ui.button("🗎  Novo...\t\tCtrl+N").clicked() {
                        self.show_new_file = true;
                        self.new_w = DEFAULT_W as i32;
                        self.new_h = DEFAULT_H as i32;
                        ui.close();
                    }
                    if ui.button("📂  Abrir...\t\tCtrl+O").clicked() {
                        self.open_file();
                        ui.close();
                    }
                    if ui.button("💾  Salvar\t\tCtrl+S").clicked() {
                        self.save_file(false);
                        ui.close();
                    }
                    if ui.button("💾  Salvar como...").clicked() {
                        self.save_file(true);
                        ui.close();
                    }
                    if ui.button("🕘  Versões do arquivo...").clicked() {
                        self.refresh_versions();
                        self.show_versions = true;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Sair").clicked() {
                        std::process::exit(0);
                    }
                });
                ui.menu_button("Editar", |ui| {
                    let can_undo = !self.undo.is_empty();
                    let can_redo = !self.redo.is_empty();
                    if ui.add_enabled(can_undo, egui::Button::new("↩  Desfazer\tCtrl+Z")).clicked() {
                        self.undo();
                        ui.close();
                    }
                    if ui.add_enabled(can_redo, egui::Button::new("↪  Refazer\tCtrl+Y")).clicked() {
                        self.redo();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("📋  Copiar imagem\tCtrl+C").clicked() {
                        self.copy_to_clipboard();
                        ui.close();
                    }
                    if ui.button("📌  Colar imagem (Pinterest / navegador)\tCtrl+V").clicked() {
                        self.paste_from_clipboard();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("🧹  Limpar desenho").clicked() {
                        self.clear();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("⌨  Atalhos de teclado...").clicked() {
                        self.show_shortcuts_dialog = true;
                        ui.close();
                    }
                });
                ui.menu_button("Exibir", |ui| {
                    if ui.button("🔍  Zoom +").clicked() {
                        self.zoom = (self.zoom * 1.25).min(8.0);
                        ui.close();
                    }
                    if ui.button("🔍  Zoom −").clicked() {
                        self.zoom = (self.zoom / 1.25).max(0.25);
                        ui.close();
                    }
                    if ui.button("🔍  Zoom 100%").clicked() {
                        self.zoom = 1.0;
                        ui.close();
                    }
                    ui.separator();
                    // Guias inteligentes (v12): snap ao centro/bordas do
                    // canvas e das outras camadas enquanto arrasta.
                    if ui
                        .checkbox(
                            &mut self.config.smart_guides,
                            format!(
                                "Guias inteligentes  {}",
                                self.config.shortcuts.get(ShortcutAction::SmartGuides).display()
                            ),
                        )
                        .on_hover_text("Mostra linhas-guia e trava (snap) a camada ao centro e às bordas do canvas e das outras camadas.")
                        .changed()
                    {
                        self.config.save();
                        self.status = if self.config.smart_guides {
                            "Guias inteligentes ligadas.".to_string()
                        } else {
                            "Guias inteligentes desligadas.".to_string()
                        };
                    }
                    ui.separator();
                    ui.menu_button("🎨  Tema", |ui| {
                        for t in Theme::all() {
                            let label = if self.config.theme == t {
                                format!("● {}", t.name())
                            } else {
                                t.name().to_string()
                            };
                            if ui.button(label).clicked() {
                                self.config.theme = t;
                                self.config.save();
                                self.status = format!("Tema: {}.", t.name());
                                ui.close();
                            }
                        }
                    });
                });
                ui.menu_button("Janela", |ui| {
                    if ui.checkbox(&mut self.config.show_toolbar, "Barra de ferramentas").changed() {
                        self.config.save();
                    }
                    if ui.checkbox(&mut self.config.show_options_bar, "Barra de opções").changed() {
                        self.config.save();
                    }
                    if ui.checkbox(&mut self.config.show_layers_panel, "Painel de camadas").changed() {
                        self.config.save();
                    }
                    ui.separator();
                    if ui.checkbox(&mut self.config.toolbar_floating, "Barra de ferramentas flutuante").changed() {
                        self.config.save();
                    }
                    if ui.checkbox(&mut self.config.layers_floating, "Painel de camadas flutuante").changed() {
                        self.config.save();
                    }
                    if ui.checkbox(&mut self.config.align_panel_open, "Painel Alinhamento").changed() {
                        self.config.save();
                    }
                    ui.separator();
                    if ui.button("↺  Redefinir layout").clicked() {
                        self.config.reset_layout();
                        self.config.save();
                        self.status = "Layout redefinido para o padrão.".to_string();
                        ui.close();
                    }
                    if ui.button("⚡  Abrir Glitch Lab").clicked() {
                        self.show_glitch = true;
                        ui.close();
                    }
                });
                ui.menu_button("Imagem", |ui| {
                    if ui.button("↔  Redimensionar...").clicked() {
                        self.resize_w = cw as i32;
                        self.resize_h = ch as i32;
                        self.show_resize = true;
                        ui.close();
                    }
                    if ui.button("↔  Transformação livre\tCtrl+T").clicked() {
                        self.start_transform();
                        ui.close();
                    }
                    // Fundo transparente (v12): alterna entre transparente
                    // (xadrez na tela, alfa preservado no PNG) e sólido.
                    if ui
                        .button(if self.transparent_bg { "✓  Fundo transparente" } else { "Fundo transparente" })
                        .on_hover_text("Alterna o fundo da tela entre transparente e branco. Com fundo transparente, o PNG salvo mantém as áreas transparentes; o JPG achata com branco por baixo.")
                        .clicked()
                    {
                        self.toggle_transparent_bg();
                        ui.close();
                    }
                    if ui.button("🔄  Inverter horizontal").clicked() {
                        self.push_undo();
                        for layer in &mut self.layers {
                            image::imageops::flip_horizontal_in_place(&mut layer.image);
                        }
                        self.texture_dirty = true;
                        ui.close();
                    }
                    if ui.button("🔃  Inverter vertical").clicked() {
                        self.push_undo();
                        for layer in &mut self.layers {
                            image::imageops::flip_vertical_in_place(&mut layer.image);
                        }
                        self.texture_dirty = true;
                        ui.close();
                    }
                    ui.separator();
                    ui.label("Estética visual — camada ativa:");
                    if ui.button("Duotone (cor 2 → cor 1)").clicked() {
                        self.push_undo();
                        self.duotone();
                        self.texture_dirty = true;
                        ui.close();
                    }
                    if ui.button("Tritone").clicked() {
                        self.push_undo();
                        self.tritone();
                        self.texture_dirty = true;
                        ui.close();
                    }
                    if ui.button("Posterizar").clicked() {
                        self.push_undo();
                        self.posterize_active(4);
                        self.texture_dirty = true;
                        ui.close();
                    }
                    if ui.button("Limiar").clicked() {
                        self.push_undo();
                        self.threshold_effect(128);
                        self.texture_dirty = true;
                        ui.close();
                    }
                    if ui.button("Quantização de cores").clicked() {
                        self.push_undo();
                        self.color_quantize(4);
                        self.texture_dirty = true;
                        ui.close();
                    }
                    if ui.button("Mapa de degradê (cor 2 → cor 1)").clicked() {
                        self.push_undo();
                        self.gradient_map();
                        self.texture_dirty = true;
                        ui.close();
                    }
                    if ui.button("Misturador de canais...").clicked() {
                        self.open_adjustment(Adjustment::ChannelMixer, [0.0, 100.0, 0.0, 0.0]);
                        ui.close();
                    }
                    if ui.button("Inversão de cor").clicked() {
                        self.push_undo();
                        self.invert_active();
                        self.texture_dirty = true;
                        ui.close();
                    }
                    ui.menu_button("Canais RGB", |ui| {
                        if ui.button("Só vermelho").clicked() {
                            self.push_undo();
                            self.rgb_channels(0);
                            self.texture_dirty = true;
                            ui.close();
                        }
                        if ui.button("Só verde").clicked() {
                            self.push_undo();
                            self.rgb_channels(1);
                            self.texture_dirty = true;
                            ui.close();
                        }
                        if ui.button("Só azul").clicked() {
                            self.push_undo();
                            self.rgb_channels(2);
                            self.texture_dirty = true;
                            ui.close();
                        }
                    });
                    if ui.button("Redução de paleta (28 cores)").clicked() {
                        self.push_undo();
                        self.palette_reduction();
                        self.texture_dirty = true;
                        ui.close();
                    }
                    if ui.button("Dithering...").clicked() {
                        self.show_glitch = true;
                        ui.close();
                    }
                    if ui.button("Indexação de cor (Game Boy)").clicked() {
                        self.push_undo();
                        self.color_indexing();
                        self.texture_dirty = true;
                        ui.close();
                    }
                });
                ui.menu_button("Efeitos", |ui| {
                    if ui.button("⚡  Abrir Glitch Lab...").clicked() {
                        self.show_glitch = true;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("RGB Shift (aberração cromática)").clicked() {
                        self.push_undo();
                        let dx = self.glitch_rgb;
                        self.rgb_shift(dx);
                        ui.close();
                    }
                    if ui.button("Fatias / Tearing").clicked() {
                        self.push_undo();
                        let a = self.glitch_slices;
                        self.slice_glitch(a);
                        ui.close();
                    }
                    if ui.button("Ruído / Estática de TV").clicked() {
                        self.push_undo();
                        let a = self.glitch_noise;
                        self.add_noise(a);
                        ui.close();
                    }
                    if ui.button("Scanlines (linhas de TV)").clicked() {
                        self.push_undo();
                        self.scanlines_effect();
                        ui.close();
                    }
                    if ui.button("Onda").clicked() {
                        self.push_undo();
                        self.wave_effect(8);
                        ui.close();
                    }
                    if ui.button("Blocos corrompidos").clicked() {
                        self.push_undo();
                        let n = self.glitch_blocks;
                        self.block_glitch(n);
                        ui.close();
                    }
                    if ui.button("Pixel Sort").clicked() {
                        self.push_undo();
                        self.pixel_sort();
                        ui.close();
                    }
                    if ui.button("Inverter cores").clicked() {
                        self.push_undo();
                        self.invert_active();
                        ui.close();
                    }
                    if ui.button("Posterizar").clicked() {
                        self.push_undo();
                        self.posterize_active(4);
                        ui.close();
                    }
                    if ui.button("🎲  Glitch aleatório").clicked() {
                        self.push_undo();
                        self.random_glitch();
                        ui.close();
                    }
                    if ui.button("📼  VHS (tudo junto)").clicked() {
                        self.push_undo();
                        self.vhs_effect();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("🌀  Pixelar").clicked() {
                        self.push_undo();
                        self.pixelate(8);
                        ui.close();
                    }
                    if ui.button("🌀  Redemoinho").clicked() {
                        self.push_undo();
                        self.swirl(120.0);
                        ui.close();
                    }
                    if ui.button("🌀  Olho de peixe").clicked() {
                        self.push_undo();
                        self.fisheye(0.6);
                        ui.close();
                    }
                    if ui.button("🌀  Derreter").clicked() {
                        self.push_undo();
                        self.melt();
                        ui.close();
                    }
                    if ui.button("🤪  DATAMOSH").clicked() {
                        self.push_undo();
                        self.datamosh();
                        ui.close();
                    }
                    if ui.button("🤪  Ácido").clicked() {
                        self.push_undo();
                        self.acid_trip();
                        ui.close();
                    }
                    if ui.button("📰  Meio-tom").clicked() {
                        self.push_undo();
                        self.halftone(6);
                        ui.close();
                    }
                    if ui.button("🌈  Solarizar").clicked() {
                        self.push_undo();
                        self.solarize(128);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Dithering: Floyd–Steinberg").clicked() {
                        self.push_undo();
                        let (pal, lv) = (self.dither_palette, self.dither_levels);
                        self.apply_dither(DitherMode::FloydSteinberg, pal, lv);
                        ui.close();
                    }
                    if ui.button("Dithering: Bayer 4×4").clicked() {
                        self.push_undo();
                        let (pal, lv) = (self.dither_palette, self.dither_levels);
                        self.apply_dither(DitherMode::Bayer4, pal, lv);
                        ui.close();
                    }
                    if ui.button("Dithering: Preto e branco 1-bit").clicked() {
                        self.push_undo();
                        let lv = self.dither_levels;
                        self.apply_dither(DitherMode::FloydSteinberg, DitherPalette::PretoBranco, lv);
                        ui.close();
                    }
                });
                ui.menu_button("Ajustes", |ui| {
                    ui.label("Ajustes da camada ativa (com prévia ao vivo):");
                    ui.separator();
                    let items: [(Adjustment, [f32; 4], &str); 19] = [
                        (Adjustment::BrightnessContrast, [0.0, 0.0, 0.0, 0.0], "Brilho/contraste..."),
                        (Adjustment::Levels, [0.0, 1.0, 255.0, 0.0], "Níveis...\t\tCtrl+L"),
                        (Adjustment::Curves, [1.0, 0.0, 0.0, 0.0], "Curvas...\t\tCtrl+M"),
                        (Adjustment::Exposure, [0.0, 0.0, 0.0, 0.0], "Exposição..."),
                        (Adjustment::Vibrance, [50.0, 0.0, 0.0, 0.0], "Vibração..."),
                        (Adjustment::HueSaturation, [0.0, 0.0, 0.0, 0.0], "Matiz/saturação...\t\tCtrl+U"),
                        (Adjustment::ColorBalance, [0.0, 0.0, 0.0, 0.0], "Equilíbrio de cores...\t\tCtrl+B"),
                        (Adjustment::BlackWhite, [30.0, 59.0, 11.0, 0.0], "Preto e branco...\t\tCtrl+Alt+Shift+B"),
                        (Adjustment::PhotoFilter, [50.0, 0.0, 0.0, 0.0], "Filtro de fotos..."),
                        (Adjustment::ChannelMixer, [0.0, 100.0, 0.0, 0.0], "Misturador de canais..."),
                        (Adjustment::ColorLookup, [0.0, 0.0, 0.0, 0.0], "Pesquisa de cores..."),
                        (Adjustment::Posterize, [4.0, 0.0, 0.0, 0.0], "Posterizar..."),
                        (Adjustment::Threshold, [128.0, 0.0, 0.0, 0.0], "Limiar..."),
                        (Adjustment::GradientMap, [0.0, 0.0, 0.0, 0.0], "Mapa de degradê..."),
                        (Adjustment::SelectiveColor, [0.0, 0.0, 0.0, 0.0], "Cor seletiva..."),
                        (Adjustment::ShadowsHighlights, [50.0, 50.0, 0.0, 0.0], "Sombras/realces..."),
                        (Adjustment::HdrTonize, [50.0, 0.0, 0.0, 0.0], "Tonalização HDR..."),
                        (Adjustment::ReplaceColor, [30.0, 0.0, 0.0, 0.0], "Substituir cor..."),
                        (Adjustment::Equalize, [0.0, 0.0, 0.0, 0.0], "Equalizar"),
                    ];
                    for (adj, params, label) in items {
                        if ui.button(label).clicked() {
                            if adj == Adjustment::Equalize {
                                self.push_undo();
                                self.apply_adjustment(adj, params, self.adjust_color_a, self.adjust_color_b);
                                self.status = "Histograma equalizado.".to_string();
                            } else {
                                self.open_adjustment(adj, params);
                            }
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui.button("Inverter\t\tCtrl+I").clicked() {
                        self.push_undo();
                        self.apply_adjustment(Adjustment::Invert, [0.0; 4], self.adjust_color_a, self.adjust_color_b);
                        self.status = "Cores invertidas.".to_string();
                        ui.close();
                    }
                    if ui.button("Dessaturar\t\tCtrl+Shift+U").clicked() {
                        self.push_undo();
                        self.apply_adjustment(Adjustment::Desaturate, [0.0; 4], self.adjust_color_a, self.adjust_color_b);
                        self.status = "Dessaturado.".to_string();
                        ui.close();
                    }
                    if ui.button("Corresponder cores...").clicked() {
                        self.push_undo();
                        self.apply_adjustment(Adjustment::MatchColor, [0.0; 4], self.adjust_color_a, self.adjust_color_b);
                        ui.close();
                    }
                });
                ui.menu_button("Filtros", |ui| {
                    ui.label("CYBER / GLITCH — camada ativa:");
                    ui.separator();
                    let items: [(&str, u8); 15] = [
                        ("RGB Split", 0),
                        ("Aberração cromática", 1),
                        ("Datamosh", 2),
                        ("Pixel Sort", 3),
                        ("VHS Distortion", 4),
                        ("Scanlines", 5),
                        ("Ruído digital", 6),
                        ("Deslocamento glitch", 7),
                        ("Efeito CRT", 8),
                        ("Corrupção de sinal", 9),
                        ("Rasgo digital", 10),
                        ("Distorção holográfica", 11),
                        ("Artefatos de compressão", 12),
                        ("Distorção de onda", 13),
                        ("Inverter cores", 14),
                    ];
                    for (label, id) in items {
                        if ui.button(label).clicked() {
                            self.push_undo();
                            match id {
                                0 => self.rgb_shift(self.glitch_rgb),
                                1 => self.chromatic_aberration(),
                                2 => self.datamosh(),
                                3 => self.pixel_sort(),
                                4 => self.vhs_effect(),
                                5 => self.scanlines_effect(),
                                6 => self.add_noise(self.glitch_noise),
                                7 => self.glitch_displace(),
                                8 => self.crt_effect(),
                                9 => self.signal_corruption(),
                                10 => self.digital_tear(),
                                11 => self.holographic(),
                                12 => self.compression_artifacts(),
                                13 => self.wave_effect(8),
                                _ => self.invert_active(),
                            }
                            self.texture_dirty = true;
                            ui.close();
                        }
                    }
                });
                ui.menu_button("Texturas", |ui| {
                    ui.label("GRUNGE — camada ativa:");
                    ui.separator();
                    let items: [(&str, u8); 15] = [
                        ("Grunge Overlay", 0),
                        ("Concreto", 1),
                        ("Papel sujo", 2),
                        ("Arranhões", 3),
                        ("Poeira e detritos", 4),
                        ("Ferrugem", 5),
                        ("Grão de filme", 6),
                        ("Xerox", 7),
                        ("Fotocópia", 8),
                        ("Tinta borrada", 9),
                        ("Meio-tom", 10),
                        ("Textura de ruído", 11),
                        ("Bordas desgastadas", 12),
                        ("Impressão vintage", 13),
                        ("Papel queimado", 14),
                    ];
                    for (label, id) in items {
                        if ui.button(label).clicked() {
                            self.push_undo();
                            match id {
                                0 => self.grunge_overlay(),
                                1 => self.concrete_texture(),
                                2 => self.dirty_paper(),
                                3 => self.scratches(),
                                4 => self.dust_debris(),
                                5 => self.rust_texture(),
                                6 => self.film_grain(),
                                7 => self.xerox_effect(),
                                8 => self.photocopy(),
                                9 => self.ink_bleed(),
                                10 => self.halftone(6),
                                11 => self.add_noise(40),
                                12 => self.distressed_edges(),
                                13 => self.vintage_print(),
                                _ => self.paper_burn(),
                            }
                            self.texture_dirty = true;
                            ui.close();
                        }
                    }
                });
                ui.menu_button("Distorcer", |ui| {
                    ui.label("EXPERIMENTAL — camada ativa:");
                    ui.separator();
                    let items: [(&str, u8); 14] = [
                        ("Warp", 0),
                        ("Liquify", 1),
                        ("Derreter", 2),
                        ("Redemoinho", 3),
                        ("Deslocar", 4),
                        ("Olho de peixe", 5),
                        ("Fragmentar", 6),
                        ("Estilhaçar", 7),
                        ("Esticar", 8),
                        ("Onda", 9),
                        ("Ondulação", 10),
                        ("Perspectiva glitch", 11),
                        ("Aleatório", 12),
                        ("Databending", 13),
                    ];
                    for (label, id) in items {
                        if ui.button(label).clicked() {
                            self.push_undo();
                            match id {
                                0 => self.warp(),
                                1 => self.liquify(),
                                2 => self.melt(),
                                3 => self.swirl(120.0),
                                4 => self.glitch_displace(),
                                5 => self.fisheye(0.6),
                                6 => self.fragment(),
                                7 => self.shatter(),
                                8 => self.stretch(),
                                9 => self.wave_effect(8),
                                10 => self.ripple(8.0, 0.05),
                                11 => self.perspective_glitch(),
                                12 => self.random_glitch(),
                                _ => self.databending(),
                            }
                            self.texture_dirty = true;
                            ui.close();
                        }
                    }
                });
                ui.menu_button("Camadas", |ui| {
                    if ui.button("＋  Nova camada").clicked() {
                        self.add_layer();
                        ui.close();
                    }
                    if ui.button("⧉  Duplicar camada").clicked() {
                        self.duplicate_layer();
                        ui.close();
                    }
                    if ui.button("🗑  Excluir camada").clicked() {
                        self.delete_layer();
                        ui.close();
                    }
                    ui.separator();
                    // Texto editável (v12): editar reabre o diálogo; só
                    // rasterizar vira imagem fixa.
                    let is_text_layer = self.layers.get(self.active_layer).map(|l| l.text.is_some()).unwrap_or(false);
                    if ui.add_enabled(is_text_layer, egui::Button::new("✎  Editar texto da camada")).clicked() {
                        self.edit_active_text_layer();
                        ui.close();
                    }
                    if ui.add_enabled(is_text_layer, egui::Button::new("Rasterizar camada de texto")).clicked() {
                        self.rasterize_text_layer();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("⇄  Alinhamento...").on_hover_text("Abre o painel Alinhamento (Janela > Alinhamento).").clicked() {
                        self.config.align_panel_open = true;
                        self.config.save();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("↑  Mover camada para cima").clicked() {
                        self.move_layer(true);
                        ui.close();
                    }
                    if ui.button("↓  Mover camada para baixo").clicked() {
                        self.move_layer(false);
                        ui.close();
                    }
                    if ui.button("⬇  Mesclar com a de baixo").clicked() {
                        self.merge_down();
                        ui.close();
                    }
                    if ui.button("⬤  Achatar imagem").clicked() {
                        self.flatten_layers();
                        ui.close();
                    }
                    ui.separator();
                    ui.checkbox(&mut self.show_layer_outline, "Mostrar contorno da camada ativa");
                    ui.separator();
                    ui.label("Camadas grunge / glitch:");
                    if ui.button("☠  Camada Glitch").clicked() {
                        self.glitch_layer();
                        ui.close();
                    }
                    if ui.button("🎚  Camada de ajuste").clicked() {
                        self.adjustment_layer();
                        ui.close();
                    }
                    if ui.button("▨  Camada de textura").clicked() {
                        self.texture_layer();
                        ui.close();
                    }
                    if ui.button("📺  Camada de ruído").clicked() {
                        self.noise_layer();
                        ui.close();
                    }
                    if ui.button("↔  Camada de deslocamento").clicked() {
                        self.displacement_layer();
                        ui.close();
                    }
                    if ui.button("📼  Camada de scanlines").clicked() {
                        self.scanline_layer();
                        ui.close();
                    }
                    ui.menu_button("Modos de sobreposição", |ui| {
                        for (mode, label) in [
                            (BlendMode::Normal, "Normal"),
                            (BlendMode::Dissolve, "Dissolver"),
                            (BlendMode::Darken, "Escurecer"),
                            (BlendMode::Multiply, "Multiplicar"),
                            (BlendMode::ColorBurn, "Subexpor cor"),
                            (BlendMode::LinearBurn, "Subexpor linear"),
                            (BlendMode::DarkerColor, "Cor mais escura"),
                            (BlendMode::Lighten, "Clarear"),
                            (BlendMode::Screen, "Tela"),
                            (BlendMode::ColorDodge, "Superexpor cor"),
                            (BlendMode::LinearDodge, "Superexpor linear"),
                            (BlendMode::LighterColor, "Cor mais clara"),
                            (BlendMode::Overlay, "Sobrepor"),
                            (BlendMode::SoftLight, "Luz suave"),
                            (BlendMode::HardLight, "Luz direta"),
                            (BlendMode::VividLight, "Luz brilhante"),
                            (BlendMode::LinearLight, "Luz linear"),
                            (BlendMode::PinLight, "Luz do pino"),
                            (BlendMode::HardMix, "Mistura sólida"),
                            (BlendMode::Difference, "Diferença"),
                            (BlendMode::Exclusion, "Exclusão"),
                            (BlendMode::Subtract, "Subtrair"),
                            (BlendMode::Divide, "Divisão"),
                            (BlendMode::Hue, "Matiz"),
                            (BlendMode::Saturation, "Saturação"),
                            (BlendMode::Color, "Cor"),
                            (BlendMode::Luminosity, "Luminosidade"),
                        ] {
                            if ui.button(label).clicked() {
                                self.push_undo();
                                self.layers[self.active_layer].blend = mode;
                                self.texture_dirty = true;
                                self.status = format!("Sobreposição: {}.", label);
                                ui.close();
                            }
                        }
                    });
                    if ui.button("💥  Corromper camada").clicked() {
                        self.layer_corruption();
                        ui.close();
                    }
                    if ui.button("🎲  Aleatorizar camada").clicked() {
                        self.push_undo();
                        self.random_glitch();
                        self.texture_dirty = true;
                        ui.close();
                    }
                    if ui.button("💥  Mesclar com glitch").clicked() {
                        self.merge_glitch();
                        ui.close();
                    }
                });
                ui.menu_button("Tipo", |ui| {
                    ui.label("Tipografia underground — clique na tela para digitar:");
                    ui.separator();
                    let items: [(TextMode, &str); 9] = [
                        (TextMode::Distressed, "Tipografia desgastada"),
                        (TextMode::Glitch, "Texto glitch"),
                        (TextMode::Pixel, "Tipografia pixel"),
                        (TextMode::Liquid, "Texto líquido"),
                        (TextMode::Outline, "Contorno"),
                        (TextMode::Noise, "Preenchimento com ruído"),
                        (TextMode::Displace, "Deslocamento de texto"),
                        (TextMode::Vertical, "Texto vertical"),
                        (TextMode::Broken, "Glifos quebrados"),
                    ];
                    for (mode, label) in items {
                        if ui.button(label).clicked() {
                            self.text_mode = mode;
                            self.tool = Tool::Text;
                            self.status = format!("Texto ({}): clique na tela para digitar.", mode.name());
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui.button("Texto ASCII (imagem vira caracteres)").clicked() {
                        self.push_undo();
                        self.ascii_effect();
                        self.texture_dirty = true;
                        ui.close();
                    }
                });
                ui.menu_button("Ajuda", |ui| {
                    if ui.button("ℹ  Sobre o Paint XP").clicked() {
                        self.show_about = true;
                        ui.close();
                    }
                    if ui.button("Verificar atualizações...").clicked() {
                        self.check_update_now();
                        ui.close();
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!("{}%  •  {}x{}", (self.zoom * 100.0) as i32, cw, ch));
                });
            });
        });

        // --- Barra de opções (estilo Photoshop, acima do canvas) ---
        // Tamanho, cores e preenchimento da ferramenta ativa moram aqui;
        // a barra lateral fica só com as ferramentas.
        // --- Barra de opções (v11): redimensionável, pode ser oculta
        // pelo menu Janela; a altura fica salva na config.
        if self.config.show_options_bar {
            let options_resp = egui::TopBottomPanel::top("options")
                .resizable(true)
                .default_height(self.config.options_height)
                .frame(egui::Frame::new().fill(self.config.theme.panel_fill()).inner_margin(egui::Margin::symmetric(6, 2)))
                .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.colored_label(Color32::from_rgb(0xC4, 0x4A, 0xFF), self.tool.name());
                    ui.separator();
                    ui.label("Tamanho:");
                    ui.add(egui::Slider::new(&mut self.brush_size, 1..=20).text("px"));
                    ui.separator();
                    ui.label("Cor 1:");
                    ui.color_edit_button_srgba(&mut self.fg);
                    ui.label("Cor 2:");
                    ui.color_edit_button_srgba(&mut self.bg);
                    ui.separator();
                    ui.checkbox(&mut self.filled, "Preenchido");
                    ui.separator();
                    // Opções da ferramenta ativa (como no Photoshop)
                    if self.tool == Tool::Gradient {
                        if ui.button("🎨  Gradiente...").clicked() {
                            self.show_gradient_editor = true;
                        }
                        ui.separator();
                    }
                    if self.tool == Tool::Shapes {
                        ui.label("Forma:");
                        egui::ComboBox::from_id_salt("shape_kind")
                            .selected_text(self.shape_kind.name())
                            .show_ui(ui, |ui| {
                                for k in [
                                    ShapeKind::Retangulo,
                                    ShapeKind::Elipse,
                                    ShapeKind::Triangulo,
                                    ShapeKind::Losango,
                                    ShapeKind::Estrela,
                                ] {
                                    ui.selectable_value(&mut self.shape_kind, k, k.name());
                                }
                            });
                        ui.separator();
                    }
                    let mut zoom_pct = (self.zoom * 100.0) as i32;
                    ui.label("Zoom:");
                    if ui.add(egui::Slider::new(&mut zoom_pct, 25..=800).text("%")).changed() {
                        self.zoom = zoom_pct as f32 / 100.0;
                    }
                    ui.separator();
                    ui.label(match self.tool {
                        Tool::CloneStamp | Tool::HealingBrush | Tool::CloneGlitch => "Alt+clique define a origem.",
                        Tool::Text => "Clique na tela para digitar.",
                        Tool::VerticalText => "Clique na tela para digitar na vertical.",
                        Tool::Pen => "Clique para o próximo ponto (Esc termina).",
                        Tool::PolyLasso => "Clique para o próximo ponto (Esc/Enter fecha a seleção).",
                        Tool::PathSelect => "Clique num objeto para selecionar e arrastar.",
                        Tool::Hand => "Arraste para rolar a tela.",
                        Tool::ZoomTool => "Clique aproxima, Alt+clique afasta.",
                        Tool::Move => "Arraste para mover a camada ativa.",
                        Tool::Lasso => "Desenhe um laço ao redor da área.",
                        Tool::MagicWand => "Clique numa cor para selecionar áreas parecidas.",
                        Tool::QuickSelect => "Pinte sobre o objeto para selecionar.",
                        Tool::ObjectSelect => "Clique no objeto para selecionar.",
                        Tool::Crop => "Arraste um retângulo para cortar.",
                        Tool::Gradient => "Arraste na tela para aplicar o gradiente.",
                        Tool::Shapes => "Arraste na tela para desenhar a forma.",
                        Tool::HistoryBrush => "Pinte para restaurar o estado anterior.",
                        Tool::Sponge => "Pinte para saturar (Alt = dessaturar).",
                        Tool::WarpBrush => "Arraste para empurrar os pixels.",
                        Tool::EllipseSelect => "Arraste para selecionar uma elipse.",
                        Tool::Select => "Arraste para selecionar um retângulo.",
                        _ => "Botão esquerdo usa a cor 1, o direito usa a cor 2.",
                    });
                });
            });
            let h = options_resp.response.rect.height();
            if (h - self.config.options_height).abs() > 0.5 {
                self.config.options_height = h;
            }
        }

        // --- Caixa de ferramentas (esquerda, como no XP) ---
        // --- Caixa de ferramentas (v11): redimensionável, pode ser oculta
        // ou flutuante (menu Janela); a largura fica salva na config.
        if self.config.show_toolbar {
            if self.config.toolbar_floating {
                egui::Window::new("Ferramentas")
                    .collapsible(true)
                    .resizable(true)
                    .default_size([80.0, 480.0])
                    .show(ctx, |ui| {
                        self.draw_tools_panel(ui);
                    });
            } else {
                let tools_resp = egui::SidePanel::left("tools")
                    .resizable(true)
                    .frame(egui::Frame::new().fill(self.config.theme.toolbar_fill()))
                    .default_width(self.config.toolbar_width)
                    .show(ctx, |ui| {
                        self.draw_tools_panel(ui);
                    });
                let w = tools_resp.response.rect.width();
                if (w - self.config.toolbar_width).abs() > 0.5 {
                    self.config.toolbar_width = w;
                }
            }
        }

        // --- Painel de camadas (direita, estilo Photoshop) ---
        // Abas Camadas/Canais, filtro Tipo, modo/opacidade/preenchimento,
        // miniatura em cada linha, prévia da camada ativa e arrastar
        // manual (linha de inserção segue o mouse).
        // --- Painel de camadas (v11): redimensionável, pode ser oculto
        // ou flutuante (menu Janela); a largura fica salva na config.
        // Abas: Camadas / Canais / Histórico / Ajustes.
        if self.config.show_layers_panel {
            if self.config.layers_floating {
                egui::Window::new("Camadas")
                    .collapsible(true)
                    .resizable(true)
                    .default_size([240.0, 480.0])
                    .show(ctx, |ui| {
                        self.draw_layers_panel(ui, ctx);
                    });
            } else {
                let layers_resp = egui::SidePanel::right("layers")
                    .resizable(true)
                    .frame(egui::Frame::new().fill(self.config.theme.panel_fill()))
                    .default_width(self.config.layers_width)
                    .show(ctx, |ui| {
                        self.draw_layers_panel(ui, ctx);
                    });
                let w = layers_resp.response.rect.width();
                if (w - self.config.layers_width).abs() > 0.5 {
                    self.config.layers_width = w;
                }
            }
        }

        // --- Painel Alinhamento (v12, estilo Photoshop) ---
        // Alinha a camada ativa (ou as selecionadas com Ctrl+clique)
        // em relação à tela ou à seleção; distribui com 3+ camadas.
        if self.config.align_panel_open {
            egui::Window::new("Alinhamento")
                .collapsible(true)
                .resizable(true)
                .default_size([240.0, 260.0])
                .show(ctx, |ui| {
                    let targets = self.align_targets();
                    ui.label(format!(
                        "{} camada(s) selecionada(s) — Ctrl+clique no painel de camadas p/ somar.",
                        targets.len()
                    ));
                    ui.horizontal(|ui| {
                        ui.label("Alinhar a:");
                        egui::ComboBox::from_id_salt("align_target")
                            .selected_text(self.align_target.name())
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.align_target, AlignTarget::Canvas, "Tela");
                                ui.selectable_value(&mut self.align_target, AlignTarget::Selection, "Seleção");
                            });
                    });
                    if self.align_target == AlignTarget::Selection && self.selection.is_none() {
                        ui.colored_label(Color32::from_rgb(0xFF, 0x71, 0xCE), "Sem seleção ativa — faça uma seleção retangular primeiro.");
                    }
                    ui.separator();
                    ui.label("Alinhar:");
                    ui.horizontal(|ui| {
                        if ui.button("⬅ Esquerda").on_hover_text("Alinha a borda esquerda").clicked() {
                            self.align_layers(AlignEdge::Left, self.align_target);
                        }
                        if ui.button("↔ Centro H").on_hover_text("Alinha o centro horizontal").clicked() {
                            self.align_layers(AlignEdge::CenterH, self.align_target);
                        }
                        if ui.button("➡ Direita").on_hover_text("Alinha a borda direita").clicked() {
                            self.align_layers(AlignEdge::Right, self.align_target);
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button("⬆ Topo").on_hover_text("Alinha a borda de cima").clicked() {
                            self.align_layers(AlignEdge::Top, self.align_target);
                        }
                        if ui.button("↕ Centro V").on_hover_text("Alinha o centro vertical").clicked() {
                            self.align_layers(AlignEdge::CenterV, self.align_target);
                        }
                        if ui.button("⬇ Embaixo").on_hover_text("Alinha a borda de baixo").clicked() {
                            self.align_layers(AlignEdge::Bottom, self.align_target);
                        }
                    });
                    ui.separator();
                    ui.label("Distribuir (3+ camadas):");
                    ui.horizontal(|ui| {
                        if ui.add_enabled(targets.len() >= 3, egui::Button::new("⇄ Horizontal")).on_hover_text("Espaçamento igual na horizontal").clicked() {
                            self.distribute_layers(true);
                        }
                        if ui.add_enabled(targets.len() >= 3, egui::Button::new("⇅ Vertical")).on_hover_text("Espaçamento igual na vertical").clicked() {
                            self.distribute_layers(false);
                        }
                    });
                });
        }

        egui::TopBottomPanel::bottom("palette_status")
            .frame(egui::Frame::new().fill(Color32::from_rgb(0x30, 0x30, 0x30)))
            .show(ctx, |ui| {
            ui.horizontal(|ui| {
                // Caixinhas cor 1 / cor 2, como no Paint original
                let (fg_rect, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
                ui.painter().rect_filled(fg_rect, 2.0, self.fg);
                ui.painter().rect_stroke(fg_rect, 2.0, egui::Stroke::new(1.0_f32, Color32::BLACK), egui::StrokeKind::Middle);
                let (bg_rect, _) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::hover());
                ui.painter().rect_filled(bg_rect, 2.0, self.bg);
                ui.painter().rect_stroke(bg_rect, 2.0, egui::Stroke::new(1.0_f32, Color32::BLACK), egui::StrokeKind::Middle);
                ui.separator();
                for c in xp_palette() {
                    let btn = egui::Button::new("").fill(c).min_size(egui::vec2(20.0, 20.0));
                    if ui.add(btn).clicked() {
                        self.fg = c;
                    }
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(&self.status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!("{} — {}x{} — {:.0}%", self.tool.name(), cw, ch, self.zoom * 100.0));
                });
            });
        });

        // Se a prévia acabou (o menu de modos fechou ou o mouse saiu),
        // volta a mostrar o modo real da camada.
        if old_preview.is_some() && self.blend_preview.is_none() {
            self.texture_dirty = true;
        }
        if self.texture_dirty || self.texture.is_none() || self.preview_active != self.active_layer || self.layer_thumbs.len() != self.layers.len() {
            self.update_texture(ctx);
        }
        let tex_id = self.texture.as_ref().map(|t| t.id());

        // --- Tela de desenho (centro) ---
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::from_rgb(0x25, 0x25, 0x25)))
            .show(ctx, |ui| {
            egui::ScrollArea::both().scroll_source(egui::containers::scroll_area::ScrollSource { drag: self.tool == Tool::Hand, ..Default::default() }).show(ui, |ui| {
                let size = egui::vec2(cw as f32 * self.zoom, ch as f32 * self.zoom);
                // Prancheta centralizada (como no Photoshop): quando a tela
                // cabe no painel, ela fica no meio; quando é maior, rola a
                // partir do topo/esquerda como antes.
                let avail = ui.available_size();
                let pad_x = ((avail.x - size.x) / 2.0).max(0.0);
                let pad_y = ((avail.y - size.y) / 2.0).max(0.0);
                if pad_y > 0.0 {
                    ui.add_space(pad_y);
                }
                let (rect, response) = ui
                    .horizontal(|ui| {
                        if pad_x > 0.0 {
                            ui.add_space(pad_x);
                        }
                        ui.allocate_exact_size(size, egui::Sense::click_and_drag())
                    })
                    .inner;
                if let Some(id) = tex_id {
                    // Xadrez de transparência (v12): desenhado ATRÁS da
                    // imagem, só na exibição — não entra no arquivo salvo.
                    // Onde a imagem é opaca ele fica coberto; onde é
                    // transparente, aparece através do alfa.
                    if self.transparent_bg {
                        let cell = 16.0_f32;
                        let light = Color32::from_rgb(0xC8, 0xC8, 0xC8);
                        let dark = Color32::from_rgb(0x99, 0x99, 0x99);
                        let cols = (rect.width() / cell).ceil() as i32;
                        let rows = (rect.height() / cell).ceil() as i32;
                        for r in 0..rows {
                            for c in 0..cols {
                                let color = if (r + c) % 2 == 0 { light } else { dark };
                                let cell_rect = egui::Rect::from_min_size(
                                    egui::pos2(rect.min.x + c as f32 * cell, rect.min.y + r as f32 * cell),
                                    egui::vec2(
                                        cell.min(rect.max.x - (rect.min.x + c as f32 * cell)),
                                        cell.min(rect.max.y - (rect.min.y + r as f32 * cell)),
                                    ),
                                );
                                ui.painter().rect_filled(cell_rect, 0.0, color);
                            }
                        }
                    }
                    ui.painter().image(
                        id,
                        rect,
                        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                ui.painter().rect_stroke(rect, 0.0, egui::Stroke::new(1.0_f32, Color32::from_gray(140)), egui::StrokeKind::Middle);

                // --- Contorno do objeto selecionado (camada ativa) ---
                // Retângulo ciano ao redor do conteúdo + alças nos cantos
                // e no meio das bordas, como os controles de transformação
                // do Photoshop.
                if self.show_layer_outline {
                    if let Some((bx0, by0, bx1, by1)) = self.active_layer_bbox {
                        let cyan = Color32::from_rgb(0x35, 0xDD, 0xEB);
                        let p0 = rect.min + egui::vec2(bx0 as f32 * self.zoom, by0 as f32 * self.zoom);
                        let p1 = rect.min + egui::vec2((bx1 + 1) as f32 * self.zoom, (by1 + 1) as f32 * self.zoom);
                        let outline_rect = egui::Rect::from_min_max(p0, p1);
                        ui.painter().rect_stroke(outline_rect, 0.0, egui::Stroke::new(1.0_f32, cyan), egui::StrokeKind::Middle);
                        for hx in [0.0, 0.5, 1.0] {
                            for hy in [0.0, 0.5, 1.0] {
                                if (hx - 0.5_f32).abs() < 0.01 && (hy - 0.5_f32).abs() < 0.01 {
                                    continue;
                                }
                                let hp = egui::Pos2::new(
                                    outline_rect.min.x + outline_rect.width() * hx,
                                    outline_rect.min.y + outline_rect.height() * hy,
                                );
                                let hr = egui::Rect::from_center_size(hp, egui::vec2(6.0, 6.0));
                                ui.painter().rect_filled(hr, 1.0, Color32::WHITE);
                                ui.painter().rect_stroke(hr, 1.0, egui::Stroke::new(1.0_f32, cyan), egui::StrokeKind::Middle);
                            }
                        }
                    }
                }

                // --- Guias inteligentes (v12): linhas magenta atravessando
                // a tela na posição do alinhamento, só enquanto arrasta.
                if !self.smart_guides.is_empty() {
                    let magenta = Color32::from_rgb(0xFF, 0x00, 0xE5);
                    for g in &self.smart_guides {
                        if g.vertical {
                            let x = rect.min.x + g.pos as f32 * self.zoom;
                            ui.painter().line_segment(
                                [egui::pos2(x, rect.min.y), egui::pos2(x, rect.max.y)],
                                egui::Stroke::new(1.5_f32, magenta),
                            );
                        } else {
                            let y = rect.min.y + g.pos as f32 * self.zoom;
                            ui.painter().line_segment(
                                [egui::pos2(rect.min.x, y), egui::pos2(rect.max.x, y)],
                                egui::Stroke::new(1.5_f32, magenta),
                            );
                        }
                    }
                }

                // Sobreposição visual: scanlines + barra de glitch animada (não grava na imagem)
                if self.show_scanlines || self.live_glitch {
                    for y in (0..ch).step_by(3) {
                        ui.painter().line_segment(
                            [
                                rect.min + egui::vec2(0.0, y as f32 * self.zoom),
                                rect.min + egui::vec2(cw as f32 * self.zoom, y as f32 * self.zoom),
                            ],
                            egui::Stroke::new(1.0_f32, Color32::from_black_alpha(50)),
                        );
                    }
                }
                if self.live_glitch {
                    ctx.request_repaint();
                    let t = ctx.input(|i| i.time);
                    let gy = ((t * 0.37) % 1.0) as f32 * ch as f32;
                    let bar = egui::Rect::from_min_max(
                        rect.min + egui::vec2(0.0, gy * self.zoom),
                        rect.min + egui::vec2(cw as f32 * self.zoom, (gy + 14.0) * self.zoom),
                    );
                    ui.painter().rect_filled(bar, 0.0, Color32::from_rgba_premultiplied(255, 0, 120, 40));
                    ui.painter().rect_filled(
                        egui::Rect::from_min_max(
                            rect.min + egui::vec2(0.0, ((gy + 200.0) % ch as f32) * self.zoom),
                            rect.min + egui::vec2(cw as f32 * self.zoom, ((gy + 206.0) % ch as f32) * self.zoom),
                        ),
                        0.0,
                        Color32::from_rgba_premultiplied(0, 255, 255, 35),
                    );
                }

                // Seleção: retângulo tracejado azul
                if let Some((x0, y0, x1, y1)) = self.selection {
                    let r = egui::Rect::from_min_max(
                        rect.min + egui::vec2(x0 as f32 * self.zoom, y0 as f32 * self.zoom),
                        rect.min + egui::vec2((x1 + 1) as f32 * self.zoom, (y1 + 1) as f32 * self.zoom),
                    );
                    ui.painter().rect_stroke(r, 0.0, egui::Stroke::new(1.0_f32, Color32::from_rgb(49, 106, 197)), egui::StrokeKind::Middle);
                }

                if response.hovered() {
                    if let Some(p) = response.hover_pos() {
                        let (x, y) = self.canvas_pos(rect, p);
                        if self.in_bounds(x, y) {
                            self.status = format!("{} — x: {}  y: {}  •  {}x{}", self.tool.name(), x, y, cw, ch);
                        }
                    }
                }

                // --- Caixa da transformação livre (Ctrl+T) ---
                if self.transform_active {
                    let (tx0, ty0, tx1, ty1) = self.transform_rect;
                    let tr = egui::Rect::from_min_max(
                        rect.min + egui::vec2(tx0 as f32 * self.zoom, ty0 as f32 * self.zoom),
                        rect.min + egui::vec2(tx1 as f32 * self.zoom, ty1 as f32 * self.zoom),
                    );
                    ui.painter().rect_stroke(tr, 0.0, egui::Stroke::new(1.0_f32, Color32::from_rgb(49, 106, 197)), egui::StrokeKind::Middle);
                    for hx in [tr.min.x, tr.center().x, tr.max.x] {
                        for hy in [tr.min.y, tr.center().y, tr.max.y] {
                            if (hx - tr.center().x).abs() < 0.01 && (hy - tr.center().y).abs() < 0.01 {
                                continue;
                            }
                            let h = egui::Rect::from_center_size(egui::pos2(hx, hy), egui::vec2(8.0, 8.0));
                            ui.painter().rect_filled(h, 1.0, Color32::WHITE);
                            ui.painter().rect_stroke(h, 1.0, egui::Stroke::new(1.0_f32, Color32::from_rgb(49, 106, 197)), egui::StrokeKind::Middle);
                        }
                    }
                    // Arrastar cantos / bordas / mover (Shift = manter proporção)
                    if response.drag_started() {
                        if let Some(p) = response.interact_pointer_pos() {
                            let (x, y) = self.canvas_pos(rect, p);
                            let tol = (10.0 / self.zoom) as i32;
                            let near = |v: i32, t: i32| (v - t).abs() <= tol;
                            if x < tx0 - tol || x > tx1 + tol || y < ty0 - tol || y > ty1 + tol {
                                self.transform_handle = None;
                            } else {
                                let handle = if near(x, tx0) && near(y, ty0) {
                                    TransformHandle::NW
                                } else if near(x, tx1) && near(y, ty0) {
                                    TransformHandle::NE
                                } else if near(x, tx0) && near(y, ty1) {
                                    TransformHandle::SW
                                } else if near(x, tx1) && near(y, ty1) {
                                    TransformHandle::SE
                                } else if near(y, ty0) && x > tx0 && x < tx1 {
                                    TransformHandle::N
                                } else if near(y, ty1) && x > tx0 && x < tx1 {
                                    TransformHandle::S
                                } else if near(x, tx0) && y > ty0 && y < ty1 {
                                    TransformHandle::W
                                } else if near(x, tx1) && y > ty0 && y < ty1 {
                                    TransformHandle::E
                                } else {
                                    TransformHandle::Move
                                };
                                self.transform_handle = Some(handle);
                                self.transform_drag_rect = self.transform_rect;
                                self.transform_drag_pos = (x, y);
                            }
                        }
                    }
                    if response.dragged() {
                        if let (Some(handle), Some(p)) = (self.transform_handle, response.interact_pointer_pos()) {
                            let (x, y) = self.canvas_pos(rect, p);
                            let shift = ctx.input(|i| i.modifiers.shift);
                            let (sx, sy) = self.transform_drag_pos;
                            let (mut rx0, mut ry0, mut rx1, mut ry1) = self.transform_drag_rect;
                            let (ow, oh) = (
                                self.transform_crop_rect.2 - self.transform_crop_rect.0,
                                self.transform_crop_rect.3 - self.transform_crop_rect.1,
                            );
                            let aspect = if oh > 0 { ow as f32 / oh as f32 } else { 1.0 };
                            match handle {
                                TransformHandle::Move => {
                                    let (dx, dy) = (x - sx, y - sy);
                                    rx0 += dx;
                                    ry0 += dy;
                                    rx1 += dx;
                                    ry1 += dy;
                                }
                                TransformHandle::SE => {
                                    rx1 = x;
                                    ry1 = y;
                                    if shift {
                                        ry1 = ry0 + ((rx1 - rx0) as f32 / aspect) as i32;
                                    }
                                }
                                TransformHandle::NW => {
                                    rx0 = x;
                                    ry0 = y;
                                    if shift {
                                        ry0 = ry1 - ((rx1 - rx0) as f32 / aspect) as i32;
                                    }
                                }
                                TransformHandle::NE => {
                                    rx1 = x;
                                    ry0 = y;
                                    if shift {
                                        ry0 = ry1 - ((rx1 - rx0) as f32 / aspect) as i32;
                                    }
                                }
                                TransformHandle::SW => {
                                    rx0 = x;
                                    ry1 = y;
                                    if shift {
                                        ry1 = ry0 + ((rx1 - rx0) as f32 / aspect) as i32;
                                    }
                                }
                                TransformHandle::E => {
                                    rx1 = x;
                                    if shift {
                                        let nh = ((rx1 - rx0) as f32 / aspect) as i32;
                                        let cy = (ry0 + ry1) / 2;
                                        ry0 = cy - nh / 2;
                                        ry1 = cy + nh / 2;
                                    }
                                }
                                TransformHandle::W => {
                                    rx0 = x;
                                    if shift {
                                        let nh = ((rx1 - rx0) as f32 / aspect) as i32;
                                        let cy = (ry0 + ry1) / 2;
                                        ry0 = cy - nh / 2;
                                        ry1 = cy + nh / 2;
                                    }
                                }
                                TransformHandle::N => {
                                    ry0 = y;
                                    if shift {
                                        let nw = ((ry1 - ry0) as f32 * aspect) as i32;
                                        let cx = (rx0 + rx1) / 2;
                                        rx0 = cx - nw / 2;
                                        rx1 = cx + nw / 2;
                                    }
                                }
                                TransformHandle::S => {
                                    ry1 = y;
                                    if shift {
                                        let nw = ((ry1 - ry0) as f32 * aspect) as i32;
                                        let cx = (rx0 + rx1) / 2;
                                        rx0 = cx - nw / 2;
                                        rx1 = cx + nw / 2;
                                    }
                                }
                            }
                            // Guias inteligentes (v12): trava as bordas que
                            // a alça move no centro/bordas do canvas e das
                            // outras camadas. Com Shift (manter proporção),
                            // o snap é ignorado p/ não brigar com a proporção.
                            if self.config.smart_guides && !shift {
                                let (x_edges, y_edges): (&[SnapEdge], &[SnapEdge]) = match handle {
                                    TransformHandle::Move => (
                                        &[SnapEdge::Min, SnapEdge::Center, SnapEdge::Max],
                                        &[SnapEdge::Min, SnapEdge::Center, SnapEdge::Max],
                                    ),
                                    TransformHandle::E => (&[SnapEdge::Max], &[]),
                                    TransformHandle::W => (&[SnapEdge::Min], &[]),
                                    TransformHandle::N => (&[], &[SnapEdge::Min]),
                                    TransformHandle::S => (&[], &[SnapEdge::Max]),
                                    TransformHandle::NE => (&[SnapEdge::Max], &[SnapEdge::Min]),
                                    TransformHandle::NW => (&[SnapEdge::Min], &[SnapEdge::Min]),
                                    TransformHandle::SE => (&[SnapEdge::Max], &[SnapEdge::Max]),
                                    TransformHandle::SW => (&[SnapEdge::Min], &[SnapEdge::Max]),
                                };
                                let res = snap_rect(
                                    (rx0, ry0, rx1, ry1),
                                    &self.snap_candidates_x,
                                    &self.snap_candidates_y,
                                    self.snap_threshold(),
                                    x_edges,
                                    y_edges,
                                );
                                // O snap move só a borda arrastada (ou o
                                // retângulo inteiro, na alça Mover).
                                if res.dx != 0 {
                                    match handle {
                                        TransformHandle::E | TransformHandle::NE | TransformHandle::SE => rx1 += res.dx,
                                        TransformHandle::W | TransformHandle::NW | TransformHandle::SW => rx0 += res.dx,
                                        TransformHandle::Move => {
                                            rx0 += res.dx;
                                            rx1 += res.dx;
                                        }
                                        _ => {}
                                    }
                                }
                                if res.dy != 0 {
                                    match handle {
                                        TransformHandle::S | TransformHandle::SE | TransformHandle::SW => ry1 += res.dy,
                                        TransformHandle::N | TransformHandle::NE | TransformHandle::NW => ry0 += res.dy,
                                        TransformHandle::Move => {
                                            ry0 += res.dy;
                                            ry1 += res.dy;
                                        }
                                        _ => {}
                                    }
                                }
                                self.smart_guides = res.guides;
                            } else {
                                self.smart_guides.clear();
                            }
                            // Sem limite da tela: o retângulo pode sair da
                            // moldura (parte da imagem fora da tela) — era
                            // esse clamp que impedia redimensionar/mover
                            // com parte fora. Só o tamanho mínimo de 4px;
                            // o conteúdo fora é guardado pela camada, que
                            // cresce em apply_transform_rect.
                            if rx1 - rx0 < 4 {
                                if matches!(handle, TransformHandle::W | TransformHandle::NW | TransformHandle::SW) {
                                    rx0 = rx1 - 4;
                                } else if !matches!(handle, TransformHandle::Move) {
                                    rx1 = rx0 + 4;
                                }
                            }
                            if ry1 - ry0 < 4 {
                                if matches!(handle, TransformHandle::N | TransformHandle::NW | TransformHandle::NE) {
                                    ry0 = ry1 - 4;
                                } else if !matches!(handle, TransformHandle::Move) {
                                    ry1 = ry0 + 4;
                                }
                            }
                            if rx1 - rx0 >= 4 && ry1 - ry0 >= 4 {
                                self.apply_transform_rect((rx0, ry0, rx1, ry1));
                            }
                        }
                    }
                    if response.drag_stopped() {
                        self.transform_handle = None;
                        self.smart_guides.clear();
                    }
                }

                // --- Início do arrastar ---
                if !self.transform_active && response.drag_started() {
                    if let Some(p) = response.interact_pointer_pos() {
                        let (x, y) = self.canvas_pos(rect, p);
                        self.dragging = true;
                        self.drag_start = Some((x, y));
                        self.last_pos = Some((x, y));
                        match self.tool {
                            Tool::Select => {
                                if let Some((sx0, sy0, sx1, sy1)) = self.selection {
                                    if x >= sx0 && x <= sx1 && y >= sy0 && y <= sy1 && self.selection_img.is_some() {
                                        self.selection_moving = true;
                                        self.selection_origin = Some((sx0, sy0));
                                        self.drag_snapshot = Some(self.layers.clone());
                                    } else {
                                        self.commit_selection_move();
                                        self.drag_snapshot = Some(self.layers.clone());
                                    }
                                } else {
                                    self.drag_snapshot = Some(self.layers.clone());
                                }
                            }
                            Tool::Fill | Tool::Picker => {}
                            Tool::Move => {
                                self.push_undo();
                                self.drag_snapshot = Some(self.layers.clone());
                                self.move_last = Some((x, y));
                                // Guias inteligentes (v12): candidatos de
                                // snap p/ este arraste (canvas + outras camadas).
                                self.refresh_snap_candidates();
                                self.smart_guides.clear();
                            }
                            Tool::Lasso => {
                                self.lasso_path = vec![(x, y)];
                                self.drag_snapshot = Some(self.layers.clone());
                            }
                            Tool::Crop => {
                                self.drag_snapshot = Some(self.layers.clone());
                                self.selection = None;
                                self.selection_img = None;
                                self.selection_masked = false;
                            }
                            Tool::CloneStamp => {
                                let alt = ctx.input(|i| i.modifiers.alt);
                                if alt {
                                    self.clone_src = Some((x, y));
                                    self.status = "Origem do carimbo definida.".to_string();
                                } else {
                                    self.push_undo();
                                    self.drag_snapshot = Some(self.layers.clone());
                                }
                            }
                            Tool::Gradient => {
                                self.gradient_start = Some((x, y));
                                self.last_pos = Some((x, y));
                                self.push_undo();
                                self.drag_snapshot = Some(self.layers.clone());
                            }
                            Tool::Blur | Tool::Sharpen | Tool::Smudge | Tool::Dodge | Tool::Burn => {
                                self.push_undo();
                                self.drag_snapshot = Some(self.layers.clone());
                                match self.tool {
                                    Tool::Blur => self.blur_at(x, y),
                                    Tool::Sharpen => self.sharpen_at(x, y),
                                    Tool::Smudge => self.smudge_at(x, y),
                                    Tool::Dodge => self.dodge_at(x, y),
                                    Tool::Burn => self.burn_at(x, y),
                                    _ => {}
                                }
                            }
                            Tool::GrungeBrush => {
                                self.push_undo();
                                self.drag_snapshot = Some(self.layers.clone());
                                self.grunge_stamp(x, y);
                            }
                            Tool::EllipseSelect => {
                                self.commit_selection_move();
                                self.drag_snapshot = Some(self.layers.clone());
                            }
                            Tool::PathSelect => {
                                // Seleciona o objeto sob o cursor e já começa a movê-lo
                                let (w, h) = (self.canvas.width() as i32, self.canvas.height() as i32);
                                let mask = Self::dilate_mask(&self.wand_mask(x, y, 48), w, h);
                                self.finish_masked_selection(mask, w, h);
                                if let Some((sx0, sy0, _, _)) = self.selection {
                                    if self.selection_img.is_some() {
                                        self.selection_moving = true;
                                        self.selection_origin = Some((sx0, sy0));
                                        self.drag_snapshot = Some(self.layers.clone());
                                    }
                                }
                            }
                            Tool::HealingBrush | Tool::CloneGlitch => {
                                let alt = ctx.input(|i| i.modifiers.alt);
                                if alt {
                                    self.clone_src = Some((x, y));
                                    self.status = "Origem definida.".to_string();
                                } else {
                                    self.push_undo();
                                    self.drag_snapshot = Some(self.layers.clone());
                                }
                            }
                            Tool::HistoryBrush | Tool::Sponge | Tool::RgbSplitBrush | Tool::PixelSortBrush | Tool::DisplaceBrush | Tool::NoiseBrush | Tool::DitherBrush | Tool::WarpBrush => {
                                self.push_undo();
                                self.drag_snapshot = Some(self.layers.clone());
                                match self.tool {
                                    Tool::HistoryBrush => self.history_brush_at(x, y),
                                    Tool::Sponge => self.sponge_at(x, y, !ctx.input(|i| i.modifiers.alt)),
                                    Tool::RgbSplitBrush => self.rgb_split_brush_at(x, y),
                                    Tool::PixelSortBrush => self.pixel_sort_brush_at(x, y),
                                    Tool::DisplaceBrush => self.displace_brush_at(x, y),
                                    Tool::NoiseBrush => self.noise_brush_at(x, y),
                                    Tool::DitherBrush => self.dither_brush_at(x, y),
                                    _ => {}
                                }
                            }
                            Tool::Shapes => {
                                self.drag_snapshot = Some(self.layers.clone());
                            }
                            Tool::QuickSelect | Tool::ObjectSelect | Tool::PolyLasso | Tool::VerticalText => {}
                            Tool::MagicWand | Tool::Pen | Tool::Text | Tool::Hand | Tool::ZoomTool => {}
                            _ => {
                                self.push_undo();
                                self.drag_snapshot = Some(self.layers.clone());
                                match self.tool {
                                    Tool::Pencil => self.stamp(x, y, 1, rgba(self.fg)),
                                    Tool::Brush => self.stamp(x, y, self.brush_size, rgba(self.fg)),
                                    Tool::Eraser => self.stamp(x, y, self.brush_size * 2, self.eraser_color()),
                                    Tool::Glitch => self.glitch_stamp(x, y, rgba(self.fg)),
                                    _ => {}
                                }
                                self.texture_dirty = true;
                            }
                        }
                    }
                }

                // --- Arrastar ---
                if !self.transform_active && response.dragged() {
                    if let Some(p) = response.interact_pointer_pos() {
                        let (x, y) = self.canvas_pos(rect, p);
                        match self.tool {
                            Tool::Pencil => {
                                if let Some((lx, ly)) = self.last_pos {
                                    self.draw_line(lx, ly, x, y, 1, rgba(self.fg));
                                }
                                self.last_pos = Some((x, y));
                                self.texture_dirty = true;
                            }
                            Tool::Brush => {
                                if let Some((lx, ly)) = self.last_pos {
                                    self.draw_line(lx, ly, x, y, self.brush_size, rgba(self.fg));
                                }
                                self.last_pos = Some((x, y));
                                self.texture_dirty = true;
                            }
                            Tool::Eraser => {
                                if let Some((lx, ly)) = self.last_pos {
                                    self.draw_line(lx, ly, x, y, self.brush_size * 2, self.eraser_color());
                                }
                                self.last_pos = Some((x, y));
                                self.texture_dirty = true;
                            }
                            Tool::RgbSplitBrush => {
                                self.rgb_split_brush_at(x, y);
                            }
                            Tool::PixelSortBrush => {
                                self.pixel_sort_brush_at(x, y);
                            }
                            Tool::DisplaceBrush => {
                                self.displace_brush_at(x, y);
                            }
                            Tool::NoiseBrush => {
                                self.noise_brush_at(x, y);
                            }
                            Tool::DitherBrush => {
                                self.dither_brush_at(x, y);
                            }
                            Tool::HistoryBrush => {
                                self.history_brush_at(x, y);
                            }
                            Tool::Sponge => {
                                self.sponge_at(x, y, !ctx.input(|i| i.modifiers.alt));
                            }
                            Tool::WarpBrush => {
                                if let Some((lx, ly)) = self.last_pos {
                                    let (dx, dy) = (x - lx, y - ly);
                                    self.warp_brush_at(x, y, dx, dy);
                                }
                                self.last_pos = Some((x, y));
                            }
                            Tool::HealingBrush => {
                                if let (Some((sx0, sy0)), Some((dx0, dy0))) = (self.clone_src, self.drag_start) {
                                    let (ox, oy) = (x - dx0, y - dy0);
                                    self.healing_stamp_at(x, y, sx0 + ox, sy0 + oy);
                                }
                            }
                            Tool::CloneGlitch => {
                                if let (Some((sx0, sy0)), Some((dx0, dy0))) = (self.clone_src, self.drag_start) {
                                    let (ox, oy) = (x - dx0, y - dy0);
                                    self.clone_glitch_stamp_at(x, y, sx0 + ox, sy0 + oy);
                                }
                            }
                            Tool::QuickSelect => {
                                // Só re-seleciona quando o ponto está fora da seleção atual
                                let inside = self
                                    .selection
                                    .map(|(x0, y0, x1, y1)| x >= x0 && x <= x1 && y >= y0 && y <= y1)
                                    .unwrap_or(false);
                                if !inside {
                                    let (w, h) = (self.canvas.width() as i32, self.canvas.height() as i32);
                                    let mask = self.wand_mask(x, y, 32);
                                    self.finish_masked_selection(mask, w, h);
                                }
                            }
                            Tool::EllipseSelect => {
                                if let Some((sx, sy)) = self.drag_start {
                                    self.selection = Some((sx.min(x), sy.min(y), sx.max(x), sy.max(y)));
                                }
                            }
                            Tool::Glitch => {
                                if let Some((lx, ly)) = self.last_pos {
                                    self.glitch_line(lx, ly, x, y);
                                }
                                self.last_pos = Some((x, y));
                                self.texture_dirty = true;
                            }
                            Tool::Line | Tool::Shapes => {
                                if let (Some(snap), Some((sx, sy))) = (&self.drag_snapshot, self.drag_start) {
                                    self.layers = snap.clone();
                                    match self.tool {
                                        Tool::Line => self.draw_line(sx, sy, x, y, self.brush_size.max(1), rgba(self.fg)),
                                        Tool::Shapes => self.draw_shape(sx, sy, x, y, self.shape_kind, rgba(self.fg), self.filled),
                                        _ => {}
                                    }
                                    self.texture_dirty = true;
                                }
                            }
                            Tool::Move => {
                                if let Some((lx, ly)) = self.move_last {
                                    let (mut dx, mut dy) = (x - lx, y - ly);
                                    // Guias inteligentes (v12): trava a bbox
                                    // do conteúdo no centro/bordas do canvas
                                    // e das outras camadas (limiar de 8 px de
                                    // tela). A bbox é do quadro anterior, mas
                                    // o arraste é incremental, então somar o
                                    // delta nela dá a posição nova.
                                    self.smart_guides.clear();
                                    if self.config.smart_guides && !self.layers.is_empty() {
                                        let locked = self.layers[self.active_layer.min(self.layers.len() - 1)].locked;
                                        if !locked {
                                            if let Some((bx0, by0, bx1, by1)) = self.active_layer_bbox {
                                                let rect = (bx0 + dx, by0 + dy, bx1 + dx + 1, by1 + dy + 1);
                                                let res = snap_rect(
                                                    rect,
                                                    &self.snap_candidates_x,
                                                    &self.snap_candidates_y,
                                                    self.snap_threshold(),
                                                    &[SnapEdge::Min, SnapEdge::Center, SnapEdge::Max],
                                                    &[SnapEdge::Min, SnapEdge::Center, SnapEdge::Max],
                                                );
                                                dx += res.dx;
                                                dy += res.dy;
                                                self.smart_guides = res.guides;
                                            }
                                        }
                                    }
                                    self.shift_active_layer(dx, dy);
                                    self.move_last = Some((x, y));
                                }
                            }
                            Tool::Lasso => {
                                if self.lasso_path.last() != Some(&(x, y)) {
                                    self.lasso_path.push((x, y));
                                }
                            }
                            Tool::Crop => {
                                if let Some((sx, sy)) = self.drag_start {
                                    self.selection = Some((sx.min(x), sy.min(y), sx.max(x), sy.max(y)));
                                }
                            }
                            Tool::CloneStamp => {
                                if let (Some((sx0, sy0)), Some((dx0, dy0))) = (self.clone_src, self.drag_start) {
                                    let (ox, oy) = (x - dx0, y - dy0);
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
                                            let (sx, sy) = (sx0 + ox + ddx - offx, sy0 + oy + ddy - offy);
                                            if Self::img_in_bounds(&img, tx, ty)
                                                && Self::img_in_bounds(&src_img, sx, sy)
                                            {
                                                img.put_pixel(tx as u32, ty as u32, *src_img.get_pixel(sx as u32, sy as u32));
                                            }
                                        }
                                    }
                                    self.set_active(img);
                                    self.texture_dirty = true;
                                }
                            }
                            Tool::Gradient => {
                                self.last_pos = Some((x, y));
                            }
                            Tool::Blur => {
                                self.blur_at(x, y);
                            }
                            Tool::Sharpen => {
                                self.sharpen_at(x, y);
                            }
                            Tool::Smudge => {
                                self.smudge_at(x, y);
                            }
                            Tool::Dodge => {
                                self.dodge_at(x, y);
                            }
                            Tool::Burn => {
                                self.burn_at(x, y);
                            }
                            Tool::GrungeBrush => {
                                self.grunge_stamp(x, y);
                            }
                            Tool::Select | Tool::PathSelect => {
                                if self.selection_moving {
                                    if let (Some(snap), Some((ox, oy)), Some((sx, sy))) =
                                        (&self.drag_snapshot, self.selection_origin, self.drag_start)
                                    {
                                        let dx = x - sx;
                                        let dy = y - sy;
                                        if let (Some(img), Some((_, _, ex, ey))) = (&self.selection_img, self.selection) {
                                            let (sw, sh) = (ex - ox + 1, ey - oy + 1);
                                            let _ = (sw, sh);
                                            let sel_w = img.width() as i32;
                                            let sel_h = img.height() as i32;
                                            let sel_pixels: Vec<(i32, i32, Rgba<u8>)> = img
                                                .enumerate_pixels()
                                                .map(|(px, py, pix)| (px as i32, py as i32, *pix))
                                                .collect();
                                            self.layers = snap.clone();
                                            let nx = ox + dx;
                                            let ny = oy + dy;
                                            for (px, py, pix) in sel_pixels {
                                                let tx = nx + px;
                                                let ty = ny + py;
                                                if self.in_bounds(tx, ty) && (!self.selection_masked || pix[3] > 0) {
                                                    self.set_px(tx, ty, pix);
                                                }
                                            }
                                            self.selection = Some((nx, ny, nx + sel_w - 1, ny + sel_h - 1));
                                            self.texture_dirty = true;
                                        }
                                    }
                                } else if self.tool == Tool::Select {
                                    if let Some((sx, sy)) = self.drag_start {
                                        self.selection = Some((sx.min(x), sy.min(y), sx.max(x), sy.max(y)));
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }

                // --- Fim do arrastar ---
                if !self.transform_active && response.drag_stopped() {
                    self.dragging = false;
                    match self.tool {
                        Tool::Lasso => {
                            self.finish_lasso();
                            self.drag_snapshot = None;
                        }
                        Tool::Crop => {
                            if let Some((x0, y0, x1, y1)) = self.selection {
                                if x1 - x0 > 4 && y1 - y0 > 4 {
                                    self.crop_canvas(x0, y0, x1, y1);
                                } else {
                                    self.selection = None;
                                }
                            }
                            self.drag_snapshot = None;
                        }
                        Tool::Gradient => {
                            if let (Some((sx, sy)), Some((ex, ey))) = (self.gradient_start, self.last_pos) {
                                if (ex - sx).abs() > 2 || (ey - sy).abs() > 2 {
                                    self.gradient_fill(sx, sy, ex, ey);
                                }
                            }
                            self.gradient_start = None;
                            self.drag_snapshot = None;
                        }
                        Tool::Move => {
                            self.move_last = None;
                            self.drag_snapshot = None;
                            self.smart_guides.clear();
                        }
                        Tool::Smudge => {
                            self.smudge_color = None;
                            self.drag_snapshot = None;
                        }
                        Tool::EllipseSelect => {
                            if let Some((x0, y0, x1, y1)) = self.selection {
                                if x1 - x0 > 4 && y1 - y0 > 4 {
                                    self.ellipse_selection(x0, y0, x1, y1);
                                } else {
                                    self.selection = None;
                                }
                            }
                            self.drag_snapshot = None;
                        }
                        Tool::Select | Tool::PathSelect => {
                            if self.selection_moving {
                                self.selection_moving = false;
                                self.drag_snapshot = None;
                                self.status = "Seleção movida. Clique fora dela para fixar.".to_string();
                            } else if self.tool == Tool::Select {
                                if let Some((x0, y0, x1, y1)) = self.selection {
                                let (w, h) = ((x1 - x0 + 1).max(1), (y1 - y0 + 1).max(1));
                                if w > 2 && h > 2 {
                                    self.push_undo();
                                    let mut img = RgbaImage::new(w as u32, h as u32);
                                    for yy in 0..h {
                                        for xx in 0..w {
                                            if self.in_bounds(x0 + xx, y0 + yy) {
                                                img.put_pixel(xx as u32, yy as u32, self.active_pixel(x0 + xx, y0 + yy));
                                            }
                                        }
                                    }
                                    // Recorta: apaga a área na camada ativa
                                    for yy in y0..=y1 {
                                        for xx in x0..=x1 {
                                            self.erase_px(xx, yy);
                                        }
                                    }
                                    // Cola de volta na mesma posição (flutuante)
                                    for (px, py, pix) in img.enumerate_pixels() {
                                        let tx = x0 + px as i32;
                                        let ty = y0 + py as i32;
                                        if self.in_bounds(tx, ty) {
                                            self.set_px(tx, ty, *pix);
                                        }
                                    }
                                    self.selection_img = Some(img);
                                    self.texture_dirty = true;
                                    self.status = "Seleção pronta — arraste para mover.".to_string();
                                } else {
                                    self.selection = None;
                                }
                                }
                            }
                            self.drag_snapshot = None;
                        }
                        _ => {
                            self.drag_snapshot = None;
                        }
                    }
                    self.drag_start = None;
                    self.last_pos = None;
                }

                // --- Clique simples: balde, conta-gotas, ponto ---
                if !self.transform_active && response.clicked() {
                    if let Some(p) = response.interact_pointer_pos() {
                        let (x, y) = self.canvas_pos(rect, p);
                        match self.tool {
                            Tool::Fill => {
                                if self.in_bounds(x, y) {
                                    self.push_undo();
                                    self.flood_fill(x, y, rgba(self.fg));
                                    self.status = "Área preenchida.".to_string();
                                }
                            }
                            Tool::Picker => {
                                if self.in_bounds(x, y) {
                                    let px = *self.canvas.get_pixel(x as u32, y as u32);
                                    self.fg = Color32::from_rgb(px[0], px[1], px[2]);
                                    self.status = "Cor capturada como cor 1.".to_string();
                                }
                            }
                            Tool::Select => {
                                // Clique fora da seleção fixa ela
                                if let Some((sx0, sy0, sx1, sy1)) = self.selection {
                                    if !(x >= sx0 && x <= sx1 && y >= sy0 && y <= sy1) {
                                        self.selection = None;
                                        self.selection_img = None;
                                        self.selection_masked = false;
                                        self.texture_dirty = true;
                                    }
                                }
                            }
                            Tool::Pencil => {
                                self.push_undo();
                                self.stamp(x, y, 1, rgba(self.fg));
                                self.texture_dirty = true;
                            }
                            Tool::Brush => {
                                self.push_undo();
                                self.stamp(x, y, self.brush_size, rgba(self.fg));
                                self.texture_dirty = true;
                            }
                            Tool::Eraser => {
                                self.push_undo();
                                self.stamp(x, y, self.brush_size * 2, self.eraser_color());
                                self.texture_dirty = true;
                            }
                            Tool::RgbSplitBrush => {
                                self.push_undo();
                                self.rgb_split_brush_at(x, y);
                            }
                            Tool::PixelSortBrush => {
                                self.push_undo();
                                self.pixel_sort_brush_at(x, y);
                            }
                            Tool::DisplaceBrush => {
                                self.push_undo();
                                self.displace_brush_at(x, y);
                            }
                            Tool::NoiseBrush => {
                                self.push_undo();
                                self.noise_brush_at(x, y);
                            }
                            Tool::DitherBrush => {
                                self.push_undo();
                                self.dither_brush_at(x, y);
                            }
                            Tool::HistoryBrush => {
                                self.push_undo();
                                self.history_brush_at(x, y);
                            }
                            Tool::Sponge => {
                                self.push_undo();
                                self.sponge_at(x, y, !ctx.input(|i| i.modifiers.alt));
                            }
                            Tool::QuickSelect => {
                                self.magic_wand_select(x, y);
                            }
                            Tool::ObjectSelect | Tool::PathSelect => {
                                if self.in_bounds(x, y) {
                                    let (w, h) = (self.canvas.width() as i32, self.canvas.height() as i32);
                                    let mask = Self::dilate_mask(&self.wand_mask(x, y, 48), w, h);
                                    self.finish_masked_selection(mask, w, h);
                                }
                            }
                            Tool::PolyLasso => {
                                if self.poly_points.is_empty() {
                                    self.push_undo();
                                }
                                self.poly_points.push((x, y));
                                self.status = "Laço Poligonal: clique para o próximo ponto (Esc/Enter fecha).".to_string();
                            }
                            Tool::HealingBrush => {
                                let alt = ctx.input(|i| i.modifiers.alt);
                                if alt {
                                    self.clone_src = Some((x, y));
                                    self.status = "Origem da cura definida.".to_string();
                                } else if let Some((sx0, sy0)) = self.clone_src {
                                    self.push_undo();
                                    self.healing_stamp_at(x, y, sx0, sy0);
                                } else {
                                    self.status = "Pincel de Recuperação: segure Alt e clique para definir a origem.".to_string();
                                }
                            }
                            Tool::CloneGlitch => {
                                let alt = ctx.input(|i| i.modifiers.alt);
                                if alt {
                                    self.clone_src = Some((x, y));
                                    self.status = "Origem do clone definida.".to_string();
                                } else if let Some((sx0, sy0)) = self.clone_src {
                                    self.push_undo();
                                    self.clone_glitch_stamp_at(x, y, sx0, sy0);
                                } else {
                                    self.status = "Clone Glitch: segure Alt e clique para definir a origem.".to_string();
                                }
                            }
                            Tool::Glitch => {
                                self.push_undo();
                                self.glitch_stamp(x, y, rgba(self.fg));
                                self.texture_dirty = true;
                            }
                            Tool::MagicWand => {
                                self.magic_wand_select(x, y);
                            }
                            Tool::CloneStamp => {
                                let alt = ctx.input(|i| i.modifiers.alt);
                                if alt {
                                    self.clone_src = Some((x, y));
                                    self.status = "Origem do carimbo definida.".to_string();
                                } else if let Some((sx0, sy0)) = self.clone_src {
                                    self.push_undo();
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
                                            if Self::img_in_bounds(&img, tx, ty)
                                                && Self::img_in_bounds(&src_img, sx, sy)
                                            {
                                                img.put_pixel(tx as u32, ty as u32, *src_img.get_pixel(sx as u32, sy as u32));
                                            }
                                        }
                                    }
                                    self.set_active(img);
                                    self.texture_dirty = true;
                                } else {
                                    self.status = "Carimbo: segure Alt e clique para definir a origem.".to_string();
                                }
                            }
                            Tool::ZoomTool => {
                                let alt = ctx.input(|i| i.modifiers.alt);
                                if alt {
                                    self.zoom = (self.zoom / 1.25).clamp(0.25, 8.0);
                                } else {
                                    self.zoom = (self.zoom * 1.25).clamp(0.25, 8.0);
                                }
                            }
                            Tool::Text | Tool::VerticalText => {
                                self.text_pos = (x, y);
                                self.load_system_fonts();
                                // Texto novo (não edição): limpa o alvo.
                                self.editing_text_layer = None;
                                match self.tool {
                                    Tool::Text => {
                                        if self.text_mode == TextMode::Vertical {
                                            self.text_mode = TextMode::Normal;
                                        }
                                    }
                                    Tool::VerticalText => self.text_mode = TextMode::Vertical,
                                    _ => {}
                                }
                                self.show_text_dialog = true;
                            }
                            Tool::Pen => {
                                if self.pen_points.is_empty() {
                                    self.push_undo();
                                }
                                if let Some(&(lx, ly)) = self.pen_points.last() {
                                    self.draw_line(lx, ly, x, y, self.brush_size.max(1), rgba(self.fg));
                                    self.texture_dirty = true;
                                }
                                self.pen_points.push((x, y));
                                self.status = "Caneta: clique para o próximo ponto (Esc para terminar).".to_string();
                            }
                            Tool::GrungeBrush => {
                                self.push_undo();
                                self.grunge_stamp(x, y);
                            }
                            Tool::Blur => {
                                self.push_undo();
                                self.blur_at(x, y);
                            }
                            Tool::Sharpen => {
                                self.push_undo();
                                self.sharpen_at(x, y);
                            }
                            Tool::Smudge => {
                                self.push_undo();
                                self.smudge_at(x, y);
                                self.smudge_color = None;
                            }
                            Tool::Dodge => {
                                self.push_undo();
                                self.dodge_at(x, y);
                            }
                            Tool::Burn => {
                                self.push_undo();
                                self.burn_at(x, y);
                            }
                            _ => {}
                        }
                    }
                }
                if !self.transform_active && response.secondary_clicked() {
                    if let Some(p) = response.interact_pointer_pos() {
                        let (x, y) = self.canvas_pos(rect, p);
                        match self.tool {
                            Tool::ZoomTool => {
                                self.zoom = (self.zoom / 1.25).clamp(0.25, 8.0);
                            }
                            Tool::CloneStamp => {
                                self.clone_src = Some((x, y));
                                self.status = "Origem do carimbo definida.".to_string();
                            }
                            Tool::Fill => {
                                if self.in_bounds(x, y) {
                                    self.push_undo();
                                    self.flood_fill(x, y, rgba(self.bg));
                                }
                            }
                            Tool::Picker => {
                                if self.in_bounds(x, y) {
                                    let px = *self.canvas.get_pixel(x as u32, y as u32);
                                    self.bg = Color32::from_rgb(px[0], px[1], px[2]);
                                    self.status = "Cor capturada como cor 2.".to_string();
                                }
                            }
                            _ => {}
                        }
                    }
                }
            });
        });

        // --- Janela do diálogo de Ajustes ---
        if let Some(adj) = self.adjust_dialog {
            egui::Window::new(format!("Ajuste — {}", adj.name()))
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.colored_label(
                        Color32::from_rgb(0x35, 0xDD, 0xEB),
                        "Mexa nos sliders e veja a prévia ao vivo na tela.",
                    );
                    for (i, (label, min, max)) in adj.sliders().iter().enumerate() {
                        ui.add(egui::Slider::new(&mut self.adjust_params[i], *min..=*max).text(*label));
                    }
                    let (need_a, need_b) = adj.needs_colors();
                    if need_a {
                        ui.horizontal(|ui| {
                            ui.label("Cor A:");
                            ui.color_edit_button_srgba(&mut self.adjust_color_a);
                        });
                    }
                    if need_b {
                        ui.horizontal(|ui| {
                            ui.label("Cor B:");
                            ui.color_edit_button_srgba(&mut self.adjust_color_b);
                        });
                    }
                    if adj.is_live() {
                        let live = (adj, self.adjust_params, self.adjust_color_a, self.adjust_color_b);
                        if self.adjust_live != Some(live) {
                            self.adjust_live = Some(live);
                            self.texture_dirty = true;
                        }
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("✔  Aplicar").clicked() {
                            self.apply_adjustment_dialog();
                        }
                        if ui.button("Cancelar").clicked() {
                            self.adjust_dialog = None;
                            self.adjust_live = None;
                            self.texture_dirty = true;
                        }
                    });
                });
        }

        // --- Janela de texto ---
        // Camada de texto editável (v12): aplicar cria uma camada de
        // texto viva (ou edita a existente); o texto só vira imagem
        // fixa quando o usuário rasteriza a camada.
        if self.show_text_dialog {
            let editing = self.editing_text_layer.is_some();
            egui::Window::new(if editing { "Texto — editar camada" } else { "Texto — digite e aplique" })
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(format!("Estilo: {}", self.text_mode.name()));
                    ui.horizontal(|ui| {
                        ui.label("Fonte:");
                        egui::ComboBox::from_id_salt("text_font")
                            .selected_text(&self.text_font)
                            .width(180.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.text_font, "Pixel (3×5)".to_string(), "Pixel (3×5)");
                                for f in &self.fonts {
                                    let name = f.name.clone();
                                    ui.selectable_value(&mut self.text_font, name.clone(), name);
                                }
                            });
                    });
                    if self.fonts.is_empty() {
                        ui.label("Nenhuma fonte do sistema encontrada — só a pixel.");
                    } else {
                        ui.label(format!("{} fontes do sistema. Tamanho = nº × 8 px.", self.fonts.len()));
                    }
                    // Prévia do nome da fonte renderizado na própria fonte.
                    {
                        let font_name = self.text_font.clone();
                        let key = format!("font|{}", font_name);
                        if self.font_preview_key != key {
                            let img = self.render_text_line(&font_name, 2, Rgba([255, 255, 255, 255]), &font_name);
                            let color_img = egui::ColorImage::from_rgba_unmultiplied(
                                [img.width() as usize, img.height() as usize],
                                img.as_raw(),
                            );
                            self.font_preview_tex = Some(ctx.load_texture("font_preview", color_img, egui::TextureOptions::NEAREST));
                            self.font_preview_key = key;
                        }
                        if let Some(tex) = &self.font_preview_tex {
                            let (w, h) = (tex.size()[0] as f32, tex.size()[1] as f32);
                            let scale = (320.0 / w).min(1.0);
                            ui.image((tex.id(), egui::vec2(w * scale, h * scale)));
                        }
                    }
                    // Alinhamento dentro da caixa de texto (v12).
                    ui.horizontal(|ui| {
                        ui.label("Alinhamento:");
                        for a in TextAlign::all() {
                            let label = match a {
                                TextAlign::Left => "⬅ Esquerda",
                                TextAlign::Center => "↔ Centro",
                                TextAlign::Right => "➡ Direita",
                                TextAlign::Justify => "☰ Justificado",
                            };
                            if ui.selectable_label(self.text_align == a, label).clicked() {
                                self.text_align = a;
                            }
                        }
                    });
                    ui.add(egui::TextEdit::multiline(&mut self.text_input).desired_rows(3).desired_width(320.0));
                    ui.add(egui::Slider::new(&mut self.text_size, 1..=8).text("Tamanho"));
                    ui.horizontal(|ui| {
                        ui.label("Cor do texto (cor 1):");
                        ui.color_edit_button_srgba(&mut self.fg);
                    });
                    // Prévia ao vivo do texto (fonte + tamanho + estilo +
                    // alinhamento + cor), atualizada quando algo muda.
                    if !self.text_input.is_empty() {
                        let (txt, font) = (self.text_input.clone(), self.text_font.clone());
                        let (size, mode, align, fg) = (self.text_size, self.text_mode, self.text_align, rgba(self.fg));
                        let key = format!("text|{}|{}|{}|{:?}|{:?}|{:?}", txt, font, size, mode, fg, align);
                        if self.text_preview_key != key {
                            let img = self.render_text_block_image(&txt, size, fg, mode, align, &font);
                            let color_img = if img.width() > 320 || img.height() > 120 {
                                Self::downscale_thumb(&img, 320)
                            } else {
                                egui::ColorImage::from_rgba_unmultiplied(
                                    [img.width() as usize, img.height() as usize],
                                    img.as_raw(),
                                )
                            };
                            self.text_preview_tex = Some(ctx.load_texture("text_preview", color_img, egui::TextureOptions::NEAREST));
                            self.text_preview_key = key;
                        }
                        if let Some(tex) = &self.text_preview_tex {
                            let (w, h) = (tex.size()[0] as f32, tex.size()[1] as f32);
                            ui.image((tex.id(), egui::vec2(w, h)));
                        }
                    }
                    ui.horizontal(|ui| {
                        if ui.button("✔  Aplicar texto").clicked() {
                            let data = TextData::new(
                                &self.text_input,
                                &self.text_font,
                                self.text_size,
                                self.text_mode,
                                rgba(self.fg).0,
                                self.text_align,
                                self.text_pos,
                            );
                            self.push_undo();
                            if let Some(idx) = self.editing_text_layer {
                                self.apply_text_layer(idx, &data);
                                self.editing_text_layer = None;
                                self.status = "Texto editado (a camada continua editável).".to_string();
                            } else {
                                self.create_text_layer(&data);
                            }
                            self.show_text_dialog = false;
                            self.texture_dirty = true;
                        }
                        if ui.button("Cancelar").clicked() {
                            self.editing_text_layer = None;
                            self.show_text_dialog = false;
                        }
                    });
                });
        }

        // --- Janela do editor de gradiente ---
        if self.show_gradient_editor {
            egui::Window::new("Gradiente — editor")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Tipo:");
                        egui::ComboBox::from_id_salt("gradient_type")
                            .selected_text(self.gradient_type.name())
                            .show_ui(ui, |ui| {
                                for t in [
                                    GradientType::Linear,
                                    GradientType::Radial,
                                    GradientType::Reflected,
                                    GradientType::Angle,
                                    GradientType::Diamond,
                                ] {
                                    ui.selectable_value(&mut self.gradient_type, t, t.name());
                                }
                            });
                    });
                    // Prévia do gradiente atual
                    let stops = self.gradient_stops();
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(240.0, 24.0), egui::Sense::hover());
                    let painter = ui.painter_at(rect);
                    for i in 0..240 {
                        let t = i as f32 / 239.0;
                        let c = Self::sample_gradient(&stops, t);
                        painter.rect_filled(
                            egui::Rect::from_min_max(
                                egui::Pos2::new(rect.min.x + i as f32, rect.min.y),
                                egui::Pos2::new(rect.min.x + i as f32 + 1.0, rect.max.y),
                            ),
                            0.0,
                            egui::Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]),
                        );
                    }
                    ui.label("Pré-definições:");
                    egui::Grid::new("gradient_presets").num_columns(2).spacing([4.0, 4.0]).show(ui, |ui| {
                        if ui.button("Cor 1 → Cor 2").clicked() {
                            self.gradient_stops = None;
                            self.status = "Gradiente: cor 2 → cor 1.".to_string();
                        }
                        if ui.button("Preto → Branco").clicked() {
                            self.gradient_stops = Some(vec![(0.0, Rgba([0, 0, 0, 255])), (1.0, Rgba([255, 255, 255, 255]))]);
                        }
                        if ui.button("Arco-íris").clicked() {
                            self.gradient_stops = Some(vec![
                                (0.0, Rgba([255, 0, 0, 255])),
                                (0.2, Rgba([255, 165, 0, 255])),
                                (0.4, Rgba([255, 255, 0, 255])),
                                (0.6, Rgba([0, 200, 0, 255])),
                                (0.8, Rgba([0, 0, 255, 255])),
                                (1.0, Rgba([139, 53, 200, 255])),
                            ]);
                        }
                        if ui.button("Fogo").clicked() {
                            self.gradient_stops = Some(vec![
                                (0.0, Rgba([255, 255, 0, 255])),
                                (0.5, Rgba([255, 120, 0, 255])),
                                (1.0, Rgba([255, 0, 0, 255])),
                            ]);
                        }
                        if ui.button("Oceano").clicked() {
                            self.gradient_stops = Some(vec![
                                (0.0, Rgba([53, 221, 235, 255])),
                                (0.5, Rgba([0, 80, 255, 255])),
                                (1.0, Rgba([0, 0, 90, 255])),
                            ]);
                        }
                        if ui.button("Vaporwave").clicked() {
                            self.gradient_stops = Some(vec![
                                (0.0, Rgba([255, 0, 229, 255])),
                                (0.5, Rgba([139, 53, 200, 255])),
                                (1.0, Rgba([53, 221, 235, 255])),
                            ]);
                        }
                        if ui.button("Neon").clicked() {
                            self.gradient_stops = Some(vec![
                                (0.0, Rgba([0, 0, 0, 255])),
                                (0.5, Rgba([196, 74, 255, 255])),
                                (1.0, Rgba([53, 221, 235, 255])),
                            ]);
                        }
                        if ui.button("Transparente → Cor 1").clicked() {
                            let mut c0 = rgba(self.fg);
                            c0[3] = 0;
                            self.gradient_stops = Some(vec![(0.0, c0), (1.0, rgba(self.fg))]);
                        }
                    });
                    ui.label("Arraste na tela com a ferramenta Gradiente para aplicar.");
                    if ui.button("Fechar").clicked() {
                        self.show_gradient_editor = false;
                    }
                });
        }

        // --- Janela Sobre ---
        if self.show_about {
            egui::Window::new("Sobre o cybergrunge")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("☠  cybergrunge — clone do MS Paint do Windows XP, modo cyber grunge");
                    ui.label("Feito em Rust com egui / eframe.");
                    ui.label("Desenhe, salve em PNG/JPG/BMP e divirta-se.");
                    ui.label("Dica: botão esquerdo usa a cor 1, o direito usa a cor 2.");
                    ui.label(format!("Versão: v{} (Ajuda > Verificar atualizações...)", crate::update::fmt_version(APP_VERSION)));
                    if let Some(e) = &self.update_error {
                        ui.label(format!("Não consegui verificar atualização: {}", e));
                    }
                    if ui.button("Fechar").clicked() {
                        self.show_about = false;
                    }
                });
        }

        // --- Janela Atualização disponível (v10) ---
        if self.show_update {
            let remote = self.update_remote.unwrap_or(APP_VERSION);
            egui::Window::new("Atualização disponível")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "Saiu a versão v{} no GitHub (esta é a v{}).",
                        crate::update::fmt_version(remote),
                        crate::update::fmt_version(APP_VERSION)
                    ));
                    ui.label("O app vai fechar e abrir o atualizador, que baixa o código novo, recompila com cargo, instala a nova versão e abre o app de novo — sem você precisar abrir o cmd. O .exe antigo fica guardado como backup até a atualização dar certo.");
                    // Verificação de integridade (v11): o hash vem do
                    // SHA256SUMS publicado no repo junto com a versão.
                    if let Some(hash) = &self.update_sha256 {
                        ui.label(format!("Hash SHA256 esperado do artefato: {}", hash));
                        ui.label("Depois de baixar, confira o arquivo com o botão abaixo.");
                        if ui.button("Verificar .zip baixado...").clicked() {
                            let expected = hash.clone();
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("ZIP", &["zip"])
                                .add_filter("Executável", &["exe"])
                                .pick_file()
                            {
                                match verify_file_sha256(&path, &expected) {
                                    Ok(true) => {
                                        self.status = format!("Hash confere — {} é o arquivo oficial.", path.display())
                                    }
                                    Ok(false) => {
                                        self.status = format!("ATENÇÃO: o hash de {} NÃO confere com o publicado!", path.display())
                                    }
                                    Err(e) => {
                                        self.status = format!("Não consegui verificar o arquivo: {}", e)
                                    }
                                }
                            }
                        }
                    } else if let Some(err) = &self.update_sha256_error {
                        ui.label(format!("⚠ Não foi possível verificar a integridade: {}. Baixe só do GitHub oficial.", err));
                    }
                    ui.horizontal(|ui| {
                        if ui.button("⬆  Atualizar agora").on_hover_text("Fecha o app e abre o atualizador, que baixa, compila e instala a nova versão sozinho.").clicked() {
                            self.show_update = false;
                            if self.dirty {
                                self.show_save_before_update = true;
                            } else {
                                self.launch_updater_and_quit();
                            }
                        }
                        if ui.button("Depois").clicked() {
                            self.show_update = false;
                        }
                    });
                });
        }

        // --- Salvar antes de atualizar (v12) ---
        if self.show_save_before_update {
            egui::Window::new("Salvar antes de atualizar?")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("Você tem alterações não salvas. Quer salvar antes de atualizar?");
                    ui.horizontal(|ui| {
                        if ui.button("💾  Salvar e atualizar").clicked() {
                            self.show_save_before_update = false;
                            self.save_file(false);
                            // Se o diálogo de salvar foi cancelado, o
                            // backup automático guarda o trabalho.
                            self.do_autosave();
                            self.launch_updater_and_quit();
                        }
                        if ui.button("Atualizar sem salvar").clicked() {
                            self.show_save_before_update = false;
                            self.do_autosave();
                            self.launch_updater_and_quit();
                        }
                        if ui.button("Cancelar").clicked() {
                            self.show_save_before_update = false;
                        }
                    });
                });
        }

        // --- Aviso: main.rs local mais novo que o .exe (v10) ---
        if self.show_source_warning {
            egui::Window::new("main.rs alterado")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("O arquivo src/main.rs foi alterado depois que este .exe foi compilado.");
                    ui.label("Este .exe ainda é a versão antiga. Para atualizar, recompile:");
                    ui.label("cargo build --release");
                    ui.label("e abra o novo cybergrunge.exe gerado em target/release.");
                    if ui.button("Entendi").clicked() {
                        self.show_source_warning = false;
                    }
                });
        }

        // --- Janela Redimensionar ---
        if self.show_resize {
            egui::Window::new("Redimensionar imagem")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Largura:");
                        ui.add(egui::DragValue::new(&mut self.resize_w).range(16..=3000));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Altura:");
                        ui.add(egui::DragValue::new(&mut self.resize_h).range(16..=3000));
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Aplicar").clicked() {
                            let (w, h) = (self.resize_w as u32, self.resize_h as u32);
                            self.resize_canvas_to(w, h);
                            self.show_resize = false;
                        }
                        if ui.button("Cancelar").clicked() {
                            self.show_resize = false;
                        }
                    });
                });
        }

        // --- Janela Versões do arquivo (v9) ---
        if self.show_versions {
            let mut close = false;
            let mut restore_idx: Option<usize> = None;
            let mut delete_idx: Option<usize> = None;
            let mut snapshot_now = false;
            let mut open_folder = false;
            egui::Window::new("Versões do arquivo")
                .collapsible(false)
                .resizable(true)
                .default_size([520.0, 380.0])
                .show(ctx, |ui| {
                    let title = match &self.file_path {
                        Some(p) => p
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| "arquivo".to_string()),
                        None => "Sem título — salve o arquivo primeiro".to_string(),
                    };
                    ui.label(format!("Arquivo: {}", title));
                    if let Some(p) = &self.file_path {
                        ui.label(format!("Pasta: {}", Self::versions_dir_for(p).display()));
                    }
                    ui.horizontal(|ui| {
                        if ui.button("📸  Criar versão agora").clicked() {
                            snapshot_now = true;
                        }
                        if ui.button("📂  Abrir pasta de versões").clicked() {
                            open_folder = true;
                        }
                        if ui.button("Fechar").clicked() {
                            close = true;
                        }
                    });
                    ui.separator();
                    if self.file_path.is_none() {
                        ui.label("Salve o arquivo (Ctrl+S) para começar o histórico de versões.");
                    } else if self.versions.is_empty() {
                        ui.label("Nenhuma versão ainda. A primeira é criada no próximo Salvar (Ctrl+S).");
                    } else {
                        ui.label(format!(
                            "{} versão(ões) — cada Salvar cria uma nova, sem duplicar quando nada mudou.",
                            self.versions.len()
                        ));
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for (i, v) in self.versions.iter().enumerate().rev() {
                                ui.horizontal(|ui| {
                                    ui.label(format!(
                                        "v{:03}  •  {}  •  {}x{}  •  {}",
                                        v.number,
                                        v.timestamp,
                                        v.width,
                                        v.height,
                                        format_bytes(v.size_bytes)
                                    ));
                                    if ui.button("Restaurar").clicked() {
                                        restore_idx = Some(i);
                                    }
                                    if ui.button("Excluir").clicked() {
                                        delete_idx = Some(i);
                                    }
                                });
                                ui.label(format!(
                                    "    {} — {}",
                                    if v.project_path.is_some() { "com camadas" } else { "só imagem" },
                                    v.file_name
                                ));
                            }
                        });
                    }
                    ui.separator();
                    ui.label("Restaurar traz a versão de volta com as camadas — o arquivo atual não é sobrescrito; o próximo Ctrl+S cria uma versão nova a partir dela.");
                });
            if snapshot_now {
                self.snapshot_version_now();
            }
            if open_folder {
                if let Some(p) = self.file_path.clone() {
                    Self::open_versions_folder(&Self::versions_dir_for(&p));
                }
            }
            if let Some(i) = restore_idx {
                self.restore_version(i);
            }
            if let Some(i) = delete_idx {
                self.delete_version(i);
            }
            if close {
                self.show_versions = false;
            }
        }

        // --- Editor de cor ---
        if self.show_color_editor {
            egui::Window::new("Editar cor")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("Cor 1 (primeiro plano):");
                    ui.color_edit_button_srgba(&mut self.fg);
                    ui.label("Cor 2 (segundo plano):");
                    ui.color_edit_button_srgba(&mut self.bg);
                    if ui.button("Fechar").clicked() {
                        self.show_color_editor = false;
                    }
                });
        }

        // --- Janela Novo arquivo: define o tamanho em px ANTES de criar ---
        if self.show_new_file {
            egui::Window::new("Novo arquivo")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("Defina o tamanho da tela em pixels:");
                    ui.horizontal(|ui| {
                        ui.label("Largura:");
                        ui.add(egui::DragValue::new(&mut self.new_w).range(16..=3000).suffix(" px"));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Altura:");
                        ui.add(egui::DragValue::new(&mut self.new_h).range(16..=3000).suffix(" px"));
                    });
                    ui.label(format!("= {} × {} px  ({} megapixels)", self.new_w, self.new_h, (self.new_w as f32 * self.new_h as f32 / 1_000_000.0)));
                    ui.separator();
                    ui.label("Tamanhos prontos:");
                    ui.horizontal(|ui| {
                        for (label, w, h) in [
                            ("640×480", 640, 480),
                            ("800×600", 800, 600),
                            ("1024×768", 1024, 768),
                        ] {
                            if ui.button(label).clicked() {
                                self.new_w = w;
                                self.new_h = h;
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        for (label, w, h) in [
                            ("1280×720", 1280, 720),
                            ("1920×1080", 1920, 1080),
                            ("512×512", 512, 512),
                            ("256×256", 256, 256),
                        ] {
                            if ui.button(label).clicked() {
                                self.new_w = w;
                                self.new_h = h;
                            }
                        }
                    });
                    ui.separator();
                    ui.label("Capas de álbum:");
                    ui.horizontal(|ui| {
                        for (label, w, h) in [
                            ("Streaming 3000×3000", 3000, 3000),
                            ("Post 1080×1080", 1080, 1080),
                            ("CD 1500×1500", 1500, 1500),
                        ] {
                            if ui.button(label).clicked() {
                                self.new_w = w;
                                self.new_h = h;
                            }
                        }
                    });
                    ui.separator();
                    ui.label("Cor de fundo:");
                    ui.horizontal(|ui| {
                        ui.color_edit_button_srgba(&mut self.new_bg);
                        if ui.button("Branco").clicked() {
                            self.new_bg = Color32::WHITE;
                        }
                        if ui.button("Preto").clicked() {
                            self.new_bg = Color32::BLACK;
                        }
                        if ui.button("Bege XP").clicked() {
                            self.new_bg = Color32::from_rgb(236, 233, 216);
                        }
                    });
                    // Fundo transparente (v12): começa vazio; o xadrez
                    // aparece na tela e o PNG salvo mantém a transparência.
                    ui.checkbox(&mut self.new_transparent, "Fundo transparente")
                        .on_hover_text("O fundo começa vazio (transparente) em vez de uma cor. A tela mostra xadrez onde é transparente e o PNG salvo mantém a transparência.");
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("✅  Criar").clicked() {
                            let (w, h) = (self.new_w as u32, self.new_h as u32);
                            self.new_canvas(w, h);
                            self.show_new_file = false;
                        }
                        if ui.button("Cancelar").clicked() {
                            self.show_new_file = false;
                        }
                    });
                });
        }

        // --- Janela Glitch Lab (v12: reorganizada por categoria) ---
        // Ordem lógica: 1 Dithering/paleta (com prévia ao vivo), 2 Efeitos
        // clássicos, 3 Distorção, 4 Cor e canais, 5 Só visual. Cada botão
        // aplica na hora na camada ativa (Ctrl+Z desfaz); só o dithering
        // tem prévia antes de aplicar. Nenhum efeito foi removido nem
        // teve o parâmetro padrão mudado.
        if self.show_glitch {
            egui::Window::new("⚡ Glitch Lab — experimental (de propósito!)")
                .collapsible(false)
                .resizable(true)
                .default_size([360.0, 560.0])
                .max_width(420.0)
                .show(ctx, |ui| {
                    ui.colored_label(
                        Color32::from_rgb(0xC4, 0x4A, 0xFF),
                        "Cada botão aplica na hora na camada ativa (Ctrl+Z desfaz). O dithering mostra a prévia antes de aplicar.",
                    );
                    egui::ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
                        // 1 · Dithering e paleta (primeiro, com prévia)
                        egui::CollapsingHeader::new(
                            egui::RichText::new("1 · Dithering e paleta").color(Color32::from_rgb(185, 103, 255)).strong(),
                        )
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.label("Modo (difusão de erro / ordenado):");
                            for chunk in DitherMode::all().chunks(4) {
                                ui.horizontal(|ui| {
                                    for m in chunk {
                                        ui.selectable_value(&mut self.dither_mode, *m, m.name());
                                    }
                                });
                            }
                            ui.label("Paleta:");
                            for chunk in DitherPalette::all().chunks(4) {
                                ui.horizontal(|ui| {
                                    for pal in chunk {
                                        ui.selectable_value(&mut self.dither_palette, *pal, pal.name());
                                    }
                                });
                            }
                            ui.add(egui::Slider::new(&mut self.dither_levels, 2..=8).text("Níveis de cor"));
                            // Prévia ao vivo: miniatura da camada ativa
                            // ditherizada com as opções atuais. A chave
                            // inclui uma amostra de 64 pixels, então a
                            // prévia atualiza quando a camada muda.
                            if let Some(layer) = self.layers.get(self.active_layer) {
                                let mut sample: u64 = 0;
                                let (lw, lh) = (layer.image.width().max(1), layer.image.height().max(1));
                                for gy in 0..8 {
                                    for gx in 0..8 {
                                        let p = layer.image.get_pixel((gx * lw / 8).min(lw - 1), (gy * lh / 8).min(lh - 1));
                                        sample = sample.wrapping_add(u32::from_le_bytes(p.0) as u64);
                                    }
                                }
                                let key = format!("dither|{:?}|{:?}|{}|{}|{}", self.dither_mode, self.dither_palette, self.dither_levels, self.active_layer, sample);
                                if self.dither_preview_key != key {
                                    let small = Self::downscale_rgba(&layer.image, 320);
                                    let d = dither_image(&small, self.dither_mode, self.dither_palette, self.dither_levels);
                                    let color_img = egui::ColorImage::from_rgba_unmultiplied(
                                        [d.width() as usize, d.height() as usize],
                                        d.as_raw(),
                                    );
                                    self.dither_preview_tex = Some(ctx.load_texture("dither_preview", color_img, egui::TextureOptions::NEAREST));
                                    self.dither_preview_key = key;
                                }
                                ui.label("👁 Prévia ao vivo — o botão abaixo aplica de verdade:");
                                if let Some(tex) = &self.dither_preview_tex {
                                    let (w, h) = (tex.size()[0] as f32, tex.size()[1] as f32);
                                    ui.image((tex.id(), egui::vec2(w, h)));
                                }
                            }
                            if ui.button("🎨  Aplicar dithering na camada ativa").clicked() {
                                self.push_undo();
                                let (m, pal, lv) = (self.dither_mode, self.dither_palette, self.dither_levels);
                                self.apply_dither(m, pal, lv);
                            }
                        });
                        // 2 · Efeitos clássicos (com intensidades)
                        egui::CollapsingHeader::new(
                            egui::RichText::new("2 · Efeitos clássicos").color(Color32::from_rgb(0xC4, 0x4A, 0xFF)).strong(),
                        )
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.label("Intensidade dos efeitos (usada pelos botões abaixo):");
                            ui.add(egui::Slider::new(&mut self.glitch_rgb, 0..=40).text("RGB shift (px)"));
                            ui.add(egui::Slider::new(&mut self.glitch_slices, 0..=60).text("Fatias (%)"));
                            ui.add(egui::Slider::new(&mut self.glitch_noise, 0..=100).text("Ruído"));
                            ui.add(egui::Slider::new(&mut self.glitch_blocks, 0..=30).text("Blocos"));
                            ui.horizontal(|ui| {
                                if ui.button("RGB Shift").on_hover_text("Desloca os canais vermelho e azul p/ os lados.").clicked() {
                                    self.push_undo();
                                    let dx = self.glitch_rgb;
                                    self.rgb_shift(dx);
                                }
                                if ui.button("Fatias").on_hover_text("Corta a imagem em fatias horizontais e desloca algumas.").clicked() {
                                    self.push_undo();
                                    let a = self.glitch_slices;
                                    self.slice_glitch(a);
                                }
                                if ui.button("Ruído").on_hover_text("Adiciona grão aleatório na camada.").clicked() {
                                    self.push_undo();
                                    let a = self.glitch_noise;
                                    self.add_noise(a);
                                }
                            });
                            ui.horizontal(|ui| {
                                if ui.button("Scanlines").on_hover_text("Desenha linhas horizontais escuras, estilo CRT.").clicked() {
                                    self.push_undo();
                                    self.scanlines_effect();
                                }
                                if ui.button("Onda").on_hover_text("Ondula a imagem na horizontal.").clicked() {
                                    self.push_undo();
                                    self.wave_effect(8);
                                }
                                if ui.button("Blocos").on_hover_text("Embaralha blocos retangulares da imagem.").clicked() {
                                    self.push_undo();
                                    let n = self.glitch_blocks;
                                    self.block_glitch(n);
                                }
                                if ui.button("Pixel Sort").on_hover_text("Ordena os pixels por brilho em cada linha.").clicked() {
                                    self.push_undo();
                                    self.pixel_sort();
                                }
                            });
                            ui.horizontal(|ui| {
                                if ui.button("🎲 Glitch aleatório").on_hover_text("Aplica um efeito aleatório do Lab.").clicked() {
                                    self.push_undo();
                                    self.random_glitch();
                                }
                                if ui.button("📼 VHS").on_hover_text("Simula fita VHS: desfoque + ruído + shift.").clicked() {
                                    self.push_undo();
                                    self.vhs_effect();
                                }
                                if ui.button("Inverter").on_hover_text("Inverte as cores (negativo).").clicked() {
                                    self.push_undo();
                                    self.invert_active();
                                }
                                if ui.button("Corromper").on_hover_text("Troca pixels aleatórios de lugar.").clicked() {
                                    self.push_undo();
                                    self.corrupt_random();
                                }
                            });
                        });
                        // 3 · Distorção
                        egui::CollapsingHeader::new(
                            egui::RichText::new("3 · Distorção").color(Color32::from_rgb(0x35, 0xDD, 0xEB)).strong(),
                        )
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if ui.button("Pixelar").on_hover_text("Agrupa os pixels em blocos grandes.").clicked() {
                                    self.push_undo();
                                    self.pixelate(8);
                                }
                                if ui.button("Redemoinho").on_hover_text("Gira a imagem em espiral a partir do centro.").clicked() {
                                    self.push_undo();
                                    self.swirl(120.0);
                                }
                                if ui.button("Olho de peixe").on_hover_text("Distorce como lente olho de peixe.").clicked() {
                                    self.push_undo();
                                    self.fisheye(0.6);
                                }
                                if ui.button("Ondulação").on_hover_text("Ondula a imagem como água.").clicked() {
                                    self.push_undo();
                                    self.ripple(10.0, 0.05);
                                }
                            });
                            ui.horizontal(|ui| {
                                if ui.button("Caleidoscópio").on_hover_text("Espelha a imagem em padrão de caleidoscópio.").clicked() {
                                    self.push_undo();
                                    self.kaleidoscope();
                                }
                                if ui.button("Derreter 🫠").on_hover_text("Derrete a imagem para baixo.").clicked() {
                                    self.push_undo();
                                    self.melt();
                                }
                                if ui.button("Eco / Rastros").on_hover_text("Deixa rastros fantasmas da imagem.").clicked() {
                                    self.push_undo();
                                    self.echo_trails();
                                }
                                if ui.button("Aberração radial").on_hover_text("Desloca as cores a partir do centro.").clicked() {
                                    self.push_undo();
                                    self.radial_aberration();
                                }
                            });
                            ui.horizontal(|ui| {
                                if ui.button("DATAMOSH").on_hover_text("Simula compressão de vídeo corrompida.").clicked() {
                                    self.push_undo();
                                    self.datamosh();
                                }
                                if ui.button("Barras glitch").on_hover_text("Desenha barras coloridas de interferência.").clicked() {
                                    self.push_undo();
                                    self.glitch_bars();
                                }
                                if ui.button("Embaralhar linhas").on_hover_text("Embaralha as linhas horizontais.").clicked() {
                                    self.push_undo();
                                    self.shuffle_rows();
                                }
                            });
                        });
                        // 4 · Cor e canais
                        egui::CollapsingHeader::new(
                            egui::RichText::new("4 · Cor e canais").color(Color32::from_rgb(57, 255, 20)).strong(),
                        )
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if ui.button("Ácido 🌈").on_hover_text("Cores psicodélicas: matiz girando por linha.").clicked() {
                                    self.push_undo();
                                    self.acid_trip();
                                }
                                if ui.button("Matiz por linha").on_hover_text("Muda o matiz de cada linha da imagem.").clicked() {
                                    self.push_undo();
                                    self.hue_shift_rows();
                                }
                                if ui.button("Trocar canais").on_hover_text("Troca os canais R, G e B entre si.").clicked() {
                                    self.push_undo();
                                    self.channel_swap();
                                }
                                if ui.button("Solarizar").on_hover_text("Inverte só os tons claros (efeito solarize).").clicked() {
                                    self.push_undo();
                                    self.solarize(128);
                                }
                            });
                            ui.horizontal(|ui| {
                                if ui.button("Bordas (Sobel)").on_hover_text("Detecta as bordas da imagem (filtro Sobel).").clicked() {
                                    self.push_undo();
                                    self.sobel_edge();
                                }
                                if ui.button("Relevo").on_hover_text("Efeito de relevo / emboss.").clicked() {
                                    self.push_undo();
                                    self.emboss();
                                }
                                if ui.button("Meio-tom").on_hover_text("Pontos de meio-tom estilo impressão.").clicked() {
                                    self.push_undo();
                                    self.halftone(6);
                                }
                            });
                        });
                        // 5 · Só visual (não grava na imagem)
                        egui::CollapsingHeader::new(
                            egui::RichText::new("5 · Só visual (não grava na imagem)").color(Color32::from_rgb(255, 235, 0)).strong(),
                        )
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.checkbox(&mut self.show_scanlines, "Mostrar scanlines na tela");
                            ui.checkbox(&mut self.live_glitch, "Glitch ao vivo na tela (animado)");
                        });
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("↺  Redefinir intensidades").on_hover_text("Volta RGB shift 8, fatias 12, ruído 25 e blocos 8 (os padrões).").clicked() {
                            self.glitch_rgb = 8;
                            self.glitch_slices = 12;
                            self.glitch_noise = 25;
                            self.glitch_blocks = 8;
                            self.status = "Intensidades do Glitch Lab redefinidas.".to_string();
                        }
                        if ui.button("Fechar Glitch Lab").clicked() {
                            self.show_glitch = false;
                        }
                    });
                });
        }


        // --- Diálogo de backup automático (v11) ---
        if self.show_autosave_prompt {
            let info = self.autosave_prompt_info.clone();
            egui::Window::new("Backup automático encontrado")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("Encontrei um backup automático de um trabalho que não foi salvo:");
                    ui.label(&info);
                    ui.label("Restaurar traz as camadas de volta. Nada é sobrescrito sem você salvar.");
                    ui.horizontal(|ui| {
                        if ui.button("Restaurar backup").clicked() {
                            if let Some(p) = self.autosave_prompt_path.clone() {
                                self.restore_autosave(&p);
                            }
                        }
                        if ui.button("Descartar").clicked() {
                            self.discard_autosave();
                        }
                        if ui.button("Depois").clicked() {
                            self.show_autosave_prompt = false;
                        }
                    });
                });
        }

        // --- Diálogo de atalhos (v11) ---
        if self.show_shortcuts_dialog {
            egui::Window::new("Atalhos de teclado")
                .collapsible(false)
                .resizable(true)
                .show(ctx, |ui| {
                    ui.label("Clique num atalho e pressione a nova combinação. Esc cancela a captura.");
                    ui.separator();
                    // Captura da tecla (quando uma linha está "ouvindo").
                    if let Some(listening) = self.shortcut_listening {
                        let keys: Vec<egui::Key> =
                            ctx.input(|i| i.keys_down.iter().copied().collect());
                        let mods = ctx.input(|i| i.modifiers);
                        if keys.contains(&egui::Key::Escape) {
                            self.shortcut_listening = None;
                        } else if let Some(&k) = keys.iter().find(|k| **k != egui::Key::Escape) {
                            let b = Binding {
                                ctrl: mods.ctrl,
                                shift: mods.shift,
                                alt: mods.alt,
                                key: key_name(k),
                            };
                            self.config.shortcuts.set(listening, b);
                            self.config.save();
                            self.shortcut_listening = None;
                            self.status = "Atalho atualizado.".to_string();
                        }
                    }
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for action in ShortcutAction::all() {
                            ui.horizontal(|ui| {
                                ui.label(action.label());
                                let cur = self.config.shortcuts.get(action).display();
                                let label = if self.shortcut_listening == Some(action) {
                                    "pressione uma tecla...".to_string()
                                } else {
                                    cur
                                };
                                if ui.button(label).clicked() {
                                    self.shortcut_listening = Some(action);
                                }
                            });
                        }
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Redefinir padrões").clicked() {
                            self.config.shortcuts = ShortcutMap::default();
                            self.config.save();
                            self.status = "Atalhos redefinidos para o padrão.".to_string();
                        }
                        if ui.button("Fechar").clicked() {
                            self.show_shortcuts_dialog = false;
                            self.shortcut_listening = None;
                        }
                    });
                });
        }

        ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.title()));
    }

    /// Ao fechar: grava o backup automático (se houver alterações) e
    /// salva a config (tema, atalhos e tamanhos dos painéis).
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.do_autosave();
        self.config.save();
    }
}

impl PaintApp {
    /// Conteúdo da barra de ferramentas — usado tanto no painel lateral
    /// fixo quanto na janela flutuante (menu Janela).
    fn draw_tools_panel(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(Color32::from_rgb(0x38, 0x38, 0x38))
            .inner_margin(egui::Margin::symmetric(4, 2))
            .show(ui, |ui| {
                ui.colored_label(Color32::from_rgb(0x8B, 0x35, 0xC8), "☠  FERRAMENTAS");
            });
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
        self.tool_group(ui, "tool_grid_move", Some("Mover e seleção"), &[Tool::Move, Tool::Select, Tool::EllipseSelect, Tool::Lasso, Tool::PolyLasso, Tool::MagicWand, Tool::QuickSelect, Tool::ObjectSelect, Tool::Crop, Tool::PathSelect]);
        self.tool_group(ui, "tool_grid_paint", Some("Pintura"), &[Tool::Picker, Tool::Brush, Tool::Pencil, Tool::Eraser, Tool::HealingBrush, Tool::CloneStamp, Tool::HistoryBrush, Tool::Blur, Tool::Sharpen, Tool::Smudge, Tool::Gradient, Tool::Fill, Tool::Dodge, Tool::Burn, Tool::Sponge]);
        self.tool_group(ui, "tool_grid_draw", Some("Desenho e texto"), &[Tool::Pen, Tool::Text, Tool::VerticalText, Tool::Shapes, Tool::Line]);
        ui.colored_label(Color32::from_rgb(0xC4, 0x4A, 0xFF), "☠  Glitch / Cyber");
        self.tool_group(ui, "tool_grid_glitch", None, &[Tool::RgbSplitBrush, Tool::Glitch, Tool::PixelSortBrush, Tool::DisplaceBrush, Tool::NoiseBrush, Tool::GrungeBrush, Tool::DitherBrush, Tool::CloneGlitch, Tool::WarpBrush]);
        self.tool_group(ui, "tool_grid_view", Some("Vista"), &[Tool::ZoomTool, Tool::Hand]);
        ui.separator();
        // Amostras cor 1 / cor 2 no pé da barra, como no Photoshop
        ui.label("Cor 1 / Cor 2:");
        ui.horizontal(|ui| {
            ui.color_edit_button_srgba(&mut self.fg);
            ui.color_edit_button_srgba(&mut self.bg);
        });
        if ui.button("🎨 Editar cor...").clicked() {
            self.show_color_editor = true;
        }
        // ---- GRUNGE RÁPIDO (pedido do Victor) ----
        ui.separator();
        ui.colored_label(Color32::from_rgb(0x8B, 0x35, 0xC8), "☠  GRUNGE RÁPIDO");
        ui.label("Um clique, um efeito
na camada ativa:");
        for g in ["Grunge", "Ferrugem", "Arranhões", "Poeira", "Papel sujo", "Xerox", "Rasgo", "Queimado"] {
            if ui.button(g).clicked() {
                self.push_undo();
                match g {
                    "Grunge" => self.grunge_overlay(),
                    "Ferrugem" => self.rust_texture(),
                    "Arranhões" => self.scratches(),
                    "Poeira" => self.dust_debris(),
                    "Papel sujo" => self.dirty_paper(),
                    "Xerox" => self.xerox_effect(),
                    "Rasgo" => self.digital_tear(),
                    _ => self.paper_burn(),
                }
                self.texture_dirty = true;
            }
        }
        ui.label("☠ Pincel Grunge
desenha manchas.");
        });
    }

    /// Conteúdo do painel de camadas — usado tanto no painel lateral
    /// fixo quanto na janela flutuante (menu Janela).
    /// Abas: Camadas / Canais / Histórico / Ajustes.
    fn draw_layers_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::Frame::new()
            .fill(Color32::from_rgb(0x38, 0x38, 0x38))
            .inner_margin(egui::Margin::symmetric(4, 2))
            .show(ui, |ui| {
                ui.colored_label(self.config.theme.accent(), "CAMADAS");
            });
        ui.separator();
        // Abas (como no Photoshop: Camadas | Canais | ...)
        ui.horizontal(|ui| {
            if ui.selectable_label(self.panel_tab == PanelTab::Camadas, "Camadas").clicked() {
                self.panel_tab = PanelTab::Camadas;
            }
            if ui.selectable_label(self.panel_tab == PanelTab::Canais, "Canais").clicked() {
                self.panel_tab = PanelTab::Canais;
            }
            if ui.selectable_label(self.panel_tab == PanelTab::Historico, "Histórico").clicked() {
                self.panel_tab = PanelTab::Historico;
            }
            if ui.selectable_label(self.panel_tab == PanelTab::Ajustes, "Ajustes").clicked() {
                self.panel_tab = PanelTab::Ajustes;
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            match self.panel_tab {
                PanelTab::Canais => {
                    ui.colored_label(
                        Color32::from_rgb(0x8B, 0x35, 0xC8),
                        "CANAIS — clique p/ ver só um na tela",
                    );
                    ui.separator();
                    let chans: [(usize, &str, Option<usize>); 4] = [
                        (3, "RGB", None),
                        (0, "Vermelho", Some(0)),
                        (1, "Verde", Some(1)),
                        (2, "Azul", Some(2)),
                    ];
                    for (thumb_i, name, preview) in chans {
                        let selected = self.channel_preview == preview;
                        let row = ui.horizontal(|ui| {
                            let eye = if selected { "👁" } else { "🚫" };
                            ui.label(eye);
                            if let Some(t) = self.channel_thumbs.get(thumb_i) {
                                ui.add(egui::Image::new(t).max_size(egui::vec2(36.0, 36.0)));
                            }
                            let _ = ui.selectable_label(selected, name);
                        });
                        if row.response.clicked() {
                            self.channel_preview = preview;
                            self.texture_dirty = true;
                            self.status = match preview {
                                None => "Canal RGB (normal).".to_string(),
                                Some(c) => format!("Vendo só o canal {}.", ["vermelho", "verde", "azul"][c]),
                            };
                        }
                    }
                    ui.separator();
                    ui.label("A prévia de canal é só na tela —\nsalvar e copiar usam o RGB.");
                }
                PanelTab::Historico => {
                    ui.label("Histórico — clique num estado para voltar a ele:");
                    ui.separator();
                    let total = self.undo.len();
                    for i in 0..total {
                        if ui.selectable_label(false, format!("Estado {}", i + 1)).clicked() {
                            self.jump_to_history(i);
                        }
                    }
                    if ui.selectable_label(true, "Estado atual").clicked() {
                        self.jump_to_history(total);
                    }
                    ui.separator();
                    ui.label(format!("{} estados no histórico (máx. {}).", total, MAX_UNDO));
                }
                PanelTab::Ajustes => {
                    ui.label("Ajustes — clique para abrir o diálogo:");
                    ui.separator();
                    let items: [(Adjustment, [f32; 4], &str); 19] = [
                        (Adjustment::BrightnessContrast, [0.0, 0.0, 0.0, 0.0], "Brilho/contraste..."),
                        (Adjustment::Levels, [0.0, 1.0, 255.0, 0.0], "Níveis..."),
                        (Adjustment::Curves, [1.0, 0.0, 0.0, 0.0], "Curvas..."),
                        (Adjustment::Exposure, [0.0, 0.0, 0.0, 0.0], "Exposição..."),
                        (Adjustment::Vibrance, [50.0, 0.0, 0.0, 0.0], "Vibração..."),
                        (Adjustment::HueSaturation, [0.0, 0.0, 0.0, 0.0], "Matiz/saturação..."),
                        (Adjustment::ColorBalance, [0.0, 0.0, 0.0, 0.0], "Equilíbrio de cores..."),
                        (Adjustment::BlackWhite, [30.0, 59.0, 11.0, 0.0], "Preto e branco..."),
                        (Adjustment::PhotoFilter, [50.0, 0.0, 0.0, 0.0], "Filtro de fotos..."),
                        (Adjustment::ChannelMixer, [0.0, 100.0, 0.0, 0.0], "Misturador de canais..."),
                        (Adjustment::ColorLookup, [0.0, 0.0, 0.0, 0.0], "Pesquisa de cores..."),
                        (Adjustment::Posterize, [4.0, 0.0, 0.0, 0.0], "Posterizar..."),
                        (Adjustment::Threshold, [128.0, 0.0, 0.0, 0.0], "Limiar..."),
                        (Adjustment::GradientMap, [0.0, 0.0, 0.0, 0.0], "Mapa de degradê..."),
                        (Adjustment::SelectiveColor, [0.0, 0.0, 0.0, 0.0], "Cor seletiva..."),
                        (Adjustment::ShadowsHighlights, [50.0, 50.0, 0.0, 0.0], "Sombras/realces..."),
                        (Adjustment::HdrTonize, [50.0, 0.0, 0.0, 0.0], "Tonalização HDR..."),
                        (Adjustment::ReplaceColor, [30.0, 0.0, 0.0, 0.0], "Substituir cor..."),
                        (Adjustment::Equalize, [0.0, 0.0, 0.0, 0.0], "Equalizar"),
                    ];
                    for (adj, params, label) in items {
                        if ui.button(label).clicked() {
                            if adj == Adjustment::Equalize {
                                self.push_undo();
                                self.apply_adjustment(adj, params, self.adjust_color_a, self.adjust_color_b);
                                self.status = "Histograma equalizado.".to_string();
                            } else {
                                self.open_adjustment(adj, params);
                            }
                        }
                    }
                    ui.separator();
                    if ui.button("Inverter").clicked() {
                        self.push_undo();
                        self.apply_adjustment(Adjustment::Invert, [0.0; 4], self.adjust_color_a, self.adjust_color_b);
                        self.status = "Cores invertidas.".to_string();
                    }
                    if ui.button("Dessaturar").clicked() {
                        self.push_undo();
                        self.apply_adjustment(Adjustment::Desaturate, [0.0; 4], self.adjust_color_a, self.adjust_color_b);
                        self.status = "Dessaturado.".to_string();
                    }
                }
                PanelTab::Camadas => {
                    // Filtro por tipo (como no Photoshop)
                    ui.horizontal(|ui| {
                        ui.label("Tipo:");
                        let cur = match self.layer_filter {
                            None => "Todas",
                            Some(k) => k.label(),
                        };
                        egui::ComboBox::from_id_salt("layer_kind_filter")
                            .selected_text(cur)
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(self.layer_filter.is_none(), "Todas").clicked() {
                                    self.layer_filter = None;
                                }
                                for k in [LayerKind::Imagem, LayerKind::Ajuste, LayerKind::Texto, LayerKind::Forma, LayerKind::Objeto] {
                                    if ui.selectable_label(self.layer_filter == Some(k), k.label()).clicked() {
                                        self.layer_filter = Some(k);
                                    }
                                }
                            });
                        for (k, icon) in [
                            (LayerKind::Imagem, "🖼"),
                            (LayerKind::Ajuste, "🎚"),
                            (LayerKind::Texto, "T"),
                            (LayerKind::Forma, "▭"),
                            (LayerKind::Objeto, "◈"),
                        ] {
                            let sel = self.layer_filter == Some(k);
                            if ui
                                .add(egui::Button::new(icon).selected(sel).min_size(egui::vec2(20.0, 20.0)))
                                .on_hover_text(k.label())
                                .clicked()
                            {
                                self.layer_filter = if sel { None } else { Some(k) };
                            }
                        }
                    });
                    if !self.layers.is_empty() {
                        let idx = self.active_layer.min(self.layers.len() - 1);
                        // Modo de sobreposição + Opacidade.
                        // Menu com rolagem em vez de ComboBox: a lista
                        // tem 27 modos e o ComboBox não deixava clicar
                        // nos itens de baixo (sem rolagem).
                        ui.horizontal(|ui| {
                            let mut blend = self.layers[idx].blend;
                            ui.menu_button(blend.name(), |ui| {
                                egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                                    for m in BlendMode::all() {
                                        let resp = ui.selectable_value(&mut blend, m, m.name());
                                        if resp.hovered() && self.blend_preview != Some(m) {
                                            self.blend_preview = Some(m);
                                            self.texture_dirty = true;
                                        }
                                        if resp.clicked() {
                                            ui.close();
                                        }
                                    }
                                });
                            });
                            if blend != self.layers[idx].blend {
                                self.layers[idx].blend = blend;
                                self.texture_dirty = true;
                            }
                            ui.label("Opacidade:");
                            let mut pct = (self.layers[idx].opacity * 100.0).round() as i32;
                            if ui.add(egui::DragValue::new(&mut pct).range(0..=100).suffix("%")).changed() {
                                self.layers[idx].opacity = pct as f32 / 100.0;
                                self.texture_dirty = true;
                            }
                        });
                        // Cadeado + Preenchimento
                        ui.horizontal(|ui| {
                            let locked = self.layers[idx].locked;
                            if ui
                                .small_button(if locked { "🔒" } else { "🔓" })
                                .on_hover_text(if locked { "Camada trancada — clique p/ destravar" } else { "Trancar camada" })
                                .clicked()
                            {
                                self.layers[idx].locked = !locked;
                                self.status = if locked { "Camada destravada.".to_string() } else { "Camada trancada (não desenha nem move).".to_string() };
                            }
                            ui.label("Preenchimento:");
                            let mut fpct = (self.layers[idx].fill * 100.0).round() as i32;
                            if ui.add(egui::DragValue::new(&mut fpct).range(0..=100).suffix("%")).changed() {
                                self.layers[idx].fill = fpct as f32 / 100.0;
                                self.texture_dirty = true;
                            }
                        });
                        if let Some(m) = self.blend_preview {
                            ui.colored_label(
                                Color32::from_rgb(0x35, 0xDD, 0xEB),
                                format!("👁 Prévia ao vivo: {} — clique para aplicar.", m.name()),
                            );
                        }
                    }
                    ui.separator();
                    // Lista: de cima para baixo (a última da lista é o Fundo).
                    // Arrastar pela alça ⠿ ou pela miniatura reordena; a linha
                    // neon mostra onde a camada vai cair. Com o filtro Tipo
                    // ativo, o arrastar fica desligado (a ordem ficaria ambígua).
                    self.layer_row_rects.clear();
                    let n = self.layers.len();
                    let filtering = self.layer_filter.is_some();
                    for rev in 0..n {
                        let i = n - 1 - rev;
                        if let Some(f) = self.layer_filter {
                            if self.layers[i].kind() != f {
                                continue;
                            }
                        }
                        let (name, visible, is_active, blend, is_text) = (
                            self.layers[i].name.clone(),
                            self.layers[i].visible,
                            i == self.active_layer,
                            self.layers[i].blend,
                            self.layers[i].text.is_some(),
                        );
                        let is_selected = self.selected_layers.contains(&i);
                        let frame = egui::Frame::new()
                            .fill(if is_active {
                                Color32::from_rgb(0x5A, 0x2A, 0x7A)
                            } else if is_selected {
                                // Selecionada (Ctrl+clique) mas não ativa.
                                Color32::from_rgb(0x3A, 0x1E, 0x52)
                            } else {
                                Color32::TRANSPARENT
                            })
                            .inner_margin(egui::Margin::same(1));
                        let inner = frame.show(ui, |ui| {
                            ui.horizontal(|ui| {
                                // Alça de arrastar
                                let (hrect, hresp) = ui.allocate_exact_size(egui::vec2(12.0, 36.0), egui::Sense::click_and_drag());
                                ui.painter().text(
                                    hrect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    "⠿",
                                    egui::FontId::default(),
                                    Color32::from_gray(150),
                                );
                                let eye = if visible { "👁" } else { "🚫" };
                                if ui.small_button(eye).clicked() {
                                    self.layers[i].visible = !visible;
                                    self.texture_dirty = true;
                                }
                                let tresp = if let Some(t) = self.layer_thumbs.get(i) {
                                    ui.add(
                                        egui::Image::new(t)
                                            .max_size(egui::vec2(36.0, 36.0))
                                            .sense(egui::Sense::click_and_drag()),
                                    )
                                } else {
                                    ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::hover()).1
                                };
                                let name_resp = ui.selectable_label(is_active || is_selected, &name);
                                if name_resp.clicked() {
                                    // Clique = só esta; Ctrl+clique = soma/
                                    // tira da seleção (p/ o painel Alinhar).
                                    let ctrl = ctx.input(|i| i.modifiers.ctrl);
                                    if ctrl {
                                        if self.selected_layers.contains(&i) {
                                            self.selected_layers.retain(|&x| x != i);
                                        } else {
                                            self.selected_layers.push(i);
                                        }
                                        self.fix_layer_selection();
                                    } else {
                                        self.active_layer = i;
                                        self.selected_layers = vec![i];
                                        self.fix_layer_selection();
                                    }
                                    self.status = format!("Camada ativa: {}.", name);
                                }
                                // Duplo clique numa camada de texto reabre o
                                // diálogo p/ editar (texto continua editável).
                                if name_resp.double_clicked() && is_text {
                                    self.active_layer = i;
                                    self.edit_active_text_layer();
                                }
                                // Marcador de camada de texto.
                                if is_text {
                                    ui.colored_label(Color32::from_rgb(0x35, 0xDD, 0xEB), "T")
                                        .on_hover_text("Camada de texto — duplo clique p/ editar");
                                }
                                // Modo de sobreposição (só quando não é Normal, como no Photoshop)
                                if blend != BlendMode::Normal {
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.colored_label(Color32::from_gray(150), blend.name());
                                    });
                                }
                                (hresp, tresp)
                            })
                        });
                        let row_rect = inner.response.rect;
                        self.layer_row_rects.push((i, row_rect));
                        let (hresp, tresp) = inner.inner.inner;
                        if !filtering && (hresp.drag_started() || tresp.drag_started()) {
                            self.layer_drag = Some(i);
                        }
                    }
                    if filtering {
                        ui.label("Filtro ativo — limpe o Tipo\npara reordenar as camadas.");
                    }
                    // Linha de inserção + destaque da camada arrastada
                    if let Some(from) = self.layer_drag {
                        if let Some(y) = ctx.input(|i| i.pointer.hover_pos()).map(|p| p.y) {
                            if let Some(line_y) = self.layer_drop_line_y(y) {
                                let x0 = self.layer_row_rects.first().map(|(_, r)| r.left()).unwrap_or(0.0);
                                let x1 = self.layer_row_rects.first().map(|(_, r)| r.right()).unwrap_or(0.0);
                                ui.painter().line_segment(
                                    [egui::Pos2::new(x0, line_y), egui::Pos2::new(x1, line_y)],
                                    egui::Stroke::new(2.0_f32, Color32::from_rgb(0xC4, 0x4A, 0xFF)),
                                );
                            }
                            if let Some((_, r)) = self.layer_row_rects.iter().find(|(idx, _)| *idx == from) {
                                ui.painter().rect_stroke(
                                    *r,
                                    1.0,
                                    egui::Stroke::new(1.0_f32, Color32::from_rgb(0xC4, 0x4A, 0xFF)),
                                    egui::StrokeKind::Middle,
                                );
                            }
                            self.layer_drag_target = self.layer_drop_target(from, y);
                        }
                    }
                    ui.separator();
                    // Barra de botões embaixo (como no Photoshop)
                    ui.horizontal(|ui| {
                        if ui.button("＋ Nova").clicked() {
                            self.add_layer();
                        }
                        if ui.button("⧉").on_hover_text("Duplicar camada").clicked() {
                            self.duplicate_layer();
                        }
                        if ui.button("🗑").on_hover_text("Excluir camada").clicked() {
                            self.delete_layer();
                        }
                        if ui.button("↑").on_hover_text("Mover para cima").clicked() {
                            self.move_layer(true);
                        }
                        if ui.button("↓").on_hover_text("Mover para baixo").clicked() {
                            self.move_layer(false);
                        }
                        if ui.button("Mesclar ↓").clicked() {
                            self.merge_down();
                        }
                        if ui.button("Achatar").clicked() {
                            self.flatten_layers();
                        }
                        // Editar texto (só p/ camada de texto).
                        let is_text_layer = self.layers.get(self.active_layer).map(|l| l.text.is_some()).unwrap_or(false);
                        if ui.add_enabled(is_text_layer, egui::Button::new("✎ Texto")).on_hover_text("Editar o texto da camada ativa").clicked() {
                            self.edit_active_text_layer();
                        }
                    });
                    ui.separator();
                    // Prévia da camada ativa (a imagem dela, maior)
                    if !self.layers.is_empty() {
                        let idx = self.active_layer.min(self.layers.len() - 1);
                        ui.colored_label(Color32::from_rgb(0x8B, 0x35, 0xC8), "PRÉVIA DA CAMADA ATIVA");
                        if let Some(tex) = &self.layer_preview_tex {
                            let (lw, lh) = (self.layers[idx].image.width(), self.layers[idx].image.height());
                            egui::Frame::new()
                                .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(0x48, 0x48, 0x48)))
                                .inner_margin(egui::Margin::same(2))
                                .show(ui, |ui| {
                                    ui.add(egui::Image::new(tex).max_size(egui::vec2(200.0, 140.0)));
                                });
                            ui.label(format!("{} — {}x{} px", self.layers[idx].name, lw, lh));
                        }
                        ui.label("Camada ativa:");
                        let mut name = self.layers[idx].name.clone();
                        if ui.text_edit_singleline(&mut name).changed() {
                            self.layers[idx].name = name;
                        }
                        ui.label(format!("{} camada(s) — a de cima desenha por último.", n));
                    }
                }
            }
        });
        // Soltar o botão do mouse confirma o arrastar de camada.
        if let Some(from) = self.layer_drag {
            if ctx.input(|i| i.pointer.any_released()) {
                if let Some(to) = self.layer_drag_target {
                    if to != from {
                        self.reorder_layer(from, to);
                    }
                }
                self.layer_drag = None;
                self.layer_drag_target = None;
            }
        }
    }
}
