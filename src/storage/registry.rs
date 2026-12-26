//! 应用清册与偏好设置存储服务（所有私有状态隔离落在 `%LOCALAPPDATA%\app-platform\`）。

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use chrono::Utc;

use crate::model::{AppEntry, AppPreferences, AppRegistryData, WorkSet, clamp_ui_zoom};
use crate::storage::atomic::{
    atomic_write_utf8, make_stable_id, normalize_path_str, path_compare_key,
    read_json_with_bak_recovery, resolve_app_data_dir,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpsertOutcome {
    Added(AppEntry),
    Updated(AppEntry),
}

#[derive(Debug, Clone)]
pub struct RegistryStore {
    data_dir: PathBuf,
    registry_path: PathBuf,
    prefs_path: PathBuf,
    icons_dir: PathBuf,
}

impl RegistryStore {
    pub fn open(override_dir: Option<&Path>) -> Result<Self> {
        let data_dir = resolve_app_data_dir(override_dir)?;
        let icons_dir = data_dir.join("icons");
        std::fs::create_dir_all(&icons_dir)
            .with_context(|| format!("创建图标缓存目录失败：{}", icons_dir.display()))?;
        Ok(Self {
            registry_path: data_dir.join("registry.json"),
            prefs_path: data_dir.join("preferences.json"),
            icons_dir,
            data_dir,
        })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn icons_dir(&self) -> &Path {
        &self.icons_dir
    }

    pub fn load_registry(&self) -> Result<AppRegistryData> {
        let outcome = read_json_with_bak_recovery::<AppRegistryData>(&self.registry_path)?;
        Ok(outcome.data)
    }

    pub fn save_registry(&self, data: &AppRegistryData) -> Result<()> {
        let json = serde_json::to_string_pretty(data).context("序列化应用清册失败")?;
        atomic_write_utf8(&self.registry_path, &format!("{json}\n"))
    }

    pub fn load_preferences(&self) -> Result<AppPreferences> {
        let mut prefs = read_json_with_bak_recovery::<AppPreferences>(&self.prefs_path)?.data;
        prefs.ui_zoom = clamp_ui_zoom(prefs.ui_zoom);
        prefs.sidebar_width = prefs.sidebar_width.clamp(220.0, 520.0);
        prefs.mcp_keepalive_limit = prefs.mcp_keepalive_limit.clamp(1, 16);
        prefs.poll_interval_ms = prefs.poll_interval_ms.clamp(500, 10_000);
        Ok(prefs)
    }

    pub fn save_preferences(&self, prefs: &AppPreferences) -> Result<AppPreferences> {
        let mut clean = prefs.clone();
        clean.ui_zoom = clamp_ui_zoom(clean.ui_zoom);
        clean.sidebar_width = clean.sidebar_width.clamp(220.0, 520.0);
        clean.mcp_keepalive_limit = clean.mcp_keepalive_limit.clamp(1, 16);
        clean.poll_interval_ms = clean.poll_interval_ms.clamp(500, 10_000);
        let json = serde_json::to_string_pretty(&clean).context("序列化偏好设置失败")?;
        atomic_write_utf8(&self.prefs_path, &format!("{json}\n"))?;
        Ok(clean)
    }

    /// 新增或按规范化路径去重更新应用档案（同一 `root_path` + `entry_path` 绝不重复入册）。
    pub fn upsert_app(&self, mut entry: AppEntry) -> Result<UpsertOutcome> {
        let mut data = self.load_registry()?;
        entry.root_path = normalize_path_str(&entry.root_path);
        entry.entry_path = normalize_path_str(&entry.entry_path);

        if entry.root_path.is_empty() && entry.entry_path.is_empty() {
            bail!("应用路径不能为空");
        }
        if entry.root_path.is_empty() {
            entry.root_path = Path::new(&entry.entry_path)
                .parent()
                .map(normalize_path_str)
                .unwrap_or_else(|| entry.entry_path.clone());
        }
        if entry.group.trim().is_empty() {
            entry.group = "默认分组".to_string();
        }
        if !data.groups.iter().any(|g| g == &entry.group) {
            data.groups.push(entry.group.clone());
        }

        let target_root_key = path_compare_key(&entry.root_path);
        let target_entry_key = path_compare_key(&entry.entry_path);

        if entry.id.trim().is_empty() {
            entry.id = make_stable_id("app", &format!("{target_root_key}|{target_entry_key}"));
        }
        if entry.added_at == 0 {
            entry.added_at = Utc::now().timestamp();
        }

        if let Some(existing) = data.apps.iter_mut().find(|a| {
            a.id == entry.id
                || (path_compare_key(&a.root_path) == target_root_key
                    && path_compare_key(&a.entry_path) == target_entry_key)
        }) {
            entry.id = existing.id.clone();
            entry.added_at = existing.added_at;
            *existing = entry.clone();
            self.save_registry(&data)?;
            return Ok(UpsertOutcome::Updated(entry));
        }

        data.apps.push(entry.clone());
        self.save_registry(&data)?;
        Ok(UpsertOutcome::Added(entry))
    }

    /// 从清册中安全移除应用：只移除平台 JSON 记录，绝不触碰磁盘原文件。
    pub fn remove_app(&self, app_id: &str) -> Result<Option<AppEntry>> {
        let mut data = self.load_registry()?;
        let pos = data.apps.iter().position(|a| a.id == app_id);
        let removed = pos.map(|idx| data.apps.remove(idx));
        if removed.is_some() {
            // 同步清理工作集中对该 ID 的悬空引用
            for ws in &mut data.work_sets {
                ws.app_ids.retain(|id| id != app_id);
            }
            self.save_registry(&data)?;
        }
        Ok(removed)
    }

    pub fn toggle_pin(&self, app_id: &str) -> Result<AppEntry> {
        let mut data = self.load_registry()?;
        let found = data
            .apps
            .iter_mut()
            .find(|a| a.id == app_id)
            .with_context(|| format!("未找到应用：{app_id}"))?;
        found.pinned = !found.pinned;
        let cloned = found.clone();
        self.save_registry(&data)?;
        Ok(cloned)
    }

    /// 刷新指定应用的真实最近使用时间（仅在启动、唤出或右侧直显/重入时调用，单纯查看介绍不刷新）。
    pub fn touch_app_opened(&self, app_id: &str) -> Result<AppRegistryData> {
        let mut data = self.load_registry()?;
        let found = data
            .apps
            .iter_mut()
            .find(|a| a.id == app_id)
            .with_context(|| format!("未找到应用：{app_id}"))?;
        found.last_opened_at = Some(Utc::now().timestamp());
        self.save_registry(&data)?;
        Ok(data)
    }

    pub fn add_group(&self, group_name: &str) -> Result<AppRegistryData> {
        let clean = group_name.trim();
        if clean.is_empty() {
            bail!("分组名称不能为空");
        }
        let mut data = self.load_registry()?;
        if !data.groups.iter().any(|g| g == clean) {
            data.groups.push(clean.to_string());
            self.save_registry(&data)?;
        }
        Ok(data)
    }

    pub fn upsert_work_set(&self, mut ws: WorkSet) -> Result<WorkSet> {
        let mut data = self.load_registry()?;
        if ws.name.trim().is_empty() {
            bail!("工作集名称不能为空");
        }
        if ws.id.trim().is_empty() {
            ws.id = make_stable_id("ws", &format!("{}|{}", ws.name, Utc::now().timestamp_nanos_opt().unwrap_or(0)));
        }
        ws.stagger_ms = ws.stagger_ms.clamp(0, 10_000);
        if let Some(existing) = data.work_sets.iter_mut().find(|w| w.id == ws.id) {
            *existing = ws.clone();
        } else {
            data.work_sets.push(ws.clone());
        }
        self.save_registry(&data)?;
        Ok(ws)
    }

    pub fn remove_work_set(&self, work_set_id: &str) -> Result<bool> {
        let mut data = self.load_registry()?;
        let before = data.work_sets.len();
        data.work_sets.retain(|w| w.id != work_set_id);
        let changed = data.work_sets.len() != before;
        if changed {
            self.save_registry(&data)?;
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::AppKind;
    use tempfile::TempDir;

    #[test]
    fn deduplicates_by_normalized_path_and_removes_without_touching_disk() {
        let tmp = TempDir::new().unwrap();
        let store = RegistryStore::open(Some(tmp.path())).unwrap();

        let fake_exe = tmp.path().join("FakeApp.exe");
        std::fs::write(&fake_exe, b"MZ").unwrap();

        let entry1 = AppEntry {
            name: "FakeApp".to_string(),
            original_name: "FakeApp".to_string(),
            kind: AppKind::DesktopExe,
            root_path: tmp.path().to_string_lossy().to_string(),
            entry_path: fake_exe.to_string_lossy().to_string(),
            ..Default::default()
        };
        let added = match store.upsert_app(entry1).unwrap() {
            UpsertOutcome::Added(a) => a,
            _ => panic!("expected Added"),
        };

        // 同路径大小写/斜杠变化仍去重更新
        let entry2 = AppEntry {
            name: "FakeApp 重命名".to_string(),
            original_name: "FakeApp".to_string(),
            kind: AppKind::DesktopExe,
            root_path: tmp.path().to_string_lossy().replace('\\', "/"),
            entry_path: fake_exe.to_string_lossy().to_uppercase(),
            ..Default::default()
        };
        match store.upsert_app(entry2).unwrap() {
            UpsertOutcome::Updated(u) => {
                assert_eq!(u.id, added.id);
                assert_eq!(u.name, "FakeApp 重命名");
            }
            _ => panic!("expected Updated"),
        }

        let reg = store.load_registry().unwrap();
        assert_eq!(reg.apps.len(), 1);

        // 移除清册绝不删除原文件
        let removed = store.remove_app(&added.id).unwrap();
        assert!(removed.is_some());
        assert!(fake_exe.is_file(), "移除应用绝不可删除磁盘原文件");
    }

    #[test]
    fn clamps_and_persists_preferences() {
        let tmp = TempDir::new().unwrap();
        let store = RegistryStore::open(Some(tmp.path())).unwrap();
        let prefs = AppPreferences {
            ui_zoom: 1.9,
            sidebar_width: 90.0,
            ..Default::default()
        };
        let saved = store.save_preferences(&prefs).unwrap();
        assert_eq!(saved.ui_zoom, 1.5);
        assert_eq!(saved.sidebar_width, 220.0);

        let reloaded = store.load_preferences().unwrap();
        assert_eq!(reloaded.ui_zoom, 1.5);
    }
}
