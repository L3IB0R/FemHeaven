//! Hilos de red: búsqueda, miniaturas, imágenes completas y guardado.

use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};

use anyhow::{Context, Result};
use image::GenericImageView;

use crate::booru::{self, Post, Rating, Source, UA};
use eframe::egui;

pub enum SearchJob {
    Fetch {
        gen_id: u64,
        source: Source,
        tags: String,
        page: usize,
        rating: Rating,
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

pub fn pictures_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join("Pictures").join("FemHeaven")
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

/// Guarda bytes en ~/Pictures/FemHeaven/<base>.<ext>.
pub fn write_picture(bytes: &[u8], base: &str) -> Result<String> {
    let dir = pictures_dir();
    std::fs::create_dir_all(&dir).context("no pude crear ~/Pictures/FemHeaven")?;
    let path = dir.join(format!("{base}.{}", guess_ext(bytes)));
    if path.exists() {
        return Ok(format!("ya estaba: {}", path.display()));
    }
    std::fs::write(&path, bytes).with_context(|| format!("no pude escribir {}", path.display()))?;
    Ok(format!("guardada: {}", path.display()))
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
            let SearchJob::Fetch {
                gen_id,
                source,
                tags,
                page,
                rating,
            } = job;
            match booru::fetch(&agent, source, &tags, page, rating) {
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
            }
            ctx.request_repaint();
        }
    });
}

fn thumb_batch(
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
            let (gen_id, res): (u64, Result<Msg>) = match job {
                ViewJob::View { gen_id, id, url } => (
                    gen_id,
                    fetch_bytes(&agent, &url, true)
                        .and_then(|b| {
                            let img = decode_capped(&b, 4096)?;
                            Ok(Msg::Full {
                                gen_id,
                                id,
                                image: img,
                                bytes: b,
                            })
                        })
                        .with_context(|| format!("al cargar la imagen #{id}")),
                ),
                ViewJob::Save { gen_id, url, base } => (
                    gen_id,
                    fetch_bytes(&agent, &url, true)
                        .and_then(|b| write_picture(&b, &base))
                        .map(|path| Msg::Saved { gen_id, path }),
                ),
            };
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
            ctx.request_repaint();
        }
    });
}

pub fn selftest() -> Result<()> {
    let a = agent();
    for s in Source::ALL {
        let posts = booru::fetch(&a, s, "femboy", 0, Rating::Safe)?;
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
    }
    println!("TODO OK");
    Ok(())
}
