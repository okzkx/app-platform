//! 私有数据目录持久化存储层：原子写入、`.bak` 损坏恢复、路径规范化与应用清册管理。

pub mod atomic;
pub mod icon_cache;
pub mod readme;
pub mod registry;

pub use atomic::{
    LoadOutcome, atomic_write_utf8, make_stable_id, normalize_path_str, path_compare_key,
    read_json_with_bak_recovery, resolve_app_data_dir, validate_path_within_dir,
};
pub use icon_cache::{extract_or_load_pe_metadata, read_pe_file_version};
pub use readme::{
    extract_readme_title, read_app_readme, read_app_readme_asset, resolve_preferred_app_name,
    resolve_readme_or_exe_name,
};
pub use registry::{RegistryStore, UpsertOutcome};
