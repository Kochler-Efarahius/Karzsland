---
id: 122
date: 2026-12-19
status: accepted
superseded-by:
---

# 122 · 英文化范围与发行契约

> 一句话用途：定英文化范围 = 仓库与发行契约一并英文化：data 子目录、用户数据目录、安装脚本与 tools 布局。

## 决定

- 仓库全英文且发行契约一并英文化：`data/` 两个子目录改名 `data/official/`、`data/ai-index/`，读取路径与测试同步；旧版程序读不了新 `data/`，回退必须用旧版发行包整体回退。
- 用户数据目录改 `userdata`；旧目录沿用、不迁移的规则见 #127。
- 安装脚本加 `[InstallDelete]` 清 `{app}\data` 与 `{app}\assets`，覆盖升级不留旧中文子目录。
- 首装默认目录改为算法：跳过系统盘，取第一个可用的固定盘根目录下的 `Karzsland` 目录，不可用时回退用户程序目录（`{localappdata}\Programs\Karzsland`）；不再硬性要求某个盘符。
- 发行脚本兼容 PowerShell 5.1（5.1 与 7 均可运行）；脚本归 `tools/` 五类（check / release / data / perf / git）并取英文文件名。
- 发行产物落 `local/dist/`（不入 git）；生成入口 = `tools/release/build-release.cmd`（双击，本机有 PowerShell 7 用 7，没有回退 5.1）。

## 理由

agent 与工具链对非 ASCII 路径的处理坑反复发生；发行包布局是 `exe/data/` 的一部分，仓库英文而契约中文会留下两套命名长期并存，文档与脚本要永久维护旧名映射。

## 放弃的方案

- 仓库全英文但发行契约不动：两套命名长期并存，文档与脚本要维护旧名映射。
- 仓库根保留中文目录：agent 与工具链对非 ASCII 路径的处理坑持续存在。
- 安装目录硬性要求固定盘符：换一台盘符布局不同的机器即失效（#119 的旧口径，本条改为算法）。

## 落地情况

data 改名、`userdata` 解析与 `[InstallDelete]` = 8f755c3；发行脚本 5.1 兼容、重打发行包与四场景实测 = 3f57e5d；脚本归 `tools/` 五类并改英文名 = 67610bc；发行产物落 `local/dist/` = dd4953f。
