//! 纯 Rust 无头命令行工具（零 Tauri 与 WebView2 依赖，100% 复用核心层与原生私有数据目录）。

use std::path::PathBuf;
use std::process::ExitCode;

use app_platform::cli::{CliOptions, format_self_check_report, resolve_data_dir};
use app_platform::service::AppPlatformService;
use app_platform::updater::{UpdateManager, UpdatePhase};
use serde_json::json;

fn print_help() {
    println!(
        "app-platform-cli v{} — app-platform 纯 Rust 无头管理工具\n\
\n\
用法:\n\
  app-platform-cli [全局选项] <子命令>\n\
\n\
全局选项:\n\
  --state-dir <路径>            指定隔离私有状态目录（默认 %LOCALAPPDATA%\\app-platform）\n\
  --json                        以机器可读 JSON 格式输出结果\n\
  --self-check                  检查运行环境与私有状态目录可用性\n\
  -V, --version                 输出当前版本号\n\
  -h, --help                    显示本帮助信息\n\
\n\
子命令:\n\
  list                          列出应用清册中的所有聚合应用\n\
  add <路径> [选项]             按目录/.exe/app-platform.toml 聚合添加应用\n\
    --name <显示名>             自定义应用显示名\n\
    --group <分组>              指定应用分组\n\
  redetect [<ID> | --all]       按最新 app-platform.toml 或目录重新探测并刷新应用\n\
  prefs                         查看当前平台偏好配置摘要\n\
  update status                 查看当前更新缓存状态\n\
  update auth                   查看 GitHub Release 鉴权来源摘要（不输出明文凭据）\n\
  update check [选项]           检查 GitHub Release 新版本\n\
    --download                  发现新版本时同步下载并校验 SHA-256\n\
    --simulate-version <版本>   以指定模拟当前版本验证远端发现/下载链路",
        env!("CARGO_PKG_VERSION")
    );
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(err) => {
            eprintln!("错误：{err}");
            ExitCode::from(1)
        }
    }
}

fn run() -> anyhow::Result<ExitCode> {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let mut state_dir: Option<PathBuf> = None;
    let mut json_output = false;
    let mut self_check = false;
    let mut show_version = false;
    let mut show_help = false;
    let mut download_flag = false;
    let mut all_flag = false;
    let mut custom_name: Option<String> = None;
    let mut custom_group: Option<String> = None;
    let mut simulate_version: Option<String> = None;
    let mut positional: Vec<String> = Vec::new();

    let mut i = 0;
    while i < raw_args.len() {
        let arg = raw_args[i].as_str();
        if arg == "-h" || arg == "--help" {
            show_help = true;
        } else if arg == "-V" || arg == "--version" {
            show_version = true;
        } else if arg == "--self-check" {
            self_check = true;
        } else if arg == "--json" {
            json_output = true;
        } else if arg == "--download" {
            download_flag = true;
        } else if arg == "--all" {
            all_flag = true;
        } else if let Some(val) = arg.strip_prefix("--name=") {
            if !val.trim().is_empty() {
                custom_name = Some(val.trim().to_string());
            }
        } else if arg == "--name" {
            i += 1;
            if let Some(next) = raw_args.get(i)
                && !next.trim().is_empty()
            {
                custom_name = Some(next.trim().to_string());
            }
        } else if let Some(val) = arg.strip_prefix("--group=") {
            if !val.trim().is_empty() {
                custom_group = Some(val.trim().to_string());
            }
        } else if arg == "--group" {
            i += 1;
            if let Some(next) = raw_args.get(i)
                && !next.trim().is_empty()
            {
                custom_group = Some(next.trim().to_string());
            }
        } else if let Some(val) = arg.strip_prefix("--simulate-version=") {
            if !val.trim().is_empty() {
                simulate_version = Some(val.trim().to_string());
            }
        } else if arg == "--simulate-version" {
            i += 1;
            if let Some(next) = raw_args.get(i)
                && !next.trim().is_empty()
            {
                simulate_version = Some(next.trim().to_string());
            }
        } else if let Some(val) = arg.strip_prefix("--state-dir=") {
            if !val.trim().is_empty() {
                state_dir = Some(PathBuf::from(val.trim()));
            }
        } else if arg == "--state-dir" {
            i += 1;
            if let Some(next) = raw_args.get(i)
                && !next.trim().is_empty()
            {
                state_dir = Some(PathBuf::from(next.trim()));
            }
        } else {
            positional.push(arg.to_string());
        }
        i += 1;
    }

    if show_help || (!show_version && !self_check && positional.is_empty()) {
        print_help();
        return Ok(ExitCode::SUCCESS);
    }

    if show_version {
        if json_output {
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "name": "app-platform",
                    "version": env!("CARGO_PKG_VERSION"),
                }))?
            );
        } else {
            println!("app-platform {}", env!("CARGO_PKG_VERSION"));
        }
        return Ok(ExitCode::SUCCESS);
    }

    let cli_opts = CliOptions {
        state_dir: state_dir.clone(),
        show_version,
        self_check,
        open_settings: false,
        open_settings_section: None,
        updated: false,
    };

    if self_check {
        let resolved = resolve_data_dir(state_dir.as_deref());
        if json_output {
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "status": "ok",
                    "name": "app-platform",
                    "version": env!("CARGO_PKG_VERSION"),
                    "stateDir": resolved.as_ref().map(|p| p.display().to_string()),
                    "override": state_dir.as_ref().map(|p| p.display().to_string()),
                }))?
            );
        } else {
            println!("{}", format_self_check_report(&cli_opts, resolved.as_deref()));
        }
        return Ok(ExitCode::SUCCESS);
    }

    let service = AppPlatformService::new(&cli_opts)?;
    match positional.first().map(String::as_str) {
        Some("list") => {
            let reg = service.list_registry()?;
            if json_output {
                println!("{}", serde_json::to_string_pretty(&reg)?);
            } else {
                println!("应用清册共 {} 项：", reg.apps.len());
                for app in &reg.apps {
                    let tag = if app.manifest_path.is_some() { " [toml]" } else { "" };
                    println!("  - {} [{:?}]{} ({})", app.name, app.kind, tag, app.root_path);
                }
            }
        }
        Some("add") => {
            let target = positional
                .get(1)
                .map(String::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| anyhow::anyhow!("请提供要聚合的应用目录或 .exe 路径：app-platform-cli add <路径>"))?;
            let res = service.add_app_from_path(target, custom_name, custom_group)?;
            if json_output {
                println!("{}", serde_json::to_string_pretty(&res.app)?);
            } else {
                let verb = if res.updated_existing { "已更新" } else { "已添加" };
                println!(
                    "{verb}：{} [{:?}] (id={} | manifest={})",
                    res.app.name,
                    res.app.kind,
                    res.app.id,
                    res.app.manifest_path.as_deref().unwrap_or("-")
                );
            }
        }
        Some("redetect") => {
            let target_id = positional.get(1).map(String::as_str);
            if all_flag || target_id.is_none() {
                let reg = service.list_registry()?;
                let mut refreshed = Vec::new();
                let mut errors = Vec::new();
                for app in reg.apps {
                    match service.redetect_app(&app.id) {
                        Ok(res) => refreshed.push(res.app),
                        Err(err) => errors.push(format!("{} ({}): {err}", app.name, app.id)),
                    }
                }
                if json_output {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({
                            "refreshed": refreshed,
                            "errors": errors,
                        }))?
                    );
                } else {
                    println!("已刷新 {} 个应用，失败 {} 个：", refreshed.len(), errors.len());
                    for app in &refreshed {
                        let tag = if app.manifest_path.is_some() { " [toml]" } else { "" };
                        println!("  ✓ {} [{:?}]{}", app.name, app.kind, tag);
                    }
                    for err in &errors {
                        eprintln!("  ✗ {err}");
                    }
                }
                if !errors.is_empty() {
                    return Ok(ExitCode::from(2));
                }
            } else if let Some(id) = target_id {
                let res = service.redetect_app(id)?;
                if json_output {
                    println!("{}", serde_json::to_string_pretty(&res.app)?);
                } else {
                    println!(
                        "已刷新：{} [{:?}] (manifest={})",
                        res.app.name,
                        res.app.kind,
                        res.app.manifest_path.as_deref().unwrap_or("-")
                    );
                }
            }
        }
        Some("prefs") => {
            let prefs = service.get_preferences()?;
            if json_output {
                println!("{}", serde_json::to_string_pretty(&prefs)?);
            } else {
                println!(
                    "主题: {:?} | 缩放: {}% | 轮询: {} ms | 自动更新: {} | 通道: {:?} | 线路: {:?}",
                    prefs.theme,
                    (prefs.ui_zoom * 100.0).round() as i32,
                    prefs.poll_interval_ms,
                    prefs.auto_check_updates,
                    prefs.update_channel,
                    prefs.update_route
                );
            }
        }
        Some("update") => {
            let action = positional.get(1).map(String::as_str).unwrap_or("status");
            let prefs = service.get_preferences()?;
            match action {
                "status" => {
                    let st = service.updater().restore_pending(prefs.update_channel);
                    if json_output {
                        println!("{}", serde_json::to_string_pretty(&st)?);
                    } else {
                        println!(
                            "当前版本: v{} | 状态: {} | 目标版本: {} | 已校验: {}",
                            st.current_version,
                            st.state.as_str(),
                            st.version.as_deref().unwrap_or("-"),
                            st.verified
                        );
                    }
                }
                "auth" => {
                    let auth = service.update_get_auth_status();
                    if json_output {
                        println!("{}", serde_json::to_string_pretty(&auth)?);
                    } else {
                        println!("鉴权来源: {:?} | 可用: {} | {}", auth.source, auth.has_token, auth.hint);
                    }
                }
                "check" => {
                    let st = if let Some(sim_ver) = simulate_version {
                        let mgr = UpdateManager::with_version(
                            service.store().data_dir().to_path_buf(),
                            sim_ver,
                            true,
                        );
                        mgr.check_now(&prefs, Some(download_flag))
                    } else {
                        service.update_check_now(Some(download_flag))?
                    };
                    if json_output {
                        println!("{}", serde_json::to_string_pretty(&st)?);
                    } else {
                        println!(
                            "检查结果: {} | 当前 v{} | 远端 {} | 来源 {} | 校验 {}",
                            st.state.as_str(),
                            st.current_version,
                            st.version.as_deref().unwrap_or("无更新"),
                            st.source.as_deref().unwrap_or("-"),
                            st.verified
                        );
                        if let Some(err) = st.error.as_deref() {
                            println!("说明: {err}");
                        }
                    }
                    if st.state == UpdatePhase::Error {
                        return Ok(ExitCode::from(2));
                    }
                }
                other => {
                    anyhow::bail!("未知 update 子命令：{other}（支持 status / auth / check）");
                }
            }
        }
        Some(other) => {
            anyhow::bail!("未知子命令：{other}（使用 --help 查看可用命令）");
        }
        None => {
            print_help();
        }
    }

    Ok(ExitCode::SUCCESS)
}
