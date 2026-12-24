//! Tauri 与 SEP-1865 MCP App 应用探测器：
//! 区分已接入 `mcp_config.json` 可右侧原生直显的 `TauriMcp` 与尚未接入 MCP 的 `TauriSource`。

use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::detector::source_exe::discover_source_exes;
use crate::model::{AppKind, BuildConfig, DetectedAppCandidate, McpMeta};
use crate::storage::normalize_path_str;

/// 探测是否包含有效 `mcp_config.json`（SEP-1865 MCP App 协议入口）。
pub fn detect_tauri_mcp(dir: &Path) -> Option<DetectedAppCandidate> {
    let mcp_path = dir.join("mcp_config.json");
    if !mcp_path.is_file() {
        return None;
    }

    let raw = fs::read_to_string(&mcp_path).ok()?;
    let json: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let servers = json.get("mcpServers")?.as_object()?;
    let (server_name, server_cfg) = servers.iter().next()?;
    let command = server_cfg.get("command")?.as_str()?.trim().to_string();
    if command.is_empty() {
        return None;
    }
    let args: Vec<String> = server_cfg
        .get("args")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(ToString::to_string))
                .collect()
        })
        .unwrap_or_default();

    let (plugin_id, plugin_name) = read_plugin_json_meta(dir);
    let tauri_name = read_tauri_product_name(dir);
    let dir_name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(server_name)
        .to_string();
    let suggested_name = plugin_name
        .or(tauri_name)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(dir_name);

    let root_norm = normalize_path_str(dir);
    let all_exes = discover_source_exes(dir);
    // 排除 *-mcp.exe，挑出桌面独立启动 .exe（供顶沿「另开原生独立窗」按钮使用）
    let standalone_exe = all_exes
        .iter()
        .find(|p| {
            let lower = p.to_ascii_lowercase();
            !lower.ends_with("-mcp.exe") && !lower.contains("mcp.exe")
        })
        .cloned();

    let has_tauri = has_tauri_conf(dir);
    let reason = if has_tauri {
        format!("检测到 Tauri + SEP-1865 MCP 配置（服务：{server_name}），支持右侧零损直显")
    } else {
        format!("检测到本地 SEP-1865 MCP 插件（服务：{server_name}），支持右侧零损直显")
    };

    Some(DetectedAppCandidate {
        suggested_name,
        kind: AppKind::TauriMcp,
        root_path: root_norm.clone(),
        entry_path: root_norm.clone(),
        candidate_exes: all_exes,
        build_config: infer_tauri_build_config(dir),
        mcp: Some(McpMeta {
            config_path: normalize_path_str(&mcp_path),
            server_name: server_name.clone(),
            plugin_root: root_norm,
            plugin_id,
            command,
            args,
            ui_resource_uri: None,
            standalone_exe,
        }),
        pe_meta: Default::default(),
        reason,
        already_added: false,
    })
}

/// 探测尚未接入 `mcp_config.json` 的自有源码 Tauri 工程。
pub fn detect_tauri_source(dir: &Path) -> Option<DetectedAppCandidate> {
    if !has_tauri_conf(dir) {
        return None;
    }

    let root_norm = normalize_path_str(dir);
    let suggested_name = read_tauri_product_name(dir)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| dir.file_name().and_then(|n| n.to_str()).map(ToString::to_string))
        .unwrap_or_else(|| "Tauri App".to_string());

    let candidate_exes = discover_source_exes(dir);
    let entry_path = candidate_exes
        .first()
        .cloned()
        .unwrap_or_else(|| root_norm.clone());

    let reason = if candidate_exes.is_empty() {
        "检测到 Tauri 源码工程（未接 MCP，暂未找到已编译 .exe；可独立构建或按指南接入右侧内嵌）".to_string()
    } else {
        "检测到 Tauri 源码工程（未接 MCP，默认独立窗口运行 + 进程监控，按指南接入后可右侧直显）".to_string()
    };

    Some(DetectedAppCandidate {
        suggested_name,
        kind: AppKind::TauriSource,
        root_path: root_norm,
        entry_path,
        candidate_exes,
        build_config: infer_tauri_build_config(dir),
        mcp: None,
        pe_meta: Default::default(),
        reason,
        already_added: false,
    })
}

fn has_tauri_conf(dir: &Path) -> bool {
    dir.join("src-tauri/tauri.conf.json").is_file() || dir.join("tauri.conf.json").is_file()
}

fn read_plugin_json_meta(dir: &Path) -> (Option<String>, Option<String>) {
    let path = dir.join("plugin.json");
    let Ok(raw) = fs::read_to_string(&path) else {
        return (None, None);
    };
    let Ok(json) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) else {
        return (None, None);
    };
    let id = json.get("id").and_then(Value::as_str).map(ToString::to_string);
    let name = json
        .get("name")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    (id, name)
}

fn read_tauri_product_name(dir: &Path) -> Option<String> {
    let candidates = [dir.join("src-tauri/tauri.conf.json"), dir.join("tauri.conf.json")];
    for path in candidates {
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(json) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) else {
            continue;
        };
        if let Some(name) = json.get("productName").and_then(Value::as_str)
            && !name.trim().is_empty()
        {
            return Some(name.trim().to_string());
        }
        if let Some(name) = json
            .get("package")
            .and_then(|p| p.get("productName"))
            .and_then(Value::as_str)
            && !name.trim().is_empty()
        {
            return Some(name.trim().to_string());
        }
    }
    None
}

fn infer_tauri_build_config(dir: &Path) -> Option<BuildConfig> {
    let root_norm = normalize_path_str(dir);
    if dir.join("package.json").is_file() {
        return Some(BuildConfig {
            command: "npm".to_string(),
            args: vec!["run".to_string(), "tauri:build".to_string()],
            working_dir: Some(root_norm),
        });
    }
    if dir.join("src-tauri/Cargo.toml").is_file() {
        return Some(BuildConfig {
            command: "cargo".to_string(),
            args: vec!["build".to_string(), "--release".to_string()],
            working_dir: Some(normalize_path_str(dir.join("src-tauri"))),
        });
    }
    None
}
