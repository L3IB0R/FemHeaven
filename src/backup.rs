//! Copia de seguridad completa en un `.zip`: perfil, favoritas (con sus
//! imágenes), avatar, colecciones, lecturas e historial.
//!
//! En Android las copias viven en `Descargas/FemHeaven` (MediaStore), para
//! que sobrevivan al borrado de la app y se puedan llevar de un teléfono
//! a otro. Importar una copia **reemplaza** todo lo actual.

use anyhow::{Context, Result, bail};
use std::io::{Cursor, Read, Write};
use std::path::Path;
#[cfg(not(target_os = "android"))]
use std::path::PathBuf;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::data::{self, Store};

/// Una copia de seguridad encontrada (en Descargas/FemHeaven).
#[derive(Clone, Debug)]
pub struct Copia {
    /// Identificador de MediaStore en Android (0 en escritorio).
    pub id: i64,
    pub nombre: String,
    /// Marca de tiempo unix (segundos).
    pub fecha: i64,
}

const FICHEROS: [&str; 5] = [
    "perfil.json",
    "favoritas.json",
    "historial.json",
    "colecciones.json",
    "lecturas.json",
];

/// Sello local `AAAAMMDD-HHMM` para nombrar la copia.
fn sello_local() -> String {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        format!(
            "{:04}{:02}{:02}-{:02}{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min
        )
    }
}

/// Fecha local legible «dd/mm/aaaa hh:mm» a partir de unix (segundos).
pub fn fecha_legible(unix: i64) -> String {
    unsafe {
        let t = unix as libc::time_t;
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        format!(
            "{:02}/{:02}/{:04} {:02}:{:02}",
            tm.tm_mday,
            tm.tm_mon + 1,
            tm.tm_year + 1900,
            tm.tm_hour,
            tm.tm_min
        )
    }
}

/// Nombre para una copia nueva.
pub fn nombre_copia() -> String {
    format!("FemHeaven-copia-{}.zip", sello_local())
}

fn meter<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    nombre: &str,
    datos: &[u8],
    opts: SimpleFileOptions,
) -> Result<()> {
    zip.start_file(nombre, opts)
        .with_context(|| format!("no pude añadir {nombre} a la copia"))?;
    zip.write_all(datos)?;
    Ok(())
}

/// Empaqueta todo el estado de `store` (leyendo los archivos de `dir`,
/// que normalmente es `store.dir`) en los bytes de un `.zip`.
///
/// La ruta absoluta del avatar se normaliza a `avatar.png` para que la
/// copia funcione en otro teléfono; al importar se reengancha a la ruta
/// del dispositivo nuevo.
pub fn empaquetar(store: &Store, dir: &Path) -> Result<Vec<u8>> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let comprimido =
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let guardado = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);

        let mut perfil = store.perfil.clone();
        let avatar = dir.join("avatar.png");
        let hay_avatar = avatar.is_file();
        if hay_avatar {
            perfil.avatar = "avatar.png".into();
        } else {
            perfil.avatar.clear();
        }
        let perfil_json = serde_json::to_string_pretty(&perfil)?;
        meter(&mut zip, "perfil.json", perfil_json.as_bytes(), comprimido)?;

        for (nombre, datos) in [
            (
                "favoritas.json",
                serde_json::to_string_pretty(&store.favoritas)?,
            ),
            (
                "historial.json",
                serde_json::to_string_pretty(&store.historial)?,
            ),
            (
                "colecciones.json",
                serde_json::to_string_pretty(&store.colecciones)?,
            ),
            (
                "lecturas.json",
                serde_json::to_string_pretty(&store.lecturas)?,
            ),
        ] {
            meter(&mut zip, nombre, datos.as_bytes(), comprimido)?;
        }
        if hay_avatar {
            let bytes = std::fs::read(&avatar).context("no pude leer avatar.png")?;
            meter(&mut zip, "avatar.png", &bytes, guardado)?;
        }
        for f in &store.favoritas {
            let Some(limpio) = Path::new(&f.archivo).file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let ruta = dir.join("favoritas").join(limpio);
            if !ruta.is_file() {
                continue;
            }
            let bytes =
                std::fs::read(&ruta).with_context(|| format!("no pude leer favoritas/{limpio}"))?;
            meter(&mut zip, &format!("favoritas/{limpio}"), &bytes, guardado)?;
        }
        zip.finish()?;
    }
    Ok(cursor.into_inner())
}

/// Desempaqueta una copia en `dir`, **reemplazando** el perfil, las
/// favoritas (y sus imágenes), el avatar, colecciones, lecturas e
/// historial que hubiera. No toca las descargas ni la caché.
///
/// Devuelve el perfil ya con el avatar apuntando a la ruta de este
/// dispositivo.
pub fn desempaquetar(bytes: &[u8], dir: &Path) -> Result<data::Perfil> {
    let mut zip =
        ZipArchive::new(Cursor::new(bytes)).context("el archivo no es una copia válida (.zip)")?;
    let mut archivos: Vec<(String, Vec<u8>)> = Vec::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        if f.is_dir() {
            continue;
        }
        let nombre = f.name().to_string();
        if nombre.contains("..") || nombre.starts_with('/') || nombre.contains('\\') {
            continue;
        }
        let permitido = FICHEROS.contains(&nombre.as_str())
            || nombre == "avatar.png"
            || nombre
                .strip_prefix("favoritas/")
                .is_some_and(|resto| !resto.is_empty() && !resto.contains('/'));
        if !permitido {
            continue;
        }
        let mut datos = Vec::new();
        f.read_to_end(&mut datos)?;
        archivos.push((nombre, datos));
    }
    let Some(perfil_txt) = archivos
        .iter()
        .find(|(n, _)| n == "perfil.json")
        .map(|(_, d)| d.clone())
    else {
        bail!("el .zip no parece una copia de FemHeaven (falta perfil.json)");
    };
    let mut perfil: data::Perfil =
        serde_json::from_slice(&perfil_txt).context("el perfil de la copia está dañado")?;

    // A partir de aquí ya está validado: se reemplaza lo actual.
    let _ = std::fs::create_dir_all(dir);
    for nombre in FICHEROS {
        let _ = std::fs::remove_file(dir.join(nombre));
    }
    let _ = std::fs::remove_file(dir.join("avatar.png"));
    let favs_dir = dir.join("favoritas");
    if favs_dir.is_dir() {
        let _ = std::fs::remove_dir_all(&favs_dir);
    }
    std::fs::create_dir_all(&favs_dir)
        .with_context(|| format!("no pude crear {}", favs_dir.display()))?;

    let mut hay_avatar = false;
    for (nombre, datos) in &archivos {
        if nombre == "avatar.png" {
            hay_avatar = true;
            let destino = dir.join("avatar.png");
            std::fs::write(&destino, datos).context("no pude escribir el avatar")?;
            continue;
        }
        if let Some(resto) = nombre.strip_prefix("favoritas/") {
            let destino = favs_dir.join(resto);
            std::fs::write(&destino, datos)
                .with_context(|| format!("no pude escribir favoritas/{resto}"))?;
            continue;
        }
        std::fs::write(dir.join(nombre), datos)
            .with_context(|| format!("no pude escribir {nombre}"))?;
    }

    // La ruta del avatar se reengancha a este dispositivo.
    if hay_avatar {
        perfil.avatar = dir.join("avatar.png").display().to_string();
    } else {
        perfil.avatar.clear();
    }
    let texto = serde_json::to_string_pretty(&perfil)?;
    std::fs::write(dir.join("perfil.json"), texto).context("no pude escribir perfil.json")?;
    Ok(perfil)
}

/// Carpeta de copias en escritorio (`~/Descargas/FemHeaven`).
#[cfg(not(target_os = "android"))]
pub fn dir_escritorio() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    let base = PathBuf::from(home);
    let descargas = if base.join("Descargas").is_dir() || !base.join("Downloads").is_dir() {
        base.join("Descargas")
    } else {
        base.join("Downloads")
    };
    descargas.join("FemHeaven")
}

/// Guarda los bytes de una copia y devuelve la ruta visible para el aviso.
pub fn guardar_copia(nombre: &str, bytes: &[u8]) -> Result<String> {
    #[cfg(target_os = "android")]
    {
        crate::android::guardar_descarga(nombre, bytes, "application/zip")
    }
    #[cfg(not(target_os = "android"))]
    {
        let dir = dir_escritorio();
        std::fs::create_dir_all(&dir)
            .with_context(|| format!("no pude crear {}", dir.display()))?;
        let destino = dir.join(nombre);
        std::fs::write(&destino, bytes)
            .with_context(|| format!("no pude escribir {}", destino.display()))?;
        Ok(destino.display().to_string())
    }
}

/// Lista las copias disponibles (más recientes primero).
pub fn listar_copias() -> Vec<Copia> {
    #[cfg(target_os = "android")]
    {
        crate::android::listar_copias()
            .into_iter()
            .map(|(id, nombre, fecha)| Copia { id, nombre, fecha })
            .collect()
    }
    #[cfg(not(target_os = "android"))]
    {
        let dir = dir_escritorio();
        let Ok(rd) = std::fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut out: Vec<Copia> = rd
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let nombre = e.file_name().to_string_lossy().to_string();
                if !nombre.to_ascii_lowercase().ends_with(".zip") {
                    return None;
                }
                let meta = e.metadata().ok()?;
                let fecha = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                Some(Copia {
                    id: 0,
                    nombre,
                    fecha,
                })
            })
            .collect();
        out.sort_by(|a, b| b.fecha.cmp(&a.fecha).then_with(|| a.nombre.cmp(&b.nombre)));
        out
    }
}

/// Lee los bytes de una copia de la lista.
pub fn leer_copia(copia: &Copia) -> Result<Vec<u8>> {
    #[cfg(target_os = "android")]
    {
        let tmp = crate::paths::cache_root().join("copia_import.zip");
        if let Some(p) = tmp.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        if !crate::android::leer_descarga(copia.id, &tmp.to_string_lossy()) {
            bail!("no pude leer la copia de Descargas");
        }
        let bytes = std::fs::read(&tmp).context("no pude leer la copia descargada")?;
        let _ = std::fs::remove_file(&tmp);
        Ok(bytes)
    }
    #[cfg(not(target_os = "android"))]
    {
        let nombre = Path::new(&copia.nombre)
            .file_name()
            .and_then(|n| n.to_str())
            .context("nombre de copia raro")?;
        let ruta = dir_escritorio().join(nombre);
        std::fs::read(&ruta).with_context(|| format!("no pude leer {}", ruta.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::booru::Source;
    use crate::data::Favorita;

    fn dir_tmp(nombre: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "fh_backup_test_{}_{}_{}",
            nombre,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn store_de_prueba(dir: &Path) -> Store {
        let perfil = data::Perfil {
            nickname: "cielo".into(),
            avatar: dir.join("avatar.png").display().to_string(),
            ..Default::default()
        };
        let fav = Favorita {
            id: 7,
            fuente: Source::Danbooru,
            tags: "test".into(),
            score: 12,
            thumb: String::new(),
            view: String::new(),
            full: String::new(),
            width: 100,
            height: 100,
            is_video: false,
            archivo: "fav_7.png".into(),
            fecha: 1234,
        };
        Store {
            dir: dir.to_path_buf(),
            perfil,
            favoritas: vec![fav],
            historial: vec!["gato".into()],
            colecciones: Vec::new(),
            lecturas: Vec::new(),
        }
    }

    #[test]
    fn copia_va_y_vuelve_a_otro_directorio() {
        let origen = dir_tmp("origen");
        let destino = dir_tmp("destino");
        let store = store_de_prueba(&origen);
        std::fs::create_dir_all(origen.join("favoritas")).unwrap();
        std::fs::write(origen.join("favoritas/fav_7.png"), b"imagen").unwrap();
        std::fs::write(origen.join("avatar.png"), b"avatar").unwrap();

        let bytes = empaquetar(&store, &origen).unwrap();
        // El perfil empaquetado lleva la ruta relativa, no la absoluta.
        let mut zip = ZipArchive::new(Cursor::new(&bytes)).unwrap();
        let mut txt = String::new();
        zip.by_name("perfil.json")
            .unwrap()
            .read_to_string(&mut txt)
            .unwrap();
        assert!(txt.contains("\"avatar\": \"avatar.png\""));

        // En el destino había cosas viejas: se reemplazan.
        std::fs::create_dir_all(destino.join("favoritas")).unwrap();
        std::fs::write(destino.join("favoritas/vieja.png"), b"vieja").unwrap();
        std::fs::write(destino.join("perfil.json"), b"{}").unwrap();

        let perfil = desempaquetar(&bytes, &destino).unwrap();
        assert_eq!(perfil.nickname, "cielo");
        assert_eq!(
            perfil.avatar,
            destino.join("avatar.png").display().to_string()
        );
        assert_eq!(
            std::fs::read(destino.join("avatar.png")).unwrap(),
            b"avatar"
        );
        assert_eq!(
            std::fs::read(destino.join("favoritas/fav_7.png")).unwrap(),
            b"imagen"
        );
        assert!(!destino.join("favoritas/vieja.png").exists());
        let favs: Vec<Favorita> =
            serde_json::from_slice(&std::fs::read(destino.join("favoritas.json")).unwrap())
                .unwrap();
        assert_eq!(favs.len(), 1);
        assert_eq!(favs[0].id, 7);
        let hist: Vec<String> =
            serde_json::from_slice(&std::fs::read(destino.join("historial.json")).unwrap())
                .unwrap();
        assert_eq!(hist, vec!["gato".to_string()]);
        let _ = std::fs::remove_dir_all(&origen);
        let _ = std::fs::remove_dir_all(&destino);
    }

    #[test]
    fn zip_ajeno_se_rechaza_sin_tocar_nada() {
        let dir = dir_tmp("ajeno");
        std::fs::write(dir.join("perfil.json"), b"lo mio").unwrap();
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut cursor);
            zip.start_file("hola.txt", SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"hola").unwrap();
            zip.finish().unwrap();
        }
        let err = desempaquetar(&cursor.into_inner(), &dir).unwrap_err();
        assert!(err.to_string().contains("perfil.json"));
        assert_eq!(std::fs::read(dir.join("perfil.json")).unwrap(), b"lo mio");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
