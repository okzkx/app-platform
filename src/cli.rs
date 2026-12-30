//! 命令行参数解析与基础自检报告（支持 `--state-dir` 测试隔离、`--version`、`--self-check`、`--open-settings` 与 `--updated`）。

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CliOptions {
    pub state_dir: Option<PathBuf>,
    pub show_version: bool,
    pub self_check: bool,
    pub open_settings: bool,
    /// 指定启动后自动展开的设置面板分类（如 `--open-settings=updates`）。
    pub open_settings_section: Option<String>,
    /// 更新安装完成后由安装器重启传入的标记（`--updated`）。
    pub updated: bool,
}

impl CliOptions {
    pub fn parse_from<I, S>(args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut opts = Self::default();
        let mut iter = args.into_iter().skip(1);
        while let Some(arg) = iter.next() {
            let s = arg.as_ref();
            if s == "--version" || s == "-V" {
                opts.show_version = true;
            } else if s == "--self-check" {
                opts.self_check = true;
            } else if s == "--updated" {
                opts.updated = true;
            } else if s == "--open-settings" {
                opts.open_settings = true;
            } else if let Some(sec) = s.strip_prefix("--open-settings=") {
                opts.open_settings = true;
                let clean = sec.trim();
                if !clean.is_empty() {
                    opts.open_settings_section = Some(clean.to_string());
                }
            } else if let Some(val) = s.strip_prefix("--state-dir=") {
                if !val.trim().is_empty() {
                    opts.state_dir = Some(PathBuf::from(val.trim()));
                }
            } else if s == "--state-dir"
                && let Some(next) = iter.next()
            {
                let v = next.as_ref().trim();
                if !v.is_empty() {
                    opts.state_dir = Some(PathBuf::from(v));
                }
            }
        }
        opts
    }
}

/// 在 Windows `windows_subsystem = "windows"` 模式下，命令行参数模式临时附着父控制台以便输出文字。
pub fn attach_parent_console_if_needed() {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

pub fn resolve_data_dir(override_dir: Option<&Path>) -> Option<PathBuf> {
    if let Some(dir) = override_dir {
        return Some(dir.to_path_buf());
    }
    dirs::data_local_dir().map(|d| d.join("app-platform"))
}

pub fn format_self_check_report(opts: &CliOptions, data_dir: Option<&Path>) -> String {
    format!(
        "app-platform v{}\nstate_dir: {}\noverride: {}\nstatus: ok",
        env!("CARGO_PKG_VERSION"),
        data_dir
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "<unresolved>".to_string()),
        opts.state_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "<default>".to_string()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cli_flags_and_state_dir() {
        let opts = CliOptions::parse_from([
            "app-platform.exe",
            "--state-dir",
            r"C:\Temp\ap-test",
            "--self-check",
        ]);
        assert_eq!(opts.state_dir, Some(PathBuf::from(r"C:\Temp\ap-test")));
        assert!(opts.self_check);
        assert!(!opts.show_version);

        let opts2 = CliOptions::parse_from([
            "app-platform.exe",
            "--state-dir=D:\\data",
            "--open-settings=updates",
            "--updated",
            "-V",
        ]);
        assert_eq!(opts2.state_dir, Some(PathBuf::from(r"D:\data")));
        assert!(opts2.show_version);
        assert!(opts2.open_settings);
        assert_eq!(opts2.open_settings_section.as_deref(), Some("updates"));
        assert!(opts2.updated);
        assert!(!opts.open_settings);
        assert!(!opts.updated);
    }
}
