//! Interfaz táctil para Android: navegación inferior, cuadrícula a dos
//! columnas, visor inmersivo con gestos y hojas de ajustes.
//!
//! Reutiliza toda la lógica de [`super::FemApp`] (búsqueda, favoritas,
//! E-Hentai, guardado…); aquí solo cambia *cómo se pinta y se toca*.

use std::time::Duration;

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Id, Key, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};

use super::{Fase, FemApp, GAP, Tab, card_bg};
use crate::booru::{Rating, Sort, Source};

const NAV_H: f32 = 66.0;
const HDR_H: f32 = 108.0;
const TOQUE: f32 = 48.0;

/// Secciones de la barra inferior.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Sec {
    #[default]
    Feed,
    Buscar,
    Favoritas,
    Colecciones,
    Perfil,
}

impl Sec {
    fn icono(self) -> &'static str {
        match self {
            Sec::Feed => "🏠",
            Sec::Buscar => "🔍",
            Sec::Favoritas => "⭐",
            Sec::Colecciones => "📚",
            Sec::Perfil => "⚙",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Sec::Feed => "Feed",
            Sec::Buscar => "Buscar",
            Sec::Favoritas => "Favoritas",
            Sec::Colecciones => "Colecciones",
            Sec::Perfil => "Perfil",
        }
    }
}

/// Estado propio de la interfaz táctil (no se guarda en disco).
pub struct Movil {
    pub sec: Sec,
    /// Barras visibles en el visor (modo cine cuando es false).
    pub barras: bool,
    /// Colección abierta dentro de su sección.
    pub coleccion: Option<String>,
    /// Filtros desplegados en Buscar.
    pub filtros: bool,
    /// Borrador de nueva colección.
    pub nueva_colec: String,
    /// Borrador de nuevos gustos/artistas.
    pub nuevo_tag: String,
    /// Posición del último toque para distinguir swipe de tap.
    pub swipe_origen: Option<Pos2>,
    /// Desplazamiento acumulado del arrastre (para el swipe de página).
    pub swipe_dx: f32,
    /// Cuándo empezó la pulsación actual y dónde (toque largo manual).
    pub presion: Option<std::time::Instant>,
    pub presion_pos: Option<Pos2>,
    /// El último toque largo ya abrió su hoja (para no abrirla dos veces
    /// ni abrir el visor al soltar).
    pub pulso_hecho: bool,
    /// Tarjeta cuya hoja de opciones está abierta (toque largo).
    pub hoja: Option<usize>,
    /// Último aviso mostrado y cuándo apareció (para que se desvanezca).
    pub status_visto: String,
    pub status_t0: Option<std::time::Instant>,
}

impl Default for Movil {
    fn default() -> Self {
        Self {
            sec: Sec::Feed,
            barras: true,
            coleccion: None,
            filtros: false,
            nueva_colec: String::new(),
            nuevo_tag: String::new(),
            swipe_origen: None,
            swipe_dx: 0.0,
            presion: None,
            presion_pos: None,
            pulso_hecho: false,
            hoja: None,
            status_visto: String::new(),
            status_t0: None,
        }
    }
}

fn chip(ui: &mut egui::Ui, texto: &str, activo: bool, accent: Color32) -> egui::Response {
    let relleno = if activo {
        accent.gamma_multiply(0.28)
    } else {
        Color32::from_rgb(38, 36, 48)
    };
    let borde = if activo {
        accent
    } else {
        Color32::from_rgb(60, 58, 74)
    };
    ui.add(
        egui::Button::new(RichText::new(texto).size(14.0).color(if activo {
            Color32::WHITE
        } else {
            Color32::from_rgb(210, 208, 220)
        }))
        .fill(relleno)
        .stroke(Stroke::new(1.0, borde))
        .corner_radius(999.0)
        .min_size(Vec2::new(0.0, 34.0)),
    )
}

impl FemApp {
    // ------------------------------------------------------------------
    // Entrada de la interfaz táctil
    // ------------------------------------------------------------------

    pub(super) fn ui_movil(&mut self, ui: &mut egui::Ui) {
        self.enter_consumed = false;
        self.drain();
        if self.busy || self.full_loading {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }
        // Mientras hay un dedo apoyado se repinta a menudo: egui solo
        // detecta el «toque largo» si sigue recibiendo fotogramas durante
        // la pulsación (si no, Android se queda quieto y no hay hoja).
        // Toque largo: se mide aquí porque egui necesita fotogramas
        // durante la pulsación (y en Android solo hay si los pedimos).
        if ui.input(|i| i.pointer.any_down()) {
            if self.movil.presion.is_none() {
                self.movil.presion = Some(std::time::Instant::now());
                self.movil.presion_pos = ui.input(|i| i.pointer.interact_pos());
                self.movil.pulso_hecho = false;
            }
            ui.ctx().request_repaint_after(Duration::from_millis(70));
        } else {
            self.movil.presion = None;
        }

        // Arranque: el splash se mantiene; la bienvenida de escritorio se
        // salta (en el móvil los ajustes están a un toque en Perfil).
        match self.fase {
            Fase::Splash => {
                ui.ctx().request_repaint_after(Duration::from_millis(33));
                self.draw_splash(ui);
                if self.splash_t0.elapsed() >= Duration::from_millis(1500) {
                    self.fase = Fase::Normal;
                    self.store.perfil.bienvenida_hecha = true;
                    self.store.save_perfil();
                }
                return;
            }
            Fase::Bienvenida => {
                self.store.perfil.bienvenida_hecha = true;
                self.store.save_perfil();
                self.fase = Fase::Normal;
            }
            Fase::Normal => {}
        }

        // Visor inmersivo a pantalla completa.
        if self.view_idx.is_some() {
            self.movil_visor(ui);
            return;
        }

        // Reparto manual del espacio: cabecera arriba, barra de secciones
        // abajo y contenido en medio. (Los paneles anidados de egui no
        // restaban altura dentro del `Ui` de eframe.)
        let full = ui.max_rect();
        let hdr_h = if matches!(self.movil.sec, Sec::Feed | Sec::Buscar) {
            HDR_H
        } else {
            0.0
        };
        let cab = Rect::from_min_max(full.left_top(), Pos2::new(full.right(), full.top() + hdr_h));
        let nav = Rect::from_min_max(
            Pos2::new(full.left(), full.bottom() - NAV_H),
            full.right_bottom(),
        );
        let contenido = Rect::from_min_max(
            Pos2::new(full.left() + 10.0, cab.bottom() + 6.0),
            Pos2::new(full.right() - 10.0, nav.top() - 4.0),
        );

        ui.painter()
            .rect_filled(full, 0.0, Color32::from_rgb(13, 12, 17));
        ui.painter()
            .rect_filled(cab, 0.0, Color32::from_rgb(24, 23, 32));
        ui.painter()
            .rect_filled(nav, 0.0, Color32::from_rgb(18, 17, 24));

        if hdr_h > 0.0 {
            ui.scope_builder(egui::UiBuilder::new().max_rect(cab), |ui| {
                self.movil_cabecera_busqueda(ui);
            });
        }
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(contenido),
            |ui| match self.movil.sec {
                Sec::Feed => self.movil_grid(ui, Modo::Feed),
                Sec::Buscar => self.movil_buscar(ui),
                Sec::Favoritas => self.movil_favoritas(ui),
                Sec::Colecciones => self.movil_colecciones(ui),
                Sec::Perfil => self.movil_perfil(ui),
            },
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(nav), |ui| {
            self.movil_nav(ui);
        });

        // Aviso flotante del estado (arriba, sin estorbar).
        self.movil_status(ui);
    }

    // ------------------------------------------------------------------
    // Navegación
    // ------------------------------------------------------------------

    fn movil_nav(&mut self, ui: &mut egui::Ui) {
        let accent = self.accent;
        egui::Frame::new()
            .fill(Color32::from_rgb(18, 17, 24))
            .inner_margin(egui::Margin::symmetric(4, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    let w = ui.available_width() / 5.0;
                    let alto = NAV_H - 10.0;
                    let actual = self.movil.sec;
                    for sec in [
                        Sec::Feed,
                        Sec::Buscar,
                        Sec::Favoritas,
                        Sec::Colecciones,
                        Sec::Perfil,
                    ] {
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(w, alto), Sense::click());
                        let activo = sec == actual;
                        let color = if activo {
                            accent
                        } else {
                            Color32::from_rgb(150, 148, 165)
                        };
                        if activo {
                            ui.painter().rect_filled(
                                rect.shrink(3.0),
                                12.0,
                                accent.gamma_multiply(0.16),
                            );
                        }
                        ui.painter().text(
                            rect.center() - Vec2::new(0.0, 10.0),
                            Align2::CENTER_CENTER,
                            sec.icono(),
                            FontId::proportional(19.0),
                            color,
                        );
                        ui.painter().text(
                            rect.center() + Vec2::new(0.0, 13.0),
                            Align2::CENTER_CENTER,
                            sec.label(),
                            FontId::proportional(10.0),
                            color,
                        );
                        if resp.clicked() && !activo {
                            self.movil_ir(sec);
                        }
                    }
                });
            });
    }

    fn movil_ir(&mut self, sec: Sec) {
        self.movil.hoja = None;
        self.movil.sec = sec;
        match sec {
            Sec::Feed => {
                if self.tab != Tab::Feed {
                    self.set_tab(Tab::Feed);
                }
            }
            Sec::Buscar => {
                if self.tab != Tab::Galeria {
                    self.set_tab(Tab::Galeria);
                }
            }
            Sec::Favoritas => {
                self.movil.coleccion = None;
                self.coleccion_activa = None;
                self.rebuild_fav_posts();
                self.set_tab(Tab::Favoritas);
            }
            Sec::Colecciones => {
                if self.tab != Tab::Favoritas {
                    self.set_tab(Tab::Favoritas);
                }
            }
            Sec::Perfil => {
                if self.tab != Tab::Perfil {
                    self.set_tab(Tab::Perfil);
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Cabecera de búsqueda + chips de fuente
    // ------------------------------------------------------------------

    fn movil_cabecera_busqueda(&mut self, ui: &mut egui::Ui) {
        let accent = self.accent;
        egui::Frame::new()
            .fill(Color32::from_rgb(24, 23, 32))
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let mut enter = false;
                    let edit = ui.add_sized(
                        Vec2::new(ui.available_width() - 58.0, 44.0),
                        egui::TextEdit::singleline(&mut self.tags)
                            .hint_text("buscar tags…")
                            .font(FontId::proportional(17.0)),
                    );
                    if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        enter = true;
                    }
                    let go = ui.add_sized(
                        Vec2::new(48.0, 44.0),
                        egui::Button::new(RichText::new("🔍").size(20.0))
                            .fill(accent.gamma_multiply(0.25))
                            .stroke(Stroke::new(1.0, accent))
                            .corner_radius(12.0),
                    );
                    if (go.clicked() || enter) && !self.tags.trim().is_empty() {
                        // Buscar siempre busca el texto escrito: se pasa a la
                        // sección Buscar para que se vean los resultados.
                        self.movil.sec = Sec::Buscar;
                        if self.tab != Tab::Galeria {
                            self.set_tab(Tab::Galeria);
                        }
                        self.user_search(0);
                    }
                });
                // Chips de fuente deslizables.
                egui::ScrollArea::horizontal()
                    .id_salt("chips_fuente")
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for s in Source::EN_COMBO {
                                if chip(ui, s.label(), self.store.perfil.fuente == s, accent)
                                    .clicked()
                                    && self.store.perfil.fuente != s
                                {
                                    self.store.perfil.fuente = s;
                                    self.store.save_perfil();
                                    if self.movil.sec == Sec::Feed {
                                        self.start_feed();
                                    } else {
                                        self.user_search(0);
                                    }
                                }
                            }
                        });
                    });
            });
    }

    // ------------------------------------------------------------------
    // Cuadrícula
    // ------------------------------------------------------------------

    fn movil_grid(&mut self, ui: &mut egui::Ui, modo: Modo) {
        let accent = self.accent;
        let count = self.active_len();
        if count == 0 {
            let texto = self.mensaje_vacio(modo);
            ui.vertical_centered(|ui| {
                ui.add_space(60.0);
                ui.label(
                    RichText::new(texto)
                        .size(18.0)
                        .color(Color32::from_rgb(170, 168, 186)),
                );
                if self.busy {
                    ui.add_space(12.0);
                    ui.add(egui::Spinner::new().size(28.0));
                }
            });
            return;
        }

        let mut abrir: Option<usize> = None;

        egui::ScrollArea::vertical()
            .id_salt("grid")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(GAP, GAP);
                let inner = ui.available_width();
                let cols = if inner >= 600.0 { 3 } else { 2 };
                let cell = ((inner - GAP * (cols - 1) as f32) / cols as f32).max(60.0);
                let rows = count.div_ceil(cols);
                for row in 0..rows {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(GAP, GAP);
                        let start = row * cols;
                        let end = (start + cols).min(count);
                        for idx in start..end {
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::new(cell, cell), Sense::hover());
                            let p = &self.active_list()[idx];
                            // Id estable por tarjeta: si dependiera del orden,
                            // egui avisaba de «rect cambió de id» al refrescar.
                            let resp = ui.interact(
                                rect,
                                egui::Id::unique(("fh_celda", p.fuente.label(), p.id)),
                                Sense::click(),
                            );
                            let is_fav = self.store.find_favorita(p.fuente, p.id).is_some();
                            super::paint_cell(
                                ui,
                                rect,
                                &resp,
                                p,
                                &self.thumbs,
                                false,
                                is_fav,
                                accent,
                            );
                            // Toque largo (650 ms sin mover el dedo):
                            // abre la hoja de opciones de esa tarjeta.
                            let pos = ui.input(|i| i.pointer.interact_pos());
                            if let (Some(t0), Some(origen), Some(pos)) =
                                (self.movil.presion, self.movil.presion_pos, pos)
                                && !self.movil.pulso_hecho
                                && t0.elapsed() >= Duration::from_millis(650)
                                && (pos - origen).length() < 22.0
                                && ui.input(|i| i.pointer.any_down())
                                && rect.contains(pos)
                            {
                                self.movil.pulso_hecho = true;
                                self.movil.hoja = Some(idx);
                            }
                            if resp.clicked() && !self.movil.pulso_hecho {
                                abrir.get_or_insert(idx);
                            }
                        }
                    });
                }
                // Paginación de la búsqueda (no del feed ni favoritas).
                if modo == Modo::Buscar {
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if self.page > 0
                            && ui
                                .add_sized(Vec2::new(120.0, 44.0), super::btn("‹ anterior"))
                                .clicked()
                        {
                            self.user_search(self.page - 1);
                        }
                        if ui
                            .add_sized(
                                Vec2::new(ui.available_width(), 44.0),
                                super::btn("más resultados ›"),
                            )
                            .clicked()
                        {
                            self.user_search(self.page + 1);
                        }
                    });
                }
            });

        if let Some(i) = abrir {
            self.movil_abrir(i);
        }
        // La hoja se repinta cada fotograma mientras esté abierta.
        if let Some(i) = self.movil.hoja {
            self.movil_hoja(i);
        }
    }

    fn mensaje_vacio(&self, modo: Modo) -> &'static str {
        match modo {
            Modo::Feed => {
                if self.busy {
                    "cargando tu feed…"
                } else {
                    "tu feed está vacío — añade gustos en Perfil"
                }
            }
            Modo::Buscar => {
                if self.busy {
                    "buscando…"
                } else {
                    "escribe un tag arriba y pulsa 🔍"
                }
            }
            Modo::Favoritas => {
                if self.busy {
                    "cargando…"
                } else {
                    "aún no tienes favoritas"
                }
            }
        }
    }

    /// Abre una tarjeta. Los vídeos no se decodifican aquí: se muestra su
    /// carátula y se ofrece abrirlos con el reproductor del teléfono.
    fn movil_abrir(&mut self, idx: usize) {
        let Some(p) = self.active_list().get(idx).cloned() else {
            return;
        };
        self.movil.hoja = None;
        self.movil.barras = true;
        if p.is_video {
            self.detener_video();
            self.view_idx = Some(idx);
            self.full_id = Some((p.fuente, p.id));
            self.zoom = 1.0;
            self.pan = Vec2::ZERO;
            self.status = "vídeo: se abrirá con el reproductor del teléfono".into();
        } else {
            self.show_post(idx);
        }
    }

    // ------------------------------------------------------------------
    // Pantalla Buscar
    // ------------------------------------------------------------------

    fn movil_buscar(&mut self, ui: &mut egui::Ui) {
        let accent = self.accent;
        // Historial reciente como chips.
        if !self.store.historial.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new("recientes").size(13.0).weak());
            let historial = self.store.historial.clone();
            egui::ScrollArea::horizontal()
                .id_salt("historial")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for h in historial.iter().take(12) {
                            if chip(ui, h, false, accent).clicked() {
                                self.tags = h.clone();
                                self.user_search(0);
                            }
                        }
                    });
                });
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if chip(ui, "filtros", self.movil.filtros, accent).clicked() {
                self.movil.filtros = !self.movil.filtros;
            }
        });
        if self.movil.filtros {
            self.movil_filtros(ui);
        }
        ui.separator();
        self.movil_grid(ui, Modo::Buscar);
    }

    fn movil_filtros(&mut self, ui: &mut egui::Ui) {
        let accent = self.accent;
        egui::Frame::new()
            .fill(card_bg())
            .inner_margin(egui::Margin::symmetric(12, 10))
            .corner_radius(14.0)
            .show(ui, |ui| {
                ui.label(RichText::new("contenido").size(13.0).weak());
                ui.horizontal_wrapped(|ui| {
                    for r in Rating::ALL {
                        if chip(ui, r.label(), self.store.perfil.contenido == r, accent).clicked() {
                            self.store.perfil.contenido = r;
                            self.store.save_perfil();
                        }
                    }
                });
                ui.label(RichText::new("orden").size(13.0).weak());
                ui.horizontal_wrapped(|ui| {
                    for o in Sort::ALL {
                        if chip(ui, o.label(), self.store.perfil.orden == o, accent).clicked() {
                            self.store.perfil.orden = o;
                            self.store.save_perfil();
                        }
                    }
                });
            });
    }

    // ------------------------------------------------------------------
    // Favoritas y colecciones
    // ------------------------------------------------------------------

    fn movil_favoritas(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("tus favoritas").size(20.0).strong());
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_sized(Vec2::new(110.0, 40.0), super::btn("refrescar"))
                    .clicked()
                {
                    self.rebuild_fav_posts();
                    self.ensure_fav_thumbs();
                }
            });
        });
        ui.add_space(6.0);
        self.movil_grid(ui, Modo::Favoritas);
    }

    fn movil_colecciones(&mut self, ui: &mut egui::Ui) {
        let accent = self.accent;
        // Dentro de una colección: su cuadrícula + volver.
        if let Some(nombre) = self.movil.coleccion.clone() {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui
                    .add_sized(Vec2::new(96.0, 40.0), super::btn("‹ volver"))
                    .clicked()
                {
                    self.movil.coleccion = None;
                    self.coleccion_activa = None;
                    self.rebuild_fav_posts();
                    self.ensure_fav_thumbs();
                }
                ui.label(RichText::new(nombre).size(19.0).strong().color(accent));
            });
            self.movil_grid(ui, Modo::Favoritas);
            return;
        }

        ui.add_space(8.0);
        ui.label(RichText::new("colecciones").size(20.0).strong());
        ui.add_space(6.0);

        let colecciones = self.store.colecciones.clone();
        if colecciones.is_empty() {
            ui.label(RichText::new("aún no hay colecciones").weak());
        }
        let mut abrir: Option<String> = None;
        let mut borrar: Option<String> = None;
        for c in colecciones {
            egui::Frame::new()
                .fill(card_bg())
                .inner_margin(egui::Margin::symmetric(14, 12))
                .corner_radius(14.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let etiqueta = format!("📚  {}   ({} elementos)", c.nombre, c.items.len());
                        if ui
                            .add_sized(
                                Vec2::new(ui.available_width() - 56.0, TOQUE),
                                egui::Button::new(RichText::new(etiqueta).size(16.0))
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE),
                            )
                            .clicked()
                        {
                            abrir = Some(c.nombre.clone());
                        }
                        if ui
                            .add_sized(
                                Vec2::new(44.0, TOQUE),
                                egui::Button::new(RichText::new("×").size(18.0)),
                            )
                            .clicked()
                        {
                            borrar = Some(c.nombre.clone());
                        }
                    });
                });
            ui.add_space(6.0);
        }
        if let Some(n) = abrir {
            self.movil.coleccion = Some(n.clone());
            self.coleccion_activa = Some(n);
            self.rebuild_fav_posts();
            self.ensure_fav_thumbs();
        }
        if let Some(n) = borrar {
            self.store.remove_coleccion(&n);
            self.status = format!("colección «{n}» eliminada");
        }

        ui.add_space(14.0);
        ui.label(RichText::new("nueva colección").size(14.0).weak());
        ui.horizontal(|ui| {
            let edit = ui.add_sized(
                Vec2::new(ui.available_width() - 96.0, 44.0),
                egui::TextEdit::singleline(&mut self.movil.nueva_colec).hint_text("nombre…"),
            );
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if ui
                .add_sized(Vec2::new(86.0, 44.0), super::btn("crear"))
                .clicked()
                || enter
            {
                let nombre = self.movil.nueva_colec.trim().to_string();
                if self.store.add_coleccion(&nombre) {
                    self.movil.nueva_colec.clear();
                    self.status = format!("colección «{nombre}» creada");
                } else if !nombre.is_empty() {
                    self.status = "esa colección ya existe".into();
                }
            }
        });
    }

    // ------------------------------------------------------------------
    // Perfil
    // ------------------------------------------------------------------

    fn movil_perfil(&mut self, ui: &mut egui::Ui) {
        let accent = self.accent;
        egui::ScrollArea::vertical()
            .id_salt("perfil")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(8.0);
                ui.label(RichText::new("perfil").size(22.0).strong());
                ui.add_space(8.0);

                // Nombre.
                ui.label(RichText::new("nombre").size(13.0).weak());
                let antes = self.store.perfil.nickname.clone();
                ui.add_sized(
                    Vec2::new(ui.available_width(), 44.0),
                    egui::TextEdit::singleline(&mut self.store.perfil.nickname)
                        .hint_text("¿cómo te llamas?"),
                );
                if self.store.perfil.nickname != antes {
                    self.store.save_perfil();
                }

                ui.add_space(12.0);
                ui.label(RichText::new("contenido").size(13.0).weak());
                ui.horizontal_wrapped(|ui| {
                    for r in Rating::ALL {
                        if chip(ui, r.label(), self.store.perfil.contenido == r, accent).clicked() {
                            self.store.perfil.contenido = r;
                            self.store.save_perfil();
                        }
                    }
                });

                ui.add_space(10.0);
                ui.label(RichText::new("fuente por defecto").size(13.0).weak());
                egui::ScrollArea::horizontal()
                    .id_salt("perfil_fuente")
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for s in Source::EN_COMBO {
                                if chip(ui, s.label(), self.store.perfil.fuente == s, accent)
                                    .clicked()
                                {
                                    self.store.perfil.fuente = s;
                                    self.store.save_perfil();
                                }
                            }
                            ui.add_space(10.0);
                        });
                    });

                ui.add_space(12.0);
                ui.label(RichText::new("tu feed").size(15.0).strong());
                ui.label(
                    RichText::new("gustos y artistas que mezclan el Feed")
                        .size(12.0)
                        .weak(),
                );
                ui.add_space(4.0);
                let gustos = self.store.perfil.gustos.clone();
                let artistas = self.store.perfil.artistas.clone();
                let mut quitar_g: Option<usize> = None;
                let mut quitar_a: Option<usize> = None;
                ui.horizontal_wrapped(|ui| {
                    for (i, t) in gustos.iter().enumerate() {
                        if chip(ui, &format!("{t}  ×"), true, accent).clicked() {
                            quitar_g = Some(i);
                        }
                    }
                    for (i, t) in artistas.iter().enumerate() {
                        if chip(ui, &format!("artista: {t}  ×"), false, accent).clicked() {
                            quitar_a = Some(i);
                        }
                    }
                });
                if let Some(i) = quitar_g {
                    self.store.perfil.gustos.remove(i);
                    self.feed_edited();
                }
                if let Some(i) = quitar_a {
                    self.store.perfil.artistas.remove(i);
                    self.feed_edited();
                }
                ui.horizontal(|ui| {
                    let edit = ui.add_sized(
                        Vec2::new(ui.available_width() - 92.0, 44.0),
                        egui::TextEdit::singleline(&mut self.movil.nuevo_tag)
                            .hint_text("tag o artista…"),
                    );
                    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if ui
                        .add_sized(Vec2::new(84.0, 44.0), super::btn("+ añadir"))
                        .clicked()
                        || enter
                    {
                        let t = self.movil.nuevo_tag.trim().to_string();
                        if !t.is_empty() && !self.store.perfil.gustos.contains(&t) {
                            self.store.perfil.gustos.push(t);
                            self.movil.nuevo_tag.clear();
                            self.feed_edited();
                        }
                    }
                });

                ui.add_space(14.0);
                ui.label(RichText::new("estadísticas").size(15.0).strong());
                ui.horizontal_wrapped(|ui| {
                    super::pill_movil(
                        ui,
                        "vistas",
                        self.store.perfil.stats.vistas.to_string(),
                        accent,
                    );
                    super::pill_movil(
                        ui,
                        "búsquedas",
                        self.store.perfil.stats.busquedas.to_string(),
                        accent,
                    );
                    super::pill_movil(
                        ui,
                        "guardadas",
                        self.store.perfil.stats.guardadas.to_string(),
                        accent,
                    );
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!("datos: {}", self.store.dir.display()))
                        .size(11.0)
                        .weak(),
                );
                ui.add_space(20.0);
            });
    }

    // ------------------------------------------------------------------
    // Visor inmersivo
    // ------------------------------------------------------------------

    fn movil_visor(&mut self, ui: &mut egui::Ui) {
        let Some(idx) = self.view_idx else {
            return;
        };
        let n = self.active_len();
        if idx >= n {
            self.close_viewer();
            return;
        }
        let p = self.active_list()[idx].clone();
        let accent = self.accent;

        // Vídeo interno (escritorio) no aplica: se corta cualquier resto.
        if self.video.is_some() {
            self.detener_video();
        }

        let area = ui.ctx().content_rect();
        ui.painter()
            .rect_filled(area, 0.0, Color32::from_rgb(4, 4, 7));
        let resp = ui.allocate_rect(area, Sense::click_and_drag());

        // ---- gestos ----
        // Pellizco.
        if let Some(mt) = ui.ctx().multi_touch() {
            if (mt.zoom_delta - 1.0).abs() > 0.001 {
                self.zoom = (self.zoom * mt.zoom_delta).clamp(1.0, 6.0);
            }
            if self.zoom > 1.0 {
                self.pan += mt.translation_delta;
            }
        }
        // Arrastre con un dedo: paneo si hay zoom; si no, candidato a swipe.
        if resp.dragged() {
            if self.movil.swipe_origen.is_none() {
                self.movil.swipe_origen = resp.interact_pointer_pos();
                self.movil.swipe_dx = 0.0;
            }
            if self.zoom > 1.0 {
                self.pan += resp.drag_delta();
            } else {
                // Se acumula: `drag_delta` solo trae el último fotograma.
                self.movil.swipe_dx += resp.drag_delta().x;
            }
        }
        if resp.drag_stopped() {
            let dx = self.movil.swipe_dx;
            let zoom = self.zoom;
            self.movil.swipe_origen = None;
            self.movil.swipe_dx = 0.0;
            if zoom <= 1.02 && dx.abs() > 56.0 {
                self.zoom = 1.0;
                self.pan = Vec2::ZERO;
                self.step(if dx < 0.0 { 1 } else { -1 });
            }
        }
        // Doble toque: acerca / vuelve.
        if resp.double_clicked() {
            if self.zoom > 1.05 {
                self.zoom = 1.0;
                self.pan = Vec2::ZERO;
            } else {
                self.zoom = 2.5;
                if let Some(pos) = resp.interact_pointer_pos() {
                    self.pan = (area.center() - pos) * (self.zoom - 1.0) * 0.6;
                }
            }
        }
        // Toque simple en el centro: mostrar/ocultar barras.
        if resp.clicked() {
            self.movil.barras = !self.movil.barras;
        }

        // ---- imagen / carátula / spinner ----
        let frame = self.zoom;
        let mut mostrar_caratula = false;
        if p.is_video {
            mostrar_caratula = true;
        } else if let Some(t) = &self.full {
            let (w, h) = (t.w as f32, t.h as f32);
            if w > 0.0 && h > 0.0 {
                let fit = (area.width() / w).min(area.height() / h) * 0.98;
                let s = fit * frame;
                let size = Vec2::new(w * s, h * s);
                let r = Rect::from_center_size(area.center() + self.pan, size);
                ui.painter().image(
                    t.handle.id(),
                    r,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        } else if self.full_loading {
            let sp =
                Rect::from_center_size(area.center() + Vec2::new(0.0, -20.0), Vec2::splat(30.0));
            ui.put(sp, egui::Spinner::new().size(30.0));
            let txt = if self.eh_clave.is_some() {
                match self.eh_total {
                    Some(t) => format!("página {}/{}…", self.eh_idx + 1, t),
                    None => format!("página {}…", self.eh_idx + 1),
                }
            } else {
                "cargando imagen…".into()
            };
            ui.painter().text(
                area.center() + Vec2::new(0.0, 22.0),
                Align2::CENTER_CENTER,
                txt,
                FontId::proportional(16.0),
                Color32::GRAY,
            );
        } else {
            mostrar_caratula = true;
        }

        if mostrar_caratula {
            if let Some(t) = self.thumbs.get(&(p.fuente, p.id)) {
                let (w, h) = (t.w as f32, t.h as f32);
                if w > 0.0 && h > 0.0 {
                    let fit = (area.width() / w).min(area.height() / h) * 0.9;
                    let size = Vec2::new(w * fit, h * fit);
                    let r = Rect::from_center_size(area.center() + Vec2::new(0.0, -30.0), size);
                    ui.painter().image(
                        t.handle.id(),
                        r,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::from_white_alpha(235),
                    );
                }
            }
            if p.is_video {
                let url = p.save_url().to_string();
                let r = Rect::from_center_size(
                    area.center() + Vec2::new(0.0, 96.0),
                    Vec2::new(240.0, 52.0),
                );
                let b = ui.put(
                    r,
                    egui::Button::new(
                        RichText::new("▶  abrir vídeo")
                            .size(17.0)
                            .color(Color32::WHITE),
                    )
                    .fill(accent.gamma_multiply(0.35))
                    .stroke(Stroke::new(1.0, accent))
                    .corner_radius(14.0),
                );
                if b.clicked() {
                    if url.is_empty() {
                        self.status = "este vídeo no tiene archivo".into();
                    } else {
                        // Se descarga en segundo plano y se abre desde la
                        // Galería: varios CDN rechazan al reproductor.
                        let _ = self.tx_view.send(crate::jobs::ViewJob::VideoFuera {
                            gen_id: self.gen_id,
                            url,
                            base: self.file_base(&p),
                        });
                        self.status = "bajando el vídeo…".into();
                    }
                }
            }
        }

        // ---- barras (modo cine) ----
        if self.movil.barras {
            self.movil_barras_visor(ui, area, &p, idx, n, accent);
        }

        // Salir por atrás (gesto del sistema) o Esc.
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            self.close_viewer();
        }

        // Mantener el spinner vivo mientras carga.
        if self.full_loading || self.eh_clave.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(120));
        }
    }

    fn movil_barras_visor(
        &mut self,
        ui: &mut egui::Ui,
        area: Rect,
        p: &crate::booru::Post,
        idx: usize,
        n: usize,
        accent: Color32,
    ) {
        // ---- barra superior ----
        let top = Rect::from_min_size(area.left_top(), Vec2::new(area.width(), 54.0));
        ui.painter()
            .rect_filled(top, 0.0, Color32::from_black_alpha(190));

        let cerrar = Rect::from_min_size(
            Pos2::new(top.left() + 6.0, top.top() + 5.0),
            Vec2::splat(44.0),
        );
        let b = ui.put(
            cerrar,
            egui::Button::new(RichText::new("×").size(20.0))
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::NONE),
        );
        let titulo = if self.eh_clave.is_some() {
            match self.eh_total {
                Some(t) => format!("#{}  ·  pág {}/{}", p.id, self.eh_idx + 1, t),
                None => format!("#{}  ·  pág {}", p.id, self.eh_idx + 1),
            }
        } else {
            format!("#{}  ·  {}/{}", p.id, idx + 1, n)
        };
        ui.painter().text(
            Pos2::new(cerrar.right() + 10.0, top.center().y),
            Align2::LEFT_CENTER,
            titulo,
            FontId::proportional(14.0),
            Color32::WHITE,
        );

        // ---- barra inferior de acciones ----
        let bar = Rect::from_min_size(
            Pos2::new(area.left(), area.bottom() - 64.0),
            Vec2::new(area.width(), 64.0),
        );
        ui.painter()
            .rect_filled(bar, 0.0, Color32::from_black_alpha(205));

        let margen = 8.0;
        let w = (bar.width() - margen * 2.0 - 8.0 * 4.0) / 5.0;
        let alto = 48.0;
        let y = bar.top() + (bar.height() - alto) / 2.0;
        let rect_de = |i: usize| {
            Rect::from_min_size(
                Pos2::new(bar.left() + margen + i as f32 * (w + 8.0), y),
                Vec2::new(w, alto),
            )
        };
        let boton = |ui: &mut egui::Ui, r: Rect, txt: &str, color: Color32| -> bool {
            ui.put(
                r,
                egui::Button::new(RichText::new(txt).size(22.0).color(color))
                    .fill(Color32::from_rgb(30, 28, 40))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(60, 58, 74)))
                    .corner_radius(12.0),
            )
            .clicked()
        };

        let es_fav = self.store.find_favorita(p.fuente, p.id).is_some();
        let mut accion: Option<Accion> = None;
        if b.clicked() {
            self.close_viewer();
            return;
        }
        if boton(ui, rect_de(0), "‹", accent) {
            accion = Some(Accion::Ant);
        }
        if boton(
            ui,
            rect_de(1),
            if es_fav { "♥" } else { "♡" },
            if es_fav {
                accent
            } else {
                Color32::from_rgb(220, 220, 230)
            },
        ) {
            accion = Some(Accion::Fav);
        }
        if boton(ui, rect_de(2), "💾", Color32::from_rgb(220, 220, 230)) {
            self.save_post(idx);
        }
        if boton(ui, rect_de(3), "⬇", Color32::from_rgb(220, 220, 230)) {
            accion = Some(Accion::Bajar);
        }
        if boton(ui, rect_de(4), "›", accent) {
            accion = Some(Accion::Sig);
        }

        match accion {
            Some(Accion::Ant) => {
                self.step(-1);
                self.zoom = 1.0;
                self.pan = Vec2::ZERO;
            }
            Some(Accion::Sig) => {
                self.step(1);
                self.zoom = 1.0;
                self.pan = Vec2::ZERO;
            }
            Some(Accion::Fav) => self.toggle_fav(idx),
            Some(Accion::Bajar) => self.eh_bajar_toggle(),
            None => {}
        }
    }

    // ------------------------------------------------------------------
    // Hoja inferior (toque largo)
    // ------------------------------------------------------------------

    fn movil_hoja(&mut self, idx: usize) {
        let Some(p) = self.active_list().get(idx).cloned() else {
            self.movil.hoja = None;
            return;
        };
        let accent = self.accent;
        let ctx = self.ctx.clone();
        let mut abrir = false;
        let mut guardar = false;
        let mut fav = false;
        let mut cerrar = false;
        let es_fav = self.store.find_favorita(p.fuente, p.id).is_some();
        // En una galería, «guardar» baja la última página leída (o la
        // portada si aún no se abrió): el botón lo dice para no confundir.
        let texto_guardar = if p.fuente == Source::EHentai {
            match self.eh_ultima.get(&p.id) {
                Some(&n) => format!("💾 guardar pág. {}", n + 1),
                None => "💾 guardar portada".into(),
            }
        } else {
            "💾 guardar".into()
        };
        egui::Window::new("opciones")
            .id(Id::unique("fh_hoja"))
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -NAV_H - 8.0))
            .resizable(false)
            .collapsible(false)
            .title_bar(false)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(28, 27, 38))
                    .corner_radius(18.0)
                    .inner_margin(egui::Margin::same(14)),
            )
            .show(&ctx, |ui| {
                ui.set_width(280.0);
                ui.label(RichText::new(format!("#{}", p.id)).size(16.0).strong());
                ui.add_space(6.0);
                if ui
                    .add_sized(Vec2::new(ui.available_width(), TOQUE), super::btn("abrir"))
                    .clicked()
                {
                    abrir = true;
                }
                if ui
                    .add_sized(
                        Vec2::new(ui.available_width(), TOQUE),
                        super::btn(if es_fav {
                            "quitar de favoritas"
                        } else {
                            "♥ favorita"
                        }),
                    )
                    .clicked()
                {
                    fav = true;
                }
                if ui
                    .add_sized(
                        Vec2::new(ui.available_width(), TOQUE),
                        super::btn(&texto_guardar),
                    )
                    .clicked()
                {
                    guardar = true;
                }
                if ui
                    .add_sized(Vec2::new(ui.available_width(), TOQUE), super::btn("cerrar"))
                    .clicked()
                {
                    cerrar = true;
                }
                let _ = accent;
            });
        if abrir {
            self.movil.hoja = None;
            self.movil_abrir(idx);
        }
        if fav {
            self.movil.hoja = None;
            self.toggle_fav(idx);
        }
        if guardar {
            self.movil.hoja = None;
            self.save_post(idx);
        }
        if cerrar {
            self.movil.hoja = None;
        }
    }

    // ------------------------------------------------------------------
    // Aviso de estado
    // ------------------------------------------------------------------

    fn movil_status(&mut self, ui: &mut egui::Ui) {
        let ahora = std::time::Instant::now();
        if self.status != self.movil.status_visto {
            self.movil.status_visto = self.status.clone();
            self.movil.status_t0 = Some(ahora);
        }
        if self.status.is_empty() {
            return;
        }
        ui.ctx().request_repaint_after(Duration::from_millis(500));
        let edad = self
            .movil
            .status_t0
            .map(|t| ahora.saturating_duration_since(t))
            .unwrap_or_default();
        if edad > Duration::from_secs(4) {
            self.status.clear();
            self.movil.status_visto.clear();
            self.movil.status_t0 = None;
            return;
        }
        let ancla = if self.view_idx.is_some() {
            (Align2::CENTER_TOP, Vec2::new(0.0, 64.0))
        } else {
            (Align2::CENTER_BOTTOM, Vec2::new(0.0, -(NAV_H + 10.0)))
        };
        egui::Area::new(Id::unique("fh_status_m"))
            .order(egui::Order::Foreground)
            .anchor(ancla.0, ancla.1)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(Color32::from_black_alpha(190))
                    .corner_radius(999.0)
                    .inner_margin(egui::Margin::symmetric(14, 6))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(&self.status)
                                .size(12.5)
                                .color(Color32::from_rgb(235, 232, 245)),
                        );
                    });
            });
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Modo {
    Feed,
    Buscar,
    Favoritas,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Accion {
    Ant,
    Sig,
    Fav,
    Bajar,
}
