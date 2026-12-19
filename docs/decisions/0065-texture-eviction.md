---
id: 65
date: 2026-12-11
status: accepted
superseded-by:
---

# 65 · 首页纹理离页驱逐

> 一句话用途：定首页轮播纹理离页驱逐（kz-media evict 前缀）。

## 决定

**首页轮播纹理离页驱逐（需求方「嘻嘻」方案）**：kz-media `evict_icons_prefixed("home:"/"homeg:")`（icons 缓存驱逐 + failed 判死集 + in-flight pending 判死 guard）+ app.rs 离页一次制钩子（`route.current != Home` 时驱逐一次——首页只出不进 #56 ⇒ 轮播图一次性使用）；日常常驻口径 = 功能页私有 116MB，首页用完跳走也回落此口径（213→116 差值 97MB = 卸载净收益）

## 理由

需求方看 T23 内存拆账后拍板；卡牌库 grid 池分毫不碰（需求方批注红线）

## 放弃的方案

纹理半载调优（T23 选项 B/C）、接受 213MB 常驻

