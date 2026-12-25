//! RustOnAna — fast 3D anatomy viewer & study studio.

mod app;
mod data;
mod exam;
mod icons;
mod store;
mod theme;
mod tree;

fn main() -> eframe::Result<()> {
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info,wgpu_core=warn,wgpu_hal=warn,naga=warn,eframe=warn,egui_wgpu=warn"),
    )
    .init();

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("RustOnAna — 3D anatomy atlas")
            .with_app_id("RustOnAna")
            .with_min_inner_size([680.0, 480.0])
            .with_maximized(true),
        renderer: eframe::Renderer::Wgpu,
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "RustOnAna",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
