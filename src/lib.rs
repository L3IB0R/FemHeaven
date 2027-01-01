//! FemHeaven — núcleo compartido entre escritorio y Android.
//!
//! La lógica (fuentes, datos, descargas, vídeo) es la misma en las dos
//! plataformas; la interfaz de escritorio vive en [`app`] y la táctil en
//! su propio módulo. `android_main` es el punto de entrada que exige
//! `android-activity`.

pub mod app;
pub mod backup;
pub mod booru;
pub mod data;
pub mod jobs;
pub mod paths;
pub mod video;

/// Puente con Android (Galería y apps del sistema). Solo compila allí.
#[cfg(target_os = "android")]
pub mod android;

use eframe::egui;

/// Opciones de ventana comunes. En Android el tamaño lo pone el sistema.
fn native_options() -> eframe::NativeOptions {
    #[cfg(not(target_os = "android"))]
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([1200.0, 800.0])
        .with_min_inner_size([700.0, 500.0]);
    #[cfg(target_os = "android")]
    let viewport = egui::ViewportBuilder::default();

    eframe::NativeOptions {
        viewport,
        ..Default::default()
    }
}

/// Arranca la aplicación de escritorio.
pub fn run(cli_tag: Option<String>) -> eframe::Result {
    eframe::run_native(
        "FemHeaven",
        native_options(),
        Box::new(move |cc| Ok(Box::new(app::FemApp::new(cc, cli_tag)) as Box<dyn eframe::App>)),
    )
}

/// Punto de entrada Android (`android-activity` lo llama desde su glue).
///
/// Las trazas de `eprintln!` llegan a `adb logcat` (etiqueta `RustStdoutStderr`).
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: android_activity::AndroidApp) {
    // La actividad (no la Application) es quien tiene ventana/insets.
    crate::android::guardar_actividad(app.activity_as_ptr());
    // Datos y caché en el almacenamiento privado de la app.
    if let Some(dir) = app.internal_data_path() {
        paths::set_android_files(dir);
    }
    let mut opts = native_options();
    opts.android_app = Some(app);
    if let Err(e) = eframe::run_native(
        "FemHeaven",
        opts,
        Box::new(|cc| Ok(Box::new(app::FemApp::new(cc, None)) as Box<dyn eframe::App>)),
    ) {
        eprintln!("femheaven: no pude arrancar: {e}");
    }
}
