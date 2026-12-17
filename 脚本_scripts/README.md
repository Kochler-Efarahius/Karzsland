# 脚本_scripts/ · 工具脚本

`媒体_media/perf_assets.py`、`媒体_media/perf_fonts.py` 用 Python 3 在内存中比较资源编码，不替换原件。运行环境见 [P1](../docs/07-验收/M2-首页与外壳收口_home/P1-资源压缩实验.md)。

Windows 独立 Release 性能探针用 Python 3 依次执行 `取证/perf_build.py`、`取证/perf_run.py`，方法与场景见 [P0](../docs/07-验收/M2-首页与外壳收口_home/P0-性能基线.md)。

本机工具脚本，按类分子文件夹；每个脚本独立可跑：`powershell -NoProfile -ExecutionPolicy Bypass -File <脚本路径>`。

| 目录 | 管什么 |
|---|---|
| `工作流_workflow/` | 本机工作流三件：创建桌面快捷方式（「卡兹大陆」）/ 创建上传快捷方式（「卡兹大陆-上传」）/ 手动上传（add + commit + push 到 GitHub，决策 #107） |
| `取证/` | 一次性外部截图链（shot55–59 系列，T93/T94 取证用）；T94 进程内取证钩子（决策 #50）上线后仅留档备查 |

> 根目录的 `启动卡兹大陆.bat` / `上传卡兹大陆.bat` 是上面前两个脚本的双击入口，属**本机文件不入库**（决策 #51，本地保留）。
