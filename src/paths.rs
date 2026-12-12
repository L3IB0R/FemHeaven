//! Rutas de datos y caché, conscientes de la plataforma.
//!
//! En escritorio seguimos usando `~/FemHeavenData` y `~/.cache/femheaven`
//! (compatible con todo lo ya guardado). En Android no existe un `HOME`
//! utilizable: el almacenamiento privado de la app lo da el sistema, así
//! que `android_main` nos lo entrega antes de arrancar la interfaz.

use std::path::PathBuf;

#[cfg(target_os = "android")]
static ANDROID_FILES: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Registra el directorio interno de la app en Android (`.../files`).
#[cfg(target_os = "android")]
pub fn set_android_files(dir: PathBuf) {
    let _ = ANDROID_FILES.set(dir);
}

/// Raíz de los datos persistentes (`perfil.json`, favoritas, descargas…).
pub fn data_root() -> PathBuf {
    #[cfg(target_os = "android")]
    if let Some(dir) = ANDROID_FILES.get() {
        return dir.join("FemHeavenData");
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join("FemHeavenData")
}

/// Directorio de caché (miniaturas y vídeos descargados).
pub fn cache_root() -> PathBuf {
    #[cfg(target_os = "android")]
    if let Some(dir) = ANDROID_FILES.get() {
        // `.../files` → hermana `.../cache`, que Android limpia si hace falta.
        let base = dir
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| dir.clone());
        return base.join("cache").join("femheaven");
    }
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
