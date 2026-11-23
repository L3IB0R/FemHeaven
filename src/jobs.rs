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
        rating: Rating,
        sort: Sort,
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
        id: u64,
        url: String,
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
    /// Extrae el primer fotograma de un vídeo con ffmpeg (vista previa).
    VideoFrame {
        gen_id: u64,
        id: u64,
        url: String,
    },
    /// Exporta una favorita con el ratio y la resolución elegidos.
    Export {
        from: String,
        ratio: data::Ratio,
        res: data::Resolucion,
        base: String,
    },
}

pub enum Msg {
    Posts {
        gen_id: u64,
        posts: Vec<Post>,
    },
    Thumb {
        gen_id: u64,
        id: u64,
        image: image::RgbaImage,
    },
    Full {
        gen_id: u64,
        id: u64,
        image: image::RgbaImage,
        bytes: Vec<u8>,
    },
    Saved {
        gen_id: u64,
        path: String,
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
    /// zenity devolvió una ruta elegida por la usuaria.
    Avatar {
        path: String,
    },
    /// Fotograma extraído de un vídeo para la vista previa del visor.
    Frame {
        gen_id: u64,
        id: u64,
        image: image::RgbaImage,
    },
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

fn cache_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(|h| PathBuf::from(h).join(".cache"))
        })
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("femheaven")
}

fn fnv64(url: &str) -> u64 {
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
        .build()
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

/// Guarda una descarga normal en `~/FemHeavenData/descargas/`.
pub fn write_picture(bytes: &[u8], base: &str) -> Result<String> {
    let path = write_into(&data::descargas_dir(), bytes, base)?;
    Ok(format!("guardada: {}", path.display()))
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
                    // Cada tag en su balde; luego se mezclan en ronda.
                    let mut buckets: Vec<Vec<Post>> = Vec::new();
                    let mut first_err: Option<String> = None;
                    for t in &tags {
                        match booru::fetch(&agent, source, t, page, rating, sort) {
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
                    let mut iters: Vec<std::vec::IntoIter<Post>> =
                        buckets.into_iter().map(Vec::into_iter).collect();
                    let mut posts: Vec<Post> = Vec::new();
                    let mut seen = std::collections::HashSet::new();
                    let mut done = false;
                    while !done {
                        done = true;
                        for it in &mut iters {
                            if let Some(p) = it.next() {
                                done = false;
                                if seen.insert((p.fuente, p.id)) {
                                    posts.push(p);
                                }
                            }
                        }
                    }
                    let thumbs: Vec<(u64, String)> = posts
                        .iter()
                        .filter(|p| !p.thumb.is_empty())
                        .map(|p| (p.id, p.thumb.clone()))
                        .collect();
                    let _ = tx.send(Msg::Posts { gen_id, posts });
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
                    rating,
                    sort,
                } => match booru::fetch(&agent, source, &tags, page, rating, sort) {
                    Ok(posts) => {
                        let thumbs: Vec<(u64, String)> = posts
                            .iter()
                            .filter(|p| !p.thumb.is_empty())
                            .map(|p| (p.id, p.thumb.clone()))
                            .collect();
                        let _ = tx.send(Msg::Posts { gen_id, posts });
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
            }
            ctx.request_repaint();
        }
    });
}

/// Codificación mínima para la consulta del autocompletado.
fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '*' | '.') {
            out.push(c);
        } else {
            let mut buf = [0u8; 4];
            for b in c.encode_utf8(&mut buf).as_bytes() {
                out.push_str(&format!("%{b:02X}"));
            }
        }
    }
    out
}

/// Autocompletado de tags vía Danbooru: nombre + número de posts.
fn suggest(agent: &ureq::Agent, text: &str) -> Result<Vec<(String, i64)>> {
    let url = format!(
        "https://danbooru.donmai.us/tags.json?search[name_matches]={}*&limit=8",
        url_encode(&text.trim().to_lowercase())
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
    thumbs: Vec<(u64, String)>,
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
                for (id, url) in chunk {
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
                ViewJob::VideoFrame { gen_id, id, url } => {
                    let res =
                        video_frame(&agent, &url).map(|image| Msg::Frame { gen_id, id, image });
                    match res {
                        Ok(msg) => {
                            let _ = tx.send(msg);
                        }
                        Err(e) => {
                            let _ = tx.send(Msg::Fail {
                                gen_id,
                                msg: format!("vídeo #{id}: {e:#}"),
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
                ViewJob::View { gen_id, id, url } => {
                    let res = fetch_bytes(&agent, &url, true).and_then(|b| {
                        let img = decode_capped(&b, 4096)?;
                        Ok(Msg::Full {
                            gen_id,
                            id,
                            image: img,
                            bytes: b,
                        })
                    });
                    send_view_result(&tx, gen_id, res);
                    ctx.request_repaint();
                }
                ViewJob::Save { gen_id, url, base } => {
                    let res = fetch_bytes(&agent, &url, true)
                        .and_then(|b| write_picture(&b, &base))
                        .map(|path| Msg::Saved { gen_id, path });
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

/// Descarga un vídeo (si hace falta) y extrae su primer fotograma con ffmpeg.
/// El fotograma queda cacheado como `.frame.jpg` para volver a verlo al vuelo.
fn video_frame(agent: &ureq::Agent, url: &str) -> Result<image::RgbaImage> {
    let key = format!("{:016x}", fnv64(url));
    let dir = cache_dir();
    std::fs::create_dir_all(&dir).context("no pude crear la caché")?;
    let out = dir.join(format!("{key}.frame.jpg"));
    if !out.exists() {
        let bytes = fetch_bytes(agent, url, true)?;
        let src = dir.join(format!("{key}.vid"));
        std::fs::write(&src, &bytes).context("no pude escribir el vídeo temporal")?;
        let run = std::process::Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error"])
            .arg("-i")
            .arg(&src)
            .args(["-frames:v", "1", "-q:v", "3"])
            .arg(&out)
            .output();
        let _ = std::fs::remove_file(&src);
        let ok = matches!(&run, Ok(o) if o.status.success()) && out.exists();
        if !ok {
            anyhow::bail!("ffmpeg no pudo extraer un fotograma (¿está instalado?)");
        }
    }
    let b = std::fs::read(&out).context("leyendo el fotograma")?;
    decode_capped(&b, 4096)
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
            let path = write_picture(&b, &base)?;
            println!("  disco: {path}");
        }
        // Orden por puntaje, donde la fuente lo soporta.
        let top = booru::fetch(&a, s, tag, 0, Rating::Todo, Sort::Puntaje)?;
        println!("  orden por puntaje: {} posts", top.len());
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
