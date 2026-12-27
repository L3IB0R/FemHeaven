//! FemHeaven — galería de imágenes (boorus) con visor integrado, feed
//! personalizado, favoritas con colecciones y exportación.
//!
//! Uso:
//!   femheaven                → arranca con tu tag de perfil (vacío = recientes)
//!   femheaven "mi tag"       → arranca con ese tag
//!   femheaven --selftest     → prueba la red, el decodificador y el guardado
//!   femheaven --help         → muestra este mismo resumen y no arranca
//!
//! La lógica vive en la biblioteca `femheaven`; este binario es solo la
//! puerta de entrada de escritorio (Android tiene la suya en `android_main`).

use anyhow::Result;
use femheaven::{data, jobs};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--selftest") {
        jobs::selftest()?;
        return data::selftest();
    }
    // --help imprime el uso y no abre ventana (antes arrancaba la app entera).
    if args.iter().any(|a| a == "--help" || a == "-h") {
        for linea in [
            "FemHeaven — galería de imágenes (boorus) con visor integrado",
            "",
            "  femheaven                arranca con tu tag de perfil (vacío = recientes)",
            "  femheaven \"mi tag\"       arranca con ese tag",
            "  femheaven --selftest     prueba las fuentes en vivo y los datos",
            "  femheaven --help         este resumen (también -h)",
            "",
            "Datos: ~/FemHeavenData  ·  Instalador: ./install.sh --help",
        ] {
            println!("{linea}");
        }
        return Ok(());
    }
    // El tag de la línea de mandos manda sobre el del perfil.
    // Un flag que no conocemos no debe acabar siendo un «tag».
    let cli_tag = args.get(1).filter(|a| !a.starts_with('-')).cloned();

    // eframe::Error no es Send/Sync con glow; lo paso a texto para anyhow.
    femheaven::run(cli_tag).map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(())
}
