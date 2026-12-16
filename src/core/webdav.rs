//! Backup & restore (local ZIP and WebDAV sync).

use std::io::{Cursor, Read, Write};
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::paths;
use super::settings::WebDavConfig;

/// Pack `settings.json`, `profiles.json`, `merge.yaml`, and `profiles/*.yaml` into a ZIP archive.
pub fn pack_backup_dir(base_dir: &Path) -> Result<Vec<u8>> {
    let mut buf = Cursor::new(Vec::new());
    let mut writer = ZipWriter::new(&mut buf);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    for name in ["settings.json", "profiles.json", "merge.yaml"] {
        let path = base_dir.join(name);
        if path.is_file() {
            let data = std::fs::read(&path)
                .with_context(|| format!("读取 {} 失败", path.display()))?;
            writer.start_file(name, opts)?;
            writer.write_all(&data)?;
        }
    }

    let prof_dir = base_dir.join("profiles");
    if prof_dir.is_dir() {
        for entry in std::fs::read_dir(&prof_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file() {
                if let Some(fname) = path.file_name().and_then(|n| n.to_str()) {
                    let data = std::fs::read(&path)?;
                    writer.start_file(format!("profiles/{fname}"), opts)?;
                    writer.write_all(&data)?;
                }
            }
        }
    }

    writer.finish()?;
    Ok(buf.into_inner())
}

/// Extract a backup ZIP archive into `base_dir` safely (preventing path traversal).
pub fn unpack_backup_dir(bytes: &[u8], base_dir: &Path) -> Result<()> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).context("备份压缩包损坏或格式错误")?;
    std::fs::create_dir_all(base_dir.join("profiles"))?;

    for i in 0..archive.len() {
        let mut file = archive.by_index(i)?;
        let Some(rel) = file.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        if file.is_dir() {
            continue;
        }
        let target = base_dir.join(&rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut data = Vec::new();
        file.read_to_end(&mut data)?;
        std::fs::write(&target, data)?;
    }
    Ok(())
}

pub fn export_local_backup(target: &Path) -> Result<()> {
    let bytes = pack_backup_dir(&paths::app_home())?;
    std::fs::write(target, bytes).with_context(|| format!("写入 {} 失败", target.display()))
}

pub fn import_local_backup(source: &Path) -> Result<()> {
    let bytes = std::fs::read(source).with_context(|| format!("读取 {} 失败", source.display()))?;
    unpack_backup_dir(&bytes, &paths::app_home())
}

fn webdav_target_url(cfg: &WebDavConfig) -> Result<String> {
    let base = cfg.url.trim().trim_end_matches('/');
    if !(base.starts_with("http://") || base.starts_with("https://")) {
        bail!("WebDAV 地址必须以 http:// 或 https:// 开头");
    }
    let name = cfg.backup_name.trim();
    let name = if name.is_empty() {
        "clash-verge-gp-backup.zip"
    } else {
        name
    };
    Ok(format!("{base}/{name}"))
}

fn basic_auth_header(username: &str, password: &str) -> String {
    let raw = format!("{username}:{password}");
    format!("Basic {}", base64_encode(raw.as_bytes()))
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout(Duration::from_secs(60))
        .build()
}

pub fn test_webdav(cfg: &WebDavConfig) -> Result<()> {
    let base = cfg.url.trim();
    if !(base.starts_with("http://") || base.starts_with("https://")) {
        bail!("WebDAV 地址必须以 http:// 或 https:// 开头");
    }
    let mut req = agent().request("PROPFIND", base).set("Depth", "0");
    if !cfg.username.is_empty() {
        req = req.set("Authorization", &basic_auth_header(&cfg.username, &cfg.password));
    }
    match req.call() {
        Ok(_) => Ok(()),
        Err(ureq::Error::Status(code, _)) if (200..300).contains(&code) || code == 207 => Ok(()),
        Err(ureq::Error::Status(401, _)) => bail!("WebDAV 认证失败 (401)，请检查用户名和密码"),
        Err(ureq::Error::Status(code, _)) => bail!("WebDAV 连接失败 (HTTP {code})"),
        Err(err) => Err(anyhow!("WebDAV 连接失败: {err}")),
    }
}

pub fn upload_webdav(cfg: &WebDavConfig) -> Result<()> {
    let url = webdav_target_url(cfg)?;
    let bytes = pack_backup_dir(&paths::app_home())?;
    let mut req = agent()
        .put(&url)
        .set("Content-Type", "application/zip");
    if !cfg.username.is_empty() {
        req = req.set("Authorization", &basic_auth_header(&cfg.username, &cfg.password));
    }
    req.send_bytes(&bytes)
        .map_err(|e| anyhow!("WebDAV 上传失败: {e}"))?;
    Ok(())
}

pub fn download_webdav(cfg: &WebDavConfig) -> Result<()> {
    let url = webdav_target_url(cfg)?;
    let mut req = agent().get(&url);
    if !cfg.username.is_empty() {
        req = req.set("Authorization", &basic_auth_header(&cfg.username, &cfg.password));
    }
    let mut bytes = Vec::new();
    req.call()
        .map_err(|e| anyhow!("WebDAV 下载失败: {e}"))?
        .into_reader()
        .read_to_end(&mut bytes)
        .context("读取 WebDAV 备份失败")?;
    unpack_backup_dir(&bytes, &paths::app_home())
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_rfc4648() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64_encode(b"user:pass"), "dXNlcjpwYXNz");
    }

    #[test]
    fn backup_roundtrip() {
        let tmp = std::env::temp_dir().join(format!(
            "clash_verge_gp_test_{}",
            std::process::id()
        ));
        let src = tmp.join("src");
        let dst = tmp.join("dst");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(src.join("profiles")).unwrap();
        std::fs::write(src.join("settings.json"), r#"{"mixed_port":7897}"#).unwrap();
        std::fs::write(src.join("merge.yaml"), "prepend-rules: []\n").unwrap();
        std::fs::write(src.join("profiles").join("p1.yaml"), "proxies: []\n").unwrap();

        let bytes = pack_backup_dir(&src).unwrap();
        unpack_backup_dir(&bytes, &dst).unwrap();

        assert_eq!(
            std::fs::read_to_string(dst.join("settings.json")).unwrap(),
            r#"{"mixed_port":7897}"#
        );
        assert_eq!(
            std::fs::read_to_string(dst.join("profiles").join("p1.yaml")).unwrap(),
            "proxies: []\n"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
