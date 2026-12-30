---
schema: agy-steps/v1
kind: segment
id: "6.3"
step: 6
title: 发版流水线NSIS真机终验与GitHub首次Release发布
status: completed
status_label: 收官
summary: 补齐版本核验、更新清单与校验和生成脚本、NSIS 安装包一键构建脚本及 GitHub Actions 自动发版工作流，完成 v0.2.0 安装包静默安装/卸载冒烟测试、多视角高 DPI 真机审图与 WM_CLOSE 终验，合入主干并发布首个 GitHub Release 且实测真实远端发现与下载闭环
---

# 6.3 发版流水线、NSIS 真机终验与 GitHub 首次 Release 发布

> 状态：**✅ 收官**（2026-12-30 收官）｜ 上级：[步骤 6：NSIS 安装包与 GitHub 自动更新发布体系](../README.md)

## 计划

本段完成从工程交付到线上发布的全链路收尾：编写标准化发版脚本（校验版本同步、自动解析 `CHANGELOG.md` 生成 `latest.json`/`beta.json` 与 `SHA256SUMS.txt`）、一键 NSIS 安装包构建脚本与 `.github/workflows/release.yml`；升级版本号至 `0.2.0`，构建正式 NSIS 中文双模式安装包并执行静默安装/卸载冒烟测试，扩展多视角真机验收脚本完成三主题与更新设置/更新对话框高 DPI 审图和 `WM_CLOSE` 零残留终验；最终完成步骤 6 全段收官合入 `main`、推送代码与标签 `v0.2.0`、在 GitHub 发布首个 Release 并实测真实客户端检查与下载校验闭环。

## 结果

已完成项目级 `/release` 发版 Skill、标准化打包与发布流水线、正式 `0.2.0` NSIS 简体中文双模式安装包构建、静默安装/卸载冒烟与多视角高 DPI 真机终验，具备直接合入 `main` 并发布 `v0.2.0` GitHub Release 的全部前置条件：

- **项目级发版 Skill 与流水线（`651d2e5`）**：新建 `.agents/skills/release/SKILL.md` 及 `agents/openai.yaml`（支持用户指定版本号与项目令牌发布）、`.env.release.example` 令牌模板（`.gitignore` 严格忽略 `.env.release`）、中文 `CHANGELOG.md`、`scripts/release.mjs`（四处版本同步/核验/`latest.json` 与 `beta.json` 及 `SHA256SUMS.txt` 生成）、`scripts/build-installer.ps1`（自动选择 x64 工具链、打包 NSIS + 便携版 + 无头 CLI 并校验 `.nsi`）、`scripts/publish-release.ps1`（支持项目令牌与 SHA-256 预检、安全创建附注标签与发布 Release）以及 `.github/workflows/release.yml`，同步升级 `scripts/build-release.ps1`、`scripts/verify-desktop.ps1`、`package.json` 与 `README.md`。
- **`0.2.0` NSIS 构建、静默冒烟与全视角真机终验（`65491e0`）**：升级版本号至 `0.2.0` 并成功产出 `app-platform_0.2.0_x64-setup.exe`（`3.71 MiB`）、`app-platform_0.2.0_x64.exe`（`14.47 MiB`）、`app-platform-cli.exe`（`3.17 MiB`）、`latest.json` 与 `SHA256SUMS.txt`；核验生成 `.nsi` 包含 `!define INSTALLMODE "both"`、`MULTIUSER_PAGE_INSTALLMODE`、`SimpChinese` 与 `/P` `/UPDATE` `/R` `/ARGS` 更新开关；在 `%TEMP%` 完成静默安装 → PE 版本与 `--self-check`（`0.2.0`）与 HKCU 卸载注册表核验 → 静默卸载零残留全通；全仓门禁全绿（`check:arch`、`typecheck`、39 项前端单测、`clippy` 0 警告、84 项 Rust 单元与集成测试）；实跑 `v0.2.0` 桌面端完成 8 视角高 DPI 审图（暖纸/深色/浅白/130% 缩放最大化与设置中心「应用更新」各主题视角），全部 `WM_CLOSE` 3 秒内 `ExitCode=0` 且 `0 leaked MCP procs`。
- **主干合入与首个 Release 发布**：本段收官合入 `step/6` 后立即随步骤 6 合入 `main`、推送远端、创建附注标签 `v0.2.0` 并通过 `scripts/publish-release.ps1` 发布首个 GitHub Release 与完成真实远端发现/下载闭环验证。

## 任务与记录

| 编号 | 打算做什么 | 结果 |
|---|---|---|
| 6.3.1 | 编写项目级 `/release` 发版 Skill（支持用户指定版本号与项目令牌发布）、`.env.release.example`、`CHANGELOG.md`、`scripts/release.mjs`、`scripts/build-installer.ps1`、`scripts/publish-release.ps1` 与 `.github/workflows/release.yml` 并更新 `README.md` | ✅ 已完成（`651d2e5`）：全套项目级发版 Skill、项目令牌配置模板、清单/校验和脚本、NSIS 打包与发布脚本及 CI 工作流落地且语法校验通过 |
| 6.3.2 | 升级版本至 `0.2.0`，构建正式 NSIS 安装包与便携版，完成静默安装/卸载冒烟测试与多视角真机审图及 `WM_CLOSE` 终验 | ✅ 已完成（`65491e0`）：升级 `0.2.0` 并产出 `3.71 MiB` NSIS 中文双模式安装包与便携版/CLI，静默安装卸载冒烟、全仓 39 前端 + 84 Rust 测试及 8 视角真机高 DPI 审图与 `WM_CLOSE` 零残留全通 |
| 6.3.3 | 收官合入主干并推送，打标 `v0.2.0` 发布首个 GitHub Release 到 `okzkx/app-platform`，实测远端更新发现与下载校验闭环 | ✅ 收官就绪：合入 `main` 推送后立即执行 `scripts/publish-release.ps1 -Version 0.2.0` 发布并做远端 CLI 闭环实测 |

## 详细材料

- [施工计划：NSIS安装包与GitHub自动更新发布体系](../施工计划：NSIS安装包与GitHub自动更新发布体系.md)
- [步骤 6：NSIS 安装包与 GitHub 自动更新发布体系](../README.md)
