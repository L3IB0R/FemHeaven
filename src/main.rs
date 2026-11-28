//! FemHeaven — galería de imágenes (boorus) con visor integrado, feed
//! personalizado, favoritas con colecciones y exportación.
//!
//! Uso:
//!   femheaven                → arranca con tu tag de perfil (o «femboy»)
//!   femheaven "mi tag"       → arranca con ese tag
//!   femheaven --selftest     → prueba la red, el decodificador y el guardado
//!   femheaven --help         → muestra este mismo resumen y no arranca

mod app;
mod booru;
mod data;
mod jobs;
mod video;

use anyhow::Result;
use eframe::egui;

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
            "  femheaven                arranca con tu tag de perfil (o «femboy»)",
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

    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([700.0, 500.0]),
        ..Default::default()
    };
    eframe::run_native(
        "FemHeaven",
        opts,
        Box::new(move |cc| Ok(Box::new(app::FemApp::new(cc, cli_tag)) as Box<dyn eframe::App>)),
    )?;
    Ok(())
}
