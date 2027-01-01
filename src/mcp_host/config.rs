//! MCP 启动规格解析器：
//! - 优先读取根目录 `app-platform.toml` 的 `[mcp]` 声明节，其次回退兼容 `mcp_config.json` 与 `plugin.json`；
//! - 兼容纯 Rust 直启二进制（如 `./target/release/projects-mgr-mcp.exe`）与 Node/Python 启动脚本；
//! - 默认按 `McpDataDirMode::ShareNative` 对齐 Antigravity 宿主将 `${PLUGIN_DATA}` 展开为空串，
//!   让双宿应用回落各自原生数据目录，与独立窗口共享同一份序列化数据；
//! - 显式开启 `McpDataDirMode::IsolatedSandbox` 时才分配隔离目录 `%LOCALAPPDATA%\app-platform\mcp-data\<app_id>\`。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::detector::manifest::load_manifest;
use crate::model::McpDataDirMode;
use crate::storage::normalize_path_str;

/// 解析完成、可直接交给 `Command` 拉起的 MCP stdio 服务端启动规格。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedMcpServerSpec {
    pub app_id: String,
    pub server_name: String,
    pub plugin_root: PathBuf,
    pub plugin_data_dir: Option<PathBuf>,
    pub command: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub display_name: Option<String>,
    pub plugin_id: Option<String>,
    /// 当 `mcp_config.json` 指向 `target/release/*-mcp.exe` 尚未构建、自动回退至同仓 `target/debug/*-mcp.exe` 时为 `true`。
    #[serde(default)]
    pub used_debug_fallback: bool,
}

/// 解析目标插件目录下的 `app-platform.toml`（`[mcp]` 节优先）或 `mcp_config.json`，按策略生成数据目录与展开后的启动参数。
pub fn resolve_mcp_server_spec(
    app_id: &str,
    plugin_root: &Path,
    platform_data_dir: &Path,
    data_dir_mode: McpDataDirMode,
) -> Result<ResolvedMcpServerSpec> {
    let (server_name, raw_cmd, raw_args_owned, raw_env_owned, manifest_display_name, manifest_plugin_id) =
        if let Ok(Some((_, manifest))) = load_manifest(plugin_root)
            && let Some(mcp) = manifest.mcp
            && !mcp.command.trim().is_empty()
        {
            let name = mcp
                .server_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .or_else(|| {
                    plugin_root
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(ToString::to_string)
                })
                .unwrap_or_else(|| "mcp-server".to_string());
            (
                name,
                mcp.command.trim().to_string(),
                mcp.args,
                mcp.env,
                manifest.name.filter(|s| !s.trim().is_empty()),
                mcp.plugin_id,
            )
        } else {
            let config_path = plugin_root.join("mcp_config.json");
            if !config_path.is_file() {
                bail!(
                    "未找到 app-platform.toml [mcp] 配置或 mcp_config.json：{}",
                    plugin_root.display()
                );
            }
            let raw = fs::read_to_string(&config_path)
                .with_context(|| format!("读取 MCP 配置失败：{}", config_path.display()))?;
            let json: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}'))
                .with_context(|| format!("解析 MCP 配置 JSON 失败：{}", config_path.display()))?;
            let servers = json
                .get("mcpServers")
                .and_then(Value::as_object)
                .with_context(|| format!("mcp_config.json 缺少 mcpServers 字段：{}", config_path.display()))?;
            let (server_name, server_obj) = servers
                .iter()
                .next()
                .with_context(|| format!("mcpServers 为空：{}", config_path.display()))?;
            let raw_cmd = server_obj
                .get("command")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .with_context(|| format!("服务 {server_name} 缺少有效的 command 字段"))?
                .to_string();
            let raw_args_owned: Vec<String> = server_obj
                .get("args")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(ToString::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let mut raw_env_owned = BTreeMap::new();
            if let Some(env_obj) = server_obj.get("env").and_then(Value::as_object) {
                for (k, v) in env_obj {
                    if let Some(vs) = v.as_str() {
                        raw_env_owned.insert(k.clone(), vs.to_string());
                    }
                }
            }
            (server_name.clone(), raw_cmd, raw_args_owned, raw_env_owned, None, None)
        };

    let plugin_root_norm = PathBuf::from(normalize_path_str(plugin_root));
    let (plugin_data_dir, data_str) = match data_dir_mode {
        McpDataDirMode::ShareNative => (None, String::new()),
        McpDataDirMode::IsolatedSandbox => {
            let safe_folder = sanitize_folder_name(app_id);
            let dir = platform_data_dir.join("mcp-data").join(safe_folder);
            fs::create_dir_all(&dir)
                .with_context(|| format!("创建 MCP 隔离数据目录失败：{}", dir.display()))?;
            let str_val = normalize_path_str(&dir);
            (Some(dir), str_val)
        }
    };

    let root_str = normalize_path_str(&plugin_root_norm);

    let expanded_cmd = expand_placeholders(&raw_cmd, &root_str, &data_str);
    let (resolved_cmd, used_debug_fallback) =
        resolve_command_with_debug_fallback(resolve_command_path(&expanded_cmd, &plugin_root_norm));

    let mut args = Vec::with_capacity(raw_args_owned.len());
    let mut idx = 0;
    while idx < raw_args_owned.len() {
        let cur = raw_args_owned[idx].as_str();
        // 共享原生数据模式下，若配置采用两段式 ["--data-dir", "${PLUGIN_DATA}"]，成对省略避免把空串当成路径参数
        if data_str.is_empty()
            && is_data_dir_flag(cur)
            && let Some(next) = raw_args_owned.get(idx + 1)
            && is_plugin_data_placeholder(next)
        {
            idx += 2;
            continue;
        }
        args.push(expand_placeholders(cur, &root_str, &data_str));
        idx += 1;
    }

    let mut env = BTreeMap::new();
    for (k, v) in &raw_env_owned {
        env.insert(k.clone(), expand_placeholders(v, &root_str, &data_str));
    }
    env.insert("PLUGIN_ROOT".to_string(), root_str);
    if !data_str.is_empty() {
        env.insert("PLUGIN_DATA".to_string(), data_str);
    }

    let (plugin_json_id, plugin_json_name) = read_plugin_meta(&plugin_root_norm);
    let plugin_id = manifest_plugin_id.or(plugin_json_id);
    let display_name = manifest_display_name.or(plugin_json_name);

    Ok(ResolvedMcpServerSpec {
        app_id: app_id.to_string(),
        server_name,
        plugin_root: plugin_root_norm,
        plugin_data_dir,
        command: resolved_cmd,
        args,
        env,
        display_name,
        plugin_id,
        used_debug_fallback,
    })
}

fn is_data_dir_flag(arg: &str) -> bool {
    matches!(arg.trim(), "--data-dir" | "--data_dir" | "--state-dir")
}

fn is_plugin_data_placeholder(arg: &str) -> bool {
    matches!(arg.trim(), "${PLUGIN_DATA}" | "${pluginData}")
}

fn expand_placeholders(input: &str, plugin_root: &str, plugin_data: &str) -> String {
    input
        .replace("${PLUGIN_ROOT}", plugin_root)
        .replace("${PLUGIN_DATA}", plugin_data)
        .replace("${pluginRoot}", plugin_root)
        .replace("${pluginData}", plugin_data)
}

/// 将相对路径命令（如 `./target/release/projects-mgr-mcp.exe`）解析为基于 `plugin_root` 的绝对路径；
/// 若为 PATH 命令（如 `node`、`python`），原样保留供系统查找。
fn resolve_command_path(cmd: &str, plugin_root: &Path) -> String {
    let trimmed = cmd.trim();
    if trimmed.starts_with("./")
        || trimmed.starts_with(".\\")
        || trimmed.starts_with("../")
        || trimmed.starts_with("..\\")
        || trimmed.contains('/')
        || trimmed.contains('\\')
    {
        let p = Path::new(trimmed);
        if p.is_absolute() {
            return normalize_path_str(p);
        }
        let cleaned = trimmed.trim_start_matches("./").trim_start_matches(".\\");
        return normalize_path_str(plugin_root.join(cleaned));
    }
    trimmed.to_string()
}

/// 当 MCP 配置指向 `target/release/*.exe` 尚未构建、但同仓库已有 `target/debug/*.exe` 时自动回退使用 Debug 版 MCP 服务，
/// 使开发调试阶段无需等待耗时 Release 优化也可直接使用右侧直显（Release 存在时始终优先 Release）。
fn resolve_command_with_debug_fallback(resolved_cmd: String) -> (String, bool) {
    let p = Path::new(&resolved_cmd);
    if p.is_file() {
        return (resolved_cmd, false);
    }
    let lower = resolved_cmd.to_ascii_lowercase();
    if lower.ends_with(".exe")
        && let Some(pos) = lower.find(r"\target\release\")
    {
        let debug_candidate = format!(
            "{}\\target\\debug\\{}",
            &resolved_cmd[..pos],
            &resolved_cmd[pos + r"\target\release\".len()..]
        );
        if Path::new(&debug_candidate).is_file() {
            return (debug_candidate, true);
        }
    }
    (resolved_cmd, false)
}

fn read_plugin_meta(plugin_root: &Path) -> (Option<String>, Option<String>) {
    let path = plugin_root.join("plugin.json");
    let Ok(raw) = fs::read_to_string(path) else {
        return (None, None);
    };
    let Ok(val) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) else {
        return (None, None);
    };
    let id = val.get("id").and_then(Value::as_str).map(ToString::to_string);
    let name = val
        .get("name")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    (id, name)
}

fn sanitize_folder_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "default".to_string()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn resolves_relative_rust_binary_and_node_script_specs() {
        let data_tmp = TempDir::new().unwrap();
        let root_tmp = TempDir::new().unwrap();

        // 1. 默认 ShareNative：对齐 AGY 将 ${PLUGIN_DATA} 展开为空，不创建 mcp-data 隔离目录
        let rust_plugin = root_tmp.path().join("pm");
        fs::create_dir_all(&rust_plugin).unwrap();
        fs::write(
            rust_plugin.join("mcp_config.json"),
            r#"{"mcpServers":{"pm":{"command":"./target/release/pm-mcp.exe","args":["--mcp","--plugin-root=${PLUGIN_ROOT}","--data_dir=${PLUGIN_DATA}"]}}}"#,
        )
        .unwrap();
        fs::write(
            rust_plugin.join("plugin.json"),
            r#"{"id":"pm","name":"Projects Mgr"}"#,
        )
        .unwrap();

        let shared = resolve_mcp_server_spec(
            "app_pm",
            &rust_plugin,
            data_tmp.path(),
            McpDataDirMode::ShareNative,
        )
        .unwrap();
        assert!(shared.command.ends_with(r"target\release\pm-mcp.exe"));
        assert_eq!(shared.display_name.as_deref(), Some("Projects Mgr"));
        assert!(shared.args[1].contains(&normalize_path_str(&rust_plugin)));
        assert_eq!(shared.args[2], "--data_dir=");
        assert!(shared.plugin_data_dir.is_none());
        assert!(!shared.env.contains_key("PLUGIN_DATA"));
        assert!(!data_tmp.path().join("mcp-data").exists());

        // 2. 显式 IsolatedSandbox：创建独立 mcp-data/<app_id> 沙箱目录并展开参数与环境变量
        let isolated = resolve_mcp_server_spec(
            "app_pm",
            &rust_plugin,
            data_tmp.path(),
            McpDataDirMode::IsolatedSandbox,
        )
        .unwrap();
        assert!(isolated.args[2].contains("mcp-data"));
        assert!(isolated.plugin_data_dir.as_ref().is_some_and(|p| p.is_dir()));
        assert!(isolated.env.contains_key("PLUGIN_DATA"));

        // 3. Node 启动脚本与两段式 ["--data-dir", "${PLUGIN_DATA}"] 共享模式折叠
        let node_plugin = root_tmp.path().join("am");
        fs::create_dir_all(&node_plugin).unwrap();
        fs::write(
            node_plugin.join("mcp_config.json"),
            r#"{"mcpServers":{"agent-mgr":{"command":"node","args":["${PLUGIN_ROOT}/bin/launch-mcp.mjs","--data-dir","${PLUGIN_DATA}"]}}}"#,
        )
        .unwrap();
        let spec2 = resolve_mcp_server_spec(
            "app_am",
            &node_plugin,
            data_tmp.path(),
            McpDataDirMode::ShareNative,
        )
        .unwrap();
        assert_eq!(spec2.command, "node");
        assert_eq!(spec2.args.len(), 1);
        assert!(spec2.args[0].ends_with("launch-mcp.mjs"));

        // 4. 缺少 target/release/*-mcp.exe 但存在 target/debug/*-mcp.exe 时自动回退 Debug MCP；补全 Release 后优先 Release
        fs::create_dir_all(rust_plugin.join("target/debug")).unwrap();
        fs::write(rust_plugin.join("target/debug/pm-mcp.exe"), b"MZ").unwrap();
        let dbg_fallback = resolve_mcp_server_spec(
            "app_pm",
            &rust_plugin,
            data_tmp.path(),
            McpDataDirMode::ShareNative,
        )
        .unwrap();
        assert!(dbg_fallback.used_debug_fallback);
        assert!(dbg_fallback.command.ends_with(r"target\debug\pm-mcp.exe"));

        fs::create_dir_all(rust_plugin.join("target/release")).unwrap();
        fs::write(rust_plugin.join("target/release/pm-mcp.exe"), b"MZ").unwrap();
        let rel_preferred = resolve_mcp_server_spec(
            "app_pm",
            &rust_plugin,
            data_tmp.path(),
            McpDataDirMode::ShareNative,
        )
        .unwrap();
        assert!(!rel_preferred.used_debug_fallback);
        assert!(rel_preferred.command.ends_with(r"target\release\pm-mcp.exe"));
    }
}
