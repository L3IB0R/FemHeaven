//! Fuentes de imágenes: boorus con API JSON abierta.
//!
//! - Safebooru: 100% abierto y solo contenido seguro. `pid` 0-based.
//! - Xbooru:    abierto, dapi estilo Gelbooru, con NSFW. `pid` 0-based.
//! - Danbooru:  abierto anónimo (límite de tasa). `page` 1-based.
//! - Yande.re:  abierto. `page` 1-based.
//! - e621:      abierto, furry con NSFW. `page` 1-based.

use anyhow::{Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::LazyLock;

pub const UA: &str = "FemHeaven/0.9.5 (personal gallery)";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
pub enum Source {
    Safebooru,
    Xbooru,
    Danbooru,
    Yande,
    E621,
    /// E-Hentai: galerías de cómics/doujinshi (HTML, no API JSON).
    /// Una tarjeta = una galería; el visor recorre sus páginas.
    EHentai,
    /// Las 5 fuentes a la vez, mezcladas en redonda (no consulta un booru
    /// concreto: `fetch` la descompone).
    Todas,
    /// Solo vídeos, de los boorus que alojan vídeo (Danbooru, Xbooru,
    /// e621 y Yande.re), mezclados en redonda. E-Hentai y Safebooru no
    /// tienen vídeos y quedan fuera.
    Video,
}

impl Source {
    pub const ALL: [Source; 5] = [
        Source::Danbooru,
        Source::Xbooru,
        Source::Safebooru,
        Source::E621,
        Source::Yande,
    ];

    /// Boorus consultados por el origen «Video» (cada uno con su tag de
    /// vídeo y el filtro `is_video` en cliente).
    pub const VIDEO: [Source; 4] = [
        Source::Danbooru,
        Source::Xbooru,
        Source::E621,
        Source::Yande,
    ];

    /// Lo que ofrece el selector de fuentes («todas» primero).
    /// E-Hentai y «Video» van aparte de «todas»: esa opción es solo los 5
    /// boorus.
    pub const EN_COMBO: [Source; 8] = [
        Source::Todas,
        Source::Video,
        Source::EHentai,
        Source::Danbooru,
        Source::Xbooru,
        Source::Safebooru,
        Source::E621,
        Source::Yande,
    ];

    /// Tag que restringe la búsqueda a vídeos dentro de cada booru (se
    /// combina en cliente con `is_video` para no colar ni una imagen).
    fn tag_video(self) -> &'static str {
        match self {
            Source::Danbooru | Source::Xbooru | Source::Yande => "video",
            // e621 no tiene `type:video`; `animated` incluye vídeos y gifs
            // (los gifs caen con el filtro `is_video`).
            Source::E621 => "animated",
            _ => "",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Source::Safebooru => "Safebooru",
            Source::Xbooru => "Xbooru",
            Source::Danbooru => "Danbooru",
            Source::Yande => "Yande.re",
            Source::E621 => "e621",
            Source::EHentai => "E-Hentai",
            Source::Todas => "todas",
            Source::Video => "Video",
        }
    }

    /// Qué trae cada fuente, para el cuadro de ayuda (`?`).
    pub fn ayuda(self) -> &'static str {
        match self {
            Source::Todas => {
                "las 5 fuentes a la vez, mezcladas en redonda.\n\
                 Más resultados, pero tarda más en cargar."
            }
            Source::Danbooru => {
                "el archivo grande de anime y manga: lo más completo,\n\
                 con buen autocompletado de tags. Límite de peticiones."
            }
            Source::Xbooru => {
                "abierto, mucho NSFW, estilo Gelbooru.\n\
                 Bueno si quieres contenido sin trabas."
            }
            Source::Safebooru => {
                "100% abierto pero SOLO contenido seguro.\n\
                 Nada de NSFW: ideal para dejarle la app a cualquiera."
            }
            Source::E621 => {
                "furry: anthropos, animalitos y monstruos, con NSFW\n\
                 y vídeos webm. Mucho contenido de este tipo."
            }
            Source::Yande => {
                "anime general en japonés. No tiene el tag «femboy»:\n\
                 para eso usa Danbooru o Xbooru."
            }
            Source::EHentai => {
                "cómics y doujinshi: cada tarjeta es una galería COMPLETA.\n\
                 Las flechas → ← recorren sus páginas y al terminar salta\n\
                 a la siguiente galería. Elige idioma con el combo de al lado."
            }
            Source::Video => {
                "solo vídeos: reúne los de Danbooru, Xbooru, e621 y Yande.re\n\
                 (E-Hentai y Safebooru no alojan vídeos).\n\
                 Busca por tags o filtra por puntuación o calidad."
            }
        }
    }

    fn endpoint(self, tags: &str, page: usize, rating: Rating, sort: Sort) -> String {
        // Ni «todas», E-Hentai ni «Video» tienen URL propia en este
        // camino: `fetch` los descompone antes.
        if matches!(self, Source::Todas | Source::EHentai | Source::Video) {
            return String::new();
        }
        let mut partes: Vec<&str> = tags.split_whitespace().collect();
        // Filtro de contenido en el propio servidor cuando la fuente lo soporta.
        match (self, rating) {
            (Source::Danbooru, Rating::Seguro) => partes.push("rating:general"),
            (Source::Yande, Rating::Seguro) => partes.push("rating:safe"),
            (Source::Xbooru, Rating::Seguro) => partes.push("rating:general"),
            // e621 no filtra con `rating:general`: se depura en cliente (ver `fetch`).
            _ => {}
        }
        // Orden por puntaje cuando la fuente lo soporta.
        match (self, sort) {
            (Source::Danbooru | Source::Yande | Source::E621, Sort::Puntaje) => {
                partes.push("order:score")
            }
            (Source::Safebooru | Source::Xbooru, Sort::Puntaje) => partes.push("sort:score"),
            _ => {}
        }
        // Sin tags la búsqueda queda vacía = lo más reciente (importante:
        // no dejar un «+» colgando delante de los filtros).
        let t = partes.join("+");
        match self {
            Source::Safebooru => format!(
                "https://safebooru.org/index.php?page=dapi&s=post&q=index&json=1&tags={t}&limit=40&pid={page}"
            ),
            Source::Xbooru => format!(
                "https://xbooru.com/index.php?page=dapi&s=post&q=index&json=1&tags={t}&limit=40&pid={page}"
            ),
            Source::Danbooru => format!(
                "https://danbooru.donmai.us/posts.json?tags={t}&limit=40&page={}",
                page + 1
            ),
            Source::Yande => format!(
                "https://yande.re/post.json?tags={t}&limit=40&page={}",
                page + 1
            ),
            Source::E621 => format!(
                "https://e621.net/posts.json?tags={t}&limit=40&page={}",
                page + 1
            ),
            // Inalcanzable: el principio de `endpoint` ya lo devuelve vacío.
            Source::Todas | Source::EHentai | Source::Video => String::new(),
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

    pub const ALL: [Rating; 2] = [Rating::Seguro, Rating::Todo];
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

    pub const ALL: [Sort; 2] = [Sort::Reciente, Sort::Puntaje];
}

#[derive(Clone, Debug)]
pub struct Post {
    pub id: u64,
    pub fuente: Source,
    pub tags: String,
    /// Título propio si la fuente lo da (E-Hentai); vacío en el resto.
    pub titulo: String,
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
    if source == Source::Todas {
        return fetch_todas(agent, tags, page, rating, sort);
    }
    if source == Source::EHentai {
        return fetch_ehentai(agent, tags, page, rating);
    }
    if source == Source::Video {
        return fetch_videos(agent, tags, page, rating, sort);
    }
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

/// Consulta las 5 fuentes a la vez y las mezcla en redonda (una de cada
/// turno), como el feed. Si alguna falla, se sigue con las que respondan;
/// solo falla si no responde ninguna.
fn fetch_todas(
    agent: &ureq::Agent,
    tags: &str,
    page: usize,
    rating: Rating,
    sort: Sort,
) -> Result<Vec<Post>> {
    let buckets: Vec<Vec<Post>> = std::thread::scope(|s| {
        let handles: Vec<_> = Source::ALL
            .iter()
            .map(|&f| {
                let agent = agent.clone();
                s.spawn(move || fetch(&agent, f, tags, page, rating, sort))
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|h| h.join().ok().and_then(Result::ok))
            .collect()
    });
    if buckets.is_empty() {
        anyhow::bail!("ninguna fuente respondió ({tags})");
    }
    Ok(mezcla_redonda(buckets))
}

/// Solo vídeos: consulta en paralelo los boorus que alojan vídeo con su
/// tag de vídeo, se queda únicamente con los que son vídeo de verdad
/// (`is_video`) y los mezcla en redonda como «todas».
fn fetch_videos(
    agent: &ureq::Agent,
    tags: &str,
    page: usize,
    rating: Rating,
    sort: Sort,
) -> Result<Vec<Post>> {
    let buckets: Vec<Vec<Post>> = std::thread::scope(|s| {
        let handles: Vec<_> = Source::VIDEO
            .iter()
            .map(|&f| {
                let agent = agent.clone();
                let etiqueta = f.tag_video();
                let consulta = if tags.trim().is_empty() {
                    etiqueta.to_string()
                } else {
                    format!("{} {}", tags.trim(), etiqueta)
                };
                s.spawn(move || {
                    fetch(&agent, f, &consulta, page, rating, sort)
                        .map(|posts| posts.into_iter().filter(|p| p.is_video).collect::<Vec<_>>())
                })
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|h| h.join().ok().and_then(Result::ok))
            .collect()
    });
    if buckets.is_empty() {
        anyhow::bail!("ninguna fuente de vídeo respondió ({tags})");
    }
    Ok(mezcla_redonda(buckets))
}

/// Mezcla en redonda: la primera de cada balde, luego la segunda… con
/// deduplicación por (fuente, id).
pub fn mezcla_redonda(buckets: Vec<Vec<Post>>) -> Vec<Post> {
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
    posts
}

// ---------- E-Hentai (HTML, sin API) ----------
//
// E-Hentai no tiene API JSON abierta: se lee su HTML con regex (sin
// dependencias pesadas). La URL de imagen lleva `keystamp` y CADUCA, así
// que nunca se guarda: se pide la página `/s/` y se extrae el `src` en el
// momento. Cada bloque del listado trae 20 galerías (paginación `&next=`)
// y cada galería 20 imágenes (paginación `?p=`).

/// División del listado: cada trozo arranca en el thumbnail de una fila.
static EH_FILA: &str = "<div class=\"glthumb\"";
/// Enlace de galería: gid + token.
static EH_GALERIA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"href="https://e-hentai\.org/g/(\d+)/([0-9a-f]+)/""#).unwrap());
/// Título de la galería.
static EH_GLINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"<div class="glink">([^<]*)</div>"#).unwrap());
/// Miniatura (el icono de torrents `g/t.png` se descarta).
static EH_THUMB: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"src="(https://ehgt\.org/[^"]+)""#).unwrap());
/// Tags de la galería (`language:spanish`, `artist:x`…).
static EH_TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"class="gt" title="([^"]+)""#).unwrap());
/// Páginas de imagen de una galería (`/s/{hash}/{gid}-{n}`).
static EH_S: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"href="(https://e-hentai\.org/s/[0-9a-f]+/\d+-\d+)""#).unwrap());
/// Total de imágenes («Showing 1 - 20 of 53 images»).
static EH_TOTAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)of (\d+) images").unwrap());
/// Cursor de la página siguiente del listado (`href="…&next=4409842"`):
/// E-Hentai no pagina por número, sino por el id de la última galería.
static EH_NEXT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"href="[^"]*[?&](?:amp;)?next=(\d+)"#).unwrap());
/// URL fresca de la imagen dentro de una página `/s/`.
static EH_IMG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"id="img" src="([^"]+)""#).unwrap());
/// Reintento de nodo (`onerror="… nl('40582-499274')"`): si el servidor
/// H@H asignado está caído, este parámetro devuelve otro que sí responde.
static EH_NL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"nl\('([^']+)'\)"#).unwrap());

// ---- Metadatos de una galería (vista previa antes de abrirla) ----
/// Título de la galería (`<h1 id="gn">…</h1>`).
static EH_META_TITULO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?s)<h1 id="gn"[^>]*>(.*?)</h1>"#).unwrap());
/// Categoría (`<div id="gdc"><div class="cs ct1">Misc</div></div>`).
static EH_META_CAT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?s)<div id="gdc"[^>]*>\s*<div[^>]*>(.*?)</div>"#).unwrap());
/// Subidor (`<div id="gdn"><a href="…/uploader/jayhn">jayhn</a>`).
static EH_META_SUBIDOR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?s)<div id="gdn"[^>]*>\s*<a[^>]*>([^<]+)</a>"#).unwrap());
/// Filas de datos de la galería (`<td class="gdt1">Length:</td><td…>`).
static EH_META_DATO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)<td class="gdt1">([^<]+):</td>\s*<td class="gdt2"[^>]*>(.*?)</td>"#).unwrap()
});
/// Nota media (`Average: 2.09`) y número de votos.
static EH_META_RATING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?s)id="rating_label"[^>]*>\s*Average:\s*([0-9.]+)"#).unwrap());
static EH_META_VOTOS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?s)id="rating_count"[^>]*>\s*(\d+)"#).unwrap());
/// Fila de tags de la galería (namespace + celda con sus enlaces).
static EH_META_TAG_ROW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)<td class="tc">\s*([^<]*?):\s*</td>\s*<td>(.*?)</td>\s*</tr>"#).unwrap()
});
/// Enlace de un tag: `href="…/tag/namespace:tag"` y su texto visible.
static EH_META_TAG_A: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)href="https://e-hentai\.org/tag/([^"]+)"[^>]*>(.*?)</a>"#).unwrap()
});
/// Cualquier etiqueta HTML (para limpiar textos de datos).
static EH_HTML_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?s)<[^>]*>"#).unwrap());

/// Una página de resultados de búsqueda junto con el cursor para pedir la
/// siguiente (solo lo usa E-Hentai; en el resto de fuentes queda `None`).
pub struct Pagina {
    pub posts: Vec<Post>,
    pub siguiente: Option<u64>,
}

/// URL de búsqueda de E-Hentai. `cursor` es el valor de `next=` tal cual
/// lo da el servidor (id de la última galería del bloque anterior); un
/// número de página no sirve: E-Hentai devolvería el listado vacío.
fn eh_url(tags: &str, cursor: Option<u64>) -> String {
    let t = tags.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut url = format!("https://e-hentai.org/?f_search={}", url_encode(&t));
    if let Some(c) = cursor {
        url.push_str(&format!("&next={c}"));
    }
    url
}

/// Cursor `next=` del enlace «Next >» del listado, si existe.
pub fn parse_eh_siguiente(html: &str) -> Option<u64> {
    EH_NEXT.captures(html)?.get(1)?.as_str().parse().ok()
}

/// Pide un bloque de 25 galerías a E-Hentai. Sin cursor es la primera
/// página; con cursor, la siguiente a ese bloque.
pub fn fetch_ehentai_pagina(
    agent: &ureq::Agent,
    tags: &str,
    cursor: Option<u64>,
    rating: Rating,
) -> Result<Pagina> {
    if rating == Rating::Seguro {
        anyhow::bail!("E-Hentai es solo contenido adulto: elige «todo» en contenido");
    }
    let url = eh_url(tags, cursor);
    let html = agent
        .get(&url)
        .set("User-Agent", UA)
        .call()
        .with_context(|| "búsqueda en E-Hentai")?
        .into_string()
        .context("HTML de E-Hentai")?;
    Ok(Pagina {
        posts: parse_eh_busqueda(&html),
        siguiente: parse_eh_siguiente(&html),
    })
}

/// Resultado de un salto de página en E-Hentai: la página realmente
/// cargada (puede ser anterior a la pedida si se acabaron los resultados)
/// y la caché de cursores actualizada.
pub struct SaltoEh {
    pub indice: usize,
    pub pagina: Pagina,
    pub cursores: Vec<Option<u64>>,
}

/// Recorre la cadena de cursores `next=` de E-Hentai hasta `target`
/// (0-based). `cursores[i]` es el cursor para pedir la página `i`; si ya
/// se conoce el de `target`, se pide directa. `pedir` hace la petición de
/// una página y `progreso(pagina_actual, target)` devuelve `false` para
/// cancelar (otra búsqueda tomó el relevo). Devuelve `None` si se canceló.
fn recorrer_eh(
    target: usize,
    mut cursores: Vec<Option<u64>>,
    mut pedir: impl FnMut(Option<u64>) -> Result<Pagina>,
    mut progreso: impl FnMut(usize, usize) -> bool,
) -> Result<Option<SaltoEh>> {
    if cursores.is_empty() {
        cursores.push(None);
    }
    // El cursor conocido más lejano que no pase de la página pedida.
    let inicio = (0..=target)
        .rev()
        .find(|&i| i == 0 || (i < cursores.len() && cursores[i].is_some()))
        .unwrap_or(0);
    let mut actual = inicio;
    let mut pag = pedir(cursores.get(inicio).copied().flatten())?;
    if !progreso(actual, target) {
        return Ok(None);
    }
    while actual < target {
        let Some(c) = pag.siguiente else {
            break;
        };
        if cursores.len() <= actual + 1 {
            cursores.resize(actual + 2, None);
        }
        cursores[actual + 1] = Some(c);
        actual += 1;
        pag = pedir(Some(c))?;
        if !progreso(actual, target) {
            return Ok(None);
        }
    }
    Ok(Some(SaltoEh {
        indice: actual,
        pagina: pag,
        cursores,
    }))
}

/// Salta a la página `target` (0-based) de E-Hentai recorriendo la cadena
/// `next=` desde la caché de cursores, con una pausa de cortesía entre
/// peticiones. Devuelve la página alcanzada y la caché actualizada.
pub fn fetch_ehentai_salto(
    agent: &ureq::Agent,
    tags: &str,
    target: usize,
    rating: Rating,
    cursores: Vec<Option<u64>>,
    progreso: impl FnMut(usize, usize) -> bool,
) -> Result<Option<SaltoEh>> {
    let mut primera = true;
    let mut pedir = |cursor: Option<u64>| -> Result<Pagina> {
        if !primera {
            std::thread::sleep(std::time::Duration::from_millis(120));
        }
        primera = false;
        fetch_ehentai_pagina(agent, tags, cursor, rating)
    };
    recorrer_eh(target, cursores, &mut pedir, progreso)
}

/// Camino de compatibilidad: devuelve la página `page` (0-based). Si no
/// hay cursor conocido para ella, avanza siguiendo los enlaces `next`.
pub fn fetch_ehentai(
    agent: &ureq::Agent,
    tags: &str,
    page: usize,
    rating: Rating,
) -> Result<Vec<Post>> {
    if page == 0 {
        return Ok(fetch_ehentai_pagina(agent, tags, None, rating)?.posts);
    }
    let mut pag = fetch_ehentai_pagina(agent, tags, None, rating)?;
    for _ in 1..=page {
        let Some(c) = pag.siguiente else {
            return Ok(Vec::new());
        };
        pag = fetch_ehentai_pagina(agent, tags, Some(c), rating)?;
    }
    Ok(pag.posts)
}

/// Como `fetch`, pero acepta el cursor de la página pedida (E-Hentai) y
/// devuelve el cursor de la siguiente. Para el resto de fuentes se comporta
/// igual que `fetch`.
pub fn fetch_pagina(
    agent: &ureq::Agent,
    source: Source,
    tags: &str,
    page: usize,
    cursor: Option<u64>,
    rating: Rating,
    sort: Sort,
) -> Result<Pagina> {
    if source != Source::EHentai {
        let posts = fetch(agent, source, tags, page, rating, sort)?;
        return Ok(Pagina {
            posts,
            siguiente: None,
        });
    }
    if page == 0 {
        return fetch_ehentai_pagina(agent, tags, None, rating);
    }
    if let Some(c) = cursor {
        return fetch_ehentai_pagina(agent, tags, Some(c), rating);
    }
    // Salto directo a una página sin cursor guardado: hay que recorrer
    // la cadena de `next` desde la primera hasta llegar a ella.
    let mut pag = fetch_ehentai_pagina(agent, tags, None, rating)?;
    for _ in 1..=page {
        let Some(c) = pag.siguiente else {
            return Ok(Pagina {
                posts: Vec::new(),
                siguiente: None,
            });
        };
        pag = fetch_ehentai_pagina(agent, tags, Some(c), rating)?;
    }
    Ok(pag)
}

/// Parsea el listado de búsqueda: devuelve una galería por fila.
pub fn parse_eh_busqueda(html: &str) -> Vec<Post> {
    let mut out = Vec::new();
    for trozo in html.split(EH_FILA).skip(1) {
        // El primer enlace `/g/` del trozo es el de ESTA fila (el de la
        // siguiente aparece después de su propio thumbnail).
        let Some(g) = EH_GALERIA.captures(trozo) else {
            continue;
        };
        let Ok(gid) = g[1].parse::<u64>() else {
            continue;
        };
        let token = g[2].to_string();
        let titulo = EH_GLINK
            .captures(trozo)
            .map(|c| html_dec(&c[1]))
            .unwrap_or_default();
        // El thumb va primero en el trozo; el icono de torrents (g/t.png)
        // aparece después y se descarta.
        let thumb = EH_THUMB
            .captures_iter(trozo)
            .map(|c| c[1].to_string())
            .find(|u| !u.contains("/g/t.png"))
            .unwrap_or_default();
        let tags = EH_TAG
            .captures_iter(trozo)
            .map(|c| html_dec(&c[1]))
            .collect::<Vec<_>>()
            .join(" ");
        if titulo.is_empty() && tags.is_empty() {
            continue;
        }
        out.push(Post {
            id: gid,
            fuente: Source::EHentai,
            tags: format!("{titulo} {tags}").trim().to_string(),
            titulo: titulo.clone(),
            // E-Hentai no da votos en el listado; el score queda en 0
            // (las páginas de la galería se leen al abrirla).
            score: 0,
            thumb,
            view: format!("https://e-hentai.org/g/{gid}/{token}/"),
            full: String::new(),
            width: 0,
            height: 0,
            is_video: false,
        });
    }
    out
}

/// URLs de las páginas de imagen de una galería (20 por bloque `?p=`).
pub fn parse_eh_paginas(html: &str) -> Vec<String> {
    EH_S.captures_iter(html).map(|c| c[1].to_string()).collect()
}

/// Total de imágenes de la galería («Showing 1 - 20 of 53 images»).
pub fn parse_eh_total(html: &str) -> Option<usize> {
    EH_TOTAL.captures(html)?.get(1)?.as_str().parse().ok()
}

/// URL fresca de la imagen dentro de una página `/s/` (caduca: pedirla
/// siempre de nuevo, sin cachear).
pub fn parse_eh_imagen(html: &str) -> Option<String> {
    Some(html_dec(&EH_IMG.captures(html)?[1]))
}

/// Token `nl` que la propia página usa cuando su nodo de imágenes falla.
pub fn parse_eh_nl(html: &str) -> Option<String> {
    Some(EH_NL.captures(html)?[1].to_string())
}

/// Datos de una galería de E-Hentai que se muestran en la vista previa.
#[derive(Clone, Debug, Default)]
pub struct EhMeta {
    pub titulo: String,
    pub categoria: String,
    pub subidor: String,
    pub fecha: String,
    pub idioma: String,
    pub tamano: String,
    pub paginas: usize,
    pub favoritos: String,
    pub rating: Option<f32>,
    pub votos: u32,
    /// Tags como (namespace, tag) ya decodificados: («artist», «ekynoxe»).
    pub tags: Vec<(String, String)>,
}

impl EhMeta {
    /// Nombres de artista etiquetados (puede no haber ninguno).
    pub fn artistas(&self) -> Vec<&str> {
        self.tags
            .iter()
            .filter(|(ns, _)| ns.eq_ignore_ascii_case("artist"))
            .map(|(_, t)| t.as_str())
            .collect()
    }
}

/// Lee los metadatos de la página de una galería de E-Hentai.
pub fn parse_eh_meta(html: &str) -> EhMeta {
    let mut m = EhMeta::default();
    if let Some(c) = EH_META_TITULO.captures(html) {
        m.titulo = limpio(&html_dec(&c[1]));
    }
    if let Some(c) = EH_META_CAT.captures(html) {
        m.categoria = limpio(&html_dec(&c[1]));
    }
    if let Some(c) = EH_META_SUBIDOR.captures(html) {
        m.subidor = limpio(&html_dec(&c[1]));
    }
    for c in EH_META_DATO.captures_iter(html) {
        let clave = c[1].trim();
        let valor = limpio(&html_dec(&c[2]));
        match clave {
            "Posted" => m.fecha = valor,
            "Language" => m.idioma = valor,
            "File Size" => m.tamano = valor,
            "Favorited" => m.favoritos = valor,
            "Length" => {
                m.paginas = valor
                    .split_whitespace()
                    .next()
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(0);
            }
            _ => {}
        }
    }
    if m.paginas == 0 {
        m.paginas = parse_eh_total(html).unwrap_or(0);
    }
    if let Some(c) = EH_META_RATING.captures(html) {
        m.rating = c[1].parse().ok();
    }
    if let Some(c) = EH_META_VOTOS.captures(html) {
        m.votos = c[1].parse().unwrap_or(0);
    }
    for fila in EH_META_TAG_ROW.captures_iter(html) {
        let ns_fila = fila[1].trim().to_string();
        for c in EH_META_TAG_A.captures_iter(&fila[2]) {
            let completo = pct_dec(&c[1]);
            let (ns, tag) = match completo.split_once(':') {
                Some((ns, t)) => (ns.trim().to_string(), t.trim().to_string()),
                None => (ns_fila.clone(), completo.trim().to_string()),
            };
            if tag.is_empty() {
                continue;
            }
            let visible = limpio(&html_dec(&c[2]));
            let tag = if visible.is_empty() { tag } else { visible };
            if !m.tags.iter().any(|(n, t)| n == &ns && t == &tag) {
                m.tags.push((ns, tag));
            }
        }
    }
    m
}

/// Quita etiquetas HTML y normaliza espacios.
fn limpio(s: &str) -> String {
    let sin = EH_HTML_TAG.replace_all(s, " ");
    sin.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Decodifica `+` y `%XX` de un href de tag.
fn pct_dec(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < b.len() => {
                let h = (b[i + 1] as char).to_digit(16);
                let l = (b[i + 2] as char).to_digit(16);
                if let (Some(h), Some(l)) = (h, l) {
                    out.push((h * 16 + l) as u8);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Decodifica las entidades HTML más comunes de los títulos.
fn html_dec(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

/// Codifica para usar en la query de búsqueda (`f_search=`).
pub fn url_encode(s: &str) -> String {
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

/// ¿La URL apunta a un vídeo que Android (MediaPlayer) puede reproducir?
/// Solo formatos reales y sin query/fragment: fuera .avi/.swf/.zip/.mov y
/// miniaturas jpg/png que a veces venían marcadas como vídeo.
fn es_video_reproducible(u: &str) -> bool {
    let limpia = u
        .split('#')
        .next()
        .unwrap_or(u)
        .split('?')
        .next()
        .unwrap_or(u)
        .to_ascii_lowercase();
    [".mp4", ".webm", ".m4v"]
        .iter()
        .any(|e| limpia.ends_with(e))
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
                if t.is_empty() {
                    str_of(it, "tags")
                } else {
                    t
                }
            };
            let media = if !file.is_empty() {
                file.as_str()
            } else {
                view.as_str()
            };
            let es_vid = es_video_reproducible(media);
            (
                thumb,
                view,
                file,
                num_of(it, "width") as u32,
                num_of(it, "height") as u32,
                num_of(it, "score"),
                tags,
                es_vid,
            )
        }
        Source::Danbooru => {
            let full = str_of(it, "file_url");
            let large = str_of(it, "large_file_url");
            let view = if full.is_empty() {
                large.clone()
            } else {
                full.clone()
            };
            let ext = str_of(it, "file_ext");
            let media = if !full.is_empty() {
                full.as_str()
            } else {
                view.as_str()
            };
            let ext_ok = matches!(ext.as_str(), "webm" | "mp4" | "m4v");
            let es_vid = ext_ok || es_video_reproducible(media);
            (
                str_of(it, "preview_file_url"),
                view,
                full,
                num_of(it, "image_width") as u32,
                num_of(it, "image_height") as u32,
                num_of(it, "score"),
                str_of(it, "tag_string"),
                es_vid,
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
                    if webp.is_empty() {
                        full.clone()
                    } else {
                        webp
                    }
                }
            };
            let meta = files.get("meta")?;
            let ext = str_of(meta, "ext");
            let score = it
                .pointer("/stats/score/total")
                .and_then(Value::as_i64)
                .unwrap_or(0);
            let ext_ok = matches!(ext.as_str(), "webm" | "mp4" | "m4v");
            let es_vid = ext_ok || es_video_reproducible(&full);
            (
                thumb,
                view,
                full,
                num_of(original, "width") as u32,
                num_of(original, "height") as u32,
                score,
                tags_listed(it),
                es_vid,
            )
        }
        // Inalcanzable: `fetch` descompone «todas», E-Hentai y «Video» antes.
        Source::Todas | Source::EHentai | Source::Video => return None,
    };
    if view.is_empty() {
        return None;
    }
    Some(Post {
        id: id as u64,
        fuente: source,
        tags,
        titulo: String::new(),
        score,
        thumb,
        view,
        full,
        width,
        height,
        is_video,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn post(fuente: Source, id: u64) -> Post {
        Post {
            id,
            fuente,
            tags: String::new(),
            titulo: String::new(),
            score: 0,
            thumb: String::new(),
            view: String::new(),
            full: String::new(),
            width: 0,
            height: 0,
            is_video: false,
        }
    }

    /// «todas las fuentes» mezcla en redonda y no duplica (fuente, id).
    #[test]
    fn mezcla_redonda_integra_sin_duplicados() {
        let a = vec![post(Source::Danbooru, 1), post(Source::Danbooru, 2)];
        let b = vec![post(Source::E621, 1), post(Source::E621, 2)]; // id 1 repetido OTRA fuente
        let c = vec![post(Source::Yande, 7)];
        let mezcla = mezcla_redonda(vec![a, b, c]);

        // Round-robin: primera de cada balde, luego las segundas.
        let claves: Vec<(Source, u64)> = mezcla.iter().map(|p| (p.fuente, p.id)).collect();
        assert_eq!(
            claves,
            vec![
                (Source::Danbooru, 1),
                (Source::E621, 1),
                (Source::Yande, 7),
                (Source::Danbooru, 2),
                (Source::E621, 2),
            ]
        );
        // Los IDs colisionan entre boorus pero aquí no se pisan.
        assert_eq!(mezcla.len(), 5);
    }

    /// Un balde vacío no estropea la mezcla y «todas» sin resultados es error.
    #[test]
    fn mezcla_con_baldes_vacios() {
        let mezcla = mezcla_redonda(vec![vec![], vec![post(Source::Xbooru, 3)], vec![]]);
        assert_eq!(mezcla.len(), 1);
        assert_eq!(mezcla[0].fuente, Source::Xbooru);
    }

    /// El selector ofrece «todas» + E-Hentai + las 5 fuentes; el selftest
    /// base (y «todas»), solo los 5 boorus.
    #[test]
    fn combo_con_todas_y_all_sin_todas() {
        assert_eq!(Source::EN_COMBO.len(), 8);
        assert_eq!(Source::EN_COMBO[0], Source::Todas);
        assert_eq!(Source::ALL.len(), 5);
        assert!(!Source::ALL.contains(&Source::Todas));
        assert!(!Source::ALL.contains(&Source::Video));
        assert!(Source::EN_COMBO.contains(&Source::Video));
        assert!(!Source::VIDEO.contains(&Source::EHentai));
        assert!(!Source::VIDEO.contains(&Source::Safebooru));
        assert!(Source::VIDEO.contains(&Source::Yande));
        // Etiquetas y ayuda sin textos vacíos.
        for s in Source::EN_COMBO {
            assert!(!s.label().is_empty());
            assert!(!s.ayuda().is_empty());
        }
    }

    /// E-Hentai: una fila REAL del listado → una galería completa.
    #[test]
    fn eh_busqueda_parsea_fila_real() {
        let html = r#"<div class="glthumb" id="it4357143" style=""><div><img style="" alt="[Ekynoxe] Grilfriend Revenge Español" title="[Ekynoxe] Grilfriend Revenge Español" src="https://ehgt.org/w/02/520/57298-3wtsf22q.webp" /></div><div><div><div class="cn ct2" >Doujinshi</div><div  id="postedpop_4357143">2026-11-25 23:39</div></div><div><div class="ir" style=""></div><div>53 pages</div></div></div></div><div><div  id="posted_4357143">2026-11-25 23:39</div><div class="ir" style=""></div><div class="gldown"><a href="https://e-hentai.org/gallerytorrents.php?gid=4357143&amp;t=571e08f874"  rel="nofollow"><img src="https://ehgt.org/g/t.png" alt="T" title="Show torrents" /></a></div></div></td><td class="gl3c glname"  ><a href="https://e-hentai.org/g/4357143/571e08f874/"><div class="glink">[Ekynoxe] Grilfriend Revenge Español</div><div><div class="gt" title="language:spanish">spanish</div><div class="gt" title="language:translated">translated</div><div class="gt" title="artist:ekynoxe">ekynoxe</div><div class="gt" title="female:femdom">f:femdom</div></div></a></td><td class="gl4c glhide"><div><a href="https://e-hentai.org/uploader/Dios+J">Dios J</a></div><div>53 pages</div></td></tr><tr>"#;
        let gals = parse_eh_busqueda(html);
        assert_eq!(gals.len(), 1, "una fila = una galería");
        let g = &gals[0];
        assert_eq!(g.id, 4357143);
        assert_eq!(g.fuente, Source::EHentai);
        assert_eq!(g.view, "https://e-hentai.org/g/4357143/571e08f874/");
        assert!(g.thumb.starts_with("https://ehgt.org/"), "{}", g.thumb);
        assert!(g.tags.contains("language:spanish"), "{}", g.tags);
        assert!(g.tags.contains("Ekynoxe"), "{}", g.tags);
        // Sin votos, sin vídeo y sin imagen propia: se resuelve al abrirla.
        assert_eq!(g.score, 0);
        assert!(!g.is_video);
        assert!(g.full.is_empty());
        assert!(g.width == 0 && g.height == 0);
    }

    /// Páginas `/s/` de una galería y su total («of 53 images»).
    #[test]
    fn eh_paginas_y_total() {
        let html = r#"Showing 1 - 20 of 53 images href="https://e-hentai.org/s/02f6854f8b/4357143-1" href="https://e-hentai.org/s/e09ea61faa/4357143-2" href="https://e-hentai.org/s/9e2b218ba1/4357143-3""#;
        let paginas = parse_eh_paginas(html);
        assert_eq!(paginas.len(), 3);
        assert_eq!(paginas[0], "https://e-hentai.org/s/02f6854f8b/4357143-1");
        assert_eq!(paginas[2], "https://e-hentai.org/s/9e2b218ba1/4357143-3");
        assert_eq!(parse_eh_total(html), Some(53));
    }

    /// E-Hentai pagina con un cursor (`next=<id de la última galería>`),
    /// no con un número de página: la URL debe llevar el cursor tal cual.
    #[test]
    fn eh_paginacion_por_cursor() {
        let html =
            r#"<a href="https://e-hentai.org/?f_search=femboy&amp;next=4409842">Next &gt;</a>"#;
        assert_eq!(parse_eh_siguiente(html), Some(4409842));
        assert_eq!(parse_eh_siguiente("<a>sin paginación</a>"), None);
        let primera = eh_url("femboy language:spanish", None);
        assert!(primera.starts_with("https://e-hentai.org/?f_search="));
        assert!(!primera.contains("next="), "{primera}");
        let segunda = eh_url("femboy language:spanish", Some(4409842));
        assert!(segunda.ends_with("&next=4409842"), "{segunda}");
        // Nunca el viejo `next=25 * página`, que E-Hentai devolvía vacío.
        assert!(!segunda.contains("next=25"), "{segunda}");
    }

    /// La URL de imagen se extrae en el momento: lleva keystamp y caduca,
    /// así que nunca se guarda (ni se cachea) — solo se pide y se usa.
    #[test]
    fn eh_imagen_fresca() {
        let html = r#"id="img" src="https://zpymmbh.deospqqoeghh.hath.network/h/02f6854f8b60249b2f0a23e607a0c0a32b2f1829-72108-896-1280-wbp/keystamp=1795658100-61bf3bac4f;fileindex=252057298;xres=org/202606231559181.webp""#;
        let src = parse_eh_imagen(html).expect("hay id=img");
        assert!(src.contains("keystamp="), "{src}");
        assert!(src.ends_with(".webp"), "{src}");
        // Nada de qué agarrarse → None, sin inventar URLs.
        assert!(parse_eh_imagen("<html><body>404</body></html>").is_none());
        assert!(parse_eh_paginas("<html></html>").is_empty());
        assert!(parse_eh_total("sin datos").is_none());
        assert!(parse_eh_busqueda("").is_empty());
        // El icono de torrents (g/t.png) no se cuela como miniatura.
        let sin_thumb = r#"<div class="glthumb"><img src="https://ehgt.org/g/t.png" /></div>"#;
        assert!(parse_eh_busqueda(sin_thumb).is_empty());
    }

    /// Metadatos de una galería real (#4405583): título, categoría,
    /// subidor, datos, nota, votos y tags por namespace (artist incluido).
    #[test]
    fn eh_meta_parsea_galeria_real() {
        let html = r##"<div id="gd2"><h1 id="gn">Nanorumi-Pretty-Pridot-Femboy-Ver.-PART-3 [AI Generated]</h1></div>
<div id="gmid"><div id="gd3"><div id="gdc"><div class="cs ct1" onclick="document.location='https://e-hentai.org/misc'">Misc</div></div>
<div id="gdn"><a href="https://e-hentai.org/uploader/jayhn">jayhn</a>&nbsp; <a href="#">x</a></div></div>
<div id="gdd"><table><tr><td class="gdt1">Posted:</td><td class="gdt2">2026-12-14 23:58</td></tr>
<tr><td class="gdt1">Language:</td><td class="gdt2">Japanese &nbsp;</td></tr>
<tr><td class="gdt1">File Size:</td><td class="gdt2">38.04 MiB</td></tr>
<tr><td class="gdt1">Length:</td><td class="gdt2">20 pages</td></tr>
<tr><td class="gdt1">Favorited:</td><td class="gdt2" id="favcount">57 times</td></tr></table></div>
<div id="gdr"><table><tr><td id="grt3"><span id="rating_count">23</span></td></tr><tr><td id="rating_label" colspan="3">Average: 2.09</td></tr></table></div>
<div id="taglist"><table>
<tr><td class="tc">language:</td><td><div id="td_language:english" class="gtl"><a id="ta_language:english" href="https://e-hentai.org/tag/language:english">english</a></div></td></tr>
<tr><td class="tc">male:</td><td><div id="td_male:tomgirl" class="gtl"><a href="https://e-hentai.org/tag/male:tomgirl">tomgirl</a></div></td></tr>
<tr><td class="tc">artist:</td><td><div id="td_artist:ruin_abyss" class="gtl"><a href="https://e-hentai.org/tag/artist:ruin+abyss">ruin abyss</a></div></td></tr>
<tr><td class="tc">other:</td><td><div id="td_other:ai_generated" class="gtl"><a href="https://e-hentai.org/tag/other:ai+generated">ai generated</a></div></td></tr>
</table></div>"##;
        let m = parse_eh_meta(html);
        assert_eq!(
            m.titulo,
            "Nanorumi-Pretty-Pridot-Femboy-Ver.-PART-3 [AI Generated]"
        );
        assert_eq!(m.categoria, "Misc");
        assert_eq!(m.subidor, "jayhn");
        assert_eq!(m.fecha, "2026-12-14 23:58");
        assert_eq!(m.idioma, "Japanese");
        assert_eq!(m.tamano, "38.04 MiB");
        assert_eq!(m.paginas, 20);
        assert_eq!(m.favoritos, "57 times");
        assert_eq!(m.rating, Some(2.09));
        assert_eq!(m.votos, 23);
        assert_eq!(m.artistas(), vec!["ruin abyss"]);
        assert!(
            m.tags
                .iter()
                .any(|(n, t)| n == "other" && t == "ai generated")
        );
        // Sin datos no inventa nada.
        let vacio = parse_eh_meta("<html></html>");
        assert!(vacio.titulo.is_empty() && vacio.tags.is_empty());
        assert!(vacio.artistas().is_empty());
    }

    /// E-Hentai está en el selector pero FUERA de «todas» (5 boorus) y
    /// del bucle base del selftest.
    #[test]
    fn eh_fuera_de_todas() {
        assert!(!Source::ALL.contains(&Source::EHentai));
        assert!(Source::EN_COMBO.contains(&Source::EHentai));
        assert_ne!(Source::Todas, Source::EHentai);
    }

    fn pagina_falsa(siguiente: Option<u64>) -> Pagina {
        Pagina {
            posts: Vec::new(),
            siguiente,
        }
    }

    /// Saltar a la página 3 recorre 0 → 1 → 2 y guarda todos los cursores.
    #[test]
    fn salto_eh_recorre_y_cachea_cursores() {
        let mut pedidas = Vec::new();
        let mut avisos = Vec::new();
        let res = recorrer_eh(
            2,
            vec![None],
            |c| {
                pedidas.push(c);
                Ok(pagina_falsa(match c {
                    None => Some(101),
                    Some(101) => Some(202),
                    Some(202) => Some(303),
                    _ => None,
                }))
            },
            |actual, total| {
                avisos.push((actual, total));
                true
            },
        )
        .unwrap()
        .expect("no cancelado");
        assert_eq!(res.indice, 2);
        assert_eq!(pedidas, vec![None, Some(101), Some(202)]);
        assert_eq!(res.cursores, vec![None, Some(101), Some(202)]);
        assert_eq!(res.pagina.siguiente, Some(303));
        assert_eq!(avisos, vec![(0, 2), (1, 2), (2, 2)]);
    }

    /// Con cursores ya en caché no se vuelve a empezar por la primera.
    #[test]
    fn salto_eh_reutiliza_la_cache() {
        let mut pedidas = Vec::new();
        let res = recorrer_eh(
            3,
            vec![None, Some(101), Some(202)],
            |c| {
                pedidas.push(c);
                Ok(pagina_falsa(match c {
                    Some(202) => Some(303),
                    Some(303) => Some(404),
                    _ => None,
                }))
            },
            |_, _| true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(pedidas, vec![Some(202), Some(303)]);
        assert_eq!(res.indice, 3);
        assert_eq!(res.cursores, vec![None, Some(101), Some(202), Some(303)]);
    }

    /// Si la cadena se acaba antes de la página pedida, se queda en la
    /// última; y cancelar no pide más páginas.
    #[test]
    fn salto_eh_para_en_la_ultima_y_cancela() {
        let res = recorrer_eh(
            5,
            vec![None],
            |c| Ok(pagina_falsa(if c.is_none() { Some(101) } else { None })),
            |_, _| true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(res.indice, 1);
        assert_eq!(res.pagina.siguiente, None);
        assert_eq!(res.cursores, vec![None, Some(101)]);

        let mut llamadas = 0;
        let res = recorrer_eh(
            4,
            vec![None],
            |_| {
                llamadas += 1;
                Ok(pagina_falsa(Some(101)))
            },
            |_, _| false,
        )
        .unwrap();
        assert!(res.is_none());
        assert_eq!(llamadas, 1, "al cancelar no pide más páginas");
    }
}
