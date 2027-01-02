//! Datos persistentes de FemHeaven: perfil, favoritas e historial.
//!
//! Todo vive en `~/FemHeavenData/`:
//!
//! ```text
//! ~/FemHeavenData/
//! ├── perfil.json      preferencias y nickname
//! ├── avatar.png       foto de perfil (reencoded)
//! ├── favoritas/       copias de las imágenes favoritas
//! ├── favoritas.json   índice de favoritas
//! ├── descargas/       descargas normales
//! └── historial.json   últimas búsquedas
//! ```

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::booru::{Rating, Sort, Source};

/// Número máximo de búsquedas que guarda el historial.
const HISTORIAL_MAX: usize = 40;

/// Relación de aspecto al exportar una favorita.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Ratio {
    Original,
    R9x16,
    R1x1,
    R16x9,
}

impl Ratio {
    pub const ALL: [Ratio; 4] = [Ratio::Original, Ratio::R9x16, Ratio::R1x1, Ratio::R16x9];

    pub fn label(self) -> &'static str {
        match self {
            Ratio::Original => "original",
            Ratio::R9x16 => "9:16",
            Ratio::R1x1 => "1:1",
            Ratio::R16x9 => "16:9",
        }
    }

    /// Relación de aspecto (ancho, alto) para el recorte «cover».
    pub fn aspect(self) -> Option<(f64, f64)> {
        match self {
            Ratio::Original => None,
            Ratio::R9x16 => Some((9.0, 16.0)),
            Ratio::R1x1 => Some((1.0, 1.0)),
            Ratio::R16x9 => Some((16.0, 9.0)),
        }
    }
}

/// Resolución de exportación (lado mayor de la imagen).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Resolucion {
    Original,
    P720,
    P1080,
    P1440,
    P2160,
}

impl Resolucion {
    pub const ALL: [Resolucion; 5] = [
        Resolucion::Original,
        Resolucion::P720,
        Resolucion::P1080,
        Resolucion::P1440,
        Resolucion::P2160,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Resolucion::Original => "original",
            Resolucion::P720 => "720p",
            Resolucion::P1080 => "1080p",
            Resolucion::P1440 => "1440p",
            Resolucion::P2160 => "4K",
        }
    }

    /// Valor del lado mayor en píxeles (None = no redimensionar).
    pub fn long_side(self) -> Option<u32> {
        match self {
            Resolucion::Original => None,
            Resolucion::P720 => Some(1280),
            Resolucion::P1080 => Some(1920),
            Resolucion::P1440 => Some(2560),
            Resolucion::P2160 => Some(3840),
        }
    }
}

/// Cómo se leen las galerías de E-Hentai en el visor: página a página
/// (como hasta ahora) o tira vertical continua (estilo manga).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Lectura {
    #[default]
    Pagina,
    Tira,
}

impl Lectura {
    pub const ALL: [Lectura; 2] = [Lectura::Pagina, Lectura::Tira];

    pub fn label(self) -> &'static str {
        match self {
            Lectura::Pagina => "Página",
            Lectura::Tira => "Tira",
        }
    }
}

pub fn base_dir() -> PathBuf {
    crate::paths::data_root()
}

pub fn descargas_dir() -> PathBuf {
    base_dir().join("descargas")
}

pub fn favoritas_dir() -> PathBuf {
    base_dir().join("favoritas")
}

pub fn export_dir() -> PathBuf {
    base_dir().join("exportaciones")
}

pub fn avatar_path() -> PathBuf {
    base_dir().join("avatar.png")
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("no pude crear {}", dir.display()))?;
    }
    let text = serde_json::to_string_pretty(value).context("serializando json")?;
    std::fs::write(path, text).with_context(|| format!("no pude escribir {}", path.display()))
}

/// El buscador ya no arranca con un tag impuesto. Solo una vez por perfil:
/// si viene de una versión anterior con el viejo «femboy» por defecto, se
/// limpia (una elección futura de la usuaria se respeta).
fn limpiar_tag_inicial_heredado(perfil: &mut Perfil) -> bool {
    if perfil.tag_inicial_migrado {
        return false;
    }
    if perfil.tag_inicial.trim().eq_ignore_ascii_case("femboy") {
        perfil.tag_inicial.clear();
    }
    perfil.tag_inicial_migrado = true;
    true
}

/// Contadores de uso (estadísticas del perfil).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Stats {
    pub vistas: u64,
    pub busquedas: u64,
    pub guardadas: u64,
    pub exportadas: u64,
    /// Unix de la primera ejecución (para «desde hace N días»).
    pub desde: i64,
}

/// Preferencias guardadas del perfil.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Perfil {
    pub nickname: String,
    /// Ruta absoluta de la foto de perfil (vacío si no hay).
    pub avatar: String,
    pub fuente: Source,
    pub contenido: Rating,
    pub orden: Sort,
    pub tag_inicial: String,
    /// Ya se limpió el antiguo «femboy» que se imponía como tag de
    /// arranque en versiones anteriores (migración única).
    pub tag_inicial_migrado: bool,
    /// Categorías/tags que alimentan el feed personalizado.
    pub gustos: Vec<String>,
    /// Artistas favoritos que entran siempre en el feed (ej. tokifuji).
    pub artistas: Vec<String>,
    /// La bienvenida (onboarding) ya se mostró una vez.
    pub bienvenida_hecha: bool,
    /// Ajustes de exportación de favoritas (solo dentro del perfil).
    pub export_ratio: Ratio,
    pub export_res: Resolucion,
    /// Color de acento en hex («#RRGGBB») y fondo de la app.
    pub acento: String,
    pub fondo: String,
    /// Tamaño de la miniatura en la cuadrícula (px).
    pub celda: f32,
    /// Búsqueda avanzada (filtrado en cliente).
    pub min_score: i64,
    pub ocultar_videos: bool,
    /// En el origen «Video»: solo vídeos de al menos 1280 px de ancho.
    pub solo_hd: bool,
    pub excluir: String,
    /// El bloque de filtros/búsqueda de la barra superior está plegado.
    pub filtros_ocultos: bool,
    /// Idioma en E-Hentai (`language:*`); vacío = cualquiera.
    pub idioma: String,
    /// Cómo se leen las galerías en el visor móvil (página o tira).
    pub lectura: Lectura,
    /// Vídeos que fallaron al reproducir ("fuente:id"), para no volver a mostrarlos.
    #[serde(default)]
    pub videos_fallidos: Vec<String>,
    /// Estadísticas de uso.
    pub stats: Stats,
}

impl Default for Perfil {
    fn default() -> Self {
        Self {
            nickname: String::new(),
            avatar: String::new(),
            fuente: Source::Danbooru,
            contenido: Rating::Todo,
            orden: Sort::Reciente,
            tag_inicial: String::new(),
            tag_inicial_migrado: false,
            gustos: vec!["femboy".to_string()],
            artistas: Vec::new(),
            bienvenida_hecha: false,
            export_ratio: Ratio::Original,
            export_res: Resolucion::Original,
            acento: "#FF69B4".to_string(),
            fondo: "oscuro".to_string(),
            celda: 190.0,
            min_score: 0,
            ocultar_videos: false,
            solo_hd: false,
            excluir: String::new(),
            filtros_ocultos: false,
            idioma: String::new(),
            lectura: Lectura::Pagina,
            videos_fallidos: Vec::new(),
            stats: Stats::default(),
        }
    }
}

/// Entrada del índice de favoritas: copia en disco + metadatos.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Favorita {
    pub id: u64,
    pub fuente: Source,
    pub tags: String,
    pub score: i64,
    pub thumb: String,
    pub view: String,
    pub full: String,
    pub width: u32,
    pub height: u32,
    pub is_video: bool,
    /// Nombre del archivo dentro de `favoritas/` (vacío hasta que termine la descarga).
    pub archivo: String,
    /// Marca de tiempo unix (segundos).
    pub fecha: i64,
}

impl Perfil {
    fn save(&self) -> Result<()> {
        write_json(&base_dir().join("perfil.json"), self)
    }

    pub fn video_fallido_clave(fuente: crate::booru::Source, id: u64) -> String {
        format!("{:?}:{}", fuente, id)
    }

    pub fn es_video_fallido(&self, fuente: crate::booru::Source, id: u64) -> bool {
        let k = Self::video_fallido_clave(fuente, id);
        self.videos_fallidos.iter().any(|x| x == &k)
    }

    pub fn marcar_video_fallido(&mut self, fuente: crate::booru::Source, id: u64) -> bool {
        let k = Self::video_fallido_clave(fuente, id);
        if self.videos_fallidos.iter().any(|x| x == &k) {
            return false;
        }
        self.videos_fallidos.push(k);
        const MAX: usize = 400;
        if self.videos_fallidos.len() > MAX {
            let extra = self.videos_fallidos.len() - MAX;
            self.videos_fallidos.drain(0..extra);
        }
        true
    }
}

/// Colección temática de favoritas (carpeta dentro del índice).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Coleccion {
    pub nombre: String,
    pub items: Vec<(Source, u64)>,
}

/// Galería que se estaba leyendo: alimenta el «seguir leyendo» del Feed y
/// conserva la página al cerrar la app.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Progreso {
    pub fuente: Source,
    pub id: u64,
    pub titulo: String,
    pub url: String,
    pub thumb: String,
    /// Página por la que se iba (0-based).
    pub pagina: usize,
    /// Total de páginas si se conocía.
    pub total: Option<usize>,
    /// Unix de la última vez que se leyó.
    pub ts: i64,
}

impl Progreso {
    /// Reconstruye la tarjeta mínima con la que reabrir la galería.
    pub fn a_post(&self) -> crate::booru::Post {
        crate::booru::Post {
            id: self.id,
            fuente: self.fuente,
            tags: self.titulo.clone(),
            titulo: self.titulo.clone(),
            score: 0,
            thumb: self.thumb.clone(),
            view: self.url.clone(),
            full: String::new(),
            width: 0,
            height: 0,
            is_video: false,
        }
    }
}

/// Casa de datos: carga, guarda y expone las carpetas.
pub struct Store {
    pub dir: PathBuf,
    pub perfil: Perfil,
    pub favoritas: Vec<Favorita>,
    pub historial: Vec<String>,
    pub colecciones: Vec<Coleccion>,
    pub lecturas: Vec<Progreso>,
}

impl Store {
    pub fn load() -> Self {
        let dir = base_dir();
        let _ = std::fs::create_dir_all(dir.join("descargas"));
        let _ = std::fs::create_dir_all(dir.join("favoritas"));

        let perfil_path = dir.join("perfil.json");
        let fav_path = dir.join("favoritas.json");
        let hist_path = dir.join("historial.json");
        let col_path = dir.join("colecciones.json");
        let lec_path = dir.join("lecturas.json");

        let mut perfil: Perfil = read_json(&perfil_path).unwrap_or_default();
        let perfil_migrado = limpiar_tag_inicial_heredado(&mut perfil);
        let mut favoritas: Vec<Favorita> = read_json(&fav_path).unwrap_or_default();
        // Entradas cuya descarga no llegó a completarse: fuera.
        favoritas.retain(|f| !f.archivo.is_empty());
        let historial: Vec<String> = read_json(&hist_path).unwrap_or_default();
        let colecciones: Vec<Coleccion> = read_json(&col_path).unwrap_or_default();
        let lecturas: Vec<Progreso> = read_json(&lec_path).unwrap_or_default();

        if perfil.stats.desde == 0 {
            perfil.stats.desde = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
        }

        // Primera ejecución (o migración del tag de arranque): guardamos.
        if !perfil_path.exists() || perfil_migrado {
            let _ = write_json(&perfil_path, &perfil);
        }
        if !fav_path.exists() {
            let _ = write_json(&fav_path, &favoritas);
        }
        if !hist_path.exists() {
            let _ = write_json(&hist_path, &historial);
        }
        if !col_path.exists() {
            let _ = write_json(&col_path, &colecciones);
        }
        if !lec_path.exists() {
            let _ = write_json(&lec_path, &lecturas);
        }

        Self {
            dir,
            perfil,
            favoritas,
            historial,
            colecciones,
            lecturas,
        }
    }

    pub fn save_perfil(&self) {
        let _ = self.perfil.save();
    }

    pub fn save_favoritas(&self) {
        let _ = write_json(&self.dir.join("favoritas.json"), &self.favoritas);
    }

    pub fn save_historial(&self) {
        let _ = write_json(&self.dir.join("historial.json"), &self.historial);
    }

    pub fn save_colecciones(&self) {
        let _ = write_json(&self.dir.join("colecciones.json"), &self.colecciones);
    }

    pub fn save_lecturas(&self) {
        let _ = write_json(&self.dir.join("lecturas.json"), &self.lecturas);
    }

    // ---------- seguir leyendo ----------

    /// Anota (o actualiza) la galería que se está leyendo. Las más
    /// recientes quedan primero y solo se conservan 30.
    pub fn registrar_lectura(&mut self, p: &Progreso) {
        self.lecturas
            .retain(|x| !(x.fuente == p.fuente && x.id == p.id));
        self.lecturas.insert(0, p.clone());
        self.lecturas.truncate(30);
        self.save_lecturas();
    }

    /// Quita una galería de «seguir leyendo».
    pub fn olvidar_lectura(&mut self, fuente: Source, id: u64) {
        self.lecturas
            .retain(|x| !(x.fuente == fuente && x.id == id));
        self.save_lecturas();
    }

    // ---------- colecciones ----------

    /// Crea una colección. Devuelve false si está vacía o ya existe.
    pub fn add_coleccion(&mut self, nombre: &str) -> bool {
        let nombre = nombre.trim();
        if nombre.is_empty() || self.colecciones.iter().any(|c| c.nombre == nombre) {
            return false;
        }
        self.colecciones.push(Coleccion {
            nombre: nombre.to_string(),
            items: Vec::new(),
        });
        self.save_colecciones();
        true
    }

    pub fn remove_coleccion(&mut self, nombre: &str) {
        self.colecciones.retain(|c| c.nombre != nombre);
        self.save_colecciones();
    }

    /// Añade o quita una favorita de la colección. Devuelve si quedó dentro.
    pub fn toggle_en_coleccion(&mut self, nombre: &str, fuente: Source, id: u64) -> bool {
        let Some(col) = self.colecciones.iter_mut().find(|c| c.nombre == nombre) else {
            return false;
        };
        let item = (fuente, id);
        if let Some(pos) = col.items.iter().position(|i| *i == item) {
            col.items.remove(pos);
            self.save_colecciones();
            false
        } else {
            col.items.push(item);
            self.save_colecciones();
            true
        }
    }

    pub fn en_coleccion(&self, nombre: &str, fuente: Source, id: u64) -> bool {
        self.colecciones
            .iter()
            .find(|c| c.nombre == nombre)
            .is_some_and(|c| c.items.contains(&(fuente, id)))
    }

    /// Apunta el perfil a una foto nueva ya guardada en `avatar.png`.
    pub fn set_avatar(&mut self, path: &Path) {
        self.perfil.avatar = path.display().to_string();
        self.save_perfil();
    }

    pub fn clear_avatar(&mut self) {
        self.perfil.avatar.clear();
        let _ = std::fs::remove_file(avatar_path());
        self.save_perfil();
    }

    /// ¿Es esta imagen ya una favorita?
    pub fn find_favorita(&self, fuente: Source, id: u64) -> Option<usize> {
        self.favoritas
            .iter()
            .position(|f| f.fuente == fuente && f.id == id)
    }

    pub fn add_favorita(&mut self, fav: Favorita) {
        if self.find_favorita(fav.fuente, fav.id).is_none() {
            self.favoritas.push(fav);
            self.save_favoritas();
        }
    }

    /// Quita la favorita y borra su archivo. Devuelve el nombre borrado.
    pub fn remove_favorita(&mut self, fuente: Source, id: u64) -> Option<String> {
        let pos = self.find_favorita(fuente, id)?;
        let fav = self.favoritas.remove(pos);
        if !fav.archivo.is_empty() {
            let _ = std::fs::remove_file(self.dir.join("favoritas").join(&fav.archivo));
        }
        self.save_favoritas();
        // La quitamos también de cualquier colección que la contenga.
        let antes: Vec<String> = self
            .colecciones
            .iter()
            .filter(|c| c.items.contains(&(fuente, id)))
            .map(|c| c.nombre.clone())
            .collect();
        if !antes.is_empty() {
            for nombre in antes {
                let _ = self.toggle_en_coleccion(&nombre, fuente, id);
            }
        }
        Some(fav.archivo)
    }

    /// Anota una búsqueda en el historial (sin duplicados, más reciente primero).
    pub fn push_historial(&mut self, tags: &str) {
        let tags = tags.trim().to_lowercase();
        if tags.is_empty() {
            return;
        }
        self.historial.retain(|h| h.to_lowercase() != tags);
        self.historial.insert(0, tags);
        self.historial.truncate(HISTORIAL_MAX);
        self.save_historial();
    }

    pub fn clear_historial(&mut self) {
        self.historial.clear();
        self.save_historial();
    }
}

/// Prueba de la capa de datos: perfil, favoritas e historial van y vuelven.
pub fn selftest() -> Result<()> {
    let mut store = Store::load();

    // perfil
    let nick_orig = store.perfil.nickname.clone();
    store.perfil.nickname = "selftest".to_string();
    store.save_perfil();
    anyhow::ensure!(
        Store::load().perfil.nickname == "selftest",
        "el nickname no persiste"
    );
    store.perfil.nickname = nick_orig;
    store.save_perfil();

    // favorita (con su archivo inventado)
    let dir = favoritas_dir();
    std::fs::create_dir_all(&dir).context("no pude crear favoritas/")?;
    let dummy = dir.join("selftest_fav.png");
    std::fs::write(&dummy, b"png").context("no pude escribir el dummy")?;
    store.add_favorita(Favorita {
        id: 999_999_999,
        fuente: Source::Safebooru,
        tags: "selftest".to_string(),
        score: 1,
        thumb: String::new(),
        view: String::new(),
        full: String::new(),
        width: 1,
        height: 1,
        is_video: false,
        archivo: "selftest_fav.png".to_string(),
        fecha: 0,
    });
    let mut again = Store::load();
    anyhow::ensure!(
        again
            .find_favorita(Source::Safebooru, 999_999_999)
            .is_some(),
        "la favorita no persiste"
    );
    again.remove_favorita(Source::Safebooru, 999_999_999);
    anyhow::ensure!(!dummy.exists(), "no borró el archivo de la favorita");
    anyhow::ensure!(
        Store::load()
            .find_favorita(Source::Safebooru, 999_999_999)
            .is_none(),
        "la favorita no se quitó"
    );

    // historial (se respeta el que ya tuvieras)
    let hist_orig = store.historial.clone();
    store.push_historial("selftest_hist");
    anyhow::ensure!(
        Store::load().historial.first().map(String::as_str) == Some("selftest_hist"),
        "el historial no persiste"
    );
    store.historial = hist_orig;
    store.save_historial();

    // gustos del feed (se respeta lo que ya tuvieras)
    let gustos_orig = store.perfil.gustos.clone();
    store.perfil.gustos = vec!["selftest_gusto".to_string()];
    store.save_perfil();
    anyhow::ensure!(
        Store::load().perfil.gustos == vec!["selftest_gusto".to_string()],
        "los gustos no persisten"
    );
    store.perfil.gustos = gustos_orig;
    store.save_perfil();

    // colecciones (se respeta lo que ya tuvieras)
    let cols_orig = store.colecciones.clone();
    anyhow::ensure!(store.add_coleccion("selftest_col"), "no creó la colección");
    anyhow::ensure!(!store.add_coleccion("selftest_col"), "duplicó la colección");
    store.toggle_en_coleccion("selftest_col", Source::Danbooru, 42);
    anyhow::ensure!(
        Store::load().en_coleccion("selftest_col", Source::Danbooru, 42),
        "la colección no persiste"
    );
    store.remove_coleccion("selftest_col");
    anyhow::ensure!(
        Store::load()
            .colecciones
            .iter()
            .all(|c| c.nombre != "selftest_col"),
        "la colección no se quitó"
    );
    store.colecciones = cols_orig;
    store.save_colecciones();

    println!("datos: perfil, favoritas, historial, gustos y colecciones OK");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// El perfil guardado en v0.4 no traía `filtros_ocultos`: al cargarlo,
    /// los filtros deben aparecer desplegados (el valor por defecto).
    #[test]
    fn perfil_viejo_con_filtros_visibles() {
        let viejo = r#"{"nickname":"akaomi","fuente":"Danbooru"}"#;
        let p: Perfil = serde_json::from_str(viejo).expect("un perfil v0.4 sigue cargando");
        assert!(
            !p.filtros_ocultos,
            "los filtros nuevos se ven desplegados por defecto"
        );
        // Y el campo nuevo se serializa sin perder nada.
        let texto = serde_json::to_string(&p).unwrap();
        assert!(texto.contains("filtros_ocultos"));
        let otra: Perfil = serde_json::from_str(&texto).unwrap();
        assert!(!otra.filtros_ocultos);
        // El idioma de E-Hentai también: vacío por defecto (cualquiera).
        assert!(otra.idioma.is_empty());
    }

    #[test]
    fn tag_inicial_hereda_vacio_y_migra_una_sola_vez() {
        // Un perfil nuevo ya no trae «femboy» en el buscador.
        let nuevo = Perfil::default();
        assert!(nuevo.tag_inicial.is_empty());

        // Un perfil antiguo con «femboy» se limpia al cargarlo.
        let mut viejo: Perfil =
            serde_json::from_str(r#"{"tag_inicial":"femboy"}"#).expect("perfil viejo carga");
        assert!(limpiar_tag_inicial_heredado(&mut viejo));
        assert!(viejo.tag_inicial.is_empty());
        // No vuelve a migrar: si luego se elige «femboy» a mano, se respeta.
        viejo.tag_inicial = "femboy".into();
        assert!(!limpiar_tag_inicial_heredado(&mut viejo));
        assert_eq!(viejo.tag_inicial, "femboy");
    }
}
