---
schema: agy-steps/v1
kind: segment
id: "6.3"
step: 6
title: 发版流水线NSIS真机终验与GitHub首次Release发布
status: planned
status_label: 待开工
summary: 补齐版本核验、更新清单与校验和生成脚本、NSIS 安装包一键构建脚本及 GitHub Actions 自动发版工作流，完成 v0.2.0 安装包静默安装/卸载冒烟测试、多视角高 DPI 真机审图与 WM_CLOSE 终验，合入主干并发布首个 GitHub Release 且实测真实远端发现与下载闭环
---

# 6.3 发版流水线、NSIS 真机终验与 GitHub 首次 Release 发布

> 状态：**⬜ 待开工**（2026-12-30 已立案）｜ 上级：[步骤 6：NSIS 安装包与 GitHub 自动更新发布体系](../README.md)

## 计划

本段完成从工程交付到线上发布的全链路收尾：编写标准化发版脚本（校验版本同步、自动解析 `CHANGELOG.md` 生成 `latest.json`/`beta.json` 与 `SHA256SUMS.txt`）、一键 NSIS 安装包构建脚本与 `.github/workflows/release.yml`；升级版本号至 `0.2.0`，构建正式 NSIS 中文双模式安装包并执行静默安装/卸载冒烟测试，扩展多视角真机验收脚本完成三主题与更新设置/更新对话框高 DPI 审图和 `WM_CLOSE` 零残留终验；最终完成步骤 6 全段收官合入 `main`、推送代码与标签 `v0.2.0`、在 GitHub 发布首个 Release 并实测真实客户端检查与下载校验闭环。

## 结果

尚未开工（2026-12-30 已立案）。

## 任务与记录

| 编号 | 打算做什么 | 结果 |
|---|---|---|
| 6.3.1 | 编写项目级 `/release` 发版 Skill（支持用户指定版本号与项目令牌发布）、`.env.release.example`、`CHANGELOG.md`、`scripts/release.mjs`、`scripts/build-installer.ps1`、`scripts/publish-release.ps1` 与 `.github/workflows/release.yml` 并更新 `README.md` | 尚未开工 |
| 6.3.2 | 升级版本至 `0.2.0`，构建正式 NSIS 安装包与便携版，完成静默安装/卸载冒烟测试与多视角真机审图及 `WM_CLOSE` 终验 | 尚未开工 |
| 6.3.3 | 收官合入主干并推送，打标 `v0.2.0` 发布首个 GitHub Release 到 `okzkx/app-platform`，实测远端更新发现与下载校验闭环 | 尚未开工 |

## 详细材料

- [施工计划：NSIS安装包与GitHub自动更新发布体系](../施工计划：NSIS安装包与GitHub自动更新发布体系.md)
- [步骤 6：NSIS 安装包与 GitHub 自动更新发布体系](../README.md)
