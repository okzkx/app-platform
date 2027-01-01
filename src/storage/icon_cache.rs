//! Windows PE 图标与版本元数据提取缓存器：
//! - 从 `.exe` 提取高清图标并编码为 PNG 缓存至 `%LOCALAPPDATA%\app-platform\icons\`（按文件大小与修改时间复用）；
//! - 读取 PE `FileVersion` / `ProductName` / `FileDescription` / `CompanyName`；
//! - 若应用为 Tauri / MCP 且无独立 `.exe`，自动回退读取 `src-tauri/icons/128x128.png` 等自带 PNG 图标；
//! - 全程严格只读，绝不向被扫描目录写入任何文件。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64_STD;

use crate::model::PeMetadata;
use crate::storage::atomic::{make_stable_id, normalize_path_str, path_compare_key};

/// 只读读取 Windows `.exe` 的 PE `FileVersion` 字符串（供源码新鲜度版本核验复用）。
pub fn read_pe_file_version(exe_path: &Path) -> Option<String> {
    let is_exe = exe_path.is_file()
        && exe_path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    if !is_exe {
        return None;
    }
    #[cfg(target_os = "windows")]
    {
        let mut meta = PeMetadata::default();
        populate_pe_version_info(exe_path, &mut meta);
        meta.file_version
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// 为目标可执行文件或应用目录提取（或命中缓存）PE 图标与版本元数据。
pub fn extract_or_load_pe_metadata(
    entry_path: &Path,
    root_path: &Path,
    icons_cache_dir: &Path,
) -> PeMetadata {
    let mut meta = PeMetadata::default();

    let is_exe = entry_path.is_file()
        && entry_path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"));

    if is_exe {
        #[cfg(target_os = "windows")]
        {
            populate_pe_version_info(entry_path, &mut meta);
        }

        if let Some((cache_path, png_bytes)) = extract_or_load_exe_icon(entry_path, icons_cache_dir)
        {
            meta.icon_cache_path = Some(normalize_path_str(&cache_path));
            meta.icon_data_url = Some(format!(
                "data:image/png;base64,{}",
                BASE64_STD.encode(&png_bytes)
            ));
            return meta;
        }
    }

    // 若显式传入了 PNG 图标文件（例如来自 app-platform.toml 的 icon 声明），直接只读缓存
    if entry_path.is_file()
        && entry_path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("png"))
        && let Some((cache_path, png_bytes)) = load_and_cache_png_file(entry_path, icons_cache_dir)
    {
        meta.icon_cache_path = Some(normalize_path_str(&cache_path));
        meta.icon_data_url = Some(format!(
            "data:image/png;base64,{}",
            BASE64_STD.encode(&png_bytes)
        ));
        return meta;
    }

    // 针对 Tauri / MCP 插件目录，尝试只读读取自带 PNG 图标并缓存
    if let Some((cache_path, png_bytes)) = find_and_cache_project_png(root_path, icons_cache_dir) {
        meta.icon_cache_path = Some(normalize_path_str(&cache_path));
        meta.icon_data_url = Some(format!(
            "data:image/png;base64,{}",
            BASE64_STD.encode(&png_bytes)
        ));
    }

    meta
}

fn load_and_cache_png_file(png_path: &Path, icons_cache_dir: &Path) -> Option<(PathBuf, Vec<u8>)> {
    let cache_path = cache_file_path_for(png_path, icons_cache_dir)?;
    if cache_path.is_file()
        && let Ok(bytes) = fs::read(&cache_path)
        && bytes.starts_with(b"\x89PNG")
    {
        return Some((cache_path, bytes));
    }
    if let Ok(bytes) = fs::read(png_path)
        && bytes.starts_with(b"\x89PNG")
        && bytes.len() <= 512 * 1024
    {
        let _ = fs::create_dir_all(icons_cache_dir);
        let _ = fs::write(&cache_path, &bytes);
        return Some((cache_path, bytes));
    }
    None
}

fn cache_file_path_for(target: &Path, icons_cache_dir: &Path) -> Option<PathBuf> {
    let md = fs::metadata(target).ok()?;
    let size = md.len();
    let mtime = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let key = format!("{}|{}|{}", path_compare_key(target), size, mtime);
    let name = format!("{}.png", make_stable_id("ico", &key));
    Some(icons_cache_dir.join(name))
}

fn extract_or_load_exe_icon(exe_path: &Path, icons_cache_dir: &Path) -> Option<(PathBuf, Vec<u8>)> {
    let cache_path = cache_file_path_for(exe_path, icons_cache_dir)?;
    if cache_path.is_file()
        && let Ok(bytes) = fs::read(&cache_path)
        && bytes.starts_with(b"\x89PNG")
    {
        return Some((cache_path, bytes));
    }

    #[cfg(target_os = "windows")]
    {
        let png_bytes = extract_exe_icon_png_win(exe_path)?;
        let _ = fs::create_dir_all(icons_cache_dir);
        let _ = fs::write(&cache_path, &png_bytes);
        Some((cache_path, png_bytes))
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = cache_path;
        None
    }
}

fn find_and_cache_project_png(
    root_path: &Path,
    icons_cache_dir: &Path,
) -> Option<(PathBuf, Vec<u8>)> {
    let candidates = [
        root_path.join("src-tauri/icons/128x128.png"),
        root_path.join("src-tauri/icons/32x32.png"),
        root_path.join("icons/128x128.png"),
        root_path.join("assets/icon.png"),
        root_path.join("icon.png"),
    ];
    for cand in candidates {
        if !cand.is_file() {
            continue;
        }
        let cache_path = cache_file_path_for(&cand, icons_cache_dir)?;
        if cache_path.is_file()
            && let Ok(bytes) = fs::read(&cache_path)
            && bytes.starts_with(b"\x89PNG")
        {
            return Some((cache_path, bytes));
        }
        if let Ok(bytes) = fs::read(&cand)
            && bytes.starts_with(b"\x89PNG")
            && bytes.len() <= 512 * 1024
        {
            let _ = fs::create_dir_all(icons_cache_dir);
            let _ = fs::write(&cache_path, &bytes);
            return Some((cache_path, bytes));
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn to_wide_null(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(target_os = "windows")]
fn extract_exe_icon_png_win(exe_path: &Path) -> Option<Vec<u8>> {
    use std::mem::{size_of, zeroed};
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS,
        DeleteDC, DeleteObject, GetDIBits, GetObjectW, HGDIOBJ,
    };
    use windows::Win32::UI::Shell::{
        ExtractIconExW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};
    use windows::core::PCWSTR;

    let wide = to_wide_null(exe_path);

    unsafe {
        // 优先尝试 ExtractIconExW 拿到应用内嵌主图标，失败回退 SHGetFileInfoW
        let mut hicon = HICON::default();
        let extracted = ExtractIconExW(PCWSTR(wide.as_ptr()), 0, Some(&mut hicon), None, 1);
        if extracted == 0 || hicon.is_invalid() {
            let mut shfi: SHFILEINFOW = zeroed();
            let res = SHGetFileInfoW(
                PCWSTR(wide.as_ptr()),
                Default::default(),
                Some(&mut shfi),
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            );
            if res == 0 || shfi.hIcon.is_invalid() {
                return None;
            }
            hicon = shfi.hIcon;
        }

        let mut icon_info: ICONINFO = zeroed();
        let ok = GetIconInfo(hicon, &mut icon_info).is_ok();
        let _ = DestroyIcon(hicon);
        if !ok {
            return None;
        }

        let hbm_color = icon_info.hbmColor;
        let hbm_mask = icon_info.hbmMask;

        let png_result = (|| -> Option<Vec<u8>> {
            let target_bm = if !hbm_color.is_invalid() {
                hbm_color
            } else {
                return None;
            };

            let mut bm: BITMAP = zeroed();
            if GetObjectW(
                HGDIOBJ(target_bm.0),
                size_of::<BITMAP>() as i32,
                Some(&mut bm as *mut _ as *mut _),
            ) == 0
            {
                return None;
            }

            let width = bm.bmWidth.max(0) as u32;
            let height = bm.bmHeight.max(0) as u32;
            if width == 0 || height == 0 || width > 512 || height > 512 {
                return None;
            }

            let hdc = CreateCompatibleDC(None);
            if hdc.is_invalid() {
                return None;
            }

            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width as i32,
                    biHeight: -(height as i32), // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..zeroed()
                },
                ..zeroed()
            };

            let mut bgra = vec![0u8; (width * height * 4) as usize];
            let lines = GetDIBits(
                hdc,
                target_bm,
                0,
                height,
                Some(bgra.as_mut_ptr() as *mut _),
                &mut bmi,
                DIB_RGB_COLORS,
            );

            // 若颜色位图全部 alpha == 0（老式无 alpha 通道图标），则从 mask 推导透明度
            let all_alpha_zero = bgra.as_chunks::<4>().0.iter().all(|px| px[3] == 0);
            if all_alpha_zero && !hbm_mask.is_invalid() {
                let mut mask_bgra = vec![0u8; (width * height * 4) as usize];
                let mask_lines = GetDIBits(
                    hdc,
                    hbm_mask,
                    0,
                    height,
                    Some(mask_bgra.as_mut_ptr() as *mut _),
                    &mut bmi,
                    DIB_RGB_COLORS,
                );
                if mask_lines > 0 {
                    for (px, mpx) in bgra
                        .as_chunks_mut::<4>()
                        .0
                        .iter_mut()
                        .zip(mask_bgra.as_chunks::<4>().0)
                    {
                        px[3] = if mpx[0] == 0 { 255 } else { 0 };
                    }
                } else {
                    for px in bgra.as_chunks_mut::<4>().0 {
                        px[3] = 255;
                    }
                }
            }

            let _ = DeleteDC(hdc);
            if lines == 0 {
                return None;
            }

            // BGRA -> RGBA
            for px in bgra.as_chunks_mut::<4>().0 {
                px.swap(0, 2);
            }

            encode_rgba_png(width, height, &bgra)
        })();

        if !hbm_color.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(hbm_color.0));
        }
        if !hbm_mask.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(hbm_mask.0));
        }

        png_result
    }
}

fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(rgba).ok()?;
    }
    Some(out)
}

#[cfg(target_os = "windows")]
fn populate_pe_version_info(exe_path: &Path, meta: &mut PeMetadata) {
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };
    use windows::core::PCWSTR;

    let wide = to_wide_null(exe_path);
    unsafe {
        let mut handle = 0u32;
        let size = GetFileVersionInfoSizeW(PCWSTR(wide.as_ptr()), Some(&mut handle));
        if size == 0 {
            return;
        }
        let mut buf = vec![0u8; size as usize];
        if GetFileVersionInfoW(
            PCWSTR(wide.as_ptr()),
            Some(0),
            size,
            buf.as_mut_ptr() as *mut _,
        )
        .is_err()
        {
            return;
        }

        // 查询语言代码页对
        let mut lang_cp_candidates: Vec<(u16, u16)> = Vec::new();
        let trans_query: Vec<u16> = "\\VarFileInfo\\Translation\0".encode_utf16().collect();
        let mut trans_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
        let mut trans_len: u32 = 0;
        if VerQueryValueW(
            buf.as_ptr() as *const _,
            PCWSTR(trans_query.as_ptr()),
            &mut trans_ptr,
            &mut trans_len,
        )
        .as_bool()
            && !trans_ptr.is_null()
            && trans_len >= 4
        {
            let pairs = (trans_len as usize) / 4;
            let slice = std::slice::from_raw_parts(trans_ptr as *const u16, pairs * 2);
            for chunk in slice.as_chunks::<2>().0 {
                lang_cp_candidates.push((chunk[0], chunk[1]));
            }
        }
        // 常见英文 Unicode 兜底
        lang_cp_candidates.push((0x0409, 0x04B0));
        lang_cp_candidates.push((0x0804, 0x04B0));

        let query_field = |field: &str| -> Option<String> {
            for &(lang, cp) in &lang_cp_candidates {
                let q: Vec<u16> = format!("\\StringFileInfo\\{lang:04x}{cp:04x}\\{field}\0")
                    .encode_utf16()
                    .collect();
                let mut val_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
                let mut val_len: u32 = 0;
                if VerQueryValueW(
                    buf.as_ptr() as *const _,
                    PCWSTR(q.as_ptr()),
                    &mut val_ptr,
                    &mut val_len,
                )
                .as_bool()
                    && !val_ptr.is_null()
                    && val_len > 0
                {
                    let slice = std::slice::from_raw_parts(val_ptr as *const u16, val_len as usize);
                    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
                    let text = String::from_utf16_lossy(&slice[..end]).trim().to_string();
                    if !text.is_empty() {
                        return Some(text);
                    }
                }
            }
            None
        };

        meta.file_description = query_field("FileDescription");
        meta.product_name = query_field("ProductName");
        meta.file_version = query_field("FileVersion");
        meta.company_name = query_field("CompanyName");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn extracts_and_caches_real_windows_exe_icon_and_version() {
        let tmp = TempDir::new().unwrap();
        let target_exe = [
            Path::new(r"C:\Program Files\Everything\Everything.exe"),
            Path::new(r"C:\Windows\System32\notepad.exe"),
        ]
        .into_iter()
        .find(|p| p.is_file())
        .expect("Windows 环境至少应存在 notepad.exe");

        let root = target_exe.parent().unwrap();
        let meta1 = extract_or_load_pe_metadata(target_exe, root, tmp.path());
        assert!(
            meta1
                .icon_data_url
                .as_deref()
                .is_some_and(|u| u.starts_with("data:image/png;base64,")),
            "应成功提取真实 EXE 的 PNG Data URL 图标"
        );
        let cache_file = PathBuf::from(meta1.icon_cache_path.as_ref().unwrap());
        assert!(cache_file.is_file(), "图标应落盘缓存至私有缓存目录");
        assert!(
            meta1.file_version.is_some() || meta1.product_name.is_some(),
            "应提取出 PE 版本或产品名称元数据"
        );

        // 第二次应直接命中已有缓存文件
        let meta2 = extract_or_load_pe_metadata(target_exe, root, tmp.path());
        assert_eq!(meta1.icon_cache_path, meta2.icon_cache_path);
        assert_eq!(meta1.icon_data_url, meta2.icon_data_url);
    }
}
