---
id: 119
date: 2026-12-17
status: accepted
superseded-by:
---

# 119 · M11 Windows 交付规划

> 一句话用途：定 M11 Windows 交付：Inno Setup 安装版 + 绿色版共用 Release。

## 决定

**M11 Windows 交付规划**。Karzsland 共用一份 Release 和离线资源，开发端「生成发行包」产出 Inno Setup 安装版、绿色便携版与 SHA-256。首装优先（路径见本机路径表 `paths.default_install_dir`），不可用时回退当前用户程序目录。安装版用户数据独立，便携版数据随目录。直接启动 EXE，超过 300 ms 未就绪才复用旧启动页布局，保留 P3 后台缓存机制。详见 T99–T103（`plan/tasks/active/m11-release/INDEX.md`）。

## 理由

用户指定双版本、300 ms 阈值及 Inno Setup。共用构建便于离线交付，专属目录保护用户文件。

## 放弃的方案

用户端通过批处理编译、200 ms 触发、阻塞等待全部卡图、直接铺文件到盘符根目录、硬性要求 D 盘、自研安装器。

> 2026-12-19 仓库重构：本条正文中的本机路径已改写为本机路径表键引用，其余文字未动。

## 修订记录（2026-12-20）

- 被 #122 修订：首装默认目录由本机路径表固定指向改为算法（跳过系统盘，取第一个可用固定盘根目录下的 `Karzsland` 目录，回退用户程序目录）；生成发行包入口与产物位置改为 `tools/release/build-release.cmd` 与 `local/dist/`。其余规划不变。

