//! Interfaz de FemHeaven: cuadrícula de miniaturas + visor integrado.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Key, Pos2, Rect, Response, RichText, Sense, Stroke,
    StrokeKind, Vec2,
};

use crate::booru::{Post, Rating, Source};
use crate::jobs::{self, Msg, SearchJob, ViewJob};

const ACCENT: Color32 = Color32::from_rgb(255, 105, 180);
const CELL: f32 = 190.0;
const GAP: f32 = 8.0;
const MAX_THUMBS: usize = 240;

struct Tex {
    handle: egui::TextureHandle,
    w: usize,
    h: usize,
}

pub struct FemApp {
    ctx: egui::Context,
    live_gen: Arc<AtomicU64>,
    tx_search: Sender<SearchJob>,
    tx_view: Sender<ViewJob>,
    rx: Receiver<Msg>,

    gen_id: u64,
    tags: String,
    source: Source,
    rating: Rating,
    page: usize,
    posts: Vec<Post>,
    busy: bool,
    thumbs: HashMap<u64, Tex>,

    view_idx: Option<usize>,
    zoom: f32,
    pan: Vec2,
    full: Option<Tex>,
    full_id: Option<u64>,
    full_loading: bool,
    full_bytes: Option<Vec<u8>>,

    status: String,
}

impl FemApp {
    pub fn new(cc: &eframe::CreationContext<'_>, tags: String) -> Self {
        let agent = Arc::new(
            ureq::AgentBuilder::new()
                .timeout(Duration::from_secs(30))
                .build(),
        );
        let live_gen = Arc::new(AtomicU64::new(0));
        let (tx_search, rx_search) = channel::<SearchJob>();
        let (tx_view, rx_view) = channel::<ViewJob>();
        let (tx_msg, rx_msg) = channel::<Msg>();

        let ctx = cc.egui_ctx.clone();
        jobs::spawn_search_thread(
            ctx.clone(),
            agent.clone(),
            live_gen.clone(),
            tx_msg.clone(),
            rx_search,
        );
        jobs::spawn_view_thread(ctx.clone(), agent, tx_msg, rx_view);

        cc.egui_ctx.all_styles_mut(|style| {
            style.visuals.selection.bg_fill = ACCENT;
            style.visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
            style.visuals.hyperlink_color = ACCENT;
            style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.5, ACCENT);
            style.visuals.window_fill = Color32::from_rgb(24, 22, 28);
        });

        let mut app = Self {
            ctx,
            live_gen,
            tx_search,
            tx_view,
            rx: rx_msg,
            gen_id: 0,
            tags,
            source: Source::Safebooru,
            rating: Rating::Safe,
            page: 0,
            posts: Vec::new(),
            busy: false,
            thumbs: HashMap::new(),
            view_idx: None,
            zoom: 1.0,
            pan: Vec2::ZERO,
            full: None,
            full_id: None,
            full_loading: false,
            full_bytes: None,
            status: String::from("FemHeaven listo"),
        };
        app.start_search(0);
        app
    }

    // ---------- estado / red ----------

    fn start_search(&mut self, page: usize) {
        let tags = self.tags.trim().to_string();
        if tags.is_empty() {
            self.status = "escribe al menos un tag".into();
            return;
        }
        self.gen_id = self.live_gen.fetch_add(1, Ordering::Relaxed) + 1;
        self.page = page;
        self.busy = true;
        self.view_idx = None;
        self.full = None;
        self.full_bytes = None;
        self.full_loading = false;
        self.status = format!(
            "buscando «{tags}» en {} · {} …",
            self.source.label(),
            self.rating.label()
        );
        let job = SearchJob::Fetch {
            gen_id: self.gen_id,
            source: self.source,
            tags,
            page,
            rating: self.rating,
        };
        if self.tx_search.send(job).is_err() {
            self.status = "el hilo de búsqueda ha muerto".into();
        }
    }

    fn drain(&mut self) {
        let debug = std::env::var_os("FH_DEBUG").is_some();
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Posts { gen_id, posts } if gen_id == self.gen_id => {
                    self.busy = false;
                    let n = posts.len();
                    if debug {
                        eprintln!("[fh] posts: {n} (página {})", self.page + 1);
                    }
                    self.posts = posts;
                    self.status = if n == 0 {
                        "sin resultados — prueba otros tags".into()
                    } else {
                        format!("{n} resultados · página {}", self.page + 1)
                    };
                    self.evict_thumbs();
                }
                Msg::Thumb { gen_id, id, image } if gen_id == self.gen_id => {
                    if debug {
                        eprintln!("[fh] miniatura #{} lista", id);
                    }
                    let (w, h) = (image.width() as usize, image.height() as usize);
                    let ci = egui::ColorImage::from_rgba_unmultiplied([w, h], image.as_raw());
                    let handle = self.ctx.load_texture(
                        format!("thumb-{id}"),
                        ci,
                        egui::TextureOptions::LINEAR,
                    );
                    self.thumbs.insert(id, Tex { handle, w, h });
                }
                Msg::Full {
                    gen_id,
                    id,
                    image,
                    bytes,
                } if gen_id == self.gen_id && self.full_id == Some(id) => {
                    let (w, h) = (image.width() as usize, image.height() as usize);
                    let ci = egui::ColorImage::from_rgba_unmultiplied([w, h], image.as_raw());
                    let handle = self.ctx.load_texture(
                        format!("full-{id}"),
                        ci,
                        egui::TextureOptions::LINEAR,
                    );
                    self.full = Some(Tex { handle, w, h });
                    self.full_bytes = Some(bytes);
                    self.full_loading = false;
                }
                Msg::Saved { gen_id, path } if gen_id == self.gen_id => {
                    if debug {
                        eprintln!("[fh] guardada: {path}");
                    }
                    self.status = path;
                }
                Msg::Fail { gen_id, msg } if gen_id == self.gen_id => {
                    eprintln!("[fh] error: {msg}");
                    self.status = format!("error: {msg}");
                    self.busy = false;
                    self.full_loading = false;
                }
                _ => {} // mensajes de generaciones antiguas
            }
        }
    }

    fn evict_thumbs(&mut self) {
        if self.thumbs.len() <= MAX_THUMBS {
            return;
        }
        let keep: HashSet<u64> = self
            .posts
            .iter()
            .map(|p| p.id)
            .chain(self.full_id)
            .collect();
        self.thumbs.retain(|id, _| keep.contains(id));
    }

    // ---------- visor ----------

    fn show_post(&mut self, idx: usize) {
        self.view_idx = Some(idx);
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
        self.full = None;
        self.full_bytes = None;
        self.full_id = None;
        self.full_loading = false;
        let Some(p) = self.posts.get(idx) else {
            return;
        };
        self.full_id = Some(p.id);
        if p.is_video || p.view.is_empty() {
            self.status = if p.is_video {
                format!("#{} es vídeo (M2 lo reproducirá)", p.id)
            } else {
                format!("#{} sin imagen", p.id)
            };
            return;
        }
        self.full_loading = true;
        self.status = format!("cargando #{}…", p.id);
        let job = ViewJob::View {
            gen_id: self.gen_id,
            id: p.id,
            url: p.view.clone(),
        };
        let _ = self.tx_view.send(job);
    }

    fn step(&mut self, delta: i32) {
        let n = self.posts.len() as i32;
        if n == 0 {
            return;
        }
        let cur = self.view_idx.unwrap_or(0) as i32;
        let next = (cur + delta).rem_euclid(n) as usize;
        self.show_post(next);
    }

    fn close_viewer(&mut self) {
        self.view_idx = None;
        self.full = None;
        self.full_bytes = None;
        self.full_id = None;
        self.full_loading = false;
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
    }

    // ---------- guardado ----------

    fn file_base(&self, p: &Post) -> String {
        let src = self.source.label().to_ascii_lowercase().replace('.', "");
        let tags: Vec<String> = p
            .tags
            .split_whitespace()
            .take(3)
            .map(|t| {
                t.chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '-' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect()
            })
            .collect();
        let mut base = format!("{src}_{}", p.id);
        if !tags.is_empty() {
            let extra = tags.join("_");
            base.push('_');
            base.push_str(&extra.chars().take(50).collect::<String>());
        }
        base
    }

    fn save_post(&mut self, idx: usize) {
        let Some(p) = self.posts.get(idx).cloned() else {
            return;
        };
        let base = self.file_base(&p);
        if p.save_url().is_empty() {
            self.status = format!("{}: sin archivo", p.id);
            return;
        }
        if self.full_id == Some(p.id)
            && let Some(bytes) = self.full_bytes.clone()
        {
            match jobs::write_picture(&bytes, &base) {
                Ok(msg) => self.status = msg,
                Err(e) => self.status = format!("error al guardar: {e:#}"),
            }
            return;
        }
        let job = ViewJob::Save {
            gen_id: self.gen_id,
            url: p.save_url().to_string(),
            base,
        };
        if self.tx_view.send(job).is_ok() {
            self.status = format!("descargando #{} para guardar…", p.id);
        }
    }

    // ---------- barra superior ----------

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(6.0);

            let src = egui::ComboBox::from_label("fuente:")
                .selected_text(self.source.label())
                .show_ui(ui, |ui| {
                    for s in Source::ALL {
                        ui.selectable_value(&mut self.source, s, s.label());
                    }
                });
            if src.response.changed() {
                self.start_search(0);
            }

            let rat = egui::ComboBox::from_label("contenido:")
                .selected_text(self.rating.label())
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.rating, Rating::Safe, "solo seguro");
                    ui.selectable_value(&mut self.rating, Rating::All, "todo");
                });
            if rat.response.changed() {
                self.start_search(0);
            }

            let te = ui.add(
                egui::TextEdit::singleline(&mut self.tags)
                    .hint_text("femboy · anime · …")
                    .desired_width(280.0),
            );
            if te.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                self.start_search(0);
            }
            if ui.button("Buscar").clicked() {
                self.start_search(0);
            }

            if ui.button("<").clicked() && self.page > 0 {
                self.start_search(self.page - 1);
            }
            if ui.button(">").clicked() {
                self.start_search(self.page + 1);
            }
            ui.label(format!("pág {}", self.page + 1));

            if self.busy {
                ui.add(egui::Spinner::new());
            }
            if self.view_idx.is_some() && ui.button("cuadrícula").clicked() {
                self.close_viewer();
            }
        });
    }

    // ---------- barra inferior ----------

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            let status = self.status.clone();
            ui.label(RichText::new(status).color(ACCENT).strong());
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let hint = if self.view_idx.is_some() {
                    "← → imagen · rueda zoom · arrastrar · S guardar · r reset · Esc vuelve"
                } else {
                    "clic abrir · clic der guardar · Enter buscar · destino ~/Pictures/FemHeaven"
                };
                ui.label(RichText::new(hint).weak());
            });
        });
    }

    // ---------- cuadrícula ----------

    fn draw_grid(&mut self, ui: &mut egui::Ui) {
        if self.posts.is_empty() {
            let text = if self.busy {
                "buscando…"
            } else {
                "sin nada que mostrar — escribe un tag arriba"
            };
            let rect = ui.available_rect_before_wrap();
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(18.0),
                Color32::GRAY,
            );
            ui.allocate_rect(rect, Sense::hover());
            return;
        }

        let cols = (((ui.available_width() + GAP) / (CELL + GAP)) as usize).max(1);
        let mut opened: Option<usize> = None;
        let mut saved: Option<usize> = None;

        ui.spacing_mut().item_spacing = Vec2::new(GAP, GAP);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (row_i, row) in self.posts.chunks(cols).enumerate() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(GAP, GAP);
                        for (col_i, p) in row.iter().enumerate() {
                            let idx = row_i * cols + col_i;
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(CELL, CELL), Sense::click());
                            paint_cell(ui, rect, &resp, p, &self.thumbs);
                            if resp.clicked() {
                                opened = Some(idx);
                            }
                            if resp.secondary_clicked() {
                                saved = Some(idx);
                            }
                            let tags_short: String = p.tags.chars().take(150).collect();
                            let dims = if p.width > 0 && p.height > 0 {
                                format!(" · {}x{}", p.width, p.height)
                            } else {
                                String::new()
                            };
                            resp.on_hover_text(format!(
                                "#{id} · {score} pts{dims}\n{tags_short}\n\nclic: abrir · clic der: guardar",
                                id = p.id,
                                score = p.score,
                            ));
                        }
                    });
                }
            });

        if let Some(i) = opened {
            self.show_post(i);
        }
        if let Some(i) = saved {
            self.save_post(i);
        }
    }

    // ---------- visor ----------

    fn draw_viewer(&mut self, ui: &mut egui::Ui) {
        let Some(idx) = self.view_idx else {
            return;
        };
        if idx >= self.posts.len() {
            self.close_viewer();
            return;
        }
        let p = self.posts[idx].clone();
        let n = self.posts.len();

        let area = ui.available_rect_before_wrap();
        ui.painter()
            .rect_filled(area, 0.0, Color32::from_rgb(6, 6, 9));
        let resp = ui.allocate_rect(area, Sense::click_and_drag());

        // imagen
        if let Some(t) = &self.full {
            let (w, h) = (t.w as f32, t.h as f32);
            if w > 0.0 && h > 0.0 {
                let fit = (area.width() / w).min(area.height() / h) * 0.94;
                let s = fit * self.zoom;
                let size = Vec2::new(w * s, h * s);
                let r = Rect::from_center_size(area.center() + self.pan, size);
                ui.painter().rect_filled(
                    r.translate(Vec2::new(5.0, 5.0)),
                    0.0,
                    Color32::from_black_alpha(100),
                );
                ui.painter().image(
                    t.handle.id(),
                    r,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        } else if p.is_video {
            ui.painter().text(
                area.center(),
                Align2::CENTER_CENTER,
                "[ vídeo ]\nM2 lo reproducirá aquí",
                FontId::proportional(22.0),
                Color32::GRAY,
            );
        } else if self.full_loading {
            let sp =
                Rect::from_center_size(area.center() + Vec2::new(0.0, -24.0), Vec2::splat(24.0));
            ui.put(sp, egui::Spinner::new());
            ui.painter().text(
                area.center() + Vec2::new(0.0, 20.0),
                Align2::CENTER_CENTER,
                "cargando imagen…",
                FontId::proportional(16.0),
                Color32::GRAY,
            );
        } else {
            ui.painter().text(
                area.center(),
                Align2::CENTER_CENTER,
                "sin imagen",
                FontId::proportional(16.0),
                Color32::GRAY,
            );
        }

        // teclado
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            self.close_viewer();
            return;
        }
        if ui.input(|i| i.key_pressed(Key::ArrowRight)) {
            self.step(1);
            return;
        }
        if ui.input(|i| i.key_pressed(Key::ArrowLeft)) {
            self.step(-1);
            return;
        }
        if ui.input(|i| i.key_pressed(Key::S)) {
            self.save_post(idx);
        }
        if ui.input(|i| i.key_pressed(Key::Minus)) {
            self.zoom = (self.zoom * 0.8).clamp(0.1, 16.0);
        }
        if ui.input(|i| i.key_pressed(Key::Equals) || i.key_pressed(Key::Plus)) {
            self.zoom = (self.zoom * 1.25).clamp(0.1, 16.0);
        }
        if ui.input(|i| i.key_pressed(Key::Num0) || i.key_pressed(Key::R)) {
            self.zoom = 1.0;
            self.pan = Vec2::ZERO;
        }

        // rueda y arrastre
        if resp.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            if scroll != 0.0 {
                self.zoom = (self.zoom * (1.0 + scroll * 0.0025)).clamp(0.1, 16.0);
            }
            if (pinch - 1.0).abs() > 0.001 {
                self.zoom = (self.zoom * pinch).clamp(0.1, 16.0);
            }
        }
        if resp.dragged() {
            self.pan += resp.drag_delta();
        }

        // HUD inferior
        let bar_h = 24.0;
        let bar = Rect::from_min_size(
            Pos2::new(area.left(), area.bottom() - bar_h),
            Vec2::new(area.width(), bar_h),
        );
        ui.painter()
            .rect_filled(bar, 0.0, Color32::from_black_alpha(170));
        let tags_short: String = p.tags.chars().take(60).collect();
        let info = format!(
            " {i}/{n} · #{id} · zoom {z:.0}% · {tags}",
            i = idx + 1,
            n = n,
            id = p.id,
            z = self.zoom * 100.0,
            tags = tags_short,
        );
        ui.painter().text(
            Pos2::new(bar.left() + 10.0, bar.center().y),
            Align2::LEFT_CENTER,
            info,
            FontId::proportional(13.0),
            Color32::LIGHT_GRAY,
        );
    }
}

fn paint_cell(ui: &egui::Ui, rect: Rect, resp: &Response, p: &Post, thumbs: &HashMap<u64, Tex>) {
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 6.0, Color32::from_rgb(20, 20, 26));
    match thumbs.get(&p.id) {
        Some(t) if t.w > 0 && t.h > 0 => {
            let (w, h) = (t.w as f32, t.h as f32);
            let s = (rect.width() / w).min(rect.height() / h);
            let size = Vec2::new(w * s, h * s);
            let r = Rect::from_center_size(rect.center(), size);
            painter.image(
                t.handle.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        _ => {
            let ph = if p.is_video { "[ video ]" } else { "…" };
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                ph,
                FontId::proportional(18.0),
                Color32::from_rgb(85, 85, 95),
            );
        }
    }
    // barra inferior con id y puntaje
    let bh = 15.0;
    let b = Rect::from_min_size(
        Pos2::new(rect.left(), rect.bottom() - bh),
        Vec2::new(rect.width(), bh),
    );
    painter.rect_filled(b, 0.0, Color32::from_black_alpha(150));
    painter.text(
        Pos2::new(b.left() + 5.0, b.center().y),
        Align2::LEFT_CENTER,
        format!("#{}  {} pts", p.id, p.score),
        FontId::proportional(10.5),
        Color32::from_rgb(215, 215, 225),
    );
    if resp.hovered() {
        painter.rect_stroke(rect, 6.0, Stroke::new(2.0, ACCENT), StrokeKind::Outside);
    }
}

impl eframe::App for FemApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.drain();
        if self.busy || self.full_loading {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }

        egui::Panel::top("top").show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("bottom").show(ui, |ui| self.status_bar(ui));
        egui::CentralPanel::default().show(ui, |ui| {
            if self.view_idx.is_some() {
                self.draw_viewer(ui);
            } else {
                self.draw_grid(ui);
            }
        });
    }
}
