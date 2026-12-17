//! Filesystem layout of the application.
//!
//! Everything lives under `<config_dir>/clash-verge-gp`:
//!
//! ```text
//! clash-verge-gp/
//! ├── settings.json      app settings
//! ├── profiles.json      profile index
//! ├── profiles/          downloaded / imported profile files
//! ├── core/              mihomo binary (mihomo / mihomo.exe)
//! ├── runtime.yaml       generated config passed to the core
//! └── (geo data etc. written by mihomo itself, since this is its home dir)
//! ```

use std::path::PathBuf;

use anyhow::{Context, Result};

pub const APP_DIR_NAME: &str = "clash-verge-gp";

pub fn app_home() -> PathBuf {
    dirs::config_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(APP_DIR_NAME)
}

pub fn settings_file() -> PathBuf {
    app_home().join("settings.json")
}

pub fn profiles_index_file() -> PathBuf {
    app_home().join("profiles.json")
}

pub fn profiles_dir() -> PathBuf {
    app_home().join("profiles")
}

pub fn core_dir() -> PathBuf {
    app_home().join("core")
}

pub fn runtime_config_file() -> PathBuf {
    app_home().join("runtime.yaml")
}

pub fn merge_file() -> PathBuf {
    app_home().join("merge.yaml")
}

pub fn core_binary_name() -> &'static str {
    if cfg!(windows) { "mihomo.exe" } else { "mihomo" }
}

/// Default location of the managed core binary.
pub fn default_core_binary() -> PathBuf {
    core_dir().join(core_binary_name())
}

/// Locate a pre-bundled (sidecar) core binary shipped alongside the application:
/// - `<exe_dir>/mihomo(.exe)`
/// - `<exe_dir>/resources/mihomo(.exe)`
/// - `<exe_dir>/../Resources/mihomo` (macOS `.app` bundle)
/// - `./resources/mihomo(.exe)` (development runs)
pub fn bundled_core_binary() -> Option<PathBuf> {
    let bin = core_binary_name();
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(bin));
            candidates.push(dir.join("resources").join(bin));
            if let Some(parent) = dir.parent() {
                candidates.push(parent.join("Resources").join(bin));
            }
        }
    }
    candidates.push(PathBuf::from("resources").join(bin));
    candidates.into_iter().find(|p| p.is_file())
}

pub fn ensure_dirs() -> Result<()> {
    for dir in [app_home(), profiles_dir(), core_dir()] {
        std::fs::create_dir_all(&dir)
            .with_context(|| format!("failed to create directory {}", dir.display()))?;
    }
    sync_bundled_geo_files();
    Ok(())
}

/// Candidate directories that may contain bundled resources (mihomo + geo files).
fn bundled_resource_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            dirs.push(dir.join("resources"));
            if let Some(parent) = dir.parent() {
                // macOS .app/Contents/Resources
                dirs.push(parent.join("Resources"));
            }
            dirs.push(dir.to_path_buf());
        }
    }
    dirs.push(PathBuf::from("resources"));
    dirs
}

/// Copy pre-bundled GeoIP / GeoSite databases from the app bundle into `app_home()`
/// if they are not already present, so Mihomo can start offline without hitting GitHub.
pub fn sync_bundled_geo_files() {
    const GEO_FILES: [&str; 4] = ["geoip.metadb", "geoip.dat", "geosite.dat", "country.mmdb"];
    let home = app_home();
    let res_dirs = bundled_resource_dirs();
    for file in GEO_FILES {
        let dest = home.join(file);
        if dest.is_file() {
            continue;
        }
        for dir in &res_dirs {
            let src = dir.join(file);
            if src.is_file() {
                if let Err(err) = std::fs::copy(&src, &dest) {
                    log::warn!("failed to copy bundled {file}: {err}");
                }
                break;
            }
        }
    }
}
