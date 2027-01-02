//! Interfaz de FemHeaven: cuadrícula, visor, favoritas y perfil.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Key, Pos2, Rect, Response, RichText, Sense, Stroke,
    StrokeKind, Vec2,
};

use crate::booru::{Post, Rating, Sort, Source};
use crate::data::{self, Favorita, Store};
use crate::jobs::{self, Msg, SearchJob, ViewJob};

#[cfg(target_os = "android")]
mod movil;

const DEFAULT_ACCENT: Color32 = Color32::from_rgb(255, 105, 180);
const GAP: f32 = 8.0;
const MAX_THUMBS: usize = 320;

/// Categorías de la bienvenida: (emoji, etiqueta, tag para el feed).
const CATEGORIAS: [(&str, &str, &str); 24] = [
    ("🌸", "femboys", "femboy"),
    ("🔞", "hentai", "hentai"),
    ("🌈", "futanari", "futanari"),
    ("💫", "yaoi", "yaoi"),
    ("🐾", "furry", "furry"),
    ("🎭", "trap", "trap"),
    ("🎀", "sissy", "sissy"),
    ("🍓", "milf", "milf"),
    ("🍥", "anime", "anime"),
    ("🌼", "cute", "cute"),
    ("🧸", "cosplay", "cosplay"),
    ("🖤", "goth", "goth"),
    ("⚡", "tomboy", "tomboy"),
    ("🧁", "maid", "maid"),
    ("🪷", "yuri", "yuri"),
    ("💦", "lewd", "lewd"),
    ("💪", "muscular", "muscular"),
    ("🎨", "ilustración", "illustration"),
    ("🧊", "3d", "3d"),
    ("🏫", "colegio", "school_uniform"),
    ("🩲", "lencería", "lingerie"),
    ("🐱", "gato", "catgirl"),
    ("😈", "ahegao", "ahegao"),
    ("🕶", "gafas", "glasses"),
];

/// Paleta de la bienvenida: (nombre, hex).
const COLORES: [(&str, &str); 6] = [
    ("rosa", "#FF69B4"),
    ("violeta", "#B36BFF"),
    ("azul", "#5AC8FF"),
    ("menta", "#4FE0B0"),
    ("dorado", "#FFC65C"),
    ("coral", "#FF6B6B"),
];

/// Fases de arranque: splash → bienvenida (solo la primera vez) → app.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fase {
    Splash,
    Bienvenida,
    Normal,
}

/// Interpreta «#RRGGBB»; si no, devuelve el rosa por defecto.
fn parse_hex(s: &str) -> Color32 {
    let s = s.trim().trim_start_matches('#');
    if s.len() == 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&s[0..2], 16),
            u8::from_str_radix(&s[2..4], 16),
            u8::from_str_radix(&s[4..6], 16),
        )
    {
        Color32::from_rgb(r, g, b)
    } else {
        DEFAULT_ACCENT
    }
}

/// Color de fondo según el tema elegido.
fn bg_of(fondo: &str) -> Color32 {
    match fondo {
        "medianoche" => Color32::from_rgb(14, 14, 22),
        "negro" => Color32::from_rgb(8, 8, 10),
        _ => Color32::from_rgb(24, 22, 28),
    }
}

/// Aplica el tema (acento + fondo) a todos los estilos de egui, además de la
/// escala tipográfica global y el ritmo de la interfaz (aire, botones altos).
fn apply_theme(ctx: &egui::Context, accent: Color32, bg: Color32) {
    ctx.all_styles_mut(|style| {
        // --- tipografía global: todo legible de un vistazo ---
        style
            .text_styles
            .insert(egui::TextStyle::Heading, FontId::proportional(30.0));
        style
            .text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(17.0));
        style
            .text_styles
            .insert(egui::TextStyle::Small, FontId::proportional(14.0));
        style
            .text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(16.0));
        style
            .text_styles
            .insert(egui::TextStyle::Monospace, FontId::monospace(15.0));

        // --- ritmo: más aire y botones con cuerpo (más fáciles de pulsar) ---
        style.spacing.item_spacing = Vec2::new(10.0, 10.0);
        style.spacing.button_padding = Vec2::new(14.0, 9.0);
        style.spacing.interact_size = Vec2::new(38.0, 36.0);
        style.spacing.scroll.bar_width = 10.0;
        style.spacing.scroll.bar_outer_margin = 4.0;

        // --- esquinas redondeadas: tarjetas y widgets suaves ---
        let radio = 10.0;
        style.visuals.widgets.inactive.corner_radius = radio.into();
        style.visuals.widgets.hovered.corner_radius = radio.into();
        style.visuals.widgets.active.corner_radius = radio.into();
        style.visuals.widgets.open.corner_radius = radio.into();
        style.visuals.window_corner_radius = 14.0.into();
        style.visuals.menu_corner_radius = 12.0.into();
        style.visuals.window_shadow = egui::epaint::Shadow::NONE;

        // --- contraste: texto principal casi blanco ---
        style.visuals.override_text_color = Some(Color32::from_rgb(238, 235, 245));
        style.visuals.weak_text_color = Some(Color32::from_rgb(172, 168, 186));

        // --- acento y fondo ---
        style.visuals.selection.bg_fill = accent;
        style.visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        style.visuals.hyperlink_color = accent;
        style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.5, accent);
        style.visuals.window_fill = bg;
        style.visuals.panel_fill = bg;
    });
}

/// Color de fondo de una tarjeta (unidad visual de la app).
fn card_bg() -> Color32 {
    Color32::from_rgb(33, 31, 42)
}

/// Borde sutil de tarjeta.
fn card_stroke(accent: Color32) -> Stroke {
    Stroke::new(1.0, accent.gamma_multiply(0.35))
}

/// Tarjeta redondeada: la unidad visual de la app (perfil, ajustes…).
fn card_frame(accent: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(card_bg())
        .corner_radius(16.0)
        .stroke(card_stroke(accent))
        .inner_margin(egui::Margin::symmetric(26, 22))
}

/// Botón alto, cómodo de pulsar.
fn btn(label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).size(16.0)).min_size(Vec2::new(0.0, 42.0))
}

/// Píldora de estadística: (título, valor).
fn pill(ui: &mut egui::Ui, titulo: &str, valor: String, accent: Color32) {
    egui::Frame::new()
        .fill(accent.gamma_multiply(0.16))
        .corner_radius(999.0)
        .stroke(Stroke::new(1.0, accent.gamma_multiply(0.55)))
        .inner_margin(egui::Margin::symmetric(18, 10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(titulo).size(15.0).weak());
                ui.label(RichText::new(valor).size(19.0).strong().color(accent));
            });
        });
}

/// Columna centrada de ancho fijo: el contenido nunca pega a los bordes.
fn column<R>(ui: &mut egui::Ui, max: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let w = max.min(ui.available_width());
    let pad = ((ui.available_width() - w) / 2.0).max(0.0);
    ui.horizontal(|ui| {
        ui.add_space(pad);
        ui.vertical(|ui| {
            ui.set_width(w);
            add(ui)
        })
        .inner
    })
    .inner
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Galeria,
    Feed,
    Favoritas,
    Perfil,
}

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Tab::Galeria => "Galería",
            Tab::Feed => "Feed",
            Tab::Favoritas => "Favoritas",
            Tab::Perfil => "Perfil",
        }
    }
}

/// ¿Hay que cerrar el visor al reconstruir la lista de favoritas?
///
/// Solo cuando se miran favoritas: allí `idx` es una posición de `fav_posts`.
/// En Galería/Feed/Perfil `view_idx` apunta a otra lista distinta, y tratarlo
/// como favorita cerraba el visor al pulsar F (v0.4).
fn cierra_visores_fav(tab: Tab, view_idx: Option<usize>, fav_len: usize) -> bool {
    tab == Tab::Favoritas && view_idx.is_some_and(|idx| idx >= fav_len)
}

/// Página vecina dentro de una galería E-Hentai: nunca sale de su rango.
fn pagina_vecina(idx: usize, disponibles: usize, delta: i32) -> Option<usize> {
    if delta > 0 {
        (idx + 1 < disponibles).then_some(idx + 1)
    } else if delta < 0 {
        idx.checked_sub(1)
    } else {
        None
    }
}

/// Páginas siguientes que conviene pedir al mostrar la `idx` de una
/// galería con `conocidas` URLs ya descargadas (la ventana es corta:
/// solo las que existen; las que falten vendrán con el bloque `?p=`).
fn paginas_a_precargar(idx: usize, conocidas: usize) -> Vec<usize> {
    (1..=EH_ADELANTE)
        .map(|d| idx + d)
        .filter(|&i| i < conocidas)
        .collect()
}

/// La caché solo retiene la página anterior (para ← instantáneo) y las
/// `EH_ADELANTE` siguientes: sin esto crecería sin límite con la galería.
fn en_ventana_cache(i: usize, idx: usize) -> bool {
    i + 1 >= idx && i <= idx + EH_ADELANTE
}

/// Dónde acaban las páginas bajadas: en el móvil, la Galería del
/// teléfono; en el escritorio, `descargas/`.
fn destino_descargas() -> &'static str {
    if cfg!(target_os = "android") {
        "en la Galería"
    } else {
        "en descargas/"
    }
}

#[derive(Clone)]
struct Tex {
    handle: egui::TextureHandle,
    w: usize,
    h: usize,
}

/// Página de E-Hentai ya descargada: textura lista para pintar y los
/// bytes originales (para guardarla o hacerla favorita sin volver a red).
struct EhCache {
    tex: Tex,
    bytes: Vec<u8>,
}

/// Descarga de la galería completa en curso (M25): una página cada vez
/// por la cola del visor, saltando lo que ya esté en disco (reanuda
/// aunque se corte y se vuelva a abrir la galería).
struct EhBajar {
    /// Base sin número de página: `ehentai_4362466` (cada página es
    /// `…-p001.ext`), estable entre sesiones para poder reanudar.
    base: String,
    /// Próxima página a intentar.
    idx: usize,
    /// Páginas ya en disco (incluidas las que ya estaban al empezar).
    hechas: usize,
    /// Páginas que fallaron y no se pudieron guardar.
    fallidas: usize,
}

/// Páginas hacia delante que se precargan al mostrar una; la anterior
/// también se guarda (se recorre en ambos sentidos). Con 8 el lector
/// puede pasar varias páginas seguidas sin esperar a la red, sin
/// llenar la memoria del teléfono con una galería entera.
const EH_ADELANTE: usize = 8;

/// Tope de salto de página en E-Hentai (25 galerías por página): saltar
/// recorre la cadena de cursores y no queremos recorridos eternos.
const MAX_SALTO_EH: usize = 100;

/// Peticiones de página en vuelo a la vez, contando la visible. Con 3
/// siempre hay una o dos por delante mientras se lee, sin saturar
/// E-Hentai (cada petición conserva su pausa de cortesía).
const EH_EN_VUELO: usize = 3;

/// Margen (en páginas) con el que se pide el siguiente bloque de URLs:
/// al acercarse al final de las conocidas, no al llegar a la última.
const EH_MARGEN_BLOQUE: usize = 2;

/// Guardado de una página concreta pedido desde la cuadrícula (💾 de la
/// hoja de opciones): qué tarjeta, qué página y con qué nombre.
#[derive(Clone)]
struct EhGuardar {
    id: u64,
    pag: usize,
    base: String,
}

/// Vista previa de una galería de E-Hentai antes de abrirla: se pide su
/// página y se muestran miniatura, título, artista (buscable), datos y tags.
struct EhVista {
    /// Tarjeta de la que salió (id, URL de la galería, miniatura…).
    post: Post,
    meta: Option<crate::booru::EhMeta>,
    error: Option<String>,
    /// Lista de etiquetas desplegada.
    tags_abiertas: bool,
}

pub struct FemApp {
    ctx: egui::Context,
    agent: Arc<ureq::Agent>,
    live_gen: Arc<AtomicU64>,
    tx: Sender<Msg>,
    tx_search: Sender<SearchJob>,
    tx_view: Sender<ViewJob>,
    rx: Receiver<Msg>,
    store: Store,

    tab: Tab,
    gen_id: u64,
    thumb_gen: u64,
    tags: String,
    page: usize,
    /// Cursores `next=` de E-Hentai por página de búsqueda: el índice es la
    /// página que se pide con ese cursor (0 = primera, sin cursor).
    eh_cursors: Vec<Option<u64>>,
    /// Clave (tags + filtros) de la búsqueda dueña de `eh_cursors`.
    eh_clave_busqueda: String,
    /// La búsqueda actual tiene una página siguiente (E-Hentai).
    eh_hay_mas: bool,
    posts: Vec<Post>,
    busy: bool,
    thumbs: HashMap<(Source, u64), Tex>,
    fav_posts: Vec<Post>,
    /// Generación y resultados del feed personalizado.
    feed_gen: u64,
    feed_posts: Vec<Post>,
    /// Borradores para añadir tags al feed desde el perfil.
    nuevo_gusto: String,
    nuevo_artista: String,
    /// Próximo salto del pase de diapositivas (None = parado).
    slide_next: Option<Instant>,

    /// Arranque: splash → bienvenida única → app.
    fase: Fase,
    splash_t0: Instant,
    ob_step: usize,
    ob_tags: Vec<String>,
    /// Tema vivo (acento + fondo) leído del perfil.
    accent: Color32,
    bg: Color32,

    focus: usize,
    focus_scroll: bool,

    /// Enter ya gastado este frame por un campo de texto (evita que la
    /// cuadrícula lo interprete como «abrir la primera imagen»).
    enter_consumed: bool,
    /// Número escrito en «ir a página».
    page_jump: String,
    /// Autocompletado del cuadro de búsqueda.
    suggestions: Vec<(String, i64)>,
    suggest_seq: u64,

    view_idx: Option<usize>,
    /// Post abierto «suelto» (desde un enlace pegado): la lista activa
    /// pasa a ser solo él mientras el visor esté abierto.
    suelto: Option<Post>,
    zoom: f32,
    pan: Vec2,
    full: Option<Tex>,
    full_id: Option<(Source, u64)>,
    full_loading: bool,
    full_bytes: Option<Vec<u8>>,
    /// E-Hentai: URLs `/s/` de las páginas de la galería abierta.
    eh_urls: Vec<String>,
    /// URL de la galería (para pedir más bloques `?p=`).
    eh_url: String,
    /// Índice de página dentro de la galería.
    eh_idx: usize,
    /// Página a la que saltar cuando llegue el primer bloque (continuar
    /// leyendo). Se consume una sola vez.
    eh_salto: Option<usize>,
    /// Página pedida que aún no tiene URL conocida: se espera al bloque.
    eh_destino: Option<usize>,
    /// Última página anotada en «seguir leyendo» (para no reescribir el
    /// JSON a cada fotograma).
    progreso_pag: Option<usize>,
    /// Total de imágenes de la galería (si se conoce).
    eh_total: Option<usize>,
    /// Puede haber más bloques de páginas por cargar.
    eh_mas: bool,
    /// Próximo bloque a pedir (`?p=N`).
    eh_bloque: usize,
    /// Galería de la que vienen `eh_urls` (None = no es E-Hentai).
    eh_clave: Option<u64>,
    /// Hay que avanzar a la primera página del bloque en curso.
    eh_pendiente: bool,
    /// Páginas ya descargadas de la galería (índice → textura + bytes):
    /// al cambiar de página se pinta al instante en vez de esperar a red.
    eh_cache: HashMap<usize, EhCache>,
    /// Índice de la página pintada ahora (al cambiar se guarda en la
    /// caché para que el ← vuelva a ser instantáneo).
    eh_visible: Option<usize>,
    /// Páginas cuya petición está en vuelo (evita pedirlas dos veces).
    eh_pidiendo: HashSet<usize>,
    /// Páginas que fallaron de verdad (nodo caído, 404…): la precarga no
    /// las reintenta en bucle; se reintentan al tocarlas.
    eh_fallos: HashSet<usize>,
    /// Un bloque de URLs (`?p=N`) está en camino, pedido por la precarga
    /// o por el usuario al llegar al final de los conocidos.
    eh_bloque_pidiendo: bool,
    /// Descarga completa de la galería en curso (None = no hay).
    eh_bajar: Option<EhBajar>,
    /// Guardado de una página concreta pedido desde la cuadrícula
    /// (💾 de la hoja). La galería no hace falta tenerla abierta.
    eh_guardar: Option<EhGuardar>,
    /// Última página vista de cada galería (id → índice 0-based): el 💾
    /// de la tarjeta guarda ESA página, no la portada.
    eh_ultima: HashMap<u64, usize>,
    /// Vista previa abierta de una galería de E-Hentai (None = ninguna).
    eh_vista: Option<EhVista>,
    /// Contador de aperturas de galería para la tira: cada apertura usa
    /// un `id_salt` nuevo, así el scroll no hereda la posición vieja.
    tira_gen: u32,
    /// Página a la que hay que saltar al abrir la tira (continuar leyendo).
    tira_salto: Option<usize>,
    /// Hasta cuándo se reaplica ese salto: mientras las imágenes de
    /// alrededor llegan y cambian de alto, el destino se queda fijo.
    tira_pin: Option<Instant>,
    /// Firma de las galerías de «seguir leyendo» ya pedidas (miniaturas).
    progreso_firma: String,
    /// Nombres ya guardados en la Galería del teléfono (Android). Se
    /// carga una vez por tanda para reanudar sin duplicar archivos.
    #[cfg(target_os = "android")]
    guardadas_android: Option<HashSet<String>>,
    /// Último estado de foco visto (traza FH_DEBUG).
    foco_antes: Option<bool>,
    /// Utilidad de desarrollo: si `FH_SHOT` trae una ruta, se guarda una
    /// captura del viewport a los `FH_SHOT_DELAY` ms (por defecto 2500) y,
    /// con `FH_SHOT_QUIT`, la app se cierra después. Solo escritorio.
    #[cfg(not(target_os = "android"))]
    shot_path: Option<String>,
    #[cfg(not(target_os = "android"))]
    shot_delay_ms: u64,
    #[cfg(not(target_os = "android"))]
    shot_t0: Instant,
    #[cfg(not(target_os = "android"))]
    shot_pedido: bool,
    #[cfg(not(target_os = "android"))]
    shot_espera: Option<Instant>,
    /// Reproductor interno: el vídeo se ve DENTRO de la app.
    video: Option<crate::video::Reproductor>,
    /// Menú «⋯» del visor (solo para vídeos).
    menu_video: bool,
    /// Pantalla completa: sin barras ni menús, solo el contenido.
    fullscreen: bool,
    /// Último comando de pantalla completa enviado (para esperar al backend).
    fs_cmd_t0: Option<Instant>,
    /// Ventana modal de ayuda de fuentes (`?` del selector).
    ayuda_fuente: bool,

    avatar: Option<Tex>,
    status: String,
    /// Estado de la interfaz táctil (solo en Android).
    #[cfg(target_os = "android")]
    movil: movil::Movil,
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Si el texto pegado es un enlace de galería de E-Hentai/ExHentai,
/// devuelve (id, url limpia sin parámetros).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn enlace_eh(texto: &str) -> Option<(u64, String)> {
    let t = texto.trim();
    if !(t.contains("e-hentai.org") || t.contains("exhentai.org")) {
        return None;
    }
    let resto = t.split("/g/").nth(1)?;
    let id: String = resto.chars().take_while(|c| c.is_ascii_digit()).collect();
    if id.is_empty() {
        return None;
    }
    let url = t
        .split(['?', '#'])
        .next()
        .unwrap_or(t)
        .trim_end_matches('/')
        .to_string();
    Some((id.parse().ok()?, url))
}

/// Segundos → `mm:ss` (para los tiempos del reproductor).
fn mmss(s: f32) -> String {
    let s = s.max(0.0);
    format!("{:02}:{:02}", (s / 60.0) as u64, (s % 60.0) as u64)
}

fn favorita_to_post(f: &Favorita) -> Post {
    Post {
        id: f.id,
        fuente: f.fuente,
        tags: f.tags.clone(),
        titulo: String::new(),
        score: f.score,
        thumb: f.thumb.clone(),
        view: f.view.clone(),
        full: f.full.clone(),
        width: f.width,
        height: f.height,
        is_video: f.is_video,
    }
}

impl FemApp {
    pub fn new(cc: &eframe::CreationContext<'_>, cli_tag: Option<String>) -> Self {
        let store = Store::load();
        let (fuente, contenido, orden) = (
            store.perfil.fuente,
            store.perfil.contenido,
            store.perfil.orden,
        );
        let tags = cli_tag.unwrap_or_else(|| store.perfil.tag_inicial.clone());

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
        jobs::spawn_view_thread(ctx.clone(), agent.clone(), tx_msg.clone(), rx_view);

        let accent = parse_hex(&store.perfil.acento);
        let bg = bg_of(&store.perfil.fondo);
        apply_theme(&cc.egui_ctx, accent, bg);

        // La caché de miniaturas/listados no crece sin freno: al arrancar
        // se borra lo más antiguo hasta bajar del tope (en un hilo, para
        // no retrasar el splash).
        std::thread::spawn(|| {
            jobs::podar_cache(jobs::CACHE_MAX);
        });

        let mut app = Self {
            ctx,
            agent,
            live_gen,
            tx: tx_msg,
            tx_search,
            tx_view,
            rx: rx_msg,
            store,
            tab: Tab::Galeria,
            gen_id: 0,
            thumb_gen: 0,
            tags,
            page: 0,
            eh_cursors: Vec::new(),
            eh_clave_busqueda: String::new(),
            eh_hay_mas: true,
            posts: Vec::new(),
            busy: false,
            thumbs: HashMap::new(),
            fav_posts: Vec::new(),
            feed_gen: 0,
            feed_posts: Vec::new(),
            nuevo_gusto: String::new(),
            nuevo_artista: String::new(),
            slide_next: None,
            focus: 0,
            focus_scroll: false,
            enter_consumed: false,
            page_jump: String::new(),
            suggestions: Vec::new(),
            suggest_seq: 0,
            fase: Fase::Splash,
            splash_t0: Instant::now(),
            ob_step: 0,
            ob_tags: Vec::new(),
            accent,
            bg,
            view_idx: None,
            suelto: None,
            zoom: 1.0,
            pan: Vec2::ZERO,
            full: None,
            full_id: None,
            full_loading: false,
            full_bytes: None,
            eh_urls: Vec::new(),
            eh_url: String::new(),
            eh_idx: 0,
            eh_salto: None,
            eh_destino: None,
            progreso_pag: None,
            eh_total: None,
            eh_mas: false,
            eh_bloque: 0,
            eh_clave: None,
            eh_pendiente: false,
            eh_cache: HashMap::new(),
            eh_visible: None,
            eh_pidiendo: HashSet::new(),
            eh_fallos: HashSet::new(),
            eh_bloque_pidiendo: false,
            eh_bajar: None,
            eh_guardar: None,
            eh_ultima: HashMap::new(),
            eh_vista: None,
            tira_gen: 0,
            tira_salto: None,
            tira_pin: None,
            progreso_firma: String::new(),
            #[cfg(target_os = "android")]
            guardadas_android: None,
            foco_antes: None,
            #[cfg(not(target_os = "android"))]
            shot_path: std::env::var("FH_SHOT").ok().filter(|p| !p.is_empty()),
            #[cfg(not(target_os = "android"))]
            shot_delay_ms: std::env::var("FH_SHOT_DELAY")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(2500),
            #[cfg(not(target_os = "android"))]
            shot_t0: Instant::now(),
            #[cfg(not(target_os = "android"))]
            shot_pedido: false,
            #[cfg(not(target_os = "android"))]
            shot_espera: None,
            video: None,
            menu_video: false,
            fullscreen: false,
            fs_cmd_t0: None,
            ayuda_fuente: false,
            avatar: None,
            status: String::from("FemHeaven lista"),
            #[cfg(target_os = "android")]
            movil: movil::Movil::default(),
        };
        // Preferencias guardadas mandan en el arranque.
        app.store.perfil.fuente = fuente;
        app.store.perfil.contenido = contenido;
        app.store.perfil.orden = orden;
        app.ob_tags = app.store.perfil.gustos.clone();
        app.rebuild_fav_posts();
        app.load_avatar_texture();
        app.ensure_fav_thumbs();
        #[cfg(target_os = "android")]
        {
            // El móvil abre en Inicio (Feed): la pestaña interna tiene que
            // ser Feed y lanzar el feed con los ajustes guardados. La
            // búsqueda se pide al entrar en Buscar.
            app.tab = Tab::Feed;
            app.start_feed();
        }
        #[cfg(not(target_os = "android"))]
        app.start_search(0);
        app
    }

    /// Captura opcional del viewport para pruebas y documentación.
    #[cfg(not(target_os = "android"))]
    fn maybe_shot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.shot_path.clone() else {
            return;
        };
        if self.shot_pedido {
            if self.shot_espera.is_some_and(|t| Instant::now() < t) {
                ctx.request_repaint();
            }
            return;
        }
        if (self.shot_t0.elapsed().as_millis() as u64) < self.shot_delay_ms {
            ctx.request_repaint();
            return;
        }
        self.shot_pedido = true;
        self.shot_espera = Some(Instant::now() + Duration::from_secs(2));
        if std::env::var_os("FH_DEBUG").is_some() {
            eprintln!("[fh] pidiendo captura para {path}");
        }
        let ctx2 = ctx.clone();
        let quit = std::env::var_os("FH_SHOT_QUIT").is_some();
        ctx.request_screenshot(move |img| {
            let [w, h] = img.size;
            let mut bytes = Vec::with_capacity(w * h * 4);
            for p in &img.pixels {
                bytes.extend_from_slice(&p.to_array());
            }
            match image::save_buffer(&path, &bytes, w as u32, h as u32, image::ColorType::Rgba8) {
                Ok(()) => {
                    if std::env::var_os("FH_DEBUG").is_some() {
                        eprintln!("[fh] captura guardada en {path}");
                    }
                }
                Err(e) => eprintln!("[fh] captura falló: {e}"),
            }
            if quit {
                ctx2.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
        ctx.request_repaint();
    }

    // ---------- pestañas ----------

    fn set_tab(&mut self, tab: Tab) {
        if self.tab == tab {
            return;
        }
        self.tab = tab;
        self.slide_next = None;
        self.close_viewer();
        self.focus = 0;
        self.focus_scroll = true;
        match tab {
            Tab::Favoritas => self.ensure_fav_thumbs(),
            Tab::Feed => self.start_feed(),
            _ => {}
        }
    }

    // ---------- feed ----------

    /// Carga el feed personalizado: gustos + artistas, mezclados en ronda.
    fn start_feed(&mut self) {
        #[cfg(target_os = "android")]
        {
            self.movil.grid_gen += 1;
        }
        let mut tags: Vec<String> = self
            .store
            .perfil
            .gustos
            .iter()
            .chain(self.store.perfil.artistas.iter())
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();
        tags.dedup();
        if tags.is_empty() {
            self.feed_posts.clear();
            self.busy = false;
            self.status = "tu feed está vacío — añade categorías en Perfil, sección Tu feed".into();
            return;
        }
        self.feed_gen = self.live_gen.fetch_add(1, Ordering::Relaxed) + 1;
        self.busy = true;
        self.close_viewer();
        self.status = format!("cargando tu feed: {} …", tags.join(" + "));
        let job = SearchJob::Feed {
            gen_id: self.feed_gen,
            source: self.store.perfil.fuente,
            tags,
            page: 0,
            rating: self.store.perfil.contenido,
            sort: self.store.perfil.orden,
        };
        if self.tx_search.send(job).is_err() {
            self.status = "el hilo de búsqueda ha muerto".into();
        }
    }

    /// Editar el feed desde el perfil y recargar si estaba visible.
    fn feed_edited(&mut self) {
        self.store.save_perfil();
        if self.tab == Tab::Feed {
            self.start_feed();
        }
    }

    // ---------- estado / red ----------

    /// Búsqueda iniciada por la usuaria: además se anota en el historial.
    fn user_search(&mut self, page: usize) {
        #[cfg(target_os = "android")]
        {
            self.movil.grid_gen += 1;
        }
        let tags = self.tags.trim().to_string();
        self.store.push_historial(&tags);
        self.store.perfil.stats.busquedas += 1;
        self.store.save_perfil();
        self.start_search(page);
    }

    /// Búsqueda avanzada aplicada en cliente a los resultados.
    fn filtrar_avanzada(&self, posts: Vec<Post>) -> Vec<Post> {
        let p = &self.store.perfil;
        let excluir: Vec<&str> = p.excluir.split_whitespace().collect();
        posts
            .into_iter()
            .filter(|post| {
                if post.score < p.min_score {
                    return false;
                }
                if post.is_video {
                    if p.ocultar_videos {
                        return false;
                    }
                    if p.es_video_fallido(post.fuente, post.id) {
                        return false;
                    }
                    // Solo formatos reproducibles dentro de la app.
                    let url = post.save_url();
                    let limpia = url
                        .split('#')
                        .next()
                        .unwrap_or(url)
                        .split('?')
                        .next()
                        .unwrap_or(url)
                        .to_ascii_lowercase();
                    let ok = [".mp4", ".webm", ".m4v"]
                        .iter()
                        .any(|e| limpia.ends_with(e));
                    if !ok {
                        return false;
                    }
                }
                if p.solo_hd && post.is_video && post.width < 1280 {
                    return false;
                }
                if !excluir.is_empty() && post.tags.split_whitespace().any(|t| excluir.contains(&t))
                {
                    return false;
                }
                true
            })
            .collect()
    }

    /// Salto directo a una página (número 1-based de la interfaz).
    fn saltar_pagina(&mut self, numero: usize) {
        if numero == 0 {
            return;
        }
        if self.store.perfil.fuente == Source::EHentai && numero > MAX_SALTO_EH {
            self.status = format!("salto máximo en E-Hentai: {MAX_SALTO_EH} páginas");
            return;
        }
        self.user_search(numero - 1);
    }

    /// Lee el campo «ir a nº» y salta a esa página (1-based).
    fn ir_a_pagina_escrita(&mut self) {
        let texto = std::mem::take(&mut self.page_jump);
        match texto.trim().parse::<usize>() {
            Ok(n) if n >= 1 => self.saltar_pagina(n),
            _ => self.status = "escribe un número de página (1, 2, 3…)".into(),
        }
    }

    fn start_search(&mut self, page: usize) {
        let mut tags = self.tags.trim().to_string();
        // Sin tags no es un error: se explora lo más reciente de la fuente.
        let explorar = tags.is_empty();
        let fuente = self.store.perfil.fuente;
        // E-Hentai: el idioma elegido en el combo entra como tag extra.
        if fuente == Source::EHentai && !self.store.perfil.idioma.is_empty() {
            tags.push_str(&format!(" language:{}", self.store.perfil.idioma));
        }
        self.gen_id = self.live_gen.fetch_add(1, Ordering::Relaxed) + 1;
        self.page = page;
        // Caché de cursores de E-Hentai: solo se tira al cambiar de
        // búsqueda (tags, contenido u orden); si es la misma se conserva
        // para que saltar entre páginas ya exploradas sea instantáneo.
        if fuente == Source::EHentai {
            let clave = format!(
                "{tags}|{}|{}",
                self.store.perfil.contenido.label(),
                self.store.perfil.orden.label()
            );
            if clave != self.eh_clave_busqueda || self.eh_cursors.is_empty() {
                self.eh_cursors.clear();
                self.eh_cursors.push(None);
                self.eh_clave_busqueda = clave;
                self.eh_hay_mas = true;
            }
        }
        let cursor = if fuente == Source::EHentai && page > 0 {
            self.eh_cursors.get(page).copied().flatten()
        } else {
            None
        };
        // E-Hentai no pagina por número: si no conocemos el cursor de la
        // página pedida hay que recorrer los `next=` en segundo plano.
        let necesita_salto = fuente == Source::EHentai && page > 0 && cursor.is_none();
        self.busy = true;
        self.focus = 0;
        self.focus_scroll = true;
        self.close_viewer();
        self.status = if necesita_salto {
            format!("saltando a página {} en E-Hentai…", page + 1)
        } else if explorar {
            format!(
                "explorando lo más reciente en {} · {} · {} …",
                fuente.label(),
                self.store.perfil.contenido.label(),
                self.store.perfil.orden.label(),
            )
        } else {
            format!(
                "buscando «{tags}» en {} · {} · {} …",
                fuente.label(),
                self.store.perfil.contenido.label(),
                self.store.perfil.orden.label(),
            )
        };
        let job = if necesita_salto {
            SearchJob::EhSalto {
                gen_id: self.gen_id,
                tags,
                target: page,
                cursores: self.eh_cursors.clone(),
                rating: self.store.perfil.contenido,
            }
        } else {
            SearchJob::Fetch {
                gen_id: self.gen_id,
                source: fuente,
                tags,
                page,
                cursor,
                rating: self.store.perfil.contenido,
                sort: self.store.perfil.orden,
            }
        };
        if self.tx_search.send(job).is_err() {
            self.status = "el hilo de búsqueda ha muerto".into();
        }
    }

    fn drain(&mut self) {
        let debug = std::env::var_os("FH_DEBUG").is_some();
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Posts { gen_id, posts, .. } if gen_id == self.feed_gen => {
                    self.busy = false;
                    let posts = self.filtrar_avanzada(posts);
                    let n = posts.len();
                    self.feed_posts = posts;
                    self.status = if n == 0 {
                        "el feed no tiene resultados — prueba otros gustos".into()
                    } else {
                        format!("feed: {n} resultados mezclados")
                    };
                    self.evict_thumbs();
                }
                Msg::Progreso { gen_id, texto } if gen_id == self.gen_id => {
                    if self.busy {
                        self.status = texto;
                    }
                }
                Msg::Posts {
                    gen_id,
                    posts,
                    siguiente,
                    pagina,
                    cursores,
                } if gen_id == self.gen_id => {
                    self.busy = false;
                    let pedida = self.page;
                    if let Some(c) = cursores {
                        self.eh_cursors = c;
                    }
                    let salto_corto = pagina.is_some_and(|p| p < pedida);
                    if let Some(p) = pagina {
                        self.page = p;
                    }
                    let posts = self.filtrar_avanzada(posts);
                    let n = posts.len();
                    if debug {
                        eprintln!(
                            "[fh] posts: {n} (página {}) cursor={siguiente:?}",
                            self.page + 1
                        );
                    }
                    self.posts = posts;
                    if self.store.perfil.fuente == Source::EHentai {
                        let idx = self.page + 1;
                        if self.eh_cursors.len() <= idx {
                            self.eh_cursors.resize(idx + 1, None);
                        }
                        self.eh_cursors[idx] = siguiente;
                        self.eh_hay_mas = siguiente.is_some();
                    } else {
                        self.eh_hay_mas = true;
                    }
                    self.status = if salto_corto {
                        format!(
                            "última página disponible: {} · {n} resultados",
                            self.page + 1
                        )
                    } else if n == 0 {
                        if pedida > 0 {
                            format!(
                                "sin resultados en la página {} — prueba una anterior",
                                pedida + 1
                            )
                        } else {
                            "sin resultados — prueba otros tags".into()
                        }
                    } else {
                        format!("{n} resultados · página {}", self.page + 1)
                    };
                    self.evict_thumbs();
                }
                Msg::Thumb {
                    gen_id,
                    fuente,
                    id,
                    image,
                } if gen_id == self.gen_id
                    || gen_id == self.thumb_gen
                    || gen_id == self.feed_gen =>
                {
                    if debug {
                        eprintln!("[fh] miniatura {fuente:?} #{id} lista");
                    }
                    let (w, h) = (image.width() as usize, image.height() as usize);
                    let ci = egui::ColorImage::from_rgba_unmultiplied([w, h], image.as_raw());
                    let handle = self.ctx.load_texture(
                        format!("thumb-{fuente:?}-{id}"),
                        ci,
                        egui::TextureOptions::LINEAR,
                    );
                    self.thumbs.insert((fuente, id), Tex { handle, w, h });
                }
                Msg::Full {
                    gen_id,
                    fuente,
                    id,
                    image,
                    bytes,
                } if gen_id == self.gen_id && self.full_id == Some((fuente, id)) => {
                    let (w, h) = (image.width() as usize, image.height() as usize);
                    let ci = egui::ColorImage::from_rgba_unmultiplied([w, h], image.as_raw());
                    let handle = self.ctx.load_texture(
                        format!("full-{fuente:?}-{id}"),
                        ci,
                        egui::TextureOptions::LINEAR,
                    );
                    self.full = Some(Tex { handle, w, h });
                    self.full_bytes = Some(bytes);
                    self.full_loading = false;
                    if debug && fuente == Source::EHentai {
                        eprintln!("[fh] página de galería #{id} lista");
                    }
                }
                Msg::EhGaleria {
                    gen_id,
                    id,
                    bloque,
                    urls,
                    total,
                } if gen_id == self.gen_id
                    && (self.eh_clave == Some(id)
                        || self.eh_guardar.as_ref().is_some_and(|g| g.id == id)) =>
                {
                    if debug {
                        eprintln!("[fh] galería #{id} bloque {bloque}: {} págs", urls.len());
                    }
                    // 💾 desde la hoja de una tarjeta: se guarda la página
                    // que se estaba leyendo, sin abrir el visor.
                    if let Some(g) = self.eh_guardar.clone().filter(|g| g.id == id) {
                        if bloque == g.pag / 20 {
                            self.eh_guardar = None;
                            match urls.get(g.pag % 20) {
                                Some(u) => {
                                    let base = format!("{}-p{:03}", g.base, g.pag + 1);
                                    let _ = self.tx_view.send(ViewJob::SaveEh {
                                        gen_id: self.gen_id,
                                        url: u.clone(),
                                        base,
                                    });
                                    self.status = format!("guardando página {}…", g.pag + 1);
                                }
                                None => {
                                    self.status = format!("la galería #{id} no tiene esa página");
                                }
                            }
                        }
                        // Si el visor no está en esta galería, el bloque
                        // era solo para el guardado: no se toca nada más.
                        if self.eh_clave != Some(id) {
                            return;
                        }
                    }
                    self.eh_bloque_pidiendo = false;
                    let recibidas = urls.len();
                    if let Some(t) = total {
                        self.eh_total = Some(t);
                    }
                    self.eh_bloque = bloque + 1;
                    // Cuántas páginas quedan según el total real de la
                    // galería. E-Hentai «recorta» un `?p=` fuera de rango a
                    // la última página y devolvería URLs repetidas: si el
                    // total ya está completo no hay bloque siguiente.
                    let quedan = |urls: &[String], total: Option<usize>| match total {
                        Some(t) => urls.len() < t,
                        None => recibidas >= 20,
                    };
                    if bloque == 0 {
                        self.eh_urls = urls;
                        if let Some(t) = self.eh_total {
                            self.eh_urls.truncate(t);
                        }
                        self.eh_mas = quedan(&self.eh_urls, self.eh_total);
                        if self.eh_urls.is_empty() {
                            self.full_loading = false;
                            self.status = format!("galería #{id} vacía");
                        } else {
                            // «Continuar leyendo»: se abre por la página que
                            // se estaba leyendo, no por la portada. Si aún
                            // no está en este bloque, se espera a los demás.
                            let salto = self.eh_salto.take().unwrap_or(0);
                            if salto >= self.eh_urls.len() && self.eh_mas {
                                self.eh_destino = Some(salto);
                                self.eh_idx = self.eh_urls.len() - 1;
                            } else {
                                self.eh_idx = salto.min(self.eh_urls.len() - 1);
                            }
                            self.cargar_pagina_eh();
                            if self.eh_destino.is_some() {
                                self.eh_pedir_bloque();
                            }
                        }
                    } else {
                        // Solo páginas nuevas: si el servidor repite las
                        // que ya tenemos, ya no hay más.
                        let mut nuevos: Vec<String> = urls
                            .into_iter()
                            .filter(|u| !self.eh_urls.contains(u))
                            .collect();
                        if let Some(t) = self.eh_total {
                            let faltan = t.saturating_sub(self.eh_urls.len());
                            nuevos.truncate(faltan);
                        }
                        if nuevos.is_empty() {
                            // No hay más páginas: fin de la galería.
                            self.eh_pendiente = false;
                            self.full_loading = false;
                            self.eh_mas = false;
                            self.eh_destino = None;
                            self.status = "fin de la galería".into();
                        } else {
                            let base = self.eh_urls.len();
                            self.eh_urls.extend(nuevos);
                            self.eh_mas = self
                                .eh_total
                                .map(|t| self.eh_urls.len() < t)
                                .unwrap_or(recibidas >= 20);
                            if let Some(destino) = self.eh_destino {
                                // El salto pedido ya tiene URL: se va allí.
                                if destino < self.eh_urls.len() {
                                    self.eh_destino = None;
                                    self.eh_idx = destino;
                                    if self.tira_activa() {
                                        self.tira_salto = Some(destino);
                                        self.tira_pin = None;
                                        if let Some(url) = self.eh_urls.get(destino).cloned()
                                            && !self.eh_cache.contains_key(&destino)
                                            && self.eh_pidiendo.insert(destino)
                                            && let Some(id) = self.eh_clave
                                        {
                                            let _ = self.tx_view.send(ViewJob::EhImagen {
                                                gen_id: self.gen_id,
                                                id,
                                                idx: destino,
                                                url,
                                            });
                                        }
                                        self.guardar_progreso();
                                    } else {
                                        self.cargar_pagina_eh();
                                    }
                                } else {
                                    // Todavía no: otro bloque más.
                                    self.eh_pedir_bloque();
                                }
                            } else if self.eh_pendiente {
                                self.eh_pendiente = false;
                                self.eh_idx = base;
                                self.cargar_pagina_eh();
                            } else {
                                // Bloque pedido por la precarga: con las URLs
                                // nuevas ya se puede seguir bajando páginas.
                                self.eh_precargar();
                            }
                        }
                    }
                    // Si la galería se estaba descargando, el bloque nuevo
                    // es justo lo que necesita para seguir.
                    if self.eh_bajar.is_some() {
                        self.eh_bajar_siguiente();
                    }
                }
                Msg::EhGaleriaFail { gen_id, id, msg }
                    if gen_id == self.gen_id
                        && (self.eh_clave == Some(id)
                            || self.eh_guardar.as_ref().is_some_and(|g| g.id == id)) =>
                {
                    // El bloque era para guardar una página de la tarjeta.
                    if self.eh_guardar.as_ref().is_some_and(|g| g.id == id) {
                        self.eh_guardar = None;
                        self.status = format!("galería #{id}: {msg}");
                        if self.eh_clave != Some(id) {
                            return;
                        }
                    }
                    self.eh_bloque_pidiendo = false;
                    if self.eh_destino.take().is_some() {
                        // Se esperaba un bloque para saltar de página.
                        self.status = format!("no pude llegar a esa página: {msg}");
                    }
                    if self.eh_pendiente {
                        // El usuario esperaba ese bloque para avanzar.
                        self.eh_pendiente = false;
                        self.full_loading = false;
                        self.status = format!("galería #{id}: {msg}");
                    } else if debug {
                        eprintln!("[fh] bloque precargado falló: {msg}");
                    }
                    // Sin bloque no hay descarga posible: se corta aquí y
                    // se reanuda (los archivos en disco no se repiten).
                    if self.eh_bajar.is_some() {
                        self.eh_bajar = None;
                        self.store.save_perfil();
                        if debug {
                            eprintln!("[fh] descarga interrumpida: {msg}");
                        }
                        self.status = format!("descarga interrumpida: {msg}");
                    }
                }
                Msg::EhMeta { gen_id, id, meta } if gen_id == self.gen_id => {
                    if let Some(v) = self.eh_vista.as_mut()
                        && v.post.id == id
                    {
                        v.meta = Some(meta);
                        v.error = None;
                    }
                }
                Msg::EhMetaFail { gen_id, id, msg } if gen_id == self.gen_id => {
                    if let Some(v) = self.eh_vista.as_mut()
                        && v.post.id == id
                    {
                        v.error = Some(msg);
                    }
                }
                Msg::EhPagina {
                    gen_id,
                    id,
                    idx,
                    image,
                    bytes,
                } if gen_id == self.gen_id && self.eh_clave == Some(id) => {
                    self.eh_pidiendo.remove(&idx);
                    self.eh_fallos.remove(&idx);
                    let (w, h) = (image.width() as usize, image.height() as usize);
                    let ci = egui::ColorImage::from_rgba_unmultiplied([w, h], image.as_raw());
                    let handle = self.ctx.load_texture(
                        format!("eh-{id}-{idx}"),
                        ci,
                        egui::TextureOptions::LINEAR,
                    );
                    let tex = Tex { handle, w, h };
                    if self.tira_activa() {
                        // En la tira todas las páginas viven en la caché y
                        // se pintan en su hueco del scroll; no hay «página
                        // suelta» en `full`.
                        self.eh_cache.insert(idx, EhCache { tex, bytes });
                        if self.eh_idx == idx {
                            self.full_loading = false;
                            if let Some(id) = self.eh_clave {
                                self.eh_ultima.insert(id, idx);
                            }
                        }
                        if debug {
                            eprintln!("[fh] tira: página {idx} lista");
                        }
                    } else if self.eh_idx == idx {
                        // Es la visible: se pinta ya (también si acaba de
                        // cambiar de página mientras esta llegaba).
                        self.full = Some(tex);
                        self.full_bytes = Some(bytes);
                        self.eh_visible = Some(idx);
                        self.full_loading = false;
                        if let Some(id) = self.eh_clave {
                            self.eh_ultima.insert(id, idx);
                        }
                        self.status = match self.eh_total {
                            Some(t) => format!("página {}/{t}", idx + 1),
                            None => format!("página {}", idx + 1),
                        };
                        if debug {
                            eprintln!("[fh] página {idx} lista");
                        }
                    } else if en_ventana_cache(idx, self.eh_idx) {
                        // Precarga: queda guardada para el siguiente →.
                        self.eh_cache.insert(idx, EhCache { tex, bytes });
                        if debug {
                            eprintln!("[fh] página {idx} precargada");
                        }
                    }
                    // La ventana se recorta y la cadena de precarga sigue.
                    self.eh_podar();
                    self.eh_precargar();
                }
                Msg::EhPaginaFail {
                    gen_id,
                    id,
                    idx,
                    msg,
                } if gen_id == self.gen_id && self.eh_clave == Some(id) => {
                    self.eh_pidiendo.remove(&idx);
                    self.eh_fallos.insert(idx);
                    if self.eh_idx == idx {
                        self.full_loading = false;
                        self.status = format!("página {}: {msg}", idx + 1);
                        if debug {
                            eprintln!("[fh] página {idx} falló: {msg}");
                        }
                    } else if debug {
                        eprintln!("[fh] precarga {idx} falló: {msg}");
                    }
                    // Cadena de precarga: la que falló no corta las demás.
                    self.eh_precargar();
                }
                Msg::EhBajadaOk { gen_id, id, path }
                    if gen_id == self.gen_id && self.eh_clave == Some(id) =>
                {
                    if debug {
                        eprintln!("[fh] bajada: {path}");
                    }
                    self.store.perfil.stats.guardadas += 1;
                    if let Some(b) = self.eh_bajar.as_mut() {
                        b.hechas += 1;
                    }
                    self.eh_bajar_siguiente();
                }
                Msg::EhBajadaNo {
                    gen_id,
                    id,
                    pag,
                    msg,
                } if gen_id == self.gen_id && self.eh_clave == Some(id) => {
                    // No para la descarga: se anota y se sigue con la
                    // siguiente página (la fallida se reintenta al
                    // reanudar, porque no está en disco).
                    eprintln!("[fh] página {} no guardada: {msg}", pag + 1);
                    if let Some(b) = self.eh_bajar.as_mut() {
                        b.fallidas += 1;
                    }
                    self.eh_bajar_siguiente();
                }
                Msg::Saved {
                    gen_id,
                    mensaje,
                    ya_existia,
                } if gen_id == self.gen_id => {
                    if debug {
                        eprintln!("[fh] guardada: {mensaje} (ya={ya_existia})");
                    }
                    if !ya_existia {
                        self.store.perfil.stats.guardadas += 1;
                        self.store.save_perfil();
                    }
                    self.status = if ya_existia {
                        "Ya estaba en tu galería ✦".into()
                    } else {
                        "Guardado en tu galería ✦".into()
                    };
                    // Animación breve de confirmación en el visor.
                    #[cfg(target_os = "android")]
                    {
                        self.movil.aviso_guardado_hasta = Some(std::time::Instant::now());
                    }
                }
                Msg::Fail { gen_id, msg } if gen_id == self.gen_id || gen_id == self.feed_gen => {
                    eprintln!("[fh] error: {msg}");
                    self.status = format!("error: {msg}");
                    self.busy = false;
                    self.full_loading = false;
                    // Un bloque de E-Hentai que falla no debe dejar las
                    // flechas bloqueadas: se podrá volver a pedir.
                    self.eh_pendiente = false;
                }
                Msg::FavSaved {
                    id,
                    fuente,
                    archivo,
                } => {
                    if let Some(pos) = self.store.find_favorita(fuente, id) {
                        self.store.favoritas[pos].archivo = archivo.clone();
                        self.store.save_favoritas();
                    }
                    self.status = format!("favorita guardada: {archivo}");
                }
                Msg::FavFail { id, fuente, msg } => {
                    // La entrada quedó a medias: la quitamos.
                    self.store.remove_favorita(fuente, id);
                    self.rebuild_fav_posts();
                    self.status = format!("no pude guardar la favorita: {msg}");
                }
                Msg::Avatar { path } => match self.save_avatar_from(&path) {
                    Ok(()) => {
                        #[cfg(target_os = "android")]
                        {
                            self.movil.avatar_hoja = false;
                        }
                        self.status = "foto de perfil guardada".into();
                    }
                    Err(e) => self.status = format!("avatar: {e:#}"),
                },
                #[cfg(target_os = "android")]
                Msg::FotosGaleria(fotos) => {
                    self.movil.fotos_galeria =
                        fotos.into_iter().map(movil::FotoUI::nueva).collect();
                    self.movil.fotos_cargando = false;
                }
                #[cfg(target_os = "android")]
                Msg::Copias(lista) => {
                    self.movil.copias = Some(lista);
                }
                #[cfg(target_os = "android")]
                Msg::CopiaExportada(res) => {
                    self.movil.copia_ocupado = false;
                    self.status = match res {
                        Ok(ruta) => format!("copia exportada: {ruta}"),
                        Err(e) => format!("no pude exportar la copia: {e}"),
                    };
                }
                #[cfg(target_os = "android")]
                Msg::CopiaImportada(res) => {
                    self.movil.copia_ocupado = false;
                    match res {
                        Ok(()) => {
                            self.movil_recargar_todo();
                            self.status = "copia importada: todo restaurado".into();
                        }
                        Err(e) => self.status = format!("no pude importar la copia: {e}"),
                    }
                }
                Msg::Export { msg } => {
                    if msg.starts_with("exportada: ") {
                        self.store.perfil.stats.exportadas += 1;
                        self.store.save_perfil();
                    }
                    self.status = msg;
                }
                Msg::Suggest { seq, items } if seq == self.suggest_seq => {
                    self.suggestions = items;
                }
                _ => {} // mensajes de generaciones antiguas
            }
        }
    }

    fn evict_thumbs(&mut self) {
        if self.thumbs.len() <= MAX_THUMBS {
            return;
        }
        let keep: HashSet<(Source, u64)> = self
            .posts
            .iter()
            .map(|p| (p.fuente, p.id))
            .chain(self.fav_posts.iter().map(|p| (p.fuente, p.id)))
            .chain(self.feed_posts.iter().map(|p| (p.fuente, p.id)))
            .chain(self.store.lecturas.iter().map(|l| (l.fuente, l.id)))
            .chain(self.full_id)
            .collect();
        self.thumbs.retain(|key, _| keep.contains(key));
    }

    // ---------- favoritas ----------

    fn active_list(&self) -> &[Post] {
        if let Some(p) = &self.suelto {
            return std::slice::from_ref(p);
        }
        match self.tab {
            Tab::Favoritas => &self.fav_posts,
            Tab::Feed => &self.feed_posts,
            _ => &self.posts,
        }
    }

    fn active_len(&self) -> usize {
        self.active_list().len()
    }

    /// ¿Hay que cerrar el visor tras reconstruir `fav_posts`?
    ///
    /// Solo en la pesteña Favoritas: en las demás pestañas `view_idx` apunta a
    /// OTRA lista (los posts de la galería), y reajustarlo aquí expulsaba del
    /// visor al pulsar F (v0.4).
    fn debe_cerrar_visores(&self) -> bool {
        cierra_visores_fav(self.tab, self.view_idx, self.fav_posts.len())
    }

    fn rebuild_fav_posts(&mut self) {
        // Más reciente arriba y más antigua abajo (por fecha, y a igualdad
        // de fecha la que se añadió después va primero).
        let mut favs: Vec<(usize, &crate::data::Favorita)> =
            self.store.favoritas.iter().enumerate().collect();
        favs.sort_by(|a, b| b.1.fecha.cmp(&a.1.fecha).then(b.0.cmp(&a.0)));
        self.fav_posts = favs.into_iter().map(|(_, f)| favorita_to_post(f)).collect();
        // El visor de favoritas se regula con su propia lista: si al quitar
        // una se queda sin sitio, se cierra. En las demás pestañas `view_idx`
        // apunta a OTRA lista (los posts de la galería), así que no toca.
        if self.debe_cerrar_visores() {
            self.close_viewer();
        }
    }

    fn ensure_fav_thumbs(&mut self) {
        let todos: Vec<(Source, u64, String)> = self
            .fav_posts
            .iter()
            .map(|p| (p.fuente, p.id, p.thumb.clone()))
            .collect();
        self.ensure_thumbs(todos);
    }

    /// Miniaturas de las galerías de «seguir leyendo». Solo se piden cuando
    /// la firma (qué galerías hay) cambia, para no repintar en cada frame.
    fn ensure_lecturas_thumbs(&mut self) {
        let firma: String = self
            .store
            .lecturas
            .iter()
            .map(|l| format!("{}:{};", l.fuente.label(), l.id))
            .collect();
        if firma == self.progreso_firma {
            return;
        }
        self.progreso_firma = firma;
        let pendientes: Vec<(Source, u64, String)> = self
            .store
            .lecturas
            .iter()
            .map(|l| (l.fuente, l.id, l.thumb.clone()))
            .collect();
        self.ensure_thumbs(pendientes);
    }

    /// Pide en un hilo las miniaturas de esta lista que aún no estén.
    fn ensure_thumbs(&mut self, todos: Vec<(Source, u64, String)>) {
        let thumbs: Vec<(Source, u64, String)> = todos
            .into_iter()
            .filter(|(f, id, t)| !t.is_empty() && !self.thumbs.contains_key(&(*f, *id)))
            .collect();
        if thumbs.is_empty() {
            return;
        }
        self.thumb_gen = self.live_gen.fetch_add(1, Ordering::Relaxed) + 1;
        let (ctx, agent, live, tx, thumb_gen) = (
            self.ctx.clone(),
            self.agent.clone(),
            self.live_gen.clone(),
            self.tx.clone(),
            self.thumb_gen,
        );
        std::thread::spawn(move || jobs::thumb_batch(ctx, agent, live, tx, thumb_gen, thumbs));
    }

    /// «Seguir leyendo»: reabre la galería por la página en la que se dejó,
    /// como tarjeta suelta (no toca el feed ni las búsquedas).
    fn abrir_lectura(&mut self, l: &data::Progreso) {
        let l = l.clone();
        let p = l.a_post();
        #[cfg(target_os = "android")]
        {
            self.movil.hoja = None;
            self.movil.barras = true;
        }
        self.tira_salto = None;
        self.suelto = Some(p);
        self.show_post(0);
        if self.eh_clave == Some(l.id) {
            // `eh_abrir` limpia el salto: se anota justo después para que
            // el primer bloque se abra en la página correcta.
            self.eh_salto = Some(l.pagina);
            if self.tira_activa() {
                self.tira_salto = Some(l.pagina);
                self.tira_pin = None;
            }
        }
    }

    /// Abre directamente una galería pegada como enlace, como tarjeta
    /// suelta (sin pasar por búsqueda).
    #[cfg(target_os = "android")]
    fn abrir_enlace(&mut self) {
        let Some((id, url)) = enlace_eh(&self.tags) else {
            return;
        };
        let p = Post {
            id,
            fuente: Source::EHentai,
            tags: "galería desde enlace".into(),
            titulo: "galería desde enlace".into(),
            score: 0,
            thumb: String::new(),
            view: url,
            full: String::new(),
            width: 0,
            height: 0,
            is_video: false,
        };
        self.movil.hoja = None;
        self.movil.barras = true;
        self.tira_salto = None;
        self.tira_pin = None;
        self.suelto = Some(p);
        self.tags.clear();
        self.show_post(0);
    }

    /// Alterna la favorita en la posición `idx` de la lista activa.
    fn toggle_fav(&mut self, idx: usize) {
        let Some(p) = self.active_list().get(idx).cloned() else {
            return;
        };
        let fuente = p.fuente;

        if self.store.find_favorita(fuente, p.id).is_some() {
            self.store.remove_favorita(fuente, p.id);
            self.rebuild_fav_posts();
            self.status = format!("quitada de favoritas: #{}", p.id);
            if self.tab == Tab::Favoritas && self.view_idx.is_some() {
                if self.fav_posts.is_empty() {
                    self.close_viewer();
                } else {
                    let next = idx.min(self.fav_posts.len() - 1);
                    self.show_post(next);
                }
            }
            return;
        }

        let fav = Favorita {
            id: p.id,
            fuente,
            tags: p.tags.clone(),
            score: p.score,
            thumb: p.thumb.clone(),
            view: p.view.clone(),
            full: p.full.clone(),
            width: p.width,
            height: p.height,
            is_video: p.is_video,
            archivo: String::new(),
            fecha: now_secs(),
        };
        self.store.add_favorita(fav);
        self.rebuild_fav_posts();

        // Si la imagen ya está en memoria, la copiamos sin volver a bajarla.
        if self.full_id == Some((p.fuente, p.id))
            && let Some(bytes) = self.full_bytes.clone()
        {
            let base = self.file_base(&p);
            match jobs::write_into(&data::favoritas_dir(), &bytes, &base) {
                Ok(path) => {
                    let archivo = path
                        .file_name()
                        .map(|f| f.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    if let Some(pos) = self.store.find_favorita(fuente, p.id) {
                        self.store.favoritas[pos].archivo = archivo.clone();
                        self.store.save_favoritas();
                    }
                    self.status = format!("favorita: {archivo}");
                }
                Err(e) => {
                    self.store.remove_favorita(fuente, p.id);
                    self.rebuild_fav_posts();
                    self.status = format!("no pude guardar: {e:#}");
                }
            }
            return;
        }

        if p.save_url().is_empty() {
            self.store.remove_favorita(fuente, p.id);
            self.rebuild_fav_posts();
            self.status = format!("#{}: sin archivo", p.id);
            return;
        }
        let base = self.file_base(&p);
        let job = ViewJob::Fav {
            id: p.id,
            fuente,
            url: p.save_url().to_string(),
            base,
        };
        if self.tx_view.send(job).is_ok() {
            self.status = format!("guardando #{} en favoritas…", p.id);
        }
    }

    // ---------- avatar ----------

    fn load_avatar_texture(&mut self) {
        self.avatar = None;
        let path = self.store.perfil.avatar.clone();
        if path.is_empty() {
            return;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            return;
        };
        let Ok(img) = jobs::decode_capped(&bytes, 512) else {
            return;
        };
        let (w, h) = (img.width() as usize, img.height() as usize);
        let ci = egui::ColorImage::from_rgba_unmultiplied([w, h], img.as_raw());
        let handle = self
            .ctx
            .load_texture("avatar", ci, egui::TextureOptions::LINEAR);
        self.avatar = Some(Tex { handle, w, h });
    }

    fn save_avatar_from(&mut self, path: &str) -> Result<()> {
        let bytes = std::fs::read(path).with_context(|| format!("no pude leer {path}"))?;
        let img = jobs::decode_capped(&bytes, 512).context("esa imagen no la entiendo")?;
        let dest = data::avatar_path();
        img.save(&dest)
            .with_context(|| format!("no pude escribir {}", dest.display()))?;
        self.store.set_avatar(&dest);
        self.load_avatar_texture();
        Ok(())
    }

    fn paste_avatar(&mut self) {
        #[cfg(not(target_os = "android"))]
        let res = (|| -> Result<std::path::PathBuf> {
            let mut cb = arboard::Clipboard::new().context("no puedo abrir el portapapeles")?;
            let img = cb
                .get_image()
                .context("en el portapapeles no hay una imagen")?;
            let (w, h) = (img.width as u32, img.height as u32);
            let bytes = img.bytes.into_owned();
            let rgba = image::RgbaImage::from_raw(w, h, bytes)
                .context("tamaño raro en el portapapeles")?;
            let dest = data::avatar_path();
            rgba.save(&dest)
                .with_context(|| format!("no pude escribir {}", dest.display()))?;
            Ok(dest)
        })();
        #[cfg(target_os = "android")]
        let res: Result<std::path::PathBuf> = Err(anyhow::anyhow!(
            "pegar imágenes no está disponible en Android"
        ));
        match res {
            Ok(dest) => {
                self.store.set_avatar(&dest);
                self.load_avatar_texture();
                self.status = "foto de perfil pegada".into();
            }
            Err(e) => self.status = format!("portapapeles: {e:#}"),
        }
    }

    fn pick_avatar_file(&mut self) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let out = std::process::Command::new("zenity")
                .arg("--file-selection")
                .args(["--title", "Elige tu foto de perfil"])
                .args([
                    "--file-filter",
                    "Imágenes | *.png *.jpg *.jpeg *.webp *.gif *.bmp",
                ])
                .output();
            if let Ok(o) = out
                && o.status.success()
            {
                let path = String::from_utf8_lossy(&o.stdout).trim().to_string();
                if !path.is_empty() {
                    let _ = tx.send(Msg::Avatar { path });
                }
            }
        });
        self.status = "eligiendo archivo…".into();
    }

    // ---------- visor ----------

    fn show_post(&mut self, idx: usize) {
        // Un vídeo sonoro de antes: se corta al cambiar de post.
        self.detener_video();
        self.menu_video = false;
        self.view_idx = Some(idx);
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
        self.full = None;
        self.full_bytes = None;
        self.full_id = None;
        self.full_loading = false;
        let Some(p) = self.active_list().get(idx).cloned() else {
            return;
        };
        self.full_id = Some((p.fuente, p.id));
        self.store.perfil.stats.vistas += 1;
        self.store.save_perfil();
        if p.fuente == Source::EHentai {
            // Una tarjeta = una galería completa: primero sus páginas.
            self.eh_abrir(&p);
            return;
        }
        if p.is_video {
            // El vídeo se reproduce DENTRO de la aplicación (sin ventanas).
            self.iniciar_video(&p);
            return;
        }
        if p.view.is_empty() {
            self.status = format!("#{} sin imagen", p.id);
            return;
        }
        self.full_loading = true;
        self.status = format!("cargando #{}…", p.id);
        let job = ViewJob::View {
            gen_id: self.gen_id,
            fuente: p.fuente,
            id: p.id,
            url: p.view.clone(),
        };
        let _ = self.tx_view.send(job);
    }

    // ---------- E-Hentai: galerías y páginas ----------

    /// Página guardada de una galería E-Hentai (0-based), si se empezó a leer.
    fn progreso_eh(&self, id: u64) -> Option<usize> {
        self.eh_ultima.get(&id).copied().or_else(|| {
            self.store
                .lecturas
                .iter()
                .find(|l| l.fuente == Source::EHentai && l.id == id)
                .map(|l| l.pagina)
        })
    }

    /// Abre la vista previa de una galería de E-Hentai y pide sus datos.
    fn abrir_vista_eh(&mut self, p: &Post) {
        self.eh_vista = Some(EhVista {
            post: p.clone(),
            meta: None,
            error: None,
            tags_abiertas: false,
        });
        self.ensure_thumbs(vec![(p.fuente, p.id, p.thumb.clone())]);
        let _ = self.tx_view.send(ViewJob::EhMeta {
            gen_id: self.gen_id,
            id: p.id,
            url: p.view.clone(),
        });
    }

    /// Vuelve a pedir los datos de la vista previa tras un fallo.
    fn reintentar_eh_meta(&mut self, p: &Post) {
        if let Some(v) = self.eh_vista.as_mut() {
            v.error = None;
            v.meta = None;
        }
        let _ = self.tx_view.send(ViewJob::EhMeta {
            gen_id: self.gen_id,
            id: p.id,
            url: p.view.clone(),
        });
    }

    /// Abre la galería desde la vista previa (sin volver a pasar por ella).
    /// Con `pagina = Some(n)` retoma por esa página; si no, empieza por la 1.
    fn abrir_eh_ahora(&mut self, p: Post, pagina: Option<usize>) {
        let pid = p.id;
        self.eh_vista = None;
        #[cfg(target_os = "android")]
        {
            self.movil.barras = true;
        }
        self.tira_salto = None;
        self.tira_pin = None;
        if let Some(idx) = self
            .active_list()
            .iter()
            .position(|q| q.fuente == p.fuente && q.id == pid)
        {
            self.show_post(idx);
        } else {
            self.suelto = Some(p);
            self.show_post(0);
        }
        // `eh_abrir` limpia el salto: se anota justo después para que el
        // primer bloque se abra en la página pedida.
        if let Some(pag) = pagina
            && self.eh_clave == Some(pid)
        {
            self.eh_salto = Some(pag);
            if self.tira_activa() {
                self.tira_salto = Some(pag);
                self.tira_pin = None;
            }
        }
    }

    /// Busca en E-Hentai desde la vista previa (artista, subidor o tag).
    fn buscar_en_eh(&mut self, consulta: String) {
        self.eh_vista = None;
        #[cfg(target_os = "android")]
        {
            self.movil_ir(movil::Sec::Buscar);
            self.movil.filtros = false;
        }
        #[cfg(not(target_os = "android"))]
        {
            if self.tab != Tab::Galeria {
                self.set_tab(Tab::Galeria);
            }
        }
        self.tags = consulta;
        self.user_search(0);
    }

    /// Vista previa modal de galería E-Hentai: miniatura, título, artista
    /// y subidor buscables, datos y tags. Tocar fuera o Esc la cierra.
    fn eh_vista_ui(&mut self, ctx: &egui::Context) {
        let Some(v) = self.eh_vista.as_ref() else {
            return;
        };
        let post = v.post.clone();
        let meta = v.meta.clone();
        let error = v.error.clone();
        let accent = self.accent;
        let pantalla = ctx.content_rect();
        // Si ya se empezó a leer, se ofrece continuar por esa página
        // (sin pasarse del total conocido de la galería).
        let progreso = self
            .progreso_eh(post.id)
            .map(|p| match &meta {
                Some(m) if m.paginas > 0 => p.min(m.paginas - 1),
                _ => p,
            })
            .filter(|&n| n > 0);
        let mut cerrar = false;
        let mut abrir_en: Option<usize> = None;
        let mut abrir_inicio = false;
        let mut reintentar = false;
        let mut buscar: Option<String> = None;

        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            cerrar = true;
        }

        // Paleta local (la misma del lavado de cara móvil).
        let hoja_bg = Color32::from_rgb(24, 22, 33);
        let superficie = Color32::from_rgb(29, 27, 38);
        let superficie_2 = Color32::from_rgb(41, 38, 53);
        let linea = Color32::from_rgb(54, 50, 70);
        let texto = Color32::from_rgb(242, 240, 248);
        let apagado = Color32::from_rgb(162, 158, 178);

        // En Android se presenta como hoja inferior de borde a borde; en
        // escritorio sigue siendo una tarjeta centrada.
        #[cfg(target_os = "android")]
        let es_hoja = true;
        #[cfg(not(target_os = "android"))]
        let es_hoja = false;
        let ancho_total = if es_hoja {
            pantalla.width()
        } else {
            (pantalla.width() - 40.0).clamp(280.0, 390.0)
        };
        let margen_lat = if es_hoja { 18.0 } else { 16.0 };
        let ancho = (ancho_total - margen_lat * 2.0).max(220.0);
        // La hoja se dimensiona a mano (asa + scroll + pie) para que el
        // botón de abrir quede siempre dentro de la pantalla desde el
        // primer fotograma, sin esperar a que el área crezca al tocar.
        let margenes_v = if es_hoja { 28.0 } else { 32.0 };
        let cabecera_v = if es_hoja { 20.0 } else { 0.0 };
        let mut pie_v = 0.0f32;
        if error.is_some() {
            pie_v += 44.0 + 6.0;
        }
        if progreso.is_some() {
            pie_v += 48.0 + 4.0 + 44.0;
        } else {
            pie_v += 48.0;
        }
        let alto_scroll_deseado = if es_hoja {
            (pantalla.height() * 0.50).clamp(200.0, 460.0)
        } else {
            (pantalla.height() * 0.56).clamp(220.0, 520.0)
        };
        let alto_scroll_max =
            (pantalla.height() - 16.0 - margenes_v - cabecera_v - 8.0 - pie_v).max(140.0);
        let alto_scroll = alto_scroll_deseado.min(alto_scroll_max);
        let alto_hoja = margenes_v + cabecera_v + alto_scroll + 8.0 + pie_v;
        let tomando = meta.is_none() && error.is_none();

        let marco = if es_hoja {
            egui::Frame::new()
                .fill(hoja_bg)
                .corner_radius(egui::CornerRadius {
                    nw: 28,
                    ne: 28,
                    sw: 0,
                    se: 0,
                })
                .stroke(Stroke::new(1.0, linea))
                .inner_margin(egui::Margin {
                    left: 18,
                    right: 18,
                    top: 6,
                    bottom: 22,
                })
                .outer_margin(egui::Margin::ZERO)
        } else {
            egui::Frame::new()
                .fill(Color32::from_rgb(26, 25, 36))
                .corner_radius(26.0)
                .stroke(Stroke::new(1.0, linea))
                .inner_margin(egui::Margin::same(16))
        };

        let ancla = if es_hoja {
            (Align2::CENTER_BOTTOM, Vec2::ZERO)
        } else {
            (Align2::CENTER_CENTER, Vec2::new(0.0, -8.0))
        };
        // Modal de una sola capa: la cortina queda detrás de la hoja y
        // nunca la tapa ni se come los toques.
        let area_modal = egui::Modal::default_area(egui::Id::unique("fh_ehvista"))
            .anchor(ancla.0, ancla.1)
            .default_size(Vec2::new(ancho_total, alto_hoja));
        let modal = egui::Modal::new(egui::Id::unique("fh_ehvista"))
            .area(area_modal)
            .backdrop_color(Color32::from_black_alpha(165))
            .frame(marco)
            .show(ctx, |ui| {
                ui.set_width(ancho);
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);

                if es_hoja {
                    // Asa de la hoja.
                    let (r, _) = ui.allocate_exact_size(Vec2::new(ancho, 14.0), Sense::hover());
                    ui.painter().rect_filled(
                        Rect::from_center_size(r.center(), Vec2::new(42.0, 4.0)),
                        2.0,
                        Color32::from_rgb(76, 72, 94),
                    );
                    ui.add_space(6.0);
                }

                egui::ScrollArea::vertical()
                    .id_salt("fh_ehvista_scroll")
                    .max_height(alto_scroll)
                    .min_scrolled_height(alto_scroll)
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                        // Portada redondeada grande con la miniatura.
                        let alto_img = (ancho * 0.52).clamp(140.0, 210.0);
                        let (r, _) =
                            ui.allocate_exact_size(Vec2::new(ancho, alto_img), Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(r, 20.0, superficie);
                        if let Some(t) = self.thumbs.get(&(post.fuente, post.id))
                            && t.w > 0
                            && t.h > 0
                        {
                            let ratio = alto_img / ancho;
                            let rt = t.h as f32 / t.w as f32;
                            let uv = if (rt - ratio).abs() < 0.01 {
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))
                            } else if rt > ratio {
                                let frac = ratio / rt;
                                let m = (1.0 - frac) / 2.0;
                                Rect::from_min_max(Pos2::new(0.0, m), Pos2::new(1.0, 1.0 - m))
                            } else {
                                let frac = rt / ratio;
                                let m = (1.0 - frac) / 2.0;
                                Rect::from_min_max(Pos2::new(m, 0.0), Pos2::new(1.0 - m, 1.0))
                            };
                            egui::Image::new(&t.handle)
                                .corner_radius(20.0)
                                .uv(uv)
                                .fit_to_exact_size(r.size())
                                .paint_at(ui, r);
                        } else {
                            let spinner = Rect::from_center_size(r.center(), Vec2::splat(28.0));
                            if tomando {
                                ui.put(spinner, egui::Spinner::new().size(26.0).color(accent));
                            } else {
                                ui.painter().text(
                                    r.center(),
                                    Align2::CENTER_CENTER,
                                    "miniatura",
                                    FontId::proportional(13.0),
                                    apagado,
                                );
                            }
                        }
                        // Cerrar flotando sobre la esquina de la portada.
                        let xr = Rect::from_center_size(
                            Pos2::new(r.right() - 22.0, r.top() + 22.0),
                            Vec2::splat(38.0),
                        );
                        let bx = ui.interact(xr, egui::Id::unique("fh_ehvista_x"), Sense::click());
                        let px = ui.painter();
                        px.circle_filled(xr.center(), 19.0, Color32::from_black_alpha(150));
                        let stx = Stroke::new(1.8, texto);
                        px.line_segment(
                            [
                                xr.center() + Vec2::new(-5.0, -5.0),
                                xr.center() + Vec2::new(5.0, 5.0),
                            ],
                            stx,
                        );
                        px.line_segment(
                            [
                                xr.center() + Vec2::new(5.0, -5.0),
                                xr.center() + Vec2::new(-5.0, 5.0),
                            ],
                            stx,
                        );
                        if bx.clicked() {
                            cerrar = true;
                        }

                        // Título (mientras llegan los datos, el que ya tiene la tarjeta).
                        let titulo = meta
                            .as_ref()
                            .map(|m| m.titulo.clone())
                            .filter(|t| !t.is_empty())
                            .unwrap_or_else(|| {
                                if tomando {
                                    String::new()
                                } else if !post.titulo.is_empty()
                                    && post.titulo != "galería desde enlace"
                                {
                                    post.titulo.clone()
                                } else {
                                    post.tags.clone()
                                }
                            });
                        ui.add_space(6.0);
                        if !titulo.is_empty() {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(titulo).size(20.0).strong().color(texto),
                                )
                                .wrap(),
                            );
                        }

                        // Categoría e idioma como píldoras.
                        if let Some(m) = &meta
                            && (!m.categoria.is_empty() || !m.idioma.is_empty())
                        {
                            ui.add_space(2.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                                if !m.categoria.is_empty() {
                                    egui::Frame::new()
                                        .fill(Color32::from_rgba_unmultiplied(
                                            accent.r(),
                                            accent.g(),
                                            accent.b(),
                                            46,
                                        ))
                                        .corner_radius(999.0)
                                        .inner_margin(egui::Margin::symmetric(12, 5))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(&m.categoria)
                                                    .size(12.5)
                                                    .strong()
                                                    .color(accent),
                                            );
                                        });
                                }
                                if !m.idioma.is_empty() {
                                    egui::Frame::new()
                                        .fill(superficie_2)
                                        .corner_radius(999.0)
                                        .inner_margin(egui::Margin::symmetric(12, 5))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(&m.idioma).size(12.5).color(texto),
                                            );
                                        });
                                }
                            });
                        }

                        if tomando {
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.add(egui::Spinner::new().size(18.0).color(accent));
                                ui.label(
                                    RichText::new("Leyendo datos de la galería…")
                                        .size(13.0)
                                        .color(apagado),
                                );
                            });
                        }
                        if let Some(e) = &error {
                            ui.add_space(4.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("No pude leer los datos: {e}"))
                                        .size(12.5)
                                        .color(Color32::from_rgb(221, 150, 158)),
                                )
                                .wrap(),
                            );
                        }

                        if let Some(m) = &meta {
                            // Artistas: cada uno busca más obras suyas.
                            let artistas = m.artistas();
                            if !artistas.is_empty() {
                                ui.add_space(6.0);
                                ui.label(RichText::new("Artista").size(12.0).color(apagado));
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                                    for a in &artistas {
                                        let b = ui.add(
                                            egui::Button::new(
                                                RichText::new(format!("{a}  ›"))
                                                    .size(13.5)
                                                    .strong()
                                                    .color(accent),
                                            )
                                            .fill(Color32::from_rgba_unmultiplied(
                                                accent.r(),
                                                accent.g(),
                                                accent.b(),
                                                40,
                                            ))
                                            .stroke(Stroke::new(
                                                1.0,
                                                Color32::from_rgba_unmultiplied(
                                                    accent.r(),
                                                    accent.g(),
                                                    accent.b(),
                                                    140,
                                                ),
                                            ))
                                            .corner_radius(999.0),
                                        );
                                        if b.clicked() {
                                            buscar = Some(format!("artist:{a}"));
                                        }
                                    }
                                });
                            }
                            // Subidor: también buscable (E-Hentai lo admite).
                            if !m.subidor.is_empty() {
                                ui.add_space(2.0);
                                ui.label(RichText::new("Subido por").size(12.0).color(apagado));
                                ui.horizontal_wrapped(|ui| {
                                    let b = ui.add(
                                        egui::Button::new(
                                            RichText::new(format!("{}  ›", m.subidor))
                                                .size(13.0)
                                                .color(texto),
                                        )
                                        .fill(superficie_2)
                                        .stroke(Stroke::new(1.0, linea))
                                        .corner_radius(999.0),
                                    );
                                    if b.clicked() {
                                        buscar = Some(format!("uploader:{}", m.subidor));
                                    }
                                });
                            }

                            // Datos relacionados en una línea que se ajusta.
                            let mut datos: Vec<String> = Vec::new();
                            if m.paginas > 0 {
                                datos.push(format!("{} págs", m.paginas));
                            }
                            if let Some(r) = m.rating {
                                if m.votos > 0 {
                                    datos.push(format!("★ {r:.2} ({})", m.votos));
                                } else {
                                    datos.push(format!("★ {r:.2}"));
                                }
                            }
                            if !m.favoritos.is_empty() {
                                datos.push(format!("♥ {}", m.favoritos));
                            }
                            if !m.tamano.is_empty() {
                                datos.push(m.tamano.clone());
                            }
                            if !m.fecha.is_empty() {
                                datos.push(m.fecha.clone());
                            }
                            if !datos.is_empty() {
                                ui.add_space(6.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(datos.join("  ·  "))
                                            .size(12.5)
                                            .color(apagado),
                                    )
                                    .wrap(),
                                );
                            }

                            // Resto de tags, tocables para buscar (plegados por defecto).
                            let otros: Vec<&(String, String)> = m
                                .tags
                                .iter()
                                .filter(|(ns, t)| {
                                    !ns.eq_ignore_ascii_case("artist")
                                        && !ns.eq_ignore_ascii_case("language")
                                        && !t.is_empty()
                                })
                                .collect();
                            if !otros.is_empty() {
                                ui.add_space(10.0);
                                let abierta =
                                    self.eh_vista.as_ref().is_some_and(|v| v.tags_abiertas);
                                let texto_btn = if abierta {
                                    format!("Ocultar etiquetas ({})", otros.len())
                                } else {
                                    format!("Ver etiquetas ({})", otros.len())
                                };
                                let b = ui.add(
                                    egui::Button::new(
                                        RichText::new(texto_btn).size(13.0).color(texto),
                                    )
                                    .fill(superficie_2)
                                    .stroke(Stroke::new(1.0, linea))
                                    .corner_radius(12.0),
                                );
                                if b.clicked()
                                    && let Some(v) = &mut self.eh_vista
                                {
                                    v.tags_abiertas = !abierta;
                                }
                                if self.eh_vista.as_ref().is_some_and(|v| v.tags_abiertas) {
                                    ui.add_space(8.0);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                                        for (ns, t) in &otros {
                                            let texto_tag = if ns.is_empty() {
                                                (*t).clone()
                                            } else {
                                                format!("{ns}: {t}")
                                            };
                                            let b = ui.add(
                                                egui::Button::new(
                                                    RichText::new(texto_tag)
                                                        .size(12.0)
                                                        .color(Color32::from_rgb(224, 221, 236)),
                                                )
                                                .fill(superficie_2)
                                                .stroke(Stroke::new(1.0, linea))
                                                .corner_radius(999.0),
                                            );
                                            if b.clicked() {
                                                let q = if ns.is_empty() {
                                                    (*t).clone()
                                                } else {
                                                    format!("{ns}:{t}")
                                                };
                                                buscar = Some(q);
                                            }
                                        }
                                    });
                                }
                            }
                        }
                        ui.add_space(8.0);
                    });

                ui.add_space(8.0);
                let boton_p = |txt: String, primario: bool| -> egui::Button<'static> {
                    if primario {
                        egui::Button::new(
                            RichText::new(txt)
                                .size(16.0)
                                .strong()
                                .color(Color32::from_rgb(18, 15, 24)),
                        )
                        .fill(accent)
                        .stroke(Stroke::NONE)
                        .corner_radius(999.0)
                        .min_size(Vec2::new(0.0, 48.0))
                    } else {
                        egui::Button::new(RichText::new(txt).size(14.5).strong().color(texto))
                            .fill(superficie_2)
                            .stroke(Stroke::new(1.0, linea))
                            .corner_radius(999.0)
                            .min_size(Vec2::new(0.0, 44.0))
                    }
                };
                // Pie: reintentar (si falló) y abrir la galería.
                if error.is_some() {
                    if ui
                        .add_sized(
                            Vec2::new(ancho, 44.0),
                            boton_p("Reintentar datos".into(), false),
                        )
                        .clicked()
                    {
                        reintentar = true;
                    }
                    ui.add_space(6.0);
                }
                if let Some(pag) = progreso {
                    if ui
                        .add_sized(
                            Vec2::new(ancho, 48.0),
                            boton_p(format!("Continuar en página {}", pag + 1), true),
                        )
                        .clicked()
                    {
                        abrir_en = Some(pag);
                    }
                    ui.add_space(4.0);
                    if ui
                        .add_sized(
                            Vec2::new(ancho, 44.0),
                            boton_p("Desde el principio".into(), false),
                        )
                        .clicked()
                    {
                        abrir_inicio = true;
                    }
                } else if ui
                    .add_sized(
                        Vec2::new(ancho, 48.0),
                        boton_p("Abrir galería".into(), true),
                    )
                    .clicked()
                {
                    abrir_inicio = true;
                }
            });
        if modal.backdrop_response.clicked() {
            cerrar = true;
        }

        if let Some(q) = buscar {
            self.buscar_en_eh(q);
            return;
        }
        if reintentar {
            self.reintentar_eh_meta(&post);
        }
        if cerrar {
            self.eh_vista = None;
        }
        if let Some(pag) = abrir_en {
            self.abrir_eh_ahora(post, Some(pag));
        } else if abrir_inicio {
            self.abrir_eh_ahora(post, None);
        }
    }

    /// Pide la primera página de enlaces de una galería; cuando llegue,
    /// `Msg::EhGaleria` dispara la descarga de la imagen.
    fn eh_abrir(&mut self, p: &Post) {
        self.detener_video();
        self.menu_video = false;
        self.eh_urls.clear();
        self.eh_idx = 0;
        self.eh_salto = None;
        self.eh_destino = None;
        self.progreso_pag = None;
        self.eh_total = None;
        self.eh_mas = true;
        self.eh_bloque = 1;
        self.eh_pendiente = false;
        self.eh_cache.clear();
        self.eh_visible = None;
        self.eh_pidiendo.clear();
        self.eh_fallos.clear();
        self.eh_bloque_pidiendo = false;
        self.eh_clave = Some(p.id);
        self.tira_gen = self.tira_gen.wrapping_add(1);
        // El salto inicial lo decide quien abre (continuar leyendo o la
        // vista previa); aquí se parte limpio.
        self.tira_salto = None;
        self.tira_pin = None;
        self.eh_url = p.view.clone();
        self.full = None;
        self.full_bytes = None;
        self.full_loading = true;
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
        self.status = format!("abriendo galería #{}…", p.id);
        let _ = self.tx_view.send(ViewJob::EhGaleria {
            gen_id: self.gen_id,
            id: p.id,
            url: p.view.clone(),
            bloque: 0,
        });
    }

    /// Anota en qué página va la galería abierta (alimenta «seguir
    /// leyendo» y sobrevive a cerrar la app).
    fn guardar_progreso(&mut self) {
        let (Some(id), Some(idx)) = (self.eh_clave, self.view_idx) else {
            return;
        };
        if self.eh_urls.is_empty() {
            return;
        }
        if self.progreso_pag == Some(self.eh_idx) {
            return;
        }
        self.progreso_pag = Some(self.eh_idx);
        let Some(p) = self.active_list().get(idx).cloned() else {
            return;
        };
        let titulo: String = p
            .tags
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(90)
            .collect();
        let prog = data::Progreso {
            fuente: p.fuente,
            id,
            titulo,
            url: p.view.clone(),
            thumb: p.thumb.clone(),
            pagina: self.eh_idx,
            total: self.eh_total,
            ts: now_secs(),
        };
        self.store.registrar_lectura(&prog);
    }

    /// Descarga la página `eh_idx` de la galería (URL fresca cada vez).
    /// Si ya estaba precargada se pinta al instante, sin tocar la red.
    fn cargar_pagina_eh(&mut self) {
        if self.eh_clave.is_none() {
            return;
        }
        self.guardar_progreso();
        // La página que se deja atrás se queda en la caché: el ← la
        // volverá a mostrar sin tocar la red.
        if let (Some(prev), Some(tex), Some(bytes)) = (
            self.eh_visible.take(),
            self.full.take(),
            self.full_bytes.take(),
        ) && en_ventana_cache(prev, self.eh_idx)
        {
            self.eh_cache.insert(prev, EhCache { tex, bytes });
        }
        self.detener_video();
        self.menu_video = false;
        let texto = match self.eh_total {
            Some(t) => format!("página {}/{t}…", self.eh_idx + 1),
            None => format!("página {}…", self.eh_idx + 1),
        };
        if let Some(c) = self.eh_cache.remove(&self.eh_idx) {
            // Precargada por la ventana anterior: ni una petición.
            if std::env::var_os("FH_DEBUG").is_some() {
                eprintln!("[fh] página {} desde caché", self.eh_idx);
            }
            self.full = Some(c.tex);
            self.full_bytes = Some(c.bytes);
            self.eh_visible = Some(self.eh_idx);
            self.full_loading = false;
            if let Some(id) = self.eh_clave {
                self.eh_ultima.insert(id, self.eh_idx);
            }
            self.status = texto;
            self.eh_podar();
            self.eh_precargar();
            return;
        }
        let (Some(id), Some(url)) = (self.eh_clave, self.eh_urls.get(self.eh_idx).cloned()) else {
            return;
        };
        self.full = None;
        self.full_bytes = None;
        self.full_loading = true;
        self.status = texto;
        // Si esa página ya está en vuelo (precarga), no se vuelve a pedir:
        // la respuesta en camino la mostrará al llegar.
        if self.eh_pidiendo.insert(self.eh_idx) {
            let _ = self.tx_view.send(ViewJob::EhImagen {
                gen_id: self.gen_id,
                id,
                idx: self.eh_idx,
                url,
            });
        }
        self.eh_precargar();
    }

    /// Pide por adelantado las siguientes páginas y, si faltan URLs,
    /// el bloque `?p=N` que las traerá. Tope corto de peticiones en
    /// vuelo (incluida la visible): no se satura a E-Hentai ni a la
    /// cola del visor, y la cadena se sostiene sola al llegar cada una.
    fn eh_precargar(&mut self) {
        if self.tira_activa() {
            self.tira_precargar();
            return;
        }
        let Some(id) = self.eh_clave else { return };
        for idx in paginas_a_precargar(self.eh_idx, self.eh_urls.len()) {
            if self.eh_pidiendo.len() >= EH_EN_VUELO {
                break;
            }
            if self.eh_cache.contains_key(&idx)
                || self.eh_pidiendo.contains(&idx)
                || self.eh_fallos.contains(&idx)
            {
                continue;
            }
            let Some(url) = self.eh_urls.get(idx).cloned() else {
                continue;
            };
            self.eh_pidiendo.insert(idx);
            let _ = self.tx_view.send(ViewJob::EhImagen {
                gen_id: self.gen_id,
                id,
                idx,
                url,
            });
        }
        self.pedir_bloque_si_falta();
    }

    /// La tira vertical necesita la página visible y las siguientes de
    /// la ventana (no solo las de delante: la primera puede faltar al
    /// hacer scroll rápido).
    fn tira_precargar(&mut self) {
        let Some(id) = self.eh_clave else { return };
        let inicio = self.eh_idx;
        for idx in inicio..=inicio + EH_ADELANTE {
            if self.eh_pidiendo.len() >= EH_EN_VUELO {
                break;
            }
            if idx >= self.eh_urls.len()
                || self.eh_cache.contains_key(&idx)
                || self.eh_pidiendo.contains(&idx)
                || self.eh_fallos.contains(&idx)
            {
                continue;
            }
            let url = self.eh_urls[idx].clone();
            self.eh_pidiendo.insert(idx);
            let _ = self.tx_view.send(ViewJob::EhImagen {
                gen_id: self.gen_id,
                id,
                idx,
                url,
            });
        }
        self.pedir_bloque_si_falta();
    }

    /// La página siguiente no tiene URL todavía: se pide el bloque que
    /// viene con margen, para que el paso de un bloque a otro no se
    /// note (si se pidiera al llegar a la última, siempre habría parón).
    fn pedir_bloque_si_falta(&mut self) {
        let Some(id) = self.eh_clave else { return };
        if !self.eh_mas || self.eh_pendiente || self.eh_bloque_pidiendo || self.eh_urls.is_empty() {
            return;
        }
        if self.eh_idx + EH_ADELANTE + EH_MARGEN_BLOQUE < self.eh_urls.len() {
            return;
        }
        self.eh_bloque_pidiendo = true;
        if std::env::var_os("FH_DEBUG").is_some() {
            eprintln!("[fh] bloque {} pedido por precarga", self.eh_bloque);
        }
        let _ = self.tx_view.send(ViewJob::EhGaleria {
            gen_id: self.gen_id,
            id,
            url: self.eh_url.clone(),
            bloque: self.eh_bloque,
        });
    }

    /// La caché solo retiene la ventana de la página visible: sin esto
    /// crecería sin límite (texturas + bytes) al recorrer la galería.
    fn eh_podar(&mut self) {
        let idx = self.eh_idx;
        if self.tira_activa() {
            // La tira conserva un par de páginas por detrás (si se sube
            // con el dedo) y la ventana de delante.
            self.eh_cache
                .retain(|&i, _| i + 2 >= idx && i <= idx + EH_ADELANTE);
        } else {
            self.eh_cache.retain(|&i, _| en_ventana_cache(i, idx));
        }
    }

    /// Con «Tira» elegida y una galería abierta, el visor pinta las
    /// páginas seguidas en vertical en vez de una a una.
    fn tira_activa(&self) -> bool {
        self.eh_clave.is_some() && self.store.perfil.lectura == data::Lectura::Tira
    }

    /// Al entrar en la tira, la página que estaba en el visor pasa a la
    /// caché: así se pinta en su hueco sin volver a pedirla.
    fn tira_entrar(&mut self) {
        if let (Some(v), Some(tex), Some(bytes)) = (
            self.eh_visible.take(),
            self.full.take(),
            self.full_bytes.take(),
        ) {
            self.eh_cache.insert(v, EhCache { tex, bytes });
        }
    }

    // ---------- descarga completa de la galería ----------

    /// Botón ⤓: baja todas las páginas de la galería abierta; si ya
    /// estaba corriendo, la corta (vuelve a empezar donde estaba).
    fn eh_bajar_toggle(&mut self) {
        #[cfg(target_os = "android")]
        {
            // Cada tanda vuelve a mirar la Galería (por si cambió por fuera).
            self.guardadas_android = None;
        }
        if let Some(b) = self.eh_bajar.take() {
            if b.hechas > 0 {
                self.store.save_perfil();
            }
            if std::env::var_os("FH_DEBUG").is_some() {
                eprintln!("[fh] descarga detenida ({} páginas)", b.hechas);
            }
            self.status = format!(
                "descarga detenida: {} páginas {}",
                b.hechas,
                destino_descargas()
            );
            return;
        }
        let Some(p) = self
            .view_idx
            .and_then(|i| self.active_list().get(i).cloned())
        else {
            return;
        };
        if self.eh_clave.is_none() || self.eh_urls.is_empty() {
            self.status = "la galería aún no tiene páginas".into();
            return;
        }
        // Base estable por galería (`e-hentai_123`, sin tags): así la
        // reanudación encuentra lo mismo aunque cambie la búsqueda.
        let src = p.fuente.label().to_ascii_lowercase().replace('.', "");
        let base = format!("{src}_{}", p.id);
        self.eh_bajar = Some(EhBajar {
            base,
            idx: 0,
            hechas: 0,
            fallidas: 0,
        });
        self.status = match self.eh_total {
            Some(t) => format!("descargando la galería: {t} páginas…"),
            None => "descargando la galería…".into(),
        };
        self.eh_bajar_siguiente();
    }

    /// Pide la siguiente página de la descarga —o el bloque de URLs que
    /// falte— y vuelve a llamarse sola al llegar cada página.
    fn eh_bajar_siguiente(&mut self) {
        let Some(id) = self.eh_clave else {
            self.eh_bajar = None;
            return;
        };
        // Salta las que ya están guardadas (reanudación) y busca la
        // próxima que haya que bajar. En Android el «ya está» se consulta
        // a la Galería del teléfono (una sola vez por tanda).
        let mut idx = self.eh_bajar.as_ref().map(|b| b.idx).unwrap_or(0);
        let base_gal = self
            .eh_bajar
            .as_ref()
            .map(|b| b.base.clone())
            .unwrap_or_default();
        let mut pendiente: Option<(usize, String)> = None;
        while idx < self.eh_urls.len() {
            let base = format!("{base_gal}-p{:03}", idx + 1);
            idx += 1;
            if self.ya_en_galeria(&base) {
                if let Some(b) = self.eh_bajar.as_mut() {
                    b.hechas += 1;
                }
                if std::env::var_os("FH_DEBUG").is_some() {
                    eprintln!("[fh] ya guardada: {base}");
                }
                continue;
            }
            pendiente = Some((idx - 1, base));
            break;
        }
        if let Some(b) = self.eh_bajar.as_mut() {
            b.idx = idx;
        }
        let Some((idx, base)) = pendiente else {
            // No quedan URLs conocidas: ¿faltan bloques o se acabó?
            if !self.eh_mas {
                if let Some(b) = self.eh_bajar.take() {
                    self.store.save_perfil();
                    if std::env::var_os("FH_DEBUG").is_some() {
                        eprintln!(
                            "[fh] galería completa: {} páginas ({} fallidas)",
                            b.hechas, b.fallidas
                        );
                    }
                    self.status = if b.fallidas == 0 {
                        format!(
                            "galería guardada: {} páginas {}",
                            b.hechas,
                            destino_descargas()
                        )
                    } else {
                        format!(
                            "galería guardada: {} páginas ({} fallidas)",
                            b.hechas, b.fallidas
                        )
                    };
                }
                return;
            }
            // Pide el bloque; al llegar, `Msg::EhGaleria` vuelve a llamar
            // aquí (o corta la descarga si el bloque falla).
            if !self.eh_bloque_pidiendo {
                self.eh_bloque_pidiendo = true;
                let _ = self.tx_view.send(ViewJob::EhGaleria {
                    gen_id: self.gen_id,
                    id,
                    url: self.eh_url.clone(),
                    bloque: self.eh_bloque,
                });
            }
            return;
        };
        let url = self.eh_urls[idx].clone();
        let _ = self.tx_view.send(ViewJob::SaveEhPagina {
            gen_id: self.gen_id,
            id,
            pag: idx,
            url,
            base,
        });
    }

    /// Flecha derecha dentro de una galería: siguiente página; al acabar
    /// se queda en la última (no salta a otra galería).
    fn eh_pag_sig(&mut self) {
        if let Some(next) = pagina_vecina(self.eh_idx, self.eh_urls.len(), 1) {
            // Se puede avanzar aunque la página anterior siga cargando:
            // las peticiones en vuelo se guardan en caché al llegar.
            self.eh_idx = next;
            self.cargar_pagina_eh();
        } else if self.eh_mas {
            // Faltan páginas: se pide el bloque (si no viene ya) y se
            // espera; sin este «ya pedido» se saltaba a la tarjeta
            // siguiente con páginas aún por leer.
            if !self.eh_pendiente {
                self.eh_pendiente = true;
                self.full_loading = true;
                self.status = "cargando más páginas…".into();
            }
            if !self.eh_bloque_pidiendo
                && let Some(id) = self.eh_clave
            {
                self.eh_bloque_pidiendo = true;
                let _ = self.tx_view.send(ViewJob::EhGaleria {
                    gen_id: self.gen_id,
                    id,
                    url: self.eh_url.clone(),
                    bloque: self.eh_bloque,
                });
            }
        } else {
            // Fin de la galería: se queda en la última página. (En los
            // boorus, que son imágenes sueltas, sí se salta a la siguiente.)
            if let Some(id) = self.eh_clave {
                self.eh_ultima.insert(id, self.eh_idx);
            }
            self.eh_pendiente = false;
            self.status = "última página de la galería".into();
        }
    }

    /// Flecha izquierda dentro de una galería: página anterior; al llegar
    /// al principio se queda en la primera (no salta a otra galería).
    fn eh_pag_ant(&mut self) {
        if let Some(prev) = pagina_vecina(self.eh_idx, self.eh_urls.len(), -1) {
            // La página anterior casi siempre está en caché: cambiar de
            // página mientras carga otra ya no bloquea el gesto.
            self.eh_idx = prev;
            self.cargar_pagina_eh();
        } else {
            if let Some(id) = self.eh_clave {
                self.eh_ultima.insert(id, self.eh_idx);
            }
            self.status = "primera página de la galería".into();
        }
    }

    fn step(&mut self, delta: i32) {
        // En una galería de E-Hentai las flechas recorren PÁGINAS y se
        // quedan en la primera/última (no saltan a otra galería).
        if self.eh_clave.is_some() {
            if delta > 0 {
                self.eh_pag_sig();
            } else {
                self.eh_pag_ant();
            }
            return;
        }
        let n = self.active_len() as i32;
        if n == 0 {
            return;
        }
        let cur = self.view_idx.unwrap_or(0) as i32;
        let next = (cur + delta).rem_euclid(n) as usize;
        self.show_post(next);
    }

    /// Salta a una página concreta de la galería (barra de progreso del
    /// visor y de la tira). Si aún no se conocen las URLs de esa página,
    /// se pide el siguiente bloque y el salto queda en espera.
    fn ir_a_pagina(&mut self, pag: usize) {
        let total = self.eh_total.unwrap_or(self.eh_urls.len()).max(1);
        let mut pag = pag.min(total - 1);
        if pag >= self.eh_urls.len() {
            if !self.eh_mas {
                pag = self.eh_urls.len().saturating_sub(1);
            } else {
                self.eh_destino = Some(pag);
                self.status = format!("buscando la página {}…", pag + 1);
                self.eh_pedir_bloque();
                return;
            }
        }
        self.eh_idx = pag;
        if self.tira_activa() {
            self.tira_salto = Some(pag);
            self.tira_pin = None;
            if let Some(id) = self.eh_clave
                && !self.eh_cache.contains_key(&pag)
                && self.eh_pidiendo.insert(pag)
                && let Some(url) = self.eh_urls.get(pag).cloned()
            {
                let _ = self.tx_view.send(ViewJob::EhImagen {
                    gen_id: self.gen_id,
                    id,
                    idx: pag,
                    url,
                });
            }
            self.guardar_progreso();
            return;
        }
        self.cargar_pagina_eh();
    }

    /// Vuelve a pedir una página que había fallado (toque en el hueco de
    /// la tira o botón del visor).
    fn reintentar_pagina(&mut self, pag: usize) {
        self.eh_fallos.remove(&pag);
        let (Some(id), Some(url)) = (self.eh_clave, self.eh_urls.get(pag).cloned()) else {
            return;
        };
        if self.eh_pidiendo.insert(pag) {
            let _ = self.tx_view.send(ViewJob::EhImagen {
                gen_id: self.gen_id,
                id,
                idx: pag,
                url,
            });
        }
        if !self.tira_activa() && self.eh_idx == pag {
            self.full_loading = true;
            self.status = format!("página {}…", pag + 1);
        }
    }

    /// Pide el siguiente bloque de URLs de la galería abierta (si no hay
    /// ya uno en vuelo).
    fn eh_pedir_bloque(&mut self) {
        if self.eh_bloque_pidiendo || !self.eh_mas {
            return;
        }
        if let Some(id) = self.eh_clave {
            self.eh_bloque_pidiendo = true;
            let _ = self.tx_view.send(ViewJob::EhGaleria {
                gen_id: self.gen_id,
                id,
                url: self.eh_url.clone(),
                bloque: self.eh_bloque,
            });
        }
    }

    fn close_viewer(&mut self) {
        if std::env::var_os("FH_DEBUG").is_some() {
            eprintln!("[fh] visor cerrado");
        }
        // Última página leída, antes de soltar la galería.
        self.guardar_progreso();
        self.detener_video();
        self.menu_video = false;
        self.view_idx = None;
        self.suelto = None;
        self.eh_salto = None;
        self.eh_destino = None;
        self.progreso_pag = None;
        self.full = None;
        self.full_bytes = None;
        self.full_id = None;
        self.full_loading = false;
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
        self.eh_urls.clear();
        self.eh_url.clear();
        self.eh_clave = None;
        self.eh_pendiente = false;
        self.eh_cache.clear();
        self.eh_visible = None;
        self.eh_pidiendo.clear();
        self.eh_fallos.clear();
        self.eh_bloque_pidiendo = false;
        // Cerrar el visor corta la descarga completa (si se reabre la
        // galería, el ⤓ continúa donde estaba: lo hecho sigue en disco).
        self.eh_bajar = None;
        self.eh_total = None;
        self.eh_mas = false;
    }

    /// Pide a la ventana entrar o salir de pantalla completa y anota cuándo,
    /// para no re-sincronizar mientras el backend aún no confirma.
    fn pedir_fullscreen(&mut self, ui: &egui::Ui) {
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
        self.fs_cmd_t0 = Some(Instant::now());
    }

    // ---------- vídeo ----------

    /// Exporta una favorita con los ajustes del perfil (ratio + resolución).
    fn export_fav(&mut self, idx: usize) {
        let Some(p) = self.fav_posts.get(idx).cloned() else {
            return;
        };
        if p.is_video {
            self.status = "los vídeos no se exportan — solo imágenes".into();
            return;
        }
        let from = self
            .store
            .find_favorita(p.fuente, p.id)
            .and_then(|i| {
                let a = self.store.favoritas[i].archivo.clone();
                if a.is_empty() {
                    None
                } else {
                    Some(data::favoritas_dir().join(a).display().to_string())
                }
            })
            .unwrap_or_else(|| p.save_url().to_string());
        let base = self.file_base(&p);
        let job = ViewJob::Export {
            from,
            ratio: self.store.perfil.export_ratio,
            res: self.store.perfil.export_res,
            base,
        };
        if self.tx_view.send(job).is_ok() {
            self.status = format!(
                "exportando #{} ({} · {})…",
                p.id,
                self.store.perfil.export_ratio.label(),
                self.store.perfil.export_res.label(),
            );
        }
    }

    /// Exporta todas las favoritas de golpe (imágenes, sin vídeos).
    fn export_all_favs(&mut self) {
        let ratio = self.store.perfil.export_ratio;
        let res = self.store.perfil.export_res;
        let mut n = 0;
        for p in self.fav_posts.clone() {
            if p.is_video {
                continue;
            }
            let from = self
                .store
                .find_favorita(p.fuente, p.id)
                .and_then(|i| {
                    let a = self.store.favoritas[i].archivo.clone();
                    if a.is_empty() {
                        None
                    } else {
                        Some(data::favoritas_dir().join(a).display().to_string())
                    }
                })
                .unwrap_or_else(|| p.save_url().to_string());
            let base = self.file_base(&p);
            let job = ViewJob::Export {
                from,
                ratio,
                res,
                base,
            };
            if self.tx_view.send(job).is_ok() {
                n += 1;
            }
        }
        self.status = if n == 0 {
            "nada que exportar".into()
        } else {
            format!("exportando {n} favoritas a exportaciones/ …")
        };
    }

    // ---------- vídeo ----------

    /// Arranca la reproducción **dentro** de la app (sin ventanas externas).
    fn iniciar_video(&mut self, p: &Post) {
        let url = p.save_url().to_string();
        if url.is_empty() {
            self.status = "este vídeo no tiene archivo".into();
            return;
        }
        // El vídeo se reproduce DENTRO de la aplicación (sin ventanas).
        // Android usa MediaPlayer+SurfaceTexture; escritorio usa ffmpeg.
        self.status = format!("preparando vídeo #{}…", p.id);
        self.video = Some(crate::video::Reproductor::arrancar(
            p.id,
            self.agent.clone(),
            url,
            self.ctx.clone(),
        ));
    }

    /// Corta el vídeo interno (al cerrar el visor o cambiar de post).
    fn detener_video(&mut self) {
        if self.video.take().is_some() {
            self.status = "vídeo detenido".into();
        }
    }

    /// Abre el vídeo **fuera** de FemHeaven, a petición (menú «⋯»):
    /// el reproductor por defecto del sistema (xdg-open), con mpv o ffplay
    /// como respaldo. `prog` vacío = el predeterminado del sistema.
    fn abrir_fuera(&mut self, p: &Post, prog: &str) {
        let ruta = self
            .video
            .as_ref()
            .and_then(|v| v.local())
            .map(|r| r.display().to_string())
            .filter(|r| !r.is_empty())
            .unwrap_or_else(|| p.save_url().to_string());
        if ruta.is_empty() {
            self.status = "este vídeo no tiene archivo".into();
            return;
        }
        self.status = match crate::video::abrir_con(&ruta, prog) {
            Ok(quien) => format!("abriendo #{} con {quien}…", p.id),
            Err(e) => format!("no pude abrirlo fuera: {e:#}"),
        };
    }

    // ---------- guardado ----------

    /// ¿Está ya `base` en la Galería del teléfono? En Android se consulta
    /// una sola vez por tanda (la respuesta se cachea); en escritorio,
    /// directamente en `descargas/`.
    fn ya_en_galeria(&mut self, base: &str) -> bool {
        #[cfg(target_os = "android")]
        {
            if self.guardadas_android.is_none() {
                match crate::android::nombres_en_galeria() {
                    Ok(set) => self.guardadas_android = Some(set),
                    Err(e) => {
                        if std::env::var_os("FH_DEBUG").is_some() {
                            eprintln!("[fh] no pude mirar la Galería: {e:#}");
                        }
                        // Mejor duplicar que no dejar bajar nada.
                        self.guardadas_android = Some(HashSet::new());
                        return false;
                    }
                }
            }
            self.guardadas_android
                .as_ref()
                .is_some_and(|s| s.contains(base))
        }
        #[cfg(not(target_os = "android"))]
        {
            jobs::ya_guardada(base)
        }
    }

    fn file_base(&self, p: &Post) -> String {
        let src = p.fuente.label().to_ascii_lowercase().replace('.', "");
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
        let Some(p) = self.active_list().get(idx).cloned() else {
            return;
        };
        let mut base = self.file_base(&p);
        // En una galería cada página lleva su número en el nombre: son
        // archivos distintos (antes la página 5 pisaba el nombre de la
        // 1 y parecía que se guardaba siempre la primera).
        if p.fuente == Source::EHentai && self.eh_clave == Some(p.id) {
            base.push_str(&format!("-p{:03}", self.eh_idx + 1));
        }
        if p.save_url().is_empty() {
            self.status = format!("{}: sin archivo", p.id);
            return;
        }
        if self.full_id == Some((p.fuente, p.id))
            && let Some(bytes) = self.full_bytes.clone()
        {
            match jobs::write_picture(&bytes, &base) {
                Ok(g) => {
                    if !g.ya_existia {
                        self.store.perfil.stats.guardadas += 1;
                        self.store.save_perfil();
                    }
                    self.status = if g.ya_existia {
                        "Ya estaba en tu galería ✦".into()
                    } else {
                        "Guardado en tu galería ✦".into()
                    };
                    #[cfg(target_os = "android")]
                    {
                        self.movil.aviso_guardado_hasta = Some(std::time::Instant::now());
                    }
                }
                Err(e) => self.status = format!("No se pudo guardar: {e:#}"),
            }
            return;
        }
        // Vídeo ya descargado en caché: lo guardamos sin volver a bajarlo.
        if p.is_video
            && let Some(ruta) = self
                .video
                .as_ref()
                .filter(|v| v.id == p.id)
                .and_then(|v| v.local())
            && ruta.exists()
        {
            match std::fs::read(&ruta)
                .map_err(anyhow::Error::from)
                .and_then(|b| jobs::write_picture(&b, &base))
            {
                Ok(g) => {
                    if !g.ya_existia {
                        self.store.perfil.stats.guardadas += 1;
                        self.store.save_perfil();
                    }
                    self.status = if g.ya_existia {
                        "Este vídeo ya estaba en tu galería ✦".into()
                    } else {
                        "Vídeo guardado en tu galería ✦".into()
                    };
                    #[cfg(target_os = "android")]
                    {
                        self.movil.aviso_guardado_hasta = Some(std::time::Instant::now());
                    }
                }
                Err(e) => self.status = format!("No se pudo guardar: {e:#}"),
            }
            return;
        }
        // E-Hentai: la URL de imagen solo se resuelve pidiendo la página
        // `/s/` (y caduca), así que guardar pasa por el mismo camino.
        if p.fuente == Source::EHentai {
            let url = if self.eh_clave == Some(p.id) {
                self.eh_urls.get(self.eh_idx).cloned()
            } else {
                None
            };
            if let Some(u) = url {
                let job = ViewJob::SaveEh {
                    gen_id: self.gen_id,
                    url: u,
                    base,
                };
                if self.tx_view.send(job).is_ok() {
                    self.status = format!("guardando página {}…", self.eh_idx + 1);
                }
            } else {
                // Sin galería abierta: se guarda la ÚLTIMA página leída
                // de esa tarjeta (la portada si nunca se abrió). Se pide
                // el bloque que la contiene y, al llegar, se baja.
                let pag = self.eh_ultima.get(&p.id).copied().unwrap_or(0);
                self.eh_guardar = Some(EhGuardar {
                    id: p.id,
                    pag,
                    base,
                });
                let _ = self.tx_view.send(ViewJob::EhGaleria {
                    gen_id: self.gen_id,
                    id: p.id,
                    url: p.view.clone(),
                    bloque: pag / 20,
                });
                self.status = format!("preparando página {} para guardar…", pag + 1);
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
        ui.horizontal(|ui| {
            ui.add_space(6.0);

            if let Some(t) = &self.avatar {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
                ui.painter().image(
                    t.handle.id(),
                    rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            let nick = self.store.perfil.nickname.clone();
            if !nick.is_empty() {
                ui.label(RichText::new(nick).strong().color(self.accent));
            }
            ui.separator();

            let mut pending: Option<Tab> = None;
            for t in [Tab::Galeria, Tab::Feed, Tab::Favoritas, Tab::Perfil] {
                if ui.selectable_label(self.tab == t, t.label()).clicked() {
                    pending = Some(t);
                }
            }
            if let Some(t) = pending {
                self.set_tab(t);
            }

            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                // Pantalla completa: el contenido manda, sin barras.
                if ui
                    .button(RichText::new("⛶").strong())
                    .on_hover_text("pantalla completa (F11)")
                    .clicked()
                {
                    self.fullscreen = true;
                    self.pedir_fullscreen(ui);
                }
                // Plegar/mostrar el bloque de filtros (solo vive en Galería).
                if self.tab == Tab::Galeria {
                    let oculto = self.store.perfil.filtros_ocultos;
                    let texto = if oculto { "▸ filtros" } else { "▾ filtros" };
                    if ui.button(texto).clicked() {
                        self.store.perfil.filtros_ocultos = !oculto;
                        self.store.save_perfil();
                    }
                }
                let favs = self.store.favoritas.len();
                ui.label(
                    RichText::new(format!("♥ {favs}"))
                        .color(self.accent)
                        .strong(),
                );
            });
        });

        if self.tab != Tab::Galeria {
            if self.tab == Tab::Favoritas {
                self.fav_toolbar(ui);
            }
            return;
        }
        // Plegado: el bloque de filtros desaparece y la cuadrícula gana
        // toda esa altura (modo lectura de cómics, etc.).
        if self.store.perfil.filtros_ocultos {
            return;
        }
        let mut te_has_focus = false;
        ui.horizontal_wrapped(|ui| {
            ui.add_space(6.0);

            let src = egui::ComboBox::from_label("fuente:")
                .selected_text(self.store.perfil.fuente.label())
                .show_ui(ui, |ui| {
                    for s in Source::EN_COMBO {
                        ui.selectable_value(&mut self.store.perfil.fuente, s, s.label());
                    }
                });
            if src.response.changed() {
                self.store.save_perfil();
                self.user_search(0);
            }
            // Ayuda: qué trae cada fuente (modal, sin mucho texto).
            if ui
                .small_button("?")
                .on_hover_text("qué trae cada fuente")
                .clicked()
            {
                self.ayuda_fuente = true;
            }
            // Idioma de E-Hentai (tag `language:*`): solo tiene sentido
            // con esa fuente, así que el combo aparece solo con ella.
            if self.store.perfil.fuente == Source::EHentai {
                let actual = self.store.perfil.idioma.as_str();
                let texto = if actual.is_empty() {
                    "cualquiera"
                } else {
                    actual
                };
                let c = egui::ComboBox::from_label("idioma:")
                    .selected_text(texto)
                    .show_ui(ui, |ui| {
                        for (v, l) in [
                            ("", "cualquiera"),
                            ("spanish", "español"),
                            ("english", "english"),
                            ("translated", "translated"),
                            ("japanese", "japonés"),
                        ] {
                            ui.selectable_value(&mut self.store.perfil.idioma, v.to_string(), l);
                        }
                    });
                if c.response.changed() {
                    self.store.save_perfil();
                    self.user_search(0);
                }
            }

            let rat = egui::ComboBox::from_label("contenido:")
                .selected_text(self.store.perfil.contenido.label())
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut self.store.perfil.contenido,
                        Rating::Seguro,
                        Rating::Seguro.label(),
                    );
                    ui.selectable_value(
                        &mut self.store.perfil.contenido,
                        Rating::Todo,
                        Rating::Todo.label(),
                    );
                });
            if rat.response.changed() {
                self.store.save_perfil();
                self.user_search(0);
            }

            let ord = egui::ComboBox::from_label("orden:")
                .selected_text(self.store.perfil.orden.label())
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut self.store.perfil.orden,
                        Sort::Reciente,
                        Sort::Reciente.label(),
                    );
                    ui.selectable_value(
                        &mut self.store.perfil.orden,
                        Sort::Puntaje,
                        Sort::Puntaje.label(),
                    );
                });
            if ord.response.changed() {
                self.store.save_perfil();
                self.user_search(0);
            }

            // Campo de búsqueda alto y redondeado (estilo Pinterest).
            let bg = ui.visuals().extreme_bg_color;
            let te = egui::Frame::new()
                .fill(bg)
                .corner_radius(12.0)
                .stroke(Stroke::new(1.0, self.accent.gamma_multiply(0.55)))
                .inner_margin(egui::Margin::symmetric(14, 12))
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.tags)
                            .frame(egui::Frame::new())
                            .hint_text("buscar tags… · vacío = recientes")
                            .desired_width(360.0),
                    )
                })
                .inner;
            let enter = ui.input(|i| i.key_pressed(Key::Enter));
            if enter && (te.has_focus() || te.lost_focus()) {
                // Enter en el cuadro: busca lo escrito (y lo gasta para que
                // la cuadrícula no lo tome como «abrir la primera imagen»).
                self.enter_consumed = true;
                self.suggestions.clear();
                self.user_search(0);
            } else if te.has_focus() && te.changed() {
                let last = self
                    .tags
                    .split_whitespace()
                    .last()
                    .unwrap_or_default()
                    .to_string();
                if last.chars().count() >= 2 {
                    self.suggest_seq = self.suggest_seq.wrapping_add(1);
                    let _ = self.tx_search.send(SearchJob::Suggest {
                        seq: self.suggest_seq,
                        text: last,
                    });
                } else {
                    self.suggestions.clear();
                }
            }
            if !te.has_focus() && te.lost_focus() {
                self.suggestions.clear();
            }
            te_has_focus = te.has_focus();
            if ui.add(btn("Buscar")).clicked() {
                self.suggestions.clear();
                self.user_search(0);
            }

            // Historial en un popup.
            let hist: Vec<String> = self.store.historial.clone();
            let mut pick: Option<String> = None;
            ui.menu_button("⏱", |ui| {
                if hist.is_empty() {
                    ui.label("todavía sin búsquedas");
                }
                for h in &hist {
                    if ui.button(h).clicked() {
                        pick = Some(h.clone());
                        ui.close();
                    }
                }
            });
            if let Some(h) = pick {
                self.tags = h;
                self.user_search(0);
            }

            // Búsqueda avanzada (filtrado en cliente).
            ui.menu_button("⚙", |ui| {
                ui.label(RichText::new("búsqueda avanzada").strong());
                let ms = ui.add(
                    egui::Slider::new(&mut self.store.perfil.min_score, 0..=500)
                        .text("puntaje mínimo"),
                );
                if ms.changed() {
                    self.store.save_perfil();
                }
                let ov = ui.checkbox(&mut self.store.perfil.ocultar_videos, "ocultar vídeos");
                if ov.changed() {
                    self.store.save_perfil();
                }
                let ex = ui.add(
                    egui::TextEdit::singleline(&mut self.store.perfil.excluir)
                        .hint_text("excluir tags: trap milf …")
                        .desired_width(200.0),
                );
                if ex.changed() {
                    self.store.save_perfil();
                }
                ui.label(RichText::new("se aplica en tu equipo tras buscar").weak());
                if ui.button("buscar otra vez").clicked() {
                    ui.close();
                    self.user_search(0);
                }
            });

            if ui.button("<").clicked() && self.page > 0 {
                self.user_search(self.page - 1);
            }
            if ui.button(">").clicked()
                && (self.store.perfil.fuente != Source::EHentai || self.eh_hay_mas)
            {
                self.user_search(self.page + 1);
            }
            ui.label(format!("pág {}", self.page + 1));

            // Salto directo a una página concreta.
            ui.label("ir a:");
            let pj = ui.add(
                egui::TextEdit::singleline(&mut self.page_jump)
                    .hint_text("nº")
                    .desired_width(44.0)
                    .char_limit(4),
            );
            if pj.changed() {
                let digitos: String = self
                    .page_jump
                    .chars()
                    .filter(|c| c.is_ascii_digit())
                    .take(4)
                    .collect();
                if digitos != self.page_jump {
                    self.page_jump = digitos;
                }
            }
            let ir_click = ui.button("ir").clicked();
            if (enter && (pj.has_focus() || pj.lost_focus())) || ir_click {
                self.enter_consumed = true;
                self.ir_a_pagina_escrita();
            }

            if self.busy {
                ui.add(egui::Spinner::new());
            }
            if self.view_idx.is_some() && ui.button("cuadrícula").clicked() {
                self.close_viewer();
            }
        });

        // Autocompletado: sugerencias mientras escribes en el cuadro.
        if !self.suggestions.is_empty() && te_has_focus {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(6.0);
                ui.label(RichText::new("sugerencias:").weak());
                for (name, count) in self.suggestions.clone() {
                    if ui.button(format!("{name} ({count})")).clicked() {
                        let mut parts: Vec<String> =
                            self.tags.split_whitespace().map(String::from).collect();
                        if let Some(last) = parts.last_mut() {
                            *last = name.clone();
                        } else {
                            parts.push(name.clone());
                        }
                        self.tags = parts.join(" ");
                        self.suggestions.clear();
                        self.user_search(0);
                    }
                }
            });
        }

        // Chips de los tags activos: quítalos con la ×.
        let tokens: Vec<String> = self.tags.split_whitespace().map(String::from).collect();
        if !tokens.is_empty() {
            let mut remove: Option<usize> = None;
            ui.horizontal_wrapped(|ui| {
                ui.add_space(6.0);
                ui.label(RichText::new("tags:").weak());
                for (i, t) in tokens.iter().enumerate() {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(48, 32, 48))
                        .corner_radius(8.0)
                        .inner_margin(egui::Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(t).small().color(self.accent));
                                if ui.small_button("×").clicked() {
                                    remove = Some(i);
                                }
                            });
                        });
                }
            });
            if let Some(i) = remove {
                let mut parts = tokens;
                parts.remove(i);
                self.tags = parts.join(" ");
                self.user_search(0);
            }
        }
    }

    // ---------- barra de favoritas ----------

    /// Barra propia de la pestaña Favoritas: contador y pase de diapositivas.
    fn fav_toolbar(&mut self, ui: &mut egui::Ui) {
        let n = self.store.favoritas.len();
        ui.horizontal_wrapped(|ui| {
            ui.add_space(6.0);
            ui.label(RichText::new(format!("♥ {n}")).color(self.accent).strong());

            ui.separator();
            if self.slide_next.is_some() {
                if ui.button("⏹ parar pase").clicked() {
                    self.slide_next = None;
                }
            } else if n > 0 && ui.button("▶ pase de favoritas").clicked() {
                self.slide_next = Some(Instant::now());
            }
        });
    }

    // ---------- barra inferior ----------
    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            let status = self.status.clone();
            ui.label(RichText::new(status).color(self.accent).strong());
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let hint = if self.view_idx.is_some() {
                    let is_vid = self
                        .view_idx
                        .and_then(|i| self.active_list().get(i))
                        .map(|p| p.is_video)
                        .unwrap_or(false);
                    if is_vid {
                        "Espacio pausa · clic en la barra salta · ⋯ abrir fuera · ← → imagen · Esc vuelve"
                    } else if self.tira_activa() {
                        "rueda desplaza · ← → página · F favorita · S guardar · Esc vuelve"
                    } else {
                        "← → imagen · rueda zoom · F favorita · S guardar · Esc vuelve"
                    }
                } else if self.tab == Tab::Perfil {
                    "todo se guarda solo en ~/FemHeavenData"
                } else {
                    "flechas mover · Enter abrir · PgUp/PgDn páginas · F favorita · clic der guardar"
                };
                ui.label(RichText::new(hint).weak());
            });
        });
    }

    // ---------- cuadrícula ----------

    /// «Seguir leyendo» en el Feed de escritorio: mismas tarjetas que en
    /// Android (miniatura, título, progreso, × para quitar). Devuelve true
    /// si se abrió una galería.
    fn lecturas_ui(&mut self, ui: &mut egui::Ui) -> bool {
        if self.store.lecturas.is_empty() {
            return false;
        }
        self.ensure_lecturas_thumbs();
        let accent = self.accent;
        let lecturas: Vec<data::Progreso> = self.store.lecturas.iter().take(12).cloned().collect();
        let mut abrir: Option<data::Progreso> = None;
        let mut olvidar: Option<data::Progreso> = None;

        let dos_lineas = |t: &str| -> (String, String) {
            let mut l1 = String::new();
            let mut l2 = String::new();
            for c in t.chars() {
                if l1.chars().count() < 20 {
                    l1.push(c);
                } else if l2.chars().count() < 20 {
                    l2.push(c);
                } else {
                    break;
                }
            }
            (l1, l2)
        };

        ui.add_space(2.0);
        ui.label(
            RichText::new("⏵  seguir leyendo")
                .size(13.0)
                .strong()
                .color(Color32::from_rgb(196, 192, 212)),
        );
        ui.add_space(5.0);
        egui::ScrollArea::horizontal()
            .id_salt("fh_seguir")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for l in &lecturas {
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(132.0, 190.0), Sense::click());
                        let p = ui.painter().with_clip_rect(rect);
                        p.rect_filled(rect, 13.0, Color32::from_rgb(27, 26, 36));
                        let img = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 118.0));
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
                        p.rect_filled(
                            Rect::from_min_max(
                                Pos2::new(rect.left(), rect.top() + 98.0),
                                Pos2::new(rect.right(), rect.top() + 118.0),
                            ),
                            0.0,
                            Color32::from_black_alpha(110),
                        );
                        let (l1, l2) = dos_lineas(&l.titulo);
                        let color = Color32::from_rgb(232, 229, 242);
                        p.text(
                            Pos2::new(rect.left() + 8.0, rect.top() + 124.0),
                            Align2::LEFT_TOP,
                            &l1,
                            FontId::proportional(11.5),
                            color,
                        );
                        p.text(
                            Pos2::new(rect.left() + 8.0, rect.top() + 138.0),
                            Align2::LEFT_TOP,
                            &l2,
                            FontId::proportional(11.5),
                            color,
                        );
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
                        if resp.hovered() {
                            p.rect_stroke(rect, 13.0, Stroke::new(1.5, accent), StrokeKind::Inside);
                        }
                        let x = Rect::from_min_size(
                            Pos2::new(rect.right() - 30.0, rect.top() + 2.0),
                            Vec2::splat(28.0),
                        );
                        let bx =
                            ui.interact(x, egui::Id::unique(("fh_seguir_x", l.id)), Sense::click());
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
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(6.0);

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

    fn draw_grid(&mut self, ui: &mut egui::Ui) {
        if self.tab == Tab::Feed && self.lecturas_ui(ui) {
            return;
        }
        // Paginación con teclado (también con la cuadrícula vacía).
        let mut page_next = false;
        let mut page_prev = false;
        if !self.enter_consumed && !ui.ctx().egui_wants_keyboard_input() {
            if ui.input(|i| i.key_pressed(Key::PageDown)) {
                page_next = true;
            }
            if ui.input(|i| i.key_pressed(Key::PageUp)) {
                page_prev = true;
            }
        }
        let count = self.active_len();
        let objetivo = self.store.perfil.celda.clamp(110.0, 320.0);
        if count == 0 {
            let text = if self.tab == Tab::Feed {
                if self.busy {
                    "cargando tu feed…"
                } else {
                    "tu feed está vacío — añade categorías en Perfil, sección Tu feed"
                }
            } else if self.tab == Tab::Favoritas {
                "aún no tienes favoritas — pulsa F sobre cualquier imagen"
            } else if self.busy {
                "buscando…"
            } else {
                "sin nada que mostrar — prueba otros tags"
            };
            let rect = ui.available_rect_before_wrap();
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(24.0),
                Color32::from_rgb(178, 174, 192),
            );
            ui.allocate_rect(rect, Sense::hover());
            if page_next && (self.store.perfil.fuente != Source::EHentai || self.eh_hay_mas) {
                self.user_search(self.page + 1);
            } else if page_prev && self.page > 0 {
                self.user_search(self.page - 1);
            }
            return;
        }

        // Cuadrícula justificada: las columnas se estiran para que cada fila
        // llene el ancho de punta a punta (sin franjas negras al costado).
        let avail = ui.available_width();
        let cols = (((avail + GAP) / (objetivo + GAP)) as usize).max(1);
        let mut opened: Option<usize> = None;
        let mut saved: Option<usize> = None;
        let mut fav: Option<usize> = None;

        // Navegación con teclado (si no se está escribiendo en un campo).
        if !self.enter_consumed && !ui.ctx().egui_wants_keyboard_input() {
            let mut focus = self.focus;
            if ui.input(|i| i.key_pressed(Key::ArrowRight)) {
                focus = (focus + 1).min(count - 1);
            }
            if ui.input(|i| i.key_pressed(Key::ArrowLeft)) {
                focus = focus.saturating_sub(1);
            }
            if ui.input(|i| i.key_pressed(Key::ArrowDown)) {
                focus = (focus + cols).min(count - 1);
            }
            if ui.input(|i| i.key_pressed(Key::ArrowUp)) {
                focus = focus.saturating_sub(cols);
            }
            if focus != self.focus {
                self.focus = focus;
                self.focus_scroll = true;
            }
            if ui.input(|i| i.key_pressed(Key::Enter)) {
                opened = Some(self.focus);
            }
            if ui.input(|i| i.key_pressed(Key::F)) {
                fav = Some(self.focus);
            }
        }
        self.focus = self.focus.min(count - 1);

        let focus = self.focus;
        let scroll_now = self.focus_scroll;
        ui.spacing_mut().item_spacing = Vec2::new(GAP, GAP);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // El ancho útil es el del interior del scroll (sin barra).
                let inner = ui.available_width();
                let cell = ((inner - GAP * (cols - 1) as f32) / cols as f32).max(40.0);
                let rows = count.div_ceil(cols);
                for row in 0..rows {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(GAP, GAP);
                        let start = row * cols;
                        let end = (start + cols).min(count);
                        for idx in start..end {
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(cell, cell), Sense::click());
                            let p = &self.active_list()[idx];
                            let is_fav = self.store.find_favorita(p.fuente, p.id).is_some();
                            paint_cell(
                                ui,
                                rect,
                                &resp,
                                p,
                                &self.thumbs,
                                idx == focus,
                                is_fav,
                                self.accent,
                            );
                            if resp.clicked() {
                                opened.get_or_insert(idx);
                            }
                            if resp.secondary_clicked() {
                                saved.get_or_insert(idx);
                            }
                            if idx == focus && scroll_now {
                                resp.scroll_to_me(Some(Align::Center));
                            }
                            // Sin tooltip al pasar el mouse: tapaba otras
                            // imágenes. La info vive en el HUD del visor y en
                            // la barra de estado.
                        }
                    });
                }
            });
        self.focus_scroll = false;

        if let Some(i) = opened {
            if let Some(p) = self
                .active_list()
                .get(i)
                .filter(|p| p.fuente == Source::EHentai)
                .cloned()
            {
                // E-Hentai: primero la vista previa (miniatura y datos).
                self.abrir_vista_eh(&p);
            } else {
                self.show_post(i);
            }
        }
        if let Some(i) = saved {
            self.save_post(i);
        }
        if let Some(i) = fav {
            self.toggle_fav(i);
        }
        if page_next && (self.store.perfil.fuente != Source::EHentai || self.eh_hay_mas) {
            self.user_search(self.page + 1);
        } else if page_prev && self.page > 0 {
            self.user_search(self.page - 1);
        }
    }

    // ---------- visor ----------

    fn draw_viewer(&mut self, ui: &mut egui::Ui) {
        let Some(idx) = self.view_idx else {
            return;
        };
        if idx >= self.active_len() {
            self.close_viewer();
            return;
        }
        let p = self.active_list()[idx].clone();
        let n = self.active_len();

        // Vídeo interno: trae fotogramas, avanza el reloj y descarta restos
        // de otro clip que se haya quedado vivo.
        if !self.video.as_ref().is_some_and(|v| v.id == p.id) {
            self.video = None;
        }
        let ctx = self.ctx.clone();
        if let Some(v) = &mut self.video {
            v.pump(&ctx);
            v.tick();
        }

        let area = ui.available_rect_before_wrap();
        ui.painter()
            .rect_filled(area, 0.0, Color32::from_rgb(6, 6, 9));
        if self.tira_activa() {
            self.draw_viewer_tira(ui, area, &p, idx);
            return;
        }
        let resp = ui.allocate_rect(area, Sense::click_and_drag());

        // imagen (o fotograma del vídeo, que se pinta igual)
        if p.is_video
            && let Some(v) = &self.video
            && let Some(t) = &v.tex
        {
            let (w, h) = (v.w as f32, v.h as f32);
            if w > 0.0 && h > 0.0 {
                let fit = (area.width() / w).min(area.height() / h) * 0.90;
                let s = fit * self.zoom;
                let size = Vec2::new(w * s, h * s);
                let r = Rect::from_center_size(area.center() + self.pan, size);
                ui.painter().rect_filled(
                    r.translate(Vec2::new(4.0, 4.0)),
                    6.0,
                    Color32::from_black_alpha(110),
                );
                ui.painter().image(
                    t.id(),
                    r,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        } else if let Some(t) = &self.full {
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
            let sp =
                Rect::from_center_size(area.center() + Vec2::new(0.0, -24.0), Vec2::splat(24.0));
            ui.put(sp, egui::Spinner::new());
            let estado = self
                .video
                .as_ref()
                .map(|v| v.estado.clone())
                .filter(|e| !e.is_empty())
                .unwrap_or_else(|| "preparando el vídeo…".into());
            ui.painter().text(
                area.center() + Vec2::new(0.0, 20.0),
                Align2::CENTER_CENTER,
                estado,
                FontId::proportional(16.0),
                Color32::GRAY,
            );
            // Barra de progreso: sólo mientras se trae el archivo.
            if let Some((hechas, total)) = self.video.as_ref().and_then(|v| v.bajando)
                && total > 0
            {
                let frac = (hechas as f32 / total as f32).clamp(0.0, 1.0);
                let w = (area.width() - 60.0).min(360.0);
                let bar = Rect::from_center_size(
                    area.center() + Vec2::new(0.0, 48.0),
                    Vec2::new(w, 10.0),
                );
                ui.painter()
                    .rect_filled(bar, 5.0, Color32::from_white_alpha(45));
                if frac > 0.0 {
                    let f = Rect::from_min_size(bar.min, Vec2::new(w * frac, bar.height()));
                    ui.painter().rect_filled(f, 5.0, self.accent);
                }
                ui.painter().text(
                    bar.center() + Vec2::new(0.0, 12.0),
                    Align2::CENTER_TOP,
                    format!("{}%", (frac * 100.0).round() as u32),
                    FontId::proportional(13.0),
                    Color32::LIGHT_GRAY,
                );
            }
        } else if self.full_loading {
            let sp =
                Rect::from_center_size(area.center() + Vec2::new(0.0, -24.0), Vec2::splat(24.0));
            ui.put(sp, egui::Spinner::new());
            let txt = if self.eh_clave.is_some() {
                match self.eh_total {
                    Some(t) => format!("cargando página {}/{}…", self.eh_idx + 1, t),
                    None => format!("cargando página {}…", self.eh_idx + 1),
                }
            } else {
                "cargando imagen…".into()
            };
            ui.painter().text(
                area.center() + Vec2::new(0.0, 20.0),
                Align2::CENTER_CENTER,
                txt,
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

        // Controles del vídeo interno: barra con play/pausa, seek y mute.
        let mut toggle = false;
        let mut mute_click = false;
        let mut seek_to: Option<f32> = None;
        if p.is_video {
            let (dur, pos, playing, muted) = match &self.video {
                Some(v) => (v.dur, v.pos, v.playing, v.muted),
                None => (0.0, 0.0, false, false),
            };
            let ctl_h = 46.0;
            let ctl = Rect::from_min_size(
                Pos2::new(area.left(), area.bottom() - 24.0 - ctl_h),
                Vec2::new(area.width(), ctl_h),
            );
            ui.painter()
                .rect_filled(ctl, 0.0, Color32::from_black_alpha(200));

            // ▶ / ⏸
            let r = Rect::from_min_size(
                Pos2::new(ctl.left() + 10.0, ctl.top() + 7.0),
                Vec2::new(96.0, 32.0),
            );
            let icon = if playing { "⏸  pausa" } else { "▶  play" };
            let b = ui.put(
                r,
                egui::Button::new(RichText::new(icon).size(15.0))
                    .fill(Color32::from_black_alpha(120))
                    .stroke(Stroke::new(1.0, self.accent)),
            );
            toggle = b.clicked();

            // 🔇 / 🔊
            let r = Rect::from_min_size(
                Pos2::new(ctl.left() + 116.0, ctl.top() + 7.0),
                Vec2::new(44.0, 32.0),
            );
            let icon = if muted { "🔇" } else { "🔊" };
            let b = ui.put(
                r,
                egui::Button::new(RichText::new(icon).size(16.0))
                    .fill(Color32::from_black_alpha(120))
                    .stroke(Stroke::new(1.0, self.accent)),
            );
            mute_click = b.clicked();

            // Barra de posición (clicable para saltar).
            let bar = Rect::from_min_max(
                Pos2::new(ctl.left() + 172.0, ctl.center().y - 5.0),
                Pos2::new(ctl.right() - 118.0, ctl.center().y + 5.0),
            );
            ui.painter()
                .rect_filled(bar, 5.0, Color32::from_white_alpha(45));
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
                ui.painter().rect_filled(fill, 5.0, self.accent);
            }
            let b = ui.allocate_rect(bar, Sense::click());
            if b.clicked()
                && let Some(pt) = b.interact_pointer_pos()
                && dur > 0.0
            {
                let f = ((pt.x - bar.left()) / bar.width()).clamp(0.0, 1.0);
                seek_to = Some(f * dur);
            }

            // tiempos
            let t = format!(
                "{} / {}",
                mmss(pos),
                if dur > 0.0 { mmss(dur) } else { "--:--".into() }
            );
            ui.painter().text(
                Pos2::new(bar.right() + 12.0, ctl.center().y),
                Align2::LEFT_CENTER,
                t,
                FontId::proportional(15.0),
                Color32::WHITE,
            );

            // «⋯»: abrir fuera (solo vídeos).
            let r = Rect::from_min_size(
                Pos2::new(ctl.right() - 96.0, ctl.top() + 7.0),
                Vec2::new(86.0, 32.0),
            );
            let b = ui.put(
                r,
                egui::Button::new(RichText::new("⋯  fuera").size(15.0))
                    .fill(Color32::from_black_alpha(120))
                    .stroke(Stroke::new(1.0, self.accent)),
            );
            if b.clicked() {
                self.menu_video = !self.menu_video;
            }
        }

        // Exportar: solo desde favoritas (nunca fuera del perfil).
        let mut export_now = false;
        if self.tab == Tab::Favoritas {
            let r = Rect::from_min_size(
                Pos2::new(area.right() - 138.0, area.top() + 10.0),
                Vec2::new(128.0, 30.0),
            );
            let btn = ui.put(
                r,
                egui::Button::new(RichText::new("⤓ exportar").color(Color32::WHITE))
                    .fill(Color32::from_black_alpha(190))
                    .stroke(Stroke::new(1.5, self.accent)),
            );
            export_now = btn.clicked();
        }

        // Descarga completa de la galería (solo E-Hentai): progreso en
        // el propio botón; un clic corta y empezar de nuevo reanuda.
        let mut bajar_now = false;
        if self.eh_clave.is_some() {
            let x = if self.tab == Tab::Favoritas {
                area.right() - 276.0
            } else {
                area.right() - 138.0
            };
            let r = Rect::from_min_size(Pos2::new(x, area.top() + 10.0), Vec2::new(128.0, 30.0));
            let label = match (&self.eh_bajar, self.eh_total) {
                (Some(b), Some(t)) => format!("⤓ {}/{}", b.hechas, t),
                (Some(b), None) => format!("⤓ {}", b.hechas),
                (None, _) => "⤓ galería".into(),
            };
            let btn = ui.put(
                r,
                egui::Button::new(RichText::new(label).color(Color32::WHITE))
                    .fill(Color32::from_black_alpha(190))
                    .stroke(Stroke::new(1.5, self.accent)),
            );
            bajar_now = btn.clicked();
        }

        // teclado (nada si se está escribiendo en un campo)
        if !ui.ctx().egui_wants_keyboard_input() {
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
            if ui.input(|i| i.key_pressed(Key::F)) {
                self.toggle_fav(idx);
            }
            if ui.input(|i| i.key_pressed(Key::S)) {
                self.save_post(idx);
            }
            if ui.input(|i| i.key_pressed(Key::D)) && self.eh_clave.is_some() {
                self.eh_bajar_toggle();
            }
            if ui.input(|i| i.key_pressed(Key::Minus)) {
                self.zoom = (self.zoom * 0.8).clamp(0.1, 16.0);
            }
            if p.is_video && ui.input(|i| i.key_pressed(Key::Space)) {
                toggle = true;
            }
            // Atajos de reproducción (estilo reproductor).
            if p.is_video
                && let Some(v) = &mut self.video
            {
                if ui.input(|i| i.key_pressed(Key::J)) {
                    v.buscar((v.pos - 10.0).max(0.0));
                }
                if ui.input(|i| i.key_pressed(Key::L)) {
                    v.buscar(v.pos + 10.0);
                }
                if ui.input(|i| i.key_pressed(Key::K)) {
                    v.play_pause();
                }
                if ui.input(|i| i.key_pressed(Key::M)) {
                    v.set_muted(!v.muted);
                }
            }
            if ui.input(|i| i.key_pressed(Key::Equals) || i.key_pressed(Key::Plus)) {
                self.zoom = (self.zoom * 1.25).clamp(0.1, 16.0);
            }
            if ui.input(|i| i.key_pressed(Key::Num0) || i.key_pressed(Key::R)) {
                self.zoom = 1.0;
                self.pan = Vec2::ZERO;
            }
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
        if let Some(t) = seek_to
            && let Some(v) = &mut self.video
        {
            v.buscar(t);
        }
        if mute_click && let Some(v) = &mut self.video {
            v.set_muted(!v.muted);
        }
        if toggle && let Some(v) = &mut self.video {
            v.play_pause();
        }
        if export_now {
            self.export_fav(idx);
        }
        if bajar_now {
            self.eh_bajar_toggle();
        }

        // HUD inferior
        let is_fav = self.store.find_favorita(p.fuente, p.id).is_some();
        let bar_h = 24.0;
        let bar = Rect::from_min_size(
            Pos2::new(area.left(), area.bottom() - bar_h),
            Vec2::new(area.width(), bar_h),
        );
        ui.painter()
            .rect_filled(bar, 0.0, Color32::from_black_alpha(170));
        let heart = if is_fav { " ♥ favorita" } else { "" };
        let tags_short: String = p.tags.chars().take(52).collect();
        // En una galería de E-Hentai se lee la página, no la posición.
        let pagina = if self.eh_clave.is_some() {
            match self.eh_total {
                Some(t) => format!(" · pág {}/{t}", self.eh_idx + 1),
                None => format!(" · pág {}", self.eh_idx + 1),
            }
        } else {
            String::new()
        };
        let info = format!(
            " {i}/{n} · #{id}{pagina} · zoom {z:.0}%{heart} · {tags}",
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
        if is_fav {
            ui.painter().text(
                Pos2::new(bar.right() - 10.0, bar.center().y),
                Align2::RIGHT_CENTER,
                "F para quitar",
                FontId::proportional(12.0),
                self.accent,
            );
        }

        // Menú «⋯ fuera»: abrir el vídeo con otro reproductor (solo vídeos).
        if p.is_video && self.menu_video {
            let mut cerrar = false;
            let mut con: Option<&str> = None;
            let popup = egui::Area::new(egui::Id::unique("fh_menu_fuera"))
                .order(egui::Order::Foreground)
                .fixed_pos(Pos2::new(area.right() - 320.0, area.bottom() - 268.0))
                .show(ui.ctx(), |ui| {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(26, 24, 36))
                        .stroke(Stroke::new(1.5, self.accent))
                        .corner_radius(14.0)
                        .inner_margin(egui::Margin::symmetric(16, 14))
                        .show(ui, |ui| {
                            ui.set_min_width(288.0);
                            ui.label(
                                RichText::new("abrir fuera de FemHeaven")
                                    .size(16.0)
                                    .strong()
                                    .color(self.accent),
                            );
                            ui.add_space(8.0);
                            for (et, prog) in [
                                ("reproductor por defecto", ""),
                                ("mpv", "mpv"),
                                ("ffplay", "ffplay"),
                            ] {
                                let b = ui.add(
                                    egui::Button::new(RichText::new(et).size(15.0))
                                        .min_size(Vec2::new(256.0, 38.0)),
                                );
                                if b.clicked() {
                                    con = Some(prog);
                                    cerrar = true;
                                }
                            }
                        });
                });
            if !cerrar
                && ui.input(|i| i.pointer.any_pressed())
                && let Some(pt) = ui.input(|i| i.pointer.interact_pos())
                && !popup.response.rect.contains(pt)
            {
                cerrar = true;
            }
            if let Some(prog) = con {
                self.abrir_fuera(&p, prog);
            }
            if cerrar {
                self.menu_video = false;
            }
        }

        // Fotogramas en marcha: vuelve a pintar en cuanto llegue el siguiente.
        if self.video.as_ref().is_some_and(|v| v.playing) {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }
    }

    /// Visor «tira» de escritorio: las páginas de la galería una debajo de
    /// otra con scroll vertical continuo (igual que en el móvil).
    fn draw_viewer_tira(&mut self, ui: &mut egui::Ui, area: Rect, p: &Post, idx: usize) {
        self.tira_entrar();
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            self.close_viewer();
            return;
        }
        if self.eh_urls.is_empty() {
            let sp = Rect::from_center_size(area.center(), Vec2::splat(28.0));
            ui.put(sp, egui::Spinner::new());
            return;
        }
        let ancho = (area.width() - 32.0).clamp(120.0, 1100.0);
        let total = self.eh_urls.len();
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

        let mut salto_pag: Option<usize> = None;
        if let Some(pag) = self.tira_salto
            && pag < total
            && pag < self.eh_urls.len()
        {
            salto_pag = Some(pag);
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
            let izquierda = ui.max_rect().left();
            let base = ui.max_rect().top();
            let x0 = izquierda + ((ui.max_rect().width() - ancho) * 0.5).max(0.0);
            if let Some(pag) = salto_pag {
                let y: f32 = alturas[..pag].iter().map(|h| h + 4.0).sum();
                let rect =
                    Rect::from_min_size(Pos2::new(x0, base + y), Vec2::new(ancho, alturas[pag]));
                ui.scroll_to_rect(rect, Some(egui::Align::TOP));
            }
            let mut y = base;
            let mut primero: Option<usize> = None;
            for (i, h) in alturas.iter().enumerate() {
                let local = y - base;
                if local + h > viewport.min.y + 2.0 && local <= viewport.max.y + 8.0 {
                    if primero.is_none() {
                        primero = Some(i);
                    }
                    let rect = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(ancho, *h));
                    let resp = ui.interact(
                        rect,
                        egui::Id::unique(("fh_tira_pag", p.id, i)),
                        Sense::click(),
                    );
                    if resp.clicked() && self.eh_fallos.contains(&i) {
                        self.reintentar_pagina(i);
                    }
                    match cache.get(&i) {
                        Some((id, _, _)) => {
                            ui.painter().image(
                                *id,
                                rect,
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        }
                        None => {
                            ui.painter()
                                .rect_filled(rect, 6.0, Color32::from_rgb(17, 16, 23));
                            let fallo = self.eh_fallos.contains(&i);
                            let (txt, col) = if fallo {
                                (
                                    "no se pudo cargar — clic para reintentar",
                                    Color32::from_rgb(221, 150, 158),
                                )
                            } else {
                                ("cargando…", Color32::from_rgb(120, 118, 138))
                            };
                            ui.painter().text(
                                rect.center(),
                                Align2::CENTER_CENTER,
                                txt,
                                FontId::proportional(14.0),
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
            self.status = match self.eh_total {
                Some(t) => format!("página {}/{t}", self.eh_idx + 1),
                None => format!("página {}", self.eh_idx + 1),
            };
        }
        if let Some(id) = self.eh_clave {
            self.eh_ultima.insert(id, primero_visible);
        }
        self.eh_podar();
        self.eh_precargar();

        if !ui.ctx().egui_wants_keyboard_input() {
            if ui.input(|i| i.key_pressed(Key::ArrowRight)) && self.eh_idx + 1 < total {
                self.ir_a_pagina(self.eh_idx + 1);
            }
            if ui.input(|i| i.key_pressed(Key::ArrowLeft)) && self.eh_idx > 0 {
                self.ir_a_pagina(self.eh_idx - 1);
            }
            if ui.input(|i| i.key_pressed(Key::F)) {
                self.toggle_fav(idx);
            }
            if ui.input(|i| i.key_pressed(Key::S)) {
                self.save_post(idx);
            }
            if ui.input(|i| i.key_pressed(Key::D)) {
                self.eh_bajar_toggle();
            }
        }
        if self.full_loading || !self.eh_pidiendo.is_empty() {
            ui.ctx().request_repaint_after(Duration::from_millis(150));
        }
    }

    // ---------- splash ----------

    fn draw_splash(&mut self, ui: &mut egui::Ui) {
        let accent = self.accent;
        let bg = self.bg;
        let area = ui.available_rect_before_wrap();
        ui.painter().rect_filled(area, 0.0, bg);
        ui.allocate_rect(area, Sense::hover());

        let t = self.splash_t0.elapsed().as_secs_f32();
        let pulse = 0.62 + 0.38 * (t * 4.0).sin();
        let glow = Color32::from_rgb(
            ((accent.r() as f32 * pulse) as u8).max(30),
            ((accent.g() as f32 * pulse) as u8).max(20),
            ((accent.b() as f32 * pulse) as u8).max(30),
        );
        let c = area.center();
        // Logo vectorial: una flor de cinco pétalos con halo (sin emojis,
        // que en Android no hay fuente de color y se veían como cuadros).
        #[cfg(target_os = "android")]
        {
            let p = ui.painter();
            let logo = c + Vec2::new(0.0, -78.0);
            let alfa =
                |col: Color32, a: u8| Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), a);
            p.circle_filled(logo, 54.0, alfa(glow, 22));
            p.circle_filled(logo, 42.0, alfa(glow, 30));
            let petalo = |centro: Pos2, dir: Vec2, rx: f32, ry: f32, color: Color32| {
                let perp = Vec2::new(-dir.y, dir.x);
                let mut pts = Vec::with_capacity(28);
                for i in 0..28 {
                    let t = i as f32 / 28.0 * std::f32::consts::TAU;
                    pts.push(centro + dir * (ry * t.cos()) + perp * (rx * t.sin()));
                }
                p.add(egui::Shape::convex_polygon(
                    pts,
                    color,
                    Stroke::new(1.0, alfa(glow, 110)),
                ));
            };
            for i in 0..5 {
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / 5.0;
                let dir = Vec2::new(a.cos(), a.sin());
                petalo(
                    logo + dir * 20.0,
                    dir,
                    13.0,
                    21.0,
                    accent.gamma_multiply(0.82),
                );
            }
            for i in 0..5 {
                let a =
                    -std::f32::consts::FRAC_PI_2 + (i as f32 + 0.5) * std::f32::consts::TAU / 5.0;
                let dir = Vec2::new(a.cos(), a.sin());
                petalo(
                    logo + dir * 9.0,
                    dir,
                    8.0,
                    14.0,
                    Color32::from_rgba_unmultiplied(255, 250, 255, 232),
                );
            }
            p.circle_filled(logo, 7.0, accent);
            p.circle_filled(
                logo + Vec2::new(-2.2, -2.2),
                2.6,
                Color32::from_white_alpha(225),
            );
        }
        #[cfg(not(target_os = "android"))]
        ui.painter().text(
            c + Vec2::new(0.0, -66.0),
            Align2::CENTER_CENTER,
            "🌸",
            FontId::proportional(58.0),
            Color32::WHITE,
        );
        ui.painter().text(
            c + Vec2::new(0.0, -8.0),
            Align2::CENTER_CENTER,
            "FemHeaven",
            FontId::proportional(54.0),
            glow,
        );
        ui.painter().text(
            c + Vec2::new(0.0, 34.0),
            Align2::CENTER_CENTER,
            "tu galería de luz · femboys, arte y lo que te guste",
            FontId::proportional(15.0),
            Color32::from_rgb(170, 170, 185),
        );
        // Barra de carga con el rosa recorriéndola.
        let w = 260.0;
        let base = Rect::from_center_size(c + Vec2::new(0.0, 74.0), Vec2::new(w, 4.0));
        ui.painter()
            .rect_filled(base, 2.0, Color32::from_rgb(45, 40, 50));
        let prog = (t / 1.8).min(1.0);
        if prog > 0.01 {
            let fill = Rect::from_min_size(base.min, Vec2::new(w * prog, base.height()));
            ui.painter().rect_filled(fill, 2.0, glow);
        }
        if t > 0.9 && ((t * 2.0) as u32).is_multiple_of(2) {
            ui.painter().text(
                c + Vec2::new(0.0, 104.0),
                Align2::CENTER_CENTER,
                "pulsa para entrar",
                FontId::proportional(13.0),
                Color32::from_rgb(120, 120, 135),
            );
        }
    }

    // ---------- bienvenida (solo la primera vez) ----------

    fn draw_welcome(&mut self, ui: &mut egui::Ui) {
        let accent = self.accent;
        let bg = self.bg;
        let area = ui.available_rect_before_wrap();
        ui.painter().rect_filled(area, 0.0, bg);
        ui.allocate_rect(area, Sense::hover());

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                column(ui, 860.0, |ui| {
                    ui.add_space(40.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(if cfg!(target_os = "android") {
                                "Bienvenida a FemHeaven"
                            } else {
                                "🌸 Bienvenida a FemHeaven"
                            })
                            .size(44.0)
                            .strong()
                            .color(accent),
                        );
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("dime qué te gusta y lo pongo en tu tablero").size(20.0),
                        );
                        ui.add_space(22.0);
                        // Puntos de progreso: ●●○
                        ui.horizontal(|ui| {
                            for i in 0..3 {
                                let on = i <= self.ob_step;
                                ui.label(
                                    RichText::new(if on { "●" } else { "○" })
                                        .size(20.0)
                                        .color(if on { accent } else { Color32::DARK_GRAY }),
                                );
                            }
                        });
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(format!(
                                "paso {} de 3 · solo la primera vez",
                                self.ob_step + 1
                            ))
                            .size(16.0)
                            .weak(),
                        );
                    });
                    ui.add_space(30.0);

                    match self.ob_step {
                        0 => self.welcome_paso_contenido(ui),
                        1 => self.welcome_paso_colores(ui),
                        _ => self.welcome_paso_ajustes(ui),
                    }

                    // Navegación: botones con cuerpo.
                    ui.add_space(36.0);
                    ui.horizontal_centered(|ui| {
                        if self.ob_step > 0 {
                            let b = ui.add(
                                egui::Button::new(
                                    RichText::new(if cfg!(target_os = "android") {
                                        "Atrás"
                                    } else {
                                        "← atrás"
                                    })
                                    .size(18.0),
                                )
                                .min_size(Vec2::new(150.0, 48.0)),
                            );
                            if b.clicked() {
                                self.ob_step -= 1;
                            }
                        }
                        if self.ob_step < 2 {
                            let b = ui.add(
                                egui::Button::new(
                                    RichText::new(if cfg!(target_os = "android") {
                                        "Siguiente"
                                    } else {
                                        "siguiente →"
                                    })
                                    .size(18.0),
                                )
                                .min_size(Vec2::new(240.0, 48.0))
                                .fill(accent)
                                .stroke(Stroke::new(1.5, Color32::WHITE)),
                            );
                            if b.clicked() {
                                self.ob_step += 1;
                            }
                        } else {
                            let b = ui.add(
                                egui::Button::new(
                                    RichText::new(if cfg!(target_os = "android") {
                                        "Entrar a FemHeaven"
                                    } else {
                                        "entrar a FemHeaven 🌸"
                                    })
                                    .size(19.0),
                                )
                                .min_size(Vec2::new(320.0, 52.0))
                                .fill(accent)
                                .stroke(Stroke::new(2.0, Color32::WHITE)),
                            );
                            if b.clicked() {
                                self.finish_welcome();
                            }
                        }
                    });
                    ui.add_space(48.0);
                });
            });
    }

    fn welcome_paso_contenido(&mut self, ui: &mut egui::Ui) {
        let accent = self.accent;
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("¿qué te gusta ver?").size(30.0).strong());
            ui.add_space(8.0);
            ui.label(
                RichText::new(if cfg!(target_os = "android") {
                    "elige las categorías que te llamen la atención — lo elegido NO limita \
                     lo que puedes buscar; luego lo cambias en Perfil, Tu feed"
                } else {
                    "elige las categorías que te llamen la atención — lo elegido NO limita \
                     lo que puedes buscar; luego lo cambias en Perfil → Tu feed"
                })
                .size(16.0)
                .weak(),
            );
        });
        ui.add_space(22.0);

        // Tablero de tarjetas-categoría (estilo Pinterest).
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(14.0, 14.0);
            for (emoji, label, tag) in CATEGORIAS {
                let sel = self.ob_tags.iter().any(|t| t == tag);
                let size = Vec2::new(164.0, 96.0);
                let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                let fill = if sel {
                    accent.gamma_multiply(0.22)
                } else {
                    card_bg()
                };
                ui.painter().rect_filled(rect, 14.0, fill);
                ui.painter().rect_stroke(
                    rect,
                    14.0,
                    if sel {
                        Stroke::new(2.5, accent)
                    } else {
                        card_stroke(accent)
                    },
                    StrokeKind::Outside,
                );
                if cfg!(target_os = "android") {
                    // Sin fuente de emojis en Android: inicial de la categoría
                    // dentro de un círculo de acento.
                    let centro = rect.center() + Vec2::new(0.0, -14.0);
                    let alfa = if sel { 90 } else { 40 };
                    ui.painter().circle_filled(
                        centro,
                        19.0,
                        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), alfa),
                    );
                    let inicial = label
                        .chars()
                        .next()
                        .map(|c| c.to_uppercase().to_string())
                        .unwrap_or_default();
                    ui.painter().text(
                        centro,
                        Align2::CENTER_CENTER,
                        inicial,
                        FontId::proportional(22.0),
                        Color32::WHITE,
                    );
                } else {
                    ui.painter().text(
                        rect.center() + Vec2::new(0.0, -14.0),
                        Align2::CENTER_CENTER,
                        emoji,
                        FontId::proportional(30.0),
                        Color32::WHITE,
                    );
                }
                ui.painter().text(
                    rect.center() + Vec2::new(0.0, 24.0),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(17.0),
                    if sel {
                        accent
                    } else {
                        Color32::from_rgb(224, 220, 235)
                    },
                );
                if sel {
                    if cfg!(target_os = "android") {
                        let c = rect.right_top() + Vec2::new(-22.0, 22.0);
                        let st = Stroke::new(2.0, accent);
                        ui.painter()
                            .line_segment([c + Vec2::new(-5.0, 0.0), c + Vec2::new(-1.5, 3.5)], st);
                        ui.painter()
                            .line_segment([c + Vec2::new(-1.5, 3.5), c + Vec2::new(5.0, -4.0)], st);
                    } else {
                        ui.painter().text(
                            rect.right_top() + Vec2::new(-10.0, 6.0),
                            Align2::RIGHT_TOP,
                            "✓",
                            FontId::proportional(18.0),
                            accent,
                        );
                    }
                }
                let resp = resp.on_hover_text(format!("tag: {tag}"));
                if resp.clicked() {
                    if sel {
                        self.ob_tags.retain(|t| t != tag);
                    } else {
                        self.ob_tags.push(tag.to_string());
                    }
                }
            }
        });

        // Interruptor NSFW grande.
        ui.add_space(24.0);
        let mut nsfw = self.store.perfil.contenido == Rating::Todo;
        egui::Frame::new()
            .fill(card_bg())
            .corner_radius(14.0)
            .inner_margin(egui::Margin::symmetric(20, 16))
            .show(ui, |ui| {
                let r = ui.checkbox(
                    &mut nsfw,
                    RichText::new("ver contenido NSFW — la mayoría del contenido es para mayores")
                        .size(17.0),
                );
                if r.changed() {
                    self.store.perfil.contenido = if nsfw { Rating::Todo } else { Rating::Seguro };
                    self.store.save_perfil();
                }
            });
        if !self.ob_tags.is_empty() {
            ui.add_space(12.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(format!("{} categorías elegidas", self.ob_tags.len()))
                        .size(16.0)
                        .color(accent),
                );
            });
        }
    }

    fn welcome_paso_colores(&mut self, ui: &mut egui::Ui) {
        let accent = self.accent;
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("elige el color de la app")
                    .size(30.0)
                    .strong(),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(if cfg!(target_os = "android") {
                    "lo puedes cambiar luego en Perfil, Tema y ajustes"
                } else {
                    "lo puedes cambiar luego en Perfil → Tema y ajustes"
                })
                .size(16.0)
                .weak(),
            );
        });
        ui.add_space(26.0);

        // Círculos de color grandes.
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(16.0, 16.0);
            for (name, hex) in COLORES {
                let sel = self.store.perfil.acento.eq_ignore_ascii_case(hex);
                let col = parse_hex(hex);
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(112.0, 118.0), Sense::click());
                let c = rect.left_top() + Vec2::new(56.0, 46.0);
                ui.painter().circle_filled(c, 40.0, col);
                if sel {
                    ui.painter()
                        .circle_stroke(c, 44.0, Stroke::new(3.0, Color32::WHITE));
                    if cfg!(target_os = "android") {
                        let st = Stroke::new(4.0, Color32::WHITE);
                        ui.painter().line_segment(
                            [c + Vec2::new(-13.0, 0.0), c + Vec2::new(-4.0, 9.0)],
                            st,
                        );
                        ui.painter().line_segment(
                            [c + Vec2::new(-4.0, 9.0), c + Vec2::new(14.0, -10.0)],
                            st,
                        );
                    } else {
                        ui.painter().text(
                            c,
                            Align2::CENTER_CENTER,
                            "✓",
                            FontId::proportional(26.0),
                            Color32::WHITE,
                        );
                    }
                }
                ui.painter().text(
                    rect.left_top() + Vec2::new(56.0, 102.0),
                    Align2::CENTER_BOTTOM,
                    name,
                    FontId::proportional(16.0),
                    if sel {
                        accent
                    } else {
                        Color32::from_rgb(214, 210, 228)
                    },
                );
                if resp.clicked() {
                    self.store.perfil.acento = hex.to_string();
                    self.accent = col;
                    self.bg = bg_of(&self.store.perfil.fondo);
                    apply_theme(&self.ctx, self.accent, self.bg);
                    self.store.save_perfil();
                }
            }
        });

        ui.add_space(26.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("fondo de la app").size(22.0).strong());
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                for fondo in ["oscuro", "medianoche", "negro"] {
                    let sel = self.store.perfil.fondo == fondo;
                    let b = ui.add(
                        egui::Button::new(RichText::new(fondo).size(17.0))
                            .min_size(Vec2::new(150.0, 46.0))
                            .selected(sel),
                    );
                    if b.clicked() {
                        self.store.perfil.fondo = fondo.to_string();
                        self.bg = bg_of(fondo);
                        apply_theme(&self.ctx, self.accent, self.bg);
                        self.store.save_perfil();
                    }
                }
            });
        });
    }

    fn welcome_paso_ajustes(&mut self, ui: &mut egui::Ui) {
        let accent = self.accent;
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("tu rincón, tus reglas").size(30.0).strong());
        });
        ui.add_space(22.0);

        egui::Frame::new()
            .fill(card_bg())
            .corner_radius(16.0)
            .inner_margin(egui::Margin::symmetric(26, 24))
            .show(ui, |ui| {
                ui.set_width(520.0);
                ui.label(
                    RichText::new("¿cómo te llamas?")
                        .size(22.0)
                        .strong()
                        .color(accent),
                );
                ui.add_space(8.0);
                let te = ui.add(
                    egui::TextEdit::singleline(&mut self.store.perfil.nickname)
                        .hint_text("tu nickname…")
                        .desired_width(360.0),
                );
                if te.changed() {
                    self.store.save_perfil();
                }
                ui.add_space(18.0);

                ui.label(
                    RichText::new("fuente por defecto")
                        .size(22.0)
                        .strong()
                        .color(accent),
                );
                ui.add_space(8.0);
                let c = egui::ComboBox::from_id_salt("ob-src")
                    .width(300.0)
                    .selected_text(self.store.perfil.fuente.label())
                    .show_ui(ui, |ui| {
                        for s in Source::EN_COMBO {
                            ui.selectable_value(&mut self.store.perfil.fuente, s, s.label());
                        }
                    });
                if c.response.changed() {
                    self.store.save_perfil();
                }
                ui.add_space(18.0);

                ui.label(
                    RichText::new("¿algún artista que te encante?")
                        .size(22.0)
                        .strong()
                        .color(accent),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new("su arte entrará siempre en tu Feed")
                        .size(16.0)
                        .weak(),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if !self.store.perfil.artistas.iter().any(|a| a == "tokifuji")
                        && ui
                            .add(
                                egui::Button::new(RichText::new("＋ tokifuji").size(17.0))
                                    .min_size(Vec2::new(150.0, 46.0))
                                    .fill(accent)
                                    .stroke(Stroke::new(1.5, Color32::WHITE)),
                            )
                            .clicked()
                    {
                        self.store.perfil.artistas.push("tokifuji".into());
                        self.store.save_perfil();
                    }
                    if !self.ob_tags.is_empty() {
                        ui.label(
                            RichText::new(format!("categorías: {}", self.ob_tags.join(", ")))
                                .size(15.0)
                                .weak(),
                        );
                    }
                });
            });
    }

    fn finish_welcome(&mut self) {
        if !self.ob_tags.is_empty() {
            self.store.perfil.gustos = self.ob_tags.clone();
        }
        self.store.perfil.bienvenida_hecha = true;
        self.store.save_perfil();
        self.fase = Fase::Normal;
        #[cfg(target_os = "android")]
        {
            self.movil.sec = movil::Sec::Feed;
            self.tab = Tab::Feed;
            self.start_feed();
            self.status = "bienvenida — a gozar, cielo".into();
        }
        #[cfg(not(target_os = "android"))]
        {
            self.tab = Tab::Galeria;
            self.start_search(0);
            self.status = "bienvenida — a gozar, cielo 🌸".into();
        }
    }

    // ---------- perfil ----------

    fn draw_profile(&mut self, ui: &mut egui::Ui) {
        let accent = self.accent;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                column(ui, 900.0, |ui| {
                    ui.add_space(30.0);
                    self.profile_heroes(ui);
                    ui.add_space(20.0);

                    // --- Tu perfil ---
                    card_frame(accent).show(ui, |ui| {
                        self.bloque_titulo(ui, "Tu perfil");
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("nickname").size(16.0).weak());
                            let te = ui.add(
                                egui::TextEdit::singleline(&mut self.store.perfil.nickname)
                                    .hint_text("cómo te llamas…")
                                    .desired_width(320.0),
                            );
                            if te.changed() {
                                self.store.save_perfil();
                            }
                        });
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            if ui.add(btn("elegir foto…")).clicked() {
                                self.pick_avatar_file();
                            }
                            if ui.add(btn("pegar del portapapeles")).clicked() {
                                self.paste_avatar();
                            }
                            if !self.store.perfil.avatar.is_empty()
                                && ui.add(btn("quitar foto")).clicked()
                            {
                                self.store.clear_avatar();
                                self.avatar = None;
                                self.status = "foto quitada".into();
                            }
                        });
                    });
                    ui.add_space(16.0);

                    // --- Preferencias ---
                    card_frame(accent).show(ui, |ui| {
                        self.bloque_titulo(ui, "Preferencias");
                        ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("fuente:");
                    let c = egui::ComboBox::from_id_salt("pf-src")
                        .selected_text(self.store.perfil.fuente.label())
                        .show_ui(ui, |ui| {
                            for s in Source::EN_COMBO {
                                ui.selectable_value(&mut self.store.perfil.fuente, s, s.label());
                            }
                        });
                    if c.response.changed() {
                        self.store.save_perfil();
                    }

                    ui.label("contenido:");
                    let c = egui::ComboBox::from_id_salt("pf-rat")
                        .selected_text(self.store.perfil.contenido.label())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.store.perfil.contenido,
                                Rating::Seguro,
                                Rating::Seguro.label(),
                            );
                            ui.selectable_value(
                                &mut self.store.perfil.contenido,
                                Rating::Todo,
                                Rating::Todo.label(),
                            );
                        });
                    if c.response.changed() {
                        self.store.save_perfil();
                    }

                    ui.label("orden:");
                    let c = egui::ComboBox::from_id_salt("pf-ord")
                        .selected_text(self.store.perfil.orden.label())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.store.perfil.orden,
                                Sort::Reciente,
                                Sort::Reciente.label(),
                            );
                            ui.selectable_value(
                                &mut self.store.perfil.orden,
                                Sort::Puntaje,
                                Sort::Puntaje.label(),
                            );
                        });
                    if c.response.changed() {
                        self.store.save_perfil();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("tag de arranque:");
                    let te = ui.add(
                        egui::TextEdit::singleline(&mut self.store.perfil.tag_inicial)
                            .hint_text("vacío = recientes")
                            .desired_width(240.0),
                    );
                    if te.changed() {
                        self.store.save_perfil();
                    }
                });

                    });

                    // --- Tema y ajustes ---
                    card_frame(accent).show(ui, |ui| {
                        self.bloque_titulo(ui, "Tema y ajustes");
                        ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("modo del visor:");
                    let c = egui::ComboBox::from_id_salt("pf-lectura")
                        .selected_text(self.store.perfil.lectura.label())
                        .show_ui(ui, |ui| {
                            for l in data::Lectura::ALL {
                                ui.selectable_value(
                                    &mut self.store.perfil.lectura,
                                    l,
                                    l.label(),
                                );
                            }
                        });
                    if c.response.changed() {
                        self.store.save_perfil();
                    }
                    ui.label(
                        RichText::new("«Tira» muestra las páginas E-Hentai seguidas en vertical")
                            .weak(),
                    );
                });
                ui.add(
                    egui::Slider::new(&mut self.store.perfil.celda, 110.0..=320.0)
                        .text("tamaño de miniatura"),
                )
                .changed()
                .then(|| self.store.save_perfil());
                ui.horizontal_wrapped(|ui| {
                    ui.label("color:");
                    for (name, hex) in COLORES {
                        let sel = self.store.perfil.acento.eq_ignore_ascii_case(hex);
                        let col = parse_hex(hex);
                        let btn = ui.add(
                            egui::Button::new(RichText::new(name).color(Color32::WHITE))
                                .fill(col)
                                .min_size(Vec2::new(74.0, 30.0))
                                .selected(sel),
                        );
                        if btn.clicked() {
                            self.store.perfil.acento = hex.to_string();
                            self.accent = col;
                            apply_theme(&self.ctx, self.accent, self.bg);
                            self.store.save_perfil();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("fondo:");
                    for fondo in ["oscuro", "medianoche", "negro"] {
                        let sel = self.store.perfil.fondo == fondo;
                        if ui.selectable_label(sel, fondo).clicked() {
                            self.store.perfil.fondo = fondo.to_string();
                            self.bg = bg_of(fondo);
                            apply_theme(&self.ctx, self.accent, self.bg);
                            self.store.save_perfil();
                        }
                    }
                    if ui.button("repetir la bienvenida").clicked() {
                        self.ob_step = 0;
                        self.ob_tags = self.store.perfil.gustos.clone();
                        self.fase = Fase::Bienvenida;
                    }
                });

                    });

                    // --- Tu feed ---
                    card_frame(accent).show(ui, |ui| {
                        self.bloque_titulo(ui, "Tu feed");
                        ui.label(
                            RichText::new(
                                "mezcla lo que te gusta para la pestaña Feed — nada de esto \
                                 limita lo que puedes buscar en Galería",
                            )
                            .size(16.0)
                            .weak(),
                        );
                        ui.add_space(12.0);
                ui.label(RichText::new("categorías").strong());
                let mut remove: Option<usize> = None;
                ui.horizontal_wrapped(|ui| {
                    for (i, g) in self.store.perfil.gustos.iter().enumerate() {
                        egui::Frame::new()
                            .fill(Color32::from_rgb(48, 32, 48))
                            .corner_radius(8.0)
                            .inner_margin(egui::Margin::symmetric(6, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(g).small().color(self.accent));
                                    if ui.small_button("×").clicked() {
                                        remove = Some(i);
                                    }
                                });
                            });
                    }
                });
                if let Some(i) = remove {
                    self.store.perfil.gustos.remove(i);
                    self.feed_edited();
                }
                ui.horizontal(|ui| {
                    let te = ui.add(
                        egui::TextEdit::singleline(&mut self.nuevo_gusto)
                            .hint_text("hentai, futanari, yaoi…")
                            .desired_width(200.0),
                    );
                    let enter = te.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if (ui.button("añadir categoría").clicked() || enter)
                        && !self.nuevo_gusto.trim().is_empty()
                    {
                        let g = self.nuevo_gusto.trim().to_lowercase();
                        if !self.store.perfil.gustos.contains(&g) {
                            self.store.perfil.gustos.push(g);
                        }
                        self.nuevo_gusto.clear();
                        self.feed_edited();
                    }
                });

                ui.add_space(6.0);
                ui.label(RichText::new("artistas que te encantan").strong());
                let mut remove_art: Option<usize> = None;
                ui.horizontal_wrapped(|ui| {
                    for (i, a) in self.store.perfil.artistas.iter().enumerate() {
                        egui::Frame::new()
                            .fill(Color32::from_rgb(48, 32, 48))
                            .corner_radius(8.0)
                            .inner_margin(egui::Margin::symmetric(6, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(a).small().color(self.accent));
                                    if ui.small_button("×").clicked() {
                                        remove_art = Some(i);
                                    }
                                });
                            });
                    }
                });
                if let Some(i) = remove_art {
                    self.store.perfil.artistas.remove(i);
                    self.feed_edited();
                }
                ui.horizontal(|ui| {
                    let te = ui.add(
                        egui::TextEdit::singleline(&mut self.nuevo_artista)
                            .hint_text("ej. tokifuji")
                            .desired_width(200.0),
                    );
                    let enter = te.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if (ui.button("añadir artista").clicked() || enter)
                        && !self.nuevo_artista.trim().is_empty()
                    {
                        let a = self.nuevo_artista.trim().to_lowercase();
                        if !self.store.perfil.artistas.contains(&a) {
                            self.store.perfil.artistas.push(a);
                        }
                        self.nuevo_artista.clear();
                        self.feed_edited();
                    }
                    if !self.store.perfil.artistas.iter().any(|a| a == "tokifuji")
                        && ui.small_button("＋ tokifuji").clicked()
                    {
                        self.store.perfil.artistas.push("tokifuji".into());
                        self.feed_edited();
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("recargar feed").clicked() && self.tab == Tab::Feed {
                        self.start_feed();
                    }
                    if self.tab == Tab::Feed && ui.button("ver feed").clicked() {
                        self.start_feed();
                    }
                });

                    });

                    // --- Favoritas ---
                    card_frame(accent).show(ui, |ui| {
                        self.bloque_titulo(ui, "Favoritas");
                        ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let n = self.store.favoritas.len();
                    let s = if n == 1 { "" } else { "s" };
                    ui.label(format!("llevas {n} imagen{s} guardada{s}"));
                    if ui.button("ver favoritas ♥").clicked() {
                        self.set_tab(Tab::Favoritas);
                    }
                    if n > 0 && ui.button("abrir carpeta").clicked() {
                        let _ = std::process::Command::new("xdg-open")
                            .arg(data::favoritas_dir())
                            .spawn();
                    }
                });
                    });

                    // --- Exportar (solo aquí, dentro del perfil) ---
                    card_frame(accent).show(ui, |ui| {
                        self.bloque_titulo(ui, "Exportar");
                        ui.label(
                            RichText::new(
                                "opcional: cambia el formato y la resolución al exportar — \
                                 por defecto se guarda tal cual",
                            )
                            .size(16.0)
                            .weak(),
                        );
                        ui.add_space(12.0);
                let nf = self.store.favoritas.len();
                ui.horizontal_wrapped(|ui| {
                    ui.label("formato:");
                    let c = egui::ComboBox::from_id_salt("exp-ratio")
                        .selected_text(self.store.perfil.export_ratio.label())
                        .show_ui(ui, |ui| {
                            for r in data::Ratio::ALL {
                                ui.selectable_value(
                                    &mut self.store.perfil.export_ratio,
                                    r,
                                    r.label(),
                                );
                            }
                        });
                    if c.response.changed() {
                        self.store.save_perfil();
                    }

                    ui.label("resolución:");
                    let c = egui::ComboBox::from_id_salt("exp-res")
                        .selected_text(self.store.perfil.export_res.label())
                        .show_ui(ui, |ui| {
                            for r in data::Resolucion::ALL {
                                ui.selectable_value(
                                    &mut self.store.perfil.export_res,
                                    r,
                                    r.label(),
                                );
                            }
                        });
                    if c.response.changed() {
                        self.store.save_perfil();
                    }
                });
                ui.horizontal(|ui| {
                    if nf > 0 && ui.button("exportar todas").clicked() {
                        self.export_all_favs();
                    }
                    if ui.button("abrir exportaciones").clicked() {
                        let _ = std::process::Command::new("xdg-open")
                            .arg(data::export_dir())
                            .spawn();
                    }
                });

                    });

                    // --- Historial ---
                    card_frame(accent).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            self.bloque_titulo(ui, "Historial de búsquedas");
                            if !self.store.historial.is_empty()
                                && ui.add(btn("borrar")).clicked()
                            {
                                self.store.clear_historial();
                            }
                        });
                        ui.add_space(10.0);
                let hist = self.store.historial.clone();
                if hist.is_empty() {
                    ui.label(RichText::new("todavía nada — busca algo y quedará aquí").weak());
                } else {
                    let mut pick: Option<String> = None;
                    ui.horizontal_wrapped(|ui| {
                        for h in &hist {
                            if ui.button(h).clicked() {
                                pick = Some(h.clone());
                            }
                        }
                    });
                    if let Some(h) = pick {
                        self.tags = h;
                        self.set_tab(Tab::Galeria);
                        self.user_search(0);
                    }
                }

                    });

                    // --- Datos ---
                    card_frame(accent).show(ui, |ui| {
                        self.bloque_titulo(ui, "Datos");
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(format!("{}", self.store.dir.display()))
                                .size(16.0)
                                .weak()
                                .monospace(),
                        );
                        ui.label(
                            RichText::new(
                                "perfil.json · favoritas.json · historial.json · colecciones.json · \
                                 descargas/ · favoritas/ · exportaciones/",
                            )
                            .size(15.0)
                            .weak(),
                        );
                    });
                    ui.add_space(48.0);
                });
            });
    }

    // ---------- perfil: piezas ----------

    /// Cabecera del perfil: avatar centrado, nombre grande y estadísticas en píldoras.
    fn profile_heroes(&mut self, ui: &mut egui::Ui) {
        let accent = self.accent;
        let st = self.store.perfil.stats.clone();
        let favs = self.store.favoritas.len();
        let dias = if st.desde > 0 {
            let ahora = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            ((ahora - st.desde) / 86_400).max(0)
        } else {
            0
        };

        ui.vertical_centered(|ui| {
            // Avatar grande, centrado.
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(120.0), Sense::hover());
            ui.painter().rect_filled(rect, 26.0, card_bg());
            ui.painter()
                .rect_stroke(rect, 26.0, Stroke::new(3.0, accent), StrokeKind::Outside);
            if let Some(t) = &self.avatar {
                let inner = rect.shrink(5.0);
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
                    FontId::proportional(58.0),
                    Color32::from_rgb(140, 140, 165),
                );
            }

            ui.add_space(18.0);
            let nick = self.store.perfil.nickname.trim().to_string();
            let nick = if nick.is_empty() {
                "Tu rincón".to_string()
            } else {
                nick
            };
            ui.label(RichText::new(nick).size(42.0).strong().color(accent));
            ui.add_space(6.0);
            ui.label(
                RichText::new("tu rincón de luz en FemHeaven")
                    .size(18.0)
                    .weak(),
            );
            ui.add_space(22.0);

            // Estadísticas en píldoras.
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                pill(ui, "vistas", st.vistas.to_string(), accent);
                pill(ui, "búsquedas", st.busquedas.to_string(), accent);
                pill(ui, "guardadas", st.guardadas.to_string(), accent);
                pill(ui, "exportadas", st.exportadas.to_string(), accent);
                pill(ui, "favoritas", favs.to_string(), accent);
            });
            ui.add_space(10.0);
            ui.label(
                RichText::new(format!("FemHeaven contigo desde hace {dias} días"))
                    .size(15.0)
                    .weak(),
            );
        });
    }

    /// Título grande de cada bloque del perfil.
    fn bloque_titulo(&self, ui: &mut egui::Ui, titulo: &str) {
        ui.label(RichText::new(titulo).size(23.0).strong().color(self.accent));
    }
}

#[allow(clippy::too_many_arguments)] // los parámetros de la celda se leen de un vistazo
fn paint_cell(
    ui: &egui::Ui,
    rect: Rect,
    resp: &Response,
    p: &Post,
    thumbs: &HashMap<(Source, u64), Tex>,
    focused: bool,
    is_fav: bool,
    accent: Color32,
) {
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 6.0, Color32::from_rgb(20, 20, 26));
    match thumbs.get(&(p.fuente, p.id)) {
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
            // Esqueleto: un latido suave mientras llega la miniatura.
            let t = ui.ctx().input(|i| i.time) as f32;
            let pulso = 0.5 + 0.5 * (t * 2.2).sin();
            let capa = Color32::from_rgb(33, 31, 44).gamma_multiply(0.35 + 0.5 * pulso);
            painter.rect_filled(rect.shrink(1.0), 6.0, capa);
            if p.is_video {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "[ video ]",
                    FontId::proportional(13.0),
                    Color32::from_rgb(120, 118, 138),
                );
            }
            ui.ctx().request_repaint_after(Duration::from_millis(120));
        }
    }
    if is_fav {
        painter.text(
            Pos2::new(rect.right() - 8.0, rect.top() + 6.0),
            Align2::RIGHT_TOP,
            "♥",
            FontId::proportional(15.0),
            accent,
        );
    }
    // barra inferior con id y puntaje
    let bh = 15.0;
    let b = Rect::from_min_size(
        Pos2::new(rect.left(), rect.bottom() - bh),
        Vec2::new(rect.width(), bh),
    );
    painter.rect_filled(b, 0.0, Color32::from_black_alpha(150));
    // E-Hentai no da votos en el listado: la tarjeta es una galería.
    let pie = if p.fuente == Source::EHentai {
        format!("#{}  galería", p.id)
    } else {
        format!("#{}  {} pts", p.id, p.score)
    };
    painter.text(
        Pos2::new(b.left() + 5.0, b.center().y),
        Align2::LEFT_CENTER,
        pie,
        FontId::proportional(10.5),
        Color32::from_rgb(215, 215, 225),
    );
    if focused {
        ui.painter()
            .rect_stroke(rect, 6.0, Stroke::new(2.5, accent), StrokeKind::Outside);
    } else if !cfg!(target_os = "android") && resp.hovered() {
        // El ratón sí marca la tarjeta; en el móvil «hover» es el dedo
        // apoyado al deslizar y dibujaba un marco blanco a parpadeos.
        ui.painter().rect_stroke(
            rect,
            6.0,
            Stroke::new(2.0, Color32::WHITE),
            StrokeKind::Outside,
        );
    }
}

impl eframe::App for FemApp {
    #[allow(unreachable_code)]
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // En Android manda la interfaz táctil; el escritorio sigue igual.
        #[cfg(target_os = "android")]
        {
            self.ui_movil(ui);
            return;
        }
        self.enter_consumed = false;
        self.drain();

        // Traza de foco (FH_DEBUG): sin foco no llega ni una tecla.
        if std::env::var_os("FH_DEBUG").is_some() {
            let foco = ui.input(|i| i.focused);
            if Some(foco) != self.foco_antes {
                eprintln!("[fh] foco de ventana: {foco}");
                self.foco_antes = Some(foco);
            }
        }

        // Pantallas de arranque: splash y bienvenida única.
        match self.fase {
            Fase::Splash => {
                ui.ctx().request_repaint_after(Duration::from_millis(33));
                self.draw_splash(ui);
                let skip = ui.input(|i| {
                    i.pointer.any_click() || i.key_pressed(Key::Enter) || i.key_pressed(Key::Space)
                });
                if skip || self.splash_t0.elapsed() >= Duration::from_millis(1800) {
                    self.fase = if self.store.perfil.bienvenida_hecha {
                        Fase::Normal
                    } else {
                        Fase::Bienvenida
                    };
                    // La ventana nace sin foco si se abre desde un script:
                    // sin foco no llega ni una tecla, así que se pide ya.
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                return;
            }
            Fase::Bienvenida => {
                egui::CentralPanel::default().show(ui, |ui| self.draw_welcome(ui));
                return;
            }
            Fase::Normal => {}
        }
        #[cfg(not(target_os = "android"))]
        self.maybe_shot(ui.ctx());

        // F11: pantalla completa. El estado real de la ventana se vigila por
        // si el gestor de ventanas la sale por su cuenta (p. ej. super+f);
        // la comprobación espera 500 ms desde el último comando para no
        // pelearse con el retraso de un frame del backend.
        if ui.input(|i| i.key_pressed(Key::F11)) {
            self.fullscreen = !self.fullscreen;
            if std::env::var_os("FH_DEBUG").is_some() {
                eprintln!("[fh] fullscreen: {}", self.fullscreen);
            }
            self.pedir_fullscreen(ui);
        }
        // Esc también sale, pero solo si no hay visor: con visor abierto,
        // Esc sigue cerrando la imagen (y luego el segundo Esc sale).
        if self.fullscreen && self.view_idx.is_none() && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.fullscreen = false;
            self.pedir_fullscreen(ui);
        }
        let recien = self
            .fs_cmd_t0
            .is_some_and(|t| t.elapsed() < Duration::from_millis(500));
        if !recien {
            let real = ui.input(|i| i.viewport().fullscreen.unwrap_or(self.fullscreen));
            if real != self.fullscreen {
                self.fullscreen = real;
                if !real {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                }
            }
        }

        // Pase de diapositivas sobre las favoritas.
        if let Some(next) = self.slide_next {
            if self.tab == Tab::Favoritas {
                if Instant::now() >= next {
                    if self.view_idx.is_none() {
                        if self.fav_posts.is_empty() {
                            self.slide_next = None;
                        } else {
                            self.show_post(0);
                        }
                    } else {
                        self.step(1);
                    }
                    self.slide_next = Some(Instant::now() + Duration::from_secs(3));
                }
                ui.ctx().request_repaint_after(Duration::from_millis(250));
            } else {
                self.slide_next = None;
            }
        }

        if self.busy || self.full_loading {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }

        // En pantalla completa no hay barras: solo el contenido.
        if !self.fullscreen {
            egui::Panel::top("top").show(ui, |ui| self.top_bar(ui));
            egui::Panel::bottom("bottom").show(ui, |ui| self.status_bar(ui));
        }
        egui::CentralPanel::default().show(ui, |ui| match self.tab {
            Tab::Perfil => self.draw_profile(ui),
            _ if self.view_idx.is_some() => self.draw_viewer(ui),
            _ => self.draw_grid(ui),
        });

        // Vista previa de galería E-Hentai (si está abierta).
        self.eh_vista_ui(ui.ctx());

        // Botón flotante para salir de pantalla completa (el ratón no tiene
        // otra manera: F11 también sale, pero no siempre está a mano).
        if self.fullscreen {
            let mut salir = false;
            egui::Area::new(egui::Id::unique("fh_fs_salir"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-12.0, 12.0))
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style())
                        .inner_margin(egui::Margin::symmetric(8, 4))
                        .show(ui, |ui| {
                            if ui.button(RichText::new("✕ salir (F11)").small()).clicked() {
                                salir = true;
                            }
                        });
                });
            if salir {
                self.fullscreen = false;
                self.pedir_fullscreen(ui);
            }
        }

        // Ayuda de fuentes: modal con lo que trae cada una (poco texto).
        if self.ayuda_fuente {
            let mut cerrar = false;
            egui::Window::new("fuentes de la galería")
                .id(egui::Id::unique("fh_ayuda_fuente"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    for s in Source::EN_COMBO {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(s.label()).strong().color(self.accent));
                        });
                        ui.label(s.ayuda());
                        ui.add_space(6.0);
                    }
                    ui.separator();
                    if ui.button("cerrar").clicked() {
                        cerrar = true;
                    }
                });
            if cerrar {
                self.ayuda_fuente = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// El visor solo se cierra solo en Favoritas: fuera de ahí `view_idx`
    /// apunta a la lista de la galería y F no debe expulsar (v0.4).
    #[test]
    fn favorita_no_expulsa_del_visor() {
        // En Galería, visor en la imagen 7 con 3 favoritas: NO se cierra.
        assert!(!cierra_visores_fav(Tab::Galeria, Some(7), 3));
        // Ídem en Feed y Perfil.
        assert!(!cierra_visores_fav(Tab::Feed, Some(7), 3));
        assert!(!cierra_visores_fav(Tab::Perfil, Some(7), 3));

        // En Favoritas: la posición 7 con solo 3 favoritas ya no existe → se cierra.
        assert!(cierra_visores_fav(Tab::Favoritas, Some(7), 3));
        // En Favoritas con sitio suficiente: se queda abierto.
        assert!(!cierra_visores_fav(Tab::Favoritas, Some(2), 3));
        // Sin visor abierto: nada que cerrar, en ninguna pestaña.
        assert!(!cierra_visores_fav(Tab::Favoritas, None, 0));
        assert!(!cierra_visores_fav(Tab::Galeria, None, 0));
        // Favoritas vacío con visor abierto: se cierra.
        assert!(cierra_visores_fav(Tab::Favoritas, Some(0), 0));
    }

    /// La precarga pide solo las páginas siguientes que ya tienen URL
    /// conocida: ni se pasa, ni pide la actual, ni se sale del rango (v0.6).
    #[test]
    fn precarga_solo_las_siguientes() {
        // En la página 0 con 10 URLs: las EH_ADELANTE siguientes.
        let esperado: Vec<usize> = (1..=EH_ADELANTE).collect();
        assert_eq!(paginas_a_precargar(0, 10), esperado);
        // A dos de la última: solo las que existen (ni una más).
        assert_eq!(paginas_a_precargar(7, 9), vec![8]);
        // En la última conocida: nada que pedir (vendrá con el bloque).
        assert_eq!(paginas_a_precargar(8, 9), Vec::<usize>::new());
        // Galería de una página (o recién abierta): nada, sin panic.
        assert_eq!(paginas_a_precargar(0, 1), Vec::<usize>::new());
        assert_eq!(paginas_a_precargar(0, 0), Vec::<usize>::new());
    }

    /// En una galería E-Hentai las flechas no salen de sus páginas: al
    /// llegar al final o al principio se quedan donde están.
    #[test]
    fn galeria_no_sale_por_los_extremos() {
        let n = 20;
        let mut idx = 0;
        // 25 intentos de avanzar: se queda en la última (índice 19).
        for _ in 0..25 {
            if let Some(next) = pagina_vecina(idx, n, 1) {
                idx = next;
            }
        }
        assert_eq!(idx, 19);
        // 25 intentos de retroceder: se queda en la primera (índice 0).
        for _ in 0..25 {
            if let Some(prev) = pagina_vecina(idx, n, -1) {
                idx = prev;
            }
        }
        assert_eq!(idx, 0);
        assert_eq!(pagina_vecina(0, 0, 1), None);
        assert_eq!(pagina_vecina(0, 0, -1), None);
    }

    /// La caché solo retiene la ventana de la visible: la anterior (para
    /// el ←) y las `EH_ADELANTE` siguientes; fuera de ahí se poda.
    #[test]
    fn ventana_cache_corta() {
        let idx = 5;
        assert!(en_ventana_cache(idx - 1, idx)); // la anterior
        assert!(en_ventana_cache(idx + EH_ADELANTE, idx)); // el borde
        assert!(!en_ventana_cache(idx - 2, idx)); // demasiado atrás
        assert!(!en_ventana_cache(idx + EH_ADELANTE + 1, idx)); // demasiado adelante
        // Página 0: no hay anterior y no se desborda el usize.
        assert!(en_ventana_cache(0, 0));
        assert!(en_ventana_cache(EH_ADELANTE, 0));
        assert!(!en_ventana_cache(EH_ADELANTE + 1, 0));
    }
}
