//! Puente con Android vía JNI: guardar imágenes/vídeos en la **Galería**
//! del teléfono (MediaStore) y abrir enlaces con el reproductor del
//! sistema (`Intent.ACTION_VIEW`).
//!
//! Todo se hace desde el contexto de la actividad que `android-activity`
//! publica en `ndk-context`, así que no hace falta tocar Java.

use anyhow::{Result, anyhow, bail};
use jni::objects::{JObject, JObjectArray, JString, JValue};
use jni::{JNIEnv, JavaVM};

/// Referencia global a la `NativeActivity` (la guarda `android_main`).
/// El contexto de `ndk_context` es la `Application`, no sirve para pedir
/// la ventana (`getWindow` solo existe en `Activity`).
static ACTIVIDAD: std::sync::atomic::AtomicPtr<core::ffi::c_void> =
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

/// Guarda el puntero global de la actividad para las llamadas JNI que la
/// necesitan (ventana, insets, pantalla inmersiva).
pub fn guardar_actividad(ptr: *mut core::ffi::c_void) {
    ACTIVIDAD.store(ptr, std::sync::atomic::Ordering::Release);
}

/// Ejecuta `f` con un `JNIEnv` adjunto al hilo actual y la actividad.
fn con_actividad<T, F>(f: F) -> Result<T>
where
    F: FnOnce(&mut JNIEnv, &JObject) -> Result<T>,
{
    let ctx = ndk_context::android_context();
    // SAFETY: ndk-context guarda la JavaVM y el jobject que android-activity
    // registró al arrancar; siguen vivos mientras viva la app.
    let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) }
        .map_err(|e| anyhow!("no pude tomar la JavaVM: {e}"))?;
    let mut env = vm
        .attach_current_thread()
        .map_err(|e| anyhow!("JNI: no pude adjuntar el hilo: {e}"))?;
    let act = ACTIVIDAD.load(std::sync::atomic::Ordering::Acquire);
    let actividad = unsafe {
        if act.is_null() {
            JObject::from_raw(ctx.context().cast())
        } else {
            JObject::from_raw(act.cast())
        }
    };
    f(&mut env, &actividad)
}

/// ¿Es un vídeo (por los bytes)?
fn es_video(bytes: &[u8]) -> bool {
    matches!(crate::jobs::guess_ext(bytes), "mp4" | "webm")
}

/// MIME y carpeta de la Galería para unos bytes; nombre del archivo.
fn destino(bytes: &[u8], base: &str) -> Result<(&'static str, String, &'static str)> {
    let ext = crate::jobs::guess_ext(bytes);
    let mime = match ext {
        "jpg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => bail!("formato desconocido ({ext}); no lo guardo en la Galería"),
    };
    let carpeta = if es_video(bytes) {
        "Movies/FemHeaven"
    } else {
        "Pictures/FemHeaven"
    };
    Ok((mime, format!("{base}.{ext}"), carpeta))
}

/// Añade una pareja clave/valor de texto a un `ContentValues`.
fn cv_texto(env: &mut JNIEnv, cv: &JObject, clave: &str, valor: &str) -> Result<()> {
    let k = env.new_string(clave)?;
    let v = env.new_string(valor)?;
    env.call_method(
        cv,
        "put",
        "(Ljava/lang/String;Ljava/lang/String;)V",
        &[JValue::Object(&k), JValue::Object(&v)],
    )?;
    Ok(())
}

/// Escribe `bytes` en la Galería y devuelve el `content://` URI creado y
/// si ya existía un archivo con ese nombre (entonces no se duplica).
fn insertar_uri(bytes: &[u8], base: &str) -> Result<(String, bool)> {
    let (mime, nombre, carpeta) = destino(bytes, base)?;
    let video = es_video(bytes);
    let datos = bytes.to_vec();
    let nombre_j = nombre.clone();

    con_actividad(move |env, actividad| {
        let resolver = env
            .call_method(
                actividad,
                "getContentResolver",
                "()Landroid/content/ContentResolver;",
                &[],
            )?
            .l()?;

        let clase = env.find_class(if video {
            "android/provider/MediaStore$Video$Media"
        } else {
            "android/provider/MediaStore$Images$Media"
        })?;
        let coleccion = env
            .get_static_field(&clase, "EXTERNAL_CONTENT_URI", "Landroid/net/Uri;")?
            .l()?;

        // ¿Ya está en la Galería con ese mismo nombre? Entonces se devuelve
        // su URI en vez de crear un « (1)» cada vez que se reanuda.
        if let Some(id) = buscar_id(env, &resolver, &coleccion, &nombre_j)? {
            let uri = uri_de_id(env, &coleccion, id)?;
            let texto = env
                .call_method(&uri, "toString", "()Ljava/lang/String;", &[])?
                .l()?;
            let texto: JString = texto.into();
            let texto = String::from(env.get_string(&texto)?);
            return Ok((texto, true));
        }

        let cv = env.new_object("android/content/ContentValues", "()V", &[])?;
        cv_texto(env, &cv, "_display_name", &nombre_j)?;
        cv_texto(env, &cv, "mime_type", mime)?;
        cv_texto(env, &cv, "relative_path", carpeta)?;

        let uri = env
            .call_method(
                &resolver,
                "insert",
                "(Landroid/net/Uri;Landroid/content/ContentValues;)Landroid/net/Uri;",
                &[JValue::Object(&coleccion), JValue::Object(&cv)],
            )?
            .l()?;
        if uri.is_null() {
            bail!("la Galería rechazó el archivo");
        }

        let salida = env
            .call_method(
                &resolver,
                "openOutputStream",
                "(Landroid/net/Uri;)Ljava/io/OutputStream;",
                &[JValue::Object(&uri)],
            )?
            .l()?;
        if salida.is_null() {
            bail!("no pude abrir el archivo en la Galería");
        }
        let bytes_j = env.byte_array_from_slice(&datos)?;
        env.call_method(&salida, "write", "([B)V", &[JValue::Object(&bytes_j)])?;
        env.call_method(&salida, "flush", "()V", &[])?;
        env.call_method(&salida, "close", "()V", &[])?;

        let texto = env
            .call_method(&uri, "toString", "()Ljava/lang/String;", &[])?
            .l()?;
        let texto: JString = texto.into();
        let texto = String::from(env.get_string(&texto)?);
        Ok((texto, false))
    })
}

/// Crea un `String[]` de Java con estos textos.
fn array_strings<'local>(env: &mut JNIEnv<'local>, vals: &[&str]) -> Result<JObject<'local>> {
    let arr: JObjectArray =
        env.new_object_array(vals.len() as i32, "java/lang/String", JObject::null())?;
    for (i, v) in vals.iter().enumerate() {
        let s = env.new_string(v)?;
        env.set_object_array_element(&arr, i as i32, JObject::from(s))?;
    }
    Ok(arr.into())
}

/// `content://…/id` para un `_id` de MediaStore.
fn uri_de_id<'local>(
    env: &mut JNIEnv<'local>,
    coleccion: &JObject<'local>,
    id: i64,
) -> Result<JObject<'local>> {
    Ok(env
        .call_static_method(
            "android/content/ContentUris",
            "withAppendedId",
            "(Landroid/net/Uri;J)Landroid/net/Uri;",
            &[JValue::Object(coleccion), JValue::Long(id)],
        )?
        .l()?)
}

/// Busca en MediaStore un archivo con ese `_display_name` exacto.
fn buscar_id(
    env: &mut JNIEnv,
    resolver: &JObject,
    coleccion: &JObject,
    nombre: &str,
) -> Result<Option<i64>> {
    let proyeccion = array_strings(env, &["_id"])?;
    let seleccion = env.new_string("_display_name = ?")?;
    let args = array_strings(env, &[nombre])?;
    let nulo = JObject::null();
    let cursor = env
        .call_method(
            resolver,
            "query",
            "(Landroid/net/Uri;[Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;Ljava/lang/String;)Landroid/database/Cursor;",
            &[
                JValue::Object(coleccion),
                JValue::Object(&proyeccion),
                JValue::Object(&seleccion),
                JValue::Object(&args),
                JValue::Object(&nulo),
            ],
        )?
        .l()?;
    if cursor.is_null() {
        return Ok(None);
    }
    let hay = env.call_method(&cursor, "moveToFirst", "()Z", &[])?.z()?;
    let id = if hay {
        Some(
            env.call_method(&cursor, "getLong", "(I)J", &[JValue::Int(0)])?
                .j()?,
        )
    } else {
        None
    };
    env.call_method(&cursor, "close", "()V", &[])?;
    Ok(id)
}

/// Nombres (sin extensión) de todo lo que FemHeaven ya guardó en la
/// Galería del teléfono. Permite reanudar descargas sin duplicar.
pub fn nombres_en_galeria() -> Result<std::collections::HashSet<String>> {
    con_actividad(|env, actividad| {
        let resolver = env
            .call_method(
                actividad,
                "getContentResolver",
                "()Landroid/content/ContentResolver;",
                &[],
            )?
            .l()?;
        let mut set = std::collections::HashSet::new();
        let nulo = JObject::null();
        for (clase, carpeta) in [
            (
                "android/provider/MediaStore$Images$Media",
                "Pictures/FemHeaven",
            ),
            (
                "android/provider/MediaStore$Video$Media",
                "Movies/FemHeaven",
            ),
        ] {
            let clase = env.find_class(clase)?;
            let coleccion = env
                .get_static_field(&clase, "EXTERNAL_CONTENT_URI", "Landroid/net/Uri;")?
                .l()?;
            let proyeccion = array_strings(env, &["_display_name"])?;
            let seleccion = env.new_string("relative_path LIKE ?")?;
            let patron = format!("{carpeta}%");
            let args = array_strings(env, &[&patron])?;
            let cursor = env
                .call_method(
                    &resolver,
                    "query",
                    "(Landroid/net/Uri;[Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;Ljava/lang/String;)Landroid/database/Cursor;",
                    &[
                        JValue::Object(&coleccion),
                        JValue::Object(&proyeccion),
                        JValue::Object(&seleccion),
                        JValue::Object(&args),
                        JValue::Object(&nulo),
                    ],
                )?
                .l()?;
            if cursor.is_null() {
                continue;
            }
            while env.call_method(&cursor, "moveToNext", "()Z", &[])?.z()? {
                let texto = env
                    .call_method(
                        &cursor,
                        "getString",
                        "(I)Ljava/lang/String;",
                        &[JValue::Int(0)],
                    )?
                    .l()?;
                if texto.is_null() {
                    continue;
                }
                let texto: JString = texto.into();
                let texto = String::from(env.get_string(&texto)?);
                if let Some((base, _)) = texto.rsplit_once('.') {
                    set.insert(base.to_string());
                }
            }
            env.call_method(&cursor, "close", "()V", &[])?;
        }
        Ok(set)
    })
}

/// Guarda `bytes` en la Galería del teléfono (Pictures o Movies, según sea
/// imagen o vídeo) dentro de la carpeta `FemHeaven`. Devuelve el mensaje
/// que se muestra en la barra de estado.
pub fn guardar_en_galeria(bytes: &[u8], base: &str) -> Result<String> {
    let (_, nombre, carpeta) = destino(bytes, base)?;
    let (_, ya) = insertar_uri(bytes, base)?;
    if ya {
        Ok(format!("ya estaba en la Galería: {carpeta}/{nombre}"))
    } else {
        Ok(format!("guardada en la Galería: {carpeta}/{nombre}"))
    }
}

/// Guarda el vídeo en la Galería y lo abre desde ahí con el reproductor
/// del sistema. Se descarga antes porque varios CDN (Danbooru) rechazan
/// la petición del reproductor externo, pero aceptan la nuestra.
pub fn guardar_y_abrir(bytes: &[u8], base: &str) -> Result<String> {
    let (uri, _) = insertar_uri(bytes, base)?;
    abrir_enlace(&uri, "video/*")?;
    Ok(uri)
}

/// Abre una URI (`https://…`, `content://…`) con la app que el teléfono
/// use para ese tipo de archivo (el reproductor de vídeo, el navegador…).
pub fn abrir_enlace(url: &str, mime: &str) -> Result<()> {
    let url = url.to_string();
    let mime = mime.to_string();
    con_actividad(move |env, actividad| {
        let accion = env.new_string("android.intent.action.VIEW")?;
        let intent = env.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&accion)],
        )?;
        let url_j = env.new_string(&url)?;
        let uri = env
            .call_static_method(
                "android/net/Uri",
                "parse",
                "(Ljava/lang/String;)Landroid/net/Uri;",
                &[JValue::Object(&url_j)],
            )?
            .l()?;
        let mime_j = env.new_string(&mime)?;
        env.call_method(
            &intent,
            "setDataAndType",
            "(Landroid/net/Uri;Ljava/lang/String;)Landroid/content/Intent;",
            &[JValue::Object(&uri), JValue::Object(&mime_j)],
        )?;
        // FLAG_ACTIVITY_NEW_TASK | FLAG_GRANT_READ_URI_PERMISSION
        env.call_method(
            &intent,
            "addFlags",
            "(I)Landroid/content/Intent;",
            &[JValue::Int(0x1000_0000 | 0x1)],
        )?;
        env.call_method(
            actividad,
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[JValue::Object(&intent)],
        )?;
        if env.exception_check()? {
            env.exception_clear()?;
            bail!("el teléfono no tiene una app para abrir ese archivo");
        }
        Ok(())
    })
}

/// Abre un vídeo por su URL con el reproductor del sistema.
pub fn abrir_video(url: &str) -> Result<()> {
    abrir_enlace(url, "video/*")
}

/// Clases Java auxiliares (compiladas a dex) para la pantalla inmersiva,
/// la galería de fotos y las copias en Descargas. Se incrustan en el
/// binario y se cargan con `DexClassLoader` la primera vez.
const AUXILIAR_DEX: &[u8] = include_bytes!("../android/auxiliar.dex");

/// Carga (si hace falta) la clase indicada del dex auxiliar y devuelve su
/// `JClass` (referencia local en el hilo actual).
fn cargar_clase(
    env: &mut JNIEnv,
    actividad: &JObject,
    nombre: &str,
) -> Result<jni::objects::JClass<'static>> {
    let dir = crate::paths::cache_root();
    let _ = std::fs::create_dir_all(&dir);
    let dex = dir.join("auxiliar.dex");
    let opt = dir.join("dex");
    let _ = std::fs::create_dir_all(&opt);
    if std::fs::metadata(&dex).map(|m| m.len()).unwrap_or(0) != AUXILIAR_DEX.len() as u64 {
        std::fs::write(&dex, AUXILIAR_DEX)?;
    }
    let padre = env
        .call_method(
            actividad,
            "getClassLoader",
            "()Ljava/lang/ClassLoader;",
            &[],
        )?
        .l()?;
    let ruta_dex = env.new_string(dex.to_string_lossy())?;
    let ruta_opt = env.new_string(opt.to_string_lossy())?;
    let nulo = JObject::null();
    let cargador = env.new_object(
        "dalvik/system/DexClassLoader",
        "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/ClassLoader;)V",
        &[
            JValue::Object(&ruta_dex),
            JValue::Object(&ruta_opt),
            JValue::Object(&nulo),
            JValue::Object(&padre),
        ],
    )?;
    let nombre = env.new_string(nombre)?;
    let clase = env
        .call_method(
            &cargador,
            "loadClass",
            "(Ljava/lang/String;)Ljava/lang/Class;",
            &[JValue::Object(&nombre)],
        )?
        .l()?;
    // La referencia local sigue viva en este hilo mientras no se borre.
    Ok(unsafe { jni::objects::JClass::from_raw(clase.into_raw()) })
}

/// Devuelve la clase auxiliar `com.akaomi.femheaven.<nombre>` como
/// referencia global cacheada (válida en cualquier hilo).
fn clase_global(
    env: &mut JNIEnv,
    actividad: &JObject,
    nombre: &str,
) -> Result<jni::objects::JClass<'static>> {
    let clase = cargar_clase(env, actividad, &format!("com.akaomi.femheaven.{nombre}"))?;
    let global = env.new_global_ref(&clase)?;
    let raw = global.as_raw();
    std::mem::forget(global);
    Ok(unsafe { jni::objects::JClass::from_raw(raw.cast()) })
}

static CLASE_INMERSIVO: std::sync::atomic::AtomicPtr<core::ffi::c_void> =
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());
static CLASE_PUENTE: std::sync::atomic::AtomicPtr<core::ffi::c_void> =
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

fn clase_puente<'a>(
    env: &mut JNIEnv<'a>,
    actividad: &JObject,
) -> Result<jni::objects::JClass<'static>> {
    let mut ptr = CLASE_PUENTE.load(std::sync::atomic::Ordering::Acquire);
    if ptr.is_null() {
        let clase = clase_global(env, actividad, "Puente")?;
        ptr = clase.as_raw().cast();
        CLASE_PUENTE.store(ptr, std::sync::atomic::Ordering::Release);
    }
    Ok(unsafe { jni::objects::JClass::from_raw(ptr.cast()) })
}

/// Pone la app a pantalla completa inmersiva (sin barra de estado ni de
/// navegación) y devuelve el alto del corte de cámara superior en unidades
/// lógicas (dp), o `None` mientras Android aún no lo ha calculado.
pub fn pantalla_inmersiva() -> Result<Option<f32>> {
    con_actividad(|env, actividad| {
        // La clase se carga una vez con el cargador de la app.
        let mut ptr = CLASE_INMERSIVO.load(std::sync::atomic::Ordering::Acquire);
        if ptr.is_null() {
            let local = cargar_clase(env, actividad, "com.akaomi.femheaven.Inmersivo")?;
            let global = env.new_global_ref(&local)?;
            let raw = global.as_raw();
            std::mem::forget(global);
            CLASE_INMERSIVO.store(raw.cast(), std::sync::atomic::Ordering::Release);
            ptr = raw.cast();
        }
        // SAFETY: `ptr` es una referencia global viva mientras viva la app.
        let clase = unsafe { jni::objects::JClass::from_raw(ptr.cast()) };
        let corte = env.get_static_field(&clase, "corte", "F")?.f()?;
        // Se vuelve a pedir como mucho cada 450 ms (para reocultar las
        // barras si el sistema las asomó al recuperar el foco).
        static ULTIMO_ENVIO: std::sync::Mutex<Option<std::time::Instant>> =
            std::sync::Mutex::new(None);
        let ahora = std::time::Instant::now();
        let toca = ULTIMO_ENVIO
            .lock()
            .ok()
            .map(|mut u| match *u {
                Some(t) if ahora.duration_since(t) < std::time::Duration::from_millis(450) => false,
                _ => {
                    *u = Some(ahora);
                    true
                }
            })
            .unwrap_or(true);
        if toca {
            env.call_static_method(
                &clase,
                "aplicar",
                "(Landroid/app/Activity;)V",
                &[JValue::Object(actividad)],
            )?;
        }
        if corte < 0.0 {
            Ok(None)
        } else {
            Ok(Some(corte))
        }
    })
}

// ----------------------------------------------------------------------
// Galería de fotos del teléfono (selector de avatar)
// ----------------------------------------------------------------------

/// ¿Ya dio la usuaria permiso para leer sus fotos?
pub fn tiene_permiso_fotos() -> bool {
    con_actividad(|env, actividad| {
        let clase = clase_puente(env, actividad)?;
        Ok(env
            .call_static_method(
                &clase,
                "tienePermisoFotos",
                "(Landroid/app/Activity;)Z",
                &[JValue::Object(actividad)],
            )?
            .z()?)
    })
    .unwrap_or(false)
}

/// Pide el permiso de fotos (el diálogo del sistema sale en el hilo de
/// interfaz; el resultado se comprueba volviendo a llamar a
/// `tiene_permiso_fotos`).
pub fn pedir_permiso_fotos() -> Result<()> {
    con_actividad(|env, actividad| {
        let clase = clase_puente(env, actividad)?;
        env.call_static_method(
            &clase,
            "pedirPermisoFotos",
            "(Landroid/app/Activity;)V",
            &[JValue::Object(actividad)],
        )?;
        Ok(())
    })
}

/// IDs de las fotos más recientes de la galería (hasta `max`).
pub fn fotos_galeria(max: usize) -> Vec<i64> {
    let res = con_actividad(|env, actividad| {
        let clase = clase_puente(env, actividad)?;
        let arr = env
            .call_static_method(
                &clase,
                "fotos",
                "(Landroid/app/Activity;I)[J",
                &[JValue::Object(actividad), JValue::Int(max as i32)],
            )?
            .l()?;
        if arr.is_null() {
            return Ok(Vec::new());
        }
        let arr = jni::objects::JLongArray::from(arr);
        let n = env.get_array_length(&arr)? as usize;
        let mut buf = vec![0i64; n];
        if n > 0 {
            env.get_long_array_region(&arr, 0, &mut buf)?;
        }
        Ok(buf)
    });
    res.unwrap_or_default()
}

/// Crea la miniatura de la foto `id` en `destino` (JPEG cuadrado).
pub fn miniatura_foto(id: i64, tam: u32, destino: &str) -> bool {
    let destino = destino.to_string();
    con_actividad(move |env, actividad| {
        let clase = clase_puente(env, actividad)?;
        let ruta = env.new_string(&destino)?;
        let ok = env
            .call_static_method(
                &clase,
                "miniatura",
                "(Landroid/app/Activity;JILjava/lang/String;)Z",
                &[
                    JValue::Object(actividad),
                    JValue::Long(id),
                    JValue::Int(tam as i32),
                    JValue::Object(&ruta),
                ],
            )?
            .z()?;
        Ok(ok)
    })
    .unwrap_or(false)
}

/// Copia la foto `id` (original) al archivo `destino`.
pub fn copiar_foto(id: i64, destino: &str) -> bool {
    let destino = destino.to_string();
    con_actividad(move |env, actividad| {
        let clase = clase_puente(env, actividad)?;
        let ruta = env.new_string(&destino)?;
        let ok = env
            .call_static_method(
                &clase,
                "copiarFoto",
                "(Landroid/app/Activity;JLjava/lang/String;)Z",
                &[
                    JValue::Object(actividad),
                    JValue::Long(id),
                    JValue::Object(&ruta),
                ],
            )?
            .z()?;
        Ok(ok)
    })
    .unwrap_or(false)
}

/// Lista las fotos de la galería del teléfono generando (o reutilizando)
/// sus miniaturas cuadradas en la caché. Pensado para llamarse fuera del
/// hilo de interfaz.
pub fn listar_fotos_galeria(max: usize) -> Vec<crate::jobs::FotoGaleria> {
    let dir = crate::paths::cache_root().join("avatar_fotos");
    let _ = std::fs::create_dir_all(&dir);
    let ids = fotos_galeria(max);
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        let ruta = dir.join(format!("{id}.jpg"));
        let ya = std::fs::metadata(&ruta)
            .map(|m| m.len() > 0)
            .unwrap_or(false);
        let ok = ya || miniatura_foto(id, 320, &ruta.to_string_lossy());
        out.push(crate::jobs::FotoGaleria {
            id,
            ruta: if ok {
                ruta.to_string_lossy().to_string()
            } else {
                String::new()
            },
        });
    }
    out
}

// ----------------------------------------------------------------------
// Copias de seguridad en Descargas/FemHeaven
// ----------------------------------------------------------------------

/// Guarda un archivo en `Descargas/FemHeaven` (MediaStore Downloads) y
/// devuelve la ruta visible («Descargas/FemHeaven/<nombre>»).
pub fn guardar_descarga(nombre: &str, datos: &[u8], mime: &str) -> Result<String> {
    let nombre = nombre.to_string();
    let mime = mime.to_string();
    let datos = datos.to_vec();
    con_actividad(move |env, actividad| {
        let clase = clase_puente(env, actividad)?;
        let n = env.new_string(&nombre)?;
        let m = env.new_string(&mime)?;
        let bytes = env.byte_array_from_slice(&datos)?;
        let res = env
            .call_static_method(
                &clase,
                "guardarDescarga",
                "(Landroid/app/Activity;Ljava/lang/String;[BLjava/lang/String;)Ljava/lang/String;",
                &[
                    JValue::Object(actividad),
                    JValue::Object(&n),
                    JValue::Object(&bytes),
                    JValue::Object(&m),
                ],
            )?
            .l()?;
        let res: JString = res.into();
        let res = String::from(env.get_string(&res)?);
        if res.is_empty() {
            Ok(format!("Descargas/FemHeaven/{nombre}"))
        } else {
            bail!(res)
        }
    })
}

/// Copias de seguridad disponibles en Descargas/FemHeaven:
/// (id de MediaStore, nombre del archivo, fecha unix).
pub fn listar_copias() -> Vec<(i64, String, i64)> {
    let res = con_actividad(|env, actividad| {
        let clase = clase_puente(env, actividad)?;
        let arr = env
            .call_static_method(
                &clase,
                "listarCopias",
                "(Landroid/app/Activity;)[Ljava/lang/String;",
                &[JValue::Object(actividad)],
            )?
            .l()?;
        let mut out = Vec::new();
        if arr.is_null() {
            return Ok(out);
        }
        let arr = jni::objects::JObjectArray::from(arr);
        let n = env.get_array_length(&arr)?;
        for i in 0..n {
            let obj = env.get_object_array_element(&arr, i)?;
            if obj.is_null() {
                continue;
            }
            let texto: JString = obj.into();
            let texto = String::from(env.get_string(&texto)?);
            let mut partes = texto.splitn(3, '\t');
            let id = partes.next().and_then(|v| v.parse::<i64>().ok());
            let nombre = partes.next().map(str::to_string);
            let fecha = partes
                .next()
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(0);
            if let (Some(id), Some(nombre)) = (id, nombre) {
                out.push((id, nombre, fecha));
            }
        }
        Ok(out)
    });
    res.unwrap_or_default()
}

/// Copia la descarga `id` de MediaStore al archivo `destino` (caché).
pub fn leer_descarga(id: i64, destino: &str) -> bool {
    let destino = destino.to_string();
    con_actividad(move |env, actividad| {
        let clase = clase_puente(env, actividad)?;
        let ruta = env.new_string(&destino)?;
        let ok = env
            .call_static_method(
                &clase,
                "leerDescarga",
                "(Landroid/app/Activity;JLjava/lang/String;)Z",
                &[
                    JValue::Object(actividad),
                    JValue::Long(id),
                    JValue::Object(&ruta),
                ],
            )?
            .z()?;
        Ok(ok)
    })
    .unwrap_or(false)
}
