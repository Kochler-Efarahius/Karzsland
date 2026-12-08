# 脚本_scripts/ · 启动与同步脚本（占位）

规划收录：

| 脚本 | 说明 |
|---|---|
| `run.ps1` | 启动工作台：release exe（或 cargo run）→ 127.0.0.1:8787（占用自增）→ 探活 → Edge 应用窗；已有实例直接复用 |
| `启动工作台.bat` | run.ps1 的双击入口 |
| `sync_github.ps1` | 推送 GitHub 前四道闸门：禁用路径 / 个人数据 / 单文件体积（50MB）/ 密钥扫描（移植自旧库 07_开发/tools/sync_github.ps1） |
