//! Android cdylib entry point for RustOnAna (`android.app.NativeActivity`).
//!
//! The shared application lives in `anatomy-app`; this small crate exists so
//! desktop builds keep a plain rlib + executable and Android gets a cdylib.

#[cfg(target_os = "android")]
mod entry {
    use android_activity::AndroidApp;
    use log::LevelFilter;

    #[unsafe(no_mangle)]
    pub unsafe fn android_main(app: AndroidApp) {
        android_logger::init_once(
            android_logger::Config::default()
                .with_tag("RustOnAna")
                .with_max_level(LevelFilter::Info),
        );
        let previous_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            log::error!("panic: {info}");
            previous_hook(info);
        }));

        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if let Err(err) = anatomy_app::run_android(app) {
                log::error!("eframe failed on Android: {err:?}");
            }
        }))
        .unwrap_or_else(|_| log::error!("android_main aborted after panic"));
    }
}
