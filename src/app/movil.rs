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

use super::{Fase, FemApp, Msg, Tab, Tex};
use crate::booru::{Rating, Sort, Source};
use crate::data::Lectura;

/// Altura de la barra flotante inferior y su margen respecto al borde.
const DOCK_H: f32 = 62.0;
const DOCK_MARGEN: f32 = 12.0;
/// Ancho (desde el borde izquierdo) en el que empieza el gesto de «atrás».
const EDGE_ATRAS: f32 = 26.0;

// Paleta del móvil: el lienzo usa el fondo elegido en Perfil; las
// superficies son un poco más claras, con líneas finas y el acento de
// la usuaria reservado para lo activo.
const SUPERFICIE: Color32 = Color32::from_rgb(29, 27, 38);
const SUPERFICIE_2: Color32 = Color32::from_rgb(41, 38, 53);
const HOJA: Color32 = Color32::from_rgb(24, 22, 33);
const LINEA: Color32 = Color32::from_rgb(54, 50, 70);
const TEXTO: Color32 = Color32::from_rgb(242, 240, 248);
const APAGADO: Color32 = Color32::from_rgb(162, 158, 178);
const RADIO_TARJETA: f32 = 18.0;
const PIE_TARJETA: f32 = 68.0;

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
    Perfil,
}

impl Sec {
    fn label(self) -> &'static str {
        match self {
            Sec::Feed => "Feed",
            Sec::Buscar => "Buscar",
            Sec::Favoritas => "Favoritas",
            Sec::Perfil => "Perfil",
        }
    }
}

/// Estado propio de la interfaz táctil (no se guarda en disco).
pub struct Movil {
    pub sec: Sec,
    /// Barras visibles en el visor (modo cine cuando es false).
    pub barras: bool,
    /// Filtros desplegados en Buscar.
    pub filtros: bool,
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
    /// Tamaño de la caché leído al abrir «datos» (bytes).
    pub cache_bytes: Option<u64>,
    /// Último aviso mostrado y cuándo apareció (para que se desvanezca).
    pub status_visto: String,
    pub status_t0: Option<std::time::Instant>,
    /// Alto del corte de cámara superior (modo inmersivo), en puntos.
    pub safe_top: f32,
    /// Ventana para insistir con el modo inmersivo y medir el corte.
    pub inmersivo_fin: Option<Instant>,
    pub inmersivo_prox: Instant,
    /// Estado de foco anterior: al recuperarlo se reaplica el inmersivo.
    pub foco_antes: Option<bool>,
    /// Hoja «Foto de perfil» (selector de avatar) abierta.
    pub avatar_hoja: bool,
    /// Pestaña del selector de avatar: 0 = galería del teléfono, 1 = favoritas.
    pub avatar_tab: u8,
    /// Fotos de la galería del teléfono con su miniatura ya cargada (o no).
    pub fotos_galeria: Vec<FotoUI>,
    pub fotos_cargando: bool,
    /// Última vez que se pidió la lista de fotos.
    pub fotos_pedido: Option<Instant>,
    /// Último estado conocido del permiso de fotos (para relanzar la
    /// lectura en cuanto la usuaria lo concede).
    pub fotos_permiso: bool,
    /// Copias de seguridad: hoja abierta, lista (None = cargando), copia
    /// elegida para confirmar y si hay una operación en curso.
    pub copias_hoja: bool,
    pub copias: Option<Vec<crate::backup::Copia>>,
    pub copia_confirmar: Option<crate::backup::Copia>,
    pub copia_ocupado: bool,
    /// Animación breve de «guardado» (check).
    pub aviso_guardado_hasta: Option<Instant>,
    /// Hoja para elegir el origen (fuente) desde la cabecera.
    pub origen_hoja: bool,
    /// Hoja para elegir una búsqueda reciente desde la cabecera.
    pub recientes_hoja: bool,
    /// Hoja modal para saltar a una página concreta.
    pub pagina_hoja: bool,
    /// Pide enfocar el campo de página al abrir su hoja.
    pub pagina_foco: bool,
}

/// Foto de la galería del teléfono tal como la pinta el selector de avatar.
pub struct FotoUI {
    pub id: i64,
    pub ruta: String,
    pub tex: Option<egui::TextureHandle>,
    pub fallo: bool,
}

impl FotoUI {
    pub fn nueva(f: crate::jobs::FotoGaleria) -> Self {
        Self {
            id: f.id,
            ruta: f.ruta,
            tex: None,
            fallo: false,
        }
    }
}

impl Default for Movil {
    fn default() -> Self {
        Self {
            sec: Sec::Feed,
            barras: true,
            filtros: false,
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
            cache_bytes: None,
            status_visto: String::new(),
            status_t0: None,
            safe_top: 0.0,
            inmersivo_fin: None,
            inmersivo_prox: Instant::now(),
            foco_antes: None,
            avatar_hoja: false,
            avatar_tab: 0,
            fotos_galeria: Vec::new(),
            fotos_cargando: false,
            fotos_pedido: None,
            fotos_permiso: false,
            copias_hoja: false,
            copias: None,
            copia_confirmar: None,
            copia_ocupado: false,
            aviso_guardado_hasta: None,
            origen_hoja: false,
            recientes_hoja: false,
            pagina_hoja: false,
            pagina_foco: false,
        }
    }
}

/// Botón píldora del dock del visor: icono dibujado + etiqueta.
fn boton_dock_pildora(
    ui: &mut egui::Ui,
    rect: Rect,
    id: Id,
    etiqueta: &str,
    ic: Icono,
    activo: bool,
    accent: Color32,
) -> bool {
    let resp = ui.interact(rect, id, Sense::click());
    let p = ui.painter();
    let (relleno, borde, color) = if activo {
        (
            con_alfa(accent, 44),
            Stroke::new(1.2, con_alfa(accent, 150)),
            accent,
        )
    } else {
        (con_alfa(SUPERFICIE_2, 200), Stroke::new(1.0, LINEA), TEXTO)
    };
    p.rect_filled(rect, rect.height() / 2.0, relleno);
    p.rect_stroke(rect, rect.height() / 2.0, borde, egui::StrokeKind::Inside);
    let icono_c = Pos2::new(rect.left() + 26.0, rect.center().y);
    if ic == Icono::Corazon {
        pintar_corazon(p, icono_c, 19.0, activo, color, accent, 1.8);
    } else {
        pintar_icono(p, icono_c, 20.0, ic, color, 1.8);
    }
    p.text(
        Pos2::new(rect.left() + 44.0, rect.center().y),
        Align2::LEFT_CENTER,
        etiqueta,
        FontId::proportional(13.5),
        color,
    );
    resp.clicked()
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
            Ajuste::Contenido => "Contenido",
            Ajuste::Fuente => "Fuente por defecto",
            Ajuste::Lectura => "Modo del visor",
            Ajuste::Nombre => "Tu nombre",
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

/// Asita de arrastre centrada en la parte de arriba de las hojas.
fn asa(ui: &mut egui::Ui) {
    let ancho = ui.available_width();
    let (r, _) = ui.allocate_exact_size(Vec2::new(ancho, 14.0), egui::Sense::hover());
    let asa = Rect::from_center_size(r.center(), Vec2::new(42.0, 4.0));
    ui.painter()
        .rect_filled(asa, 2.0, Color32::from_rgb(76, 72, 94));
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

/// Pinta un texto centrado en `centro`, partiéndolo en varias líneas si no
/// cabe en `ancho_max` (los errores del reproductor son largos).
fn texto_centrado_envuelto(
    ui: &egui::Ui,
    centro: Pos2,
    ancho_max: f32,
    texto: &str,
    tam: f32,
    color: Color32,
) {
    let mut job = egui::text::LayoutJob::simple(
        texto.to_owned(),
        FontId::proportional(tam),
        color,
        ancho_max.max(40.0),
    );
    job.halign = Align::Center;
    let galley = ui.painter().layout_job(job);
    // Con `halign = Center`, cada línea se centra alrededor de x = 0; solo
    // hay que subir media altura para centrar el bloque en `centro`.
    let pos = Pos2::new(centro.x, centro.y - galley.size().y * 0.5);
    ui.painter().galley(pos, galley, color);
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

/// Corta un título en dos líneas de `max` caracteres, sin partir palabras
/// y con puntos suspensivos si sobra texto.
fn dos_lineas(texto: &str, max: usize) -> (String, String) {
    let mut l1 = String::new();
    let mut l2 = String::new();
    let mut sobro = false;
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
            sobro = true;
            break;
        }
    }
    if sobro {
        if !l2.is_empty() {
            if l2.chars().count() >= max {
                l2 = l2.chars().take(max.saturating_sub(1)).collect();
            }
            l2.push('…');
        } else if !l1.is_empty() {
            if l1.chars().count() >= max {
                l1 = l1.chars().take(max.saturating_sub(1)).collect();
            }
            l1.push('…');
        }
    }
    if l1.is_empty() && !texto.is_empty() {
        l1 = texto.chars().take(max).collect();
        if texto.chars().count() > max {
            l1.push('…');
        }
    }
    (l1, l2)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Icono {
    Casa,
    Lupa,
    Corazon,
    Usuario,
    Atras,
    Siguiente,
    Mas,
    Guardar,
    Cerrar,
    Abrir,
    Recargar,
    Cuadricula,
    Play,
    Pausa,
    Libro,
    Imagen,
    Camara,
    Silencio,
    Sonido,
    Carpeta,
    Ok,
    Info,
    X,
    Reloj,
}

/// Dibuja un icono de línea sencillo y coherente con el resto de la app.
fn pintar_icono(p: &egui::Painter, c: Pos2, tam: f32, ic: Icono, color: Color32, grosor: f32) {
    let s = tam / 20.0;
    let st = Stroke::new(grosor, color);
    let pt = |x: f32, y: f32| Pos2::new(c.x + x * s, c.y + y * s);
    let linea = |pts: &[(f32, f32)]| {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| pt(x, y)).collect();
        p.add(egui::Shape::line(v, st));
    };
    match ic {
        Icono::Casa => {
            linea(&[(-8.5, -0.5), (0.0, -8.5), (8.5, -0.5)]);
            linea(&[
                (-6.2, -1.2),
                (-6.2, 8.2),
                (-1.7, 8.2),
                (-1.7, 3.2),
                (1.7, 3.2),
                (1.7, 8.2),
                (6.2, 8.2),
                (6.2, -1.2),
            ]);
        }
        Icono::Lupa => {
            p.circle_stroke(pt(-1.2, -1.2), 5.6 * s, st);
            p.line_segment([pt(3.4, 3.4), pt(8.5, 8.5)], st);
        }
        Icono::Corazon => {
            let mut v = Vec::with_capacity(42);
            for i in 0..=40 {
                let t = i as f32 / 40.0 * std::f32::consts::TAU;
                let x = 16.0 * t.sin().powi(3);
                let y = -(13.0 * t.cos()
                    - 5.0 * (2.0 * t).cos()
                    - 2.0 * (3.0 * t).cos()
                    - (4.0 * t).cos());
                v.push(pt(x * 0.55, y * 0.55 + 0.6));
            }
            p.add(egui::Shape::line(v, st));
        }
        Icono::Usuario => {
            p.circle_stroke(pt(0.0, -4.6), 3.8 * s, st);
            linea(&[
                (-8.0, 8.6),
                (-7.2, 4.4),
                (-4.8, 1.8),
                (0.0, 1.0),
                (4.8, 1.8),
                (7.2, 4.4),
                (8.0, 8.6),
            ]);
        }
        Icono::Atras => {
            linea(&[(3.2, -7.2), (-4.0, 0.0), (3.2, 7.2)]);
        }
        Icono::Mas => {
            for x in [-6.2, 0.0, 6.2] {
                p.circle_filled(pt(x, 0.0), 1.9 * s, color);
            }
        }
        Icono::Guardar => {
            p.line_segment([pt(0.0, -8.0), pt(0.0, 3.0)], st);
            linea(&[(-4.2, -0.8), (0.0, 3.4), (4.2, -0.8)]);
            linea(&[(-7.5, 5.0), (-7.5, 8.0), (7.5, 8.0), (7.5, 5.0)]);
        }
        Icono::Cerrar => {
            p.line_segment([pt(-6.2, -6.2), pt(6.2, 6.2)], st);
            p.line_segment([pt(6.2, -6.2), pt(-6.2, 6.2)], st);
        }
        Icono::Siguiente => {
            linea(&[(-3.2, -7.2), (4.0, 0.0), (-3.2, 7.2)]);
        }
        Icono::Abrir => {
            p.line_segment([pt(-6.0, 6.0), pt(5.4, -5.4)], st);
            linea(&[(-1.4, -6.2), (6.2, -6.2), (6.2, 1.4)]);
        }
        Icono::Recargar => {
            let mut pts = Vec::with_capacity(30);
            for i in 0..=26 {
                let t = -2.4 + i as f32 / 26.0 * 4.7;
                pts.push(pt(6.6 * t.cos(), 6.6 * t.sin()));
            }
            p.add(egui::Shape::line(pts, st));
            linea(&[(3.2, -8.4), (7.0, -4.4), (2.2, -2.2)]);
        }
        Icono::Cuadricula => {
            for (x, y) in [(-4.6, -4.6), (4.6, -4.6), (-4.6, 4.6), (4.6, 4.6)] {
                p.rect_stroke(
                    Rect::from_center_size(pt(x, y), Vec2::splat(6.2 * s)),
                    1.6 * s,
                    st,
                    egui::StrokeKind::Inside,
                );
            }
        }
        Icono::Play => {
            linea(&[(-4.4, -6.6), (6.4, 0.0), (-4.4, 6.6), (-4.4, -6.6)]);
        }
        Icono::Pausa => {
            let grueso = Stroke::new(grosor * 1.7, color);
            p.line_segment([pt(-3.8, -6.6), pt(-3.8, 6.6)], grueso);
            p.line_segment([pt(3.8, -6.6), pt(3.8, 6.6)], grueso);
        }
        Icono::Libro => {
            linea(&[
                (-8.0, -5.4),
                (0.0, -3.4),
                (0.0, 7.0),
                (-8.0, 5.0),
                (-8.0, -5.4),
            ]);
            linea(&[
                (8.0, -5.4),
                (0.0, -3.4),
                (0.0, 7.0),
                (8.0, 5.0),
                (8.0, -5.4),
            ]);
        }
        Icono::Imagen => {
            p.rect_stroke(
                Rect::from_center_size(c, Vec2::new(16.6 * s, 14.2 * s)),
                3.0 * s,
                st,
                egui::StrokeKind::Inside,
            );
            p.circle_filled(pt(-3.8, -2.6), 1.5 * s, color);
            linea(&[(-6.2, 4.8), (-1.8, 0.0), (1.2, 3.0), (3.4, 1.0), (6.6, 4.8)]);
        }
        Icono::Camara => {
            p.rect_stroke(
                Rect::from_center_size(pt(0.0, 1.2), Vec2::new(16.8 * s, 12.2 * s)),
                3.2 * s,
                st,
                egui::StrokeKind::Inside,
            );
            p.circle_stroke(pt(0.0, 1.2), 3.3 * s, st);
            linea(&[(-3.2, -5.2), (-2.2, -7.2), (2.2, -7.2), (3.2, -5.2)]);
        }
        Icono::Silencio => {
            linea(&[
                (-7.2, -2.4),
                (-4.0, -2.4),
                (-0.6, -6.2),
                (-0.6, 6.2),
                (-4.0, 2.4),
                (-7.2, 2.4),
                (-7.2, -2.4),
            ]);
            p.line_segment([pt(3.2, -2.4), pt(8.2, 2.6)], st);
            p.line_segment([pt(8.2, -2.4), pt(3.2, 2.6)], st);
        }
        Icono::Sonido => {
            linea(&[
                (-7.2, -2.4),
                (-4.0, -2.4),
                (-0.6, -6.2),
                (-0.6, 6.2),
                (-4.0, 2.4),
                (-7.2, 2.4),
                (-7.2, -2.4),
            ]);
            for (radio, ini, fin) in [(4.2, -0.7, 0.7), (7.2, -0.75, 0.75)] {
                let mut pts = Vec::new();
                for i in 0..=10 {
                    let t = ini + (fin - ini) * i as f32 / 10.0;
                    pts.push(pt(0.4 + radio * t.cos(), radio * t.sin()));
                }
                p.add(egui::Shape::line(pts, st));
            }
        }
        Icono::Carpeta => {
            linea(&[
                (-8.0, -5.4),
                (-3.0, -5.4),
                (-1.2, -3.2),
                (8.0, -3.2),
                (8.0, 6.6),
                (-8.0, 6.6),
                (-8.0, -5.4),
            ]);
        }
        Icono::Ok => {
            linea(&[(-5.8, 0.8), (-1.8, 5.2), (6.4, -4.8)]);
        }
        Icono::Info => {
            p.circle_stroke(c, 7.8 * s, st);
            p.circle_filled(pt(0.0, -3.8), 1.1 * s, color);
            p.line_segment([pt(0.0, -0.8), pt(0.0, 5.2)], st);
        }
        Icono::X => {
            p.line_segment([pt(-5.2, -5.2), pt(5.2, 5.2)], st);
            p.line_segment([pt(5.2, -5.2), pt(-5.2, 5.2)], st);
        }
        Icono::Reloj => {
            p.circle_stroke(c, 7.8 * s, st);
            linea(&[(0.0, -4.4), (0.0, 0.4), (3.2, 2.4)]);
        }
    }
}

/// Corazón vectorial: contorno o relleno según `relleno`.
fn pintar_corazon(
    p: &egui::Painter,
    c: Pos2,
    tam: f32,
    relleno: bool,
    color: Color32,
    accent: Color32,
    grosor: f32,
) {
    let s = tam / 20.0;
    let mut pts = Vec::with_capacity(41);
    for i in 0..=40 {
        let t = i as f32 / 40.0 * std::f32::consts::TAU;
        let x = 16.0 * t.sin().powi(3);
        let y = -(13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos());
        pts.push(Pos2::new(c.x + x * 0.55 * s, c.y + (y * 0.55 + 0.6) * s));
    }
    if relleno {
        let mut m = egui::Mesh::default();
        m.colored_vertex(c, accent);
        for pt in &pts {
            m.colored_vertex(*pt, accent);
        }
        let n = pts.len();
        for i in 0..n {
            m.add_triangle(0, (i + 1) as u32, ((i + 1) % n + 1) as u32);
        }
        p.add(egui::Shape::mesh(m));
    } else {
        p.add(egui::Shape::line(pts, Stroke::new(grosor, color)));
    }
}

/// Mismo color con otra transparencia.
fn con_alfa(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// Recorta la textura para llenar un rectángulo sin deformarla.
fn uv_recorte(tw: usize, th: usize, ratio_caja: f32) -> Rect {
    if tw == 0 || th == 0 {
        return Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    }
    let ratio_tex = th as f32 / tw as f32;
    if (ratio_tex - ratio_caja).abs() < 0.01 {
        return Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    }
    if ratio_tex > ratio_caja {
        let frac = ratio_caja / ratio_tex;
        let m = (1.0 - frac) / 2.0;
        Rect::from_min_max(Pos2::new(0.0, m), Pos2::new(1.0, 1.0 - m))
    } else {
        let frac = ratio_tex / ratio_caja;
        let m = (1.0 - frac) / 2.0;
        Rect::from_min_max(Pos2::new(m, 0.0), Pos2::new(1.0 - m, 1.0))
    }
}

/// Título visible de una tarjeta: el propio si existe; si no, los tags.
fn titulo_post(p: &crate::booru::Post) -> &str {
    if !p.titulo.is_empty() && (p.fuente == Source::EHentai || p.titulo != "galería desde enlace")
    {
        &p.titulo
    } else {
        p.tags.trim()
    }
}

/// Alto (sin el pie) de la miniatura en la cuadrícula masonry.
fn aspecto_post(p: &crate::booru::Post, thumbs: &HashMap<(Source, u64), Tex>) -> f32 {
    match thumbs.get(&(p.fuente, p.id)) {
        Some(t) if t.w > 0 && t.h > 0 => (t.h as f32 / t.w as f32).clamp(0.80, 1.85),
        _ => match p.fuente {
            Source::EHentai => 1.42,
            _ if p.is_video => 1.0,
            _ => 1.30,
        },
    }
}

/// Marco de hoja inferior pegada al borde de abajo, con esquinas grandes
/// arriba. `entera` la deja redondeada también abajo (cuando flota).
fn marco_inferior(entera: bool) -> egui::Frame {
    let radio = if entera {
        egui::CornerRadius::same(28)
    } else {
        egui::CornerRadius {
            nw: 28,
            ne: 28,
            sw: 0,
            se: 0,
        }
    };
    egui::Frame::new()
        .fill(HOJA)
        .corner_radius(radio)
        .stroke(Stroke::new(1.0, LINEA))
        .inner_margin(egui::Margin {
            left: 18,
            right: 18,
            top: 6,
            bottom: 22,
        })
        .outer_margin(egui::Margin::ZERO)
}

/// Botón redondo de icono dibujado (cabeceras, visor, acciones).
fn boton_icono_redondo(
    ui: &mut egui::Ui,
    rect: Rect,
    id: Id,
    ic: Icono,
    relleno: Color32,
    borde: Stroke,
    color: Color32,
) -> bool {
    let resp = ui.interact(rect, id, Sense::click());
    let p = ui.painter();
    let radio = rect.width().min(rect.height()) / 2.0;
    p.rect_filled(rect, radio, relleno);
    if borde != Stroke::NONE {
        p.rect_stroke(rect, radio, borde, egui::StrokeKind::Inside);
    }
    pintar_icono(
        p,
        rect.center(),
        rect.width().min(rect.height()) * 0.44,
        ic,
        color,
        1.8,
    );
    resp.clicked()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EstiloBoton {
    Primario,
    Secundario,
    Suave,
}

fn boton_p(
    texto: impl Into<String>,
    estilo: EstiloBoton,
    accent: Color32,
) -> egui::Button<'static> {
    let (relleno, borde, color) = match estilo {
        EstiloBoton::Primario => (accent, Stroke::NONE, Color32::from_rgb(18, 15, 24)),
        EstiloBoton::Secundario => (SUPERFICIE_2, Stroke::new(1.0, LINEA), TEXTO),
        EstiloBoton::Suave => (
            accent.gamma_multiply(0.16),
            Stroke::new(1.0, accent.gamma_multiply(0.45)),
            accent,
        ),
    };
    egui::Button::new(RichText::new(texto.into()).size(15.5).strong().color(color))
        .fill(relleno)
        .stroke(borde)
        .corner_radius(999.0)
        .min_size(Vec2::new(0.0, 46.0))
}

/// Campo de texto redondeado tipo píldora.
fn campo_pildora(
    ui: &mut egui::Ui,
    texto: &mut String,
    hint: &str,
    ancho: f32,
    alto: f32,
    tam: f32,
) -> egui::Response {
    // La píldora se dimensiona a mano (alto exacto) y el campo de texto se
    // centra dentro: el TextEdit trae su propia altura y desbordaría.
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ancho, alto), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, alto / 2.0, SUPERFICIE);
    p.rect_stroke(
        rect,
        alto / 2.0,
        Stroke::new(1.0, LINEA),
        egui::StrokeKind::Inside,
    );
    let edit_rect = Rect::from_min_max(
        Pos2::new(rect.left() + 16.0, rect.top()),
        Pos2::new(rect.right() - 16.0, rect.bottom()),
    );
    let mut resp = None;
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(edit_rect)
            .layout(egui::Layout::left_to_right(Align::Center)),
        |ui| {
            resp = Some(
                ui.add(
                    egui::TextEdit::singleline(texto)
                        .frame(egui::Frame::NONE)
                        .hint_text(hint)
                        .font(FontId::proportional(tam))
                        .desired_width(edit_rect.width()),
                ),
            );
        },
    );
    let r = resp.expect("el campo siempre se pinta");
    if ui.input(|i| i.pointer.any_click()) && ui.rect_contains_pointer(rect) {
        r.request_focus();
    }
    r
}

/// Pequeña flecha hacia abajo para los botones que abren una hoja.
fn pintar_chevron_abajo(p: &egui::Painter, c: Pos2, color: Color32) {
    let st = Stroke::new(1.6, color);
    p.line_segment(
        [Pos2::new(c.x - 4.5, c.y - 2.2), Pos2::new(c.x, c.y + 2.4)],
        st,
    );
    p.line_segment(
        [Pos2::new(c.x + 4.5, c.y - 2.2), Pos2::new(c.x, c.y + 2.4)],
        st,
    );
}

/// Botón píldora de la cabecera que abre una hoja: icono + etiqueta +
/// flechita abajo. Para orígenes pinta el icono propio de la fuente.
fn boton_selector(
    ui: &mut egui::Ui,
    ancho: f32,
    etiqueta: &str,
    ic: Icono,
    origen: Option<Source>,
    color_ic: Color32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ancho, 42.0), Sense::click());
    let p = ui.painter();
    let relleno = if resp.is_pointer_button_down_on() {
        SUPERFICIE
    } else if resp.hovered() {
        Color32::from_rgb(48, 45, 62)
    } else {
        SUPERFICIE_2
    };
    p.rect_filled(rect, 21.0, relleno);
    p.rect_stroke(
        rect,
        21.0,
        Stroke::new(1.0, LINEA),
        egui::StrokeKind::Inside,
    );
    let centro_ic = Pos2::new(rect.left() + 22.0, rect.center().y);
    if let Some(s) = origen {
        pintar_icono_origen(p, centro_ic, 17.0, s, color_ic, 1.7);
    } else {
        pintar_icono(p, centro_ic, 17.0, ic, color_ic, 1.7);
    }
    p.text(
        Pos2::new(rect.left() + 42.0, rect.center().y),
        Align2::LEFT_CENTER,
        etiqueta,
        FontId::proportional(14.5),
        TEXTO,
    );
    pintar_chevron_abajo(p, Pos2::new(rect.right() - 16.0, rect.center().y), APAGADO);
    resp
}

/// Fila de una búsqueda reciente en su hoja: lupa, texto y flechita.
fn fila_reciente(ui: &mut egui::Ui, texto: &str) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::click());
    let p = ui.painter();
    if resp.hovered() || resp.is_pointer_button_down_on() {
        p.rect_filled(rect, 12.0, Color32::from_white_alpha(7));
    }
    pintar_icono(
        p,
        Pos2::new(rect.left() + 18.0, rect.center().y),
        16.0,
        Icono::Lupa,
        APAGADO,
        1.7,
    );
    p.text(
        Pos2::new(rect.left() + 42.0, rect.center().y),
        Align2::LEFT_CENTER,
        texto,
        FontId::proportional(15.0),
        TEXTO,
    );
    pintar_icono(
        p,
        Pos2::new(rect.right() - 16.0, rect.center().y),
        13.0,
        Icono::Siguiente,
        APAGADO,
        1.7,
    );
    resp
}

#[derive(Clone, Copy, Debug)]
enum PagerAccion {
    Ir(usize),
    AbrirSalto,
}

/// Píldora paginadora «‹ pág N ›». Las flechas cambian de página y el
/// centro abre/cierra el salto compacto.
fn pager_pildora(
    ui: &mut egui::Ui,
    page: usize,
    puede_mas: bool,
    accent: Color32,
) -> Option<PagerAccion> {
    let texto = format!("pág {}", page + 1);
    let w = (ui
        .painter()
        .layout_no_wrap(texto.clone(), FontId::proportional(13.5), accent)
        .size()
        .x
        + 96.0)
        .max(126.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 40.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 20.0, SUPERFICIE_2);
    p.rect_stroke(
        rect,
        20.0,
        Stroke::new(1.0, LINEA),
        egui::StrokeKind::Inside,
    );
    let izq = Rect::from_center_size(
        Pos2::new(rect.left() + 22.0, rect.center().y),
        Vec2::splat(36.0),
    );
    let der = Rect::from_center_size(
        Pos2::new(rect.right() - 22.0, rect.center().y),
        Vec2::splat(36.0),
    );
    let centro = Rect::from_min_max(
        Pos2::new(izq.right() + 2.0, rect.top()),
        Pos2::new(der.left() - 2.0, rect.bottom()),
    );
    let r_izq = ui.interact(izq, Id::unique(("fh_pager_izq", page)), Sense::click());
    let r_der = ui.interact(der, Id::unique(("fh_pager_der", page)), Sense::click());
    let r_centro = ui.interact(
        centro,
        Id::unique(("fh_pager_centro", page)),
        Sense::click(),
    );
    let color_izq = if page > 0 {
        TEXTO
    } else {
        con_alfa(APAGADO, 90)
    };
    let color_der = if puede_mas {
        TEXTO
    } else {
        con_alfa(APAGADO, 90)
    };
    let color_txt = if r_centro.hovered() { TEXTO } else { accent };
    let fuente = FontId::proportional(13.5);
    let ancho_txt = p
        .layout_no_wrap(texto.clone(), fuente.clone(), color_txt)
        .size()
        .x;
    let grupo_w = ancho_txt + 12.0;
    let x0 = centro.center().x - grupo_w * 0.5;
    p.text(
        Pos2::new(x0, centro.center().y),
        Align2::LEFT_CENTER,
        &texto,
        fuente,
        color_txt,
    );
    pintar_chevron_abajo(
        p,
        Pos2::new(x0 + ancho_txt + 7.0, centro.center().y),
        color_txt,
    );
    pintar_icono(p, izq.center(), 15.0, Icono::Atras, color_izq, 1.8);
    pintar_icono(p, der.center(), 15.0, Icono::Siguiente, color_der, 1.8);
    if r_izq.clicked() && page > 0 {
        return Some(PagerAccion::Ir(page - 1));
    }
    if r_der.clicked() && puede_mas {
        return Some(PagerAccion::Ir(page + 1));
    }
    if r_centro.clicked() {
        return Some(PagerAccion::AbrirSalto);
    }
    None
}

fn chip(ui: &mut egui::Ui, texto: &str, activo: bool, accent: Color32) -> egui::Response {
    let (relleno, borde, color) = if activo {
        (accent, Stroke::NONE, Color32::from_rgb(18, 15, 24))
    } else {
        (
            SUPERFICIE_2,
            Stroke::new(1.0, LINEA),
            Color32::from_rgb(214, 210, 228),
        )
    };
    ui.add(
        egui::Button::new(RichText::new(texto).size(14.0).strong().color(color))
            .fill(relleno)
            .stroke(borde)
            .corner_radius(999.0)
            .min_size(Vec2::new(0.0, 38.0)),
    )
}

/// Título de sección del perfil, sin mayúsculas diminutas ni cajas.
fn titulo_seccion(ui: &mut egui::Ui, texto: &str) {
    ui.add_space(18.0);
    ui.label(RichText::new(texto).size(18.0).strong().color(TEXTO));
    ui.add_space(4.0);
}

/// Fila limpia estilo ajustes: etiqueta, valor a la derecha y «›».
fn fila_limpia(
    ui: &mut egui::Ui,
    etiqueta: &str,
    valor: &str,
    flecha: bool,
    ultima: bool,
) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::click());
    let p = ui.painter();
    if resp.hovered() || resp.is_pointer_button_down_on() {
        p.rect_filled(rect, 12.0, Color32::from_white_alpha(6));
    }
    p.text(
        Pos2::new(rect.left() + 2.0, rect.center().y),
        Align2::LEFT_CENTER,
        etiqueta,
        FontId::proportional(16.0),
        TEXTO,
    );
    if !valor.is_empty() {
        p.text(
            Pos2::new(
                rect.right() - if flecha { 24.0 } else { 2.0 },
                rect.center().y,
            ),
            Align2::RIGHT_CENTER,
            valor,
            FontId::proportional(14.0),
            APAGADO,
        );
    }
    if flecha {
        let c = Pos2::new(rect.right() - 10.0, rect.center().y);
        let color = Color32::from_rgb(130, 126, 150);
        p.line_segment(
            [Pos2::new(c.x - 3.0, c.y - 5.0), Pos2::new(c.x + 2.0, c.y)],
            Stroke::new(1.6, color),
        );
        p.line_segment(
            [Pos2::new(c.x - 3.0, c.y + 5.0), Pos2::new(c.x + 2.0, c.y)],
            Stroke::new(1.6, color),
        );
    }
    if !ultima {
        p.line_segment(
            [
                Pos2::new(rect.left() + 2.0, rect.bottom() - 0.5),
                Pos2::new(rect.right() - 2.0, rect.bottom() - 0.5),
            ],
            Stroke::new(1.0, Color32::from_rgb(38, 36, 50)),
        );
    }
    resp
}

/// Fila de selección estilo «Filtrar por»: texto grande y círculo de
/// selección a la derecha.
fn fila_radio(ui: &mut egui::Ui, texto: &str, activo: bool, accent: Color32) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 58.0), Sense::click());
    let p = ui.painter();
    if resp.hovered() || resp.is_pointer_button_down_on() {
        p.rect_filled(rect, 12.0, Color32::from_white_alpha(6));
    }
    p.text(
        Pos2::new(rect.left() + 4.0, rect.center().y),
        Align2::LEFT_CENTER,
        texto,
        FontId::proportional(16.5),
        if activo {
            TEXTO
        } else {
            Color32::from_rgb(224, 221, 236)
        },
    );
    let centro = Pos2::new(rect.right() - 18.0, rect.center().y);
    if activo {
        p.circle_filled(centro, 10.0, accent);
        p.circle_filled(centro, 4.0, Color32::from_rgb(18, 15, 24));
    } else {
        p.circle_stroke(
            centro,
            10.0,
            Stroke::new(1.5, Color32::from_rgb(96, 92, 116)),
        );
    }
    resp
}

/// Muestra una hoja modal en una sola capa: la cortina queda detrás del
/// contenido y nunca se sube por delante ni se come los toques. Devuelve
/// el resultado del contenido y si se tocó fuera de la hoja.
fn modal_hoja<R>(
    ctx: &egui::Context,
    id: Id,
    ancho: f32,
    ancla: (Align2, Vec2),
    entera: bool,
    contenido: impl FnOnce(&mut egui::Ui) -> R,
) -> (R, bool) {
    let area = egui::Modal::default_area(id).anchor(ancla.0, ancla.1);
    let resp = egui::Modal::new(id)
        .area(area)
        .backdrop_color(Color32::from_black_alpha(160))
        .frame(marco_inferior(entera))
        .show(ctx, |ui| {
            ui.set_width(ancho);
            contenido(ui)
        });
    (resp.inner, resp.backdrop_response.clicked())
}

/// Descripción corta de un origen para la hoja de «Fuente por defecto».
fn descripcion_fuente(s: Source) -> &'static str {
    match s {
        Source::Todas => "Todos los boorus a la vez",
        Source::Video => "Solo vídeos de 4 boorus",
        Source::EHentai => "Galerías y mangas",
        Source::Danbooru => "El archivo grande de anime y manga",
        Source::Xbooru => "Mucho NSFW, estilo Gelbooru",
        Source::Safebooru => "Solo contenido seguro",
        Source::E621 => "Furry, con vídeos webm",
        Source::Yande => "Anime general en japonés",
    }
}

/// Icono que representa a cada origen.
fn pintar_icono_origen(
    p: &egui::Painter,
    c: Pos2,
    tam: f32,
    s: Source,
    color: Color32,
    grosor: f32,
) {
    let ic = match s {
        Source::Todas => Icono::Cuadricula,
        Source::Video => Icono::Play,
        Source::EHentai => Icono::Libro,
        _ => Icono::Imagen,
    };
    pintar_icono(p, c, tam, ic, color, grosor);
}

/// Fila de origen en la hoja de «Fuente por defecto»: insignia redonda con
/// icono, nombre, descripción y círculo de selección.
fn fila_origen(ui: &mut egui::Ui, s: Source, activo: bool, accent: Color32) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 66.0), Sense::click());
    let p = ui.painter();
    if resp.hovered() || resp.is_pointer_button_down_on() {
        p.rect_filled(rect, 14.0, Color32::from_white_alpha(6));
    }
    let badge = Pos2::new(rect.left() + 24.0, rect.center().y);
    if activo {
        p.circle_filled(badge, 18.0, con_alfa(accent, 44));
        p.circle_stroke(badge, 18.0, Stroke::new(1.2, con_alfa(accent, 150)));
    } else {
        p.circle_filled(badge, 18.0, SUPERFICIE_2);
    }
    let color_ic = if activo {
        accent
    } else {
        Color32::from_rgb(206, 202, 224)
    };
    pintar_icono_origen(p, badge, 17.0, s, color_ic, 1.7);
    p.text(
        Pos2::new(rect.left() + 52.0, rect.center().y - 8.0),
        Align2::LEFT_CENTER,
        s.label(),
        FontId::proportional(16.0),
        TEXTO,
    );
    // La descripción se recorta con puntos suspensivos si no cabe antes
    // del círculo de selección.
    let fuente = FontId::proportional(12.0);
    let max_w = (rect.right() - 42.0) - (rect.left() + 52.0);
    let mut desc = descripcion_fuente(s).to_string();
    if p.layout_no_wrap(desc.clone(), fuente.clone(), APAGADO)
        .size()
        .x
        > max_w
    {
        while desc.chars().count() > 1 {
            let mut corto: String = desc.chars().collect();
            corto.pop();
            if p.layout_no_wrap(format!("{corto}…"), fuente.clone(), APAGADO)
                .size()
                .x
                <= max_w
            {
                desc = corto;
                break;
            }
            desc = corto;
        }
        desc.push('…');
    }
    p.text(
        Pos2::new(rect.left() + 52.0, rect.center().y + 11.0),
        Align2::LEFT_CENTER,
        &desc,
        fuente,
        APAGADO,
    );
    let centro = Pos2::new(rect.right() - 18.0, rect.center().y);
    if activo {
        p.circle_filled(centro, 10.0, accent);
        p.circle_filled(centro, 4.0, Color32::from_rgb(18, 15, 24));
    } else {
        p.circle_stroke(
            centro,
            10.0,
            Stroke::new(1.5, Color32::from_rgb(96, 92, 116)),
        );
    }
    resp
}

impl FemApp {
    // ------------------------------------------------------------------
    // Entrada de la interfaz táctil
    // ------------------------------------------------------------------

    /// Pide el modo inmersivo real al arrancar y cada vez que la app
    /// recupera el foco, y aprovecha para medir el corte de cámara.
    fn movil_inmersivo(&mut self, ui: &egui::Ui) {
        let ahora = Instant::now();
        let foco = ui.input(|i| i.focused);
        if self.movil.foco_antes.is_none() {
            self.movil.foco_antes = Some(foco);
            self.movil.inmersivo_fin = Some(ahora + Duration::from_millis(1800));
            self.movil.inmersivo_prox = ahora;
        } else if self.movil.foco_antes != Some(foco) {
            self.movil.foco_antes = Some(foco);
            if foco {
                self.movil.inmersivo_fin = Some(ahora + Duration::from_millis(1200));
                self.movil.inmersivo_prox = ahora;
            }
        }
        if let Some(fin) = self.movil.inmersivo_fin {
            if ahora >= self.movil.inmersivo_prox {
                if let Ok(Some(top)) = crate::android::pantalla_inmersiva() {
                    self.movil.safe_top = top;
                }
                self.movil.inmersivo_prox = ahora + Duration::from_millis(170);
            }
            if ahora >= fin {
                self.movil.inmersivo_fin = None;
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(180));
            }
        }
    }

    pub(super) fn ui_movil(&mut self, ui: &mut egui::Ui) {
        self.enter_consumed = false;
        self.drain();
        if self.busy || self.full_loading {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }
        self.movil_inmersivo(ui);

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
        // Toque largo: se mide aquí porque egui necesita fotogramas
        // durante la pulsación. Solo se repinta mientras el gesto siga
        // siendo un toque quieto (no un scroll).
        if ui.input(|i| i.pointer.any_down()) {
            if self.movil.presion.is_none() {
                self.movil.presion = Some(std::time::Instant::now());
                self.movil.presion_pos = ui.input(|i| i.pointer.interact_pos());
                self.movil.pulso_hecho = false;
            }
            let origen = self.movil.presion_pos;
            let actual = ui.input(|i| i.pointer.interact_pos());
            let movio = match (origen, actual) {
                (Some(o), Some(a)) => (a - o).length() > 14.0,
                _ => false,
            };
            let vencido = self
                .movil
                .presion
                .is_some_and(|t| t.elapsed() >= Duration::from_millis(1100));
            if !self.movil.pulso_hecho && !movio && !vencido {
                ui.ctx().request_repaint_after(Duration::from_millis(70));
            }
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
            // Avisos útiles también dentro del visor (guardar, error…).
            self.movil_status(ui);
            return;
        }

        // Lienzo de borde a borde: el contenido llega hasta abajo y pasa
        // por detrás del dock flotante, como en las capturas.
        let full = ui.max_rect();
        let safe = self.movil.safe_top;
        ui.painter().rect_filled(full, 0.0, self.bg);

        // La cabecera (buscador y botones de origen/recientes) se mide
        // primero y el contenido empieza siempre justo debajo, sin solapes.
        let mut cab_h = safe + 8.0;
        if matches!(self.movil.sec, Sec::Feed | Sec::Buscar) {
            let con_busqueda = self.movil.sec == Sec::Buscar;
            let mut medido = safe + 8.0;
            let cab_max =
                Rect::from_min_max(full.left_top(), Pos2::new(full.right(), full.bottom()));
            ui.scope_builder(egui::UiBuilder::new().max_rect(cab_max), |ui| {
                self.movil_cabecera_busqueda(ui, con_busqueda);
                medido = ui.min_rect().height();
            });
            cab_h = medido.max(safe + 8.0);
        }
        let contenido = Rect::from_min_max(
            Pos2::new(full.left() + 12.0, full.top() + cab_h + 8.0),
            Pos2::new(full.right() - 12.0, full.bottom()),
        );
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(contenido),
            |ui| match self.movil.sec {
                Sec::Feed => self.movil_grid(ui, Modo::Feed),
                Sec::Buscar => self.movil_buscar(ui),
                Sec::Favoritas => self.movil_favoritas(ui),
                Sec::Perfil => self.movil_perfil(ui),
            },
        );
        self.movil_nav(ui, full);

        if self.movil.filtros {
            self.movil_filtros_hoja(ui.ctx());
        }
        self.movil_origen_hoja(ui.ctx());
        self.movil_recientes_hoja(ui.ctx());
        self.movil_pagina_hoja(ui.ctx());
        self.movil_avatar_hoja(ui.ctx());
        self.movil_copias_hoja(ui.ctx());

        // Vista previa de galería E-Hentai (si está abierta).
        self.eh_vista_ui(ui.ctx());

        // Aviso flotante del estado (arriba, sin estorbar).
        self.movil_status(ui);
    }

    // ------------------------------------------------------------------
    // Navegación (dock flotante)
    // ------------------------------------------------------------------

    fn movil_nav(&mut self, ui: &mut egui::Ui, full: Rect) {
        let accent = self.accent;
        let ancho = (full.width() - 32.0).clamp(240.0, 344.0);
        let dock = Rect::from_min_size(
            Pos2::new(
                full.center().x - ancho / 2.0,
                full.bottom() - DOCK_H - DOCK_MARGEN,
            ),
            Vec2::new(ancho, DOCK_H),
        );
        let actual = self.movil.sec;
        let mut ir: Option<Sec> = None;
        egui::Area::new(Id::unique("fh_dock"))
            .order(egui::Order::Middle)
            .fixed_pos(dock.left_top())
            .constrain(false)
            .show(ui.ctx(), |ui| {
                let (base, _) = ui.allocate_exact_size(dock.size(), Sense::hover());
                let p = ui.painter();
                // Sombra suave y cuerpo de cristal oscuro.
                p.rect_filled(
                    base.translate(Vec2::new(0.0, 3.0)),
                    DOCK_H / 2.0,
                    Color32::from_black_alpha(130),
                );
                p.rect_filled(base, DOCK_H / 2.0, con_alfa(SUPERFICIE, 244));
                p.rect_stroke(
                    base,
                    DOCK_H / 2.0,
                    Stroke::new(1.0, LINEA),
                    egui::StrokeKind::Inside,
                );
                let w = (base.width() - 12.0) / 4.0;
                let alto = base.height() - 10.0;
                let objetivo = match actual {
                    Sec::Feed => 0.0,
                    Sec::Buscar => 1.0,
                    Sec::Favoritas => 2.0,
                    Sec::Perfil => 3.0,
                } * w;
                let x = ui
                    .ctx()
                    .animate_value_with_time(Id::unique("fh_nav_pill"), objetivo, 0.16);
                let pildora = Rect::from_min_size(
                    Pos2::new(base.left() + 6.0 + x, base.top() + 5.0),
                    Vec2::new(w - 4.0, alto),
                );
                p.rect_filled(pildora, alto / 2.0, con_alfa(accent, 40));
                for (i, sec) in [Sec::Feed, Sec::Buscar, Sec::Favoritas, Sec::Perfil]
                    .into_iter()
                    .enumerate()
                {
                    let r = Rect::from_min_size(
                        Pos2::new(base.left() + 6.0 + i as f32 * w, base.top() + 5.0),
                        Vec2::new(w, alto),
                    );
                    let resp = ui.interact(r, Id::unique(("fh_dock_item", i)), Sense::click());
                    let activo = sec == actual;
                    let color = if activo { accent } else { APAGADO };
                    let ic = match sec {
                        Sec::Feed => Icono::Casa,
                        Sec::Buscar => Icono::Lupa,
                        Sec::Favoritas => Icono::Corazon,
                        Sec::Perfil => Icono::Usuario,
                    };
                    if sec == Sec::Favoritas && activo {
                        pintar_corazon(
                            p,
                            r.center() - Vec2::new(0.0, 8.0),
                            22.0,
                            true,
                            color,
                            accent,
                            1.8,
                        );
                    } else {
                        pintar_icono(p, r.center() - Vec2::new(0.0, 8.0), 22.0, ic, color, 1.8);
                    }
                    p.text(
                        r.center() + Vec2::new(0.0, 15.0),
                        Align2::CENTER_CENTER,
                        sec.label(),
                        FontId::proportional(10.5),
                        color,
                    );
                    if resp.clicked() && !activo {
                        ir = Some(sec);
                    }
                }
            });
        if let Some(sec) = ir {
            self.movil_ir(sec);
        }
    }

    pub(super) fn movil_ir(&mut self, sec: Sec) {
        self.movil.hoja = None;
        self.movil.ajuste = None;
        self.movil.filtros = false;
        self.movil.origen_hoja = false;
        self.movil.recientes_hoja = false;
        self.movil.pagina_hoja = false;
        self.eh_vista = None;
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
                // La primera vez que se entra en Buscar (en Android el
                // arranque ya no lanza búsqueda) se pide la exploración
                // de lo más reciente.
                if self.posts.is_empty() && !self.busy {
                    self.start_search(0);
                }
            }
            Sec::Favoritas => {
                self.rebuild_fav_posts();
                self.set_tab(Tab::Favoritas);
            }
            Sec::Perfil => {
                if self.tab != Tab::Perfil {
                    self.set_tab(Tab::Perfil);
                }
            }
        }
    }

    /// Tras importar una copia: se recarga todo el estado desde disco
    /// (tema, avatar, favoritas, ajustes) y se relanza la sección actual.
    pub(super) fn movil_recargar_todo(&mut self) {
        self.store = crate::data::Store::load();
        self.load_avatar_texture();
        self.accent = super::parse_hex(&self.store.perfil.acento);
        super::apply_theme(
            &self.ctx,
            self.accent,
            super::bg_of(&self.store.perfil.fondo),
        );
        self.thumbs.clear();
        self.progreso_firma.clear();
        self.posts.clear();
        self.feed_posts.clear();
        self.fav_posts.clear();
        self.page = 0;
        self.tags.clear();
        self.page_jump.clear();
        self.eh_clave = None;
        self.eh_vista = None;
        self.eh_ultima.clear();
        self.suelto = None;
        self.close_viewer();
        self.movil.hoja = None;
        self.movil.ajuste = None;
        self.movil.filtros = false;
        self.movil.origen_hoja = false;
        self.movil.recientes_hoja = false;
        self.movil.pagina_hoja = false;
        self.movil.avatar_hoja = false;
        self.movil.copias_hoja = false;
        self.movil.copia_confirmar = None;
        self.movil.fotos_galeria.clear();
        self.movil.grid_gen += 1;
        self.rebuild_fav_posts();
        match self.movil.sec {
            Sec::Feed => {
                self.tab = Tab::Feed;
                self.start_feed();
            }
            Sec::Buscar => {
                self.tab = Tab::Galeria;
                self.start_search(0);
            }
            Sec::Favoritas => {
                self.tab = Tab::Favoritas;
                self.ensure_fav_thumbs();
            }
            Sec::Perfil => {
                self.tab = Tab::Perfil;
            }
        }
    }

    /// «Atrás» dentro de la app: cierra lo que esté abierto, de dentro
    /// hacia fuera. En la raíz (Feed) no hace nada y Android sale solo.
    fn movil_atras(&mut self) {
        if self.eh_vista.take().is_some() {
            return;
        }
        if self.movil.copia_confirmar.take().is_some() {
            return;
        }
        if self.movil.copias_hoja {
            self.movil.copias_hoja = false;
            return;
        }
        if self.movil.avatar_hoja {
            self.movil.avatar_hoja = false;
            return;
        }
        if self.movil.filtros {
            self.movil.filtros = false;
            return;
        }
        if self.movil.origen_hoja {
            self.movil.origen_hoja = false;
            return;
        }
        if self.movil.recientes_hoja {
            self.movil.recientes_hoja = false;
            return;
        }
        if self.movil.pagina_hoja {
            self.movil.pagina_hoja = false;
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
        if self.movil.sec != Sec::Feed {
            self.movil_ir(Sec::Feed);
        }
    }

    // ------------------------------------------------------------------
    // Cabecera de búsqueda + chips de fuente
    // ------------------------------------------------------------------

    fn movil_cabecera_busqueda(&mut self, ui: &mut egui::Ui, con_busqueda: bool) {
        let accent = self.accent;
        ui.add_space(self.movil.safe_top + 6.0);
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(12, 0))
            .show(ui, |ui| {
                if con_busqueda {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        let mut enter = false;
                        let es_enlace = super::enlace_eh(&self.tags).is_some();
                        let field_w = (ui.available_width() - 48.0 - 12.0).max(80.0);
                        let edit = campo_pildora(
                            ui,
                            &mut self.tags,
                            if es_enlace {
                                "enlace de E-Hentai: pulsa abrir"
                            } else if self.store.perfil.fuente == Source::Video {
                                "Buscar vídeos por tags…"
                            } else {
                                "Buscar tags o pegar enlace…"
                            },
                            field_w,
                            46.0,
                            15.5,
                        );
                        if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            enter = true;
                        }
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(48.0), Sense::hover());
                        let go = boton_icono_redondo(
                            ui,
                            r,
                            Id::unique("fh_buscar_go"),
                            if es_enlace { Icono::Abrir } else { Icono::Lupa },
                            accent,
                            Stroke::NONE,
                            Color32::from_rgb(18, 15, 24),
                        );
                        if (go || enter) && es_enlace {
                            // Un enlace pegado abre esa galería directamente.
                            self.abrir_enlace();
                        } else if go || enter {
                            // Buscar siempre busca el texto escrito (si está
                            // vacío, explora lo más reciente): se pasa a la
                            // sección Buscar para que se vean los resultados.
                            self.movil.sec = Sec::Buscar;
                            if self.tab != Tab::Galeria {
                                self.set_tab(Tab::Galeria);
                            }
                            self.user_search(0);
                        }
                    });
                    ui.add_space(10.0);
                } else {
                    ui.add_space(2.0);
                }

                // Un solo botón para el origen (abre la hoja de fuentes) y,
                // en Buscar, otro para las búsquedas recientes. La cabecera
                // queda ligera y deja respirar al contenido.
                let fuente = self.store.perfil.fuente;
                let ancho_total = ui.available_width();
                if con_busqueda {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let disp = (ancho_total - 10.0).max(200.0);
                        let ancho_origen = (disp * 0.56).clamp(120.0, (disp - 96.0).max(120.0));
                        let ancho_rec = (disp - ancho_origen).max(90.0);
                        if boton_selector(
                            ui,
                            ancho_origen,
                            fuente.label(),
                            Icono::Imagen,
                            Some(fuente),
                            accent,
                        )
                        .clicked()
                        {
                            self.movil.origen_hoja = true;
                        }
                        if boton_selector(ui, ancho_rec, "Recientes", Icono::Reloj, None, APAGADO)
                            .clicked()
                        {
                            self.movil.recientes_hoja = true;
                        }
                    });
                } else {
                    let ancho_origen = (ancho_total * 0.58).clamp(150.0, 230.0);
                    if boton_selector(
                        ui,
                        ancho_origen,
                        fuente.label(),
                        Icono::Imagen,
                        Some(fuente),
                        accent,
                    )
                    .clicked()
                    {
                        self.movil.origen_hoja = true;
                    }
                }
                ui.add_space(4.0);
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
                ui.add_space(90.0);
                let (r, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 32.0, SUPERFICIE);
                pintar_icono(
                    ui.painter(),
                    r.center(),
                    28.0,
                    match modo {
                        Modo::Feed => Icono::Casa,
                        Modo::Buscar => Icono::Lupa,
                        Modo::Favoritas => Icono::Corazon,
                    },
                    APAGADO,
                    1.8,
                );
                ui.add_space(14.0);
                ui.label(RichText::new(texto).size(16.0).color(APAGADO));
                if self.busy {
                    ui.add_space(14.0);
                    ui.add(egui::Spinner::new().size(26.0).color(accent));
                }
            });
            return;
        }

        // Se guarda la identidad (fuente + id), no el índice: si el
        // listado se refresca entre el fotograma que pinta la tarjeta y
        // el toque, el índice abriría otra galería.
        let mut abrir: Option<(Source, u64)> = None;
        let mut abrio = false;
        let mut fav_idx: Option<usize> = None;
        let mut hoja_local: Option<usize> = None;
        let mut pulso_local = false;

        egui::ScrollArea::vertical()
            .id_salt(("grid", modo, self.movil.grid_gen))
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                if modo == Modo::Feed && self.movil_seguir_leyendo(ui) {
                    // Se abrió una galería: la lista activa ya no es esta.
                    abrio = true;
                    return;
                }

                let sep = 12.0;
                let inner = ui.available_width();
                let cols = if inner >= 560.0 { 3 } else { 2 };
                let cell_w = ((inner - sep * (cols - 1) as f32) / cols as f32).max(80.0);

                // Masonry: cada tarjeta conserva la proporción natural de
                // su miniatura y entra en la columna que esté más corta.
                let mut y_col = vec![0.0f32; cols];
                let mut sitios: Vec<(f32, f32, f32)> = Vec::with_capacity(count);
                {
                    let lista = self.active_list();
                    for p in lista.iter().take(count) {
                        let img_h = cell_w * aspecto_post(p, &self.thumbs);
                        let alto = img_h + PIE_TARJETA;
                        let mut c = 0;
                        for j in 1..cols {
                            if y_col[j] < y_col[c] - 0.5 {
                                c = j;
                            }
                        }
                        sitios.push((c as f32 * (cell_w + sep), y_col[c], img_h));
                        y_col[c] += alto + sep;
                    }
                }
                let alto_cols = y_col.iter().cloned().fold(0.0f32, f32::max);
                let (canvas, _) = ui.allocate_exact_size(
                    Vec2::new(inner, (alto_cols - sep).max(40.0)),
                    Sense::hover(),
                );
                let base = canvas.min;
                let ahora = ui.ctx().input(|i| i.time) as f32;
                let pos_dedo = ui.input(|i| i.pointer.interact_pos());
                let dedo_abajo = ui.input(|i| i.pointer.any_down());
                let presion = self.movil.presion;
                let presion_pos = self.movil.presion_pos;
                let pulso_hecho = self.movil.pulso_hecho;

                let visible = ui.clip_rect().expand(cell_w * 0.6);
                for (idx, ((x, y, img_h), p)) in sitios
                    .iter()
                    .zip(self.active_list().iter().take(count))
                    .enumerate()
                {
                    let (x, y, img_h) = (*x, *y, *img_h);
                    let card = Rect::from_min_size(
                        base + Vec2::new(x, y),
                        Vec2::new(cell_w, img_h + PIE_TARJETA),
                    );
                    if !visible.intersects(card) {
                        continue;
                    }
                    let img = Rect::from_min_size(card.min, Vec2::new(cell_w, img_h));
                    let is_fav = self.store.find_favorita(p.fuente, p.id).is_some();
                    let painter = ui
                        .painter()
                        .with_clip_rect(canvas.expand2(Vec2::new(2.0, 2.0)));

                    // Miniatura grande con esquinas muy redondeadas, sin
                    // borde ni pie negro encima.
                    match self.thumbs.get(&(p.fuente, p.id)) {
                        Some(t) if t.w > 0 && t.h > 0 => {
                            let uv = uv_recorte(t.w, t.h, img_h / cell_w);
                            egui::Image::new(&t.handle)
                                .corner_radius(RADIO_TARJETA)
                                .uv(uv)
                                .fit_to_exact_size(img.size())
                                .paint_at(ui, img);
                        }
                        _ => {
                            let pulso = 0.5 + 0.5 * (ahora * 2.2).sin();
                            painter.rect_filled(img, RADIO_TARJETA, SUPERFICIE);
                            painter.rect_filled(
                                img,
                                RADIO_TARJETA,
                                con_alfa(SUPERFICIE_2, (22.0 + 34.0 * pulso) as u8),
                            );
                            if p.is_video {
                                pintar_icono(
                                    &painter,
                                    img.center(),
                                    28.0,
                                    Icono::Abrir,
                                    APAGADO,
                                    1.8,
                                );
                            }
                            ui.ctx().request_repaint_after(Duration::from_millis(120));
                        }
                    }

                    // Corazón sobre la imagen cuando ya es favorita.
                    if is_fav {
                        let hc = Pos2::new(img.right() - 20.0, img.top() + 20.0);
                        painter.circle_filled(hc, 15.0, Color32::from_black_alpha(140));
                        pintar_corazon(&painter, hc, 16.0, true, accent, accent, 1.7);
                    }

                    // Título debajo de la imagen, sobre el lienzo.
                    let maxc = ((cell_w - 6.0) / 7.6).clamp(12.0, 32.0) as usize;
                    let (l1, l2) = dos_lineas(titulo_post(p), maxc);
                    let tx = card.left() + 2.0;
                    let ty = img.bottom() + 8.0;
                    painter.text(
                        Pos2::new(tx, ty),
                        Align2::LEFT_TOP,
                        &l1,
                        FontId::proportional(13.5),
                        TEXTO,
                    );
                    if !l2.is_empty() {
                        painter.text(
                            Pos2::new(tx, ty + 17.0),
                            Align2::LEFT_TOP,
                            &l2,
                            FontId::proportional(13.5),
                            TEXTO,
                        );
                    }

                    // Fila de datos: fuente/score a la izquierda, corazón y
                    // «···» a la derecha.
                    let meta_y = card.bottom() - 17.0;
                    let meta = if p.fuente == Source::EHentai {
                        format!("#{}", p.id)
                    } else {
                        format!("{} · {} pts", p.fuente.label(), p.score)
                    };
                    let max_meta = ((cell_w - 76.0) / 5.8).clamp(7.0, 28.0) as usize;
                    let meta = if meta.chars().count() > max_meta {
                        let mut s: String = meta.chars().take(max_meta.saturating_sub(1)).collect();
                        s.push('…');
                        s
                    } else {
                        meta
                    };
                    painter.text(
                        Pos2::new(tx, meta_y),
                        Align2::LEFT_CENTER,
                        &meta,
                        FontId::proportional(11.5),
                        APAGADO,
                    );
                    let fav_c = Pos2::new(card.right() - 52.0, meta_y);
                    let mas_c = Pos2::new(card.right() - 18.0, meta_y);
                    pintar_corazon(&painter, fav_c, 18.0, is_fav, APAGADO, accent, 1.7);
                    pintar_icono(&painter, mas_c, 18.0, Icono::Mas, APAGADO, 1.7);

                    let resp_card = ui.interact(
                        card,
                        Id::unique(("fh_card", p.fuente.label(), p.id)),
                        Sense::click(),
                    );
                    let resp_fav = ui.interact(
                        Rect::from_center_size(fav_c, Vec2::splat(38.0)),
                        Id::unique(("fh_card_fav", p.fuente.label(), p.id)),
                        Sense::click(),
                    );
                    let resp_mas = ui.interact(
                        Rect::from_center_size(mas_c, Vec2::splat(38.0)),
                        Id::unique(("fh_card_mas", p.fuente.label(), p.id)),
                        Sense::click(),
                    );

                    // Toque largo (900 ms sin mover el dedo): hoja de opciones.
                    if let (Some(t0), Some(origen), Some(pos)) = (presion, presion_pos, pos_dedo)
                        && !pulso_hecho
                        && !pulso_local
                        && t0.elapsed() >= Duration::from_millis(900)
                        && (pos - origen).length() < 14.0
                        && dedo_abajo
                        && card.contains(pos)
                    {
                        pulso_local = true;
                        hoja_local = Some(idx);
                    }
                    if resp_mas.clicked() {
                        hoja_local = Some(idx);
                    } else if resp_fav.clicked() {
                        fav_idx = Some(idx);
                    } else if resp_card.clicked() && !pulso_local && !pulso_hecho {
                        abrir.get_or_insert((p.fuente, p.id));
                    }
                }

                // Paginación de la búsqueda (no del feed ni favoritas).
                if modo == Modo::Buscar {
                    ui.add_space(6.0);
                    let hay_mas = self.store.perfil.fuente != Source::EHentai || self.eh_hay_mas;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let huecos = if self.page > 0 { 2.0 } else { 1.0 };
                        let w = ((ui.available_width() - 10.0 * (huecos - 1.0)) / huecos).max(90.0);
                        if self.page > 0 {
                            let b = ui.add_sized(
                                Vec2::new(w, 44.0),
                                boton_p("‹  Anterior", EstiloBoton::Secundario, accent),
                            );
                            if b.clicked() {
                                self.user_search(self.page - 1);
                            }
                        }
                        if hay_mas {
                            let b = ui.add_sized(
                                Vec2::new(w, 44.0),
                                boton_p("Más resultados  ›", EstiloBoton::Suave, accent),
                            );
                            if b.clicked() {
                                self.user_search(self.page + 1);
                            }
                        }
                    });
                    if self.busy {
                        ui.add_space(10.0);
                        ui.vertical_centered(|ui| {
                            ui.add(egui::Spinner::new().size(22.0).color(accent));
                        });
                    }
                }
                // Hueco para que la última fila pueda subir por encima del dock.
                ui.add_space(DOCK_H + DOCK_MARGEN + 26.0);
            });

        if pulso_local {
            self.movil.pulso_hecho = true;
        }
        if let Some(i) = hoja_local {
            self.movil.hoja = Some(i);
        }
        if let Some(i) = fav_idx {
            self.toggle_fav(i);
        }
        if abrio {
            return;
        }
        if let Some((fuente, id)) = abrir {
            self.movil_abrir_id(fuente, id);
        }
        // La hoja se repinta cada fotograma mientras esté abierta.
        if let Some(i) = self.movil.hoja {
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
        ui.label(
            RichText::new("Seguir leyendo")
                .size(18.0)
                .strong()
                .color(TEXTO),
        );
        ui.add_space(8.0);
        egui::ScrollArea::horizontal()
            .id_salt("fh_seguir")
            .auto_shrink([false, true])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .scroll_source(egui::containers::scroll_area::ScrollSource {
                scroll_bar: false,
                drag: egui::containers::scroll_area::DragScroll::Never,
                mouse_wheel: false,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    for l in &lecturas {
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(138.0, 206.0), Sense::click());
                        let p = ui.painter().with_clip_rect(rect);
                        p.rect_filled(rect, RADIO_TARJETA, SUPERFICIE);
                        let img = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 112.0));
                        let cr = egui::CornerRadius {
                            nw: 22,
                            ne: 22,
                            sw: 0,
                            se: 0,
                        };
                        match self.thumbs.get(&(l.fuente, l.id)) {
                            Some(t) if t.w > 0 && t.h > 0 => {
                                let uv = uv_recorte(t.w, t.h, img.height() / img.width());
                                egui::Image::new(&t.handle)
                                    .corner_radius(cr)
                                    .uv(uv)
                                    .fit_to_exact_size(img.size())
                                    .paint_at(ui, img);
                            }
                            _ => {
                                let t = ui.ctx().input(|i| i.time) as f32;
                                let pulso = 0.5 + 0.5 * (t * 2.2).sin();
                                p.rect_filled(img, cr, SUPERFICIE_2);
                                p.rect_filled(
                                    img,
                                    cr,
                                    con_alfa(SUPERFICIE_2, (26.0 + 30.0 * pulso) as u8),
                                );
                            }
                        }
                        let (l1, l2) = dos_lineas(&l.titulo, 20);
                        let color = TEXTO;
                        p.text(
                            Pos2::new(rect.left() + 10.0, img.bottom() + 8.0),
                            Align2::LEFT_TOP,
                            &l1,
                            FontId::proportional(12.5),
                            color,
                        );
                        if !l2.is_empty() {
                            p.text(
                                Pos2::new(rect.left() + 10.0, img.bottom() + 23.0),
                                Align2::LEFT_TOP,
                                &l2,
                                FontId::proportional(12.5),
                                color,
                            );
                        }
                        // Progreso y página.
                        let total = l.total.unwrap_or(0).max(l.pagina + 1);
                        let frac = ((l.pagina + 1) as f32 / total as f32).clamp(0.0, 1.0);
                        let linea = Rect::from_min_size(
                            Pos2::new(rect.left() + 10.0, rect.bottom() - 29.0),
                            Vec2::new(rect.width() - 20.0, 3.5),
                        );
                        p.rect_filled(linea, 2.0, LINEA);
                        p.rect_filled(
                            Rect::from_min_size(
                                linea.min,
                                Vec2::new((linea.width() * frac).max(3.0), 3.5),
                            ),
                            2.0,
                            accent,
                        );
                        p.text(
                            Pos2::new(rect.left() + 10.0, rect.bottom() - 19.0),
                            Align2::LEFT_CENTER,
                            format!("pág {} / {}", l.pagina + 1, total),
                            FontId::proportional(11.0),
                            APAGADO,
                        );

                        // × para quitarla del carrusel.
                        let x = Rect::from_center_size(
                            Pos2::new(rect.right() - 20.0, rect.top() + 20.0),
                            Vec2::splat(30.0),
                        );
                        let bx = ui.interact(x, Id::unique(("fh_seguir_x", l.id)), Sense::click());
                        p.circle_filled(x.center(), 13.0, Color32::from_black_alpha(150));
                        pintar_icono(
                            &p,
                            x.center(),
                            13.0,
                            Icono::Cerrar,
                            Color32::from_rgb(238, 235, 248),
                            1.6,
                        );
                        if bx.clicked() {
                            olvidar = Some(l.clone());
                        } else if resp.clicked() {
                            abrir = Some(l.clone());
                        }
                    }
                });
            });
        ui.add_space(14.0);

        if let Some(l) = olvidar {
            self.store.olvidar_lectura(l.fuente, l.id);
            self.progreso_firma.clear();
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
                    "sin resultados — prueba otros tags"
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
            self.iniciar_video(&p);
        } else if p.fuente == Source::EHentai {
            // E-Hentai: antes de abrir, vista previa con sus datos.
            self.abrir_vista_eh(&p);
        } else {
            self.show_post(idx);
        }
    }

    // ------------------------------------------------------------------
    // Pantalla Buscar
    // ------------------------------------------------------------------

    fn movil_buscar(&mut self, ui: &mut egui::Ui) {
        let accent = self.accent;
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let puede_mas = self.store.perfil.fuente != Source::EHentai || self.eh_hay_mas;
                if let Some(acc) = pager_pildora(ui, self.page, puede_mas, accent) {
                    match acc {
                        PagerAccion::Ir(p) => {
                            self.user_search(p);
                        }
                        PagerAccion::AbrirSalto => {
                            // `pág N` abre la hoja para saltar a otra página.
                            self.page_jump.clear();
                            self.movil.pagina_hoja = true;
                            self.movil.pagina_foco = true;
                        }
                    }
                }
            });
        });
        ui.add_space(10.0);
        self.movil_grid(ui, Modo::Buscar);
    }

    // ------------------------------------------------------------------
    // Hojas de la cabecera: origen, recientes y salto de página
    // ------------------------------------------------------------------

    /// Hoja inferior para elegir el origen desde el botón de la cabecera.
    fn movil_origen_hoja(&mut self, ctx: &egui::Context) {
        if !self.movil.origen_hoja {
            return;
        }
        let accent = self.accent;
        let pantalla = ctx.content_rect();
        let ancho = (pantalla.width() - 36.0).max(240.0);
        let alto_lista = (pantalla.height() * 0.56).max(220.0);
        let mut cerrar = false;
        let mut elegido: Option<Source> = None;
        let (_r, fuera) = modal_hoja(
            ctx,
            Id::unique("fh_origen_hoja"),
            ancho,
            (Align2::CENTER_BOTTOM, Vec2::ZERO),
            true,
            |ui| {
                asa(ui);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Origen").size(22.0).strong().color(TEXTO));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                        if boton_icono_redondo(
                            ui,
                            r,
                            Id::unique("fh_origen_x"),
                            Icono::Cerrar,
                            SUPERFICIE_2,
                            Stroke::new(1.0, LINEA),
                            TEXTO,
                        ) {
                            cerrar = true;
                        }
                    });
                });
                ui.label(
                    RichText::new("Elige de dónde ver el contenido")
                        .size(12.5)
                        .color(APAGADO),
                );
                ui.add_space(4.0);
                egui::ScrollArea::vertical()
                    .id_salt("fh_origen_lista")
                    .max_height(alto_lista)
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        for s in Source::EN_COMBO {
                            if fila_origen(ui, s, self.store.perfil.fuente == s, accent).clicked() {
                                elegido = Some(s);
                            }
                        }
                    });
            },
        );
        if fuera {
            cerrar = true;
        }
        if let Some(s) = elegido {
            if self.store.perfil.fuente != s {
                self.store.perfil.fuente = s;
                self.store.save_perfil();
                self.movil_aplicar_filtros();
            }
            cerrar = true;
        }
        if cerrar {
            self.movil.origen_hoja = false;
        }
    }

    /// Hoja inferior para elegir una búsqueda reciente.
    fn movil_recientes_hoja(&mut self, ctx: &egui::Context) {
        if !self.movil.recientes_hoja {
            return;
        }
        let pantalla = ctx.content_rect();
        let ancho = (pantalla.width() - 36.0).max(240.0);
        let alto_lista = (pantalla.height() * 0.56).max(220.0);
        let historial = self.store.historial.clone();
        let mut cerrar = false;
        let mut elegido: Option<String> = None;
        let (_r, fuera) = modal_hoja(
            ctx,
            Id::unique("fh_recientes_hoja"),
            ancho,
            (Align2::CENTER_BOTTOM, Vec2::ZERO),
            true,
            |ui| {
                asa(ui);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Recientes").size(22.0).strong().color(TEXTO));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                        if boton_icono_redondo(
                            ui,
                            r,
                            Id::unique("fh_recientes_x"),
                            Icono::Cerrar,
                            SUPERFICIE_2,
                            Stroke::new(1.0, LINEA),
                            TEXTO,
                        ) {
                            cerrar = true;
                        }
                    });
                });
                ui.label(
                    RichText::new("Toca una búsqueda para repetirla")
                        .size(12.5)
                        .color(APAGADO),
                );
                ui.add_space(4.0);
                if historial.is_empty() {
                    ui.add_space(14.0);
                    ui.label(
                        RichText::new("Aún no hay búsquedas recientes.")
                            .size(14.5)
                            .color(APAGADO),
                    );
                    ui.add_space(14.0);
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("fh_recientes_lista")
                        .max_height(alto_lista)
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            for h in &historial {
                                if fila_reciente(ui, h).clicked() {
                                    elegido = Some(h.clone());
                                }
                            }
                        });
                }
            },
        );
        if fuera {
            cerrar = true;
        }
        if let Some(h) = elegido {
            self.tags = h;
            self.user_search(0);
            cerrar = true;
        }
        if cerrar {
            self.movil.recientes_hoja = false;
        }
    }

    /// Hoja modal para escribir una página y saltar directamente a ella.
    fn movil_pagina_hoja(&mut self, ctx: &egui::Context) {
        if !self.movil.pagina_hoja {
            return;
        }
        let accent = self.accent;
        let pantalla = ctx.content_rect();
        let ancho = (pantalla.width() - 36.0).max(240.0);
        let teclado = ctx.egui_wants_keyboard_input();
        let ancla = if teclado {
            (
                Align2::CENTER_TOP,
                Vec2::new(0.0, self.movil.safe_top + 10.0),
            )
        } else {
            (Align2::CENTER_BOTTOM, Vec2::ZERO)
        };
        let mut cerrar = false;
        let mut ir = false;
        let mut enfocar = std::mem::take(&mut self.movil.pagina_foco);
        let pagina_actual = self.page + 1;
        let (_r, fuera) = modal_hoja(
            ctx,
            Id::unique("fh_pagina_hoja"),
            ancho,
            ancla,
            !teclado,
            |ui| {
                asa(ui);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Ir a página")
                            .size(22.0)
                            .strong()
                            .color(TEXTO),
                    );
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                        if boton_icono_redondo(
                            ui,
                            r,
                            Id::unique("fh_pagina_x"),
                            Icono::Cerrar,
                            SUPERFICIE_2,
                            Stroke::new(1.0, LINEA),
                            TEXTO,
                        ) {
                            cerrar = true;
                        }
                    });
                });
                ui.label(
                    RichText::new(format!("Ahora estás en la página {pagina_actual}."))
                        .size(12.5)
                        .color(APAGADO),
                );
                ui.add_space(10.0);
                let campo_w = ui.available_width();
                let campo = campo_pildora(
                    ui,
                    &mut self.page_jump,
                    "Número de página",
                    campo_w,
                    52.0,
                    19.0,
                );
                if enfocar {
                    campo.request_focus();
                    enfocar = false;
                }
                // Solo dígitos y como mucho cuatro cifras.
                let digitos: String = self
                    .page_jump
                    .chars()
                    .filter(|c| c.is_ascii_digit())
                    .take(4)
                    .collect();
                if digitos != self.page_jump {
                    self.page_jump = digitos;
                }
                if campo.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    ir = true;
                }
                ui.add_space(12.0);
                if ui
                    .add_sized(
                        Vec2::new(ui.available_width(), 48.0),
                        boton_p("Ir a la página", EstiloBoton::Primario, accent),
                    )
                    .clicked()
                {
                    ir = true;
                }
            },
        );
        if fuera {
            cerrar = true;
        }
        if ir {
            let texto = std::mem::take(&mut self.page_jump);
            match texto.trim().parse::<usize>() {
                Ok(n) if n >= 1 => {
                    self.saltar_pagina(n);
                    cerrar = true;
                }
                _ => {
                    self.status = "escribe un número de página (1, 2, 3…)".into();
                    self.movil.pagina_foco = true;
                }
            }
        }
        if cerrar {
            self.movil.pagina_hoja = false;
        }
    }

    /// Vuelve a lanzar la carga de la sección actual tras cambiar filtros
    /// o ajustes que afectan a lo que se muestra.
    fn movil_aplicar_filtros(&mut self) {
        match self.movil.sec {
            Sec::Feed => self.start_feed(),
            Sec::Buscar => self.user_search(0),
            // Cambiar contenido/fuente desde Perfil invalida la búsqueda
            // vieja: al entrar en Buscar se pedirá con lo nuevo.
            Sec::Perfil => {
                self.posts.clear();
                self.page = 0;
            }
            Sec::Favoritas => {}
        }
    }

    /// Hoja inferior «Filtrar por»: contenido, orden y, si el origen es
    /// Vídeo, sus filtros propios. Todo se aplica al momento.
    fn movil_filtros_hoja(&mut self, ctx: &egui::Context) {
        let accent = self.accent;
        let pantalla = ctx.content_rect();
        let ancho = (pantalla.width() - 36.0).max(240.0);
        let teclado = ctx.egui_wants_keyboard_input();
        let ancla = if teclado {
            (
                Align2::CENTER_TOP,
                Vec2::new(0.0, self.movil.safe_top + 10.0),
            )
        } else {
            (Align2::CENTER_BOTTOM, Vec2::ZERO)
        };
        let es_video = self.store.perfil.fuente == Source::Video;
        let es_eh = self.store.perfil.fuente == Source::EHentai;
        let excluir_antes = self.store.perfil.excluir.clone();
        let mut cerrar = false;
        let mut cambio = false;
        let (_r, fuera) = modal_hoja(
            ctx,
            Id::unique("fh_filtros_hoja"),
            ancho,
            ancla,
            !teclado,
            |ui| {
                asa(ui);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Filtrar por")
                            .size(22.0)
                            .strong()
                            .color(TEXTO),
                    );
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                        if boton_icono_redondo(
                            ui,
                            r,
                            Id::unique("fh_filtros_x"),
                            Icono::Cerrar,
                            SUPERFICIE_2,
                            Stroke::new(1.0, LINEA),
                            TEXTO,
                        ) {
                            cerrar = true;
                        }
                    });
                });
                ui.add_space(2.0);
                ui.label(RichText::new("Contenido").size(13.0).color(APAGADO));
                for r in Rating::ALL {
                    let etiqueta = match r {
                        Rating::Seguro => "Solo seguro",
                        Rating::Todo => "Todo",
                    };
                    if fila_radio(ui, etiqueta, self.store.perfil.contenido == r, accent).clicked()
                        && self.store.perfil.contenido != r
                    {
                        self.store.perfil.contenido = r;
                        cambio = true;
                    }
                }
                ui.add_space(8.0);
                ui.label(RichText::new("Orden").size(13.0).color(APAGADO));
                let ordenes: &[Sort] = if es_eh { &[Sort::Reciente] } else { &Sort::ALL };
                for o in ordenes.iter().copied() {
                    let etiqueta = match o {
                        Sort::Reciente => "Reciente",
                        Sort::Puntaje => "Mejor valorado",
                    };
                    if fila_radio(ui, etiqueta, self.store.perfil.orden == o, accent).clicked()
                        && self.store.perfil.orden != o
                    {
                        self.store.perfil.orden = o;
                        cambio = true;
                    }
                }
                if es_eh {
                    ui.label(
                        RichText::new(
                            "E-Hentai no ordena por puntuación: va siempre por lo más reciente.",
                        )
                        .size(12.0)
                        .color(APAGADO),
                    );
                }
                if es_video {
                    ui.add_space(10.0);
                    ui.label(RichText::new("Filtros de vídeo").size(13.0).color(APAGADO));
                    ui.add_space(4.0);
                    ui.label(RichText::new("Puntuación mínima").size(13.0).color(APAGADO));
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                        for (valor, etiqueta) in [
                            (0i64, "cualquiera"),
                            (50, "50+"),
                            (100, "100+"),
                            (250, "250+"),
                        ] {
                            if chip(ui, etiqueta, self.store.perfil.min_score == valor, accent)
                                .clicked()
                                && self.store.perfil.min_score != valor
                            {
                                self.store.perfil.min_score = valor;
                                cambio = true;
                            }
                        }
                    });
                    ui.add_space(8.0);
                    if chip(
                        ui,
                        "Solo HD (ancho ≥ 1280)",
                        self.store.perfil.solo_hd,
                        accent,
                    )
                    .clicked()
                    {
                        self.store.perfil.solo_hd = !self.store.perfil.solo_hd;
                        cambio = true;
                    }
                    ui.add_space(10.0);
                    ui.label(RichText::new("Excluir tags").size(13.0).color(APAGADO));
                    ui.add_space(4.0);
                    let _ = campo_pildora(
                        ui,
                        &mut self.store.perfil.excluir,
                        "ej. trap guro…",
                        ancho,
                        44.0,
                        14.0,
                    );
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let w = (ui.available_width() - 10.0) / 2.0;
                    if ui
                        .add_sized(
                            Vec2::new(w, 46.0),
                            boton_p("Restablecer", EstiloBoton::Secundario, accent),
                        )
                        .clicked()
                    {
                        let p = &mut self.store.perfil;
                        let habia = p.contenido != Rating::Todo
                            || p.orden != Sort::Reciente
                            || p.min_score != 0
                            || !p.excluir.is_empty()
                            || p.solo_hd;
                        p.contenido = Rating::Todo;
                        p.orden = Sort::Reciente;
                        p.min_score = 0;
                        p.excluir.clear();
                        p.solo_hd = false;
                        if habia {
                            cambio = true;
                        }
                    }
                    if ui
                        .add_sized(
                            Vec2::new(w, 46.0),
                            boton_p("Listo", EstiloBoton::Primario, accent),
                        )
                        .clicked()
                    {
                        cerrar = true;
                    }
                });
            },
        );
        if fuera {
            cerrar = true;
        }
        let excluir_cambio = self.store.perfil.excluir != excluir_antes;
        if cambio || excluir_cambio {
            self.store.save_perfil();
        }
        // Los toques aplican al instante; el texto de excluir, al cerrar.
        if cambio || (cerrar && excluir_cambio) {
            self.movil_aplicar_filtros();
        }
        if cerrar {
            self.movil.filtros = false;
        }
    }

    // ------------------------------------------------------------------
    // Favoritas
    // ------------------------------------------------------------------

    fn movil_favoritas(&mut self, ui: &mut egui::Ui) {
        let accent = self.accent;
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Tus favoritas")
                    .size(22.0)
                    .strong()
                    .color(TEXTO),
            );
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                // Chapita con el número de favoritas, de más reciente a
                // más antigua (el orden se aplica en `rebuild_fav_posts`).
                let n = self.store.favoritas.len();
                let texto = format!("{n} · recientes");
                let ancho = ui
                    .painter()
                    .layout_no_wrap(texto.clone(), FontId::proportional(12.5), accent)
                    .size()
                    .x
                    + 24.0;
                let (r, _) = ui.allocate_exact_size(Vec2::new(ancho, 30.0), Sense::hover());
                let p = ui.painter();
                p.rect_filled(r, 15.0, con_alfa(accent, 34));
                p.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    texto,
                    FontId::proportional(12.5),
                    accent,
                );
            });
        });
        ui.add_space(8.0);
        self.movil_grid(ui, Modo::Favoritas);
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
                ui.add_space(4.0);
                self.cabecera_perfil(ui, accent);

                titulo_seccion(ui, "Ajustes");
                egui::Frame::new()
                    .fill(SUPERFICIE)
                    .corner_radius(20.0)
                    .inner_margin(egui::Margin::symmetric(16, 2))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
                        if fila_limpia(
                            ui,
                            "Modo del visor",
                            self.store.perfil.lectura.label(),
                            true,
                            false,
                        )
                        .clicked()
                        {
                            self.movil.ajuste = Some(Ajuste::Lectura);
                        }
                        let contenido = self.store.perfil.contenido.label();
                        let contenido = match contenido {
                            "todo" => "Todo",
                            otra => otra,
                        };
                        if fila_limpia(ui, "Contenido", contenido, true, false).clicked() {
                            self.movil.ajuste = Some(Ajuste::Contenido);
                        }
                        if fila_limpia(
                            ui,
                            "Fuente por defecto",
                            self.store.perfil.fuente.label(),
                            true,
                            false,
                        )
                        .clicked()
                        {
                            self.movil.ajuste = Some(Ajuste::Fuente);
                        }
                        let mut activos: Vec<String> = Vec::new();
                        if self.store.perfil.min_score > 0 {
                            activos.push(format!("score ≥ {}", self.store.perfil.min_score));
                        }
                        if self.store.perfil.ocultar_videos {
                            activos.push("sin vídeos".into());
                        }
                        if !self.store.perfil.excluir.trim().is_empty() {
                            activos.push("exclusiones".into());
                        }
                        if self.store.perfil.solo_hd {
                            activos.push("solo HD".into());
                        }
                        let filtros_txt = if activos.is_empty() {
                            "ninguno".to_string()
                        } else {
                            format!(
                                "{} activo{}",
                                activos.len(),
                                if activos.len() == 1 { "" } else { "s" }
                            )
                        };
                        if fila_limpia(ui, "Filtros de búsqueda", &filtros_txt, true, true)
                            .clicked()
                        {
                            self.movil.filtros = true;
                        }
                    });

                titulo_seccion(ui, "Cuenta");
                let nick = self.store.perfil.nickname.trim().to_string();
                let nick_val = if nick.is_empty() {
                    "sin nombre".to_string()
                } else {
                    nick
                };
                egui::Frame::new()
                    .fill(SUPERFICIE)
                    .corner_radius(20.0)
                    .inner_margin(egui::Margin::symmetric(16, 2))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
                        let foto_val = if self.store.perfil.avatar.is_empty() {
                            "poner foto"
                        } else {
                            "cambiar"
                        };
                        if fila_limpia(ui, "Foto de perfil", foto_val, true, false).clicked() {
                            self.abrir_hoja_avatar();
                        }
                        if fila_limpia(ui, "Nombre", &nick_val, true, true).clicked() {
                            self.movil.ajuste = Some(Ajuste::Nombre);
                        }
                    });

                // Apariencia: acento y fondo, al instante.
                let mut acento_nuevo: Option<String> = None;
                let mut fondo_nuevo: Option<String> = None;
                titulo_seccion(ui, "Apariencia");
                egui::Frame::new()
                    .fill(SUPERFICIE)
                    .corner_radius(20.0)
                    .inner_margin(egui::Margin::symmetric(16, 14))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(RichText::new("Color de acento").size(13.0).color(APAGADO));
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            for (hex, nombre) in ACENTOS {
                                let col = super::parse_hex(hex);
                                let (rect, resp) =
                                    ui.allocate_exact_size(Vec2::splat(38.0), Sense::click());
                                let seleccionado =
                                    self.store.perfil.acento.eq_ignore_ascii_case(hex);
                                let p = ui.painter();
                                p.circle_filled(rect.center(), 14.0, col);
                                if seleccionado {
                                    p.circle_stroke(rect.center(), 18.0, Stroke::new(2.2, TEXTO));
                                }
                                let resp = resp.on_hover_text(nombre);
                                if resp.clicked() {
                                    acento_nuevo = Some(hex.to_string());
                                }
                            }
                        });
                        ui.add_space(14.0);
                        ui.label(RichText::new("Fondo").size(13.0).color(APAGADO));
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                            for (id, nombre) in FONDOS {
                                if chip(ui, nombre, self.store.perfil.fondo == id, accent).clicked()
                                {
                                    fondo_nuevo = Some(id.to_string());
                                }
                            }
                        });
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

                titulo_seccion(ui, "Estadísticas");
                egui::Frame::new()
                    .fill(SUPERFICIE)
                    .corner_radius(20.0)
                    .inner_margin(egui::Margin::symmetric(10, 14))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        let st = self.store.perfil.stats.clone();
                        let favs = self.store.favoritas.len() as u64;
                        let datos = [
                            ("vistas", st.vistas),
                            ("búsquedas", st.busquedas),
                            ("guardadas", st.guardadas),
                            ("favoritas", favs),
                        ];
                        let w = ui.available_width() / 4.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::ZERO;
                            for (label, valor) in datos {
                                ui.allocate_ui_with_layout(
                                    Vec2::new(w, 46.0),
                                    egui::Layout::top_down(Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(valor.to_string())
                                                .size(20.0)
                                                .strong()
                                                .color(accent),
                                        );
                                        ui.label(RichText::new(label).size(11.5).color(APAGADO));
                                    },
                                );
                            }
                        });
                    });

                if self.movil.cache_bytes.is_none() {
                    self.movil.cache_bytes = Some(crate::jobs::cache_bytes());
                }
                let cache = self.movil.cache_bytes.unwrap_or(0);
                let mut vaciar = false;
                let mut exportar = false;
                let mut importar = false;
                titulo_seccion(ui, "Datos");
                egui::Frame::new()
                    .fill(SUPERFICIE)
                    .corner_radius(20.0)
                    .inner_margin(egui::Margin::symmetric(16, 6))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
                        let valor = format!("{:.0} MB", cache as f64 / (1024.0 * 1024.0));
                        fila_limpia(ui, "Caché de miniaturas", &valor, false, true);
                        ui.add_space(4.0);
                        if ui
                            .add_sized(
                                Vec2::new(ui.available_width(), 44.0),
                                boton_p("Vaciar caché", EstiloBoton::Secundario, accent),
                            )
                            .clicked()
                        {
                            vaciar = true;
                        }
                        ui.add_space(8.0);
                        if fila_limpia(ui, "Exportar copia", "Descargas/FemHeaven", true, false)
                            .clicked()
                        {
                            exportar = true;
                        }
                        if fila_limpia(ui, "Importar copia", "reemplaza todo", true, true).clicked()
                        {
                            importar = true;
                        }
                        ui.add_space(4.0);
                    });
                if exportar {
                    self.exportar_copia();
                }
                if importar {
                    self.abrir_hoja_copias();
                }
                if vaciar {
                    let liberado = crate::jobs::vaciar_cache();
                    self.movil.cache_bytes = Some(0);
                    self.status = format!(
                        "caché vaciada: {:.0} MB liberados",
                        liberado as f64 / (1024.0 * 1024.0)
                    );
                }

                titulo_seccion(ui, "Acerca de");
                egui::Frame::new()
                    .fill(SUPERFICIE)
                    .corner_radius(20.0)
                    .inner_margin(egui::Margin::symmetric(16, 2))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
                        fila_limpia(ui, "FemHeaven", env!("CARGO_PKG_VERSION"), false, true);
                    });
                ui.add_space(DOCK_H + DOCK_MARGEN + 28.0);
            });

        // Hoja modal de un ajuste (se pinta sobre todo lo demás).
        self.movil_ajuste(ui);
    }

    // ------------------------------------------------------------------
    // Hoja «Foto de perfil» (selector de avatar)
    // ------------------------------------------------------------------

    fn abrir_hoja_avatar(&mut self) {
        self.movil.avatar_hoja = true;
        self.movil.avatar_tab = 0;
        self.movil.fotos_pedido = None;
    }

    /// Hoja modal para cambiar la foto de perfil: galería del teléfono
    /// (MediaStore, con permiso), tus favoritas o quitar la foto.
    fn movil_avatar_hoja(&mut self, ctx: &egui::Context) {
        if !self.movil.avatar_hoja {
            return;
        }
        let accent = self.accent;
        let ctx = ctx.clone();
        let pantalla = ctx.content_rect();
        let ancho = (pantalla.width() - 28.0).max(260.0);

        #[cfg(target_os = "android")]
        let permiso = crate::android::tiene_permiso_fotos();
        #[cfg(not(target_os = "android"))]
        let permiso = false;

        #[cfg(target_os = "android")]
        {
            let recien = permiso && !self.movil.fotos_permiso;
            self.movil.fotos_permiso = permiso;
            let toca_pedir = (self.movil.fotos_pedido.is_none() || recien)
                && self.movil.fotos_galeria.is_empty()
                && permiso
                && !self.movil.fotos_cargando;
            if self.movil.avatar_tab == 0 && toca_pedir {
                self.movil.fotos_pedido = Some(Instant::now());
                self.movil.fotos_cargando = true;
                let tx = self.tx.clone();
                std::thread::spawn(move || {
                    let fotos = crate::android::listar_fotos_galeria(90);
                    let _ = tx.send(Msg::FotosGaleria(fotos));
                });
            }
        }
        if self.movil.avatar_tab == 1 {
            self.ensure_fav_thumbs();
        }

        let mut cerrar = false;
        let mut foto_elegida: Option<i64> = None;
        let mut fav_elegida: Option<String> = None;
        let mut quitar = false;
        let mut pedir_permiso = false;
        let mut nueva_tab: Option<u8> = None;

        // Favoritas en el mismo orden que la pestaña Favoritas.
        let mut favs: Vec<(Source, u64, String)> = self
            .store
            .favoritas
            .iter()
            .map(|f| (f.fuente, f.id, f.archivo.clone()))
            .collect();
        favs.sort_by(|a, b| {
            let fa = self
                .store
                .favoritas
                .iter()
                .find(|f| f.fuente == a.0 && f.id == a.1)
                .map(|f| f.fecha)
                .unwrap_or(0);
            let fb = self
                .store
                .favoritas
                .iter()
                .find(|f| f.fuente == b.0 && f.id == b.1)
                .map(|f| f.fecha)
                .unwrap_or(0);
            fb.cmp(&fa)
        });
        let hay_avatar = !self.store.perfil.avatar.is_empty();

        let (_r, fuera) = modal_hoja(
            &ctx,
            Id::unique("fh_avatar_hoja"),
            ancho,
            (Align2::CENTER_BOTTOM, Vec2::ZERO),
            false,
            |ui| {
                asa(ui);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Foto de perfil")
                            .size(22.0)
                            .strong()
                            .color(TEXTO),
                    );
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                        if boton_icono_redondo(
                            ui,
                            r,
                            Id::unique("fh_avatar_x"),
                            Icono::Cerrar,
                            SUPERFICIE_2,
                            Stroke::new(1.0, LINEA),
                            TEXTO,
                        ) {
                            cerrar = true;
                        }
                    });
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if chip(
                        ui,
                        "Galería del teléfono",
                        self.movil.avatar_tab == 0,
                        accent,
                    )
                    .clicked()
                    {
                        nueva_tab = Some(0);
                    }
                    if chip(ui, "Tus favoritas", self.movil.avatar_tab == 1, accent).clicked() {
                        nueva_tab = Some(1);
                    }
                });
                ui.add_space(10.0);
                let alto_grid = (pantalla.height() * 0.52).max(150.0);
                let lado = ((ancho - 16.0) / 3.0).floor().max(64.0);
                if self.movil.avatar_tab == 0 {
                    #[cfg(target_os = "android")]
                    {
                        if !permiso {
                            ui.label(
                                RichText::new(
                                    "Para elegir una foto de tu teléfono necesito permiso para ver la galería.",
                                )
                                .size(13.5)
                                .color(APAGADO),
                            );
                            ui.add_space(12.0);
                            if ui
                                .add_sized(
                                    Vec2::new(ui.available_width(), 46.0),
                                    boton_p(
                                        "Permiso para ver fotos",
                                        EstiloBoton::Primario,
                                        accent,
                                    ),
                                )
                                .clicked()
                            {
                                pedir_permiso = true;
                            }
                        } else if self.movil.fotos_galeria.is_empty() {
                            ui.add_space(26.0);
                            ui.vertical_centered(|ui| {
                                if self.movil.fotos_cargando {
                                    ui.add(egui::Spinner::new().size(24.0).color(accent));
                                    ui.add_space(8.0);
                                    ui.label(
                                        RichText::new("leyendo tus fotos…")
                                            .size(14.0)
                                            .color(APAGADO),
                                    );
                                } else {
                                    ui.label(
                                        RichText::new("no encontré fotos en la galería")
                                            .size(14.0)
                                            .color(APAGADO),
                                    );
                                }
                            });
                            ui.add_space(26.0);
                        } else {
                            // Carga perezosa de miniaturas (unas pocas por fotograma).
                            let mut cargadas = 0;
                            for f in self.movil.fotos_galeria.iter_mut() {
                                if f.tex.is_none() && !f.fallo && !f.ruta.is_empty() && cargadas < 6
                                {
                                    match std::fs::read(&f.ruta)
                                        .ok()
                                        .and_then(|b| crate::jobs::decode_capped(&b, 220).ok())
                                    {
                                        Some(img) => {
                                            let (w, h) =
                                                (img.width() as usize, img.height() as usize);
                                            let ci = egui::ColorImage::from_rgba_unmultiplied(
                                                [w, h],
                                                img.as_raw(),
                                            );
                                            let h = ctx.load_texture(
                                                format!("fh_foto_{}", f.id),
                                                ci,
                                                egui::TextureOptions::LINEAR,
                                            );
                                            f.tex = Some(h);
                                            cargadas += 1;
                                        }
                                        None => f.fallo = true,
                                    }
                                }
                            }
                            egui::ScrollArea::vertical()
                                .id_salt("fh_avatar_galeria")
                                .max_height(alto_grid)
                                .auto_shrink([false, true])
                                .scroll_bar_visibility(
                                    egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                )
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                                    ui.horizontal_wrapped(|ui| {
                                        for f in &self.movil.fotos_galeria {
                                            let (rect, resp) = ui.allocate_exact_size(
                                                Vec2::splat(lado),
                                                Sense::click(),
                                            );
                                            let p = ui.painter();
                                            p.rect_filled(rect, 14.0, SUPERFICIE_2);
                                            if let Some(t) = &f.tex {
                                                egui::Image::new(t)
                                                    .corner_radius(14.0)
                                                    .fit_to_exact_size(Vec2::splat(lado))
                                                    .paint_at(ui, rect);
                                            } else {
                                                pintar_icono(
                                                    p,
                                                    rect.center(),
                                                    28.0,
                                                    Icono::Imagen,
                                                    APAGADO,
                                                    1.6,
                                                );
                                            }
                                            if resp.clicked() {
                                                foto_elegida = Some(f.id);
                                            }
                                        }
                                    });
                                });
                        }
                    }
                    #[cfg(not(target_os = "android"))]
                    {
                        ui.label(
                            RichText::new(
                                "La galería del teléfono solo está disponible en Android.",
                            )
                            .size(13.5)
                            .color(APAGADO),
                        );
                    }
                } else if favs.is_empty() {
                    ui.add_space(26.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("aún no tienes favoritas para elegir")
                                .size(14.0)
                                .color(APAGADO),
                        );
                    });
                    ui.add_space(26.0);
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("fh_avatar_favs")
                        .max_height(alto_grid)
                        .auto_shrink([false, true])
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                            ui.horizontal_wrapped(|ui| {
                                for (fuente, id, archivo) in &favs {
                                    let (rect, resp) =
                                        ui.allocate_exact_size(Vec2::splat(lado), Sense::click());
                                    let p = ui.painter();
                                    p.rect_filled(rect, 14.0, SUPERFICIE_2);
                                    if let Some(t) = self.thumbs.get(&(*fuente, *id)) {
                                        if t.w > 0 && t.h > 0 {
                                            let uv = uv_recorte(t.w, t.h, 1.0);
                                            egui::Image::new(&t.handle)
                                                .corner_radius(14.0)
                                                .uv(uv)
                                                .fit_to_exact_size(Vec2::splat(lado))
                                                .paint_at(ui, rect);
                                        }
                                    } else {
                                        pintar_icono(
                                            p,
                                            rect.center(),
                                            28.0,
                                            Icono::Imagen,
                                            APAGADO,
                                            1.6,
                                        );
                                    }
                                    if resp.clicked() {
                                        fav_elegida = Some(archivo.clone());
                                    }
                                }
                            });
                        });
                }
                if hay_avatar {
                    ui.add_space(12.0);
                    if ui
                        .add_sized(
                            Vec2::new(ui.available_width(), 44.0),
                            boton_p("Quitar foto", EstiloBoton::Secundario, accent),
                        )
                        .clicked()
                    {
                        quitar = true;
                    }
                }
            },
        );
        if fuera {
            cerrar = true;
        }
        if let Some(t) = nueva_tab {
            self.movil.avatar_tab = t;
            if t == 0 {
                self.movil.fotos_pedido = None;
            }
        }
        if pedir_permiso {
            #[cfg(target_os = "android")]
            {
                let _ = crate::android::pedir_permiso_fotos();
                self.movil.fotos_pedido = None;
            }
        }
        if quitar {
            self.store.clear_avatar();
            self.avatar = None;
            self.status = "foto de perfil quitada".into();
            cerrar = true;
        }
        if let Some(archivo) = fav_elegida {
            let ruta = crate::data::favoritas_dir().join(&archivo);
            match self.save_avatar_from(&ruta.to_string_lossy()) {
                Ok(()) => self.status = "foto de perfil guardada".into(),
                Err(e) => self.status = format!("avatar: {e:#}"),
            }
            cerrar = true;
        }
        if let Some(id) = foto_elegida {
            self.status = "preparando tu foto…".into();
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let dir = crate::paths::cache_root();
                let _ = std::fs::create_dir_all(&dir);
                let destino = dir.join("avatar_elegida.jpg");
                if crate::android::copiar_foto(id, &destino.to_string_lossy()) {
                    let _ = tx.send(Msg::Avatar {
                        path: destino.to_string_lossy().to_string(),
                    });
                }
            });
            cerrar = true;
        }
        if cerrar {
            self.movil.avatar_hoja = false;
        }
    }

    // ------------------------------------------------------------------
    // Copias de seguridad (exportar / importar)
    // ------------------------------------------------------------------

    fn exportar_copia(&mut self) {
        if self.movil.copia_ocupado {
            return;
        }
        self.movil.copia_ocupado = true;
        self.status = "creando copia de seguridad…".into();
        let snap = crate::data::Store {
            dir: self.store.dir.clone(),
            perfil: self.store.perfil.clone(),
            favoritas: self.store.favoritas.clone(),
            historial: self.store.historial.clone(),
            colecciones: self.store.colecciones.clone(),
            lecturas: self.store.lecturas.clone(),
        };
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let nombre = crate::backup::nombre_copia();
            let res = crate::backup::empaquetar(&snap, &snap.dir)
                .and_then(|bytes| crate::backup::guardar_copia(&nombre, &bytes));
            let _ = tx.send(Msg::CopiaExportada(res.map_err(|e| format!("{e:#}"))));
        });
    }

    fn abrir_hoja_copias(&mut self) {
        self.movil.copias_hoja = true;
        self.movil.copias = None;
        self.movil.copia_confirmar = None;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let lista = crate::backup::listar_copias();
            let _ = tx.send(Msg::Copias(lista));
        });
    }

    /// Hoja con las copias de Descargas/FemHeaven y la confirmación de
    /// importar (que reemplaza todo lo actual).
    fn movil_copias_hoja(&mut self, ctx: &egui::Context) {
        if !self.movil.copias_hoja {
            return;
        }
        let accent = self.accent;
        let ctx = ctx.clone();
        let pantalla = ctx.content_rect();
        let ancho = (pantalla.width() - 28.0).max(260.0);
        let mut cerrar = false;
        let mut elegida: Option<crate::backup::Copia> = None;
        let mut cancelar_conf = false;
        let mut confirmar = false;
        let mut rebuscar = false;

        let confirmando = self.movil.copia_confirmar.clone();
        let copias = self.movil.copias.clone();
        let (_r, fuera) = modal_hoja(
            &ctx,
            Id::unique("fh_copias_hoja"),
            ancho,
            (Align2::CENTER_BOTTOM, Vec2::ZERO),
            false,
            |ui| {
                asa(ui);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if confirmando.is_some() {
                            "Importar copia"
                        } else {
                            "Copias de seguridad"
                        })
                        .size(22.0)
                        .strong()
                        .color(TEXTO),
                    );
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                        if boton_icono_redondo(
                            ui,
                            r,
                            Id::unique("fh_copias_x"),
                            Icono::Cerrar,
                            SUPERFICIE_2,
                            Stroke::new(1.0, LINEA),
                            TEXTO,
                        ) {
                            cerrar = true;
                        }
                    });
                });
                ui.add_space(8.0);
                if let Some(c) = &confirmando {
                    ui.label(RichText::new(&c.nombre).size(15.0).strong().color(TEXTO));
                    ui.label(
                        RichText::new(crate::backup::fecha_legible(c.fecha))
                            .size(12.5)
                            .color(APAGADO),
                    );
                    ui.add_space(12.0);
                    egui::Frame::new()
                        .fill(con_alfa(Color32::from_rgb(255, 124, 138), 28))
                        .corner_radius(14.0)
                        .inner_margin(egui::Margin::symmetric(14, 12))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(
                                    "Esto reemplaza todo lo actual: perfil, favoritas, avatar, colecciones, lecturas e historial. No se puede deshacer.",
                                )
                                .size(13.0)
                                .color(TEXTO),
                            );
                        });
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let w = (ui.available_width() - 10.0) / 2.0;
                        if ui
                            .add_sized(
                                Vec2::new(w, 46.0),
                                boton_p("Cancelar", EstiloBoton::Secundario, accent),
                            )
                            .clicked()
                        {
                            cancelar_conf = true;
                        }
                        if ui
                            .add_sized(
                                Vec2::new(w, 46.0),
                                boton_p("Importar y reemplazar", EstiloBoton::Primario, accent),
                            )
                            .clicked()
                        {
                            confirmar = true;
                        }
                    });
                } else {
                    ui.label(
                        RichText::new("Descargas/FemHeaven")
                            .size(12.5)
                            .color(APAGADO),
                    );
                    ui.add_space(8.0);
                    match &copias {
                        None => {
                            ui.add_space(26.0);
                            ui.vertical_centered(|ui| {
                                ui.add(egui::Spinner::new().size(24.0).color(accent));
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new("buscando copias…").size(14.0).color(APAGADO),
                                );
                            });
                            ui.add_space(26.0);
                        }
                        Some(lista) if lista.is_empty() => {
                            ui.add_space(18.0);
                            ui.label(
                                RichText::new(
                                    "No hay copias todavía. Pulsa «Exportar copia» en Perfil, sección Datos, y aparecerán aquí.",
                                )
                                .size(13.5)
                                .color(APAGADO),
                            );
                            ui.add_space(14.0);
                            if ui
                                .add_sized(
                                    Vec2::new(ui.available_width(), 44.0),
                                    boton_p("Volver a buscar", EstiloBoton::Secundario, accent),
                                )
                                .clicked()
                            {
                                rebuscar = true;
                            }
                        }
                        Some(lista) => {
                            let alto = (pantalla.height() * 0.5).max(160.0);
                            egui::ScrollArea::vertical()
                                .id_salt("fh_copias_lista")
                                .max_height(alto)
                                .auto_shrink([false, true])
                                .scroll_bar_visibility(
                                    egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                )
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 6.0;
                                    for c in lista {
                                        let (rect, resp) = ui.allocate_exact_size(
                                            Vec2::new(ui.available_width(), 62.0),
                                            Sense::click(),
                                        );
                                        let p = ui.painter();
                                        p.rect_filled(rect, 14.0, SUPERFICIE);
                                        p.rect_stroke(
                                            rect,
                                            14.0,
                                            Stroke::new(1.0, LINEA),
                                            egui::StrokeKind::Inside,
                                        );
                                        let badge = Pos2::new(rect.left() + 26.0, rect.center().y);
                                        p.circle_filled(badge, 17.0, con_alfa(accent, 36));
                                        pintar_icono(p, badge, 16.0, Icono::Carpeta, accent, 1.7);
                                        let nombre = if c.nombre.chars().count() > 30 {
                                            let mut t: String = c.nombre.chars().take(28).collect();
                                            t.push('…');
                                            t
                                        } else {
                                            c.nombre.clone()
                                        };
                                        p.text(
                                            Pos2::new(rect.left() + 52.0, rect.center().y - 8.0),
                                            Align2::LEFT_CENTER,
                                            nombre,
                                            FontId::proportional(14.5),
                                            TEXTO,
                                        );
                                        p.text(
                                            Pos2::new(rect.left() + 52.0, rect.center().y + 11.0),
                                            Align2::LEFT_CENTER,
                                            crate::backup::fecha_legible(c.fecha),
                                            FontId::proportional(12.0),
                                            APAGADO,
                                        );
                                        if resp.clicked() {
                                            elegida = Some(c.clone());
                                        }
                                    }
                                });
                        }
                    }
                }
            },
        );
        if fuera {
            cerrar = true;
        }
        if let Some(c) = elegida {
            self.movil.copia_confirmar = Some(c);
        }
        if cancelar_conf {
            self.movil.copia_confirmar = None;
        }
        if rebuscar {
            self.abrir_hoja_copias();
        }
        if confirmar && let Some(c) = self.movil.copia_confirmar.clone() {
            if self.movil.copia_ocupado {
                return;
            }
            self.movil.copia_ocupado = true;
            self.movil.copia_confirmar = None;
            self.movil.copias_hoja = false;
            self.status = "importando copia…".into();
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let res = crate::backup::leer_copia(&c)
                    .and_then(|bytes| {
                        crate::backup::desempaquetar(&bytes, &crate::data::base_dir())
                    })
                    .map(|_| ())
                    .map_err(|e| format!("{e:#}"));
                let _ = tx.send(Msg::CopiaImportada(res));
            });
        }
        if cerrar {
            self.movil.copias_hoja = false;
            self.movil.copia_confirmar = None;
        }
    }

    /// Cabecera del perfil al estilo de las capturas: avatar circular
    /// grande, nombre protagonista, texto secundario gris y botón píldora.
    fn cabecera_perfil(&mut self, ui: &mut egui::Ui, accent: Color32) {
        let favs = self.store.favoritas.len();
        let vistas = self.store.perfil.stats.vistas;
        let nick = self.store.perfil.nickname.trim().to_string();
        let nick = if nick.is_empty() {
            "Tu rincón".to_string()
        } else {
            nick
        };
        ui.vertical_centered(|ui| {
            ui.add_space(6.0);
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(96.0), Sense::click());
            if resp.clicked() {
                self.abrir_hoja_avatar();
            }
            let p = ui.painter();
            // Halo suave + anillo de acento.
            p.circle_filled(rect.center(), 48.0, con_alfa(accent, 26));
            p.circle_filled(rect.center(), 43.0, SUPERFICIE_2);
            p.circle_stroke(rect.center(), 45.5, Stroke::new(2.2, accent));
            if let Some(t) = &self.avatar {
                egui::Image::new(&t.handle)
                    .corner_radius(43.0)
                    .fit_to_exact_size(Vec2::splat(86.0))
                    .paint_at(ui, Rect::from_center_size(rect.center(), Vec2::splat(86.0)));
            } else {
                pintar_icono(p, rect.center(), 42.0, Icono::Usuario, APAGADO, 1.8);
            }
            // Chapita de cámara: deja claro que la foto se puede cambiar.
            let p = ui.painter();
            let cam = Pos2::new(rect.center().x + 31.0, rect.center().y + 31.0);
            p.circle_filled(cam, 16.0, HOJA);
            p.circle_filled(cam, 13.5, accent);
            pintar_icono(
                p,
                cam,
                14.0,
                Icono::Camara,
                Color32::from_rgb(18, 15, 24),
                1.8,
            );
            ui.add_space(8.0);
            ui.label(RichText::new(nick).size(23.0).strong().color(TEXTO));
            ui.add_space(2.0);
            ui.label(RichText::new("tu rincón de luz").size(13.0).color(APAGADO));
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!("{favs} favoritas  ·  {vistas} vistas"))
                    .size(12.5)
                    .color(accent),
            );
            ui.add_space(10.0);
            let w = ui.available_width();
            if ui
                .add_sized(
                    Vec2::new((w - 120.0).max(120.0), 42.0),
                    boton_p("Editar nombre", EstiloBoton::Suave, accent),
                )
                .clicked()
            {
                self.movil.ajuste = Some(Ajuste::Nombre);
            }
            ui.add_space(4.0);
        });
    }

    /// Tarjeta de «Tu feed»: gustos y artistas con su alta rápida.
    fn tarjeta_feed(&mut self, ui: &mut egui::Ui, accent: Color32) {
        titulo_seccion(ui, "Tu feed");
        egui::Frame::new()
            .fill(SUPERFICIE)
            .corner_radius(20.0)
            .inner_margin(egui::Margin::symmetric(16, 14))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                ui.label(
                    RichText::new("Gustos y artistas que mezclan el Feed")
                        .size(12.5)
                        .color(APAGADO),
                );
                let gustos = self.store.perfil.gustos.clone();
                let artistas = self.store.perfil.artistas.clone();
                let mut quitar_g: Option<usize> = None;
                let mut quitar_a: Option<usize> = None;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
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
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let w_add = 92.0;
                    let campo_w = (ui.available_width() - w_add - 8.0).max(80.0);
                    let edit = campo_pildora(
                        ui,
                        &mut self.movil.nuevo_tag,
                        "tag o artista…",
                        campo_w,
                        44.0,
                        14.5,
                    );
                    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if ui
                        .add_sized(
                            Vec2::new(w_add, 44.0),
                            boton_p("Añadir", EstiloBoton::Suave, accent),
                        )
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
    /// título grande, opciones con círculo de selección y botón píldora.
    fn movil_ajuste(&mut self, ui: &mut egui::Ui) {
        let Some(ajuste) = self.movil.ajuste else {
            return;
        };
        let accent = self.accent;
        let ctx = self.ctx.clone();
        let pantalla = ui.ctx().content_rect();
        let mut cerrar = false;
        let mut elegido: Option<usize> = None;
        let antes_nombre = self.store.perfil.nickname.clone();
        // Con el teclado abierto, la hoja sube arriba para no quedar
        // tapada por él.
        let teclado = ctx.egui_wants_keyboard_input();
        let ancla = if teclado {
            (
                Align2::CENTER_TOP,
                Vec2::new(0.0, self.movil.safe_top + 10.0),
            )
        } else {
            (Align2::CENTER_BOTTOM, Vec2::ZERO)
        };
        let ancho = (pantalla.width() - 36.0).max(240.0);
        let (_r, fuera) = modal_hoja(
            &ctx,
            Id::unique("fh_ajuste"),
            ancho,
            ancla,
            !teclado,
            |ui| {
                asa(ui);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(ajuste.titulo())
                            .size(22.0)
                            .strong()
                            .color(TEXTO),
                    );
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                        if boton_icono_redondo(
                            ui,
                            r,
                            egui::Id::unique("fh_ajuste_x"),
                            Icono::Cerrar,
                            SUPERFICIE_2,
                            Stroke::new(1.0, LINEA),
                            TEXTO,
                        ) {
                            cerrar = true;
                        }
                    });
                });
                ui.add_space(4.0);
                match ajuste {
                    Ajuste::Nombre => {
                        let campo_w = ui.available_width() + 2.0;
                        let edit = campo_pildora(
                            ui,
                            &mut self.store.perfil.nickname,
                            "¿Cómo te llamas?",
                            campo_w,
                            48.0,
                            16.0,
                        );
                        if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            cerrar = true;
                        }
                        ui.add_space(10.0);
                        if ui
                            .add_sized(
                                Vec2::new(ui.available_width(), 46.0),
                                boton_p("Guardar", EstiloBoton::Primario, accent),
                            )
                            .clicked()
                        {
                            cerrar = true;
                        }
                    }
                    Ajuste::Contenido => {
                        for (i, r) in Rating::ALL.iter().enumerate() {
                            let etiqueta = match r {
                                Rating::Seguro => "Solo seguro",
                                Rating::Todo => "Todo",
                            };
                            if fila_radio(ui, etiqueta, self.store.perfil.contenido == *r, accent)
                                .clicked()
                            {
                                elegido = Some(i);
                            }
                        }
                    }
                    Ajuste::Fuente => {
                        for (i, s) in Source::EN_COMBO.iter().enumerate() {
                            if fila_origen(ui, *s, self.store.perfil.fuente == *s, accent).clicked()
                            {
                                elegido = Some(i);
                            }
                        }
                    }
                    Ajuste::Lectura => {
                        for (i, l) in Lectura::ALL.iter().enumerate() {
                            if fila_radio(ui, l.label(), self.store.perfil.lectura == *l, accent)
                                .clicked()
                            {
                                elegido = Some(i);
                            }
                        }
                    }
                }
                if ajuste != Ajuste::Nombre {
                    ui.add_space(10.0);
                    if ui
                        .add_sized(
                            Vec2::new(ui.available_width(), 46.0),
                            boton_p("Listo", EstiloBoton::Primario, accent),
                        )
                        .clicked()
                    {
                        cerrar = true;
                    }
                }
            },
        );

        if self.store.perfil.nickname != antes_nombre {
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
            self.movil_aplicar_filtros();
            cerrar = true;
        }
        if fuera {
            cerrar = true;
        }
        if cerrar {
            self.movil.ajuste = None;
        }
    }

    // ------------------------------------------------------------------
    // Visor inmersivo
    // ------------------------------------------------------------------

    /// Pastilla de precarga: «cargando 2/9» con su barra fina. Se oculta
    /// en pantalla completa (sin barras), también en la tira.
    fn movil_carga(&self, ui: &mut egui::Ui, area: Rect, accent: Color32, tira: bool) {
        if !self.movil.barras {
            return;
        }
        let Some((listas, total)) = carga_ventana(self) else {
            return;
        };
        let frac = listas as f32 / total as f32;
        let y = if tira {
            area.top() + self.movil.safe_top + 78.0
        } else {
            area.bottom() - 98.0
        };
        let r = Rect::from_center_size(Pos2::new(area.center().x, y), Vec2::new(176.0, 34.0));
        let p = ui.painter();
        p.rect_filled(r, 17.0, con_alfa(SUPERFICIE, 232));
        p.rect_stroke(r, 17.0, Stroke::new(1.0, LINEA), egui::StrokeKind::Inside);
        p.text(
            r.center() + Vec2::new(0.0, -4.5),
            Align2::CENTER_CENTER,
            format!("cargando {listas}/{total}"),
            FontId::proportional(12.5),
            TEXTO,
        );
        let barra = Rect::from_min_size(
            Pos2::new(r.left() + 14.0, r.bottom() - 11.0),
            Vec2::new(r.width() - 28.0, 3.0),
        );
        p.rect_filled(barra, 1.5, LINEA);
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

        // Vídeo interno: se mantiene vivo para el post actual.
        if !p.is_video {
            if self.video.is_some() {
                self.detener_video();
            }
        } else if !self.video.as_ref().is_some_and(|v| v.id == p.id) {
            self.detener_video();
            self.iniciar_video(&p);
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
        // las barras/controles son para sus botones y no deben ocultarlas).
        if resp.clicked() {
            let en_barra = resp.interact_pointer_pos().is_some_and(|pos| {
                let top = Rect::from_min_size(
                    area.left_top(),
                    Vec2::new(area.width(), 58.0 + self.movil.safe_top),
                );
                let dock_top = area.bottom() - 16.0 - 62.0;
                let controles = if p.is_video {
                    Rect::from_min_size(
                        Pos2::new(area.left() + 12.0, dock_top - 10.0 - 52.0),
                        Vec2::new(area.width() - 24.0, 52.0),
                    )
                } else {
                    Rect::NOTHING
                };
                let abajo = Rect::from_min_max(
                    Pos2::new(area.left(), dock_top - 10.0),
                    area.right_bottom(),
                );
                top.contains(pos) || controles.contains(pos) || abajo.contains(pos)
            });
            if !en_barra {
                self.movil.barras = !self.movil.barras;
            }
        }

        // ---- vídeo / imagen / carátula / spinner ----
        let frame = self.zoom;
        let mut mostrar_caratula = false;
        #[allow(clippy::type_complexity)]
        let mut overlay_video: Option<(String, Option<(u64, u64)>, bool)> = None;
        if p.is_video {
            let ctx = self.ctx.clone();
            if let Some(v) = &mut self.video {
                v.pump(&ctx);
                v.tick();
            }
            ui.ctx().request_repaint_after(Duration::from_millis(33));

            let listo = self.video.as_ref().is_some_and(|v| v.archivo_listo());
            let bajando = self.video.as_ref().and_then(|v| v.bajando);
            let estado = self
                .video
                .as_ref()
                .map(|v| v.estado.clone())
                .unwrap_or_default();

            if listo {
                #[cfg(target_os = "android")]
                if let Some(v) = &mut self.video {
                    v.pintar(ui, area);
                }
                #[cfg(not(target_os = "android"))]
                {
                    // Escritorio usa el visor de escritorio; aquí mostramos carátula.
                    mostrar_caratula = true;
                }
                // Si la reproducción falla después de descargar, se dice.
                if !estado.is_empty() {
                    overlay_video = Some((estado.clone(), None, true));
                    if self.store.perfil.marcar_video_fallido(p.fuente, p.id) {
                        self.store.save_perfil();
                    }
                }
            } else {
                mostrar_caratula = true;
                let txt = if estado.is_empty() {
                    "Preparando el vídeo…".to_string()
                } else {
                    estado
                };
                let es_error = txt.to_ascii_lowercase().contains("error")
                    || txt.to_ascii_lowercase().contains("no se pudo")
                    || txt.to_ascii_lowercase().contains("fallo");
                overlay_video = Some((txt, bajando, es_error));
            }
            if let Some((_, bajando, true)) = &overlay_video
                && bajando.is_none()
                && self.store.perfil.marcar_video_fallido(p.fuente, p.id)
            {
                self.store.save_perfil();
            }

            // Controles del vídeo, por encima del dock (con aire para no chocar).
            if self.movil.barras && listo {
                let mut seek_to: Option<f32> = None;
                let (dur, pos, playing, muted) = match &self.video {
                    Some(v) => (v.dur, v.pos, v.playing, v.muted),
                    None => (0.0, 0.0, false, false),
                };
                let ctl_h = 52.0;
                let dock_top = area.bottom() - 16.0 - 62.0;
                let ctl = Rect::from_min_size(
                    Pos2::new(area.left() + 12.0, dock_top - 10.0 - ctl_h),
                    Vec2::new(area.width() - 24.0, ctl_h),
                );
                ui.painter()
                    .rect_filled(ctl, 16.0, con_alfa(SUPERFICIE, 236));
                ui.painter().rect_stroke(
                    ctl,
                    16.0,
                    Stroke::new(1.0, LINEA),
                    egui::StrokeKind::Inside,
                );
                // Botones dibujados con iconos vectoriales (nada de emojis
                // del sistema, que en Android salen como cuadros).
                let r = Rect::from_min_size(
                    Pos2::new(ctl.left() + 10.0, ctl.top() + 8.0),
                    Vec2::new(84.0, 36.0),
                );
                let bp = ui.interact(r, Id::unique("fh_vid_play"), Sense::click());
                {
                    let p = ui.painter();
                    p.rect_filled(r, 12.0, Color32::from_black_alpha(90));
                    p.rect_stroke(
                        r,
                        12.0,
                        Stroke::new(1.0, con_alfa(accent, 170)),
                        egui::StrokeKind::Inside,
                    );
                    pintar_icono(
                        p,
                        Pos2::new(r.left() + 18.0, r.center().y),
                        15.0,
                        if playing { Icono::Pausa } else { Icono::Play },
                        Color32::WHITE,
                        1.9,
                    );
                    p.text(
                        Pos2::new(r.left() + 34.0, r.center().y),
                        Align2::LEFT_CENTER,
                        if playing { "Pausa" } else { "Play" },
                        FontId::proportional(13.5),
                        Color32::WHITE,
                    );
                }
                let toggle = bp.clicked();
                let r = Rect::from_min_size(
                    Pos2::new(ctl.left() + 100.0, ctl.top() + 8.0),
                    Vec2::new(40.0, 36.0),
                );
                let bm = ui.interact(r, Id::unique("fh_vid_mute"), Sense::click());
                {
                    let p = ui.painter();
                    p.rect_filled(r, 12.0, Color32::from_black_alpha(90));
                    p.rect_stroke(
                        r,
                        12.0,
                        Stroke::new(1.0, con_alfa(accent, if muted { 100 } else { 170 })),
                        egui::StrokeKind::Inside,
                    );
                    pintar_icono(
                        p,
                        r.center(),
                        17.0,
                        if muted {
                            Icono::Silencio
                        } else {
                            Icono::Sonido
                        },
                        if muted {
                            con_alfa(TEXTO, 150)
                        } else {
                            Color32::WHITE
                        },
                        1.8,
                    );
                }
                let mute_click = bm.clicked();
                let bar = Rect::from_min_max(
                    Pos2::new(ctl.left() + 150.0, ctl.center().y - 6.0),
                    Pos2::new(ctl.right() - 100.0, ctl.center().y + 6.0),
                );
                ui.painter()
                    .rect_filled(bar, 6.0, Color32::from_white_alpha(45));
                let frac = if dur > 0.0 {
                    (pos / dur).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                if frac > 0.0 {
                    let fill = Rect::from_min_max(
                        bar.min,
                        Pos2::new(bar.left() + bar.width() * frac, bar.max.y),
                    );
                    ui.painter().rect_filled(fill, 6.0, accent);
                }
                let br = ui.allocate_rect(bar.expand(8.0), Sense::click_and_drag());
                if (br.clicked() || br.dragged())
                    && dur > 0.0
                    && let Some(pt) = br.interact_pointer_pos()
                {
                    let f = ((pt.x - bar.left()) / bar.width()).clamp(0.0, 1.0);
                    seek_to = Some(f * dur);
                }
                let t = format!(
                    "{}/{}",
                    super::mmss(pos),
                    if dur > 0.0 {
                        super::mmss(dur)
                    } else {
                        "--:--".into()
                    }
                );
                ui.painter().text(
                    Pos2::new(bar.right() + 8.0, ctl.center().y),
                    Align2::LEFT_CENTER,
                    t,
                    FontId::proportional(13.0),
                    Color32::WHITE,
                );
                if let Some(s) = seek_to
                    && let Some(v) = &mut self.video
                {
                    v.buscar(s);
                }
                if mute_click && let Some(v) = &mut self.video {
                    v.set_muted(!v.muted);
                }
                if toggle && let Some(v) = &mut self.video {
                    v.play_pause();
                }
            }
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
                Rect::from_center_size(area.center() + Vec2::new(0.0, 4.0), Vec2::new(196.0, 48.0));
            let b = ui.interact(r, Id::unique("fh_reintentar_pag"), Sense::click());
            {
                let p = ui.painter();
                p.rect_filled(r, 24.0, con_alfa(accent, 42));
                p.rect_stroke(
                    r,
                    24.0,
                    Stroke::new(1.2, con_alfa(accent, 170)),
                    egui::StrokeKind::Inside,
                );
                pintar_icono(
                    p,
                    Pos2::new(r.center().x - 46.0, r.center().y),
                    16.0,
                    Icono::Recargar,
                    accent,
                    1.8,
                );
                p.text(
                    Pos2::new(r.center().x + 10.0, r.center().y),
                    Align2::CENTER_CENTER,
                    "Reintentar",
                    FontId::proportional(15.0),
                    TEXTO,
                );
            }
            if b.clicked() {
                let pag = self.eh_idx;
                self.reintentar_pagina(pag);
            }
        } else {
            mostrar_caratula = true;
        }

        if mostrar_caratula && let Some(t) = self.thumbs.get(&(p.fuente, p.id)) {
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

        // Overlay de carga/error de vídeo, encima de la carátula (nunca detrás).
        if let Some((txt, bajando, es_error)) = overlay_video {
            ui.painter()
                .rect_filled(area, 0.0, Color32::from_black_alpha(135));
            let card_w = (area.width() - 56.0).clamp(220.0, 340.0);
            let card_h = if bajando.is_some() { 156.0 } else { 118.0 };
            let card = Rect::from_center_size(area.center(), Vec2::new(card_w, card_h));
            ui.painter()
                .rect_filled(card, 22.0, Color32::from_rgba_unmultiplied(24, 22, 33, 248));
            ui.painter().rect_stroke(
                card,
                22.0,
                Stroke::new(1.0, con_alfa(accent, 100)),
                egui::StrokeKind::Inside,
            );
            if !es_error {
                let sp = Rect::from_center_size(
                    card.center() + Vec2::new(0.0, -30.0),
                    Vec2::splat(28.0),
                );
                ui.put(sp, egui::Spinner::new().size(28.0).color(accent));
            }
            let color = if es_error {
                Color32::from_rgb(255, 160, 160)
            } else {
                TEXTO
            };
            texto_centrado_envuelto(
                ui,
                card.center() + Vec2::new(0.0, 8.0),
                card_w - 36.0,
                &txt,
                15.0,
                color,
            );
            if let Some((hechas, total)) = bajando {
                let w = card_w - 44.0;
                let bar = Rect::from_center_size(
                    card.center() + Vec2::new(0.0, 44.0),
                    Vec2::new(w, 10.0),
                );
                ui.painter().rect_filled(
                    bar,
                    5.0,
                    Color32::from_rgba_unmultiplied(70, 66, 86, 255),
                );
                if total > 0 {
                    let frac = (hechas as f32 / total as f32).clamp(0.0, 1.0);
                    let fill = Rect::from_min_size(bar.min, Vec2::new(w * frac, bar.height()));
                    ui.painter().rect_filled(fill, 5.0, accent);
                    ui.painter().text(
                        bar.center() + Vec2::new(0.0, 16.0),
                        Align2::CENTER_TOP,
                        format!("{}%", (frac * 100.0).round() as u32),
                        FontId::proportional(13.0),
                        APAGADO,
                    );
                } else {
                    let mb = hechas as f32 / (1024.0 * 1024.0);
                    ui.painter().text(
                        bar.center() + Vec2::new(0.0, 16.0),
                        Align2::CENTER_TOP,
                        format!("{mb:.1} MB descargados"),
                        FontId::proportional(12.0),
                        APAGADO,
                    );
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

        // En pantalla completa (sin barras) el contenido ocupa todo; un
        // toque sobre una página alterna las barras.
        let barras = self.movil.barras;
        let top_h = if barras {
            58.0 + self.movil.safe_top
        } else {
            0.0
        };
        let bar_h = if barras { 78.0 } else { 0.0 };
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
            if self.movil.barras {
                self.movil_barras_tira(ui, area, p, idx, accent);
            }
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
        if let Some(pag) = self.tira_salto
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
                .tira_pin
                .get_or_insert_with(|| ahora + Duration::from_millis(1400));
            if ahora >= hasta {
                self.tira_salto = None;
                self.tira_pin = None;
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
                    // Tocar una página: si falló, reintenta; si no,
                    // muestra/oculta las barras (pantalla completa).
                    let resp =
                        ui.interact(rect, Id::unique(("fh_tira_pag", p.id, i)), Sense::click());
                    if resp.clicked() {
                        let y_tap = resp
                            .interact_pointer_pos()
                            .map(|pos| pos.y)
                            .unwrap_or(area.center().y);
                        let en_barra =
                            barras && (y_tap < area.top() + top_h || y_tap > area.bottom() - bar_h);
                        if !en_barra {
                            if self.eh_fallos.contains(&i) {
                                self.reintentar_pagina(i);
                            } else {
                                self.movil.barras = !self.movil.barras;
                            }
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

        if carga_ventana(self).is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(150));
        }
        if self.movil.barras {
            self.movil_carga(ui, area, accent, true);
            self.movil_barras_tira(ui, area, p, idx, accent);
        }
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            self.close_viewer();
        }
    }

    /// Barras de la tira: arriba cerrar + página + progreso; abajo ♥ y
    /// 💾 (un solo botón de guardado). Se ocultan en pantalla completa.
    fn movil_barras_tira(
        &mut self,
        ui: &mut egui::Ui,
        area: Rect,
        p: &crate::booru::Post,
        idx: usize,
        accent: Color32,
    ) {
        let safe = self.movil.safe_top;
        let alto_top = 58.0 + safe;
        let top = Rect::from_min_size(area.left_top(), Vec2::new(area.width(), alto_top));
        degradado(ui.painter(), top, 190, 0);

        let cerrar = Rect::from_min_size(
            Pos2::new(area.left() + 12.0, area.top() + safe + 8.0),
            Vec2::splat(42.0),
        );
        let b = boton_icono_redondo(
            ui,
            cerrar,
            Id::unique("fh_tira_cerrar"),
            Icono::Cerrar,
            con_alfa(SUPERFICIE, 220),
            Stroke::new(1.0, con_alfa(LINEA, 230)),
            TEXTO,
        );
        let titulo = match self.eh_total {
            Some(t) => format!("#{}  ·  pág {}/{}", p.id, self.eh_idx + 1, t),
            None => format!("#{}  ·  pág {}", p.id, self.eh_idx + 1),
        };
        ui.painter().text(
            Pos2::new(cerrar.right() + 12.0, cerrar.center().y),
            Align2::LEFT_CENTER,
            titulo,
            FontId::proportional(14.5),
            Color32::WHITE,
        );
        let total = self.eh_total.unwrap_or(self.eh_urls.len()).max(1);
        let frac = ((self.eh_idx + 1) as f32 / total as f32).clamp(0.0, 1.0);
        let linea = Rect::from_min_size(
            Pos2::new(area.left() + 14.0, area.top() + safe + 52.0),
            Vec2::new(area.width() - 28.0, 3.5),
        );
        ui.painter().rect_filled(linea, 2.0, con_alfa(LINEA, 190));
        ui.painter().rect_filled(
            Rect::from_min_size(linea.min, Vec2::new((linea.width() * frac).max(4.0), 3.5)),
            2.0,
            accent,
        );
        let zona = Rect::from_min_size(
            Pos2::new(area.left(), area.top() + safe + 36.0),
            Vec2::new(area.width(), 30.0),
        );
        if let Some(pag) = zona_progreso(ui, zona, total) {
            self.ir_a_pagina(pag);
        }
        if b {
            self.close_viewer();
            return;
        }

        // Dock inferior flotante con dos píldoras: favorita y guardar.
        let bar = Rect::from_min_size(
            Pos2::new(area.left(), area.bottom() - 106.0),
            Vec2::new(area.width(), 106.0),
        );
        degradado(ui.painter(), bar, 0, 180);
        let dock_w = (area.width() - 32.0).clamp(240.0, 320.0);
        let dock = Rect::from_min_size(
            Pos2::new(area.center().x - dock_w / 2.0, area.bottom() - 16.0 - 62.0),
            Vec2::new(dock_w, 62.0),
        );
        ui.painter().rect_filled(
            dock.translate(Vec2::new(0.0, 2.0)),
            31.0,
            Color32::from_black_alpha(120),
        );
        ui.painter()
            .rect_filled(dock, 31.0, con_alfa(SUPERFICIE, 238));
        ui.painter().rect_stroke(
            dock,
            31.0,
            Stroke::new(1.0, LINEA),
            egui::StrokeKind::Inside,
        );
        let w_b = (dock.width() - 12.0 - 8.0) / 2.0;
        let r_fav = Rect::from_min_size(
            Pos2::new(dock.left() + 6.0, dock.top() + 8.0),
            Vec2::new(w_b, 46.0),
        );
        let r_guardar = Rect::from_min_size(
            Pos2::new(r_fav.right() + 8.0, dock.top() + 8.0),
            Vec2::new(w_b, 46.0),
        );
        let es_fav = self.store.find_favorita(p.fuente, p.id).is_some();
        // Un solo botón de guardado: guarda la página que se está viendo
        // arriba (la misma que dice la cabecera).
        if boton_dock_pildora(
            ui,
            r_fav,
            Id::unique("fh_tira_fav"),
            "Favorita",
            Icono::Corazon,
            es_fav,
            accent,
        ) {
            self.toggle_fav(idx);
        }
        if boton_dock_pildora(
            ui,
            r_guardar,
            Id::unique("fh_tira_guardar"),
            "Guardar",
            Icono::Guardar,
            false,
            accent,
        ) {
            self.save_post(idx);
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
        let safe = self.movil.safe_top;
        // ---- barra superior ligera ----
        let top = Rect::from_min_size(area.left_top(), Vec2::new(area.width(), 58.0 + safe));
        degradado(ui.painter(), top, 190, 0);

        let cerrar = Rect::from_min_size(
            Pos2::new(area.left() + 12.0, area.top() + safe + 8.0),
            Vec2::splat(42.0),
        );
        let b = boton_icono_redondo(
            ui,
            cerrar,
            Id::unique("fh_visor_cerrar"),
            Icono::Cerrar,
            con_alfa(SUPERFICIE, 220),
            Stroke::new(1.0, con_alfa(LINEA, 230)),
            TEXTO,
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
            Pos2::new(cerrar.right() + 12.0, cerrar.center().y),
            Align2::LEFT_CENTER,
            titulo,
            FontId::proportional(14.5),
            Color32::WHITE,
        );

        // Progreso de la galería: la línea bajo el título se toca o
        // arrastra para saltar de página (igual que en la tira).
        if self.eh_clave.is_some() {
            let total = self.eh_total.unwrap_or(self.eh_urls.len()).max(1);
            let frac = ((self.eh_idx + 1) as f32 / total as f32).clamp(0.0, 1.0);
            let linea = Rect::from_min_size(
                Pos2::new(area.left() + 14.0, area.top() + safe + 52.0),
                Vec2::new(area.width() - 28.0, 3.5),
            );
            ui.painter().rect_filled(linea, 2.0, con_alfa(LINEA, 190));
            ui.painter().rect_filled(
                Rect::from_min_size(linea.min, Vec2::new((linea.width() * frac).max(4.0), 3.5)),
                2.0,
                accent,
            );
            let zona = Rect::from_min_size(
                Pos2::new(area.left(), area.top() + safe + 36.0),
                Vec2::new(area.width(), 30.0),
            );
            if let Some(pag) = zona_progreso(ui, zona, total) {
                self.ir_a_pagina(pag);
            }
        }

        // ---- dock inferior flotante con 4 acciones redondas ----
        let bar = Rect::from_min_size(
            Pos2::new(area.left(), area.bottom() - 106.0),
            Vec2::new(area.width(), 106.0),
        );
        degradado(ui.painter(), bar, 0, 180);
        let dock_w = (area.width() - 32.0).clamp(220.0, 292.0);
        let dock = Rect::from_min_size(
            Pos2::new(area.center().x - dock_w / 2.0, area.bottom() - 16.0 - 62.0),
            Vec2::new(dock_w, 62.0),
        );
        ui.painter().rect_filled(
            dock.translate(Vec2::new(0.0, 2.0)),
            31.0,
            Color32::from_black_alpha(120),
        );
        ui.painter()
            .rect_filled(dock, 31.0, con_alfa(SUPERFICIE, 238));
        ui.painter().rect_stroke(
            dock,
            31.0,
            Stroke::new(1.0, LINEA),
            egui::StrokeKind::Inside,
        );
        let w_b = (dock.width() - 12.0) / 4.0;
        let es_fav = self.store.find_favorita(p.fuente, p.id).is_some();
        let mut accion: Option<Accion> = None;
        if b {
            self.close_viewer();
            return;
        }
        for i in 0..4 {
            let r = Rect::from_center_size(
                Pos2::new(dock.left() + 6.0 + w_b * (i as f32 + 0.5), dock.center().y),
                Vec2::splat(46.0),
            );
            let (id, activo) = match i {
                0 => ("fh_visor_ant", false),
                1 => ("fh_visor_fav", es_fav),
                2 => ("fh_visor_guardar", false),
                _ => ("fh_visor_sig", false),
            };
            let resp = ui.interact(r, Id::unique(id), Sense::click());
            let (relleno, borde) = if activo {
                (
                    con_alfa(accent, 48),
                    Stroke::new(1.2, con_alfa(accent, 150)),
                )
            } else {
                (con_alfa(SUPERFICIE_2, 200), Stroke::new(1.0, LINEA))
            };
            let pnt = ui.painter();
            pnt.rect_filled(r, 23.0, relleno);
            pnt.rect_stroke(r, 23.0, borde, egui::StrokeKind::Inside);
            match i {
                0 => pintar_icono(pnt, r.center(), 22.0, Icono::Atras, TEXTO, 1.9),
                1 => pintar_corazon(pnt, r.center(), 20.0, activo, TEXTO, accent, 1.9),
                2 => pintar_icono(pnt, r.center(), 22.0, Icono::Guardar, TEXTO, 1.9),
                _ => pintar_icono(pnt, r.center(), 22.0, Icono::Siguiente, TEXTO, 1.9),
            }
            if resp.clicked() {
                accion = Some(match i {
                    0 => Accion::Ant,
                    1 => Accion::Fav,
                    2 => Accion::Guardar,
                    _ => Accion::Sig,
                });
            }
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
            Some(Accion::Guardar) => self.save_post(idx),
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
        let accent = self.accent;
        let mut abrir = false;
        let mut guardar = false;
        let mut fav = false;
        let mut cerrar = false;
        let es_fav = self.store.find_favorita(p.fuente, p.id).is_some();
        // En una galería, «guardar» baja la última página leída (o la
        // portada si aún no se abrió): el botón lo dice para no confundir.
        let texto_guardar = if p.fuente == Source::EHentai {
            match self.eh_ultima.get(&p.id) {
                Some(&n) => format!("Guardar pág. {}", n + 1),
                None => "Guardar portada".into(),
            }
        } else if p.is_video {
            "Guardar vídeo".into()
        } else {
            "Guardar imagen".into()
        };
        let titulo = {
            let t = titulo_post(&p);
            if t.chars().count() > 64 {
                let mut s: String = t.chars().take(63).collect();
                s.push('…');
                s
            } else {
                t.to_string()
            }
        };

        let ancho = (pantalla.width() - 36.0).max(240.0);
        let (_r, fuera) = modal_hoja(
            &ctx,
            Id::unique("fh_hoja"),
            ancho,
            (Align2::CENTER_BOTTOM, Vec2::ZERO),
            false,
            |ui| {
                asa(ui);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width((ancho - 48.0).max(100.0));
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.add(
                            egui::Label::new(
                                RichText::new(if titulo.is_empty() {
                                    format!("#{}", p.id)
                                } else {
                                    titulo.clone()
                                })
                                .size(17.5)
                                .strong()
                                .color(TEXTO),
                            )
                            .wrap(),
                        );
                        ui.label(
                            RichText::new(format!("#{}  ·  {}", p.id, p.fuente.label()))
                                .size(12.5)
                                .color(APAGADO),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                        if boton_icono_redondo(
                            ui,
                            r,
                            Id::unique("fh_hoja_x"),
                            Icono::Cerrar,
                            SUPERFICIE_2,
                            Stroke::new(1.0, LINEA),
                            TEXTO,
                        ) {
                            cerrar = true;
                        }
                    });
                });
                ui.add_space(12.0);
                if ui
                    .add_sized(
                        Vec2::new(ui.available_width(), 48.0),
                        boton_p("Abrir", EstiloBoton::Primario, accent),
                    )
                    .clicked()
                {
                    abrir = true;
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let w = (ui.available_width() - 8.0) / 2.0;
                    if ui
                        .add_sized(
                            Vec2::new(w, 46.0),
                            boton_p(
                                if es_fav {
                                    "Quitar favorita"
                                } else {
                                    "Favorita"
                                },
                                EstiloBoton::Suave,
                                accent,
                            ),
                        )
                        .clicked()
                    {
                        fav = true;
                    }
                    if ui
                        .add_sized(
                            Vec2::new(w, 46.0),
                            boton_p(&texto_guardar, EstiloBoton::Secundario, accent),
                        )
                        .clicked()
                    {
                        guardar = true;
                    }
                });
            },
        );
        if fuera {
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
        if cerrar {
            self.movil.hoja = None;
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
        let vida = 3.2f32;
        let edad = self
            .movil
            .status_t0
            .map(|t| ahora.saturating_duration_since(t))
            .unwrap_or_default();
        let seg = edad.as_secs_f32();
        let alfa = ((vida - seg) / 0.35).clamp(0.0, 1.0);
        let a = (alfa * 255.0) as u8;
        ui.ctx().request_repaint_after(Duration::from_millis(80));
        if alfa <= 0.0 {
            self.status.clear();
            self.movil.status_visto.clear();
            self.movil.status_t0 = None;
            return;
        }
        let ancla = if self.view_idx.is_some() {
            (
                Align2::CENTER_TOP,
                Vec2::new(0.0, 64.0 + self.movil.safe_top),
            )
        } else {
            (
                Align2::CENTER_BOTTOM,
                Vec2::new(0.0, -(DOCK_H + DOCK_MARGEN + 16.0)),
            )
        };
        let accent = self.accent;
        let aviso = self.status.clone();
        let es_guardado = aviso.contains("Guardado") || aviso.contains("Ya estaba");
        let es_error = aviso.to_ascii_lowercase().contains("error")
            || aviso.to_ascii_lowercase().contains("no se pudo")
            || aviso.to_ascii_lowercase().contains("no pude");
        let es_pagina =
            aviso.to_ascii_lowercase().starts_with("página ") || aviso.contains(" · página ");
        let es_resultados = aviso.contains("resultados");

        // Número destacado para "N resultados..."
        let numero_destacado = if es_resultados {
            aviso
                .split_whitespace()
                .next()
                .and_then(|n| n.parse::<usize>().ok())
        } else {
            None
        };

        let (icono, icono_color, texto) = if es_guardado {
            (Icono::Ok, Color32::from_rgb(140, 235, 170), aviso.clone())
        } else if es_error {
            (Icono::X, Color32::from_rgb(255, 140, 140), aviso.clone())
        } else if es_pagina {
            (Icono::Siguiente, accent, aviso.clone())
        } else {
            (Icono::Info, accent, aviso.clone())
        };

        let pop = if es_guardado {
            let t = (seg / 0.28).clamp(0.0, 1.0);
            1.0 + (1.0 - t) * 0.08
        } else {
            1.0
        };

        egui::Area::new(Id::unique("fh_status_m"))
            .order(egui::Order::Foreground)
            .anchor(ancla.0, ancla.1)
            .show(ui.ctx(), |ui| {
                let escala = pop;
                egui::Frame::new()
                    .fill(con_alfa(SUPERFICIE_2, (238.0 * alfa) as u8))
                    .stroke(Stroke::new(
                        1.0,
                        con_alfa(if es_guardado { icono_color } else { LINEA }, a),
                    ))
                    .corner_radius(999.0)
                    .inner_margin(egui::Margin::symmetric(14, 9))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            let (badge, _) =
                                ui.allocate_exact_size(Vec2::splat(24.0 * escala), Sense::hover());
                            let centro = badge.center();
                            ui.painter().circle_filled(
                                centro,
                                12.0 * escala,
                                con_alfa(icono_color, (38.0 * alfa) as u8),
                            );
                            pintar_icono(
                                ui.painter(),
                                centro,
                                14.0 * escala,
                                icono,
                                con_alfa(icono_color, a),
                                1.8,
                            );
                            if let Some(n) = numero_destacado {
                                ui.label(
                                    RichText::new(n.to_string())
                                        .size(14.0)
                                        .strong()
                                        .color(con_alfa(accent, a)),
                                );
                                let resto = texto
                                    .split_once(' ')
                                    .map(|(_, r)| r.to_string())
                                    .unwrap_or_default();
                                if !resto.is_empty() {
                                    ui.label(
                                        RichText::new(resto).size(12.5).color(con_alfa(TEXTO, a)),
                                    );
                                }
                            } else {
                                ui.label(
                                    RichText::new(&texto).size(12.5).color(con_alfa(TEXTO, a)),
                                );
                            }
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
    Guardar,
}
