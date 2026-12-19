---
id: 18
date: 2026-12-09
status: accepted
superseded-by:
---

# 18 · 字体 = 构建期子集 + 系统兜底

> 一句话用途：定字体构建期 pyftsubset 子集化，运行时系统字体兜底。

## 决定

字体加载 = 构建期 pyftsubset 子集（cards.jsonl 全字符集 + ASCII + 常用标点，随库提交附 OFL）+ 运行时系统字体兜底

## 理由

3×20MB 全量常驻伤启动与内存

## 放弃的方案

全量 TTF 常驻、仅系统字体

