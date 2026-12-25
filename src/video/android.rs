//! Reproductor de vídeo en Android dentro de la app.
//!
//! Descarga el archivo a caché (con User-Agent, como en escritorio) y lo
//! reproduce con `android.media.MediaPlayer` sobre una `SurfaceTexture`
//! (textura OES de OpenGL). El fotograma se pinta dentro de egui con un
//! `PaintCallback` de glow, así el vídeo queda incrustado en el visor.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail};
use eframe::egui;
use eframe::egui::mutex::Mutex as EguiMutex;
use eframe::egui_glow;
use eframe::glow::{self, HasContext};

pub enum VMsg {
    Estado(String),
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
    Error(String),
}

#[derive(Clone, Copy, Debug, Default)]
struct Tam {
    w: u32,
    h: u32,
}

/// Estado GL/Java creado en el hilo de render (donde vive el contexto GL).
struct GlVideo {
    tex: glow::Texture,
    program: glow::Program,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    surface_texture: jni::objects::GlobalRef,
    surface: jni::objects::GlobalRef,
    player: jni::objects::GlobalRef,
}

struct Compartido {
    /// Archivo descargado y listo para reproducir.
    archivo: Mutex<Option<PathBuf>>,
    /// Tamaño del vídeo (lo da MediaPlayer tras preparar).
    tam: Mutex<Tam>,
    /// Duración en ms (la da MediaPlayer).
    dur_ms: Mutex<i32>,
    /// Error de reproducción para mostrar en la UI.
    error: Mutex<Option<String>>,
    /// ¿Hay que arrancar/pausar/buscar?
    orden: Mutex<Orden>,
    gl: EguiMutex<Option<GlVideo>>,
    vivo: AtomicBool,
}

#[derive(Default)]
struct Orden {
    /// Posición pedida en ms (seek) o None.
    seek_ms: Option<i32>,
    /// Cambio de play/pause pendiente de aplicar.
    playing: Option<bool>,
    muted: Option<bool>,
}

pub struct Reproductor {
    pub id: u64,
    pub tex: Option<egui::TextureHandle>,
    pub w: u32,
    pub h: u32,
    pub dur: f32,
    pub pos: f32,
    pub playing: bool,
    pub muted: bool,
    pub estado: String,
    pub bajando: Option<(u64, u64)>,

    rx: Receiver<VMsg>,
    archivo: Option<PathBuf>,
    compartido: Arc<Compartido>,
    t_tick: Instant,
}
fn jni_con<T, F>(f: F) -> Result<T>
where
    F: FnOnce(&mut jni::JNIEnv) -> Result<T>,
{
    let ctx = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }
        .map_err(|e| anyhow!("no pude tomar la JavaVM: {e}"))?;
    let mut env = vm
        .attach_current_thread()
        .map_err(|e| anyhow!("JNI: no pude adjuntar el hilo: {e}"))?;
    // Red de seguridad: nunca entrar a JNI con una excepción pendiente.
    limpiar_excepcion(&mut env);
    f(&mut env)
}

fn global(env: &jni::JNIEnv, obj: jni::objects::JObject) -> Result<jni::objects::GlobalRef> {
    env.new_global_ref(obj)
        .map_err(|e| anyhow!("JNI global ref: {e}"))
}

fn limpiar_excepcion(env: &mut jni::JNIEnv) {
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
}

/// Toma la excepción Java pendiente (si la hay), la limpia y devuelve su
/// texto. Si no se limpia, cualquier `FindClass` posterior aborta el proceso.
fn tomar_excepcion(env: &mut jni::JNIEnv) -> Option<String> {
    if !env.exception_check().unwrap_or(false) {
        return None;
    }
    let ex = env.exception_occurred().ok();
    limpiar_excepcion(env);
    let mut msg = "excepción de Java".to_string();
    if let Some(ex) = ex {
        let r = env.call_method(&ex, "toString", "()Ljava/lang/String;", &[]);
        limpiar_excepcion(env);
        if let Ok(v) = r {
            if let Ok(o) = v.l() {
                let js = jni::objects::JString::from(o);
                if let Ok(s) = env.get_string(&js) {
                    msg = s.to_string_lossy().into_owned();
                }
                limpiar_excepcion(env);
            }
        }
    }
    Some(msg)
}

/// Convierte un resultado JNI en `anyhow::Result` dejando SIEMPRE el hilo sin
/// excepción pendiente. `jni 0.21` devuelve `JavaException` sin limpiarla;
/// aquí se toma su mensaje, se limpia y se devuelve un error legible.
fn jni_paso<T>(env: &mut jni::JNIEnv, r: jni::errors::Result<T>, que: &str) -> Result<T> {
    match r {
        Ok(v) => {
            if let Some(e) = tomar_excepcion(env) {
                bail!("{que}: {e}");
            }
            Ok(v)
        }
        Err(jni::errors::Error::JavaException) => {
            let e = tomar_excepcion(env).unwrap_or_else(|| "excepción de Java".into());
            bail!("{que}: {e}");
        }
        Err(e) => {
            limpiar_excepcion(env);
            bail!("{que}: {e}");
        }
    }
}

/// Igual que [`jni_paso`], pero para llamadas que devuelven algo que no nos
/// importa si falla (pausa, volumen, liberar…): nunca deja excepción pendiente.
fn jni_ignorar<T>(env: &mut jni::JNIEnv, r: jni::errors::Result<T>, que: &str) {
    let _ = jni_paso(env, r, que);
}

/// Suelta un MediaPlayer y su Surface/SurfaceTexture por JNI sin dejar
/// excepciones pendientes (p. ej. si `prepare` falló antes).
fn soltar_reproductor(
    env: &mut jni::JNIEnv,
    player: &jni::objects::GlobalRef,
    surface: &jni::objects::GlobalRef,
    surface_texture: &jni::objects::GlobalRef,
) {
    limpiar_excepcion(env);
    let r = env.call_method(player.as_obj(), "stop", "()V", &[]);
    jni_ignorar(env, r, "stop");
    let r = env.call_method(player.as_obj(), "release", "()V", &[]);
    jni_ignorar(env, r, "release");
    let r = env.call_method(surface.as_obj(), "release", "()V", &[]);
    jni_ignorar(env, r, "surface.release");
    let r = env.call_method(surface_texture.as_obj(), "release", "()V", &[]);
    jni_ignorar(env, r, "surfacetexture.release");
    limpiar_excepcion(env);
}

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

impl Reproductor {
    pub fn arrancar(id: u64, agent: Arc<ureq::Agent>, url: String, ctx: egui::Context) -> Self {
        let (tx, rx) = sync_channel(8);
        let compartido = Arc::new(Compartido {
            archivo: Mutex::new(None),
            tam: Mutex::new(Tam::default()),
            dur_ms: Mutex::new(0),
            error: Mutex::new(None),
            orden: Mutex::new(Orden::default()),
            gl: EguiMutex::new(None),
            vivo: AtomicBool::new(true),
        });
        let tx2 = tx.clone();
        let ctx2 = ctx.clone();
        let comp2 = compartido.clone();
        std::thread::spawn(move || preparar(&agent, &url, &tx2, &ctx2, &comp2));
        Self {
            id,
            rx,
            tex: None,
            w: 0,
            h: 0,
            dur: 0.0,
            pos: 0.0,
            playing: true,
            muted: false,
            estado: "descargando el vídeo…".into(),
            bajando: None,
            archivo: None,
            compartido,
            t_tick: Instant::now(),
        }
    }

    pub fn local(&self) -> Option<PathBuf> {
        self.archivo.clone()
    }

    pub fn archivo_listo(&self) -> bool {
        self.archivo.is_some()
    }

    pub fn pump(&mut self, ctx: &egui::Context) {
        let mut iter = 0u64;
        while iter < 6 {
            iter += 1;
            let Ok(msg) = self.rx.try_recv() else {
                break;
            };
            match msg {
                VMsg::Estado(e) => self.estado = e,
                VMsg::Progreso { hechas, total } => {
                    self.bajando = Some((hechas, total));
                }
                VMsg::Listo { w, h, dur, archivo } => {
                    self.w = w;
                    self.h = h;
                    self.dur = dur;
                    self.archivo = Some(archivo);
                    self.estado.clear();
                    self.bajando = None;
                    self.t_tick = Instant::now();
                }
                VMsg::Error(e) => {
                    self.estado = e;
                    self.bajando = None;
                    self.playing = false;
                }
            }
        }
        // Tamaño y duración reales reportados por MediaPlayer.
        let tam = *self.compartido.tam.lock().unwrap();
        if tam.w > 0 && tam.h > 0 {
            self.w = tam.w;
            self.h = tam.h;
        }
        let dur_ms = *self.compartido.dur_ms.lock().unwrap();
        if dur_ms > 0 {
            self.dur = dur_ms as f32 / 1000.0;
        }
        if self.estado.is_empty() {
            if let Some(e) = self.compartido.error.lock().unwrap().clone() {
                self.estado = e;
                self.playing = false;
                self.bajando = None;
            }
        }
        ctx.request_repaint_after(Duration::from_millis(33));
    }

    pub fn tick(&mut self) {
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
        self.compartido.orden.lock().unwrap().playing = Some(false);
    }

    pub fn reanudar(&mut self) {
        if self.playing {
            return;
        }
        if self.dur > 0.0 && self.pos >= self.dur {
            self.pos = 0.0;
            self.compartido.orden.lock().unwrap().seek_ms = Some(0);
        }
        self.playing = true;
        self.compartido.orden.lock().unwrap().playing = Some(true);
        self.t_tick = Instant::now();
    }

    pub fn buscar(&mut self, seg: f32) {
        let mut s = seg.max(0.0);
        if self.dur > 0.0 {
            s = s.min(self.dur);
        }
        self.pos = s;
        self.t_tick = Instant::now();
        self.compartido.orden.lock().unwrap().seek_ms = Some((s * 1000.0) as i32);
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        self.compartido.orden.lock().unwrap().muted = Some(muted);
    }

    /// Pinta el vídeo en `rect` usando la textura OES del MediaPlayer.
    /// Debe llamarse desde el visor móvil cuando el vídeo está listo.
    pub fn pintar(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        if self.archivo.is_none() {
            return;
        }
        let compartido = self.compartido.clone();
        let playing = self.playing;
        let muted = self.muted;
        let cb = egui_glow::CallbackFn::new(move |info, painter| {
            let gl = painter.gl();
            asegurar_gl(gl, &compartido, playing, muted);
            dibujar(gl, &compartido, info, painter);
        });
        ui.painter().add(egui::PaintCallback {
            rect,
            callback: Arc::new(cb),
        });
    }
}

impl Drop for Reproductor {
    fn drop(&mut self) {
        self.compartido.vivo.store(false, Ordering::Relaxed);
        // La liberación real de GL/Java ocurre si el callback llegó a crear
        // recursos: los marcamos como muertos y el siguiente paint no haría nada.
        // Para soltar ahora el MediaPlayer (y parar el audio) lo hacemos por JNI.
        let glv = self.compartido.gl.lock().take();
        if let Some(g) = glv {
            // No tenemos el gl aquí de forma segura; soltamos Java y dejamos que
            // los IDs GL se filtren hasta el cierre (el visor se usa poco).
            let _ = jni_con(|env| {
                soltar_reproductor(env, &g.player, &g.surface, &g.surface_texture);
                Ok(())
            });
        }
    }
}
fn preparar(
    agent: &ureq::Agent,
    url: &str,
    tx: &SyncSender<VMsg>,
    ctx: &egui::Context,
    comp: &Compartido,
) {
    if !mandar_preparacion(tx, VMsg::Estado("descargando el vídeo…".into()), ctx) {
        return;
    }
    let archivo = match descargar(agent, url, tx, ctx, comp) {
        Ok(a) => a,
        Err(e) => {
            let _ = tx.send(VMsg::Error(format!("{e:#}")));
            ctx.request_repaint();
            return;
        }
    };
    if !comp.vivo.load(Ordering::Relaxed) {
        return;
    }
    *comp.archivo.lock().unwrap() = Some(archivo.clone());
    // Duración/tamaño reales los rellenará el MediaPlayer al preparar.
    let _ = mandar_preparacion(
        tx,
        VMsg::Listo {
            w: 0,
            h: 0,
            dur: 0.0,
            archivo,
        },
        ctx,
    );
}

fn descargar(
    agent: &ureq::Agent,
    url: &str,
    tx: &SyncSender<VMsg>,
    ctx: &egui::Context,
    comp: &Compartido,
) -> Result<PathBuf> {
    if !url.starts_with("http") {
        let p = PathBuf::from(url);
        if p.exists() {
            return Ok(p);
        }
        bail!("no encuentro el archivo {url}");
    }
    let dir = crate::jobs::cache_dir();
    std::fs::create_dir_all(&dir).context("no pude crear la caché")?;
    // Sufijo por extensión para que MediaPlayer reconozca el contenedor.
    let ext = if url.contains(".webm") { "webm" } else { "mp4" };
    let key = format!("{:016x}", crate::jobs::fnv64(url));
    let dest = dir.join(format!("{key}.{ext}"));
    if dest.exists() && dest.metadata().is_ok_and(|m| m.len() > 0) {
        return Ok(dest);
    }
    let tmp = dir.join(format!("{key}.{ext}.descarga"));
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
            use std::io::{Read, Write};
            let n = reader.read(&mut buf).context("la descarga se cortó")?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])
                .context("no pude escribir el vídeo")?;
            hechas += n as u64;
            if ultimo.elapsed() >= Duration::from_millis(150) {
                ultimo = Instant::now();
                if !comp.vivo.load(Ordering::Relaxed) {
                    let _ = std::fs::remove_file(&tmp);
                    bail!("visor cerrado: descarga cancelada");
                }
                if !mandar_preparacion(tx, VMsg::Progreso { hechas, total }, ctx) {
                    let _ = std::fs::remove_file(&tmp);
                    bail!("visor cerrado: descarga cancelada");
                }
            }
        }
    }
    // Ciertos MP4 (marca iso5 con ctts de flags raros) hacen que el extractor
    // de Android los rechace; se normalizan antes de darlos por buenos.
    let _ = super::mp4fix::normalizar(&tmp);
    std::fs::rename(&tmp, &dest).context("no pude guardar el vídeo")?;
    Ok(dest)
}

const OES: u32 = 0x8D65;

fn asegurar_gl(gl: &glow::Context, comp: &Compartido, playing: bool, muted: bool) {
    if !comp.vivo.load(Ordering::Relaxed) {
        return;
    }
    let archivo = comp.archivo.lock().unwrap().clone();
    let Some(archivo) = archivo else {
        return;
    };

    let mut guard = comp.gl.lock();
    if guard.is_none() {
        match crear_gl(gl, &archivo, playing, muted, comp) {
            Ok(g) => *guard = Some(g),
            Err(e) => {
                let msg = format!("No pude reproducir este vídeo: {e}");
                *comp.error.lock().unwrap() = Some(msg);
                comp.vivo.store(false, Ordering::Relaxed);
                return;
            }
        }
    }
    let Some(g) = guard.as_mut() else {
        return;
    };

    // Aplicar órdenes pendientes.
    let (seek, play, mute) = {
        let mut o = comp.orden.lock().unwrap();
        (o.seek_ms.take(), o.playing.take(), o.muted.take())
    };
    let _ = jni_con(|env| {
        if let Some(ms) = seek {
            let r = env.call_method(
                g.player.as_obj(),
                "seekTo",
                "(I)V",
                &[jni::objects::JValue::Int(ms)],
            );
            jni_ignorar(env, r, "seekTo");
        }
        if let Some(p) = play {
            let r = if p {
                env.call_method(g.player.as_obj(), "start", "()V", &[])
            } else {
                env.call_method(g.player.as_obj(), "pause", "()V", &[])
            };
            jni_ignorar(env, r, if p { "start" } else { "pause" });
        }
        if let Some(m) = mute {
            let vol = if m { 0.0f32 } else { 1.0f32 };
            let r = env.call_method(
                g.player.as_obj(),
                "setVolume",
                "(FF)V",
                &[
                    jni::objects::JValue::Float(vol),
                    jni::objects::JValue::Float(vol),
                ],
            );
            jni_ignorar(env, r, "setVolume");
        }
        Ok(())
    });
}

fn crear_gl(
    gl: &glow::Context,
    archivo: &PathBuf,
    playing: bool,
    muted: bool,
    comp: &Compartido,
) -> Result<GlVideo> {
    unsafe {
        let tex = gl.create_texture().map_err(|e| anyhow!("textura: {e}"))?;
        gl.bind_texture(OES, Some(tex));
        gl.tex_parameter_i32(OES, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(OES, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(OES, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
        gl.tex_parameter_i32(OES, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);

        let program = match compilar_programa(gl) {
            Ok(p) => p,
            Err(e) => {
                gl.delete_texture(tex);
                return Err(e);
            }
        };
        let vao = match gl.create_vertex_array() {
            Ok(v) => v,
            Err(e) => {
                gl.delete_program(program);
                gl.delete_texture(tex);
                return Err(anyhow!("vao: {e}"));
            }
        };
        let vbo = match gl.create_buffer() {
            Ok(v) => v,
            Err(e) => {
                gl.delete_vertex_array(vao);
                gl.delete_program(program);
                gl.delete_texture(tex);
                return Err(anyhow!("vbo: {e}"));
            }
        };
        gl.bind_vertex_array(Some(vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        // 4 vértices: x,y,u,v
        let quad: [f32; 16] = [
            -1.0, -1.0, 0.0, 0.0, 1.0, -1.0, 1.0, 0.0, -1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0,
        ];
        gl.buffer_data_u8_slice(
            glow::ARRAY_BUFFER,
            bytemuck::cast_slice(&quad),
            glow::DYNAMIC_DRAW,
        );
        let stride = 4 * 4;
        let pos_loc = gl.get_attrib_location(program, "a_pos").unwrap_or(0);
        let uv_loc = gl.get_attrib_location(program, "a_uv").unwrap_or(1);
        gl.enable_vertex_attrib_array(pos_loc);
        gl.vertex_attrib_pointer_f32(pos_loc, 2, glow::FLOAT, false, stride, 0);
        gl.enable_vertex_attrib_array(uv_loc);
        gl.vertex_attrib_pointer_f32(uv_loc, 2, glow::FLOAT, false, stride, 8);
        gl.bind_vertex_array(None);
        gl.bind_buffer(glow::ARRAY_BUFFER, None);

        // Objetos Java: SurfaceTexture -> Surface -> MediaPlayer
        let (surface_texture, surface, player, w, h, dur) =
            match crear_media_player(tex.0.get() as i32, archivo, playing, muted) {
                Ok(v) => v,
                Err(e) => {
                    gl.delete_vertex_array(vao);
                    gl.delete_buffer(vbo);
                    gl.delete_program(program);
                    gl.delete_texture(tex);
                    return Err(e);
                }
            };

        *comp.tam.lock().unwrap() = Tam { w, h };
        if dur > 0.0 {
            *comp.dur_ms.lock().unwrap() = (dur * 1000.0) as i32;
        }

        Ok(GlVideo {
            tex,
            program,
            vao,
            vbo,
            surface_texture,
            surface,
            player,
        })
    }
}

unsafe fn compilar_programa(gl: &glow::Context) -> Result<glow::Program> {
    unsafe {
        let vert = r#"
attribute vec2 a_pos;
attribute vec2 a_uv;
uniform vec2 u_center;
uniform vec2 u_half;
uniform mat4 u_tex;
varying vec2 v_uv;
void main() {
    vec2 p = u_center + a_pos * u_half;
    gl_Position = vec4(p, 0.0, 1.0);
    v_uv = (u_tex * vec4(a_uv, 0.0, 1.0)).xy;
}
"#;
        let frag = r#"
#extension GL_OES_EGL_image_external : enable
#ifdef GL_ES
precision mediump float;
#endif
uniform samplerExternalOES u_video;
varying vec2 v_uv;
void main() {
    gl_FragColor = texture2D(u_video, v_uv);
}
"#;
        let program = gl.create_program().map_err(|e| anyhow!("{e}"))?;
        let vs = gl
            .create_shader(glow::VERTEX_SHADER)
            .map_err(|e| anyhow!("{e}"))?;
        gl.shader_source(vs, vert);
        gl.compile_shader(vs);
        if !gl.get_shader_compile_status(vs) {
            let log = gl.get_shader_info_log(vs);
            gl.delete_shader(vs);
            gl.delete_program(program);
            bail!("vertex shader: {log}");
        }
        let fs = gl
            .create_shader(glow::FRAGMENT_SHADER)
            .map_err(|e| anyhow!("{e}"))?;
        gl.shader_source(fs, frag);
        gl.compile_shader(fs);
        if !gl.get_shader_compile_status(fs) {
            let log = gl.get_shader_info_log(fs);
            gl.delete_shader(vs);
            gl.delete_shader(fs);
            gl.delete_program(program);
            bail!("fragment shader: {log}");
        }
        gl.attach_shader(program, vs);
        gl.attach_shader(program, fs);
        gl.link_program(program);
        gl.delete_shader(vs);
        gl.delete_shader(fs);
        if !gl.get_program_link_status(program) {
            let log = gl.get_program_info_log(program);
            gl.delete_program(program);
            bail!("link video: {log}");
        }
        Ok(program)
    }
}

fn crear_media_player(
    tex_name: i32,
    archivo: &PathBuf,
    playing: bool,
    muted: bool,
) -> Result<(
    jni::objects::GlobalRef,
    jni::objects::GlobalRef,
    jni::objects::GlobalRef,
    u32,
    u32,
    f32,
)> {
    if tex_name <= 0 {
        bail!("textura OES sin id ({tex_name})");
    }
    // Un MP4 con marca rara o con `ctts` de flags no nulos (p. ej. los iso5
    // del muxer de Twitter) hace que el extractor de Android lo rechace; se
    // arregla en sitio antes de abrirlo.
    let _ = super::mp4fix::normalizar(archivo);

    jni_con(|env| {
        let mut st: Option<jni::objects::GlobalRef> = None;
        let mut surface: Option<jni::objects::GlobalRef> = None;
        let mut player: Option<jni::objects::GlobalRef> = None;
        let intento = (|| -> Result<(
            jni::objects::GlobalRef,
            jni::objects::GlobalRef,
            jni::objects::GlobalRef,
            u32,
            u32,
            f32,
        )> {
            let r = env.find_class("android/graphics/SurfaceTexture");
            let st_class = jni_paso(env, r, "SurfaceTexture")?;
            let r = env.new_object(st_class, "(I)V", &[jni::objects::JValue::Int(tex_name)]);
            let st_obj = jni_paso(env, r, "crear SurfaceTexture")?;
            st = Some(global(env, st_obj)?);

            let r = env.find_class("android/view/Surface");
            let surface_class = jni_paso(env, r, "Surface")?;
            let r = env.new_object(
                surface_class,
                "(Landroid/graphics/SurfaceTexture;)V",
                &[jni::objects::JValue::Object(st.as_ref().unwrap().as_obj())],
            );
            let surface_obj = jni_paso(env, r, "crear Surface")?;
            surface = Some(global(env, surface_obj)?);

            let r = env.find_class("android/media/MediaPlayer");
            let mp_class = jni_paso(env, r, "MediaPlayer")?;
            let r = env.new_object(mp_class, "()V", &[]);
            let mp_obj = jni_paso(env, r, "crear MediaPlayer")?;
            player = Some(global(env, mp_obj)?);

            let r = env.new_string(archivo.to_string_lossy().as_ref());
            let ruta = jni_paso(env, r, "ruta del vídeo")?;
            let r = env.call_method(
                player.as_ref().unwrap().as_obj(),
                "setDataSource",
                "(Ljava/lang/String;)V",
                &[jni::objects::JValue::Object(&ruta)],
            );
            if jni_paso(env, r, "setDataSource").is_err() {
                bail!("no pude abrir el archivo");
            }

            let r = env.call_method(
                player.as_ref().unwrap().as_obj(),
                "setSurface",
                "(Landroid/view/Surface;)V",
                &[jni::objects::JValue::Object(surface.as_ref().unwrap().as_obj())],
            );
            if jni_paso(env, r, "setSurface").is_err() {
                bail!("fallo del reproductor");
            }

            let r = env.call_method(player.as_ref().unwrap().as_obj(), "prepare", "()V", &[]);
            if jni_paso(env, r, "prepare").is_err() {
                bail!("el teléfono no acepta este formato");
            }

            let r = env.call_method(
                player.as_ref().unwrap().as_obj(),
                "getVideoWidth",
                "()I",
                &[],
            );
            let w = jni_paso(env, r, "getVideoWidth")?
                .i()
                .unwrap_or(0)
                .max(0) as u32;
            let r = env.call_method(
                player.as_ref().unwrap().as_obj(),
                "getVideoHeight",
                "()I",
                &[],
            );
            let h = jni_paso(env, r, "getVideoHeight")?
                .i()
                .unwrap_or(0)
                .max(0) as u32;
            let r = env.call_method(
                player.as_ref().unwrap().as_obj(),
                "getDuration",
                "()I",
                &[],
            );
            let dur_ms = jni_paso(env, r, "getDuration")?
                .i()
                .unwrap_or(0)
                .max(0) as u32;
            let dur = dur_ms as f32 / 1000.0;

            let vol = if muted { 0.0f32 } else { 1.0f32 };
            let r = env.call_method(
                player.as_ref().unwrap().as_obj(),
                "setVolume",
                "(FF)V",
                &[
                    jni::objects::JValue::Float(vol),
                    jni::objects::JValue::Float(vol),
                ],
            );
            jni_ignorar(env, r, "setVolume");

            if playing {
                let r = env.call_method(player.as_ref().unwrap().as_obj(), "start", "()V", &[]);
                if jni_paso(env, r, "start").is_err() {
                    bail!("el reproductor no pudo arrancar el vídeo");
                }
            }

            Ok((
                st.take().unwrap(),
                surface.take().unwrap(),
                player.take().unwrap(),
                w,
                h,
                dur,
            ))
        })();

        if intento.is_err() {
            // Suelta lo que se alcanzó a crear; nunca deja excepción pendiente.
            limpiar_excepcion(env);
            if let Some(p) = player.as_ref() {
                let r = env.call_method(p.as_obj(), "release", "()V", &[]);
                jni_ignorar(env, r, "release");
            }
            if let Some(s) = surface.as_ref() {
                let r = env.call_method(s.as_obj(), "release", "()V", &[]);
                jni_ignorar(env, r, "surface.release");
            }
            if let Some(t) = st.as_ref() {
                let r = env.call_method(t.as_obj(), "release", "()V", &[]);
                jni_ignorar(env, r, "surfacetexture.release");
            }
            limpiar_excepcion(env);
        }
        intento
    })
}

fn dibujar(
    gl: &glow::Context,
    comp: &Compartido,
    info: egui::PaintCallbackInfo,
    _painter: &egui_glow::Painter,
) {
    if !comp.vivo.load(Ordering::Relaxed) {
        return;
    }
    let mut guard = comp.gl.lock();
    let Some(g) = guard.as_mut() else { return };

    let mut mtx = [0f32; 16];
    let res = jni_con(|env| {
        let r = env.call_method(g.surface_texture.as_obj(), "updateTexImage", "()V", &[]);
        jni_ignorar(env, r, "updateTexImage");

        let r = env.new_float_array(16);
        let arr = jni_paso(env, r, "matriz de textura")?;
        let arr_obj = jni::objects::JObject::from(arr);
        let r = env.call_method(
            g.surface_texture.as_obj(),
            "getTransformMatrix",
            "([F)V",
            &[jni::objects::JValue::Object(&arr_obj)],
        );
        jni_paso(env, r, "getTransformMatrix")?;
        // SAFETY: arr_obj es el mismo array; recuperamos la referencia Java.
        let arr = unsafe { jni::objects::JFloatArray::from_raw(arr_obj.into_raw()) };
        let r = env.get_float_array_region(&arr, 0, &mut mtx);
        jni_paso(env, r, "leer matriz de textura")?;

        let r = env.call_method(g.player.as_obj(), "getDuration", "()I", &[]);
        let dur_ms = jni_paso(env, r, "getDuration")
            .ok()
            .and_then(|v| v.i().ok())
            .unwrap_or(0);
        let r = env.call_method(g.player.as_obj(), "getVideoWidth", "()I", &[]);
        let w = jni_paso(env, r, "getVideoWidth")
            .ok()
            .and_then(|v| v.i().ok())
            .unwrap_or(0);
        let r = env.call_method(g.player.as_obj(), "getVideoHeight", "()I", &[]);
        let h = jni_paso(env, r, "getVideoHeight")
            .ok()
            .and_then(|v| v.i().ok())
            .unwrap_or(0);
        Ok((dur_ms, w, h))
    });
    let (dur_ms, vw, vh) = match res {
        Ok(v) => v,
        Err(_) => {
            let mut err = comp.error.lock().unwrap();
            if err.is_none() {
                *err = Some("No pude reproducir este vídeo: fallo del reproductor".into());
            }
            comp.vivo.store(false, Ordering::Relaxed);
            return;
        }
    };
    if vw > 0 && vh > 0 {
        let mut t = comp.tam.lock().unwrap();
        t.w = vw as u32;
        t.h = vh as u32;
    }
    if dur_ms > 0 {
        *comp.dur_ms.lock().unwrap() = dur_ms;
    }

    unsafe {
        let r = info.viewport_in_pixels();
        let clip = info.clip_rect_in_pixels();
        let screen = info.screen_size_px;
        let (vw0, vh0) = {
            let t = comp.tam.lock().unwrap();
            let (w, h) = (t.w.max(1) as f32, t.h.max(1) as f32);
            (w, h)
        };
        let rw = r.width_px as f32;
        let rh = r.height_px as f32;
        if rw <= 0.0 || rh <= 0.0 {
            return;
        }
        let escala = (rw / vw0).min(rh / vh0);
        let dw = vw0 * escala;
        let dh = vh0 * escala;
        let cx = r.left_px as f32 + rw * 0.5;
        let cy_bottom = r.from_bottom_px as f32 + rh * 0.5;

        let sw = screen[0] as f32;
        let sh = screen[1] as f32;
        let to_ndc = |x: f32, y: f32| (x / sw * 2.0 - 1.0, y / sh * 2.0 - 1.0);
        let (cxn, cyn) = to_ndc(cx, cy_bottom);
        let hxn = dw / sw;
        let hyn = dh / sh;

        gl.viewport(0, 0, screen[0] as i32, screen[1] as i32);
        gl.scissor(
            clip.left_px,
            clip.from_bottom_px,
            clip.width_px,
            clip.height_px,
        );
        gl.enable(glow::SCISSOR_TEST);

        gl.use_program(Some(g.program));
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(OES, Some(g.tex));
        gl.uniform_1_i32(gl.get_uniform_location(g.program, "u_video").as_ref(), 0);
        gl.uniform_2_f32(
            gl.get_uniform_location(g.program, "u_center").as_ref(),
            cxn,
            cyn,
        );
        gl.uniform_2_f32(
            gl.get_uniform_location(g.program, "u_half").as_ref(),
            hxn,
            hyn,
        );
        gl.uniform_matrix_4_f32_slice(
            gl.get_uniform_location(g.program, "u_tex").as_ref(),
            false,
            &mtx,
        );

        gl.bind_vertex_array(Some(g.vao));
        gl.disable(glow::DEPTH_TEST);
        gl.disable(glow::CULL_FACE);
        gl.enable(glow::BLEND);
        gl.blend_func_separate(
            glow::SRC_ALPHA,
            glow::ONE_MINUS_SRC_ALPHA,
            glow::ONE,
            glow::ONE_MINUS_SRC_ALPHA,
        );
        gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);

        gl.bind_vertex_array(None);
        gl.bind_texture(OES, None);
        gl.use_program(None);
        gl.disable(glow::SCISSOR_TEST);
    }
}

/// En Android no se abre con reproductor externo desde esta ruta;
/// se mantiene por compatibilidad con el visor de escritorio.
pub fn abrir_con(ruta: &str, _prog: &str) -> Result<String> {
    // Si alguien lo llama, abrimos con el sistema.
    crate::android::abrir_video(ruta).map(|_| "el reproductor del sistema".to_string())
}
