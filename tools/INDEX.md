# tools/ · 工具脚本

> 一句话用途：入库的开发与校验脚本，按类分子文件夹；每个脚本独立可跑：`powershell -NoProfile -ExecutionPolicy Bypass -File <脚本路径>`。

## 结构图（本目录）

```
tools/
├── INDEX.md    本文件
├── check/      入库前检查：check_sync.ps1（禁用路径 / 个人数据 / 大文件 / 疑似密钥 / 本机路径）、
│               check_repo.py（预算 / 断链 / 锚点 / 占位符 / 命名 / 骨架 / 决策目录）
├── release/    生成发行包（build-release.cmd / release.ps1 / karzsland.iss），产物落 ../local/dist/
│               release.ps1 在 PowerShell 5.1 与 7 均可运行；build-release.cmd 双击入口自动选版本
│               （有 pwsh.exe 用 7，否则回退 powershell.exe 5.1，均带 -ExecutionPolicy Bypass）；
│               安装包编译器与中文语言包三级取值 = 参数 → 环境变量 KZ_INNO_COMPILER / KZ_INNO_CHINESE_ISL →
│               local/machine.json 的 paths（键目见本机 local/machine.md，不入库）；-PrintConfig 只打印解析结果不构建
├── data/       字体子集（subset_fonts.py）与卡图容器（webp_containerize.py）
├── perf/       Release 性能探针（perf_build.py / perf_run.py）
└── git/        本机工作流三件：创建桌面快捷方式（「卡兹大陆」）/ 创建上传快捷方式（「卡兹大陆-上传」）/
                手动上传（add + commit + push 到 GitHub，决策 #107）
```

## 简要说明

- 历史一次性脚本（F11 截图链 shot55–59v3、媒体比较 perf_assets.py / perf_fonts.py）已于 2026-12-19 重构批 3 移入 ../archive/2026-12-19-restructure/scripts/，仅留档不维护；早期性能实验方法见 ../archive/2026-12-19-restructure/acceptance/m02-home-shell/（P0-性能基线、P1-资源压缩实验，本机不入库）。
- 根目录的 `启动卡兹大陆.bat` / `上传卡兹大陆.bat` 是 `git/` 里两个创建快捷方式脚本的双击入口产物，属**本机文件不入库**（决策 #51，本地保留）。
