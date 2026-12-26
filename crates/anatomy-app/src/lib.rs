//! RustOnAna — fast 3D anatomy viewer & study studio.
//!
//! The desktop binary in `main.rs` is a thin wrapper around [`run_desktop`];
//! Android loads this crate as a `cdylib` and enters through `android_main`.

mod android_ime;
mod app;
mod data;
mod exam;
mod exam_grader;
mod icons;
mod platform;
mod store;
mod theme;
mod tree;

/// Initialize Android app-private paths and run the eframe app.
///
/// Called by the `anatomy-android` cdylib entry point; the desktop binary
/// uses [`run_desktop`] instead.
#[cfg(target_os = "android")]
pub fn run_android(app: android_activity::AndroidApp) -> eframe::Result<()> {
    platform::init(app.clone());
    log::info!(
        "RustOnAna {} starting on Android (data dir: {:?})",
        env!("CARGO_PKG_VERSION"),
        platform::data_dir()
    );

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("RustOnAna")
            .with_app_id("RustOnAna"),
        renderer: eframe::Renderer::Wgpu,
        android_app: Some(app),
        ..Default::default()
    };

    eframe::run_native(
        "RustOnAna",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}

pub fn run_desktop() -> eframe::Result<()> {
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
