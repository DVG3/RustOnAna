//! Platform helpers: app-private paths and APK asset preparation on Android.
//!
//! Desktop behaviour is unchanged: `data_dir()` is `None`, the store keeps
//! using `%APPDATA%` / `$XDG_DATA_HOME`, and pack discovery uses the working
//! directory / executable-relative candidates.

use std::path::PathBuf;

#[cfg(target_os = "android")]
use std::sync::OnceLock;

#[cfg(target_os = "android")]
static ANDROID_APP: OnceLock<android_activity::AndroidApp> = OnceLock::new();

#[cfg(target_os = "android")]
pub fn init(app: android_activity::AndroidApp) {
    let _ = ANDROID_APP.set(app);
}

#[cfg(target_os = "android")]
pub(crate) fn android_app() -> Option<android_activity::AndroidApp> {
    ANDROID_APP.get().cloned()
}

/// App-private data directory on Android (`.../files`); `None` on desktop.
pub fn data_dir() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    {
        ANDROID_APP
            .get()
            .and_then(|app| app.internal_data_path())
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

/// Where the runtime anatomy pack lives on Android (`files/packs/za-anatomy`).
pub fn pack_dir() -> Option<PathBuf> {
    data_dir().map(|dir| dir.join("packs").join("za-anatomy"))
}

#[cfg(target_os = "android")]
const PACK_ASSETS: &[&str] = &[
    "manifest.toml",
    "anatomy.json",
    "i18n/vi.json",
    "model.glb",
];

/// Copy the bundled pack out of the APK into app-private storage when missing
/// or incomplete. Files are written to a temporary name and renamed, so an
/// interrupted launch never leaves a truncated `model.glb` behind.
///
/// `progress` receives a 0..=100 percentage. No-op on desktop.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn prepare_pack(progress: &mut dyn FnMut(u8)) -> anyhow::Result<()> {
    #[cfg(target_os = "android")]
    {
        use android_activity::ndk::asset::AssetManager;
        use anyhow::{Context, anyhow};
        use std::ffi::CString;
        use std::io::{Read, Write};

        let app = ANDROID_APP
            .get()
            .ok_or_else(|| anyhow!("Android application context is not initialized"))?;
        let root = pack_dir().ok_or_else(|| anyhow!("internal data path is unavailable"))?;
        let assets: AssetManager = app.asset_manager();
        std::fs::create_dir_all(&root)
            .with_context(|| format!("creating {}", root.display()))?;

        // First collect the expected plain lengths so cached files can be
        // validated cheaply without reading 100 MB of assets twice.
        let mut total: u64 = 0;
        let mut entries = Vec::with_capacity(PACK_ASSETS.len());
        for &rel in PACK_ASSETS {
            let display = format!("za-anatomy/{rel}");
            let asset_path =
                CString::new(display.as_str()).context("asset path contains a NUL byte")?;
            let asset = assets
                .open(&asset_path)
                .with_context(|| format!("missing APK asset {display}"))?;
            let len = asset.length() as u64;
            total += len;
            entries.push((rel, asset_path, display, len));
        }
        total = total.max(1);

        let mut copied: u64 = 0;
        for (rel, asset_path, display, len) in entries {
            let dest = root.join(rel);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("creating {}", parent.display()))?;
            }
            let cached_ok = std::fs::metadata(&dest)
                .map(|m| m.is_file() && m.len() == len)
                .unwrap_or(false);
            if cached_ok {
                copied += len;
                progress(((copied * 100 / total) as u8).min(100));
                continue;
            }

            let tmp = dest.with_extension("part");
            {
                let mut src = assets
                    .open(&asset_path)
                    .with_context(|| format!("opening APK asset {display}"))?;
                let file = std::fs::File::create(&tmp)
                    .with_context(|| format!("creating {}", tmp.display()))?;
                let mut out = std::io::BufWriter::new(file);
                let mut buf = vec![0u8; 512 * 1024];
                loop {
                    let n = src
                        .read(&mut buf)
                        .with_context(|| format!("reading APK asset {display}"))?;
                    if n == 0 {
                        break;
                    }
                    out.write_all(&buf[..n])
                        .with_context(|| format!("writing {}", tmp.display()))?;
                    copied += n as u64;
                    progress(((copied * 100 / total) as u8).min(100));
                }
                out.flush()?;
            }
            if dest.exists() {
                std::fs::remove_file(&dest)
                    .with_context(|| format!("replacing {}", dest.display()))?;
            }
            std::fs::rename(&tmp, &dest)
                .with_context(|| format!("moving {} into place", tmp.display()))?;
            log::info!("prepared bundled asset {}", dest.display());
        }
        progress(100);
        Ok(())
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = progress;
        Ok(())
    }
}
