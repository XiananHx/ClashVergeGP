//! Blocking client for the Clash / Mihomo RESTful API.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::time::Duration;

use anyhow::{Result, anyhow};
use serde::Deserialize;
use serde_json::json;

use super::settings::Settings;

#[derive(Clone)]
pub struct ClashApi {
    base: String,
    secret: String,
    agent: ureq::Agent,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct VersionInfo {
    pub version: String,
    #[serde(default)]
    pub meta: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct DelayHistory {
    #[serde(default)]
    pub delay: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProxyInfo {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    /// Selected member, for groups.
    #[serde(default)]
    pub now: Option<String>,
    /// Members, for groups.
    #[serde(default)]
    pub all: Option<Vec<String>>,
    #[serde(default)]
    pub history: Vec<DelayHistory>,
    #[serde(default)]
    #[allow(dead_code)]
    pub udp: bool,
    #[serde(default)]
    pub hidden: bool,
}

impl ProxyInfo {
    pub fn is_group(&self) -> bool {
        self.all.is_some()
    }

    pub fn last_delay(&self) -> Option<u32> {
        self.history.last().map(|h| h.delay)
    }
}

#[derive(Debug, Deserialize)]
struct ProxiesResponse {
    proxies: HashMap<String, ProxyInfo>,
}

#[derive(Debug, Clone, Copy, Deserialize, Default)]
pub struct Traffic {
    pub up: u64,
    pub down: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LogLine {
    #[serde(rename = "type")]
    pub level: String,
    pub payload: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct ConnectionMeta {
    #[serde(default)]
    pub network: String,
    #[serde(default, rename = "type")]
    pub kind: String,
    #[serde(default, rename = "sourceIP")]
    pub source_ip: String,
    #[serde(default)]
    pub source_port: String,
    #[serde(default, rename = "destinationIP")]
    pub destination_ip: String,
    #[serde(default)]
    pub destination_port: String,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub process: String,
}

impl ConnectionMeta {
    pub fn target(&self) -> String {
        let host = if self.host.is_empty() { &self.destination_ip } else { &self.host };
        format!("{host}:{}", self.destination_port)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct Connection {
    pub id: String,
    #[serde(default)]
    pub metadata: ConnectionMeta,
    #[serde(default)]
    pub upload: u64,
    #[serde(default)]
    pub download: u64,
    #[serde(default)]
    pub start: String,
    #[serde(default)]
    pub chains: Vec<String>,
    #[serde(default)]
    pub rule: String,
    #[serde(default)]
    pub rule_payload: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct ConnectionsSnapshot {
    #[serde(default)]
    pub download_total: u64,
    #[serde(default)]
    pub upload_total: u64,
    #[serde(default)]
    pub connections: Option<Vec<Connection>>,
    #[serde(default)]
    pub memory: u64,
}

fn enc(s: &str) -> String {
    urlencoding::encode(s).into_owned()
}

impl ClashApi {
    pub fn new(settings: &Settings) -> Self {
        Self {
            base: format!("http://{}", settings.controller_addr()),
            secret: settings.secret.clone(),
            agent: ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(3))
                .timeout(Duration::from_secs(15))
                .build(),
        }
    }

    fn request(&self, method: &str, path: &str) -> ureq::Request {
        let req = self.agent.request(method, &format!("{}{}", self.base, path));
        if self.secret.is_empty() {
            req
        } else {
            req.set("Authorization", &format!("Bearer {}", self.secret))
        }
    }

    fn map_err(err: ureq::Error) -> anyhow::Error {
        match err {
            ureq::Error::Status(code, resp) => {
                let body = resp.into_string().unwrap_or_default();
                let message = serde_json::from_str::<serde_json::Value>(&body)
                    .ok()
                    .and_then(|v| v.get("message").and_then(|m| m.as_str()).map(String::from))
                    .unwrap_or(body);
                anyhow!("HTTP {code}: {message}")
            }
            other => anyhow!("{other}"),
        }
    }

    pub fn version(&self) -> Result<VersionInfo> {
        let resp = self
            .request("GET", "/version")
            .timeout(Duration::from_secs(1))
            .call()
            .map_err(Self::map_err)?;
        Ok(resp.into_json()?)
    }

    pub fn set_mode(&self, mode: &str) -> Result<()> {
        self.request("PATCH", "/configs")
            .send_json(json!({ "mode": mode }))
            .map_err(Self::map_err)?;
        Ok(())
    }

    pub fn set_tun_enabled(&self, enable: bool) -> Result<()> {
        self.request("PATCH", "/configs")
            .timeout(Duration::from_secs(3))
            .send_json(json!({ "tun": { "enable": enable } }))
            .map_err(Self::map_err)?;
        Ok(())
    }

    pub fn proxies(&self) -> Result<HashMap<String, ProxyInfo>> {
        let resp = self.request("GET", "/proxies").call().map_err(Self::map_err)?;
        let data: ProxiesResponse = resp.into_json()?;
        Ok(data.proxies)
    }

    pub fn select_proxy(&self, group: &str, name: &str) -> Result<()> {
        self.request("PUT", &format!("/proxies/{}", enc(group)))
            .send_json(json!({ "name": name }))
            .map_err(Self::map_err)?;
        Ok(())
    }

    /// Test every member of a group. Returns name -> delay (ms). Nodes that
    /// timed out are missing from the map.
    #[allow(dead_code)]
    pub fn group_delay(&self, group: &str, url: &str, timeout_ms: u32) -> Result<HashMap<String, u32>> {
        let resp = self
            .request(
                "GET",
                &format!("/group/{}/delay?url={}&timeout={timeout_ms}", enc(group), enc(url)),
            )
            .timeout(Duration::from_millis(timeout_ms as u64 * 3 + 5000))
            .call()
            .map_err(Self::map_err)?;
        Ok(resp.into_json()?)
    }

    pub fn proxy_delay(&self, name: &str, url: &str, timeout_ms: u32) -> Result<u32> {
        #[derive(Deserialize)]
        struct Delay {
            delay: u32,
        }
        let resp = self
            .request(
                "GET",
                &format!("/proxies/{}/delay?url={}&timeout={timeout_ms}", enc(name), enc(url)),
            )
            .timeout(Duration::from_millis(timeout_ms as u64 + 3000))
            .call()
            .map_err(Self::map_err)?;
        Ok(resp.into_json::<Delay>()?.delay)
    }

    pub fn connections(&self) -> Result<ConnectionsSnapshot> {
        let resp = self.request("GET", "/connections").call().map_err(Self::map_err)?;
        Ok(resp.into_json()?)
    }

    pub fn close_connection(&self, id: &str) -> Result<()> {
        self.request("DELETE", &format!("/connections/{}", enc(id)))
            .call()
            .map_err(Self::map_err)?;
        Ok(())
    }

    pub fn close_all_connections(&self) -> Result<()> {
        self.request("DELETE", "/connections").call().map_err(Self::map_err)?;
        Ok(())
    }

    pub fn rules(&self) -> Result<Vec<RuleItem>> {
        let resp = self.request("GET", "/rules").call().map_err(Self::map_err)?;
        Ok(resp.into_json::<RulesResponse>()?.rules)
    }

    pub fn rule_providers(&self) -> Result<Vec<RuleProvider>> {
        let resp = self
            .request("GET", "/providers/rules")
            .call()
            .map_err(Self::map_err)?;
        let mut list: Vec<RuleProvider> = resp
            .into_json::<RuleProvidersResponse>()?
            .providers
            .into_iter()
            .map(|(k, mut v)| {
                if v.name.is_empty() {
                    v.name = k;
                }
                v
            })
            .collect();
        list.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(list)
    }

    pub fn update_rule_provider(&self, name: &str) -> Result<()> {
        self.request("PUT", &format!("/providers/rules/{}", enc(name)))
            .timeout(Duration::from_secs(60))
            .call()
            .map_err(Self::map_err)?;
        Ok(())
    }

    pub fn proxy_providers(&self) -> Result<Vec<ProxyProvider>> {
        let resp = self
            .request("GET", "/providers/proxies")
            .call()
            .map_err(Self::map_err)?;
        let mut list: Vec<ProxyProvider> = resp
            .into_json::<ProxyProvidersResponse>()?
            .providers
            .into_iter()
            .filter(|(k, _)| k != "default")
            .map(|(k, mut v)| {
                if v.name.is_empty() {
                    v.name = k;
                }
                v
            })
            .collect();
        list.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(list)
    }

    pub fn update_proxy_provider(&self, name: &str) -> Result<()> {
        self.request("PUT", &format!("/providers/proxies/{}", enc(name)))
            .timeout(Duration::from_secs(60))
            .call()
            .map_err(Self::map_err)?;
        Ok(())
    }

    /// Ask Mihomo to update GeoIP / GeoSite / MMDB / ASN databases.
    pub fn update_geo(&self) -> Result<()> {
        self.request("POST", "/configs/geo")
            .timeout(Duration::from_secs(120))
            .send_json(json!({}))
            .map_err(Self::map_err)?;
        Ok(())
    }

    /// Open a streaming endpoint (one JSON object per line) and call
    /// `on_line` for every parsed item until the stream ends or `on_line`
    /// returns `false`. Blocking.
    pub fn stream<T, F>(&self, path: &str, mut on_line: F) -> Result<()>
    where
        T: serde::de::DeserializeOwned,
        F: FnMut(T) -> bool,
    {
        // No read timeout: these endpoints stay open for the core's lifetime.
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(3))
            .build();
        let mut req = agent.get(&format!("{}{}", self.base, path));
        if !self.secret.is_empty() {
            req = req.set("Authorization", &format!("Bearer {}", self.secret));
        }
        let resp = req.call().map_err(Self::map_err)?;
        let reader = BufReader::new(resp.into_reader());
        for line in reader.lines() {
            let line = line?;
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            match serde_json::from_str::<T>(line) {
                Ok(item) => {
                    if !on_line(item) {
                        break;
                    }
                }
                Err(err) => log::debug!("skip stream line: {err}"),
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Default)]
pub struct Memory {
    #[serde(default)]
    pub inuse: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct RuleItem {
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub payload: String,
    #[serde(default)]
    pub proxy: String,
    #[serde(default)]
    pub size: i64,
}

#[derive(Debug, Deserialize)]
struct RulesResponse {
    #[serde(default)]
    rules: Vec<RuleItem>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct RuleProvider {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub behavior: String,
    #[serde(default)]
    pub rule_count: u64,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub vehicle_type: String,
}

#[derive(Debug, Deserialize)]
struct RuleProvidersResponse {
    #[serde(default)]
    providers: HashMap<String, RuleProvider>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct ProxyProvider {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub vehicle_type: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub proxies: Vec<ProxyInfo>,
}

#[derive(Debug, Deserialize)]
struct ProxyProvidersResponse {
    #[serde(default)]
    providers: HashMap<String, ProxyProvider>,
}
