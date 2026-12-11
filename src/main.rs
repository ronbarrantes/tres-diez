//! tres-diez: a lightweight 3D modeler for 3D printing.
// No console window behind the app on Windows (release builds).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod boolean;
mod camera;
mod commands;
mod edit;
mod edit_mode;
mod formats;
mod handles;
mod help;
mod mesh;
mod poly;
mod project;
mod render;
mod scene;
mod shapes;
mod transform;
mod units;
mod viewport;
#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result<()> {
    let viewport = eframe::egui::ViewportBuilder::default()
        .with_inner_size([1100.0, 720.0])
        .with_min_inner_size([640.0, 420.0])
        .with_app_id("tres-diez")
        .with_drag_and_drop(true);
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        depth_buffer: 24,
        multisampling: 4,
        ..Default::default()
    };
    eframe::run_native(
        "tres-diez",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}

/// The web version: draws on the page's canvas (see `web/index.html`).
#[cfg(target_arch = "wasm32")]
fn main() {
    web::show_crashes();
    wasm_bindgen_futures::spawn_local(async {
        let options = eframe::WebOptions {
            depth_buffer: 24,
            ..Default::default()
        };
        eframe::WebRunner::new()
            .start(
                web::canvas(),
                options,
                Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
            )
            .await
            .expect("couldn't start tres-diez");
    });
}
