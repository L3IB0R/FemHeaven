//! FemHeaven — galería de imágenes (boorus) con visor integrado.
//!
//! Uso:
//!   femheaven                → arranca con el tag «femboy»
//!   femheaven "mi tag"       → arranca con ese tag
//!   femheaven --selftest     → prueba la red, el decodificador y el guardado

mod app;
mod booru;
mod jobs;

use anyhow::Result;
use eframe::egui;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--selftest") {
        return jobs::selftest();
    }
    let tags = args.get(1).cloned().unwrap_or_else(|| "femboy".to_string());

    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([700.0, 500.0]),
        ..Default::default()
    };
    eframe::run_native(
        "FemHeaven",
        opts,
        Box::new(move |cc| Ok(Box::new(app::FemApp::new(cc, tags)) as Box<dyn eframe::App>)),
    )?;
    Ok(())
}
