//! 纯 Rust 自动更新端到端集成测试（基于本地 TcpListener 模拟服务器，验证发现、断点续传、SHA-256 校验、跨重启缓存与私有 API 鉴权）。

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use app_platform::model::{AppPreferences, UpdateChannel};
use app_platform::updater::{
    UpdateManager, UpdatePhase, UpdaterEndpointOverride, parse_changelog_markdown, sha256_hex,
};
use tempfile::TempDir;

/// 在本地回环启动一个最小 HTTP/1.1 模拟更新服务器，支持 `/latest.json` 与 `/setup.exe`（含 Range 206 与首请求故意断流）。
fn spawn_mock_update_server(
    version: String,
    payload: Vec<u8>,
    advertised_sha256: String,
    drop_first_after: Option<usize>,
) -> (String, Arc<AtomicUsize>, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let base = format!("http://{addr}");
    let base_for_srv = base.clone();
    let download_hits = Arc::new(AtomicUsize::new(0));
    let hits_for_srv = Arc::clone(&download_hits);

    let handle = thread::spawn(move || {
        // 最多处理 8 个短连接即可完成全部断言，避免后台线程常驻阻塞
        for _ in 0..8 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut req_buf = [0u8; 4096];
            let Ok(n) = stream.read(&mut req_buf) else {
                continue;
            };
            let req_text = String::from_utf8_lossy(&req_buf[..n]);
            let first_line = req_text.lines().next().unwrap_or("");
            let path = first_line.split_whitespace().nth(1).unwrap_or("/");

            if path == "/quit" {
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                break;
            }

            if path == "/latest.json" {
                let body = serde_json::json!({
                    "version": version,
                    "pub_date": "2026-12-30T12:00:00Z",
                    "releases": [
                        {
                            "version": version,
                            "date": "2026-12-30",
                            "notes": "### 新功能\n- 模拟测试版本自动发现与断点续传"
                        }
                    ],
                    "platforms": {
                        "windows-x86_64-nsis": {
                            "url": format!("{base_for_srv}/setup.exe"),
                            "sha256": advertised_sha256,
                            "size": payload.len(),
                            "filename": format!("app-platform_{version}_x64-setup.exe")
                        }
                    }
                })
                .to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
                continue;
            }

            if path == "/setup.exe" {
                let hit_idx = hits_for_srv.fetch_add(1, Ordering::SeqCst);
                let range_start = req_text
                    .lines()
                    .find_map(|line| {
                        let lower = line.to_ascii_lowercase();
                        lower.strip_prefix("range: bytes=").and_then(|rest| {
                            rest.trim().strip_suffix('-').and_then(|s| s.parse::<usize>().ok())
                        })
                    });

                let total = payload.len();
                if let Some(start) = range_start
                    && start < total
                {
                    let slice = &payload[start..];
                    let hdr = format!(
                        "HTTP/1.1 206 Partial Content\r\nETag: \"mock-etag-v1\"\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        start,
                        total - 1,
                        total,
                        slice.len()
                    );
                    let _ = stream.write_all(hdr.as_bytes());
                    let _ = stream.write_all(slice);
                } else if hit_idx == 0
                    && let Some(cut) = drop_first_after
                {
                    // 故意先发前半截并断连，验证客户端写入断点缓存后二次请求用 Range 206 续传
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nETag: \"mock-etag-v1\"\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
                    );
                    let _ = stream.write_all(hdr.as_bytes());
                    let _ = stream.write_all(&payload[..cut.min(total)]);
                    // 直接 drop stream 模拟网络中断
                } else {
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nETag: \"mock-etag-v1\"\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
                    );
                    let _ = stream.write_all(hdr.as_bytes());
                    let _ = stream.write_all(&payload);
                }
            }
        }
    });

    (base, download_hits, handle)
}

#[test]
fn end_to_end_discovery_resumable_download_verify_restore_and_post_upgrade_cleanup() {
    let payload: Vec<u8> = (0..(96 * 1024)).map(|i| ((i * 31 + 7) % 251) as u8).collect();
    let expected_sha = sha256_hex(&payload);
    let (base, hits, srv) = spawn_mock_update_server(
        "0.2.0".to_string(),
        payload.clone(),
        expected_sha.clone(),
        Some(40 * 1024),
    );

    let tmp = TempDir::new().unwrap();
    let data_dir = tmp.path().to_path_buf();
    let mgr = UpdateManager::with_version(data_dir.clone(), "0.1.0".to_string(), false);
    mgr.set_endpoint_override(UpdaterEndpointOverride {
        manifest_url: Some(format!("{base}/latest.json")),
        api_base: None,
        allow_http: true,
    });

    let prefs = AppPreferences::default();

    // 1. 首次检查仅发现不自动下载 -> Available
    let st1 = mgr.check_now(&prefs, Some(false));
    assert_eq!(st1.state, UpdatePhase::Available);
    assert_eq!(st1.version.as_deref(), Some("0.2.0"));
    assert_eq!(st1.releases.len(), 1);

    // 2. 第一次下载在 40 KiB 处断流 -> Error，但本地保留 update-download.part 断点
    let err = mgr.download_now(&prefs);
    assert!(err.is_err());
    assert!(data_dir.join("update-download.part").is_file());
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    // 3. 第二次下载自动带 Range 206 续传并完成 SHA-256 校验 -> Ready，清理 .part
    let st2 = mgr.download_now(&prefs).unwrap();
    assert_eq!(st2.state, UpdatePhase::Ready);
    assert!(st2.verified);
    assert_eq!(st2.sha256.as_deref(), Some(expected_sha.as_str()));
    assert_eq!(st2.received, payload.len() as u64);
    assert_eq!(hits.load(Ordering::SeqCst), 2);
    assert!(!data_dir.join("update-download.part").exists());
    assert!(data_dir.join("updates/pending.json").is_file());

    // 4. 模拟应用重启：全新 UpdateManager 实例从磁盘恢复并复验缓存 -> Ready
    let mgr_restarted = UpdateManager::with_version(data_dir.clone(), "0.1.0".to_string(), false);
    let restored = mgr_restarted.restore_pending(UpdateChannel::Stable);
    assert_eq!(restored.state, UpdatePhase::Ready);
    assert_eq!(restored.version.as_deref(), Some("0.2.0"));
    assert!(restored.verified);

    // 5. 模拟完成安装升级到 v0.2.0 后重启：自动清理 updates 缓存目录
    let mgr_upgraded = UpdateManager::with_version(data_dir.clone(), "0.2.0".to_string(), false);
    let after_upgrade = mgr_upgraded.restore_pending(UpdateChannel::Stable);
    assert_eq!(after_upgrade.state, UpdatePhase::Idle);
    assert!(!data_dir.join("updates").exists());

    // 优雅关闭本地测试服务器
    let _ = ureq::get(&format!("{base}/quit")).call();
    let _ = srv.join();
}

#[test]
fn rejects_tampered_installer_sha256_and_never_marks_ready() {
    let payload = b"MZ-fake-nsis-payload-bytes-for-tamper-check".to_vec();
    let wrong_sha = "0".repeat(64);
    let (base, _hits, srv) =
        spawn_mock_update_server("0.2.0".to_string(), payload, wrong_sha, None);

    let tmp = TempDir::new().unwrap();
    let mgr = UpdateManager::with_version(tmp.path().to_path_buf(), "0.1.0".to_string(), false);
    mgr.set_endpoint_override(UpdaterEndpointOverride {
        manifest_url: Some(format!("{base}/latest.json")),
        api_base: None,
        allow_http: true,
    });

    let st = mgr.check_now(&AppPreferences::default(), Some(true));
    assert_eq!(st.state, UpdatePhase::Error);
    assert!(!st.verified);
    assert!(
        st.error
            .as_deref()
            .unwrap_or("")
            .contains("SHA-256")
    );
    assert!(!tmp.path().join("updates/pending.json").exists());

    let _ = ureq::get(&format!("{base}/quit")).call();
    let _ = srv.join();
}

#[test]
fn github_api_mock_handles_private_bearer_auth_and_changelog_parsing() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let base = format!("http://{addr}");
    let payload = b"MZ-private-release-binary".to_vec();
    let payload_sha = sha256_hex(&payload);
    let payload_for_srv = payload.clone();
    let sha_for_srv = payload_sha.clone();
    let base_for_srv = base.clone();

    let srv = thread::spawn(move || {
        for _ in 0..5 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut buf = [0u8; 4096];
            let Ok(n) = stream.read(&mut buf) else { continue };
            let req = String::from_utf8_lossy(&buf[..n]);
            let path = req.lines().next().unwrap_or("").split_whitespace().nth(1).unwrap_or("/");

            if path == "/quit" {
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                break;
            }
            // 私有仓库模拟：必须携带 Bearer secret_test_token 才返回 200
            let has_auth = req
                .lines()
                .any(|l| l.to_ascii_lowercase().starts_with("authorization: bearer secret_test_token"));
            if !has_auth {
                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                continue;
            }

            if path.starts_with("/repos/okzkx/app-platform/releases") {
                let body = serde_json::json!([
                    {
                        "tag_name": "v0.2.0",
                        "draft": false,
                        "prerelease": false,
                        "published_at": "2026-12-30T12:00:00Z",
                        "html_url": "https://github.com/okzkx/app-platform/releases/tag/v0.2.0",
                        "body": "### 新功能\n- 私有 Release API 鉴权下载",
                        "assets": [
                            {
                                "name": "app-platform_0.2.0_x64-setup.exe",
                                "size": payload_for_srv.len(),
                                "url": format!("{base_for_srv}/assets/101"),
                                "browser_download_url": format!("{base_for_srv}/browser/setup.exe")
                            },
                            {
                                "name": "SHA256SUMS.txt",
                                "size": 120,
                                "url": format!("{base_for_srv}/assets/102")
                            }
                        ]
                    }
                ])
                .to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            } else if path == "/assets/102" {
                let body = format!("{sha_for_srv}  app-platform_0.2.0_x64-setup.exe\n");
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            } else if path == "/assets/101" {
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload_for_srv.len()
                );
                let _ = stream.write_all(hdr.as_bytes());
                let _ = stream.write_all(&payload_for_srv);
            }
        }
    });

    let tmp = TempDir::new().unwrap();
    let mgr = UpdateManager::with_version(tmp.path().to_path_buf(), "0.1.0".to_string(), false);
    mgr.save_token("secret_test_token").unwrap();
    assert!(mgr.auth_status().has_token);

    mgr.set_endpoint_override(UpdaterEndpointOverride {
        manifest_url: None,
        api_base: Some(base.clone()),
        allow_http: true,
    });

    let st = mgr.check_now(&AppPreferences::default(), Some(true));
    assert_eq!(st.state, UpdatePhase::Ready);
    assert!(st.verified);
    assert_eq!(st.sha256.as_deref(), Some(payload_sha.as_str()));

    // 同时核验 CHANGELOG 解析
    let md = "# 更新日志\n\n## [0.2.0] - 2026-12-30\n\n### 新功能\n- NSIS 安装包\n\n## [0.1.0] - 2026-12-27\n\n- 初始版本\n";
    let parsed = parse_changelog_markdown(md);
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].version, "0.2.0");
    assert_eq!(parsed[0].date, "2026-12-30");
    assert_eq!(parsed[1].version, "0.1.0");

    let _ = ureq::get(&format!("{base}/quit")).call();
    let _ = srv.join();
}
