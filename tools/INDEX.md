# tools/ · 工具脚本

`../脚本_scripts/媒体_media/perf_assets.py`、`../脚本_scripts/媒体_media/perf_fonts.py` 用 Python 3 在内存中比较资源编码，不替换原件。运行环境见 P1-资源压缩实验（`archive/2026-12-19-restructure/acceptance/m02-home-shell/P1-资源压缩实验.md`，本机不入库）。

Windows 独立 Release 性能探针用 Python 3 依次执行 `perf/perf_build.py`、`perf/perf_run.py`，方法与场景见 P0-性能基线（`archive/2026-12-19-restructure/acceptance/m02-home-shell/P0-性能基线.md`，本机不入库）。

本机工具脚本，按类分子文件夹；每个脚本独立可跑：`powershell -NoProfile -ExecutionPolicy Bypass -File <脚本路径>`。

| 目录 | 管什么 |
|---|---|
| `git/` | 本机工作流三件：创建桌面快捷方式（「卡兹大陆」）/ 创建上传快捷方式（「卡兹大陆-上传」）/ 手动上传（add + commit + push 到 GitHub，决策 #107） |
| `release/` | 生成发行包（build-release.cmd / release.ps1 / Karzsland.iss） |
| `check/` | 入库前检查（check_sync.ps1：禁用路径 / 个人数据 / 大文件 / 疑似密钥） |
| `perf/` | Release 性能探针（perf_build.py / perf_run.py） |
| `data/` | 字体子集（subset_fonts.py）与卡图容器（webp_containerize.py）；shot55–59 截图链仍在 `脚本_scripts/取证/` 仅留档 |

> 根目录的 `启动卡兹大陆.bat` / `上传卡兹大陆.bat` 是 `git/` 里两个创建快捷方式脚本的双击入口产物，属**本机文件不入库**（决策 #51，本地保留）。
