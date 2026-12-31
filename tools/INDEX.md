# tools/ · 工具脚本

> 一句话用途：入库的开发与校验脚本；每个脚本独立可跑：`powershell -NoProfile -ExecutionPolicy Bypass -File <脚本路径>`。

## 结构图（本目录）

```
tools/
├── INDEX.md    本文件
├── check/      入库前检查：check_sync.ps1（禁用路径/个人数据/大文件/疑似密钥/本机路径）、
│               check_repo.py（预算/断链/锚点/占位符/命名/骨架/决策目录）
├── release/    发行包（build-release.cmd 双击入口自动选 PS5.1/7；release.ps1；karzsland.iss），产物落 ../local/dist/；
│               Inno 编译器与中文语言包三级取值＝参数→环境变量 KZ_INNO_*→local/machine.json（键目见本机 machine.md）；-PrintConfig 只打印不构建
├── data/       字体子集（subset_fonts.py）与卡图容器（webp_containerize.py）
├── perf/       Release 性能探针（perf_build.py / perf_run.py）
└── git/        本机工作流：创建桌面／上传快捷方式、手动上传（add+commit+push，决策 #107）
```

## 简要说明

- 历史一次性脚本已于 2026-12-19 重构批移 `../archive/2026-12-19-restructure/scripts/`（留档不维护）。
- 根目录 `启动卡兹大陆.bat`／`上传卡兹大陆.bat` 是 git/ 快捷方式脚本的产物，本机文件不入库（决策 #51）。
