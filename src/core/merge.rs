//! Global YAML Merge (override) engine, compatible with Clash Verge's
//! `prepend-*` / `append-*` sequence directives and recursive mapping merge.

use anyhow::{Context, Result, bail};
use serde_yaml::{Mapping, Value};

use super::paths;

pub const DEFAULT_MERGE_TEMPLATE: &str = r#"# 全局 YAML 覆写配置（类似 Clash Verge Merge）
# 支持的特殊指令：
#   prepend-rules / append-rules
#   prepend-proxies / append-proxies
#   prepend-proxy-groups / append-proxy-groups
# 其他字段（如 dns、sniffer 等）将按层级深度合并到当前订阅配置中。

prepend-rules:
  # - DOMAIN-SUFFIX,example.com,DIRECT

append-rules:
  # - GEOIP,CN,DIRECT
"#;

pub fn load_merge_text() -> String {
    let path = paths::merge_file();
    std::fs::read_to_string(&path).unwrap_or_else(|_| DEFAULT_MERGE_TEMPLATE.to_string())
}

pub fn save_merge_text(text: &str) -> Result<()> {
    // Validate YAML syntax before saving.
    let parsed: Value = serde_yaml::from_str(text).context("覆写内容不是合法的 YAML")?;
    if !parsed.is_null() && !parsed.is_mapping() {
        bail!("覆写配置顶层必须是 YAML 映射（key: value）");
    }
    let path = paths::merge_file();
    std::fs::write(&path, text).with_context(|| format!("写入 {} 失败", path.display()))
}

/// Apply `merge_yaml` onto `base` in-place.
pub fn apply_merge(base: &mut Mapping, merge_yaml: &str) -> Result<()> {
    let parsed: Value = serde_yaml::from_str(merge_yaml).context("全局覆写 YAML 解析失败")?;
    if parsed.is_null() {
        return Ok(());
    }
    let Value::Mapping(mut patch) = parsed else {
        bail!("全局覆写顶层必须是 YAML 映射");
    };

    // Handle Clash Verge style prepend-/append- sequence directives first.
    for target in ["rules", "proxies", "proxy-groups"] {
        let prepend_key = format!("prepend-{target}");
        let append_key = format!("append-{target}");

        let prep = patch
            .remove(prepend_key.as_str())
            .and_then(|v| v.as_sequence().cloned());
        let app = patch
            .remove(append_key.as_str())
            .and_then(|v| v.as_sequence().cloned());

        if prep.is_some() || app.is_some() {
            let mut list = base
                .get(target)
                .and_then(|v| v.as_sequence())
                .cloned()
                .unwrap_or_default();
            if let Some(mut p) = prep {
                p.extend(list);
                list = p;
            }
            if let Some(a) = app {
                list.extend(a);
            }
            base.insert(Value::from(target), Value::Sequence(list));
        }
    }

    deep_merge_mapping(base, patch);
    Ok(())
}

fn deep_merge_mapping(base: &mut Mapping, patch: Mapping) {
    for (key, value) in patch {
        match (base.get_mut(&key), value) {
            (Some(Value::Mapping(base_map)), Value::Mapping(patch_map)) => {
                deep_merge_mapping(base_map, patch_map);
            }
            (_, val) => {
                base.insert(key, val);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_rules_and_dns() {
        let mut base = match serde_yaml::from_str::<Value>(
            r#"
dns:
  enable: true
  enhanced-mode: fake-ip
  nameserver:
    - 1.1.1.1
rules:
  - DOMAIN,mid.com,PROXY
"#,
        )
        .unwrap()
        {
            Value::Mapping(m) => m,
            _ => unreachable!(),
        };

        let patch = r#"
prepend-rules:
  - DOMAIN,first.com,DIRECT
append-rules:
  - MATCH,DIRECT
dns:
  ipv6: true
"#;
        apply_merge(&mut base, patch).unwrap();

        let rules = base.get("rules").unwrap().as_sequence().unwrap();
        assert_eq!(rules.len(), 3);
        assert_eq!(rules[0].as_str(), Some("DOMAIN,first.com,DIRECT"));
        assert_eq!(rules[1].as_str(), Some("DOMAIN,mid.com,PROXY"));
        assert_eq!(rules[2].as_str(), Some("MATCH,DIRECT"));

        let dns = base.get("dns").unwrap().as_mapping().unwrap();
        assert_eq!(dns.get("enable").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(dns.get("ipv6").and_then(|v| v.as_bool()), Some(true));
    }
}
