//! Fuentes de imágenes: boorus con API JSON abierta.
//!
//! - Safebooru: 100% abierto y solo contenido seguro. `pid` 0-based.
//! - Xbooru:    abierto, dapi estilo Gelbooru, con NSFW. `pid` 0-based.
//! - Danbooru:  abierto anónimo (límite de tasa). `page` 1-based.
//! - Yande.re:  abierto. `page` 1-based.
//! - e621:      abierto, furry con NSFW. `page` 1-based.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const UA: &str = "FemHeaven/0.3 (personal gallery)";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
pub enum Source {
    Safebooru,
    Xbooru,
    Danbooru,
    Yande,
    E621,
}

impl Source {
    pub const ALL: [Source; 5] = [
        Source::Danbooru,
        Source::Xbooru,
        Source::Safebooru,
        Source::E621,
        Source::Yande,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Source::Safebooru => "Safebooru",
            Source::Xbooru => "Xbooru",
            Source::Danbooru => "Danbooru",
            Source::Yande => "Yande.re",
            Source::E621 => "e621",
        }
    }

    fn endpoint(self, tags: &str, page: usize, rating: Rating, sort: Sort) -> String {
        let t = tags.split_whitespace().collect::<Vec<_>>().join("+");
        // Filtro de contenido en el propio servidor cuando la fuente lo soporta.
        let r = match (self, rating) {
            (Source::Danbooru, Rating::Seguro) => "+rating:general",
            (Source::Yande, Rating::Seguro) => "+rating:safe",
            (Source::Xbooru, Rating::Seguro) => "+rating:general",
            // e621 no filtra con `rating:general`: se depura en cliente (ver `fetch`).
            _ => "",
        };
        let s = match (self, sort) {
            (Source::Danbooru | Source::Yande | Source::E621, Sort::Puntaje) => "+order:score",
            (Source::Safebooru | Source::Xbooru, Sort::Puntaje) => "+sort:score",
            _ => "",
        };
        match self {
            Source::Safebooru => format!(
                "https://safebooru.org/index.php?page=dapi&s=post&q=index&json=1&tags={t}{r}{s}&limit=40&pid={page}"
            ),
            Source::Xbooru => format!(
                "https://xbooru.com/index.php?page=dapi&s=post&q=index&json=1&tags={t}{r}{s}&limit=40&pid={page}"
            ),
            Source::Danbooru => format!(
                "https://danbooru.donmai.us/posts.json?tags={t}{r}{s}&limit=40&page={}",
                page + 1
            ),
            Source::Yande => format!(
                "https://yande.re/post.json?tags={t}{r}{s}&limit=40&page={}",
                page + 1
            ),
            Source::E621 => format!(
                "https://e621.net/posts.json?tags={t}{s}&limit=40&page={}",
                page + 1
            ),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Rating {
    Seguro,
    Todo,
}

impl Rating {
    pub fn label(self) -> &'static str {
        match self {
            Rating::Seguro => "solo seguro",
            Rating::Todo => "todo",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Sort {
    Reciente,
    Puntaje,
}

impl Sort {
    pub fn label(self) -> &'static str {
        match self {
            Sort::Reciente => "reciente",
            Sort::Puntaje => "mejor valorado",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Post {
    pub id: u64,
    pub fuente: Source,
    pub tags: String,
    pub score: i64,
    /// miniatura para la cuadrícula
    pub thumb: String,
    /// imagen a mostrar en el visor (calidad completa)
    pub view: String,
    /// original para guardar en disco
    pub full: String,
    pub width: u32,
    pub height: u32,
    pub is_video: bool,
}

impl Post {
    pub fn save_url(&self) -> &str {
        if !self.full.is_empty() {
            &self.full
        } else {
            &self.view
        }
    }
}

pub fn fetch(
    agent: &ureq::Agent,
    source: Source,
    tags: &str,
    page: usize,
    rating: Rating,
    sort: Sort,
) -> Result<Vec<Post>> {
    let url = source.endpoint(tags, page, rating, sort);
    let resp = agent
        .get(&url)
        .set("User-Agent", UA)
        .call()
        .with_context(|| format!("consulta a {}", source.label()))?;
    let v: Value = resp
        .into_json()
        .with_context(|| format!("JSON de {}", source.label()))?;
    let arr: &[Value] = match v.as_array() {
        Some(a) => a,
        // Algunas respuestas vienen envueltas en un objeto.
        None => match v.get("posts").and_then(Value::as_array) {
            Some(inner) => inner,
            None => {
                let msg = v
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("respuesta inesperada");
                anyhow::bail!("{}: {msg}", source.label());
            }
        },
    };
    Ok(arr
        .iter()
        .filter(|it| safe_enough(source, rating, it))
        .filter_map(|it| parse(source, it))
        .collect())
}

/// e621 no admite `rating:general` como filtro, así que descartamos aquí
/// lo que no sea contenido seguro o sensible.
fn safe_enough(source: Source, rating: Rating, it: &Value) -> bool {
    if source != Source::E621 || rating != Rating::Seguro {
        return true;
    }
    matches!(
        it.get("rating").and_then(Value::as_str),
        Some("g") | Some("s")
    )
}

fn str_of(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

fn num_of(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(Value::as_i64).unwrap_or(0)
}

fn is_video_url(u: &str) -> bool {
    let low = u.to_ascii_lowercase();
    [".webm", ".mp4", ".avi", ".mov", ".swf", ".zip"]
        .iter()
        .any(|e| low.ends_with(e))
}

/// e621 trae los tags como lista de strings en vez de cadena.
fn tags_listed(v: &Value) -> String {
    v.get("tags")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default()
}

fn parse(source: Source, it: &Value) -> Option<Post> {
    let id = num_of(it, "id");
    if id == 0 {
        return None;
    }
    let (thumb, view, full, width, height, score, tags, is_video) = match source {
        Source::Safebooru | Source::Xbooru | Source::Yande => {
            let thumb = str_of(it, "preview_url");
            let file = str_of(it, "file_url");
            let view = if file.is_empty() {
                str_of(it, "sample_url")
            } else {
                file.clone()
            };
            let tags = {
                let t = str_of(it, "tag_string");
                if t.is_empty() { str_of(it, "tags") } else { t }
            };
            (
                thumb,
                view,
                file,
                num_of(it, "width") as u32,
                num_of(it, "height") as u32,
                num_of(it, "score"),
                tags,
                is_video_url(&str_of(it, "file_url")),
            )
        }
        Source::Danbooru => {
            let full = str_of(it, "file_url");
            let large = str_of(it, "large_file_url");
            let view = if full.is_empty() { large } else { full.clone() };
            let ext = str_of(it, "file_ext");
            (
                str_of(it, "preview_file_url"),
                view,
                full,
                num_of(it, "image_width") as u32,
                num_of(it, "image_height") as u32,
                num_of(it, "score"),
                str_of(it, "tag_string"),
                matches!(ext.as_str(), "webm" | "mp4" | "avi" | "swf"),
            )
        }
        Source::E621 => {
            let files = it.get("files")?;
            let preview = files.get("preview")?;
            let thumb = {
                let jpg = str_of(preview, "jpg");
                if jpg.is_empty() {
                    str_of(preview, "webp")
                } else {
                    jpg
                }
            };
            let original = files.get("original")?;
            let full = str_of(original, "url");
            let sample = files.get("sample").unwrap_or(original);
            let view = {
                let jpg = str_of(sample, "jpg");
                if !jpg.is_empty() {
                    jpg
                } else {
                    let webp = str_of(sample, "webp");
                    if webp.is_empty() { full.clone() } else { webp }
                }
            };
            let meta = files.get("meta")?;
            let ext = str_of(meta, "ext");
            let duration = meta.get("duration").and_then(Value::as_f64).unwrap_or(0.0);
            let score = it
                .pointer("/stats/score/total")
                .and_then(Value::as_i64)
                .unwrap_or(0);
            (
                thumb,
                view,
                full,
                num_of(original, "width") as u32,
                num_of(original, "height") as u32,
                score,
                tags_listed(it),
                duration > 0.0 || matches!(ext.as_str(), "webm" | "mp4" | "avi" | "swf"),
            )
        }
    };
    if view.is_empty() {
        return None;
    }
    Some(Post {
        id: id as u64,
        fuente: source,
        tags,
        score,
        thumb,
        view,
        full,
        width,
        height,
        is_video,
    })
}
