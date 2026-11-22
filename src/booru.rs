//! Fuentes de imágenes: boorus con API JSON abierta.
//!
//! - Safebooru: 100% abierto y solo contenido seguro. `pid` 0-based.
//! - Danbooru:  abierto anónimo (límite de tasa). `page` 1-based.
//! - Yande.re:  abierto. `page` 1-based.

use anyhow::{Context, Result};
use serde_json::Value;

pub const UA: &str = "FemHeaven/0.1 (personal gallery)";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Safebooru,
    Danbooru,
    Yande,
}

impl Source {
    pub const ALL: [Source; 3] = [Source::Safebooru, Source::Danbooru, Source::Yande];

    pub fn label(self) -> &'static str {
        match self {
            Source::Safebooru => "Safebooru",
            Source::Danbooru => "Danbooru",
            Source::Yande => "Yande.re",
        }
    }

    fn endpoint(self, tags: &str, page: usize, rating: Rating) -> String {
        let t = tags.split_whitespace().collect::<Vec<_>>().join("+");
        let r = match (self, rating) {
            (Source::Danbooru, Rating::Safe) => "+rating:general",
            (Source::Yande, Rating::Safe) => "+rating:safe",
            _ => "",
        };
        match self {
            Source::Safebooru => format!(
                "https://safebooru.org/index.php?page=dapi&s=post&q=index&json=1&tags={t}&limit=40&pid={page}"
            ),
            Source::Danbooru => format!(
                "https://danbooru.donmai.us/posts.json?tags={t}{r}&limit=40&page={}",
                page + 1
            ),
            Source::Yande => format!(
                "https://yande.re/post.json?tags={t}{r}&limit=40&page={}",
                page + 1
            ),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rating {
    Safe,
    All,
}

impl Rating {
    pub fn label(self) -> &'static str {
        match self {
            Rating::Safe => "solo seguro",
            Rating::All => "todo",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Post {
    pub id: u64,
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
) -> Result<Vec<Post>> {
    let url = source.endpoint(tags, page, rating);
    let resp = agent
        .get(&url)
        .set("User-Agent", UA)
        .call()
        .with_context(|| format!("consulta a {}", source.label()))?;
    let v: Value = resp
        .into_json()
        .with_context(|| format!("JSON de {}", source.label()))?;
    let Some(arr) = v.as_array() else {
        let msg = v
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("respuesta inesperada");
        anyhow::bail!("{}: {msg}", source.label());
    };
    Ok(arr.iter().filter_map(|it| parse(source, it)).collect())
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

fn parse(source: Source, it: &Value) -> Option<Post> {
    let id = num_of(it, "id");
    if id == 0 {
        return None;
    }
    let (thumb, view, full) = match source {
        Source::Safebooru => (
            str_of(it, "preview_url"),
            str_of(it, "file_url"),
            str_of(it, "file_url"),
        ),
        Source::Danbooru => {
            let full = str_of(it, "file_url");
            let large = str_of(it, "large_file_url");
            let view = if full.is_empty() { large } else { full.clone() };
            (str_of(it, "preview_file_url"), view, full)
        }
        Source::Yande => (
            str_of(it, "preview_url"),
            str_of(it, "file_url"),
            str_of(it, "file_url"),
        ),
    };
    if view.is_empty() {
        return None;
    }
    let is_video = {
        let ext = str_of(it, "file_ext");
        is_video_url(&view)
            || is_video_url(&full)
            || matches!(ext.as_str(), "webm" | "mp4" | "avi" | "swf")
    };
    let tags = {
        let t = str_of(it, "tag_string");
        if t.is_empty() { str_of(it, "tags") } else { t }
    };
    Some(Post {
        id: id as u64,
        tags,
        score: num_of(it, "score"),
        thumb,
        view,
        full,
        width: num_of(it, "width").max(num_of(it, "image_width")) as u32,
        height: num_of(it, "height").max(num_of(it, "image_height")) as u32,
        is_video,
    })
}
