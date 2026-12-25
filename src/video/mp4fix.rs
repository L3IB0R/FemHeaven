//! Normalización mínima de MP4 para el extractor de Android.
//!
//! Algunos MP4 de Danbooru (los que salen del muxer de Twitter con marca
//! `iso5`) traen la caja `ctts` con flags distintos de cero. El
//! `MPEG4Extractor` de Android rechaza esos archivos («source has no track» /
//! «Prepare failed»). Basta reescribir la marca mayor de `ftyp` a `isom` y
//! poner a cero versión+flags de cada `ctts`: el `mdat` y los offsets no se
//! tocan, así que la reparación es instantánea y el archivo sigue siendo un
//! MP4 válido para cualquier otro reproductor.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use anyhow::{Context as _, Result};

/// Marcas `ftyp` que el extractor de Android acepta sin reparos.
const MARCAS_SEGURAS: [&[u8; 4]; 16] = [
    b"isom", b"iso2", b"avc1", b"hvc1", b"hev1", b"av01", b"vp09", b"mp41", b"mp42", b"3gp4",
    b"3gp5", b"3g2a", b"qt  ", b"M4V ", b"f4v ", b"dash",
];

/// Cajas dentro de las que buscamos `ctts` (moov → trak → mdia → minf → stbl).
const CONTENEDORES: [&[u8; 4]; 5] = [b"moov", b"trak", b"mdia", b"minf", b"stbl"];

#[derive(Debug, Clone, Copy)]
struct Caja {
    inicio: u64,
    tipo: [u8; 4],
    tamaño: u64,
    cabecera: u64,
}

fn marca_segura(m: &[u8; 4]) -> bool {
    MARCAS_SEGURAS.contains(&m)
}

fn es_contenedor(t: &[u8; 4]) -> bool {
    CONTENEDORES.contains(&t)
}

/// Lee la cabecera de la caja que empieza en `pos`, sin pasarse de `fin`.
fn leer_caja(f: &mut File, pos: u64, fin: u64) -> Result<Option<Caja>> {
    if pos + 8 > fin {
        return Ok(None);
    }
    f.seek(SeekFrom::Start(pos))?;
    let mut h = [0u8; 8];
    f.read_exact(&mut h)?;
    let mut tam = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64;
    let mut tipo = [0u8; 4];
    tipo.copy_from_slice(&h[4..8]);
    let mut cabecera = 8u64;
    if tam == 1 {
        if pos + 16 > fin {
            return Ok(None);
        }
        let mut e = [0u8; 8];
        f.read_exact(&mut e)?;
        tam = u64::from_be_bytes(e);
        cabecera = 16;
    } else if tam == 0 {
        tam = fin - pos;
    }
    let cabe = tam >= cabecera
        && pos
            .checked_add(tam)
            .is_some_and(|final_caja| final_caja <= fin);
    if !cabe {
        return Ok(None);
    }
    Ok(Some(Caja {
        inicio: pos,
        tipo,
        tamaño: tam,
        cabecera,
    }))
}

fn recorrer(
    f: &mut File,
    inicio: u64,
    fin: u64,
    profundidad: u8,
    ftyp: &mut Vec<Caja>,
    ctts: &mut Vec<Caja>,
) -> Result<()> {
    let mut pos = inicio;
    while pos + 8 <= fin {
        let Some(c) = leer_caja(f, pos, fin)? else {
            break;
        };
        if &c.tipo == b"ftyp" {
            ftyp.push(c);
        } else if &c.tipo == b"ctts" {
            ctts.push(c);
        } else if profundidad > 0 && es_contenedor(&c.tipo) {
            recorrer(
                f,
                pos + c.cabecera,
                pos + c.tamaño,
                profundidad - 1,
                ftyp,
                ctts,
            )?;
        }
        pos += c.tamaño;
    }
    Ok(())
}

/// Corrige en sitio un MP4 para el extractor de Android.
///
/// Devuelve la lista de cambios hechos (vacía si no hacía falta tocar nada o
/// si el archivo no es un MP4). Los archivos WebM u otros se dejan intactos.
pub fn normalizar(ruta: &Path) -> Result<Vec<String>> {
    let mut f = OpenOptions::new()
        .read(true)
        .write(true)
        .open(ruta)
        .with_context(|| format!("abrir {}", ruta.display()))?;
    let fin = f.metadata()?.len();
    if fin < 16 {
        return Ok(Vec::new());
    }
    let mut ftyp = Vec::new();
    let mut ctts = Vec::new();
    recorrer(&mut f, 0, fin, 5, &mut ftyp, &mut ctts)?;

    let mut cambios = Vec::new();

    if let Some(c) = ftyp.first() {
        let base = c.inicio + c.cabecera;
        if c.tamaño >= c.cabecera + 8 {
            let mut marca = [0u8; 4];
            f.seek(SeekFrom::Start(base))?;
            f.read_exact(&mut marca)?;
            if !marca_segura(&marca) {
                f.seek(SeekFrom::Start(base))?;
                f.write_all(b"isom")?;
                cambios.push(format!("ftyp {}→isom", String::from_utf8_lossy(&marca)));
                // Si hay marcas compatibles, la primera también pasa a isom
                // (algunos extractores solo miran esa lista).
                if c.tamaño >= c.cabecera + 12 {
                    f.seek(SeekFrom::Start(base + 8))?;
                    f.write_all(b"isom")?;
                }
            }
        }
    }

    for c in &ctts {
        let base = c.inicio + c.cabecera;
        if c.tamaño < c.cabecera + 8 {
            continue;
        }
        let mut vf = [0u8; 4];
        f.seek(SeekFrom::Start(base))?;
        f.read_exact(&mut vf)?;
        let version = vf[0];
        let flags = u32::from_be_bytes([0, vf[1], vf[2], vf[3]]);
        if version == 0 && flags != 0 {
            f.seek(SeekFrom::Start(base))?;
            f.write_all(&[0u8; 4])?;
            cambios.push(format!("ctts@{base} flags {flags}→0"));
        }
    }

    if !cambios.is_empty() {
        f.flush()?;
    }
    Ok(cambios)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn caja(tipo: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut v = Vec::with_capacity(8 + payload.len());
        v.extend_from_slice(&((8 + payload.len()) as u32).to_be_bytes());
        v.extend_from_slice(tipo);
        v.extend_from_slice(payload);
        v
    }

    fn ftyp(marca: &[u8; 4], compat: &[u8; 4]) -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(marca);
        p.extend_from_slice(&[0, 0, 2, 0]);
        p.extend_from_slice(compat);
        caja(b"ftyp", &p)
    }

    fn ctts(flags: u32, entradas: &[(u32, u32)]) -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(&flags.to_be_bytes());
        p.extend_from_slice(&(entradas.len() as u32).to_be_bytes());
        for (n, off) in entradas {
            p.extend_from_slice(&n.to_be_bytes());
            p.extend_from_slice(&off.to_be_bytes());
        }
        caja(b"ctts", &p)
    }

    fn mp4(marca: &[u8; 4], compat: &[u8; 4], flags_ctts: u32, mdat: &[u8]) -> Vec<u8> {
        let stbl = caja(b"stbl", &ctts(flags_ctts, &[(1, 16), (2, 41), (1, 0)]));
        let minf = caja(b"minf", &stbl);
        let mdia = caja(b"mdia", &minf);
        let trak = caja(b"trak", &mdia);
        let moov = caja(b"moov", &trak);
        let mut v = Vec::new();
        v.extend_from_slice(&ftyp(marca, compat));
        v.extend_from_slice(&moov);
        v.extend_from_slice(&caja(b"mdat", mdat));
        v
    }

    fn archivo_temporal(nombre: &str, datos: &[u8]) -> std::path::PathBuf {
        let ruta = std::env::temp_dir().join(format!(
            "femheaven-mp4fix-{}-{nombre}.mp4",
            std::process::id()
        ));
        std::fs::write(&ruta, datos).unwrap();
        ruta
    }

    #[test]
    fn arregla_marca_iso5_y_flags_de_ctts() {
        let original = mp4(b"iso5", b"iso6", 1, &[1, 2, 3, 4, 5, 6]);
        let ruta = archivo_temporal("iso5", &original);
        let cambios = normalizar(&ruta).unwrap();
        assert_eq!(cambios.len(), 2, "{cambios:?}");
        let arreglado = std::fs::read(&ruta).unwrap();
        assert_eq!(&arreglado[8..12], b"isom");
        assert_eq!(&arreglado[16..20], b"isom");
        // El ctts queda con versión 0 y flags 0, conservando sus entradas.
        let i = arreglado.windows(4).position(|w| w == b"ctts").unwrap();
        assert_eq!(&arreglado[i + 4..i + 8], &[0, 0, 0, 0]);
        assert_eq!(&arreglado[i + 8..i + 12], &3u32.to_be_bytes());
        // El mdat sigue intacto al final.
        assert!(arreglado.ends_with(&[0, 0, 0, 14, b'm', b'd', b'a', b't', 1, 2, 3, 4, 5, 6]));
        let _ = std::fs::remove_file(&ruta);
        // Una segunda pasada ya no toca nada.
        let ruta2 = archivo_temporal("iso5bis", &arreglado);
        assert!(normalizar(&ruta2).unwrap().is_empty());
        let _ = std::fs::remove_file(&ruta2);
    }

    #[test]
    fn mp4_sano_no_se_toca() {
        let original = mp4(b"isom", b"mp41", 0, &[9, 8, 7]);
        let ruta = archivo_temporal("sano", &original);
        let cambios = normalizar(&ruta).unwrap();
        assert!(cambios.is_empty(), "{cambios:?}");
        assert_eq!(std::fs::read(&ruta).unwrap(), original);
        let _ = std::fs::remove_file(&ruta);
    }

    #[test]
    fn webm_no_se_toca() {
        let webm = [
            0x1A, 0x45, 0xDF, 0xA3, 0x9F, 0x42, 0x86, 0x81, 0x01, 0, 0, 0, 0, 0, 0, 0,
        ];
        let ruta = archivo_temporal("webm", &webm);
        let cambios = normalizar(&ruta).unwrap();
        assert!(cambios.is_empty());
        assert_eq!(std::fs::read(&ruta).unwrap(), webm);
        let _ = std::fs::remove_file(&ruta);
    }

    #[test]
    fn archivo_corrupto_no_rompe() {
        let basura = [0u8; 64];
        let ruta = archivo_temporal("basura", &basura);
        assert!(normalizar(&ruta).unwrap().is_empty());
        let _ = std::fs::remove_file(&ruta);
    }
}
