//! Puente con Android vía JNI: guardar imágenes/vídeos en la **Galería**
//! del teléfono (MediaStore) y abrir enlaces con el reproductor del
//! sistema (`Intent.ACTION_VIEW`).
//!
//! Todo se hace desde el contexto de la actividad que `android-activity`
//! publica en `ndk-context`, así que no hace falta tocar Java.

use anyhow::{Result, anyhow, bail};
use jni::objects::{JObject, JValue};
use jni::{JNIEnv, JavaVM};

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
    let actividad = unsafe { JObject::from_raw(ctx.context().cast()) };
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

/// Escribe `bytes` en la Galería y devuelve el `content://` URI creado.
fn insertar_uri(bytes: &[u8], base: &str) -> Result<String> {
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

        let cv = env.new_object("android/content/ContentValues", "()V", &[])?;
        cv_texto(env, &cv, "_display_name", &nombre_j)?;
        cv_texto(env, &cv, "mime_type", mime)?;
        cv_texto(env, &cv, "relative_path", carpeta)?;

        let clase = env.find_class(if video {
            "android/provider/MediaStore$Video$Media"
        } else {
            "android/provider/MediaStore$Images$Media"
        })?;
        let coleccion = env
            .get_static_field(&clase, "EXTERNAL_CONTENT_URI", "Landroid/net/Uri;")?
            .l()?;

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
        let texto: jni::objects::JString = texto.into();
        let texto = env.get_string(&texto)?;
        Ok(String::from(texto))
    })
}

/// Guarda `bytes` en la Galería del teléfono (Pictures o Movies, según sea
/// imagen o vídeo) dentro de la carpeta `FemHeaven`. Devuelve el mensaje
/// que se muestra en la barra de estado.
pub fn guardar_en_galeria(bytes: &[u8], base: &str) -> Result<String> {
    let (_, nombre, carpeta) = destino(bytes, base)?;
    insertar_uri(bytes, base)?;
    Ok(format!("guardada en la Galería: {carpeta}/{nombre}"))
}

/// Guarda el vídeo en la Galería y lo abre desde ahí con el reproductor
/// del sistema. Se descarga antes porque varios CDN (Danbooru) rechazan
/// la petición del reproductor externo, pero aceptan la nuestra.
pub fn guardar_y_abrir(bytes: &[u8], base: &str) -> Result<String> {
    let uri = insertar_uri(bytes, base)?;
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
