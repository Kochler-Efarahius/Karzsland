# DIY 卡面字体清单与授权

本目录是 DIY 制卡渲染用的字体。公开仓库只分发**可自由再分发**的字体，商业字体留在本地、不入库。
注册逻辑在 `05_KARDS 工作台/frontend/js/pages/diy-render.js` 的 `FONT_FILES`。

## 仓库内（可再分发）

| 文件 | 字族 | 授权 |
|---|---|---|
| `Roboto-Black.ttf` | Roboto-Black | Apache License 2.0 |
| `SourceHanSansCN-Bold.otf` | SiYuanHeiTiBold | SIL Open Font License 1.1（思源黑体） |
| `SiYuanHeiTi-Normal.otf` | SiYuanHeiTiNormal | SIL Open Font License 1.1（思源黑体） |
| `locationEngNameFonts/NotoSerifSC-Regular.ttf` | FangZhengKaiTi（替代） | SIL Open Font License 1.1，见 `OFL-NotoSerifSC.txt` |
| `locationEngNameFonts/*.woff2` | Ger / Eng / Usa / Jap / Sov | 待核实（随素材入库，仅用于社区非营利展示） |

## 本地保留、不入库

| 文件 | 说明 |
|---|---|
| `locationEngNameFonts/FangZhengKaiTiJianTi-1.ttf` | 方正楷体简体的商业授权字体，**不随仓库分发**；已在 `.gitignore` 中排除 |

代码对 `FangZhengKaiTi` 字族做了回退：先加载本地方正楷体，加载失败（例如别人 clone 下来的公开仓库）
则自动改用 OFL 授权的 `NotoSerifSC-Regular.ttf`。因此本地渲染与往年像素基准完全一致，公开仓库也能正常出图。

## 其他说明

- `FRADMCN.ttf` / `FRAMDCN.ttf` / `Franklin-Gothic-Demi.ttf` / `D-DAY.ttf` 是复刻原版 DIY 制卡器时随素材带入的字体，
  授权状态未确认；如权利人主张，按 `版权声明.md` §5 的通道下架。
- 新增字体前请先确认授权可再分发（OFL / Apache / 公有领域），并在上表登记。
