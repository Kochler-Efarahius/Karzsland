---
id: 29
date: 2026-12-09
status: accepted
superseded-by:
---

# 29 · 用户数据移出 data/ 平级目录

> 一句话用途：定用户数据平级 用户数据_user/（KARZS_USER_DIR），data/ 纯只读。

## 决定

**用户数据移出 data/**：平级 `用户数据_user/`（KARZS_USER_DIR）；data/ 纯官方只读无例外

## 理由

消除「只读目录里有可写库」的语义矛盾

## 放弃的方案

留 data/user/、进 %APPDATA%

## 修订记录（2026-12-20）

- 被 #127 修订：目录名由 `用户数据_user` 改为 `userdata`，旧名目录存在则沿用、不迁移；开发机在 `local/userdata/`，安装版在 `%LOCALAPPDATA%\Karzsland\userdata`；`data/` 纯只读无例外的口径不变。

