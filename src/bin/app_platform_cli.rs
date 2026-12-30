//! 纯 Rust 无头命令行工具（零 Tauri 与 WebView2 依赖，100% 复用核心层与原生私有数据目录）。

use std::path::PathBuf;
use std::process::ExitCode;

use app_platform::cli::{CliOptions, format_self_check_report, resolve_data_dir};
use app_platform::service::AppPlatformService;
use serde_json::json;

fn print_help() {
    println!(
        "app-platform-cli v{} — app-platform 纯 Rust 无头管理工具\n\
\n\
用法:\n\
  app-platform-cli [全局选项] <子命令>\n\
\n\
全局选项:\n\
  --state-dir <路径>    指定隔离私有状态目录（默认 %LOCALAPPDATA%\\app-platform）\n\
  --json                以机器可读 JSON 格式输出结果\n\
  --self-check          检查运行环境与私有状态目录可用性\n\
  -V, --version         输出当前版本号\n\
  -h, --help            显示本帮助信息\n\
\n\
子命令:\n\
  list                  列出应用清册中的所有聚合应用\n\
  prefs                 查看当前平台偏好配置摘要",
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
                    println!("  - {} [{:?}] ({})", app.name, app.kind, app.root_path);
                }
            }
        }
        Some("prefs") => {
            let prefs = service.get_preferences()?;
            if json_output {
                println!("{}", serde_json::to_string_pretty(&prefs)?);
            } else {
                println!(
                    "主题: {:?} | 缩放: {}% | 轮询: {} ms | 托盘常驻: {}",
                    prefs.theme,
                    (prefs.ui_zoom * 100.0).round() as i32,
                    prefs.poll_interval_ms,
                    prefs.minimize_to_tray
                );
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
