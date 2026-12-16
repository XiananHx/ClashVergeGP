//! Profile (subscription) management.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};

use super::paths;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProfileKind {
    Remote,
    Local,
}

/// Traffic usage reported by the `subscription-userinfo` header.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SubscriptionInfo {
    pub upload: u64,
    pub download: u64,
    pub total: u64,
    /// Unix timestamp (seconds), 0 = never.
    pub expire: i64,
}

impl SubscriptionInfo {
    pub fn used(&self) -> u64 {
        self.upload + self.download
    }

    fn parse(header: &str) -> Self {
        let mut info = Self::default();
        for part in header.split(';') {
            let mut kv = part.splitn(2, '=');
            let key = kv.next().unwrap_or_default().trim().to_ascii_lowercase();
            let value = kv.next().unwrap_or_default().trim();
            // Some providers send floats such as `1.2e10`.
            let num = value
                .parse::<u64>()
                .ok()
                .or_else(|| value.parse::<f64>().ok().map(|v| v as u64))
                .unwrap_or_default();
            match key.as_str() {
                "upload" => info.upload = num,
                "download" => info.download = num,
                "total" => info.total = num,
                "expire" => info.expire = num as i64,
                _ => {}
            }
        }
        info
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub kind: ProfileKind,
    /// Subscription URL for remote profiles.
    #[serde(default)]
    pub url: Option<String>,
    /// File name inside the profiles dir.
    pub file: String,
    /// Unix timestamp (seconds) of the last update.
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub info: Option<SubscriptionInfo>,
}

impl Profile {
    pub fn path(&self) -> PathBuf {
        paths::profiles_dir().join(&self.file)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Profiles {
    #[serde(default)]
    pub items: Vec<Profile>,
}

impl Profiles {
    pub fn load() -> Self {
        std::fs::read_to_string(paths::profiles_index_file())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        let text = serde_json::to_string_pretty(self)?;
        std::fs::write(paths::profiles_index_file(), text).context("failed to write profiles index")
    }

    pub fn get(&self, id: &str) -> Option<&Profile> {
        self.items.iter().find(|p| p.id == id)
    }

    /// Insert or replace a profile with the same id.
    pub fn upsert(&mut self, profile: Profile) {
        if let Some(existing) = self.items.iter_mut().find(|p| p.id == profile.id) {
            *existing = profile;
        } else {
            self.items.push(profile);
        }
    }

    pub fn remove(&mut self, id: &str) -> Option<Profile> {
        let index = self.items.iter().position(|p| p.id == id)?;
        let profile = self.items.remove(index);
        let _ = std::fs::remove_file(profile.path());
        Some(profile)
    }
}

pub fn now_ts() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}

fn new_id(prefix: char) -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or_default();
    format!("{prefix}{millis:x}")
}

/// Ensure that `text` is a usable Clash configuration.
pub fn validate_profile_text(text: &str) -> Result<()> {
    let value: serde_yaml::Value =
        serde_yaml::from_str(text).context("配置不是合法的 YAML")?;
    let map = value
        .as_mapping()
        .ok_or_else(|| anyhow!("配置内容不是 YAML 映射（可能不是 Clash 订阅格式）"))?;
    let has = |key: &str| map.contains_key(serde_yaml::Value::from(key));
    if !(has("proxies") || has("proxy-providers") || has("proxy-groups") || has("rules")) {
        bail!("配置中缺少 proxies / proxy-providers 字段，可能不是 Clash 订阅格式");
    }
    Ok(())
}

fn filename_from_disposition(header: &str) -> Option<String> {
    // filename*=UTF-8''%E6%9C%BA%E5%9C%BA  or  filename="xxx"
    for part in header.split(';') {
        let part = part.trim();
        if let Some(rest) = part.strip_prefix("filename*=") {
            let encoded = rest.rsplit("''").next().unwrap_or(rest);
            if let Ok(decoded) = urlencoding::decode(encoded) {
                return Some(decoded.trim_matches('"').to_string());
            }
        }
    }
    for part in header.split(';') {
        if let Some(rest) = part.trim().strip_prefix("filename=") {
            return Some(rest.trim_matches('"').to_string());
        }
    }
    None
}

struct Downloaded {
    text: String,
    name: Option<String>,
    info: Option<SubscriptionInfo>,
}

fn call_subscription(url: &str, proxy: Option<&str>) -> Result<Downloaded> {
    let mut builder = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(15))
        .timeout(std::time::Duration::from_secs(60));
    if let Some(proxy_url) = proxy {
        if let Ok(p) = ureq::Proxy::new(proxy_url) {
            builder = builder.proxy(p);
        }
    }
    let agent = builder.build();
    let response = agent
        .get(url)
        // Most providers serve Clash YAML for clash-like user agents.
        .set("User-Agent", "clash-verge/v2.2.0 mihomo")
        .call()
        .map_err(|err| anyhow!("下载订阅失败: {err}"))?;

    let info = response
        .header("subscription-userinfo")
        .map(SubscriptionInfo::parse);
    let name = response
        .header("content-disposition")
        .and_then(filename_from_disposition)
        .map(|n| n.trim_end_matches(".yaml").trim_end_matches(".yml").to_string())
        .filter(|n| !n.is_empty());
    let text = response.into_string().context("读取订阅内容失败")?;
    Ok(Downloaded { text, name, info })
}

/// Download a subscription URL: tries direct first, then automatically falls back
/// to the running local proxy (or active system proxy) if direct connection is blocked.
fn download_subscription(url: &str, local_proxy_port: Option<u16>) -> Result<Downloaded> {
    match call_subscription(url, None) {
        Ok(res) => Ok(res),
        Err(direct_err) => {
            // Fallback 1: our own running Mihomo mixed-port
            if let Some(port) = local_proxy_port {
                let proxy = format!("http://127.0.0.1:{port}");
                if let Ok(res) = call_subscription(url, Some(&proxy)) {
                    return Ok(res);
                }
            }
            // Fallback 2: current OS system proxy (if enabled)
            if let Ok(sp) = sysproxy::Sysproxy::get_system_proxy() {
                if sp.enable && !sp.host.is_empty() && sp.port > 0 {
                    let proxy = format!("http://{}:{}", sp.host, sp.port);
                    if let Ok(res) = call_subscription(url, Some(&proxy)) {
                        return Ok(res);
                    }
                }
            }
            Err(direct_err)
        }
    }
}

fn host_of(url: &str) -> String {
    url.split("://")
        .nth(1)
        .unwrap_or(url)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("subscription")
        .to_string()
}

/// Blocking: download a remote subscription and create a profile.
pub fn import_remote(
    url: &str,
    name: Option<String>,
    local_proxy_port: Option<u16>,
) -> Result<Profile> {
    let url = url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        bail!("订阅链接必须以 http:// 或 https:// 开头");
    }
    let downloaded = download_subscription(url, local_proxy_port)?;
    validate_profile_text(&downloaded.text)?;

    let id = new_id('R');
    let file = format!("{id}.yaml");
    std::fs::write(paths::profiles_dir().join(&file), &downloaded.text)
        .context("保存订阅文件失败")?;

    Ok(Profile {
        id,
        name: name
            .filter(|n| !n.trim().is_empty())
            .or(downloaded.name)
            .unwrap_or_else(|| host_of(url)),
        kind: ProfileKind::Remote,
        url: Some(url.to_string()),
        file,
        updated_at: now_ts(),
        info: downloaded.info,
    })
}

/// Blocking: re-download a remote profile. Returns the updated profile.
pub fn update_remote(profile: &Profile, local_proxy_port: Option<u16>) -> Result<Profile> {
    let url = profile
        .url
        .as_deref()
        .ok_or_else(|| anyhow!("本地配置无法更新"))?;
    let downloaded = download_subscription(url, local_proxy_port)?;
    validate_profile_text(&downloaded.text)?;
    std::fs::write(profile.path(), &downloaded.text).context("保存订阅文件失败")?;
    let mut updated = profile.clone();
    updated.updated_at = now_ts();
    if downloaded.info.is_some() {
        updated.info = downloaded.info;
    }
    Ok(updated)
}

/// Blocking: copy a local YAML file into the profiles dir.
pub fn import_local(path: &Path) -> Result<Profile> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("读取文件失败: {}", path.display()))?;
    validate_profile_text(&text)?;
    let id = new_id('L');
    let file = format!("{id}.yaml");
    std::fs::write(paths::profiles_dir().join(&file), &text).context("保存配置文件失败")?;
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "本地配置".into());
    Ok(Profile {
        id,
        name,
        kind: ProfileKind::Local,
        url: None,
        file,
        updated_at: now_ts(),
        info: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_userinfo() {
        let info = SubscriptionInfo::parse("upload=100; download=200; total=1000; expire=1700000000");
        assert_eq!(info.used(), 300);
        assert_eq!(info.total, 1000);
        assert_eq!(info.expire, 1_700_000_000);
    }

    #[test]
    fn parse_disposition() {
        assert_eq!(
            filename_from_disposition("attachment; filename*=UTF-8''%E6%B5%8B%E8%AF%95.yaml").as_deref(),
            Some("测试.yaml")
        );
        assert_eq!(
            filename_from_disposition("attachment; filename=\"abc.yaml\"").as_deref(),
            Some("abc.yaml")
        );
    }

    #[test]
    fn validate() {
        assert!(validate_profile_text("proxies: []\nrules: []").is_ok());
        assert!(validate_profile_text("foo: bar").is_err());
        assert!(validate_profile_text("dm1lc3M6Ly8=").is_err());
    }
}
