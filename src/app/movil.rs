//! Interfaz táctil para Android: navegación inferior, cuadrícula a dos
//! columnas, visor inmersivo con gestos y hojas de ajustes.
//!
//! Reutiliza toda la lógica de [`super::FemApp`] (búsqueda, favoritas,
//! E-Hentai, guardado…); aquí solo cambia *cómo se pinta y se toca*.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Id, Key, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};

use super::{Fase, FemApp, GAP, Tab, card_bg};
use crate::booru::{Rating, Sort, Source};
use crate::data::Lectura;

const NAV_H: f32 = 66.0;
const HDR_H: f32 = 108.0;
const TOQUE: f32 = 48.0;
/// Ancho (desde el borde izquierdo) en el que empieza el gesto de «atrás».
const EDGE_ATRAS: f32 = 26.0;

/// Colores de acento que se pueden elegir en el perfil.
const ACENTOS: [(&str, &str); 6] = [
    ("#FF69B4", "rosa"),
    ("#B58CFF", "violeta"),
    ("#6CD8FF", "cian"),
    ("#7CF0C0", "menta"),
    ("#FFC46B", "ámbar"),
    ("#FF7C8A", "coral"),
];
/// Fondos disponibles (los mismos que entiende el escritorio).
const FONDOS: [(&str, &str); 3] = [
    ("oscuro", "oscuro"),
    ("medianoche", "medianoche"),
    ("negro", "negro"),
];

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
    /// Hoja modal de ajustes abierta (selector de una opción del perfil).
    pub ajuste: Option<Ajuste>,
    /// Generación de la cuadrícula: al buscar o cambiar de feed sube y
    /// el scroll vuelve arriba (cada sección conserva el suyo).
    pub grid_gen: u64,
    /// Origen del dedo para el gesto de «atrás» desde el borde.
    pub edge_origen: Option<Pos2>,
    /// Tarjeta cuyas colecciones se están eligiendo (sub-hoja).
    pub hoja_colec: Option<usize>,
    /// Borrador de colección dentro de la sub-hoja.
    pub nueva_colec_hoja: String,
    /// Página seleccionada en el modo tira (para guardar esa y no la primera).
    pub tira_sel: Option<usize>,
    /// Página a la que hay que saltar al abrir la tira (continuar leyendo).
    pub tira_salto: Option<usize>,
    /// Hasta cuándo se reaplica ese salto: mientras las imágenes de
    /// alrededor llegan y cambian de alto, el destino se queda fijo.
    pub tira_pin: Option<Instant>,
    /// Tamaño de la caché leído al abrir «datos» (bytes).
    pub cache_bytes: Option<u64>,
    /// Firma de las galerías de «seguir leyendo» ya pedidas (miniaturas).
    pub progreso_firma: String,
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
            ajuste: None,
            grid_gen: 0,
            edge_origen: None,
            hoja_colec: None,
            nueva_colec_hoja: String::new(),
            tira_sel: None,
            tira_salto: None,
            tira_pin: None,
            cache_bytes: None,
            progreso_firma: String::new(),
            status_visto: String::new(),
            status_t0: None,
        }
    }
}

/// Selector modal de los ajustes del perfil (estilo hoja de Android).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ajuste {
    Contenido,
    Fuente,
    Lectura,
    Nombre,
}

impl Ajuste {
    fn titulo(self) -> &'static str {
        match self {
            Ajuste::Contenido => "contenido",
            Ajuste::Fuente => "fuente por defecto",
            Ajuste::Lectura => "modo del visor",
            Ajuste::Nombre => "tu nombre",
        }
    }
}

/// Cuántas páginas de la ventana de lectura ya están listas de cuántas
/// hacen falta. `None` cuando no queda nada por llegar (o no es una
/// galería). Las que fallaron cuentan como terminadas: su hueco ya
/// ofrece reintentar.
fn carga_ventana(app: &FemApp) -> Option<(usize, usize)> {
    if app.eh_clave.is_none() || app.eh_urls.is_empty() {
        return None;
    }
    let idx = app.eh_idx;
    let fin = (idx + super::EH_ADELANTE + 1).min(app.eh_urls.len());
    if fin <= idx {
        return None;
    }
    let listas = (idx..fin)
        .filter(|i| {
            app.eh_cache.contains_key(i) || app.eh_visible == Some(*i) || app.eh_fallos.contains(i)
        })
        .count();
    let total = fin - idx;
    (listas < total).then_some((listas, total))
}

/// Asita de arrastre en la parte de arriba de las hojas: en el móvil
/// señala que se pueden cerrar deslizando (aquí basta con tocar).
fn asa(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(36.0, 4.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(r, 2.0, Color32::from_rgb(66, 64, 80));
    ui.add_space(2.0);
}

/// Degradado vertical negro (para las barras del visor: se funden con la
/// imagen en vez de cortarla con un rectángulo plano).
fn degradado(painter: &egui::Painter, rect: Rect, arriba: u8, abajo: u8) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let mut m = egui::Mesh::default();
    m.colored_vertex(rect.left_top(), Color32::from_black_alpha(arriba));
    m.colored_vertex(rect.right_top(), Color32::from_black_alpha(arriba));
    m.colored_vertex(rect.right_bottom(), Color32::from_black_alpha(abajo));
    m.colored_vertex(rect.left_bottom(), Color32::from_black_alpha(abajo));
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(m));
}

/// Toca o arrastra sobre la zona de progreso: devuelve la página elegida.
fn zona_progreso(ui: &egui::Ui, zona: Rect, total: usize) -> Option<usize> {
    if total == 0 || zona.width() <= 0.0 {
        return None;
    }
    let (clic, abajo, origen, pos) = ui.input(|i| {
        (
            i.pointer.primary_clicked(),
            i.pointer.primary_down(),
            i.pointer.press_origin(),
            i.pointer.interact_pos(),
        )
    });
    let dentro = |p: Pos2| zona.contains(p);
    let activo = clic || (abajo && origen.is_some_and(dentro));
    let pos = pos.filter(|p| dentro(*p))?;
    if !activo {
        return None;
    }
    let f = ((pos.x - zona.left()) / zona.width()).clamp(0.0, 1.0);
    Some(((f * total as f32) as usize).min(total - 1))
}

/// Corta un título en dos líneas de `max` caracteres, sin partir palabras.
fn dos_lineas(texto: &str, max: usize) -> (String, String) {
    let mut l1 = String::new();
    let mut l2 = String::new();
    for w in texto.split_whitespace() {
        if l2.is_empty() && l1.chars().count() + w.chars().count() < max {
            if !l1.is_empty() {
                l1.push(' ');
            }
            l1.push_str(w);
        } else if l2.chars().count() + w.chars().count() < max {
            if !l2.is_empty() {
                l2.push(' ');
            }
            l2.push_str(w);
        } else {
            break;
        }
    }
    if l2.is_empty() && texto.chars().count() > max && l1.is_empty() {
        l1 = texto.chars().take(max).collect();
    }
    (l1, l2)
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

/// Tarjeta de ajustes con un título pequeño en acento y filas dentro.
fn tarjeta_ajustes(
    ui: &mut egui::Ui,
    titulo: &str,
    accent: Color32,
    contenido: impl FnOnce(&mut egui::Ui),
) {
    ui.add_space(14.0);
    ui.label(
        RichText::new(titulo.to_uppercase())
            .size(11.0)
            .strong()
            .color(accent.gamma_multiply(0.9)),
    );
    ui.add_space(5.0);
    egui::Frame::new()
        .fill(card_bg())
        .corner_radius(16.0)
        .inner_margin(egui::Margin::symmetric(12, 2))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
            // Todas las tarjetas ocupan el ancho completo, aunque su
            // contenido (p. ej. las píldoras de estadísticas) sea menor.
            ui.set_min_width(ui.available_width());
            contenido(ui);
        });
}

/// Fila de ajustes estilo Android: etiqueta a la izquierda, valor en
/// acento y «›» a la derecha, con una línea fina de separación.
fn fila_ajuste(
    ui: &mut egui::Ui,
    etiqueta: &str,
    valor: &str,
    accent: Color32,
    flecha: bool,
    ultima: bool,
) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 54.0), Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(
            rect.shrink2(Vec2::new(0.0, 3.0)),
            10.0,
            Color32::from_white_alpha(8),
        );
    }
    p.text(
        Pos2::new(rect.left() + 4.0, rect.center().y),
        Align2::LEFT_CENTER,
        etiqueta,
        FontId::proportional(16.0),
        Color32::from_rgb(236, 234, 244),
    );
    if !valor.is_empty() {
        p.text(
            Pos2::new(rect.right() - 22.0, rect.center().y),
            Align2::RIGHT_CENTER,
            valor,
            FontId::proportional(14.0),
            accent,
        );
    }
    if flecha {
        p.text(
            Pos2::new(rect.right() - 4.0, rect.center().y),
            Align2::RIGHT_CENTER,
            "›",
            FontId::proportional(19.0),
            Color32::from_rgb(120, 118, 138),
        );
    }
    if !ultima {
        p.line_segment(
            [
                Pos2::new(rect.left() + 4.0, rect.bottom() - 0.5),
                Pos2::new(rect.right() - 4.0, rect.bottom() - 0.5),
            ],
            Stroke::new(1.0, Color32::from_rgb(46, 44, 58)),
        );
    }
    resp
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

        // Atrás: tecla física (winit la mapea a BrowserBack) o gesto desde
        // el borde izquierdo (el gesto del sistema no llega a la capa nativa).
        if ui.input(|i| i.key_pressed(Key::BrowserBack)) {
            self.movil_atras();
        }
        let (pressed, released, pos) = ui.input(|i| {
            (
                i.pointer.any_pressed(),
                i.pointer.any_released(),
                i.pointer.latest_pos(),
            )
        });
        if pressed {
            self.movil.edge_origen = ui.input(|i| i.pointer.press_origin());
        }
        if released && let (Some(o), Some(p)) = (self.movil.edge_origen.take(), pos) {
            let dx = p.x - o.x;
            let dy = (p.y - o.y).abs();
            if o.x <= EDGE_ATRAS && dx >= 90.0 && dx > dy * 1.6 {
                self.movil_atras();
            }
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
                let base = ui.max_rect();
                let w = (base.width() - 8.0) / 5.0;
                let alto = NAV_H - 10.0;
                // Píldora que se desliza al cambiar de sección en vez de
                // saltar de golpe.
                let objetivo = match self.movil.sec {
                    Sec::Feed => 0.0,
                    Sec::Buscar => 1.0,
                    Sec::Favoritas => 2.0,
                    Sec::Colecciones => 3.0,
                    Sec::Perfil => 4.0,
                } * w;
                let x = ui.ctx().animate_value_with_time(
                    egui::Id::unique("fh_nav_pill"),
                    objetivo,
                    0.16,
                );
                let pildora = Rect::from_min_size(
                    Pos2::new(base.left() + 4.0 + x, base.top() + 5.0),
                    Vec2::new(w - 6.0, alto),
                );
                ui.painter()
                    .rect_filled(pildora, 13.0, accent.gamma_multiply(0.16));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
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

    /// «Atrás» dentro de la app: cierra lo que esté abierto, de dentro
    /// hacia fuera. En la raíz (Feed) no hace nada y Android sale solo.
    fn movil_atras(&mut self) {
        if let Some(idx) = self.movil.hoja_colec.take() {
            // De la lista de colecciones se vuelve a la hoja de opciones.
            self.movil.hoja = Some(idx);
            return;
        }
        if self.movil.hoja.take().is_some() {
            return;
        }
        if self.movil.ajuste.take().is_some() {
            return;
        }
        if self.view_idx.is_some() {
            self.close_viewer();
            return;
        }
        if self.movil.coleccion.take().is_some() {
            self.coleccion_activa = None;
            self.rebuild_fav_posts();
            self.ensure_fav_thumbs();
            return;
        }
        if self.movil.sec != Sec::Feed {
            self.movil_ir(Sec::Feed);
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
                    let es_enlace = super::enlace_eh(&self.tags).is_some();
                    let edit = ui.add_sized(
                        Vec2::new(ui.available_width() - 58.0, 44.0),
                        egui::TextEdit::singleline(&mut self.tags)
                            .hint_text(if es_enlace {
                                "enlace de E-Hentai: pulsa ↗"
                            } else {
                                "buscar tags…"
                            })
                            .font(FontId::proportional(17.0)),
                    );
                    if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        enter = true;
                    }
                    let go = ui.add_sized(
                        Vec2::new(48.0, 44.0),
                        egui::Button::new(
                            RichText::new(if es_enlace { "↗" } else { "🔍" }).size(20.0),
                        )
                        .fill(accent.gamma_multiply(0.25))
                        .stroke(Stroke::new(1.0, accent))
                        .corner_radius(12.0),
                    );
                    if (go.clicked() || enter) && es_enlace {
                        // Un enlace pegado abre esa galería directamente.
                        self.abrir_enlace();
                    } else if (go.clicked() || enter) && !self.tags.trim().is_empty() {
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
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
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

        // Se guarda la identidad (fuente + id), no el índice: si el
        // listado se refresca entre el fotograma que pinta la tarjeta y
        // el toque, el índice abriría otra galería.
        let mut abrir: Option<(Source, u64)> = None;
        let mut abrio = false;

        egui::ScrollArea::vertical()
            .id_salt(("grid", modo, self.movil.grid_gen))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if modo == Modo::Feed && self.movil_seguir_leyendo(ui) {
                    // Se abrió una galería: la lista activa ya no es esta.
                    abrio = true;
                    return;
                }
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
                            let pid = (p.fuente, p.id);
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
                                abrir.get_or_insert(pid);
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

        if abrio {
            return;
        }
        if let Some((fuente, id)) = abrir {
            self.movil_abrir_id(fuente, id);
        }
        // La hoja se repinta cada fotograma mientras esté abierta.
        if let Some(i) = self.movil.hoja_colec {
            self.movil_hoja_colec(i);
        } else if let Some(i) = self.movil.hoja {
            self.movil_hoja(i);
        }
    }

    // ------------------------------------------------------------------
    // «Seguir leyendo»: carrusel en el Feed
    // ------------------------------------------------------------------

    /// Carrusel horizontal con las galerías a medio leer. Tocar una la
    /// reabre por la página exacta; la × la quita de la lista.
    /// Devuelve `true` si se ha abierto una galería (entonces la
    /// cuadrícula no debe dibujarse: la lista activa ya es otra).
    fn movil_seguir_leyendo(&mut self, ui: &mut egui::Ui) -> bool {
        if self.store.lecturas.is_empty() {
            return false;
        }
        self.ensure_lecturas_thumbs();
        let accent = self.accent;
        let lecturas: Vec<crate::data::Progreso> =
            self.store.lecturas.iter().take(12).cloned().collect();
        // Se guarda la lectura entera, no su índice: el orden del carrusel
        // puede cambiar entre el frame que dibuja y el que recibe el toque.
        let mut abrir: Option<crate::data::Progreso> = None;
        let mut olvidar: Option<crate::data::Progreso> = None;

        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("⏵  seguir leyendo")
                    .size(13.0)
                    .strong()
                    .color(Color32::from_rgb(196, 192, 212)),
            );
        });
        ui.add_space(5.0);
        egui::ScrollArea::horizontal()
            .id_salt("fh_seguir")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for l in &lecturas {
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(118.0, 178.0), Sense::click());
                        let p = ui.painter().with_clip_rect(rect);
                        p.rect_filled(rect, 13.0, Color32::from_rgb(27, 26, 36));
                        let img = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 112.0));
                        match self.thumbs.get(&(l.fuente, l.id)) {
                            Some(t) => {
                                p.image(
                                    t.handle.id(),
                                    img,
                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            }
                            None => {
                                let t = ui.ctx().input(|i| i.time) as f32;
                                let pulso = 0.5 + 0.5 * (t * 2.2).sin();
                                p.rect_filled(
                                    img,
                                    0.0,
                                    Color32::from_rgb(33, 31, 44)
                                        .gamma_multiply(0.35 + 0.5 * pulso),
                                );
                            }
                        }
                        // Velo para que el texto no se pelee con la imagen.
                        p.rect_filled(
                            Rect::from_min_max(
                                Pos2::new(rect.left(), rect.top() + 92.0),
                                Pos2::new(rect.right(), rect.top() + 112.0),
                            ),
                            0.0,
                            Color32::from_black_alpha(110),
                        );
                        let (l1, l2) = dos_lineas(&l.titulo, 19);
                        let color = Color32::from_rgb(232, 229, 242);
                        p.text(
                            Pos2::new(rect.left() + 8.0, rect.top() + 118.0),
                            Align2::LEFT_TOP,
                            &l1,
                            FontId::proportional(11.5),
                            color,
                        );
                        p.text(
                            Pos2::new(rect.left() + 8.0, rect.top() + 132.0),
                            Align2::LEFT_TOP,
                            &l2,
                            FontId::proportional(11.5),
                            color,
                        );
                        // Progreso y página.
                        let total = l.total.unwrap_or(0).max(l.pagina + 1);
                        let frac = ((l.pagina + 1) as f32 / total as f32).clamp(0.0, 1.0);
                        let linea = Rect::from_min_size(
                            Pos2::new(rect.left() + 8.0, rect.bottom() - 22.0),
                            Vec2::new(rect.width() - 16.0, 3.0),
                        );
                        p.rect_filled(linea, 2.0, Color32::from_rgb(52, 50, 66));
                        p.rect_filled(
                            Rect::from_min_size(linea.min, Vec2::new(linea.width() * frac, 3.0)),
                            2.0,
                            accent,
                        );
                        p.text(
                            Pos2::new(rect.left() + 8.0, rect.bottom() - 15.0),
                            Align2::LEFT_TOP,
                            format!("pág {}/{}", l.pagina + 1, total),
                            FontId::proportional(10.5),
                            Color32::from_rgb(158, 154, 176),
                        );

                        // × para quitarla del carrusel.
                        let x = Rect::from_min_size(
                            Pos2::new(rect.right() - 30.0, rect.top() + 2.0),
                            Vec2::splat(28.0),
                        );
                        let bx = ui.interact(x, Id::unique(("fh_seguir_x", l.id)), Sense::click());
                        p.circle_filled(x.center(), 12.0, Color32::from_black_alpha(120));
                        p.text(
                            x.center(),
                            Align2::CENTER_CENTER,
                            "×",
                            FontId::proportional(15.0),
                            Color32::from_rgb(228, 224, 238),
                        );
                        if bx.clicked() {
                            olvidar = Some(l.clone());
                        } else if resp.clicked() {
                            abrir = Some(l.clone());
                        }
                    }
                });
            });
        ui.add_space(12.0);

        if let Some(l) = olvidar {
            self.store.olvidar_lectura(l.fuente, l.id);
            self.movil.progreso_firma.clear();
            return false;
        }
        if let Some(l) = abrir {
            self.abrir_lectura(&l);
            return true;
        }
        false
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
    /// Abre una tarjeta por identidad (fuente + id) y no por posición: el
    /// listado puede refrescarse entre que se pinta y que llega el toque,
    /// y entonces el índice apuntaría a otra galería.
    fn movil_abrir_id(&mut self, fuente: Source, id: u64) {
        match self
            .active_list()
            .iter()
            .position(|q| q.fuente == fuente && q.id == id)
        {
            Some(idx) => self.movil_abrir(idx),
            None => self.status = "la lista cambió; toca otra vez".into(),
        }
    }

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
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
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
                        let n = c.items.len();
                        let etiqueta = format!(
                            "📚  {}   ({n} {})",
                            c.nombre,
                            if n == 1 { "elemento" } else { "elementos" }
                        );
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
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.add_space(6.0);
                self.cabecera_perfil(ui, accent);

                tarjeta_ajustes(ui, "lectura", accent, |ui| {
                    let r = fila_ajuste(
                        ui,
                        "👁  Modo del visor",
                        self.store.perfil.lectura.label(),
                        accent,
                        true,
                        true,
                    );
                    if r.clicked() {
                        self.movil.ajuste = Some(Ajuste::Lectura);
                    }
                });

                tarjeta_ajustes(ui, "contenido", accent, |ui| {
                    if fila_ajuste(
                        ui,
                        "🔞  Contenido",
                        self.store.perfil.contenido.label(),
                        accent,
                        true,
                        false,
                    )
                    .clicked()
                    {
                        self.movil.ajuste = Some(Ajuste::Contenido);
                    }
                    if fila_ajuste(
                        ui,
                        "🌐  Fuente por defecto",
                        self.store.perfil.fuente.label(),
                        accent,
                        true,
                        true,
                    )
                    .clicked()
                    {
                        self.movil.ajuste = Some(Ajuste::Fuente);
                    }
                });

                tarjeta_ajustes(ui, "cuenta", accent, |ui| {
                    let nick = self.store.perfil.nickname.trim().to_string();
                    if fila_ajuste(
                        ui,
                        "🌸  Nombre",
                        if nick.is_empty() { "sin nombre" } else { &nick },
                        accent,
                        true,
                        true,
                    )
                    .clicked()
                    {
                        self.movil.ajuste = Some(Ajuste::Nombre);
                    }
                });

                // Apariencia: acento y fondo, al instante.
                let mut acento_nuevo: Option<String> = None;
                let mut fondo_nuevo: Option<String> = None;
                tarjeta_ajustes(ui, "apariencia", accent, |ui| {
                    ui.add_space(9.0);
                    ui.label(RichText::new("color de acento").size(11.5).weak());
                    ui.add_space(7.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for (hex, nombre) in ACENTOS {
                            let col = super::parse_hex(hex);
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
                            ui.painter().circle_filled(rect.center(), 14.0, col);
                            if self.store.perfil.acento.eq_ignore_ascii_case(hex) {
                                ui.painter().circle_stroke(
                                    rect.center(),
                                    17.0,
                                    Stroke::new(2.5, Color32::WHITE),
                                );
                            }
                            let resp = resp.on_hover_text(nombre);
                            if resp.clicked() {
                                acento_nuevo = Some(hex.to_string());
                            }
                        }
                    });
                    ui.add_space(12.0);
                    ui.label(RichText::new("fondo").size(11.5).weak());
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        for (id, nombre) in FONDOS {
                            if chip(ui, nombre, self.store.perfil.fondo == id, accent).clicked() {
                                fondo_nuevo = Some(id.to_string());
                            }
                        }
                    });
                    ui.add_space(10.0);
                });
                if acento_nuevo.is_some() || fondo_nuevo.is_some() {
                    if let Some(h) = acento_nuevo {
                        self.store.perfil.acento = h;
                    }
                    if let Some(f) = fondo_nuevo {
                        self.store.perfil.fondo = f;
                    }
                    self.store.save_perfil();
                    self.accent = super::parse_hex(&self.store.perfil.acento);
                    super::apply_theme(
                        &self.ctx,
                        self.accent,
                        super::bg_of(&self.store.perfil.fondo),
                    );
                }

                self.tarjeta_feed(ui, accent);

                tarjeta_ajustes(ui, "estadísticas", accent, |ui| {
                    ui.add_space(10.0);
                    let st = self.store.perfil.stats.clone();
                    let favs = self.store.favoritas.len();
                    ui.horizontal(|ui| {
                        super::pill_movil(ui, "vistas", st.vistas.to_string(), accent);
                        super::pill_movil(ui, "búsquedas", st.busquedas.to_string(), accent);
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        super::pill_movil(ui, "guardadas", st.guardadas.to_string(), accent);
                        super::pill_movil(ui, "favoritas", favs.to_string(), accent);
                    });
                    ui.add_space(10.0);
                });

                if self.movil.cache_bytes.is_none() {
                    self.movil.cache_bytes = Some(crate::jobs::cache_bytes());
                }
                let cache = self.movil.cache_bytes.unwrap_or(0);
                let mut vaciar = false;
                tarjeta_ajustes(ui, "datos", accent, |ui| {
                    ui.add_space(8.0);
                    let valor = format!("{:.0} MB", cache as f64 / (1024.0 * 1024.0));
                    fila_ajuste(ui, "📦  Caché de miniaturas", &valor, accent, false, false);
                    if ui
                        .add_sized(
                            Vec2::new(ui.available_width(), 44.0),
                            super::btn("vaciar caché"),
                        )
                        .clicked()
                    {
                        vaciar = true;
                    }
                    ui.add_space(9.0);
                });
                if vaciar {
                    let liberado = crate::jobs::vaciar_cache();
                    self.movil.cache_bytes = Some(0);
                    self.status = format!(
                        "caché vaciada: {:.0} MB liberados",
                        liberado as f64 / (1024.0 * 1024.0)
                    );
                }

                tarjeta_ajustes(ui, "acerca de", accent, |ui| {
                    fila_ajuste(
                        ui,
                        "FemHeaven",
                        env!("CARGO_PKG_VERSION"),
                        accent,
                        false,
                        true,
                    );
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!("datos: {}", self.store.dir.display()))
                        .size(10.5)
                        .weak(),
                );
                ui.add_space(24.0);
            });

        // Hoja modal de un ajuste (se pinta sobre todo lo demás).
        self.movil_ajuste(ui);
    }

    /// Cabecera del perfil, como la de una app Android: avatar, nombre y
    /// un resumen de la actividad.
    fn cabecera_perfil(&self, ui: &mut egui::Ui, accent: Color32) {
        let favs = self.store.favoritas.len();
        let vistas = self.store.perfil.stats.vistas;
        egui::Frame::new()
            .fill(card_bg())
            .corner_radius(20.0)
            .inner_margin(egui::Margin::symmetric(14, 14))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(64.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(rect, 20.0, Color32::from_rgb(40, 37, 54));
                    ui.painter().rect_stroke(
                        rect,
                        20.0,
                        Stroke::new(2.0, accent),
                        egui::StrokeKind::Outside,
                    );
                    if let Some(t) = &self.avatar {
                        let inner = rect.shrink(4.0);
                        ui.painter().image(
                            t.handle.id(),
                            inner,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        ui.painter().text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            "🌸",
                            FontId::proportional(30.0),
                            Color32::from_rgb(150, 148, 170),
                        );
                    }
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        let nick = self.store.perfil.nickname.trim().to_string();
                        let nick = if nick.is_empty() {
                            "Tu rincón".to_string()
                        } else {
                            nick
                        };
                        ui.label(RichText::new(nick).size(20.0).strong());
                        ui.label(
                            RichText::new("tu rincón de luz")
                                .size(12.0)
                                .color(Color32::from_rgb(160, 158, 178)),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!("{favs} favoritas · {vistas} vistas"))
                                .size(11.5)
                                .color(accent),
                        );
                    });
                });
            });
    }

    /// Tarjeta de «Tu feed»: gustos y artistas con su alta rápida.
    fn tarjeta_feed(&mut self, ui: &mut egui::Ui, accent: Color32) {
        ui.add_space(14.0);
        ui.label(
            RichText::new("TU FEED")
                .size(11.0)
                .strong()
                .color(accent.gamma_multiply(0.9)),
        );
        ui.add_space(5.0);
        egui::Frame::new()
            .fill(card_bg())
            .corner_radius(16.0)
            .inner_margin(egui::Margin::symmetric(12, 12))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("gustos y artistas que mezclan el Feed")
                        .size(11.5)
                        .weak(),
                );
                ui.add_space(6.0);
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
                ui.add_space(6.0);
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
            });
    }

    /// Hoja modal de un ajuste: fondo oscurecido (tocar fuera cierra),
    /// título, opciones con ✓ y botón «listo».
    fn movil_ajuste(&mut self, ui: &mut egui::Ui) {
        let Some(ajuste) = self.movil.ajuste else {
            return;
        };
        let accent = self.accent;
        let ctx = self.ctx.clone();
        let pantalla = ui.ctx().content_rect();
        let mut cerrar = false;

        // Fondo: consume el toque fuera de la hoja.
        let fondo = egui::Area::new(egui::Id::unique("fh_ajuste_fondo"))
            .order(egui::Order::Middle)
            .fixed_pos(pantalla.left_top())
            .constrain(false)
            .show(&ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(pantalla.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(150));
                resp.clicked()
            });

        let opciones: Vec<(String, bool)> = match ajuste {
            Ajuste::Contenido => Rating::ALL
                .iter()
                .map(|r| (r.label().to_string(), self.store.perfil.contenido == *r))
                .collect(),
            Ajuste::Fuente => Source::EN_COMBO
                .iter()
                .map(|s| (s.label().to_string(), self.store.perfil.fuente == *s))
                .collect(),
            Ajuste::Lectura => Lectura::ALL
                .iter()
                .map(|l| (l.label().to_string(), self.store.perfil.lectura == *l))
                .collect(),
            Ajuste::Nombre => Vec::new(),
        };

        let mut elegido: Option<usize> = None;
        let mut nombre_cambiado = false;
        // Con el teclado abierto, la hoja sube arriba para no quedar
        // tapada por él.
        let ancla = if ctx.egui_wants_keyboard_input() {
            (Align2::CENTER_TOP, Vec2::new(0.0, 20.0))
        } else {
            (Align2::CENTER_BOTTOM, Vec2::new(0.0, -10.0))
        };
        let win = egui::Window::new("ajuste")
            .id(egui::Id::unique("fh_ajuste"))
            .anchor(ancla.0, ancla.1)
            .order(egui::Order::Foreground)
            .resizable(false)
            .collapsible(false)
            .title_bar(false)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(30, 29, 41))
                    .corner_radius(20.0)
                    .inner_margin(egui::Margin::same(14)),
            )
            .show(&ctx, |ui| {
                ui.set_width((pantalla.width() - 28.0).clamp(280.0, 460.0));
                ui.horizontal(|ui| {
                    ui.label(RichText::new(ajuste.titulo()).size(17.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let x = ui.add(
                            egui::Button::new(RichText::new("×").size(22.0))
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE),
                        );
                        if x.clicked() {
                            cerrar = true;
                        }
                    });
                });
                ui.add_space(6.0);
                if ajuste == Ajuste::Nombre {
                    let antes = self.store.perfil.nickname.clone();
                    ui.add_sized(
                        Vec2::new(ui.available_width(), 46.0),
                        egui::TextEdit::singleline(&mut self.store.perfil.nickname)
                            .hint_text("¿cómo te llamas?"),
                    );
                    if self.store.perfil.nickname != antes {
                        nombre_cambiado = true;
                    }
                } else {
                    for (i, (texto, activo)) in opciones.iter().enumerate() {
                        let marca = if *activo { "✅  " } else { "     " };
                        let b = ui.add_sized(
                            Vec2::new(ui.available_width(), 50.0),
                            egui::Button::new(
                                RichText::new(format!("{marca}{texto}")).size(15.5).color(
                                    if *activo {
                                        accent
                                    } else {
                                        Color32::from_rgb(228, 226, 238)
                                    },
                                ),
                            )
                            .fill(if *activo {
                                accent.gamma_multiply(0.14)
                            } else {
                                Color32::TRANSPARENT
                            })
                            .stroke(Stroke::NONE)
                            .corner_radius(10.0),
                        );
                        if b.clicked() {
                            elegido = Some(i);
                        }
                    }
                }
                ui.add_space(8.0);
                if ui
                    .add_sized(Vec2::new(ui.available_width(), TOQUE), super::btn("listo"))
                    .clicked()
                {
                    cerrar = true;
                }
            });

        // Tocar fuera de la hoja cierra; tocar dentro, no.
        let caja = win.map(|w| w.response.rect);
        let fuera = caja
            .is_none_or(|r| ctx.input(|i| i.pointer.interact_pos().is_none_or(|p| !r.contains(p))));
        if fondo.inner && fuera {
            cerrar = true;
        }

        if nombre_cambiado {
            self.store.save_perfil();
        }
        if let Some(i) = elegido {
            match ajuste {
                Ajuste::Contenido => self.store.perfil.contenido = Rating::ALL[i],
                Ajuste::Fuente => self.store.perfil.fuente = Source::EN_COMBO[i],
                Ajuste::Lectura => self.store.perfil.lectura = Lectura::ALL[i],
                Ajuste::Nombre => {}
            }
            self.store.save_perfil();
            cerrar = true;
        }
        if cerrar {
            self.movil.ajuste = None;
        }
    }

    // ------------------------------------------------------------------
    // Visor inmersivo
    // ------------------------------------------------------------------

    /// Pastilla de precarga: «cargando 2/9» con su barra fina. En el
    /// visor de página se oculta en pantalla completa; en la tira va
    /// siempre bajo la cabecera.
    fn movil_carga(&self, ui: &mut egui::Ui, area: Rect, accent: Color32, tira: bool) {
        if !tira && !self.movil.barras {
            return;
        }
        let Some((listas, total)) = carga_ventana(self) else {
            return;
        };
        let frac = listas as f32 / total as f32;
        let y = if tira {
            area.top() + 78.0
        } else {
            area.bottom() - 88.0
        };
        let r = Rect::from_center_size(Pos2::new(area.center().x, y), Vec2::new(172.0, 32.0));
        let p = ui.painter();
        p.rect_filled(r, 16.0, Color32::from_rgba_unmultiplied(20, 19, 27, 228));
        p.rect_stroke(
            r,
            16.0,
            Stroke::new(1.0, Color32::from_rgb(48, 46, 62)),
            egui::StrokeKind::Inside,
        );
        p.text(
            r.center() + Vec2::new(0.0, -4.0),
            Align2::CENTER_CENTER,
            format!("cargando {listas}/{total}"),
            FontId::proportional(13.0),
            Color32::from_rgb(206, 203, 220),
        );
        let barra = Rect::from_min_size(
            Pos2::new(r.left() + 12.0, r.bottom() - 10.0),
            Vec2::new(r.width() - 24.0, 3.0),
        );
        p.rect_filled(barra, 1.5, Color32::from_rgb(52, 50, 66));
        p.rect_filled(
            Rect::from_min_size(barra.min, Vec2::new(barra.width() * frac.max(0.02), 3.0)),
            1.5,
            accent,
        );
    }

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

        // Modo tira (manga): galería E-Hentai en scroll vertical continuo.
        if self.tira_activa() && !p.is_video {
            self.movil_tira(ui, area, &p, idx, accent);
            return;
        }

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
            let desde_borde = self.movil.swipe_origen.is_some_and(|o| o.x <= EDGE_ATRAS);
            self.movil.swipe_origen = None;
            self.movil.swipe_dx = 0.0;
            // Un gesto que nace en el borde es «atrás», no cambio de página.
            if !desde_borde && zoom <= 1.02 && dx.abs() > 56.0 {
                self.zoom = 1.0;
                self.pan = Vec2::ZERO;
                self.movil.tira_sel = None;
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
        // Toque simple en el centro: mostrar/ocultar barras (los toques en
        // las barras son para sus botones y no deben ocultarlas).
        if resp.clicked() {
            let en_barra = resp.interact_pointer_pos().is_some_and(|pos| {
                let top = Rect::from_min_size(area.left_top(), Vec2::new(area.width(), 54.0));
                let bar = Rect::from_min_size(
                    Pos2::new(area.left(), area.bottom() - 64.0),
                    Vec2::new(area.width(), 64.0),
                );
                top.contains(pos) || bar.contains(pos)
            });
            if !en_barra {
                self.movil.barras = !self.movil.barras;
            }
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
                // Fundido corto al aparecer cada página (la textura es
                // nueva, así que la animación arranca en 0).
                let alfa = ui.ctx().animate_value_with_time(
                    egui::Id::unique(("fh_fade", p.fuente.label(), p.id, self.eh_idx)),
                    1.0,
                    0.22,
                );
                ui.painter().image(
                    t.handle.id(),
                    r,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::from_white_alpha((alfa.clamp(0.0, 1.0) * 255.0) as u8),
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
        } else if self.eh_clave.is_some() && self.eh_fallos.contains(&self.eh_idx) {
            // La página falló: se dice y se ofrece reintentar, en vez de
            // dejar la miniatura estirada (que se veía borrosa).
            ui.painter().text(
                area.center() + Vec2::new(0.0, -48.0),
                Align2::CENTER_CENTER,
                "no se pudo cargar esta página",
                FontId::proportional(16.0),
                Color32::from_rgb(198, 194, 208),
            );
            let r =
                Rect::from_center_size(area.center() + Vec2::new(0.0, 4.0), Vec2::new(210.0, 48.0));
            let b = ui.put(
                r,
                egui::Button::new(RichText::new("reintentar").size(16.0).color(Color32::WHITE))
                    .fill(accent.gamma_multiply(0.35))
                    .stroke(Stroke::new(1.0, accent))
                    .corner_radius(14.0),
            );
            if b.clicked() {
                let pag = self.eh_idx;
                self.reintentar_pagina(pag);
            }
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
            self.movil_carga(ui, area, accent, false);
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

    /// Visor «tira»: páginas de la galería una debajo de otra con scroll
    /// vertical continuo; lo que se acerca por abajo se pide solo.
    fn movil_tira(
        &mut self,
        ui: &mut egui::Ui,
        area: Rect,
        p: &crate::booru::Post,
        idx: usize,
        accent: Color32,
    ) {
        self.tira_entrar();

        let top_h = 54.0;
        let bar_h = 64.0;
        let visible = Rect::from_min_max(
            Pos2::new(area.left(), area.top() + top_h),
            Pos2::new(area.right(), area.bottom() - bar_h),
        );

        if self.eh_urls.is_empty() {
            if self.full_loading {
                let sp = Rect::from_center_size(visible.center(), Vec2::splat(30.0));
                ui.put(sp, egui::Spinner::new().size(30.0));
            } else if let Some(t) = self.thumbs.get(&(p.fuente, p.id)) {
                let (w, h) = (t.w as f32, t.h as f32);
                if w > 0.0 && h > 0.0 {
                    let fit = (visible.width() / w).min(visible.height() / h) * 0.85;
                    let size = Vec2::new(w * fit, h * fit);
                    let r = Rect::from_center_size(visible.center(), size);
                    ui.painter().image(
                        t.handle.id(),
                        r,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::from_white_alpha(230),
                    );
                }
            }
            self.movil_barras_tira(ui, area, p, idx, accent);
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                self.close_viewer();
            }
            return;
        }

        let ancho = (visible.width() - 8.0).max(64.0);
        let total = self.eh_urls.len();
        // Las páginas de una galería suelen compartir proporción: la de
        // la primera conocida sirve de estimación para las que aún no
        // han llegado (así el scroll no salta al cargar).
        let aspecto = self
            .eh_cache
            .values()
            .next()
            .map(|c| c.tex.h as f32 / c.tex.w.max(1) as f32)
            .unwrap_or(1.42)
            .clamp(0.35, 4.0);
        let cache: HashMap<usize, (egui::TextureId, usize, usize)> = self
            .eh_cache
            .iter()
            .map(|(&i, c)| (i, (c.tex.handle.id(), c.tex.w, c.tex.h)))
            .collect();
        let alturas: Vec<f32> = (0..total)
            .map(|i| match cache.get(&i) {
                Some((_, w, h)) => (ancho * *h as f32 / (*w).max(1) as f32).max(40.0),
                None => (ancho * aspecto).max(40.0),
            })
            .collect();
        let alto_total: f32 = alturas.iter().sum::<f32>() + 4.0 * total.saturating_sub(1) as f32;

        // Salto a una página (barra de progreso o «continuar leyendo»):
        // se calcula la altura acumulada y se coloca el scroll ahí.
        let mut salto_pag: Option<usize> = None;
        if let Some(pag) = self.movil.tira_salto
            && pag < total
            && pag < self.eh_urls.len()
        {
            salto_pag = Some(pag);
            // Se reaplica durante un momento: el primer fotograma el
            // scroll aún no conoce la altura del contenido (recorta el
            // offset) y, según van llegando las imágenes de alrededor,
            // sus altos cambian y el destino se desplazaría solo.
            let ahora = Instant::now();
            let hasta = *self
                .movil
                .tira_pin
                .get_or_insert_with(|| ahora + Duration::from_millis(1400));
            if ahora >= hasta {
                self.movil.tira_salto = None;
                self.movil.tira_pin = None;
            }
        }

        let mut primero_visible = self.eh_idx;
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt(("tira", p.id, self.tira_gen))
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        if let Some(pag) = salto_pag {
            let y: f32 = alturas[..pag].iter().map(|h| h + 4.0).sum();
            scroll = scroll.vertical_scroll_offset(y);
            primero_visible = pag;
        }
        scroll.show_viewport(ui, |ui, viewport| {
            ui.set_height(alto_total);
            let base = ui.max_rect().top();
            // El salto se pide también como `scroll_to_rect`: con contenido
            // de altura variable (imágenes que van llegando) el offset solo
            // no agarra y la tira se resbalaba hacia la portada.
            if let Some(pag) = salto_pag {
                let y: f32 = alturas[..pag].iter().map(|h| h + 4.0).sum();
                let rect = Rect::from_min_size(
                    Pos2::new(ui.max_rect().left() + 4.0, base + y),
                    Vec2::new(ancho, alturas[pag]),
                );
                ui.scroll_to_rect(rect, Some(egui::Align::TOP));
            }
            let mut y = base;
            let mut primero: Option<usize> = None;
            for (i, h) in alturas.iter().enumerate() {
                let local = y - base;
                // La página que termina justo en el borde superior ya no
                // se ve: no cuenta como «primera» (si contara, al saltar
                // se precargaría la de arriba y su alto movería el salto).
                if local + h > viewport.min.y + 2.0 && local <= viewport.max.y + 8.0 {
                    if primero.is_none() {
                        primero = Some(i);
                    }
                    let rect = Rect::from_min_size(
                        Pos2::new(ui.max_rect().left() + 4.0, y),
                        Vec2::new(ancho, *h),
                    );
                    // Tocar una página la selecciona: el 💾 guarda ESA.
                    let resp =
                        ui.interact(rect, Id::unique(("fh_tira_pag", p.id, i)), Sense::click());
                    if resp.clicked() {
                        let y_tap = resp
                            .interact_pointer_pos()
                            .map(|pos| pos.y)
                            .unwrap_or(area.center().y);
                        let en_barra = y_tap < area.top() + top_h || y_tap > area.bottom() - bar_h;
                        if en_barra {
                            // La barra ya se encarga: no se selecciona la
                            // página que queda debajo.
                        } else if self.eh_fallos.contains(&i) {
                            self.reintentar_pagina(i);
                        } else {
                            self.movil.tira_sel = if self.movil.tira_sel == Some(i) {
                                None
                            } else {
                                Some(i)
                            };
                        }
                    }
                    match cache.get(&i) {
                        Some((id, _, _)) => {
                            let alfa = ui.ctx().animate_value_with_time(
                                egui::Id::unique(("fh_fade_t", p.id, i)),
                                1.0,
                                0.20,
                            );
                            ui.painter().image(
                                *id,
                                rect,
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::from_white_alpha((alfa.clamp(0.0, 1.0) * 255.0) as u8),
                            );
                        }
                        None => {
                            ui.painter()
                                .rect_filled(rect, 6.0, Color32::from_rgb(17, 16, 23));
                            let fallo = self.eh_fallos.contains(&i);
                            let (txt, col) = if fallo {
                                (
                                    "no se pudo cargar\ntoca para reintentar",
                                    Color32::from_rgb(221, 150, 158),
                                )
                            } else {
                                ("cargando…", Color32::from_rgb(120, 118, 138))
                            };
                            ui.painter().text(
                                rect.center(),
                                Align2::CENTER_CENTER,
                                txt,
                                FontId::proportional(13.0),
                                col,
                            );
                        }
                    }
                    if self.movil.tira_sel == Some(i) {
                        ui.painter().rect_stroke(
                            rect,
                            4.0,
                            Stroke::new(2.5, accent),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
                y += h + 4.0;
            }
            if let Some(i) = primero {
                primero_visible = i;
            }
        });

        if self.eh_idx != primero_visible {
            self.eh_idx = primero_visible;
            self.guardar_progreso();
        }
        if let Some(id) = self.eh_clave {
            self.eh_ultima.insert(id, primero_visible);
        }
        self.eh_podar();
        self.eh_precargar();

        self.movil_carga(ui, area, accent, true);
        if carga_ventana(self).is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(150));
        }
        self.movil_barras_tira(ui, area, p, idx, accent);
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            self.close_viewer();
        }
    }

    /// Barras de la tira: arriba cerrar + página + progreso; abajo ♥, 💾
    /// y ⬇. Siempre visibles (el scroll es del contenido, no de la UI).
    fn movil_barras_tira(
        &mut self,
        ui: &mut egui::Ui,
        area: Rect,
        p: &crate::booru::Post,
        idx: usize,
        accent: Color32,
    ) {
        let top = Rect::from_min_size(area.left_top(), Vec2::new(area.width(), 54.0));
        degradado(ui.painter(), top, 205, 0);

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
        let pag_mostrada = self.movil.tira_sel.unwrap_or(self.eh_idx);
        let titulo = match self.eh_total {
            Some(t) => format!("#{}  ·  pág {}/{}", p.id, pag_mostrada + 1, t),
            None => format!("#{}  ·  pág {}", p.id, pag_mostrada + 1),
        };
        ui.painter().text(
            Pos2::new(cerrar.right() + 10.0, top.center().y),
            Align2::LEFT_CENTER,
            titulo,
            FontId::proportional(14.0),
            Color32::WHITE,
        );
        let total = self.eh_total.unwrap_or(self.eh_urls.len()).max(1);
        let frac = ((pag_mostrada + 1) as f32 / total as f32).clamp(0.0, 1.0);
        ui.painter().rect_filled(
            Rect::from_min_size(
                Pos2::new(top.left(), top.bottom() - 2.0),
                Vec2::new(top.width() * frac, 2.0),
            ),
            0.0,
            accent,
        );
        // La barra se toca o arrastra para saltar de página. Se lee el
        // puntero directamente: así funciona aunque la imagen de fondo
        // reclame el clic.
        let zona = Rect::from_min_size(
            Pos2::new(top.left(), top.bottom() - 22.0),
            Vec2::new(top.width(), 22.0),
        );
        if let Some(pag) = zona_progreso(ui, zona, total) {
            self.ir_a_pagina(pag);
        }
        if b.clicked() {
            self.close_viewer();
            return;
        }

        let bar = Rect::from_min_size(
            Pos2::new(area.left(), area.bottom() - 64.0),
            Vec2::new(area.width(), 64.0),
        );
        degradado(ui.painter(), bar, 0, 205);
        let margen = 8.0;
        let w = (bar.width() - margen * 2.0 - 8.0 * 2.0) / 3.0;
        let alto = 48.0;
        let y = bar.top() + (bar.height() - alto) / 2.0;
        let rect_de = |i: usize| {
            Rect::from_min_size(
                Pos2::new(bar.left() + margen + i as f32 * (w + 8.0), y),
                Vec2::new(w, alto),
            )
        };
        let es_fav = self.store.find_favorita(p.fuente, p.id).is_some();
        let mut accion: Option<Accion> = None;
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
        if boton(
            ui,
            rect_de(0),
            if es_fav { "♥" } else { "♡" },
            if es_fav {
                accent
            } else {
                Color32::from_rgb(220, 220, 230)
            },
        ) {
            accion = Some(Accion::Fav);
        }
        if boton(ui, rect_de(1), "💾", Color32::from_rgb(220, 220, 230)) {
            self.save_post(idx);
        }
        if boton(ui, rect_de(2), "⬇", Color32::from_rgb(220, 220, 230)) {
            accion = Some(Accion::Bajar);
        }
        match accion {
            Some(Accion::Fav) => self.toggle_fav(idx),
            Some(Accion::Bajar) => self.eh_bajar_toggle(),
            _ => {}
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
        degradado(ui.painter(), top, 205, 0);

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

        // Progreso de la galería: la línea bajo el título se toca o
        // arrastra para saltar de página (igual que en la tira).
        if self.eh_clave.is_some() {
            let total = self.eh_total.unwrap_or(self.eh_urls.len()).max(1);
            let frac = ((self.eh_idx + 1) as f32 / total as f32).clamp(0.0, 1.0);
            ui.painter().rect_filled(
                Rect::from_min_size(
                    Pos2::new(top.left(), top.bottom() - 2.0),
                    Vec2::new(top.width() * frac, 2.0),
                ),
                0.0,
                accent,
            );
            let zona = Rect::from_min_size(
                Pos2::new(top.left(), top.bottom() - 22.0),
                Vec2::new(top.width(), 22.0),
            );
            if let Some(pag) = zona_progreso(ui, zona, total) {
                self.ir_a_pagina(pag);
            }
        }

        // ---- barra inferior de acciones ----
        let bar = Rect::from_min_size(
            Pos2::new(area.left(), area.bottom() - 64.0),
            Vec2::new(area.width(), 64.0),
        );
        degradado(ui.painter(), bar, 0, 205);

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
        let ctx = self.ctx.clone();
        let pantalla = ctx.content_rect();
        let mut abrir = false;
        let mut guardar = false;
        let mut fav = false;
        let mut cerrar = false;
        let mut colec = false;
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

        // Fondo: tocar fuera de la hoja la cierra (y no toca la tarjeta).
        let fondo = egui::Area::new(Id::unique("fh_hoja_fondo"))
            .order(egui::Order::Middle)
            .fixed_pos(pantalla.left_top())
            .constrain(false)
            .show(&ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(pantalla.size(), Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(130));
                resp.clicked()
            });

        let win = egui::Window::new("opciones")
            .id(Id::unique("fh_hoja"))
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -NAV_H - 8.0))
            .order(egui::Order::Foreground)
            .resizable(false)
            .collapsible(false)
            .title_bar(false)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(28, 27, 38))
                    .corner_radius(22.0)
                    .inner_margin(egui::Margin::same(14)),
            )
            .show(&ctx, |ui| {
                ui.set_width(300.0);
                asa(ui);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("#{}", p.id)).size(16.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let x = ui.add(
                            egui::Button::new(RichText::new("×").size(22.0))
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE),
                        );
                        if x.clicked() {
                            cerrar = true;
                        }
                    });
                });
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
                    .add_sized(
                        Vec2::new(ui.available_width(), TOQUE),
                        super::btn(&format!(
                            "📚 colecciones ({})",
                            self.store.colecciones.len()
                        )),
                    )
                    .clicked()
                {
                    colec = true;
                }
                if ui
                    .add_sized(Vec2::new(ui.available_width(), TOQUE), super::btn("cerrar"))
                    .clicked()
                {
                    cerrar = true;
                }
            });

        // Tocar fuera de la hoja cierra; dentro, no.
        let caja = win.map(|w| w.response.rect);
        let fuera = caja
            .is_none_or(|r| ctx.input(|i| i.pointer.interact_pos().is_none_or(|p| !r.contains(p))));
        if fondo.inner && fuera {
            cerrar = true;
        }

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
        if colec {
            self.movil.hoja = None;
            self.movil.hoja_colec = Some(idx);
        }
        if cerrar {
            self.movil.hoja = None;
        }
    }

    // ------------------------------------------------------------------
    // Sub-hoja: colecciones de una tarjeta
    // ------------------------------------------------------------------

    /// Desde la hoja del toque largo: en qué colecciones está esta imagen.
    fn movil_hoja_colec(&mut self, idx: usize) {
        let Some(p) = self.active_list().get(idx).cloned() else {
            self.movil.hoja_colec = None;
            return;
        };
        let ctx = self.ctx.clone();
        let pantalla = ctx.content_rect();
        let accent = self.accent;
        let mut volver = false;
        let mut cerrar = false;
        let mut alternar: Option<String> = None;
        let mut crear = false;
        let lista: Vec<(String, bool, usize)> = self
            .store
            .colecciones
            .iter()
            .map(|c| {
                (
                    c.nombre.clone(),
                    c.items.contains(&(p.fuente, p.id)),
                    c.items.len(),
                )
            })
            .collect();

        let fondo = egui::Area::new(Id::unique("fh_hoja_colec_fondo"))
            .order(egui::Order::Middle)
            .fixed_pos(pantalla.left_top())
            .constrain(false)
            .show(&ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(pantalla.size(), Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(140));
                resp.clicked()
            });

        let ancla = if ctx.egui_wants_keyboard_input() {
            (Align2::CENTER_TOP, Vec2::new(0.0, 20.0))
        } else {
            (Align2::CENTER_BOTTOM, Vec2::new(0.0, -NAV_H - 8.0))
        };
        let win = egui::Window::new("colecciones")
            .id(Id::unique("fh_hoja_colec"))
            .anchor(ancla.0, ancla.1)
            .order(egui::Order::Foreground)
            .resizable(false)
            .collapsible(false)
            .title_bar(false)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(28, 27, 38))
                    .corner_radius(22.0)
                    .inner_margin(egui::Margin::same(14)),
            )
            .show(&ctx, |ui| {
                ui.set_width(310.0);
                asa(ui);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("📚  #{}", p.id)).size(16.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("×").size(22.0))
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE),
                            )
                            .clicked()
                        {
                            cerrar = true;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.label(RichText::new("toca para añadir o quitar").size(11.5).weak());
                ui.add_space(4.0);
                egui::ScrollArea::vertical()
                    .id_salt("fh_hoja_colec_lista")
                    .max_height(280.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        if lista.is_empty() {
                            ui.label(
                                RichText::new("aún no hay colecciones; crea una abajo")
                                    .size(12.5)
                                    .weak(),
                            );
                        }
                        for (nombre, dentro, total) in &lista {
                            let marca = if *dentro { "✅" } else { "▫" };
                            let etiqueta = format!("{marca}  {nombre}   ({total})");
                            if ui
                                .add_sized(
                                    Vec2::new(ui.available_width(), TOQUE),
                                    egui::Button::new(RichText::new(etiqueta).size(15.0).color(
                                        if *dentro {
                                            accent
                                        } else {
                                            Color32::from_rgb(225, 222, 238)
                                        },
                                    ))
                                    .fill(if *dentro {
                                        accent.gamma_multiply(0.14)
                                    } else {
                                        Color32::from_rgb(36, 34, 47)
                                    })
                                    .stroke(Stroke::new(
                                        1.0,
                                        if *dentro {
                                            accent.gamma_multiply(0.6)
                                        } else {
                                            Color32::from_rgb(56, 54, 68)
                                        },
                                    ))
                                    .corner_radius(12.0),
                                )
                                .clicked()
                            {
                                alternar = Some(nombre.clone());
                            }
                            ui.add_space(5.0);
                        }
                    });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let edit = ui.add_sized(
                        Vec2::new(ui.available_width() - 84.0, 42.0),
                        egui::TextEdit::singleline(&mut self.movil.nueva_colec_hoja)
                            .hint_text("nueva colección…"),
                    );
                    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if ui
                        .add_sized(Vec2::new(76.0, 42.0), super::btn("crear"))
                        .clicked()
                        || enter
                    {
                        crear = true;
                    }
                });
                ui.add_space(8.0);
                if ui
                    .add_sized(
                        Vec2::new(ui.available_width(), 42.0),
                        super::btn("‹ volver"),
                    )
                    .clicked()
                {
                    volver = true;
                }
            });

        let caja = win.map(|w| w.response.rect);
        let fuera = caja
            .is_none_or(|r| ctx.input(|i| i.pointer.interact_pos().is_none_or(|p| !r.contains(p))));
        if fondo.inner && fuera {
            cerrar = true;
        }

        if let Some(nombre) = alternar {
            let dentro = self.store.toggle_en_coleccion(&nombre, p.fuente, p.id);
            if dentro {
                // Una colección es una carpeta de favoritas: si aún no lo
                // era, la imagen pasa a favoritas al entrar en ella.
                self.favoritear(&p);
            }
            self.status = if dentro {
                format!("añadida a «{nombre}»")
            } else {
                format!("quitada de «{nombre}»")
            };
            if self.movil.coleccion.as_deref() == Some(nombre.as_str()) {
                self.rebuild_fav_posts();
                self.ensure_fav_thumbs();
            }
        }
        if crear {
            let nombre = self.movil.nueva_colec_hoja.trim().to_string();
            if !nombre.is_empty() {
                let nueva = self.store.add_coleccion(&nombre);
                let existe = self.store.colecciones.iter().any(|c| c.nombre == nombre);
                if existe && !self.store.en_coleccion(&nombre, p.fuente, p.id) {
                    self.store.toggle_en_coleccion(&nombre, p.fuente, p.id);
                    self.favoritear(&p);
                    self.status = if nueva {
                        format!("colección «{nombre}» creada con esta imagen")
                    } else {
                        format!("añadida a «{nombre}»")
                    };
                } else if nueva {
                    if !self.store.en_coleccion(&nombre, p.fuente, p.id) {
                        self.store.toggle_en_coleccion(&nombre, p.fuente, p.id);
                        self.favoritear(&p);
                    }
                    self.status = format!("colección «{nombre}» creada");
                } else {
                    self.status = format!("ya está en «{nombre}»");
                }
                self.movil.nueva_colec_hoja.clear();
            }
        }
        if volver {
            self.movil.hoja_colec = None;
            self.movil.hoja = Some(idx);
            return;
        }
        if cerrar {
            self.movil.hoja_colec = None;
        }
    }

    // ------------------------------------------------------------------
    // Aviso de estado
    // ------------------------------------------------------------------

    fn movil_status(&mut self, ui: &mut egui::Ui) {
        let ahora = std::time::Instant::now();
        // En el móvil los avisos técnicos de carga no se muestran: el
        // visor ya tiene su spinner y su contador. Solo quedan los avisos
        // útiles (guardada, favorita, error, descarga…).
        if aviso_tecnico(&self.status) {
            self.status.clear();
            self.movil.status_visto.clear();
            self.movil.status_t0 = None;
            return;
        }
        if self.status != self.movil.status_visto {
            self.movil.status_visto = self.status.clone();
            self.movil.status_t0 = Some(ahora);
        }
        if self.status.is_empty() {
            return;
        }
        // Se desvanece en el último medio segundo.
        let vida = 4.0f32;
        let edad = self
            .movil
            .status_t0
            .map(|t| ahora.saturating_duration_since(t))
            .unwrap_or_default();
        let seg = edad.as_secs_f32();
        let alfa = ((vida - seg) / 0.5).clamp(0.0, 1.0);
        let a = (alfa * 255.0) as u8;
        ui.ctx().request_repaint_after(Duration::from_millis(90));
        if alfa <= 0.0 {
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
        let accent = self.accent;
        egui::Area::new(Id::unique("fh_status_m"))
            .order(egui::Order::Foreground)
            .anchor(ancla.0, ancla.1)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(
                        0,
                        0,
                        0,
                        (190 * a as u32 / 255) as u8,
                    ))
                    .corner_radius(999.0)
                    .inner_margin(egui::Margin::symmetric(13, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (punto, _) =
                                ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                            ui.painter().circle_filled(
                                punto.center(),
                                3.5,
                                accent.gamma_multiply(alfa),
                            );
                            ui.label(
                                RichText::new(&self.status)
                                    .size(12.5)
                                    .color(Color32::from_rgba_unmultiplied(235, 232, 245, a)),
                            );
                        });
                    });
            });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Modo {
    Feed,
    Buscar,
    Favoritas,
}

/// Avisos que en el móvil sobran: progreso interno de carga/apertura.
/// El visor ya muestra spinner y contador; el resto son mensajes útiles.
fn aviso_tecnico(s: &str) -> bool {
    let s = s.trim();
    let contador_pagina = s.starts_with("página ")
        && s.chars().nth(7).is_some_and(|c| c.is_ascii_digit())
        && !s.contains(": ");
    s.starts_with("abriendo galería")
        || s.starts_with("cargando")
        || contador_pagina
        || s.starts_with("vídeo")
        || s.starts_with("preparando vídeo")
        || s.starts_with("buscando")
        || s == "fin de la galería"
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Accion {
    Ant,
    Sig,
    Fav,
    Bajar,
}
