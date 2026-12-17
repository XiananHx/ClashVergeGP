//! Mihomo core process management: runtime config generation, start/stop and
//! downloading the core binary from GitHub releases.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use serde_yaml::{Mapping, Value};

use super::paths;
use super::profiles::Profile;
use super::settings::Settings;

/// Generate the runtime config from the selected profile + app settings.
pub fn generate_runtime_config(settings: &Settings, profile: Option<&Profile>) -> Result<PathBuf> {
    let mut map: Mapping = match profile {
        Some(profile) => {
            let text = std::fs::read_to_string(profile.path())
                .with_context(|| format!("读取配置文件失败: {}", profile.path().display()))?;
            match serde_yaml::from_str::<Value>(&text).context("配置文件 YAML 解析失败")? {
                Value::Mapping(map) => map,
                _ => bail!("配置文件不是 YAML 映射"),
            }
        }
        None => {
            let mut map = Mapping::new();
            map.insert("proxies".into(), Value::Sequence(vec![]));
            map.insert("proxy-groups".into(), Value::Sequence(vec![]));
            map.insert(
                "rules".into(),
                Value::Sequence(vec![Value::from("MATCH,DIRECT")]),
            );
            map
        }
    };

    // Apply global YAML Merge override if enabled.
    if settings.enable_merge {
        let merge_path = paths::merge_file();
        if let Ok(merge_text) = std::fs::read_to_string(&merge_path) {
            super::merge::apply_merge(&mut map, &merge_text)?;
        }
    }

    // Ports are owned by the app, remove the ones defined by the profile so
    // they never conflict with the configured mixed port.
    for key in ["port", "socks-port", "redir-port", "tproxy-port", "external-ui", "external-controller-tls"] {
        map.remove(key);
    }

    map.insert("mixed-port".into(), Value::from(settings.mixed_port as u64));
    map.insert(
        "external-controller".into(),
        Value::from(settings.controller_addr()),
    );
    map.insert("secret".into(), Value::from(settings.secret.clone()));
    map.insert("allow-lan".into(), Value::from(settings.allow_lan));
    map.insert("ipv6".into(), Value::from(settings.ipv6));
    map.insert("mode".into(), Value::from(settings.mode.as_str()));
    map.insert("log-level".into(), Value::from(settings.log_level.clone()));
    // Keep the selected proxy across restarts.
    let mut profile_cfg = Mapping::new();
    profile_cfg.insert("store-selected".into(), Value::from(true));
    profile_cfg.insert("store-fake-ip".into(), Value::from(true));
    map.insert("profile".into(), Value::Mapping(profile_cfg));

    // TUN virtual NIC configuration.
    if settings.tun_enable {
        let mut tun = Mapping::new();
        tun.insert("enable".into(), Value::from(true));
        // On Windows use a dedicated adapter name to avoid colliding with other Clash clients.
        // On macOS the kernel requires `utun[0-9]*`, so let Mihomo auto-assign the device name.
        #[cfg(windows)]
        tun.insert("device".into(), Value::from("ClashVergeGP"));
        tun.insert("stack".into(), Value::from(settings.tun_stack.clone()));
        tun.insert("mtu".into(), Value::from(settings.tun_mtu as u64));
        tun.insert("auto-route".into(), Value::from(true));
        tun.insert("auto-detect-interface".into(), Value::from(true));
        tun.insert("strict-route".into(), Value::from(settings.tun_strict_route));
        tun.insert("endpoint-independent-nat".into(), Value::from(true));
        tun.insert(
            "dns-hijack".into(),
            Value::Sequence(vec![Value::from("any:53"), Value::from("tcp://any:53")]),
        );
        map.insert("tun".into(), Value::Mapping(tun));

        // Mihomo TUN requires DNS enabled; inject a working Fake-IP DNS block if absent.
        let dns_enabled = map
            .get("dns")
            .and_then(|v| v.as_mapping())
            .and_then(|d| d.get("enable"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if !dns_enabled {
            let mut dns = map
                .get("dns")
                .and_then(|v| v.as_mapping())
                .cloned()
                .unwrap_or_default();
            dns.insert("enable".into(), Value::from(true));
            dns.entry("ipv6".into()).or_insert_with(|| Value::from(settings.ipv6));
            dns.entry("enhanced-mode".into())
                .or_insert_with(|| Value::from("fake-ip"));
            dns.entry("fake-ip-range".into())
                .or_insert_with(|| Value::from("198.18.0.1/16"));
            dns.entry("default-nameserver".into()).or_insert_with(|| {
                Value::Sequence(vec![Value::from("223.5.5.5"), Value::from("119.29.29.29")])
            });
            dns.entry("nameserver".into()).or_insert_with(|| {
                Value::Sequence(vec![
                    Value::from("https://doh.pub/dns-query"),
                    Value::from("https://dns.alidns.com/dns-query"),
                    Value::from("1.1.1.1"),
                ])
            });
            map.insert("dns".into(), Value::Mapping(dns));
        }
    } else if let Some(Value::Mapping(tun)) = map.get_mut("tun") {
        tun.insert("enable".into(), Value::from(false));
    }

    let text = serde_yaml::to_string(&Value::Mapping(map))?;
    let path = paths::runtime_config_file();
    std::fs::write(&path, text).context("写入运行配置失败")?;
    Ok(path)
}

#[cfg(windows)]
fn hide_console(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console(_: &mut Command) {}

/// Run `mihomo -v`.
pub fn core_version(binary: &Path) -> Result<String> {
    let mut cmd = Command::new(binary);
    cmd.arg("-v");
    hide_console(&mut cmd);
    let output = cmd.output().context("无法执行内核")?;
    let text = String::from_utf8_lossy(&output.stdout);
    // "Mihomo Meta v1.19.0 windows amd64 with go1.23 ..."
    let version = text
        .split_whitespace()
        .find(|s| s.starts_with('v') && s[1..].starts_with(|c: char| c.is_ascii_digit()))
        .map(str::to_string)
        .unwrap_or_else(|| text.lines().next().unwrap_or_default().to_string());
    Ok(version)
}

/// Validate a config with `mihomo -t`.
pub fn test_config(binary: &Path, config: &Path) -> Result<()> {
    let mut cmd = Command::new(binary);
    cmd.arg("-t")
        .arg("-d")
        .arg(paths::app_home())
        .arg("-f")
        .arg(config);
    hide_console(&mut cmd);
    let output = cmd.output().context("无法执行内核")?;
    if output.status.success() {
        return Ok(());
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let message = stdout
        .lines()
        .chain(stderr.lines())
        .filter(|l| l.contains("level=error") || l.contains("level=fatal") || l.contains("test failed"))
        .map(|l| {
            l.split("msg=")
                .nth(1)
                .map(|m| m.trim_matches('"').to_string())
                .unwrap_or_else(|| l.to_string())
        })
        .collect::<Vec<_>>()
        .join("\n");
    bail!(
        "配置校验失败: {}",
        if message.is_empty() { stderr.trim().to_string() } else { message }
    )
}

/// Check if `127.0.0.1:<port>` is free; if occupied (or equal to `avoid`), find the
/// nearest available port starting from `preferred + 1`.
pub fn find_available_port(preferred: u16, avoid: Option<u16>) -> u16 {
    let is_free = |p: u16| -> bool {
        if p == 0 || avoid == Some(p) {
            return false;
        }
        std::net::TcpListener::bind(("127.0.0.1", p)).is_ok()
    };

    if is_free(preferred) {
        return preferred;
    }
    for offset in 1..=200u16 {
        let candidate = preferred.saturating_add(offset);
        if candidate < 65535 && is_free(candidate) {
            return candidate;
        }
    }
    // Fallback: let the OS pick an ephemeral free port.
    std::net::TcpListener::bind(("127.0.0.1", 0))
        .and_then(|l| l.local_addr())
        .map(|a| a.port())
        .unwrap_or(preferred)
}

/// Owns the running mihomo child process. Cloneable handle; all operations are
/// blocking and must be called from a background task.
#[derive(Clone, Default)]
pub struct CoreProcess {
    child: Arc<Mutex<Option<Child>>>,
    active_api: Arc<Mutex<Option<(super::api::ClashApi, bool)>>>,
}

impl CoreProcess {
    #[allow(dead_code)]
    pub fn is_running(&self) -> bool {
        let mut guard = self.child.lock().unwrap();
        match guard.as_mut() {
            Some(child) => match child.try_wait() {
                Ok(None) => true,
                _ => {
                    *guard = None;
                    false
                }
            },
            None => false,
        }
    }

    /// Start (or restart) the core and wait until the controller is reachable.
    /// Returns any non-fatal startup warnings (e.g. TUN listening errors).
    pub fn start(&self, settings: &Settings, profile: Option<&Profile>) -> Result<Vec<String>> {
        let binary = settings.core_binary();
        if !binary.exists() {
            bail!("未找到内核: {}，请在设置页下载内核", binary.display());
        }
        self.stop();

        let config = generate_runtime_config(settings, profile)?;
        test_config(&binary, &config)?;

        let mut cmd = Command::new(&binary);
        cmd.current_dir(paths::app_home())
            .arg("-d")
            .arg(paths::app_home())
            .arg("-f")
            .arg(&config)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        hide_console(&mut cmd);
        let mut child = cmd
            .spawn()
            .with_context(|| format!("启动内核失败: {}", binary.display()))?;

        // Drain stdout in a background thread so the pipe never blocks, and
        // collect startup error/warning lines (such as TUN interface errors).
        let startup_errors: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        if let Some(stdout) = child.stdout.take() {
            let errs = startup_errors.clone();
            std::thread::spawn(move || {
                use std::io::{BufRead, BufReader};
                let reader = BufReader::new(stdout);
                for line in reader.lines().map_while(Result::ok) {
                    if line.contains("level=error") || line.contains("Start TUN listening error") {
                        let msg = line
                            .split("msg=")
                            .nth(1)
                            .map(|m| m.trim_matches('"').to_string())
                            .unwrap_or(line);
                        if let Ok(mut guard) = errs.lock() {
                            if guard.len() < 10 {
                                guard.push(msg);
                            }
                        }
                    }
                }
            });
        }

        // Wait for the controller to come up.
        let api = super::api::ClashApi::new(settings);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Ok(Some(status)) = child.try_wait() {
                let mut err = String::new();
                if let Some(mut stderr) = child.stderr.take() {
                    let _ = stderr.read_to_string(&mut err);
                }
                bail!("内核已退出 ({status}): {}", err.trim());
            }
            if api.version().is_ok() {
                break;
            }
            if Instant::now() > deadline {
                let _ = child.kill();
                bail!("等待内核启动超时，请检查端口 {} 是否被占用", settings.controller_port);
            }
            std::thread::sleep(Duration::from_millis(150));
        }

        // Give TUN interface initialization a brief moment to emit any error.
        if settings.tun_enable {
            std::thread::sleep(Duration::from_millis(350));
        }
        // stderr is no longer needed; drop it so the pipe never fills up.
        drop(child.stderr.take());
        *self.child.lock().unwrap() = Some(child);
        *self.active_api.lock().unwrap() = Some((api, settings.tun_enable));

        let warnings = startup_errors.lock().unwrap().clone();
        Ok(warnings)
    }

    pub fn set_tun_active(&self, active: bool) {
        if let Some((_, ref mut tun)) = *self.active_api.lock().unwrap() {
            *tun = active;
        }
    }

    pub fn stop(&self) {
        // Gracefully tear down TUN via REST API BEFORE killing the child process;
        // otherwise TerminateProcess leaves orphaned Wintun routes and breaks internet.
        if let Some((api, tun_active)) = self.active_api.lock().unwrap().take() {
            if tun_active {
                let _ = api.set_tun_enabled(false);
                std::thread::sleep(Duration::from_millis(400));
            }
        }
        if let Some(mut child) = self.child.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

// ---------------------------------------------------------------------------
// Core download
// ---------------------------------------------------------------------------

const MIHOMO_REPO: &str = "https://github.com/MetaCubeX/mihomo/releases";

fn release_asset_name(version: &str) -> Result<String> {
    let os = match std::env::consts::OS {
        "windows" => "windows",
        "macos" => "darwin",
        "linux" => "linux",
        other => bail!("不支持的系统: {other}"),
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        "x86" => "386",
        other => bail!("不支持的架构: {other}"),
    };
    // The plain amd64 builds require x86-64-v3, the "compatible" ones run anywhere.
    let flavor = if arch == "amd64" { "-compatible" } else { "" };
    let ext = if os == "windows" { "zip" } else { "gz" };
    Ok(format!("mihomo-{os}-{arch}{flavor}-{version}.{ext}"))
}

fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout(Duration::from_secs(300))
        .build()
}

fn with_mirror(mirror: &str, url: &str) -> String {
    let mirror = mirror.trim();
    if mirror.is_empty() {
        url.to_string()
    } else {
        format!("{}/{}", mirror.trim_end_matches('/'), url)
    }
}

/// Blocking: fetch the latest mihomo version string, e.g. `v1.19.0`.
pub fn latest_core_version(mirror: &str) -> Result<String> {
    let url = with_mirror(mirror, &format!("{MIHOMO_REPO}/latest/download/version.txt"));
    let text = http_agent()
        .get(&url)
        .call()
        .map_err(|e| anyhow!("获取最新版本失败: {e}"))?
        .into_string()?;
    let version = text.trim().to_string();
    if !version.starts_with('v') {
        bail!("无法识别的版本号: {version}");
    }
    Ok(version)
}

/// Blocking: download the latest core into `target`. Returns the version.
pub fn download_core(mirror: &str, target: &Path) -> Result<String> {
    let version = latest_core_version(mirror)?;
    let asset = release_asset_name(&version)?;
    let url = with_mirror(mirror, &format!("{MIHOMO_REPO}/download/{version}/{asset}"));
    log::info!("downloading core from {url}");

    let mut bytes = Vec::new();
    http_agent()
        .get(&url)
        .call()
        .map_err(|e| anyhow!("下载内核失败: {e}"))?
        .into_reader()
        .read_to_end(&mut bytes)
        .context("下载内核失败")?;

    let binary = if asset.ends_with(".zip") {
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).context("解压失败")?;
        let index = (0..archive.len())
            .find(|&i| {
                archive
                    .by_index(i)
                    .map(|f| f.name().ends_with(".exe"))
                    .unwrap_or(false)
            })
            .ok_or_else(|| anyhow!("压缩包中没有找到可执行文件"))?;
        let mut file = archive.by_index(index)?;
        let mut out = Vec::new();
        file.read_to_end(&mut out)?;
        out
    } else {
        let mut decoder = flate2::read::GzDecoder::new(bytes.as_slice());
        let mut out = Vec::new();
        decoder.read_to_end(&mut out).context("解压失败")?;
        out
    };

    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // Write to a temp file first so a running core is not corrupted.
    let tmp = target.with_extension("download");
    std::fs::write(&tmp, &binary)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
    }
    if target.exists() {
        std::fs::remove_file(target).context("替换内核失败，请先停止内核")?;
    }
    std::fs::rename(&tmp, target)?;
    Ok(version)
}

const META_RULES_DAT: &str = "https://github.com/MetaCubeX/meta-rules-dat/releases/latest/download";

/// Download GeoIP / GeoSite / Country.mmdb / geoip.metadb directly into app_home when core is stopped.
pub fn download_geo_databases(mirror: &str) -> Result<()> {
    let dir = paths::app_home();
    std::fs::create_dir_all(&dir)?;
    for file in ["geoip.metadb", "geoip.dat", "geosite.dat", "country.mmdb"] {
        let url = with_mirror(mirror, &format!("{META_RULES_DAT}/{file}"));
        let mut bytes = Vec::new();
        http_agent()
            .get(&url)
            .call()
            .map_err(|e| anyhow!("下载 {file} 失败: {e}"))?
            .into_reader()
            .read_to_end(&mut bytes)
            .with_context(|| format!("读取 {file} 失败"))?;
        let target = dir.join(file);
        let tmp = dir.join(format!("{file}.download"));
        std::fs::write(&tmp, &bytes)?;
        let _ = std::fs::rename(&tmp, &target);
    }
    Ok(())
}

/// Check whether the current process has elevated (Administrator / root) privileges
/// required by Mihomo TUN mode.
pub fn is_elevated() -> bool {
    #[cfg(windows)]
    {
        // `net session` succeeds only when running with Administrator privileges.
        let mut cmd = Command::new("net");
        cmd.arg("session")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        hide_console(&mut cmd);
        cmd.status().map(|s| s.success()).unwrap_or(false)
    }
    #[cfg(unix)]
    {
        Command::new("id")
            .arg("-u")
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim() == "0")
            .unwrap_or(false)
    }
}

/// Check whether the current environment can create a TUN interface for `binary`.
/// - Windows: requires running as Administrator.
/// - macOS: either running as root, or `mihomo` binary has `root` owner + setuid bit (`+s`).
/// - Linux: either running as root, or `mihomo` binary has `cap_net_admin`.
pub fn can_use_tun(binary: &Path) -> bool {
    if is_elevated() {
        return true;
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::MetadataExt;
        if let Ok(meta) = std::fs::metadata(binary) {
            return meta.uid() == 0 && (meta.mode() & 0o4000) != 0;
        }
        false
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("getcap")
            .arg(binary)
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.contains("cap_net_admin"))
            .unwrap_or(false)
    }
    #[cfg(windows)]
    {
        let _ = binary;
        false
    }
}

/// Grant TUN privileges to the core binary on macOS (via native AppleScript admin prompt,
/// setting `chown root:admin` + `chmod +sx`) or Linux (via `pkexec setcap`).
/// On macOS, copies a bundled core into `app_home/core/mihomo` first so the `.app` bundle
/// remains untouched.
#[cfg(target_os = "macos")]
pub fn grant_tun_privilege(binary: &Path) -> Result<()> {
    let target = paths::default_core_binary();
    if binary != target {
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(binary, &target).context("复制内核到用户目录失败")?;
    }
    let path_str = target.display().to_string().replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!(
        "do shell script \"chown root:admin \\\"{path_str}\\\" && chmod +sx \\\"{path_str}\\\"\" with administrator privileges"
    );
    let output = Command::new("osascript")
        .arg("-e")
        .arg(&script)
        .output()
        .context("调用 macOS 管理员授权失败")?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        bail!("未获得管理员授权: {}", err.trim());
    }
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn grant_tun_privilege(binary: &Path) -> Result<()> {
    let target = paths::default_core_binary();
    if binary != target {
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(binary, &target).context("复制内核到用户目录失败")?;
    }
    let output = Command::new("pkexec")
        .args(["setcap", "cap_net_admin,cap_net_bind_service=+ep"])
        .arg(&target)
        .output()
        .context("调用 pkexec 授权失败")?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        bail!("未获得授权: {}", err.trim());
    }
    Ok(())
}

#[cfg(windows)]
#[allow(dead_code)]
pub fn grant_tun_privilege(_binary: &Path) -> Result<()> {
    relaunch_as_admin()
}

/// Relaunch the current executable with elevated (Administrator) privileges.
#[cfg(windows)]
pub fn relaunch_as_admin() -> Result<()> {
    let exe = std::env::current_exe().context("无法获取当前程序路径")?;
    let escaped = exe.display().to_string().replace('\'', "''");
    let workdir = exe
        .parent()
        .map(|p| p.display().to_string().replace('\'', "''"))
        .unwrap_or_default();
    let mut cmd = Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-WindowStyle",
        "Hidden",
        "-Command",
        &format!(
            "Start-Process -FilePath '{escaped}' -WorkingDirectory '{workdir}' -Verb RunAs"
        ),
    ]);
    hide_console(&mut cmd);
    let status = cmd.status().context("请求管理员权限失败")?;
    if !status.success() {
        bail!("已取消管理员权限请求");
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn relaunch_as_admin() -> Result<()> {
    bail!("请使用 sudo 或管理员权限启动应用以启用 TUN 模式")
}

/// Summary of local Geo database files in app_home.
pub fn geo_files_status() -> String {
    let dir = paths::app_home();
    let mut parts = Vec::new();
    for file in [
        "geoip.metadb",
        "geoip.dat",
        "geosite.dat",
        "country.mmdb",
        "GeoLite2-ASN.mmdb",
    ] {
        if let Ok(meta) = std::fs::metadata(dir.join(file)) {
            parts.push(format!("{file} ({})", super::format_bytes(meta.len())));
        }
    }
    if parts.is_empty() {
        "尚未下载 Geo 数据库".into()
    } else {
        parts.join("  ·  ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_name() {
        let name = release_asset_name("v1.19.0").unwrap();
        assert!(name.starts_with("mihomo-"));
        assert!(name.contains("v1.19.0"));
    }

    #[test]
    fn mirror() {
        assert_eq!(with_mirror("", "https://a/b"), "https://a/b");
        assert_eq!(with_mirror("https://m/", "https://a/b"), "https://m/https://a/b");
    }

    #[test]
    fn port_fallback() {
        let occupied = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let busy_port = occupied.local_addr().unwrap().port();
        let picked = find_available_port(busy_port, None);
        assert_ne!(picked, busy_port);
        assert!(std::net::TcpListener::bind(("127.0.0.1", picked)).is_ok());
    }
}
