---
schema: agy-steps/v1
kind: segment
id: "6.1"
step: 6
title: NSIS规范安装包与纯Rust自动更新引擎
status: planned
status_label: 待开工
summary: 补齐符合 Tauri 规范的 NSIS 简体中文双模式配置与纯 Rust 无头 CLI，并在零耦合核心层落地参考 Argus 的多线路断点续传、SHA-256 校验、私有仓库安全鉴权与 UAC 取消容错安装引擎，为 6.2 界面交互与 6.3 正式发版打好底座；本段不改前端 UI 且不发布远端 Release
---

# 6.1 NSIS 规范安装包与纯 Rust 自动更新引擎

> 状态：**⬜ 待开工**（2026-12-30 已立案）｜ 上级：[步骤 6：NSIS 安装包与 GitHub 自动更新发布体系](../README.md)

## 计划

本段先打稳底层交付与更新引擎：一方面补全 `tauri.conf.json` 的 NSIS 中文 `both` 安装规范、架构守卫与独立纯 Rust 无头 CLI；另一方面参考 `Ray-lea/Argus` 在纯 Rust 核心层实现完整的自动更新状态机、多源路由、断点续传下载、SHA-256 校验、跨重启缓存和 UAC 取消零重复弹窗安装拉起，并接通 Tauri 薄命令、实时进度事件与托盘更新入口。本段不改 React 界面，也不修改版本号或推送 GitHub Release。

## 结果

尚未开工（2026-12-30 已立案）。

## 任务与记录

| 编号 | 打算做什么 | 结果 |
|---|---|---|
| 6.1.1 | 配置 NSIS 简体中文与 `both` 安装模式、扩展 `check-arch.mjs` 守护，并新增纯 Rust 无头 CLI（`app-platform-cli`） | 尚未开工 |
| 6.1.2 | 在纯 Rust 核心层落地更新数据模型、偏好扩展（向后兼容）、多源路由（直连/加速代理/API 与私有仓库安全鉴权）与通道版本过滤 | 尚未开工 |
| 6.1.3 | 实现 Range 断点续传下载器、SHA-256 校验、跨重启 `pending.json` 缓存、便携/安装态识别、后台定时检查与 UAC 容错安装拉起 | 尚未开工 |
| 6.1.4 | 接通 `AppPlatformService`、Tauri 薄命令、`ap://update-status` 事件、托盘更新入口与本地模拟 HTTP 端到端单测/集成测试 | 尚未开工 |

## 详细材料

- [施工计划：NSIS安装包与GitHub自动更新发布体系](../施工计划：NSIS安装包与GitHub自动更新发布体系.md)
- [步骤 6：NSIS 安装包与 GitHub 自动更新发布体系](../README.md)
