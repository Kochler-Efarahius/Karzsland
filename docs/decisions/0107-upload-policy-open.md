---
id: 107
date: 2026-12-16
status: accepted
superseded-by:
---

# 107 · 上传口径放开自动推送

> 一句话用途：定 agent 收尾自动 commit+push，取代 #46⑧、修订 #51⑤。

## 决定

**上传口径放开：取消「agent 不代 commit / 手动存档不 push」限制（取代 #46⑧，修订 #51⑤ 执行层）**——①agent 任务收尾自行 commit + `git push origin main`，不再等需求方手动存档；落地时本地 main 领先远端 40 提交，随切换一并补推（积压 M7 批次 T53–T62 + T66 先行原样存档为独立 commit）。②手动提交器升级为上传器：`提交卡兹大陆.bat` → `上传卡兹大陆.bat`、`手动提交_manual-commit.ps1` → `手动上传_manual-push.ps1`（add + commit + push；工作区干净也补推积压；push 失败不回滚本地提交、修复后重试即可）、桌面「卡兹大陆-提交」→「卡兹大陆-上传」（重建脚本改名 `创建上传快捷方式_create-push-shortcut.ps1`）。③不入库红线不变：`用户数据_user/`、截图取证、`.idea/`、本机 bat、卡图容器（#51/#52/#29）。④git 不在 PATH 时回退（路径见本机路径表 `paths.git`）；ps1 设 UTF-8 输出编码防中文仓库路径乱码。

> 2026-12-19 仓库重构：本条正文中的本机路径已改写为本机路径表键引用，其余文字未动。

## 理由

需求方 2026-12-16 指示「取消 git 上传的限制，让 agent 完成任务后能自动上传；把目前的快捷方式换成上传到 GitHub（桌面和文件夹内）」。

## 放弃的方案

保留手动存档（agent 汇报后等双击——40 提交积压未推即其代价）；只 commit 不 push 的半自动中间态；agent 每次上传前问需求方（每轮多一次打断）

## 修订记录（2026-12-20）

- 被 #121 修订：②脚本现名与位置为 `tools/git/manual_push.ps1` 与 `make_push_shortcut.ps1`（脚本归 `tools/` 五类、英文文件名）；③不入库红线扩为三区整目录（plan / archive / local，见 #121），原列条目并入其中。①自动 commit + push 口径不变。

