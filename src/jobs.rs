//! Hilos de red: búsqueda, miniaturas, imágenes completas, guardado y favoritas.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};

use anyhow::{Context, Result};
use image::GenericImageView;

use crate::booru::{self, Post, Rating, Sort, Source, UA};
use crate::data;
use eframe::egui;

pub enum SearchJob {
    Fetch {
        gen_id: u64,
        source: Source,
        tags: String,
        page: usize,
        /// E-Hentai: cursor `next=` para pedir esta página (None si es la
        /// primera o si hay que recorrer la cadena desde el principio).
        cursor: Option<u64>,
        rating: Rating,
        sort: Sort,
    },
    /// E-Hentai: salto directo a una página recorriendo la cadena de
    /// cursores `next=` (no hay número de página en la URL).
    EhSalto {
        gen_id: u64,
        tags: String,
        target: usize,
        cursores: Vec<Option<u64>>,
        rating: Rating,
    },
    /// Autocompletado de tags (Danbooru) con número de posts.
    Suggest { seq: u64, text: String },
    /// Feed personalizado: mezcla redonda de varios tags de la misma fuente.
    Feed {
        gen_id: u64,
        source: Source,
        tags: Vec<String>,
        page: usize,
        rating: Rating,
        sort: Sort,
    },
}

pub enum ViewJob {
    View {
        gen_id: u64,
        fuente: Source,
        id: u64,
        url: String,
    },
    /// Android: baja el vídeo, lo deja en la Galería y lo abre con el
    /// reproductor del sistema. Se descarga antes porque varios CDN
    /// (Danbooru) bloquean la petición del reproductor externo.
    VideoFuera {
        gen_id: u64,
        url: String,
        base: String,
    },
    /// E-Hentai: pide un bloque de páginas de la galería (`?p=bloque`)
    /// y devuelve las URLs `/s/` de sus imágenes.
    EhGaleria {
        gen_id: u64,
        id: u64,
        url: String,
        bloque: usize,
    },
    /// E-Hentai: lee los metadatos de la página de la galería para la
    /// vista previa (título, artista, tags, nota…). No baja páginas.
    EhMeta { gen_id: u64, id: u64, url: String },
    /// E-Hentai: resuelve la URL fresca de una imagen (`/s/` → `src`)
    /// y la baja. La URL de imagen caduca: no se guarda nunca.
    /// `idx` es la página dentro de la galería: la respuesta puede
    /// aterrizar en la caché de precarga aunque no sea la visible.
    EhImagen {
        gen_id: u64,
        id: u64,
        idx: usize,
        url: String,
    },
    /// E-Hentai: guarda la página actual (misma resolución de URL que
    /// `EhImagen`, pero escribe en disco).
    SaveEh {
        gen_id: u64,
        url: String,
        base: String,
    },
    /// E-Hentai: baja la página `pag` de la galería para la descarga
    /// completa (M25). Avisa con `EhBajadaOk`/`EhBajadaNo` para poder
    /// seguir con la siguiente sin confundirl con un «S» manual.
    SaveEhPagina {
        gen_id: u64,
        id: u64,
        pag: usize,
        url: String,
        base: String,
    },
    Save {
        gen_id: u64,
        url: String,
        base: String,
    },
    /// Copia una imagen a `favoritas/` y avisa con el nombre final.
    Fav {
        id: u64,
        fuente: Source,
        url: String,
        base: String,
    },
    /// Exporta una favorita con el ratio y la resolución elegidos.
    Export {
        from: String,
        ratio: data::Ratio,
        res: data::Resolucion,
        base: String,
    },
}

/// Foto de la galería del teléfono ya miniada para el selector de avatar.
#[derive(Clone, Debug)]
pub struct FotoGaleria {
    pub id: i64,
    /// Ruta de la miniatura en la caché de la app (vacía si falló).
    pub ruta: String,
}

pub enum Msg {
    Posts {
        gen_id: u64,
        posts: Vec<Post>,
        /// E-Hentai: cursor `next=` del bloque recibido (None = última
        /// página o fuente que no usa cursor).
        siguiente: Option<u64>,
        /// Página realmente cargada (el salto E-Hentai puede quedarse en
        /// la última disponible antes de la pedida).
        pagina: Option<usize>,
        /// Caché de cursores descubierta al recorrer la cadena.
        cursores: Option<Vec<Option<u64>>>,
    },
    /// Progreso de un salto largo (E-Hentai recorriendo páginas).
    Progreso {
        gen_id: u64,
        texto: String,
    },
    Thumb {
        gen_id: u64,
        /// Los IDs colisionan entre boorus: la clave es (fuente, id).
        fuente: Source,
        id: u64,
        image: image::RgbaImage,
    },
    Full {
        gen_id: u64,
        fuente: Source,
        id: u64,
        image: image::RgbaImage,
        bytes: Vec<u8>,
    },
    /// E-Hentai: URLs de un bloque de la galería y total de imágenes.
    EhGaleria {
        gen_id: u64,
        id: u64,
        bloque: usize,
        urls: Vec<String>,
        total: Option<usize>,
    },
    /// E-Hentai: falló un bloque de URLs (visible o pedido por adelantado).
    EhGaleriaFail {
        gen_id: u64,
        id: u64,
        msg: String,
    },
    /// E-Hentai: metadatos de la galería para la vista previa.
    EhMeta {
        gen_id: u64,
        id: u64,
        meta: crate::booru::EhMeta,
    },
    /// E-Hentai: no se pudieron leer los metadatos de la galería.
    EhMetaFail {
        gen_id: u64,
        id: u64,
        msg: String,
    },
    /// E-Hentai: página `idx` de la galería `id` descargada. Si no es la
    /// visible, va parar a la caché de precarga.
    EhPagina {
        gen_id: u64,
        id: u64,
        idx: usize,
        image: image::RgbaImage,
        bytes: Vec<u8>,
    },
    /// E-Hentai: falló la página `idx` (la visible o una de precarga).
    EhPaginaFail {
        gen_id: u64,
        id: u64,
        idx: usize,
        msg: String,
    },
    /// E-Hentai: la página `pag` de la descarga completa ya está en disco.
    EhBajadaOk {
        gen_id: u64,
        id: u64,
        path: String,
    },
    /// E-Hentai: la página `pag` de la descarga completa no se pudo
    /// guardar (no para la descarga: se apunta y se sigue con la
    /// siguiente).
    EhBajadaNo {
        gen_id: u64,
        id: u64,
        pag: usize,
        msg: String,
    },
    Saved {
        gen_id: u64,
        mensaje: String,
        ya_existia: bool,
    },
    Fail {
        gen_id: u64,
        msg: String,
    },
    /// La favorita ya está en disco: `archivo` es su nombre definitivo.
    FavSaved {
        id: u64,
        fuente: Source,
        archivo: String,
    },
    FavFail {
        id: u64,
        fuente: Source,
        msg: String,
    },
    /// zenity devolvió una ruta elegida por la usuaria (o la foto de la
    /// galería del teléfono ya copiada a la caché).
    Avatar {
        path: String,
    },
    /// Fotos de la galería del teléfono listas para el selector de avatar.
    FotosGaleria(Vec<FotoGaleria>),
    /// Copias de seguridad encontradas en Descargas/FemHeaven.
    Copias(Vec<crate::backup::Copia>),
    /// Resultado de exportar la copia (ruta visible o error).
    CopiaExportada(Result<String, String>),
    /// Resultado de importar la copia (reemplaza todo lo actual).
    CopiaImportada(Result<(), String>),
    /// Resultado de exportar una favorita (mensaje para la barra de estado).
    Export {
        msg: String,
    },
    /// Sugerencias de autocompletado para la barra de búsqueda.
    Suggest {
        seq: u64,
        items: Vec<(String, i64)>,
    },
}

pub fn cache_dir() -> PathBuf {
    crate::paths::cache_root()
}

/// Tope de la caché de miniaturas y listados: 800 MB. Al arrancar se
/// borra lo más antiguo hasta bajar de ahí (el móvil no se llena solo).
pub const CACHE_MAX: u64 = 800 * 1024 * 1024;

/// Archivos de la caché con su fecha y tamaño.
fn cache_archivos() -> Vec<(PathBuf, std::time::SystemTime, u64)> {
    let Ok(rd) = std::fs::read_dir(cache_dir()) else {
        return Vec::new();
    };
    rd.filter_map(|e| e.ok())
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            if !m.is_file() {
                return None;
            }
            Some((
                e.path(),
                m.modified().unwrap_or(std::time::UNIX_EPOCH),
                m.len(),
            ))
        })
        .collect()
}

/// Cuánto ocupa la caché (bytes).
pub fn cache_bytes() -> u64 {
    cache_archivos().iter().map(|(_, _, n)| *n).sum()
}

/// Borra lo más antiguo hasta que la caché quepa en `max`.
/// Devuelve los bytes liberados.
pub fn podar_cache(max: u64) -> u64 {
    let mut archivos = cache_archivos();
    let mut total: u64 = archivos.iter().map(|(_, _, n)| *n).sum();
    if total <= max {
        return 0;
    }
    archivos.sort_by_key(|(_, t, _)| *t);
    let mut liberado = 0;
    for (path, _, n) in archivos {
        if total <= max {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(n);
            liberado += n;
        }
    }
    liberado
}

/// Vacía la caché entera. Devuelve los bytes liberados.
pub fn vaciar_cache() -> u64 {
    let archivos = cache_archivos();
    let mut liberado = 0;
    for (path, _, n) in archivos {
        if std::fs::remove_file(&path).is_ok() {
            liberado += n;
        }
    }
    liberado
}

pub fn fnv64(url: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in url.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(30))
        // Los nodos H@H caídos de E-Hentai no rechazan: dejan la conexión
        // colgada. Sin este tope la página esperaba 30 s antes de rendirse.
        .timeout_connect(std::time::Duration::from_secs(8))
        .build()
}

/// Pausa entre peticiones a E-Hentai (cortesía: sin API ni login).
const PAUSA_EH: std::time::Duration = std::time::Duration::from_millis(400);

/// ¿Es una página `/s/` de E-Hentai? Su HTML trae el `keystamp` del
/// momento en que se pidió y caduca (después responde 403), así que
/// NUNCA se cachea: se pide fresca cada vez.
fn eh_pagina_fresca(url: &str) -> bool {
    url.contains("://e-hentai.org/s/") || url.contains("://exhentai.org/s/")
}

/// Baja la imagen de una página `/s/`. E-Hentai reparte las imágenes
/// entre nodos H@H y, si el asignado está caído, su propio JS reintenta
/// con `?nl=`, que devuelve la URL de otro nodo. Sin esto algunas
/// galerías se quedaban para siempre en «cargando».
fn bajar_eh_pagina(a: &ureq::Agent, url: &str) -> Result<Vec<u8>> {
    let html = fetch_text(a, url)?;
    let src = booru::parse_eh_imagen(&html).context("sin imagen en la página")?;
    match fetch_bytes(a, &src, false) {
        Ok(b) => Ok(b),
        Err(primero) => {
            let Some(nl) = booru::parse_eh_nl(&html) else {
                return Err(primero);
            };
            let sep = if url.contains('?') { '&' } else { '?' };
            let html = fetch_text(a, &format!("{url}{sep}nl={nl}"))
                .with_context(|| format!("reintentando otro nodo tras «{primero:#}»"))?;
            let src = booru::parse_eh_imagen(&html).context("sin imagen en la página")?;
            fetch_bytes(a, &src, false)
        }
    }
}

/// Baja una página HTML (con caché por URL; las `/s/` de E-Hentai
/// van siempre frescas porque su contenido caduca).
fn fetch_text(a: &ureq::Agent, url: &str) -> Result<String> {
    let b = fetch_bytes(a, url, !eh_pagina_fresca(url))?;
    Ok(String::from_utf8_lossy(&b).into_owned())
}

pub fn fetch_bytes(a: &ureq::Agent, url: &str, use_cache: bool) -> Result<Vec<u8>> {
    let path = cache_dir().join(format!("{:016x}.bin", fnv64(url)));
    if use_cache
        && path.exists()
        && let Ok(b) = std::fs::read(&path)
    {
        return Ok(b);
    }
    let mut buf = Vec::new();
    a.get(url)
        .set("User-Agent", UA)
        .call()
        .with_context(|| format!("descarga de {url}"))?
        .into_reader()
        .read_to_end(&mut buf)
        .context("lectura del cuerpo")?;
    if use_cache && (20..=25 * 1024 * 1024).contains(&buf.len()) {
        let _ = std::fs::create_dir_all(cache_dir());
        let _ = std::fs::write(&path, &buf);
    }
    Ok(buf)
}

pub fn decode_capped(bytes: &[u8], max: u32) -> Result<image::RgbaImage> {
    let mut img =
        image::load_from_memory(bytes).context("el archivo no es una imagen que entienda")?;
    let (w, h) = img.dimensions();
    if w > max || h > max {
        img = img.resize(max, max, image::imageops::FilterType::Triangle);
    }
    Ok(img.to_rgba8())
}

pub fn guess_ext(bytes: &[u8]) -> &'static str {
    // mp4: «ftyp» en los bytes 4..8 · webm/matroska: cabecera EBML.
    if bytes.len() > 8 && &bytes[4..8] == b"ftyp" {
        return "mp4";
    }
    if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return "webm";
    }
    match image::guess_format(bytes) {
        Ok(f) => match f {
            image::ImageFormat::Jpeg => "jpg",
            image::ImageFormat::Png => "png",
            image::ImageFormat::Gif => "gif",
            image::ImageFormat::WebP => "webp",
            image::ImageFormat::Bmp => "bmp",
            image::ImageFormat::Tiff => "tiff",
            _ => "img",
        },
        Err(_) => "bin",
    }
}

/// Escribe `bytes` en `dir/<base>.<ext>` sin pisar nada que ya exista.
/// Devuelve la ruta final.
pub fn write_into(dir: &Path, bytes: &[u8], base: &str) -> Result<PathBuf> {
    std::fs::create_dir_all(dir).with_context(|| format!("no pude crear {}", dir.display()))?;
    let path = dir.join(format!("{base}.{}", guess_ext(bytes)));
    if !path.exists() {
        std::fs::write(&path, bytes)
            .with_context(|| format!("no pude escribir {}", path.display()))?;
    }
    Ok(path)
}

/// Resultado de guardar una imagen/vídeo.
#[derive(Clone, Debug)]
pub struct Guardado {
    pub mensaje: String,
    pub ya_existia: bool,
}

/// Guarda una descarga normal. En el móvil va a la **Galería del teléfono**
/// (MediaStore); en el escritorio, a `~/FemHeavenData/descargas/`.
pub fn write_picture(bytes: &[u8], base: &str) -> Result<Guardado> {
    #[cfg(target_os = "android")]
    {
        let (mensaje, ya_existia) = crate::android::guardar_en_galeria(bytes, base)?;
        Ok(Guardado {
            mensaje,
            ya_existia,
        })
    }
    #[cfg(not(target_os = "android"))]
    {
        let path = write_into(&data::descargas_dir(), bytes, base)?;
        let ya_existia = false;
        Ok(Guardado {
            mensaje: format!("Guardado: {}", path.display()),
            ya_existia,
        })
    }
}

/// ¿Existe ya `descargas/<base>.*`? Permite reanudar la descarga de una
/// galería completa sin volver a pedir por red lo que ya está en disco.
pub fn ya_guardada(base: &str) -> bool {
    base_existe(&data::descargas_dir(), base)
}

/// Igual, pero contra cualquier carpeta (para poder testearlo).
pub fn base_existe(dir: &Path, base: &str) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return false;
    };
    rd.filter_map(|e| e.ok()).any(|e| {
        e.path()
            .file_stem()
            .is_some_and(|s| s == std::ffi::OsStr::new(base))
    })
}

/// Exporta una imagen al ratio y la resolución elegidos.
///
/// - Recorte centrado «cover» al ratio (si no es `Original`).
/// - Redimensión del lado mayor (si no es `Original`).
/// - Sale en `~/FemHeavenData/exportaciones/` sin pisar lo ya exportado.
pub fn export_picture(
    bytes: &[u8],
    ratio: data::Ratio,
    res: data::Resolucion,
    base: &str,
) -> Result<String> {
    let mut img = image::load_from_memory(bytes).context("no entiendo esa imagen")?;
    let (iw, ih) = img.dimensions();

    // Recorte «cover»: llena el ratio elegido sin deformar.
    if let Some((aw, ah)) = ratio.aspect() {
        let a = aw / ah;
        let (cw, ch) = if (iw as f64 / ih as f64) > a {
            (((ih as f64 * a) as u32).max(1), ih)
        } else {
            (iw, ((iw as f64 / a) as u32).max(1))
        };
        let x = (iw - cw) / 2;
        let y = (ih - ch) / 2;
        img = img.crop_imm(x, y, cw, ch);
    }

    // Redimensión por el lado mayor.
    if let Some(long) = res.long_side() {
        let (w, h) = (img.width(), img.height());
        let cur = w.max(h);
        if cur > long {
            let scale = long as f32 / cur as f32;
            let (nw, nh) = (
                ((w as f32 * scale) as u32).max(1),
                ((h as f32 * scale) as u32).max(1),
            );
            img = img.resize(nw, nh, image::imageops::FilterType::Lanczos3);
        }
    }

    let dir = data::export_dir();
    std::fs::create_dir_all(&dir).with_context(|| format!("no pude crear {}", dir.display()))?;
    let is_png = matches!(image::guess_format(bytes), Ok(image::ImageFormat::Png));
    let ext = if is_png { "png" } else { "jpg" };
    let path = dir.join(format!("{base}_{}_{}.{}", ratio.label(), res.label(), ext));
    if !path.exists() {
        if is_png {
            img.save(&path)
                .with_context(|| format!("no pude escribir {}", path.display()))?;
        } else {
            use image::ImageEncoder;
            let rgb = img.to_rgb8();
            let f = std::fs::File::create(&path)
                .with_context(|| format!("no pude escribir {}", path.display()))?;
            let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(f, 92);
            enc.write_image(
                rgb.as_raw(),
                rgb.width(),
                rgb.height(),
                image::ExtendedColorType::Rgb8,
            )?;
        }
    }
    Ok(format!("exportada: {}", path.display()))
}

pub fn spawn_search_thread(
    ctx: egui::Context,
    agent: Arc<ureq::Agent>,
    live_gen: Arc<AtomicU64>,
    tx: Sender<Msg>,
    rx: Receiver<SearchJob>,
) {
    std::thread::spawn(move || {
        while let Ok(job) = rx.recv() {
            match job {
                SearchJob::Suggest { seq, text } => {
                    let items = suggest(&agent, &text).unwrap_or_default();
                    let _ = tx.send(Msg::Suggest { seq, items });
                    ctx.request_repaint();
                    continue;
                }
                SearchJob::Feed {
                    gen_id,
                    source,
                    tags,
                    page,
                    rating,
                    sort,
                } => {
                    // Cada tag en su balde; luego se mezclan en ronda. Un
                    // tumba transitorio de la red se reintenta una vez:
                    // sin eso, el feed a veces volvía «vacío» por un
                    // capricho del momento, no porque no hubiera nada.
                    let mut buckets: Vec<Vec<Post>> = Vec::new();
                    let mut first_err: Option<String> = None;
                    for t in &tags {
                        let mut res = booru::fetch(&agent, source, t, page, rating, sort);
                        if res.is_err() {
                            std::thread::sleep(std::time::Duration::from_millis(600));
                            res = booru::fetch(&agent, source, t, page, rating, sort);
                        }
                        match res {
                            Ok(p) => buckets.push(p),
                            Err(e) => {
                                if first_err.is_none() {
                                    first_err = Some(format!("{t}: {e:#}"));
                                }
                            }
                        }
                    }
                    if buckets.is_empty() {
                        let _ = tx.send(Msg::Fail {
                            gen_id,
                            msg: first_err.unwrap_or_else(|| "el feed no tiene tags".into()),
                        });
                        ctx.request_repaint();
                        continue;
                    }
                    let posts = booru::mezcla_redonda(buckets);
                    if posts.is_empty()
                        && let Some(e) = first_err
                    {
                        // Respondió algo, pero todo vino vacío y además
                        // hubo un fallo: mejor decir la verdad que
                        // enseñar «0 resultados» como si no hubiera nada.
                        let _ = tx.send(Msg::Fail { gen_id, msg: e });
                        ctx.request_repaint();
                        continue;
                    }
                    let thumbs: Vec<(Source, u64, String)> = posts
                        .iter()
                        .filter(|p| !p.thumb.is_empty())
                        .map(|p| (p.fuente, p.id, p.thumb.clone()))
                        .collect();
                    let _ = tx.send(Msg::Posts {
                        gen_id,
                        posts,
                        siguiente: None,
                        pagina: None,
                        cursores: None,
                    });
                    let (ctx2, tx2, agent2, live2) =
                        (ctx.clone(), tx.clone(), agent.clone(), live_gen.clone());
                    std::thread::spawn(move || {
                        thumb_batch(ctx2, agent2, live2, tx2, gen_id, thumbs)
                    });
                    ctx.request_repaint();
                }
                SearchJob::Fetch {
                    gen_id,
                    source,
                    tags,
                    page,
                    cursor,
                    rating,
                    sort,
                } => match booru::fetch_pagina(&agent, source, &tags, page, cursor, rating, sort) {
                    Ok(pag) => {
                        let posts = pag.posts;
                        let thumbs: Vec<(Source, u64, String)> = posts
                            .iter()
                            .filter(|p| !p.thumb.is_empty())
                            .map(|p| (p.fuente, p.id, p.thumb.clone()))
                            .collect();
                        let _ = tx.send(Msg::Posts {
                            gen_id,
                            posts,
                            siguiente: pag.siguiente,
                            pagina: None,
                            cursores: None,
                        });
                        let (ctx2, tx2, agent2, live2) =
                            (ctx.clone(), tx.clone(), agent.clone(), live_gen.clone());
                        std::thread::spawn(move || {
                            thumb_batch(ctx2, agent2, live2, tx2, gen_id, thumbs)
                        });
                    }
                    Err(e) => {
                        let _ = tx.send(Msg::Fail {
                            gen_id,
                            msg: format!("{e:#}"),
                        });
                    }
                },
                SearchJob::EhSalto {
                    gen_id,
                    tags,
                    target,
                    cursores,
                    rating,
                } => {
                    let progreso = |actual: usize, total: usize| -> bool {
                        if live_gen.load(Ordering::Relaxed) != gen_id {
                            return false;
                        }
                        let _ = tx.send(Msg::Progreso {
                            gen_id,
                            texto: format!(
                                "saltando a página {}… ({}/{})",
                                total + 1,
                                actual + 1,
                                total + 1
                            ),
                        });
                        ctx.request_repaint();
                        true
                    };
                    match booru::fetch_ehentai_salto(
                        &agent, &tags, target, rating, cursores, progreso,
                    ) {
                        Ok(Some(salto)) => {
                            let posts = salto.pagina.posts;
                            let siguiente = salto.pagina.siguiente;
                            let thumbs: Vec<(Source, u64, String)> = posts
                                .iter()
                                .filter(|p| !p.thumb.is_empty())
                                .map(|p| (p.fuente, p.id, p.thumb.clone()))
                                .collect();
                            let _ = tx.send(Msg::Posts {
                                gen_id,
                                posts,
                                siguiente,
                                pagina: Some(salto.indice),
                                cursores: Some(salto.cursores),
                            });
                            let (ctx2, tx2, agent2, live2) =
                                (ctx.clone(), tx.clone(), agent.clone(), live_gen.clone());
                            std::thread::spawn(move || {
                                thumb_batch(ctx2, agent2, live2, tx2, gen_id, thumbs)
                            });
                        }
                        // Cancelado: otra búsqueda tomó el relevo.
                        Ok(None) => {}
                        Err(e) => {
                            let _ = tx.send(Msg::Fail {
                                gen_id,
                                msg: format!("{e:#}"),
                            });
                        }
                    }
                }
            }
            ctx.request_repaint();
        }
    });
}

/// Autocompletado de tags vía Danbooru: nombre + número de posts.
fn suggest(agent: &ureq::Agent, text: &str) -> Result<Vec<(String, i64)>> {
    let url = format!(
        "https://danbooru.donmai.us/tags.json?search[name_matches]={}*&limit=8",
        booru::url_encode(&text.trim().to_lowercase())
    );
    let v: serde_json::Value = agent
        .get(&url)
        .set("User-Agent", UA)
        .call()
        .context("autocomplete en Danbooru")?
        .into_json()?;
    let arr = v.as_array().context("respuesta rara de Danbooru")?;
    let mut out: Vec<(String, i64)> = arr
        .iter()
        .filter_map(|t| {
            let name = t.get("name")?.as_str()?.to_string();
            let count = t
                .get("post_count")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0);
            Some((name, count))
        })
        .collect();
    out.sort_by_key(|a| std::cmp::Reverse(a.1));
    Ok(out)
}

/// Descarga un lote de miniaturas en paralelo. Se detiene si `live_gen`
/// deja de valer `gen_id` (búsqueda nueva).
pub fn thumb_batch(
    ctx: egui::Context,
    agent: Arc<ureq::Agent>,
    live_gen: Arc<AtomicU64>,
    tx: Sender<Msg>,
    gen_id: u64,
    thumbs: Vec<(Source, u64, String)>,
) {
    if thumbs.is_empty() {
        return;
    }
    let workers = 6.min(thumbs.len());
    let per = thumbs.len().div_ceil(workers);
    std::thread::scope(|s| {
        for chunk in thumbs.chunks(per) {
            let (ctx, tx) = (ctx.clone(), tx.clone());
            let (agent, live_gen) = (agent.clone(), live_gen.clone());
            s.spawn(move || {
                for (fuente, id, url) in chunk {
                    if live_gen.load(Ordering::Relaxed) != gen_id {
                        break;
                    }
                    let Ok(img) =
                        fetch_bytes(&agent, url, true).and_then(|b| decode_capped(&b, 256))
                    else {
                        continue;
                    };
                    let _ = tx.send(Msg::Thumb {
                        gen_id,
                        fuente: *fuente,
                        id: *id,
                        image: img,
                    });
                    ctx.request_repaint();
                }
            });
        }
    });
}

pub fn spawn_view_thread(
    ctx: egui::Context,
    agent: Arc<ureq::Agent>,
    tx: Sender<Msg>,
    rx: Receiver<ViewJob>,
) {
    std::thread::spawn(move || {
        while let Ok(job) = rx.recv() {
            match job {
                // Las favoritas no dependen de la generación de búsqueda.
                ViewJob::Fav {
                    id,
                    fuente,
                    url,
                    base,
                } => {
                    let res = fetch_bytes(&agent, &url, true)
                        .and_then(|b| write_into(&data::favoritas_dir(), &b, &base));
                    match res {
                        Ok(path) => {
                            let archivo = path
                                .file_name()
                                .map(|f| f.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            let _ = tx.send(Msg::FavSaved {
                                id,
                                fuente,
                                archivo,
                            });
                        }
                        Err(e) => {
                            let _ = tx.send(Msg::FavFail {
                                id,
                                fuente,
                                msg: format!("{e:#}"),
                            });
                        }
                    }
                    ctx.request_repaint();
                }
                ViewJob::Export {
                    from,
                    ratio,
                    res,
                    base,
                } => {
                    let outcome = (|| -> Result<String> {
                        let bytes = if std::path::Path::new(&from).exists() {
                            std::fs::read(&from).context("leyendo la favorita")?
                        } else {
                            fetch_bytes(&agent, &from, true)?
                        };
                        export_picture(&bytes, ratio, res, &base)
                    })();
                    let msg = match outcome {
                        Ok(m) => m,
                        Err(e) => format!("exportar: {e:#}"),
                    };
                    let _ = tx.send(Msg::Export { msg });
                    ctx.request_repaint();
                }
                ViewJob::View {
                    gen_id,
                    fuente,
                    id,
                    url,
                } => {
                    let res = fetch_bytes(&agent, &url, true).and_then(|b| {
                        let img = decode_capped(&b, 4096)?;
                        Ok(Msg::Full {
                            gen_id,
                            fuente,
                            id,
                            image: img,
                            bytes: b,
                        })
                    });
                    send_view_result(&tx, gen_id, res);
                    ctx.request_repaint();
                }
                ViewJob::EhGaleria {
                    gen_id,
                    id,
                    url,
                    bloque,
                } => {
                    // Cortesía con el servidor: una petición cada poco.
                    std::thread::sleep(PAUSA_EH);
                    let res = (|| -> Result<(Vec<String>, Option<usize>)> {
                        let u = if bloque == 0 {
                            url
                        } else {
                            format!("{url}?p={bloque}")
                        };
                        let html = fetch_text(&agent, &u)?;
                        let urls = booru::parse_eh_paginas(&html);
                        let total = booru::parse_eh_total(&html);
                        Ok((urls, total))
                    })();
                    match res {
                        Ok((urls, total)) => {
                            let _ = tx.send(Msg::EhGaleria {
                                gen_id,
                                id,
                                bloque,
                                urls,
                                total,
                            });
                        }
                        Err(e) => {
                            // Error propio: no tira abajo lo que el usuario
                            // esté mirando (Msg::Fail es para el visor).
                            let _ = tx.send(Msg::EhGaleriaFail {
                                gen_id,
                                id,
                                msg: format!("{e:#}"),
                            });
                        }
                    }
                    ctx.request_repaint();
                }
                ViewJob::EhMeta { gen_id, id, url } => {
                    std::thread::sleep(PAUSA_EH);
                    let res = fetch_text(&agent, &url).map(|html| Msg::EhMeta {
                        gen_id,
                        id,
                        meta: booru::parse_eh_meta(&html),
                    });
                    match res {
                        Ok(m) => {
                            let _ = tx.send(m);
                        }
                        Err(e) => {
                            let _ = tx.send(Msg::EhMetaFail {
                                gen_id,
                                id,
                                msg: format!("{e:#}"),
                            });
                        }
                    }
                    ctx.request_repaint();
                }
                ViewJob::EhImagen {
                    gen_id,
                    id,
                    idx,
                    url,
                } => {
                    // Cada página se baja en su propio hilo: la app ya
                    // limita cuántas hay en vuelo (`EH_EN_VUELO`), y así
                    // las precargas avanzan a la vez en vez de hacer cola
                    // detrás de la página visible.
                    let ctx = ctx.clone();
                    let agent = agent.clone();
                    let tx = tx.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(PAUSA_EH);
                        let res = (|| -> Result<(image::RgbaImage, Vec<u8>)> {
                            // La página /s/ es estable: la imagen detrás
                            // caduca (keystamp), así que se pide SIN caché.
                            let b = bajar_eh_pagina(&agent, &url)?;
                            let img = decode_capped(&b, 4096)?;
                            Ok((img, b))
                        })();
                        match res {
                            Ok((image, bytes)) => {
                                let _ = tx.send(Msg::EhPagina {
                                    gen_id,
                                    id,
                                    idx,
                                    image,
                                    bytes,
                                });
                            }
                            Err(e) => {
                                let _ = tx.send(Msg::EhPaginaFail {
                                    gen_id,
                                    id,
                                    idx,
                                    msg: format!("{e:#}"),
                                });
                            }
                        }
                        ctx.request_repaint();
                    });
                }
                ViewJob::SaveEh { gen_id, url, base } => {
                    std::thread::sleep(PAUSA_EH);
                    let res = (|| -> Result<Msg> {
                        std::thread::sleep(PAUSA_EH);
                        let b = bajar_eh_pagina(&agent, &url)?;
                        let g = write_picture(&b, &base)?;
                        Ok(Msg::Saved {
                            gen_id,
                            mensaje: g.mensaje,
                            ya_existia: g.ya_existia,
                        })
                    })();
                    send_view_result(&tx, gen_id, res);
                    ctx.request_repaint();
                }
                ViewJob::SaveEhPagina {
                    gen_id,
                    id,
                    pag,
                    url,
                    base,
                } => {
                    std::thread::sleep(PAUSA_EH);
                    let res = (|| -> Result<Guardado> {
                        std::thread::sleep(PAUSA_EH);
                        let b = bajar_eh_pagina(&agent, &url)?;
                        write_picture(&b, &base)
                    })();
                    // Un fallo puntual no tira abajo la descarga entera:
                    // la app lo apunta y pasa a la siguiente página.
                    match res {
                        Ok(g) => {
                            let _ = tx.send(Msg::EhBajadaOk {
                                gen_id,
                                id,
                                path: g.mensaje,
                            });
                        }
                        Err(e) => {
                            let _ = tx.send(Msg::EhBajadaNo {
                                gen_id,
                                id,
                                pag,
                                msg: format!("{e:#}"),
                            });
                        }
                    }
                    ctx.request_repaint();
                }
                #[cfg(target_os = "android")]
                ViewJob::VideoFuera { url, base, .. } => {
                    let msg = match fetch_bytes(&agent, &url, true)
                        .and_then(|b| crate::android::guardar_y_abrir(&b, &base))
                    {
                        Ok(_) => "vídeo abierto en el reproductor".to_string(),
                        Err(e) => format!("vídeo: {e:#}"),
                    };
                    let _ = tx.send(Msg::Export { msg });
                    ctx.request_repaint();
                }
                #[cfg(not(target_os = "android"))]
                ViewJob::VideoFuera { .. } => {}
                ViewJob::Save { gen_id, url, base } => {
                    let res = fetch_bytes(&agent, &url, true)
                        .and_then(|b| write_picture(&b, &base))
                        .map(|g| Msg::Saved {
                            gen_id,
                            mensaje: g.mensaje,
                            ya_existia: g.ya_existia,
                        });
                    send_view_result(&tx, gen_id, res);
                    ctx.request_repaint();
                }
            }
        }
    });
}

fn send_view_result(tx: &Sender<Msg>, gen_id: u64, res: Result<Msg>) {
    match res {
        Ok(msg) => {
            let _ = tx.send(msg);
        }
        Err(e) => {
            let _ = tx.send(Msg::Fail {
                gen_id,
                msg: format!("{e:#}"),
            });
        }
    }
}

pub fn selftest() -> Result<()> {
    let a = agent();
    let _ = data::Store::load(); // crea carpetas
    for s in Source::ALL {
        // Yande no tiene tag «femboy»: probamos con un tag que sí existe.
        let tag = if s == Source::Yande {
            "hu_tao"
        } else {
            "femboy"
        };
        let posts = booru::fetch(&a, s, tag, 0, Rating::Todo, Sort::Reciente)?;
        println!("{}: {} posts", s.label(), posts.len());
        let Some(p) = posts.first() else {
            println!("  (sin resultados)");
            continue;
        };
        if !p.thumb.is_empty() {
            let b = fetch_bytes(&a, &p.thumb, true)?;
            let img = decode_capped(&b, 256)?;
            println!("  miniatura #{}: {}x{}", p.id, img.width(), img.height());
        }
        if !p.view.is_empty() && !p.is_video {
            let b = fetch_bytes(&a, p.save_url(), true)?;
            let img = decode_capped(&b, 4096)?;
            println!(
                "  imagen #{}: {}x{} ({} KiB)",
                p.id,
                img.width(),
                img.height(),
                b.len() / 1024
            );
            let base = format!(
                "selftest_{}",
                s.label().to_ascii_lowercase().replace('.', "")
            );
            let g = write_picture(&b, &base)?;
            println!("  disco: {}", g.mensaje);
        }
        // Orden por puntaje, donde la fuente lo soporta.
        let top = booru::fetch(&a, s, tag, 0, Rating::Todo, Sort::Puntaje)?;
        println!("  orden por puntaje: {} posts", top.len());
    }

    // E-Hentai: búsqueda → galería → página de imagen → imagen.
    let gals = booru::fetch(
        &a,
        Source::EHentai,
        "femboy",
        0,
        Rating::Todo,
        Sort::Reciente,
    )?;
    println!("E-Hentai: {} galerías", gals.len());
    // Paginación: la segunda página se pide con el cursor `next=` real y
    // debe traer galerías distintas de la primera.
    let p0 = booru::fetch_pagina(
        &a,
        Source::EHentai,
        "femboy",
        0,
        None,
        Rating::Todo,
        Sort::Reciente,
    )?;
    if let Some(cur) = p0.siguiente {
        std::thread::sleep(PAUSA_EH);
        let p1 = booru::fetch_pagina(
            &a,
            Source::EHentai,
            "femboy",
            1,
            Some(cur),
            Rating::Todo,
            Sort::Reciente,
        )?;
        let nuevas = p1
            .posts
            .iter()
            .filter(|p| !p0.posts.iter().any(|q| q.id == p.id))
            .count();
        println!(
            "  página 2 (cursor {cur}): {} galerías, {nuevas} nuevas",
            p1.posts.len()
        );
        if p1.posts.is_empty() || nuevas == 0 {
            anyhow::bail!("la página 2 de E-Hentai no trajo galerías nuevas");
        }
    } else {
        println!("  sin cursor de página siguiente");
    }
    if let Some(g) = gals.first() {
        let html = fetch_text(&a, &g.view)?;
        let paginas = booru::parse_eh_paginas(&html);
        let total = booru::parse_eh_total(&html);
        println!(
            "  galería #{}: {} páginas visibles de {total:?}",
            g.id,
            paginas.len()
        );
        if let Some(url) = paginas.first() {
            std::thread::sleep(PAUSA_EH);
            let b = bajar_eh_pagina(&a, url)?;
            let img = decode_capped(&b, 4096)?;
            println!(
                "  imagen: {}x{} ({} KiB)",
                img.width(),
                img.height(),
                b.len() / 1024
            );
            let g = write_picture(&b, "selftest_ehentai")?;
            println!("  disco: {}", g.mensaje);
        }
    }
    // «solo seguro» debe rechazarse: E-Hentai es contenido adulto.
    if let Err(e) = booru::fetch(
        &a,
        Source::EHentai,
        "femboy",
        0,
        Rating::Seguro,
        Sort::Reciente,
    ) {
        println!("  contenido seguro rechazado: {e}");
    }

    // Exportación de favoritas: 9:16 + 1080p sobre una imagen generada.
    let pink = image::RgbaImage::from_pixel(120, 240, image::Rgba([255, 105, 180, 255]));
    let mut png = std::io::Cursor::new(Vec::new());
    pink.write_to(&mut png, image::ImageFormat::Png)?;
    let msg = export_picture(
        &png.into_inner(),
        data::Ratio::R9x16,
        data::Resolucion::P1080,
        "selftest_export",
    )?;
    println!("  {msg}");
    if let Some(p) = msg.strip_prefix("exportada: ") {
        let _ = std::fs::remove_file(p);
    }

    println!("TODO OK");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La reanudación de la descarga completa detecta lo que ya está en
    /// disco sin confundir nombres parecidos (v0.6).
    #[test]
    fn reanudacion_detecta_lo_ya_guardado() {
        let dir = std::env::temp_dir().join(format!("fh_test_base_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ehentai_12-p001.jpg"), b"x").unwrap();

        assert!(base_existe(&dir, "ehentai_12-p001"));
        // Falta: se volverá a pedir.
        assert!(!base_existe(&dir, "ehentai_12-p002"));
        // El número no es un prefijo suelto: p001 no cubre a p0012.
        assert!(!base_existe(&dir, "ehentai_12-p0012"));
        // La base sin número tampoco cuenta como guardada.
        assert!(!base_existe(&dir, "ehentai_12"));

        std::fs::remove_dir_all(&dir).ok();
    }
}
