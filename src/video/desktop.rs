//! Reproducción de vídeo **dentro** de la aplicación.
//!
//! ffmpeg decodifica el archivo a `rawvideo` RGBA en un hilo y cada fotograma
//! se sube a una textura de egui (≈24-30 fps). El sonido lo pone un
//! reproductor **sin ventana** (mpv `--no-video`, o ffplay `-nodisp`)
//! acompañando al vídeo: se sincroniza al arrancar y en cada salto.
//!
//! Nada de ventanas externas salvo que la persona lo pida a propósito con
//! [`abrir_con`], que por defecto usa el reproductor del sistema.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use eframe::egui;

/// ¿Tras el vídeo por consola? (con `FH_DEBUG=1`, como el resto de la app)
fn debug() -> bool {
    static D: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *D.get_or_init(|| std::env::var_os("FH_DEBUG").is_some())
}

/// Lo que el hilo de vídeo le cuenta a la interfaz.
pub enum VMsg {
    Estado(String),
    /// Descarga del archivo en curso: bytes leídos y totales (0 si el
    /// servidor no dio `Content-Length`).
    Progreso {
        hechas: u64,
        total: u64,
    },
    Listo {
        w: u32,
        h: u32,
        dur: f32,
        archivo: PathBuf,
    },
    Frame {
        w: u32,
        h: u32,
        /// Fotograma ya en `Color32`: los bytes de ffmpeg entran solos.
        pix: Vec<egui::Color32>,
    },
    /// Fin natural del clip.
    Fin,
    Error(String),
}

/// Reproductor de un vídeo, vivo mientras el visor lo muestre.
pub struct Reproductor {
    /// id del post (para descartar mensajes de otro vídeo).
    pub id: u64,
    pub tex: Option<egui::TextureHandle>,
    /// tamaño del fotograma que se está decodificando.
    pub w: u32,
    pub h: u32,
    /// duración en segundos (0 si ffprobe no la dio).
    pub dur: f32,
    /// posición actual en segundos.
    pub pos: f32,
    pub playing: bool,
    pub muted: bool,
    /// ¿El vídeo es opaco? Se decide con el primer fotograma (`None` =
    /// aún no se ha visto ninguno).
    opaco: Option<bool>,
    /// texto de estado («descargando…», error…); vacío cuando todo va bien.
    pub estado: String,
    /// Descarga del archivo en marcha: (bytes leídos, total). `None`
    /// cuando no toca bajar o ya acabó; la interfaz saca la barra.
    pub bajando: Option<(u64, u64)>,
    /// Último % de descarga logueado, en decenas (para no inundar el log).
    prog_log: i32,

    ctx: egui::Context,
    tx: SyncSender<VMsg>,
    rx: Receiver<VMsg>,
    /// apaga el decodificador en marcha (al pausar, buscar o parar).
    vivo: Arc<AtomicBool>,
    archivo: Option<PathBuf>,
    audio: Option<Child>,
    /// para avanzar el reloj con el tiempo real.
    t_tick: Instant,
}

impl Reproductor {
    /// Descarga el archivo (si hace falta), lo mide y arranca la reproducción.
    pub fn arrancar(id: u64, agent: Arc<ureq::Agent>, url: String, ctx: egui::Context) -> Self {
        let (tx, rx) = sync_channel(4);
        let vivo = Arc::new(AtomicBool::new(true));
        let (tx2, ctx2) = (tx.clone(), ctx.clone());
        std::thread::spawn(move || preparar(&agent, &url, &tx2, &ctx2));
        Self {
            id,
            ctx,
            tx,
            rx,
            vivo,
            tex: None,
            w: 0,
            h: 0,
            dur: 0.0,
            pos: 0.0,
            playing: true,
            muted: false,
            opaco: None,
            estado: "descargando el vídeo…".into(),
            bajando: None,
            prog_log: -1,
            archivo: None,
            audio: None,
            t_tick: Instant::now(),
        }
    }

    /// Archivo local ya descargado (para abrirlo fuera si se desea).
    pub fn local(&self) -> Option<PathBuf> {
        self.archivo.clone()
    }

    pub fn archivo_listo(&self) -> bool {
        self.archivo.is_some()
    }

    /// Trae a la interfaz los mensajes pendientes y actualiza la textura.
    pub fn pump(&mut self, ctx: &egui::Context) {
        let mut iter = 0u64;
        // Acotado: como máximo 6 mensajes por llamada. Si no, con un
        // fotograma caro el bucle no deja tiempo a `tick` ni a que egui
        // pinte la ventana.
        while iter < 6
            && let Ok(msg) = self.rx.try_recv()
        {
            iter += 1;
            match msg {
                VMsg::Estado(e) => self.estado = e,
                VMsg::Progreso { hechas, total } => {
                    self.bajando = Some((hechas, total));
                    if let Some(pct) = (hechas * 100).checked_div(total) {
                        let pct = pct as i32;
                        if pct / 10 != self.prog_log / 10 {
                            self.prog_log = pct;
                            if debug() {
                                eprintln!("[fh] vídeo: bajando {pct}%");
                            }
                        }
                    }
                }
                VMsg::Listo { w, h, dur, archivo } => {
                    if debug() {
                        eprintln!("[fh] vídeo listo: {w}x{h}, {dur:.1}s");
                    }
                    self.w = w;
                    self.h = h;
                    if self.dur <= 0.0 {
                        self.dur = dur;
                    }
                    self.archivo = Some(archivo.clone());
                    self.estado.clear();
                    self.bajando = None;
                    // El reloj empieza aquí: la descarga no cuenta como reproducción.
                    self.t_tick = Instant::now();
                    if self.playing {
                        self.arrancar_decodificador(&archivo, self.pos);
                        self.encender_audio();
                    } else if debug() {
                        // Pausa durante la descarga: la preparación no se
                        // corta (el archivo llega igual) y aquí se espera.
                        eprintln!("[fh] vídeo listo — en pausa, esperando ▶");
                    }
                    if !self.playing && self.tex.is_none() {
                        self.estado = "en pausa — pulsa ▶".into();
                    }
                }
                VMsg::Frame { w, h, mut pix } => {
                    let primer = self.tex.is_none();
                    // Opaco (lo normal): RGBA recto con alfa 255 es idéntico
                    // a premultiplicado, así que los bytes ya son un
                    // `Color32` válido y llegan a la textura sin convertirse.
                    if !*self
                        .opaco
                        .get_or_insert_with(|| pix.iter().all(|c| c.is_opaque()))
                    {
                        premultiplicar(&mut pix);
                    }
                    let img = egui::ColorImage::new([w as usize, h as usize], pix);
                    match &mut self.tex {
                        Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                        None => {
                            self.tex = Some(ctx.load_texture(
                                "femheaven-video",
                                img,
                                egui::TextureOptions::LINEAR,
                            ));
                        }
                    }
                    self.w = w;
                    self.h = h;
                    self.estado.clear();
                    if primer && debug() {
                        eprintln!("[fh] vídeo: primer fotograma {w}x{h}");
                    }
                    // Pausado: con un fotograma basta, cortamos la decodificación.
                    if !self.playing {
                        self.vivo.store(false, Ordering::Relaxed);
                    }
                }
                VMsg::Fin => {
                    if debug() {
                        eprintln!("[fh] vídeo: fin del clip");
                    }
                    if self.playing {
                        if self.dur <= 0.0 {
                            self.dur = self.pos;
                        }
                        self.pos = self.dur;
                        self.playing = false;
                        self.matar_audio();
                    }
                }
                VMsg::Error(e) => {
                    if debug() {
                        eprintln!("[fh] vídeo error: {e}");
                    }
                    self.estado = e;
                    self.bajando = None;
                    self.playing = false;
                    self.matar_audio();
                }
            }
        }
    }

    /// Avanza el reloj de posición con el tiempo real.
    /// Solo cuenta cuando el archivo ya está listo: la descarga no es
    /// reproducción.
    pub fn tick(&mut self) {
        self.vigilar_audio();
        if !self.playing || self.archivo.is_none() {
            self.t_tick = Instant::now();
            return;
        }
        let dt = self.t_tick.elapsed().as_secs_f32();
        self.t_tick = Instant::now();
        self.pos += dt;
        if self.dur > 0.0 && self.pos > self.dur {
            self.pos = self.dur;
        }
    }

    /// Limpia el reproductor de audio si ya terminó (evita zombis).
    fn vigilar_audio(&mut self) {
        if let Some(a) = &mut self.audio
            && a.try_wait().ok().flatten().is_some()
        {
            if debug() {
                eprintln!("[fh] audio: el reproductor terminó solo");
            }
            self.audio = None;
        }
    }

    pub fn play_pause(&mut self) {
        if self.playing {
            self.pausar();
        } else {
            self.reanudar();
        }
    }

    pub fn pausar(&mut self) {
        if !self.playing {
            return;
        }
        self.playing = false;
        self.vivo.store(false, Ordering::Relaxed);
        self.matar_audio();
        self.t_tick = Instant::now();
        if debug() {
            eprintln!(
                "[fh] vídeo: pausa en {:.1}s{}",
                self.pos,
                if self.archivo.is_none() {
                    " (durante la descarga)"
                } else {
                    ""
                }
            );
        }
    }

    pub fn reanudar(&mut self) {
        if self.playing {
            return;
        }
        if debug() {
            eprintln!(
                "[fh] vídeo: reanudar en {:.1}s (archivo: {})",
                self.pos,
                if self.archivo.is_some() {
                    "sí"
                } else {
                    "aún no"
                }
            );
        }
        if self.dur > 0.0 && self.pos >= self.dur {
            self.pos = 0.0;
        }
        self.playing = true;
        self.t_tick = Instant::now();
        if let Some(a) = self.archivo.clone() {
            if self.w > 0 && self.h > 0 {
                self.arrancar_decodificador(&a, self.pos);
            }
            self.encender_audio();
        }
    }

    /// Salto a `seg` segundos (reproducido o no).
    pub fn buscar(&mut self, seg: f32) {
        let mut s = seg.max(0.0);
        if self.dur > 0.0 {
            s = s.min(self.dur);
        }
        if debug() {
            eprintln!("[fh] vídeo: salto a {s:.1}s (desde {:.1}s)", self.pos);
        }
        self.pos = s;
        self.t_tick = Instant::now();
        self.matar_audio();
        if let Some(a) = self.archivo.clone()
            && self.w > 0
            && self.h > 0
        {
            self.arrancar_decodificador(&a, s);
        }
        if self.playing {
            self.encender_audio();
        }
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        if debug() {
            eprintln!(
                "[fh] vídeo: silencio {}",
                if muted { "activado" } else { "desactivado" }
            );
        }
        if muted {
            self.matar_audio();
        } else if self.playing {
            self.encender_audio();
        }
    }

    /// Lanza un decodificador nuevo (corta el anterior si lo hay).
    fn arrancar_decodificador(&mut self, archivo: &Path, pos: f32) {
        self.vivo.store(false, Ordering::Relaxed);
        let vivo = Arc::new(AtomicBool::new(true));
        self.vivo = vivo.clone();
        let (w, h) = (self.w, self.h);
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let archivo = archivo.to_path_buf();
        std::thread::spawn(move || decodificar(&archivo, w, h, pos, &tx, &vivo, &ctx));
    }

    /// Sonido sin ventana, desde la posición actual.
    fn encender_audio(&mut self) {
        if self.audio.is_some() || self.muted {
            return;
        }
        let Some(a) = self.archivo.clone() else {
            return;
        };
        self.audio = arrancar_audio(&a, self.pos);
    }

    fn matar_audio(&mut self) {
        if let Some(mut a) = self.audio.take() {
            let _ = a.kill();
            let _ = a.wait();
        }
    }
}

impl Drop for Reproductor {
    fn drop(&mut self) {
        self.vivo.store(false, Ordering::Relaxed);
        self.matar_audio();
    }
}

// ---------- hilos ----------

/// Descarga y mide el vídeo. El decodificador lo arranca la interfaz al
/// recibir [`VMsg::Listo`] (así el reloj no se adelanta y no hay dos
/// decodificadores compitiendo).
fn preparar(agent: &ureq::Agent, url: &str, tx: &SyncSender<VMsg>, ctx: &egui::Context) {
    if !mandar_preparacion(tx, VMsg::Estado("descargando el vídeo…".into()), ctx) {
        return;
    }
    let archivo = match descargar(agent, url, tx, ctx) {
        Ok(a) => a,
        Err(e) => {
            let _ = tx.send(VMsg::Error(format!("{e:#}")));
            ctx.request_repaint();
            return;
        }
    };
    // Ojo con el «vivo»: eso es del decodificador y pausar lo apaga.
    // Antes se miraba aquí y pausar en mitad de la descarga tumbaba el
    // hilo: el vídeo se quedaba cargando para siempre. El canal cerrado
    // (visor fuera) sí corta, y lo comprueban los `mandar` de abajo.
    if !mandar_preparacion(tx, VMsg::Estado("midiendo el vídeo…".into()), ctx) {
        return;
    }
    let (nw, nh, dur) = match medir(&archivo) {
        Ok(v) => v,
        Err(e) => {
            let _ = tx.send(VMsg::Error(format!("{e:#}")));
            ctx.request_repaint();
            return;
        }
    };
    let (w, h) = ajustar(nw, nh);
    // Si no se puede mandar, el visor ya está cerrado: no hay nada que hacer.
    let _ = mandar_preparacion(tx, VMsg::Listo { w, h, dur, archivo }, ctx);
    // El decodificador lo arranca la interfaz al procesar Listo.
}

/// Trae el archivo a la caché local (o devuelve el que ya esté),
/// mandando `VMsg::Progreso` para que el visor enseñe su barra.
fn descargar(
    agent: &ureq::Agent,
    url: &str,
    tx: &SyncSender<VMsg>,
    ctx: &egui::Context,
) -> Result<PathBuf> {
    // Un archivo local (una favorita ya guardada): no hay nada que bajar.
    if !url.starts_with("http") {
        let p = PathBuf::from(url);
        if p.exists() {
            return Ok(p);
        }
        bail!("no encuentro el archivo {url}");
    }
    let dir = crate::jobs::cache_dir();
    std::fs::create_dir_all(&dir).context("no pude crear la caché")?;
    let key = format!("{:016x}", crate::jobs::fnv64(url));
    let dest = dir.join(format!("{key}.vid"));
    if dest.exists() && dest.metadata().is_ok_and(|m| m.len() > 0) {
        return Ok(dest);
    }
    let tmp = dir.join(format!("{key}.vid.descarga"));
    {
        let resp = agent
            .get(url)
            .set("User-Agent", crate::booru::UA)
            .call()
            .with_context(|| format!("descarga de {url}"))?;
        let total: u64 = resp
            .header("Content-Length")
            .and_then(|h| h.parse().ok())
            .unwrap_or(0);
        let mut reader = resp.into_reader();
        let mut file = std::fs::File::create(&tmp).context("no pude crear el archivo")?;
        let mut buf = [0u8; 64 * 1024];
        let mut hechas = 0u64;
        let mut ultimo = Instant::now();
        loop {
            let n = reader.read(&mut buf).context("la descarga se cortó")?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])
                .context("no pude escribir el vídeo")?;
            hechas += n as u64;
            // Aviso para la barra como mucho cada 150 ms; si el visor
            // ya no está (canal cerrado), aquí se corta la descarga.
            if ultimo.elapsed() >= Duration::from_millis(150) {
                ultimo = Instant::now();
                if !mandar_preparacion(tx, VMsg::Progreso { hechas, total }, ctx) {
                    let _ = std::fs::remove_file(&tmp);
                    bail!("visor cerrado: descarga cancelada");
                }
            }
        }
    }
    std::fs::rename(&tmp, &dest).context("no pude guardar el vídeo")?;
    Ok(dest)
}

/// Tamaño y duración del clip con ffprobe.
fn medir(archivo: &Path) -> Result<(u32, u32, f32)> {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-show_entries",
            "format=duration",
            "-of",
            "json",
        ])
        .arg(archivo)
        .output()
        .context("no encuentro ffprobe (¿tienes ffmpeg instalado?)")?;
    if !out.status.success() {
        bail!("ffprobe no pudo leer ese vídeo");
    }
    let v: serde_json::Value =
        serde_json::from_slice(&out.stdout).context("ffprobe devolvió algo raro")?;
    let st = v
        .get("streams")
        .and_then(serde_json::Value::as_array)
        .and_then(|a| a.first())
        .context("ese archivo no tiene pista de vídeo")?;
    let w = st
        .get("width")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0) as u32;
    let h = st
        .get("height")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0) as u32;
    if w == 0 || h == 0 {
        bail!("no pude leer las dimensiones del vídeo");
    }
    let dur = v
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(serde_json::Value::as_str)
        .and_then(|s| s.parse::<f32>().ok())
        .unwrap_or(0.0)
        .max(0.0);
    Ok((w, h, dur))
}

/// Encuadra el vídeo dentro de un cuadro de 1024 px para que la CPU no se queje.
fn ajustar(w: u32, h: u32) -> (u32, u32) {
    const TOPE: f32 = 1024.0;
    let s = (TOPE / w as f32).min(TOPE / h as f32).min(1.0);
    let tw = (((w as f32 * s) as u32) & !1).max(2);
    let th = (((h as f32 * s) as u32) & !1).max(2);
    (tw, th)
}

/// Decodifica a RGBA y manda cada fotograma a la interfaz.
fn decodificar(
    archivo: &Path,
    w: u32,
    h: u32,
    pos: f32,
    tx: &SyncSender<VMsg>,
    vivo: &AtomicBool,
    ctx: &egui::Context,
) {
    let mut child = match lanzar_ffmpeg(archivo, w, h, pos) {
        Ok(c) => c,
        Err(e) => {
            let _ = tx.send(VMsg::Error(format!("ffmpeg: {e:#}")));
            ctx.request_repaint();
            return;
        }
    };
    let Some(mut out) = child.stdout.take() else {
        let _ = tx.send(VMsg::Error("ffmpeg no dio salida".into()));
        ctx.request_repaint();
        return;
    };
    let pixels = (w as usize) * (h as usize);
    // El búfer ya es `Color32` (RGBA = 4 bytes, alineado): ffmpeg escribe
    // los bytes encima y el fotograma llega a la interfaz sin conversiones.
    let mut buf: Vec<egui::Color32> = vec![egui::Color32::TRANSPARENT; pixels];
    let mut fin = false;
    while vivo.load(Ordering::Relaxed) {
        match leer_frame(&mut out, bytemuck::cast_slice_mut(&mut buf)) {
            Ok(()) => {
                let msg = VMsg::Frame {
                    w,
                    h,
                    pix: std::mem::take(&mut buf),
                };
                if !mandar(tx, msg, vivo, ctx) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return;
                }
                buf = vec![egui::Color32::TRANSPARENT; pixels];
            }
            Err(_) => {
                fin = true;
                break;
            }
        }
    }
    if fin && vivo.load(Ordering::Relaxed) {
        let _ = tx.send(VMsg::Fin);
        ctx.request_repaint();
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn lanzar_ffmpeg(archivo: &Path, w: u32, h: u32, pos: f32) -> Result<Child> {
    let mut c = Command::new("ffmpeg");
    // -re: lee a ritmo de tiempo real, para que los fotogramas no se
    // adelanten al reloj ni al audio.
    c.args(["-v", "error", "-nostdin", "-re"]);
    if pos > 0.05 {
        c.arg("-ss").arg(format!("{pos:.2}"));
    }
    c.arg("-i")
        .arg(archivo)
        .arg("-an")
        .arg("-vf")
        .arg(format!("scale={w}:{h}"))
        .args(["-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    sin_huerfanos(&mut c);
    c.spawn().context("no pude arrancar ffmpeg")
}

/// Los vídeos con alfa (raros): `Color32` guarda el color premultiplicado y
/// ffmpeg escribe RGBA recto, así que hay que escalar los canales por la
/// opacidad. Los opacos no pasan por aquí: con alfa 255 los bytes ya son
/// correctos y no se tocan.
fn premultiplicar(pix: &mut [egui::Color32]) {
    for c in pix.iter_mut() {
        let [r, g, b, a] = c.to_array();
        let m = |v: u8| ((v as u16 * a as u16) / 255) as u8;
        *c = egui::Color32::from_rgba_premultiplied(m(r), m(g), m(b), a);
    }
}

/// Lee un fotograma completo (o devuelve error si se corta la salida).
fn leer_frame(r: &mut impl Read, buf: &mut [u8]) -> std::io::Result<()> {
    let mut off = 0;
    while off < buf.len() {
        let n = r.read(&mut buf[off..])?;
        if n == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        off += n;
    }
    Ok(())
}

/// Envía sin bloquearse para siempre: si nadie escucha, se corta limpio.
fn mandar<T>(tx: &SyncSender<T>, mut msg: T, vivo: &AtomicBool, ctx: &egui::Context) -> bool {
    loop {
        if !vivo.load(Ordering::Relaxed) {
            return false;
        }
        match tx.try_send(msg) {
            Ok(()) => {
                ctx.request_repaint();
                return true;
            }
            Err(TrySendError::Full(m)) => {
                msg = m;
                std::thread::sleep(Duration::from_millis(8));
            }
            Err(TrySendError::Disconnected(_)) => return false,
        }
    }
}

/// Como [`mandar`], pero solo cancela si el canal se cierra (visor
/// fuera). El `vivo` es cosa del decodificador — pausar lo apaga — y no
/// debe interrumpir la preparación: pausar durante la descarga es
/// legal y el archivo se acaba de todos modos.
fn mandar_preparacion<T>(tx: &SyncSender<T>, mut msg: T, ctx: &egui::Context) -> bool {
    loop {
        match tx.try_send(msg) {
            Ok(()) => {
                ctx.request_repaint();
                return true;
            }
            Err(TrySendError::Full(m)) => {
                msg = m;
                std::thread::sleep(Duration::from_millis(8));
            }
            Err(TrySendError::Disconnected(_)) => return false,
        }
    }
}

// ---------- sonido ----------

/// Reproductor de audio sin ventana desde `pos` segundos.
fn arrancar_audio(archivo: &Path, pos: f32) -> Option<Child> {
    if comando_disponible("mpv") {
        let mut c = Command::new("mpv");
        c.args(["--no-video", "--no-terminal", "--really-quiet"]);
        if pos > 0.05 {
            c.arg("--start").arg(format!("{pos:.2}"));
        }
        c.arg(archivo)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        sin_huerfanos(&mut c);
        if let Ok(ch) = c.spawn() {
            return Some(ch);
        }
    }
    if comando_disponible("ffplay") {
        let mut c = Command::new("ffplay");
        c.args(["-nodisp", "-autoexit", "-loglevel", "quiet"]);
        if pos > 0.05 {
            c.arg("-ss").arg(format!("{pos:.2}"));
        }
        c.arg(archivo)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        sin_huerfanos(&mut c);
        if let Ok(ch) = c.spawn() {
            return Some(ch);
        }
    }
    None
}

fn comando_disponible(nombre: &str) -> bool {
    Command::new(nombre)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Linux: los hijos (ffmpeg y el audio) mueren con la app, así nunca queda
/// un reproductor huérfano sonando en segundo plano.
#[cfg(target_os = "linux")]
fn sin_huerfanos(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    let _ = unsafe {
        cmd.pre_exec(|| {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        })
    };
}

#[cfg(not(target_os = "linux"))]
fn sin_huerfanos(_cmd: &mut Command) {}

// ---------- apertura externa (a petición) ----------

/// Abre el vídeo **fuera** de FemHeaven con un programa concreto
/// (`prog` vacío = el reproductor por defecto del sistema: xdg-open,
/// con mpv o ffplay como respaldo). Devuelve el nombre de lo usado.
pub fn abrir_con(ruta: &str, prog: &str) -> Result<String> {
    if prog.is_empty() {
        if Command::new("xdg-open")
            .arg(ruta)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok()
        {
            return Ok("el reproductor por defecto de tu sistema".into());
        }
        for cand in ["mpv", "ffplay"] {
            if let Ok(q) = lanzar(cand, ruta) {
                return Ok(q);
            }
        }
        bail!("no encuentro xdg-open, mpv ni ffplay");
    }
    lanzar(prog, ruta)
}

/// Lanza `prog ruta` (sin ventana ni terminal) y devuelve su nombre.
fn lanzar(prog: &str, ruta: &str) -> Result<String> {
    if !comando_disponible(prog) {
        bail!("no tienes {prog} instalado");
    }
    Command::new(prog)
        .arg(ruta)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("no pude arrancar {prog}"))?;
    Ok(prog.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Genera un clip de prueba (1 s, 128×96, 10 fps) y devuelve su ruta.
    fn clip_de_prueba() -> Option<PathBuf> {
        let dir = std::env::temp_dir().join("fh_video_test");
        let _ = std::fs::create_dir_all(&dir);
        let clip = dir.join("clip.mp4");
        let ok = Command::new("ffmpeg")
            .args([
                "-y",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=128x96:rate=10:duration=1",
            ])
            .arg(&clip)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok && clip.exists() {
            Some(clip)
        } else {
            eprintln!("ffmpeg no disponible: test omitido");
            None
        }
    }

    /// Recorre el clip entero por el mismo cauce que usa el reproductor
    /// interno (ffprobe → ffmpeg → fotogramas RGBA por tubería).
    #[test]
    fn decodifica_un_clip() {
        let Some(clip) = clip_de_prueba() else {
            return;
        };

        // medir: dimensiones y duración.
        let (w, h, dur) = medir(&clip).expect("ffprobe debe leer el clip");
        assert_eq!((w, h), (128, 96));
        assert!((dur - 1.0).abs() < 0.25, "duración rara: {dur}");

        // ajustar: sin escalar cuando ya cabe.
        assert_eq!(ajustar(w, h), (128, 96));
        assert_eq!(ajustar(4096, 2048), (1024, 512));

        // Fotogramas completos por tubería (1 s a 10 fps ≈ 10).
        let (tw, th) = ajustar(w, h);
        let mut child = lanzar_ffmpeg(&clip, tw, th, 0.0).expect("ffmpeg arranca");
        let mut out = child.stdout.take().expect("ffmpeg con salida");
        let bytes = tw as usize * th as usize * 4;
        let mut buf = vec![0u8; bytes];
        let mut n = 0;
        while leer_frame(&mut out, &mut buf).is_ok() {
            n += 1;
        }
        let _ = child.kill();
        let _ = child.wait();
        assert!((8..=14).contains(&n), "fotogramas leídos: {n}");

        // Salto a mitad de clip: sigue dando fotogramas.
        let mut child = lanzar_ffmpeg(&clip, tw, th, 0.5).expect("ffmpeg con salto");
        let mut out = child.stdout.take().expect("ffmpeg con salida");
        let mut n2 = 0;
        while leer_frame(&mut out, &mut buf).is_ok() {
            n2 += 1;
        }
        let _ = child.kill();
        let _ = child.wait();
        assert!((3..=8).contains(&n2), "fotogramas tras el salto: {n2}");
    }

    /// El reproductor interno completo: arranca, mide, pinta fotogramas,
    /// pausa, salta y se detiene limpio (sin ventanas).
    #[test]
    fn reproductor_interno() {
        let Some(clip) = clip_de_prueba() else {
            return;
        };
        let ctx = egui::Context::default();
        let agent = Arc::new(
            ureq::AgentBuilder::new()
                .timeout(Duration::from_secs(10))
                .build(),
        );
        let mut v = Reproductor::arrancar(1, agent, clip.display().to_string(), ctx.clone());

        // Espera a que llegue el primer fotograma.
        let t0 = Instant::now();
        while v.tex.is_none() && t0.elapsed() < Duration::from_secs(20) {
            v.pump(&ctx);
            v.tick();
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(v.tex.is_some(), "no llegó ningún fotograma: {}", v.estado);
        assert!(v.dur > 0.5, "duración no leída: {}", v.dur);
        assert!(v.playing, "debería estar reproduciendo");
        assert_eq!(v.w, 128);
        assert_eq!(v.h, 96);

        // Pausa, salto y reanudación.
        v.pausar();
        assert!(!v.playing);
        v.buscar(0.4);
        assert!((v.pos - 0.4).abs() < 0.01, "posición: {}", v.pos);
        v.reanudar();
        assert!(v.playing);

        // Que el reloj avance tras reanudar (sin bloquearse).
        let t1 = Instant::now();
        let antes = v.pos;
        while v.pos <= antes && t1.elapsed() < Duration::from_secs(5) {
            v.pump(&ctx);
            v.tick();
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(v.pos > antes, "el reloj no avanzó tras reanudar");

        // Mudo sin cortar la imagen.
        v.set_muted(true);
        assert!(v.muted);
        v.set_muted(false);
        assert!(!v.muted);

        drop(v); // mata decodificador y audio
    }

    /// El fotograma llega a la textura sin conversiones: los bytes de
    /// ffmpeg se escriben en un búfer `Color32` (lo hace `decodificar`) y de
    /// ahí se mueve tal cual. Con alfa sí hay que premultiplicar.
    #[test]
    fn convierte_fotograma() {
        // Opaco: los bytes caen directos en el búfer y salen redondos.
        let mut pix = vec![egui::Color32::TRANSPARENT; 4];
        let destino: &mut [u8] = bytemuck::cast_slice_mut(&mut pix);
        destino.copy_from_slice(&[
            255, 0, 0, 255, // rojo
            0, 255, 0, 255, // verde
            0, 0, 255, 255, // azul
            255, 255, 255, 255, // blanco
        ]);
        assert_eq!(pix[0], egui::Color32::from_rgb(255, 0, 0));
        assert_eq!(pix[1], egui::Color32::from_rgb(0, 255, 0));
        assert_eq!(pix[2], egui::Color32::from_rgb(0, 0, 255));
        assert_eq!(pix[3], egui::Color32::WHITE);
        assert!(
            pix.iter().all(|c| c.is_opaque()),
            "un vídeo normal se queda opaco: no hay nada que convertir"
        );

        // Con alfa: hay que premultiplicar en sitio (una sola vez por vídeo).
        let mut pix = vec![egui::Color32::TRANSPARENT; 4];
        let destino: &mut [u8] = bytemuck::cast_slice_mut(&mut pix);
        destino.copy_from_slice(&[
            255, 0, 0, 128, // rojo al 50%
            10, 20, 30, 0, // transparente con color
            0, 0, 0, 0, 0, 0, 0, 0,
        ]);
        assert!(!pix.iter().all(|c| c.is_opaque()));
        premultiplicar(&mut pix);
        assert_eq!(
            pix[0],
            egui::Color32::from_rgba_unmultiplied(255, 0, 0, 128)
        );
        // Un píxel transparente queda negro, sin resto de color.
        assert_eq!(pix[1], egui::Color32::TRANSPARENT);
    }

    /// Regresión de M26: pausar **durante la descarga** del vídeo no debe
    /// tumbar el hilo de preparación. `vivo` es cosa del decodificador
    /// (pausar lo apaga): `mandar` lo respeta y corta, pero
    /// `mandar_preparacion` solo se corta si el visor se cierra (canal
    /// cerrado). Antes las dos usaban `vivo` y el vídeo se quedaba en
    /// «descargando…» para siempre.
    #[test]
    fn pausa_durante_descarga_no_corta_la_preparacion() {
        let ctx = egui::Context::default();
        let (tx, rx) = std::sync::mpsc::sync_channel::<VMsg>(8);
        let vivo = AtomicBool::new(false); // en pausa

        // El decodificador sí se corta con `vivo=false`…
        assert!(!mandar(&tx, VMsg::Estado("frame".into()), &vivo, &ctx));
        assert!(rx.try_recv().is_err());

        // …pero la preparación sigue: el archivo se acaba de todos modos.
        assert!(mandar_preparacion(
            &tx,
            VMsg::Progreso {
                hechas: 3,
                total: 10
            },
            &ctx
        ));
        assert!(matches!(
            rx.try_recv(),
            Ok(VMsg::Progreso {
                hechas: 3,
                total: 10
            })
        ));

        // Visor fuera (canal cerrado): ahí sí se corta la descarga.
        drop(rx);
        assert!(!mandar_preparacion(&tx, VMsg::Estado("x".into()), &ctx));
    }
}
