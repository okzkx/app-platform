//! `mcp_config.json` 与 `plugin.json` 解析器：
//! - 兼容纯 Rust 直启二进制（如 `./target/release/projects-mgr-mcp.exe`）与 Node 启动脚本（如 `node ${PLUGIN_ROOT}/bin/launch-mcp.mjs`）；
//! - 自动展开 `${PLUGIN_ROOT}` 与隔离的 `${PLUGIN_DATA}`（落于 `%LOCALAPPDATA%\app-platform\mcp-data\<app_id>\`，绝不污染原插件目录或既有 AGY 数据）；
//! - 正确解析相对路径命令与环境变量。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::storage::normalize_path_str;

/// 解析完成、可直接交给 `Command` 拉起的 MCP stdio 服务端启动规格。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedMcpServerSpec {
    pub app_id: String,
    pub server_name: String,
    pub plugin_root: PathBuf,
    pub plugin_data_dir: PathBuf,
    pub command: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub display_name: Option<String>,
    pub plugin_id: Option<String>,
}

/// 解析目标插件目录下的 `mcp_config.json` 与可选 `plugin.json`，生成隔离数据目录与展开后的启动参数。
pub fn resolve_mcp_server_spec(
    app_id: &str,
    plugin_root: &Path,
    platform_data_dir: &Path,
) -> Result<ResolvedMcpServerSpec> {
    let config_path = plugin_root.join("mcp_config.json");
    if !config_path.is_file() {
        bail!("未找到 MCP 配置文件：{}", config_path.display());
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
        .with_context(|| format!("服务 {server_name} 缺少有效的 command 字段"))?;

    let plugin_root_norm = PathBuf::from(normalize_path_str(plugin_root));
    let safe_folder = sanitize_folder_name(app_id);
    let plugin_data_dir = platform_data_dir.join("mcp-data").join(safe_folder);
    fs::create_dir_all(&plugin_data_dir)
        .with_context(|| format!("创建 MCP 隔离数据目录失败：{}", plugin_data_dir.display()))?;

    let root_str = normalize_path_str(&plugin_root_norm);
    let data_str = normalize_path_str(&plugin_data_dir);

    let expanded_cmd = expand_placeholders(raw_cmd, &root_str, &data_str);
    let resolved_cmd = resolve_command_path(&expanded_cmd, &plugin_root_norm);

    let args: Vec<String> = server_obj
        .get("args")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|a| expand_placeholders(a, &root_str, &data_str))
                .collect()
        })
        .unwrap_or_default();

    let mut env = BTreeMap::new();
    if let Some(env_obj) = server_obj.get("env").and_then(Value::as_object) {
        for (k, v) in env_obj {
            if let Some(vs) = v.as_str() {
                env.insert(k.clone(), expand_placeholders(vs, &root_str, &data_str));
            }
        }
    }
    env.insert("PLUGIN_ROOT".to_string(), root_str);
    env.insert("PLUGIN_DATA".to_string(), data_str);

    let (plugin_id, display_name) = read_plugin_meta(&plugin_root_norm);

    Ok(ResolvedMcpServerSpec {
        app_id: app_id.to_string(),
        server_name: server_name.clone(),
        plugin_root: plugin_root_norm,
        plugin_data_dir,
        command: resolved_cmd,
        args,
        env,
        display_name,
        plugin_id,
    })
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

        // 1. 直启相对路径 Rust 二进制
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

        let spec = resolve_mcp_server_spec("app_pm", &rust_plugin, data_tmp.path()).unwrap();
        assert!(spec.command.ends_with(r"target\release\pm-mcp.exe"));
        assert_eq!(spec.display_name.as_deref(), Some("Projects Mgr"));
        assert!(spec.args[1].contains(&normalize_path_str(&rust_plugin)));
        assert!(spec.args[2].contains("mcp-data"));
        assert!(spec.plugin_data_dir.is_dir());

        // 2. Node 启动脚本
        let node_plugin = root_tmp.path().join("am");
        fs::create_dir_all(&node_plugin).unwrap();
        fs::write(
            node_plugin.join("mcp_config.json"),
            r#"{"mcpServers":{"agent-mgr":{"command":"node","args":["${PLUGIN_ROOT}/bin/launch-mcp.mjs","--data_dir=${PLUGIN_DATA}"]}}}"#,
        )
        .unwrap();
        let spec2 = resolve_mcp_server_spec("app_am", &node_plugin, data_tmp.path()).unwrap();
        assert_eq!(spec2.command, "node");
        assert!(spec2.args[0].ends_with("launch-mcp.mjs"));
    }
}
