---
id: 134
date: 2026-12-19
status: accepted
superseded-by:
---

# 134 · 本机配置不入库

> 一句话用途：定入库内容不写本机绝对路径，本机专属配置放不入库的 local/machine.json。

## 决定

- 入库内容（文档、脚本、代码注释）不写本机绝对路径 / 盘符 / 用户名；确需引用时写「（路径见本机路径表 `paths.<键>`）」。
- 本机专属配置放不入库的 `local/machine.json`：`paths` 键值 + `deny_patterns`（上传前校验的附加拦截正则）；新增键同步登记进 `local/machine.md`（键名与用途）。
- 脚本取值三级：命令行参数 → 环境变量 → machine.json；三者都没有就明确报错并提示该填哪个键。
- 上传前校验加载 machine.json 的本机附加规则；文件不存在则跳过加载，CI 克隆不受影响。
- 已覆盖：`tools/data/` 两个脚本、`tools/release/release.ps1`、`tools/git/` 上传相关两个脚本、`tools/check/check_sync.ps1`。

## 理由

入库文档写本机绝对路径 = 公开仓泄露本机结构，且 CI 克隆后路径无效；只靠环境变量则散落、无集中登记、换机器必漏。

## 放弃的方案

- 继续允许入库文档写本机绝对路径：公开仓泄露本机结构，CI 克隆后路径无效。
- 只靠环境变量：散落、无集中登记、无法按机器附加拦截规则。
- `.env` 文件：无键索引与附加规则能力，格式约定面向密钥而非路径表。

## 落地情况

本机配置统一（machine.json + tools 五脚本 + check_sync 附加规则）= c3ada0c；release.ps1 编译器与语言包改三级取值 = 80a3e19。
