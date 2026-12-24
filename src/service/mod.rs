//! 纯 Rust 统一应用平台门面服务（供 Tauri 薄壳与集成测试共用，零桌面外壳耦合）。

use std::collections::HashSet;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::cli::CliOptions;
use crate::detector::{candidate_to_entry, detect_path, scan_parent_directory};
use crate::model::{
    AppEntry, AppPreferences, AppRegistryData, DetectedAppCandidate, WorkSet,
};
use crate::storage::{
    RegistryStore, UpsertOutcome, extract_or_load_pe_metadata, normalize_path_str,
    path_compare_key,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapPayload {
    pub registry: AppRegistryData,
    pub preferences: AppPreferences,
    pub data_dir: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddAppResult {
    pub app: AppEntry,
    pub updated_existing: bool,
    pub registry: AppRegistryData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchAddResult {
    pub added: Vec<AppEntry>,
    pub updated: Vec<AppEntry>,
    pub errors: Vec<String>,
    pub registry: AppRegistryData,
}

#[derive(Clone)]
pub struct AppPlatformService {
    store: Arc<RegistryStore>,
}

impl AppPlatformService {
    pub fn new(opts: &CliOptions) -> Result<Self> {
        let store = RegistryStore::open(opts.state_dir.as_deref())?;
        Ok(Self {
            store: Arc::new(store),
        })
    }

    pub fn store(&self) -> &RegistryStore {
        &self.store
    }

    pub fn bootstrap(&self) -> Result<BootstrapPayload> {
        let mut registry = self.store.load_registry()?;
        let preferences = self.store.load_preferences()?;
        // 启动时为缺少图标缓存的条目懒补提一次（不阻塞修改磁盘原目录）
        let mut dirty = false;
        for app in &mut registry.apps {
            if app.pe_meta.icon_data_url.is_none() {
                let target = effective_icon_source(app);
                let meta = extract_or_load_pe_metadata(
                    Path::new(&target),
                    Path::new(&app.root_path),
                    self.store.icons_dir(),
                );
                if meta.icon_data_url.is_some() || meta.file_version.is_some() {
                    app.pe_meta = meta;
                    dirty = true;
                }
            }
        }
        if dirty {
            let _ = self.store.save_registry(&registry);
        }

        Ok(BootstrapPayload {
            registry,
            preferences,
            data_dir: normalize_path_str(self.store.data_dir()),
            version: env!("CARGO_PKG_VERSION").to_string(),
        })
    }

    pub fn list_registry(&self) -> Result<AppRegistryData> {
        self.store.load_registry()
    }

    pub fn get_preferences(&self) -> Result<AppPreferences> {
        self.store.load_preferences()
    }

    pub fn save_preferences(&self, prefs: AppPreferences) -> Result<AppPreferences> {
        self.store.save_preferences(&prefs)
    }

    pub fn detect_single_path(&self, raw_path: &str) -> Result<DetectedAppCandidate> {
        let existing_keys = self.collect_existing_keys()?;
        let mut cand = detect_path(Path::new(raw_path), &existing_keys)?;
        let icon_target = cand
            .mcp
            .as_ref()
            .and_then(|m| m.standalone_exe.as_deref())
            .unwrap_or(&cand.entry_path);
        cand.pe_meta = extract_or_load_pe_metadata(
            Path::new(icon_target),
            Path::new(&cand.root_path),
            self.store.icons_dir(),
        );
        Ok(cand)
    }

    pub fn scan_parent_dir(&self, parent_dir: &str) -> Result<Vec<DetectedAppCandidate>> {
        let existing_keys = self.collect_existing_keys()?;
        let mut list = scan_parent_directory(Path::new(parent_dir), &existing_keys)?;
        for cand in &mut list {
            let icon_target = cand
                .mcp
                .as_ref()
                .and_then(|m| m.standalone_exe.as_deref())
                .unwrap_or(&cand.entry_path);
            cand.pe_meta = extract_or_load_pe_metadata(
                Path::new(icon_target),
                Path::new(&cand.root_path),
                self.store.icons_dir(),
            );
        }
        Ok(list)
    }

    pub fn add_app_from_path(
        &self,
        raw_path: &str,
        custom_name: Option<String>,
        group: Option<String>,
    ) -> Result<AddAppResult> {
        let cand = self.detect_single_path(raw_path)?;
        let mut entry = candidate_to_entry(&cand, group.as_deref());
        if let Some(name) = custom_name
            && !name.trim().is_empty()
        {
            entry.name = name.trim().to_string();
        }
        let outcome = self.store.upsert_app(entry)?;
        let (app, updated_existing) = match outcome {
            UpsertOutcome::Added(a) => (a, false),
            UpsertOutcome::Updated(a) => (a, true),
        };
        let registry = self.store.load_registry()?;
        Ok(AddAppResult {
            app,
            updated_existing,
            registry,
        })
    }

    pub fn add_apps_batch(
        &self,
        paths: Vec<String>,
        group: Option<String>,
    ) -> Result<BatchAddResult> {
        let mut added = Vec::new();
        let mut updated = Vec::new();
        let mut errors = Vec::new();

        for raw in paths {
            match self.add_app_from_path(&raw, None, group.clone()) {
                Ok(res) => {
                    if res.updated_existing {
                        updated.push(res.app);
                    } else {
                        added.push(res.app);
                    }
                }
                Err(err) => errors.push(format!("{raw}: {err}")),
            }
        }
        let registry = self.store.load_registry()?;
        Ok(BatchAddResult {
            added,
            updated,
            errors,
            registry,
        })
    }

    pub fn update_app(&self, mut entry: AppEntry) -> Result<AppRegistryData> {
        let target = effective_icon_source(&entry);
        let meta = extract_or_load_pe_metadata(
            Path::new(&target),
            Path::new(&entry.root_path),
            self.store.icons_dir(),
        );
        if meta.icon_data_url.is_some() || meta.file_version.is_some() {
            entry.pe_meta = meta;
        }
        self.store.upsert_app(entry)?;
        self.store.load_registry()
    }

    /// 安全移除：只删清册记录，绝不删除磁盘软件本体。
    pub fn remove_app(&self, app_id: &str) -> Result<AppRegistryData> {
        self.store.remove_app(app_id)?;
        self.store.load_registry()
    }

    pub fn toggle_pin(&self, app_id: &str) -> Result<AppRegistryData> {
        self.store.toggle_pin(app_id)?;
        self.store.load_registry()
    }

    /// 重新探测已有应用（支持源码 Tauri 接入 MCP 后一键热切换为 `TauriMcp` 并刷新候选 EXE）。
    pub fn redetect_app(&self, app_id: &str) -> Result<AddAppResult> {
        let reg = self.store.load_registry()?;
        let old = reg
            .apps
            .into_iter()
            .find(|a| a.id == app_id)
            .with_context(|| format!("未找到待重检的应用：{app_id}"))?;

        let probe_path = if Path::new(&old.root_path).is_dir() {
            old.root_path.clone()
        } else {
            old.entry_path.clone()
        };
        let cand = self.detect_single_path(&probe_path)?;
        let mut refreshed = candidate_to_entry(&cand, Some(&old.group));
        // 保留用户个性化字段（ID、别名、分组、标签、备注、置顶、已有自定义启动方案）
        refreshed.id = old.id;
        refreshed.name = old.name;
        refreshed.group = old.group;
        refreshed.tags = old.tags;
        refreshed.note = old.note;
        refreshed.pinned = old.pinned;
        refreshed.added_at = old.added_at;
        refreshed.last_launched_at = old.last_launched_at;
        refreshed.last_opened_at = old.last_opened_at;
        if !old.profiles.is_empty() {
            refreshed.profiles = old.profiles;
            refreshed.active_profile_id = old.active_profile_id;
        }

        let outcome = self.store.upsert_app(refreshed)?;
        let app = match outcome {
            UpsertOutcome::Added(a) | UpsertOutcome::Updated(a) => a,
        };
        let registry = self.store.load_registry()?;
        Ok(AddAppResult {
            app,
            updated_existing: true,
            registry,
        })
    }

    pub fn upsert_work_set(&self, ws: WorkSet) -> Result<AppRegistryData> {
        self.store.upsert_work_set(ws)?;
        self.store.load_registry()
    }

    pub fn remove_work_set(&self, work_set_id: &str) -> Result<AppRegistryData> {
        self.store.remove_work_set(work_set_id)?;
        self.store.load_registry()
    }

    /// 在 Windows 资源管理器中定位文件或打开目录（附带防黑窗标记）。
    pub fn open_in_explorer(&self, raw_path: &str) -> Result<()> {
        let p = Path::new(raw_path);
        if !p.exists() {
            bail!("目标路径不存在：{raw_path}");
        }
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let mut cmd = Command::new("explorer.exe");
            if p.is_file() {
                cmd.arg(format!("/select,{}", normalize_path_str(p)));
            } else {
                cmd.arg(normalize_path_str(p));
            }
            cmd.creation_flags(CREATE_NO_WINDOW);
            cmd.spawn()
                .with_context(|| format!("打开资源管理器失败：{raw_path}"))?;
            Ok(())
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = Command::new("xdg-open").arg(p).spawn();
            Ok(())
        }
    }

    fn collect_existing_keys(&self) -> Result<HashSet<String>> {
        let reg = self.store.load_registry()?;
        let mut keys = HashSet::new();
        for app in reg.apps {
            let root = path_compare_key(&app.root_path);
            let entry = path_compare_key(&app.entry_path);
            keys.insert(format!("{root}|{entry}"));
            keys.insert(root);
        }
        Ok(keys)
    }
}

fn effective_icon_source(app: &AppEntry) -> String {
    if let Some(ref mcp) = app.mcp
        && let Some(ref exe) = mcp.standalone_exe
        && !exe.is_empty()
    {
        return exe.clone();
    }
    app.effective_profile().exe_path
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::AppKind;
    use tempfile::TempDir;

    #[test]
    fn service_adds_updates_redetects_and_safely_removes() {
        let state_tmp = TempDir::new().unwrap();
        let app_tmp = TempDir::new().unwrap();

        let tauri_dir = app_tmp.path().join("sample_tauri");
        std::fs::create_dir_all(tauri_dir.join("src-tauri")).unwrap();
        std::fs::write(
            tauri_dir.join("src-tauri/tauri.conf.json"),
            r#"{"productName":"SampleTauri"}"#,
        )
        .unwrap();

        let svc = AppPlatformService::new(&CliOptions {
            state_dir: Some(state_tmp.path().to_path_buf()),
            ..Default::default()
        })
        .unwrap();

        let added = svc
            .add_app_from_path(&tauri_dir.to_string_lossy(), None, None)
            .unwrap();
        assert!(!added.updated_existing);
        assert_eq!(added.app.kind, AppKind::TauriSource);
        assert_eq!(added.registry.apps.len(), 1);

        // 模拟后续给该 Tauri 源码工程补齐 mcp_config.json，一键重检自动升格为 TauriMcp
        std::fs::write(
            tauri_dir.join("mcp_config.json"),
            r#"{"mcpServers":{"sample":{"command":"./sample-mcp.exe","args":["--mcp"]}}}"#,
        )
        .unwrap();
        let redetected = svc.redetect_app(&added.app.id).unwrap();
        assert_eq!(redetected.app.kind, AppKind::TauriMcp);
        assert!(redetected.app.mcp.is_some());

        // 安全移除仅删清册，原目录纹丝不动
        let after = svc.remove_app(&added.app.id).unwrap();
        assert!(after.apps.is_empty());
        assert!(tauri_dir.is_dir());
    }
}
